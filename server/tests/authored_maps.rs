use futures_util::{SinkExt, StreamExt};
use localexception_server::protocol::{ClientMessage, Role, ServerMessage, GEOMETRY_VERSION};
use localexception_server::run::{run_server, ServerOptions};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

mod support;
use support::{connect_async, Socket};

fn map_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("maps/m01-recall-notice.json")
}

async fn receive(socket: &mut Socket) -> ServerMessage {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                return socket.read(&text).unwrap();
            }
        }
    })
    .await
    .expect("server message deadline")
}

#[tokio::test]
async fn invalid_authoring_configuration_fails_before_readiness() {
    let base = ServerOptions {
        bind: "127.0.0.1:0".into(),
        bots: 0,
        authored: Some(localexception_server::maps::AuthoredSource::File(map_path())),
        ..Default::default()
    };
    let mut cases = vec![
        ServerOptions {
            authored: None,
            difficulty: Some(localexception_server::protocol::CampaignDifficulty::Severe),
            ..base.clone()
        },
        ServerOptions {
            bots: 1,
            ..base.clone()
        },
        ServerOptions {
            map_rotate: true,
            ..base.clone()
        },
        ServerOptions {
            solo_broadcast: true,
            ..base.clone()
        },
        ServerOptions {
            match_config: Some(Default::default()),
            ..base.clone()
        },
        ServerOptions {
            map: localexception_server::sim::MapKind::ComplianceYard,
            ..base.clone()
        },
    ];
    cases.push(ServerOptions {
        authored: Some(localexception_server::maps::AuthoredSource::File(
            map_path().with_extension("missing"),
        )),
        ..base
    });
    for options in cases {
        let (ready, observed) = tokio::sync::oneshot::channel();
        assert!(
            run_server(options, std::future::pending::<()>(), Some(ready))
                .await
                .is_err()
        );
        assert!(observed.await.is_err());
    }
}

