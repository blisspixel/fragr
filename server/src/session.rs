//! Game session: join/leave/action command application and tick broadcast.
//! Extracted from the binary so join/leave/round wire paths are unit-testable.

use crate::net::{ClientSession, GameCommand};
use crate::protocol::{self, Role, ServerMessage};
use crate::resume::ResumeTable;
use crate::sim::{BotController, GameState, MapKind, SpeakOutcome};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

mod desk;
mod fill;
#[cfg(test)]
mod five_seats_tests;
pub(crate) mod queue;

/// Connections include spectators, which have no player identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Recipient {
    Client(Uuid),
    Player(Uuid),
}

/// Owns sim state, bot controllers, and client-to-player mapping for the arena.
pub struct GameSession {
    pub state: GameState,
    pub bots: Vec<BotController>,
    pub client_to_player: HashMap<Uuid, Uuid>,
    /// Targeted control messages, drained by the game loop.
    pub pending_unicasts: Vec<(Recipient, ServerMessage)>,
    /// The map and rules the last MapInfo described. A mode change on the
    /// same map still has to reach clients.
    last_map_sent: Option<crate::maps::RuntimeMap>,
    last_rules_sent: Option<protocol::MatchRules>,
    last_mission_sent: Option<protocol::MissionState>,
    /// Target rule-bot count. Solo scrap and empty-arena recovery refill up to this.
    pub min_bots: usize,
    /// The rung every rule bot spawned from here on plays at.
    bot_skill: crate::sim::BotSkill,
    navigation_map: crate::maps::RuntimeMap,
    navigators: HashMap<Uuid, crate::navigation::Navigator>,
    sent_loadouts: HashMap<Uuid, (crate::protocol::WeaponType, u64)>,
    sent_aim: HashMap<Uuid, protocol::AimState>,
    sent_records: HashMap<Uuid, protocol::PlayerRecord>,
    pub resume: Arc<ResumeTable>,
    participant_slots: Option<Arc<tokio::sync::Semaphore>>,
    bot_seats: HashMap<Uuid, tokio::sync::OwnedSemaphorePermit>,
    auto_fill_target: Option<usize>,
    auto_reservations: HashMap<Uuid, fill::Reservation>,
    /// Hello gameplay version, consumed when that client becomes a pawn.
    client_versions: HashMap<Uuid, u32>,
    /// Address observed at hello, waiting for the join command that follows.
    pending_peers: HashMap<Uuid, SocketAddr>,
    /// Last address of a connected fighter, kept through resume grace.
    fighter_peers: HashMap<Uuid, SocketAddr>,
    /// Live socket for a fighter. Empty while the pawn is only parked.
    live_client: HashMap<Uuid, Uuid>,
    spectators: HashMap<Uuid, SpectatorSeat>,
    /// What each connected fighter could perceive (`crate::interest`).
    pub interest: crate::interest::Interest,
    venue_said_tick: Option<u64>,
    pub(crate) sheet: crate::sheet::NightSheet,
    board: crate::board::Board,
    population: crate::admission_bounds::Population,
    population_enforced: bool,
    /// The Duel line: watcher sockets, first in line first (`queue.rs`).
    duel_queue: Vec<Uuid>,
    seat_holds: queue::SeatHolds,
    /// Sockets of fighters who passed their Duel seat, to be closed.
    seat_passes: Vec<Uuid>,
    /// The round whose end already passed a seat.
    benched_round: Option<u32>,
    /// Each queued watcher's last told place in line, and the line's length.
    queue_places: HashMap<Uuid, u32>,
    queue_size: u32,
}

struct SpectatorSeat {
    name: String,
    peer: Option<SocketAddr>,
}

fn board_line(line: &crate::board::Line) -> protocol::BoardLine {
    protocol::BoardLine {
        tick: line.tick,
        name: line.name.clone(),
        text: line.text.clone(),
    }
}

fn board_code(
    op: protocol::BoardOp,
    board: Option<String>,
    fault: crate::board::Fault,
) -> protocol::BoardPage {
    protocol::BoardPage {
        op,
        board,
        boards: Vec::new(),
        lines: Vec::new(),
        code: Some(fault.code().to_string()),
    }
}

impl GameSession {
    pub fn new() -> Self {
        Self::with_map(MapKind::ArenaDuel, false)
    }

    pub fn with_map(map: MapKind, map_rotate: bool) -> Self {
        crate::maps::prepare_navigation(map, map_rotate);
        Self::with_state(GameState::with_map(map, map_rotate))
    }

    /// Night list: every arena's navigation is ready, and the first show is
    /// Central Parking free-for-all. Map rotation stays off.
    pub fn with_playlist() -> Self {
        Self::with_playlist_friendly_fire(false)
    }

    /// Night list with opt-in friendly fire applied to team-mode shows.
    pub fn with_playlist_friendly_fire(friendly_fire: bool) -> Self {
        crate::maps::prepare_navigation(MapKind::ArenaDuel, true);
        let mut state = GameState::with_map(MapKind::ArenaDuel, false);
        state.arm_night_playlist_with_friendly_fire(friendly_fire);
        Self::with_state(state)
    }

    pub fn with_authored_map(map: Arc<crate::maps::AuthoredMap>) -> Self {
        Self::with_state(GameState::with_authored_map(map))
    }

    fn with_state(state: GameState) -> Self {
        Self {
            navigation_map: state.map.clone(),
            state,
            bots: Vec::new(),
            client_to_player: HashMap::new(),
            pending_unicasts: Vec::new(),
            last_map_sent: None,
            last_rules_sent: None,
            last_mission_sent: None,
            min_bots: 0,
            bot_skill: crate::sim::BotSkill::default(),
            navigators: HashMap::new(),
            sent_loadouts: HashMap::new(),
            sent_aim: HashMap::new(),
            sent_records: HashMap::new(),
            resume: Arc::new(ResumeTable::new()),
            participant_slots: None,
            bot_seats: HashMap::new(),
            auto_fill_target: None,
            auto_reservations: HashMap::new(),
            client_versions: HashMap::new(),
            pending_peers: HashMap::new(),
            fighter_peers: HashMap::new(),
            live_client: HashMap::new(),
            spectators: HashMap::new(),
            interest: crate::interest::Interest::default(),
            venue_said_tick: None,
            sheet: crate::sheet::NightSheet::default(),
            board: crate::board::Board::default(),
            population: crate::admission_bounds::Population::default(),
            population_enforced: false,
            duel_queue: Vec::new(),
            seat_holds: queue::SeatHolds::default(),
            seat_passes: Vec::new(),
            benched_round: None,
            queue_places: HashMap::new(),
            queue_size: 0,
        }
    }

    pub(crate) fn share_population(&mut self, population: crate::admission_bounds::Population) {
        self.population = population;
        self.population_enforced = true;
    }

