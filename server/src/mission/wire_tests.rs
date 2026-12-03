use super::MissionClient;
use crate::protocol::{Action, ClientMessage, MissionPhase, Role, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};

/// Verify world revisions, including repeated delivery at the first tick.
struct MissionProbe {
    observer: MissionClient,
    maps: [serde_json::Value; 2],
    revisions: Vec<usize>,
}

impl MissionProbe {
    fn new() -> Self {
        let map = crate::maps::AuthoredMap::read(
            serde_json::to_vec(&super::tests::definition())
                .unwrap()
                .as_slice(),
        )
        .unwrap();
        let state = crate::sim::GameState::with_authored_map(map);
        let closed = serde_json::to_value(state.map_info()).unwrap();
        let mut opened = state;
        opened.map = opened.map.opened_route().unwrap();
        Self {
            observer: MissionClient::default(),
            maps: [closed, serde_json::to_value(opened.map_info()).unwrap()],
            revisions: Vec::new(),
        }
    }

    fn prepared_worlds(&self) -> [std::sync::Arc<crate::navigation::Navigation>; 2] {
        self.maps.each_ref().map(|expected| {
            let ServerMessage::MapInfo {
                half_extent,
                solids,
                ..
            } = serde_json::from_value(expected.clone()).unwrap()
            else {
                panic!("fixture stores MapInfo");
            };
            crate::navigation::Navigation::shared(crate::movement::Arena {
                half: half_extent,
                solids,
            })
            .unwrap()
        })
    }

    fn ingest(&mut self, message: &ServerMessage) {
        match message {
            ServerMessage::MapInfo {
                mission,
                half_extent,
                solids,
                presentation,
                ..
            } => {
                let map = serde_json::to_value(message).unwrap();
                let revision = self
                    .maps
                    .iter()
                    .position(|expected| expected == &map)
                    .expect("unexpected geometry, presentation or mission contract");
                assert!(
                    self.revisions.last().is_none_or(|last| *last <= revision),
                    "geometry reverted after opening"
                );
                if self.revisions.last() != Some(&revision) {
                    self.revisions.push(revision);
                }
                self.observer
                    .replace_map(
                        mission.as_ref(),
                        *half_extent,
                        solids,
                        presentation.as_ref(),
                    )
                    .unwrap();
            }
            ServerMessage::Mission { tick, state } => {
                assert_eq!(state.attempt, 1, "unexpected party reset");
                let expected = usize::from(!matches!(
                    state.phase,
                    MissionPhase::Briefing | MissionPhase::FindTransfer
                ));
                assert_eq!(
                    self.revisions.last(),
                    Some(&expected),
                    "mission progress arrived before matching geometry"
                );
                self.observer.observe(*tick, state.clone()).unwrap();
            }
            ServerMessage::Error { code, message } => panic!("{code}: {message}"),
            _ => {}
        }
    }
}

#[test]
fn joining_on_either_side_of_first_tick_preserves_mission_geometry_order() {
    for join_before_tick in [false, true] {
        let mut session = crate::session::GameSession::with_authored_map(
            crate::maps::AuthoredMap::read(
                serde_json::to_vec(&super::tests::definition())
                    .unwrap()
                    .as_slice(),
            )
            .unwrap(),
        );
        if !join_before_tick {
            session.tick_messages(0.05);
        }
        let mut probe = MissionProbe::new();
        let connection = uuid::Uuid::new_v4();
        session.apply_command(crate::net::GameCommand::Connected {
            body: crate::protocol::BodyKind::Human,
            id: connection,
            role: Role::Human,
            name: "First arrival".into(),
            player_id: Some(uuid::Uuid::new_v4()),
        });
        let mut messages: Vec<_> = session
            .take_unicasts()
            .into_iter()
            .map(|(recipient, message)| {
                assert_eq!(recipient, crate::session::Recipient::Client(connection));
                message
            })
            .collect();
        messages.extend(session.tick_messages(0.05));
        let maps = messages
            .iter()
            .filter(|message| matches!(message, ServerMessage::MapInfo { .. }))
            .count();
        assert_eq!(maps, if join_before_tick { 2 } else { 1 });
        for message in &messages {
            probe.ingest(message);
        }
        assert_eq!(probe.revisions, [0]);
        assert_eq!(probe.observer.state.unwrap().phase, MissionPhase::Briefing);
    }
}

struct Fixture(std::path::PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).expect("remove mission fixture");
    }
}