#[tokio::test]
async fn authored_map_is_shared_by_humans_agents_and_spectators() {
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(run_server(
        ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            authored: Some(localexception_server::maps::AuthoredSource::File(map_path())),
            difficulty: Some(localexception_server::protocol::CampaignDifficulty::Severe),
            ..Default::default()
        },
        async {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
    ));
    let url = format!("ws://{}", ready_rx.await.unwrap());
    let (mut legacy, _) = connect_async(&url).await.unwrap();
    legacy
        .send(Message::Text(
            serde_json::json!({"type":"hello", "role":"human", "name":"Legacy geometry",
                "gameplay_version":localexception_server::protocol::GAMEPLAY_VERSION})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    assert!(
        matches!(receive(&mut legacy).await, ServerMessage::Error { code,.. } if code == "unsupported_geometry")
    );
    for role in ["human", "agent", "spectator"] {
        let (mut old_rules, _) = connect_async(&url).await.unwrap();
        old_rules
            .send(Message::Text(
                serde_json::json!({
                    "type":"hello", "role":role, "name":"Old equipment", "geometry_version":2, "gameplay_version":5,
                })
                .to_string().into(),
            ))
            .await
            .unwrap();
        assert!(
            matches!(receive(&mut old_rules).await, ServerMessage::Error { code, .. } if code == "unsupported_gameplay")
        );
    }
    let mut sockets = Vec::new();
    for role in [Role::Human, Role::Agent, Role::Spectator] {
        let (mut socket, _) = connect_async(&url).await.unwrap();
        socket
            .send(Message::Text(
                serde_json::to_string(&ClientMessage::Hello {
                    body: None,
                    dress: None,
                    seat: None,
                    world_presentation: false,
                    gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
                    geometry_version: GEOMETRY_VERSION,
                    role,
                    name: format!("{role:?} walker"),

                    ticket: None,
                    resume: None,
                })
                .unwrap()
                .into(),
            ))
            .await
            .unwrap();
        let id = match receive(&mut socket).await {
            ServerMessage::Welcome { player_id, .. } => player_id,
            message => panic!("unexpected {message:?}"),
        };
        assert_eq!(id.is_some(), role != Role::Spectator);
        loop {
            if let ServerMessage::MapInfo {
                map_id,
                geometry_version,
                solids,
                presentation,
                ..
            } = receive(&mut socket).await
            {
                assert_eq!(map_id, 1001);
                assert_eq!(geometry_version, 2);
                assert!(solids.iter().any(|s| s.bottom == 2.4 && s.top == 3.0));
                assert_eq!(presentation.unwrap().solids.len(), solids.len());
                break;
            }
        }
        if id.is_none() {
            loop {
                if let ServerMessage::Mission { state, .. } = receive(&mut socket).await {
                    assert_eq!(
                        state.rules,
                        localexception_server::protocol::CampaignRules::new(
                            localexception_server::protocol::CampaignDifficulty::Severe
                        )
                    );
                    break;
                }
            }
        }
        if id.is_some() {
            let state = tokio::time::timeout(Duration::from_secs(3), async {
                let mut mission = None;
                let mut has_loadout = false;
                loop {
                    match receive(&mut socket).await {
                        ServerMessage::Loadout(loadout) => {
                            loadout.validate_for(id, None).unwrap();
                            assert_eq!(
                                loadout.selected,
                                localexception_server::protocol::WeaponType::Fists
                            );
                            assert_eq!(loadout.weapons.len(), 1);
                            has_loadout = true;
                        }
                        ServerMessage::Mission { state, .. } => {
                            assert_eq!(
                                state.rules,
                                localexception_server::protocol::CampaignRules::new(
                                    localexception_server::protocol::CampaignDifficulty::Severe
                                )
                            );
                            mission = Some(state);
                        }
                        _ => {}
                    }
                    if has_loadout {
                        if let Some(state) = mission {
                            break state;
                        }
                    }
                }
            })
            .await
            .expect("initial equipment and mission deadline");
            socket
                .send(Message::Text(
                    serde_json::to_string(&ClientMessage::MissionReady(
                        localexception_server::protocol::MissionReady {
                            id: state.id,
                            attempt: state.attempt,
                        },
                    ))
                    .unwrap()
                    .into(),
                ))
                .await
                .unwrap();
            socket
                .send(Message::Text(
                    serde_json::to_string(&ClientMessage::Action(
                        localexception_server::protocol::Action {
                            forward: true,
                            yaw: Some(std::f32::consts::FRAC_PI_2),
                            ..Default::default()
                        },
                    ))
                    .unwrap()
                    .into(),
                ))
                .await
                .unwrap();
        }
        sockets.push(socket);
    }
    let observer = sockets.last_mut().unwrap();
    let mut moved = false;
    for _ in 0..45 {
        let message = receive(observer).await;
        assert!(
            !matches!(message, ServerMessage::Loadout(_)),
            "private ammunition leaked to a spectator"
        );
        if let ServerMessage::Snapshot(snapshot) = message {
            assert_eq!(snapshot.map_id, 1001);
            assert_eq!(snapshot.mode_name, "Campaign development");
            let participants: Vec<_> = snapshot
                .players
                .iter()
                .filter(|p| p.is_participant())
                .collect();
            assert!(participants.iter().all(|p| (p.y - 1.5).abs() < 0.01));
            if participants.len() == 2 && participants.iter().all(|p| p.z > -30.5) {
                let guards: Vec<_> = snapshot
                    .players
                    .iter()
                    .filter(|p| !p.is_participant())
                    .collect();
                assert_eq!(
                    guards.len(),
                    20,
                    "spectator receives the prepared M01 roster"
                );
                assert!(guards.iter().all(|p| matches!(
                    p.campaign,
                    Some(localexception_server::protocol::CampaignActor::Hostile {
                        phase: localexception_server::protocol::EnemyPhase::Idle,
                        ..
                    })
                )));
                moved = true;
                break;
            }
        }
    }
    assert!(
        moved,
        "both roles must move through live input below the roof"
    );
    use localexception_server::protocol::{Action, LookAt, WeaponType};
    let human = &mut sockets[0];
    let mut discovered = None;
    send_action(
        human,
        Action {
            forward: true,
            look_at: Some(LookAt {
                x: Some(0.0),
                z: Some(-26.0),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .await;
    for _ in 0..120 {
        if let ServerMessage::Loadout(loadout) = receive(human).await {
            if loadout.selected == WeaponType::Tack {
                loadout.validate().unwrap();
                assert!(loadout.personal_claims.contains(&"bay_tack".into()));
                discovered = Some(loadout);
                break;
            }
        }
    }
    let loadout = discovered.expect("human discovers a personal Tack through the actual socket");
    send_action(
        human,
        Action {
            fire: true,
            yaw: Some(0.0),
            ..Default::default()
        },
    )
    .await;
    let bullets = loadout.ammo(localexception_server::protocol::AmmoPool::Bullets);
    let authored = WeaponType::Tack.pickup_rounds();
    // This host is Severe. Ordinary discovery is two thirds of the authored grant.
    let severe = (authored.saturating_mul(2) / 3).max(1);
    assert_eq!(bullets, severe);
    assert!(severe < authored);
    let mut spent = false;
    for _ in 0..80 {
        if let ServerMessage::Loadout(fired) = receive(human).await {
            fired
                .validate_for(Some(loadout.player_id), Some(&loadout))
                .unwrap();
            // One shot spends one bullet from the carried total and from the
            // pistol magazine. The reserve is the total minus every magazine.
            if fired.ammo(localexception_server::protocol::AmmoPool::Bullets) == bullets - 1 {
                assert_eq!(fired.shots(WeaponType::Tack), Some(11));
                spent = true;
                break;
            }
        }
    }
    assert!(spent, "a spent bullet must reach the owning socket");
    let reload = serde_json::json!({"type": "action", "reload": true}).to_string();
    assert!(
        matches!(
            serde_json::from_str::<localexception_server::protocol::ClientMessage>(&reload).unwrap(),
            localexception_server::protocol::ClientMessage::Action(action) if action.reload
        ),
        "a pressed reload is an action, and it is omitted while false"
    );
    let omitted = serde_json::json!({"type": "action", "fire": true}).to_string();
    assert!(matches!(
        serde_json::from_str::<localexception_server::protocol::ClientMessage>(&omitted).unwrap(),
        localexception_server::protocol::ClientMessage::Action(action) if !action.reload
    ));
    for socket in &mut sockets {
        socket.close(None).await.unwrap();
    }
    stop_tx.send(()).unwrap();
    server.await.unwrap().unwrap();
}

async fn send_action(socket: &mut Socket, action: localexception_server::protocol::Action) {
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Action(action))
                .unwrap()
                .into(),
        ))
        .await
        .unwrap();
}
