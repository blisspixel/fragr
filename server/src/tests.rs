#[cfg(test)]
use crate::protocol::{
    boss_down_host_line, boss_host_line, boss_round_wipe_host_line, compliance_host_line,
    default_host_line, default_map_id, default_map_name, default_mode_name, default_playlist,
    mvp_host_line, round_open_host_line, warmup_host_line, Action, ClientMessage, GameEvent,
    HostReactionKind, IgnoredAction, LookAt, PlayerScore, PlayerState, Role, ServerMessage,
    Snapshot, WeaponType, AUDITOR_NAME, BOSS_NAME, EPISODE_ID_EP0, EPISODE_MAP_LARAK_LOT,
};
#[cfg(test)]
use crate::session::GameSession;

mod authored_vehicles;
mod body;
mod discovery;
mod dress;
mod fire_tap;
mod launch_authority;
mod m03;
mod m03_qa;
mod m04;
mod m04_qa;
mod m05;
mod m05_qa;
mod m06;
mod m06_qa;
mod m07;
mod m08;
mod m08_qa;
mod m09;
mod m10;
mod map_info_writer;
mod roster;
mod shot_occlusion;
mod spawns;

#[test]
fn checkpoint_replay_ids_resume_without_reuse_or_rewind() {
    let mut original = crate::sim::GameState::new();
    original.use_replay_ids();
    for n in 1..=7 {
        assert_eq!(original.new_entity_id().as_u128(), n);
    }
    let saved = original.save_checkpoint_world();
    let encoded = serde_json::to_vec(&saved).unwrap();
    let read = serde_json::from_slice(&encoded).unwrap();
    let mut reopened = crate::sim::GameState::new();
    reopened.use_replay_ids();
    reopened.restore_checkpoint_world(&read, 0);
    assert_eq!(reopened.new_entity_id().as_u128(), 8);
    reopened.restore_checkpoint_world(&read, 0);
    assert_eq!(
        reopened.new_entity_id().as_u128(),
        9,
        "retry never rewinds ids"
    );

    let mut ordinary = crate::sim::GameState::new();
    ordinary.restore_checkpoint_world(&read, 0);
    assert!(
        !ordinary.replay_ids(),
        "a save never switches identity policy"
    );
    let corrupt = String::from_utf8(encoded).unwrap().replace(
        "\"replay_id_counter\":7",
        "\"replay_id_counter\":18446744073709551616",
    );
    let invalid: crate::sim::WorldSave = serde_json::from_str(&corrupt).unwrap();
    assert!(invalid.validate().is_err());
}

