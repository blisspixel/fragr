//! Rule sets: team deathmatch, the GoldenEye-style mutators, lives and the
//! Host's reactions, each as a seeded rule on the authoritative sim.
use crate::maps::AuthoredMap;
use crate::protocol::{
    Action, GameEvent, GameMode, HostReactionKind, LookAt, Mutator, Role, ServerMessage, Team,
    WeaponType,
};
use crate::rules::RuleSet;
use crate::session::GameSession;
use crate::sim::{GameState, MapKind, MatchConfig, RoundState, PLAYER_FLOOR_Y};
use uuid::Uuid;

fn rules(mode: GameMode, mutators: &[Mutator]) -> RuleSet {
    RuleSet::new(mode, mutators, false).unwrap()
}

fn config(rules: RuleSet) -> MatchConfig {
    MatchConfig {
        frag_limit: Some(rules.default_frag_limit()),
        time_limit_ticks: Some(20 * 120),
        boss_spawn_ticks: None,
        compliance_ping_ticks: None,
        rules,
        ..MatchConfig::default()
    }
}

/// A flat, open 32 metre room: every fight here is a clear line.
fn range(rules: RuleSet) -> GameState {
    let json = serde_json::json!({
        "version":1,"map_id":1005,"name":"Rules range","half_extent":16,"ground":"concrete",
        "equipment":"full_arsenal","solids":[],
        "spawns":[
            {"id":"west","feet":[-10,0,0],"yaw":0},
            {"id":"east","feet":[10,0,0],"yaw":0},
            {"id":"north","feet":[0,0,-10],"yaw":0},
            {"id":"south","feet":[0,0,10],"yaw":0}
        ],
        "landmarks":[{"id":"middle","feet":[0,0,0]}]
    });
    let mut state = GameState::with_authored_map(
        AuthoredMap::read(serde_json::to_vec(&json).unwrap().as_slice()).unwrap(),
    );
    state.seed(11);
    state.apply_config(config(rules));
    state
}

fn arena(map: MapKind, rules: RuleSet) -> GameState {
    let mut state = GameState::with_map(map, false);
    state.seed(11);
    state.apply_config(config(rules));
    state
}

#[test]
fn sector9_sabotage_broadcast_names_the_running_match() {
    let mut state = arena(MapKind::Sector9, rules(GameMode::Sabotage, &[]));
    state.start_round();
    let snap = state.snapshot();
    assert_eq!(snap.playlist, MapKind::Sector9.name());
    assert!(snap.host_line.contains("SECTOR 9") && snap.host_line.contains("SABOTAGE"));
    assert!(!snap.host_line.contains("LARAK LOT"));
    assert!(state.events.iter().any(|event| matches!(event, GameEvent::RoundStart { playlist, .. } if playlist == MapKind::Sector9.name())));
}

fn join(state: &mut GameState, n: u128, role: Role) -> Uuid {
    let id = Uuid::from_u128(n);
    state.add_player(id, format!("F{n}"), role);
    id
}

fn player(state: &GameState, id: Uuid) -> &crate::sim::Player {
    state.players.iter().find(|p| p.id == id).unwrap()
}

fn place(state: &mut GameState, id: Uuid, x: f32, z: f32) {
    let p = state.players.iter_mut().find(|p| p.id == id).unwrap();
    p.x = x;
    p.z = z;
    p.y = PLAYER_FLOOR_Y;
    p.vy = 0.0;
}

/// Put the pair four metres apart and fire until the shooter lands a shot.
/// Returns the damage the shot dealt.
fn shoot(state: &mut GameState, shooter: Uuid, target: Uuid) -> i32 {
    state.spawn_shields.clear();
    place(state, shooter, 0.0, 0.0);
    place(state, target, 4.0, 0.0);
    for _ in 0..60 {
        state.set_action(
            shooter,
            Action {
                fire: true,
                look_at: Some(LookAt {
                    player_id: Some(target),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        state.tick(0.05);
        if let Some(shot) = state
            .shot_results
            .iter()
            .find(|shot| shot.shooter_id == shooter && shot.target_id == Some(target))
        {
            let damage = shot.damage;
            state.set_action(shooter, Action::default());
            return damage;
        }
    }
    panic!("the shooter never hit");
}

/// One hit is lethal: the victim is set to one point of health first.
fn kill(state: &mut GameState, shooter: Uuid, victim: Uuid) {
    {
        let p = state.players.iter_mut().find(|p| p.id == victim).unwrap();
        p.hp = 1;
        p.armor = 0;
    }
    shoot(state, shooter, victim);
    assert!(player(state, victim).hp <= 0, "the victim should be down");
}

fn events(state: &mut GameState) -> Vec<GameEvent> {
    state.take_events()
}

fn reactions(events: &[GameEvent]) -> Vec<HostReactionKind> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::HostReaction { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

/// Let respawn timers run out without anyone shooting.
fn wait(state: &mut GameState, ticks: u32) {
    for _ in 0..ticks {
        state.tick(0.05);
    }
}

fn ctf() -> GameState {
    let mut state = arena(MapKind::Sector9, rules(GameMode::Ctf, &[]));
    state.config.frag_limit = None;
    state.config.capture_limit = Some(3);
    state.config.time_limit_ticks = Some(20 * 180);
    state
}

#[test]
fn ctf_four_rule_bots_finish_a_scored_round_on_seed_42() {
    let (captures, frags, drops, ended, visible_drop_ticks) = ctf_bot_round(42);
    assert_eq!(
        captures, 1,
        "four bots should finish a CTF objective round; frags={frags}, drops={drops}"
    );
    assert!(ended);
    assert!(
        frags > 0 && drops > 0,
        "a defender should cause a combat drop"
    );
    assert!(
        visible_drop_ticks >= 10,
        "the drop should reach snapshots for the touch window"
    );
}

fn ctf_bot_round(seed: u64) -> (usize, usize, usize, bool, usize) {
    ctf_bot_round_with_order(seed, None)
}

fn ctf_bot_round_with_order(
    seed: u64,
    order: Option<[u128; 4]>,
) -> (usize, usize, usize, bool, usize) {
    let mut session = ctf_bot_session(seed, order);
    ctf_bot_run(&mut session)
}

fn ctf_bot_session(seed: u64, order: Option<[u128; 4]>) -> GameSession {
    let mut session = GameSession::with_map(MapKind::Sector9, false);
    // The gameplay seed alone does not fix UUID-keyed contact projection order.
    session.state.use_replay_ids();
    session.state.seed(seed);
    let mut match_config = config(rules(GameMode::Ctf, &[]));
    match_config.frag_limit = None;
    match_config.capture_limit = Some(1);
    session.state.apply_config(match_config);
    if let Some(ids) = order {
        let allocated: [Uuid; 4] = std::array::from_fn(|_| session.state.new_entity_id());
        // Assign identity before admission, retaining the production roster,
        // body selection, team assignment and ordinary controller path.
        let mut names = Vec::new();
        for (slot, id) in ids.into_iter().enumerate() {
            let taken: Vec<&str> = names.iter().map(String::as_str).collect();
            let (fighter, name) = crate::roster::pick(
                slot,
                session.state.joining_team(),
                session.state.rng_state,
                &taken,
            );
            let id = allocated[usize::try_from(id).unwrap() - 1];
            session
                .state
                .add_player_with_body(id, name.clone(), Role::Agent, fighter.body);
            let controller = crate::sim::BotController::new(id, fighter.behavior);
            session.bots.push(controller.clone());
            session.state.bots.push(controller);
            names.push(name);
        }
        session.set_min_bots(4);
        session.state.set_roster_host_line_from_names(&names);
    } else {
        session.spawn_bots(4);
    }
    session
}

fn ctf_bot_run(session: &mut GameSession) -> (usize, usize, usize, bool, usize) {
    let mut captures = 0;
    let mut frags = 0;
    let mut drops = 0;
    let mut visible_drop_ticks = 0;
    let mut history = Vec::new();
    let mut flag_events = Vec::new();
    for index in 0..20 * 120 {
        for message in session.tick_messages(0.05) {
            if matches!(&message, ServerMessage::Event(GameEvent::Flag { .. }))
                && flag_events.len() < 64
            {
                flag_events.push(serde_json::json!({
                    "tick": session.state.tick, "message": message,
                }));
            }
            match message {
                ServerMessage::Event(GameEvent::Flag {
                    kind: crate::protocol::FlagEventKind::Captured,
                    ..
                }) => captures += 1,
                ServerMessage::Event(GameEvent::Flag {
                    kind: crate::protocol::FlagEventKind::Dropped,
                    ..
                }) => drops += 1,
                ServerMessage::Event(GameEvent::Frag { .. }) => frags += 1,
                _ => {}
            }
        }
        if session.state.snapshot().flags.is_some_and(|flags| {
            flags
                .iter()
                .any(|flag| flag.status == crate::protocol::FlagStatus::Dropped)
        }) {
            visible_drop_ticks += 1;
        }
        if session.state.round_state == RoundState::Ended {
            break;
        }
        if index % 100 == 0 || (index >= 20 * 120 - 100 && index % 10 == 0) {
            history.push(serde_json::json!({
                "tick": session.state.tick,
                "flags": session.state.snapshot().flags,
                "players": session.state.players.iter().map(|p| serde_json::json!({
                    "id": p.id, "name": p.name, "feet": [p.x, p.y - PLAYER_FLOOR_Y, p.z],
                    "hp": p.hp, "vy": p.vy, "team": p.team, "action": p.pending_action,
                })).collect::<Vec<_>>(),
            }));
        }
    }
    if session.state.round_state != RoundState::Ended {
        eprintln!("CTF timeout samples={}", serde_json::Value::Array(history));
        eprintln!(
            "CTF timeout flag events={}",
            serde_json::Value::Array(flag_events)
        );
    }
    (
        captures,
        frags,
        drops,
        session.state.round_state == RoundState::Ended,
        visible_drop_ticks,
    )
}

#[test]
fn ctf_rule_bot_seed_survey() {
    let mut canonical = Vec::new();
    let mut summaries = Vec::new();
    for (label, order) in [
        ("canonical", None),
        ("reverse", Some([4, 3, 2, 1])),
        ("within-side", Some([3, 4, 1, 2])),
        ("side-swap", Some([2, 1, 4, 3])),
    ] {
        let mut fixture = ctf_bot_session(42, order);
        let next = fixture.state.new_entity_id();
        assert_eq!(next, Uuid::from_u128(5), "order={label}: allocator parity");
        assert!(
            fixture.state.players.iter().all(|player| player.id != next),
            "order={label}: next entity must not alias a participant"
        );
        let mut completed = 0;
        let mut visible_combat_drops = 0;
        let mut outcomes = Vec::new();
        for seed in 40..56 {
            let outcome = ctf_bot_round_with_order(seed, order);
            eprintln!("CTF order={label}, seed={seed}, outcome={outcome:?}");
            let (captures, frags, drops, ended, visible_drop_ticks) = outcome;
            if captures == 1 && ended {
                completed += 1;
            }
            if frags > 0 && drops > 0 && visible_drop_ticks >= 10 {
                visible_combat_drops += 1;
            }
            outcomes.push(outcome);
        }
        if order.is_none() {
            canonical = outcomes.clone();
        }
        eprintln!("CTF order={label}: completed={completed}/16, visible combat drops={visible_combat_drops}/16");
        summaries.push((label, completed, visible_combat_drops, outcomes));
    }
    for (offset, expected) in canonical.into_iter().enumerate() {
        let seed = 40 + offset as u64;
        let repeated = ctf_bot_round(seed);
        assert_eq!(
            repeated, expected,
            "identical canonical CTF inputs must replay exactly, seed={seed}"
        );
    }
    for (label, completed, visible_combat_drops, outcomes) in summaries {
        assert!(
            completed >= 14,
            "CTF order={label} completed only {completed}/16 seeded rounds: {outcomes:?}"
        );
        assert!(
            visible_combat_drops >= 8,
            "CTF order={label}: only {visible_combat_drops}/16 rounds showed a combat drop: {outcomes:?}"
        );
    }
}

#[test]
fn ctf_rule_bot_roster_has_one_defender_per_side() {
    let mut session = GameSession::with_map(MapKind::Sector9, false);
    session
        .state
        .apply_config(config(rules(GameMode::Ctf, &[])));
    session.spawn_bots(12);
    session.state.start_round();
    // Armoured, so the armour by the hub is no step off anybody's route.
    for player in &mut session.state.players {
        player.armor = 100;
    }
    let flags = session.state.snapshot().flags.unwrap();
    let mut defenders = [0; 2];
    let mut attackers = [0; 2];
    for bot in &session.bots {
        let team = player(&session.state, bot.player_id).team.unwrap();
        let destination = bot.intent(&session.state).goal.unwrap().feet;
        if destination == flags[team.index()].stand {
            defenders[team.index()] += 1;
        } else {
            assert_eq!(destination, flags[team.other().index()].stand);
            attackers[team.index()] += 1;
        }
    }
    assert_eq!(defenders, [1, 1]);
    assert_eq!(attackers, [5, 5]);
}

fn ctf_bots(count: usize) -> GameSession {
    let mut session = GameSession::with_map(MapKind::Sector9, false);
    let mut match_config = config(rules(GameMode::Ctf, &[]));
    match_config.frag_limit = None;
    match_config.capture_limit = Some(3);
    match_config.time_limit_ticks = Some(20 * 180);
    session.state.apply_config(match_config);
    session.spawn_bots(count);
    session.state.start_round();
    // Kitted bodies: the role goals below are the subject. A pad a role
    // takes on the way is its own rule (`ctf_roles_take_pads_inside_their_leash`).
    for player in &mut session.state.players {
        player.armor = 100;
    }
    session
}

#[test]
fn ctf_roles_take_pads_inside_their_leash() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let union_stand = flags[Team::Union.index()].stand;
    let coalition = ids_on(&session, Team::Coalition);
    let armour = session
        .state
        .pickups
        .iter()
        .find(|pad| pad.id == "pad_armor")
        .map(|pad| [pad.x, pad.floor, pad.z])
        .unwrap();
    let runner = coalition[3];
    // A runner just past the hub on its way west, bare: the armour by the
    // hub is a step off its line.
    place(&mut session.state, runner, 8.0, 6.0);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == runner)
        .unwrap()
        .armor = 0;
    assert_eq!(
        goal_feet(&session, runner),
        armour,
        "a bare runner takes armour on the way"
    );
    // Kitted, it keeps its route.
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == runner)
        .unwrap()
        .armor = 80;
    assert_eq!(goal_feet(&session, runner)[0], union_stand[0]);
    // Far from the hub the armour is a detour, not a step: it keeps its route.
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == runner)
        .unwrap()
        .armor = 0;
    place(&mut session.state, runner, 40.0, -30.0);
    assert_eq!(goal_feet(&session, runner)[0], union_stand[0]);

    // The carrier never stops for armour, even beside it.
    let carrier = coalition[1];
    take_flag(&mut session, carrier, union_stand);
    place(&mut session.state, carrier, 2.0, 10.0);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == carrier)
        .unwrap()
        .armor = 0;
    assert_eq!(
        goal_feet(&session, carrier)[0],
        70.0,
        "the flag goes home first"
    );

    // A hurt defender takes the health behind its own stand; a well one holds.
    let defender = coalition[0];
    let home = flags[Team::Coalition.index()].stand;
    place(&mut session.state, defender, home[0] + 2.0, home[2]);
    assert_eq!(goal_feet(&session, defender), home);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == defender)
        .unwrap()
        .hp = 40;
    let health = session
        .state
        .pickups
        .iter()
        .find(|pad| pad.id == "pad_health_s")
        .map(|pad| [pad.x, pad.floor, pad.z])
        .unwrap();
    assert_eq!(goal_feet(&session, defender), health);
}

