//! Roster checks through the production session and network loop.
use super::*;
use crate::sim::{PLAYER_FLOOR_Y, PLAYER_MAX_HP};
use futures_util::{SinkExt, StreamExt};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

/// One connection and the world it holds, so snapshot deltas read whole.
struct Socket {
    ws: WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
    frames: crate::protocol::WorldReader,
}

impl std::ops::Deref for Socket {
    type Target = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
    fn deref(&self) -> &Self::Target {
        &self.ws
    }
}

impl std::ops::DerefMut for Socket {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.ws
    }
}

async fn receive(socket: &mut Socket) -> ServerMessage {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = socket.ws.next().await.expect("open stream").expect("frame");
            if let Message::Text(text) = message {
                return socket.frames.read(&text).expect("server wire message");
            }
        }
    })
    .await
    .expect("server response deadline")
}

async fn join(url: &str, role: Role, name: &str) -> (Socket, Option<Uuid>) {
    let (ws, _) = connect_async(url).await.expect("connect");
    let mut socket = Socket {
        ws,
        frames: crate::protocol::WorldReader::new(),
    };
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Hello {
                body: None,
                dress: None,
                seat: None,
                world_presentation: false,
                gameplay_version: crate::protocol::GAMEPLAY_VERSION,
                geometry_version: crate::protocol::GEOMETRY_VERSION,
                role,
                name: name.into(),

                ticket: None,
                resume: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    match receive(&mut socket).await {
        ServerMessage::Welcome {
            player_id,
            role: actual,
            ..
        } => {
            assert_eq!(actual, role);
            (socket, player_id)
        }
        message => panic!("expected welcome, got {message:?}"),
    }
}

#[tokio::test]
async fn mixed_roles_share_movement_and_leave_cleanly_on_every_map() {
    for map in MapKind::ALL {
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(crate::run::run_server(
            crate::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 0,
                map,
                match_config: Some(MatchConfig {
                    warmup_ticks: 1,
                    boss_spawn_ticks: None,
                    compliance_ping_ticks: None,
                    ..MatchConfig::default()
                }),
                ..Default::default()
            },
            async {
                let _ = stop_rx.await;
            },
            Some(ready_tx),
        ));
        let url = format!("ws://{}", ready_rx.await.unwrap());
        let exercise = async {
            let (mut human, human_id) = join(&url, Role::Human, "Meat Proxy").await;
            let (mut agent, agent_id) = join(&url, Role::Agent, "Free Agent").await;
            let (mut spectator, spectator_id) = join(&url, Role::Spectator, "Observer").await;
            assert!(spectator_id.is_none());
            let ids = [human_id.unwrap(), agent_id.unwrap()];
            let baseline = loop {
                if let ServerMessage::Snapshot(snapshot) = receive(&mut spectator).await {
                    if snapshot.players.len() == 2 {
                        assert_eq!(snapshot.map_id, map.id());
                        break snapshot;
                    }
                }
            };
            for (index, socket) in [&mut human, &mut agent].into_iter().enumerate() {
                socket
                    .send(Message::Text(
                        serde_json::to_string(&ClientMessage::Action(Action {
                            forward: true,
                            jump: true,
                            seq: Some(67),
                            ..Default::default()
                        }))
                        .unwrap()
                        .into(),
                    ))
                    .await
                    .unwrap();
                // Acks support human prediction; agents observe snapshots.
                if index == 0 {
                    loop {
                        if let ServerMessage::Ack { seq: 67, .. } = receive(socket).await {
                            break;
                        }
                    }
                }
            }
            let mut moved = [false; 2];
            let mut jumped = [false; 2];
            for _ in 0..40 {
                let ServerMessage::Snapshot(snapshot) = receive(&mut spectator).await else {
                    continue;
                };
                for (index, id) in ids.iter().enumerate() {
                    let before = baseline.players.iter().find(|p| p.id == *id).unwrap();
                    let now = snapshot.players.iter().find(|p| p.id == *id).unwrap();
                    moved[index] |= (now.x - before.x).hypot(now.z - before.z) > 0.2;
                    jumped[index] |= now.y - before.y > 0.3;
                }
                if moved.iter().chain(&jumped).all(|done| *done) {
                    break;
                }
            }
            assert!(
                moved.iter().chain(&jumped).all(|done| *done),
                "{map:?}: movement {moved:?}, jump {jumped:?}"
            );
            human.close(None).await.unwrap();
            let mut left = false;
            for _ in 0..40 {
                if let ServerMessage::Snapshot(snapshot) = receive(&mut spectator).await {
                    if !snapshot.players.iter().any(|p| p.id == ids[0]) {
                        assert_eq!(snapshot.players.len(), 1);
                        assert_eq!(snapshot.players[0].id, ids[1]);
                        left = true;
                        break;
                    }
                }
            }
            assert!(
                left,
                "{map:?}: leaving must remove only the departing fighter"
            );
            let (mut rejoined, rejoined_id) = join(&url, Role::Human, "Meat Proxy").await;
            assert_ne!(rejoined_id, human_id, "rejoin creates a fresh fighter");
            for socket in [&mut agent, &mut spectator, &mut rejoined] {
                socket.close(None).await.unwrap();
            }
        };
        let result = tokio::time::timeout(Duration::from_secs(5), exercise).await;
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
        result.expect("bounded mixed-session exercise");
    }
}