    /// The scrap-league rule-bot roster: callsign, side, body, behavior, taunts.
    pub fn rule_bot_roster() -> &'static [crate::roster::Fighter] {
        crate::roster::ROSTER
    }

    /// Spawn named scrap bots into the arena (same configs as the production binary).
    /// Each seat takes a roster callsign that fits the side it joins, never
    /// one already in use. Raises `min_bots` to at least the resulting
    /// rule-bot count so solo stays stocked.
    /// Refreshes sticky Warmup Host roster intro for mid-join.
    pub fn spawn_bots(&mut self, count: usize) {
        let slots = self.configure_fighter_seats();

        let start_index = self.bots.len();
        for i in 0..count {
            let seat = match &slots {
                Some(slots) => match Arc::clone(slots).try_acquire_owned() {
                    Ok(seat) => Some(seat),
                    Err(_) => break,
                },
                None => None,
            };
            let bot_id = self.state.new_entity_id();
            let config_index = start_index + i;
            let taken: Vec<&str> = self.state.players.iter().map(|p| p.name.as_str()).collect();
            // Peek, never draw: naming a seat must not shift the match's stream.
            let (fighter, display_name) = crate::roster::pick(
                config_index,
                self.state.joining_team(),
                self.state.rng_state,
                &taken,
            );
            let behavior = fighter.behavior;
            self.state.add_player_with_body(
                bot_id,
                display_name.clone(),
                Role::Agent,
                fighter.body,
            );
            if !self.state.players.iter().any(|player| player.id == bot_id) {
                continue;
            }
            if let Some(seat) = seat {
                self.bot_seats.insert(bot_id, seat);
            }
            let bot_controller = BotController::new(bot_id, behavior).with_skill(self.bot_skill);
            self.bots.push(bot_controller.clone());
            self.state.bots.push(bot_controller);
            tracing::info!(target: crate::logging::FEED_TARGET, "Spawned bot: {} ({:?}, {})", display_name, behavior, bot_id);
        }
        if self.auto_fill_target.is_none() && self.bots.len() > self.min_bots {
            self.min_bots = self.bots.len();
        }
        if let Some(mission) = self.state.mission_state() {
            for bot in &self.bots[start_index..] {
                self.state.acknowledge_mission(
                    bot.player_id,
                    protocol::MissionReady {
                        id: mission.id,
                        attempt: mission.attempt,
                    },
                );
            }
        }
        self.refresh_roster_host_line();
    }

    /// Arm Solo Broadcast Episode 0 after bots are spawned (Calibration / Central Parking).
    pub fn enable_solo_broadcast_ep0(&mut self) {
        self.state.enable_solo_broadcast_ep0();
        self.refresh_roster_host_line();
    }

    /// Rebuild sticky Warmup Host line from current rule-bot display names.
    fn refresh_roster_host_line(&mut self) {
        let names: Vec<String> = self
            .bots
            .iter()
            .filter_map(|b| {
                self.state
                    .players
                    .iter()
                    .find(|p| p.id == b.player_id)
                    .map(|p| p.name.clone())
            })
            .collect();
        self.state.set_roster_host_line_from_names(&names);
    }

    /// The rung rule bots play at on this server.
    pub fn bot_skill(&self) -> crate::sim::BotSkill {
        self.bot_skill
    }

    /// Put every rule bot, present and future, on `skill`. A Continuance
    /// boss keeps its own controller.
    pub fn set_bot_skill(&mut self, skill: crate::sim::BotSkill) {
        self.bot_skill = skill;
        let ids: Vec<Uuid> = self.bots.iter().map(|bot| bot.player_id).collect();
        for id in ids {
            self.set_bot_skill_for(id, skill);
        }
    }

    /// Put one rule bot on `skill`: a survey's mixed ladder. False when no
    /// rule bot has that id.
    pub fn set_bot_skill_for(&mut self, id: Uuid, skill: crate::sim::BotSkill) -> bool {
        let mut found = false;
        for bot in self
            .bots
            .iter_mut()
            .chain(self.state.bots.iter_mut())
            .filter(|bot| bot.player_id == id)
        {
            bot.skill = skill;
            found = true;
        }
        found
    }

    /// Set the floor for rule-bot count and refill immediately if below it.
    pub fn set_min_bots(&mut self, min_bots: usize) {
        self.min_bots = min_bots;
        self.ensure_min_bots();
    }

    /// Spawn rule bots until `bots.len() >= min_bots`. No-op when already stocked or min is 0.
    pub fn ensure_min_bots(&mut self) {
        self.expire_auto_reservations();
        if self.auto_fill_target.is_some() {
            self.reconcile_auto_fill();
            return;
        }
        self.bot_seats
            .retain(|id, _| self.state.players.iter().any(|player| player.id == *id));
        if self.min_bots == 0 {
            return;
        }
        let have = self.bots.len();
        if have >= self.min_bots {
            return;
        }
        let need = self.min_bots - have;
        tracing::info!(target: crate::logging::FEED_TARGET,
            "Arena below min_bots ({have}/{}); spawning {need} rule bot(s)",
            self.min_bots
        );
        self.spawn_bots(need);
    }

    /// Initialize the optional fixed roster before network admission or bot spawn.
    /// The shared permit pool for a mode with fixed fighter seats (five
    /// versus five Sabotage, Duel): rule bots and network fighters draw from
    /// the same pool, so a full match refuses a joiner before any pawn exists.
    pub(crate) fn configure_fighter_seats(&mut self) -> Option<Arc<tokio::sync::Semaphore>> {
        let seats = self.state.fighter_seats()?;
        Some(Arc::clone(self.participant_slots.get_or_insert_with(
            || Arc::new(tokio::sync::Semaphore::new(seats)),
        )))
    }

    /// Names are display labels, never credentials for reclaiming another seat.
    fn available_display_name(&self, requested: &str) -> String {
        let cleaned: String = requested
            .chars()
            .filter(|c| !crate::protocol::text_char_blocks(*c))
            .collect();
        let mut base: String = cleaned.trim().chars().take(24).collect();
        if base.is_empty() {
            base = "Player".to_string();
        }
        let mut candidate = base.clone();
        let mut suffix = 2_u64;
        while self
            .state
            .players
            .iter()
            .any(|player| player.name == candidate)
            || self.spectators.values().any(|seat| seat.name == candidate)
        {
            candidate = format!("{base} #{suffix}");
            suffix += 1;
        }
        candidate
    }

    pub(crate) fn remove_spectator(&mut self, id: Uuid) -> bool {
        self.leave_queue(id);
        if self.spectators.remove(&id).is_some() {
            self.population.release_spectator(id);
            return true;
        }
        false
    }

    fn remove_pawn(&mut self, player_id: Uuid) {
        self.population.release_pawn(player_id);
        self.fighter_peers.remove(&player_id);
        self.live_client.remove(&player_id);
        let (player_name, player_score) = self
            .state
            .players
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| (p.name.clone(), *self.state.scores.get(&p.id).unwrap_or(&0)))
            .unwrap_or_else(|| ("Unknown".to_string(), 0));
        let player_count_before = self
            .state
            .players
            .iter()
            .filter(|p| p.is_participant())
            .count();
        self.state.remove_player(player_id);
        self.state.push_event(protocol::GameEvent::PlayerLeft {
            player: player_name.clone(),
            score: player_score,
            round_number: self.state.round_number,
            player_count: player_count_before.saturating_sub(1),
        });
        tracing::info!(
            "Player {} left (score: {}, round {}, {} players remain)",
            player_name,
            player_score,
            self.state.round_number,
            player_count_before.saturating_sub(1)
        );
    }

    /// Grace ended. A client that already rebound this pawn is left alone.
    pub fn drop_expired_pawn(&mut self, player_id: Uuid) {
        if self.client_to_player.values().any(|id| *id == player_id) {
            return;
        }
        if self
            .state
            .players
            .iter()
            .any(|player| player.id == player_id)
        {
            self.remove_pawn(player_id);
        }
    }

    fn resume_pawn(
        &mut self,
        client_id: Uuid,
        player_id: Uuid,
        nonce: u64,
        role: Role,
    ) -> Option<crate::resume::ResumeAccept> {
        let player = self
            .state
            .players
            .iter()
            .find(|player| player.id == player_id)?;
        if player.role != role || !player.is_participant() {
            return None;
        }
        let body = player.body;
        let mut accepted = self.resume.claim(player_id, nonce, role)?;
        accepted.body = body;
        self.client_to_player.retain(|_, id| *id != player_id);
        self.client_to_player.insert(client_id, player_id);
        self.sent_aim.remove(&client_id);
        if let Some(peer) = self.take_pending_peer(client_id) {
            self.fighter_peers.insert(player_id, peer);
        }
        self.live_client.insert(player_id, client_id);
        if let Some(player) = self.state.players.iter_mut().find(|p| p.id == player_id) {
            player.clear_input();
            player.detached = false;
        }
        self.pending_unicasts
            .push((Recipient::Client(client_id), self.state.map_info()));
        if let Some(message) = self.state.mission_message() {
            self.pending_unicasts
                .push((Recipient::Client(client_id), message));
        }
        Some(accepted)
    }

    /// The socket never received the rotated token. Unbind that client and
    /// park the pawn again on the token it still holds.
    fn abort_resume(&mut self, client_id: Uuid, accepted: crate::resume::ResumeAccept) {
        let player_id = accepted.player_id;
        if self.client_to_player.get(&client_id) == Some(&player_id) {
            self.client_to_player.remove(&client_id);
        }
        if self.live_client.get(&player_id) == Some(&client_id) {
            self.live_client.remove(&player_id);
        }
        if let Some(player) = self
            .state
            .players
            .iter_mut()
            .find(|player| player.id == player_id)
        {
            player.clear_input();
            player.detached = true;
        }
        self.pending_unicasts.retain(
            |(recipient, _)| !matches!(recipient, Recipient::Client(id) if *id == client_id),
        );
        self.resume.abandon(accepted);
    }

    /// Apply a net-layer game command (join, leave, or action).
    /// Join/leave push PlayerJoined / PlayerLeft events onto the sim event queue.
    pub fn apply_command(&mut self, cmd: GameCommand) {
        match cmd {
            GameCommand::PrepareAutoJoin {
                client_id,
                gate,
                reply,
            } => {
                self.prepare_auto_join(client_id, gate, reply);
            }
            GameCommand::CommitAutoJoin { identity, reply } => {
                self.commit_auto_join(identity, reply);
            }
            GameCommand::NoteClientVersion {
                client_id,
                gameplay_version,
            } => {
                self.client_versions.insert(client_id, gameplay_version);
            }
            GameCommand::CancelAutoJoin { client_id } => {
                self.client_versions.remove(&client_id);
                self.auto_reservations.remove(&client_id);
                self.take_pending_peer(client_id);
                if let Some(player_id) = self.client_to_player.remove(&client_id) {
                    self.resume.forget(player_id);
                    self.remove_pawn(player_id);
                }
            }
            GameCommand::Dress { player_id, dress } => {
                self.state.dress_player(player_id, dress);
            }
            GameCommand::NoteSeat { client_id, peer } => {
                self.remember_peer(client_id, peer);
            }
            GameCommand::Connected {
                id,
                role,
                name,
                player_id,
                body,
            } => {
                self.sent_aim.remove(&id);
                let gameplay_version = self.client_versions.remove(&id);
                if self.population_enforced {
                    let reserved = if let Some(pid) = player_id {
                        self.population.contains_pawn(pid)
                    } else {
                        self.population.contains_spectator(id)
                    };
                    if !reserved {
                        self.pending_unicasts.push((
                            Recipient::Client(id),
                            ServerMessage::Error {
                                code: "connection_limit".into(),
                                message: "This server is not taking more connections.".into(),
                            },
                        ));
                        return;
                    }
                }
                let peer = self.take_pending_peer(id);
                // Every connection needs geometry, including late spectators.
                self.pending_unicasts
                    .push((Recipient::Client(id), self.state.map_info()));
                if let Some(pid) = player_id {
                    let name = self.available_display_name(&name);
                    self.state
                        .add_player_with_body(pid, name.clone(), role, body);
                    if !self.state.players.iter().any(|player| player.id == pid) {
                        self.population.release_pawn(pid);
                        self.pending_unicasts.push((
                            Recipient::Client(id),
                            ServerMessage::Error {
                                code: "run_seat_closed".into(),
                                message: "The campaign run already has an owner.".into(),
                            },
                        ));
                        return;
                    }
                    self.client_to_player.insert(id, pid);
                    if let Some(peer) = peer {
                        self.fighter_peers.insert(pid, peer);
                    }
                    self.live_client.insert(pid, id);
                    if role == Role::Human
                        && gameplay_version
                            .is_some_and(|version| version >= protocol::RELOAD_GAMEPLAY_VERSION)
                    {
                        self.state.arm_joined_magazines(pid);
                    }
                    let player_count = self
                        .state
                        .players
                        .iter()
                        .filter(|p| p.is_participant())
                        .count();
                    self.state.push_event(protocol::GameEvent::PlayerJoined {
                        player: name.clone(),
                        role: format!("{:?}", role).to_lowercase(),
                        round_number: self.state.round_number,
                        player_count,
                    });
                    tracing::info!(
                        "Player {} joined as {:?} (round {}, {} players)",
                        pid,
                        role,
                        self.state.round_number,
                        player_count
                    );
                } else {
                    let name = self.available_display_name(&name);
                    self.spectators.insert(
                        id,
                        SpectatorSeat {
                            name: name.clone(),
                            peer,
                        },
                    );
                    tracing::info!("Spectator {} joined", name);
                }
                if let Some(message) = self.state.mission_message() {
                    self.pending_unicasts.push((Recipient::Client(id), message));
                }
            }

            GameCommand::Queue { client_id, wait } => self.queue_request(client_id, wait),
            GameCommand::Disconnected { id } => {
                self.remove_spectator(id);
                self.client_versions.remove(&id);
                self.take_pending_peer(id);
                if let Some(player_id) = self.client_to_player.remove(&id) {
                    self.remove_pawn(player_id);
                }
            }
            GameCommand::Detached { id } => {
                self.remove_spectator(id);
                self.client_versions.remove(&id);
                self.take_pending_peer(id);
                if let Some(player_id) = self.client_to_player.remove(&id) {
                    self.live_client.remove(&player_id);
                    self.state.drop_flag_from(player_id);
                    self.state.drop_charge_from(player_id);
                    if let Some(player) = self.state.players.iter_mut().find(|p| p.id == player_id)
                    {
                        player.clear_input();
                        player.detached = true;
                    }
                }
            }
            GameCommand::Resume {
                client_id,
                player_id,
                nonce,
                role,
                reply,
            } => match self.resume_pawn(client_id, player_id, nonce, role) {
                Some(accepted) => {
                    if let Err(Some(accepted)) = reply.send(Some(accepted)) {
                        self.abort_resume(client_id, accepted);
                    }
                }
                None => {
                    self.take_pending_peer(client_id);
                    let _ = reply.send(None);
                }
            },
            GameCommand::AbortResume {
                client_id,
                accepted,
            } => {
                self.abort_resume(client_id, accepted);
            }

            GameCommand::Action { client_id, action } => {
                // Overflow drains after lifecycle commands. A detached socket
                // cannot control its old pawn, even if another resumed it.
                if let Some(&player_id) = self.client_to_player.get(&client_id) {
                    self.state.set_action(player_id, action);
                }
            }

            GameCommand::MissionReady { player_id, ready } => {
                self.state.acknowledge_mission(player_id, ready);
            }
            GameCommand::MissionContinue { player_id, request } => {
                if !self.state.continue_mission(player_id, request) {
                    self.pending_unicasts.push((
                        Recipient::Player(player_id),
                        ServerMessage::Error {
                            code: "continue_rejected".into(),
                            message: "Continue is unavailable or refers to a previous attempt."
                                .into(),
                        },
                    ));
                }
            }

            GameCommand::Speak { player_id, text } => {
                match self.state.try_speak(player_id, &text) {
                    SpeakOutcome::Sent => {
                        let noted = match self.state.events.last() {
                            Some(protocol::GameEvent::Speak { player, text, .. }) => {
                                Some((player.clone(), text.clone()))
                            }
                            _ => None,
                        };
                        if let Some((player, text)) = noted {
                            let tick = self.state.tick;
                            self.board.note_floor(&player, &text, tick);
                        }
                    }
                    SpeakOutcome::RateLimited => {
                        self.pending_unicasts.push((
                            Recipient::Player(player_id),
                            ServerMessage::Error {
                                code: "speak_rate_limited".to_string(),
                                message: "speak rate limited; try again in a few seconds"
                                    .to_string(),
                            },
                        ));
                    }
                    SpeakOutcome::Rejected => {
                        self.pending_unicasts.push((
                            Recipient::Player(player_id),
                            ServerMessage::Error {
                                code: "speak_rejected".to_string(),
                                message: "speak rejected".to_string(),
                            },
                        ));
                    }
                }
            }

            GameCommand::SetDisplayBehavior {
                player_id,
                behavior,
            } => {
                let _ = self.state.set_display_behavior(player_id, &behavior);
            }
            GameCommand::Board {
                client_id,
                op,
                board,
                text,
            } => {
                let page = self.answer_board(client_id, op, board, text);
                self.pending_unicasts
                    .push((Recipient::Client(client_id), ServerMessage::Board(page)));
            }
        }
    }

    fn seat_peer(&self, client_id: Uuid) -> Option<SocketAddr> {
        if let Some(player_id) = self.client_to_player.get(&client_id) {
            if let Some(peer) = self.fighter_peers.get(player_id) {
                return Some(*peer);
            }
        }
        self.spectators.get(&client_id).and_then(|seat| seat.peer)
    }

    fn seat_name(&self, client_id: Uuid) -> Option<String> {
        if let Some(player_id) = self.client_to_player.get(&client_id) {
            return self
                .state
                .players
                .iter()
                .find(|player| player.id == *player_id)
                .map(|player| player.name.clone());
        }
        self.spectators
            .get(&client_id)
            .map(|seat| seat.name.clone())
    }

    fn answer_board(
        &mut self,
        client_id: Uuid,
        op: protocol::BoardOp,
        board: Option<String>,
        text: Option<String>,
    ) -> protocol::BoardPage {
        match op {
            protocol::BoardOp::List => protocol::BoardPage {
                op,
                board: None,
                boards: self
                    .board
                    .list()
                    .into_iter()
                    .map(|(id, count)| protocol::BoardCard {
                        id: id.to_string(),
                        count: u32::try_from(count).unwrap_or(u32::MAX),
                    })
                    .collect(),
                lines: Vec::new(),
                code: None,
            },
            protocol::BoardOp::Read => {
                let Some(board_id) = board else {
                    return board_code(op, None, crate::board::Fault::Unknown);
                };
                match self.board.read(&board_id) {
                    Ok(lines) => protocol::BoardPage {
                        op,
                        board: Some(board_id),
                        boards: Vec::new(),
                        lines: lines.iter().map(board_line).collect(),
                        code: None,
                    },
                    Err(fault) => board_code(op, Some(board_id), fault),
                }
            }
            protocol::BoardOp::Post => {
                let Some(name) = self.seat_name(client_id) else {
                    return board_code(op, board, crate::board::Fault::Rejected);
                };
                let Some(peer) = self.seat_peer(client_id) else {
                    return board_code(op, board, crate::board::Fault::Rejected);
                };
                let Some(board_id) = board else {
                    return board_code(op, None, crate::board::Fault::Unknown);
                };
                let tick = self.state.tick;
                match self.board.post(
                    peer.ip(),
                    &name,
                    &board_id,
                    text.as_deref().unwrap_or(""),
                    tick,
                ) {
                    Ok(_) => {
                        let lines = self
                            .board
                            .read(&board_id)
                            .map(|lines| lines.iter().map(board_line).collect())
                            .unwrap_or_default();
                        protocol::BoardPage {
                            op,
                            board: Some(board_id),
                            boards: Vec::new(),
                            lines,
                            code: None,
                        }
                    }
                    Err(fault) => board_code(op, Some(board_id), fault),
                }
            }
        }
    }

    /// Run one sim tick: bot AI, physics, then collect snapshot + event messages to broadcast.
    pub fn tick_messages(&mut self, dt: f32) -> Vec<ServerMessage> {
        self.ensure_min_bots();
        if self.navigation_map != self.state.map {
            self.navigation_map = self.state.map.clone();
            self.navigators.clear();
        }
        let map = self.state.map.clone();
        let world = map.navigation();
        // Reserve the tram lane for routes, but never treat that reservation as
        // physical cover. Copy its live world once for this controller pass.
        let live_arena = map
            .m05_geometry()
            .is_some()
            .then(|| self.state.current_arena().into_owned());
        let visibility = live_arena.as_ref().unwrap_or_else(|| map.arena());
        let walking = self.state.walking_arena(visibility);
        let mut driven = std::collections::HashSet::new();
        let mut controllers = self.bots.clone();
        for bot in &controllers {
            driven.insert(bot.player_id);
        }
        // Continuance boss lives on GameState.bots only (not min_bots roster).
        controllers.extend(
            self.state
                .bots
                .iter()
                .filter(|b| !driven.contains(&b.player_id))
                .cloned(),
        );
        driven.extend(controllers.iter().map(|bot| bot.player_id));
        self.state.plan_conquest_orders(&controllers);
        self.state.update_bot_senses(&controllers);
        let enemies = self.state.enemy_intents();
        driven.extend(enemies.iter().map(|(id, _)| *id));
        let companion = self.state.m02_companion_intent();
        if let Some((id, _)) = &companion {
            driven.insert(*id);
        }
        let entrants = self.state.m15_entrant_intents();
        driven.extend(entrants.iter().map(|(id, _)| *id));
        self.navigators.retain(|id, _| driven.contains(id));
        // At most four searches per tick, with rotating slots so larger rosters
        // cannot starve their later controllers. Cached paths keep advancing.
        let batches = (controllers.len() + enemies.len() + usize::from(companion.is_some()))
            .div_ceil(4)
            .max(1);
        let companion_search_index = controllers.len() + enemies.len();
        let discovery = (map.equipment_policy() == protocol::EquipmentPolicy::Discovery)
            .then(|| self.state.snapshot());
        let contact_bodies = self.state.contact_bodies();
        for (index, bot) in controllers.iter().enumerate() {
            let intent = bot.intent(&self.state);
            self.state.note_bot_goal(bot.player_id, intent.goal);
            let action = if let Some(snapshot) = discovery.as_ref() {
                let loadout = self
                    .state
                    .players
                    .iter()
                    .find(|player| player.id == bot.player_id)
                    .and_then(|player| {
                        player
                            .inventory
                            .state(player.id, player.weapon, self.state.tick)
                    });
                let wanted = crate::inventory::control_action(
                    bot.player_id,
                    snapshot,
                    loadout.as_ref(),
                    intent.action,
                );
                self.navigators
                    .entry(bot.player_id)
                    .or_default()
                    .route_snapshot_with_visibility(
                        world,
                        bot.player_id,
                        snapshot,
                        wanted,
                        index / 4 == self.state.tick as usize % batches,
                        &walking.solids,
                    )
            } else if let (Some(goal), Some(player)) = (
                intent.goal,
                self.state
                    .players
                    .iter()
                    .find(|player| player.id == bot.player_id),
            ) {
                self.navigators
                    .entry(bot.player_id)
                    .or_default()
                    .steer_with_visibility(
                        world,
                        [player.x, player.y - crate::sim::PLAYER_FLOOR_Y, player.z],
                        goal,
                        intent.action,
                        self.state.tick,
                        index / 4 == self.state.tick as usize % batches,
                        &walking.solids,
                    )
            } else {
                self.navigators.remove(&bot.player_id);
                intent.action
            };
            let action = self
                .navigators
                .entry(bot.player_id)
                .or_default()
                .avoid_bodies(
                    &walking,
                    bot.player_id,
                    &contact_bodies,
                    action,
                    self.state.tick,
                );
            let action = bot.glance_while_walking(&self.state, action);
            let action = bot.guard_sensed_action(&self.state, action);
            self.state.set_action(bot.player_id, action);
        }

        for (index, (id, intent)) in enemies.into_iter().enumerate() {
            let action = if let (Some(goal), Some(player)) = (
                intent.goal,
                self.state.players.iter().find(|p| p.id == id && p.hp > 0),
            ) {
                self.navigators
                    .entry(id)
                    .or_default()
                    .steer_with_visibility(
                        world,
                        [player.x, player.y - crate::sim::PLAYER_FLOOR_Y, player.z],
                        goal,
                        intent.action,
                        self.state.tick,
                        (controllers.len() + index) / 4 == self.state.tick as usize % batches,
                        &walking.solids,
                    )
            } else {
                self.navigators.remove(&id);
                intent.action
            };
            // A cooked lob is one committed press. Body avoidance must not
            // trade it for a step, or the tell would finish with no grenade.
            let throwing = action.throw_grenade;
            let locked = self
                .state
                .players
                .iter()
                .find(|p| p.id == id)
                .is_some_and(|p| {
                    matches!(
                        p.campaign,
                        Some(protocol::CampaignActor::Hostile {
                            phase: protocol::EnemyPhase::Windup
                                | protocol::EnemyPhase::Firing
                                | protocol::EnemyPhase::Leaping
                                | protocol::EnemyPhase::Charging,
                            ..
                        })
                    )
                });
            let action = if locked || throwing {
                action
            } else {
                self.navigators.entry(id).or_default().avoid_bodies(
                    &walking,
                    id,
                    &contact_bodies,
                    action,
                    self.state.tick,
                )
            };
            self.state.set_action(id, action);
        }

        if let Some((id, intent)) = companion {
            let action = if let (Some(goal), Some(player)) =
                (intent.goal, self.state.players.iter().find(|p| p.id == id))
            {
                self.navigators
                    .entry(id)
                    .or_default()
                    .steer_with_visibility(
                        world,
                        [player.x, player.y - crate::sim::PLAYER_FLOOR_Y, player.z],
                        goal,
                        intent.action,
                        self.state.tick,
                        companion_search_index / 4 == self.state.tick as usize % batches,
                        &walking.solids,
                    )
            } else {
                self.navigators.remove(&id);
                intent.action
            };
            let action = self.navigators.entry(id).or_default().avoid_bodies(
                &walking,
                id,
                &contact_bodies,
                action,
                self.state.tick,
            );
            self.state.set_companion_action(id, action);
        }

        for (id, intent) in entrants {
            self.state.set_action(id, intent.action);
        }

        self.state.tick(dt);
        self.tick_duel_queue();
        self.send_records();
        let magazines = self
            .state
            .players
            .iter()
            .any(|player| player.inventory.armed());
        if self.state.equipment_policy() == protocol::EquipmentPolicy::Discovery || magazines {
            let connected: std::collections::HashSet<Uuid> =
                self.client_to_player.values().copied().collect();
            self.sent_loadouts.retain(|id, _| connected.contains(id));
            for player in &self.state.players {
                if !connected.contains(&player.id) {
                    continue;
                }
                let revision = (player.weapon, player.inventory.revision());
                if self.sent_loadouts.get(&player.id) != Some(&revision) {
                    self.sent_loadouts.insert(player.id, revision);
                    if let Some(loadout) =
                        player
                            .inventory
                            .state(player.id, player.weapon, self.state.tick)
                    {
                        self.pending_unicasts.push((
                            Recipient::Player(player.id),
                            ServerMessage::Loadout(loadout),
                        ));
                    }
                }
            }
        } else {
            self.sent_loadouts.clear();
        }
        self.pending_unicasts.extend(
            self.state
                .input_acks()
                .into_iter()
                .map(|(id, message)| (Recipient::Player(id), message)),
        );

        let mut out = Vec::new();
        // A mission gate also swaps immutable geometry. Send it before mission
        // state and snapshots so every controller observes the same world.
        let rules = self.state.wire_rules();
        if self.last_map_sent.as_ref() != Some(&self.state.map) || self.last_rules_sent != rules {
            self.sent_aim.clear();
            self.last_map_sent = Some(self.state.map.clone());
            self.last_rules_sent = rules;
            self.last_mission_sent = None;
            out.push(self.state.map_info());
        }
        let mission = self.state.mission_state();
        if self.last_mission_sent != mission {
            if let Some(state) = mission.as_ref() {
                out.push(ServerMessage::Mission {
                    tick: self.state.tick,
                    state: state.clone(),
                });
            }
            self.last_mission_sent = mission;
        }
        out.push(ServerMessage::Snapshot(self.state.snapshot()));
        self.sent_aim
            .retain(|client, _| self.client_to_player.contains_key(client));
        let aim_arena = self.state.current_arena();
        for (client, player) in &self.client_to_player {
            if let Some(aim) = self.state.aim_state_in(*player, &aim_arena) {
                if !self
                    .sent_aim
                    .get(client)
                    .is_some_and(|previous| aim.same_facts(previous))
                {
                    self.pending_unicasts
                        .push((Recipient::Client(*client), ServerMessage::Aim(aim.clone())));
                    self.sent_aim.insert(*client, aim);
                }
            }
        }
        drop(aim_arena);
        if self.booth_due() {
            out.push(ServerMessage::SpectatorFacts(self.state.spectator_facts()));
        }
        let (humans, fighters) = self.state.participant_counts();
        self.sheet.note_presence(humans, fighters);
        for event in self.state.take_events() {
            if let protocol::GameEvent::RoundEnd {
                reason,
                mvp,
                mvp_frags,
                ..
            } = &event
            {
                let line = self.sheet.finish(crate::sheet::RoundNote {
                    round: self.state.round_number,
                    map: self.state.map.name().to_string(),
                    mode: crate::sheet::mode_label(
                        self.state.map.is_campaign(),
                        self.state.wire_rules().map(|rules| rules.mode.id()),
                    ),
                    reason: reason.clone(),
                    mvp: mvp.clone(),
                    frags: mvp_frags.unwrap_or(0),
                    humans,
                    fighters,
                });
                tracing::info!("SHEET {line}");
            }
            if let protocol::GameEvent::Speak {
                team: Some(side), ..
            } = &event
            {
                let side = *side;
                self.queue_side_call(side, ServerMessage::Event(event));
                continue;
            }
            out.push(ServerMessage::Event(event));
        }
        for (player_id, event) in self.state.take_input_ignored() {
            self.pending_unicasts
                .push((Recipient::Player(player_id), ServerMessage::Event(event)));
        }
        out
    }

    /// A side call reaches only the sessions of that side's fighters and the
    /// spectators, through the targeted path. The other side's sessions never
    /// receive it, alive, dead or eliminated, so a speaker's id never tells
    /// them who has eyes on a carrier. Everything else stays one shared
    /// broadcast.
    fn queue_side_call(&mut self, side: protocol::Team, message: ServerMessage) {
        let mut recipients: Vec<Uuid> = self
            .client_to_player
            .iter()
            .filter(|(_, player_id)| {
                self.state
                    .players
                    .iter()
                    .any(|player| player.id == **player_id && player.team == Some(side))
            })
            .map(|(client_id, _)| *client_id)
            .chain(self.spectator_ids())
            .collect();
        recipients.sort_unstable();
        recipients.dedup();
        self.pending_unicasts.extend(
            recipients
                .into_iter()
                .map(|client_id| (Recipient::Client(client_id), message.clone())),
        );
    }

    /// Stamp the match's own counters onto the operator block the status
    /// tracker built: the night sheet and the rewind counters. Counts only.
    pub fn stamp_ops(&self, live: &mut protocol::LiveStatus) {
        if let Some(ops) = live.ops.as_mut() {
            ops.night = self.sheet.totals();
            ops.rewind = self.state.rewind_stats;
        }
    }

    /// Each connected fighter's own view of this tick's broadcasts, keyed by
    /// its connection (`crate::interest`): its cut of the world and the
    /// events it does not receive. A connection left out receives the tick's
    /// broadcasts whole: spectators, campaign readers and fighters who see
    /// everybody.
    pub fn interest_views(
        &mut self,
        broadcasts: &[Arc<crate::net::Broadcast>],
    ) -> serde_json::Result<HashMap<Uuid, ReaderCut>> {
        self.interest
            .observe(broadcasts.iter().map(|broadcast| broadcast.message()));
        let Some(world) = broadcasts
            .iter()
            .find(|broadcast| matches!(broadcast.message(), ServerMessage::Snapshot(_)))
        else {
            return Ok(HashMap::new());
        };
        let ServerMessage::Snapshot(snapshot) = world.message() else {
            return Ok(HashMap::new());
        };
        let readers: Vec<Uuid> = self.client_to_player.values().copied().collect();
        let views = self.interest.views(&self.state, snapshot, &readers);
        let by_reader = crate::interest::encode_views(world, &views)?;
        let mut cuts = HashMap::new();
        for (client, player) in &self.client_to_player {
            let Some(view) = views.get(player) else {
                continue;
            };
            let reader_world = by_reader.get(player).unwrap_or(world);
            let mut muted = Vec::new();
            let mut events = HashMap::new();
            for (index, broadcast) in broadcasts.iter().enumerate() {
                let message = broadcast.message();
                if matches!(
                    message,
                    ServerMessage::Event(protocol::GameEvent::WeaponHandling { .. })
                ) {
                    if let Some(event) =
                        self.interest
                            .handling_event(view, &self.state, snapshot, *player, message)
                    {
                        events.insert(index, crate::net::Broadcast::encode(event)?);
                    } else {
                        muted.push(index);
                    }
                } else if view.mutes(snapshot, message) {
                    muted.push(index);
                }
            }
            if view.is_empty() && muted.is_empty() && events.is_empty() {
                continue;
            }
            cuts.insert(
                *client,
                ReaderCut {
                    world: Arc::clone(reader_world),
                    muted,
                    events,
                },
            );
        }
        Ok(cuts)
    }

    /// Connections that watch and hold no fighter: the booth's audience.
    pub fn spectator_ids(&self) -> std::collections::HashSet<Uuid> {
        self.spectators
            .keys()
            .copied()
            .filter(|id| !self.client_to_player.contains_key(id))
            .collect()
    }

    /// Booth facts go out a few times a second while somebody watches an
    /// arcade match. A campaign map has no booth.
    fn booth_due(&self) -> bool {
        !self.spectators.is_empty()
            && !self.state.map.is_campaign()
            && self
                .state
                .tick
                .is_multiple_of(protocol::SPECTATOR_FACTS_EVERY_TICKS)
    }

    /// Record each connection's measured round trip on the fighter it drives.
    /// A connection without a fighter, or one that has not answered a ping,
    /// changes nothing; a fighter whose connection is gone loses its reading.
    pub fn note_pings(&mut self, pings: &[(Uuid, u16)]) {
        let driven: HashMap<Uuid, u16> = pings
            .iter()
            .filter_map(|(client, ms)| Some((*self.client_to_player.get(client)?, *ms)))
            .collect();
        for player in &mut self.state.players {
            player.ping_ms = driven.get(&player.id).copied();
        }
    }

    /// Drain targeted messages queued by commands and the tick.
    pub fn take_unicasts(&mut self) -> Vec<(Recipient, ServerMessage)> {
        std::mem::take(&mut self.pending_unicasts)
    }

    fn send_records(&mut self) {
        let mut ids: Vec<Uuid> = self.client_to_player.values().copied().collect();
        ids.sort_unstable();
        self.sent_records
            .retain(|id, _| self.client_to_player.values().any(|p| p == id));
        for id in &ids {
            let Some(record) = self.state.player_record(*id) else {
                continue;
            };
            let send = self.sent_records.get(id).is_none_or(|old| {
                old.round != record.round
                    || old.status != record.status
                    || old.scope != record.scope
                    || (!record.status.terminal() && record.tick.saturating_sub(old.tick) >= 20)
            });
            if send {
                self.sent_records.insert(*id, record.clone());
                self.pending_unicasts
                    .push((Recipient::Player(*id), ServerMessage::Record(record)));
            }
        }
    }
}

