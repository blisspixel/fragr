//! Capture, contest and ticket arithmetic on the ordinary simulation tick.
use super::{BotController, BotIntent, GameState, Player, RoundState, Standing, PLAYER_FLOOR_Y};
use crate::protocol::{CapturePoint, ConquestState, GameMode, Team, TeamScores};

pub(super) mod coordination;
#[cfg(test)]
mod coordination_tests;
mod driving;

pub(crate) const CAPTURE_TICKS: u16 = 160;
const START_TICKETS: u32 = 200;
pub(crate) const POINTS: [(&str, [f32; 3]); 5] = [
    ("harbour", [-105.0, 3.0, 65.0]),
    ("village", [-100.0, 3.0, -35.0]),
    ("airfield", [0.0, 3.0, -70.0]),
    ("server_halls", [100.0, 3.0, -35.0]),
    ("lighthouse", [105.0, 3.0, 65.0]),
];

/// A point's side counts present this tick and the fighters standing on it.
type Presence = ([u16; 2], Vec<(uuid::Uuid, Team)>);

pub(super) fn initial() -> ConquestState {
    ConquestState {
        tickets: TeamScores {
            union: START_TICKETS,
            coalition: START_TICKETS,
        },
        initial_tickets: START_TICKETS,
        capture_ticks: CAPTURE_TICKS,
        points: POINTS
            .iter()
            .map(|(id, position)| CapturePoint {
                id: (*id).into(),
                position: *position,
                radius: 8.0,
                owner: None,
                capturing: None,
                progress: 0,
                contested: false,
            })
            .collect(),
    }
}

fn debit(tickets: &mut TeamScores, team: Team, count: u32) {
    let value = match team {
        Team::Union => &mut tickets.union,
        Team::Coalition => &mut tickets.coalition,
    };
    *value = value.saturating_sub(count);
}

/// Maximum squad multiplier for uncontested Conquest captures.
pub(crate) const MAX_SQUAD_CAPTURE_SPEED: u16 = 3;

fn advance(point: &mut CapturePoint, presence: [u16; 2]) {
    point.contested = presence[0] > 0 && presence[1] > 0;
    if point.contested {
        return;
    }
    let (side, step) = match presence {
        [u, 0] if u > 0 => (Some(Team::Union), u.min(MAX_SQUAD_CAPTURE_SPEED)),
        [0, c] if c > 0 => (Some(Team::Coalition), c.min(MAX_SQUAD_CAPTURE_SPEED)),
        _ => (None, 0),
    };
    if side.is_none() || side == point.owner {
        point.progress = point.progress.saturating_sub(1);
        if point.progress == 0 {
            point.capturing = None;
        }
        return;
    }
    if point.capturing != side {
        if point.progress > 0 {
            point.progress = point.progress.saturating_sub(step);
            if point.progress == 0 {
                point.capturing = None;
            }
            return;
        }
        point.capturing = side;
    }
    point.progress = point.progress.saturating_add(step).min(CAPTURE_TICKS);
    if point.progress >= CAPTURE_TICKS {
        point.owner = if point.owner.is_some() { None } else { side };
        point.progress = 0;
        point.capturing = None;
    }
}

impl GameState {
    pub(super) fn reset_conquest(&mut self) {
        self.conquest_orders = coordination::Orders::default();
        self.conquest =
            (self.config.rules.mode() == GameMode::Conquest && self.map.id() == 7).then(initial);
    }

    pub(super) fn conquest_death(&mut self, team: Option<Team>) {
        if self.round_state != RoundState::Active {
            return;
        }
        if let (Some(state), Some(team)) = (&mut self.conquest, team) {
            debit(&mut state.tickets, team, 1);
        }
        self.call_bleed();
    }

    /// The Host calls each side's fall under the bleed line once a round.
    fn call_bleed(&mut self) {
        let Some(tickets) = self.conquest.as_ref().map(|state| state.tickets) else {
            return;
        };
        for team in Team::ALL {
            let left = tickets.get(team);
            if left > 0
                && left < crate::protocol::CONQUEST_BLEED_TICKETS
                && !self.reactions.tickets_low[team.index()]
            {
                // A call held back by the Host's spacing is made later.
                self.reactions.tickets_low[team.index()] = self.react(
                    crate::protocol::HostReactionKind::TicketsLow,
                    None,
                    None,
                    Some(team),
                );
            }
        }
    }