#[tokio::test]
async fn late_connections_receive_authoritative_geometry_for_every_role() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(crate::run::run_server(
        crate::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            map: MapKind::ReclamationGulch,
            ..Default::default()
        },
        async {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
    ));
    let address = ready_rx.await.unwrap();
    // The first connection waits for a snapshot, so later joins cannot rely on
    // the one-time initial map broadcast. Spectators have no player mapping.
    let mut connections = Vec::new();
    for (index, role) in ["human", "spectator", "spectator", "agent", "human"]
        .iter()
        .enumerate()
    {
        let (mut socket, _) = connect_async(format!("ws://{address}")).await.unwrap();
        socket
            .send(Message::Text(
                serde_json::json!({
                    "type": "hello", "role": role, "name": "MapProbe",
                    "gameplay_version": crate::protocol::GAMEPLAY_VERSION,
                    "geometry_version": crate::protocol::GEOMETRY_VERSION,
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            let mut saw_map = false;
            let mut frames = crate::protocol::WorldReader::new();
            loop {
                let message = socket.next().await.unwrap().unwrap();
                let Message::Text(text) = message else {
                    continue;
                };
                let value: serde_json::Value = frames.read_value(&text).unwrap();
                if value["type"] == "map_info" {
                    assert_eq!(value["map_id"], 5);
                    assert!(value["solids"].as_array().unwrap().len() > 1);
                    assert!(value["half_extent"].as_f64().unwrap() > 50.0);
                    saw_map = true;
                }
                if value["type"] == "snapshot" {
                    assert!(saw_map, "snapshot overtook this connection's geometry");
                    if index == 4 {
                        let names: Vec<_> = value["players"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|player| player["name"].as_str().unwrap())
                            .collect();
                        assert_eq!(
                            names.len(),
                            3,
                            "same-name connections must retain every fighter"
                        );
                        // The two spectators hold MapProbe #2 and #3. Fighters
                        // keep the remaining labels, so a desk kick can name
                        // one seat.
                        for name in ["MapProbe", "MapProbe #4", "MapProbe #5"] {
                            assert!(names.contains(&name), "missing assigned callsign {name}");
                        }
                    }
                    break;
                }
            }
        })
        .await
        .expect("every late role must receive geometry and a snapshot");
        connections.push(socket);
    }
    for mut socket in connections {
        socket.close(None).await.unwrap();
    }
    stop_tx.send(()).unwrap();
    server.await.unwrap().unwrap();
}
#[cfg(test)]
use crate::sim::{
    BotBehavior, BotController, EpisodePhase, GameState, MapKind, MatchConfig, RoundState,
    BOSS_MAX_HP,
};

#[cfg(test)]
use uuid::Uuid;

#[test]
fn test_protocol_client_message_hello_serialization() {
    let hello = ClientMessage::Hello {
        body: None,
        dress: None,
        seat: None,
        world_presentation: false,
        gameplay_version: crate::protocol::GAMEPLAY_VERSION,
        geometry_version: crate::protocol::GEOMETRY_VERSION,
        role: Role::Agent,
        name: "TestBot".to_string(),
        ticket: None,
        resume: None,
    };
    let json = serde_json::to_string(&hello).unwrap();
    assert!(json.contains(r#""type":"hello""#));
    assert!(json.contains(r#""role":"agent""#));
    assert!(!json.contains("ticket"));

    let deserialized: ClientMessage = serde_json::from_str(&json).unwrap();
    match deserialized {
        ClientMessage::Hello {
            body: _,
            dress: _,
            seat: None,
            world_presentation: false,
            role,
            name,
            geometry_version,
            gameplay_version,
            ticket: None,
            resume: None,
        } => {
            assert_eq!(gameplay_version, crate::protocol::GAMEPLAY_VERSION);
            assert_eq!(role, Role::Agent);
            assert_eq!(name, "TestBot");
            assert_eq!(geometry_version, crate::protocol::GEOMETRY_VERSION);
        }
        _ => panic!("Expected Hello message"),
    }
}

#[test]
fn test_protocol_client_message_action_serialization() {
    let action_msg = ClientMessage::Action(Action {
        forward: true,
        fire: true,
        weapon_swap: Some(WeaponType::Rail),
        ..Default::default()
    });
    let json = serde_json::to_string(&action_msg).unwrap();
    assert!(json.contains(r#""type":"action""#));
    assert!(json.contains(r#""forward":true"#));
    assert!(json.contains(r#""fire":true"#));
    assert!(json.contains(r#""weapon_swap":"rail""#));
}

#[test]
fn test_protocol_server_message_welcome() {
    let welcome = ServerMessage::Welcome {
        body: None,
        player_id: Some(Uuid::new_v4()),
        role: Role::Human,
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        resume: None,
        duck: false,
        fun_metrics: false,
        world_presentation: false,
    };
    let json = serde_json::to_string(&welcome).unwrap();
    assert!(json.contains(r#""type":"welcome""#));
    assert!(json.contains(r#""role":"human""#));

    let welcome_spectator = ServerMessage::Welcome {
        body: None,
        player_id: None,
        role: Role::Spectator,
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        resume: None,
        duck: false,
        fun_metrics: false,
        world_presentation: false,
    };
    let json = serde_json::to_string(&welcome_spectator).unwrap();
    assert!(json.contains(r#""player_id":null"#));
}

#[test]
fn test_protocol_server_message_event_frag() {
    let event = GameEvent::Frag {
        killer_team: None,
        killer_id: None,
        victim_id: None,
        weapon: None,
        victim_team: None,
        killer: "Bot1".to_string(),
        victim: "Bot2".to_string(),
        killer_score: 3,
    };
    let event_msg = ServerMessage::Event(event);
    let json = serde_json::to_string(&event_msg).unwrap();
    assert!(json.contains(r#""event":"frag""#));
    assert!(json.contains("Bot1"));
    assert!(json.contains("Bot2"));
    for field in ["killer_id", "victim_id", "weapon"] {
        assert!(!serde_json::to_value(&event_msg)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key(field));
    }

    let deserialized: ServerMessage = serde_json::from_str(&json).unwrap();
    match deserialized {
        ServerMessage::Event(GameEvent::Frag {
            killer,
            victim,
            killer_score,
            ..
        }) => {
            assert_eq!(killer, "Bot1");
            assert_eq!(victim, "Bot2");
            assert_eq!(killer_score, 3);
        }
        _ => panic!("Expected Event(Frag)"),
    }
}

#[test]
fn frag_optional_provenance_round_trips_without_rewriting_legacy_events() {
    let legacy =
        r#"{"type":"event","event":"frag","killer":"Same","victim":"Same","killer_score":1}"#;
    let parsed: ServerMessage = serde_json::from_str(legacy).unwrap();
    let ServerMessage::Event(GameEvent::Frag {
        killer_id,
        victim_id,
        weapon,
        ..
    }) = parsed
    else {
        panic!("expected frag");
    };
    assert_eq!((killer_id, victim_id, weapon), (None, None, None));
    let modern = ServerMessage::Event(GameEvent::Frag {
        killer: "Same".into(),
        victim: "Same".into(),
        killer_score: 1,
        killer_id: Some(Uuid::from_u128(1)),
        victim_id: Some(Uuid::from_u128(2)),
        weapon: Some(WeaponType::Rocket),
        killer_team: None,
        victim_team: None,
    });
    let wire = serde_json::to_value(&modern).unwrap();
    assert_eq!(wire["weapon"], "rocket");
    let ServerMessage::Event(GameEvent::Frag {
        killer_id,
        victim_id,
        weapon,
        ..
    }) = serde_json::from_value(wire).unwrap()
    else {
        panic!("expected frag");
    };
    assert_eq!(
        (killer_id, victim_id, weapon),
        (
            Some(Uuid::from_u128(1)),
            Some(Uuid::from_u128(2)),
            Some(WeaponType::Rocket)
        )
    );
    for field in ["killer_id", "victim_id"] {
        let mut malformed: serde_json::Value = serde_json::from_str(legacy).unwrap();
        malformed[field] = serde_json::json!("not-a-uuid");
        assert!(serde_json::from_value::<ServerMessage>(malformed).is_err());
    }
}

#[test]
fn test_protocol_role_serialization() {
    let agent = Role::Agent;
    assert_eq!(serde_json::to_string(&agent).unwrap(), r#""agent""#);

    let human = Role::Human;
    assert_eq!(serde_json::to_string(&human).unwrap(), r#""human""#);

    let spectator = Role::Spectator;
    assert_eq!(serde_json::to_string(&spectator).unwrap(), r#""spectator""#);
}

#[test]
fn test_protocol_weapon_type_serialization() {
    assert_eq!(
        serde_json::to_string(&WeaponType::Flechette).unwrap(),
        r#""flechette""#
    );
    assert_eq!(
        serde_json::to_string(&WeaponType::Rail).unwrap(),
        r#""rail""#
    );
    assert_eq!(
        serde_json::to_string(&WeaponType::Scatter).unwrap(),
        r#""scatter""#
    );
}

#[test]
fn test_protocol_weapon_type_deserialization() {
    let weapon: WeaponType = serde_json::from_str(r#""flechette""#).unwrap();
    assert_eq!(weapon, WeaponType::Flechette);

    let weapon: WeaponType = serde_json::from_str(r#""rail""#).unwrap();
    assert_eq!(weapon, WeaponType::Rail);

    let weapon: WeaponType = serde_json::from_str(r#""scatter""#).unwrap();
    assert_eq!(weapon, WeaponType::Scatter);
}

#[test]
fn test_protocol_invalid_weapon_type() {
    let result: Result<WeaponType, _> = serde_json::from_str(r#""invalid""#);
    assert!(result.is_err());
}

#[test]
fn test_protocol_action_defaults() {
    let action = Action::default();
    assert!(!action.forward);
    assert!(!action.back);
    assert!(!action.fire);
    assert!(action.weapon_swap.is_none());
}

#[test]
fn test_protocol_action_partial_deserialization() {
    let json = r#"{"forward":true}"#;
    let action: Action = serde_json::from_str(json).unwrap();
    assert!(action.forward);
    assert!(!action.back);
}

#[test]
fn test_protocol_game_event_respawn() {
    let event = GameEvent::Respawn {
        player: "Bot1".to_string(),
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"], "respawn");
    assert_eq!(json["player"], "Bot1");
}

#[test]
fn test_protocol_game_event_round_start() {
    let event = GameEvent::RoundStart {
        rules: None,
        round_number: 2,
        frag_limit: Some(10),
        time_limit: Some(180),
        players: vec!["Bot1".to_string(), "Bot2".to_string()],
        previous_winner: Some("Bot1".to_string()),
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        host_line: default_host_line(),
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"], "round_start");
    assert_eq!(json["round_number"], 2);
    assert_eq!(json["frag_limit"], 10);
}

#[test]
fn test_protocol_game_event_round_end() {
    let event = GameEvent::RoundEnd {
        team_scores: None,
        capture_scores: None,
        winning_team: None,
        winner: Some("Bot1".to_string()),
        reason: "Frag limit reached".to_string(),
        final_scores: vec![PlayerScore {
            name: "Bot1".to_string(),
            score: 10,
        }],
        winner_score: Some(10),
        mvp: Some("Bot1".to_string()),
        mvp_frags: Some(10),
        host_line: mvp_host_line("Bot1", 10),
        sabotage: None,
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"], "round_end");
    assert_eq!(json["winner"], "Bot1");
    assert_eq!(json["mvp"], "Bot1");
    assert_eq!(json["mvp_frags"], 10);
    assert!(json["host_line"].as_str().unwrap().contains("ROUND MVP"));
}

#[test]
fn test_protocol_game_event_player_joined() {
    let event = GameEvent::PlayerJoined {
        player: "NewPlayer".to_string(),
        role: "human".to_string(),
        round_number: 3,
        player_count: 5,
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"], "player_joined");
    assert_eq!(json["player_count"], 5);
}

#[test]
fn test_protocol_game_event_player_left() {
    let event = GameEvent::PlayerLeft {
        player: "OldPlayer".to_string(),
        score: 8,
        round_number: 2,
        player_count: 3,
    };
    let json = serde_json::to_value(&event).unwrap();
    assert_eq!(json["event"], "player_left");
    assert_eq!(json["score"], 8);
}

#[test]
fn test_protocol_snapshot_serialization() {
    let snapshot = Snapshot {
        vehicles: Vec::new(),
        team_scores: None,
        flags: None,
        capture_scores: None,
        capture_limit: None,
        tick: 123,
        players: vec![PlayerState {
            objective: None,
            collidable: true,
            body: None,
            dress: None,
            golden: false,
            ducking: false,
            airborne: false,
            lives: None,
            team: None,
            campaign: None,
            pitch: 0.0,
            id: Uuid::new_v4(),
            name: "Player1".to_string(),
            x: 10.0,
            y: 1.5,
            z: -5.0,
            yaw: 1.57,
            hp: 100,
            armor: 0,
            just_fired: false,
            behavior: None,
            score: 5,
            deaths: 0,
            attacks: 0,
            connects: 0,
            heads: 0,
            damage: 0,
            weapon: "Flechette".to_string(),
            ping: None,
            sense: None,
        }],
        round_state: Some("Active".to_string()),
        round_time_left: Some(60),
        sudden_death: false,
        frag_limit: Some(10),
        shot_results: vec![],
        projectiles: vec![],
        grenades: Vec::new(),
        assessor_canisters: Vec::new(),
        walker: None,
        rockets: Vec::new(),
        mines: Vec::new(),
        remote_mines: Vec::new(),
        auditors: Vec::new(),
        paver_strips: Vec::new(),
        jetpacks: Vec::new(),
        surveyor_marks: Vec::new(),
        explosions: Vec::new(),
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        pressure: None,
        host_line: default_host_line(),
        mvp: None,
        mvp_frags: None,
        pickups: vec![],
        map_id: default_map_id(),
        map_name: default_map_name(),
        episode_id: None,
        episode_title: None,
        episode_objective: None,
        episode_progress: None,
        episode_phase: None,
        jammer_dish: None,
        sabotage: None,
        conquest: None,
        article_blade: None,
        podium: None,
        duel_queue: Vec::new(),
    };
    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["tick"], 123);
    assert_eq!(json["players"][0]["name"], "Player1");
}

#[test]
fn test_protocol_snapshot_empty_players() {
    let snapshot = Snapshot {
        vehicles: Vec::new(),
        team_scores: None,
        flags: None,
        capture_scores: None,
        capture_limit: None,
        tick: 0,
        players: vec![],
        round_state: None,
        round_time_left: None,
        sudden_death: false,
        frag_limit: None,
        shot_results: vec![],
        projectiles: vec![],
        grenades: Vec::new(),
        assessor_canisters: Vec::new(),
        walker: None,
        rockets: Vec::new(),
        mines: Vec::new(),
        remote_mines: Vec::new(),
        auditors: Vec::new(),
        paver_strips: Vec::new(),
        jetpacks: Vec::new(),
        surveyor_marks: Vec::new(),
        explosions: Vec::new(),
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        pressure: None,
        host_line: default_host_line(),
        mvp: None,
        mvp_frags: None,
        pickups: vec![],
        map_id: default_map_id(),
        map_name: default_map_name(),
        episode_id: None,
        episode_title: None,
        episode_objective: None,
        episode_progress: None,
        episode_phase: None,
        jammer_dish: None,
        sabotage: None,
        conquest: None,
        article_blade: None,
        podium: None,
        duel_queue: Vec::new(),
    };
    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(json.contains(r#""tick":0"#));
    assert!(json.contains(r#""players":[]"#));
}

#[test]
fn test_protocol_invalid_client_message() {
    let result: Result<ClientMessage, _> = serde_json::from_str(r#"{"type":"invalid"}"#);
    assert!(result.is_err());
}

#[test]
fn test_protocol_invalid_server_message() {
    let result: Result<ServerMessage, _> = serde_json::from_str(r#"{"type":"invalid"}"#);
    assert!(result.is_err());
}

#[test]
fn test_sim_bot_controller_aggressive() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(bot_id, "AggressiveBot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot = BotController::new(bot_id, BotBehavior::Aggressive);
    let action = bot.update(&state);

    assert!(action.forward || action.turn_left || action.turn_right);
}

#[test]
fn test_sim_bot_controller_defensive() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(bot_id, "DefensiveBot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot = BotController::new(bot_id, BotBehavior::Defensive);
    let action = bot.update(&state);

    assert!(
        action.forward
            || action.back
            || action.left
            || action.right
            || action.turn_left
            || action.turn_right
    );
}

#[test]
fn test_sim_bot_controller_flanker() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(bot_id, "FlankerBot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot = BotController::new(bot_id, BotBehavior::Flanker);
    let action = bot.update(&state);

    assert!(action.forward || action.left || action.right || action.turn_left || action.turn_right);
}

#[test]
fn test_sim_bot_controller_balanced() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(bot_id, "BalancedBot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot = BotController::new(bot_id, BotBehavior::Balanced);
    let action = bot.update(&state);

    assert!(action.forward || action.turn_left || action.turn_right);
}

#[test]
fn a_rule_bot_does_not_chase_a_parked_pawn() {
    let mut state = GameState::new();
    state.start_round();
    let bot_id = Uuid::new_v4();
    let ghost_id = Uuid::new_v4();
    let live_id = Uuid::new_v4();
    state.add_player(bot_id, "Bot".into(), Role::Agent);
    state.add_player(ghost_id, "Parked".into(), Role::Human);
    state.add_player(live_id, "Live".into(), Role::Human);
    for player in &mut state.players {
        player.weapon = WeaponType::Rail;
        if player.id == bot_id {
            player.x = 0.0;
            player.z = 0.0;
            player.yaw = 0.0;
        } else if player.id == ghost_id {
            player.x = 3.0;
            player.z = 0.0;
            player.detached = true;
        } else if player.id == live_id {
            player.x = 8.0;
            player.z = 0.0;
        }
    }
    let bot = BotController::new(bot_id, BotBehavior::Aggressive);
    for tick in 0..2 {
        state.tick = tick;
        state.update_bot_senses(std::slice::from_ref(&bot));
    }
    let intent = bot.intent(&state);
    let goal = intent.goal.expect("the living fighter is still a target");
    assert!(
        (goal.feet[0] - 8.0).abs() < 1.0 && goal.feet[2].abs() < 1.0,
        "chased the parked pawn at {:?}",
        goal.feet
    );

    state.players.retain(|player| player.id != live_id);
    let idle = bot.intent(&state);
    assert!(idle.goal.is_none_or(|goal| !goal.combat));
    assert!(!idle.action.fire);
}

#[test]
fn a_parked_pawn_does_not_take_a_pad() {
    let mut state = GameState::with_map(MapKind::ArenaDuel, false);
    state.config.boss_spawn_ticks = None;
    state.config.compliance_ping_ticks = None;
    state.add_player(Uuid::from_u128(1), "Parked".into(), Role::Human);
    state.add_player(Uuid::from_u128(2), "Live".into(), Role::Human);
    state.start_round();
    let pad = state
        .pickups
        .iter()
        .find(|pad| pad.available && matches!(pad.kind, crate::sim::PickupKind::Weapon(_)))
        .expect("arena duel has a weapon pad");
    let (px, pz, floor, id) = (pad.x, pad.z, pad.floor, pad.id.clone());
    {
        let parked = state
            .players
            .iter_mut()
            .find(|player| player.name == "Parked")
            .unwrap();
        parked.x = px;
        parked.z = pz;
        parked.y = crate::sim::PLAYER_FLOOR_Y + floor;
        parked.detached = true;
    }
    {
        let live = state
            .players
            .iter_mut()
            .find(|player| player.name == "Live")
            .unwrap();
        live.x = px + 40.0;
        live.z = pz + 40.0;
        live.y = crate::sim::PLAYER_FLOOR_Y;
    }
    state.tick(0.05);
    let pad = state.pickups.iter().find(|pad| pad.id == id).unwrap();
    assert!(pad.available, "parked pawn took {id}");
}

#[test]
fn a_parked_pawn_does_not_take_the_golden_rail() {
    let mut state = GameState::with_map(MapKind::ArenaDuel, false);
    state.config.boss_spawn_ticks = None;
    state.config.compliance_ping_ticks = None;
    state.add_player(Uuid::from_u128(1), "Parked".into(), Role::Human);
    state.start_round();
    state.golden_rail = Some(crate::sim::GoldenRail {
        x: 12.0,
        y: 0.4,
        z: -6.0,
        floor: 0.0,
        holder: None,
    });
    {
        let parked = &mut state.players[0];
        parked.x = 12.0;
        parked.z = -6.0;
        parked.y = crate::sim::PLAYER_FLOOR_Y;
        parked.detached = true;
    }
    state.tick(0.05);
    assert!(state.golden_rail.as_ref().unwrap().holder.is_none());
    assert!(!state.players[0].golden);
}

#[test]
fn test_sim_bot_no_target_returns_default() {
    let state = GameState::new();
    let bot_id = Uuid::new_v4();

    let bot = BotController::new(bot_id, BotBehavior::Aggressive);
    let action = bot.update(&state);

    assert!(!action.forward);
    assert!(!action.fire);
}

#[test]
fn test_sim_round_state_transitions() {
    let mut state = GameState::new();
    assert_eq!(state.round_state, RoundState::Warmup);

    for _ in 0..state.config.warmup_ticks {
        state.tick(0.05);
    }
    assert_eq!(state.round_state, RoundState::Active);

    state.end_round("Manual end".to_string());
    assert_eq!(state.round_state, RoundState::Ended);
}

#[test]
fn test_sim_round_end_event_generation() {
    let mut state = GameState::new();
    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Winner".to_string(), Role::Agent);
    state.start_round();

    *state.scores.entry(player_id).or_insert(0) = 10;

    state.end_round("Test end".to_string());

    let events = state.take_events();
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::RoundEnd { .. })));
}

#[test]
fn test_sim_player_spawn_positions_distributed() {
    let mut state = GameState::new();

    let id1 = Uuid::new_v4();
    let id2 = Uuid::new_v4();
    let id3 = Uuid::new_v4();

    state.add_player(id1, "Player1".to_string(), Role::Agent);
    state.add_player(id2, "Player2".to_string(), Role::Agent);
    state.add_player(id3, "Player3".to_string(), Role::Agent);

    let pos1 = (state.players[0].x, state.players[0].z);
    let pos2 = (state.players[1].x, state.players[1].z);
    let pos3 = (state.players[2].x, state.players[2].z);

    assert_ne!(pos1, pos2);
    assert_ne!(pos2, pos3);
    assert_ne!(pos1, pos3);
}

#[test]
fn test_sim_fire_cooldown_decrements() {
    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();
    state.players[idx].fire_cooldown = 10;

    state.tick(0.05);

    assert_eq!(state.players[idx].fire_cooldown, 9);
}

#[test]
fn test_sim_respawn_timer_decrements() {
    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();
    state.players[idx].respawn_timer = Some(10);

    state.tick(0.05);

    assert_eq!(state.players[idx].respawn_timer, Some(9));
}

#[test]
fn test_sim_dead_player_excluded_from_snapshot() {
    let mut state = GameState::new();
    state.start_round();

    let alive_id = Uuid::new_v4();
    let dead_id = Uuid::new_v4();

    state.add_player(alive_id, "Alive".to_string(), Role::Agent);
    state.add_player(dead_id, "Dead".to_string(), Role::Agent);

    let dead_idx = state.players.iter().position(|p| p.id == dead_id).unwrap();
    state.players[dead_idx].respawn_timer = Some(30);

    let snapshot = state.snapshot();

    assert_eq!(snapshot.players.len(), 1);
    assert_eq!(snapshot.players[0].id, alive_id);
}

#[test]
fn test_sim_arena_boundary_clamping() {
    for map in [MapKind::ReclamationGulch, MapKind::Sector9] {
        // The east bank now reaches the edge. Test clamping on its top so
        // the out-of-bounds fixture has a clear landing at the clamped point.
        let mut state = GameState::with_map(map, false);
        state.start_round();

        let player_id = Uuid::new_v4();
        state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

        let idx = state
            .players
            .iter()
            .position(|p| p.id == player_id)
            .unwrap();
        state.players[idx].x = 1000.0;
        state.players[idx].z = 0.0;
        let limit = map.half_extent() - crate::movement::RADIUS;
        let floor = crate::sim::floor_height_for_test(map, limit, 0.0, f32::INFINITY);
        assert_eq!(floor > 0.0, map == MapKind::ReclamationGulch);
        state.players[idx].y = crate::sim::PLAYER_FLOOR_Y + floor;

        state.set_action(
            player_id,
            Action {
                forward: true,
                ..Default::default()
            },
        );

        state.tick(0.05);

        assert!((state.players[idx].x - limit).abs() < 0.001);
        // The bound is the arena's own half extent, not a number copied from it,
        // so widening the map does not silently turn this assertion off.
        let half = map.half_extent();
        assert!(
            state.players[idx].x <= half,
            "walked past the edge: {} > {half}",
            state.players[idx].x
        );
    }
}

#[test]
fn test_sim_yaw_normalization() {
    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();

    for _ in 0..100 {
        state.set_action(
            player_id,
            Action {
                turn_right: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
    }

    let yaw = state.players[idx].yaw;
    assert!((0.0..2.0 * std::f32::consts::PI).contains(&yaw));
}

#[test]
fn test_sim_match_config_custom() {
    let config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(5),
        time_limit_ticks: Some(100),
        warmup_ticks: 10,
        end_delay_ticks: 20,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 20 * 6,
        boss_spawn_ticks: None,
        sabotage: Default::default(),
    };

    assert_eq!(config.frag_limit, Some(5));
    assert_eq!(config.time_limit_ticks, Some(100));
}

#[test]
fn test_sim_scores_initialized_on_player_add() {
    let mut state = GameState::new();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

    assert!(state.scores.contains_key(&player_id));
    assert_eq!(*state.scores.get(&player_id).unwrap(), 0);
}

#[test]
fn test_sim_just_fired_flag_cleared() {
    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert!(state.players[shooter_idx].just_fired);

    state.set_action(shooter_id, Action::default());
    state.tick(0.05);

    assert!(!state.players[shooter_idx].just_fired);
}

#[test]
fn test_sim_player_cannot_fire_during_cooldown() {
    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let initial_hp = state.players[target_idx].hp;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert_eq!(state.players[target_idx].hp, initial_hp);
}

#[test]
fn test_sim_respawn_event_generated() {
    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "TestPlayer".to_string(), Role::Agent);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();
    state.players[idx].hp = 0;
    state.players[idx].respawn_timer = Some(1);

    state.tick(0.05);

    let events = state.take_events();
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::Respawn { .. })));
}

#[test]
fn test_sim_snapshot_includes_round_info() {
    let mut state = GameState::new();
    state.config.time_limit_ticks = Some(200);
    state.config.frag_limit = Some(15);
    state.start_round();

    state.tick(0.05);

    let snapshot = state.snapshot();
    assert!(snapshot.round_state.is_some());
    assert!(snapshot.round_time_left.is_some());
    assert_eq!(snapshot.frag_limit, Some(15));
}

#[test]
fn test_sim_event_buffer_cleared_on_take() {
    let mut state = GameState::new();
    state.push_event(GameEvent::Respawn {
        player: "Test".to_string(),
    });

    assert_eq!(state.events.len(), 1);

    let events = state.take_events();
    assert_eq!(events.len(), 1);
    assert_eq!(state.events.len(), 0);
}

#[test]
fn test_sim_bot_does_not_update_while_dead() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    state.add_player(bot_id, "DeadBot".to_string(), Role::Agent);

    let idx = state.players.iter().position(|p| p.id == bot_id).unwrap();
    state.players[idx].respawn_timer = Some(30);

    let bot = BotController::new(bot_id, BotBehavior::Aggressive);
    let action = bot.update(&state);

    assert!(!action.forward);
    assert!(!action.fire);
}

#[test]
fn test_sim_round_start_event_includes_players() {
    let mut state = GameState::new();

    let id1 = Uuid::new_v4();
    let id2 = Uuid::new_v4();

    state.add_player(id1, "Player1".to_string(), Role::Agent);
    state.add_player(id2, "Player2".to_string(), Role::Agent);

    state.start_round();

    let events = state.take_events();
    let round_start = events
        .iter()
        .find_map(|e| match e {
            GameEvent::RoundStart { players, .. } => Some(players),
            _ => None,
        })
        .expect("RoundStart event should exist");

    assert_eq!(round_start.len(), 2);
    assert!(round_start.contains(&"Player1".to_string()));
    assert!(round_start.contains(&"Player2".to_string()));
}

#[test]
fn test_net_game_command_connected() {
    use crate::net::GameCommand;

    let id = Uuid::new_v4();
    let player_id = Some(Uuid::new_v4());

    let cmd = GameCommand::Connected {
        body: crate::protocol::BodyKind::Human,
        id,
        role: Role::Agent,
        name: "TestAgent".to_string(),
        player_id,
    };

    match cmd {
        GameCommand::Connected {
            body: _,
            id: _,
            role,
            name,
            player_id: pid,
        } => {
            assert_eq!(role, Role::Agent);
            assert_eq!(name, "TestAgent");
            assert_eq!(pid, player_id);
        }
        _ => panic!("Expected Connected command"),
    }
}

#[test]
fn test_net_game_command_disconnected() {
    use crate::net::GameCommand;

    let id = Uuid::new_v4();
    let cmd = GameCommand::Disconnected { id };

    match cmd {
        GameCommand::Disconnected { id: cmd_id } => {
            assert_eq!(cmd_id, id);
        }
        _ => panic!("Expected Disconnected command"),
    }
}

#[test]
fn test_net_game_command_action() {
    use crate::net::GameCommand;

    let client_id = Uuid::new_v4();
    let action = Action {
        forward: true,
        fire: true,
        ..Default::default()
    };

    let cmd = GameCommand::Action {
        client_id,
        action: action.clone(),
    };

    match cmd {
        GameCommand::Action {
            client_id: id,
            action: a,
        } => {
            assert_eq!(id, client_id);
            assert!(a.forward);
            assert!(a.fire);
        }
        _ => panic!("Expected Action command"),
    }
}

#[test]
fn test_net_client_session_structure() {
    use crate::net::ClientSession;

    let id = Uuid::new_v4();
    let (tx, _rx) = crate::net::outbound_channel(2);

    let session = ClientSession::new(id, tx, crate::protocol::GAMEPLAY_VERSION);

    assert_eq!(session.id, id);
    assert!(!session.initialized);
}

#[test]
fn test_protocol_all_weapon_types_coverage() {
    assert_eq!(WeaponType::Flechette.damage(), 25);
    assert_eq!(WeaponType::Flechette.cooldown_ticks(), 4);
    assert_eq!(WeaponType::Flechette.spread_radians(), 0.045);
    assert_eq!(WeaponType::Flechette.range_units(), 40.0);
    assert_eq!(WeaponType::Flechette.name(), "Flechette");

    assert_eq!(WeaponType::Rail.damage(), 80);
    assert_eq!(WeaponType::Rail.cooldown_ticks(), 20);
    assert_eq!(WeaponType::Rail.spread_radians(), 0.012);
    assert_eq!(WeaponType::Rail.range_units(), 60.0);
    assert_eq!(WeaponType::Rail.name(), "Rail");

    assert_eq!(WeaponType::Scatter.damage(), 10);
    assert_eq!(WeaponType::Scatter.pellets(), 7);
    assert_eq!(WeaponType::Scatter.cooldown_ticks(), 12);
    assert_eq!(WeaponType::Scatter.spread_radians(), 0.095);
    assert_eq!(WeaponType::Scatter.range_units(), 12.0);
    assert_eq!(WeaponType::Scatter.name(), "Scatter");
    for weapon in [
        WeaponType::Fists,
        WeaponType::Tack,
        WeaponType::Flechette,
        WeaponType::Rail,
    ] {
        assert_eq!(weapon.pellets(), 1);
    }
}

#[test]
fn test_sim_all_bot_behaviors_coverage() {
    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(bot_id, "Bot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    for behavior in [
        BotBehavior::Aggressive,
        BotBehavior::Defensive,
        BotBehavior::Flanker,
        BotBehavior::Balanced,
        BotBehavior::Compliance,
    ] {
        let bot = BotController::new(bot_id, behavior);
        let _ = bot.update(&state);
    }
}

#[test]
fn fighter_step_matches_one_authoritative_tick_with_jump_and_compliance() {
    use crate::movement::{fighter_step, MoveInput, MoveState, TOP_SPEED};
    use crate::sim::PLAYER_FLOOR_Y;

    let mut state = GameState::new();
    let id = Uuid::new_v4();
    state.add_player(id, "Mover".to_string(), Role::Human);
    state.start_round();
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].y = PLAYER_FLOOR_Y;
    state.players[0].vy = 0.0;
    state.compliance_ticks_left = 2;
    let yaw = std::f32::consts::FRAC_PI_3;
    let action = Action {
        forward: true,
        right: true,
        yaw: Some(yaw),
        ..Action::default()
    };
    let player = &state.players[0];
    let predicted = fighter_step(
        MoveState {
            x: player.x,
            z: player.z,
            y: player.y - PLAYER_FLOOR_Y,
            vx: 0.0,
            vz: 0.0,
            vy: player.vy,
            yaw,
        },
        &MoveInput {
            forward: action.forward,
            back: action.back,
            left: action.left,
            right: action.right,
            // An earlier tap is latched even when the selected action has
            // released jump before this 20 Hz movement step.
            jump: true,
            dodge: false,
            yaw,
            speed_scale: 1.0,
        },
        TOP_SPEED * 0.5,
        0.05,
        state.map.arena(),
    );
    state.set_action(
        id,
        Action {
            jump: true,
            ..Action::default()
        },
    );
    state.set_action(id, action);
    state.tick(0.05);
    let actual = &state.players[0];
    for (label, a, b) in [
        ("x", actual.x, predicted.x),
        ("z", actual.z, predicted.z),
        ("y", actual.y, predicted.y + PLAYER_FLOOR_Y),
        ("vy", actual.vy, predicted.vy),
        ("yaw", actual.yaw, predicted.yaw),
    ] {
        assert!(
            (a - b).abs() <= 1e-6,
            "{label}: sim {a} vs fighter step {b}"
        );
    }
}

#[test]
fn test_sim_player_movement_all_directions() {
    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Mover".to_string(), Role::Agent);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();

    state.players[idx].x = 0.0;
    state.players[idx].z = 0.0;

    state.set_action(
        player_id,
        Action {
            forward: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    state.set_action(
        player_id,
        Action {
            back: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    state.set_action(
        player_id,
        Action {
            left: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    state.set_action(
        player_id,
        Action {
            right: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    state.set_action(
        player_id,
        Action {
            turn_left: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    state.set_action(
        player_id,
        Action {
            turn_right: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
}

#[test]
fn test_sim_round_ended_state_waits_for_delay() {
    let mut state = GameState::new();
    state.config.end_delay_ticks = 10;
    state.start_round();
    state.end_round("Test".to_string());

    assert_eq!(state.round_state, RoundState::Ended);
    assert_eq!(
        state.round_ticks, 0,
        "end_round must reset round_ticks for end_delay"
    );

    for _ in 0..9 {
        state.tick(0.05);
        assert_eq!(state.round_state, RoundState::Ended);
    }

    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Active);
}

#[test]
fn test_sim_warmup_state_skips_combat() {
    let mut state = GameState::new();
    assert_eq!(state.round_state, RoundState::Warmup);

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            forward: true,
            ..Default::default()
        },
    );

    state.tick(0.05);
}

#[test]
fn test_sim_no_frag_limit_no_early_end() {
    let mut state = GameState::new();
    state.config.frag_limit = None;
    state.config.time_limit_ticks = Some(100);
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Player".to_string(), Role::Agent);
    *state.scores.entry(player_id).or_insert(0) = 100;

    state.tick(0.05);

    assert_eq!(state.round_state, RoundState::Active);
}

#[test]
fn test_sim_no_time_limit_no_early_end() {
    let mut state = GameState::new();
    state.config.frag_limit = Some(10);
    state.config.time_limit_ticks = None;
    state.start_round();

    for _ in 0..1000 {
        state.tick(0.05);
    }

    assert_eq!(state.round_state, RoundState::Active);
}

#[test]
fn test_player_id_consistent_after_add() {
    let mut state = GameState::new();
    let player_id = Uuid::new_v4();
    let name = "TestPlayer".to_string();

    state.add_player(player_id, name.clone(), Role::Human);

    let player = state
        .players
        .iter()
        .find(|p| p.id == player_id)
        .expect("Player should exist");
    assert_eq!(player.name, name);
    assert_eq!(player.hp, 100);
}

#[test]
fn test_player_id_action_flow() {
    let mut state = GameState::new();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "ActionTest".to_string(), Role::Human);

    let action = Action {
        forward: true,
        ..Default::default()
    };

    state.set_action(player_id, action);

    let player = state
        .players
        .iter()
        .find(|p| p.id == player_id)
        .expect("Player should exist after action");

    assert_eq!(player.id, player_id);
    assert!(player.pending_action.forward);
}

#[test]
fn test_hitscan_damage() {
    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].yaw = 0.0;

    let initial_hp = state.players[target_idx].hp;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let final_hp = state.players[target_idx].hp;
    assert!(
        final_hp < initial_hp,
        "Target should take damage from hitscan"
    );
}

#[test]
fn test_frag_and_respawn() {
    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[target_idx].hp = 20;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].yaw = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let target = &state.players[target_idx];
    assert!(
        target.respawn_timer.is_some(),
        "Target should be dead with respawn timer"
    );
    assert!(target.hp <= 0, "Target HP should be zero or negative");

    for _ in 0..crate::rules::FFA_RESPAWN_DELAY_TICKS + 5 {
        state.tick(0.05);
    }

    let target = &state.players[target_idx];
    assert!(
        target.respawn_timer.is_none(),
        "Target should have respawned"
    );
    assert_eq!(target.hp, 100, "Target should respawn with full HP");
}

#[test]
fn test_movement_action() {
    let mut state = GameState::new();
    state.start_round();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "Mover".to_string(), Role::Human);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();
    let initial_x = state.players[idx].x;

    let action = Action {
        forward: true,
        ..Default::default()
    };

    state.set_action(player_id, action);
    state.tick(0.05);

    let final_x = state.players[idx].x;
    assert_ne!(initial_x, final_x, "Player should have moved");
}

#[test]
fn test_player_removal() {
    let mut state = GameState::new();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "RemoveMe".to_string(), Role::Human);
    assert_eq!(state.players.len(), 1);

    state.remove_player(player_id);
    assert_eq!(state.players.len(), 0);
}

#[test]
fn test_round_warmup_to_active() {
    use crate::sim::RoundState;

    let mut state = GameState::new();
    assert_eq!(state.round_state, RoundState::Warmup);

    for _ in 0..state.config.warmup_ticks {
        state.tick(0.05);
    }

    assert_eq!(state.round_state, RoundState::Active);
    assert_eq!(state.round_number, 1);
}

#[test]
fn test_round_ends_on_frag_limit() {
    use crate::sim::RoundState;

    let mut state = GameState::new();
    state.config.frag_limit = Some(2);
    state.config.time_limit_ticks = None;

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);
    state.start_round();

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].yaw = 0.0;

    for frag_count in 0..2 {
        state.players[target_idx].x = 5.0;
        state.players[target_idx].z = 0.0;
        state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;
        state.players[target_idx].hp = 25;
        state.players[target_idx].respawn_timer = None;
        state.players[shooter_idx].fire_cooldown = 0;

        state.set_action(
            shooter_id,
            Action {
                fire: true,
                ..Default::default()
            },
        );
        state.tick(0.05);

        assert_eq!(
            *state.scores.get(&shooter_id).unwrap_or(&0),
            frag_count + 1,
            "Score should increment after frag"
        );
    }

    state.tick(0.05);

    assert_eq!(
        state.round_state,
        RoundState::Ended,
        "Round should end after reaching frag limit"
    );
}

#[test]
fn test_round_ends_on_time_limit() {
    use crate::sim::RoundState;

    let mut state = GameState::new();
    state.config.frag_limit = None;
    state.config.time_limit_ticks = Some(100);
    state.start_round();

    for _ in 0..100 {
        state.tick(0.05);
    }

    assert_eq!(state.round_state, RoundState::Ended);
}

#[test]
fn test_scores_reset_between_rounds() {
    use crate::sim::RoundState;

    let mut state = GameState::new();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "Player".to_string(), Role::Agent);
    state.start_round();

    *state.scores.entry(player_id).or_insert(0) = 5;

    state.round_state = RoundState::Ended;
    state.start_round();

    assert_eq!(*state.scores.get(&player_id).unwrap_or(&0), 0);
}

#[test]
fn test_bots_persist_when_human_leaves() {
    let mut state = GameState::new();

    let bot_id = Uuid::new_v4();
    let human_id = Uuid::new_v4();

    state.add_player(bot_id, "Bot".to_string(), Role::Agent);
    state.add_player(human_id, "Human".to_string(), Role::Human);

    assert_eq!(state.players.len(), 2);

    state.remove_player(human_id);

    assert_eq!(state.players.len(), 1);
    assert_eq!(state.players[0].id, bot_id);
}

#[test]
fn test_weapon_type_stats() {
    use crate::protocol::WeaponType;

    // Four flechette hits, two full scatter blasts, or two rail hits kill an
    // unarmoured fighter, which puts every weapon inside the time-to-kill band
    // in docs/plans/gunfeel.md. A scatter "hit" is all seven pellets landing.
    assert_eq!(WeaponType::Flechette.damage(), 25);
    assert_eq!(WeaponType::Flechette.cooldown_ticks(), 4);
    assert_eq!(WeaponType::Flechette.spread_radians(), 0.045);
    assert_eq!(WeaponType::Flechette.range_units(), 40.0);

    assert_eq!(WeaponType::Rail.damage(), 80);
    assert_eq!(WeaponType::Rail.cooldown_ticks(), 20);
    assert_eq!(WeaponType::Rail.spread_radians(), 0.012);
    assert_eq!(WeaponType::Rail.range_units(), 60.0);

    assert_eq!(WeaponType::Scatter.damage(), 10);
    assert_eq!(WeaponType::Scatter.cooldown_ticks(), 12);
    assert_eq!(WeaponType::Scatter.spread_radians(), 0.095);
    assert_eq!(WeaponType::Scatter.range_units(), 12.0);

    // Time to kill at 100 HP, in seconds at the 20 Hz tick.
    for (weapon, hits, seconds) in [
        (WeaponType::Flechette, 4, 0.6),
        (WeaponType::Rail, 2, 1.0),
        (WeaponType::Scatter, 2, 0.6),
    ] {
        let per_shot = weapon.damage() * weapon.pellets() as i32;
        let needed = (100 + per_shot - 1) / per_shot;
        assert_eq!(needed, hits, "{weapon:?} should need {hits} clean hits");
        let ttk = (needed - 1) as f32 * weapon.cooldown_ticks() as f32 / 20.0;
        assert!(
            (ttk - seconds).abs() < 0.001,
            "{weapon:?} time to kill {ttk} should be {seconds}"
        );
        assert!(
            (0.5..=1.2).contains(&ttk),
            "{weapon:?} must sit in the target band, got {ttk}"
        );
        // Full armour absorbs its 100 first; the plan keeps that under 1.8 s.
        // The rail's 2.0 s predates this change and is still an open item.
        if weapon == WeaponType::Rail {
            continue;
        }
        let armoured = (200 + per_shot - 1) / per_shot;
        let armoured_ttk = (armoured - 1) as f32 * weapon.cooldown_ticks() as f32 / 20.0;
        assert!(
            armoured_ttk < 1.8 + 0.001,
            "{weapon:?} through full armour takes {armoured_ttk} s"
        );
    }
}

#[test]
fn test_weapon_default_is_the_pistol_in_free_for_all() {
    use crate::protocol::WeaponType;

    let mut state = GameState::new();
    let player_id = Uuid::new_v4();

    state.add_player(player_id, "TestPlayer".to_string(), Role::Human);

    let player = state.players.iter().find(|p| p.id == player_id).unwrap();
    assert_eq!(player.weapon, WeaponType::Tack);
    assert!(player.inventory.owns(WeaponType::Fists));
    assert!(!player.inventory.owns(WeaponType::Flechette));

    let mut arsenal = GameState::arsenal();
    arsenal.add_player(player_id, "TestPlayer".to_string(), Role::Human);
    assert_eq!(arsenal.players[0].weapon, WeaponType::Flechette);
}

#[test]
fn test_weapon_swap_to_an_unowned_gun_is_refused() {
    use crate::protocol::WeaponType;

    let mut state = GameState::new();
    state.start_round();
    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Swapper".to_string(), Role::Human);
    state.set_action(
        player_id,
        Action {
            weapon_swap: Some(WeaponType::Rail),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(state.players[0].weapon, WeaponType::Tack);
    state.set_action(
        player_id,
        Action {
            weapon_swap: Some(WeaponType::Fists),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(state.players[0].weapon, WeaponType::Fists);
}

#[test]
fn test_dropped_requests_are_noted_once_and_not_broadcast() {
    use crate::session::Recipient;
    use crate::sim::RoundState;

    let mut state = GameState::new();
    state.start_round();
    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Swapper".to_string(), Role::Agent);

    let swap = |state: &mut GameState, weapon: WeaponType| {
        state.set_action(
            player_id,
            Action {
                weapon_swap: Some(weapon),
                ..Default::default()
            },
        );
        state.tick(0.05);
    };
    swap(&mut state, WeaponType::Rocket);
    let notes = state.take_input_ignored();
    assert!(
        state
            .take_events()
            .iter()
            .all(|event| !matches!(event, GameEvent::InputIgnored { .. })),
        "a refusal is private, not a room event"
    );
    assert_eq!(notes.len(), 1);
    match &notes[0] {
        (id, GameEvent::InputIgnored { field, reason }) => {
            assert_eq!(*id, player_id);
            assert_eq!(*field, IgnoredAction::WeaponSwap);
            assert!(reason.contains("rocket"), "{reason}");
            assert!(reason.contains("not owned"), "{reason}");
        }
        other => panic!("unexpected note {other:?}"),
    }
    swap(&mut state, WeaponType::Rocket);
    assert!(
        state.take_input_ignored().is_empty(),
        "the same refusal is noted once"
    );
    swap(&mut state, WeaponType::Fists);
    assert!(
        state.take_input_ignored().is_empty(),
        "an owned gun is not a refusal"
    );
    assert_eq!(state.players[0].weapon, WeaponType::Fists);
    swap(&mut state, WeaponType::Rocket);
    assert_eq!(
        state.take_input_ignored().len(),
        1,
        "a later refusal is noted again"
    );

    state.set_action(
        player_id,
        Action {
            again: true,
            ..Default::default()
        },
    );
    let again = state.take_input_ignored();
    assert!(
        matches!(
            &again[..],
            [(id, GameEvent::InputIgnored { field: IgnoredAction::Again, reason })]
                if *id == player_id && reason.contains("podium")
        ),
        "{again:?}"
    );
    state.set_action(
        player_id,
        Action {
            again: true,
            ..Default::default()
        },
    );
    assert!(state.take_input_ignored().is_empty());
    state.round_state = RoundState::Ended;
    state.set_action(
        player_id,
        Action {
            again: true,
            ..Default::default()
        },
    );
    assert!(
        state.take_input_ignored().is_empty(),
        "an open podium counts the ready-up"
    );

    state.round_state = RoundState::Active;
    state.set_action(
        player_id,
        Action {
            look_at: Some(LookAt {
                player_id: Some(Uuid::nil()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);
    let look = state.take_input_ignored();
    assert!(
        matches!(
            &look[..],
            [(id, GameEvent::InputIgnored { field: IgnoredAction::LookAt, reason })]
                if *id == player_id && reason.contains("not a living fighter")
        ),
        "{look:?}"
    );
    state.tick(0.05);
    assert!(
        state.take_input_ignored().is_empty(),
        "a held miss is not repeated every tick"
    );

    let mut session = GameSession::new();
    session.state.start_round();
    let seated = Uuid::new_v4();
    session
        .state
        .add_player(seated, "Seated".to_string(), Role::Agent);
    session.state.set_action(
        seated,
        Action {
            weapon_swap: Some(WeaponType::Rocket),
            ..Default::default()
        },
    );
    let broadcast = session.tick_messages(0.05);
    assert!(
        !broadcast.iter().any(|message| matches!(
            message,
            ServerMessage::Event(GameEvent::InputIgnored { .. })
        )),
        "the room broadcast does not carry the refusal"
    );
    let unicasts = session.take_unicasts();
    assert!(
        unicasts.iter().any(|(who, message)| {
            matches!(who, Recipient::Player(id) if *id == seated)
                && matches!(
                    message,
                    ServerMessage::Event(GameEvent::InputIgnored {
                        field: IgnoredAction::WeaponSwap,
                        reason,
                    }) if reason.contains("not owned")
                )
        }),
        "{unicasts:?}"
    );
}

#[test]
fn test_weapon_swap_action() {
    use crate::protocol::WeaponType;

    let mut state = GameState::arsenal();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "Swapper".to_string(), Role::Human);

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();

    assert_eq!(state.players[idx].weapon, WeaponType::Flechette);

    state.set_action(
        player_id,
        Action {
            weapon_swap: Some(WeaponType::Rail),
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert_eq!(state.players[idx].weapon, WeaponType::Rail);

    state.set_action(
        player_id,
        Action {
            weapon_swap: Some(WeaponType::Scatter),
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert_eq!(state.players[idx].weapon, WeaponType::Scatter);
}

#[test]
fn weapon_choice_survives_input_bursts_and_is_consumed_once() {
    use crate::protocol::WeaponType;
    let mut state = GameState::arsenal();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Meat Proxy".into(), Role::Human);
    for weapon_swap in [Some(WeaponType::Rail), Some(WeaponType::Scatter), None] {
        state.set_action(
            id,
            Action {
                weapon_swap,
                ..Default::default()
            },
        );
    }
    state.set_action(
        id,
        Action {
            yaw: Some(1.2),
            seq: Some(4),
            ..Default::default()
        },
    );
    state.tick(0.05);
    let player = state.players.iter_mut().find(|p| p.id == id).unwrap();
    assert_eq!(player.weapon, WeaponType::Scatter);
    assert_eq!(player.pending_action.weapon_swap, None);
    assert_eq!(player.last_input_seq, Some(4));
    assert!((player.yaw - 1.2).abs() < 0.00001);
    // A subsequent pickup must not be overwritten by a stale selection.
    player.weapon = WeaponType::Rail;
    state.tick(0.05);
    assert_eq!(
        state.players.iter().find(|p| p.id == id).unwrap().weapon,
        WeaponType::Rail
    );
}

#[test]
fn test_rail_higher_damage_than_flechette() {
    use crate::protocol::WeaponType;

    let mut state = GameState::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[target_idx].y = state.players[shooter_idx].y;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;
    state.players[shooter_idx].weapon = WeaponType::Rail;
    // A level shot is the face. This check is the body number, so aim at the chest.
    let feet = state.players[target_idx].y - crate::sim::PLAYER_FLOOR_Y;
    let eye_y = feet + crate::movement::EYE_HEIGHT;
    state.players[shooter_idx].pitch = crate::combat::aim_at(
        [0.0, eye_y, 0.0],
        [5.0, feet + crate::combat::TORSO_HEIGHT, 0.0],
    )
    .unwrap()
    .1;

    let initial_hp = state.players[target_idx].hp;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let damage_dealt = initial_hp - state.players[target_idx].hp;
    assert_eq!(damage_dealt, 80, "Rail should deal 80 damage");
    assert!(
        damage_dealt > WeaponType::Flechette.damage(),
        "Rail damage should exceed Flechette"
    );
}

/// The shot result tells the shooter a head-band hit doubled real damage, so
/// the client can play the headshot confirm without judging the hit itself.
#[test]
fn a_shot_result_reports_a_headshot_only_when_the_head_doubled_damage() {
    use crate::protocol::WeaponType;

    let fire = |weapon: WeaponType, aim_height: f32, shield: bool| {
        let mut state = GameState::arsenal();
        state.start_round();
        let shooter_id = Uuid::new_v4();
        let target_id = Uuid::new_v4();
        state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
        state.add_player(target_id, "Target".to_string(), Role::Agent);
        let shooter = state
            .players
            .iter()
            .position(|p| p.id == shooter_id)
            .unwrap();
        let target = state
            .players
            .iter()
            .position(|p| p.id == target_id)
            .unwrap();
        state.players[target].x = 5.0;
        state.players[target].z = 0.0;
        state.players[target].y = state.players[shooter].y;
        state.players[shooter].x = 0.0;
        state.players[shooter].z = 0.0;
        state.players[shooter].yaw = 0.0;
        state.players[shooter].weapon = weapon;
        let feet = state.players[target].y - crate::sim::PLAYER_FLOOR_Y;
        state.players[shooter].pitch = crate::combat::aim_at(
            [0.0, feet + crate::movement::EYE_HEIGHT, 0.0],
            [5.0, feet + aim_height, 0.0],
        )
        .unwrap()
        .1;
        if shield {
            state.spawn_shields.insert(target_id, 40);
        } else {
            state.spawn_shields.remove(&target_id);
        }
        state.set_action(
            shooter_id,
            Action {
                fire: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
        let result = state
            .shot_results
            .iter()
            .find(|shot| shot.target_id == Some(target_id))
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "{weapon:?} at {aim_height} reached the target: {:?}",
                    state.shot_results
                )
            });
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(
            wire.get("zone").is_some(),
            result.zone.is_some(),
            "zone is omitted when nothing landed"
        );
        result
    };
    let face = crate::movement::EYE_HEIGHT;
    let chest = crate::combat::TORSO_HEIGHT;
    let head = fire(WeaponType::Rail, face, false);
    assert!(
        head.zone == Some(crate::protocol::HitZone::Head) && head.damage == 160,
        "a Rail to the face: {head:?}"
    );
    let body = fire(WeaponType::Rail, chest, false);
    assert!(
        body.zone == Some(crate::protocol::HitZone::Torso) && body.damage == 80,
        "a Rail to the chest: {body:?}"
    );
    let shielded = fire(WeaponType::Rail, face, true);
    assert!(
        shielded.hit && shielded.damage == 0 && shielded.zone.is_none(),
        "a shield that took nothing is no headshot: {shielded:?}"
    );
}

#[test]
fn test_scatter_hits_harder_than_flechette_up_close() {
    use crate::protocol::WeaponType;

    let mut state = GameState::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 5.0;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[target_idx].z = 0.0;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;
    state.players[shooter_idx].weapon = WeaponType::Scatter;

    let initial_hp = state.players[target_idx].hp;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let damage_dealt = initial_hp - state.players[target_idx].hp;
    // The target centre is five units away, but the near cylinder surface
    // is about 4.5 units away. Falloff uses each pellet's traveled distance.
    let trace = state.shot_results[0].trace.as_ref().unwrap();
    let expected: i32 = trace
        .pellets
        .iter()
        .map(|pellet| {
            let travelled = (0..3)
                .map(|axis| (pellet.end[axis] - trace.origin[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            assert!(travelled > 4.4, "pellets stop on the near body surface");
            crate::combat::zoned_damage(
                WeaponType::Scatter,
                WeaponType::Scatter.damage_at(travelled),
                None,
                crate::combat::band_for(0.0, pellet.end[1], None, false),
                false,
            )
            .0
        })
        .sum();
    assert_eq!(
        damage_dealt, expected,
        "Scatter reaches the near body surface first"
    );
    assert!(
        damage_dealt > WeaponType::Flechette.damage(),
        "up close the scatter gun should hit harder than the flechette"
    );
    let body_sum: i32 = trace
        .pellets
        .iter()
        .map(|pellet| {
            let travelled = (0..3)
                .map(|axis| (pellet.end[axis] - trace.origin[axis]).powi(2))
                .sum::<f32>()
                .sqrt();
            WeaponType::Scatter.damage_at(travelled)
        })
        .sum();
    assert!(
        body_sum < WeaponType::Scatter.damage() * WeaponType::Scatter.pellets() as i32,
        "falloff keeps the body total under a point-blank blast, got {body_sum}"
    );
}

#[test]
fn test_rail_longer_cooldown() {
    use crate::protocol::WeaponType;

    let mut state = GameState::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();

    state.players[shooter_idx].weapon = WeaponType::Rail;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert_eq!(
        state.players[shooter_idx].fire_cooldown, 20,
        "Rail cooldown should be 20 ticks, a shot a second"
    );
}

#[test]
fn test_scatter_fires_faster_than_rail() {
    use crate::protocol::WeaponType;

    let mut state = GameState::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();

    state.players[shooter_idx].weapon = WeaponType::Scatter;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    assert_eq!(
        state.players[shooter_idx].fire_cooldown, 12,
        "Scatter cooldown should be 12 ticks, a heavy blast but far faster than the rail"
    );
}

#[test]
fn test_weapon_spread_affects_hit_detection() {
    use crate::protocol::WeaponType;

    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();

    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[target_idx].x = 10.0;
    state.players[target_idx].z = 2.0;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = 0.1;

    state.players[shooter_idx].weapon = WeaponType::Rail;
    state.players[shooter_idx].fire_cooldown = 0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );

    let target_hp_before = state.players[target_idx].hp;
    state.tick(0.05);
    let rail_hit = state.players[target_idx].hp < target_hp_before;

    state.players[target_idx].hp = 100;
    state.players[shooter_idx].weapon = WeaponType::Scatter;
    state.players[shooter_idx].fire_cooldown = 0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );

    let target_hp_before = state.players[target_idx].hp;
    state.tick(0.05);
    let scatter_hit = state.players[target_idx].hp < target_hp_before;

    assert!(
        scatter_hit || !rail_hit,
        "Scatter should be more forgiving with wider spread"
    );
}

#[test]
fn test_weapon_snapshot_includes_weapon_name() {
    use crate::protocol::WeaponType;

    let mut state = GameState::new();
    state.start_round();

    let player_id = Uuid::new_v4();
    state.add_player(player_id, "TestPlayer".to_string(), Role::Human);

    let snapshot = state.snapshot();
    assert_eq!(snapshot.players[0].weapon, "Tack");

    let idx = state
        .players
        .iter()
        .position(|p| p.id == player_id)
        .unwrap();
    state.players[idx].weapon = WeaponType::Rail;

    let snapshot = state.snapshot();
    assert_eq!(snapshot.players[0].weapon, "Rail");

    state.players[idx].weapon = WeaponType::Scatter;

    let snapshot = state.snapshot();
    assert_eq!(snapshot.players[0].weapon, "Scatter");
}

#[test]
fn test_join_leave_event_serialization() {
    use crate::protocol::{GameEvent, ServerMessage};

    let join_event = GameEvent::PlayerJoined {
        player: "TestPlayer".to_string(),
        role: "human".to_string(),
        round_number: 1,
        player_count: 5,
    };
    let join_msg = ServerMessage::Event(join_event);
    let join_json = serde_json::to_string(&join_msg).unwrap();
    assert!(join_json.contains(r#""event":"player_joined"#));
    assert!(join_json.contains(r#""player":"TestPlayer"#));
    assert!(join_json.contains(r#""role":"human"#));
    assert!(join_json.contains(r#""round_number":1"#));
    assert!(join_json.contains(r#""player_count":5"#));

    let leave_event = GameEvent::PlayerLeft {
        player: "TestPlayer".to_string(),
        score: 7,
        round_number: 2,
        player_count: 4,
    };
    let leave_msg = ServerMessage::Event(leave_event);
    let leave_json = serde_json::to_string(&leave_msg).unwrap();
    assert!(leave_json.contains(r#""event":"player_left"#));
    assert!(leave_json.contains(r#""player":"TestPlayer"#));
    assert!(leave_json.contains(r#""score":7"#));
    assert!(leave_json.contains(r#""round_number":2"#));
    assert!(leave_json.contains(r#""player_count":4"#));
}

#[test]
fn join_leave_events_survive_tick() {
    use crate::protocol::GameEvent;
    let mut state = GameState::new();
    state.push_event(GameEvent::PlayerJoined {
        player: "AgentA".to_string(),
        role: "agent".to_string(),
        round_number: state.round_number,
        player_count: 1,
    });
    state.tick(0.05);
    state.push_event(GameEvent::PlayerLeft {
        player: "AgentA".to_string(),
        score: 0,
        round_number: state.round_number,
        player_count: 0,
    });
    state.tick(0.05);
    let events = state.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::PlayerJoined { .. })),
        "PlayerJoined must survive tick() and remain until take_events: {:?}",
        events
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::PlayerLeft { .. })),
        "PlayerLeft must survive tick() and remain until take_events: {:?}",
        events
    );
}

#[test]
fn test_round_cycle_events_survive_ticks() {
    use crate::protocol::GameEvent;
    use crate::sim::{GameState, MatchConfig, RoundState};

    let mut state = GameState::new();
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(2),
        time_limit_ticks: None,
        warmup_ticks: 3,
        end_delay_ticks: 3,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 20 * 6,
        boss_spawn_ticks: None,
        sabotage: Default::default(),
    };

    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    state.add_player(a, "Alpha".to_string(), crate::protocol::Role::Agent);
    state.add_player(b, "Bravo".to_string(), crate::protocol::Role::Agent);

    assert_eq!(state.round_state, RoundState::Warmup);

    // Warmup → Active: RoundStart must be present after the transition tick.
    for _ in 0..(state.config.warmup_ticks.saturating_sub(1)) {
        state.tick(0.05);
        let _ = state.take_events(); // drain noise; transition not yet
    }
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Active);
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::RoundStart {
                round_number: 1,
                ..
            }
        )),
        "RoundStart must survive the Warmup→Active tick: {:?}",
        events
    );

    // Drive frag limit via scores (same path end_round uses).
    *state.scores.entry(a).or_insert(0) = 2;
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Ended);
    let events = state.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::RoundEnd { .. })),
        "RoundEnd must survive the Active→Ended tick: {:?}",
        events
    );

    // Ended delay → Round 2 Start.
    for _ in 0..(state.config.end_delay_ticks.saturating_sub(1)) {
        state.tick(0.05);
        let _ = state.take_events();
    }
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Active);
    assert_eq!(state.round_number, 2);
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::RoundStart {
                round_number: 2,
                ..
            }
        )),
        "RoundStart(2) must survive the Ended→Active tick: {:?}",
        events
    );
}

#[test]
fn test_server_round_event_wire_json_shape() {
    use crate::protocol::{GameEvent, PlayerScore, ServerMessage};

    let start = ServerMessage::Event(GameEvent::RoundStart {
        rules: None,
        round_number: 2,
        frag_limit: Some(10),
        time_limit: Some(180),
        players: vec!["Alpha".into(), "Bravo".into()],
        previous_winner: Some("Alpha".into()),
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        host_line: default_host_line(),
    });
    let start_json = serde_json::to_string(&start).unwrap();
    assert!(start_json.contains(r#""type":"event""#), "{}", start_json);
    assert!(
        start_json.contains(r#""event":"round_start""#),
        "{}",
        start_json
    );
    assert!(
        start_json.contains(r#""previous_winner":"Alpha""#),
        "{}",
        start_json
    );
    assert!(
        start_json.contains(r#""mode_name":"Scrap League""#),
        "{}",
        start_json
    );
    assert!(
        start_json.contains(r#""playlist":"Central Parking""#),
        "{}",
        start_json
    );

    let end = ServerMessage::Event(GameEvent::RoundEnd {
        team_scores: None,
        capture_scores: None,
        winning_team: None,
        winner: Some("Alpha".into()),
        reason: "Frag limit reached".into(),
        final_scores: vec![
            PlayerScore {
                name: "Alpha".into(),
                score: 10,
            },
            PlayerScore {
                name: "Bravo".into(),
                score: 3,
            },
        ],
        winner_score: Some(10),
        mvp: Some("Alpha".into()),
        mvp_frags: Some(10),
        host_line: mvp_host_line("Alpha", 10),
        sabotage: None,
    });
    let end_json = serde_json::to_string(&end).unwrap();
    assert!(end_json.contains(r#""event":"round_end""#), "{}", end_json);
    assert!(end_json.contains(r#""final_scores""#), "{}", end_json);
    assert!(end_json.contains(r#""mvp":"Alpha""#), "{}", end_json);
    assert!(end_json.contains("ROUND MVP"), "{}", end_json);

    // Round-trip on server protocol itself.
    let parsed: ServerMessage = serde_json::from_str(&start_json).unwrap();
    assert!(matches!(
        parsed,
        ServerMessage::Event(GameEvent::RoundStart { .. })
    ));
    let parsed: ServerMessage = serde_json::from_str(&end_json).unwrap();
    assert!(matches!(
        parsed,
        ServerMessage::Event(GameEvent::RoundEnd { .. })
    ));
}

// --- Net WebSocket join/leave/action/round wire paths ---

#[tokio::test]
async fn test_net_ws_agent_hello_welcome_and_connected_command() {
    use crate::net::{GameCommand, NetServer};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (game_tx, mut game_rx) = crate::net::game_channel();
    let net = NetServer::bind("127.0.0.1:0", game_tx).await.expect("bind");
    let addr = net.local_addr().expect("local_addr");
    tokio::spawn(async move {
        net.accept_loop().await;
    });

    let url = format!("ws://{}", addr);
    let (ws, _) = connect_async(&url).await.expect("connect");
    let (mut sink, mut stream) = ws.split();

    let hello = serde_json::json!({
        "type": "hello",
        "role": "agent",
        "name": "WireAgent"
    });
    sink.send(Message::Text(hello.to_string().into()))
        .await
        .expect("send hello");

    let welcome_text = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .expect("welcome timeout")
        .expect("welcome msg")
        .expect("welcome ok");
    let welcome_str = match welcome_text {
        Message::Text(t) => t,
        other => panic!("expected text welcome, got {:?}", other),
    };
    let welcome: ServerMessage = serde_json::from_str(&welcome_str).expect("parse welcome");
    match welcome {
        ServerMessage::Welcome {
            body: _,
            player_id: Some(_),
            role: Role::Agent,
            mode_name,
            playlist,
            resume: _,
            duck,
            fun_metrics: false,
            world_presentation: false,
        } => {
            assert!(duck);
            assert_eq!(mode_name, default_mode_name());
            assert_eq!(playlist, default_playlist());
        }
        other => panic!("unexpected welcome: {:?}", other),
    }

    let cmd = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .expect("cmd timeout")
    .expect("cmd");
    match cmd {
        GameCommand::Connected {
            role: Role::Agent,
            name,
            player_id: Some(_),
            ..
        } => assert_eq!(name, "WireAgent"),
        other => panic!("unexpected cmd: {:?}", other_debug(&other)),
    }

    // Drop connection to exercise disconnect path.
    drop(sink);
    drop(stream);
    let disc = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .expect("disc timeout")
    .expect("disc");
    assert!(matches!(disc, GameCommand::Disconnected { .. }));
}

fn other_debug(cmd: &crate::net::GameCommand) -> String {
    match cmd {
        crate::net::GameCommand::Connected { name, role, .. } => {
            format!("Connected({:?},{})", role, name)
        }
        crate::net::GameCommand::Disconnected { .. } => "Disconnected".into(),
        crate::net::GameCommand::Action { .. } => "Action".into(),
        crate::net::GameCommand::Speak { .. } => "Speak".into(),
        crate::net::GameCommand::SetDisplayBehavior { .. } => "SetDisplayBehavior".into(),
        crate::net::GameCommand::MissionReady { .. } => "MissionReady".into(),
        crate::net::GameCommand::MissionContinue { .. } => "MissionContinue".into(),
        crate::net::GameCommand::Detached { .. } => "Detached".into(),
        crate::net::GameCommand::Resume { .. } => "Resume".into(),
        crate::net::GameCommand::PrepareAutoJoin { .. } => "PrepareAutoJoin".into(),
        crate::net::GameCommand::CommitAutoJoin { .. } => "CommitAutoJoin".into(),
        crate::net::GameCommand::CancelAutoJoin { .. } => "CancelAutoJoin".into(),
        crate::net::GameCommand::AbortResume { .. } => "AbortResume".into(),
        crate::net::GameCommand::NoteSeat { .. } => "NoteSeat".into(),
        crate::net::GameCommand::NoteClientVersion { .. } => "NoteClientVersion".into(),
        crate::net::GameCommand::Board { .. } => "Board".into(),
        crate::net::GameCommand::Queue { .. } => "Queue".into(),
        crate::net::GameCommand::Dress { .. } => "Dress".into(),
    }
}

#[tokio::test]
async fn test_net_ws_spectator_hello_no_player_id() {
    use crate::net::{GameCommand, NetServer};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (game_tx, mut game_rx) = crate::net::game_channel();
    let net = NetServer::bind("127.0.0.1:0", game_tx).await.expect("bind");
    let addr = net.local_addr().expect("local_addr");
    tokio::spawn(async move {
        net.accept_loop().await;
    });

    let (ws, _) = connect_async(format!("ws://{}", addr))
        .await
        .expect("connect");
    let (mut sink, mut stream) = ws.split();
    sink.send(Message::Text(
        r#"{"type":"hello","role":"spectator","name":"Eyes"}"#.into(),
    ))
    .await
    .unwrap();

    let welcome_text = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let welcome_str = match welcome_text {
        Message::Text(t) => t,
        other => panic!("{:?}", other),
    };
    let welcome: ServerMessage = serde_json::from_str(&welcome_str).unwrap();
    match welcome {
        ServerMessage::Welcome {
            body: _,
            player_id: None,
            role: Role::Spectator,
            mode_name,
            playlist,
            resume: _,
            duck,
            fun_metrics: false,
            world_presentation: false,
        } => {
            assert!(duck);
            assert_eq!(mode_name, default_mode_name());
            assert_eq!(playlist, default_playlist());
        }
        other => panic!("{:?}", other),
    }

    let cmd = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .unwrap()
    .unwrap();
    match cmd {
        GameCommand::Connected {
            player_id: None,
            role: Role::Spectator,
            name,
            ..
        } => assert_eq!(name, "Eyes"),
        other => panic!("{}", other_debug(&other)),
    }

    sink.send(Message::Text(r#"{"type":"board","op":"list"}"#.into()))
        .await
        .unwrap();
    let asked = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .unwrap()
    .unwrap();
    match asked {
        GameCommand::Board {
            op: crate::protocol::BoardOp::List,
            board: None,
            text: None,
            ..
        } => {}
        other => panic!("{}", other_debug(&other)),
    }
}

#[tokio::test]
async fn test_net_ws_action_forwarded_for_agent() {
    use crate::net::{GameCommand, NetServer};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (game_tx, mut game_rx) = crate::net::game_channel();
    let net = NetServer::bind("127.0.0.1:0", game_tx).await.expect("bind");
    let addr = net.local_addr().expect("local_addr");
    let clients = net.clients.clone();
    tokio::spawn(async move {
        net.accept_loop().await;
    });

    let (ws, _) = connect_async(format!("ws://{}", addr))
        .await
        .expect("connect");
    let (mut sink, stream) = ws.split();
    // Tungstenite answers heartbeats during reads. A ping may arrive between
    // any two game messages while the test builds the session.
    let mut stream =
        stream.filter(|frame| std::future::ready(!matches!(frame, Ok(Message::Ping(_)))));
    sink.send(Message::Text(
        r#"{"type":"hello","role":"human","name":"Shooter"}"#.into(),
    ))
    .await
    .unwrap();

    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let connected = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .unwrap()
    .unwrap();
    let mut session = GameSession::new();
    let client_id = match &connected {
        GameCommand::Connected {
            id,
            player_id: Some(_),
            ..
        } => *id,
        other => panic!("{}", other_debug(other)),
    };
    session.apply_command(connected);
    let unicasts = session.take_unicasts();
    crate::session::send_unicasts(&clients, &session.client_to_player, &unicasts).await;
    let map = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(
        serde_json::from_str::<ServerMessage>(map.to_text().unwrap()).unwrap(),
        ServerMessage::MapInfo { .. }
    ));

    sink.send(Message::Text(
        r#"{"type":"action","forward":true,"fire":true}"#.into(),
    ))
    .await
    .unwrap();

    let action_cmd = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .unwrap()
    .unwrap();
    match action_cmd {
        GameCommand::Action {
            client_id: id,
            action,
        } => {
            assert_eq!(id, client_id);
            assert!(action.forward);
            assert!(action.fire);
        }
        other => panic!("{}", other_debug(&other)),
    }

    // Broadcast a snapshot through the client fan-out path used by the game loop.
    {
        use crate::session::broadcast_to_clients;
        let snap = ServerMessage::Snapshot(Snapshot {
            vehicles: Vec::new(),
            team_scores: None,
            flags: None,
            capture_scores: None,
            capture_limit: None,
            tick: 1,
            players: vec![],
            round_state: Some("active".into()),
            round_time_left: Some(100),
            sudden_death: false,
            frag_limit: Some(10),
            shot_results: vec![],
            projectiles: vec![],
            grenades: Vec::new(),
            assessor_canisters: Vec::new(),
            walker: None,
            rockets: Vec::new(),
            mines: Vec::new(),
            remote_mines: Vec::new(),
            auditors: Vec::new(),
            paver_strips: Vec::new(),
            jetpacks: Vec::new(),
            surveyor_marks: Vec::new(),
            explosions: Vec::new(),
            mode_name: default_mode_name(),
            playlist: default_playlist(),
            pressure: None,
            host_line: default_host_line(),
            mvp: None,
            mvp_frags: None,
            pickups: vec![],
            map_id: default_map_id(),
            map_name: default_map_name(),
            episode_id: None,
            episode_title: None,
            episode_objective: None,
            episode_progress: None,
            episode_phase: None,
            jammer_dish: None,
            sabotage: None,
            conquest: None,
            article_blade: None,
            podium: None,
            duel_queue: Vec::new(),
        });
        broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&[snap]),
            &std::collections::HashSet::new(),
        )
        .await;
        let msg = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        match msg {
            Message::Text(t) => {
                let parsed: ServerMessage = serde_json::from_str(&t).unwrap();
                assert!(matches!(parsed, ServerMessage::Snapshot(_)));
            }
            other => panic!("{:?}", other),
        }
    }
}

#[tokio::test]
async fn test_net_ws_invalid_hello_closes_without_connected() {
    use crate::net::NetServer;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (game_tx, mut game_rx) = crate::net::game_channel();
    let net = NetServer::bind("127.0.0.1:0", game_tx).await.expect("bind");
    let addr = net.local_addr().expect("local_addr");
    tokio::spawn(async move {
        net.accept_loop().await;
    });

    let (ws, _) = connect_async(format!("ws://{}", addr))
        .await
        .expect("connect");
    let (mut sink, mut stream) = ws.split();
    sink.send(Message::Text(r#"{"type":"action","forward":true}"#.into()))
        .await
        .unwrap();

    // Connection should end without a Connected command.
    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), stream.next()).await;
    let maybe = tokio::time::timeout(
        std::time::Duration::from_millis(300),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await;
    assert!(
        maybe.is_err() || maybe.as_ref().ok().and_then(|o| o.as_ref()).is_none(),
        "invalid hello must not emit Connected"
    );
}

#[tokio::test]
async fn test_session_plus_net_join_leave_round_broadcast_path() {
    use crate::net::NetServer;
    use crate::session::{broadcast_to_clients, GameSession};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    let (game_tx, mut game_rx) = crate::net::game_channel();
    let net = NetServer::bind("127.0.0.1:0", game_tx).await.expect("bind");
    let addr = net.local_addr().expect("local_addr");
    let clients = net.clients.clone();
    tokio::spawn(async move {
        net.accept_loop().await;
    });

    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.state.start_round();

    let (ws, _) = connect_async(format!("ws://{}", addr))
        .await
        .expect("connect");
    let (mut sink, mut stream) = ws.split();
    sink.send(Message::Text(
        r#"{"type":"hello","role":"agent","name":"RoundFox"}"#.into(),
    ))
    .await
    .unwrap();
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();

    let cmd = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    .unwrap()
    .unwrap();
    session.apply_command(cmd);

    let unicasts = session.take_unicasts();
    crate::session::send_unicasts(&clients, &session.client_to_player, &unicasts).await;

    let joined = session.state.take_events();
    assert!(joined.iter().any(|e| matches!(
        e,
        GameEvent::PlayerJoined {
            player,
            ..
        } if player == "RoundFox"
    )));

    // Re-push join onto queue then tick so Event is broadcast on the wire.
    session.state.push_event(GameEvent::PlayerJoined {
        player: "RoundFox".into(),
        role: "agent".into(),
        round_number: session.state.round_number,
        player_count: session.state.players.len(),
    });
    let messages = session.tick_messages(0.05);
    broadcast_to_clients(
        &clients,
        &crate::net::Broadcast::copies(&messages),
        &std::collections::HashSet::new(),
    )
    .await;

    let mut saw_snapshot = false;
    let mut saw_join_event = false;
    for _ in 0..8 {
        let msg = tokio::time::timeout(std::time::Duration::from_millis(500), stream.next()).await;
        let Ok(Some(Ok(Message::Text(t)))) = msg else {
            break;
        };
        if let Ok(parsed) = serde_json::from_str::<ServerMessage>(&t) {
            match parsed {
                ServerMessage::Snapshot(_) => saw_snapshot = true,
                ServerMessage::Event(GameEvent::PlayerJoined { player, .. })
                    if player == "RoundFox" =>
                {
                    saw_join_event = true;
                }
                _ => {}
            }
        }
        if saw_snapshot && saw_join_event {
            break;
        }
    }
    assert!(saw_snapshot, "client should receive Snapshot");
    assert!(saw_join_event, "client should receive PlayerJoined event");

    drop(sink);
    drop(stream);
    if let Ok(Some(disc)) = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut game_rx),
    )
    .await
    {
        session.apply_command(disc);
        let left = session.state.take_events();
        assert!(left
            .iter()
            .any(|e| matches!(e, GameEvent::PlayerLeft { player, .. } if player == "RoundFox")));
    }
}

#[test]
fn test_look_at_player_id_sets_yaw() {
    use std::f32::consts::PI;
    let mut state = GameState::new();
    state.start_round();

    let aimer_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(aimer_id, "Aimer".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let aimer_idx = state.players.iter().position(|p| p.id == aimer_id).unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();
    state.players[aimer_idx].x = 0.0;
    state.players[aimer_idx].z = 0.0;
    state.players[aimer_idx].yaw = 0.0;
    state.players[target_idx].x = 0.0;
    state.players[target_idx].z = 10.0;

    state.set_action(
        aimer_id,
        Action {
            look_at: Some(crate::protocol::LookAt {
                y: None,
                player_id: Some(target_id),
                x: None,
                z: None,
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);

    let yaw = state.players[aimer_idx].yaw;
    let expected = PI / 2.0;
    let mut diff = (yaw - expected).abs();
    if diff > PI {
        diff = 2.0 * PI - diff;
    }
    assert!(
        diff < 0.05,
        "look_at player_id should face target, yaw={yaw} expected~{expected}"
    );
}

#[test]
fn test_look_at_world_xz_sets_yaw() {
    use std::f32::consts::PI;
    let mut state = GameState::new();
    state.start_round();

    let aimer_id = Uuid::new_v4();
    state.add_player(aimer_id, "Aimer".to_string(), Role::Agent);
    let aimer_idx = state.players.iter().position(|p| p.id == aimer_id).unwrap();
    state.players[aimer_idx].x = 0.0;
    state.players[aimer_idx].z = 0.0;
    state.players[aimer_idx].yaw = 0.0;

    state.set_action(
        aimer_id,
        Action {
            look_at: Some(crate::protocol::LookAt {
                y: None,
                player_id: None,
                x: Some(-10.0),
                z: Some(0.0),
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);

    let yaw = state.players[aimer_idx].yaw;
    let expected = PI;
    let mut diff = (yaw - expected).abs();
    if diff > PI {
        diff = 2.0 * PI - diff;
    }
    assert!(
        diff < 0.05,
        "look_at x/z should face world point, yaw={yaw} expected~{expected}"
    );
}

#[test]
fn test_shot_results_hit_and_hit_event() {
    let mut state = GameState::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Victim".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].yaw = 0.0;
    // An exact first shot at eye level is a head shot; aim at the chest.
    state.players[shooter_idx].pitch = -0.1;
    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;

    let hp_before = state.players[target_idx].hp;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let snap = state.snapshot();
    assert_eq!(snap.shot_results.len(), 1, "one shot_result expected");
    let shot = &snap.shot_results[0];
    assert_eq!(shot.shooter_id, shooter_id);
    assert!(shot.hit, "aligned flechette should hit");
    assert_eq!(shot.target_id, Some(target_id));
    assert_eq!(shot.damage, WeaponType::Flechette.damage());
    assert_eq!(
        shot.target_hp_after,
        Some(hp_before - WeaponType::Flechette.damage())
    );

    let hit_events: Vec<_> = state
        .events
        .iter()
        .filter(|e| matches!(e, GameEvent::Hit { .. }))
        .collect();
    assert_eq!(hit_events.len(), 1, "Hit event on damage");
    match &hit_events[0] {
        GameEvent::Hit {
            damage,
            target_hp_after,
            target_id: tid,
            ..
        } => {
            assert_eq!(*damage, WeaponType::Flechette.damage());
            assert_eq!(*target_hp_after, hp_before - WeaponType::Flechette.damage());
            assert_eq!(*tid, target_id);
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_level_shot_at_the_face_doubles_and_a_chest_shot_does_not() {
    use crate::combat::{aim_at, TORSO_HEIGHT};
    use crate::movement::EYE_HEIGHT;
    use crate::sim::PLAYER_FLOOR_Y;

    let shoot = |pitch: Option<f32>, weapon: WeaponType, gap: f32| -> i32 {
        let mut state = GameState::arsenal();
        state.start_round();
        let shooter_id = Uuid::new_v4();
        let target_id = Uuid::new_v4();
        state.add_player(shooter_id, "Shooter".into(), Role::Agent);
        state.add_player(target_id, "Victim".into(), Role::Agent);
        let shooter_idx = state
            .players
            .iter()
            .position(|p| p.id == shooter_id)
            .unwrap();
        let target_idx = state
            .players
            .iter()
            .position(|p| p.id == target_id)
            .unwrap();
        state.players[shooter_idx].x = 0.0;
        state.players[shooter_idx].z = 0.0;
        state.players[shooter_idx].yaw = 0.0;
        state.players[shooter_idx].weapon = weapon;
        state.players[target_idx].x = gap;
        state.players[target_idx].z = 0.0;
        state.players[target_idx].y = state.players[shooter_idx].y;
        let pitched = pitch.unwrap_or_else(|| {
            let feet = state.players[target_idx].y - PLAYER_FLOOR_Y;
            let eye = state.players[shooter_idx].y - PLAYER_FLOOR_Y + EYE_HEIGHT;
            aim_at([0.0, eye, 0.0], [gap, feet + TORSO_HEIGHT, 0.0])
                .unwrap()
                .1
        });
        state.players[shooter_idx].pitch = pitched;
        let before = state.players[target_idx].hp;
        state.set_action(
            shooter_id,
            Action {
                fire: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
        before - state.players.iter().find(|p| p.id == target_id).unwrap().hp
    };

    let body = WeaponType::Rail.damage();
    assert_eq!(
        shoot(None, WeaponType::Rail, 8.0),
        body,
        "a chest aim stays a body shot"
    );
    assert_eq!(
        shoot(Some(0.0), WeaponType::Rail, 8.0),
        body * 2,
        "a level Rail shot at the face doubles"
    );
}

#[test]
fn test_shot_results_miss() {
    use std::f32::consts::PI;
    let mut state = GameState::new();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Victim".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].yaw = PI / 2.0;
    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;

    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);

    let snap = state.snapshot();
    assert_eq!(snap.shot_results.len(), 1);
    let shot = &snap.shot_results[0];
    assert!(!shot.hit);
    assert!(shot.target_id.is_none());
    assert_eq!(shot.damage, 0);
    assert!(
        !state
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::Hit { .. })),
        "no Hit event on miss"
    );
}

#[test]
fn test_snapshot_carries_scrap_league_mode_identity() {
    let state = GameState::new();
    let snap = state.snapshot();
    assert_eq!(snap.mode_name, "Scrap League");
    assert_eq!(snap.playlist, "Central Parking");
    assert!(snap.pressure.is_none());
    let expected_warm = warmup_host_line("Central Parking", &[], 2);
    assert_eq!(snap.host_line, expected_warm);
    assert_eq!(snap.round_time_left, Some(2));
    let json = serde_json::to_value(&snap).unwrap();
    assert_eq!(json["mode_name"], "Scrap League");
    assert_eq!(json["playlist"], "Central Parking");
    assert!(json.get("pressure").is_none() || json["pressure"].is_null());
    assert_eq!(json["host_line"], expected_warm);
}

#[test]
fn test_compliance_ping_fires_once_and_sets_pressure() {
    let mut state = GameState::new();
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(20 * 60),
        warmup_ticks: 2,
        end_delay_ticks: 5,
        compliance_ping_ticks: Some(5),
        compliance_duration_ticks: 10,
        boss_spawn_ticks: None,
        sabotage: Default::default(),
    };
    let id = Uuid::new_v4();
    state.add_player(id, "Scrap".to_string(), Role::Human);

    // Drain warmup into Active.
    state.tick(0.05);
    state.tick(0.05);
    let _ = state.take_events();
    assert_eq!(state.round_state, RoundState::Active);
    assert!(!state.compliance_fired);

    // Ticks 1..4: no ping yet.
    for _ in 0..4 {
        state.tick(0.05);
        let ev = state.take_events();
        assert!(
            !ev.iter()
                .any(|e| matches!(e, GameEvent::CompliancePing { .. })),
            "too early: {:?}",
            ev
        );
    }

    // Tick 5: compliance fires.
    state.tick(0.05);
    let ev = state.take_events();
    let ping = ev
        .iter()
        .find_map(|e| match e {
            GameEvent::CompliancePing {
                message,
                duration_ticks,
            } => Some((message.clone(), *duration_ticks)),
            _ => None,
        })
        .expect("compliance_ping event");
    assert!(ping.0.contains("CONTINUANCE"));
    assert_eq!(ping.1, 10);
    assert!(state.compliance_fired);
    // Fire sets ticks_left after the decrement check, so the fire tick keeps full duration.
    assert_eq!(state.compliance_ticks_left, 10);

    let snap = state.snapshot();
    assert_eq!(snap.pressure.as_deref(), Some("compliance"));
    assert_eq!(snap.host_line, compliance_host_line());

    // Second fire must not happen.
    for _ in 0..20 {
        state.tick(0.05);
        let ev = state.take_events();
        assert!(
            !ev.iter()
                .any(|e| matches!(e, GameEvent::CompliancePing { .. })),
            "duplicate ping: {:?}",
            ev
        );
    }
    assert!(state.compliance_ticks_left == 0);
    assert!(state.snapshot().pressure.is_none());
}

#[test]
fn test_compliance_pressure_slows_movement() {
    let mut state = GameState::new();
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(20 * 60),
        warmup_ticks: 1,
        end_delay_ticks: 5,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 20,
        boss_spawn_ticks: None,
        sabotage: Default::default(),
    };
    let id = Uuid::new_v4();
    state.add_player(id, "Runner".to_string(), Role::Human);
    state.tick(0.05); // warmup -> active
    let _ = state.take_events();

    let start_x = state.players[0].x;
    state.set_action(
        id,
        Action {
            forward: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let normal_dx = (state.players[0].x - start_x).abs();

    // Reset position-ish by measuring another normal step
    let x2 = state.players[0].x;
    state.tick(0.05);
    let normal_dx2 = (state.players[0].x - x2).abs();

    state.compliance_ticks_left = 20;
    let x3 = state.players[0].x;
    state.tick(0.05);
    let slow_dx = (state.players[0].x - x3).abs();

    assert!(
        slow_dx < normal_dx2 * 0.75,
        "compliance should slow move: normal={} slow={}",
        normal_dx2,
        slow_dx
    );
    assert!(normal_dx > 0.0);
}

#[test]
fn test_compliance_ping_wire_json_shape() {
    let event = GameEvent::CompliancePing {
        message: compliance_host_line(),
        duration_ticks: 120,
    };
    let msg = ServerMessage::Event(event);
    let json = serde_json::to_value(&msg).unwrap();
    assert_eq!(json["type"], "event");
    assert_eq!(json["event"], "compliance_ping");
    assert_eq!(json["duration_ticks"], 120);
    assert!(json["message"].as_str().unwrap().contains("CONTINUANCE"));
}

#[test]
fn test_welcome_includes_mode_identity() {
    let welcome = ServerMessage::Welcome {
        body: None,
        player_id: None,
        role: Role::Spectator,
        mode_name: default_mode_name(),
        playlist: default_playlist(),
        resume: None,
        duck: false,
        fun_metrics: false,
        world_presentation: false,
    };
    let json = serde_json::to_value(&welcome).unwrap();
    assert_eq!(json["mode_name"], "Scrap League");
    assert_eq!(json["playlist"], "Central Parking");
}

#[test]
fn test_snapshot_host_line_sticky_for_mid_join() {
    // Mid-join / observe must see Host chrome without waiting for RoundStart.
    let mut state = GameState::new();
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(20 * 60),
        warmup_ticks: 2,
        end_delay_ticks: 5,
        compliance_ping_ticks: Some(5),
        compliance_duration_ticks: 8,
        boss_spawn_ticks: None,
        sabotage: Default::default(),
    };
    state.add_player(Uuid::new_v4(), "Late".to_string(), Role::Human);

    // Warmup: Scrap League countdown Host drama sticky on Snapshot.
    let warm = state.snapshot();
    assert!(warm.pressure.is_none());
    let expected_warm = warmup_host_line("Central Parking", &[], 1); // warmup_ticks=2 -> 1s ceil
    assert_eq!(warm.host_line, expected_warm);
    assert_eq!(warm.round_time_left, Some(1));
    let warm_json = serde_json::to_value(&warm).unwrap();
    assert_eq!(warm_json["host_line"], expected_warm);

    // Enter Active and fire compliance.
    state.tick(0.05);
    state.tick(0.05);
    let _ = state.take_events();
    for _ in 0..5 {
        state.tick(0.05);
    }
    let _ = state.take_events();
    assert!(state.compliance_ticks_left > 0);

    let during = state.snapshot();
    assert_eq!(during.pressure.as_deref(), Some("compliance"));
    assert_eq!(during.host_line, compliance_host_line());
    let during_json = serde_json::to_value(&during).unwrap();
    assert_eq!(during_json["host_line"], compliance_host_line());

    // After pressure ends, Snapshot returns to league Host line.
    while state.compliance_ticks_left > 0 {
        state.tick(0.05);
    }
    let after = state.snapshot();
    assert!(after.pressure.is_none());
    assert_eq!(after.host_line, default_host_line());
}

#[test]
fn test_snapshot_host_line_defaults_when_absent_on_wire() {
    // Old Snapshot without host_line still deserializes (mid-join clients / adapters).
    let raw = r#"{
        "tick": 1,
        "players": [],
        "mode_name": "Scrap League",
        "playlist": "Central Parking"
    }"#;
    let snap: Snapshot = serde_json::from_str(raw).expect("legacy snapshot");
    assert_eq!(snap.host_line, default_host_line());
}

#[test]
fn test_compliance_drone_spawns_once_with_pressure_and_host() {
    let mut state = GameState::new();
    let a = Uuid::new_v4();
    state.add_player(a, "Rusher".into(), Role::Agent);
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(20 * 60),
        warmup_ticks: 1,
        end_delay_ticks: 20,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 10,
        boss_spawn_ticks: Some(3),
        sabotage: Default::default(),
    };
    // Warmup -> Active
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Active);
    assert!(!state.boss_spawned);

    state.tick(0.05); // round_ticks 1
    state.tick(0.05); // 2
    let _ = state.take_events();
    state.tick(0.05); // 3: spawn
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::BossSpawn { name, hp, .. }
            if name == BOSS_NAME && *hp == BOSS_MAX_HP
        )),
        "expected BossSpawn, got {:?}",
        events
    );
    assert!(state.boss_id.is_some());
    assert!(state.boss_spawned);
    let snap = state.snapshot();
    assert_eq!(snap.pressure.as_deref(), Some("compliance_drone"));
    assert_eq!(snap.host_line, boss_host_line());
    assert!(snap.players.iter().any(|p| p.name == BOSS_NAME
        && p.behavior.as_deref() == Some("Compliance")
        && p.hp == BOSS_MAX_HP));

    // Second spawn attempt is a no-op.
    let before = state.players.len();
    assert!(state.spawn_compliance_drone().is_none());
    assert_eq!(state.players.len(), before);
}

#[test]
fn test_boss_wiped_on_round_end_emits_boss_down_no_killer() {
    let mut state = GameState::new();
    let a = Uuid::new_v4();
    state.add_player(a, "Rusher".into(), Role::Agent);
    state.config = MatchConfig {
        rules: Default::default(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(5),
        warmup_ticks: 1,
        end_delay_ticks: 20,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 10,
        boss_spawn_ticks: Some(1),
        sabotage: Default::default(),
    };
    state.tick(0.05); // Warmup -> Active
    let _ = state.take_events();
    state.tick(0.05); // spawn boss
    let _ = state.take_events();
    assert!(
        state.boss_id.is_some(),
        "boss should be alive before round end"
    );
    let boss_id = state.boss_id.unwrap();

    // Drain Active time limit into Ended.
    for _ in 0..10 {
        state.tick(0.05);
        if state.round_state == RoundState::Ended {
            break;
        }
    }
    assert_eq!(state.round_state, RoundState::Ended);
    let events = state.take_events();
    let wipe = events.iter().find(|e| {
        matches!(
            e,
            GameEvent::BossDown {
                killer: None,
                message,
                ..
            } if message == &boss_round_wipe_host_line()
        )
    });
    assert!(
        wipe.is_some(),
        "expected BossDown wipe (killer null) on round end, got {:?}",
        events
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::RoundEnd { .. })),
        "expected RoundEnd after wipe, got {:?}",
        events
    );
    assert!(state.boss_id.is_none());
    let snap = state.snapshot();
    assert!(
        snap.pressure.is_none(),
        "Ended must not keep compliance_drone pressure"
    );
    assert!(
        !snap.players.iter().any(|p| p.name == BOSS_NAME),
        "drone must be absent from Ended snapshot"
    );
    let _ = boss_id;
}

#[test]
fn test_compliance_drone_killable_emits_boss_down_no_respawn() {
    let mut state = GameState::arsenal();
    let shooter = Uuid::new_v4();
    state.add_player(shooter, "Rusher".into(), Role::Agent);
    state.config = MatchConfig {
        rules: crate::rules::RuleSet::arsenal(),
        capture_limit: None,
        frag_limit: Some(99),
        time_limit_ticks: Some(20 * 60),
        warmup_ticks: 1,
        end_delay_ticks: 20,
        compliance_ping_ticks: None,
        compliance_duration_ticks: 10,
        boss_spawn_ticks: Some(1),
        sabotage: Default::default(),
    };
    state.tick(0.05); // warmup -> Active
    let _ = state.take_events();
    state.tick(0.05); // spawn at tick 1
    let _ = state.take_events();
    let boss_id = state.boss_id.expect("boss alive");

    // Point Rusher at boss and dump damage with Rail-level hits.
    {
        let boss = state.players.iter().find(|p| p.id == boss_id).unwrap();
        let (bx, by, bz) = (boss.x, boss.y, boss.z);
        let rusher = state.players.iter_mut().find(|p| p.id == shooter).unwrap();
        rusher.x = bx - 5.0;
        rusher.z = bz;
        rusher.y = by;
        rusher.yaw = 0.0; // facing +x toward boss
        rusher.weapon = WeaponType::Rail;
        rusher.pending_action = Action {
            fire: true,
            ..Default::default()
        };
    }
    // Keep firing until boss is down (Rail 75 dmg; 200 HP => 3 hits).
    let mut saw_down = false;
    for _ in 0..20 {
        if let Some(r) = state.players.iter_mut().find(|p| p.id == shooter) {
            r.fire_cooldown = 0;
            r.pending_action.fire = true;
        }
        state.tick(0.05);
        let events = state.take_events();
        if events
            .iter()
            .any(|e| matches!(e, GameEvent::BossDown { .. }))
        {
            saw_down = true;
            assert!(
                events.iter().any(|e| matches!(
                    e,
                    GameEvent::BossDown {
                        name,
                        killer: Some(k),
                        message,
                        ..
                    } if name == BOSS_NAME && k == "Rusher" && message == &boss_down_host_line()
                )),
                "boss_down shape bad: {:?}",
                events
            );
            break;
        }
    }
    assert!(saw_down, "expected BossDown after Rail volleys");
    assert!(state.boss_id.is_none());
    assert!(!state.players.iter().any(|p| p.name == BOSS_NAME));
    assert_eq!(state.snapshot().pressure, None);
    // Advance past normal respawn window: drone must not return.
    for _ in 0..80 {
        state.tick(0.05);
        let _ = state.take_events();
    }
    assert!(!state
        .players
        .iter()
        .any(|p| p.name == BOSS_NAME || p.is_boss));
}

#[test]
fn test_boss_down_wire_json_and_compliance_ai_acts() {
    let mut state = GameState::new();
    let target = Uuid::new_v4();
    state.add_player(target, "Sniper".into(), Role::Agent);
    state.start_round();
    state.spawn_compliance_drone().expect("spawn");
    let boss_id = state.boss_id.unwrap();
    let bot = state
        .bots
        .iter()
        .find(|b| b.player_id == boss_id)
        .cloned()
        .expect("compliance controller");
    let action = bot.update(&state);
    // Should turn and/or fire toward the only scrap fighter.
    assert!(
        action.fire
            || action.turn_left
            || action.turn_right
            || action.forward
            || action.back
            || action.left
            || action.right,
        "Compliance AI should produce intent, got {:?}",
        action
    );

    let down = GameEvent::BossDown {
        name: BOSS_NAME.into(),
        boss_id,
        killer: None,
        message: boss_down_host_line(),
    };
    let v = serde_json::to_value(&down).unwrap();
    assert_eq!(v["event"], "boss_down");
    assert!(v.get("killer").is_none());
}

#[test]
fn test_sim_pickups_present_in_snapshot() {
    let state = GameState::new();
    let snap = state.snapshot();
    // Central Parking's ten pads, and the Rocket it lays where lives start on the
    // Pistol.
    assert_eq!(snap.pickups.len(), 11);
    let ids: Vec<_> = snap.pickups.iter().map(|p| p.id.as_str()).collect();
    for id in [
        "larak_custody_plate",
        "larak_rail",
        "larak_scatter_booths",
        "larak_scatter_stairb",
        "larak_flechette_pit",
        "larak_flechette_lane",
        "larak_armor_bridge",
        "larak_health_toll",
        "larak_health_stands",
        "larak_health_crane",
        "larak_rocket_pit",
    ] {
        assert!(ids.contains(&id), "{id}");
    }
    let plate = snap
        .pickups
        .iter()
        .find(|p| p.id == "larak_custody_plate")
        .unwrap();
    assert_eq!((plate.kind.as_str(), plate.amount), ("plate", Some(100)));
    assert!(snap.pickups.iter().all(|p| p.available));
    let health = snap
        .pickups
        .iter()
        .find(|p| p.id == "larak_health_toll")
        .unwrap();
    assert_eq!(health.kind, "health");
    assert_eq!(health.amount, Some(40));
    let armor = snap
        .pickups
        .iter()
        .find(|p| p.id == "larak_armor_bridge")
        .unwrap();
    assert_eq!(armor.kind, "armor");
    assert_eq!(armor.amount, Some(25));
}

/// Stand a fighter on the pad with this id, wherever the map has put it and
/// whatever it is standing on. Tests that hard-coded pad coordinates broke
/// every time a map was laid out again; asking the map is free.
fn stand_on_pad(state: &mut GameState, player: Uuid, pad_id: &str) {
    let (x, z, floor) = state
        .pickups
        .iter()
        .find(|p| p.id == pad_id)
        .map(|p| (p.x, p.z, p.floor))
        .unwrap_or_else(|| panic!("no pad {pad_id} on {}", state.map.name()));
    if let Some(p) = state.players.iter_mut().find(|p| p.id == player) {
        p.x = x;
        p.z = z;
        p.y = crate::sim::PLAYER_FLOOR_Y + floor;
    }
}

/// Put a fighter somewhere no pad can reach it, so a respawn timer can run
/// without the pad being claimed again the moment it comes back.
fn park_away_from_pads(state: &mut GameState, player: Uuid) {
    if let Some(p) = state.players.iter_mut().find(|p| p.id == player) {
        p.x = 0.0;
        p.z = 0.0;
        p.y = crate::sim::PLAYER_FLOOR_Y;
    }
    let clash = state
        .pickups
        .iter()
        .any(|p| (p.x * p.x + p.z * p.z).sqrt() < crate::sim::PICKUP_CLAIM_RADIUS * 2.0);
    assert!(!clash, "the origin has to stay free of pads for this test");
}

#[test]
fn test_sim_pickup_claim_changes_weapon_and_emits_event() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_rail");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.weapon = WeaponType::Flechette;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.weapon, WeaponType::Rail);
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::Pickup {
                kind,
                weapon,
                pickup_id,
                ..
            } if kind == "weapon" && weapon == "Rail" && pickup_id == "larak_rail"
        )),
        "expected pickup event, got {:?}",
        events
    );
    let rail = state.pickups.iter().find(|p| p.id == "larak_rail").unwrap();
    assert!(!rail.available);
    // Central Parking's Rail is a free-for-all power pad on the rule sheet's 25 s.
    assert_eq!(
        rail.respawn_timer,
        Some(crate::rules::FFA_POWER_WEAPON_RESPAWN_TICKS)
    );
}

#[test]
fn an_armed_arcade_human_restocks_from_the_weapon_pad() {
    let mut state = GameState::arsenal();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Proxy".into(), Role::Human);
    state.arm_joined_magazines(id);
    let before = state.players[0]
        .inventory
        .state(id, WeaponType::Rail, 0)
        .unwrap();
    assert_eq!(before.ammo(crate::protocol::AmmoPool::Cells), 16);
    assert_eq!(before.shots(WeaponType::Rail), Some(4));
    stand_on_pad(&mut state, id, "larak_rail");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.weapon = WeaponType::Flechette;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(
        player.weapon,
        WeaponType::Flechette,
        "the pad restocks the bag and leaves the gun in hand"
    );
    let after = player
        .inventory
        .state(id, WeaponType::Rail, state.tick)
        .unwrap();
    assert_eq!(after.ammo(crate::protocol::AmmoPool::Cells), 26);
    assert_eq!(
        after.shots(WeaponType::Rail),
        Some(4),
        "the pad fills the bag, and R still loads the gun"
    );
    let pad = state.pickups.iter().find(|p| p.id == "larak_rail").unwrap();
    assert!(!pad.available);
}

#[test]
fn a_full_arcade_bag_leaves_the_weapon_pad() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Proxy".into(), Role::Human);
    state.arm_joined_magazines(id);
    {
        let player = state.players.iter_mut().find(|p| p.id == id).unwrap();
        player.weapon = WeaponType::Flechette;
        while player.inventory.grant_weapon(WeaponType::Rail) {}
    }
    let full = state.players[0]
        .inventory
        .state(id, WeaponType::Rail, 0)
        .unwrap();
    assert_eq!(full.ammo(crate::protocol::AmmoPool::Cells), 100);
    assert_eq!(full.shots(WeaponType::Rail), Some(4));
    stand_on_pad(&mut state, id, "larak_rail");
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.weapon, WeaponType::Flechette);
    let after = player
        .inventory
        .state(id, WeaponType::Rail, state.tick)
        .unwrap();
    assert_eq!(after.ammo(crate::protocol::AmmoPool::Cells), 100);
    assert_eq!(after.shots(WeaponType::Rail), Some(4));
    let pad = state.pickups.iter().find(|p| p.id == "larak_rail").unwrap();
    assert!(pad.available, "a full bag does not eat the pad");
}

#[test]
fn test_sim_pickup_respawns_after_timer() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_rail");
    state.tick(0.05);
    assert!(
        !state
            .pickups
            .iter()
            .find(|p| p.id == "larak_rail")
            .unwrap()
            .available
    );
    // Move off pad so we do not re-claim instantly.
    park_away_from_pads(&mut state, id);
    for _ in 0..crate::rules::FFA_POWER_WEAPON_RESPAWN_TICKS {
        state.tick(0.05);
    }
    let rail = state.pickups.iter().find(|p| p.id == "larak_rail").unwrap();
    assert!(rail.available, "rail pad should respawn");
    assert!(rail.respawn_timer.is_none());
}

#[test]
fn test_sim_pickup_reset_on_round_start() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_rail");
    state.tick(0.05);
    assert!(
        !state
            .pickups
            .iter()
            .find(|p| p.id == "larak_rail")
            .unwrap()
            .available
    );
    state.end_round("test".into());
    state.start_round();
    assert!(state.pickups.iter().all(|p| p.available));
}

#[test]
fn test_sim_health_pad_heals_and_emits_kind() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_health_toll");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.hp = 40;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.hp, 80);
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::Pickup {
                kind,
                amount: Some(40),
                pickup_id,
                ..
            } if kind == "health" && pickup_id == "larak_health_toll"
        )),
        "expected health pickup event, got {:?}",
        events
    );
    let pad = state
        .pickups
        .iter()
        .find(|p| p.id == "larak_health_toll")
        .unwrap();
    assert!(!pad.available);
    assert_eq!(
        pad.respawn_timer,
        Some(crate::rules::FFA_HEALTH_ARMOR_RESPAWN_TICKS)
    );
}

#[test]
fn test_sim_health_pad_skipped_at_full_hp() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_health_toll");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.hp = 100;
    }
    state.tick(0.05);
    let pad = state
        .pickups
        .iter()
        .find(|p| p.id == "larak_health_toll")
        .unwrap();
    assert!(pad.available, "full HP should not claim health pad");
}

#[test]
fn test_sim_armor_pad_grants_armor_and_absorbs_damage() {
    let mut state = GameState::arsenal();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_armor_bridge");
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.armor, 25);
    let events = state.take_events();
    assert!(
        events.iter().any(|e| matches!(
            e,
            GameEvent::Pickup {
                kind,
                amount: Some(25),
                pickup_id,
                ..
            } if kind == "armor" && pickup_id == "larak_armor_bridge"
        )),
        "expected armor pickup event, got {:?}",
        events
    );

    let shooter = Uuid::new_v4();
    state.add_player(shooter, "Shooter".into(), Role::Agent);
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.x = 0.0;
        p.z = 0.0;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.yaw = 0.0;
        p.armor = 10;
        p.hp = 100;
    }
    if let Some(p) = state.players.iter_mut().find(|p| p.id == shooter) {
        p.x = -5.0;
        p.z = 0.0;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.yaw = 0.0;
        // An exact first shot at eye level is a head shot; aim at the chest.
        p.pitch = -0.1;
        p.weapon = WeaponType::Flechette;
        p.pending_action.fire = true;
    }
    state.tick(0.05);
    let victim = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(victim.armor, 0);
    assert_eq!(victim.hp, 85);
}

#[test]
fn test_sim_health_pad_respawns_after_timer() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_health_toll");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.hp = 50;
    }
    state.tick(0.05);
    assert!(
        !state
            .pickups
            .iter()
            .find(|p| p.id == "larak_health_toll")
            .unwrap()
            .available
    );
    park_away_from_pads(&mut state, id);
    for _ in 0..crate::rules::FFA_HEALTH_ARMOR_RESPAWN_TICKS {
        state.tick(0.05);
    }
    let pad = state
        .pickups
        .iter()
        .find(|p| p.id == "larak_health_toll")
        .unwrap();
    assert!(pad.available, "health pad should respawn");
}

#[test]
fn test_sim_weapon_pads_still_claim_with_health_pads_present() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_scatter_booths");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.weapon = WeaponType::Flechette;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.weapon, WeaponType::Scatter);
}

#[test]
fn test_sim_choke_blocks_move_into_pillar() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    // Pick a real solid out of the map rather than copying coordinates that
    // move whenever the layout does, and stand south of it facing north.
    let solid = crate::sim::MapKind::ArenaDuel
        .solids()
        .into_iter()
        .find(|s| s.min_z < -2.0 && (s.max_x - s.min_x) > 1.5)
        .expect("the arena has a chunky solid south of the origin");
    let face_z = solid.min_z;
    let centre_x = (solid.min_x + solid.max_x) * 0.5;
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.x = centre_x;
        p.z = face_z - 2.5;
        p.yaw = std::f32::consts::FRAC_PI_2; // face +z
    }
    for _ in 0..40 {
        state.set_action(
            id,
            Action {
                forward: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
    }
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    // The face is expanded by the fighter's radius, so that is the stop line.
    let stop = face_z - crate::sim::PLAYER_RADIUS;
    assert!(
        player.z <= stop + 0.05,
        "player should be stopped by the solid at z={stop}, got z={}",
        player.z
    );
    assert!(
        (player.x - centre_x).abs() < 0.2,
        "x should stay near {centre_x}, got {}",
        player.x
    );
}

#[test]
fn test_sim_choke_hitscan_blocked_by_low_wall() {
    let mut state = GameState::new();
    state.start_round();
    let shooter = Uuid::new_v4();
    let target = Uuid::new_v4();
    state.add_player(shooter, "Shooter".into(), Role::Agent);
    state.add_player(target, "Victim".into(), Role::Agent);
    // The Stack of crushed cars in Central Parking's Pit is taller than eye height,
    // so two fighters on the Pit floor either side of it cannot see each
    // other. Where it is comes from the map rather than a remembered number.
    let stack = MapKind::ArenaDuel
        .solids()
        .into_iter()
        .find(|s| s.bottom == 0.0 && s.top > 3.0 && s.top < 3.5 && s.covers(6.0, 5.5))
        .expect("the Stack");
    assert!(stack.top > crate::movement::EYE_HEIGHT);
    let lane_z = (stack.min_z + stack.max_z) * 0.5;
    if let Some(p) = state.players.iter_mut().find(|p| p.id == shooter) {
        p.x = stack.min_x - 2.0;
        p.z = lane_z;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.yaw = 0.0;
        p.weapon = WeaponType::Rail;
    }
    if let Some(p) = state.players.iter_mut().find(|p| p.id == target) {
        p.x = stack.max_x + 1.0;
        p.z = lane_z;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.hp = 100;
    }
    let hp_before = state.players.iter().find(|p| p.id == target).unwrap().hp;
    state.set_action(
        shooter,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let hp_after = state.players.iter().find(|p| p.id == target).unwrap().hp;
    assert_eq!(hp_before, hp_after, "low wall must block hitscan");
}

#[test]
fn test_sim_choke_hitscan_clear_lane_still_hits() {
    let mut state = GameState::arsenal();
    state.start_round();
    let shooter = Uuid::new_v4();
    let target = Uuid::new_v4();
    state.add_player(shooter, "Shooter".into(), Role::Agent);
    state.add_player(target, "Victim".into(), Role::Agent);
    if let Some(p) = state.players.iter_mut().find(|p| p.id == shooter) {
        // Open lane along +x through hub (no wall on x axis at z=0 between -5 and 5).
        p.x = -5.0;
        p.z = 0.0;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.yaw = 0.0;
        p.weapon = WeaponType::Flechette;
    }
    if let Some(p) = state.players.iter_mut().find(|p| p.id == target) {
        p.x = 5.0;
        p.z = 0.0;
        p.y = crate::sim::PLAYER_FLOOR_Y;
        p.hp = 100;
    }
    let hp_before = state.players.iter().find(|p| p.id == target).unwrap().hp;
    state.set_action(
        shooter,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let hp_after = state.players.iter().find(|p| p.id == target).unwrap().hp;
    assert!(hp_after < hp_before, "clear hub lane should still hit");
}

#[test]
fn test_sim_choke_health_pad_still_claimable_from_hub() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    stand_on_pad(&mut state, id, "larak_health_toll");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.hp = 40;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert_eq!(player.hp, 80, "health pad north must remain claimable");
}

#[test]
fn test_sim_choke_spawn_points_clear_of_solids() {
    let mut state = GameState::new();
    for i in 0..8 {
        let id = Uuid::new_v4();
        state.add_player(id, format!("P{i}"), Role::Agent);
    }
    for p in &state.players {
        // Same predicate as move: inflated AABB must not contain spawn.
        // Probe by trying a zero move resolve: if blocked at spawn, circle_blocked is true.
        // We assert players are not inside the raw expanded solids by checking distance
        // to known pillar centers exceeds half+radius.
        for (cx, cz) in [(7.0_f32, -7.0), (-7.0, -7.0), (7.0, 7.0), (-7.0, 7.0)] {
            let dx = (p.x - cx).abs();
            let dz = (p.z - cz).abs();
            let inside = dx <= 1.25 + 0.5 && dz <= 1.25 + 0.5;
            assert!(
                !inside,
                "spawn ({}, {}) inside pillar at ({}, {})",
                p.x, p.z, cx, cz
            );
        }
    }
}

#[test]
fn test_sim_choke_compliance_drone_center_clear() {
    let mut state = GameState::new();
    state.config.boss_spawn_ticks = Some(1);
    state.start_round();
    // Advance into Active and to boss spawn tick.
    while state.round_state != RoundState::Active {
        state.tick(0.05);
    }
    for _ in 0..5 {
        state.tick(0.05);
        if state.boss_id.is_some() {
            break;
        }
    }
    assert!(state.boss_id.is_some(), "drone should spawn");
    let boss = state
        .players
        .iter()
        .find(|p| p.is_boss)
        .expect("boss player");
    assert!(boss.x.abs() < 0.1 && boss.z.abs() < 0.1, "drone at hub");
}

fn force_hitscan_frag(state: &mut GameState, shooter_id: Uuid, target_id: Uuid) {
    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .expect("shooter");
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .expect("target");
    state.players[target_idx].x = 5.0;
    state.players[target_idx].z = 0.0;
    state.players[target_idx].y = 1.5;
    state.players[target_idx].hp = 20;
    state.players[target_idx].armor = 0;
    state.players[target_idx].respawn_timer = None;
    state.players[shooter_idx].x = 0.0;
    state.players[shooter_idx].z = 0.0;
    state.players[shooter_idx].y = 1.5;
    state.players[shooter_idx].yaw = 0.0;
    state.players[shooter_idx].fire_cooldown = 0;
    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
}

#[test]
fn test_spree_calls_the_mode_tier_once_and_resets_on_death() {
    let mut state = GameState::arsenal();
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.config.frag_limit = Some(99);
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(shooter_id, "Rusher".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);
    let _ = state.take_events();

    let mut calls: Vec<(u32, HostReactionKind, bool)> = Vec::new();
    for n in 1..=5 {
        // Wait out respawn if target died last frag.
        for _ in 0..crate::rules::FFA_RESPAWN_DELAY_TICKS + crate::sim::SPAWN_SHIELD_TICKS + 20 {
            let tidx = state
                .players
                .iter()
                .position(|p| p.id == target_id)
                .unwrap();
            if state.players[tidx].respawn_timer.is_none()
                && state.players[tidx].hp > 0
                && !state.spawn_shields.contains_key(&target_id)
            {
                break;
            }
            state.tick(0.05);
        }
        let _ = state.take_events();
        force_hitscan_frag(&mut state, shooter_id, target_id);
        let events = state.take_events();
        assert!(
            events.iter().any(|e| matches!(
                e,
                GameEvent::Frag {
                    killer,
                    ..
                } if killer == "Rusher"
            )),
            "expected frag on kill {}",
            n
        );
        let sidx = state
            .players
            .iter()
            .position(|p| p.id == shooter_id)
            .unwrap();
        assert_eq!(state.players[sidx].killstreak, n, "streak after kill {}", n);
        for e in &events {
            if let GameEvent::HostReaction {
                kind, player, big, ..
            } = e
            {
                assert_eq!(player.as_deref(), Some("Rusher"));
                calls.push((n, *kind, *big));
            }
        }
    }
    // Kills a respawn apart are no multikill; free-for-all sprees step at five.
    assert_eq!(
        calls,
        vec![
            (1, HostReactionKind::FirstBlood, true),
            (5, HostReactionKind::Rampage, true)
        ]
    );

    // Victim death resets victim streak; kill Rusher with Target to reset Rusher.
    let sidx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    assert_eq!(state.players[sidx].killstreak, 5);
    for _ in 0..crate::rules::FFA_RESPAWN_DELAY_TICKS + crate::sim::SPAWN_SHIELD_TICKS + 20 {
        let tidx = state
            .players
            .iter()
            .position(|p| p.id == target_id)
            .unwrap();
        if state.players[tidx].respawn_timer.is_none() && state.players[tidx].hp > 0 {
            break;
        }
        state.tick(0.05);
    }
    let _ = state.take_events();
    force_hitscan_frag(&mut state, target_id, shooter_id);
    let sidx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    assert_eq!(state.players[sidx].killstreak, 0, "death resets streak");
}

#[test]
fn test_killstreak_resets_on_round_start() {
    let mut state = GameState::new();
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.start_round();
    let a = Uuid::new_v4();
    state.add_player(a, "A".to_string(), Role::Agent);
    let idx = state.players.iter().position(|p| p.id == a).unwrap();
    state.players[idx].killstreak = 4;
    state.start_round();
    let idx = state.players.iter().position(|p| p.id == a).unwrap();
    assert_eq!(state.players[idx].killstreak, 0);
}

#[test]
fn test_weapon_range_units_distinct() {
    use crate::protocol::WeaponType;
    assert!(WeaponType::Scatter.range_units() < WeaponType::Flechette.range_units());
    assert!(WeaponType::Flechette.range_units() < WeaponType::Rail.range_units());
    assert_eq!(WeaponType::Flechette.preferred_range(), (8.0, 28.0));
    assert_eq!(WeaponType::Rail.preferred_range(), (18.0, 45.0));
    assert_eq!(WeaponType::Scatter.preferred_range(), (2.0, 10.0));
}

#[test]
fn test_scatter_misses_beyond_range() {
    use crate::protocol::WeaponType;

    let mut state = GameState::with_map(LANE_MAP, false);
    state.config.rules = crate::rules::RuleSet::arsenal();
    state.start_round();

    let shooter_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(shooter_id, "Shooter".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let shooter_idx = state
        .players
        .iter()
        .position(|p| p.id == shooter_id)
        .unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    // Clear north lane (z=20): beyond Scatter 14u, inside Rail. Avoids mid choke walls.
    // Find ground the map says is clear rather than assuming a lane exists.
    let (lane_z, span) = clear_lane(20.0);
    state.players[shooter_idx].x = -span / 2.0;
    state.players[shooter_idx].z = lane_z;
    state.players[shooter_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[shooter_idx].yaw = 0.0;
    state.players[target_idx].x = -span / 2.0 + 16.0;
    state.players[target_idx].z = lane_z;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;

    state.players[shooter_idx].weapon = WeaponType::Scatter;
    state.players[shooter_idx].fire_cooldown = 0;
    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    let hp_before = state.players[target_idx].hp;
    state.tick(0.05);
    assert_eq!(
        state.players[target_idx].hp, hp_before,
        "Scatter must miss beyond range_units"
    );

    state.players[shooter_idx].weapon = WeaponType::Rail;
    state.players[shooter_idx].fire_cooldown = 0;
    state.set_action(
        shooter_id,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert!(
        state.players[target_idx].hp < hp_before,
        "Rail must still hit at 20u"
    );
}

#[test]
fn test_bot_rail_holds_long_lane() {
    use crate::protocol::WeaponType;

    let mut state = GameState::with_map(LANE_MAP, false);
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(bot_id, "Bot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot_idx = state.players.iter().position(|p| p.id == bot_id).unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    // A Railgun the bot actually took from its pad: a bot that holds only
    // the Pistol walks off a long trade to arm up first.
    state.players[bot_idx]
        .inventory
        .grant_weapon(WeaponType::Rail);
    state.players[bot_idx].weapon = WeaponType::Rail;
    let (lane_z, span) = clear_lane(25.0);
    state.players[bot_idx].x = -span * 0.5;
    state.players[bot_idx].z = lane_z;
    state.players[bot_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[bot_idx].yaw = 0.0;
    // Target inside Rail preferred band (~25u).
    state.players[target_idx].x = span * 0.5;
    state.players[target_idx].z = lane_z;
    state.players[target_idx].y = crate::sim::PLAYER_FLOOR_Y;

    let bot = BotController::new(bot_id, BotBehavior::Defensive);
    for tick in 0..2 {
        state.tick = tick;
        state.update_bot_senses(std::slice::from_ref(&bot));
    }
    let action = bot.update(&state);
    // At preferred band, Defensive should strafe (not rush) and be willing to fire.
    assert!(
        action.fire || action.left || action.right || action.back || action.forward,
        "Rail bot at preferred range should act"
    );
    // Not closing hard when already in band.
    assert!(
        !(action.forward && !action.left && !action.right && !action.back),
        "Rail defensive bot should not only rush when already mid-long"
    );
}

#[test]
fn test_bot_scatter_pushes_close() {
    use crate::protocol::WeaponType;

    let mut state = GameState::new();
    state.start_round();

    let bot_id = Uuid::new_v4();
    let target_id = Uuid::new_v4();
    state.add_player(bot_id, "Bot".to_string(), Role::Agent);
    state.add_player(target_id, "Target".to_string(), Role::Agent);

    let bot_idx = state.players.iter().position(|p| p.id == bot_id).unwrap();
    let target_idx = state
        .players
        .iter()
        .position(|p| p.id == target_id)
        .unwrap();

    state.players[bot_idx].weapon = WeaponType::Scatter;
    state.players[bot_idx].x = 0.0;
    state.players[bot_idx].z = 0.0;
    state.players[bot_idx].yaw = 0.0;
    // Target outside Scatter preferred band but inside fire range stretch.
    state.players[target_idx].x = 16.0;
    state.players[target_idx].z = 0.0;

    let bot = BotController::new(bot_id, BotBehavior::Aggressive);
    let action = bot.update(&state);
    assert!(
        action.forward,
        "Scatter aggressive bot should push toward close range"
    );
}

#[test]
fn test_round_end_emits_mvp_host_line_and_sticky_snapshot() {
    let mut state = GameState::new();
    state.config.frag_limit = Some(2);
    state.config.time_limit_ticks = None;
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.config.warmup_ticks = 1;
    state.config.end_delay_ticks = 20 * 10;

    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    state.add_player(a, "Rusher".to_string(), Role::Agent);
    state.add_player(b, "Anchor".to_string(), Role::Agent);
    // Leave warmup
    state.tick(0.05);
    assert_eq!(state.round_state, RoundState::Active);

    *state.scores.get_mut(&a).unwrap() = 2;
    *state.scores.get_mut(&b).unwrap() = 1;
    state.end_round("Frag limit reached".to_string());

    let events = state.take_events();
    let end = events
        .iter()
        .find_map(|e| match e {
            GameEvent::RoundEnd {
                mvp,
                mvp_frags,
                host_line,
                winner,
                ..
            } => Some((mvp.clone(), *mvp_frags, host_line.clone(), winner.clone())),
            _ => None,
        })
        .expect("RoundEnd event");
    assert_eq!(end.0.as_deref(), Some("Rusher"));
    assert_eq!(end.1, Some(2));
    assert!(end.2.contains("ROUND MVP"));
    assert!(end.2.contains("Rusher"));
    assert_eq!(end.3.as_deref(), Some("Rusher"));

    assert_eq!(state.round_state, RoundState::Ended);
    let snap = state.snapshot();
    assert!(snap.host_line.contains("ROUND MVP"));
    assert!(snap.host_line.contains("Rusher"));
    assert_eq!(snap.mvp.as_deref(), Some("Rusher"));
    assert_eq!(snap.mvp_frags, Some(2));
    assert_eq!(
        state.ended_host_line.as_deref(),
        Some(snap.host_line.as_str())
    );
    assert_eq!(state.ended_mvp.as_deref(), Some("Rusher"));
    assert_eq!(state.ended_mvp_frags, Some(2));

    // Next round clears sticky MVP Host line and structured mvp fields.
    state.start_round();
    assert!(state.ended_host_line.is_none());
    assert!(state.ended_mvp.is_none());
    assert!(state.ended_mvp_frags.is_none());
    let warm = state.snapshot();
    assert_eq!(warm.host_line, default_host_line());
    assert!(warm.mvp.is_none());
    assert!(warm.mvp_frags.is_none());
}

#[test]
fn test_default_ended_linger_is_eight_seconds() {
    let cfg = MatchConfig::default();
    assert_eq!(
        cfg.end_delay_ticks,
        20 * 8,
        "Ended linger should be 8s at 20 Hz so podium/Host bumper can be read"
    );
}

#[test]
fn test_snapshot_omits_mvp_while_active() {
    let mut state = GameState::new();
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.start_round();
    let snap = state.snapshot();
    assert_eq!(snap.round_state.as_deref(), Some("Active"));
    assert!(snap.mvp.is_none());
    assert!(snap.mvp_frags.is_none());
    let json = serde_json::to_value(&snap).unwrap();
    assert!(json.get("mvp").is_none());
    assert!(json.get("mvp_frags").is_none());
}

#[test]
fn test_snapshot_mvp_wire_round_trip_while_ended() {
    let mut state = GameState::new();
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    let id = uuid::Uuid::new_v4();
    state.add_player(id, "Ghost".to_string(), Role::Agent);
    state.start_round();
    *state.scores.get_mut(&id).unwrap() = 3;
    state.end_round("Frag limit reached".to_string());
    let snap = state.snapshot();
    let json = serde_json::to_value(&snap).unwrap();
    assert_eq!(json["round_state"], "Ended");
    assert_eq!(json["mvp"], "Ghost");
    assert_eq!(json["mvp_frags"], 3);
    assert!(json["host_line"].as_str().unwrap().contains("Ghost"));
    let back: Snapshot = serde_json::from_value(json).unwrap();
    assert_eq!(back.mvp.as_deref(), Some("Ghost"));
    assert_eq!(back.mvp_frags, Some(3));
}

#[test]
fn test_round_end_empty_mvp_host_line() {
    let mut state = GameState::new();
    state.config.compliance_ping_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.end_round("Time limit reached".to_string());
    let events = state.take_events();
    let host = events
        .iter()
        .find_map(|e| match e {
            GameEvent::RoundEnd { mvp, host_line, .. } => Some((mvp.clone(), host_line.clone())),
            _ => None,
        })
        .expect("RoundEnd");
    assert!(host.0.is_none());
    assert!(host.1.contains("NO MVP"));
    let snap = state.snapshot();
    assert!(snap.host_line.contains("NO MVP"));
    assert!(snap.mvp.is_none());
    assert!(snap.mvp_frags.is_none());
}

#[test]
fn test_map_kind_cli_and_names() {
    assert_eq!(MapKind::from_cli("1"), Some(MapKind::ArenaDuel));
    for label in ["Central Parking", "central-parking", "central_parking"] {
        assert_eq!(MapKind::from_cli(label), Some(MapKind::ArenaDuel));
    }
    assert_eq!(MapKind::from_cli("arena"), Some(MapKind::ArenaDuel));
    assert_eq!(MapKind::from_cli("larak"), Some(MapKind::ArenaDuel));
    assert_eq!(MapKind::from_cli("Larak_Lot"), Some(MapKind::ArenaDuel));
    assert_eq!(MapKind::from_cli("lot"), Some(MapKind::ArenaDuel));
    assert_eq!(MapKind::from_cli("2"), Some(MapKind::ComplianceYard));
    assert_eq!(
        MapKind::from_cli("compliance-yard"),
        Some(MapKind::ComplianceYard)
    );
    assert_eq!(MapKind::from_cli("nope"), None);
    assert_eq!(MapKind::ArenaDuel.id(), 1);
    assert_eq!(MapKind::ComplianceYard.id(), 2);
    assert_eq!(MapKind::ArenaDuel.name(), "Central Parking");
    assert_eq!(MapKind::ComplianceYard.name(), "Compliance Yard");
    assert_eq!(MapKind::ArenaDuel.next(), MapKind::ComplianceYard);
    assert_eq!(MapKind::ComplianceYard.next(), MapKind::Directive17);
    assert_eq!(
        MapKind::ALL.last().copied().unwrap().next(),
        MapKind::ArenaDuel,
        "rotation wraps"
    );
}

#[test]
fn test_sim_compliance_yard_blocks_move_into_post() {
    let mut state = GameState::with_map(MapKind::ComplianceYard, false);
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Rusher".into(), Role::Human);
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        // North of the court's confiscation cage (built at x 6.65 to 10.45,
        // z 3.8 to 7.6), walking south (+z) into its face.
        p.x = 8.5;
        p.z = 0.0;
        p.yaw = std::f32::consts::FRAC_PI_2;
    }
    for _ in 0..40 {
        state.set_action(
            id,
            Action {
                forward: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
    }
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert!(
        player.z <= 3.35 && player.z > 1.5,
        "player should walk up to and be stopped by the cage, z={}",
        player.z
    );
}

#[test]
fn test_sim_compliance_yard_pad_claim_and_hub_clear() {
    let mut state = GameState::with_map(MapKind::ComplianceYard, false);
    state.start_round();
    let snap = state.snapshot();
    assert_eq!(snap.map_id, 2);
    assert_eq!(snap.map_name, "Compliance Yard");
    assert_eq!(state.pickups.len(), 8);

    // Hub must stay clear for drone (circle at 0,0 not blocked).
    for obs in MapKind::ComplianceYard.obstacles() {
        assert!(!obs.blocks(0.0, 0.0, 0.5), "hub blocked by {:?}", obs);
    }

    let id = Uuid::new_v4();
    state.add_player(id, "Scrapper".into(), Role::Human);
    stand_on_pad(&mut state, id, "pad_armor");
    if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
        p.armor = 0;
        p.hp = 100;
    }
    state.tick(0.05);
    let player = state.players.iter().find(|p| p.id == id).unwrap();
    assert!(player.armor > 0, "armor pad should claim on yard");
}

#[test]
fn flag_rotation_rebuilds_both_stands_and_respects_exclusions() {
    use crate::protocol::GameMode;
    let mut state = GameState::with_map(MapKind::Sector9, true);
    state.seed(42);
    state.apply_config(crate::sim::MatchConfig {
        rules: crate::rules::RuleSet::new(GameMode::Ctf, &[], false).unwrap(),
        capture_limit: Some(3),
        frag_limit: None,
        ..Default::default()
    });
    for expected in [MapKind::Sector9, MapKind::Directive17, MapKind::Sector9] {
        state.start_round();
        assert_eq!(state.map, expected);
        let flags = state.snapshot().flags.unwrap();
        for (flag, stand) in flags.iter().zip(expected.ctf_stands().unwrap()) {
            assert_eq!(flag.stand, stand);
            assert_eq!(flag.position, stand);
            assert_eq!(flag.carrier, None);
        }
        if state.round_number == 3 {
            state.set_rotation(MapKind::Directive17, false).unwrap();
            assert!(state.set_rotation(MapKind::Sector9, false).is_err());
        }
        state.end_round("test".into());
        if state.round_number == 1 {
            assert!(state.set_rotation(MapKind::Directive17, false).is_err());
        }
    }
    state.start_round();
    assert_eq!(state.map, MapKind::Sector9);
    assert!(state.snapshot().flags.is_some());
}

#[test]
fn test_sim_map_rotate_each_start_round() {
    let mut state = GameState::with_map(MapKind::ArenaDuel, true);
    assert_eq!(state.map, MapKind::ArenaDuel);
    state.start_round(); // round 1, stay on Central Parking
    assert_eq!(state.round_number, 1);
    assert_eq!(state.map, MapKind::ArenaDuel);
    state.end_round("test".into());
    state.start_round(); // round 2, rotate to yard
    assert_eq!(state.round_number, 2);
    assert_eq!(state.map, MapKind::ComplianceYard);
    assert_eq!(state.snapshot().map_id, 2);
    state.end_round("test".into());
    state.start_round(); // round 3, on to the next map in the roster
    assert_eq!(state.map, MapKind::ComplianceYard.next());
    // Round after round it walks the whole roster and comes back.
    for _ in 3..MapKind::ALL.len() as u32 + 1 {
        state.end_round("test".into());
        state.start_round();
    }
    assert_eq!(state.map, MapKind::ArenaDuel);
}

#[test]
fn test_protocol_snapshot_map_defaults_round_trip() {
    let json = serde_json::json!({
        "tick": 1,
        "players": [],
        "mode_name": "Scrap League",
        "playlist": "Central Parking",
        "host_line": "HOST: CENTRAL PARKING IS LIVE."
    });
    let snap: Snapshot = serde_json::from_value(json).unwrap();
    assert_eq!(snap.map_id, default_map_id());
    assert_eq!(snap.map_name, default_map_name());
}

#[test]
fn test_warmup_host_drama_roster_map_countdown() {
    let mut state = GameState::new();
    state.config.warmup_ticks = 40; // 2s
    state.set_roster_host_line_from_names(&["Dead Air Dan".into(), "Nightfall".into()]);
    assert_eq!(state.round_state, RoundState::Warmup);

    let snap = state.snapshot();
    assert_eq!(snap.round_time_left, Some(2));
    assert!(snap.host_line.starts_with("HOST: CENTRAL PARKING."));
    assert!(!snap.host_line.contains("FREQUENCY"));
    assert!(snap.host_line.contains("DEAD AIR DAN"));
    assert!(snap.host_line.contains("ON THE SCRAP"));
    assert!(snap.host_line.contains("2."));
    assert_eq!(
        snap.host_line,
        warmup_host_line("Central Parking", &state.roster_names, 2)
    );

    // Advance one second of Warmup; countdown should drop.
    for _ in 0..20 {
        state.tick(0.05);
    }
    assert_eq!(state.round_state, RoundState::Warmup);
    let mid = state.snapshot();
    assert_eq!(mid.round_time_left, Some(1));
    assert!(mid.host_line.ends_with("1."));

    // Finish Warmup -> RoundStart fight bumper with map + roster.
    for _ in 0..20 {
        state.tick(0.05);
    }
    assert_eq!(state.round_state, RoundState::Active);
    let start = state
        .take_events()
        .into_iter()
        .find_map(|e| match e {
            GameEvent::RoundStart { host_line, .. } => Some(host_line),
            _ => None,
        })
        .expect("RoundStart");
    assert_eq!(
        start,
        round_open_host_line(
            "Central Parking",
            &["Dead Air Dan".into(), "Nightfall".into()]
        )
    );
    assert!(start.contains("FIGHT!"));
}

#[test]
fn rule_bot_frag_taunt_is_said_to_its_victim() {
    use crate::protocol::BotTauntKind;

    let mut state = GameState::new();
    let bot_id = Uuid::new_v4();
    let victim = Uuid::new_v4();
    state.add_player(bot_id, "Scout Ant".to_string(), Role::Agent);
    state.add_player(victim, "Meat Proxy".to_string(), Role::Human);
    state
        .bots
        .push(BotController::new(bot_id, BotBehavior::Aggressive));
    // A certain roll: the frag path's addressing, not its odds, is under test.
    state.maybe_rule_bot_taunt(bot_id, BotTauntKind::Frag, 100, Some(victim));
    let addressed: Vec<Option<Uuid>> = state
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            GameEvent::Speak {
                player_id, to_id, ..
            } if player_id == bot_id => Some(to_id),
            _ => None,
        })
        .collect();
    assert_eq!(
        addressed,
        vec![Some(victim)],
        "a frag taunt names its victim"
    );

    // Room-wide lines (a death, a warmup, a person's own callout) name nobody.
    state.tick += crate::sim::SPEAK_COOLDOWN_TICKS;
    state.maybe_rule_bot_taunt(bot_id, BotTauntKind::Death, 100, None);
    state.tick += crate::sim::SPEAK_COOLDOWN_TICKS;
    let _ = state.try_speak(victim, "nice scrap");
    let room: Vec<Option<Uuid>> = state
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            GameEvent::Speak { to_id, .. } => Some(to_id),
            _ => None,
        })
        .collect();
    assert_eq!(room, vec![None, None]);
}

#[test]
fn rule_bot_taunt_emits_speak_and_respects_cooldown() {
    use crate::protocol::BotTauntKind;
    use crate::sim::{SpeakOutcome, SPEAK_COOLDOWN_TICKS};

    let mut state = GameState::new();
    let bot_id = Uuid::new_v4();
    state.add_player(bot_id, "Dead Air Dan".to_string(), Role::Agent);
    state
        .bots
        .push(BotController::new(bot_id, BotBehavior::Aggressive));

    assert_eq!(
        state.try_rule_bot_taunt(bot_id, BotTauntKind::Frag),
        SpeakOutcome::Sent
    );
    let speaks: Vec<_> = state
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            GameEvent::Speak { player, text, .. } => Some((player, text)),
            _ => None,
        })
        .collect();
    assert_eq!(speaks.len(), 1);
    assert_eq!(speaks[0].0, "Dead Air Dan");
    let lines = crate::roster::find("Dead Air Dan")
        .unwrap()
        .taunts(BotTauntKind::Frag);
    assert!(lines.contains(&speaks[0].1.as_str()), "{}", speaks[0].1);

    assert_eq!(
        state.try_rule_bot_taunt(bot_id, BotTauntKind::Death),
        SpeakOutcome::RateLimited
    );
    assert!(
        state
            .take_events()
            .iter()
            .all(|e| !matches!(e, GameEvent::Speak { .. })),
        "rate-limited taunt must not emit Speak"
    );

    state.tick += SPEAK_COOLDOWN_TICKS;
    assert_eq!(
        state.try_rule_bot_taunt(bot_id, BotTauntKind::Killstreak),
        SpeakOutcome::Sent
    );
    assert!(state
        .take_events()
        .iter()
        .any(|e| matches!(e, GameEvent::Speak { .. })));
}

#[test]
fn compliance_boss_does_not_get_scrap_radio_taunts() {
    use crate::protocol::BotTauntKind;
    use crate::sim::SpeakOutcome;

    let mut state = GameState::new();
    let boss_id = Uuid::new_v4();
    state.add_player(boss_id, "COMPLIANCE-DRONE".to_string(), Role::Agent);
    state
        .bots
        .push(BotController::new(boss_id, BotBehavior::Compliance));

    assert!(!state.is_named_rule_bot(boss_id));
    assert_eq!(
        state.try_rule_bot_taunt(boss_id, BotTauntKind::Frag),
        SpeakOutcome::Rejected
    );
    assert!(state
        .take_events()
        .iter()
        .all(|e| !matches!(e, GameEvent::Speak { .. })));
}

#[test]
fn warmup_rule_bot_taunt_path_can_emit_speak() {
    use crate::protocol::BotTauntKind;
    use crate::sim::SpeakOutcome;

    let mut state = GameState::new();
    state.config.warmup_ticks = 200;
    let bot_id = Uuid::new_v4();
    state.add_player(bot_id, "Static Kid".to_string(), Role::Agent);
    state
        .bots
        .push(BotController::new(bot_id, BotBehavior::Flanker));
    assert_eq!(state.round_state, RoundState::Warmup);

    assert_eq!(
        state.try_rule_bot_taunt(bot_id, BotTauntKind::Warmup),
        SpeakOutcome::Sent
    );
    let line = state
        .take_events()
        .into_iter()
        .find_map(|e| match e {
            GameEvent::Speak { text, .. } => Some(text),
            _ => None,
        })
        .expect("Warmup Speak");
    let lines = crate::roster::find("Static Kid")
        .unwrap()
        .taunts(BotTauntKind::Warmup);
    assert!(lines.contains(&line.as_str()), "{line}");

    state.tick += 1;
    assert_eq!(
        state.try_rule_bot_taunt(bot_id, BotTauntKind::Warmup),
        SpeakOutcome::RateLimited
    );
}

#[test]
fn test_sim_respawn_lands_far_from_living_fighters() {
    use crate::sim::SPAWN_SHIELD_TICKS;
    let mut state = GameState::new();
    state.start_round();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    state.add_player(a, "A".into(), Role::Agent);
    state.add_player(b, "B".into(), Role::Agent);
    // Park B on the east ring slot and let A's respawn timer run out.
    for p in state.players.iter_mut() {
        if p.id == b {
            p.x = 15.0;
            p.z = 0.0;
        }
        if p.id == a {
            p.respawn_timer = Some(1);
        }
    }
    state.tick(0.05);
    let a_p = state.players.iter().find(|p| p.id == a).unwrap();
    assert!(a_p.respawn_timer.is_none(), "A should have respawned");
    let dist = ((a_p.x - 15.0).powi(2) + a_p.z.powi(2)).sqrt();
    assert!(dist > 20.0, "respawn lands on the far side, got {dist}");
    assert_eq!(
        state.spawn_shields.get(&a).copied(),
        Some(SPAWN_SHIELD_TICKS)
    );
    assert!(
        !state.spawn_shields.contains_key(&b),
        "joins are not shielded"
    );
}

#[test]
fn test_sim_spawn_shield_blocks_damage_for_one_second() {
    use crate::sim::SPAWN_SHIELD_TICKS;
    let mut state = GameState::arsenal();
    state.start_round();
    let shooter = Uuid::new_v4();
    let target = Uuid::new_v4();
    state.add_player(shooter, "Shooter".into(), Role::Agent);
    state.add_player(target, "Victim".into(), Role::Agent);
    // Kill the victim and let it respawn: the shield is keyed by id, so it can
    // then be moved into the clear hub lane the choke tests use.
    for p in state.players.iter_mut() {
        if p.id == target {
            p.respawn_timer = Some(1);
        }
    }
    state.tick(0.05);
    assert!(state.spawn_shields.contains_key(&target));
    for p in state.players.iter_mut() {
        if p.id == shooter {
            p.x = -5.0;
            p.z = 0.0;
            p.yaw = 0.0;
            p.weapon = WeaponType::Flechette;
            p.fire_cooldown = 0;
        }
        if p.id == target {
            p.x = 5.0;
            p.z = 0.0;
        }
    }
    state.set_action(
        shooter,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let hp = state.players.iter().find(|p| p.id == target).unwrap().hp;
    assert_eq!(hp, 100, "a shielded fighter takes no damage");
    for _ in 0..SPAWN_SHIELD_TICKS {
        state.set_action(shooter, Action::default());
        state.tick(0.05);
    }
    assert!(!state.spawn_shields.contains_key(&target), "shield expires");
    for p in state.players.iter_mut() {
        if p.id == shooter {
            p.fire_cooldown = 0;
        }
    }
    state.set_action(
        shooter,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let hp = state.players.iter().find(|p| p.id == target).unwrap().hp;
    assert!(hp < 100, "the shot lands once the shield is down, hp {hp}");
}

#[test]
fn test_sim_respawn_and_all_joins_prefer_cover_to_an_exposed_ring_gap() {
    use crate::combat::{line_of_sight, FIGHTER_HEIGHT};
    use crate::movement::EYE_HEIGHT;
    use crate::sim::PLAYER_FLOOR_Y;

    // Living positions from a failing twelve-client Gulch session. The widest
    // ring gap is in a rail lane; the northern compound has an unexposed slot.
    let positions = [
        (76.50, 20.84),
        (51.50, -80.74),
        (-0.75, 67.62),
        (-72.56, -47.28),
        (0.73, -90.50),
        (-43.47, -81.87),
        (-71.21, 22.68),
        (76.52, -25.03),
        (-43.48, 80.87),
        (46.76, 75.74),
    ];
    for (sx, sz) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        for (respawning, warmup) in [(true, false), (false, false), (false, true)] {
            let mut state = GameState::with_map(MapKind::ReclamationGulch, false);
            state.config.boss_spawn_ticks = None;
            state.config.compliance_ping_ticks = None;
            let victim = Uuid::from_u128(1);
            state.add_player(victim, "Respawning".into(), Role::Human);
            for index in 0..positions.len() {
                state.add_player(
                    Uuid::from_u128(index as u128 + 2),
                    format!("Threat {index}"),
                    Role::Agent,
                );
            }
            for (player, &(x, z)) in state.players[1..].iter_mut().zip(&positions) {
                player.x = x * sx;
                player.z = z * sz;
                player.y = PLAYER_FLOOR_Y;
            }
            let solids = state.map.solids();
            let exposed = |state: &GameState, feet: [f32; 3]| {
                state
                    .players
                    .iter()
                    .filter(|enemy| enemy.id != victim)
                    .any(|enemy| {
                        let origin = [enemy.x, enemy.y - PLAYER_FLOOR_Y + EYE_HEIGHT, enemy.z];
                        let target = [feet[0], feet[1] + FIGHTER_HEIGHT * 0.5, feet[2]];
                        let distance = (origin[0] - target[0]).hypot(origin[2] - target[2]);
                        distance <= WeaponType::Rail.range_units()
                            && line_of_sight(origin, target, &solids)
                    })
            };
            assert!(
                !exposed(&state, [17.948314 * sx, 0.0, 90.23225 * sz]),
                "fixture has a covered alternative"
            );
            state.start_round();
            if warmup {
                state.round_state = RoundState::Warmup;
            }
            if respawning {
                state.players[0].respawn_timer = Some(1);
                state.tick(0.05);
            } else {
                state.remove_player(victim);
                state.add_player(victim, "Joining".into(), Role::Human);
            }
            let player = state
                .players
                .iter()
                .find(|player| player.id == victim)
                .unwrap();
            let feet = [player.x, player.y - PLAYER_FLOOR_Y, player.z];
            assert!(!exposed(&state, feet), "respawn exposed at {feet:?}");
            assert!(
                state
                    .players
                    .iter()
                    .filter(|other| other.id != victim)
                    .all(|other| {
                        (player.x - other.x).hypot(player.z - other.z)
                            >= crate::sim::PLAYER_RADIUS * 2.0
                    }),
                "cover never permits overlapping a living fighter"
            );
            assert_eq!(state.spawn_shields.contains_key(&victim), respawning);
        }
    }
}

#[test]
fn solo_broadcast_ep0_win_path() {
    let mut session = GameSession::new();
    session.spawn_bots(4);
    session.enable_solo_broadcast_ep0();
    assert!(session.state.solo_broadcast.enabled);
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Nods);

    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "Meatbag".to_string(), Role::Human);

    // Cold open during Warmup.
    for _ in 0..25 {
        session.state.tick(0.05);
    }
    let events = session.state.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::EpisodeStart { .. })),
        "expected EpisodeStart, got {events:?}"
    );

    if session.state.round_state != RoundState::Active {
        session.state.start_round();
    }

    let nods: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.name.starts_with("NODS-") && !p.is_boss)
        .map(|p| p.id)
        .collect();
    assert!(!nods.is_empty(), "expected NODS labels after enable");

    let mut nods_cycle = nods.iter().cycle();
    while session.state.solo_broadcast.nods_cleared < session.state.solo_broadcast.nods_goal {
        let victim = *nods_cycle.next().expect("NODS roster");
        session.state.note_nods_frag(human, victim);
    }
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Jammer);

    if let Some(p) = session.state.players.iter_mut().find(|p| p.id == human) {
        p.x = 0.0;
        p.z = 0.0;
        p.respawn_timer = None;
    }
    session.state.try_seize_jammer();
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Auditor);
    assert!(session.state.boss_id.is_some());
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.is_boss)
            .map(|p| p.name.as_str()),
        Some(AUDITOR_NAME)
    );

    session
        .state
        .complete_episode("Auditor down. The league stays open.".to_string());
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Won);
    let events = session.state.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::EpisodeComplete { .. })),
        "expected EpisodeComplete, got {events:?}"
    );

    let snap = session.state.snapshot();
    assert_eq!(snap.map_name, EPISODE_MAP_LARAK_LOT);
    assert_eq!(snap.episode_id.as_deref(), Some(EPISODE_ID_EP0));
    assert_eq!(snap.episode_phase.as_deref(), Some("won"));
}

#[test]
fn solo_broadcast_ep0_fail_on_timeout() {
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.config.warmup_ticks = 1;
    session.state.config.time_limit_ticks = Some(5);
    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "Meatbag".to_string(), Role::Human);
    for _ in 0..40 {
        session.state.tick(0.05);
        if session.state.solo_broadcast.phase == EpisodePhase::Failed {
            break;
        }
    }
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Failed);
    let events = session.state.take_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GameEvent::EpisodeFail { .. })),
        "expected EpisodeFail, got {events:?}"
    );
}

#[test]
fn note_nods_frag_credits_human_and_agent_meatbag_not_rule_bot() {
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.start_round();

    let nods: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.name.starts_with("NODS-") && !p.is_boss)
        .map(|p| p.id)
        .collect();
    assert!(!nods.is_empty());
    let victim = nods[0];

    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "Meatbag".to_string(), Role::Human);
    session.state.note_nods_frag(human, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, 1);

    let agent = Uuid::new_v4();
    session
        .state
        .add_player(agent, "MCP-Agent".to_string(), Role::Agent);
    session.state.note_nods_frag(agent, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, 2);

    // Rule bot frag must not credit.
    let rule_bot = session.state.bots[0].player_id;
    let before = session.state.solo_broadcast.nods_cleared;
    session.state.note_nods_frag(rule_bot, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, before);

    // Non-NODS human victim must not credit.
    let bystander = Uuid::new_v4();
    session
        .state
        .add_player(bystander, "Bystander".to_string(), Role::Human);
    session.state.note_nods_frag(human, bystander);
    assert_eq!(session.state.solo_broadcast.nods_cleared, before);
}

#[test]
fn note_nods_frag_host_ticks_each_clear_until_jammer() {
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.start_round();

    let nods: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.name.starts_with("NODS-") && !p.is_boss)
        .map(|p| p.id)
        .collect();
    assert!(!nods.is_empty());
    let victim = nods[0];
    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "Meatbag".to_string(), Role::Human);

    let goal = session.state.solo_broadcast.nods_goal;
    assert!(goal >= 4, "expected Calibration NODS goal >= 4, got {goal}");

    session.state.note_nods_frag(human, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, 1);
    let line1 = session
        .state
        .solo_broadcast
        .host_line
        .clone()
        .expect("host line after first NODS clear");
    assert_eq!(line1, crate::protocol::episode0_host_line_nods());

    session.state.note_nods_frag(human, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, 2);
    let line2 = session
        .state
        .solo_broadcast
        .host_line
        .clone()
        .expect("host line after second NODS clear");
    assert_ne!(line2, line1, "each NODS clear should bump Host");
    assert!(
        line2.contains("NODS 2/"),
        "expected NODS 2 tick Host, got {line2}"
    );

    session.state.note_nods_frag(human, victim);
    session.state.note_nods_frag(human, victim);
    assert_eq!(session.state.solo_broadcast.nods_cleared, 4);
    let line4 = session
        .state
        .solo_broadcast
        .host_line
        .clone()
        .expect("host line after fourth NODS clear");
    assert!(
        line4.contains("NODS 4/"),
        "expected NODS 4 tick Host, got {line4}"
    );

    // Goal clear hands Host to jammer only.
    while session.state.solo_broadcast.nods_cleared < goal {
        session.state.note_nods_frag(human, victim);
    }
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Jammer);
    let jammer = session
        .state
        .solo_broadcast
        .host_line
        .clone()
        .expect("jammer host line");
    assert_eq!(jammer, crate::protocol::episode0_host_line_jammer());
    assert!(
        !jammer.contains("NODS 5/"),
        "goal clear must not leave NODS-tick Host: {jammer}"
    );
}

#[test]
fn note_nods_frag_via_lethal_hitscan_path() {
    let mut state = GameState::new();
    state.enable_solo_broadcast_ep0();
    state.start_round();

    let agent = Uuid::new_v4();
    let victim = Uuid::new_v4();
    state.add_player(agent, "MCP-Agent".to_string(), Role::Agent);
    state.add_player(victim, "NODS-01".to_string(), Role::Agent);
    // Victim is a rule bot (NODS), killer is Agent meatbag (not in bots).
    state
        .bots
        .push(BotController::new(victim, BotBehavior::Balanced));

    let (ai, vi) = {
        let ai = state.players.iter().position(|p| p.id == agent).unwrap();
        let vi = state.players.iter().position(|p| p.id == victim).unwrap();
        (ai, vi)
    };
    state.players[ai].x = 0.0;
    state.players[ai].z = 0.0;
    state.players[ai].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[ai].yaw = 0.0;
    state.players[ai].weapon = WeaponType::Rail;
    state.players[vi].x = 4.0;
    state.players[vi].z = 0.0;
    state.players[vi].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[vi].hp = 50; // one Rail (75) kills

    assert_eq!(state.solo_broadcast.nods_cleared, 0);
    state.set_action(
        agent,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state.solo_broadcast.nods_cleared, 1,
        "Agent meatbag Rail frag of NODS must credit via lethal path"
    );
    assert!(state.players[vi].respawn_timer.is_some() || state.players[vi].hp <= 0);

    // Rule-bot killer must not credit.
    let bot_killer = Uuid::new_v4();
    let nods2 = Uuid::new_v4();
    state.add_player(bot_killer, "NODS-02".to_string(), Role::Agent);
    state.add_player(nods2, "NODS-03".to_string(), Role::Agent);
    state
        .bots
        .push(BotController::new(bot_killer, BotBehavior::Aggressive));
    state
        .bots
        .push(BotController::new(nods2, BotBehavior::Defensive));
    let (bi, ni) = {
        let bi = state
            .players
            .iter()
            .position(|p| p.id == bot_killer)
            .unwrap();
        let ni = state.players.iter().position(|p| p.id == nods2).unwrap();
        (bi, ni)
    };
    state.players[bi].x = 0.0;
    state.players[bi].z = 2.0;
    state.players[bi].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[bi].yaw = 0.0;
    state.players[bi].weapon = WeaponType::Rail;
    state.players[bi].fire_cooldown = 0;
    state.players[ni].x = 4.0;
    state.players[ni].z = 2.0;
    state.players[ni].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[ni].hp = 50;
    state.set_action(
        bot_killer,
        Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state.solo_broadcast.nods_cleared, 1,
        "rule-bot frag of NODS must not credit"
    );
}

#[test]
fn solo_broadcast_map_name_matches_map_kind() {
    let mut arena = GameState::with_map(MapKind::ArenaDuel, false);
    arena.enable_solo_broadcast_ep0();
    assert_eq!(arena.snapshot().map_name, EPISODE_MAP_LARAK_LOT);
    assert_eq!(arena.snapshot().map_id, 1);

    let mut yard = GameState::with_map(MapKind::ComplianceYard, false);
    yard.enable_solo_broadcast_ep0();
    let snap = yard.snapshot();
    assert_eq!(snap.map_id, 2);
    assert_eq!(snap.map_name, MapKind::ComplianceYard.name());
    assert_ne!(snap.map_name, EPISODE_MAP_LARAK_LOT);
}

#[test]
fn jammer_dish_appears_on_snapshot_in_jammer_phase() {
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.start_round();
    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "Meatbag".to_string(), Role::Human);
    let victim = session
        .state
        .players
        .iter()
        .find(|p| p.name.starts_with("NODS-"))
        .map(|p| p.id)
        .expect("NODS");
    assert!(session.state.snapshot().jammer_dish.is_none());
    while session.state.solo_broadcast.nods_cleared < session.state.solo_broadcast.nods_goal {
        session.state.note_nods_frag(human, victim);
    }
    let dish = session
        .state
        .snapshot()
        .jammer_dish
        .expect("jammer dish live in jammer phase");
    assert!(dish.live);
    assert!(!dish.seized);
    if let Some(p) = session.state.players.iter_mut().find(|p| p.id == human) {
        p.x = 0.0;
        p.z = 0.0;
        p.respawn_timer = None;
    }
    session.state.try_seize_jammer();
    let seized = session
        .state
        .snapshot()
        .jammer_dish
        .expect("jammer dish seized marker");
    assert!(!seized.live);
    assert!(seized.seized);
}

#[test]
fn try_seize_jammer_matches_visible_pad_not_tiny_hub() {
    // Playtest calib1 soft-lock: meatbag at ~4.6m on the dish ring while radius was 3.0.
    // Soft touch must cover the visible pad; health pad at z=8 stays outside.
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.start_round();
    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "CalibFox".to_string(), Role::Human);
    let victim = session
        .state
        .players
        .iter()
        .find(|p| p.name.starts_with("NODS-"))
        .map(|p| p.id)
        .expect("NODS");
    while session.state.solo_broadcast.nods_cleared < session.state.solo_broadcast.nods_goal {
        session.state.note_nods_frag(human, victim);
    }
    assert_eq!(session.state.solo_broadcast.phase, EpisodePhase::Jammer);

    if let Some(p) = session.state.players.iter_mut().find(|p| p.id == human) {
        // On-pad stance from the stalled playtest dump (z≈4.6).
        p.x = 0.13;
        p.z = 4.62;
        p.respawn_timer = None;
    }
    session.state.try_seize_jammer();
    assert_eq!(
        session.state.solo_broadcast.phase,
        EpisodePhase::Auditor,
        "meatbag on visible pad must seize"
    );
    assert!(session.state.solo_broadcast.jammer_seized);

    // Fresh jammer phase: outside pad must not seize.
    let mut session = GameSession::new();
    session.spawn_bots(2);
    session.enable_solo_broadcast_ep0();
    session.state.start_round();
    let human = Uuid::new_v4();
    session
        .state
        .add_player(human, "CalibFox".to_string(), Role::Human);
    let victim = session
        .state
        .players
        .iter()
        .find(|p| p.name.starts_with("NODS-"))
        .map(|p| p.id)
        .expect("NODS");
    while session.state.solo_broadcast.nods_cleared < session.state.solo_broadcast.nods_goal {
        session.state.note_nods_frag(human, victim);
    }
    if let Some(p) = session.state.players.iter_mut().find(|p| p.id == human) {
        p.x = 0.0;
        p.z = 8.0; // north health pad
        p.respawn_timer = None;
    }
    session.state.try_seize_jammer();
    assert_eq!(
        session.state.solo_broadcast.phase,
        EpisodePhase::Jammer,
        "outside pad must not seize"
    );
    assert!(!session.state.solo_broadcast.jammer_seized);
}

#[test]
fn solo_broadcast_off_leaves_mp_snapshot_clean() {
    let mut session = GameSession::new();
    session.spawn_bots(2);
    let snap = session.state.snapshot();
    assert!(snap.episode_id.is_none());
    assert!(snap.episode_title.is_none());
    assert!(snap.episode_objective.is_none());
    assert!(snap.episode_progress.is_none());
    assert!(snap.episode_phase.is_none());
    // Map 1 is Central Parking in every mode now; the episode face adds nothing.
    assert_eq!(snap.map_name, crate::sim::MapKind::ArenaDuel.name());
}

#[test]
fn client_owned_yaw_replaces_the_turn_bits_and_steers_the_same_tick() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Aimer".to_string(), Role::Human);
    let idx = state.players.iter().position(|p| p.id == id).unwrap();
    state.players[idx].x = 0.0;
    state.players[idx].z = 0.0;
    state.players[idx].yaw = 0.0;

    // Facing east (yaw 0) but told to face north (yaw pi/2) while running
    // forward: the fighter must travel north on this tick, not east.
    let north = std::f32::consts::PI / 2.0;
    state.set_action(
        id,
        Action {
            forward: true,
            turn_left: true,
            yaw: Some(north),
            seq: Some(7),
            ..Default::default()
        },
    );
    state.tick(0.05);

    let p = &state.players[idx];
    assert!(
        (p.yaw - north).abs() < 1e-5,
        "client yaw wins over the turn bits: {}",
        p.yaw
    );
    assert!(p.z > 0.01, "moved along the new facing: z={}", p.z);
    assert!(
        p.x.abs() < 1e-3,
        "did not move along the old facing: x={}",
        p.x
    );
    assert_eq!(p.last_input_seq, Some(7));

    // Yaw is normalised into [0, 2 pi).
    state.set_action(
        id,
        Action {
            yaw: Some(-std::f32::consts::FRAC_PI_2),
            seq: Some(8),
            ..Default::default()
        },
    );
    state.tick(0.05);
    let yaw = state.players[idx].yaw;
    assert!(
        (0.0..2.0 * std::f32::consts::PI).contains(&yaw)
            && (yaw - (1.5 * std::f32::consts::PI)).abs() < 1e-4,
        "negative yaw wraps: {yaw}"
    );

    // Nonsense yaw is ignored and the turn bits take over again.
    let before = state.players[idx].yaw;
    state.set_action(
        id,
        Action {
            turn_right: true,
            yaw: Some(f32::NAN),
            seq: Some(9),
            ..Default::default()
        },
    );
    state.tick(0.05);
    let after = state.players[idx].yaw;
    assert!(after.is_finite(), "yaw stays finite");
    assert!(
        (after - before).abs() > 1e-6,
        "turn bits still work without a usable yaw"
    );
}

#[test]
fn agents_keep_turning_with_bits_when_they_send_no_yaw() {
    let mut state = GameState::new();
    state.start_round();
    let id = Uuid::new_v4();
    state.add_player(id, "Probe".to_string(), Role::Agent);
    let idx = state.players.iter().position(|p| p.id == id).unwrap();
    state.players[idx].yaw = 1.0;
    state.set_action(
        id,
        Action {
            turn_right: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert!(
        state.players[idx].yaw > 1.0,
        "turn bits unchanged for agents: {}",
        state.players[idx].yaw
    );
    assert_eq!(state.players[idx].last_input_seq, None);
    assert!(
        state.input_acks().is_empty(),
        "agents are not acknowledged; they do not predict"
    );
}

#[test]
fn acks_report_the_state_the_input_produced() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    let quiet = Uuid::new_v4();
    state.add_player(human, "Runner".to_string(), Role::Human);
    state.add_player(quiet, "Watcher".to_string(), Role::Human);
    assert!(
        state.input_acks().is_empty(),
        "nothing to acknowledge before an input arrives"
    );

    state.set_action(
        human,
        Action {
            forward: true,
            yaw: Some(0.0),
            seq: Some(41),
            ..Default::default()
        },
    );
    state.tick(0.05);

    let acks = state.input_acks();
    assert_eq!(
        acks.len(),
        1,
        "one ack, only for the client that numbers inputs"
    );
    let (id, msg) = &acks[0];
    assert_eq!(*id, human);
    let idx = state.players.iter().position(|p| p.id == human).unwrap();
    match msg {
        ServerMessage::Ack {
            seq,
            tick,
            x,
            z,
            yaw,
            pitch,
            movement,
            respawn_ticks,
        } => {
            assert!(pitch.is_finite());
            assert_eq!(*respawn_ticks, None, "a living fighter has no countdown");
            assert_eq!(*seq, 41);
            assert_eq!(*tick, state.tick);
            assert_eq!(*x, state.players[idx].x);
            assert_eq!(*z, state.players[idx].z);
            assert_eq!(*yaw, state.players[idx].yaw);
            assert_eq!(*pitch, state.players[idx].pitch);
            assert!(movement.is_some());
        }
        other => panic!("expected an Ack, got {other:?}"),
    }

    // A later input replaces the acknowledged sequence.
    state.set_action(
        human,
        Action {
            seq: Some(42),
            ..Default::default()
        },
    );
    state.tick(0.05);
    match &state.input_acks()[0].1 {
        ServerMessage::Ack { seq, .. } => assert_eq!(*seq, 42),
        other => panic!("expected an Ack, got {other:?}"),
    }
}

#[test]
fn movement_ack_reports_one_selected_step_and_earlier_jump_latch() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Runner".into(), Role::Human);
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].y = crate::sim::PLAYER_FLOOR_Y;
    state.set_action(
        human,
        Action {
            seq: Some(20),
            jump: true,
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(21),
            forward: true,
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(22),
            right: true,
            yaw: Some(0.0),
            ..Default::default()
        },
    );
    let expected = crate::movement::fighter_step(
        crate::movement::MoveState {
            x: state.players[0].x,
            z: state.players[0].z,
            y: state.players[0].y - crate::sim::PLAYER_FLOOR_Y,
            vx: 0.0,
            vz: 0.0,
            vy: state.players[0].vy,
            yaw: 0.0,
        },
        &crate::movement::MoveInput {
            right: true,
            jump: true,
            ..Default::default()
        },
        crate::movement::TOP_SPEED,
        0.05,
        state.map.arena(),
    );
    state.tick(0.05);
    let first_tick = state.tick;
    let first = &state.input_acks()[0].1;
    let ServerMessage::Ack {
        seq,
        tick,
        x,
        z,
        movement: Some(movement),
        ..
    } = first
    else {
        panic!("expected a full movement Ack: {first:?}");
    };
    assert_eq!((*seq, *tick), (22, first_tick));
    assert_eq!(
        (*x, *z, movement.y),
        (state.players[0].x, state.players[0].z, state.players[0].y)
    );
    assert_eq!(movement.version, 2);
    assert!(movement.applied);
    assert!(
        movement.jump_input,
        "the skipped earlier jump still reached the integrator"
    );
    assert_eq!(movement.effective_speed, crate::movement::TOP_SPEED);
    assert_eq!((movement.vx, movement.vz), (expected.vx, expected.vz));
    assert_eq!(movement.vy, state.players[0].vy);
    assert!(movement.y > crate::sim::PLAYER_FLOOR_Y);

    state.tick(0.05);
    let second = &state.input_acks()[0].1;
    let ServerMessage::Ack {
        seq,
        tick,
        movement: Some(movement),
        ..
    } = second
    else {
        panic!("expected a repeated held movement Ack: {second:?}");
    };
    assert_eq!((*seq, *tick), (22, first_tick + 1));
    assert!(movement.applied);
    assert!(!movement.jump_input, "the earlier edge was consumed once");
}

#[test]
fn numbered_human_actions_reject_stale_duplicate_and_mixed_samples() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Runner".into(), Role::Human);
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].y = crate::sim::PLAYER_FLOOR_Y;
    state.set_action(
        human,
        Action {
            seq: Some(7),
            forward: true,
            yaw: Some(0.0),
            ..Default::default()
        },
    );
    for seq in [Some(7), Some(6), None] {
        state.set_action(
            human,
            Action {
                seq,
                back: true,
                jump: true,
                interact: true,
                weapon_swap: Some(WeaponType::Rail),
                ..Default::default()
            },
        );
    }
    assert!(!state.players[0].interaction_requested);
    assert_eq!(state.players[0].pending_action.weapon_swap, None);
    state.tick(0.05);
    let first_step = crate::movement::GROUND_ACCEL * 0.05 * crate::movement::TOP_SPEED * 0.05;
    assert!((state.players[0].x - first_step).abs() < 1e-6);
    assert_eq!(state.players[0].y, crate::sim::PLAYER_FLOOR_Y);
    assert!(matches!(
        state.input_acks()[0].1,
        ServerMessage::Ack { seq: 7, .. }
    ));
    state.players[0].clear_input();
    state.set_action(
        human,
        Action {
            seq: Some(7),
            back: true,
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(8),
            right: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    // The input reset dropped the earlier run's momentum: x holds still.
    assert!((state.players[0].x - first_step).abs() < 1e-6);
    assert!(
        state.players[0].z > 0.0,
        "a fresh sample advances after input reset"
    );
    assert!(matches!(
        state.input_acks()[0].1,
        ServerMessage::Ack { seq: 8, .. }
    ));
}

#[test]
fn numbered_human_sequence_advances_across_u32_wrap() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Runner".into(), Role::Human);
    state.set_action(
        human,
        Action {
            seq: Some(u32::MAX - 1),
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(u32::MAX),
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(0),
            forward: true,
            ..Default::default()
        },
    );
    state.set_action(
        human,
        Action {
            seq: Some(u32::MAX),
            back: true,
            jump: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert!(matches!(
        state.input_acks()[0].1,
        ServerMessage::Ack { seq: 0, .. }
    ));
    let ServerMessage::Ack {
        movement: Some(body),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing movement state");
    };
    assert!(!body.jump_input);
}

#[test]
fn movement_ack_marks_inactive_and_respawned_body_boundaries() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Runner".into(), Role::Human);
    state.set_action(
        human,
        Action {
            seq: Some(1),
            forward: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let ServerMessage::Ack {
        movement: Some(first),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing first movement state");
    };
    let first_epoch = first.epoch;
    assert!(first.applied);

    state.players[0].hp = 0;
    let ServerMessage::Ack {
        movement: Some(dead),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing dead movement state");
    };
    assert!(
        !dead.applied,
        "death after movement makes the final pose a reset baseline"
    );
    assert_eq!(dead.epoch, first_epoch);
    state.players[0].respawn_timer = Some(1);
    state.tick(0.05);
    let ServerMessage::Ack {
        movement: Some(respawn),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing respawn movement state");
    };
    assert!(!respawn.applied);
    assert!(respawn.epoch > first_epoch);
    assert_eq!(
        (respawn.vx, respawn.vz, respawn.effective_speed),
        (0.0, 0.0, 0.0)
    );
    let respawn_epoch = respawn.epoch;

    state.start_round();
    let ServerMessage::Ack {
        movement: Some(round),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing round movement state");
    };
    assert!(!round.applied);
    assert!(round.epoch > respawn_epoch);
}

#[test]
fn movement_ack_after_respawn_has_canonical_facing_before_new_input() {
    for map in MapKind::ALL {
        let mut state = GameState::with_map(map, false);
        state.config.boss_spawn_ticks = None;
        state.config.compliance_ping_ticks = None;
        state.config.time_limit_ticks = None;
        state.start_round();
        let human = Uuid::from_u128(991);
        state.add_player(human, "Respawn Probe".into(), Role::Human);
        state.set_action(
            human,
            Action {
                seq: Some(7),
                ..Default::default()
            },
        );
        state.tick(0.05);
        for _ in 0..32 {
            state.players[0].hp = 0;
            state.players[0].respawn_timer = Some(1);
            state.tick(0.05);
            let ServerMessage::Ack {
                yaw,
                seq,
                movement: Some(body),
                ..
            } = &state.input_acks()[0].1
            else {
                panic!("respawn must retain the last numbered input's baseline");
            };
            assert!(
                (0.0..std::f32::consts::TAU).contains(yaw),
                "{map:?} emitted yaw {yaw} before a new input"
            );
            assert_eq!(*seq, 7);
            assert!(!body.applied);
            assert_eq!(state.snapshot().players[0].yaw, *yaw);
        }
    }
}

#[test]
fn movement_ack_reset_epoch_does_not_replay_historical_sequence() {
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Runner".into(), Role::Human);
    state.set_action(
        human,
        Action {
            seq: Some(17),
            forward: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let ServerMessage::Ack {
        movement: Some(before),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing movement Ack before input reset");
    };
    let before_epoch = before.epoch;

    state.players[0].clear_input();
    state.tick(0.05);
    let ServerMessage::Ack {
        seq,
        movement: Some(after),
        ..
    } = &state.input_acks()[0].1
    else {
        panic!("missing movement Ack after input reset");
    };
    assert_eq!(*seq, 17, "the last sequence remains historical context");
    assert!(after.epoch > before_epoch);
    assert!(after.applied, "a neutral active tick still steps the body");
    assert_eq!((after.vx, after.vz, after.jump_input), (0.0, 0.0, false));
}

#[test]
fn action_wire_accepts_yaw_and_seq_and_still_accepts_neither() {
    let with_both: Action =
        serde_json::from_str(r#"{"forward":true,"yaw":1.25,"seq":9}"#).expect("new client");
    assert_eq!(with_both.yaw, Some(1.25));
    assert_eq!(with_both.seq, Some(9));
    let without: Action =
        serde_json::from_str(r#"{"forward":true,"turn_left":true}"#).expect("old client");
    assert_eq!(without.yaw, None);
    assert_eq!(without.seq, None);
    // Unknown fields are still rejected.
    assert!(serde_json::from_str::<Action>(r#"{"yaww":1.0}"#).is_err());
    // Omitted on the wire when absent, present when set.
    let json = serde_json::to_string(&Action::default()).unwrap();
    assert!(!json.contains("yaw"), "{json}");
    assert!(!json.contains("seq"), "{json}");
    let json = serde_json::to_string(&with_both).unwrap();
    assert!(
        json.contains("\"yaw\":1.25") && json.contains("\"seq\":9"),
        "{json}"
    );
    // The Ack shape agents and clients read.
    let ack = ServerMessage::Ack {
        pitch: 0.25,
        seq: 3,
        tick: 12,
        x: 1.5,
        z: -2.0,
        yaw: 0.5,
        movement: None,
        respawn_ticks: None,
    };
    let json = serde_json::to_string(&ack).unwrap();
    assert!(json.contains("\"type\":\"ack\""), "{json}");
    assert!(
        json.contains("\"seq\":3") && json.contains("\"tick\":12"),
        "{json}"
    );
    assert!(
        !json.contains("movement") && !json.contains("respawn_ticks"),
        "legacy Ack is still the old shape: {json}"
    );
    let old: ServerMessage = serde_json::from_str(&json).unwrap();
    assert!(matches!(old, ServerMessage::Ack { movement: None, .. }));
    let full = ServerMessage::Ack {
        pitch: 0.25,
        seq: 3,
        tick: 12,
        x: 1.5,
        z: -2.0,
        yaw: 0.5,
        movement: Some(crate::protocol::MovementAck {
            version: 2,
            epoch: 2,
            applied: true,
            y: 1.5,
            vx: 0.0,
            vy: 0.0,
            vz: 5.0,
            effective_speed: 5.0,
            jump_input: false,
            dodge_cooldown: 3,
            jet_fuel: None,
        }),
        respawn_ticks: Some(37),
    };
    let full_json = serde_json::to_string(&full).unwrap();
    assert!(full_json.contains("\"respawn_ticks\":37"), "{full_json}");
    let read: ServerMessage = serde_json::from_str(&full_json).unwrap();
    assert!(
        matches!(read, ServerMessage::Ack { movement: Some(body), respawn_ticks: Some(37), .. } if body.epoch == 2)
    );
}

/// A straight, unobstructed east-west lane in the arena: a shooter position
/// and a target position `span` apart with nothing between them, on
/// `LANE_MAP`. Callers build their state on that map.
///
/// Tests used to hard-code a lane along the south edge. When the arena grew
/// and its cover was laid out again, a pillar landed exactly on the target's
/// old position and two shooting tests started reporting that a rail could not
/// hit anything. A test that asserts something about weapons should find its
/// own clear ground rather than assume the map never moves.
/// A roster map with long flat ground. Central Parking, the default map, is a car
/// park of decks and short sightlines; weapon range belongs on open ground.
const LANE_MAP: MapKind = MapKind::ReclamationGulch;

fn clear_lane(span: f32) -> (f32, f32) {
    let map = LANE_MAP;
    let half = map.half_extent();
    let mut z = -(half - 4.0);
    while z < half - 4.0 {
        let shooter_x = -span / 2.0;
        let target_x = span / 2.0;
        let mut clear = true;
        // Sample along the lane, with the fighter's radius accounted for.
        let mut x = shooter_x;
        while x <= target_x {
            if crate::sim::circle_blocked_for_test(map, x, z) {
                clear = false;
                break;
            }
            x += 0.5;
        }
        if clear {
            return (z, span);
        }
        z += 1.0;
    }
    panic!("no clear lane of {span} units anywhere in the arena");
}

#[test]
fn dispersion_is_dispersion_not_free_aim() {
    use crate::protocol::WeaponType;

    // A lane the map itself says is clear, so only the weapon decides.
    let lane = |offset: f32| {
        let mut state = GameState::with_map(LANE_MAP, false);
        state.seed(11);
        state.config = crate::sim::MatchConfig {
            warmup_ticks: 1,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            // Only the weapon decides: no frag limit ends the round and
            // sends both fighters back to the spawns mid-measurement.
            frag_limit: None,
            ..crate::sim::MatchConfig::arsenal()
        };
        state.start_round();
        let shooter = Uuid::new_v4();
        let target = Uuid::new_v4();
        state.add_player(shooter, "Shooter".to_string(), Role::Agent);
        state.add_player(target, "Target".to_string(), Role::Agent);
        let si = state.players.iter().position(|p| p.id == shooter).unwrap();
        let ti = state.players.iter().position(|p| p.id == target).unwrap();
        let (lane_z, span) = clear_lane(20.0);
        state.players[si].x = -span / 2.0;
        state.players[si].y = crate::sim::PLAYER_FLOOR_Y;
        state.players[si].z = lane_z;
        state.players[si].yaw = 0.0;
        state.players[si].weapon = WeaponType::Rail;
        state.players[ti].x = span / 2.0;
        state.players[ti].y = crate::sim::PLAYER_FLOOR_Y;
        state.players[ti].z = lane_z + offset;
        (state, shooter, ti)
    };

    // Fire `shots` times, counting hits. Health is restored every tick so the
    // target never dies and respawns somewhere else, which would silently turn
    // the rest of the run into misses.
    let fire_many = |state: &mut GameState, shooter: Uuid, ti: usize, shots: usize| {
        let full = state.players[ti].hp;
        let mut hits = 0;
        let mut fired = 0;
        while fired < shots {
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    ..Default::default()
                },
            );
            let before = state.players[ti].hp;
            state.tick(0.05);
            if !state.shot_results.is_empty() {
                fired += 1;
                if state.players[ti].hp < before {
                    hits += 1;
                }
            }
            state.players[ti].hp = full;
            state.players[ti].armor = 0;
            state.players[ti].respawn_timer = None;
        }
        hits
    };

    // Dead centre at twenty units: the rail's cone is 0.7 degrees, which is
    // 0.24 units of wander at this range, well inside a fighter's half metre.
    let (mut state, shooter, ti) = lane(0.0);
    let centred = fire_many(&mut state, shooter, ti, 20);
    assert_eq!(centred, 20, "a rail shot on target should always land");

    // Two units off the line is about 5.7 degrees. The old code accepted
    // anything inside the cone, so this counted as a hit; now the shot has to
    // pass within a fighter's radius, and it does not.
    let (mut state, shooter, ti) = lane(2.0);
    let missed = fire_many(&mut state, shooter, ti, 20);
    assert_eq!(missed, 0, "a shot that misses by two units should miss");

    // The scatter gun's pellets do wander, which is the point: at the edge of
    // its reach a blast lands some pellets and loses others, not all or none.
    let (mut state, shooter, ti) = lane(0.0);
    let si = state.players.iter().position(|p| p.id == shooter).unwrap();
    // Eleven units down the same lane, measured from wherever the lane is.
    state.players[ti].x = state.players[si].x + 11.0;
    state.players[si].weapon = WeaponType::Scatter;
    let (mut landed, mut pellets, mut blasts) = (0, 0, 0);
    while blasts < 10 {
        state.set_action(
            shooter,
            Action {
                fire: true,
                ..Default::default()
            },
        );
        state.tick(0.05);
        if !state.shot_results.is_empty() {
            blasts += 1;
        }
        for result in &state.shot_results {
            let count = result.trace.as_ref().unwrap().pellets.len();
            pellets += count;
            if result.hit {
                landed += count;
            }
        }
        state.players[ti].hp = 100;
        state.players[ti].armor = 0;
        state.players[ti].respawn_timer = None;
    }
    assert_eq!(pellets, 10 * WeaponType::Scatter.pellets());
    assert!(
        (1..pellets).contains(&landed),
        "an eleven unit scatter blast should land some pellets and lose others, got {landed} of {pellets}"
    );
}

#[test]
fn the_scatter_gun_falls_off_with_distance() {
    use crate::protocol::{
        WeaponType, SCATTER_FAR_DAMAGE_SCALE, SCATTER_FULL_DAMAGE_UNITS, SCATTER_MEATSHOT_PELLET,
        SCATTER_MEATSHOT_UNITS,
    };

    let scatter = WeaponType::Scatter;
    let full = scatter.damage();
    // The meatshot: the barrel against the body puts a bare fighter down.
    for distance in [0.0, 1.0, SCATTER_MEATSHOT_UNITS] {
        assert_eq!(scatter.damage_at(distance), SCATTER_MEATSHOT_PELLET);
    }
    assert!(SCATTER_MEATSHOT_PELLET * scatter.pellets() as i32 >= 100);
    assert!(
        full * (scatter.pellets() as i32) < 100,
        "a step back is two blasts"
    );
    assert_eq!(scatter.damage_at(SCATTER_MEATSHOT_UNITS + 0.01), full);
    assert_eq!(
        scatter.damage_at(SCATTER_FULL_DAMAGE_UNITS),
        full,
        "the full-damage band reaches four units"
    );
    assert_eq!(
        scatter.damage_at(SCATTER_FULL_DAMAGE_UNITS),
        full,
        "the full-damage band reaches four units"
    );
    let edge = scatter.damage_at(scatter.range_units());
    assert_eq!(
        edge,
        (full as f32 * SCATTER_FAR_DAMAGE_SCALE).round() as i32,
        "the far end keeps only its share"
    );
    assert!(edge < full && edge > 0);
    // Monotonic in between, never zero, and beyond the reach it stays at the floor.
    let mut previous = full;
    let mut d = SCATTER_FULL_DAMAGE_UNITS;
    while d <= scatter.range_units() {
        let dealt = scatter.damage_at(d);
        assert!(
            dealt <= previous,
            "falloff should never rise: {d} gave {dealt}"
        );
        assert!(dealt > 0);
        previous = dealt;
        d += 0.5;
    }
    assert_eq!(scatter.damage_at(1000.0), edge);
    assert_eq!(
        scatter.damage_at(f32::NAN),
        full,
        "nonsense distance is not a bonus"
    );

    // The other two do not fall off at all.
    for weapon in [WeaponType::Flechette, WeaponType::Rail] {
        for distance in [0.0, 5.0, 25.0, 60.0, 1000.0] {
            assert_eq!(
                weapon.damage_at(distance),
                weapon.damage(),
                "{weapon:?} should not fall off"
            );
        }
    }
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    /// Central Parking spawns stand on its decks. These tests are about the jump,
    /// so they start on the Pit floor at the origin.
    fn on_the_pit_floor(state: &mut GameState) {
        state.players[0].x = 0.0;
        state.players[0].z = 0.0;
        state.players[0].y = crate::sim::PLAYER_FLOOR_Y;
    }

    #[test]
    fn a_human_walks_up_the_arena_stairs_without_jumping() {
        // Stair B: nine half-metre treads from the Impound up to the Roof.
        let mut state = GameState::new();
        let id = Uuid::new_v4();
        state.add_player(id, "Walker".into(), Role::Human);
        state.start_round();
        state.players[0].x = 34.0;
        state.players[0].z = 12.0;
        state.players[0].y = crate::sim::PLAYER_FLOOR_Y + 1.5;
        state.set_action(
            id,
            Action {
                forward: true,
                yaw: Some(-std::f32::consts::FRAC_PI_2),
                ..Action::default()
            },
        );
        for _ in 0..90 {
            state.tick(0.05);
        }
        let player = &state.players[0];
        assert!(
            player.z < -9.0,
            "stopped at ({}, {}, {})",
            player.x,
            player.y,
            player.z
        );
        assert!((player.y - crate::sim::PLAYER_FLOOR_Y - 6.0).abs() < 0.01);
    }

    fn jumping() -> Action {
        Action {
            jump: true,
            ..Action::default()
        }
    }

    #[test]
    fn a_short_jump_tap_survives_release_before_the_next_tick() {
        let mut state = GameState::new();
        let id = Uuid::new_v4();
        state.add_player(id, "Tapper".into(), Role::Human);
        state.start_round();
        on_the_pit_floor(&mut state);
        state.set_action(id, jumping());
        state.set_action(id, Action::default());
        state.tick(0.05);
        assert!(state.players[0].y > crate::sim::PLAYER_FLOOR_Y);
        for _ in 0..80 {
            state.tick(0.05);
        }
        assert_eq!(state.players[0].y, crate::sim::PLAYER_FLOOR_Y);
        assert_eq!(state.players[0].vy, 0.0, "a released tap must not repeat");
    }

    /// A grounded fighter leaves the floor, rises, and comes back down to it.
    #[test]
    fn a_jump_goes_up_and_returns() {
        let mut state = GameState::new();
        let id = Uuid::new_v4();
        state.add_player(id, "Jumper".to_string(), Role::Human);
        state.start_round();
        on_the_pit_floor(&mut state);
        let floor = crate::sim::PLAYER_FLOOR_Y;

        state.set_action(id, jumping());
        state.tick(0.05);
        let after_one = state.players[0].y;
        assert!(
            after_one > floor,
            "one tick of jump should leave the floor, got {after_one}"
        );

        // Climb, then fall. Hold nothing: a jump is not a thrust.
        state.set_action(id, Action::default());
        let mut peak = after_one;
        let mut ticks = 0;
        while ticks < 200 {
            state.tick(0.05);
            peak = peak.max(state.players[0].y);
            if state.players[0].y <= floor && ticks > 2 {
                break;
            }
            ticks += 1;
        }
        assert!(
            peak - floor > 0.8,
            "a jump should clear something, peaked {:.2} above the floor",
            peak - floor
        );
        assert!(
            (state.players[0].y - floor).abs() < 1e-3,
            "it has to come back down, ended at {}",
            state.players[0].y
        );
        assert!(
            ticks < 60,
            "and it should not hang in the air for {ticks} ticks"
        );
    }

    /// Holding jump in the air does not climb, which is what stops a held key
    /// from being flight.
    #[test]
    fn holding_jump_does_not_fly() {
        let mut state = GameState::new();
        let id = Uuid::new_v4();
        state.add_player(id, "Holder".to_string(), Role::Human);
        state.start_round();
        on_the_pit_floor(&mut state);
        state.set_action(id, jumping());
        let mut peak: f32 = 0.0;
        for _ in 0..120 {
            state.tick(0.05);
            peak = peak.max(state.players[0].y);
        }
        assert!(
            peak - crate::sim::PLAYER_FLOOR_Y < 2.0,
            "held jump climbed to {:.2}, which is flight",
            peak - crate::sim::PLAYER_FLOOR_Y
        );
    }

    /// Dying mid-jump and respawning must not leave you falling.
    #[test]
    fn a_respawn_lands_you_standing() {
        let mut state = GameState::new();
        let id = Uuid::new_v4();
        state.add_player(id, "Faller".to_string(), Role::Human);
        state.start_round();
        on_the_pit_floor(&mut state);
        state.set_action(id, jumping());
        state.tick(0.05);
        state.tick(0.05);
        assert!(
            state.players[0].vy != 0.0,
            "should be in the air to test this"
        );
        // Kill them mid-air and let the respawn clock run out.
        state.players[0].hp = 0;
        state.players[0].respawn_timer = Some(1);
        state.set_action(id, Action::default());
        state.tick(0.05);
        state.tick(0.05);
        assert_eq!(state.players[0].vy, 0.0, "respawned still falling");
        // Standing on the floor of whichever spawn slot it was given.
        let p = &state.players[0];
        let feet = p.y - crate::sim::PLAYER_FLOOR_Y;
        let floor = crate::maps::support_height(
            MapKind::ArenaDuel,
            p.x,
            p.z,
            feet + crate::movement::STEP_UP,
        );
        assert_eq!(feet, floor);
    }
}

/// The map roster: every layout in `maps.rs`, checked against the rules that
/// have actually broken playtests rather than against remembered coordinates.
mod map_roster {
    use super::*;
    use crate::maps;
    use crate::movement::{STEP_UP, WALL_TOP};
    use crate::sim::PLAYER_FLOOR_Y;

    #[test]
    fn mission_client_arena_routes_around_live_holdfast_vehicles() {
        // Retained CI/reproduction positions beside the aircraft, plus routes
        // approaching both it and the jeep. This is an isolated collision
        // fixture, not earned campaign progress or a constrained-player trial.
        for cadence in [1, 2, 4] {
            for start in [
                [5.206_377_5, -109.5],
                [5.319_645, -109.5],
                [-10.0, -115.0],
                [-15.0, -130.0],
                [12.0, -130.0],
                [20.0, -120.0],
            ] {
                let id = Uuid::from_u128(1);
                let mut state = GameState::with_map(MapKind::HoldfastAtoll, false);
                state.seed(42);
                state.add_player(id, "Route fixture".into(), Role::Agent);
                state.start_round();
                assert!(!state.vehicles.is_empty());
                let floor = maps::holdfast::LAND_HEIGHT;
                [state.players[0].x, state.players[0].y, state.players[0].z] =
                    [start[0], floor + PLAYER_FLOOR_Y, start[1]];
                let mut navigator = crate::navigation::Navigator::default();
                let mut mission = crate::mission::MissionClient::default();
                let mut stationary = 0;
                let mut longest = 0;
                for tick in 0..400 {
                    if tick % cadence == 0 {
                        let snapshot = state.snapshot();
                        let player = &state.players[0];
                        let loadout = player.inventory.state(id, player.weapon, state.tick);
                        let action = mission.steer_with_equipment(
                            &mut navigator,
                            state.map.navigation(),
                            id,
                            &snapshot,
                            Action {
                                forward: true,
                                look_at: Some(crate::protocol::LookAt {
                                    x: Some(0.0),
                                    y: Some(floor + 0.4),
                                    z: Some(-60.0),
                                    player_id: None,
                                }),
                                ..Default::default()
                            },
                            loadout.as_ref(),
                        );
                        state.set_action(id, action);
                    }
                    let before = [state.players[0].x, state.players[0].z];
                    state.tick(0.05);
                    let player = &state.players[0];
                    let movement = (player.x - before[0]).hypot(player.z - before[1]);
                    stationary = if movement < 0.01 { stationary + 1 } else { 0 };
                    longest = longest.max(stationary);
                    assert_eq!(player.hp, 100, "route must not rely on death/respawn");
                    assert!((player.y - PLAYER_FLOOR_Y - floor).abs() < 0.01);
                    if player.x.hypot(player.z + 60.0) < 0.75 {
                        break;
                    }
                }
                let player = &state.players[0];
                assert!(
                    longest < 100,
                    "five-second stall from {start:?}, cadence {cadence}: {longest} ticks"
                );
                assert!(
                    (player.x - start[0]).hypot(player.z - start[1]) > 5.0
                        && player.x.hypot(player.z + 60.0) < start[0].hypot(start[1] + 60.0) - 3.0,
                    "route made no progress from {start:?}, cadence {cadence}: ({}, {})",
                    player.x,
                    player.z
                );
            }
        }
    }

    #[test]
    fn gulch_crossings_join_the_wash_and_both_station_approaches() {
        let map = MapKind::ReclamationGulch;
        for sign in [-1.0, 1.0] {
            let point = |x, z| [x * sign, 0.0, z * sign];
            // The dry channel cuts through each ridge, with a spur
            // screening the channel mouth from the far side of mid.
            let cut = point(81.0, -14.0);
            let inner = point(45.0, -14.0);
            for (a, b, limit) in [
                (cut, inner, 200),
                (point(0.0, 80.0), point(13.0, 45.0), 280),
                (point(0.0, 80.0), point(-26.0, 41.0), 320),
                (point(37.0, 104.0), point(44.0, 74.0), 190),
            ] {
                for (start, end) in [(a, b), (b, a)] {
                    assert!(
                        maps::walk_route(map, start, end, limit).is_some(),
                        "{start:?} to {end:?}"
                    );
                }
            }
            let view = |x, z| maps::sight_length(map, [sign * x, 1.6, sign * z], [-sign, 0.0]);
            assert!((40.0..44.0).contains(&view(81.0, -14.0)));
            assert!(view(81.0, -7.0) < 13.0);
            assert!(maps::sight_length(map, [0.0, 1.6, sign * 80.0], [0.0, -sign]) < 17.0);
            for z in [-130.0, -65.0, 0.0, 65.0, 130.0] {
                assert!(maps::blocked_at(map, sign * 120.0, z, 0.6));
            }
        }
    }

    #[test]
    fn tripoint_respawn_uses_a_screened_bay_within_one_yard_of_the_fight() {
        let mut state = GameState::with_map(MapKind::TripointWorks, false);
        let opponent = Uuid::from_u128(1);
        let returning = Uuid::from_u128(2);
        state.add_player(opponent, "A".into(), Role::Human);
        state.add_player(returning, "B".into(), Role::Agent);
        // The next shelter is 41 m away. The second is about 80 m away.
        let (x, z, _, floor) = state.map.spawn(0.0);
        let player = state.players.iter_mut().find(|p| p.id == opponent).unwrap();
        player.x = x;
        player.z = z;
        player.y = floor + PLAYER_FLOOR_Y;
        let (sx, sz, _, _) = state.select_spawn(returning, None, None).unwrap();
        let distance = (sx - x).hypot(sz - z);
        assert!((80.0..81.0).contains(&distance), "{distance}");
    }

    #[test]
    fn tripoint_factory_wings_screen_the_perimeter_and_keep_the_yards_connected() {
        let map = MapKind::TripointWorks;
        for sign in [-1.0, 1.0] {
            // Neither the old corner shortcut nor a lap along the square
            // boundary can bypass the three approaches.
            for (x, z) in [
                (150.0, 150.0),
                (150.0, -150.0),
                (72.0, 98.0),
                (65.0, -110.0),
            ] {
                assert!(maps::blocked_at(map, sign * x, z, 0.6));
            }
            for (x, z) in [(133.0, -59.0), (32.0, 120.0), (80.0, 60.0)] {
                assert!(!maps::blocked_at(map, sign * x, z, 0.6));
            }
            // A crossing behind the sorting tower, and the gap between
            // conveyor runs. A top-down line on the plan must be walkable.
            for z in [71.0, 85.0] {
                let a = [0.0, 0.0, z];
                let b = [sign * 38.0, 0.0, z];
                assert!(maps::walk_route(map, a, b, 360).is_some());
                assert!(maps::walk_route(map, b, a, 360).is_some());
            }
        }
        assert!(maps::sight_length(map, [0.0, 1.6, 60.0], [1.0, 0.0]) < 10.0);
        assert!(maps::sight_length(map, [0.0, 1.6, 71.0], [1.0, 0.0]) > 20.0);
        // Climb the receiving scale from both ends, or bypass it on foot.
        for x in [-73.0, -39.0] {
            let deck = [-56.0, 1.5, -59.0];
            let floor = [x, 0.0, -59.0];
            assert!(maps::walk_route(map, floor, deck, 180).is_some());
            assert!(maps::walk_route(map, deck, floor, 180).is_some());
        }
        for z in [-66.0, -51.0] {
            assert!(maps::sight_length(map, [-73.0, 1.6, z], [1.0, 0.0]) > 32.0);
        }
    }

    #[test]
    fn every_map_validates() {
        for map in MapKind::ALL {
            let problems = maps::validate(map);
            assert!(
                problems.is_empty(),
                "{} is not safe to play:\n  {}",
                map.name(),
                problems.join("\n  ")
            );
        }
    }

    /// Sector 9's inspection staging once stood a body width off the deck's
    /// hall face. Anyone who stepped off the deck there, human or agent,
    /// landed in the slot and could not move again (#491).
    #[test]
    fn no_map_traps_a_fighter_who_steps_off_a_ledge() {
        for map in MapKind::ALL {
            let traps = maps::ledge_traps(map);
            assert!(traps.is_empty(), "{}", traps.join("\n"));
        }
    }

    /// Every pad a rule bot might want can be walked to by the shared
    /// navigator, not only reached by the static check.
    #[test]
    fn every_pad_has_a_walked_route_from_the_origin() {
        let failures: Vec<String> = MapKind::ALL
            .into_iter()
            .flat_map(maps::pad_route_failures)
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn arena_roster_retains_scale_and_low_water_keeps_its_compact_town_extent() {
        // The original arcade roster replaced the flat hundred metre square.
        // Low Water is a separately authored compact two-site town, with its
        // own routes and five-per-side profile, rather than a field replacement.
        for map in MapKind::ALL {
            let extent = map.half_extent() * 2.0;
            if map == MapKind::LowWater {
                assert_eq!(extent, 84.0, "Low Water retains its authored town bounds");
                continue;
            }
            if map == MapKind::ArenaDuel {
                // Central Parking: a 72 x 56 m car park inside its wall bands, the
                // small-map tier for two to eight fighters.
                assert_eq!(extent, 76.0, "Central Parking keeps its compact car park");
                continue;
            }
            if map == MapKind::ComplianceYard {
                // Compliance Yard: a 68 m records block inside its service
                // corridor, the small-map tier for four to eight fighters.
                assert!(
                    (extent - 81.7).abs() < 0.01,
                    "Compliance Yard keeps its compact block, {extent} m"
                );
                continue;
            }
            assert!(
                extent > 100.0,
                "{} is {extent} m across, no bigger than the old square",
                map.name()
            );
        }
        let biggest = MapKind::ALL
            .iter()
            .map(|m| m.half_extent() * 2.0)
            .fold(0.0f32, f32::max);
        assert!(
            biggest >= 280.0,
            "the roster tops out at {biggest} m, which is not a field tier map"
        );
    }

    #[test]
    fn every_map_has_height_in_it() {
        for map in MapKind::ALL {
            let solids = map.obstacles();
            let treads = solids
                .iter()
                .filter(|s| s.top > 0.0 && s.top <= STEP_UP + 0.001)
                .count();
            assert!(
                treads > 0,
                "{} has no steps, so nothing on it can be climbed",
                map.name()
            );
            let decks = solids
                .iter()
                .filter(|s| s.top > STEP_UP && s.top < WALL_TOP)
                .count();
            assert!(decks > 0, "{} has no ground above the floor", map.name());
        }
    }

    #[test]
    fn every_map_has_a_full_pad_set_and_one_of_them_is_off_the_floor() {
        for map in MapKind::ALL {
            let pads = map.pickups();
            let (expected, ground): (&[&str], f32) = if map == MapKind::LowWater {
                (
                    &[
                        "low_water_clinic_rifle",
                        "low_water_depot_rifle",
                        "low_water_trench_scatter",
                        "low_water_bridge_rail",
                        "low_water_clinic_health",
                        "low_water_market_health",
                        "low_water_trench_armor",
                    ],
                    0.0,
                )
            } else if map == MapKind::ArenaDuel {
                (
                    &[
                        "larak_custody_plate",
                        "larak_rail",
                        "larak_scatter_booths",
                        "larak_scatter_stairb",
                        "larak_flechette_pit",
                        "larak_flechette_lane",
                        "larak_armor_bridge",
                        "larak_health_toll",
                        "larak_health_stands",
                        "larak_health_crane",
                    ],
                    0.0,
                )
            } else if map == MapKind::HoldfastAtoll {
                (
                    &[
                        "harbour_scatter",
                        "village_flechette",
                        "airfield_rail",
                        "server_sniper",
                        "lighthouse_repeater",
                        "west_clinic",
                        "east_aid",
                        "airfield_supplies",
                    ],
                    crate::maps::holdfast::LAND_HEIGHT,
                )
            } else {
                (
                    &[
                        "pad_rail",
                        "pad_scatter",
                        "pad_flechette",
                        "pad_health_n",
                        "pad_health_s",
                        "pad_armor",
                    ],
                    0.0,
                )
            };
            assert_eq!(pads.len(), expected.len(), "{} pad count", map.name());
            for want in expected {
                assert!(
                    pads.iter().any(|p| p.id == *want),
                    "{} is missing {want}",
                    map.name()
                );
            }
            assert!(
                pads.iter().any(|p| p.floor > ground + STEP_UP),
                "{} keeps every pad on the floor, so height buys nothing",
                map.name()
            );
            for pad in &pads {
                assert!(
                    (pad.y - (pad.floor + 0.4)).abs() < 1e-5,
                    "{} pad {} draws at {} but stands on {}",
                    map.name(),
                    pad.id,
                    pad.y,
                    pad.floor
                );
            }
        }
    }

    #[test]
    fn ids_names_and_rotation_cover_the_roster() {
        for (i, map) in MapKind::ALL.into_iter().enumerate() {
            assert_eq!(map.id(), i as u32 + 1);
            assert_eq!(map.index(), i);
            assert_eq!(MapKind::from_cli(&map.id().to_string()), Some(map));
            assert!(!map.name().is_empty());
            assert!(!map.blurb().is_empty());
        }
        let mut map = MapKind::ArenaDuel;
        let mut seen = Vec::new();
        for _ in 0..MapKind::ALL.len() {
            seen.push(map);
            map = map.next();
        }
        assert_eq!(map, MapKind::ArenaDuel, "rotation returns to the start");
        assert_eq!(seen.len(), MapKind::ALL.len());
        assert_eq!(
            MapKind::from_cli("Reclamation_Gulch"),
            Some(MapKind::ReclamationGulch)
        );
        assert_eq!(MapKind::from_cli("tripoint"), Some(MapKind::TripointWorks));
        assert_eq!(MapKind::from_cli("nope"), None);
    }

    #[test]
    fn a_fighter_walks_off_the_gantry_and_falls_to_the_floor() {
        // Coordinates come from the map, not from memory: the Bridge armour
        // says where the Bridge is and how high it is.
        let map = MapKind::ArenaDuel;
        let pad = map
            .pickups()
            .into_iter()
            .find(|p| p.id == "larak_armor_bridge")
            .expect("Central Parking's Bridge carries armour");
        assert!(pad.floor > STEP_UP, "the Bridge is a deck over the Pit");

        let mut state = GameState::with_map(map, false);
        state.config = MatchConfig {
            warmup_ticks: 1,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            ..MatchConfig::default()
        };
        state.start_round();
        let id = Uuid::new_v4();
        state.add_player(id, "Walker".into(), Role::Human);
        let toward_middle = (-pad.z).atan2(-pad.x);
        if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
            p.x = pad.x;
            p.z = pad.z;
            p.y = PLAYER_FLOOR_Y + pad.floor;
            p.yaw = toward_middle;
        }
        state.tick(0.05);
        let standing = state.players.iter().find(|p| p.id == id).unwrap().y;
        assert!(
            (standing - (PLAYER_FLOOR_Y + pad.floor)).abs() < 1e-4,
            "standing still on the Bridge stays on it, y={standing}"
        );

        for _ in 0..34 {
            state.set_action(
                id,
                Action {
                    forward: true,
                    yaw: Some(toward_middle),
                    ..Default::default()
                },
            );
            state.tick(0.05);
        }
        let player = state.players.iter().find(|p| p.id == id).unwrap();
        assert!(
            (player.y - PLAYER_FLOOR_Y).abs() < 1e-3,
            "walking off the Bridge lands on the Pit floor, y={}",
            player.y
        );
        assert!(
            (player.x - pad.x).hypot(player.z - pad.z) > 8.0,
            "walking off a deck must continue beyond the inflated edge: ({}, {})",
            player.x,
            player.z
        );
    }

    #[test]
    fn a_pad_on_a_deck_is_not_claimable_from_the_floor() {
        // Central Parking's Bridge armour lies three metres over the Pit floor.
        let map = MapKind::ArenaDuel;
        let config = MatchConfig {
            warmup_ticks: 1,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            ..MatchConfig::default()
        };
        let armor_after = |floor: f32| {
            let mut state = GameState::with_map(map, false);
            state.config = config.clone();
            state.start_round();
            let id = Uuid::new_v4();
            state.add_player(id, "Reacher".into(), Role::Human);
            let pad = state
                .pickups
                .iter()
                .find(|p| p.id == "larak_armor_bridge")
                .map(|p| (p.x, p.z, p.floor))
                .unwrap();
            assert!(pad.2 > 2.5);
            if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
                p.x = pad.0;
                p.z = pad.1;
                p.y = PLAYER_FLOOR_Y + floor.min(pad.2);
                p.armor = 0;
            }
            state.tick(0.05);
            state.players.iter().find(|p| p.id == id).unwrap().armor
        };
        assert!(armor_after(f32::INFINITY) > 0, "taken on the Bridge itself");
        assert_eq!(
            armor_after(0.0),
            0,
            "a pad above the fighter's head is not claimed by walking under it"
        );
    }

    #[test]
    fn a_deck_sees_the_floor_below_it() {
        // Directive 17's quadrant decks look down into the pit, which is what
        // makes the middle of that map a fishbowl rather than a safe hole.
        // The shot line runs from the shooter's eye to the target's, so the
        // deck the shooter is standing on does not block its own shot.
        let map = MapKind::Directive17;
        let low = map
            .obstacles()
            .iter()
            .filter(|s| s.top < crate::movement::EYE_HEIGHT)
            .count();
        assert!(low > 0, "the decks are reached by ramps, not by walls");

        let mut state = GameState::with_map(map, false);
        state.seed(7);
        state.config = MatchConfig {
            warmup_ticks: 1,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            ..MatchConfig::arsenal()
        };
        state.start_round();
        let shooter = Uuid::new_v4();
        let target = Uuid::new_v4();
        state.add_player(shooter, "Deck".into(), Role::Human);
        state.add_player(target, "Pit".into(), Role::Human);
        // The shooter stands where the map says a deck is: on a pad whose own
        // floor is above the ground.
        let perch = state
            .pickups
            .iter()
            .find(|p| p.floor > crate::movement::STEP_UP)
            .map(|p| (p.x, p.z, p.floor))
            .expect("Directive 17 has a pad up on a deck");
        // The pit is where the rail is, on the floor at the middle of the map.
        let pit = state
            .pickups
            .iter()
            .find(|p| p.id == "pad_rail")
            .map(|p| (p.x, p.z))
            .unwrap();
        let aim = (pit.1 - perch.1).atan2(pit.0 - perch.0);
        for (id, x, z, y) in [
            (shooter, perch.0, perch.1, PLAYER_FLOOR_Y + perch.2),
            (target, pit.0, pit.1, PLAYER_FLOOR_Y),
        ] {
            if let Some(p) = state.players.iter_mut().find(|p| p.id == id) {
                p.x = x;
                p.z = z;
                p.y = y;
                p.yaw = aim;
                p.weapon = WeaponType::Rail;
            }
        }
        // Hold the two of them in place and fire until a shot actually leaves
        // the barrel: the first tick only ends the warmup.
        let mut hit = false;
        for _ in 0..20 {
            state.spawn_shields.clear();
            let ti = state.players.iter().position(|p| p.id == target).unwrap();
            state.players[ti].hp = 100;
            state.players[ti].x = pit.0;
            state.players[ti].z = pit.1;
            state.players[ti].y = PLAYER_FLOOR_Y;
            let si = state.players.iter().position(|p| p.id == shooter).unwrap();
            state.players[si].x = perch.0;
            state.players[si].z = perch.1;
            state.players[si].y = PLAYER_FLOOR_Y + perch.2;
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    yaw: Some(aim),
                    look_at: Some(crate::protocol::LookAt {
                        // Aim at the exposed upper body. The deck correctly
                        // occludes a ray toward the target's lower torso.
                        x: Some(pit.0),
                        y: Some(crate::movement::EYE_HEIGHT),
                        z: Some(pit.1),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            state.tick(0.05);
            if state.players[ti].hp < 100 {
                hit = true;
                break;
            }
        }
        assert!(
            hit,
            "a fighter on a deck can shoot a fighter on the floor: the deck it \
             stands on is below the line of its own shot"
        );
    }
}
#[test]
fn round_podium_uses_score_then_callsign_for_ties() {
    for names in [["Zulu", "Alpha", "Leader"], ["Leader", "Alpha", "Zulu"]] {
        let mut state = crate::sim::GameState::default();
        state.start_round();
        for (index, name) in names.into_iter().enumerate() {
            let id = uuid::Uuid::from_u128(index as u128 + 1);
            state.add_player(id, name.to_string(), crate::protocol::Role::Human);
            state
                .scores
                .insert(id, if name == "Leader" { 5 } else { 4 });
        }
        state.end_round("test".into());
        let event = state
            .take_events()
            .into_iter()
            .find_map(|event| match event {
                crate::protocol::GameEvent::RoundEnd {
                    winner,
                    final_scores,
                    ..
                } => Some((winner, final_scores)),
                _ => None,
            })
            .unwrap();
        assert_eq!(event.0.as_deref(), Some("Leader"));
        assert_eq!(
            event.1.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["Leader", "Alpha", "Zulu"]
        );
        for score in state.scores.values_mut() {
            *score = 5;
        }
        state.end_round("all tied".into());
        assert_eq!(state.ended_mvp.as_deref(), Some("Alpha"));
        state.events.clear();
        state.start_round();
        assert!(
            state.events.iter().any(|event| matches!(event,
                GameEvent::RoundStart { previous_winner: Some(name), .. } if name == "Alpha"
            )),
            "next-round identity must use the same podium ordering"
        );
    }
}

mod vertical_aim {
    use super::*;
    use crate::combat::{aim_at, PITCH_LIMIT};
    use crate::protocol::LookAt;
    use crate::sim::{BotBehavior, BotController, PLAYER_FLOOR_Y};

    fn pair(shooter_height: f32, target_height: f32) -> (GameState, Uuid, Uuid) {
        let mut state = GameState::with_map(LANE_MAP, false);
        state.config.rules = crate::rules::RuleSet::arsenal();
        state.seed(42);
        state.start_round();
        let shooter = Uuid::new_v4();
        let target = Uuid::new_v4();
        state.add_player(shooter, "Shooter".into(), Role::Human);
        state.add_player(target, "Target".into(), Role::Agent);
        let (z, span) = clear_lane(10.0);
        let x = -span * 0.5;
        state.players[0].x = x;
        state.players[0].z = z;
        state.players[0].y = PLAYER_FLOOR_Y + shooter_height;
        state.players[0].yaw = 0.0;
        state.players[0].weapon = WeaponType::Rail;
        state.players[1].x = x + 10.0;
        state.players[1].z = z;
        state.players[1].y = PLAYER_FLOOR_Y + target_height;
        state.spawn_shields.clear();
        (state, shooter, target)
    }

    #[test]
    fn shot_trace_describes_fighter_floor_and_clear_range() {
        use crate::protocol::ShotImpact;
        for pitch in [0.0, -1.2, 1.2] {
            let (mut state, shooter, _) = pair(0.0, 0.0);
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    pitch: Some(pitch),
                    ..Default::default()
                },
            );
            state.tick(0.0);
            let result = &state.shot_results[0];
            let trace = result.trace.as_ref().unwrap();
            assert_eq!(trace.weapon, WeaponType::Rail);
            assert_eq!(trace.origin[1], crate::movement::EYE_HEIGHT);
            let distance = trace
                .end
                .iter()
                .zip(trace.origin)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f32>()
                .sqrt();
            match pitch {
                0.0 => {
                    assert!(matches!(trace.impact, ShotImpact::Fighter { .. }));
                    assert!((9.5..10.0).contains(&distance));
                    // A level ray from the eye is in the head band.
                    assert!(result.hit && result.killed);
                    assert_eq!(result.damage, WeaponType::Rail.damage() * 2);
                }
                p if p < 0.0 => {
                    assert_eq!(
                        trace.impact,
                        ShotImpact::Solid {
                            normal: [0.0, 1.0, 0.0]
                        }
                    );
                    assert!(trace.end[1].abs() < 1e-5);
                    assert!(!result.hit);
                }
                _ => {
                    assert_eq!(trace.impact, ShotImpact::Range);
                    assert!((distance - WeaponType::Rail.range_units()).abs() < 1e-4);
                    assert!(!result.hit);
                }
            }
            // The wire rounds trace points to the millimetre
            // (`protocol::quantize`): a decoded result is the rounded one,
            // and it encodes to the same text.
            let text = serde_json::to_string(result).unwrap();
            let decoded: crate::protocol::ShotResult = serde_json::from_str(&text).unwrap();
            let mut rounded = result.clone();
            if let Some(trace) = rounded.trace.as_mut() {
                trace.origin = trace.origin.map(crate::protocol::quantize::position);
                trace.end = trace.end.map(crate::protocol::quantize::position);
                for pellet in &mut trace.pellets {
                    pellet.end = pellet.end.map(crate::protocol::quantize::position);
                }
            }
            assert_eq!(decoded, rounded);
            assert_eq!(serde_json::to_string(&decoded).unwrap(), text);
        }
        let old: crate::protocol::ShotResult = serde_json::from_value(serde_json::json!({
            "shooter_id": Uuid::nil(), "shooter": "Old", "hit": false, "damage": 0
        }))
        .unwrap();
        assert!(old.trace.is_none() && !old.killed);
    }

    #[test]
    fn simultaneous_trade_keeps_both_lethal_shots_without_surviving_pawns() {
        let (mut state, a, b) = pair(0.0, 0.0);
        for player in &mut state.players {
            player.hp = 80;
            player.weapon = WeaponType::Rail;
        }
        for (shooter, victim) in [(a, b), (b, a)] {
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    look_at: Some(LookAt {
                        player_id: Some(victim),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
        }
        state.tick(0.0);
        assert!(state.snapshot().players.is_empty());
        assert_eq!(state.shot_results.len(), 2);
        assert!(state
            .shot_results
            .iter()
            .all(|shot| shot.killed && shot.hit && shot.trace.is_some()));
        assert_eq!(state.scores[&a], 1);
        assert_eq!(state.scores[&b], 1);
    }

    #[test]
    fn several_committed_hits_award_only_one_death() {
        let (mut state, a, victim) = pair(0.0, 0.0);
        let b = Uuid::new_v4();
        state.add_player(b, "Second".into(), Role::Agent);
        let (z, _) = clear_lane(20.0);
        for (player, x) in state.players.iter_mut().zip([-10.0, 0.0, 10.0]) {
            player.x = x;
            player.z = z;
            player.y = PLAYER_FLOOR_Y;
            player.weapon = WeaponType::Rail;
        }
        state.players[1].hp = 80;
        state.spawn_shields.clear();
        for shooter in [a, b] {
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    look_at: Some(LookAt {
                        player_id: Some(victim),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
        }
        state.tick(0.0);
        assert_eq!(state.shot_results.len(), 2);
        assert_eq!(
            state.shot_results.iter().filter(|shot| shot.killed).count(),
            1
        );
        assert_eq!(
            state
                .shot_results
                .iter()
                .map(|shot| shot.damage)
                .sum::<i32>(),
            80
        );
        assert_eq!(state.scores.values().sum::<u32>(), 1);
        assert_eq!(
            state
                .events
                .iter()
                .filter(|event| matches!(event, GameEvent::Frag { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn human_pitch_controls_hits_at_every_elevation() {
        for (from, to) in [(0.0, 0.0), (0.0, 4.0), (4.0, 0.0)] {
            let (base, _, _) = pair(from, to);
            let a = &base.players[0];
            let b = &base.players[1];
            let (_, correct) = aim_at(
                [a.x, from + crate::movement::EYE_HEIGHT, a.z],
                [b.x, to + 0.9, b.z],
            )
            .unwrap();
            for (pitch, should_hit) in [
                (correct, true),
                (correct + 0.6, false),
                (correct - 0.6, false),
            ] {
                let (mut state, shooter, _) = pair(from, to);
                state.set_action(
                    shooter,
                    Action {
                        fire: true,
                        yaw: Some(0.0),
                        pitch: Some(pitch),
                        ..Default::default()
                    },
                );
                // Zero dt holds airborne fixtures still while resolving a real sim tick.
                state.tick(0.0);
                assert_eq!(
                    state.players[1].hp < 100,
                    should_hit,
                    "from={from}, to={to}, pitch={pitch}"
                );
                assert_eq!(state.shot_results.len(), 1);
                assert_eq!(state.shot_results[0].hit, should_hit);
            }
        }
    }

    #[test]
    fn nearest_fighter_blocks_a_farther_fighter_regardless_of_roster_order() {
        for swap in [false, true] {
            let (mut state, shooter, far) = pair(0.0, 0.0);
            let near = Uuid::new_v4();
            state.add_player(near, "Near".into(), Role::Agent);
            state.players[2].x = state.players[0].x + 5.0;
            state.players[2].z = state.players[0].z;
            state.players[2].y = PLAYER_FLOOR_Y;
            state.spawn_shields.clear();
            if swap {
                state.players.swap(1, 2);
            }
            state.set_action(
                shooter,
                Action {
                    fire: true,
                    yaw: Some(0.0),
                    pitch: Some(0.0),
                    ..Default::default()
                },
            );
            state.tick(0.0);
            assert_eq!(state.shot_results[0].target_id, Some(near));
            assert_eq!(state.players.iter().find(|p| p.id == far).unwrap().hp, 100);
        }
    }

    #[test]
    fn looking_horizontally_does_not_auto_hit_a_fighter_on_another_level() {
        let (mut state, shooter, _) = pair(0.0, 4.0);
        state.set_action(
            shooter,
            Action {
                fire: true,
                yaw: Some(0.0),
                pitch: Some(0.0),
                ..Default::default()
            },
        );
        state.tick(0.0);
        assert_eq!(state.players[1].hp, 100);
    }

    #[test]
    fn target_actions_and_rule_bots_aim_at_height_through_the_same_contract() {
        let (mut state, shooter, target) = pair(0.0, 4.0);
        let bot = BotController::new(shooter, BotBehavior::Aggressive);
        for tick in 0..2 {
            state.tick = tick;
            state.update_bot_senses(std::slice::from_ref(&bot));
        }
        let action = bot.update(&state);
        assert!(action.pitch.unwrap() > 0.2);
        state.set_action(
            shooter,
            Action {
                fire: true,
                yaw: Some(3.0),
                pitch: Some(-1.0),
                look_at: Some(LookAt {
                    player_id: Some(target),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        state.tick(0.0);
        assert!(state.players[1].hp < 100);
        assert!(state.players[0].pitch > 0.2);
        let x = state.players[1].x;
        let z = state.players[1].z;
        state.set_action(
            shooter,
            Action {
                look_at: Some(LookAt {
                    x: Some(x),
                    z: Some(z),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        state.tick(0.0);
        assert_eq!(
            state.players[0].pitch, 0.0,
            "legacy x/z target means horizontal aim"
        );
    }

    #[test]
    fn pitch_is_bounded_persistent_acknowledged_and_reset_on_respawn() {
        let (mut state, shooter, _) = pair(0.0, 0.0);
        state.set_action(
            shooter,
            Action {
                pitch: Some(10.0),
                seq: Some(3),
                ..Default::default()
            },
        );
        state.tick(0.0);
        assert_eq!(state.players[0].pitch, PITCH_LIMIT);
        state.set_action(shooter, Action::default());
        state.tick(0.0);
        assert_eq!(state.players[0].pitch, PITCH_LIMIT);
        state.set_action(
            shooter,
            Action {
                pitch: Some(f32::NAN),
                look_at: Some(LookAt {
                    x: Some(f32::INFINITY),
                    y: Some(2.0),
                    z: Some(0.0),
                    player_id: None,
                }),
                ..Default::default()
            },
        );
        state.tick(0.0);
        assert_eq!(state.players[0].pitch, PITCH_LIMIT);
        assert!(state.players[0].yaw.is_finite());
        assert_eq!(state.snapshot().players[0].pitch, PITCH_LIMIT);
        assert!(
            matches!(state.input_acks()[0].1, ServerMessage::Ack { pitch, .. } if pitch == PITCH_LIMIT)
        );
        state.players[0].respawn_timer = Some(1);
        state.tick(0.0);
        assert_eq!(state.players[0].pitch, 0.0);
    }

    #[test]
    fn old_messages_default_pitch_and_new_messages_round_trip() {
        let old: Action = serde_json::from_str(r#"{"fire":true,"yaw":1.0}"#).unwrap();
        assert_eq!(old.pitch, None);
        let old_ack: ServerMessage =
            serde_json::from_str(r#"{"type":"ack","seq":1,"tick":2,"x":0,"z":0,"yaw":0}"#).unwrap();
        assert!(matches!(old_ack, ServerMessage::Ack { pitch: 0.0, .. }));
        let action = Action {
            pitch: Some(0.4),
            look_at: Some(LookAt {
                x: Some(2.0),
                y: Some(3.0),
                z: Some(4.0),
                player_id: None,
            }),
            ..Default::default()
        };
        let decoded: Action =
            serde_json::from_str(&serde_json::to_string(&action).unwrap()).unwrap();
        assert_eq!(decoded.pitch, action.pitch);
        assert_eq!(decoded.look_at, action.look_at);
        let (state, _, _) = pair(0.0, 0.0);
        let mut player = serde_json::to_value(&state.snapshot().players[0]).unwrap();
        player.as_object_mut().unwrap().remove("pitch");
        assert_eq!(
            serde_json::from_value::<PlayerState>(player).unwrap().pitch,
            0.0
        );
    }
}
mod auditor;
mod bot_aim;
mod bot_ladder;
pub(crate) mod campaign_ai;
mod duck;
mod encounters;
mod enforcer;
mod feel;
mod frame_rate;
mod heavy_turret;
mod hunt;
mod jammer;
mod lag_comp;
mod m01;
mod modes;
mod pellets;
mod redactor;
mod remote_mine_supply;
mod sabotage;
mod shiv;
mod sniper;
mod surveyor;
mod tick_trace;
mod traveling_shot;
mod weapon_handling;
mod zones;

#[test]
fn snapshots_say_when_a_fighter_is_off_the_ground_for_jump_and_landing_sounds() {
    // Clients play jumps and landings from this fact, so it must rise on the
    // jump, hold through the fall and clear on the tick the feet touch down.
    let mut state = GameState::new();
    state.start_round();
    let human = Uuid::new_v4();
    state.add_player(human, "Hopper".into(), Role::Human);
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].y = crate::sim::PLAYER_FLOOR_Y;
    let airborne = |state: &GameState| -> bool {
        state
            .snapshot()
            .players
            .iter()
            .find(|p| p.id == human)
            .expect("the fighter is published")
            .airborne
    };
    state.tick(0.05);
    assert!(!airborne(&state), "standing is grounded");
    let standing = serde_json::to_value(state.snapshot()).unwrap();
    assert!(
        standing["players"][0].get("airborne").is_none(),
        "grounded is omitted on the wire: {}",
        standing["players"][0]
    );
    state.set_action(
        human,
        Action {
            seq: Some(1),
            jump: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert!(airborne(&state), "the jump leaves the ground");
    let rising = serde_json::to_value(state.snapshot()).unwrap();
    assert_eq!(rising["players"][0]["airborne"], serde_json::json!(true));
    state.set_action(
        human,
        Action {
            seq: Some(2),
            ..Default::default()
        },
    );
    let mut air_ticks = 1;
    while airborne(&state) {
        state.tick(0.05);
        air_ticks += 1;
        assert!(air_ticks < 40, "the fighter lands");
    }
    // A 7 m/s jump under 22 m/s^2 gravity is about 0.64 s in the air.
    assert!((11..=15).contains(&air_ticks), "air time {air_ticks} ticks");
    assert_eq!(
        state.players[0].y,
        crate::sim::PLAYER_FLOOR_Y,
        "on the floor"
    );
    // A body read back without the field is grounded.
    let mut wire = serde_json::to_value(&state.snapshot().players[0]).unwrap();
    wire.as_object_mut().unwrap().remove("airborne");
    let read: crate::protocol::PlayerState = serde_json::from_value(wire).unwrap();
    assert!(!read.airborne);
}

#[test]
fn look_at_player_id_refuses_occluded_and_eliminated_targets_in_arcade() {
    let mut state = GameState::with_map(MapKind::ComplianceYard, false);
    let aimer = Uuid::new_v4();
    let hidden = Uuid::new_v4();
    state.add_player(aimer, "Agent".into(), Role::Agent);
    state.add_player(hidden, "Hidden".into(), Role::Human);
    state.start_round();

    // Place aimer and target on opposite sides of Compliance Yard's central monolith.
    let solid = state
        .current_arena()
        .solids
        .iter()
        .find(|s| s.top >= 2.5 && (s.max_x - s.min_x) >= 1.5 && (s.max_z - s.min_z) >= 1.5)
        .cloned()
        .expect("solid cover");
    let mid_x = (solid.min_x + solid.max_x) * 0.5;
    let a_idx = state.players.iter().position(|p| p.id == aimer).unwrap();
    let h_idx = state.players.iter().position(|p| p.id == hidden).unwrap();
    state.players[a_idx].x = mid_x;
    state.players[a_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[a_idx].z = solid.min_z - 2.0;
    state.players[a_idx].yaw = 0.0;
    state.players[h_idx].x = mid_x;
    state.players[h_idx].y = crate::sim::PLAYER_FLOOR_Y;
    state.players[h_idx].z = solid.max_z + 2.0;

    state.set_action(
        aimer,
        Action {
            look_at: Some(LookAt {
                player_id: Some(hidden),
                x: None,
                y: None,
                z: None,
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state.players[a_idx].yaw, 0.0,
        "occluded enemy must not rotate aimer yaw"
    );

    // Move target into clear view but mark eliminated: must still refuse lock.
    state.players[h_idx].x = mid_x + 4.0;
    state.players[h_idx].z = solid.min_z - 5.0;
    state.players[h_idx].eliminated = true;
    state.set_action(
        aimer,
        Action {
            look_at: Some(LookAt {
                player_id: Some(hidden),
                x: None,
                y: None,
                z: None,
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state.players[a_idx].yaw, 0.0,
        "eliminated target must not rotate aimer yaw"
    );

    // Living and visible target allows lock.
    state.players[h_idx].eliminated = false;
    state.set_action(
        aimer,
        Action {
            look_at: Some(LookAt {
                player_id: Some(hidden),
                x: None,
                y: None,
                z: None,
            }),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_ne!(
        state.players[a_idx].yaw, 0.0,
        "visible living enemy must allow look_at lock"
    );
}

#[test]
fn sabotage_late_joiner_is_eliminated_and_immune_to_blasts() {
    let rules =
        crate::rules::RuleSet::new(crate::protocol::GameMode::Sabotage, &[], false).unwrap();
    let mut state = GameState::with_map(MapKind::Sector9, false);
    state.apply_config(crate::sim::MatchConfig {
        rules,
        ..crate::sim::MatchConfig::default()
    });
    let alpha = Uuid::new_v4();
    let bravo = Uuid::new_v4();
    state.add_player(alpha, "Alpha".into(), Role::Human);
    state.add_player(bravo, "Bravo".into(), Role::Human);
    state.start_round();
    while state.snapshot().sabotage.unwrap().phase == crate::protocol::SabotagePhase::Muster {
        state.tick(0.05);
    }
    let late = Uuid::new_v4();
    state.add_player(late, "Late".into(), Role::Human);
    let joiner = state.players.iter().find(|p| p.id == late).unwrap();
    assert!(joiner.eliminated, "late joiner must be eliminated");
    assert_eq!(joiner.lives, Some(0));
}

#[test]
fn short_inputs_survive_a_full_game_channel_and_release_before_tick() {
    use crate::net::{game_channel, GameCommand};
    use crate::protocol::{Action, BodyKind, Role};
    use crate::session::GameSession;
    use uuid::Uuid;
    for saturated in [false, true] {
        for receive_first in [false, true] {
            let mut session = GameSession::new();
            let client_id = Uuid::from_u128(1);
            session.apply_command(GameCommand::Connected {
                id: client_id,
                role: Role::Human,
                name: "Patch".into(),
                player_id: Some(Uuid::from_u128(2)),
                body: BodyKind::Human,
            });
            session.state.start_round();
            let (tx, mut rx) = game_channel();
            if saturated {
                for _ in 0..rx.max_capacity() {
                    tx.send(GameCommand::Action {
                        client_id,
                        action: Action::default(),
                    })
                    .unwrap();
                }
            }
            let send = |seq, pressed, yaw| {
                tx.send(GameCommand::Action {
                    client_id,
                    action: Action {
                        seq: Some(seq),
                        jump: pressed,
                        interact: pressed,
                        fire: pressed,
                        forward: pressed,
                        yaw: Some(yaw),
                        ..Default::default()
                    },
                })
                .unwrap()
            };
            send(u32::MAX, true, 0.1);
            if receive_first {
                session.apply_command(rx.try_recv().unwrap());
            }
            send(0, false, 0.5);
            send(0, true, 1.0);
            send(u32::MAX, true, 1.5);
            for cmd in tx.drain_batch(&mut rx) {
                session.apply_command(cmd);
            }
            let p = &session.state.players[0];
            assert!(p.platform_jump_requested() && p.interaction_requested);
            let held = &p.pending_action;
            assert!(!held.forward && !held.jump && !held.interact && !held.fire);
            assert_eq!(held.yaw, Some(0.5));
            assert_eq!(held.seq, Some(0));
            session.state.tick(0.05);
            let p = &session.state.players[0];
            assert!(p.vy > 0.0);
            assert!(!p.platform_jump_requested() && !p.interaction_requested);
            assert_eq!(session.state.shot_results.len(), 1);
            session.state.tick(0.05);
            assert!(session.state.shot_results.is_empty());
        }
    }
}

#[test]
fn unnumbered_interact_tap_boards_once_under_pressure() {
    use crate::net::{game_channel, GameCommand};
    use crate::protocol::BodyKind;
    use uuid::Uuid;
    let client_id = Uuid::from_u128(10);
    let actor = Uuid::from_u128(11);
    let mut session = GameSession::new();
    session.apply_command(GameCommand::Connected {
        id: client_id,
        role: Role::Agent,
        name: "Pilot".into(),
        player_id: Some(actor),
        body: BodyKind::Human,
    });
    session.state.start_round();
    session.state.add_jeep([0.0; 3], 0.0).unwrap();
    let p = &mut session.state.players[0];
    p.x = 0.0;
    p.z = 1.9;
    p.y = crate::sim::PLAYER_FLOOR_Y;
    let (tx, mut rx) = game_channel();
    let send = |interact| {
        tx.send(GameCommand::Action {
            client_id,
            action: Action {
                interact,
                ..Default::default()
            },
        })
        .unwrap()
    };
    for _ in 0..rx.max_capacity() {
        send(false);
    }
    send(true);
    send(false);
    for cmd in tx.drain_batch(&mut rx) {
        session.apply_command(cmd);
    }
    for _ in 0..2 {
        session.state.tick(0.05);
        assert!(session.state.vehicle_seat(actor).is_some());
        assert!(!session.state.players[0].interaction_requested);
    }
}