impl Default for GameSession {
    fn default() -> Self {
        Self::new()
    }
}

/// Fan-out only after a connection's initial geometry has entered its FIFO.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeliveryStats {
    pub queued_messages: u64,
    pub queue_high_water: usize,
    pub queue_overflows: u64,
    pub replaced_worlds: u64,
}

fn queue_for_client(
    client: &mut ClientSession,
    frame: crate::net::Outbound,
    stats: &mut DeliveryStats,
) -> bool {
    if client.is_closing() {
        return false;
    }
    match client.tx.try_send(frame) {
        Ok(queued) => {
            stats.queued_messages += 1;
            stats.replaced_worlds += u64::from(queued == crate::net::Queued::ReplacedWorld);
            stats.queue_high_water = stats.queue_high_water.max(client.queue_depth());
            true
        }
        Err(error) => {
            if error == crate::net::QueueError::Full {
                stats.queue_overflows += 1;
                tracing::warn!(client = %client.id, "outbound queue full; disconnecting slow client");
            }
            client.request_close();
            false
        }
    }
}

fn rocket_snapshot_unrepresentable(snapshot: &protocol::Snapshot) -> bool {
    !snapshot.rockets.is_empty()
        || snapshot.explosions.iter().any(|explosion| {
            (explosion.radius - 4.0).abs() < 0.05
                && explosion
                    .hits
                    .iter()
                    .any(|hit| hit.hp_damage.saturating_add(hit.armor_damage) > 100)
        })
}

