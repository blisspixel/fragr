mod debrief;
mod intent;
mod mcp;
mod pads;

use clap::{Parser, Subcommand};
use futures_util::{SinkExt, StreamExt};
use localexception_server::protocol::{self as protocol, ClientMessage, Role, ServerMessage};
use mcp::{handle_mcp_request, ingest_server_text, McpError, McpRequest, McpResponse, ToolState};
use serde_json::Value;
use std::io::{self, BufRead, Write};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{protocol::WebSocketConfig, Message},
};

fn socket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(8 * 1024)
        .max_message_size(Some(64 * 1024))
        .max_frame_size(Some(64 * 1024))
}
#[derive(Parser, Debug, PartialEq, Eq)]
#[command(name = "localexception-agent-adapter")]
#[command(about = "Fragr: Local Exception agent adapter - MCP server and bot client")]
#[command(version = env!("LOCALEXCEPTION_CLI_VERSION"))]
struct Args {
    /// Color mode for log output: auto, always, or never.
    #[arg(long, value_enum, default_value = "auto", global = true)]
    color: localexception_server::logging::ColorChoice,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
enum Commands {
    /// Serve MCP tools over stdio for a local or running game server.
    Mcp {
        /// Existing game server. Omit to use ws://127.0.0.1:6767. Conflicts with --local.
        #[arg(long, conflicts_with = "local")]
        server: Option<String>,

        /// Use 127.0.0.1:6767 if it already answers schema 2, otherwise spawn localexception-server and stop it when stdin ends.
        #[arg(long)]
        local: bool,

        /// Rule bots for the spawned server. Only with --local.
        #[arg(long, default_value_t = 4, requires = "local")]
        bots: usize,

        /// Map for the spawned server. Only with --local.
        #[arg(long, default_value = "1", requires = "local")]
        map: String,

        /// Mode for the spawned server. Only with --local.
        #[arg(long, default_value = "ffa", requires = "local")]
        mode: String,

        /// Display name sent in Hello. Falls back to LOCALEXCEPTION_AGENT_NAME, then "MCP Agent".
        #[arg(long)]
        name: Option<String>,

        /// Body for the pawn: `human` or `synthetic`. Presentation only.
        #[arg(long, default_value = "human", value_parser = parse_body)]
        body: protocol::BodyKind,

        /// Hello as a spectator that never fights: a caster's booth seat.
        /// `round_state` then carries the booth facts. `join` turns it into
        /// a fighter.
        #[arg(long)]
        watch: bool,
    },

    /// Connect a scripted player to a running game server.
    ScriptedBot {
        #[arg(long, default_value = "ws://127.0.0.1:6767")]
        server: String,

        /// Display name sent in Hello. Falls back to LOCALEXCEPTION_AGENT_NAME, then "ScriptedBot".
        #[arg(long)]
        name: Option<String>,

        /// Body for the pawn: `human` or `synthetic`. Presentation only.
        #[arg(long, default_value = "human", value_parser = parse_body)]
        body: protocol::BodyKind,

        /// Recompute actions every N ticks (20 Hz) and hold in between (test-only latency study).
        #[arg(long, default_value_t = 1, value_parser = parse_decide_every_ticks)]
        decide_every_ticks: u64,
    },
}

/// The same allowlist the wire uses, so the CLI cannot name a path or model.
fn parse_body(value: &str) -> Result<protocol::BodyKind, String> {
    serde_json::from_value(Value::String(value.to_string()))
        .map_err(|_| format!("unknown body '{value}'; use human or synthetic"))
}

fn parse_decide_every_ticks(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|&n| n >= 1)
        .ok_or_else(|| format!("decide-every-ticks must be an integer >= 1, got '{value}'"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    localexception_server::logging::init_logging_with_default(
        "info,localexception_agent_adapter=debug",
        args.color,
    );

    match args.command {
        Commands::Mcp {
            server,
            local,
            bots,
            map,
            mode,
            name,
            body,
            watch,
        } => {
            let (server, child) = prepare_mcp_server(local, server, bots, &map, &mode).await?;
            run_mcp_server(
                server,
                resolve_agent_name(name.as_deref(), "MCP Agent"),
                body,
                watch,
                child,
            )
            .await?
        }
        Commands::ScriptedBot {
            server,
            name,
            body,
            decide_every_ticks,
        } => {
            run_scripted_bot_cadence(
                server,
                resolve_agent_name(name.as_deref(), "ScriptedBot"),
                body,
                decide_every_ticks,
            )
            .await?
        }
    }

    Ok(())
}

fn resolve_agent_name(cli_name: Option<&str>, default: &str) -> String {
    if let Some(raw) = cli_name {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(env_name) = std::env::var("LOCALEXCEPTION_AGENT_NAME") {
        let env_trimmed = env_name.trim();
        if !env_trimmed.is_empty() {
            return env_trimmed.to_string();
        }
    }
    default.to_string()
}

type McpSink = futures_util::stream::SplitSink<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    Message,
>;

struct McpWsSession {
    sink: std::sync::Arc<tokio::sync::Mutex<Option<McpSink>>>,
    recv_task: tokio::task::JoinHandle<()>,
    executor_task: tokio::task::JoinHandle<()>,
}

/// Bounded backoff delays inside the server's 200-tick (10 s) park window:
/// immediate, then 1 s, 2 s, and 4 s (7 s total).
const RESUME_BACKOFF_MS: &[u64] = &[0, 1000, 2000, 4000];
const RESUME_HANDSHAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

async fn mcp_connect_and_hello(
    server_url: &str,
    name: &str,
    tool_state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
) -> Result<McpWsSession, Box<dyn std::error::Error>> {
    mcp_connect_and_hello_with_backoff(server_url, name, tool_state, RESUME_BACKOFF_MS).await
}

async fn mcp_connect_and_hello_with_backoff(
    server_url: &str,
    name: &str,
    tool_state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
    backoff_ms: &'static [u64],
) -> Result<McpWsSession, Box<dyn std::error::Error>> {
    {
        let mut state = tool_state.lock().await;
        state.connection_error = None;
        state.connected = false;
        state.resuming = false;
        state.player_id = None;
        state.last_snapshot = None;
        state.map = None;
        state.loadout = None;
        state.aim = None;
        state.record = None;
        state.mission = Default::default();
        state.clear_event_buffer_for_new_session();
        state.ignored_notices.clear();
        state.server_url = Some(server_url.to_string());
        // Never carry a resume token across servers or across an explicit fresh join.
        state.resume_slot = None;
        state.round_log.reset_session();
        state.latest_debrief = None;
        state.intent.reset_session();
    }
    let (ws_stream, _) =
        connect_async_with_config(server_url, Some(socket_config()), false).await?;
    let (mut ws_sink, mut ws_stream) = ws_stream.split();

    let (body, dress, watch) = {
        let state = tool_state.lock().await;
        (state.body, state.dress, state.watch)
    };
    let hello = booth_or_fighter_hello(name, body, dress, watch);
    ws_sink
        .send(Message::Text(serde_json::to_string(&hello)?.into()))
        .await?;

    if let Some(Ok(Message::Text(text))) = ws_stream.next().await {
        {
            let mut state = tool_state.lock().await;
            ingest_server_text(&mut state, &text).map_err(std::io::Error::other)?;
            state.session_name = Some(name.to_string());
        }
        if let Ok(ServerMessage::Welcome { player_id: pid, .. }) = serde_json::from_str(&text) {
            tracing::info!("Connected to game server, player_id: {:?}", pid);
        }
    }

    let tool_state_clone = tool_state.clone();
    let ws_sink = std::sync::Arc::new(tokio::sync::Mutex::new(Some(ws_sink)));
    let receive_sink = ws_sink.clone();
    let server_url_owned = server_url.to_string();
    let name_owned = name.to_string();
    let recv_task = tokio::spawn(async move {
        'session: loop {
            let mut final_close = false;
            while let Some(msg) = ws_stream.next().await {
                match msg {
                    Ok(Message::Text(text)) => {
                        let mut state = tool_state_clone.lock().await;
                        if let Err(error) = ingest_server_text(&mut state, &text) {
                            tracing::warn!("Closing invalid game session: {error}");
                            state.connected = false;
                            state.resuming = false;
                            state.resume_slot = None;
                            state.player_id = None;
                            state.map = None;
                            state.mission = Default::default();
                            state.last_snapshot = None;
                            state.record = None;
                            state.connection_error = Some(mcp::ConnectionError {
                                code: "invalid_server_message".into(),
                                message: format!(
                                    "Closing invalid game session: {error}; session disconnected"
                                ),
                            });
                            drop(state);
                            if let Some(mut sink) = receive_sink.lock().await.take() {
                                let _ = sink.send(Message::Close(None)).await;
                            }
                            final_close = true;
                            break;
                        }
                        if state.connection_error.is_some() {
                            final_close = true;
                            break;
                        }
                    }
                    Ok(Message::Close(frame)) => {
                        tracing::info!("Server closed connection");
                        if let Some(close) = frame {
                            use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
                            if matches!(close.code, CloseCode::Policy | CloseCode::Away) {
                                final_close = true;
                            }
                        }
                        break;
                    }
                    Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {}
                    Ok(Message::Binary(_)) => {
                        tracing::warn!("Unexpected binary message, ignoring");
                    }
                    Ok(Message::Frame(_)) => {}
                    Err(e) => {
                        tracing::error!("WebSocket error: {}", e);
                        break;
                    }
                }
            }

            // Clear the broken write half before deciding whether to auto-resume.
            let _ = receive_sink.lock().await.take();

            let resume_token = {
                let mut state = tool_state_clone.lock().await;
                state.connected = false;
                if final_close || state.connection_error.is_some() || state.watch {
                    state.resuming = false;
                    state.resume_slot = None;
                    state.player_id = None;
                    if let Some(ended) = state.intent.revoke("disconnected") {
                        mcp::push_recent_event(&mut state, ended.to_event_json());
                    }
                    if state.connection_error.is_none() {
                        state.connection_error = Some(mcp::ConnectionError {
                            code: "connection_closed".into(),
                            message: "Server connection closed; explicitly join to retry".into(),
                        });
                    }
                    break 'session;
                }
                match state
                    .resume_token_for(&server_url_owned)
                    .map(str::to_string)
                {
                    Some(token) => {
                        state.resuming = true;
                        token
                    }
                    None => {
                        state.resuming = false;
                        state.player_id = None;
                        if let Some(ended) = state.intent.revoke("disconnected") {
                            mcp::push_recent_event(&mut state, ended.to_event_json());
                        }
                        state.connection_error = Some(mcp::ConnectionError {
                            code: "connection_closed".into(),
                            message: "Server connection closed; explicitly join to retry".into(),
                        });
                        break 'session;
                    }
                }
            };

            // Bounded auto-resume inside the server's 200-tick park window.
            let mut resumed_stream = None;
            for &delay_ms in backoff_ms {
                if delay_ms > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                }
                let (body, dress) = {
                    let mut state = tool_state_clone.lock().await;
                    if state.connection_error.is_some()
                        || state.resume_token_for(&server_url_owned).is_none()
                    {
                        state.resuming = false;
                        break 'session;
                    }
                    state.resume_attempts = state.resume_attempts.saturating_add(1);
                    (state.body, state.dress)
                };
                let Ok(Ok((next_ws, _))) = tokio::time::timeout(
                    RESUME_HANDSHAKE_TIMEOUT,
                    connect_async_with_config(&server_url_owned, Some(socket_config()), false),
                )
                .await
                else {
                    continue;
                };
                let (mut next_sink, mut next_stream) = next_ws.split();
                let hello = booth_or_fighter_hello_with_resume(
                    &name_owned,
                    body,
                    dress,
                    false,
                    Some(resume_token.clone()),
                );
                let Ok(hello_json) = serde_json::to_string(&hello) else {
                    break;
                };
                if next_sink
                    .send(Message::Text(hello_json.into()))
                    .await
                    .is_err()
                {
                    continue;
                }
                let first =
                    tokio::time::timeout(RESUME_HANDSHAKE_TIMEOUT, next_stream.next()).await;
                match first {
                    Ok(Some(Ok(Message::Text(text)))) => {
                        let mut state = tool_state_clone.lock().await;
                        if let Err(error) = ingest_server_text(&mut state, &text) {
                            tracing::warn!("Closing invalid resumed session: {error}");
                            state.connected = false;
                            state.resuming = false;
                            state.resume_slot = None;
                            state.player_id = None;
                            state.connection_error = Some(mcp::ConnectionError {
                                code: "invalid_server_message".into(),
                                message: format!(
                                    "Closing invalid game session: {error}; session disconnected"
                                ),
                            });
                            break 'session;
                        }
                        if state.connected {
                            state.resume_count = state.resume_count.saturating_add(1);
                            state.resuming = false;
                            state.session_name = Some(name_owned.clone());
                            tracing::info!(
                                "Auto-resumed parked pawn (resumes={})",
                                state.resume_count
                            );
                            drop(state);
                            *receive_sink.lock().await = Some(next_sink);
                            resumed_stream = Some(next_stream);
                            break;
                        }
                        if state.connection_error.is_some() {
                            state.resuming = false;
                            state.resume_slot = None;
                            break 'session;
                        }
                    }
                    _ => continue,
                }
            }

            if let Some(next_stream) = resumed_stream {
                ws_stream = next_stream;
                continue 'session;
            }

            let mut state = tool_state_clone.lock().await;
            state.connected = false;
            state.resuming = false;
            state.resume_slot = None;
            state.player_id = None;
            if let Some(ended) = state.intent.revoke("disconnected") {
                mcp::push_recent_event(&mut state, ended.to_event_json());
            }
            if state.connection_error.is_none() {
                state.connection_error = Some(mcp::ConnectionError {
                    code: "resume_failed".into(),
                    message: "Auto-resume failed after socket drop; no new pawn created; call join to enter"
                        .into(),
                });
            }
            break 'session;
        }
    });

    let exec_state = tool_state.clone();
    let exec_sink = ws_sink.clone();
    let executor_task = tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(50));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut cached_map_key: Option<(u32, u32, usize)> = None;
        let mut building_map_key: Option<(u32, u32, usize)> = None;
        let mut nav_build: Option<
            tokio::task::JoinHandle<
                Result<std::sync::Arc<localexception_server::navigation::Navigation>, &'static str>,
            >,
        > = None;
        let mut cached_nav: Option<std::sync::Arc<localexception_server::navigation::Navigation>> =
            None;
        let mut navigator = localexception_server::navigation::Navigator::default();

        loop {
            tick.tick().await;

            // Harvest a completed background Navigation build without stalling 20 Hz ticks.
            if nav_build
                .as_ref()
                .is_some_and(|handle| handle.is_finished())
            {
                if let Some(handle) = nav_build.take() {
                    if let Ok(Ok(nav)) = handle.await {
                        cached_nav = Some(nav);
                        cached_map_key = building_map_key.take();
                        navigator.clear();
                    } else {
                        building_map_key = None;
                    }
                }
            }

            // Start a background Navigation build lazily when an active intent needs a new map.
            if nav_build.is_none() {
                let pending_arena = {
                    let state = exec_state.lock().await;
                    if state.intent.active.is_none() {
                        None
                    } else {
                        state.map.as_ref().and_then(|map| {
                            let map_id = map.get("map_id")?.as_u64()? as u32;
                            let geom_v = map.get("geometry_version")?.as_u64()? as u32;
                            let solids_arr = map.get("solids")?.as_array()?;
                            let key = (map_id, geom_v, solids_arr.len());
                            if cached_map_key == Some(key) {
                                return None;
                            }
                            let half = map.get("half_extent")?.as_f64()? as f32;
                            let solids: Vec<localexception_server::movement::Solid> =
                                serde_json::from_value(Value::Array(solids_arr.clone())).ok()?;
                            Some((key, localexception_server::movement::Arena { half, solids }))
                        })
                    }
                };
                if let Some((key, arena)) = pending_arena {
                    building_map_key = Some(key);
                    nav_build = Some(tokio::task::spawn_blocking(move || {
                        localexception_server::navigation::Navigation::shared(arena)
                    }));
                }
            }

            let step = {
                let mut state = exec_state.lock().await;
                intent::step_mcp_intent(&mut state, cached_nav.as_deref(), &mut navigator)
            };

            let maybe_send = match step {
                intent::ExecutorStep::Idle => None,
                intent::ExecutorStep::Send {
                    generation,
                    action,
                    source,
                } => {
                    tracing::trace!(
                        generation,
                        source = source.as_str(),
                        "Intent executor queued action"
                    );
                    Some((generation, action))
                }
                intent::ExecutorStep::Ended {
                    generation,
                    reason,
                    stop_action: Some(action),
                } => {
                    tracing::debug!(generation, reason, "Intent ended with stop action");
                    Some((generation, action))
                }
                intent::ExecutorStep::Ended {
                    generation,
                    reason,
                    stop_action: None,
                } => {
                    tracing::debug!(generation, reason, "Intent ended without stop action");
                    None
                }
            };

            if let Some((generation, action)) = maybe_send {
                // Fence on generation and live connection before touching the socket sink.
                let still_valid = {
                    let state = exec_state.lock().await;
                    state.connected
                        && !state.resuming
                        && (state.intent.generation == generation
                            || state.intent.active.is_none()
                                && state.intent.generation == generation.saturating_add(1))
                };
                if !still_valid {
                    continue;
                }
                if let Ok(payload) = serde_json::to_string(&ClientMessage::Action(action)) {
                    let mut guard = exec_sink.lock().await;
                    if let Some(sink) = guard.as_mut() {
                        if tokio::time::timeout(
                            MCP_SEND_TIMEOUT,
                            sink.send(Message::Text(payload.into())),
                        )
                        .await
                        .is_err()
                        {
                            tracing::debug!("Intent executor action send timed out");
                        }
                    }
                }
            }
        }
    });

    Ok(McpWsSession {
        sink: ws_sink,
        recv_task,
        executor_task,
    })
}

/// The MCP session's Hello: a fighter with its body (asking for a resume token),
/// or a booth seat that watches and never fights (spectators omit resume).
fn booth_or_fighter_hello(
    name: &str,
    body: protocol::BodyKind,
    dress: Option<protocol::Dress>,
    watch: bool,
) -> ClientMessage {
    let resume = (!watch).then(String::new);
    booth_or_fighter_hello_with_resume(name, body, dress, watch, resume)
}

fn booth_or_fighter_hello_with_resume(
    name: &str,
    body: protocol::BodyKind,
    dress: Option<protocol::Dress>,
    watch: bool,
    resume: Option<String>,
) -> ClientMessage {
    let role = if watch { Role::Spectator } else { Role::Agent };
    ClientMessage::Hello {
        body: (!watch).then_some(body),
        dress: dress.filter(|_| !watch),
        seat: None,
        world_presentation: false,
        gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
        geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
        role,
        name: name.to_string(),
        ticket: localexception_server::join_ticket::ticket_for(role),
        resume: if watch { None } else { resume },
    }
}

async fn mcp_leave_session(
    session: &mut Option<McpWsSession>,
    tool_state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
) {
    if let Some(s) = session.take() {
        if let Some(mut sink) = s.sink.lock().await.take() {
            let _ = sink
                .send(Message::Text(r#"{"type":"leave"}"#.to_string().into()))
                .await;
            let _ = sink.send(Message::Close(None)).await;
        }
        s.executor_task.abort();
        s.recv_task.abort();
    }
    let mut state = tool_state.lock().await;
    state.connected = false;
    state.resuming = false;
    state.resume_slot = None;
    state.connection_error = None;
    state.player_id = None;
    state.session_name = None;
    state.last_snapshot = None;
    state.record = None;
    state.last_speak_tick = None;
    state.round_log.reset_session();
    state.intent.reset_session();
}

const MCP_MAX_LINE_BYTES: usize = 100_000;
const MCP_SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

async fn mcp_send_text(
    session: &mut Option<McpWsSession>,
    tool_state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
    payload: String,
    context: &str,
) -> Result<(), String> {
    let send_result = match session.as_mut() {
        Some(s) => {
            let mut guard = s.sink.lock().await;
            match guard.as_mut() {
                Some(sink) => {
                    match tokio::time::timeout(
                        MCP_SEND_TIMEOUT,
                        sink.send(Message::Text(payload.into())),
                    )
                    .await
                    {
                        Ok(Ok(())) => Ok(()),
                        Ok(Err(e)) => Err((
                            true,
                            format!(
                                "{context} failed: {e}; session disconnected; game state change is unconfirmed; observe or join to recover"
                            ),
                        )),
                        Err(_) => Err((
                            true,
                            format!(
                                "{context} timed out; session disconnected; game state change is unconfirmed; observe or join to recover"
                            ),
                        )),
                    }
                }
                None => {
                    let resuming = tool_state.lock().await.resuming;
                    if resuming {
                        return Err(format!(
                            "{context} rejected: auto-resume in progress for parked pawn; no game or session state changed; observe again shortly"
                        ));
                    }
                    Err((
                        true,
                        format!(
                            "{context} requires a connected session; no game or session state changed; call join first"
                        ),
                    ))
                }
            }
        }
        None => Err((
            true,
            format!(
                "{context} requires a connected session; no game or session state changed; call join first"
            ),
        )),
    };
    if let Err((drop_session, message)) = send_result {
        if drop_session {
            if let Some(dead) = session.take() {
                dead.executor_task.abort();
                dead.recv_task.abort();
            }
            let mut state = tool_state.lock().await;
            state.connected = false;
            state.resuming = false;
            if let Some(ended) = state.intent.revoke("disconnected") {
                mcp::push_recent_event(&mut state, ended.to_event_json());
            }
            state.connection_error = Some(mcp::ConnectionError {
                code: "send_failed".into(),
                message: message.clone(),
            });
        }
        return Err(message);
    }
    Ok(())
}

/// Read one line from `reader` without allocating beyond `max_bytes + 1` bytes.
/// If a line exceeds `max_bytes`, the rest of that line is discarded up to `\n`
/// and `Ok(Some(line))` is returned with `line.len() > max_bytes` so the caller
/// can warn and ignore it cleanly.
fn read_bounded_line(reader: &mut impl BufRead, max_bytes: usize) -> io::Result<Option<String>> {
    use std::io::Read;
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    let read = reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
    if read == 0 {
        return Ok(None);
    }
    if buf.len() > max_bytes && !buf.ends_with(b"\n") {
        // Discard remainder of the oversized line until newline or EOF.
        let mut scratch = [0u8; 4096];
        loop {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                break;
            }
            if let Some(pos) = available.iter().position(|&b| b == b'\n') {
                reader.consume(pos + 1);
                break;
            }
            let len = available.len().min(scratch.len());
            scratch[..len].copy_from_slice(&available[..len]);
            reader.consume(len);
        }
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    let text = String::from_utf8(buf)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "MCP input is not UTF-8"))?;
    Ok(Some(text))
}