async fn connect(
    url: &str,
    role: Role,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let (mut socket, _) = connect_async(url).await.unwrap();
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Hello {
                body: None,
                dress: None,
                seat: None,
                world_presentation: false,
                role,
                name: format!("{role:?}"),
                geometry_version: 2,
                gameplay_version: crate::protocol::GAMEPLAY_VERSION,

                ticket: None,
                resume: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    socket
}

#[tokio::test]
async fn broadcast_cannot_overtake_join_geometry_for_any_role() {
    let (commands_tx, mut commands_rx) = crate::net::game_channel();
    let net = crate::net::NetServer::bind_with_requirements(
        "127.0.0.1:0",
        commands_tx,
        2,
        crate::protocol::DIFFICULTY_GAMEPLAY_VERSION,
    )
    .await
    .unwrap();
    let url = format!("ws://{}", net.local_addr().unwrap());
    let clients = net.clients.clone();
    let accept = tokio::spawn(net.accept_loop());
    let map = crate::maps::AuthoredMap::read(
        serde_json::to_vec(&super::tests::definition())
            .unwrap()
            .as_slice(),
    )
    .unwrap();
    let mut session = crate::session::GameSession::with_authored_map(map);
    let mut sockets = Vec::new();
    for role in [Role::Human, Role::Agent, Role::Spectator] {
        let mut socket = connect(&url, role).await;
        let welcome = tokio::time::timeout(Duration::from_secs(2), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(matches!(
            serde_json::from_str::<ServerMessage>(welcome.to_text().unwrap()).unwrap(),
            ServerMessage::Welcome { .. }
        ));
        let connected = tokio::time::timeout(
            Duration::from_secs(2),
            crate::net::skip_seat_notes(&mut commands_rx),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(
            connected,
            crate::net::GameCommand::Connected { .. }
        ));
        // Reproduce a tick winning the select before the new connection's command.
        // Initial broadcasts need not contain a map, especially for late joins.
        let messages = [
            session.state.mission_message().unwrap(),
            ServerMessage::Snapshot(session.state.snapshot()),
        ];
        crate::session::broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&messages),
            &std::collections::HashSet::new(),
        )
        .await;
        session.apply_command(connected);
        let unicasts = session.take_unicasts();
        crate::session::send_unicasts(&clients, &session.client_to_player, &unicasts).await;
        let messages = session.tick_messages(0.05);
        crate::session::broadcast_to_clients(
            &clients,
            &crate::net::Broadcast::copies(&messages),
            &std::collections::HashSet::new(),
        )
        .await;
        tokio::time::timeout(Duration::from_secs(2), async {
            let first = socket.next().await.unwrap().unwrap();
            let first = serde_json::from_str::<ServerMessage>(first.to_text().unwrap()).unwrap();
            assert!(
                matches!(first, ServerMessage::MapInfo { .. }),
                "{role:?} received state before geometry: {first:?}"
            );
            let mut probe = MissionProbe::new();
            probe.ingest(&first);
            loop {
                let message = socket.next().await.unwrap().unwrap();
                let message =
                    serde_json::from_str::<ServerMessage>(message.to_text().unwrap()).unwrap();
                probe.ingest(&message);
                if matches!(message, ServerMessage::Snapshot(_)) {
                    assert!(probe.observer.state.is_some());
                    break;
                }
            }
        })
        .await
        .expect("initialized client receives mission and snapshots");
        sockets.push(socket);
    }
    for mut socket in sockets {
        socket.close(None).await.unwrap();
    }
    accept.abort();
}

async fn drive(
    url: String,
    role: Role,
    reached: tokio::sync::mpsc::UnboundedSender<()>,
    proceed: tokio::sync::watch::Receiver<bool>,
    finish: tokio::sync::oneshot::Receiver<()>,
    mut probe: MissionProbe,
    worlds: [std::sync::Arc<crate::navigation::Navigation>; 2],
) -> Vec<usize> {
    let mut socket = connect(&url, role).await;
    let mut navigator = crate::navigation::Navigator::default();
    let mut world = None;
    let mut id = None;
    let mut reported_record = false;
    let mut frames = crate::protocol::WorldReader::new();
    while let Some(Ok(frame)) = socket.next().await {
        // Pings arrive between text frames; skip them.
        let Message::Text(text) = frame else {
            continue;
        };
        let message = frames.read(&text).unwrap();
        probe.ingest(&message);
        match message {
            ServerMessage::Welcome { player_id, .. } => id = player_id,
            ServerMessage::MapInfo { .. } => {
                // ingest checked the complete actual MapInfo before selection.
                // Never build topology while this runtime owns live sockets.
                world = Some(worlds[*probe.revisions.last().unwrap()].clone());
                navigator.clear();
            }
            ServerMessage::Mission { state, .. } => {
                if let Some(ready) = probe.observer.readiness(id) {
                    socket
                        .send(Message::Text(
                            serde_json::to_string(&ClientMessage::MissionReady(ready))
                                .unwrap()
                                .into(),
                        ))
                        .await
                        .unwrap();
                }
                let phase = state.phase;
                if phase == MissionPhase::ReachLift && !reported_record {
                    reached.send(()).unwrap();
                    reported_record = true;
                }
                if phase == MissionPhase::Departed {
                    break;
                }
            }
            ServerMessage::Snapshot(snapshot) => {
                if let (Some(id), Some(world)) = (id, world.as_ref()) {
                    let can_advance = probe.observer.state.as_ref().is_some_and(|state| {
                        state.party.len() == 2
                            && (state.phase == MissionPhase::FindTransfer || *proceed.borrow())
                    });
                    let action = if can_advance {
                        probe.observer.steer(
                            &mut navigator,
                            world,
                            id,
                            &snapshot,
                            Action::default(),
                        )
                    } else {
                        Action::default()
                    };
                    socket
                        .send(Message::Text(
                            serde_json::to_string(&ClientMessage::Action(action))
                                .unwrap()
                                .into(),
                        ))
                        .await
                        .unwrap();
                }
            }
            _ => {}
        }
    }
    assert_eq!(probe.observer.state.unwrap().phase, MissionPhase::Departed);
    finish
        .await
        .expect("spectator must see the shared result before fighters leave");
    socket.close(None).await.unwrap();
    probe.revisions
}