fn strip_empty_rockets(loadout: &protocol::LoadoutState) -> protocol::LoadoutState {
    let mut compatible = loadout.clone();
    compatible
        .ammo
        .retain(|count| count.pool != protocol::AmmoPool::Rockets);
    compatible
}

/// Every initialized session of a broadcast's audience receives it
/// unchanged, so all of their queues share its one encoding. A booth fact
/// (`Audience::Spectators`) reaches only the connections in `spectators`,
/// the ones that watch and hold no fighter. A session that cannot represent
/// a broadcast is closed, never sent a variant.
pub async fn broadcast_to_clients(
    clients: &Arc<Mutex<Vec<ClientSession>>>,
    broadcasts: &[Arc<crate::net::Broadcast>],
    spectators: &std::collections::HashSet<Uuid>,
) -> DeliveryStats {
    broadcast_views_to_clients(clients, broadcasts, spectators, &HashMap::new()).await
}

/// [`broadcast_to_clients`], with each fighter connection in `views`
/// receiving its own view in place of the tick's world (`crate::interest`).
pub async fn broadcast_views_to_clients(
    clients: &Arc<Mutex<Vec<ClientSession>>>,
    broadcasts: &[Arc<crate::net::Broadcast>],
    spectators: &std::collections::HashSet<Uuid>,
    views: &HashMap<Uuid, ReaderCut>,
) -> DeliveryStats {
    let mut stats = DeliveryStats::default();
    let mut clients_lock = clients.lock().await;
    for (index, broadcast) in broadcasts.iter().enumerate() {
        let booth = broadcast.audience() == crate::net::Audience::Spectators;
        let world = matches!(broadcast.message(), ServerMessage::Snapshot(_));
        for client in clients_lock
            .iter_mut()
            .filter(|client| client.initialized && (!booth || spectators.contains(&client.id)))
        {
            if client.gameplay_version < protocol::ROCKET_GAMEPLAY_VERSION {
                if let ServerMessage::Snapshot(snapshot) = broadcast.message() {
                    if rocket_snapshot_unrepresentable(snapshot) {
                        client.request_close();
                        continue;
                    }
                }
            }
            let cut = views.get(&client.id);
            if cut.is_some_and(|cut| cut.muted.contains(&index)) {
                continue;
            }
            let sent = world.then_some(cut).flatten().map_or_else(
                || {
                    cut.and_then(|cut| cut.events.get(&index))
                        .unwrap_or(broadcast)
                },
                |cut| &cut.world,
            );
            queue_for_client(client, Arc::clone(sent).into(), &mut stats);
        }
    }
    stats
}

/// One fighter connection's share of a tick (`GameSession::interest_views`):
/// its own cut of the world, and the tick's broadcasts, by index, it does
/// not receive.
#[derive(Debug, Clone)]
pub struct ReaderCut {
    pub world: Arc<crate::net::Broadcast>,
    pub muted: Vec<usize>,
    /// Spatial events whose hidden source was reduced to a heard location.
    pub events: HashMap<usize, Arc<crate::net::Broadcast>>,
}