#[test]
fn ctf_a_pad_seen_taken_is_not_sought_and_errands_skip_pads() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    let union = ids_on(&session, Team::Union);
    let defender = coalition[0];
    let home = flags[Team::Coalition.index()].stand;
    place(&mut session.state, defender, home[0] + 2.0, home[2]);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == defender)
        .unwrap()
        .hp = 40;
    let index = session
        .state
        .pickups
        .iter()
        .position(|pad| pad.id == "pad_health_s")
        .unwrap();
    let health = &session.state.pickups[index];
    let health = [health.x, health.floor, health.z];
    assert_eq!(goal_feet(&session, defender), health);
    // Somebody took it from under the defender's feet, and it saw it go.
    session.state.spawn_shields.clear();
    session.state.pickups[index].available = false;
    session.state.pickups[index].respawn_timer = Some(300);
    place(&mut session.state, defender, health[0] - 1.5, health[2]);
    let controller = session
        .state
        .bots
        .iter()
        .find(|bot| bot.player_id == defender)
        .unwrap()
        .clone();
    for _ in 0..8 {
        session
            .state
            .update_bot_senses(std::slice::from_ref(&controller));
        session.state.tick += 1;
    }
    assert_eq!(
        goal_feet(&session, defender),
        home,
        "a pad seen empty waits its clock"
    );

    // A bare escort beside its carrier takes the armour a step off its line.
    session.state.pickups[index].available = true;
    session.state.pickups[index].respawn_timer = None;
    let union_stand = flags[Team::Union.index()].stand;
    let carrier = coalition[3];
    let escort = coalition[1];
    take_flag(&mut session, carrier, union_stand);
    let armour = session
        .state
        .pickups
        .iter()
        .find(|pad| pad.id == "pad_armor")
        .map(|pad| [pad.x, pad.floor, pad.z])
        .unwrap();
    let park_escort = |session: &mut GameSession| {
        place(&mut session.state, carrier, 2.0, 10.0);
        place(&mut session.state, escort, -1.0, 12.0);
        session
            .state
            .players
            .iter_mut()
            .find(|p| p.id == escort)
            .unwrap()
            .armor = 0;
    };
    park_escort(&mut session);
    assert_eq!(
        goal_feet(&session, escort),
        armour,
        "with no errand, a bare escort takes the armour beside it"
    );

    // With its own flag stolen nobody on the side stops for a pad.
    take_flag(&mut session, union[0], home);
    place(&mut session.state, union[0], 30.0, 0.0);
    let thief = goal_feet(&session, defender);
    assert!(
        (thief[0] - 30.0).abs() < 0.05,
        "the defender chases, hurt or not"
    );
    park_escort(&mut session);
    assert_ne!(
        goal_feet(&session, escort),
        armour,
        "an escort does not detour for a pad while its own flag is stolen"
    );

    // Nor while its own flag lies out.
    let thief_at = player(&session.state, union[0]);
    let (x, z) = (thief_at.x, thief_at.z);
    assert!(session.state.hit_for_test(defender, union[0], 1000));
    let dropped = session.state.snapshot().flags.unwrap()[Team::Coalition.index()].clone();
    assert!(
        dropped.status == crate::protocol::FlagStatus::Dropped,
        "the stolen flag lies out at ({x}, {z}): {dropped:?}"
    );
    park_escort(&mut session);
    assert_ne!(
        goal_feet(&session, escort),
        armour,
        "an escort does not detour for a pad while its own flag lies out"
    );
}

fn ids_on(session: &GameSession, team: Team) -> Vec<Uuid> {
    session
        .state
        .bots
        .iter()
        .filter(|bot| player(&session.state, bot.player_id).team == Some(team))
        .map(|bot| bot.player_id)
        .collect()
}

fn bot_intent(session: &GameSession, id: Uuid) -> crate::sim::BotIntent {
    session
        .state
        .bots
        .iter()
        .find(|bot| bot.player_id == id)
        .unwrap()
        .intent(&session.state)
}

fn goal_feet(session: &GameSession, id: Uuid) -> [f32; 3] {
    bot_intent(session, id).goal.unwrap().feet
}

fn take_flag(session: &mut GameSession, id: Uuid, stand: [f32; 3]) {
    place(&mut session.state, id, stand[0], stand[2]);
    session.state.tick(0.05);
    assert!(
        session
            .state
            .snapshot()
            .flags
            .unwrap()
            .iter()
            .any(|flag| flag.carrier == Some(id)),
        "the bot should be carrying"
    );
}

#[test]
fn ctf_support_elects_one_escort_while_a_teammate_carries() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    let union = ids_on(&session, Team::Union);
    take_flag(&mut session, coalition[0], flags[Team::Union.index()].stand);
    place(&mut session.state, coalition[0], 15.0, 0.0);

    assert_eq!(goal_feet(&session, coalition[0])[0], 70.0);
    assert!((goal_feet(&session, coalition[2])[0] - 11.0).abs() < 0.05);
    assert_eq!(goal_feet(&session, coalition[1])[0], 70.0);
    for id in &coalition[3..] {
        assert_eq!(goal_feet(&session, *id)[0], -70.0);
    }
    assert!((goal_feet(&session, union[0])[0] - 15.0).abs() < 0.05);
    for id in &union[1..] {
        assert_eq!(goal_feet(&session, *id)[0], 70.0);
    }
    assert_eq!(
        coalition
            .iter()
            .filter(|id| (goal_feet(&session, **id)[0] - 11.0).abs() < 0.05)
            .count(),
        1
    );
}

#[test]
fn ctf_support_yields_a_dead_or_carrying_defender() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    {
        let defender = session
            .state
            .players
            .iter_mut()
            .find(|p| p.id == coalition[0])
            .unwrap();
        defender.respawn_timer = Some(20);
    }
    assert_eq!(
        goal_feet(&session, coalition[1]),
        flags[Team::Coalition.index()].stand
    );
    assert!(bot_intent(&session, coalition[0]).goal.is_none());

    {
        let defender = session
            .state
            .players
            .iter_mut()
            .find(|p| p.id == coalition[0])
            .unwrap();
        defender.respawn_timer = None;
        defender.hp = 0;
    }
    take_flag(&mut session, coalition[1], flags[Team::Union.index()].stand);
    place(&mut session.state, coalition[1], 15.0, 0.0);
    assert!(bot_intent(&session, coalition[0]).goal.is_none());
    assert_eq!(goal_feet(&session, coalition[2])[0], 70.0);
    assert!((goal_feet(&session, coalition[3])[0] - 11.0).abs() < 0.05);
}