#[tokio::test]
async fn live_mixed_party_and_late_spectator_observe_the_same_gate_and_departure() {
    let fixture = Fixture(std::env::temp_dir().join(format!(
        "localexception-mission-{}.json",
        uuid::Uuid::new_v4()
    )));
    std::fs::write(
        &fixture.0,
        serde_json::to_vec(&super::tests::definition()).unwrap(),
    )
    .unwrap();
    // Prepare both geometry revisions and all observers before sockets become
    // live. The timed walk must not include a shared topology-cache wait.
    let human_probe = MissionProbe::new();
    let agent_probe = MissionProbe::new();
    let spectator_probe = MissionProbe::new();
    let worlds = human_probe.prepared_worlds();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(crate::run::run_server(
        crate::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            authored: Some(crate::maps::AuthoredSource::File(fixture.0.clone())),
            ..Default::default()
        },
        async {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
    ));
    let url = format!("ws://{}", ready_rx.await.unwrap());
    let (reached_tx, mut reached_rx) = tokio::sync::mpsc::unbounded_channel();
    let (proceed_tx, proceed_rx) = tokio::sync::watch::channel(false);
    let (human_finish_tx, human_finish_rx) = tokio::sync::oneshot::channel();
    let (agent_finish_tx, agent_finish_rx) = tokio::sync::oneshot::channel();
    let human = tokio::spawn(drive(
        url.clone(),
        Role::Human,
        reached_tx.clone(),
        proceed_rx.clone(),
        human_finish_rx,
        human_probe,
        worlds.clone(),
    ));
    let agent = tokio::spawn(drive(
        url.clone(),
        Role::Agent,
        reached_tx,
        proceed_rx,
        agent_finish_rx,
        agent_probe,
        worlds,
    ));
    tokio::time::timeout(Duration::from_secs(20), reached_rx.recv())
        .await
        .expect("party reaches record")
        .unwrap();
    let mut spectator = connect(&url, Role::Spectator).await;
    let mut probe = spectator_probe;
    let mut saw_progress = false;
    let mut saw_departure = false;
    let mut frames = crate::protocol::WorldReader::new();
    tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(Ok(frame)) = spectator.next().await {
            // Pings arrive between text frames; skip them.
            let Message::Text(text) = frame else {
                continue;
            };
            let message = frames.read(&text).unwrap();
            probe.ingest(&message);
            if let ServerMessage::Mission { state, .. } = message {
                assert_eq!(
                    state.party.len(),
                    2,
                    "spectator took a participant identity"
                );
                if state.phase == MissionPhase::ReachLift {
                    saw_progress = true;
                    proceed_tx.send(true).unwrap();
                }
                if state.phase == MissionPhase::Departed {
                    assert!(state.party.iter().all(|p| p.aboard));
                    saw_departure = true;
                    break;
                }
            }
        }
    })
    .await
    .expect("mixed party departs");
    assert!(saw_progress);
    assert!(saw_departure, "spectator never received the party result");
    assert_eq!(probe.revisions, [1]);
    human_finish_tx.send(()).unwrap();
    agent_finish_tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        assert_eq!(human.await.unwrap(), [0, 1]);
        assert_eq!(agent.await.unwrap(), [0, 1]);
    })
    .await
    .expect("both fighters observe departure");
    spectator.close(None).await.unwrap();
    stop_tx.send(()).unwrap();
    server.await.unwrap().unwrap();
    eprintln!("Mission wire: human + agent walked, read, boarded and departed; late spectator saw open geometry before shared progress");
}