/// Resolve connection or player recipients through the same delivery path.
pub async fn send_unicasts(
    clients: &Arc<Mutex<Vec<ClientSession>>>,
    client_to_player: &HashMap<Uuid, Uuid>,
    unicasts: &[(Recipient, ServerMessage)],
) -> DeliveryStats {
    let mut stats = DeliveryStats::default();
    if unicasts.is_empty() {
        return stats;
    }
    let mut clients_lock = clients.lock().await;
    for (recipient, msg) in unicasts {
        let client_id = match recipient {
            Recipient::Client(id) => Some(*id),
            Recipient::Player(player_id) => client_to_player
                .iter()
                .find(|(_, pid)| *pid == player_id)
                .map(|(cid, _)| *cid),
        };
        let Some(client_id) = client_id else {
            continue;
        };
        if let Some(client) = clients_lock.iter_mut().find(|c| c.id == client_id) {
            if client.gameplay_version < protocol::ROCKET_GAMEPLAY_VERSION {
                match msg {
                    ServerMessage::Loadout(loadout)
                        if loadout.owns(protocol::WeaponType::Rocket)
                            || loadout.ammo.iter().any(|count| {
                                count.pool == protocol::AmmoPool::Rockets && count.rounds > 0
                            }) =>
                    {
                        client.request_close();
                        continue;
                    }
                    ServerMessage::Snapshot(snapshot)
                        if rocket_snapshot_unrepresentable(snapshot) =>
                    {
                        client.request_close();
                        continue;
                    }
                    _ => {}
                }
            }
            if client.gameplay_version < protocol::ARC_GAMEPLAY_VERSION
                && matches!(msg, ServerMessage::Loadout(loadout) if loadout.owns(protocol::WeaponType::Arc))
            {
                client.request_close();
                continue;
            }
            if client.gameplay_version < protocol::REPEATER_GAMEPLAY_VERSION
                && matches!(msg, ServerMessage::Loadout(loadout) if loadout.owns(protocol::WeaponType::Repeater))
            {
                client.request_close();
                continue;
            }
            if matches!(msg, ServerMessage::Record(_))
                && client.gameplay_version < protocol::AMMO_GAMEPLAY_VERSION
            {
                continue;
            }
            let delivered = if let ServerMessage::Loadout(loadout) = msg {
                if client.gameplay_version < protocol::ROCKET_GAMEPLAY_VERSION {
                    Some(ServerMessage::Loadout(strip_empty_rockets(loadout)))
                } else {
                    None
                }
            } else if let ServerMessage::Record(record) = msg {
                let target_version =
                    if client.gameplay_version < protocol::REPEATER_GAMEPLAY_VERSION {
                        protocol::LEGACY_RECORD_VERSION
                    } else if client.gameplay_version < protocol::ARC_GAMEPLAY_VERSION {
                        protocol::EIGHT_COLUMN_RECORD_VERSION
                    } else if client.gameplay_version < protocol::ROCKET_GAMEPLAY_VERSION {
                        protocol::NINE_COLUMN_RECORD_VERSION
                    } else if client.gameplay_version < protocol::BLADE_GAMEPLAY_VERSION {
                        protocol::TEN_COLUMN_RECORD_VERSION
                    } else {
                        protocol::RECORD_VERSION
                    };
                let mut compatible = if target_version != record.version {
                    match record.record_for_version(target_version) {
                        Ok(record) => record,
                        Err(_) => {
                            client.request_close();
                            continue;
                        }
                    }
                } else {
                    record.clone()
                };
                if client.gameplay_version < protocol::MISSION_RESULTS_GAMEPLAY_VERSION {
                    compatible.mission_elapsed_ticks = None;
                }
                if &compatible != record {
                    Some(ServerMessage::Record(compatible))
                } else {
                    None
                }
            } else {
                None
            };
            let delivered = delivered.unwrap_or_else(|| msg.clone());
            if queue_for_client(client, delivered.into(), &mut stats)
                && matches!(msg, ServerMessage::MapInfo { .. })
            {
                client.initialized = true;
            }
        }
    }
    stats
}

#[cfg(test)]
mod session_tests {
    use super::*;
    use crate::protocol::Action;