#[test]
fn ctf_support_dropped_flag_does_not_empty_the_attack() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let union = ids_on(&session, Team::Union);
    let coalition = ids_on(&session, Team::Coalition);
    take_flag(&mut session, union[0], flags[Team::Coalition.index()].stand);
    place(&mut session.state, union[0], 32.0, 8.0);
    session.state.drop_flag_from(union[0]);
    let dropped = session.state.snapshot().flags.unwrap()[Team::Coalition.index()].position;
    let defender = goal_feet(&session, coalition[0]);
    assert!((defender[0] - dropped[0]).abs() < 0.05);
    assert!((defender[2] - dropped[2]).abs() < 0.05);
    for id in &coalition[1..] {
        assert_eq!(
            goal_feet(&session, *id)[0],
            flags[Team::Union.index()].stand[0]
        );
    }
}

#[test]
fn ctf_support_carrier_goes_home_instead_of_chasing_the_thief() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    let union = ids_on(&session, Team::Union);
    take_flag(&mut session, coalition[0], flags[Team::Union.index()].stand);
    take_flag(&mut session, union[0], flags[Team::Coalition.index()].stand);
    place(&mut session.state, coalition[0], 15.0, 0.0);
    place(&mut session.state, union[0], -15.0, 0.0);
    assert_eq!(goal_feet(&session, coalition[0])[0], 70.0);
    assert!((goal_feet(&session, coalition[1])[0] - -15.0).abs() < 0.05);
    assert!(!bot_intent(&session, coalition[0]).goal.unwrap().combat);
    assert!(!bot_intent(&session, coalition[0]).action.fire);
}

#[test]
fn ctf_support_two_bots_keep_the_shipped_goal() {
    let mut session = ctf_bots(4);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    assert_eq!(coalition.len(), 2);
    take_flag(&mut session, coalition[0], flags[Team::Union.index()].stand);
    place(&mut session.state, coalition[0], 15.0, 0.0);
    assert_eq!(
        goal_feet(&session, coalition[1])[0],
        flags[Team::Coalition.index()].stand[0]
    );
    assert!((goal_feet(&session, coalition[1])[0] - 11.0).abs() > 1.0);
}

#[test]
fn ctf_carrier_defends_against_its_own_flag_thief_only_at_contact_range() {
    let mut session = ctf_bot_session(42, None);
    session.state.start_round();
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    let union = ids_on(&session, Team::Union);
    let carrier = coalition[1];
    let thief = union[1];
    take_flag(&mut session, carrier, flags[Team::Union.index()].stand);
    take_flag(&mut session, thief, flags[Team::Coalition.index()].stand);
    for (id, x) in [(coalition[0], -20.0), (union[0], 20.0)] {
        place(&mut session.state, id, x, 50.0);
    }
    place(&mut session.state, carrier, 0.0, 50.0);
    place(&mut session.state, thief, 1.25, 50.0);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == carrier)
        .unwrap()
        .yaw = 0.0;
    let aimed = bot_intent(&session, carrier);
    assert_eq!(aimed.goal.unwrap().feet, [1.25, 0.0, 50.0]);
    assert!(aimed.goal.unwrap().combat);
    assert!(
        aimed.action.fire,
        "an aimed carrier can defend against its own flag thief"
    );
    session.state.spawn_shields.clear();
    let before = player(&session.state, thief).hp;
    session.state.set_action(carrier, aimed.action);
    session.state.tick(0.05);
    assert!(
        player(&session.state, thief).hp < before,
        "ordinary combat resolves the contact shot"
    );

    place(&mut session.state, carrier, 0.0, 50.0);
    for gap in [1.5, 4.0] {
        place(&mut session.state, thief, gap, 50.0);
        let distant = bot_intent(&session, carrier);
        assert!(!distant.goal.unwrap().combat && !distant.action.fire);
    }
    place(&mut session.state, coalition[0], 1.25, 50.0);
    place(&mut session.state, union[0], -1.25, 50.0);
    let unrelated = bot_intent(&session, carrier);
    assert!(!unrelated.goal.unwrap().combat && !unrelated.action.fire);
    session.state.drop_flag_from(thief);
    let dropped = bot_intent(&session, carrier);
    assert!(!dropped.goal.unwrap().combat && !dropped.action.fire);
}

#[test]
fn ctf_support_escort_contact_does_not_become_a_detour() {
    let mut session = ctf_bots(12);
    let flags = session.state.snapshot().flags.unwrap();
    let coalition = ids_on(&session, Team::Coalition);
    let union = ids_on(&session, Team::Union);
    let runner = coalition[0];
    let escort = coalition[2];
    let attacker = coalition[3];
    let enemy = union[1];
    take_flag(&mut session, runner, flags[Team::Union.index()].stand);

    place(&mut session.state, runner, 10.0, 0.0);
    place(&mut session.state, escort, 12.0, 0.0);
    place(&mut session.state, enemy, 12.0, 20.0);
    let far = bot_intent(&session, escort);
    assert!((far.goal.unwrap().feet[0] - 6.0).abs() < 0.05);
    assert!(!far.goal.unwrap().combat);
    assert!(!far.action.fire);

    place(&mut session.state, runner, 20.0, 0.0);
    place(&mut session.state, escort, 25.29, 0.0);
    place(&mut session.state, enemy, 26.71, 0.0);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == escort)
        .unwrap()
        .yaw = std::f32::consts::PI;
    let open = bot_intent(&session, escort);
    assert!(open.goal.unwrap().combat);
    assert!(!open.action.fire);
    assert!((open.goal.unwrap().feet[0] - 16.0).abs() < 0.05);

    place(&mut session.state, runner, 20.0, 20.0);
    place(&mut session.state, escort, 25.29, 20.0);
    place(&mut session.state, enemy, 26.71, 20.0);
    let blocked = bot_intent(&session, escort);
    assert!(!blocked.goal.unwrap().combat);
    assert!(!blocked.action.fire);
    assert!((blocked.goal.unwrap().feet[0] - 26.71).abs() > 1.0);

    place(&mut session.state, runner, 10.0, 0.0);
    place(&mut session.state, enemy, 11.2, 0.0);
    let carrier = bot_intent(&session, runner);
    assert!(!carrier.goal.unwrap().combat);
    assert!(!carrier.action.fire);
    assert_eq!(carrier.goal.unwrap().feet[0], 70.0);

    place(&mut session.state, attacker, 0.0, 0.0);
    place(&mut session.state, enemy, 1.2, 0.0);
    let pressing = bot_intent(&session, attacker);
    assert!(!pressing.goal.unwrap().combat);
    assert!(!pressing.action.fire);
    assert_eq!(pressing.goal.unwrap().feet[0], -70.0);
}

#[test]
fn ctf_pickup_capture_and_reset_are_independent_of_frags() {
    let mut state = ctf();
    let coalition = join(&mut state, 1, Role::Human);
    let union = join(&mut state, 2, Role::Agent);
    assert_eq!(player(&state, coalition).team, Some(Team::Coalition));
    state.start_round();
    place(&mut state, coalition, -70.0, 0.0);
    place(&mut state, union, 50.0, 0.0);
    state.tick(0.05);
    let flags = state.snapshot().flags.unwrap();
    assert_eq!(flags[0].status, crate::protocol::FlagStatus::Carried);
    assert_eq!(flags[0].carrier, Some(coalition));
    place(&mut state, coalition, 70.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.capture_scores.coalition, 1);
    assert_eq!(state.team_scores.coalition, 0);
    assert_eq!(state.round_state, RoundState::Active);
    assert!(events(&mut state).iter().any(|event| matches!(
        event,
        GameEvent::Flag {
            kind: crate::protocol::FlagEventKind::Captured,
            ..
        }
    )));
    // The board credits the capturer, on the snapshot the client reads.
    let row = |state: &GameState, id: Uuid| {
        state
            .snapshot()
            .players
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .objective
    };
    assert_eq!(
        row(&state, coalition),
        Some(crate::protocol::ObjectiveTally {
            captures: 1,
            ..Default::default()
        })
    );
    assert_eq!(row(&state, union), None, "no credit, no field");
    state.start_round();
    assert_eq!(state.capture_scores.coalition, 0);
    assert_eq!(
        row(&state, coalition),
        None,
        "a new round starts the board clean"
    );
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Home
    );
}

#[test]
fn ctf_validated_maps_place_stands_and_score_a_carry_home() {
    for map in [MapKind::Directive17, MapKind::Sector9] {
        let stands = map.ctf_stands().expect("validated CTF map");
        let mut state = arena(map, rules(GameMode::Ctf, &[]));
        state.config.frag_limit = None;
        state.config.capture_limit = Some(3);
        let coalition = join(&mut state, 1, Role::Human);
        state.start_round();
        let flags = state.snapshot().flags.expect("flag stands");
        assert_eq!(flags[0].stand, stands[0], "{map:?} union stand");
        assert_eq!(flags[1].stand, stands[1], "{map:?} coalition stand");
        place(&mut state, coalition, stands[0][0], stands[0][2]);
        state.tick(0.05);
        assert_eq!(
            state.snapshot().flags.unwrap()[0].carrier,
            Some(coalition),
            "{map:?} pickup"
        );
        place(&mut state, coalition, stands[1][0], stands[1][2]);
        state.tick(0.05);
        assert_eq!(state.capture_scores.coalition, 1, "{map:?} capture");
        assert_eq!(
            state.team_scores.coalition, 0,
            "{map:?} frags stay separate"
        );
        assert_eq!(state.round_state, RoundState::Active);
    }
    for map in [
        MapKind::ComplianceYard,
        MapKind::ReclamationGulch,
        MapKind::TripointWorks,
    ] {
        let mut state = arena(map, rules(GameMode::Ctf, &[]));
        state.start_round();
        assert!(
            state.snapshot().flags.is_none(),
            "{map:?} does not invent flag stands"
        );
    }
}

#[test]
fn ctf_drop_return_and_home_requirement() {
    let mut state = ctf();
    let coalition = join(&mut state, 1, Role::Human);
    let union = join(&mut state, 2, Role::Human);
    state.start_round();
    place(&mut state, coalition, -70.0, 0.0);
    place(&mut state, union, 70.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.snapshot().flags.unwrap()[0].carrier, Some(coalition));
    assert_eq!(state.snapshot().flags.unwrap()[1].carrier, Some(union));
    place(&mut state, coalition, 70.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.capture_scores.coalition, 0, "own flag is away");
    state.remove_player(union);
    let flags = state.snapshot().flags.unwrap();
    assert_eq!(flags[1].status, crate::protocol::FlagStatus::Dropped);
    assert_eq!(flags[1].return_ticks, Some(400));
    // A nearby teammate waits through the visible drop window before return.
    wait(&mut state, 9);
    assert_eq!(state.capture_scores.coalition, 0);
    assert_eq!(
        state.snapshot().flags.unwrap()[1].status,
        crate::protocol::FlagStatus::Dropped
    );
    wait(&mut state, 1);
    assert_eq!(state.capture_scores.coalition, 1);
    assert_eq!(
        state.snapshot().flags.unwrap()[1].status,
        crate::protocol::FlagStatus::Home
    );
}