/// Apply one MCP stdio line: parse, handle tools, drive WS leave/join/act/speak, write response.
async fn apply_mcp_line(
    line: &str,
    server_url: &str,
    session: &mut Option<McpWsSession>,
    tool_state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
    stdout: &mut impl Write,
) -> Result<(), Box<dyn std::error::Error>> {
    if line.len() > MCP_MAX_LINE_BYTES {
        tracing::warn!("Oversized MCP request ({} bytes), ignoring", line.len());
        return Ok(());
    }

    let request: McpRequest = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("Malformed MCP request: {} - error: {}", line, e);
            let error_response = McpResponse {
                jsonrpc: "2.0".to_string(),
                id: Value::Null,
                result: None,
                error: Some(McpError {
                    code: -32700,
                    message: "Parse error".to_string(),
                }),
            };
            if let Ok(response_json) = serde_json::to_string(&error_response) {
                let _ = writeln!(stdout, "{}", response_json);
                let _ = stdout.flush();
            }
            return Ok(());
        }
    };

    let mut outcome = {
        let mut state = tool_state.lock().await;
        handle_mcp_request(request, &mut state)
    };

    if outcome.pending_leave {
        mcp_leave_session(session, tool_state).await;
        tracing::info!("MCP leave: WebSocket disconnected");
    }

    if let Some(join_name) = outcome.pending_join {
        // Drop any stale socket (recv died) before Hello reconnect.
        if let Some(s) = session.take() {
            if let Some(mut sink) = s.sink.lock().await.take() {
                let _ = sink.send(Message::Close(None)).await;
            }
            s.executor_task.abort();
            s.recv_task.abort();
        }
        match mcp_connect_and_hello(server_url, &join_name, tool_state).await {
            Ok(s) => {
                *session = Some(s);
                let state = tool_state.lock().await;
                outcome.response.result = Some(if let Some(error) = &state.connection_error {
                    mcp::tool_error_result(&format!(
                        "join rejected: {}: {}; no fighter joined; session is disconnected",
                        error.code, error.message
                    ))
                } else if state.connected {
                    mcp::tool_ok_text(&format!("Joined as '{}'; observe for your seat", join_name))
                } else {
                    mcp::tool_error_result(
                        "join failed: server did not send Welcome; no fighter joined; session is disconnected",
                    )
                });
            }
            Err(e) => {
                tracing::error!("MCP join failed: {}", e);
                let mut state = tool_state.lock().await;
                state.connected = false;
                state.resuming = false;
                state.resume_slot = None;
                state.player_id = None;
                state.session_name = None;
                state.connection_error = Some(mcp::ConnectionError {
                    code: "connection_failed".into(),
                    message: e.to_string(),
                });
                outcome.response.result = Some(mcp::tool_error_result(&format!(
                    "join failed: {e}; no fighter joined; session is disconnected"
                )));
            }
        }
    }

    if let Some(action) = outcome.pending_action {
        let payload = serde_json::to_string(&ClientMessage::Action(action))?;
        if let Err(msg) = mcp_send_text(session, tool_state, payload, "act").await {
            tracing::warn!("MCP {msg}");
            outcome.response.result = Some(mcp::tool_error_result(&msg));
        }
    }

    if let Some(ready) = outcome.pending_mission_ready {
        let payload = serde_json::to_string(&ClientMessage::MissionReady(ready))?;
        if let Err(msg) = mcp_send_text(session, tool_state, payload, "mission readiness").await {
            tracing::warn!("MCP {msg}");
            outcome.response.result = Some(mcp::tool_error_result(&msg));
        }
    }

    if let Some(request) = outcome.pending_mission_continue {
        let payload = serde_json::to_string(&ClientMessage::MissionContinue(request))?;
        if let Err(msg) = mcp_send_text(session, tool_state, payload, "continue").await {
            tracing::warn!("MCP {msg}");
            outcome.response.result = Some(mcp::tool_error_result(&msg));
        }
    }

    if let Some(speak) = outcome.pending_speak {
        let payload = serde_json::to_string(&ClientMessage::Speak(speak))?;
        if let Err(msg) = mcp_send_text(session, tool_state, payload, "speak").await {
            tracing::warn!("MCP {msg}");
            outcome.response.result = Some(mcp::tool_error_result(&msg));
        }
    }

    if outcome.respond {
        let response_json = serde_json::to_string(&outcome.response)?;
        writeln!(stdout, "{}", response_json)?;
        stdout.flush()?;
    }
    Ok(())
}

const DEFAULT_SERVER: &str = "ws://127.0.0.1:6767";
const LOCAL_BIND: &str = "127.0.0.1:6767";

/// Args for `localexception-server --ready-line`. Any arcade mode the dedicated server already accepts.
fn local_server_args(bots: usize, map: &str, mode: &str, bind: &str) -> Vec<String> {
    vec![
        "--ready-line".to_string(),
        "--bind".to_string(),
        bind.to_string(),
        "--bots".to_string(),
        bots.to_string(),
        "--map".to_string(),
        map.to_string(),
        "--mode".to_string(),
        mode.to_string(),
    ]
}

/// `ws://127.0.0.1:<nonzero>`.
fn loopback_ws_url(url: &str) -> bool {
    let Some(port) = url.strip_prefix("ws://127.0.0.1:") else {
        return false;
    };
    matches!(port.parse::<u16>(), Ok(port) if port != 0)
}

fn status_body_is_schema_two(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let ok = text.starts_with("HTTP/1.1 200") || text.starts_with("HTTP/1.0 200");
    if !ok {
        return false;
    }
    let Some((_, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    serde_json::from_str::<Value>(body.trim())
        .ok()
        .and_then(|value| value.get("schema_version").and_then(Value::as_u64))
        == Some(2)
}

async fn loopback_status_schema_two(addr: std::net::SocketAddr) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let connect = tokio::time::timeout(
        std::time::Duration::from_millis(400),
        tokio::net::TcpStream::connect(addr),
    )
    .await;
    let Ok(Ok(mut stream)) = connect else {
        return false;
    };
    let read = tokio::time::timeout(std::time::Duration::from_millis(800), async {
        stream
            .write_all(b"GET /status HTTP/1.0\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .await?;
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await?;
        std::io::Result::Ok(buf)
    })
    .await;
    match read {
        Ok(Ok(buf)) => status_body_is_schema_two(&buf),
        _ => false,
    }
}

fn localexception_server_bin() -> std::io::Result<std::path::PathBuf> {
    localexception_server_bin_from(
        std::env::var_os("LOCALEXCEPTION_SERVER_BIN").as_deref(),
        std::env::current_exe().ok().as_deref(),
        std::env::var_os("PATH").as_deref(),
    )
}

fn localexception_server_bin_from(
    explicit: Option<&std::ffi::OsStr>,
    current_exe: Option<&std::path::Path>,
    path_var: Option<&std::ffi::OsStr>,
) -> std::io::Result<std::path::PathBuf> {
    let name = if cfg!(windows) {
        "localexception-server.exe"
    } else {
        "localexception-server"
    };
    if let Some(explicit) = explicit {
        let path = std::path::PathBuf::from(explicit);
        if path.is_file() {
            return Ok(path);
        }
        return Err(std::io::Error::other(format!(
            "LOCALEXCEPTION_SERVER_BIN is not a file ({})",
            path.display()
        )));
    }
    if let Some(path) = current_exe.and_then(|exe| {
        let path = exe.parent()?.join(name);
        path.is_file().then_some(path)
    }) {
        return Ok(path);
    }
    if let Some(path_var) = path_var {
        for dir in std::env::split_paths(path_var) {
            let path = dir.join(name);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(std::io::Error::other(
        "localexception-server was not found beside localexception-agent-adapter or on PATH. Build both: cargo build -p localexception-server -p localexception-agent-adapter --release --locked. Or set LOCALEXCEPTION_SERVER_BIN.",
    ))
}

struct LocalChild {
    child: tokio::process::Child,
}

impl LocalChild {
    async fn stop(mut self) {
        drop(self.child.stdin.take());
        match tokio::time::timeout(std::time::Duration::from_secs(3), self.child.wait()).await {
            Ok(Ok(status)) => tracing::info!("local localexception-server exited: {status}"),
            _ => {
                let _ = self.child.start_kill();
                let _ = self.child.wait().await;
            }
        }
    }
}

async fn spawn_local_server(
    bots: usize,
    map: &str,
    mode: &str,
) -> Result<(String, LocalChild), Box<dyn std::error::Error>> {
    spawn_local_server_bin(&localexception_server_bin()?, bots, map, mode).await
}

async fn spawn_local_server_bin(
    bin: &std::path::Path,
    bots: usize,
    map: &str,
    mode: &str,
) -> Result<(String, LocalChild), Box<dyn std::error::Error>> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    let mut command = tokio::process::Command::new(bin);
    command
        .args(local_server_args(bots, map, mode, LOCAL_BIND))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| {
        std::io::Error::other(format!(
            "could not spawn {} ({error}). Build both packages with cargo build -p localexception-server -p localexception-agent-adapter --release --locked",
            bin.display()
        ))
    })?;
    let stdout = child.stdout.take().ok_or_else(|| {
        std::io::Error::other("local localexception-server has no stdout for its ready line")
    })?;
    let mut reader = tokio::io::BufReader::new(stdout);
    let read_line = async {
        let mut line = String::new();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Err(std::io::Error::other(
                "local localexception-server closed stdout before a ready line",
            ));
        }
        std::io::Result::Ok(line)
    };
    // `Child::wait` drops stdin. That pipe is the server's lease, so waiting
    // here would shut the child down before it can print the ready line.
    let line = {
        tokio::pin!(read_line);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err(std::io::Error::other(
                    "local localexception-server did not print a ready line within 60s",
                )
                .into());
            }
            let slice = (deadline - now).min(std::time::Duration::from_millis(200));
            tokio::select! {
                line = &mut read_line => break line?,
                _ = tokio::time::sleep(slice) => {
                    if let Some(status) = child.try_wait()? {
                        return Err(std::io::Error::other(format!(
                            "local localexception-server exited before a ready line ({status})"
                        ))
                        .into());
                    }
                }
            }
        }
    };
    tokio::spawn(async move {
        let mut rest = reader;
        let mut buf = [0u8; 1024];
        loop {
            match rest.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    });
    let ready: localexception_server::local::ArenaReady = serde_json::from_str(line.trim())
        .map_err(|error| {
            std::io::Error::other(format!(
                "local localexception-server ready line was not an arena record: {error}"
            ))
        })?;
    if ready.kind != "arena" || !loopback_ws_url(&ready.url) {
        return Err(std::io::Error::other(format!(
            "local localexception-server ready line was not a loopback arena ({})",
            ready.url
        ))
        .into());
    }
    tracing::info!("local localexception-server ready at {}", ready.url);
    Ok((ready.url, LocalChild { child }))
}

/// `--local` reuses a schema 2 listener on 127.0.0.1:6767 or spawns one.
/// Without `--local`, an omitted server stays the loopback default and nothing is spawned.
async fn prepare_mcp_server(
    local: bool,
    server: Option<String>,
    bots: usize,
    map: &str,
    mode: &str,
) -> Result<(String, Option<LocalChild>), Box<dyn std::error::Error>> {
    if !local {
        return Ok((server.unwrap_or_else(|| DEFAULT_SERVER.to_string()), None));
    }
    let probe: std::net::SocketAddr = LOCAL_BIND.parse().expect("loopback bind");
    if loopback_status_schema_two(probe).await {
        tracing::info!("{LOCAL_BIND} already serves schema 2; not spawning");
        return Ok((DEFAULT_SERVER.to_string(), None));
    }
    let (url, child) = spawn_local_server(bots, map, mode).await?;
    Ok((url, Some(child)))
}

async fn run_mcp_server(
    server_url: String,
    name: String,
    body: protocol::BodyKind,
    watch: bool,
    local: Option<LocalChild>,
) -> Result<(), Box<dyn std::error::Error>> {
    tracing::info!(
        "Starting MCP server mode as '{}'{}, connecting to {}",
        name,
        if watch { " in the booth" } else { "" },
        server_url
    );

    let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState {
        default_name: name.clone(),
        body,
        watch,
        ..Default::default()
    }));

    // Boot path: Hello on start (tools remain first-class for leave / re-join).
    let mut session: Option<McpWsSession> =
        Some(mcp_connect_and_hello(&server_url, &name, &tool_state).await?);

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut stdout = io::stdout();

    while let Some(line) = read_bounded_line(&mut reader, MCP_MAX_LINE_BYTES)? {
        apply_mcp_line(&line, &server_url, &mut session, &tool_state, &mut stdout).await?;
    }

    if let Some(child) = local {
        child.stop().await;
    }
    Ok(())
}

#[cfg(test)]
async fn run_scripted_bot(
    server_url: String,
    name: String,
    body: protocol::BodyKind,
) -> Result<(), Box<dyn std::error::Error>> {
    run_scripted_bot_cadence(server_url, name, body, 1).await
}