    #[tokio::test]
    async fn only_successful_initial_geometry_delivery_enables_broadcasts() {
        let ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        let (pending_tx, mut pending_rx) = crate::net::outbound_channel(2);
        let (active_tx, mut active_rx) = crate::net::outbound_channel(2);
        let (closed_tx, closed_rx) = crate::net::outbound_channel(2);
        drop(closed_rx);
        let clients = Arc::new(Mutex::new(vec![
            ClientSession::new(ids[0], pending_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(ids[1], active_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(ids[2], closed_tx, protocol::GAMEPLAY_VERSION),
        ]));
        let session = GameSession::new();
        let map = session.state.map_info();
        send_unicasts(
            &clients,
            &HashMap::new(),
            &[
                (Recipient::Client(ids[1]), map.clone()),
                (Recipient::Client(ids[2]), map.clone()),
            ],
        )
        .await;
        assert!(matches!(
            active_rx.try_recv().unwrap(),
            ServerMessage::MapInfo { .. }
        ));
        assert!(
            !clients.lock().await[2].initialized,
            "a failed send cannot initialize a connection"
        );
        let snapshot = ServerMessage::Snapshot(session.state.snapshot());
        broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(std::slice::from_ref(&snapshot)),
            &std::collections::HashSet::new(),
        )
        .await;
        assert!(
            pending_rx.try_recv().is_err(),
            "broadcast overtook geometry"
        );
        assert!(matches!(
            active_rx.try_recv().unwrap(),
            ServerMessage::Snapshot(_)
        ));
        let error = ServerMessage::Error {
            code: "test".into(),
            message: "test".into(),
        };
        send_unicasts(
            &clients,
            &HashMap::new(),
            &[(Recipient::Client(ids[0]), error)],
        )
        .await;
        assert!(matches!(
            pending_rx.try_recv().unwrap(),
            ServerMessage::Error { .. }
        ));
        assert!(
            !clients.lock().await[0].initialized,
            "ordinary unicast cannot bypass initialization"
        );
        send_unicasts(
            &clients,
            &HashMap::new(),
            &[(Recipient::Client(ids[0]), map)],
        )
        .await;
        broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&[snapshot]),
            &std::collections::HashSet::new(),
        )
        .await;
        assert!(matches!(
            pending_rx.try_recv().unwrap(),
            ServerMessage::MapInfo { .. }
        ));
        assert!(matches!(
            pending_rx.try_recv().unwrap(),
            ServerMessage::Snapshot(_)
        ));
    }

    #[tokio::test]
    async fn full_initial_queue_closes_only_that_client_and_keeps_healthy_order() {
        let slow_id = Uuid::new_v4();
        let healthy_id = Uuid::new_v4();
        let (slow_tx, mut slow_rx) = crate::net::outbound_channel(1);
        let (healthy_tx, mut healthy_rx) = crate::net::outbound_channel(4);
        let clients = Arc::new(Mutex::new(vec![
            ClientSession::new(slow_id, slow_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(healthy_id, healthy_tx, protocol::GAMEPLAY_VERSION),
        ]));
        let session = GameSession::new();
        let map = session.state.map_info();
        let filler = ServerMessage::Error {
            code: "queued".into(),
            message: "queued".into(),
        };
        let first = send_unicasts(
            &clients,
            &HashMap::new(),
            &[(Recipient::Client(slow_id), filler)],
        )
        .await;
        assert_eq!(first.queue_high_water, 1);
        let delivery = send_unicasts(
            &clients,
            &HashMap::new(),
            &[
                (Recipient::Client(slow_id), map.clone()),
                (Recipient::Client(healthy_id), map),
            ],
        )
        .await;
        assert_eq!(delivery.queue_overflows, 1);
        let snapshot = ServerMessage::Snapshot(session.state.snapshot());
        let sent = broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&[snapshot]),
            &std::collections::HashSet::new(),
        )
        .await;
        assert_eq!(sent.queued_messages, 1);
        let clients = clients.lock().await;
        assert!(!clients[0].initialized);
        assert!(clients[0].is_closing());
        assert!(clients[1].initialized);
        assert!(matches!(
            slow_rx.try_recv().unwrap(),
            ServerMessage::Error { .. }
        ));
        assert!(slow_rx.try_recv().is_err());
        assert!(matches!(
            healthy_rx.try_recv().unwrap(),
            ServerMessage::MapInfo { .. }
        ));
        assert!(matches!(
            healthy_rx.try_recv().unwrap(),
            ServerMessage::Snapshot(_)
        ));
    }

    #[tokio::test]
    async fn broadcasts_share_one_payload_and_targeted_state_stays_private() {
        use crate::net::{Broadcast, Outbound};
        let ids = [
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        ];
        let (fighter_tx, mut fighter_rx) = crate::net::outbound_channel(8);
        let (watcher_tx, mut watcher_rx) = crate::net::outbound_channel(8);
        let (older_tx, mut older_rx) = crate::net::outbound_channel(8);
        let (joining_tx, mut joining_rx) = crate::net::outbound_channel(8);
        let clients = Arc::new(Mutex::new(vec![
            ClientSession::new(ids[0], fighter_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(ids[1], watcher_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(ids[2], older_tx, protocol::ROCKET_GAMEPLAY_VERSION - 1),
            ClientSession::new(ids[3], joining_tx, protocol::GAMEPLAY_VERSION),
        ]));
        let session = GameSession::new();
        let map = session.state.map_info();
        let private = ServerMessage::Error {
            code: "private".into(),
            message: "only the fighter".into(),
        };
        send_unicasts(
            &clients,
            &HashMap::new(),
            &[
                (Recipient::Client(ids[0]), map.clone()),
                (Recipient::Client(ids[1]), map.clone()),
                (Recipient::Client(ids[2]), map),
                (Recipient::Client(ids[0]), private),
            ],
        )
        .await;
        let broadcasts = Broadcast::encode_all([
            ServerMessage::Event(protocol::GameEvent::Respawn {
                player: "Fighter".into(),
            }),
            ServerMessage::Snapshot(session.state.snapshot()),
        ])
        .unwrap();
        let sent =
            broadcast_to_clients(&clients, &broadcasts, &std::collections::HashSet::new()).await;
        assert_eq!(sent.queued_messages, 6);
        let frames = |rx: &mut crate::net::WsRx| {
            std::iter::from_fn(|| rx.try_take().ok().map(|delivery| delivery.frame))
                .collect::<Vec<_>>()
        };
        let shared_in = |frames: &[Outbound]| {
            frames
                .iter()
                .filter_map(|frame| match frame {
                    Outbound::Shared(broadcast) => Some(Arc::clone(broadcast)),
                    Outbound::Targeted(_) => None,
                })
                .collect::<Vec<_>>()
        };
        let fighter = frames(&mut fighter_rx);
        let watcher = frames(&mut watcher_rx);
        let older = frames(&mut older_rx);
        // Geometry, then the fighter's own fact, then the shared tick.
        let is_map = |frame: &Outbound| {
            matches!(frame, Outbound::Targeted(_))
                && matches!(frame.message(), ServerMessage::MapInfo { .. })
        };
        let is_private = |frame: &Outbound| {
            matches!(frame, Outbound::Targeted(_))
                && matches!(frame.message(), ServerMessage::Error { code, .. } if code == "private")
        };
        assert!(is_map(&fighter[0]));
        assert!(is_private(&fighter[1]));
        assert_eq!(fighter.len(), 4);
        assert!(is_map(&watcher[0]));
        assert_eq!(watcher.len(), 3);
        assert!(!watcher.iter().chain(&older).any(is_private));
        for queue in [&fighter, &watcher, &older] {
            let shared = shared_in(queue);
            assert_eq!(shared.len(), 2);
            for (received, sent) in shared.iter().zip(&broadcasts) {
                assert!(Arc::ptr_eq(received, sent));
            }
        }
        // No broadcast overtakes the initial geometry of a joining client.
        assert!(joining_rx.try_take().is_err());
        assert!(!clients.lock().await[3].initialized);
    }

    #[tokio::test]
    async fn booth_facts_reach_spectators_and_never_a_fighter() {
        use crate::net::Broadcast;
        let fighter = Uuid::new_v4();
        let agent = Uuid::new_v4();
        let watcher = Uuid::new_v4();
        let mut session = GameSession::new();
        for (id, role) in [(fighter, Role::Human), (agent, Role::Agent)] {
            session.apply_command(GameCommand::Connected {
                body: crate::protocol::BodyKind::Human,
                id,
                role,
                name: format!("{role:?}"),
                player_id: Some(Uuid::new_v4()),
            });
        }
        let is_booth =
            |message: &ServerMessage| matches!(message, ServerMessage::SpectatorFacts(_));
        let quiet: Vec<ServerMessage> = (0..protocol::SPECTATOR_FACTS_EVERY_TICKS)
            .flat_map(|_| session.tick_messages(0.05))
            .collect();
        assert!(
            !quiet.iter().any(is_booth),
            "nobody watches, so nothing is built"
        );
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: watcher,
            role: Role::Spectator,
            name: "Booth".into(),
            player_id: None,
        });
        assert_eq!(
            session.spectator_ids(),
            std::collections::HashSet::from([watcher])
        );
        let messages: Vec<ServerMessage> = (0..protocol::SPECTATOR_FACTS_EVERY_TICKS)
            .flat_map(|_| session.tick_messages(0.05))
            .collect();
        assert_eq!(messages.iter().filter(|m| is_booth(m)).count(), 1);
        let (fighter_tx, mut fighter_rx) = crate::net::outbound_channel(32);
        let (agent_tx, mut agent_rx) = crate::net::outbound_channel(32);
        let (watcher_tx, mut watcher_rx) = crate::net::outbound_channel(32);
        let clients = Arc::new(Mutex::new(vec![
            ClientSession::new(fighter, fighter_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(agent, agent_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(watcher, watcher_tx, protocol::GAMEPLAY_VERSION),
        ]));
        let map = session.state.map_info();
        send_unicasts(
            &clients,
            &HashMap::new(),
            &[fighter, agent, watcher].map(|id| (Recipient::Client(id), map.clone())),
        )
        .await;
        let broadcasts = Broadcast::encode_all(messages).unwrap();
        broadcast_to_clients(&clients, &broadcasts, &session.spectator_ids()).await;
        let drained = |rx: &mut crate::net::WsRx| {
            std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>()
        };
        let fighter_got = drained(&mut fighter_rx);
        let agent_got = drained(&mut agent_rx);
        let watcher_got = drained(&mut watcher_rx);
        for got in [&fighter_got, &agent_got] {
            assert!(got.iter().any(|m| matches!(m, ServerMessage::Snapshot(_))));
            assert!(!got.iter().any(is_booth), "a fighter never hears the booth");
            for message in got {
                let text = serde_json::to_string(message).unwrap();
                assert!(!text.contains("spectator_facts") && !text.contains("respawn_in"));
            }
        }
        assert_eq!(watcher_got.iter().filter(|m| is_booth(m)).count(), 1);
        // An empty audience keeps every booth fact on the server.
        let (late_tx, mut late_rx) = crate::net::outbound_channel(8);
        let late = Uuid::new_v4();
        clients.lock().await.push(ClientSession::new(
            late,
            late_tx,
            protocol::GAMEPLAY_VERSION,
        ));
        send_unicasts(&clients, &HashMap::new(), &[(Recipient::Client(late), map)]).await;
        broadcast_to_clients(&clients, &broadcasts, &std::collections::HashSet::new()).await;
        assert!(!drained(&mut late_rx).iter().any(is_booth));
    }

    #[test]
    fn a_campaign_map_has_no_booth() {
        let mut session = GameSession::with_authored_map(
            crate::maps::AuthoredMap::read(
                include_bytes!("../maps/m01-recall-notice.json").as_slice(),
            )
            .unwrap(),
        );
        assert!(session.state.map.is_campaign());
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: Uuid::new_v4(),
            role: Role::Spectator,
            name: "Booth".into(),
            player_id: None,
        });
        let campaign: Vec<ServerMessage> = (0..protocol::SPECTATOR_FACTS_EVERY_TICKS * 2)
            .flat_map(|_| session.tick_messages(0.05))
            .collect();
        assert!(!campaign
            .iter()
            .any(|m| matches!(m, ServerMessage::SpectatorFacts(_))));
    }

    #[test]
    fn measured_pings_land_on_the_fighter_each_connection_drives() {
        let mut session = GameSession::new();
        let client = Uuid::new_v4();
        let player = Uuid::new_v4();
        let watcher = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client,
            role: Role::Human,
            name: "Proxy".into(),
            player_id: Some(player),
        });
        session.note_pings(&[(client, 42), (watcher, 9)]);
        let ping = |session: &GameSession| {
            session
                .state
                .snapshot()
                .players
                .iter()
                .find(|p| p.id == player)
                .and_then(|p| p.ping)
        };
        assert_eq!(ping(&session), Some(42));
        let text = serde_json::to_string(&session.state.snapshot()).unwrap();
        assert!(text.contains(r#""ping":42"#), "{text}");
        session.note_pings(&[]);
        assert_eq!(ping(&session), None, "no answer, no reading");
    }

    #[tokio::test]
    async fn active_slow_watcher_overflow_is_counted_once() {
        let slow_id = Uuid::new_v4();
        let healthy_id = Uuid::new_v4();
        let (slow_tx, _slow_rx) = crate::net::outbound_channel(1);
        let (healthy_tx, mut healthy_rx) = crate::net::outbound_channel(4);
        let clients = Arc::new(Mutex::new(vec![
            ClientSession::new(slow_id, slow_tx, protocol::GAMEPLAY_VERSION),
            ClientSession::new(healthy_id, healthy_tx, protocol::GAMEPLAY_VERSION),
        ]));
        let session = GameSession::new();
        let map = session.state.map_info();
        let initial = send_unicasts(
            &clients,
            &HashMap::new(),
            &[
                (Recipient::Client(slow_id), map.clone()),
                (Recipient::Client(healthy_id), map),
            ],
        )
        .await;
        assert_eq!(initial.queued_messages, 2);
        let snapshot = ServerMessage::Snapshot(session.state.snapshot());
        let first = broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(std::slice::from_ref(&snapshot)),
            &std::collections::HashSet::new(),
        )
        .await;
        let second = broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&[snapshot]),
            &std::collections::HashSet::new(),
        )
        .await;
        assert_eq!(first.queue_overflows, 1);
        assert_eq!(first.queued_messages, 1);
        assert_eq!(second.queue_overflows, 0);
        assert_eq!(second.queued_messages, 1);
        assert!(clients.lock().await[0].is_closing());
        assert!(matches!(
            healthy_rx.try_recv().unwrap(),
            ServerMessage::MapInfo { .. }
        ));
        for _ in 0..2 {
            assert!(matches!(
                healthy_rx.try_recv().unwrap(),
                ServerMessage::Snapshot(_)
            ));
        }
    }

    #[test]
    fn join_agent_pushes_player_joined_event() {
        let mut session = GameSession::new();
        let client_id = Uuid::new_v4();
        let player_id = Uuid::new_v4();

        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client_id,
            role: Role::Agent,
            name: "ArenaFox".to_string(),
            player_id: Some(player_id),
        });

        assert_eq!(session.state.players.len(), 1);
        assert_eq!(session.client_to_player.get(&client_id), Some(&player_id));

        let events = session.state.take_events();
        assert!(
            events.iter().any(|e| matches!(
                e,
                protocol::GameEvent::PlayerJoined {
                    player,
                    role,
                    player_count: 1,
                    ..
                } if player == "ArenaFox" && role == "agent"
            )),
            "expected PlayerJoined, got {:?}",
            events
        );
    }

    #[test]
    fn join_spectator_does_not_add_player() {
        let mut session = GameSession::new();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: Uuid::new_v4(),
            role: Role::Spectator,
            name: "Watcher".to_string(),
            player_id: None,
        });
        assert!(session.state.players.is_empty());
        assert!(session.state.take_events().is_empty());
    }

    #[test]
    fn leave_pushes_player_left_with_score_and_count() {
        let mut session = GameSession::new();
        let client_id = Uuid::new_v4();
        let player_id = Uuid::new_v4();

        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client_id,
            role: Role::Human,
            name: "Joiner".to_string(),
            player_id: Some(player_id),
        });
        let _ = session.state.take_events();
        *session.state.scores.get_mut(&player_id).unwrap() = 7;

        session.apply_command(GameCommand::Disconnected { id: client_id });

        assert!(session.state.players.is_empty());
        assert!(!session.client_to_player.contains_key(&client_id));

        let events = session.state.take_events();
        assert!(
            events.iter().any(|e| matches!(
                e,
                protocol::GameEvent::PlayerLeft {
                    player,
                    score: 7,
                    player_count: 0,
                    ..
                } if player == "Joiner"
            )),
            "expected PlayerLeft, got {:?}",
            events
        );
    }

    #[test]
    fn disconnect_unknown_client_is_noop() {
        let mut session = GameSession::new();
        session.apply_command(GameCommand::Disconnected { id: Uuid::new_v4() });
        assert!(session.state.take_events().is_empty());
    }

    #[test]
    fn action_command_sets_player_intent() {
        let mut session = GameSession::new();
        let client_id = Uuid::new_v4();
        let player_id = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client_id,
            role: Role::Agent,
            name: "Shooter".to_string(),
            player_id: Some(player_id),
        });
        let _ = session.state.take_events();

        session.apply_command(GameCommand::Action {
            client_id,
            action: Action {
                forward: true,
                fire: true,
                ..Default::default()
            },
        });

        let player = session
            .state
            .players
            .iter()
            .find(|p| p.id == player_id)
            .expect("player present");
        assert!(player.pending_action.forward);
        assert!(player.pending_action.fire);
    }

    #[test]
    fn tick_messages_emit_snapshot_and_round_events() {
        let mut session = GameSession::new();
        session.spawn_bots(2);
        session.state.start_round();

        let msgs = session.tick_messages(0.05);
        assert!(
            msgs.iter().any(|m| matches!(m, ServerMessage::Snapshot(_))),
            "expected Snapshot"
        );
        // Round start was pushed by start_round; tick drains remaining events if any.
        assert!(!msgs.is_empty());
    }

    #[test]
    fn aim_is_private_changed_only_and_resent_for_a_new_connection() {
        let mut session = GameSession::new();
        session.state.start_round();
        let id = Uuid::from_u128(101);
        let client = Uuid::from_u128(102);
        session
            .state
            .add_player(id, "Aim reader".into(), Role::Agent);
        session.client_to_player.insert(client, id);
        let out = session.tick_messages(0.05);
        assert!(
            !out.iter().any(|msg| matches!(msg, ServerMessage::Aim(_))),
            "never broadcast private aim"
        );
        let first = session.take_unicasts();
        assert!(first.iter().any(|(to, msg)| matches!(msg, ServerMessage::Aim(aim) if *to == Recipient::Client(client) && aim.player_id == id)));
        session.tick_messages(0.05);
        assert!(
            !session
                .take_unicasts()
                .iter()
                .any(|(_, msg)| matches!(msg, ServerMessage::Aim(_))),
            "unchanged aim stays quiet"
        );
        session.state.players[0]
            .inventory
            .grant_weapon(protocol::WeaponType::Rail);
        session.state.set_action(
            id,
            protocol::Action {
                weapon_swap: Some(protocol::WeaponType::Rail),
                ..Default::default()
            },
        );
        session.tick_messages(0.05);
        assert!(session.take_unicasts().iter().any(|(_, msg)| matches!(msg, ServerMessage::Aim(aim) if aim.weapon == protocol::WeaponType::Rail && aim.raise_ready_at.is_some())));
        let next = Uuid::from_u128(103);
        session.client_to_player.remove(&client);
        session.client_to_player.insert(next, id);
        session.tick_messages(0.05);
        assert!(session.take_unicasts().iter().any(
            |(to, msg)| matches!(msg, ServerMessage::Aim(_) if *to == Recipient::Client(next))
        ));
        for _ in 0..8 {
            session.tick_messages(0.05);
        }
        assert!(session.take_unicasts().iter().any(
            |(_, msg)| matches!(msg, ServerMessage::Aim(aim) if aim.raise_ready_at.is_none())
        ));
        session.client_to_player.clear();
        session.tick_messages(0.05);
        assert!(session.sent_aim.is_empty());
    }

    fn bot_names(session: &GameSession) -> Vec<String> {
        session
            .bots
            .iter()
            .filter_map(|bot| session.state.players.iter().find(|p| p.id == bot.player_id))
            .map(|p| p.name.clone())
            .collect()
    }

    #[test]
    fn spawn_bots_adds_named_agents() {
        let mut session = GameSession::new();
        session.spawn_bots(4);
        assert_eq!(session.state.players.len(), 4);
        assert_eq!(session.bots.len(), 4);
        assert_eq!(session.min_bots, 4);
        let names = bot_names(&session);
        for (slot, (name, bot)) in names.iter().zip(&session.bots).enumerate() {
            let fighter = crate::roster::find(name).expect("roster callsign");
            assert_eq!(fighter.name, name, "no suffix while names remain");
            assert_eq!(bot.behavior, fighter.behavior);
            assert_eq!(bot.behavior, crate::roster::FILL_BEHAVIORS[slot]);
            let player = session.state.players.iter().find(|p| p.id == bot.player_id);
            assert_eq!(player.unwrap().body, fighter.body);
        }
        let host = session.state.roster_host_line.clone().unwrap();
        assert!(host.contains(&names[0].to_uppercase()) && host.contains("ON THE SCRAP"));
    }

    #[test]
    fn spawn_bots_names_are_seeded_and_never_repeat() {
        let lineup = |seed: u64| {
            let mut session = GameSession::new();
            session.state.seed(seed);
            session.spawn_bots(62);
            bot_names(&session)
        };
        // Free-for-all seats the sixty-two free and league callsigns; Union
        // names wait for Union seats, where the side wears Union livery.
        let names = lineup(5);
        assert_eq!(names, lineup(5), "same seed, same lineup");
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), 62);
        assert!(names.iter().all(|n| crate::roster::find(n)
            .is_some_and(|f| f.name == n && f.allegiance != crate::roster::Allegiance::Union)));
        let mut session = GameSession::new();
        session.spawn_bots(70);
        let names = bot_names(&session);
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), 70, "overflow seats take a suffix: {names:?}");
    }

    #[test]
    fn spawn_bots_skip_callsigns_people_already_use() {
        let mut probe = GameSession::new();
        probe.spawn_bots(1);
        let first = bot_names(&probe).remove(0);
        let mut session = GameSession::new();
        session
            .state
            .add_player(Uuid::new_v4(), first.to_lowercase(), Role::Human);
        session.spawn_bots(1);
        let bot = bot_names(&session).remove(0);
        assert!(
            !bot.eq_ignore_ascii_case(&first),
            "{bot} took a person's name"
        );
    }

    #[test]
    fn rule_bot_roster_is_the_roster_table() {
        let roster = GameSession::rule_bot_roster();
        assert_eq!(roster.len(), 80);
        assert!(!roster
            .iter()
            .any(|f| f.name.starts_with("Bot") || f.name == "Rusher"));
        for canon in [
            "Dead Air Dan",
            "Aunt Linda",
            "Buzzkill",
            "Hermes",
            "Pi",
            "L5",
        ] {
            assert!(roster.iter().any(|f| f.name == canon), "{canon}");
        }
    }

    #[test]
    fn warmup_snapshot_host_line_names_scrap_roster() {
        let mut session = GameSession::new();
        session.spawn_bots(4);
        let first = bot_names(&session).remove(0).to_uppercase();
        assert_eq!(session.state.round_state, crate::sim::RoundState::Warmup);
        let snap = session.state.snapshot();
        assert!(
            snap.host_line.contains("ON THE SCRAP"),
            "Warmup mid-join should name the scrap bots: {}",
            snap.host_line
        );
        assert!(snap.host_line.contains(&first));
        assert!(
            snap.host_line.starts_with("HOST: CENTRAL PARKING."),
            "Warmup should open with the plain arena intro: {}",
            snap.host_line
        );
        assert!(!snap.host_line.contains("FREQUENCY"), "{}", snap.host_line);
        assert!(
            snap.host_line.contains("CENTRAL PARKING"),
            "Warmup Host line should name the map: {}",
            snap.host_line
        );
        assert!(
            snap.round_time_left.is_some_and(|s| s >= 1),
            "Warmup Snapshot should expose countdown secs"
        );
        // RoundStart should carry map + roster fight bumper.
        session.state.start_round();
        let start = session
            .state
            .events
            .iter()
            .find_map(|e| match e {
                protocol::GameEvent::RoundStart { host_line, .. } => Some(host_line.clone()),
                _ => None,
            })
            .expect("RoundStart");
        assert!(start.contains("ON THE SCRAP"));
        assert!(start.contains("FIGHT!"));
        assert!(start.contains("CENTRAL PARKING"));
    }

    #[test]
    fn ensure_min_bots_refills_empty_arena() {
        let mut session = GameSession::new();
        session.set_min_bots(4);
        assert_eq!(session.bots.len(), 4);
        assert_eq!(session.state.players.len(), 4);

        // Simulate emptied rule-bot roster (solo must not stay empty).
        session.bots.clear();
        session.state.bots.clear();
        session.state.players.clear();
        session.ensure_min_bots();
        assert_eq!(session.bots.len(), 4);
        assert_eq!(session.state.players.len(), 4);
    }

    #[test]
    fn ensure_min_bots_noop_when_stocked_or_zero() {
        let mut session = GameSession::new();
        session.ensure_min_bots();
        assert!(session.bots.is_empty());

        session.spawn_bots(2);
        let before = session.bots.len();
        session.ensure_min_bots();
        assert_eq!(session.bots.len(), before);

        session.set_min_bots(2);
        session.ensure_min_bots();
        assert_eq!(session.bots.len(), 2);
    }

    #[test]
    fn tick_messages_ensures_min_bots_before_ai() {
        let mut session = GameSession::new();
        session.min_bots = 3;
        assert!(session.bots.is_empty());
        let _ = session.tick_messages(0.05);
        assert_eq!(session.bots.len(), 3);
        assert!(session.state.players.len() >= 3);
    }

    #[test]
    fn join_then_leave_round_trip_updates_player_count_on_events() {
        let mut session = GameSession::new();
        session.spawn_bots(2);
        let c1 = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        let c2 = Uuid::new_v4();
        let p2 = Uuid::new_v4();

        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c1,
            role: Role::Agent,
            name: "A".to_string(),
            player_id: Some(p1),
        });
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c2,
            role: Role::Agent,
            name: "B".to_string(),
            player_id: Some(p2),
        });
        let events = session.state.take_events();
        let join_counts: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                protocol::GameEvent::PlayerJoined { player_count, .. } => Some(*player_count),
                _ => None,
            })
            .collect();
        assert_eq!(join_counts, vec![3, 4]);

        session.apply_command(GameCommand::Disconnected { id: c1 });
        let events = session.state.take_events();
        assert!(events.iter().any(|e| matches!(
            e,
            protocol::GameEvent::PlayerLeft {
                player_count: 3,
                ..
            }
        )));
    }

    #[test]
    fn speak_command_pushes_rate_limited_event() {
        let mut session = GameSession::new();
        let client_id = Uuid::new_v4();
        let player_id = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client_id,
            role: Role::Agent,
            name: "ArenaFox".to_string(),
            player_id: Some(player_id),
        });
        let _ = session.state.take_events();

        session.apply_command(GameCommand::Speak {
            player_id,
            text: "  nice scrap  ".to_string(),
        });
        let events = session.state.take_events();
        assert!(
            events.iter().any(|e| matches!(
                e,
                protocol::GameEvent::Speak {
                    player,
                    text,
                    ..
                } if player == "ArenaFox" && text == "nice scrap"
            )),
            "expected Speak, got {:?}",
            events
        );

        // Rate limit: immediate second speak is dropped + Error unicast.
        session.apply_command(GameCommand::Speak {
            player_id,
            text: "again".to_string(),
        });
        assert!(
            session.state.take_events().is_empty(),
            "rate-limited speak must not emit"
        );
        // Joining also queues a MapInfo, so look for the rejection rather
        // than assuming it is the only unicast in the queue.
        let unicasts = session.take_unicasts();
        let errors: Vec<_> = unicasts
            .iter()
            .filter(|(_, m)| matches!(m, ServerMessage::Error { .. }))
            .collect();
        assert_eq!(errors.len(), 1, "expected one speak Error unicast");
        assert_eq!(errors[0].0, Recipient::Player(player_id));
        match &errors[0].1 {
            ServerMessage::Error { code, message } => {
                assert_eq!(code, "speak_rate_limited");
                assert!(message.contains("rate limited"), "{message}");
            }
            other => panic!("expected Error, got {:?}", other),
        }

        // Advance ticks past cooldown.
        for _ in 0..crate::sim::SPEAK_COOLDOWN_TICKS {
            session.state.tick(0.05);
            let _ = session.state.take_events();
        }
        session.apply_command(GameCommand::Speak {
            player_id,
            text: "again".to_string(),
        });
        assert!(
            session.state.take_events().iter().any(|e| matches!(
                e,
                protocol::GameEvent::Speak { text, .. } if text == "again"
            )),
            "speak after cooldown must emit"
        );
    }

    #[test]
    fn the_wire_keeps_the_floor_and_a_spectator_notice() {
        let mut session = GameSession::new();
        let fighter = Uuid::new_v4();
        let fighter_client = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: fighter_client,
            role: Role::Human,
            name: "Meat Proxy".to_string(),
            player_id: Some(fighter),
        });
        session.apply_command(GameCommand::Speak {
            player_id: fighter,
            text: "nice scrap".to_string(),
        });
        let watcher = Uuid::new_v4();
        session.apply_command(GameCommand::NoteSeat {
            client_id: watcher,
            peer: std::net::SocketAddr::from(([203, 0, 113, 40], 40000)),
        });
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: watcher,
            role: Role::Spectator,
            name: "Wire".to_string(),
            player_id: None,
        });
        session.apply_command(GameCommand::Board {
            client_id: watcher,
            op: protocol::BoardOp::Post,
            board: Some("notices".to_string()),
            text: Some("  doors at the bell  ".to_string()),
        });
        session.apply_command(GameCommand::Board {
            client_id: watcher,
            op: protocol::BoardOp::List,
            board: None,
            text: None,
        });
        let pages: Vec<_> = session
            .take_unicasts()
            .into_iter()
            .filter_map(|(_, message)| match message {
                ServerMessage::Board(page) => Some(page),
                _ => None,
            })
            .collect();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].code, None);
        assert_eq!(
            pages[0].lines.last().map(|line| line.text.as_str()),
            Some("doors at the bell")
        );
        assert_eq!(
            pages[0].lines.last().map(|line| line.name.as_str()),
            Some("Wire")
        );
        assert!(pages[1]
            .boards
            .iter()
            .any(|card| card.id == "floor" && card.count == 1));
        assert!(pages[1]
            .boards
            .iter()
            .any(|card| card.id == "notices" && card.count == 1));
        session.apply_command(GameCommand::Board {
            client_id: watcher,
            op: protocol::BoardOp::Read,
            board: Some("floor".to_string()),
            text: None,
        });
        session.apply_command(GameCommand::Board {
            client_id: watcher,
            op: protocol::BoardOp::Post,
            board: Some("floor".to_string()),
            text: Some("nope".to_string()),
        });
        let more: Vec<_> = session
            .take_unicasts()
            .into_iter()
            .filter_map(|(_, message)| match message {
                ServerMessage::Board(page) => Some(page),
                _ => None,
            })
            .collect();
        assert_eq!(more[0].lines[0].text, "nice scrap");
        assert_eq!(more[0].lines[0].name, "Meat Proxy");
        assert_eq!(more[1].code.as_deref(), Some("board_closed"));
    }

    #[test]
    fn speak_rejects_empty_and_overlong() {
        let mut session = GameSession::new();
        let player_id = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: Uuid::new_v4(),
            role: Role::Agent,
            name: "Talker".to_string(),
            player_id: Some(player_id),
        });
        let _ = session.state.take_events();

        session.apply_command(GameCommand::Speak {
            player_id,
            text: "   ".to_string(),
        });
        assert!(session.state.take_events().is_empty());
        let u = session.take_unicasts();
        assert!(
            u.iter().any(|(pid, m)| matches!(
                m,
                ServerMessage::Error { code, .. } if *pid == Recipient::Player(player_id) && code == "speak_rejected"
            )),
            "empty speak must Error unicast, got {:?}",
            u
        );

        let long = "x".repeat(crate::sim::SPEAK_MAX_CHARS + 1);
        session.apply_command(GameCommand::Speak {
            player_id,
            text: long,
        });
        assert!(session.state.take_events().is_empty());
        let u = session.take_unicasts();
        assert!(
            matches!(
                &u[..],
                [(pid, ServerMessage::Error { code, .. })]
                    if *pid == Recipient::Player(player_id) && code == "speak_rejected"
            ),
            "overlong speak must Error unicast, got {:?}",
            u
        );

        session.apply_command(GameCommand::Speak {
            player_id,
            text: "hi\u{2028}there".into(),
        });
        assert!(session.state.take_events().is_empty());
        let u = session.take_unicasts();
        assert!(
            matches!(
                &u[..],
                [(pid, ServerMessage::Error { code, .. })]
                    if *pid == Recipient::Player(player_id) && code == "speak_rejected"
            ),
            "a line break inside a callout must Error unicast, got {:?}",
            u
        );
    }

    #[test]
    fn agent_set_display_behavior_echoes_in_snapshot() {
        let mut session = GameSession::new();
        let client = Uuid::new_v4();
        let player = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: client,
            role: Role::Agent,
            name: "Brain-1".into(),
            player_id: Some(player),
        });
        session.apply_command(GameCommand::SetDisplayBehavior {
            player_id: player,
            behavior: "hold\u{202e}angle".into(),
        });
        assert!(session
            .state
            .snapshot()
            .players
            .iter()
            .find(|p| p.id == player)
            .unwrap()
            .behavior
            .is_none());
        session.apply_command(GameCommand::SetDisplayBehavior {
            player_id: player,
            behavior: "push_enemy".into(),
        });
        let snap = session.state.snapshot();
        let me = snap
            .players
            .iter()
            .find(|p| p.id == player)
            .expect("agent in snapshot");
        assert_eq!(me.behavior.as_deref(), Some("push_enemy"));

        session.apply_command(GameCommand::SetDisplayBehavior {
            player_id: player,
            behavior: "hold_angle".into(),
        });
        let snap = session.state.snapshot();
        let me = snap.players.iter().find(|p| p.id == player).unwrap();
        assert_eq!(me.behavior.as_deref(), Some("hold_angle"));
    }

    #[test]
    fn human_and_rule_bot_cannot_set_display_behavior() {
        let mut session = GameSession::new();
        let human_client = Uuid::new_v4();
        let human = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: human_client,
            role: Role::Human,
            name: "Player".into(),
            player_id: Some(human),
        });
        assert!(!session.state.set_display_behavior(human, "push_enemy"));
        let snap = session.state.snapshot();
        let me = snap.players.iter().find(|p| p.id == human).unwrap();
        assert!(me.behavior.is_none());

        session.spawn_bots(1);
        let bot_id = session.state.bots[0].player_id;
        assert!(!session.state.set_display_behavior(bot_id, "push_enemy"));
        let snap = session.state.snapshot();
        let bot = snap.players.iter().find(|p| p.id == bot_id).unwrap();
        assert_eq!(bot.behavior.as_deref(), Some("Aggressive"));
    }

    #[test]
    fn compliance_drone_spawn_does_not_inflate_min_bots() {
        let mut session = GameSession::new();
        session.spawn_bots(2);
        assert_eq!(session.min_bots, 2);
        assert_eq!(session.bots.len(), 2);

        session.state.start_round();
        session.state.config.boss_spawn_ticks = Some(1);
        session.state.config.compliance_ping_ticks = None;
        // Advance Active to spawn tick.
        while !session.state.boss_spawned {
            let _ = session.tick_messages(0.05);
            if session.state.round_ticks > 20 {
                panic!("boss should have spawned");
            }
        }
        assert!(session.state.boss_id.is_some());
        assert_eq!(
            session.bots.len(),
            2,
            "rule-bot roster must stay at min_bots"
        );
        assert_eq!(session.min_bots, 2);
        // Boss is on state.bots for AI + behavior chip.
        assert!(session
            .state
            .bots
            .iter()
            .any(|b| b.behavior == crate::sim::BotBehavior::Compliance));
        // Snapshot must list the drone.
        let snap = session.state.snapshot();
        assert!(snap
            .players
            .iter()
            .any(|p| p.name == protocol::BOSS_NAME && p.behavior.as_deref() == Some("Compliance")));
        assert_eq!(snap.pressure.as_deref(), Some("compliance_drone"));
    }

    #[test]
    fn reconnect_same_name_after_leave_is_single_player() {
        let mut session = GameSession::new();
        let c1 = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c1,
            role: Role::Human,
            name: "Human Player".to_string(),
            player_id: Some(p1),
        });
        let _ = session.state.take_events();

        session.apply_command(GameCommand::Disconnected { id: c1 });
        assert!(session.state.players.is_empty());
        let _ = session.state.take_events();

        let c2 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c2,
            role: Role::Human,
            name: "Human Player".to_string(),
            player_id: Some(p2),
        });

        assert_eq!(session.state.players.len(), 1);
        assert_eq!(session.state.players[0].id, p2);
        assert_eq!(session.state.players[0].name, "Human Player");
        assert_eq!(session.client_to_player.get(&c2), Some(&p2));
        assert!(!session.client_to_player.contains_key(&c1));
    }

    #[test]
    fn duplicate_callsigns_cannot_evict_another_connection() {
        let mut session = GameSession::new();
        let old_client = Uuid::new_v4();
        let old_player = Uuid::new_v4();
        let new_client = Uuid::new_v4();
        let new_player = Uuid::new_v4();
        for (client, player) in [(old_client, old_player), (new_client, new_player)] {
            session.apply_command(GameCommand::Connected {
                body: crate::protocol::BodyKind::Human,
                id: client,
                role: Role::Human,
                name: "Meat Proxy".into(),
                player_id: Some(player),
            });
        }
        assert_eq!(session.state.players.len(), 2);
        assert_eq!(session.client_to_player.get(&old_client), Some(&old_player));
        assert_eq!(session.client_to_player.get(&new_client), Some(&new_player));
        assert_eq!(
            session
                .state
                .players
                .iter()
                .find(|p| p.id == old_player)
                .unwrap()
                .name,
            "Meat Proxy"
        );
        assert_eq!(
            session
                .state
                .players
                .iter()
                .find(|p| p.id == new_player)
                .unwrap()
                .name,
            "Meat Proxy #2"
        );
        assert!(!session
            .state
            .take_events()
            .iter()
            .any(|event| matches!(event, protocol::GameEvent::PlayerLeft { .. })));
        session.apply_command(GameCommand::Disconnected { id: old_client });
        assert_eq!(session.state.players.len(), 1);
        assert_eq!(session.state.players[0].id, new_player);
        session.apply_command(GameCommand::Action {
            client_id: new_client,
            action: Action {
                fire: true,
                ..Default::default()
            },
        });
        assert!(session.state.players[0].pending_action.fire);
    }

    #[test]
    fn callsigns_are_bounded_and_cannot_spoof_roster_lines() {
        let mut session = GameSession::new();
        assert_eq!(session.available_display_name("  \n\t  "), "Player");
        assert_eq!(session.available_display_name("  Patch\n\t "), "Patch");
        assert_eq!(
            session.available_display_name("Pa\u{200b}tch\u{2028}x"),
            "Patchx"
        );
        assert_eq!(session.available_display_name("\u{202e}"), "Player");
        assert_eq!(
            session.available_display_name("Pa\u{206A}tch\u{E0001}"),
            "Patch"
        );
        assert_eq!(
            session
                .available_display_name(&"x".repeat(100))
                .chars()
                .count(),
            24
        );
        for expected in ["Patch", "Patch #2", "Patch #3"] {
            let name = session.available_display_name("Patch");
            assert_eq!(name, expected);
            session.state.add_player(Uuid::new_v4(), name, Role::Agent);
        }
    }
    #[test]
    fn reconnect_new_name_is_new_session_without_ghost() {
        let mut session = GameSession::new();
        let c1 = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c1,
            role: Role::Human,
            name: "Alpha".to_string(),
            player_id: Some(p1),
        });
        session.apply_command(GameCommand::Disconnected { id: c1 });
        let _ = session.state.take_events();

        let c2 = Uuid::new_v4();
        let p2 = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c2,
            role: Role::Human,
            name: "Bravo".to_string(),
            player_id: Some(p2),
        });

        assert_eq!(session.state.players.len(), 1);
        assert_eq!(session.state.players[0].name, "Bravo");
        assert_eq!(session.client_to_player.len(), 1);
    }

    #[test]
    fn reconnect_same_name_does_not_evict_rule_bot() {
        let mut session = GameSession::new();
        session.spawn_bots(1);
        assert_eq!(session.state.players.len(), 1);
        let bot_name = session.state.players[0].name.clone();
        let bot_id = session.state.players[0].id;

        let c1 = Uuid::new_v4();
        let p1 = Uuid::new_v4();
        session.apply_command(GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: c1,
            role: Role::Human,
            name: bot_name.clone(),
            player_id: Some(p1),
        });

        assert_eq!(session.state.players.len(), 2);
        assert!(session.state.players.iter().any(|p| p.id == bot_id));
        assert!(session.state.players.iter().any(|p| p.id == p1));
    }
}