#[test]
fn ctf_capture_limit_and_clock_use_captures() {
    let mut state = ctf();
    state.config.capture_limit = Some(1);
    let coalition = join(&mut state, 1, Role::Human);
    let union = join(&mut state, 2, Role::Human);
    state.start_round();
    place(&mut state, union, 0.0, 0.0);
    place(&mut state, coalition, -70.0, 0.0);
    state.tick(0.05);
    place(&mut state, coalition, 70.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    assert!(events(&mut state).iter().any(|event| matches!(event, GameEvent::RoundEnd { winning_team: Some(Team::Coalition), capture_scores: Some(scores), .. } if scores.coalition == 1)));

    state.start_round();
    state.config.time_limit_ticks = Some(1);
    state.tick(0.05);
    assert!(events(&mut state).iter().any(|event| matches!(event, GameEvent::RoundEnd { winning_team: None, capture_scores: Some(scores), .. } if scores.union == 0 && scores.coalition == 0)));
}

#[test]
fn ctf_contested_touch_and_return_boundary_are_deterministic() {
    let mut state = ctf();
    let first = join(&mut state, 1, Role::Human);
    let defender = join(&mut state, 2, Role::Human);
    let second = join(&mut state, 3, Role::Agent);
    state.start_round();
    place(&mut state, first, -70.0, 0.0);
    place(&mut state, second, -70.0, 0.0);
    place(&mut state, defender, 0.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.snapshot().flags.unwrap()[0].carrier, Some(first));
    state.remove_player(first);
    place(&mut state, second, 0.0, 0.0);
    wait(&mut state, 399);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Dropped
    );
    wait(&mut state, 1);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Home
    );
}

#[test]
fn ctf_rule_bot_has_a_flag_route_without_an_enemy() {
    let mut state = ctf();
    let bot_id = join(&mut state, 1, Role::Agent);
    state.start_round();
    let bot = crate::sim::BotController::new(bot_id, crate::sim::BotBehavior::Balanced);
    // Armoured, so the armour by the hub is no step off the route.
    state.players[0].armor = 100;
    let intent = bot.intent(&state);
    assert!(intent.action.forward);
    assert_eq!(intent.goal.unwrap().feet, [-70.0, 0.0, 0.0]);
    let world = state.map.navigation();
    let route = world.route(
        [55.0, 0.0, 0.0],
        [-70.0, 0.0, 0.0],
        crate::navigation::SEARCH_LIMIT,
    );
    assert_eq!(route.status, crate::navigation::RouteStatus::Complete);
}

#[test]
fn ctf_frags_do_not_change_capture_score() {
    let mut state = ctf();
    let attacker = join(&mut state, 1, Role::Human);
    let victim = join(&mut state, 2, Role::Human);
    state.start_round();
    kill(&mut state, attacker, victim);
    assert_eq!(state.scores[&attacker], 1);
    assert_eq!(state.capture_scores, crate::protocol::TeamScores::default());
    assert_eq!(state.team_scores, crate::protocol::TeamScores::default());
}

#[test]
fn ctf_detached_carrier_cannot_retake_until_resume() {
    use crate::net::GameCommand;

    let mut session = GameSession::with_map(MapKind::Sector9, false);
    session
        .state
        .apply_config(config(rules(GameMode::Ctf, &[])));
    session.state.config.frag_limit = None;
    session.state.config.capture_limit = Some(3);
    let client = Uuid::from_u128(101);
    let carrier = Uuid::from_u128(102);
    session.apply_command(GameCommand::Connected {
        body: crate::protocol::BodyKind::Human,
        id: client,
        role: Role::Human,
        name: "Carrier".into(),
        player_id: Some(carrier),
    });
    let defender = join(&mut session.state, 103, Role::Human);
    session.state.start_round();
    place(&mut session.state, carrier, -70.0, 0.0);
    place(&mut session.state, defender, 0.0, 0.0);
    session.state.tick(0.05);
    assert_eq!(
        session.state.snapshot().flags.unwrap()[0].carrier,
        Some(carrier)
    );

    let token = session.resume.arm(carrier, Role::Human);
    let (_, _, nonce) = session.resume.open(&token).unwrap();
    session.resume.park(carrier, None, session.state.tick);
    session.apply_command(GameCommand::Detached { id: client });
    for _ in 0..2 {
        session.state.tick(0.05);
        let flag = &session.state.snapshot().flags.unwrap()[0];
        assert_eq!(flag.status, crate::protocol::FlagStatus::Dropped);
        assert_eq!(flag.carrier, None);
    }

    let replacement = Uuid::from_u128(104);
    let (reply, accepted) = tokio::sync::oneshot::channel();
    session.apply_command(GameCommand::Resume {
        client_id: replacement,
        player_id: carrier,
        nonce,
        role: Role::Human,
        reply,
    });
    assert_eq!(
        accepted.blocking_recv().unwrap().unwrap().player_id,
        carrier
    );
    wait(&mut session.state, 8);
    assert_eq!(
        session.state.snapshot().flags.unwrap()[0].carrier,
        Some(carrier)
    );
}

#[test]
fn ctf_default_capture_limit_matches_advertised_limit() {
    let mut state = arena(MapKind::Sector9, rules(GameMode::Ctf, &[]));
    state.config.frag_limit = None;
    state.config.capture_limit = None;
    let carrier = join(&mut state, 1, Role::Human);
    let defender = join(&mut state, 2, Role::Human);
    state.start_round();
    place(&mut state, defender, 0.0, 0.0);
    assert_eq!(state.snapshot().capture_limit, Some(3));
    for capture in 1..=3 {
        place(&mut state, carrier, -70.0, 0.0);
        state.tick(0.05);
        assert_eq!(state.snapshot().flags.unwrap()[0].carrier, Some(carrier));
        place(&mut state, carrier, 70.0, 0.0);
        state.tick(0.05);
        assert_eq!(state.capture_scores.coalition, capture);
        assert_eq!(state.round_state == RoundState::Ended, capture == 3);
    }
}

#[test]
fn ctf_combat_death_drops_flag_at_carrier_position() {
    let mut state = ctf();
    let carrier = join(&mut state, 1, Role::Human);
    let defender = join(&mut state, 2, Role::Human);
    state.start_round();
    place(&mut state, carrier, -70.0, 0.0);
    place(&mut state, defender, 0.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.snapshot().flags.unwrap()[0].carrier, Some(carrier));
    kill(&mut state, defender, carrier);
    let flag = &state.snapshot().flags.unwrap()[0];
    assert_eq!(flag.status, crate::protocol::FlagStatus::Dropped);
    assert_eq!(flag.carrier, None);
    assert_eq!(flag.position, [4.0, 0.0, 0.0]);
    assert!(events(&mut state).iter().any(|event| matches!(
        event,
        GameEvent::Flag {
            kind: crate::protocol::FlagEventKind::Dropped,
            player_id: Some(id),
            ..
        } if *id == carrier
    )));
}

#[test]
fn ctf_airborne_drop_lands_on_reachable_support() {
    let mut state = ctf();
    let carrier = join(&mut state, 1, Role::Human);
    let owner = join(&mut state, 2, Role::Human);
    state.start_round();
    place(&mut state, carrier, -70.0, 0.0);
    place(&mut state, owner, 0.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.snapshot().flags.unwrap()[0].carrier, Some(carrier));

    // The carrier is falling toward a clear ground lane.
    place(&mut state, carrier, 40.0, 0.0);
    state
        .players
        .iter_mut()
        .find(|p| p.id == carrier)
        .unwrap()
        .y = PLAYER_FLOOR_Y + 3.0;
    state.remove_player(carrier);
    let flag = &state.snapshot().flags.unwrap()[0];
    assert_eq!(flag.status, crate::protocol::FlagStatus::Dropped);
    assert_eq!(flag.position, [40.0, 0.0, 0.0]);
    assert_eq!(
        state
            .map
            .navigation()
            .route(
                [-70.0, 0.0, 0.0],
                flag.position,
                crate::navigation::SEARCH_LIMIT
            )
            .status,
        crate::navigation::RouteStatus::Complete
    );
    place(&mut state, owner, 40.0, 0.0);
    wait(&mut state, 10);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Home
    );
}

#[test]
fn ctf_same_tick_owner_return_precedes_enemy_retake() {
    let mut state = ctf();
    // The attacker has the lower id. The return still wins.
    let first_carrier = join(&mut state, 2, Role::Human);
    let owner_toucher = join(&mut state, 3, Role::Human);
    let enemy_toucher = join(&mut state, 1, Role::Human);
    assert_eq!(player(&state, first_carrier).team, Some(Team::Coalition));
    assert_eq!(player(&state, enemy_toucher).team, Some(Team::Coalition));
    assert_eq!(player(&state, owner_toucher).team, Some(Team::Union));
    state.start_round();
    place(&mut state, first_carrier, -70.0, 0.0);
    place(&mut state, enemy_toucher, 0.0, 0.0);
    place(&mut state, owner_toucher, 10.0, 0.0);
    state.tick(0.05);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].carrier,
        Some(first_carrier)
    );

    place(&mut state, first_carrier, 0.0, 0.0);
    state.remove_player(first_carrier);
    place(&mut state, owner_toucher, 0.0, 0.0);
    state.take_events();
    wait(&mut state, 9);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Dropped
    );
    wait(&mut state, 1);
    assert_eq!(
        state.snapshot().flags.unwrap()[0].status,
        crate::protocol::FlagStatus::Home
    );
    let flag_events: Vec<_> = events(&mut state)
        .into_iter()
        .filter(|event| matches!(event, GameEvent::Flag { .. }))
        .collect();
    assert!(matches!(
        flag_events.as_slice(),
        [GameEvent::Flag {
            kind: crate::protocol::FlagEventKind::Returned,
            player_id: Some(id),
            ..
        }] if *id == owner_toucher
    ));
    assert_eq!(
        state.objective_tally(owner_toucher).map(|t| t.returns),
        Some(1),
        "a touch return is credited to the toucher"
    );
    assert_eq!(state.objective_tally(enemy_toucher), None);
}

