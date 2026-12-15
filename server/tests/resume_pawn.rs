//! A drop keeps the pawn. An explicit leave does not.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use localexception_server::protocol::{Role, ServerMessage};
use localexception_server::run::{run_server, ServerOptions};
use localexception_server::sim::MapKind;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

mod support;
use support::{connect_async, Socket};

#[tokio::test]
async fn a_drop_keeps_the_same_pawn_and_leave_removes_it() {
    tokio::task::spawn_blocking(|| {
        localexception_server::session::GameSession::with_map(MapKind::ComplianceYard, false)
    })
    .await
    .expect("navigation");
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        run_server(
            ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 0,
                map: MapKind::ComplianceYard,
                ..ServerOptions::default()
            },
            async move {
                let _ = shutdown_rx.await;
            },
            Some(ready_tx),
        )
        .await
        .map_err(|error| error.to_string())
    });
    let address = timeout(Duration::from_secs(2), ready_rx)
        .await
        .expect("ready")
        .expect("bound");
    let url = format!("ws://{address}");

    let (mut human, _) = connect_async(&url).await.unwrap();
    human
        .send(Message::Text(
            format!(
                r#"{{"type":"hello","role":"human","name":"Patch","geometry_version":2,"gameplay_version":{},"resume":""}}"#,
                localexception_server::protocol::GAMEPLAY_VERSION
            ).into(),
        ))
        .await
        .unwrap();
    let (player_id, token) = welcome(&mut human).await;
    let player_id = player_id.expect("fighter");
    let token = token.expect("resume token");

    let (mut spectator, _) = connect_async(&url).await.unwrap();
    spectator
        .send(Message::Text(
            format!(
                r#"{{"type":"hello","role":"spectator","name":"Eyes","geometry_version":2,"gameplay_version":{}}}"#,
                localexception_server::protocol::GAMEPLAY_VERSION
            ).into(),
        ))
        .await
        .unwrap();
    let (spectator_id, spectator_token) = welcome(&mut spectator).await;
    assert!(spectator_id.is_none());
    assert!(spectator_token.is_none());
    expect_visibility(&mut spectator, player_id, true, "join").await;

    human.close(None).await.unwrap();
    expect_visibility(&mut spectator, player_id, false, "drop").await;

    let (mut again, _) = connect_async(&url).await.unwrap();
    again
        .send(Message::Text(
            format!(
                r#"{{"type":"hello","role":"human","name":"Patch","geometry_version":2,"gameplay_version":{},"resume":"{token}"}}"#,
                localexception_server::protocol::GAMEPLAY_VERSION
            ).into(),
        ))
        .await
        .unwrap();
    let (resumed_id, new_token) = welcome(&mut again).await;
    assert_eq!(resumed_id, Some(player_id));
    assert!(new_token.is_some());
    expect_visibility(&mut spectator, player_id, true, "resume").await;

    again
        .send(Message::Text(r#"{"type":"leave"}"#.into()))
        .await
        .unwrap();
    again.close(None).await.unwrap();
    expect_visibility(&mut spectator, player_id, false, "leave").await;

    let _ = shutdown_tx.send(());
    server.await.unwrap().unwrap();
}

async fn welcome(socket: &mut Socket) -> (Option<uuid::Uuid>, Option<String>) {
    let message = timeout(Duration::from_secs(2), socket.next())
        .await
        .expect("welcome")
        .unwrap()
        .unwrap();
    match socket.read(message.to_text().unwrap()).unwrap() {
        ServerMessage::Welcome {
            player_id,
            resume,
            role: Role::Human | Role::Spectator,
            playlist,
            ..
        } => {
            assert_eq!(playlist, MapKind::ComplianceYard.name());
            (player_id, resume)
        }
        other => panic!("unexpected {other:?}"),
    }
}

// Welcome and spectator snapshots travel on independent sockets. Observe each
// transition before causing the next, allowing already queued snapshots to drain.
async fn expect_visibility(socket: &mut Socket, id: uuid::Uuid, visible: bool, phase: &str) {
    timeout(Duration::from_secs(2), async {
        for _ in 0..20 {
            let snapshot = loop {
                let Message::Text(text) = socket.next().await.unwrap().unwrap() else {
                    continue;
                };
                if let ServerMessage::Snapshot(snapshot) = socket.read(&text).unwrap() {
                    break snapshot;
                }
            };
            let mut found = false;
            for player in &snapshot.players {
                if player.name == "Patch" || player.id == id {
                    assert_eq!(player.id, id, "{phase} changed pawn");
                    assert_eq!(player.name, "Patch", "{phase} changed name");
                    assert!(!found, "{phase} published a duplicate pawn");
                    found = true;
                }
            }
            if found == visible {
                return;
            }
        }
        panic!("{phase} did not reach visible={visible} within 20 snapshots");
    })
    .await
    .unwrap_or_else(|_| panic!("timed out observing {phase}"));
}