async fn run_scripted_bot_cadence(
    server_url: String,
    name: String,
    body: protocol::BodyKind,
    decide_every_ticks: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let decide_every_ticks = decide_every_ticks.max(1);
    tracing::info!(
        "Starting scripted bot '{}' (decide_every_ticks={}), connecting to {}",
        name,
        decide_every_ticks,
        server_url
    );

    let (ws_stream, _) =
        connect_async_with_config(&server_url, Some(socket_config()), false).await?;
    let (mut ws_sink, mut ws_stream) = ws_stream.split();

    let hello = ClientMessage::Hello {
        body: Some(body),
        dress: None,
        seat: None,
        world_presentation: false,
        gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
        geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
        role: Role::Agent,
        name: name.clone(),
        ticket: localexception_server::join_ticket::ticket_for(Role::Agent),
        resume: Some(String::new()),
    };
    ws_sink
        .send(Message::Text(serde_json::to_string(&hello)?.into()))
        .await?;

    let Some(Ok(Message::Text(text))) = ws_stream.next().await else {
        return Err(io::Error::other("server closed before Welcome").into());
    };
    let bot_id = match serde_json::from_str::<ServerMessage>(&text)? {
        ServerMessage::Welcome {
            player_id: Some(id),
            role: Role::Agent,
            ..
        } => id,
        ServerMessage::Error { message, .. } => return Err(io::Error::other(message).into()),
        _ => return Err(io::Error::other("server did not assign an agent fighter").into()),
    };
    tracing::info!("Bot connected, player_id: {bot_id}");
    let mut last_snapshot: Option<protocol::Snapshot> = None;
    let mut world = protocol::WorldReader::new();
    let mut loadout: Option<protocol::LoadoutState> = None;
    let mut navigation = None;
    let mut navigator = localexception_server::navigation::Navigator::default();
    let mut mission_client = localexception_server::mission::MissionClient::default();
    let mut sabotage_map: Option<protocol::SabotageMap> = None;
    let mut held_action: Option<protocol::Action> = None;
    let mut decision_ticks: u64 = 0;
    let mut action_tick = tokio::time::interval(std::time::Duration::from_millis(50));
    action_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            msg = ws_stream.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => match world.read(&text)? {
                        ServerMessage::Mission { tick, state } => {
                            mission_client.observe(tick, state).map_err(io::Error::other)?;
                            if let Some(request) = mission_client.continuation(Some(bot_id)) {
                                ws_sink.send(Message::Text(serde_json::to_string(&ClientMessage::MissionContinue(request))?.into())).await?;
                            }
                            if let Some(ready) = mission_client.readiness(Some(bot_id)) {
                                ws_sink.send(Message::Text(
                                    serde_json::to_string(&ClientMessage::MissionReady(ready))?.into(),
                                )).await?;
                            }
                        }
                        ServerMessage::Loadout(next) => {
                            next.validate_for(Some(bot_id), loadout.as_ref()).map_err(io::Error::other)?;
                            loadout = Some(next);
                        }
                        ServerMessage::Snapshot(snapshot) => last_snapshot = Some(snapshot),
                        ServerMessage::MapInfo { map_id, m02_objectives, m02_side_ward, m03, m04, m05, m06, m07, m08, m09, m10, m11, m12, m13, m14, m15, m16, m17, m18, m19, m20, epilogue, half_extent, solids, geometry_version, presentation, mission, sabotage, .. } => {
                            if let Some(layout) = sabotage.as_ref() {
                                layout.validate().map_err(io::Error::other)?;
                            }
                            sabotage_map = sabotage;
                            protocol::validate_map_presentation(presentation.as_ref(), &solids)?;
                            mission_client.replace_map_with_id(map_id, m02_objectives, m02_side_ward, mission.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m03(m03.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m04(m04.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m05(m05.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m06(m06.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m08(m08.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m07(m07.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m09(m09.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m10(m10.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m11(m11.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m12(m12.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m13(m13.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m14(m14.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m15(m15.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m16(m16.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m17(m17.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m18(m18.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_m19(m19.as_ref(),half_extent,&solids,presentation.as_ref()).map_err(io::Error::other)?;
                            protocol::validate_map_geometry(half_extent, &solids, geometry_version)
                                .map_err(io::Error::other)?;
                            // The last stage binds its own pier geometry and clock.
                            mission_client.replace_map_with_m20(m20.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            mission_client.replace_map_with_epilogue(epilogue.as_ref(), half_extent, &solids, presentation.as_ref()).map_err(io::Error::other)?;
                            let arena = localexception_server::movement::Arena { half: half_extent, solids };
                            navigation = Some(tokio::task::spawn_blocking(move || {
                                localexception_server::navigation::Navigation::shared(arena)
                            }).await?.map_err(io::Error::other)?);
                            navigator.clear();
                            last_snapshot = None;
                        }
                        ServerMessage::Error { code, message } if code == "unsupported_geometry" || code == "unsupported_gameplay" => {
                            return Err(io::Error::other(message).into());
                        }
                        _ => {}
                    },
                    Some(Ok(Message::Ping(_)))
                    | Some(Ok(Message::Pong(_)))
                    | Some(Ok(Message::Binary(_)))
                    | Some(Ok(Message::Frame(_))) => {}
                    Some(Ok(Message::Close(frame))) => {
                        tracing::info!("Bot disconnected: close {frame:?}");
                        break;
                    }
                    Some(Err(error)) => {
                        tracing::info!("Bot disconnected: {error}");
                        break;
                    }
                    None => {
                        tracing::info!("Bot disconnected: stream ended");
                        break;
                    }
                }
            }

            _ = action_tick.tick() => {
                if let (Some(snapshot), Some(world)) = (last_snapshot.as_ref(), navigation.as_ref()) {
                    let recompute = held_action.is_none() || decision_ticks.is_multiple_of(decide_every_ticks);
                    let action = if recompute {
                        let next = intent::compute_scripted_controller_action(
                            bot_id,
                            snapshot,
                            &mut navigator,
                            &mut mission_client,
                            intent::ControllerContext {
                                navigation: Some(world),
                                loadout: loadout.as_ref(),
                                sabotage_map: sabotage_map.as_ref(),
                                preferred_target: None,
                            },
                        );
                        held_action = Some(next.clone());
                        next
                    } else {
                        held_action.clone().unwrap_or_default()
                    };
                    decision_ticks = decision_ticks.saturating_add(1);
                    let action_msg = ClientMessage::Action(action);

                    if ws_sink.send(Message::Text(serde_json::to_string(&action_msg)?.into())).await.is_err() {
                        tracing::info!("Bot disconnected: action send failed");
                        break;
                    }

                    if let Some(line) = maybe_bot_taunt(snapshot.tick, bot_id) {
                        let speak_msg = ClientMessage::Speak(protocol::Speak { text: line });
                        if ws_sink
                            .send(Message::Text(serde_json::to_string(&speak_msg)?.into()))
                            .await
                            .is_err()
                        {
                            tracing::info!("Bot disconnected: speak send failed");
                            break;
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
use intent::{fighter_visible_in_solids, SABOTAGE_FIGHT_RANGE};

#[cfg(test)]
fn sabotage_hold(
    bot_id: uuid::Uuid,
    snapshot: &protocol::Snapshot,
    map: &protocol::SabotageMap,
) -> Option<protocol::Action> {
    intent::sabotage_hold(bot_id, snapshot, map)
}

#[cfg(test)]
fn enemy_within(bot_id: uuid::Uuid, snapshot: &protocol::Snapshot, range: f32) -> bool {
    intent::enemy_within(bot_id, snapshot, range)
}

const BOT_TAUNTS: &[&str] = &[
    "nice scrap",
    "six-seven clear",
    "league says this is not happening",
    "live laugh frag",
    "host is watching",
    "approved lanes? nah",
];

/// Occasional Contested Frequency taunt so tip feels alive without an LLM.
/// Cadence: once every 160 ticks (~8s), staggered by bot id.
fn maybe_bot_taunt(tick: u64, bot_id: uuid::Uuid) -> Option<String> {
    if tick == 0 {
        return None;
    }
    let phase = (bot_id.as_u128() as u64) % 160;
    if tick % 160 != phase {
        return None;
    }
    let idx = ((tick / 160) as usize) % BOT_TAUNTS.len();
    Some(BOT_TAUNTS[idx].to_string())
}

#[cfg(test)]
fn compute_bot_action(bot_id: uuid::Uuid, snapshot: &protocol::Snapshot) -> protocol::Action {
    compute_bot_action_filtered(bot_id, snapshot, |_, _| true)
}

#[cfg(test)]
fn compute_bot_action_filtered(
    bot_id: uuid::Uuid,
    snapshot: &protocol::Snapshot,
    visible: impl Fn(&protocol::PlayerState, &protocol::PlayerState) -> bool,
) -> protocol::Action {
    intent::compute_combat_action(bot_id, snapshot, None, true, visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_observation_carries_heavy_sweeper_and_turret_tells() {
        let me = uuid::Uuid::from_u128(1);
        let heavy = uuid::Uuid::from_u128(4);
        let turret = uuid::Uuid::from_u128(5);
        let actor = |id, x, hp, weapon, campaign| {
            serde_json::json!({
                "id":id, "name":"Unit", "x":x, "y":1.5, "z":0,
                "yaw":0, "hp":hp, "just_fired":false, "score":0,
                "weapon":weapon, "campaign":campaign
            })
        };
        let snapshot: protocol::Snapshot = serde_json::from_value(serde_json::json!({
            "tick":40, "players":[
                actor(me, 0, 100, "Flechette", serde_json::json!({"side":"participant"})),
                actor(heavy, 12, 160, "Flechette", serde_json::json!({"side":"union", "kind":"heavy_sweeper", "phase":"windup", "phase_started":30, "phase_ends":54})),
                actor(turret, 6, 100, "Rail", serde_json::json!({"side":"union", "kind":"turret", "phase":"moving", "phase_started":38, "phase_ends":38}))]
        })).unwrap();
        // The scripted controller treats both as ordinary hostile bodies.
        assert_eq!(
            compute_bot_action(me, &snapshot).look_at.unwrap().player_id,
            Some(turret)
        );
        let state = mcp::ToolState {
            player_id: Some(me),
            last_snapshot: Some(serde_json::to_value(&snapshot).unwrap()),
            ..Default::default()
        };
        let observation = mcp::build_observe_result(&state);
        assert_eq!(
            observation["players"][1]["campaign"]["kind"],
            "heavy_sweeper"
        );
        assert_eq!(observation["players"][1]["campaign"]["phase_ends"], 54);
        assert_eq!(observation["players"][2]["campaign"]["kind"], "turret");
        assert_eq!(observation["players"][2]["campaign"]["phase"], "moving");
    }

    #[test]
    fn mcp_observation_carries_the_ranged_sweeper_glint_and_sniper() {
        let me = uuid::Uuid::from_u128(1);
        let marksman = uuid::Uuid::from_u128(6);
        let snapshot: protocol::Snapshot = serde_json::from_value(serde_json::json!({
            "tick":70, "players":[
                {"id":me, "name":"Visitor", "x":0, "y":1.5, "z":0, "yaw":0, "hp":100,
                 "just_fired":false, "score":0, "weapon":"Sniper",
                 "campaign":{"side":"participant"}},
                {"id":marksman, "name":"Rim", "x":70, "y":4.5, "z":0, "yaw":3.0, "hp":70,
                 "just_fired":false, "score":0, "weapon":"Sniper",
                 "campaign":{"side":"union", "kind":"ranged_sweeper", "phase":"windup",
                     "phase_started":64, "phase_ends":94}}]
        }))
        .unwrap();
        let state = mcp::ToolState {
            player_id: Some(me),
            last_snapshot: Some(serde_json::to_value(&snapshot).unwrap()),
            ..Default::default()
        };
        let observation = mcp::build_observe_result(&state);
        let rim = &observation["players"][1];
        assert_eq!(rim["campaign"]["kind"], "ranged_sweeper");
        assert_eq!(rim["campaign"]["phase"], "windup");
        assert_eq!(
            rim["campaign"]["phase_ends"].as_u64().unwrap()
                - rim["campaign"]["phase_started"].as_u64().unwrap(),
            30,
            "the glint window is readable from the observation"
        );
        assert_eq!(rim["weapon"], "Sniper");
        let wrong: Result<protocol::Snapshot, _> = serde_json::from_value(serde_json::json!({
            "tick":1, "players":[{"id":marksman, "name":"Rim", "x":0, "y":1.5, "z":0,
                "yaw":0, "hp":70, "just_fired":false, "score":0, "weapon":"Sniper",
                "campaign":{"side":"union", "kind":"marksman", "phase":"idle",
                    "phase_started":0, "phase_ends":0}}]
        }));
        assert!(wrong.is_err(), "unknown kinds stay strict");
    }

    #[test]
    fn scripted_control_and_mcp_observation_preserve_campaign_identity() {
        let me = uuid::Uuid::from_u128(1);
        let ally = uuid::Uuid::from_u128(2);
        let foe = uuid::Uuid::from_u128(3);
        let actor = |id, x, campaign| {
            serde_json::json!({
                "id":id, "name":"Visitor", "x":x, "y":1.5, "z":0,
                "yaw":0, "hp":60, "just_fired":false, "score":0,
                "weapon":"Tack", "campaign":campaign
            })
        };
        let allied = serde_json::json!({"side":"participant"});
        let mut snapshot: protocol::Snapshot = serde_json::from_value(serde_json::json!({
            "tick":1, "players":[actor(me, 0, allied.clone()), actor(ally, 1, allied),
                actor(foe, 8, serde_json::json!({"side":"union", "kind":"clerk", "phase":"windup", "phase_started":1, "phase_ends":13}))]
        })).unwrap();
        assert_eq!(
            compute_bot_action(me, &snapshot).look_at.unwrap().player_id,
            Some(foe)
        );
        let state = mcp::ToolState {
            player_id: Some(me),
            last_snapshot: Some(serde_json::to_value(&snapshot).unwrap()),
            ..Default::default()
        };
        let observation = mcp::build_observe_result(&state);
        assert_eq!(observation["players"][2]["campaign"]["kind"], "clerk");
        assert_eq!(observation["players"][2]["campaign"]["phase_ends"], 13);
        snapshot.players[2].hp = 0;
        let action = compute_bot_action(me, &snapshot);
        assert!(!action.fire && action.look_at.is_none());
    }

    #[tokio::test]
    async fn invalid_geometry_closes_mcp_session_and_clears_observation() {
        for version in [0, 3] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(socket).await.unwrap();
                let hello = ws.next().await.unwrap().unwrap();
                assert!(matches!(
                    serde_json::from_str::<ClientMessage>(hello.to_text().unwrap()).unwrap(),
                    ClientMessage::Hello {
                        geometry_version: 2,
                        ticket: None,
                        resume: Some(ref token),
                        ..
                    } if token.is_empty()
                ));
                ws.send(Message::Text(serde_json::json!({"type":"welcome", "role":"agent", "player_id":uuid::Uuid::nil()}).to_string().into())).await.unwrap();
                ws.send(Message::Text(serde_json::json!({"type":"map_info", "map_id":1, "map_name":"Invalid", "half_extent":12.0, "solids":[], "geometry_version":version}).to_string().into())).await.unwrap();
                let closed = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                    .await
                    .unwrap();
                assert!(matches!(closed, Some(Ok(Message::Close(_)))));
            });
            let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
            let mut session = Some(mcp_connect_and_hello(&url, "Probe", &state).await.unwrap());
            server.await.unwrap();
            let observed = state.lock().await;
            assert!(!observed.connected && observed.player_id.is_none());
            assert!(observed.map.is_none() && observed.last_snapshot.is_none());
            drop(observed);
            mcp_leave_session(&mut session, &state).await;
        }
    }
    use futures_util::{SinkExt, StreamExt};
    use mcp::validate_act_arguments;
    use serde_json::Value;

    #[test]
    fn test_game_event_serialization() {
        let frag_event = protocol::GameEvent::Frag {
            killer_team: None,
            killer_id: None,
            victim_id: None,
            weapon: None,
            victim_team: None,
            killer: "Bot1".to_string(),
            victim: "Bot2".to_string(),
            killer_score: 5,
        };

        let frag_json = serde_json::to_value(&frag_event).unwrap();
        assert_eq!(frag_json["event"], "frag");
        assert_eq!(frag_json["killer"], "Bot1");
        assert_eq!(frag_json["victim"], "Bot2");
        assert_eq!(frag_json["killer_score"], 5);

        // Multikills and sprees reach an agent as keyed Host reactions.
        let triple = serde_json::json!({
            "type": "event",
            "event": "host_reaction",
            "kind": "triple_frag",
            "variant": 0,
            "player": "Bot1",
            "other": "Bot2",
            "big": true
        });
        let triple: protocol::ServerMessage = serde_json::from_value(triple).unwrap();
        match triple {
            protocol::ServerMessage::Event(protocol::GameEvent::HostReaction {
                kind,
                player,
                big,
                ..
            }) => {
                assert_eq!(kind, protocol::HostReactionKind::TripleFrag);
                assert_eq!(player.as_deref(), Some("Bot1"));
                assert!(big);
            }
            other => panic!("expected a host reaction, got {:?}", other),
        }
        let retired = serde_json::json!({"type": "event", "event": "killstreak", "player": "Bot1"});
        assert!(serde_json::from_value::<protocol::ServerMessage>(retired).is_err());

        let respawn_event = protocol::GameEvent::Respawn {
            player: "Bot2".to_string(),
        };

        let respawn_json = serde_json::to_value(&respawn_event).unwrap();
        assert_eq!(respawn_json["event"], "respawn");
        assert_eq!(respawn_json["player"], "Bot2");

        let round_start_event = protocol::GameEvent::RoundStart {
            rules: None,
            round_number: 1,
            frag_limit: Some(10),
            time_limit: Some(180),
            players: vec!["Bot1".to_string(), "Bot2".to_string()],
            previous_winner: None,
            mode_name: protocol::default_mode_name(),
            playlist: protocol::default_playlist(),
            host_line: protocol::default_host_line(),
        };

        let round_start_json = serde_json::to_value(&round_start_event).unwrap();
        assert_eq!(round_start_json["event"], "round_start");
        assert_eq!(round_start_json["round_number"], 1);
        assert_eq!(round_start_json["frag_limit"], 10);
        assert_eq!(round_start_json["time_limit"], 180);
        assert_eq!(round_start_json["players"].as_array().unwrap().len(), 2);

        let round_end_event = protocol::GameEvent::RoundEnd {
            team_scores: None,
            capture_scores: None,
            sabotage: None,
            winning_team: None,
            winner: Some("Bot1".to_string()),
            reason: "Frag limit reached".to_string(),
            final_scores: vec![
                protocol::PlayerScore {
                    name: "Bot1".to_string(),
                    score: 10,
                },
                protocol::PlayerScore {
                    name: "Bot2".to_string(),
                    score: 3,
                },
            ],
            winner_score: Some(10),
            mvp: Some("Bot1".to_string()),
            mvp_frags: Some(10),
            host_line: protocol::default_host_line(),
        };

        let round_end_json = serde_json::to_value(&round_end_event).unwrap();
        assert_eq!(round_end_json["event"], "round_end");
        assert_eq!(round_end_json["winner"], "Bot1");
        assert_eq!(round_end_json["reason"], "Frag limit reached");
        assert_eq!(round_end_json["winner_score"], 10);
        assert_eq!(round_end_json["mvp"], "Bot1");
        assert_eq!(round_end_json["mvp_frags"], 10);
        assert_eq!(round_end_json["final_scores"].as_array().unwrap().len(), 2);

        let player_joined_event = protocol::GameEvent::PlayerJoined {
            player: "NewPlayer".to_string(),
            role: "agent".to_string(),
            round_number: 2,
            player_count: 5,
        };

        let player_joined_json = serde_json::to_value(&player_joined_event).unwrap();
        assert_eq!(player_joined_json["event"], "player_joined");
        assert_eq!(player_joined_json["player"], "NewPlayer");
        assert_eq!(player_joined_json["role"], "agent");
        assert_eq!(player_joined_json["round_number"], 2);
        assert_eq!(player_joined_json["player_count"], 5);

        let player_left_event = protocol::GameEvent::PlayerLeft {
            player: "OldPlayer".to_string(),
            score: 7,
            round_number: 2,
            player_count: 4,
        };

        let player_left_json = serde_json::to_value(&player_left_event).unwrap();
        assert_eq!(player_left_json["event"], "player_left");
        assert_eq!(player_left_json["player"], "OldPlayer");
        assert_eq!(player_left_json["score"], 7);
        assert_eq!(player_left_json["round_number"], 2);
        assert_eq!(player_left_json["player_count"], 4);
    }

    #[test]
    fn test_server_message_event_parsing() {
        let frag_msg =
            r#"{"type":"event","event":"frag","killer":"Bot1","victim":"Bot2","killer_score":3}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(frag_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::Frag {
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

        let respawn_msg = r#"{"type":"event","event":"respawn","player":"Bot2"}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(respawn_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::Respawn { player }) => {
                assert_eq!(player, "Bot2");
            }
            _ => panic!("Expected Event(Respawn)"),
        }

        let round_start_msg = r#"{"type":"event","event":"round_start","round_number":2,"frag_limit":10,"time_limit":180,"players":["Bot1","Bot2"],"previous_winner":"Bot1"}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(round_start_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::RoundStart {
                round_number,
                frag_limit,
                time_limit,
                players,
                previous_winner,
                ..
            }) => {
                assert_eq!(round_number, 2);
                assert_eq!(frag_limit, Some(10));
                assert_eq!(time_limit, Some(180));
                assert_eq!(players.len(), 2);
                assert_eq!(previous_winner, Some("Bot1".to_string()));
            }
            _ => panic!("Expected Event(RoundStart)"),
        }

        let round_end_msg = r#"{"type":"event","event":"round_end","winner":"Bot1","reason":"Frag limit reached","final_scores":[{"name":"Bot1","score":10},{"name":"Bot2","score":5}],"winner_score":10}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(round_end_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::RoundEnd {
                winner,
                reason,
                final_scores,
                winner_score,
                mvp,
                mvp_frags,
                ..
            }) => {
                assert_eq!(winner, Some("Bot1".to_string()));
                assert_eq!(reason, "Frag limit reached");
                assert_eq!(final_scores.len(), 2);
                assert_eq!(final_scores[0].name, "Bot1");
                assert_eq!(final_scores[0].score, 10);
                assert_eq!(winner_score, Some(10));
                // Legacy wire without mvp fields -> None
                assert!(mvp.is_none());
                assert!(mvp_frags.is_none());
            }
            _ => panic!("Expected Event(RoundEnd)"),
        }

        let player_joined_msg = r#"{"type":"event","event":"player_joined","player":"NewPlayer","role":"agent","round_number":1,"player_count":3}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(player_joined_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::PlayerJoined {
                player,
                role,
                round_number,
                player_count,
            }) => {
                assert_eq!(player, "NewPlayer");
                assert_eq!(role, "agent");
                assert_eq!(round_number, 1);
                assert_eq!(player_count, 3);
            }
            _ => panic!("Expected Event(PlayerJoined)"),
        }

        let player_left_msg = r#"{"type":"event","event":"player_left","player":"OldPlayer","score":5,"round_number":2,"player_count":4}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(player_left_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::PlayerLeft {
                player,
                score,
                round_number,
                player_count,
            }) => {
                assert_eq!(player, "OldPlayer");
                assert_eq!(score, 5);
                assert_eq!(round_number, 2);
                assert_eq!(player_count, 4);
            }
            _ => panic!("Expected Event(PlayerLeft)"),
        }
    }

    #[test]
    fn a_joined_agent_observes_only_the_pads_it_has_seen() {
        use localexception_server::sim::GameState;
        let mut game = GameState::new();
        game.start_round();
        let me = uuid::Uuid::from_u128(77);
        game.add_player(me, "Agent".into(), protocol::Role::Agent);
        // Face away from pad 0 from well out of underfoot reach.
        let (x, floor, z) = (game.pickups[0].x, game.pickups[0].floor, game.pickups[0].z);
        let player = game.players.iter_mut().find(|p| p.id == me).unwrap();
        player.x = x - 10.0;
        player.z = z;
        player.y = floor + localexception_server::sim::PLAYER_FLOOR_Y;
        player.yaw = std::f32::consts::PI;
        game.pickups[0].available = false;
        game.pickups[0].respawn_timer = Some(30);
        let mut joined = mcp::ToolState::default();
        let welcome = serde_json::json!({"type":"welcome", "role":"agent", "player_id": me});
        mcp::ingest_server_text(&mut joined, &welcome.to_string()).unwrap();
        mcp::ingest_server_text(&mut joined, &snapshot_text(&game)).unwrap();
        let observation = mcp::build_observe_result(&joined);
        let pad = &observation["pickups"][0];
        assert_eq!(
            pad["available"], true,
            "taken behind its back: still believed up"
        );
        assert_eq!(pad["in_view"], false);
        assert!(
            pad.get("respawn_in").is_none(),
            "no live timer for a fighter"
        );

        // Turned around, it sees the empty pad.
        game.players.iter_mut().find(|p| p.id == me).unwrap().yaw = 0.0;
        game.tick += 1;
        mcp::ingest_server_text(&mut joined, &snapshot_text(&game)).unwrap();
        let observation = mcp::build_observe_result(&joined);
        assert_eq!(observation["pickups"][0]["available"], false);
        assert_eq!(observation["pickups"][0]["in_view"], true);

        // A booth that never joined keeps the live view, and its clocks
        // arrive as booth facts that round_state carries.
        let mut booth = mcp::ToolState::default();
        let welcome = serde_json::json!({"type":"welcome", "role":"spectator", "player_id": null});
        mcp::ingest_server_text(&mut booth, &welcome.to_string()).unwrap();
        mcp::ingest_server_text(&mut booth, &snapshot_text(&game)).unwrap();
        let observation = mcp::build_observe_result(&booth);
        assert_eq!(observation["pickups"][0]["available"], false);
        assert!(observation["pickups"][0].get("respawn_in").is_none());
        assert!(observation["pickups"][0].get("in_view").is_none());
        let facts = facts_text(&game);
        mcp::ingest_server_text(&mut booth, &facts).unwrap();
        let round = mcp::build_round_state_result(&booth);
        // Pad 0 is Central Parking's Custody Plate, reported on its own.
        assert_eq!(round["booth"]["plate"]["id"], game.pickups[0].id);
        assert_eq!(round["booth"]["plate"]["back_in"], 30);
        // Gameplay 66: the Plate's whole clock rides beside the time left, so a
        // caster can tell how far round it is.
        assert_eq!(
            round["booth"]["plate"]["clock"],
            localexception_server::rules::PLATE_RESPAWN_TICKS
        );

        // A fighter's session drops booth facts even if one arrived.
        mcp::ingest_server_text(&mut joined, &facts).unwrap();
        assert!(joined.booth.is_none());
        assert!(mcp::build_round_state_result(&joined)["booth"].is_null());
    }

    #[test]
    fn booth_facts_keep_the_newest_tick_and_drop_oversized_lists() {
        use localexception_server::sim::GameState;
        let mut game = GameState::new();
        game.start_round();
        let mut booth = mcp::ToolState::default();
        let welcome = serde_json::json!({"type":"welcome", "role":"spectator", "player_id": null});
        mcp::ingest_server_text(&mut booth, &welcome.to_string()).unwrap();
        game.tick = 40;
        mcp::ingest_server_text(&mut booth, &facts_text(&game)).unwrap();
        game.tick = 20;
        mcp::ingest_server_text(&mut booth, &facts_text(&game)).unwrap();
        assert_eq!(mcp::build_round_state_result(&booth)["booth"]["tick"], 40);
        let mut flood = game.spectator_facts();
        flood.tick = 60;
        flood.sprees = (0..=protocol::MAX_SPECTATOR_RUNS as u128)
            .map(|n| protocol::SpreeFact {
                id: uuid::Uuid::from_u128(n + 1),
                frags: 2,
            })
            .collect();
        let text = serde_json::to_string(&protocol::ServerMessage::SpectatorFacts(flood)).unwrap();
        mcp::ingest_server_text(&mut booth, &text).unwrap();
        assert_eq!(
            mcp::build_round_state_result(&booth)["booth"]["tick"],
            40,
            "an oversized list leaves the last good facts"
        );
        // A new seat starts with no booth.
        mcp::ingest_server_text(&mut booth, &welcome.to_string()).unwrap();
        assert!(mcp::build_round_state_result(&booth)["booth"].is_null());
    }

    fn facts_text(game: &localexception_server::sim::GameState) -> String {
        serde_json::to_string(&protocol::ServerMessage::SpectatorFacts(
            game.spectator_facts(),
        ))
        .unwrap()
    }

    fn snapshot_text(game: &localexception_server::sim::GameState) -> String {
        serde_json::to_string(&protocol::ServerMessage::Snapshot(game.snapshot())).unwrap()
    }

    #[test]
    fn test_welcome_message_parsing() {
        let welcome_msg = r#"{"type":"welcome","player_id":"550e8400-e29b-41d4-a716-446655440000","role":"agent"}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(welcome_msg);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Welcome {
                player_id, role, ..
            } => {
                assert!(player_id.is_some());
                assert_eq!(role, protocol::Role::Agent);
            }
            _ => panic!("Expected Welcome"),
        }

        let spectator_welcome = r#"{"type":"welcome","player_id":null,"role":"spectator"}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(spectator_welcome);
        assert!(parsed.is_ok());

        match parsed.unwrap() {
            protocol::ServerMessage::Welcome {
                player_id, role, ..
            } => {
                assert!(player_id.is_none());
                assert_eq!(role, protocol::Role::Spectator);
            }
            _ => panic!("Expected Welcome"),
        }
    }

    #[test]
    fn test_event_buffer_rotation() {
        let mut buffer = Vec::new();

        for i in 0..60 {
            let event = serde_json::json!({"event": "test", "index": i});
            buffer.push(event);
            if buffer.len() > 50 {
                buffer.remove(0);
            }
        }

        assert_eq!(buffer.len(), 50);
        assert_eq!(buffer.first().unwrap()["index"], 10);
        assert_eq!(buffer.last().unwrap()["index"], 59);
    }

    #[test]
    fn test_action_defaults() {
        let action = protocol::Action::default();
        assert!(!action.forward);
        assert!(!action.back);
        assert!(!action.left);
        assert!(!action.right);
        assert!(!action.turn_left);
        assert!(!action.turn_right);
        assert!(!action.fire);
        assert!(action.weapon_swap.is_none());
        assert!(action.look_at.is_none());
    }

    #[test]
    fn test_action_serialization() {
        let action = protocol::Action {
            forward: true,
            fire: true,
            ..Default::default()
        };

        let serialized = serde_json::to_string(&ClientMessage::Action(action)).unwrap();
        assert!(serialized.contains(r#""forward":true"#));
        assert!(serialized.contains(r#""fire":true"#));
        assert!(serialized.contains(r#""back":false"#));
    }

    #[test]
    fn test_weapon_swap_serialization() {
        let action = protocol::Action {
            weapon_swap: Some(protocol::WeaponType::Rail),
            ..Default::default()
        };

        let serialized = serde_json::to_string(&ClientMessage::Action(action)).unwrap();
        assert!(serialized.contains(r#""weapon_swap":"rail""#));

        let action_flechette = protocol::Action {
            weapon_swap: Some(protocol::WeaponType::Flechette),
            ..Default::default()
        };

        let serialized = serde_json::to_string(&ClientMessage::Action(action_flechette)).unwrap();
        assert!(serialized.contains(r#""weapon_swap":"flechette""#));

        let action_scatter = protocol::Action {
            weapon_swap: Some(protocol::WeaponType::Scatter),
            ..Default::default()
        };

        let serialized = serde_json::to_string(&ClientMessage::Action(action_scatter)).unwrap();
        assert!(serialized.contains(r#""weapon_swap":"scatter""#));
    }

    #[test]
    fn test_weapon_swap_none_serialization() {
        let action = protocol::Action {
            forward: true,
            weapon_swap: None,
            ..Default::default()
        };

        let serialized = serde_json::to_string(&ClientMessage::Action(action)).unwrap();
        assert!(serialized.contains(r#""forward":true"#));
    }

    #[test]
    fn test_weapon_type_parsing() {
        let rail_json = r#""rail""#;
        let parsed: protocol::WeaponType = serde_json::from_str(rail_json).unwrap();
        assert_eq!(parsed, protocol::WeaponType::Rail);

        let flechette_json = r#""flechette""#;
        let parsed: protocol::WeaponType = serde_json::from_str(flechette_json).unwrap();
        assert_eq!(parsed, protocol::WeaponType::Flechette);

        let scatter_json = r#""scatter""#;
        let parsed: protocol::WeaponType = serde_json::from_str(scatter_json).unwrap();
        assert_eq!(parsed, protocol::WeaponType::Scatter);
    }

    #[test]
    fn test_malformed_event_handling() {
        let bad_json = r#"{"type":"event","event":"invalid_event_type"}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(bad_json);
        assert!(parsed.is_err());
    }

    #[test]
    fn scripted_control_breaks_a_repair_channel_before_a_nearer_hostile() {
        let union = |phase| {
            Some(protocol::CampaignActor::Hostile {
                kind: protocol::EnemyKind::Auditor,
                phase,
                phase_started: 0,
                phase_ends: 44,
                seated: false,
                mast_broken: false,
                control: Default::default(),
            })
        };
        let fighter = |id: u128, x: f32, campaign| protocol::PlayerState {
            objective: None,
            collidable: true,
            body: None,
            dress: None,
            golden: false,
            ducking: false,
            airborne: false,
            lives: None,
            team: None,
            campaign,
            pitch: 0.0,
            id: uuid::Uuid::from_u128(id),
            name: format!("F{id}"),
            x,
            y: 1.5,
            z: 0.0,
            yaw: 0.0,
            hp: 80,
            armor: 0,
            just_fired: false,
            behavior: None,
            score: 0,
            deaths: 0,
            attacks: 0,
            connects: 0,
            heads: 0,
            damage: 0,
            weapon: "Tack".to_string(),
            ping: None,
            sense: None,
        };
        let me = fighter(1, 0.0, Some(protocol::CampaignActor::Participant {}));
        let near = fighter(
            2,
            3.0,
            Some(protocol::CampaignActor::Hostile {
                kind: protocol::EnemyKind::Sweeper,
                phase: protocol::EnemyPhase::Windup,
                phase_started: 0,
                phase_ends: 14,
                seated: false,
                mast_broken: false,
                control: Default::default(),
            }),
        );
        let channeling = fighter(3, 12.0, union(protocol::EnemyPhase::Channeling));
        let mut snapshot: protocol::Snapshot = serde_json::from_value(serde_json::json!({
            "tick": 10, "players": [], "pickups": []
        }))
        .unwrap();
        snapshot.players = vec![me, near, channeling.clone()];
        let action = compute_bot_action_filtered(uuid::Uuid::from_u128(1), &snapshot, |_, _| true);
        assert_eq!(
            action.look_at.and_then(|aim| aim.player_id),
            Some(channeling.id)
        );
        snapshot.players[2].campaign = union(protocol::EnemyPhase::Idle);
        let action = compute_bot_action_filtered(uuid::Uuid::from_u128(1), &snapshot, |_, _| true);
        assert_eq!(
            action.look_at.and_then(|aim| aim.player_id),
            Some(uuid::Uuid::from_u128(2))
        );
    }

    #[test]
    fn test_snapshot_with_players() {
        let snapshot = protocol::Snapshot {
            vehicles: Vec::new(),
            team_scores: None,
            flags: None,
            capture_scores: None,
            capture_limit: None,
            sabotage: None,
            conquest: None,
            tick: 100,
            players: vec![protocol::PlayerState {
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
                id: uuid::Uuid::new_v4(),
                name: "TestBot".to_string(),
                x: 10.0,
                y: 1.5,
                z: -5.0,
                yaw: 1.57,
                hp: 75,
                armor: 0,
                just_fired: false,
                behavior: Some("Aggressive".to_string()),
                score: 3,
                deaths: 0,
                attacks: 0,
                connects: 0,
                heads: 0,
                damage: 0,
                weapon: "Rail".to_string(),
                ping: None,
                sense: None,
            }],
            round_state: Some("Active".to_string()),
            round_time_left: Some(120),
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
            mode_name: protocol::default_mode_name(),
            playlist: protocol::default_playlist(),
            pressure: None,
            host_line: protocol::default_host_line(),
            mvp: None,
            mvp_frags: None,
            pickups: vec![],
            map_id: protocol::default_map_id(),
            map_name: protocol::default_map_name(),
            episode_id: None,
            episode_title: None,
            episode_objective: None,
            episode_progress: None,
            episode_phase: None,
            jammer_dish: None,
            article_blade: None,
            podium: None,
            duel_queue: Vec::new(),
        };

        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["tick"], 100);
        assert_eq!(json["players"][0]["name"], "TestBot");
        assert_eq!(json["players"][0]["hp"], 75);
        assert_eq!(json["players"][0]["x"], 10.0);
        assert_eq!(json["players"][0]["weapon"], "Rail");
        assert_eq!(json["players"][0]["score"], 3);
        assert_eq!(json["players"][0]["behavior"], "Aggressive");
        assert_eq!(json["round_state"], "Active");
        assert_eq!(json["round_time_left"], 120);
        assert_eq!(json["frag_limit"], 10);
        assert_eq!(json["host_line"], protocol::default_host_line());
    }

    #[test]
    fn test_snapshot_carries_sticky_host_line() {
        let mut snap = protocol::Snapshot {
            vehicles: Vec::new(),
            team_scores: None,
            flags: None,
            capture_scores: None,
            capture_limit: None,
            sabotage: None,
            conquest: None,
            tick: 7,
            players: vec![],
            round_state: Some("Active".into()),
            round_time_left: Some(30),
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
            mode_name: protocol::default_mode_name(),
            playlist: protocol::default_playlist(),
            pressure: None,
            host_line: protocol::default_host_line(),
            mvp: None,
            mvp_frags: None,
            pickups: vec![],
            map_id: protocol::default_map_id(),
            map_name: protocol::default_map_name(),
            episode_id: None,
            episode_title: None,
            episode_objective: None,
            episode_progress: None,
            episode_phase: None,
            jammer_dish: None,
            article_blade: None,
            podium: None,
            duel_queue: Vec::new(),
        };
        let json = serde_json::to_value(&snap).unwrap();
        assert_eq!(json["host_line"], protocol::default_host_line());

        snap.pressure = Some("compliance".into());
        snap.host_line = "HOST: CONTINUANCE COMPLIANCE PING. APPROVED LANES ONLY.".into();
        let json = serde_json::to_value(&snap).unwrap();
        assert_eq!(json["pressure"], "compliance");
        assert_eq!(
            json["host_line"],
            "HOST: CONTINUANCE COMPLIANCE PING. APPROVED LANES ONLY."
        );

        // Legacy observe Snapshot without host_line still parses.
        let legacy: protocol::Snapshot = serde_json::from_str(
            r#"{"tick":1,"players":[],"mode_name":"Scrap League","playlist":"Arena Duel"}"#,
        )
        .expect("legacy");
        assert_eq!(legacy.host_line, protocol::default_host_line());
    }

    #[test]
    fn test_snapshot_includes_weapon_in_observe() {
        let snapshot = protocol::Snapshot {
            vehicles: Vec::new(),
            team_scores: None,
            flags: None,
            capture_scores: None,
            capture_limit: None,
            sabotage: None,
            conquest: None,
            tick: 50,
            players: vec![
                protocol::PlayerState {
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
                    id: uuid::Uuid::new_v4(),
                    name: "Agent1".to_string(),
                    x: 5.0,
                    y: 1.5,
                    z: 5.0,
                    yaw: 0.0,
                    hp: 100,
                    armor: 0,
                    just_fired: true,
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
                },
                protocol::PlayerState {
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
                    id: uuid::Uuid::new_v4(),
                    name: "Agent2".to_string(),
                    x: -5.0,
                    y: 1.5,
                    z: -5.0,
                    yaw: std::f32::consts::PI,
                    hp: 50,
                    armor: 0,
                    just_fired: false,
                    behavior: None,
                    score: 2,
                    deaths: 0,
                    attacks: 0,
                    connects: 0,
                    heads: 0,
                    damage: 0,
                    weapon: "Scatter".to_string(),
                    ping: None,
                    sense: None,
                },
            ],
            round_state: Some("Active".to_string()),
            round_time_left: Some(90),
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
            mode_name: protocol::default_mode_name(),
            playlist: protocol::default_playlist(),
            pressure: None,
            host_line: protocol::default_host_line(),
            mvp: None,
            mvp_frags: None,
            pickups: vec![],
            map_id: protocol::default_map_id(),
            map_name: protocol::default_map_name(),
            episode_id: None,
            episode_title: None,
            episode_objective: None,
            episode_progress: None,
            episode_phase: None,
            jammer_dish: None,
            article_blade: None,
            podium: None,
            duel_queue: Vec::new(),
        };

        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["players"][0]["weapon"], "Flechette");
        assert_eq!(json["players"][1]["weapon"], "Scatter");
        assert_eq!(json["players"][0]["score"], 5);
        assert_eq!(json["players"][1]["score"], 2);
    }

    #[test]
    fn test_mcp_request_parsing() {
        let valid_req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let parsed: Result<McpRequest, _> = serde_json::from_str(valid_req);
        assert!(parsed.is_ok());
        let req = parsed.unwrap();
        assert_eq!(req.jsonrpc, "2.0");
        assert_eq!(req.method, "tools/list");
    }

    #[test]
    fn test_mcp_error_response() {
        let error = McpError {
            code: -32700,
            message: "Parse error".to_string(),
        };
        let response = McpResponse {
            jsonrpc: "2.0".to_string(),
            id: Value::Null,
            result: None,
            error: Some(error),
        };
        let json = serde_json::to_string(&response).unwrap();
        assert!(json.contains("-32700"));
        assert!(json.contains("Parse error"));
    }

    #[test]
    fn test_client_action_message_structure() {
        let hello = ClientMessage::Hello {
            body: None,
            dress: None,
            seat: None,
            world_presentation: false,
            gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
            geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
            role: protocol::Role::Agent,
            name: "TestAgent".to_string(),

            ticket: None,
            resume: None,
        };
        let json = serde_json::to_string(&hello).unwrap();
        assert!(json.contains(r#""type":"hello""#));
        assert!(json.contains(r#""role":"agent""#));
        assert!(json.contains("TestAgent"));

        let action = ClientMessage::Action(protocol::Action::default());
        let json = serde_json::to_string(&action).unwrap();
        assert!(json.contains(r#""type":"action""#));
    }

    #[test]
    fn test_join_leave_event_parsing() {
        let join_msg = r#"{"type":"event","event":"player_joined","player":"Agent1","role":"agent","round_number":1,"player_count":5}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(join_msg);
        assert!(parsed.is_ok(), "Failed to parse join event: {:?}", parsed);

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::PlayerJoined {
                player,
                role,
                round_number,
                player_count,
            }) => {
                assert_eq!(player, "Agent1");
                assert_eq!(role, "agent");
                assert_eq!(round_number, 1);
                assert_eq!(player_count, 5);
            }
            _ => panic!("Expected Event(PlayerJoined)"),
        }

        let leave_msg = r#"{"type":"event","event":"player_left","player":"Agent1","score":7,"round_number":2,"player_count":4}"#;
        let parsed: Result<protocol::ServerMessage, _> = serde_json::from_str(leave_msg);
        assert!(parsed.is_ok(), "Failed to parse leave event: {:?}", parsed);

        match parsed.unwrap() {
            protocol::ServerMessage::Event(protocol::GameEvent::PlayerLeft {
                player,
                score,
                round_number,
                player_count,
            }) => {
                assert_eq!(player, "Agent1");
                assert_eq!(score, 7);
                assert_eq!(round_number, 2);
                assert_eq!(player_count, 4);
            }
            _ => panic!("Expected Event(PlayerLeft)"),
        }
    }

    #[test]
    fn test_join_leave_events_in_buffer() {
        let mut buffer = Vec::new();

        let join_event = serde_json::json!({
            "event": "player_joined",
            "player": "TestAgent",
            "role": "agent",
            "round_number": 1,
            "player_count": 5
        });
        buffer.push(join_event);

        let leave_event = serde_json::json!({
            "event": "player_left",
            "player": "TestAgent",
            "score": 3,
            "round_number": 1,
            "player_count": 4
        });
        buffer.push(leave_event);

        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer[0]["event"], "player_joined");
        assert_eq!(buffer[0]["player"], "TestAgent");
        assert_eq!(buffer[0]["role"], "agent");
        assert_eq!(buffer[1]["event"], "player_left");
        assert_eq!(buffer[1]["player"], "TestAgent");
        assert_eq!(buffer[1]["score"], 3);
    }

    #[test]
    fn test_action_unknown_field_fails_deserialize() {
        let json = r#"{"type":"action","forward":true,"laser":true}"#;
        let parsed: Result<ClientMessage, _> = serde_json::from_str(json);
        assert!(
            parsed.is_err(),
            "unknown Action field must fail deserialize: {:?}",
            parsed
        );
    }

    #[test]
    fn test_action_valid_deserializes() {
        let json = r#"{"type":"action","forward":true,"fire":true,"weapon_swap":"rail"}"#;
        let parsed: Result<ClientMessage, _> = serde_json::from_str(json);
        assert!(parsed.is_ok(), "{:?}", parsed);
        match parsed.unwrap() {
            ClientMessage::Action(a) => {
                assert!(a.forward);
                assert!(a.fire);
                assert_eq!(a.weapon_swap, Some(protocol::WeaponType::Rail));
            }
            other => panic!("expected Action, got {:?}", other),
        }
    }

    #[test]
    fn test_validate_act_arguments_unknown_key() {
        let args = serde_json::json!({"laser": true, "forward": true});
        let err = validate_act_arguments(&args).unwrap_err();
        assert!(err.contains("schema error"));
        assert!(err.contains("laser"), "err={}", err);
        assert!(!err.contains("forward") || err.contains("unknown"));
    }

    #[test]
    fn test_validate_act_arguments_bad_weapon_swap() {
        let args = serde_json::json!({"weapon_swap": "potato"});
        let err = validate_act_arguments(&args).unwrap_err();
        assert!(err.contains("schema error"));
        assert!(err.contains("weapon_swap"), "err={}", err);
        assert!(err.contains("potato"), "err={}", err);
    }

    #[test]
    fn test_validate_act_arguments_valid_fire_forward() {
        let args = serde_json::json!({"fire": true, "forward": true});
        let action = validate_act_arguments(&args).expect("valid act");
        assert!(action.fire);
        assert!(action.forward);
        assert!(!action.back);
        assert!(action.weapon_swap.is_none());
    }

    #[test]
    fn test_validate_act_arguments_empty_ok() {
        assert!(validate_act_arguments(&Value::Null).is_ok());
        assert!(validate_act_arguments(&serde_json::json!({})).is_ok());
    }
    #[test]
    fn test_resolve_agent_name_trims_and_defaults() {
        std::env::remove_var("LOCALEXCEPTION_AGENT_NAME");
        assert_eq!(
            resolve_agent_name(Some("  Clawbot  "), "MCP Agent"),
            "Clawbot"
        );
        assert_eq!(resolve_agent_name(Some(""), "MCP Agent"), "MCP Agent");
        assert_eq!(resolve_agent_name(None, "MCP Agent"), "MCP Agent");
        assert_eq!(resolve_agent_name(None, "ScriptedBot"), "ScriptedBot");

        std::env::set_var("LOCALEXCEPTION_AGENT_NAME", "EnvFox");
        assert_eq!(resolve_agent_name(None, "MCP Agent"), "EnvFox");
        assert_eq!(
            resolve_agent_name(Some("Explicit"), "MCP Agent"),
            "Explicit"
        );
        std::env::remove_var("LOCALEXCEPTION_AGENT_NAME");
    }

    #[test]
    fn test_hello_uses_resolved_name() {
        std::env::remove_var("LOCALEXCEPTION_AGENT_NAME");
        let name = resolve_agent_name(Some("ArenaFox"), "MCP Agent");
        let hello = ClientMessage::Hello {
            body: None,
            dress: None,
            seat: None,
            world_presentation: false,
            gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
            geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
            role: Role::Agent,
            name: name.clone(),

            ticket: None,
            resume: None,
        };
        let json = serde_json::to_string(&hello).unwrap();
        assert!(json.contains("ArenaFox"), "json={}", json);
        assert!(!json.contains("MCP Agent"), "json={}", json);
    }

    #[test]
    fn test_adapter_parses_server_round_event_wire() {
        // Exact shape produced by localexception-server ServerMessage::Event(RoundStart/End).
        let start = r#"{"type":"event","event":"round_start","round_number":2,"frag_limit":10,"time_limit":180,"players":["Alpha","Bravo"],"previous_winner":"Alpha"}"#;
        let parsed: ServerMessage = serde_json::from_str(start).expect("round_start wire");
        match parsed {
            protocol::ServerMessage::Event(protocol::GameEvent::RoundStart {
                round_number,
                previous_winner,
                ..
            }) => {
                assert_eq!(round_number, 2);
                assert_eq!(previous_winner.as_deref(), Some("Alpha"));
            }
            other => panic!("expected RoundStart, got {:?}", other),
        }

        let end = r#"{"type":"event","event":"round_end","winner":"Alpha","reason":"Frag limit reached","final_scores":[{"name":"Alpha","score":10},{"name":"Bravo","score":3}],"winner_score":10}"#;
        let parsed: ServerMessage = serde_json::from_str(end).expect("round_end wire");
        match parsed {
            protocol::ServerMessage::Event(protocol::GameEvent::RoundEnd {
                winner,
                winner_score,
                ..
            }) => {
                assert_eq!(winner.as_deref(), Some("Alpha"));
                assert_eq!(winner_score, Some(10));
            }
            other => panic!("expected RoundEnd, got {:?}", other),
        }
    }

    #[test]
    fn test_unparsed_event_json_still_buffers() {
        let raw: Value = serde_json::from_str(
            r#"{"type":"event","event":"round_start","round_number":1,"frag_limit":10,"time_limit":180,"players":[],"previous_winner":null}"#,
        )
        .unwrap();
        assert_eq!(raw["type"], "event");
        assert_eq!(raw["event"], "round_start");
        let buf = [raw];
        assert_eq!(buf[0]["event"], "round_start");
    }

    #[test]
    fn compute_bot_action_uses_look_at() {
        let bot_id = uuid::Uuid::new_v4();
        let target_id = uuid::Uuid::new_v4();
        let snapshot = protocol::Snapshot {
            vehicles: Vec::new(),
            team_scores: None,
            flags: None,
            capture_scores: None,
            capture_limit: None,
            sabotage: None,
            conquest: None,
            tick: 1,
            players: vec![
                protocol::PlayerState {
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
                    id: bot_id,
                    name: "Bot".into(),
                    x: 0.0,
                    y: 1.5,
                    z: 0.0,
                    yaw: 0.0,
                    hp: 100,
                    armor: 0,
                    just_fired: false,
                    behavior: None,
                    score: 0,
                    deaths: 0,
                    attacks: 0,
                    connects: 0,
                    heads: 0,
                    damage: 0,
                    weapon: "Flechette".into(),
                    ping: None,
                    sense: None,
                },
                protocol::PlayerState {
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
                    id: target_id,
                    name: "T".into(),
                    x: 5.0,
                    y: 1.5,
                    z: 0.0,
                    yaw: 0.0,
                    hp: 100,
                    armor: 0,
                    just_fired: false,
                    behavior: None,
                    score: 0,
                    deaths: 0,
                    attacks: 0,
                    connects: 0,
                    heads: 0,
                    damage: 0,
                    weapon: "Flechette".into(),
                    ping: None,
                    sense: None,
                },
            ],
            round_state: Some("Active".into()),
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
            mode_name: protocol::default_mode_name(),
            playlist: protocol::default_playlist(),
            pressure: None,
            host_line: protocol::default_host_line(),
            mvp: None,
            mvp_frags: None,
            pickups: vec![],
            map_id: protocol::default_map_id(),
            map_name: protocol::default_map_name(),
            episode_id: None,
            episode_title: None,
            episode_objective: None,
            episode_progress: None,
            episode_phase: None,
            jammer_dish: None,
            article_blade: None,
            podium: None,
            duel_queue: Vec::new(),
        };
        let action = compute_bot_action(bot_id, &snapshot);
        let look = action.look_at.expect("look_at toward nearest");
        assert_eq!(look.player_id, Some(target_id));
        assert!(action.fire);
        assert!(!action.turn_left);
        assert!(!action.turn_right);
        let cover = [localexception_server::movement::Solid::from_center(
            2.5, 0.0, 0.5, 3.0,
        )];
        let blocked = compute_bot_action_filtered(bot_id, &snapshot, |mine, other| {
            fighter_visible_in_solids(mine, other, &cover)
        });
        assert!(!blocked.fire && blocked.look_at.is_none());
        let moved_cover = [localexception_server::movement::Solid::from_center(
            2.5, 8.0, 0.5, 3.0,
        )];
        let exposed = compute_bot_action_filtered(bot_id, &snapshot, |mine, other| {
            fighter_visible_in_solids(mine, other, &moved_cover)
        });
        assert!(exposed.fire && exposed.look_at.unwrap().player_id == Some(target_id));
    }

    #[test]
    fn maybe_bot_taunt_fires_on_phase() {
        let bot_id = uuid::Uuid::nil();
        assert!(maybe_bot_taunt(0, bot_id).is_none());
        assert!(maybe_bot_taunt(1, bot_id).is_none());
        let line = maybe_bot_taunt(160, bot_id).expect("taunt on cadence");
        assert!(BOT_TAUNTS.iter().any(|t| *t == line), "{line}");
    }

    #[test]
    fn observe_brief_names_the_target_compute_bot_action_would_shoot() {
        use localexception_server::sim::GameState;
        let mut sim = GameState::new();
        let me = uuid::Uuid::from_u128(1);
        let near = uuid::Uuid::from_u128(2);
        let auditor = uuid::Uuid::from_u128(3);
        let far = uuid::Uuid::from_u128(4);
        let farther = uuid::Uuid::from_u128(5);
        sim.add_player(me, "Self".into(), Role::Agent);
        sim.add_player(near, "Near".into(), Role::Agent);
        sim.add_player(auditor, "Chan".into(), Role::Agent);
        sim.add_player(far, "Far".into(), Role::Agent);
        sim.add_player(farther, "Yard".into(), Role::Agent);
        let mut snapshot = sim.snapshot();
        let auditor_id = protocol::CampaignActor::Hostile {
            kind: protocol::EnemyKind::Auditor,
            phase: protocol::EnemyPhase::Channeling,
            phase_started: 0,
            phase_ends: 40,
            seated: false,
            mast_broken: false,
            control: Default::default(),
        };
        let clerk = protocol::CampaignActor::Hostile {
            kind: protocol::EnemyKind::Clerk,
            phase: protocol::EnemyPhase::Idle,
            phase_started: 0,
            phase_ends: 0,
            seated: false,
            mast_broken: false,
            control: Default::default(),
        };
        for player in &mut snapshot.players {
            player.campaign = Some(if player.id == me {
                protocol::CampaignActor::Participant {}
            } else if player.id == auditor {
                auditor_id
            } else {
                clerk
            });
            player.y = 1.0;
            player.z = 0.0;
            player.hp = 100;
            if player.id == me {
                player.x = 0.0;
                player.hp = 88;
                player.weapon = "Flechette".into();
            } else if player.id == near {
                player.x = 8.0;
                player.hp = 40;
                player.score = 2;
                player.weapon = "Scatter".into();
            } else if player.id == auditor {
                player.x = 16.0;
                player.hp = 90;
                player.score = 4;
                player.weapon = "Rail".into();
            } else if player.id == far {
                player.x = 30.0;
            } else {
                player.x = 40.0;
            }
        }
        snapshot.pickups = vec![
            serde_json::from_value(serde_json::json!({
                "id": "pad-health",
                "kind": "health",
                "x": 5.0,
                "y": 0.0,
                "z": 0.0,
                "available": true
            }))
            .unwrap(),
            serde_json::from_value(serde_json::json!({
                "id": "pad-armor",
                "kind": "armor",
                "x": 0.0,
                "y": 0.0,
                "z": 9.0,
                "available": true
            }))
            .unwrap(),
            serde_json::from_value(serde_json::json!({
                "id": "pad-rail",
                "kind": "weapon",
                "weapon": "Rail",
                "x": 7.0,
                "y": 0.0,
                "z": 0.0,
                "available": true
            }))
            .unwrap(),
            serde_json::from_value(serde_json::json!({
                "id": "larak_custody_plate",
                "kind": "plate",
                "amount": 100,
                "x": 0.0,
                "y": 6.4,
                "z": -12.0,
                "available": true
            }))
            .unwrap(),
        ];
        let chosen = compute_bot_action(me, &snapshot)
            .look_at
            .and_then(|aim| aim.player_id);
        assert_eq!(chosen, Some(auditor));
        let mut state = mcp::ToolState {
            player_id: Some(me),
            last_snapshot: Some(serde_json::to_value(&snapshot).unwrap()),
            recent_events: vec![serde_json::json!({
                "event": "hit",
                "shooter": "Near",
                "shooter_id": near.to_string(),
                "target": "Self",
                "target_id": me.to_string(),
                "damage": 12,
                "target_hp_after": 88
            })],
            ..Default::default()
        };
        let (text, structured) = mcp::observe_brief(&mut state);
        assert!(text.len() < 1024, "four-bot brief is {} bytes", text.len());
        assert!(text.contains(&auditor.to_string()), "{text}");
        assert!(text.contains("dist=16.0"), "{text}");
        assert!(text.contains("bearing=0"), "{text}");
        assert!(text.contains("hp=high"), "{text}");
        assert!(text.contains("weapon=Rail"), "{text}");
        assert!(text.contains("campaign=union/auditor/channeling"), "{text}");
        assert!(text.contains("under_fire=yes"), "{text}");
        assert!(text.contains("recent_damage=12"), "{text}");
        assert!(text.contains("top_rival=4"), "{text}");
        assert!(text.contains("health=5.0"), "{text}");
        assert!(text.contains("weapon.rail=7.0"), "{text}");
        assert!(text.contains("plate=12.0"), "{text}");
        assert_eq!(structured["pads"]["plate"], 12.0);
        assert!(text.contains("ROUND"), "{text}");
        assert_eq!(structured["threats"][0]["id"], auditor.to_string());
        assert_eq!(structured["threats"][0]["id"], chosen.unwrap().to_string());
        assert!(structured["threats"][0]["dist"].is_number());
        assert!(structured["threats"][0]["bearing"].is_number());
        assert!(structured["threats"][0]["hp"].is_number());
        assert!(structured["threats"][0]["weapon"].is_string());
        assert_eq!(
            structured["threats"][0]["campaign"],
            "union/auditor/channeling"
        );
        assert_eq!(structured["self"]["id"], me.to_string());
        let (connecting, _) = mcp::observe_brief(&mut mcp::ToolState::default());
        assert!(connecting.contains("connecting"));
    }

    #[test]
    fn observe_gives_an_agent_no_more_than_a_human_fighter_receives() {
        use localexception_server::interest::{redact, Sense};
        use localexception_server::sim::GameState;
        let mut sim = GameState::new();
        let [me, seen, heard, hidden] = [1, 2, 3, 4].map(uuid::Uuid::from_u128);
        for (id, name) in [
            (me, "Self"),
            (seen, "Seen"),
            (heard, "Heard"),
            (hidden, "Hidden"),
        ] {
            sim.add_player(id, name.into(), Role::Agent);
        }
        let mut snapshot = sim.snapshot();
        for (index, player) in snapshot.players.iter_mut().enumerate() {
            player.hp = 100;
            player.x = index as f32 * 5.0;
            player.z = 0.0;
        }
        snapshot.players[3].score = 9;
        // What the server sends this fighter: the heard rival rough, the
        // hidden one with no place at all.
        snapshot.players[2] = redact(&snapshot.players[2], Sense::Heard([0.0, 1.5, 14.0]));
        snapshot.players[3] = redact(&snapshot.players[3], Sense::Hidden);
        let mut state = mcp::ToolState {
            player_id: Some(me),
            last_snapshot: Some(serde_json::to_value(&snapshot).unwrap()),
            ..Default::default()
        };
        let (text, structured) = mcp::observe_brief(&mut state);
        assert!(text.contains(&format!("ENEMY id={seen}")), "{text}");
        assert!(!text.contains(&format!("ENEMY id={heard}")), "{text}");
        assert!(
            text.contains(&format!("HEARD id={heard} name=Heard dist~14")),
            "{text}"
        );
        assert!(
            !text.contains(&hidden.to_string()),
            "a hidden rival is never named: {text}"
        );
        assert!(
            text.contains("top_rival=9"),
            "the board still counts it: {text}"
        );
        assert_eq!(structured["threats"].as_array().unwrap().len(), 1);
        assert_eq!(structured["heard"][0]["id"], heard.to_string());
        // The full observation is the row as received: inert and placeless.
        let full = mcp::build_observe_result(&state);
        assert_eq!(full["players"][3]["sense"], "hidden");
        assert_eq!(full["players"][3]["x"], 0.0);
        assert_eq!(full["players"][3]["hp"], 0);
        assert_eq!(full["players"][2]["sense"], "heard");
        // The scripted controller never aims at what it cannot see.
        let aimed = compute_bot_action(me, &snapshot)
            .look_at
            .and_then(|aim| aim.player_id);
        assert_eq!(aimed, Some(seen));
        snapshot.players[1] = redact(&snapshot.players[1], Sense::Hidden);
        let aimed = compute_bot_action(me, &snapshot)
            .look_at
            .and_then(|aim| aim.player_id);
        assert_eq!(aimed, None);
    }

    #[test]
    fn help_describes_both_commands() {
        let help = Args::try_parse_from(["localexception-agent-adapter", "--help"])
            .unwrap_err()
            .to_string();
        assert!(help.contains("Serve MCP tools over stdio"));
        assert!(help.contains("Connect a scripted player"));
    }

    #[test]
    fn args_parse_mcp_defaults() {
        let args = Args::try_parse_from(["localexception-agent-adapter", "mcp"]).expect("mcp");
        match args.command {
            Commands::Mcp {
                server,
                local,
                bots,
                map,
                mode,
                name,
                body,
                watch,
            } => {
                assert!(server.is_none());
                assert!(!local);
                assert_eq!(bots, 4);
                assert_eq!(map, "1");
                assert_eq!(mode, "ffa");
                assert!(name.is_none());
                assert_eq!(body, protocol::BodyKind::Human);
                assert!(!watch, "a session fights unless asked to watch");
            }
            other => panic!("expected Mcp, got {other:?}"),
        }
        let args =
            Args::try_parse_from(["localexception-agent-adapter", "mcp", "--local", "--watch"])
                .expect("watch");
        assert!(matches!(args.command, Commands::Mcp { watch: true, .. }));
    }

    #[test]
    fn the_booth_hellos_as_a_spectator_and_a_fighter_as_an_agent() {
        let dress = Some(protocol::Dress {
            look: Some(2),
            accent: None,
        });
        assert!(matches!(
            booth_or_fighter_hello("Caster", protocol::BodyKind::Human, dress, false),
            ClientMessage::Hello { dress: Some(_), .. }
        ));
        assert!(matches!(
            booth_or_fighter_hello("Caster", protocol::BodyKind::Human, dress, true),
            ClientMessage::Hello { dress: None, .. }
        ));
        let booth = booth_or_fighter_hello("Caster", protocol::BodyKind::Synthetic, None, true);
        let fighter = booth_or_fighter_hello("Caster", protocol::BodyKind::Synthetic, None, false);
        match (booth, fighter) {
            (
                ClientMessage::Hello {
                    role: Role::Spectator,
                    body: None,
                    ..
                },
                ClientMessage::Hello {
                    role: Role::Agent,
                    body: Some(protocol::BodyKind::Synthetic),
                    ..
                },
            ) => {}
            other => panic!("unexpected hellos: {other:?}"),
        }
    }

    #[test]
    fn join_from_the_booth_hellos_again_as_a_fighter() {
        let mut state = mcp::ToolState {
            watch: true,
            ..Default::default()
        };
        let welcome = serde_json::json!({"type":"welcome", "role":"spectator", "player_id": null});
        mcp::ingest_server_text(&mut state, &welcome.to_string()).unwrap();
        assert!(state.connected && state.player_id.is_none());
        let request: mcp::McpRequest = serde_json::from_value(serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "join", "arguments": {}}
        }))
        .unwrap();
        let outcome = mcp::handle_mcp_request(request, &mut state);
        assert!(outcome.pending_join.is_some(), "the booth seat steps down");
        assert!(!state.watch, "the next Hello is a fighter's");
        // A fighter's second join stays idempotent.
        let me = uuid::Uuid::from_u128(5);
        let welcome = serde_json::json!({"type":"welcome", "role":"agent", "player_id": me});
        mcp::ingest_server_text(&mut state, &welcome.to_string()).unwrap();
        let request: mcp::McpRequest = serde_json::from_value(serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "join", "arguments": {}}
        }))
        .unwrap();
        assert!(mcp::handle_mcp_request(request, &mut state)
            .pending_join
            .is_none());
    }

    #[test]
    fn args_parse_color_choice() {
        let args =
            Args::try_parse_from(["localexception-agent-adapter", "mcp"]).expect("default args");
        assert_eq!(
            args.color,
            localexception_server::logging::ColorChoice::Auto
        );

        let args = Args::try_parse_from(["localexception-agent-adapter", "--color=always", "mcp"])
            .expect("color before subcommand");
        assert_eq!(
            args.color,
            localexception_server::logging::ColorChoice::Always
        );

        let args =
            Args::try_parse_from(["localexception-agent-adapter", "mcp", "--color", "never"])
                .expect("color after subcommand");
        assert_eq!(
            args.color,
            localexception_server::logging::ColorChoice::Never
        );
    }

    #[test]
    fn args_parse_mcp_local_and_rejects_an_explicit_server() {
        let args = Args::try_parse_from([
            "localexception-agent-adapter",
            "mcp",
            "--local",
            "--name",
            "MyAgent",
            "--bots",
            "4",
            "--map",
            "1",
            "--mode",
            "ffa",
        ])
        .expect("local");
        match args.command {
            Commands::Mcp {
                server,
                local,
                bots,
                map,
                mode,
                name,
                ..
            } => {
                assert!(server.is_none());
                assert!(local);
                assert_eq!(bots, 4);
                assert_eq!(map, "1");
                assert_eq!(mode, "ffa");
                assert_eq!(name.as_deref(), Some("MyAgent"));
            }
            other => panic!("expected Mcp, got {other:?}"),
        }
        assert!(Args::try_parse_from([
            "localexception-agent-adapter",
            "mcp",
            "--local",
            "--server",
            "ws://127.0.0.1:6767"
        ])
        .is_err());
        assert!(
            Args::try_parse_from(["localexception-agent-adapter", "mcp", "--map", "2"]).is_err()
        );
    }

    #[test]
    fn local_ready_line_args_and_loopback_url() {
        assert_eq!(
            local_server_args(4, "1", "ffa", "127.0.0.1:6767")
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "--ready-line",
                "--bind",
                "127.0.0.1:6767",
                "--bots",
                "4",
                "--map",
                "1",
                "--mode",
                "ffa",
            ]
        );
        assert!(loopback_ws_url("ws://127.0.0.1:6767"));
        assert!(!loopback_ws_url("ws://127.0.0.1:0"));
        assert!(!loopback_ws_url("ws://0.0.0.0:6767"));
        assert!(status_body_is_schema_two(
            b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\n{\"schema_version\":2}\n"
        ));
        assert!(!status_body_is_schema_two(
            b"HTTP/1.1 200 OK\r\n\r\n{\"schema_version\":1}"
        ));
        assert!(!status_body_is_schema_two(
            b"HTTP/1.1 503 Service Unavailable\r\n\r\n{}"
        ));
    }

    #[tokio::test]
    async fn status_probe_is_false_when_nothing_listens() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        assert!(!loopback_status_schema_two(addr).await);
    }

    /// A fake server exits if stdin is already closed. `Child::wait` would close
    /// it, so the ready line must arrive while the lease pipe is still open.
    ///
    /// The stand-in is a tiny executable, not a shell script. macOS `/bin/bash`
    /// rejects a fractional `read -t`, and Windows cannot spawn a shebang file.
    /// It flushes one ready line and writes the marker only after stdin hits EOF.
    #[tokio::test]
    async fn local_spawn_keeps_the_stdin_lease_until_the_ready_line() {
        let dir =
            std::env::temp_dir().join(format!("localexception-ready-lease-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _cleanup = RemoveDir(dir.clone());
        let exe = compile_ready_lease_stub(&dir);
        let marker = dir.join("marker");
        let (url, child) = spawn_local_server_bin(&exe, 0, "1", "ffa")
            .await
            .expect("ready line while stdin stays open");
        assert_eq!(url, "ws://127.0.0.1:6767");
        assert!(
            !marker.exists(),
            "lease must still be open after the ready line"
        );
        child.stop().await;
        let wrote = std::fs::read_to_string(&marker).unwrap_or_default();
        assert_eq!(wrote.trim(), "lease-eof");
    }

    struct RemoveDir(std::path::PathBuf);

    impl Drop for RemoveDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn compile_ready_lease_stub(dir: &std::path::Path) -> std::path::PathBuf {
        let source = dir.join("stub.rs");
        let exe_name = if cfg!(windows) { "stub.exe" } else { "stub" };
        let exe = dir.join(exe_name);
        std::fs::write(&source, READY_LEASE_STUB).unwrap();
        let output = std::process::Command::new("rustc")
            .current_dir(dir)
            .args(["--edition=2021", "-o"])
            .arg(&exe)
            .arg(&source)
            .output()
            .unwrap_or_else(|error| panic!("rustc failed to start: {error}"));
        assert!(
            output.status.success(),
            "rustc failed to build the ready-line stub: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        exe
    }

    /// Prints one flushed arena line, then stays up until stdin closes.
    /// An already-closed lease records `early-eof` and exits without a line,
    /// which is what `Child::wait` would do by dropping the pipe.
    const READY_LEASE_STUB: &str = r#"
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

enum Pipe {
    Started,
    Eof,
    Byte,
    Err(String),
}

fn main() -> ExitCode {
    let marker = match env::current_exe() {
        Ok(path) => path.parent().map(|dir| dir.join("marker")),
        Err(error) => {
            eprintln!("ready lease exe: {error}");
            return ExitCode::from(3);
        }
    };
    let Some(marker) = marker else {
        eprintln!("ready lease exe has no directory");
        return ExitCode::from(3);
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(Pipe::Started);
        let mut stdin = io::stdin();
        let mut buf = [0u8; 1];
        match stdin.read(&mut buf) {
            Ok(0) => {
                let _ = tx.send(Pipe::Eof);
            }
            Ok(_) => {
                let _ = tx.send(Pipe::Byte);
                let mut rest = Vec::new();
                match stdin.read_to_end(&mut rest) {
                    Ok(_) => {
                        let _ = tx.send(Pipe::Eof);
                    }
                    Err(error) => {
                        let _ = tx.send(Pipe::Err(error.to_string()));
                    }
                }
            }
            Err(error) => {
                let _ = tx.send(Pipe::Err(error.to_string()));
            }
        }
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Pipe::Started) => {}
        Ok(Pipe::Err(error)) => {
            eprintln!("ready lease stdin: {error}");
            return ExitCode::from(3);
        }
        Ok(_) | Err(_) => return ExitCode::from(3),
    }
    match rx.recv_timeout(Duration::from_millis(400)) {
        Ok(Pipe::Eof) => {
            let _ = fs::write(&marker, b"early-eof\n");
            return ExitCode::from(2);
        }
        Ok(Pipe::Err(error)) => {
            eprintln!("ready lease stdin: {error}");
            return ExitCode::from(3);
        }
        Ok(Pipe::Byte) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        Ok(Pipe::Started) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            return ExitCode::from(3);
        }
    }
    {
        let mut out = io::stdout().lock();
        out.write_all(b"{\"version\":1,\"kind\":\"arena\",\"url\":\"ws://127.0.0.1:6767\",\"listen\":\"127.0.0.1:6767\",\"map_id\":1,\"mode\":\"ffa\",\"five_vs_five\":false,\"bots\":0,\"bot_policy\":\"fixed\",\"fill_target\":0,\"gameplay_version\":46}\n")
            .expect("ready line");
        out.flush().expect("flush ready line");
    }
    loop {
        match rx.recv() {
            Ok(Pipe::Eof) => break,
            Ok(Pipe::Byte) => {}
            Ok(Pipe::Err(error)) => {
                eprintln!("ready lease stdin: {error}");
                return ExitCode::from(3);
            }
            Ok(Pipe::Started) | Err(_) => return ExitCode::from(3),
        }
    }
    if let Err(error) = fs::write(&marker, b"lease-eof\n") {
        eprintln!("ready lease marker: {error}");
        return ExitCode::from(3);
    }
    ExitCode::SUCCESS
}
"#;

    #[test]
    fn args_parse_scripted_bot_with_name() {
        let args = Args::try_parse_from([
            "localexception-agent-adapter",
            "scripted-bot",
            "--server",
            "ws://127.0.0.1:9999",
            "--name",
            "ScrapFox",
            "--body",
            "synthetic",
        ])
        .expect("scripted-bot");
        match args.command {
            Commands::ScriptedBot {
                server,
                name,
                body,
                decide_every_ticks,
            } => {
                assert_eq!(server, "ws://127.0.0.1:9999");
                assert_eq!(name.as_deref(), Some("ScrapFox"));
                assert_eq!(body, protocol::BodyKind::Synthetic);
                assert_eq!(decide_every_ticks, 1);
            }
            other => panic!("expected ScriptedBot, got {other:?}"),
        }
    }

    /// Local WS peer that completes Hello/Welcome (and optional post-welcome traffic).
    async fn spawn_welcome_peer(mode: WelcomePeerMode) -> (String, tokio::task::JoinHandle<()>) {
        use tokio::net::TcpListener;
        use tokio_tungstenite::accept_async;

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let mut ws = accept_async(stream).await.expect("ws accept");
            if let Some(Ok(Message::Text(hello))) = ws.next().await {
                assert!(
                    hello.contains("hello") || hello.contains("Hello") || hello.contains("type")
                );
                let welcome = serde_json::json!({
                    "type": "welcome",
                    "player_id": uuid::Uuid::new_v4().to_string(),
                    "role": "agent",
                    "mode_name": "Scrap League",
                    "playlist": "Solo Scrap"
                });
                ws.send(Message::Text(welcome.to_string().into()))
                    .await
                    .expect("welcome");
            } else {
                panic!("expected hello text");
            }

            match mode {
                WelcomePeerMode::HoldOpen => {
                    // Keep socket open until client closes or test ends.
                    while let Some(msg) = ws.next().await {
                        match msg {
                            Ok(Message::Close(_)) | Err(_) => break,
                            Ok(Message::Text(_)) => {}
                            Ok(Message::Ping(p)) => {
                                let _ = ws.send(Message::Pong(p)).await;
                            }
                            _ => {}
                        }
                    }
                }
                WelcomePeerMode::SnapshotThenClose => {
                    let snapshot = serde_json::json!({
                        "type": "snapshot",
                        "tick": 1,
                        "players": [],
                        "round_state": "Active",
                        "round_time_left": 60,
                        "frag_limit": 10,
                        "shot_results": [],
                        "mode_name": "Scrap League",
                        "playlist": "Solo Scrap",
                        "pressure": null,
                        "host_line": "frequency contested",
                        "pickups": []
                    });
                    let _ = ws.send(Message::Text(snapshot.to_string().into())).await;
                    // Drain one client action/speak if any, then close.
                    let _ = tokio::time::timeout(std::time::Duration::from_millis(200), ws.next())
                        .await;
                    let _ = ws.close(None).await;
                }
            }
        });
        (format!("ws://{addr}"), handle)
    }

    #[derive(Clone, Copy)]
    enum WelcomePeerMode {
        HoldOpen,
        SnapshotThenClose,
    }

    #[tokio::test]
    async fn rejected_hello_and_explicit_join_report_server_reason() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        let peer = tokio::spawn(async move {
            for _ in 0..2 {
                let (stream, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                assert!(matches!(ws.next().await, Some(Ok(Message::Text(_)))));
                ws.send(Message::Text(r#"{"type":"error","code":"match_full","message":"Fighter seats full; watching is available"}"#.into())).await.unwrap();
                ws.close(None).await.unwrap();
            }
        });
        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello(&address, "Probe", &state)
                .await
                .unwrap(),
        );
        assert_eq!(
            state.lock().await.connection_error.as_ref().unwrap().code,
            "match_full"
        );
        let mut out = Vec::new();
        apply_mcp_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"join","arguments":{}}}"#, &address, &mut session, &state, &mut out).await.unwrap();
        let response: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(response["result"]["isError"], true);
        assert!(response["result"].to_string().contains("match_full"));
        assert!(!response.to_string().contains("Hello pending"));
        peer.await.unwrap();
        mcp_leave_session(&mut session, &state).await;
    }

    #[tokio::test]
    async fn mcp_connect_hello_and_leave_smoke() {
        let (url, peer) = spawn_welcome_peer(WelcomePeerMode::HoldOpen).await;
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState {
            default_name: "CovAgent".into(),
            ..Default::default()
        }));

        let session = mcp_connect_and_hello(&url, "CovAgent", &tool_state)
            .await
            .expect("connect hello");
        {
            let state = tool_state.lock().await;
            assert!(state.connected, "Welcome should mark connected");
            assert!(state.player_id.is_some());
            assert_eq!(state.session_name.as_deref(), Some("CovAgent"));
        }

        let mut session_opt = Some(session);
        mcp_leave_session(&mut session_opt, &tool_state).await;
        assert!(session_opt.is_none());
        {
            let state = tool_state.lock().await;
            assert!(!state.connected);
            assert!(state.player_id.is_none());
            assert!(state.session_name.is_none());
        }

        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), peer).await;
    }

    #[tokio::test]
    async fn mcp_observes_and_walks_the_loaded_campaign_blockout() {
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(localexception_server::run::run_server(
            localexception_server::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 0,
                authored: Some(localexception_server::maps::AuthoredSource::File(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../server/maps/m01-recall-notice.json"),
                )),
                ..Default::default()
            },
            async {
                let _ = stop_rx.await;
            },
            Some(ready_tx),
        ));
        let url = format!("ws://{}", ready_rx.await.unwrap());
        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello(&url, "Route Walker", &state)
                .await
                .unwrap(),
        );
        // Welcome and MapInfo can precede a queued snapshot without our pawn.
        // Roster position is not identity, and a snapshot alone is not readiness.
        let own_player = |state: &ToolState| -> Option<protocol::PlayerState> {
            let snapshot: protocol::Snapshot =
                serde_json::from_value(state.last_snapshot.clone()?).expect("valid snapshot");
            snapshot
                .players
                .into_iter()
                .find(|player| Some(player.id) == state.player_id)
        };
        let initial = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                {
                    let state = state.lock().await;
                    if state.map.is_some() && state.mission.state.is_some() {
                        if let Some(player) = own_player(&state) {
                            break player;
                        }
                    }
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("MCP snapshot must contain the welcomed player");
        let mut output = Vec::new();
        for (name, arguments) in [
            ("observe", serde_json::json!({"detail": "full"})),
            (
                "mission_ready",
                serde_json::json!({"id":"recall_notice","attempt":1}),
            ),
            (
                "act",
                serde_json::json!({"forward":true,"look_at":{"x":-2,"y":1.6,"z":-20}}),
            ),
        ] {
            apply_mcp_line(
                &serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                "params":{"name":name,"arguments":arguments}})
                .to_string(),
                &url,
                &mut session,
                &state,
                &mut output,
            )
            .await
            .unwrap();
        }
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("Recall Notice"));
        assert!(text.contains("records_tile"));
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                {
                    let state = state.lock().await;
                    if let Some(player) = own_player(&state) {
                        // Every authored spawn must actually move; a fixed world
                        // threshold could already be satisfied by a later slot.
                        if player.z > initial.z + 2.0 {
                            assert_eq!(state.last_snapshot.as_ref().unwrap()["map_id"], 1001);
                            assert_eq!(player.y, 1.5);
                            break;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("MCP action must advance the welcomed player by two metres");
        mcp_leave_session(&mut session, &state).await;
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    async fn parked_server(
        options: localexception_server::run::ServerOptions,
    ) -> (
        tokio::task::JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
        String,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(localexception_server::run::run_server(
            options,
            async {
                let _ = stop_rx.await;
            },
            Some(ready_tx),
        ));
        let url = format!("ws://{}", ready_rx.await.unwrap());
        (server, url, stop_tx)
    }

    async fn mcp_tool(
        url: &str,
        session: &mut Option<McpWsSession>,
        state: &std::sync::Arc<tokio::sync::Mutex<ToolState>>,
        name: &str,
        arguments: serde_json::Value,
    ) -> String {
        let mut output = Vec::new();
        apply_mcp_line(
            &serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": name, "arguments": arguments}
            })
            .to_string(),
            url,
            session,
            state,
            &mut output,
        )
        .await
        .unwrap();
        String::from_utf8(output).unwrap()
    }

    fn tool_message(response: &str) -> String {
        let value: serde_json::Value = serde_json::from_str(response).expect("tool json");
        value["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }

    #[tokio::test]
    async fn mcp_rejects_impossible_acts_over_the_socket() {
        let (server, url, stop_tx) = parked_server(localexception_server::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            status_every_s: 0,
            ..Default::default()
        })
        .await;
        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(mcp_connect_and_hello(&url, "Refuse", &state).await.unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                {
                    let state = state.lock().await;
                    let seated = state.last_snapshot.as_ref().is_some_and(|snapshot| {
                        snapshot["players"].as_array().is_some_and(|players| {
                            players.iter().any(|player| {
                                player["id"].as_str()
                                    == state.player_id.map(|id| id.to_string()).as_deref()
                            })
                        })
                    });
                    let owned = state.loadout.as_ref().is_some_and(|loadout| {
                        loadout.weapons.contains(&protocol::WeaponType::Fists)
                            && loadout.weapons.contains(&protocol::WeaponType::Tack)
                    });
                    if seated && owned {
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("free-for-all loadout");

        for (tool, arguments, field) in [
            (
                "act",
                serde_json::json!({"forward":true, "fire":"yes"}),
                "fire",
            ),
            (
                "get_events",
                serde_json::json!({"clear":true, "limit":-1}),
                "limit",
            ),
        ] {
            let reply = mcp_tool(&url, &mut session, &state, tool, arguments).await;
            let text = tool_message(&reply);
            assert!(reply.contains("\"isError\":true"), "{reply}");
            assert!(
                text.contains("schema error") && text.contains(field),
                "{text}"
            );
        }

        let rocket = mcp_tool(
            &url,
            &mut session,
            &state,
            "act",
            serde_json::json!({"weapon_swap": "rocket"}),
        )
        .await;
        let rocket_text = tool_message(&rocket);
        assert!(rocket.contains("\"isError\":true"), "{rocket}");
        assert!(
            rocket_text.contains("weapon rocket is not owned"),
            "{rocket_text}"
        );
        assert!(rocket_text.contains("OWNED fists,tack"), "{rocket_text}");

        let missing = mcp_tool(
            &url,
            &mut session,
            &state,
            "act",
            serde_json::json!({"look_at": {"player_id": "00000000-0000-0000-0000-000000000000"}}),
        )
        .await;
        let missing_text = tool_message(&missing);
        assert!(missing.contains("\"isError\":true"), "{missing}");
        assert!(
            missing_text.contains("player_id not in the latest snapshot"),
            "{missing_text}"
        );

        let again = mcp_tool(
            &url,
            &mut session,
            &state,
            "act",
            serde_json::json!({"again": true}),
        )
        .await;
        let again_text = tool_message(&again);
        assert!(again.contains("\"isError\":true"), "{again}");
        assert!(
            again_text.contains("again is ignored mid-round"),
            "{again_text}"
        );

        let forward = mcp_tool(
            &url,
            &mut session,
            &state,
            "act",
            serde_json::json!({"forward": true, "weapon_swap": "fists"}),
        )
        .await;
        assert!(
            tool_message(&forward).contains("Action queued"),
            "{forward}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        let events = mcp_tool(
            &url,
            &mut session,
            &state,
            "get_events",
            serde_json::json!({}),
        )
        .await;
        assert!(
            !events.contains("input_ignored"),
            "an up-front refusal is never sent: {events}"
        );

        mcp_leave_session(&mut session, &state).await;
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn mcp_reports_a_weapon_the_server_drops_later() {
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Ffa,
            &[localexception_server::protocol::Mutator::FistsOnly],
            false,
        )
        .expect("fists only");
        let match_config = localexception_server::sim::MatchConfig {
            rules,
            warmup_ticks: 0,
            compliance_ping_ticks: None,
            boss_spawn_ticks: None,
            ..Default::default()
        };
        let (server, url, stop_tx) = parked_server(localexception_server::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            status_every_s: 0,
            match_config: Some(match_config),
            ..Default::default()
        })
        .await;
        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(mcp_connect_and_hello(&url, "Fists", &state).await.unwrap());
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                {
                    let state = state.lock().await;
                    let seated = state.last_snapshot.as_ref().is_some_and(|snapshot| {
                        snapshot["round_state"] == "Active"
                            && snapshot["players"].as_array().is_some_and(|players| {
                                players.iter().any(|player| {
                                    player["id"].as_str()
                                        == state.player_id.map(|id| id.to_string()).as_deref()
                                })
                            })
                    });
                    if seated && state.loadout.is_none() {
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("fists-only seat without a loadout");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert!(
            state.lock().await.loadout.is_none(),
            "fists-only must not grow a loadout after the seat appears"
        );

        let queued = mcp_tool(
            &url,
            &mut session,
            &state,
            "act",
            serde_json::json!({"weapon_swap": "rocket"}),
        )
        .await;
        assert!(tool_message(&queued).contains("Action queued"), "{queued}");
        let noticed = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let brief =
                    mcp_tool(&url, &mut session, &state, "observe", serde_json::json!({})).await;
                if brief.contains("IGNORED weapon_swap") && brief.contains("not owned") {
                    break brief;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the dropped weapon is named on the next brief");
        assert!(noticed.contains("weapon rocket is not owned"), "{noticed}");
        let events = mcp_tool(
            &url,
            &mut session,
            &state,
            "get_events",
            serde_json::json!({}),
        )
        .await;
        assert!(events.contains("input_ignored"), "{events}");
        assert!(events.contains("weapon_swap"), "{events}");

        mcp_leave_session(&mut session, &state).await;
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[test]
    fn read_bounded_line_caps_allocation_and_discards_oversized_remainder() {
        let mut input = std::io::Cursor::new(
            b"x".repeat(200)
                .into_iter()
                .chain(b"\nok\n".iter().copied())
                .collect::<Vec<u8>>(),
        );
        let first = read_bounded_line(&mut input, 32).unwrap().unwrap();
        assert!(
            first.len() > 32 && first.len() <= 33,
            "len was {}",
            first.len()
        );
        let second = read_bounded_line(&mut input, 32).unwrap().unwrap();
        assert_eq!(second, "ok");
        assert!(read_bounded_line(&mut input, 32).unwrap().is_none());
    }

    #[tokio::test]
    async fn apply_mcp_line_returns_tool_error_when_session_dropped() {
        let pid = uuid::Uuid::new_v4();
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState {
            connected: true,
            player_id: Some(pid),
            last_snapshot: Some(serde_json::json!({
                "tick": 1,
                "players": [{ "id": pid.to_string(), "alive": true }]
            })),
            ..Default::default()
        }));
        let mut session = None;
        let mut out = Vec::new();
        let req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {
                "name": "act",
                "arguments": { "fire": true }
            }
        });
        apply_mcp_line(
            &req.to_string(),
            "ws://127.0.0.1:9",
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("missing ws session must return tool error instead of killing stdio loop");
        let reply = String::from_utf8(out).unwrap();
        assert!(reply.contains("\"isError\":true"), "{reply}");
        assert!(reply.contains("requires a connected session"), "{reply}");
        assert!(!tool_state.lock().await.connected);
    }

    #[tokio::test]
    async fn apply_mcp_line_malformed_and_oversized() {
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = None;
        let mut out = Vec::new();

        apply_mcp_line(
            "{not-json",
            "ws://127.0.0.1:9",
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("malformed ok");
        let malformed = String::from_utf8(out.clone()).expect("utf8");
        assert!(malformed.contains("Parse error"), "{malformed}");

        out.clear();
        let huge = "x".repeat(100_001);
        apply_mcp_line(
            &huge,
            "ws://127.0.0.1:9",
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("oversized ok");
        assert!(out.is_empty(), "oversized must not write a response");

        apply_mcp_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "ws://127.0.0.1:9",
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("notification");
        assert!(out.is_empty(), "a notification must not be answered");

        apply_mcp_line(
            r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#,
            "ws://127.0.0.1:9",
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("ping");
        let ping = String::from_utf8(out).expect("utf8");
        assert!(ping.contains("\"id\":7"), "{ping}");
        assert!(ping.contains("\"result\":{}"), "{ping}");
    }

    #[tokio::test]
    async fn apply_mcp_line_leave_act_speak_over_live_ws() {
        let (url, peer) = spawn_welcome_peer(WelcomePeerMode::HoldOpen).await;
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState {
            default_name: "LineAgent".into(),
            ..Default::default()
        }));
        let mut session = Some(
            mcp_connect_and_hello(&url, "LineAgent", &tool_state)
                .await
                .expect("hello"),
        );
        let mut out = Vec::new();

        let act = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "act",
                "arguments": {"forward": true, "fire": true}
            }
        });
        apply_mcp_line(&act.to_string(), &url, &mut session, &tool_state, &mut out)
            .await
            .expect("act");
        assert!(session.is_some());
        assert!(String::from_utf8_lossy(&out).contains("jsonrpc"));

        out.clear();
        let speak = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "speak",
                "arguments": {"text": "frequency contested"}
            }
        });
        apply_mcp_line(
            &speak.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("speak");

        out.clear();
        let leave = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {"name": "leave", "arguments": {}}
        });
        apply_mcp_line(
            &leave.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .expect("leave");
        assert!(session.is_none(), "leave should drop WS session");
        {
            let state = tool_state.lock().await;
            assert!(!state.connected);
        }

        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), peer).await;
    }

    #[tokio::test]
    async fn apply_mcp_line_join_reconnects_when_disconnected() {
        let (url, peer) = spawn_welcome_peer(WelcomePeerMode::HoldOpen).await;
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState {
            default_name: "Rejoin".into(),
            ..Default::default()
        }));
        // Start disconnected (no boot Hello) so join path fires.
        let mut session = None;
        let mut out = Vec::new();
        let join = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "join",
                "arguments": {"name": "RejoinFox"}
            }
        });
        apply_mcp_line(&join.to_string(), &url, &mut session, &tool_state, &mut out)
            .await
            .expect("join");
        assert!(session.is_some(), "join should open WS");
        {
            let state = tool_state.lock().await;
            assert!(state.connected);
            assert_eq!(state.session_name.as_deref(), Some("RejoinFox"));
        }
        mcp_leave_session(&mut session, &tool_state).await;
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), peer).await;
    }

    #[tokio::test]
    async fn scripted_bot_rejects_missing_identity_and_unsupported_geometry() {
        for reply in [
            r#"{"type":"welcome","player_id":null,"role":"agent"}"#,
            r#"{"type":"error","code":"unsupported_geometry","message":"Update"}"#,
            r#"{"type":"map_info","solids":"bad"}"#,
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", listener.local_addr().unwrap());
            let peer = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                ws.next().await.unwrap().unwrap();
                ws.send(Message::Text(reply.into())).await.unwrap();
                let _ = ws.next().await;
            });
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                run_scripted_bot(url, "Rejected".into(), protocol::BodyKind::Human),
            )
            .await
            .unwrap();
            assert!(result.is_err());
            peer.await.unwrap();
        }
    }

    #[tokio::test]
    async fn scripted_bot_uses_raised_geometry_under_continuous_snapshots() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            ws.next().await.unwrap().unwrap();
            let mut state = localexception_server::sim::GameState::new();
            let bot = uuid::Uuid::from_u128(67);
            let target = uuid::Uuid::from_u128(68);
            state.add_player(bot, "Probe".into(), Role::Agent);
            state.add_player(target, "Target".into(), Role::Human);
            for (index, player) in state.players.iter_mut().enumerate() {
                player.x = if index == 0 { 0.0 } else { 4.0 };
                player.y = localexception_server::sim::PLAYER_FLOOR_Y;
                player.z = 0.0;
            }
            let welcome = ServerMessage::Welcome {
                body: None,
                player_id: Some(bot),
                role: Role::Agent,
                mode_name: protocol::default_mode_name(),
                playlist: protocol::default_playlist(),
                resume: None,
                duck: false,
                fun_metrics: false,
                world_presentation: false,
            };
            ws.send(Message::Text(
                serde_json::to_string(&welcome).unwrap().into(),
            ))
            .await
            .unwrap();
            let map = ServerMessage::MapInfo {
                m20: None,
                epilogue: None,
                water_regions: Vec::new(),
                rules: None,
                sabotage: None,
                mission: None,
                m02_objectives: None,
                m02_side_ward: false,
                m03: None,
                m04: None,
                m05: None,
                m06: None,
                m08: None,
                m07: None,
                m09: None,
                m10: None,
                m11: None,
                m12: None,
                m14: None,
                m13: None,
                m15: None,
                m16: None,
                m17: None,
                m18: None,
                m19: None,
                walker: None,
                article_blade: None,
                presentation: None,
                map_id: 1,
                map_name: "Raised fixture".into(),
                half_extent: 12.0,
                geometry_version: 2,
                solids: vec![localexception_server::movement::Solid::from_center_volume(
                    2.0, 0.0, 3.0, 3.0, 2.4, 3.0,
                )],
            };
            ws.send(Message::Text(serde_json::to_string(&map).unwrap().into()))
                .await
                .unwrap();
            // Map receipt starts blocking-pool topology preparation. Confirm
            // one action before measuring sustained traffic, so unrelated map
            // builds cannot masquerade as action-clock starvation; that check
            // keeps its own two-second window after readiness. The outer
            // bound only has to outlast connect and setup, which a loaded
            // runner can stretch past seconds (#494), so it is generous.
            ws.send(Message::Text(
                serde_json::to_string(&ServerMessage::Snapshot(state.snapshot()))
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();
            loop {
                let Some(Ok(Message::Text(text))) = ws.next().await else {
                    panic!("bot disconnected before geometry readiness")
                };
                if let ClientMessage::Action(action) = serde_json::from_str(&text).unwrap() {
                    assert!(action.fire, "the target is visible beneath the raised slab");
                    break;
                }
            }
            let mut arrivals = 0;
            let mut snapshots = tokio::time::interval(std::time::Duration::from_millis(5));
            let deadline = tokio::time::sleep(std::time::Duration::from_secs(2));
            tokio::pin!(deadline);
            while arrivals < 3 {
                tokio::select! {
                    _ = &mut deadline => panic!("snapshot traffic starved the action clock"),
                    _ = snapshots.tick() => {
                        state.tick += 1;
                        ws.send(Message::Text(serde_json::to_string(&ServerMessage::Snapshot(state.snapshot())).unwrap().into())).await.unwrap();
                    }
                    message = ws.next() => {
                        let Some(Ok(Message::Text(text))) = message else { panic!("bot disconnected before playing") };
                        if let ClientMessage::Action(action) = serde_json::from_str(&text).unwrap() {
                            assert!(action.fire, "the target is visible beneath the raised slab");
                            arrivals += 1;
                        }
                    }
                }
            }
            ws.send(Message::Text(
                r#"{"type":"map_info","geometry_version":"bad"}"#.into(),
            ))
            .await
            .unwrap();
            while let Some(Ok(message)) = ws.next().await {
                if matches!(message, Message::Close(_)) {
                    break;
                }
            }
        });
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            run_scripted_bot(url, "Probe".into(), protocol::BodyKind::Human),
        )
        .await
        .unwrap();
        assert!(
            result.is_err(),
            "malformed replacement must stop the controller"
        );
        peer.await.unwrap();
    }

    /// The scripted bot plays Sabotage through the shared controller: walk
    /// to the site, then a still held Use inside it; fight a close enemy.
    #[test]
    fn scripted_sabotage_walks_plants_and_fights_close_enemies() {
        use localexception_server::sim::{GameState, MapKind, MatchConfig};
        let mut server = GameState::with_map(MapKind::Sector9, false);
        server.seed(3);
        server.apply_config(MatchConfig {
            frag_limit: None,
            time_limit_ticks: None,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            rules: localexception_server::rules::RuleSet::new(
                protocol::GameMode::Sabotage,
                &[],
                false,
            )
            .unwrap(),
            sabotage: localexception_server::rules::SabotageConfig {
                muster_ticks: 2,
                ..Default::default()
            },
            ..MatchConfig::default()
        });
        let me = uuid::Uuid::from_u128(5);
        server.add_player(me, "Script".into(), Role::Agent);
        server.start_round();
        for _ in 0..4 {
            server.tick(0.05);
        }
        let map = MapKind::Sector9.sabotage_map().unwrap();
        let mut snapshot = server.snapshot();
        assert!(
            sabotage_hold(me, &snapshot, &map).is_none(),
            "still in the yard"
        );
        let walk =
            localexception_server::sim::sabotage::controller::objective_action(me, &snapshot, &map)
                .unwrap();
        assert!(walk.forward && walk.look_at.is_some());
        let site = map.sites[0].center;
        let mine = snapshot.players.iter_mut().find(|p| p.id == me).unwrap();
        mine.x = site[0];
        mine.z = site[2];
        let hold = sabotage_hold(me, &snapshot, &map).expect("plant inside the site");
        assert!(hold.interact && !hold.forward && hold.look_at.is_none());
        assert!(!enemy_within(me, &snapshot, SABOTAGE_FIGHT_RANGE));
        let mut enemy = snapshot.players[0].clone();
        enemy.id = uuid::Uuid::from_u128(6);
        enemy.team = Some(protocol::Team::Union);
        enemy.x = site[0] + 5.0;
        snapshot.players.push(enemy);
        assert!(enemy_within(me, &snapshot, SABOTAGE_FIGHT_RANGE));
        assert!(!enemy_within(uuid::Uuid::from_u128(99), &snapshot, 50.0));
    }

    #[tokio::test]
    async fn run_scripted_bot_hello_snapshot_then_disconnect() {
        let (url, peer) = spawn_welcome_peer(WelcomePeerMode::SnapshotThenClose).await;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            run_scripted_bot(url, "ScriptCov".into(), protocol::BodyKind::Human),
        )
        .await
        .expect("scripted bot timeout");
        assert!(result.is_ok(), "{result:?}");
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), peer).await;
    }

    #[tokio::test]
    async fn scripted_bot_keeps_acting_after_a_server_ping() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let peer = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            ws.next().await.unwrap().unwrap();
            let mut state = localexception_server::sim::GameState::new();
            let bot = uuid::Uuid::from_u128(71);
            let target = uuid::Uuid::from_u128(72);
            state.add_player(bot, "Probe".into(), Role::Agent);
            state.add_player(target, "Target".into(), Role::Human);
            for (index, player) in state.players.iter_mut().enumerate() {
                player.x = if index == 0 { 0.0 } else { 4.0 };
                player.y = localexception_server::sim::PLAYER_FLOOR_Y;
                player.z = 0.0;
            }
            let welcome = ServerMessage::Welcome {
                body: None,
                player_id: Some(bot),
                role: Role::Agent,
                mode_name: protocol::default_mode_name(),
                playlist: protocol::default_playlist(),
                resume: None,
                duck: false,
                fun_metrics: false,
                world_presentation: false,
            };
            ws.send(Message::Text(
                serde_json::to_string(&welcome).unwrap().into(),
            ))
            .await
            .unwrap();
            let map = ServerMessage::MapInfo {
                m20: None,
                epilogue: None,
                water_regions: Vec::new(),
                rules: None,
                sabotage: None,
                mission: None,
                m02_objectives: None,
                m02_side_ward: false,
                m03: None,
                m04: None,
                m05: None,
                m06: None,
                m08: None,
                m07: None,
                m09: None,
                m10: None,
                m11: None,
                m12: None,
                m14: None,
                m13: None,
                m15: None,
                m16: None,
                m17: None,
                m18: None,
                m19: None,
                walker: None,
                article_blade: None,
                presentation: None,
                map_id: 1,
                map_name: "Ping fixture".into(),
                half_extent: 12.0,
                geometry_version: 2,
                solids: vec![localexception_server::movement::Solid::from_center_volume(
                    2.0, 0.0, 3.0, 3.0, 2.4, 3.0,
                )],
            };
            ws.send(Message::Text(serde_json::to_string(&map).unwrap().into()))
                .await
                .unwrap();
            ws.send(Message::Text(
                serde_json::to_string(&ServerMessage::Snapshot(state.snapshot()))
                    .unwrap()
                    .into(),
            ))
            .await
            .unwrap();
            // Map topology preparation is setup, not the post-ping cadence.
            // Observe an actual first action before starting that deadline.
            tokio::time::timeout(std::time::Duration::from_secs(30), async {
                loop {
                    match ws.next().await {
                        Some(Ok(Message::Text(text))) => {
                            if matches!(
                                serde_json::from_str::<ClientMessage>(&text),
                                Ok(ClientMessage::Action(_))
                            ) {
                                break;
                            }
                        }
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                        other => panic!("bot disconnected during setup: {other:?}"),
                    }
                }
            })
            .await
            .expect("scripted bot never became ready");
            ws.send(Message::Ping(b"localexception".to_vec().into()))
                .await
                .unwrap();
            ws.send(Message::Pong(Vec::new().into())).await.unwrap();
            ws.send(Message::Binary(Vec::new().into())).await.unwrap();
            let deadline = tokio::time::sleep(std::time::Duration::from_secs(4));
            tokio::pin!(deadline);
            let mut saw_pong = false;
            loop {
                tokio::select! {
                    _ = &mut deadline => panic!("bot stopped sending actions after a server ping"),
                    message = ws.next() => {
                        match message {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(ClientMessage::Action(action)) = serde_json::from_str(&text) {
                                    if !saw_pong { continue; }
                                    assert!(action.fire, "the target is still the one to shoot");
                                    break;
                                }
                            }
                            Some(Ok(Message::Pong(payload))) => { saw_pong |= payload.as_ref() == b"localexception"; }
                            Some(Ok(Message::Ping(_))) => {}
                            other => panic!("bot disconnected after ping: {other:?}"),
                        }
                    }
                }
            }
            let _ = ws.close(None).await;
        });
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(40),
            run_scripted_bot(url, "Probe".into(), protocol::BodyKind::Human),
        )
        .await
        .expect("scripted bot timeout");
        assert!(result.is_ok(), "{result:?}");
        peer.await.unwrap();
    }

    #[test]
    fn server_bin_lookup_covers_explicit_sibling_path_and_missing_empty_profile() {
        let root = std::env::temp_dir().join(format!(
            "localexception-server-bin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let bin_dir = root.join("bin");
        let path_dir = root.join("path");
        let empty_dir = root.join("empty");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::create_dir_all(&path_dir).unwrap();
        std::fs::create_dir_all(&empty_dir).unwrap();

        let server_name = if cfg!(windows) {
            "localexception-server.exe"
        } else {
            "localexception-server"
        };
        let sibling_adapter = bin_dir.join("localexception-agent-adapter");
        let sibling_server = bin_dir.join(server_name);
        let path_server = path_dir.join(server_name);
        let explicit_server = root.join("custom-server");
        let missing_server = root.join("missing-server");
        std::fs::write(&sibling_server, b"fixture").unwrap();
        std::fs::write(&path_server, b"fixture").unwrap();
        std::fs::write(&explicit_server, b"fixture").unwrap();

        // Explicit LOCALEXCEPTION_SERVER_BIN wins when it exists and fails closed when missing.
        let found_explicit = localexception_server_bin_from(
            Some(explicit_server.as_os_str()),
            Some(&sibling_adapter),
            Some(path_dir.as_os_str()),
        )
        .unwrap();
        assert_eq!(found_explicit, explicit_server);

        let missing_explicit = localexception_server_bin_from(
            Some(missing_server.as_os_str()),
            Some(&sibling_adapter),
            Some(path_dir.as_os_str()),
        )
        .unwrap_err();
        assert!(
            missing_explicit
                .to_string()
                .contains("LOCALEXCEPTION_SERVER_BIN is not a file"),
            "{missing_explicit}"
        );

        // Sibling binary beside the adapter resolves without PATH.
        let found_sibling =
            localexception_server_bin_from(None, Some(&sibling_adapter), None).unwrap();
        assert_eq!(found_sibling, sibling_server);

        // PATH lookup resolves when no sibling exists.
        let isolated_adapter = empty_dir.join("localexception-agent-adapter");
        let found_path = localexception_server_bin_from(
            None,
            Some(&isolated_adapter),
            Some(path_dir.as_os_str()),
        )
        .unwrap();
        assert_eq!(found_path, path_server);

        // Empty profile with neither sibling nor PATH binary fails closed with clear guidance.
        let err = localexception_server_bin_from(
            None,
            Some(&isolated_adapter),
            Some(empty_dir.as_os_str()),
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("localexception-server was not found")
                && err.to_string().contains("LOCALEXCEPTION_SERVER_BIN"),
            "{err}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    struct FaultRelay {
        url: String,
        drop_tx: tokio::sync::broadcast::Sender<()>,
        connections: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        task: tokio::task::JoinHandle<()>,
    }

    impl FaultRelay {
        async fn start(upstream_url: String) -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", listener.local_addr().unwrap());
            let (drop_tx, _) = tokio::sync::broadcast::channel::<()>(16);
            let drop_tx_bg = drop_tx.clone();
            let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let connections_bg = connections.clone();
            let task = tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    connections_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let upstream = upstream_url.clone();
                    let mut drop_rx = drop_tx_bg.subscribe();
                    tokio::spawn(async move {
                        let Ok(client_ws) = tokio_tungstenite::accept_async(stream).await else {
                            return;
                        };
                        let Ok((server_ws, _)) =
                            connect_async_with_config(&upstream, Some(socket_config()), false)
                                .await
                        else {
                            return;
                        };
                        let (mut c_sink, mut c_stream) = client_ws.split();
                        let (mut s_sink, mut s_stream) = server_ws.split();
                        loop {
                            tokio::select! {
                                _ = drop_rx.recv() => {
                                    // Abruptly drop both halves to simulate a transient socket drop.
                                    break;
                                }
                                c_msg = c_stream.next() => {
                                    match c_msg {
                                        Some(Ok(msg)) => {
                                            if s_sink.send(msg).await.is_err() {
                                                break;
                                            }
                                        }
                                        _ => break,
                                    }
                                }
                                s_msg = s_stream.next() => {
                                    match s_msg {
                                        Some(Ok(msg)) => {
                                            if c_sink.send(msg).await.is_err() {
                                                break;
                                            }
                                        }
                                        _ => break,
                                    }
                                }
                            }
                        }
                    });
                }
            });
            Self {
                url,
                drop_tx,
                connections,
                task,
            }
        }

        fn drop_now(&self) {
            let _ = self.drop_tx.send(());
        }

        fn connection_count(&self) -> usize {
            self.connections.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn stop(self) {
            self.task.abort();
        }
    }

    fn assert_error_states_change(response: &str, context: &str) {
        let value: Value = serde_json::from_str(response).expect("error json");
        assert_eq!(value["result"]["isError"], true, "{context}: {response}");
        let text = value["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase();
        let has_state_clause = text.contains("no game or session state changed")
            || text.contains("no fighter joined")
            || text.contains("game state change is unconfirmed")
            || text.contains("no new pawn created");
        assert!(
            has_state_clause,
            "{context}: tool error must state whether game/session state changed: {text}"
        );
    }

    #[tokio::test]
    async fn mcp_auto_resumes_in_window_drops_with_zero_lost_pawns() {
        let (server, upstream_url, stop_tx) =
            parked_server(localexception_server::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 1,
                status_every_s: 0,
                ..Default::default()
            })
            .await;
        let relay = FaultRelay::start(upstream_url).await;
        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello(&relay.url, "ResumeAgent", &state)
                .await
                .unwrap(),
        );

        // Wait until seated and resume token is armed.
        let initial_pid = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                {
                    let guard = state.lock().await;
                    if guard.connected
                        && guard.resume_slot.is_some()
                        && guard.last_snapshot.is_some()
                    {
                        if let Some(pid) = guard.player_id {
                            return pid;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("initial join must seat fighter and arm resume token");

        // Drop the socket three times inside the 200-tick park window.
        for drop_idx in 1..=3u64 {
            relay.drop_now();
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    {
                        let guard = state.lock().await;
                        if guard.connected
                            && !guard.resuming
                            && guard.resume_count == drop_idx
                            && guard.last_snapshot.is_some()
                        {
                            assert_eq!(
                                guard.player_id,
                                Some(initial_pid),
                                "drop {drop_idx} must rebind the exact same pawn"
                            );
                            break;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("auto-resume failed on drop {drop_idx}"));

            let rs_reply = mcp_tool(
                &relay.url,
                &mut session,
                &state,
                "round_state",
                serde_json::json!({}),
            )
            .await;
            let rs_json: Value = serde_json::from_str(&rs_reply).unwrap();
            assert_eq!(rs_json["result"]["structuredContent"]["resumes"], drop_idx);
            assert_eq!(rs_json["result"]["structuredContent"]["resume_armed"], true);
            assert_eq!(
                rs_json["result"]["structuredContent"]["self_player_id"],
                initial_pid.to_string()
            );

            // Confirm actions still flow after resume.
            let act_reply = mcp_tool(
                &relay.url,
                &mut session,
                &state,
                "act",
                serde_json::json!({"forward": true}),
            )
            .await;
            assert!(
                tool_message(&act_reply).contains("Action queued"),
                "act after drop {drop_idx}: {act_reply}"
            );
        }

        // Clean leave clears the resume slot.
        let leave_reply = mcp_tool(
            &relay.url,
            &mut session,
            &state,
            "leave",
            serde_json::json!({}),
        )
        .await;
        assert!(!leave_reply.contains("\"isError\":true"), "{leave_reply}");
        assert!(state.lock().await.resume_slot.is_none());

        relay.stop();
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn mcp_reports_resume_rejected_plainly_outside_park_window_without_second_pawn() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let connections_bg = connections.clone();
        let expected_token = "v1.test-expired-token".to_string();
        let token_bg = expected_token.clone();
        let peer = tokio::spawn(async move {
            // Connection 1: issue Welcome with resume token, then drop socket abruptly.
            let (sock1, _) = listener.accept().await.unwrap();
            connections_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut ws1 = tokio_tungstenite::accept_async(sock1).await.unwrap();
            let hello1 = ws1.next().await.unwrap().unwrap();
            assert!(matches!(
                serde_json::from_str::<ClientMessage>(hello1.to_text().unwrap()).unwrap(),
                ClientMessage::Hello { resume: Some(ref t), .. } if t.is_empty()
            ));
            let welcome = ServerMessage::Welcome {
                player_id: Some(uuid::Uuid::from_u128(501)),
                role: Role::Agent,
                mode_name: protocol::default_mode_name(),
                playlist: protocol::default_playlist(),
                resume: Some(token_bg.clone()),
                body: Some(protocol::BodyKind::Human),
                duck: true,
                fun_metrics: false,
                world_presentation: false,
            };
            ws1.send(Message::Text(
                serde_json::to_string(&welcome).unwrap().into(),
            ))
            .await
            .unwrap();
            drop(ws1);

            // Connection 2: adapter presents the issued token; server rejects as expired.
            let (sock2, _) = listener.accept().await.unwrap();
            connections_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut ws2 = tokio_tungstenite::accept_async(sock2).await.unwrap();
            let hello2 = ws2.next().await.unwrap().unwrap();
            assert!(matches!(
                serde_json::from_str::<ClientMessage>(hello2.to_text().unwrap()).unwrap(),
                ClientMessage::Hello { resume: Some(ref t), .. } if t == &token_bg
            ));
            let reject = ServerMessage::Error {
                code: "resume_rejected".into(),
                message: "The previous pawn is gone.".into(),
            };
            ws2.send(Message::Text(
                serde_json::to_string(&reject).unwrap().into(),
            ))
            .await
            .unwrap();
            let _ = ws2.send(Message::Close(None)).await;

            // Ensure no third connection (no silent second pawn / retry loop).
            let third =
                tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept())
                    .await;
            assert!(third.is_err(), "must not retry after resume_rejected");
        });

        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello_with_backoff(&url, "Expired", &state, &[0, 20, 40])
                .await
                .unwrap(),
        );
        peer.await.unwrap();

        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                {
                    let guard = state.lock().await;
                    if guard
                        .connection_error
                        .as_ref()
                        .is_some_and(|e| e.code == "resume_rejected")
                    {
                        assert!(!guard.connected);
                        assert!(!guard.resuming);
                        assert!(guard.resume_slot.is_none());
                        assert_eq!(guard.resume_count, 0);
                        assert!(guard
                            .connection_error
                            .as_ref()
                            .unwrap()
                            .message
                            .contains("no new pawn created"));
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("must report resume_rejected plainly");

        assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 2);
        mcp_leave_session(&mut session, &state).await;
    }

    #[tokio::test]
    async fn mcp_never_auto_resumes_on_server_kicks() {
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
        use tokio_tungstenite::tungstenite::protocol::CloseFrame;

        for kick_code in [
            "idle_timeout",
            "rate_limited",
            "malformed",
            "address_banned",
            "address_not_allowed",
            "venue_kick",
            "server_shutdown",
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", listener.local_addr().unwrap());
            let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let connections_bg = connections.clone();
            let code_owned = kick_code.to_string();
            let peer = tokio::spawn(async move {
                let (sock, _) = listener.accept().await.unwrap();
                connections_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut ws = tokio_tungstenite::accept_async(sock).await.unwrap();
                let _hello = ws.next().await.unwrap().unwrap();
                let welcome = ServerMessage::Welcome {
                    player_id: Some(uuid::Uuid::from_u128(600)),
                    role: Role::Agent,
                    mode_name: protocol::default_mode_name(),
                    playlist: protocol::default_playlist(),
                    resume: Some("v1.kick-test-token".into()),
                    body: Some(protocol::BodyKind::Human),
                    duck: true,
                    fun_metrics: false,
                    world_presentation: false,
                };
                ws.send(Message::Text(
                    serde_json::to_string(&welcome).unwrap().into(),
                ))
                .await
                .unwrap();
                let err = ServerMessage::Error {
                    code: code_owned.clone(),
                    message: format!("kicked: {code_owned}"),
                };
                ws.send(Message::Text(serde_json::to_string(&err).unwrap().into()))
                    .await
                    .unwrap();
                let close_code = if code_owned == "server_shutdown" {
                    CloseCode::Away
                } else {
                    CloseCode::Policy
                };
                let _ = ws
                    .send(Message::Close(Some(CloseFrame {
                        code: close_code,
                        reason: code_owned.into(),
                    })))
                    .await;
                let extra =
                    tokio::time::timeout(std::time::Duration::from_millis(180), listener.accept())
                        .await;
                assert!(extra.is_err(), "kick {kick_code} must never auto-resume");
            });

            let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
            let mut session = Some(
                mcp_connect_and_hello_with_backoff(&url, "Kicked", &state, &[0, 20, 40])
                    .await
                    .unwrap(),
            );
            peer.await.unwrap();

            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                loop {
                    {
                        let guard = state.lock().await;
                        if guard
                            .connection_error
                            .as_ref()
                            .is_some_and(|e| e.code == kick_code)
                        {
                            assert!(!guard.connected, "{kick_code}");
                            assert!(!guard.resuming, "{kick_code}");
                            assert!(guard.resume_slot.is_none(), "{kick_code}");
                            assert_eq!(guard.resume_attempts, 0, "{kick_code}");
                            assert_eq!(guard.resume_count, 0, "{kick_code}");
                            break;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("kick {kick_code} did not settle as disconnected"));

            assert_eq!(
                connections.load(std::sync::atomic::Ordering::SeqCst),
                1,
                "kick {kick_code} must never trigger a second TCP connection"
            );
            mcp_leave_session(&mut session, &state).await;
        }
    }

    #[tokio::test]
    async fn seeded_fault_driver_verifies_mcp_invariants() {
        fn next_u64(rng: &mut u64) -> u64 {
            let mut x = *rng;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            *rng = x;
            x
        }

        // Fixed deterministic seeds; print seed on every invariant assertion.
        for seed in [1u64, 7, 42] {
            let mut rng = seed;
            let (server, upstream_url, stop_tx) =
                parked_server(localexception_server::run::ServerOptions {
                    bind: "127.0.0.1:0".into(),
                    bots: 1,
                    seed,
                    status_every_s: 0,
                    ..Default::default()
                })
                .await;
            let relay = FaultRelay::start(upstream_url).await;
            let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
            let mut session = Some(
                mcp_connect_and_hello(&relay.url, &format!("Chaos{seed}"), &state)
                    .await
                    .unwrap(),
            );

            // Wait for seated fighter + loadout + resume token.
            let initial_pid = tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    {
                        let guard = state.lock().await;
                        if guard.connected && guard.resume_slot.is_some() && guard.loadout.is_some()
                        {
                            if let Some(pid) = guard.player_id {
                                let seated = guard.last_snapshot.as_ref().is_some_and(|s| {
                                    s["players"].as_array().is_some_and(|ps| {
                                        ps.iter()
                                            .any(|p| p["id"].as_str() == Some(&pid.to_string()))
                                    })
                                });
                                if seated {
                                    return pid;
                                }
                            }
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("seed={seed}: initial seat timed out"));

            // 1. Notifications produce zero bytes; ping returns empty {}; unknown tool returns -32602.
            let mut notif_out = Vec::new();
            apply_mcp_line(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &relay.url,
                &mut session,
                &state,
                &mut notif_out,
            )
            .await
            .unwrap();
            assert!(
                notif_out.is_empty(),
                "seed={seed}: notification must emit no response"
            );

            let mut ping_out = Vec::new();
            apply_mcp_line(
                r#"{"jsonrpc":"2.0","id":10,"method":"ping"}"#,
                &relay.url,
                &mut session,
                &state,
                &mut ping_out,
            )
            .await
            .unwrap();
            let ping_json: Value = serde_json::from_slice(&ping_out).unwrap();
            assert_eq!(ping_json["result"], serde_json::json!({}), "seed={seed}");

            let mut unknown_out = Vec::new();
            apply_mcp_line(
                r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}"#,
                &relay.url,
                &mut session,
                &state,
                &mut unknown_out,
            )
            .await
            .unwrap();
            let unknown_json: Value = serde_json::from_slice(&unknown_out).unwrap();
            assert_eq!(unknown_json["error"]["code"], -32602, "seed={seed}");

            // 2. Seeded fault schedule: shuffle fault order by seed.
            let mut faults = vec![0u8, 1, 2, 3, 4];
            for i in (1..faults.len()).rev() {
                let j = (next_u64(&mut rng) as usize) % (i + 1);
                faults.swap(i, j);
            }
            let mut expected_resumes = 0u64;
            for fault in faults {
                match fault {
                    0 => {
                        // In-window socket drop: zero lost pawns.
                        relay.drop_now();
                        expected_resumes += 1;
                        tokio::time::timeout(std::time::Duration::from_secs(5), async {
                            loop {
                                {
                                    let guard = state.lock().await;
                                    if guard.connected
                                        && !guard.resuming
                                        && guard.resume_count == expected_resumes
                                        && guard.last_snapshot.is_some()
                                    {
                                        assert_eq!(
                                            guard.player_id,
                                            Some(initial_pid),
                                            "seed={seed}: drop lost pawn"
                                        );
                                        break;
                                    }
                                }
                                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                            }
                        })
                        .await
                        .unwrap_or_else(|_| panic!("seed={seed}: in-window drop failed to resume"));
                    }
                    1 => {
                        // Mistyped calls: refused, never coerced, explicit state-change wording.
                        for (tool, args) in [
                            ("act", serde_json::json!({"fire": "yes"})),
                            ("get_events", serde_json::json!({"since": -1})),
                            ("get_events", serde_json::json!({"clear": "yes"})),
                            ("speak", serde_json::json!({"text": "hi", "extra": 1})),
                        ] {
                            let reply =
                                mcp_tool(&relay.url, &mut session, &state, tool, args).await;
                            assert_error_states_change(
                                &reply,
                                &format!("seed={seed} mistyped {tool}"),
                            );
                        }
                    }
                    2 => {
                        // Impossible calls: unowned weapon, missing player_id, again mid-round.
                        for args in [
                            serde_json::json!({"weapon_swap": "rocket"}),
                            serde_json::json!({"look_at": {"player_id": "00000000-0000-0000-0000-000000000000"}}),
                            serde_json::json!({"again": true}),
                        ] {
                            let reply =
                                mcp_tool(&relay.url, &mut session, &state, "act", args).await;
                            assert_error_states_change(
                                &reply,
                                &format!("seed={seed} impossible act"),
                            );
                        }
                    }
                    3 => {
                        // Event-ring overflow + >2 KiB truncation: zero silent gaps.
                        let baseline = {
                            let guard = state.lock().await;
                            mcp::last_event_seq(&guard)
                        };
                        {
                            let mut guard = state.lock().await;
                            for i in 0..60u32 {
                                mcp::push_recent_event(
                                    &mut guard,
                                    serde_json::json!({"event": "synthetic_fault", "i": i}),
                                );
                            }
                            mcp::push_recent_event(
                                &mut guard,
                                serde_json::json!({
                                    "event": "oversized_fault",
                                    "blob": "x".repeat(3000)
                                }),
                            );
                        }
                        let ev_reply = mcp_tool(
                            &relay.url,
                            &mut session,
                            &state,
                            "get_events",
                            serde_json::json!({"since": baseline}),
                        )
                        .await;
                        let ev_json: Value = serde_json::from_str(&ev_reply).unwrap();
                        let sc = &ev_json["result"]["structuredContent"];
                        let dropped = sc["dropped"].as_u64().unwrap();
                        let events = sc["events"].as_array().unwrap();
                        let next_cursor = sc["next_cursor"].as_u64().unwrap();
                        assert!(dropped > 0, "seed={seed}: overflow must report dropped > 0");
                        assert_eq!(
                            sc["truncated"], true,
                            "seed={seed}: >2 KiB event must set truncated=true"
                        );
                        assert!(
                            events.iter().any(|e| e["truncated"] == true),
                            "seed={seed}: truncated event entry must carry truncated=true"
                        );
                        // Verify exact accounting: dropped + returned == total new events (zero silent gaps!).
                        assert_eq!(
                            baseline + dropped + events.len() as u64,
                            next_cursor,
                            "seed={seed}: silent event gap detected"
                        );
                        // Brief observe reports EVENTS next=N dropped=M.
                        let brief_reply = mcp_tool(
                            &relay.url,
                            &mut session,
                            &state,
                            "observe",
                            serde_json::json!({}),
                        )
                        .await;
                        let brief_text = tool_message(&brief_reply);
                        assert!(
                            brief_text.contains(&format!("EVENTS next={next_cursor}")),
                            "seed={seed}: brief missing EVENTS line: {brief_text}"
                        );
                    }
                    _ => {
                        // Respawn wait: frag naming our player_id + snapshot omitting body.
                        let mut sim_state = ToolState {
                            connected: true,
                            player_id: Some(initial_pid),
                            ..ToolState::default()
                        };
                        let frag = serde_json::to_string(&ServerMessage::Event(
                            protocol::GameEvent::Frag {
                                killer: "Bot1".into(),
                                victim: "Chaos".into(),
                                killer_score: 1,
                                killer_id: Some(uuid::Uuid::from_u128(999)),
                                victim_id: Some(initial_pid),
                                weapon: Some(protocol::WeaponType::Tack),
                                killer_team: None,
                                victim_team: None,
                            },
                        ))
                        .unwrap();
                        ingest_server_text(&mut sim_state, &frag).unwrap();
                        sim_state.last_snapshot = Some(serde_json::json!({
                            "tick": 120,
                            "players": [],
                            "round_state": "Active"
                        }));
                        let (brief, structured) = mcp::observe_brief(&mut sim_state);
                        assert!(
                            brief.contains("dead") && brief.contains("respawn"),
                            "seed={seed}: respawn wait brief: {brief}"
                        );
                        assert_eq!(structured["self_status"], "dead", "seed={seed}");
                        let act_resp = handle_mcp_request(
                            McpRequest {
                                jsonrpc: "2.0".into(),
                                id: Some(Value::from(1)),
                                method: "tools/call".into(),
                                params: Some(serde_json::json!({
                                    "name": "act",
                                    "arguments": {"forward": true}
                                })),
                            },
                            &mut sim_state,
                        );
                        let resp_str = serde_json::to_string(&act_resp.response).unwrap();
                        assert!(
                            resp_str.contains("dead") && resp_str.contains("respawn"),
                            "seed={seed}: {resp_str}"
                        );
                        assert_error_states_change(&resp_str, &format!("seed={seed} respawn wait"));
                    }
                }
            }

            // 3. Clean leave then explicit join works and re-arms resume.
            let leave_reply = mcp_tool(
                &relay.url,
                &mut session,
                &state,
                "leave",
                serde_json::json!({}),
            )
            .await;
            assert!(
                !leave_reply.contains("\"isError\":true"),
                "seed={seed}: {leave_reply}"
            );
            let join_reply = mcp_tool(
                &relay.url,
                &mut session,
                &state,
                "join",
                serde_json::json!({"name": format!("ChaosRejoin{seed}")}),
            )
            .await;
            assert!(
                tool_message(&join_reply).contains("Joined as"),
                "seed={seed}: rejoin failed: {join_reply}"
            );
            assert!(
                state.lock().await.resume_slot.is_some(),
                "seed={seed}: rejoin must arm a fresh resume token"
            );
            assert!(relay.connection_count() >= 3, "seed={seed}");

            mcp_leave_session(&mut session, &state).await;
            relay.stop();
            stop_tx.send(()).unwrap();
            server.await.unwrap().unwrap();
        }

        // 4. Full room (`match_full` on a 2-seat Duel server filled by 2 bots):
        //    join fails cleanly with match_full and explicit state-change wording,
        //    and observe never stays stuck in "connecting".
        let full_config = localexception_server::sim::MatchConfig {
            rules: localexception_server::rules::RuleSet::new(protocol::GameMode::Duel, &[], false)
                .unwrap(),
            ..Default::default()
        };
        let (full_server, full_url, full_stop) =
            parked_server(localexception_server::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 2,
                status_every_s: 0,
                match_config: Some(full_config),
                ..Default::default()
            })
            .await;
        let full_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut full_session: Option<McpWsSession> = None;
        let join_full = mcp_tool(
            &full_url,
            &mut full_session,
            &full_state,
            "join",
            serde_json::json!({"name": "ThirdSeat"}),
        )
        .await;
        assert!(join_full.contains("match_full"), "{join_full}");
        assert_error_states_change(&join_full, "full room join");
        let obs_full = mcp_tool(
            &full_url,
            &mut full_session,
            &full_state,
            "observe",
            serde_json::json!({}),
        )
        .await;
        assert!(
            tool_message(&obs_full).contains("disconnected")
                && tool_message(&obs_full).contains("match_full"),
            "full room observe must never stay connecting: {obs_full}"
        );
        mcp_leave_session(&mut full_session, &full_state).await;
        full_stop.send(()).unwrap();
        full_server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn mcp_round_end_and_leave_deliver_bounded_tagged_debriefs_over_real_server() {
        let match_config = localexception_server::sim::MatchConfig {
            warmup_ticks: 2,
            time_limit_ticks: Some(25),
            end_delay_ticks: 20,
            compliance_ping_ticks: None,
            boss_spawn_ticks: None,
            rules: localexception_server::rules::RuleSet::new(protocol::GameMode::Duel, &[], false)
                .unwrap(),
            ..Default::default()
        };

        let (server, url, stop_tx) = parked_server(localexception_server::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 1,
            status_every_s: 0,
            match_config: Some(match_config),
            ..Default::default()
        })
        .await;

        let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello(&url, "DebriefAgent", &state)
                .await
                .unwrap(),
        );

        // Wait until round 1 ends and the terminal record refreshes the debrief.
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            loop {
                {
                    let guard = state.lock().await;
                    if let Some(d) = &guard.latest_debrief {
                        if d.structured["identity"]["status"]["value"] == "complete" {
                            break;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("round 1 must end and produce a complete debrief");

        let round_state_reply = mcp_tool(
            &url,
            &mut session,
            &state,
            "round_state",
            serde_json::json!({}),
        )
        .await;
        let round_state_json: Value = serde_json::from_str(&round_state_reply).unwrap();
        let debrief_json = &round_state_json["result"]["structuredContent"]["debrief"];
        assert!(debrief_json.is_object(), "round_state must retain debrief");
        assert_eq!(debrief_json["trigger"]["value"], "round_end");
        assert_eq!(debrief_json["identity"]["mode"]["value"], "duel");
        assert_eq!(debrief_json["identity"]["ticks_per_second"]["value"], 20);
        assert_eq!(debrief_json["identity"]["status"]["value"], "complete");
        assert!(debrief_json["identity"]["session_id"]["value"].is_string());
        debrief::assert_all_facts_tagged(debrief_json);

        let events_reply = mcp_tool(
            &url,
            &mut session,
            &state,
            "get_events",
            serde_json::json!({}),
        )
        .await;
        assert!(
            events_reply.contains("round_debrief"),
            "get_events must include round_debrief: {events_reply}"
        );
        {
            let guard = state.lock().await;
            let summary = &guard.latest_debrief.as_ref().unwrap().summary;
            assert!(
                summary.len() <= debrief::MAX_DEBRIEF_TEXT_BYTES,
                "compact debrief exceeded 1 KB: {}",
                summary.len()
            );
        }

        // Wait for round 2 to start: round_state.debrief must clear, then a fresh record arrives.
        tokio::time::timeout(std::time::Duration::from_secs(8), async {
            loop {
                {
                    let guard = state.lock().await;
                    if guard.latest_debrief.is_none()
                        && guard.record.as_ref().is_some_and(|r| r.round >= 2)
                    {
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("round 2 must clear prior debrief and deliver a fresh record");

        let cleared_round_state: Value = serde_json::from_str(
            &mcp_tool(
                &url,
                &mut session,
                &state,
                "round_state",
                serde_json::json!({}),
            )
            .await,
        )
        .unwrap();
        assert!(
            cleared_round_state["result"]["structuredContent"]["debrief"].is_null(),
            "debrief must clear once next round starts"
        );

        // Leave while seated with a record: leave returns compact content + structuredContent.
        let leave_reply =
            mcp_tool(&url, &mut session, &state, "leave", serde_json::json!({})).await;
        let leave_json: Value = serde_json::from_str(&leave_reply).unwrap();
        let leave_text = leave_json["result"]["content"][0]["text"]
            .as_str()
            .expect("leave compact text");
        let leave_structured = &leave_json["result"]["structuredContent"];
        assert!(
            leave_text.starts_with("DEBRIEF trigger=leave"),
            "leave must return compact debrief text: {leave_text}"
        );
        assert!(
            leave_text.len() <= debrief::MAX_DEBRIEF_TEXT_BYTES,
            "leave compact debrief exceeded 1 KB: {}",
            leave_text.len()
        );
        assert_eq!(leave_structured["trigger"]["value"], "leave");
        assert_eq!(leave_structured["identity"]["round"]["value"], 2);
        debrief::assert_all_facts_tagged(leave_structured);

        // round_state still retains the leave debrief until the next join.
        let after_leave_rs: Value = serde_json::from_str(
            &mcp_tool(
                &url,
                &mut session,
                &state,
                "round_state",
                serde_json::json!({}),
            )
            .await,
        )
        .unwrap();
        assert_eq!(
            after_leave_rs["result"]["structuredContent"]["debrief"]["trigger"]["value"],
            "leave"
        );

        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn mcp_debrief_perception_honesty_across_ffa_team_and_sabotage_fixtures() {
        use localexception_server::interest::{redact, Sense};
        use localexception_server::rules::{RuleSet, SabotageConfig};
        use localexception_server::sim::{GameState, MapKind, MatchConfig};

        // 1. Live in-process servers for FFA, TDM (team), and Sabotage verify
        //    real-socket debrief delivery, mode metadata, bounds, and source tags.
        let cases: &[(&str, MapKind, protocol::GameMode, usize)] = &[
            ("ffa", MapKind::ArenaDuel, protocol::GameMode::Ffa, 2),
            ("tdm", MapKind::ArenaDuel, protocol::GameMode::Tdm, 3),
            (
                "sabotage",
                MapKind::Sector9,
                protocol::GameMode::Sabotage,
                3,
            ),
        ];

        for &(expected_mode, map_kind, game_mode, bots) in cases {
            let match_config = MatchConfig {
                warmup_ticks: 2,
                time_limit_ticks: Some(25),
                end_delay_ticks: 25,
                compliance_ping_ticks: None,
                boss_spawn_ticks: None,
                rules: RuleSet::new(game_mode, &[], false).unwrap(),
                sabotage: SabotageConfig {
                    muster_ticks: 2,
                    live_ticks: 22,
                    round_end_ticks: 20,
                    swap_end_ticks: 20,
                    ..SabotageConfig::default()
                },
                ..MatchConfig::default()
            };

            let (server, url, stop_tx) = parked_server(localexception_server::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                map: map_kind,
                bots,
                status_every_s: 0,
                match_config: Some(match_config),
                ..Default::default()
            })
            .await;

            let state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
            let mut session = Some(
                mcp_connect_and_hello(&url, "HonestAgent", &state)
                    .await
                    .unwrap(),
            );

            // Wait for at least one record and then leave (or round end).
            tokio::time::timeout(std::time::Duration::from_secs(8), async {
                loop {
                    {
                        let guard = state.lock().await;
                        if guard.latest_debrief.is_some()
                            || (guard.record.is_some()
                                && guard.last_snapshot.is_some()
                                && guard.map.is_some())
                        {
                            break;
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("{expected_mode} server must deliver record and snapshot"));

            let leave_reply =
                mcp_tool(&url, &mut session, &state, "leave", serde_json::json!({})).await;
            let leave_json: Value = serde_json::from_str(&leave_reply).unwrap();
            let text = leave_json["result"]["content"][0]["text"]
                .as_str()
                .expect("debrief text");
            let structured = &leave_json["result"]["structuredContent"];
            assert!(
                text.len() <= debrief::MAX_DEBRIEF_TEXT_BYTES,
                "{expected_mode} compact debrief exceeded 1 KB"
            );
            assert_eq!(
                structured["identity"]["mode"]["value"], expected_mode,
                "{expected_mode} debrief mode mismatch: {structured}"
            );
            if expected_mode == "tdm" || expected_mode == "sabotage" {
                assert!(
                    structured["outcome"]["self_team"]["value"].is_string(),
                    "{expected_mode} debrief must include self_team: {structured}"
                );
            }
            // No booth facts or raw rival coordinates ever appear in a fighter debrief.
            let raw_json = serde_json::to_string(structured).unwrap();
            assert!(
                !raw_json.contains("\"booth\""),
                "{expected_mode}: {raw_json}"
            );
            assert!(
                !raw_json.contains("\"solids\""),
                "{expected_mode}: {raw_json}"
            );
            assert!(!raw_json.contains("\"x\":"), "{expected_mode}: {raw_json}");
            debrief::assert_all_facts_tagged(structured);

            stop_tx.send(()).unwrap();
            server.await.unwrap().unwrap();
        }

        // 2. Direct perception-honesty check across FFA, TDM, and Sabotage:
        //    only messages delivered to this fighter's socket enter ToolState;
        //    hidden rivals' withheld weapons/positions and opposing team side calls
        //    never enter the debrief.
        for (mode, map_kind) in [
            (protocol::GameMode::Ffa, MapKind::ArenaDuel),
            (protocol::GameMode::Tdm, MapKind::ArenaDuel),
            (protocol::GameMode::Sabotage, MapKind::Sector9),
        ] {
            let config = MatchConfig {
                rules: RuleSet::new(mode, &[], false).unwrap(),
                ..MatchConfig::default()
            };
            let mut sim = GameState::with_map(map_kind, false);
            sim.apply_config(config);
            let me_id = uuid::Uuid::new_v4();
            let rival_id = uuid::Uuid::new_v4();
            sim.add_player(me_id, "Viewer".into(), Role::Agent);
            sim.add_player(rival_id, "HiddenRival".into(), Role::Agent);
            sim.start_round();
            if let Some(rival) = sim.players.iter_mut().find(|p| p.id == rival_id) {
                rival.x = -35.0;
                rival.z = -35.0;
                rival.weapon = protocol::WeaponType::Rail;
            }
            if let Some(me) = sim.players.iter_mut().find(|p| p.id == me_id) {
                me.x = 35.0;
                me.z = 35.0;
            }
            let mut tool_state = ToolState::default();
            let welcome = serde_json::to_string(&ServerMessage::Welcome {
                player_id: Some(me_id),
                role: Role::Agent,
                mode_name: "Scrap League".into(),
                playlist: map_kind.name().into(),
                resume: None,
                body: Some(protocol::BodyKind::Human),
                duck: true,
                fun_metrics: false,
                world_presentation: false,
            })
            .unwrap();
            ingest_server_text(&mut tool_state, &welcome).unwrap();
            ingest_server_text(
                &mut tool_state,
                &serde_json::to_string(&sim.map_info()).unwrap(),
            )
            .unwrap();

            // Redact the hidden rival row the exact way the server's interest filter does.
            let mut filtered = sim.snapshot();
            for row in &mut filtered.players {
                if row.id == rival_id {
                    *row = redact(row, Sense::Hidden);
                }
            }
            ingest_server_text(
                &mut tool_state,
                &serde_json::to_string(&ServerMessage::Snapshot(filtered)).unwrap(),
            )
            .unwrap();

            let debrief = debrief::build_debrief(&debrief::DebriefInput {
                trigger: "leave",
                player_id: Some(me_id),
                session_name: Some("Viewer"),
                record: tool_state.record.as_ref(),
                last_snapshot: tool_state.last_snapshot.as_ref(),
                map: tool_state.map.as_ref(),
                log: &tool_state.round_log,
            });
            let serialized = serde_json::to_string(&debrief.structured).unwrap();
            assert!(!serialized.contains("SECRET_ENEMY_PLAN"));
            assert!(
                !serialized.contains("\"rail\""),
                "hidden rival gun must not leak in {mode:?}: {serialized}"
            );
            assert!(
                !serialized.contains("HiddenRival"),
                "unperceived rival must not be named in {mode:?}: {serialized}"
            );
            debrief::assert_all_facts_tagged(&debrief.structured);
        }
    }

    #[test]
    fn scripted_bot_decide_every_ticks_cli_parsing_and_validation() {
        let parsed = Args::try_parse_from([
            "localexception-agent-adapter",
            "scripted-bot",
            "--decide-every-ticks",
            "100",
        ])
        .expect("valid decide-every-ticks");
        match parsed.command {
            Commands::ScriptedBot {
                decide_every_ticks, ..
            } => assert_eq!(decide_every_ticks, 100),
            other => panic!("expected ScriptedBot, got {other:?}"),
        }
        assert!(Args::try_parse_from([
            "localexception-agent-adapter",
            "scripted-bot",
            "--decide-every-ticks",
            "0",
        ])
        .is_err());
    }

    #[tokio::test]
    async fn mcp_leased_intent_executes_at_20hz_and_yields_to_act_and_cancel_over_live_server() {
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(localexception_server::run::run_server(
            localexception_server::run::ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 1,
                seed: 42,
                status_every_s: 0,
                ..Default::default()
            },
            async {
                let _ = stop_rx.await;
            },
            Some(ready_tx),
        ));
        let url = format!("ws://{}", ready_rx.await.unwrap());
        let tool_state = std::sync::Arc::new(tokio::sync::Mutex::new(ToolState::default()));
        let mut session = Some(
            mcp_connect_and_hello(&url, "IntentRunner", &tool_state)
                .await
                .unwrap(),
        );

        let mut seated = false;
        for _ in 0..60 {
            {
                let st = tool_state.lock().await;
                if st.connected
                    && st.player_id.is_some()
                    && st.map.is_some()
                    && st.last_snapshot.is_some()
                {
                    seated = true;
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(seated, "adapter never seated on live loopback server");

        let mut out = Vec::new();
        let intent_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "intent",
                "arguments": {"kind": "engage", "seq": 1, "lease_ticks": 40}
            }
        });
        apply_mcp_line(
            &intent_req.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .unwrap();
        let reply: Value = serde_json::from_slice(&out).unwrap();
        assert_ne!(
            reply["result"]["isError"],
            serde_json::json!(true),
            "{reply}"
        );
        assert_eq!(reply["result"]["structuredContent"]["seq"], 1);

        let mut saw_intent_actions = false;
        for _ in 0..100 {
            if tool_state.lock().await.intent.sources.intent >= 2 {
                saw_intent_actions = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(
            saw_intent_actions,
            "20 Hz executor never sent intent actions"
        );

        out.clear();
        let act_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {"name": "act", "arguments": {"forward": false, "fire": false}}
        });
        apply_mcp_line(
            &act_req.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .unwrap();
        let act_reply: Value = serde_json::from_slice(&out).unwrap();
        assert_ne!(act_reply["result"]["isError"], serde_json::json!(true));
        {
            let st = tool_state.lock().await;
            assert!(st.intent.active.is_none());
            assert_eq!(st.intent.sources.raw, 1);
            assert!(st.recent_events.iter().any(|ev| {
                ev["event"] == "intent_ended" && ev["reason"] == "overridden_by_act"
            }));
        }

        out.clear();
        let goto_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {"name": "intent", "arguments": {"kind": "goto", "seq": 2, "x": 0.0, "z": 0.0, "lease_ticks": 40}}
        });
        apply_mcp_line(
            &goto_req.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .unwrap();
        out.clear();
        let cancel_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {"name": "intent", "arguments": {"kind": "cancel", "seq": 3}}
        });
        apply_mcp_line(
            &cancel_req.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .unwrap();
        let cancel_reply: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(
            cancel_reply["result"]["structuredContent"]["status"],
            "cancelled"
        );

        out.clear();
        let rs_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "tools/call",
            "params": {"name": "round_state", "arguments": {}}
        });
        apply_mcp_line(
            &rs_req.to_string(),
            &url,
            &mut session,
            &tool_state,
            &mut out,
        )
        .await
        .unwrap();
        let rs_reply: Value = serde_json::from_slice(&out).unwrap();
        let rs = &rs_reply["result"]["structuredContent"];
        assert!(rs["action_sources"]["intent"].as_u64().unwrap() >= 2);
        assert_eq!(rs["action_sources"]["raw"], 1);

        mcp_leave_session(&mut session, &tool_state).await;
        let _ = stop_tx.send(());
        server.await.unwrap().unwrap();
    }
}