#[test]
fn ctf_coalition_return_beats_a_union_attacker_on_the_same_tick() {
    let mut state = ctf();
    // First joiner is Coalition, second is Union. The Union id is lower, which
    // used to take the flag before the owners could return it.
    let owner = join(&mut state, 10, Role::Human);
    let attacker = join(&mut state, 1, Role::Human);
    let spare = join(&mut state, 2, Role::Human);
    let carrier = join(&mut state, 3, Role::Human);
    assert_eq!(player(&state, owner).team, Some(Team::Coalition));
    assert_eq!(player(&state, attacker).team, Some(Team::Union));
    assert_eq!(player(&state, carrier).team, Some(Team::Union));
    state.start_round();
    place(&mut state, carrier, 70.0, 0.0);
    place(&mut state, attacker, 0.0, 0.0);
    place(&mut state, owner, 10.0, 0.0);
    place(&mut state, spare, 40.0, 40.0);
    state.tick(0.05);
    assert_eq!(
        state.snapshot().flags.unwrap()[Team::Coalition.index()].carrier,
        Some(carrier)
    );

    place(&mut state, carrier, 0.0, 0.0);
    state.remove_player(carrier);
    place(&mut state, owner, 0.0, 0.0);
    place(&mut state, attacker, 0.0, 0.0);
    state.take_events();
    wait(&mut state, 9);
    assert_eq!(
        state.snapshot().flags.unwrap()[Team::Coalition.index()].status,
        crate::protocol::FlagStatus::Dropped
    );
    wait(&mut state, 1);
    let flag = state.snapshot().flags.unwrap()[Team::Coalition.index()].clone();
    assert_eq!(flag.status, crate::protocol::FlagStatus::Home);
    assert_eq!(flag.carrier, None);
    let flag_events: Vec<_> = events(&mut state)
        .into_iter()
        .filter(|event| matches!(event, GameEvent::Flag { .. }))
        .collect();
    assert!(matches!(
        flag_events.as_slice(),
        [GameEvent::Flag {
            kind: crate::protocol::FlagEventKind::Returned,
            player_id: Some(id),
            ..
        }] if *id == owner
    ));
    assert_eq!(state.objective_tally(owner).map(|t| t.returns), Some(1));
    assert_eq!(state.objective_tally(attacker), None);
}

#[test]
fn ctf_a_touch_on_a_home_flag_beats_a_same_tick_capture() {
    let mut state = ctf();
    // Union used to capture before Coalition could touch the home flag.
    let thief = join(&mut state, 1, Role::Human);
    let carrier = join(&mut state, 2, Role::Human);
    assert_eq!(player(&state, thief).team, Some(Team::Coalition));
    assert_eq!(player(&state, carrier).team, Some(Team::Union));
    state.start_round();
    place(&mut state, carrier, 70.0, 0.0);
    place(&mut state, thief, 40.0, 40.0);
    state.tick(0.05);
    assert_eq!(
        state.snapshot().flags.unwrap()[Team::Coalition.index()].carrier,
        Some(carrier)
    );

    place(&mut state, carrier, -70.0, 0.0);
    place(&mut state, thief, -70.0, 0.0);
    state.take_events();
    state.tick(0.05);
    let flags = state.snapshot().flags.unwrap();
    assert_eq!(flags[Team::Union.index()].carrier, Some(thief));
    assert_eq!(flags[Team::Coalition.index()].carrier, Some(carrier));
    assert_eq!(state.capture_scores.union, 0);
    assert_eq!(state.round_state, RoundState::Active);
    let flag_events: Vec<_> = events(&mut state)
        .into_iter()
        .filter(|event| matches!(event, GameEvent::Flag { .. }))
        .collect();
    assert!(matches!(
        flag_events.as_slice(),
        [GameEvent::Flag {
            kind: crate::protocol::FlagEventKind::Taken,
            player_id: Some(id),
            ..
        }] if *id == thief
    ));
    assert_eq!(state.objective_tally(carrier).map(|t| t.captures), None);
    assert_eq!(state.objective_tally(thief).map(|t| t.captures), None);
}

#[test]
fn joiners_fill_the_short_side_through_one_path() {
    let mut state = arena(MapKind::ArenaDuel, rules(GameMode::Tdm, &[]));
    let roles = [
        Role::Human,
        Role::Agent,
        Role::Agent,
        Role::Human,
        Role::Agent,
    ];
    let ids: Vec<Uuid> = roles
        .iter()
        .enumerate()
        .map(|(i, role)| join(&mut state, i as u128 + 1, *role))
        .collect();
    let teams: Vec<Team> = ids
        .iter()
        .map(|id| player(&state, *id).team.unwrap())
        .collect();
    assert_eq!(
        teams,
        [
            Team::Coalition,
            Team::Union,
            Team::Coalition,
            Team::Union,
            Team::Coalition
        ]
    );
    assert_eq!(state.team_counts(), [2, 3]);
    // Free-for-all has no sides.
    let mut ffa = arena(MapKind::ArenaDuel, RuleSet::default());
    let solo = join(&mut ffa, 1, Role::Human);
    assert_eq!(player(&ffa, solo).team, None);
}

#[test]
fn round_start_rebalances_rule_bots_before_people() {
    let mut session = GameSession::with_map(MapKind::ArenaDuel, false);
    session
        .state
        .apply_config(config(rules(GameMode::Tdm, &[])));
    session.spawn_bots(4);
    let human = Uuid::from_u128(900);
    session.state.add_player(human, "Human".into(), Role::Human);
    assert_eq!(session.state.team_counts(), [2, 3]);
    // Two leave from one side: 2 against 1 is still fair, 3 against 1 is not.
    let union: Vec<Uuid> = session
        .state
        .players
        .iter()
        .filter(|p| p.team == Some(Team::Union))
        .map(|p| p.id)
        .collect();
    for id in &union {
        session.state.remove_player(*id);
    }
    assert_eq!(session.state.team_counts(), [0, 3]);
    session.state.start_round();
    assert_eq!(session.state.team_counts(), [1, 2]);
    let moved = session
        .state
        .players
        .iter()
        .find(|p| p.team == Some(Team::Union))
        .unwrap();
    assert!(session.bots.iter().any(|b| b.player_id == moved.id));
    let fighter = crate::roster::find(&moved.name).expect("roster callsign");
    assert!(
        fighter.allegiance.fits(Some(Team::Union)),
        "{} moved to Union seats",
        moved.name
    );
    assert_eq!(moved.body, fighter.body);
    assert_eq!(player(&session.state, human).team, Some(Team::Coalition));
}

#[test]
fn team_fill_names_each_seat_for_its_side() {
    for mode in [GameMode::Tdm, GameMode::Ctf, GameMode::Conquest] {
        for seed in [1, 42, 67] {
            let mut session = GameSession::with_map(MapKind::Sector9, false);
            session.state.seed(seed);
            session.state.apply_config(config(rules(mode, &[])));
            session.spawn_bots(16);
            let mut names = std::collections::HashSet::new();
            for bot in &session.bots {
                let p = player(&session.state, bot.player_id);
                let fighter = crate::roster::find(&p.name).expect("roster callsign");
                assert!(
                    fighter.allegiance.fits(p.team),
                    "{mode:?} seed {seed}: {} on {:?}",
                    p.name,
                    p.team
                );
                assert_eq!(bot.behavior, fighter.behavior, "{}", p.name);
                assert!(names.insert(p.name.clone()), "{} twice", p.name);
            }
            assert_eq!(session.state.team_counts(), [8, 8]);
        }
    }
}

#[test]
fn each_side_spawns_in_its_own_half() {
    for map in MapKind::ALL {
        let mut state = arena(map, rules(GameMode::Tdm, &[]));
        for n in 1..=8 {
            join(&mut state, n, Role::Agent);
        }
        for p in &state.players {
            let side = crate::rules::spawn_side(p.x);
            assert_eq!(side, p.team, "{} on {:?} spawned at x {}", p.name, map, p.x);
        }
        // A respawn keeps the half.
        let victim = state.players[0].id;
        state.round_state = RoundState::Active;
        let team = player(&state, victim).team;
        {
            let p = state.players.iter_mut().find(|p| p.id == victim).unwrap();
            p.hp = 0;
            p.respawn_timer = Some(1);
        }
        state.tick(0.05);
        state.tick(0.05);
        let respawned = player(&state, victim);
        assert!(respawned.respawn_timer.is_none());
        assert_eq!(crate::rules::spawn_side(respawned.x), team, "{map:?}");
    }
}

#[test]
fn friendly_fire_is_off_by_default_and_a_team_kill_scores_nothing() {
    let mut state = range(rules(GameMode::Tdm, &[]));
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    let c = join(&mut state, 3, Role::Agent);
    assert_eq!(player(&state, a).team, player(&state, c).team);
    assert_ne!(player(&state, a).team, player(&state, b).team);
    // The shot stops on the teammate, who takes nothing.
    assert_eq!(shoot(&mut state, a, c), 0);
    assert_eq!(player(&state, c).hp, 100);
    // The enemy takes the full hit.
    assert_eq!(shoot(&mut state, a, b), WeaponType::Flechette.damage());

    let mut ff = range(RuleSet::new(GameMode::Tdm, &[], true).unwrap());
    let a = join(&mut ff, 1, Role::Human);
    join(&mut ff, 2, Role::Agent);
    let c = join(&mut ff, 3, Role::Agent);
    assert_eq!(shoot(&mut ff, a, c), WeaponType::Flechette.damage());
    ff.take_events();
    kill(&mut ff, a, c);
    let killed = events(&mut ff);
    let frags: Vec<&GameEvent> = killed
        .iter()
        .filter(|e| matches!(e, GameEvent::Frag { .. }))
        .collect();
    assert_eq!(frags.len(), 1);
    assert!(matches!(
        frags[0],
        GameEvent::Frag { killer_score: 0, killer_team: Some(k), victim_team: Some(v), .. } if k == v
    ));
    assert!(
        matches!(frags[0], GameEvent::Frag { killer_id: Some(k), victim_id: Some(v), weapon: Some(WeaponType::Flechette), .. } if *k == a && *v == c)
    );
    assert!(
        killed.iter().any(|e| matches!(
            e,
            GameEvent::HostReaction {
                kind: HostReactionKind::FilingIncident,
                player: Some(k),
                other: Some(v),
                team: Some(_),
                big: false,
                ..
            } if k == "F1" && v == "F3"
        )),
        "team kill should trigger a Host filing incident reaction: {killed:?}"
    );
    assert_eq!(ff.scores[&a], 0);
    assert_eq!(ff.team_scores.max(), 0);
}

#[test]
fn resolved_frag_names_do_not_replace_participant_identity() {
    let mut state = range(rules(GameMode::Ffa, &[]));
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    for player in &mut state.players {
        player.name = "Same".into();
    }
    kill(&mut state, a, b);
    assert!(events(&mut state).iter().any(|event| matches!(event,
        GameEvent::Frag { killer, victim, killer_id: Some(k), victim_id: Some(v), weapon: Some(WeaponType::Flechette), killer_score: 1, .. }
            if killer == "Same" && victim == "Same" && *k == a && *v == b)));
}