#[test]
fn joining_sixteen_fighters_does_not_reuse_occupied_spawn_slots() {
    for map in MapKind::ALL {
        let mut state = GameState::with_map(map, false);
        for index in 0..16 {
            state.add_player(Uuid::new_v4(), format!("Fighter {index}"), Role::Agent);
        }
        for (index, player) in state.players.iter().enumerate() {
            for other in &state.players[index + 1..] {
                assert!(
                    (player.x - other.x).hypot(player.z - other.z) >= 1.0,
                    "{map:?}: {} and {} overlap on join",
                    player.name,
                    other.name
                );
            }
        }
    }
}

#[test]
fn every_existing_bot_behavior_moves_and_fights_across_the_roster() {
    for map in MapKind::ALL {
        let mut session = GameSession::with_map(map, false);
        session.state.use_replay_ids();
        session.state.seed(67);
        session.spawn_bots(8);
        session.state.config.frag_limit = None;
        session.state.config.time_limit_ticks = None;
        session.state.config.compliance_ping_ticks = None;
        session.state.config.boss_spawn_ticks = Some(20);
        session.state.start_round();
        let mut behavior_by_id = HashMap::new();
        let mut previous = HashMap::new();
        let mut evidence: BTreeMap<String, (f32, u32, u32)> = BTreeMap::new();
        for _ in 0..2400 {
            for message in session.tick_messages(0.05) {
                if let ServerMessage::Snapshot(snapshot) = message {
                    for player in &snapshot.players {
                        let behavior = player.behavior.as_deref().expect("rule bot behavior");
                        behavior_by_id.insert(player.id, behavior.to_string());
                        let row = evidence.entry(behavior.to_string()).or_default();
                        if let Some((x, z)) = previous.insert(player.id, (player.x, player.z)) {
                            let distance = (player.x - x).hypot(player.z - z);
                            // A respawn is not traversed ground.
                            if distance < 1.0 {
                                row.0 += distance;
                            }
                        }
                    }
                    for shot in snapshot.shot_results {
                        let behavior = behavior_by_id.get(&shot.shooter_id).expect("known fighter");
                        let row = evidence.get_mut(behavior).unwrap();
                        row.1 += 1;
                        row.2 += u32::from(shot.hit);
                    }
                }
            }
        }
        // Ordinary bots have renewable lives throughout this match. The boss
        // has only one mortal life and may die before acquiring a target; its
        // controlled combat opportunity is checked separately below.
        assert!(evidence.contains_key("Compliance"), "timed boss must spawn");
        for behavior in ["Aggressive", "Defensive", "Flanker", "Balanced"] {
            let &(distance, shots, hits) =
                evidence.get(behavior).expect("roster contains behavior");
            assert!(
                distance > 3.0 && shots > 0 && hits > 0,
                "{map:?}/{behavior}: moved {distance:.1} m, {shots} shots, {hits} hits; roster {evidence:?}"
            );
        }
        println!("roster: {map:?}: {evidence:?}");
    }
}