#[cfg(test)]
mod side_call_tests {
    use super::*;
    use crate::protocol::{GameEvent, GameMode};
    use crate::rules::RuleSet;
    use crate::sim::MatchConfig;

    /// A connection and the fighter it drives.
    type Seat = (Uuid, Uuid);

    fn is_side_call(message: &ServerMessage) -> bool {
        matches!(
            message,
            ServerMessage::Event(GameEvent::Speak { team: Some(_), .. })
        )
    }

    #[test]
    fn a_side_call_reaches_its_side_and_the_booth_and_never_the_other_side() {
        let mut session = GameSession::with_map(MapKind::Sector9, false);
        session.min_bots = 0;
        session.state.apply_config(crate::sim::MatchConfig {
            rules: RuleSet::new(GameMode::Ctf, &[], false).unwrap(),
            capture_limit: Some(3),
            ..MatchConfig::default()
        });
        let clients: Vec<(Uuid, Uuid)> = (1..=4)
            .map(|n| (Uuid::from_u128(100 + n), Uuid::from_u128(n)))
            .collect();
        for (n, (client, player)) in clients.iter().enumerate() {
            session.apply_command(GameCommand::Connected {
                body: protocol::BodyKind::Human,
                id: *client,
                role: if n % 2 == 0 { Role::Human } else { Role::Agent },
                name: format!("Side{n}"),
                player_id: Some(*player),
            });
        }
        let watcher = Uuid::from_u128(900);
        session.apply_command(GameCommand::Connected {
            body: protocol::BodyKind::Human,
            id: watcher,
            role: Role::Spectator,
            name: "Booth".into(),
            player_id: None,
        });
        session.state.start_round();
        let team_of = |session: &GameSession, player: Uuid| {
            session
                .state
                .players
                .iter()
                .find(|p| p.id == player)
                .and_then(|p| p.team)
                .expect("a ctf fighter has a side")
        };
        let speaker = clients[0].1;
        let side = team_of(&session, speaker);
        let (own, other): (Vec<Seat>, Vec<Seat>) = clients
            .iter()
            .copied()
            .partition(|(_, player)| team_of(&session, *player) == side);
        assert!(own.len() >= 2 && !other.is_empty(), "{own:?} {other:?}");
        // An own-side fighter waiting to respawn still hears its side.
        let dead = own[1].1;
        let player = session
            .state
            .players
            .iter_mut()
            .find(|p| p.id == dead)
            .unwrap();
        player.hp = 0;
        player.respawn_timer = Some(100);
        let _ = session.tick_messages(0.05);
        let _ = session.take_unicasts();

        assert_eq!(
            session
                .state
                .try_speak_to_side(speaker, "i have the flag. walk me home", side),
            SpeakOutcome::Sent
        );
        let shared = session.tick_messages(0.05);
        assert!(
            !shared.iter().any(is_side_call),
            "a side call never enters the shared broadcast"
        );
        let mut heard: Vec<Uuid> = session
            .take_unicasts()
            .into_iter()
            .filter(|(_, message)| is_side_call(message))
            .map(|(recipient, _)| match recipient {
                Recipient::Client(id) => id,
                Recipient::Player(id) => panic!("a side call addresses a connection, got {id}"),
            })
            .collect();
        heard.sort_unstable();
        let mut expected: Vec<Uuid> = own.iter().map(|(client, _)| *client).collect();
        expected.push(watcher);
        expected.sort_unstable();
        assert_eq!(heard, expected, "own side, dead or alive, and the booth");
        for (client, _) in &other {
            assert!(!heard.contains(client), "the other side heard {client}");
        }

        // A room-wide line is still one shared broadcast.
        let (_, listener) = other[0];
        assert_eq!(session.state.try_speak(listener, "gg"), SpeakOutcome::Sent);
        let shared = session.tick_messages(0.05);
        assert!(shared.iter().any(|message| matches!(
            message,
            ServerMessage::Event(GameEvent::Speak { team: None, .. })
        )));
    }
}