#[test]
fn side_frags_decide_the_round_and_a_level_clock_is_a_draw() {
    let mut state = range(rules(GameMode::Tdm, &[]));
    state.config.frag_limit = Some(2);
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    let team_a = player(&state, a).team.unwrap();
    kill(&mut state, a, b);
    assert_eq!(state.team_scores.get(team_a), 1);
    assert_eq!(state.round_state, RoundState::Active);
    wait(&mut state, 70);
    kill(&mut state, a, b);
    assert_eq!(state.team_scores.get(team_a), 2);
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    let end = events(&mut state)
        .into_iter()
        .find_map(|e| match e {
            GameEvent::RoundEnd {
                winning_team,
                team_scores,
                host_line,
                ..
            } => Some((winning_team, team_scores, host_line)),
            _ => None,
        })
        .unwrap();
    assert_eq!(end.0, Some(team_a));
    assert_eq!(end.1.unwrap().get(team_a), 2);
    assert!(end.2.contains("TAKE THE ROUND, 2 TO 0"), "{}", end.2);

    let mut level = range(rules(GameMode::Tdm, &[]));
    join(&mut level, 1, Role::Human);
    join(&mut level, 2, Role::Agent);
    level.config.time_limit_ticks = Some(3);
    wait(&mut level, 4);
    let end = events(&mut level)
        .into_iter()
        .find_map(|e| match e {
            GameEvent::RoundEnd {
                winning_team,
                host_line,
                ..
            } => Some((winning_team, host_line)),
            _ => None,
        })
        .unwrap();
    assert_eq!(end.0, None);
    assert!(end.1.contains("LEVEL AT THE BELL"));
}

#[test]
fn weapon_only_mutators_hand_everyone_one_weapon_with_no_pads() {
    for (mutator, weapon) in [
        (Mutator::RailOnly, WeaponType::Rail),
        (Mutator::ShotgunOnly, WeaponType::Scatter),
        (Mutator::FistsOnly, WeaponType::Fists),
    ] {
        let mut state = arena(MapKind::ArenaDuel, rules(GameMode::Ffa, &[mutator]));
        state.start_round();
        assert!(
            state.pickups.iter().all(|pad| pad.kind.weapon().is_none()),
            "{mutator:?} left a weapon pad"
        );
        assert!(!state.pickups.is_empty(), "health and armour stay");
        let a = join(&mut state, 1, Role::Human);
        assert_eq!(player(&state, a).weapon, weapon);
        state.set_action(
            a,
            Action {
                weapon_swap: Some(WeaponType::Flechette),
                ..Default::default()
            },
        );
        state.tick(0.05);
        assert_eq!(player(&state, a).weapon, weapon, "{mutator:?} swap refused");
        let snapshot = state.snapshot();
        assert_eq!(snapshot.players[0].weapon, weapon.name());
    }
}

#[test]
fn rail_only_respawns_with_the_rail_and_fires_forever() {
    let mut state = range(rules(GameMode::Ffa, &[Mutator::RailOnly]));
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    for _ in 0..3 {
        wait(&mut state, 25);
        assert_eq!(shoot(&mut state, a, b), WeaponType::Rail.damage());
        wait(&mut state, crate::rules::FFA_RESPAWN_DELAY_TICKS + 10);
        let p = state.players.iter_mut().find(|p| p.id == b).unwrap();
        p.hp = 100;
    }
    kill(&mut state, a, b);
    wait(&mut state, crate::rules::FFA_RESPAWN_DELAY_TICKS + 10);
    assert_eq!(player(&state, b).weapon, WeaponType::Rail);
}

#[test]
fn licence_to_kill_makes_any_damaging_hit_a_kill() {
    let mut state = range(rules(GameMode::Ffa, &[Mutator::LicenceToKill]));
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    {
        let p = state.players.iter_mut().find(|p| p.id == b).unwrap();
        p.armor = 100;
    }
    let damage = shoot(&mut state, a, b);
    assert!(damage >= 200, "{damage}");
    assert!(player(&state, b).hp <= 0);
    assert_eq!(state.scores[&a], 1);
    // A teammate is still safe with friendly fire off.
    let mut team = range(rules(GameMode::Tdm, &[Mutator::LicenceToKill]));
    let a = join(&mut team, 1, Role::Human);
    join(&mut team, 2, Role::Agent);
    let c = join(&mut team, 3, Role::Agent);
    assert_eq!(shoot(&mut team, a, c), 0);
    assert_eq!(player(&team, c).hp, 100);
}

#[test]
fn the_golden_rail_kills_in_one_hit_and_returns_when_its_holder_dies() {
    let mut arena_state = arena(
        MapKind::ArenaDuel,
        rules(GameMode::Ffa, &[Mutator::GoldenRail]),
    );
    arena_state.start_round();
    let rail_pad = MapKind::ArenaDuel
        .pickups()
        .into_iter()
        .find(|pad| pad.kind == crate::sim::PickupKind::Weapon(WeaponType::Rail))
        .unwrap();
    let gold = arena_state.golden_rail.clone().unwrap();
    assert_eq!(
        (gold.x, gold.z, gold.floor),
        (rail_pad.x, rail_pad.z, rail_pad.floor)
    );
    assert!(arena_state
        .pickups
        .iter()
        .all(|pad| pad.kind != crate::sim::PickupKind::Weapon(WeaponType::Rail)));
    let wire = arena_state.snapshot();
    let pad = wire
        .pickups
        .iter()
        .find(|p| p.kind == "golden_rail")
        .unwrap();
    assert!(pad.available);
    assert_eq!(pad.weapon, "Rail");

    let mut state = range(rules(GameMode::Ffa, &[Mutator::GoldenRail]));
    state.start_round();
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    let c = join(&mut state, 3, Role::Agent);
    state.take_events();
    // The range has no Railgun pad, so the gold waits in the middle.
    place(&mut state, a, 0.0, 0.0);
    place(&mut state, b, 8.0, 8.0);
    place(&mut state, c, -8.0, -8.0);
    state.tick(0.05);
    assert!(player(&state, a).golden);
    assert_eq!(player(&state, a).weapon, WeaponType::Rail);
    assert_eq!(state.golden_rail.as_ref().unwrap().holder, Some(a));
    let taken = events(&mut state);
    assert_eq!(reactions(&taken), [HostReactionKind::GoldenRail]);
    assert!(taken
        .iter()
        .any(|e| matches!(e, GameEvent::Pickup { kind, .. } if kind == "golden_rail")));
    assert!(state
        .snapshot()
        .players
        .iter()
        .any(|p| p.id == a && p.golden));
    // One golden hit through full armour.
    {
        let p = state.players.iter_mut().find(|p| p.id == b).unwrap();
        p.armor = 100;
    }
    wait(&mut state, 20);
    shoot(&mut state, a, b);
    assert!(player(&state, b).hp <= 0);
    // The holder dies: the gold goes home and the holder's glow goes out.
    wait(&mut state, 25);
    {
        let p = state.players.iter_mut().find(|p| p.id == c).unwrap();
        p.weapon = WeaponType::Rail;
    }
    kill(&mut state, c, a);
    assert!(!player(&state, a).golden);
    assert_eq!(state.golden_rail.as_ref().unwrap().holder, None);
    // Leaving also returns it.
    place(&mut state, c, 0.0, 0.0);
    state.tick(0.05);
    assert_eq!(state.golden_rail.as_ref().unwrap().holder, Some(c));
    state.remove_player(c);
    assert_eq!(state.golden_rail.as_ref().unwrap().holder, None);
}

#[test]
fn two_lives_eliminates_and_the_last_fighter_wins() {
    let mut state = range(rules(GameMode::Ffa, &[Mutator::TwoLives]));
    state.config.frag_limit = Some(50);
    state.round_state = RoundState::Warmup;
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    let c = join(&mut state, 3, Role::Agent);
    state.start_round();
    assert_eq!(player(&state, b).lives, Some(2));
    kill(&mut state, a, b);
    assert_eq!(player(&state, b).lives, Some(1));
    assert!(player(&state, b).respawn_timer.is_some());
    wait(&mut state, crate::rules::FFA_RESPAWN_DELAY_TICKS + 10);
    kill(&mut state, a, b);
    assert!(player(&state, b).eliminated);
    wait(&mut state, 100);
    assert!(player(&state, b).respawn_timer.is_none() && player(&state, b).eliminated);
    assert!(state.snapshot().players.iter().all(|p| p.id != b));
    assert_eq!(state.round_state, RoundState::Active);
    // A late joiner enters with one life.
    let late = join(&mut state, 4, Role::Agent);
    assert_eq!(player(&state, late).lives, Some(1));
    kill(&mut state, a, late);
    kill(&mut state, a, c);
    wait(&mut state, crate::rules::FFA_RESPAWN_DELAY_TICKS + 10);
    state.take_events();
    kill(&mut state, a, c);
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    let end = events(&mut state)
        .into_iter()
        .find_map(|e| match e {
            GameEvent::RoundEnd {
                winner,
                reason,
                host_line,
                ..
            } => Some((winner, reason, host_line)),
            _ => None,
        })
        .unwrap();
    assert_eq!(end.0.as_deref(), Some("F1"));
    assert_eq!(end.1, "Last fighter standing");
    assert!(end.2.contains("LAST ONE STANDING. F1"));
    // The next round brings everyone back with two lives.
    state.start_round();
    for id in [a, b, c, late] {
        let p = player(&state, id);
        assert!(!p.eliminated && p.respawn_timer.is_none() && p.hp > 0);
        assert_eq!(p.lives, Some(2));
    }
    // No drone referees a lives round.
    state.config.boss_spawn_ticks = Some(1);
    wait(&mut state, 5);
    assert!(state.boss_id.is_none());
}

#[test]
fn two_lives_in_teams_ends_on_the_last_side_and_calls_the_last_one_standing() {
    let mut state = range(rules(GameMode::Tdm, &[Mutator::TwoLives]));
    state.config.frag_limit = Some(50);
    state.round_state = RoundState::Warmup;
    let ids: Vec<Uuid> = (1..=5).map(|n| join(&mut state, n, Role::Agent)).collect();
    state.start_round();
    let coalition: Vec<Uuid> = ids
        .iter()
        .copied()
        .filter(|id| player(&state, *id).team == Some(Team::Coalition))
        .collect();
    let union: Vec<Uuid> = ids
        .iter()
        .copied()
        .filter(|id| player(&state, *id).team == Some(Team::Union))
        .collect();
    assert_eq!((coalition.len(), union.len()), (3, 2));
    let shooter = coalition[0];
    // Knock one Union fighter out: the other is the last one standing.
    kill(&mut state, shooter, union[0]);
    wait(&mut state, 70);
    state.take_events();
    wait(&mut state, 200);
    kill(&mut state, shooter, union[0]);
    let beats = events(&mut state);
    assert!(beats.iter().any(|e| matches!(
        e,
        GameEvent::HostReaction {
            kind: HostReactionKind::LastStanding,
            team: Some(Team::Union),
            ..
        }
    )));
    kill(&mut state, shooter, union[1]);
    wait(&mut state, 70);
    wait(&mut state, 200);
    kill(&mut state, shooter, union[1]);
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    let winning = events(&mut state).into_iter().find_map(|e| match e {
        GameEvent::RoundEnd {
            winning_team,
            reason,
            ..
        } => Some((winning_team, reason)),
        _ => None,
    });
    assert_eq!(
        winning,
        Some((Some(Team::Coalition), "Last side standing".to_string()))
    );
}