    pub(super) fn tick_conquest(&mut self) {
        if self.round_state != RoundState::Active {
            return;
        }
        // Each point's sides present, and who stood there for the credit.
        let presence: Vec<Presence> = self
            .conquest
            .as_ref()
            .map(|state| {
                state
                    .points
                    .iter()
                    .map(|point| {
                        let mut sides = [0_u16; 2];
                        let mut standing = Vec::new();
                        for player in &self.players {
                            if !self.contact_eligible(player)
                                || !player.contestant()
                                || player.role == crate::protocol::Role::Spectator
                            {
                                continue;
                            }
                            if let Some(team) = player.team {
                                if (player.y - PLAYER_FLOOR_Y - point.position[1]).abs() <= 3.0
                                    && (player.x - point.position[0])
                                        .hypot(player.z - point.position[2])
                                        <= point.radius
                                {
                                    sides[team.index()] = sides[team.index()].saturating_add(1);
                                    standing.push((player.id, team));
                                }
                            }
                        }
                        (sides, standing)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(state) = &mut self.conquest else {
            return;
        };
        let mut credited = Vec::new();
        for (point, (sides, standing)) in state.points.iter_mut().zip(presence) {
            let before = point.owner;
            advance(point, sides);
            // A point falling to a side credits each of its fighters on it;
            // neutralising an enemy point is half the work and no capture.
            if let Some(owner) = point.owner.filter(|owner| before != Some(*owner)) {
                credited.extend(standing.into_iter().filter(|(_, team)| *team == owner));
            }
        }
        for (id, _) in credited {
            self.credit_objective(id, super::tally::Credit::Capture);
        }
        let Some(state) = &mut self.conquest else {
            return;
        };
        if self.round_ticks.is_multiple_of(20) {
            for team in Team::ALL {
                let held = state
                    .points
                    .iter()
                    .filter(|point| point.owner == Some(team))
                    .count() as u32;
                debit(&mut state.tickets, team.other(), held.saturating_sub(2));
            }
        }
        let over = state.tickets.union == 0 || state.tickets.coalition == 0;
        if !over {
            self.call_bleed();
        }
        let Some(state) = &self.conquest else {
            return;
        };
        if state.tickets.union == 0 || state.tickets.coalition == 0 {
            let winner = state.tickets.leader();
            self.finish_round("Tickets exhausted".into(), Some(Standing::Side(winner)));
        }
    }
}

impl BotController {
    pub(super) fn conquest_intent(&self, state: &GameState, bot: &Player) -> BotIntent {
        let (Some(team), Some(conquest)) = (bot.team, &state.conquest) else {
            return BotIntent::default();
        };
        if !state.contact_eligible(bot) || bot.role == crate::protocol::Role::Spectator {
            return BotIntent::default();
        }
        let Some(point) = state.conquest_orders.point(bot.id, conquest).or_else(|| {
            // Standalone BotController::update callers have no Session pass.
            // Keep their ordinary movement useful without a second global plan.
            conquest
                .points
                .iter()
                .enumerate()
                .min_by(|(a, left), (b, right)| {
                    let priority = |p: &CapturePoint| {
                        (p.owner == Some(team)
                            && (p.contested || p.capturing == Some(team.other())))
                            as u8
                            * 2
                            + (p.owner != Some(team)) as u8
                    };
                    priority(right).cmp(&priority(left)).then_with(|| {
                        let distance =
                            |p: &CapturePoint| (bot.x - p.position[0]).hypot(bot.z - p.position[2]);
                        distance(left).total_cmp(&distance(right)).then(a.cmp(b))
                    })
                })
                .map(|(_, point)| point)
        }) else {
            return BotIntent::default();
        };
        if let Some((index, seat)) = state.vehicle_seat(bot.id) {
            let drive = state.conquest_orders.drives.get(&bot.id);
            return self.drive_intent(state, index, seat, point, drive);
        }
        // A long way to go and an empty jeep close by: take it, unless a
        // fight is already in view. Otherwise hop into an open gunner seat on
        // a nearby friendly-driven jeep (including human-driven jeeps).
        if self.sensed_enemy(state, bot, f32::MAX).is_none() {
            if let Some(index) = self.jeep_for(state, bot, point.position) {
                return self.board_intent(state, bot, index);
            }
        }
        if self.sensed_enemy(state, bot, 12.0).is_none() {
            if let Some(index) = self.gunner_jeep_for(state, bot) {
                return self.board_gunner_intent(state, bot, index);
            }
        }
        let feet = point.position;
        let near = (bot.x - feet[0]).hypot(bot.z - feet[2]) < point.radius * 0.6
            && (bot.y - PLAYER_FLOOR_Y - feet[1]).abs() <= 3.0;
        let mut action = super::face_flag_goal(bot, feet);
        action.forward = !near;
        if let Some(combat) = self.sensed_objective_aim(state, bot) {
            action.yaw = combat.yaw;
            action.pitch = combat.pitch;
            action.weapon_swap = combat.weapon_swap;
            action.turn_left = false;
            action.turn_right = false;
            action.fire = combat.fire;
        }
        BotIntent {
            action,
            goal: (!near).then_some(crate::navigation::NavigationGoal {
                feet,
                combat: false,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_contest_neutralize_and_decay() {
        let mut point = initial().points.remove(0);
        for _ in 0..80 {
            advance(&mut point, [1, 0]);
        }
        advance(&mut point, [1, 1]);
        assert_eq!(point.progress, 80);
        assert!(point.contested);
        for _ in 0..80 {
            advance(&mut point, [1, 0]);
        }
        assert_eq!(point.owner, Some(Team::Union));
        for _ in 0..160 {
            advance(&mut point, [0, 1]);
        }
        assert_eq!(point.owner, None);
        for _ in 0..159 {
            advance(&mut point, [0, 1]);
        }
        assert_eq!(point.owner, None);
        advance(&mut point, [0, 0]);
        assert_eq!(point.progress, 158);
        advance(&mut point, [1, 0]);
        assert_eq!(point.progress, 157, "switching side unwinds existing work");
        for _ in 0..157 {
            advance(&mut point, [0, 0]);
        }
        assert_eq!(point.capturing, None);
    }

    #[test]
    fn squad_size_scales_capture_speed_up_to_three_fighters() {
        let mut point = initial().points.remove(0);
        // Two Union fighters cap at 2 ticks/tick (80 ticks total).
        for _ in 0..79 {
            advance(&mut point, [2, 0]);
        }
        assert_eq!(point.owner, None);
        assert_eq!(point.progress, 158);
        advance(&mut point, [2, 0]);
        assert_eq!(point.owner, Some(Team::Union));
        assert_eq!(point.progress, 0);

        // Five Coalition fighters are capped at MAX_SQUAD_CAPTURE_SPEED (3/tick).
        advance(&mut point, [0, 5]);
        assert_eq!(point.progress, MAX_SQUAD_CAPTURE_SPEED);
        for _ in 0..53 {
            advance(&mut point, [0, 5]);
        }
        assert_eq!(point.owner, None, "neutralized in ceil(160/3)=54 ticks");
    }

    #[test]
    fn frontline_conquest_flag_adds_forward_spawn_candidates_when_uncontested() {
        let mut state = game();
        let ally = uuid::Uuid::from_u128(10);
        let foe = uuid::Uuid::from_u128(11);
        state.add_player(ally, "Union".into(), crate::protocol::Role::Human);
        state.add_player(foe, "Coalition".into(), crate::protocol::Role::Human);
        state.players[0].team = Some(Team::Union);
        state.players[1].team = Some(Team::Coalition);
        // Place the Coalition foe near Union's coastal bays on the west so the
        // safe scorer prefers Union's owned uncontested Airfield flag at (0, -70).
        state.players[1].x = -120.0;
        state.players[1].z = 0.0;
        state.players[1].y = PLAYER_FLOOR_Y + 3.0;
        state.conquest.as_mut().unwrap().points[2].owner = Some(Team::Union);
        let spawn = state
            .select_spawn(ally, Some(Team::Union), None)
            .expect("frontline spawn");
        let dist_to_airfield = (spawn.0 - POINTS[2].1[0]).hypot(spawn.1 - POINTS[2].1[2]);
        assert!(
            dist_to_airfield <= 12.0,
            "expected frontline spawn near owned Airfield, got {spawn:?}"
        );
    }

    #[test]
    fn ticket_debits_saturate() {
        let mut tickets = TeamScores {
            union: 1,
            coalition: 0,
        };
        debit(&mut tickets, Team::Union, 3);
        debit(&mut tickets, Team::Coalition, 1);
        assert_eq!(tickets, TeamScores::default());
    }

    fn game() -> GameState {
        let mut state = GameState::new();
        state.map = crate::maps::RuntimeMap::BuiltIn(super::super::MapKind::HoldfastAtoll);
        state.apply_config(super::super::MatchConfig {
            rules: crate::rules::RuleSet::new(GameMode::Conquest, &[], false).unwrap(),
            frag_limit: None,
            time_limit_ticks: None,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            ..Default::default()
        });
        state.round_state = RoundState::Active;
        state.round_ticks = 1;
        state
    }

    #[test]
    fn live_presence_excludes_dead_parked_and_spectators() {
        let mut state = game();
        let id = uuid::Uuid::from_u128(1);
        state.add_player(id, "capturer".into(), crate::protocol::Role::Human);
        let player = &mut state.players[0];
        player.team = Some(Team::Union);
        player.x = POINTS[0].1[0];
        player.z = POINTS[0].1[2];
        player.y = PLAYER_FLOOR_Y + POINTS[0].1[1];
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().points[0].progress, 1);
        state.players[0].detached = true;
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().points[0].progress, 0);
        state.players[0].detached = false;
        state.players[0].hp = 0;
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().points[0].progress, 0);
        state.players[0].hp = 100;
        state.players[0].role = crate::protocol::Role::Spectator;
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().points[0].progress, 0);
    }

    #[test]
    fn a_point_falling_to_a_side_credits_its_fighters_on_it() {
        let mut state = game();
        let union = uuid::Uuid::from_u128(1);
        let away = uuid::Uuid::from_u128(2);
        let enemy = uuid::Uuid::from_u128(3);
        for (id, name) in [(union, "holder"), (away, "away"), (enemy, "enemy")] {
            state.add_player(id, name.into(), crate::protocol::Role::Human);
        }
        let feet = POINTS[0].1;
        for (index, team, x) in [
            (0, Team::Union, feet[0]),
            (1, Team::Union, feet[0] + 40.0),
            (2, Team::Coalition, feet[0] + 40.0),
        ] {
            let player = &mut state.players[index];
            player.team = Some(team);
            player.x = x;
            player.z = feet[2];
            player.y = PLAYER_FLOOR_Y + feet[1];
        }
        for _ in 0..CAPTURE_TICKS - 1 {
            state.tick_conquest();
        }
        assert_eq!(state.objective_tally(union), None, "not before it falls");
        state.tick_conquest();
        assert_eq!(
            state.conquest.as_ref().unwrap().points[0].owner,
            Some(Team::Union)
        );
        assert_eq!(state.objective_tally(union).map(|t| t.captures), Some(1));
        assert_eq!(
            state.objective_tally(away),
            None,
            "a teammate off the point earns nothing"
        );
        // Holding it earns nothing more; the enemy neutralising it is no capture.
        state.players[2].x = feet[0];
        state.players[0].x = feet[0] + 40.0;
        for _ in 0..CAPTURE_TICKS + 5 {
            state.tick_conquest();
        }
        assert_eq!(state.conquest.as_ref().unwrap().points[0].owner, None);
        assert_eq!(state.objective_tally(union).map(|t| t.captures), Some(1));
        assert_eq!(state.objective_tally(enemy), None);
    }

    #[test]
    fn the_host_calls_each_side_under_the_bleed_line_once_a_round() {
        use crate::protocol::{GameEvent, HostReactionKind, CONQUEST_BLEED_TICKETS};
        let calls = |state: &mut GameState| -> Vec<Option<Team>> {
            state
                .take_events()
                .into_iter()
                .filter_map(|event| match event {
                    GameEvent::HostReaction {
                        kind: HostReactionKind::TicketsLow,
                        team,
                        big,
                        ..
                    } => {
                        assert!(big, "the bleed is a voiced slot");
                        Some(team)
                    }
                    _ => None,
                })
                .collect()
        };
        let mut state = game();
        state.conquest.as_mut().unwrap().tickets.union = CONQUEST_BLEED_TICKETS;
        state.take_events();
        state.tick_conquest();
        assert!(calls(&mut state).is_empty(), "at the line is not under it");
        state.conquest_death(Some(Team::Union));
        assert_eq!(calls(&mut state), [Some(Team::Union)]);
        state.conquest_death(Some(Team::Union));
        state.tick_conquest();
        assert!(calls(&mut state).is_empty(), "once a round");
        // The other side's fall is its own call, through the bleed.
        state.conquest.as_mut().unwrap().tickets.coalition = CONQUEST_BLEED_TICKETS - 1;
        state.tick_conquest();
        assert!(calls(&mut state).is_empty(), "held by the Host's spacing");
        state.reactions.last_big_tick = None;
        state.tick_conquest();
        assert_eq!(calls(&mut state), [Some(Team::Coalition)], "said later");
    }

    #[test]
    fn majority_bleeds_once_per_second_and_reset_clears_facts() {
        let mut state = game();
        for point in state.conquest.as_mut().unwrap().points.iter_mut().take(4) {
            point.owner = Some(Team::Coalition);
        }
        state.round_ticks = 19;
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().tickets.union, 200);
        state.round_ticks = 20;
        state.tick_conquest();
        assert_eq!(state.conquest.as_ref().unwrap().tickets.union, 198);
        state.conquest_death(Some(Team::Coalition));
        assert_eq!(state.conquest.as_ref().unwrap().tickets.coalition, 199);
        state.reset_conquest();
        assert_eq!(state.conquest.as_ref().unwrap(), &initial());
        state.config.rules = crate::rules::RuleSet::default();
        state.reset_conquest();
        assert!(state.conquest.is_none());
    }

    #[test]
    fn ticket_exhaustion_and_simultaneous_zero_have_exact_results() {
        for (union, coalition, expected) in [
            (0, 1, Some(Team::Coalition)),
            (1, 0, Some(Team::Union)),
            (0, 0, None),
        ] {
            let mut state = game();
            state.conquest.as_mut().unwrap().tickets = TeamScores { union, coalition };
            state.tick_conquest();
            assert_eq!(state.round_state, RoundState::Ended);
            assert!(state.events.iter().any(|event| matches!(event, crate::protocol::GameEvent::RoundEnd { winning_team, .. } if *winning_team == expected)));
            let retained = state.snapshot().conquest.unwrap();
            assert_eq!(retained.tickets, TeamScores { union, coalition });
        }
    }

    #[test]
    fn holdfast_sites_spawns_and_jeeps_have_connected_ground() {
        let map = super::super::MapKind::HoldfastAtoll;
        assert!(
            crate::maps::validate(map).is_empty(),
            "{:?}",
            crate::maps::validate(map)
        );
        let arena = crate::maps::arena(map);
        let navigation = crate::navigation::Navigation::shared(arena.clone()).unwrap();
        for (_, feet) in POINTS {
            assert!(!arena.blocked_at(feet[0], feet[2], feet[1] + crate::movement::STEP_UP));
            assert_eq!(
                arena.support_height(feet[0], feet[2], feet[1] + crate::movement::STEP_UP),
                feet[1]
            );
            // Actual route queries are bounded by the shared controller.
            assert_eq!(
                navigation
                    .route([0.0, 3.0, 0.0], feet, crate::navigation::SEARCH_LIMIT)
                    .status,
                crate::navigation::RouteStatus::Complete
            );
        }
    }
}