#[tokio::test]
async fn four_readers_share_one_start_and_spectators_cannot_acknowledge() {
    use crate::net::GameCommand;
    use crate::protocol::MissionReady;
    let (commands_tx, mut commands_rx) = crate::net::game_channel();
    let net = crate::net::NetServer::bind_with_requirements(
        "127.0.0.1:0",
        commands_tx,
        2,
        crate::protocol::DIFFICULTY_GAMEPLAY_VERSION,
    )
    .await
    .unwrap();
    let url = format!("ws://{}", net.local_addr().unwrap());
    let clients = net.clients.clone();
    let accept = tokio::spawn(net.accept_loop());
    let map = crate::maps::AuthoredMap::read(
        serde_json::to_vec(&super::tests::definition())
            .unwrap()
            .as_slice(),
    )
    .unwrap();
    let mut session = crate::session::GameSession::with_authored_map(map);
    let mut sockets = Vec::new();
    for role in [
        Role::Human,
        Role::Agent,
        Role::Human,
        Role::Agent,
        Role::Spectator,
    ] {
        let socket = connect(&url, role).await;
        let command = tokio::time::timeout(
            Duration::from_secs(2),
            crate::net::skip_seat_notes(&mut commands_rx),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(command, GameCommand::Connected { .. }));
        session.apply_command(command);
        sockets.push(socket);
    }
    let unicasts = session.take_unicasts();
    crate::session::send_unicasts(&clients, &session.client_to_player, &unicasts).await;
    let messages = session.tick_messages(0.05);
    crate::session::broadcast_to_clients(
        &clients,
        &crate::net::Broadcast::copies(&messages),
        &std::collections::HashSet::new(),
    )
    .await;
    for socket in &mut sockets {
        // Geometry preparation is not socket delivery time, especially under
        // coverage. Start the delivery deadline after the probe is ready.
        let mut probe = MissionProbe::new();
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(frame)) = socket.next().await {
                // Pings arrive between text frames; skip them.
                let Message::Text(text) = frame else {
                    continue;
                };
                let message: ServerMessage = serde_json::from_str(&text).unwrap();
                probe.ingest(&message);
                if let ServerMessage::Mission { state, .. } = message {
                    if state.party.len() == 4 {
                        assert_eq!(state.phase, MissionPhase::Briefing);
                        assert!(state.party.iter().all(|member| !member.ready));
                        return;
                    }
                }
            }
            panic!("connection ended before the shared party");
        })
        .await
        .unwrap();
    }
    let state = session.state.mission_state().unwrap();
    let acknowledgement = MissionReady {
        id: state.id,
        attempt: state.attempt,
    };
    let wire = serde_json::to_string(&ClientMessage::MissionReady(acknowledgement)).unwrap();
    for (index, socket) in sockets.iter_mut().take(3).enumerate() {
        socket
            .send(Message::Text(wire.clone().into()))
            .await
            .unwrap();
        let command = tokio::time::timeout(
            Duration::from_secs(2),
            crate::net::skip_seat_notes(&mut commands_rx),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(command, GameCommand::MissionReady { .. }));
        session.apply_command(command);
        session.tick_messages(0.05);
        let state = session.state.mission_state().unwrap();
        assert_eq!(state.phase, MissionPhase::Briefing);
        assert_eq!(
            state.party.iter().filter(|member| member.ready).count(),
            index + 1
        );
    }
    sockets[4]
        .send(Message::Text(wire.clone().into()))
        .await
        .unwrap();
    let mut invalid = acknowledgement;
    invalid.attempt += 1;
    sockets[3]
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::MissionReady(invalid))
                .unwrap()
                .into(),
        ))
        .await
        .unwrap();
    // The next queued command is the participant's stale attempt, never the
    // spectator's otherwise valid message. Both must leave combat paused.
    let command = tokio::time::timeout(
        Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut commands_rx),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(command, GameCommand::MissionReady { ready, .. } if ready == invalid));
    session.apply_command(command);
    assert_eq!(
        session.state.mission_state().unwrap().phase,
        MissionPhase::Briefing
    );
    sockets[3].send(Message::Text(wire.into())).await.unwrap();
    let command = tokio::time::timeout(
        Duration::from_secs(2),
        crate::net::skip_seat_notes(&mut commands_rx),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(command, GameCommand::MissionReady { ready, .. } if ready == acknowledgement));
    session.apply_command(command);
    let state = session.state.mission_state().unwrap();
    assert_eq!(state.phase, MissionPhase::FindTransfer);
    assert_eq!(state.party.len(), 4);
    assert!(state.party.iter().all(|member| member.ready));
    for mut socket in sockets {
        socket.close(None).await.unwrap();
    }
    accept.abort();
    eprintln!("Mission readiness wire: four human/agent readers, partial readiness, stale attempt and spectator exclusion passed");
}