#[test]
fn first_blood_streaks_and_comebacks_are_called_with_a_gap() {
    let mut state = range(rules(GameMode::Tdm, &[]));
    state.config.frag_limit = Some(50);
    let a = join(&mut state, 1, Role::Human);
    let b = join(&mut state, 2, Role::Agent);
    state.take_events();
    kill(&mut state, a, b);
    let first = events(&mut state);
    assert!(first.iter().any(|e| matches!(
        e,
        GameEvent::HostReaction { kind: HostReactionKind::FirstBlood, variant: 0, player: Some(p), other: Some(o), .. }
            if p == "F1" && o == "F2"
    )));
    // B's side falls five behind; A's fifth is a team deathmatch Rampage.
    for _ in 0..4 {
        wait(&mut state, 70);
        kill(&mut state, a, b);
    }
    assert_eq!(state.team_scores.get(player(&state, a).team.unwrap()), 5);
    assert_eq!(reactions(&events(&mut state)), [HostReactionKind::Rampage]);
    // B ends the spree once the eight second gap has passed.
    wait(&mut state, 170);
    state.take_events();
    kill(&mut state, b, a);
    let ended = reactions(&events(&mut state));
    assert_eq!(ended, [HostReactionKind::StreakEnded]);
    // B draws level from five down: the comeback outranks B's own Rampage.
    for _ in 0..4 {
        wait(&mut state, 70);
        kill(&mut state, b, a);
    }
    assert_eq!(state.team_scores.leader(), None);
    let calls: Vec<HostReactionKind> = reactions(&events(&mut state));
    assert_eq!(calls, [HostReactionKind::Comeback]);
    // Inside the gap a second beat is held back.
    let mut quick = range(rules(GameMode::Ffa, &[]));
    let a = join(&mut quick, 1, Role::Human);
    let b = join(&mut quick, 2, Role::Agent);
    kill(&mut quick, a, b);
    assert!(!quick_react(&mut quick));
    for _ in 0..crate::rules::REACTION_GAP_TICKS {
        quick.tick(0.05);
    }
    assert!(quick_react(&mut quick));
}

fn quick_react(state: &mut GameState) -> bool {
    state.take_events();
    state.react(HostReactionKind::StreakEnded, None, None, None)
}

#[test]
fn rule_bots_and_agents_leave_teammates_alone() {
    let mut state = range(rules(GameMode::Tdm, &[]));
    let bot = join(&mut state, 1, Role::Agent);
    join(&mut state, 2, Role::Agent);
    let mate = join(&mut state, 3, Role::Agent);
    state.players.retain(|p| p.id != Uuid::from_u128(2));
    place(&mut state, bot, 0.0, 0.0);
    place(&mut state, mate, 3.0, 0.0);
    let controller = crate::sim::BotController::new(bot, crate::sim::BotBehavior::Aggressive);
    for tick in 0..2 {
        state.tick = tick;
        state.update_bot_senses(std::slice::from_ref(&controller));
    }
    let intent = controller.intent(&state);
    assert!(!intent.action.fire);
    assert!(intent.goal.is_none_or(|goal| !goal.combat));
    let snapshot = state.snapshot();
    let me = snapshot.players.iter().find(|p| p.id == bot).unwrap();
    let other = snapshot.players.iter().find(|p| p.id == mate).unwrap();
    assert_eq!(me.team, other.team);
    assert!(!me.is_hostile_to(other));
}