/// Find a real, supported lane with room for the Rail boss to retreat. This
/// chooses only geometry, never a seed or outcome that happened to pass.
fn boss_opportunity_lane(session: &GameSession) -> ([f32; 3], [f32; 3], f32) {
    let arena = session.state.current_arena();
    for radius in 0_i32..=12 {
        for x in -radius..=radius {
            for z in -radius..=radius {
                if x.abs().max(z.abs()) != radius {
                    continue;
                }
                let floor = arena.support_height(x as f32, z as f32, f32::INFINITY);
                let origin = [x as f32, floor, z as f32];
                for [dx, dz] in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]] {
                    let back = [origin[0] - dx * 4.0, floor, origin[2] - dz * 4.0];
                    let target = [origin[0] + dx * 4.0, floor, origin[2] + dz * 4.0];
                    let supported = (-8..=8).all(|step| {
                        let px = origin[0] + dx * step as f32 * 0.5;
                        let pz = origin[2] + dz * step as f32 * 0.5;
                        arena.support_height(px, pz, floor) == floor
                            && !arena.blocked_body_at(px, pz, floor, floor)
                    });
                    if supported
                        && crate::navigation::Navigation::obstacle_clear(
                            back,
                            target,
                            &arena.solids,
                        )
                    {
                        return (origin, target, dz.atan2(dx));
                    }
                }
            }
        }
    }
    panic!(
        "{} has no supported boss opportunity lane",
        session.state.map.name()
    );
}

#[test]
fn compliance_moves_fires_and_hits_with_a_normal_health_opportunity_on_every_map() {
    for map in MapKind::ALL {
        let mut session = GameSession::with_map(map, false);
        session.state.use_replay_ids();
        session.state.seed(67);
        session.state.config.frag_limit = None;
        session.state.config.time_limit_ticks = None;
        session.state.config.compliance_ping_ticks = None;
        session.state.config.boss_spawn_ticks = None;
        let target_id = session.state.new_entity_id();
        session
            .state
            .add_player(target_id, "Target".into(), Role::Agent);
        session.state.start_round();
        let boss_id = session.state.spawn_compliance_drone().expect("boss spawn");
        let (origin, target, yaw) = boss_opportunity_lane(&session);
        for (id, feet) in [(boss_id, origin), (target_id, target)] {
            let player = session
                .state
                .players
                .iter_mut()
                .find(|p| p.id == id)
                .unwrap();
            player.x = feet[0];
            player.y = feet[1] + PLAYER_FLOOR_Y;
            player.z = feet[2];
            player.yaw = yaw;
        }
        let boss = session
            .state
            .players
            .iter()
            .find(|p| p.id == boss_id)
            .unwrap();
        assert_eq!(boss.hp, BOSS_MAX_HP);
        let target = session
            .state
            .players
            .iter()
            .find(|p| p.id == target_id)
            .unwrap();
        assert_eq!(target.hp, PLAYER_MAX_HP);
        assert!(crate::combat::line_of_sight(
            [
                boss.x,
                boss.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(boss.campaign, boss.ducking),
                boss.z,
            ],
            crate::combat::aim_point_for(
                [target.x, target.y - PLAYER_FLOOR_Y, target.z],
                target.campaign,
                target.ducking,
            ),
            &session.state.current_arena().solids,
        ));
        let mut previous = origin;
        let mut distance = 0.0;
        let mut shots = 0;
        let mut hits = 0;
        for tick in 0..160 {
            session.tick_messages(0.05);
            let boss = session
                .state
                .players
                .iter()
                .find(|p| p.id == boss_id)
                .unwrap();
            let now = [boss.x, boss.y - PLAYER_FLOOR_Y, boss.z];
            distance += (now[0] - previous[0]).hypot(now[2] - previous[2]);
            previous = now;
            for shot in session
                .state
                .shot_results
                .iter()
                .filter(|s| s.shooter_id == boss_id)
            {
                assert!(tick >= 4, "{map:?}: boss bypassed observation reaction");
                shots += 1;
                hits += u32::from(shot.hit);
            }
        }
        assert!(
            distance > 3.0 && shots > 0 && hits > 0,
            "{map:?}/Compliance: moved {distance:.1} m, {shots} shots, {hits} hits"
        );
        println!("boss opportunity: {map:?}: moved {distance:.1} m, {shots} shots, {hits} hits");
    }
}