#[test]
fn every_reader_sees_the_same_rules() {
    let mut session = GameSession::with_map(MapKind::ArenaDuel, false);
    session.state.apply_config(config(
        RuleSet::new(GameMode::Tdm, &[Mutator::RailOnly, Mutator::TwoLives], true).unwrap(),
    ));
    session.spawn_bots(2);
    let ServerMessage::MapInfo {
        rules: Some(wire), ..
    } = session.state.map_info()
    else {
        panic!("an arena carries its rules");
    };
    assert_eq!(wire.mode, GameMode::Tdm);
    assert_eq!(wire.mutators, [Mutator::RailOnly, Mutator::TwoLives]);
    assert_eq!(wire.lives, Some(2));
    assert!(wire.friendly_fire);
    assert_eq!(wire.name, "Team Deathmatch: Rail Only, Two Lives");
    let json = serde_json::to_value(session.state.map_info()).unwrap();
    assert_eq!(json["rules"]["mode"], "tdm");
    assert_eq!(json["rules"]["mutators"][0], "rail-only");

    let status = session.state.live_status(2);
    assert_eq!(status.mode, "tdm");
    assert_eq!(status.mutators, ["rail-only", "two-lives"]);
    let status_json = serde_json::to_value(&status).unwrap();
    assert_eq!(status_json["mode"], "tdm");

    let messages = session.tick_messages(0.05);
    let snapshot = messages
        .iter()
        .find_map(|m| match m {
            ServerMessage::Snapshot(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert!(snapshot.team_scores.is_some());
    assert!(snapshot.players.iter().all(|p| p.team.is_some()));
    assert!(snapshot.players.iter().all(|p| p.lives == Some(2)));
    let json = serde_json::to_value(&snapshot).unwrap();
    assert!(json["team_scores"]["union"].is_u64());
    for _ in 0..60 {
        for message in session.tick_messages(0.05) {
            if let ServerMessage::Event(GameEvent::RoundStart { rules, .. }) = message {
                assert_eq!(rules.unwrap().mode, GameMode::Tdm);
                return;
            }
        }
    }
    panic!("no round started");
}

#[test]
fn plain_free_for_all_keeps_the_old_wire() {
    let mut state = arena(MapKind::ArenaDuel, RuleSet::default());
    join(&mut state, 1, Role::Human);
    let json = serde_json::to_value(state.snapshot()).unwrap();
    assert!(json.get("team_scores").is_none());
    assert!(json["players"][0].get("team").is_none());
    assert!(json["players"][0].get("lives").is_none());
    assert!(json["players"][0].get("golden").is_none());
    let status = serde_json::to_value(state.live_status(1)).unwrap();
    assert_eq!(status["mode"], "ffa");
    assert!(status.get("mutators").is_none());
    assert_eq!(
        status["gameplay_version"],
        crate::protocol::GAMEPLAY_VERSION
    );
    assert_eq!(
        status["geometry_version"],
        crate::protocol::GEOMETRY_VERSION
    );
    // Authored campaign maps carry no rules at all.
    let campaign = crate::maps::AuthoredSource::Mission(crate::protocol::MissionId::RecallNotice)
        .load()
        .unwrap();
    let state = GameState::with_authored_map(campaign);
    let json = serde_json::to_value(state.map_info()).unwrap();
    assert!(json.get("rules").is_none());
}

/// Put a downed fighter back on their feet without running the sim.
fn revive(state: &mut GameState, id: Uuid) {
    let p = state.players.iter_mut().find(|p| p.id == id).unwrap();
    p.hp = 100;
    p.armor = 0;
    p.respawn_timer = None;
}

fn calls(events: &[GameEvent]) -> Vec<(HostReactionKind, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::HostReaction { kind, big, .. } => Some((*kind, *big)),
            _ => None,
        })
        .collect()
}

/// A frag through the ordinary hit path at an exact tick, the sim held still.
fn frag_at(
    state: &mut GameState,
    tick: u64,
    killer: Uuid,
    victim: Uuid,
) -> Vec<(HostReactionKind, bool)> {
    state.tick = tick;
    revive(state, victim);
    state.take_events();
    assert!(state.hit_for_test(killer, victim, 500));
    calls(&state.take_events())
}

#[test]
fn host_spacing_keeps_voices_eight_seconds_apart_and_captions_after_any_call() {
    use HostReactionKind as K;
    let gap = crate::rules::REACTION_GAP_TICKS;
    let mut state = range(rules(GameMode::Ffa, &[]));
    state.take_events();
    state.tick = 500;
    assert!(state.react(K::TripleFrag, Some("A".into()), None, None));
    state.tick = 500 + gap - 1;
    assert!(
        !state.react(K::MatchPoint, None, None, None),
        "voice waits for voice"
    );
    assert!(
        !state.react(K::LeadChange, None, None, None),
        "caption waits for any call"
    );
    state.tick = 500 + gap;
    assert!(state.react(K::LeadChange, None, None, None));
    assert!(
        state.react(K::MatchPoint, None, None, None),
        "a caption never holds back a big moment"
    );
    state.tick += 1;
    assert!(!state.react(K::DoubleFrag, None, None, None));
    assert!(!state.react(K::FlagCaptured, None, None, None));
    // Information is never held back: sudden death and the golden Railgun.
    assert!(state.react(K::SuddenDeath, None, None, None));
    assert!(state.react(K::GoldenRail, Some("A".into()), None, None));
    assert_eq!(
        calls(&state.take_events()),
        [
            (K::TripleFrag, true),
            (K::LeadChange, false),
            (K::MatchPoint, true),
            (K::SuddenDeath, true),
            (K::GoldenRail, false)
        ]
    );
}

#[test]
fn multikills_chain_inside_three_seconds_and_only_the_big_ones_are_voiced() {
    use HostReactionKind as K;
    let mut state = range(rules(GameMode::Ffa, &[]));
    state.config.frag_limit = Some(50);
    let a = join(&mut state, 1, Role::Agent);
    let rivals: Vec<Uuid> = (2..=4).map(|n| join(&mut state, n, Role::Agent)).collect();
    state.start_round();
    let mut t = 1_000;
    assert_eq!(
        frag_at(&mut state, t, a, rivals[0]),
        [(K::FirstBlood, true)]
    );
    // Ten seconds on, one frag is no chain.
    t += 200;
    assert_eq!(frag_at(&mut state, t, a, rivals[1]), []);
    // A second inside the window is a text caption.
    t += 20;
    assert_eq!(
        frag_at(&mut state, t, a, rivals[2]),
        [(K::DoubleFrag, false)]
    );
    // A third on the window's last tick is voiced, and the caption a moment
    // ago does not hold it back.
    t += crate::rules::MULTIKILL_WINDOW_TICKS;
    assert_eq!(
        frag_at(&mut state, t, a, rivals[0]),
        [(K::TripleFrag, true)]
    );
    // Four and five keep chaining, but the voice that just spoke needs its
    // eight seconds: one call per frag, held back, never stacked.
    t += 20;
    assert_eq!(frag_at(&mut state, t, a, rivals[1]), []);
    t += 20;
    assert_eq!(frag_at(&mut state, t, a, rivals[2]), []);
    // Past the window the chain starts again from one.
    t += crate::rules::MULTIKILL_WINDOW_TICKS + 1;
    assert_eq!(frag_at(&mut state, t, a, rivals[0]), []);
    t += 200;
    assert_eq!(frag_at(&mut state, t, a, rivals[1]), []);
    t += 20;
    assert_eq!(
        frag_at(&mut state, t, a, rivals[2]),
        [(K::DoubleFrag, false)]
    );
}

#[test]
fn spree_tiers_follow_the_mode_step_and_an_ended_spree_names_both() {
    use HostReactionKind as K;
    let steps = [
        GameMode::Ffa,
        GameMode::Tdm,
        GameMode::Ctf,
        GameMode::Conquest,
        GameMode::Sabotage,
    ]
    .map(crate::rules::spree_step);
    assert_eq!(steps, [5, 5, 4, 4, 3]);
    let mut state = ctf();
    let a = join(&mut state, 1, Role::Agent);
    let b = join(&mut state, 2, Role::Agent);
    assert_ne!(player(&state, a).team, player(&state, b).team);
    state.start_round();
    let mut t = 1_000;
    let mut heard = Vec::new();
    for n in 1..=12 {
        t += 200;
        for call in frag_at(&mut state, t, a, b) {
            heard.push((n, call));
        }
    }
    assert_eq!(
        heard,
        [
            (1, (K::FirstBlood, true)),
            (4, (K::Rampage, true)),
            (8, (K::Riot, true)),
            (12, (K::Untouchable, true))
        ]
    );
    state.tick = t + 200;
    revive(&mut state, a);
    state.take_events();
    assert!(state.hit_for_test(b, a, 500));
    let ended = state
        .take_events()
        .into_iter()
        .find_map(|event| match event {
            GameEvent::HostReaction {
                kind: K::StreakEnded,
                player,
                other,
                team,
                big,
                ..
            } => Some((player, other, team, big)),
            _ => None,
        });
    assert_eq!(
        ended,
        Some((
            Some("F1".to_string()),
            Some("F2".to_string()),
            player(&state, a).team,
            true
        ))
    );
}

#[test]
fn a_lead_change_is_a_caption_and_match_point_is_called_once_per_round() {
    use HostReactionKind as K;
    let mut state = range(rules(GameMode::Ffa, &[]));
    state.config.frag_limit = Some(5);
    let a = join(&mut state, 1, Role::Agent);
    let b = join(&mut state, 2, Role::Agent);
    let c = join(&mut state, 3, Role::Agent);
    state.start_round();
    let mut t = state.tick + 1_000;
    let mut heard = Vec::new();
    for killer in [a, a, a, b, b, b] {
        t += 200;
        heard.extend(frag_at(&mut state, t, killer, c));
    }
    assert_eq!(heard, [(K::FirstBlood, true)], "level is not a lead change");
    state.tick = t + 200;
    revive(&mut state, c);
    state.take_events();
    assert!(state.hit_for_test(b, c, 500));
    let lead = state
        .take_events()
        .into_iter()
        .find_map(|event| match event {
            GameEvent::HostReaction {
                kind: K::LeadChange,
                player,
                other,
                big,
                ..
            } => Some((player, other, big)),
            _ => None,
        });
    assert_eq!(lead, Some((Some("F2".into()), Some("F1".into()), false)));
    // Four of five: the next tick calls match point, and only once.
    state.tick(0.05);
    let point = state
        .take_events()
        .into_iter()
        .find_map(|event| match event {
            GameEvent::HostReaction {
                kind: K::MatchPoint,
                player,
                big,
                ..
            } => Some((player, big)),
            _ => None,
        });
    assert_eq!(point, Some((Some("F2".into()), true)));
    let t = state.tick + 400;
    assert_eq!(frag_at(&mut state, t, a, c), []);
    wait(&mut state, 200);
    assert!(calls(&state.take_events()).is_empty());
}

#[test]
fn ctf_calls_the_take_as_a_caption_the_capture_as_a_big_moment_then_match_point() {
    use HostReactionKind as K;
    let mut state = ctf();
    let coalition = join(&mut state, 1, Role::Human);
    let union = join(&mut state, 2, Role::Agent);
    state.start_round();
    state.take_events();
    place(&mut state, union, 50.0, 0.0);
    let mut heard = Vec::new();
    for _ in 0..2 {
        place(&mut state, coalition, -70.0, 0.0);
        state.tick(0.05);
        heard.extend(calls(&events(&mut state)));
        place(&mut state, coalition, 70.0, 0.0);
        state.tick(0.05);
        heard.extend(calls(&events(&mut state)));
        wait(&mut state, 200);
        heard.extend(calls(&events(&mut state)));
    }
    assert_eq!(state.capture_scores.coalition, 2);
    assert_eq!(state.round_state, RoundState::Active);
    assert_eq!(
        heard,
        [
            (K::FlagTaken, false),
            (K::FlagCaptured, true),
            (K::FlagTaken, false),
            (K::FlagCaptured, true),
            // Two of three: held behind the capture's voice, then called once.
            (K::MatchPoint, true)
        ]
    );
}

#[test]
fn a_level_clock_goes_to_sudden_death_and_the_next_frag_decides() {
    use HostReactionKind as K;
    let mut state = range(rules(GameMode::Ffa, &[]));
    state.config.frag_limit = Some(50);
    state.config.time_limit_ticks = Some(40);
    let a = join(&mut state, 1, Role::Agent);
    let b = join(&mut state, 2, Role::Agent);
    state.start_round();
    assert!(state.hit_for_test(a, b, 500));
    revive(&mut state, b);
    assert!(state.hit_for_test(b, a, 500));
    wait(&mut state, 45);
    let heard = calls(&events(&mut state));
    assert!(heard.contains(&(K::SuddenDeath, true)), "{heard:?}");
    assert_eq!(state.round_state, RoundState::Active);
    let snap = state.snapshot();
    assert!(snap.sudden_death);
    assert_eq!(snap.round_time_left, None, "the clock stops");
    let json = serde_json::to_value(&snap).unwrap();
    assert_eq!(json["sudden_death"], true);
    // Nobody scores: the round keeps going past its clock.
    wait(&mut state, 100);
    assert_eq!(state.round_state, RoundState::Active);
    revive(&mut state, b);
    assert!(state.hit_for_test(a, b, 500));
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    let end = events(&mut state)
        .into_iter()
        .find_map(|event| match event {
            GameEvent::RoundEnd { reason, winner, .. } => Some((reason, winner)),
            _ => None,
        });
    assert_eq!(
        end,
        Some(("Sudden death decided".to_string(), Some("F1".to_string())))
    );
    let json = serde_json::to_value(state.snapshot()).unwrap();
    assert!(json.get("sudden_death").is_none(), "omitted when false");
}

#[test]
fn a_scoreless_clock_ends_and_a_quiet_sudden_death_ends_level() {
    let mut quiet = range(rules(GameMode::Ffa, &[]));
    quiet.config.time_limit_ticks = Some(40);
    join(&mut quiet, 1, Role::Agent);
    join(&mut quiet, 2, Role::Agent);
    quiet.start_round();
    wait(&mut quiet, 45);
    assert_eq!(quiet.round_state, RoundState::Ended);
    assert!(quiet.sudden_death.is_none());

    let mut state = range(rules(GameMode::Tdm, &[]));
    state.config.frag_limit = Some(50);
    state.config.time_limit_ticks = Some(40);
    let a = join(&mut state, 1, Role::Agent);
    let b = join(&mut state, 2, Role::Agent);
    state.start_round();
    assert!(state.hit_for_test(a, b, 500));
    revive(&mut state, b);
    assert!(state.hit_for_test(b, a, 500));
    wait(&mut state, 45);
    assert!(state.sudden_death.is_some());
    state.take_events();
    wait(&mut state, crate::rules::SUDDEN_DEATH_LIMIT_TICKS + 1);
    assert_eq!(state.round_state, RoundState::Ended);
    let end = events(&mut state)
        .into_iter()
        .find_map(|event| match event {
            GameEvent::RoundEnd {
                reason,
                winning_team,
                ..
            } => Some((reason, winning_team)),
            _ => None,
        });
    assert_eq!(end, Some(("Level after sudden death".to_string(), None)));
}

fn lot_specials(state: &mut GameState) -> usize {
    reactions(&events(state))
        .into_iter()
        .filter(|kind| *kind == HostReactionKind::LarakLotSpecial)
        .count()
}

fn lot_frag_at(state: &mut GameState, tick: u64) -> usize {
    state.tick = tick;
    if state.note_lot_frag() {
        state.call_lot_special(Some("F1".into()), None);
    }
    lot_specials(state)
}

#[test]
fn larak_lot_calls_its_special_when_the_frag_count_spikes() {
    use crate::rules::{LOT_SPECIAL_COOLDOWN_TICKS, LOT_SPECIAL_FRAGS, LOT_SPECIAL_WINDOW_TICKS};
    // Real frags on the lot: first blood takes the Host's gap, then four
    // quick frags by four fighters across the lot are the Larak Lot special.
    // (Four by one fighter are a multikill, which outranks it.)
    let mut lot = arena(MapKind::ArenaDuel, rules(GameMode::Ffa, &[]));
    lot.config.frag_limit = Some(50);
    let fighters: Vec<Uuid> = (1..=9)
        .map(|n| join(&mut lot, n, if n == 1 { Role::Human } else { Role::Agent }))
        .collect();
    // Open the round first, and let its opening shields run out.
    wait(&mut lot, 40);
    kill(&mut lot, fighters[8], fighters[7]);
    // Each shooter steps off the firing spot so the next one has it clear.
    place(&mut lot, fighters[8], 0.0, 3.0);
    wait(&mut lot, crate::rules::REACTION_GAP_TICKS as u32 + 20);
    lot.take_events();
    for (killer, victim) in [(0, 4), (1, 5), (2, 6), (3, 8)]
        .into_iter()
        .take(LOT_SPECIAL_FRAGS)
    {
        kill(&mut lot, fighters[killer], fighters[victim]);
        place(&mut lot, fighters[killer], 0.0, -3.0 - killer as f32 * 1.5);
    }
    let beats = events(&mut lot);
    assert!(
        beats.iter().any(|e| matches!(
            e,
            GameEvent::HostReaction { kind: HostReactionKind::LarakLotSpecial, player: Some(p), .. }
                if p == "F4"
        )),
        "four quick frags across the lot are the special: {beats:?}"
    );

    // The rule itself: a spike inside the window, a cooldown, and frags
    // spread wider than the window never add up.
    let mut lot = arena(MapKind::ArenaDuel, rules(GameMode::Ffa, &[]));
    for i in 0..6 {
        let tick = 1_000 + i * LOT_SPECIAL_WINDOW_TICKS;
        assert_eq!(lot_frag_at(&mut lot, tick), 0, "spread frags stay quiet");
    }
    let start = 5_000;
    for i in 0..LOT_SPECIAL_FRAGS as u64 - 1 {
        assert_eq!(lot_frag_at(&mut lot, start + i * 10), 0);
    }
    assert_eq!(
        lot_frag_at(&mut lot, start + 35),
        1,
        "the fourth frag in the window tips it"
    );
    let again = start + 200;
    for i in 0..LOT_SPECIAL_FRAGS as u64 {
        let calls = lot_frag_at(&mut lot, again + i * 5);
        assert_eq!(calls, 0, "inside the cooldown it waits");
    }
    let later = start + 35 + LOT_SPECIAL_COOLDOWN_TICKS;
    let called: usize = (0..LOT_SPECIAL_FRAGS as u64)
        .map(|i| lot_frag_at(&mut lot, later + i * 5))
        .sum();
    assert_eq!(called, 1, "after the cooldown it calls again");

    // Every other map stays quiet.
    let mut other = arena(MapKind::Sector9, rules(GameMode::Ffa, &[]));
    for i in 0..8 {
        assert_eq!(lot_frag_at(&mut other, 2_000 + i * 5), 0);
    }
}
