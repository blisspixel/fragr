use crate::protocol::{ClientMessage, Role, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Mutex, OwnedSemaphorePermit, Semaphore};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{accept_hdr_async_with_config, tungstenite::Message};
use uuid::Uuid;

type ServerSocket = tokio_tungstenite::WebSocketStream<TcpStream>;

// Transport diagnostics may contain peer-provided bytes. Only stable local
// categories belong in the operator log, including for wrapped errors.
fn connection_error_class(error: &(dyn std::error::Error + 'static)) -> &'static str {
    if error.is::<tokio_tungstenite::tungstenite::Error>() {
        "websocket"
    } else if error.is::<std::io::Error>() {
        "io"
    } else if error.is::<serde_json::Error>() {
        "json"
    } else {
        "session"
    }
}

/// Leave each write immediately. The default waits to coalesce a short tail.
pub(crate) fn disable_nagle(stream: &TcpStream) {
    if let Err(error) = stream.set_nodelay(true) {
        tracing::warn!("could not disable Nagle: {error}");
    }
}

/// Bound the kernel send buffer of a game socket. Left to autotuning, Linux
/// grows it to 4 MiB, which hides a slow reader's backlog from its writer for
/// tens of seconds: every send completes while the picture goes stale. Bounded,
/// the writer blocks within a fraction of a second, the backlog stays in the
/// outbound queue where a newer world replaces an unsent one, and the age of
/// the oldest unsent frame is known. Status probes share this socket and are
/// small.
pub(crate) fn bound_send_buffer(stream: &TcpStream) {
    if let Err(error) = socket2::SockRef::from(stream).set_send_buffer_size(SEND_BUFFER_BYTES) {
        tracing::warn!("could not bound the socket send buffer: {error}");
    }
}

/// Tracing target for the host's audit trail: joins, rejects, kicks and bans.
/// Never log a ticket, resume token or secret under it.
pub const AUDIT_TARGET: &str = "localexception_server::audit";

/// What a session writer counts into: its traffic and, only when a harness
/// measures, the shared writer probe.
struct WriterMeters {
    traffic: Arc<crate::metrics::ClientTraffic>,
    probe: Option<Arc<WriterProbe>>,
}

/// How a session writer treats its socket: when it gives up, and what it sends.
#[derive(Debug, Clone, Copy)]
struct WriterPolicy {
    /// One send, from its start, may take this long.
    send_timeout: Duration,
    /// A queued frame older than this, counted from when the tick queued it,
    /// closes the socket instead of being sent: that reader's picture is
    /// already this stale, and every later frame waits behind it.
    stale_after: Duration,
    /// A ping the reader has not answered for this long closes the socket:
    /// what was sent before it is at least this stale on the reader's side.
    read_behind_after: Duration,
    /// After a `MapInfo` or `Mission`, how long the reader may build the
    /// level without reading before either close applies.
    load_grace: Duration,
    world_presentation: bool,
    /// This reader applies snapshot deltas (`DELTA_GAMEPLAY_VERSION`).
    deltas: bool,
}

/// A client stops reading while it builds a level from a `MapInfo` or
/// `Mission`. From the writer taking that message until the client answers a
/// ping sent after it, or the window ends, neither the unanswered-ping close
/// nor the frame-age close applies. Frames that waited out a load age from
/// its end, so a client that comes back is not closed for the wait itself.
struct LoadGrace {
    traffic: Arc<crate::metrics::ClientTraffic>,
    window: Duration,
    /// The window's end and the ping clock when it opened.
    open: Option<(std::time::Instant, u64)>,
    /// Only the first negotiated MapInfo gets the fixed first-draw window.
    first_draw: Option<u32>,
    /// When the last window closed.
    resumed_at: Option<std::time::Instant>,
}

impl LoadGrace {
    fn begin(&mut self, now: std::time::Instant) {
        self.open = Some((now + self.window, self.traffic.now_us()));
    }

    fn later_boundary(&mut self, map: Option<u32>, now: std::time::Instant) {
        if let Some(first) = self.first_draw {
            // Repeated facts for the same initial world cannot extend its
            // deadline, even if the viewer never sends a receipt. Replacing
            // that world abandons the old draw and starts an ordinary load.
            if !self.traffic.first_world_presented() && map.is_none_or(|id| id == first) {
                return;
            }
            self.first_draw = None;
        }
        self.begin(now);
    }

    /// Whether a load window is open at `now`; closes it once it is over.
    fn active(&mut self, now: std::time::Instant) -> bool {
        if let Some((until, since)) = self.open {
            let finished = if self.first_draw.is_some() {
                self.traffic.first_world_presented()
            } else {
                self.traffic.answered_since(since)
            };
            if now < until && !finished {
                return true;
            }
            self.open = None;
            self.resumed_at = Some(now.min(until));
        }
        false
    }

    fn until(&self) -> Option<std::time::Instant> {
        self.open.map(|(until, _)| until)
    }

    /// When a frame queued at `queued_at` starts to age.
    fn clock(&self, queued_at: std::time::Instant) -> std::time::Instant {
        self.resumed_at
            .map_or(queued_at, |resumed| resumed.max(queued_at))
    }
}

/// The last world this writer put on its socket. The stream is ordered and
/// reliable, so it is the world the reader holds next: the tick's delta is
/// safe to send when that world is its base. When it is not (the world in
/// between was replaced unsent), the writer diffs against the world it holds
/// here instead of resending the whole world to a reader whose link is
/// already short. Only a reader with no world gets one whole.
struct SentWorld {
    deltas: bool,
    tick: Option<u64>,
    /// The broadcast that carried the world behind `tick`, shared with every
    /// other queue. Kept only for a reader that applies deltas.
    held: Option<Arc<Broadcast>>,
}

impl SentWorld {
    fn new(deltas: bool) -> Self {
        Self {
            deltas,
            tick: None,
            held: None,
        }
    }

    /// The text to send for a shared broadcast, and how it was chosen.
    fn choose<'a>(
        &mut self,
        broadcast: &'a Arc<Broadcast>,
    ) -> (std::borrow::Cow<'a, str>, WorldFrame) {
        use std::borrow::Cow;
        let whole = (Cow::Borrowed(broadcast.text()), WorldFrame::Whole);
        let Some(world) = broadcast.world() else {
            self.boundary(broadcast.message());
            return whole;
        };
        let (held_tick, held) = (self.tick.replace(world.tick), self.held.take());
        if !self.deltas {
            return whole;
        }
        self.held = Some(Arc::clone(broadcast));
        // The tick's delta is from the tick's previous world. A reader that
        // holds a fighter's view of that tick holds a different world.
        let held_whole = held.as_ref().is_some_and(|held| !held.is_view());
        if let Some(delta) = world
            .delta
            .as_ref()
            .filter(|delta| held_whole && held_tick == Some(delta.base))
        {
            return (Cow::Borrowed(&delta.text), WorldFrame::Delta);
        }
        // The tick already tried this base and kept no delta: it would not
        // be shorter here either.
        let Some(held) = held.filter(|_| held_tick != world.tried) else {
            return whole;
        };
        let started = std::time::Instant::now();
        let full = broadcast.text();
        match crate::protocol::delta::encode_text(held.text(), full, full.len()) {
            Some(text) => (Cow::Owned(text), WorldFrame::Rebased(started.elapsed())),
            None => whole,
        }
    }

    /// A targeted world is not the shared one a delta names, and a targeted
    /// map or mission starts a new world.
    fn targeted(&mut self, message: &ServerMessage) {
        if matches!(message, ServerMessage::Snapshot(_)) {
            self.forget();
        }
        self.boundary(message);
    }

    fn boundary(&mut self, message: &ServerMessage) {
        if matches!(
            message,
            ServerMessage::MapInfo { .. } | ServerMessage::Mission { .. }
        ) {
            self.forget();
        }
    }

    fn forget(&mut self) {
        self.tick = None;
        self.held = None;
    }
}

/// Owns the socket's write half. Sends queued messages and a ping on a fixed
/// cadence. Returns the sink so a kick can still send its reason and close.
async fn run_outbound_writer<S>(
    mut sink: S,
    mut rx: WsRx,
    shutdown: watch::Sender<StopSignal>,
    limits: WriterPolicy,
    ping_every: Duration,
    mut stop: tokio::sync::oneshot::Receiver<()>,
    meters: WriterMeters,
) -> S
where
    S: futures_util::Sink<Message> + Unpin,
{
    let WriterMeters { traffic, probe } = meters;
    let mut sent_world = SentWorld::new(limits.deltas);
    let mut first_draw_requested = limits.world_presentation;
    let mut grace = LoadGrace {
        traffic: Arc::clone(&traffic),
        window: limits.load_grace,
        open: None,
        first_draw: None,
        resumed_at: None,
    };
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + ping_every, ping_every);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let mut first_map_sent = None;
        let (frame, stale_at) = tokio::select! {
            delivery = rx.recv() => {
                let Some(delivery) = delivery else { break };
                let taken = std::time::Instant::now();
                if let Some(probe) = &probe {
                    probe.taken(delivery.queued_at, taken);
                }
                match delivery.frame.message() {
                    ServerMessage::MapInfo { map_id, .. } if first_draw_requested => {
                        first_draw_requested = false;
                        first_map_sent = Some(*map_id);
                        grace.begin(taken);
                        grace.first_draw = Some(*map_id);
                    }
                    ServerMessage::MapInfo { map_id, .. } => grace.later_boundary(Some(*map_id), taken),
                    ServerMessage::Mission { .. } => grace.later_boundary(None, taken),
                    _ => {}
                }
                let mut stale_at = grace.clock(delivery.queued_at) + limits.stale_after;
                if grace.active(taken) {
                    stale_at = stale_at.max(grace.until().unwrap_or(stale_at));
                }
                if taken >= stale_at {
                    tracing::info!(
                        age_ms = taken.saturating_duration_since(delivery.queued_at).as_millis() as u64,
                        "outbound frame went stale; closing slow reader"
                    );
                    if let Some(probe) = &probe {
                        probe.went_stale(taken);
                    }
                    break;
                }
                let json = match delivery.frame {
                    // Materialize the selected full/delta payload once for
                    // this writer, never serialize a shared broadcast again.
                    Outbound::Shared(broadcast) => {
                        let (text, frame) = sent_world.choose(&broadcast);
                        let json = text.into_owned();
                        if let Some(probe) = &probe {
                            probe.shared(json.len(), frame);
                        }
                        json
                    }
                    Outbound::Targeted(message) => {
                        sent_world.targeted(&message);
                        let Ok(json) = serde_json::to_string(&message) else {
                            tracing::warn!("Failed to serialize outbound server message; dropping client send");
                            break;
                        };
                        if let Some(probe) = &probe {
                            probe.encoded(taken.elapsed(), json.len());
                        }
                        json
                    }
                };
                (Message::Text(json.into()), Some(stale_at))
            }
            _ = ping.tick() => {
                let now = std::time::Instant::now();
                if let Some(behind) = traffic
                    .read_behind()
                    .filter(|behind| *behind >= limits.read_behind_after && !grace.active(now))
                {
                    tracing::info!(
                        behind_ms = behind.as_millis() as u64,
                        "reader has not answered a ping; closing with idle_timeout"
                    );
                    if let Some(probe) = &probe {
                        probe.fell_behind(now);
                    }
                    shutdown.send_if_modified(|signal| {
                        if *signal == StopSignal::Open {
                            *signal = StopSignal::Idle;
                            true
                        } else {
                            false
                        }
                    });
                    break;
                }
                (Message::Ping(traffic.ping_payload().into()), None)
            }
            _ = &mut stop => return sink,
        };
        let text_bytes = match &frame {
            Message::Text(text) => Some(text.len()),
            _ => None,
        };
        let sending = std::time::Instant::now();
        // A text frame must be on its way before it goes stale, however fresh
        // it was when taken. A ping has the plain send timeout.
        let allowed = stale_at.map_or(limits.send_timeout, |stale_at| {
            stale_at.saturating_duration_since(sending)
        });
        if let Some(map_id) = first_map_sent {
            // Arm at the write: a local viewer can echo before the sending
            // task resumes. A failed write retires the socket anyway.
            traffic.first_world_sent(map_id);
        }
        match tokio::time::timeout(allowed, sink.send(frame)).await {
            Ok(Ok(())) => {}
            outcome => {
                let now = std::time::Instant::now();
                let stale = outcome.is_err() && stale_at.is_some();
                if stale {
                    tracing::info!("outbound frame went stale while sending; closing slow reader");
                }
                if let Some(probe) = &probe {
                    if stale {
                        probe.went_stale(now);
                    } else {
                        probe.send_failed(now);
                    }
                }
                break;
            }
        }
        if let Some(bytes) = text_bytes {
            traffic.sent(bytes);
            if let Some(probe) = &probe {
                probe.sent(sending.elapsed());
            }
        }
    }
    // A venue close already told the reader why. A stalled write must not
    // replace that with a quiet network drop.
    shutdown.send_if_modified(|signal| {
        if *signal == StopSignal::Open {
            *signal = StopSignal::Quiet;
            true
        } else {
            false
        }
    });
    sink
}

/// How a live socket is asked to stop. Quiet is a network drop. Venue is the
/// desk, and it removes the pawn even when resume was armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopSignal {
    Open,
    Quiet,
    Venue {
        banned: bool,
    },
    /// Duel winner-stays: the loser's socket closes with `duel_seat_passed`.
    SeatPassed,
    /// The writer saw a ping go unanswered too long: `idle_timeout`.
    Idle,
    /// The server is shutting down cleanly (`SIGTERM`, `Ctrl+C`, or idle exit).
    Shutdown,
}

/// One text frame is a hello, an action, or a short spoken line. 64 KiB is
/// far above that and far below the crate default of 64 MiB.
const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const MAX_FRAME_BYTES: usize = 64 * 1024;
/// Must stay above tungstenite's 128 KiB write buffer. A full buffer drops the
/// slow reader instead of storing the match in memory.
const MAX_WRITE_BUFFER_BYTES: usize = 512 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CONNECTIONS: usize = 64;

pub(crate) const fn connection_cap() -> usize {
    MAX_CONNECTIONS
}
/// In-flight `GET /status` reads. A probe does not take a game slot, and a
/// slower reader than this is closed so it cannot pin a file descriptor.
const MAX_STATUS_PROBES: usize = 8;
/// WebSocket refusals after the game slots are full. Extra attempts are
/// dropped. A refusal does not keep the pre-hello permit.
const MAX_REJECTION_HANDSHAKES: usize = 8;
/// Sixteen agents plus the playtest observer share 127.0.0.1. A household
/// or a LAN behind one address needs that same headroom. The global cap
/// still stops one address from holding every slot.
const MAX_CONNECTIONS_PER_IP: usize = 32;

pub(crate) const fn address_cap() -> usize {
    MAX_CONNECTIONS_PER_IP
}
pub const OUTBOUND_QUEUE_CAPACITY: usize = 64;
const OUTBOUND_SEND_TIMEOUT: Duration = Duration::from_secs(2);
/// A queued frame this old closes its socket (#492). Two and a half seconds is
/// fifty ticks: past any healthy link, including a join's geometry on a thin
/// one, and far short of the half a minute a slow reader used to linger.
const OUTBOUND_STALE_AFTER: Duration = Duration::from_millis(2500);
/// The kernel send buffer of each game socket; see `bound_send_buffer`.
const SEND_BUFFER_BYTES: usize = 64 * 1024;
/// A displayed frame can send one action. 256 per second covers a fast
/// monitor. A tighter flood is dropped before it reaches the tick queue.
const INBOUND_PER_SEC: f32 = 256.0;
const INBOUND_BURST: f32 = 64.0;
/// Inbound bytes a session may send, beside the message count: a frame may be
/// 64 KiB, so 256 of them a second would be 16 MiB the server reads and
/// parses. A human sends about 120 actions of under 1 KiB a second and an
/// agent far fewer, so 128 KiB a second with four whole frames of burst is
/// several times what any honest client needs.
const INBOUND_BYTES_PER_SEC: f32 = 128.0 * 1024.0;
const INBOUND_BYTES_BURST: f32 = 4.0 * MAX_FRAME_BYTES as f32;
/// Frames dropped for bytes fill their own strike level: one a second is
/// forgiven, and past this many more the session closes `rate_limited`.
const BYTE_FLOOD_DRAIN_PER_SEC: f32 = 1.0;
const BYTE_FLOOD_LIMIT: f32 = 16.0;

/// The server pings every open session on this cadence. Every WebSocket
/// client answers a ping while it reads, so a quiet spectator stays live,
/// the answer times the round trip each fighter's `ping` reports, and an
/// answer that does not come shows how far behind the stream a reader is.
const PING_EVERY: Duration = Duration::from_secs(1);
/// A ping unanswered this long closes the socket with `idle_timeout` (#492):
/// the reader has not read what the server sent that long ago, wherever
/// those bytes now sit (its own receive buffer, the kernel's send buffer or
/// the path). A client that stops reading and answering entirely is closed
/// the same way, so this is also the idle rule. Longer than the frame-age
/// bound so a client's one long frame hitch, which it then reads past, is
/// not a disconnect.
const READ_BEHIND_AFTER: Duration = Duration::from_secs(4);
/// After the server sends a `MapInfo` or `Mission`, the Godot client builds
/// the level on its main thread and stops reading until it is done. For
/// this long, or until it answers a ping sent after that message, neither
/// the unanswered-ping close nor the frame-age close applies. The longest
/// frame measured after a spectator joined M09, M14, M19 or Still Here was
/// 0.2 s headless and 0.48 s with the Vulkan renderer (warm caches, Ryzen 7
/// 7840U); 30 s leaves room for a cold pipeline cache on a slow machine and
/// matches the roughly 29 s a stalled reader survived before #492.
const LOAD_GRACE: Duration = Duration::from_secs(30);
/// Dropped messages fill a strike level that drains at this rate. A client
/// that renders uncapped sends one action per frame, so only a sustained rate
/// far above any display (more than 4352 per second) grows the level.
const FLOOD_DRAIN_PER_SEC: f32 = 4096.0;
/// Past this level the session closes with `rate_limited`.
const FLOOD_LIMIT: f32 = 8192.0;
/// Unreadable frames: binary, or text that is not a JSON object with a string
/// `type`. One a second is forgiven. Sixteen more closes with `malformed`.
const JUNK_DRAIN_PER_SEC: f32 = 1.0;
const JUNK_LIMIT: f32 = 16.0;

/// Per-session liveness and conduct bounds. Tests shrink them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SessionLimits {
    pub ping_every: Duration,
    pub read_behind_after: Duration,
    pub load_grace: Duration,
    pub flood_drain_per_sec: f32,
    pub flood_limit: f32,
    pub junk_drain_per_sec: f32,
    pub junk_limit: f32,
    pub byte_flood_drain_per_sec: f32,
    pub byte_flood_limit: f32,
}

impl Default for SessionLimits {
    fn default() -> Self {
        Self {
            ping_every: PING_EVERY,
            read_behind_after: READ_BEHIND_AFTER,
            load_grace: LOAD_GRACE,
            flood_drain_per_sec: FLOOD_DRAIN_PER_SEC,
            flood_limit: FLOOD_LIMIT,
            junk_drain_per_sec: JUNK_DRAIN_PER_SEC,
            junk_limit: JUNK_LIMIT,
            byte_flood_drain_per_sec: BYTE_FLOOD_DRAIN_PER_SEC,
            byte_flood_limit: BYTE_FLOOD_LIMIT,
        }
    }
}

/// A leaky counter. Strikes add, time drains, and past the limit it trips.
#[derive(Debug)]
struct Strikes {
    level: f32,
    updated: std::time::Instant,
}

impl Strikes {
    fn new(now: std::time::Instant) -> Self {
        Self {
            level: 0.0,
            updated: now,
        }
    }

    fn add(&mut self, now: std::time::Instant, drain_per_sec: f32, limit: f32) -> bool {
        let elapsed = now.saturating_duration_since(self.updated).as_secs_f32();
        self.updated = now;
        self.level = (self.level - elapsed * drain_per_sec).max(0.0) + 1.0;
        self.level > limit
    }
}

/// Why the server ended a live session. Each has a stable wire code.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kick {
    Idle,
    RateLimited,
    Malformed,
    Refused(crate::access::Verdict),
    /// The venue desk removed this socket. `banned` reuses the address refusal.
    Venue {
        banned: bool,
    },
    /// Duel winner-stays: this fighter lost and passed the seat to the line.
    SeatPassed,
    /// The server is shutting down cleanly.
    Shutdown,
}

impl Kick {
    fn code(&self) -> &'static str {
        match self {
            Kick::Idle => "idle_timeout",
            Kick::RateLimited => "rate_limited",
            Kick::Malformed => "malformed",
            Kick::Refused(verdict) => verdict.code().unwrap_or("address_banned"),
            Kick::Venue { banned: true } => "address_banned",
            Kick::Venue { banned: false } => "venue_kick",
            Kick::SeatPassed => "duel_seat_passed",
            Kick::Shutdown => "server_shutdown",
        }
    }

    fn message(&self) -> &'static str {
        match self {
            Kick::Idle => "No reply from this client. Connection closed.",
            Kick::RateLimited => "Too many messages. Connection closed.",
            Kick::Malformed => "Unreadable messages. Connection closed.",
            Kick::Refused(_) => refusal_message(self.code()),
            Kick::Venue { banned: true } => refusal_message("address_banned"),
            Kick::Venue { banned: false } => "The venue asked you to step outside.",
            Kick::SeatPassed => "Winner stays. You are back in the line.",
            Kick::Shutdown => "Server is shutting down.",
        }
    }

    /// Only a silent network keeps a resumable pawn. Abuse and bans remove it.
    fn removes_pawn(&self) -> bool {
        !matches!(self, Kick::Idle)
    }

    fn audit_event(&self) -> &'static str {
        match self {
            Kick::Refused(crate::access::Verdict::Banned { .. }) | Kick::Venue { banned: true } => {
                "ban"
            }
            Kick::SeatPassed => "seat_passed",
            Kick::Shutdown => "server_shutdown",
            _ => "kick",
        }
    }

    fn close_code(&self) -> tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode {
        use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
        match self {
            Kick::Shutdown => CloseCode::Away,
            _ => CloseCode::Policy,
        }
    }
}

/// Refuse a hello outside the contract this process can speak.
/// A value above `implemented` is too new on every door. A value below
/// `required` lacks the map's floor. Shared rooms set those bounds equal.
fn version_refusal(
    kind: &str,
    offered: u32,
    required: u32,
    implemented: u32,
) -> Option<ServerMessage> {
    if offered >= required && offered <= implemented {
        return None;
    }
    let code = if kind == "gameplay" {
        "unsupported_gameplay"
    } else {
        "unsupported_geometry"
    };
    let message = if offered > implemented {
        format!("This server speaks {kind} version {implemented}.")
    } else {
        format!(
            "This server requires {kind} version {required}; update your client. \
             Download a matching client from {} and check the archive against SHA256SUMS.txt.",
            crate::protocol::RELEASES_URL
        )
    };
    Some(ServerMessage::Error {
        code: code.into(),
        message,
    })
}

fn refusal_message(code: &str) -> &'static str {
    match code {
        "address_limit" => "Too many connections from this address.",
        "address_banned" => "This server does not accept connections from this address.",
        "address_not_allowed" => "This server only accepts listed addresses.",
        _ => "This server is not taking more connections.",
    }
}

/// Text that is not even a JSON object with a string `type`. A well-formed
/// message of a type this server does not know is ignored, not junk, so a
/// newer client is never closed for it.
fn is_junk(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Envelope {
        #[serde(rename = "type")]
        _kind: String,
    }
    serde_json::from_str::<Envelope>(text).is_err()
}

/// Callsigns come from the client. Bound and escape them for the log.
fn audit_name(name: &str) -> String {
    name.chars().take(32).collect()
}

fn audit_reject(peer: std::net::SocketAddr, code: &str) {
    tracing::info!(target: AUDIT_TARGET, event = "reject", peer = %peer, code);
}

/// Two token buckets per session: messages and bytes.
struct InboundBudget {
    tokens: f32,
    bytes: f32,
    updated: std::time::Instant,
}

/// What the budget made of one inbound frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Budgeted {
    Allowed,
    /// Over the message rate.
    TooMany,
    /// Over the byte rate.
    TooLarge,
}

impl InboundBudget {
    fn new() -> Self {
        Self {
            tokens: INBOUND_BURST,
            bytes: INBOUND_BYTES_BURST,
            updated: std::time::Instant::now(),
        }
    }

    fn allow(&mut self, size: usize) -> Budgeted {
        let now = std::time::Instant::now();
        let elapsed = now.saturating_duration_since(self.updated).as_secs_f32();
        self.updated = now;
        self.tokens = (self.tokens + elapsed * INBOUND_PER_SEC).min(INBOUND_BURST);
        self.bytes = (self.bytes + elapsed * INBOUND_BYTES_PER_SEC).min(INBOUND_BYTES_BURST);
        let size = size as f32;
        if self.tokens < 1.0 {
            Budgeted::TooMany
        } else if self.bytes < size {
            Budgeted::TooLarge
        } else {
            self.tokens -= 1.0;
            self.bytes -= size;
            Budgeted::Allowed
        }
    }
}

#[allow(clippy::result_large_err)]
fn accept_limited(
    stream: TcpStream,
    origins: &[String],
) -> impl std::future::Future<Output = Result<ServerSocket, tokio_tungstenite::tungstenite::Error>>
{
    let origins = origins.to_vec();
    accept_hdr_async_with_config(
        stream,
        // The handshake callback returns the refusal response itself.
        #[allow(clippy::result_large_err)]
        move |request: &http::Request<()>, response: http::Response<()>| {
            let origin = request
                .headers()
                .get(http::header::ORIGIN)
                .map(|value| value.to_str().unwrap_or(""));
            if crate::admission_bounds::origin_allowed(&origins, origin) {
                Ok(response)
            } else {
                Err(forbidden_origin())
            }
        },
        Some(websocket_limits()),
    )
}

fn forbidden_origin() -> http::Response<Option<String>> {
    http::Response::builder()
        .status(http::StatusCode::FORBIDDEN)
        .body(Some("origin refused".to_string()))
        .unwrap_or_else(|_| http::Response::new(None))
}

fn websocket_limits() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(8 * 1024)
        .max_message_size(Some(MAX_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
        .max_write_buffer_size(MAX_WRITE_BUFFER_BYTES)
}

struct Admission {
    global: Arc<Semaphore>,
    /// Connections that have not taken a game slot yet, including the status
    /// peek. Capped with the game slots so a pre-hello flood stays bounded.
    probes: Arc<Semaphore>,
    /// Slow status body reads. Separate from `probes` so a status hold does
    /// not block a player handshake.
    status_slots: Arc<Semaphore>,
    /// Explanations for connections that did not get a game slot.
    rejections: Arc<Semaphore>,
    per_ip: std::sync::Arc<std::sync::Mutex<HashMap<IpAddr, usize>>>,
    max_per_ip: usize,
    handshake_timeout: Duration,
    hello_timeout: Duration,
    limits: SessionLimits,
}

struct AdmissionPermit {
    ip: IpAddr,
    per_ip: std::sync::Arc<std::sync::Mutex<HashMap<IpAddr, usize>>>,
    _global: tokio::sync::OwnedSemaphorePermit,
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        let mut counts = self
            .per_ip
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(count) = counts.get_mut(&self.ip) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&self.ip);
            }
        }
    }
}

impl Admission {
    fn standard() -> Self {
        Self::new(
            MAX_CONNECTIONS,
            MAX_CONNECTIONS_PER_IP,
            HANDSHAKE_TIMEOUT,
            HELLO_TIMEOUT,
        )
    }

    fn new(
        max_connections: usize,
        max_per_ip: usize,
        handshake_timeout: Duration,
        hello_timeout: Duration,
    ) -> Self {
        let cap = max_connections.max(1);
        Self {
            global: Arc::new(Semaphore::new(cap)),
            probes: Arc::new(Semaphore::new(cap)),
            status_slots: Arc::new(Semaphore::new(MAX_STATUS_PROBES)),
            rejections: Arc::new(Semaphore::new(MAX_REJECTION_HANDSHAKES)),
            per_ip: std::sync::Arc::new(std::sync::Mutex::new(HashMap::new())),
            max_per_ip: max_per_ip.max(1),
            handshake_timeout,
            hello_timeout,
            limits: SessionLimits::default(),
        }
    }

    fn try_admit(self: &std::sync::Arc<Self>, ip: IpAddr) -> Result<AdmissionPermit, &'static str> {
        let global = Arc::clone(&self.global)
            .try_acquire_owned()
            .map_err(|_| "connection_limit")?;
        let mut counts = self
            .per_ip
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let count = counts.entry(ip).or_insert(0);
        if *count >= self.max_per_ip {
            return Err("address_limit");
        }
        *count += 1;
        Ok(AdmissionPermit {
            ip,
            per_ip: std::sync::Arc::clone(&self.per_ip),
            _global: global,
        })
    }
}

/// Refuse a hello: audit it, then send the reason and close.
async fn reject_connection(
    sink: futures_util::stream::SplitSink<ServerSocket, Message>,
    stream: futures_util::stream::SplitStream<ServerSocket>,
    rejection: ServerMessage,
    peer: std::net::SocketAddr,
) -> Result<(), Box<dyn std::error::Error>> {
    if let ServerMessage::Error { code, .. } = &rejection {
        audit_reject(peer, code);
    }
    close_with_error(sink, stream, rejection).await
}

/// Complete the close handshake before dropping TCP, so a client polling less
/// often than the server can still read its admission error. Bound silent peers.
async fn close_with_error(
    sink: futures_util::stream::SplitSink<ServerSocket, Message>,
    stream: futures_util::stream::SplitStream<ServerSocket>,
    rejection: ServerMessage,
) -> Result<(), Box<dyn std::error::Error>> {
    close_with_error_code(
        sink,
        stream,
        rejection,
        tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy,
        Duration::from_secs(2),
    )
    .await
}

async fn close_with_error_code(
    mut sink: futures_util::stream::SplitSink<ServerSocket, Message>,
    mut stream: futures_util::stream::SplitStream<ServerSocket>,
    rejection: ServerMessage,
    code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode,
    echo_wait: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let reason = match &rejection {
        ServerMessage::Error { code, .. } => code.clone(),
        _ => return Err("admission rejection must be an error".into()),
    };
    sink.send(Message::Text(serde_json::to_string(&rejection)?.into()))
        .await?;
    // Some clients retire queued text when a close arrives in the same poll.
    // The stable code also survives in the protocol's bounded close reason.
    sink.send(Message::Close(Some(
        tokio_tungstenite::tungstenite::protocol::CloseFrame {
            code,
            reason: reason.into(),
        },
    )))
    .await?;
    let _ = tokio::time::timeout(echo_wait, async {
        while let Some(Ok(message)) = stream.next().await {
            if message.is_close() {
                break;
            }
        }
    })
    .await;
    Ok(())
}

#[cfg(test)]
mod tests;

mod outbound;
pub use outbound::{
    channel as outbound_channel, Audience, Broadcast, Delivery, Outbound, QueueError, Queued,
    WorldFrame, WriterProbe, WriterReport, WsRx, WsTx,
};

pub struct ClientSession {
    pub id: Uuid,
    pub tx: WsTx,
    pub(crate) gameplay_version: u32,
    /// Broadcasts must follow the initial targeted geometry in this queue.
    pub(crate) initialized: bool,
    shutdown: watch::Sender<StopSignal>,
    traffic: Arc<crate::metrics::ClientTraffic>,
}

impl ClientSession {
    /// A session outside the listener, for tests: its traffic is its own.
    pub fn new(id: Uuid, tx: WsTx, gameplay_version: u32) -> Self {
        let (shutdown, _) = watch::channel(StopSignal::Open);
        let traffic = crate::metrics::ClientTraffic::new(Role::Spectator, Arc::default());
        Self::with_shutdown(id, tx, gameplay_version, shutdown, traffic)
    }

    fn with_shutdown(
        id: Uuid,
        tx: WsTx,
        gameplay_version: u32,
        shutdown: watch::Sender<StopSignal>,
        traffic: Arc<crate::metrics::ClientTraffic>,
    ) -> Self {
        Self {
            id,
            tx,
            gameplay_version,
            initialized: false,
            shutdown,
            traffic,
        }
    }

    pub(crate) fn traffic(&self) -> &crate::metrics::ClientTraffic {
        &self.traffic
    }

    pub(crate) fn request_close(&self) {
        self.shutdown.send_if_modified(|signal| {
            if *signal == StopSignal::Open {
                *signal = StopSignal::Quiet;
                true
            } else {
                false
            }
        });
    }

    /// The venue desk is removing this socket. A resume-armed pawn still leaves.
    pub(crate) fn venue_close(&self, banned: bool) {
        self.shutdown.send_replace(StopSignal::Venue { banned });
    }

    /// This fighter lost a Duel round and passes the seat to the line.
    pub(crate) fn seat_passed(&self) {
        self.shutdown.send_replace(StopSignal::SeatPassed);
    }

    /// Ask this live client to close cleanly during server shutdown or idle exit.
    pub(crate) fn shutdown_close(&self) {
        self.shutdown.send_replace(StopSignal::Shutdown);
    }

    pub(crate) fn queue_depth(&self) -> usize {
        self.tx.depth()
    }

    pub(crate) fn is_closing(&self) -> bool {
        *self.shutdown.borrow() != StopSignal::Open
    }
}

const GAME_COMMAND_CAPACITY: usize = 256;

/// In-process fanout diagnostics only. Count input at the queue boundary,
/// before the session can reject a stale sequence or a detached socket.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq, Eq)]
pub struct InputPressure {
    pub action_batches: u64,
    pub actions_received: u64,
    pub actions_deferred: u64,
    pub actions_evicted: u64,
    pub peak_deferred: usize,
    pub peak_lifecycle_backlog: usize,
    pub oldest_action_us: Option<u64>,
}

impl InputPressure {
    fn record(&mut self, batch: &Overflow, now: std::time::Instant) {
        self.peak_lifecycle_backlog = self.peak_lifecycle_backlog.max(batch.lifecycle.len());
        if let Some(first) = batch.first_action {
            let age = u64::try_from(now.duration_since(first).as_micros()).unwrap_or(u64::MAX);
            self.oldest_action_us = self.oldest_action_us.max(Some(age));
            self.action_batches += 1;
            self.actions_received += batch.received;
            let retained = batch.actions.values().map(|q| q.len()).sum::<usize>();
            self.peak_deferred = self.peak_deferred.max(retained);
            self.actions_deferred += retained as u64 + batch.evicted;
            self.actions_evicted += batch.evicted;
        }
    }
}

/// Once a socket spills, keep its next samples together until the drain.
/// One complete ingress burst fits. Beyond that, shed the oldest sample so
/// the newest held state can still reach the simulation.
#[derive(Default)]
struct Overflow {
    actions: HashMap<Uuid, std::collections::VecDeque<crate::protocol::Action>>,
    lifecycle: Vec<GameCommand>,
    first_action: Option<std::time::Instant>,
    received: u64,
    evicted: u64,
}

impl Overflow {
    fn push(&mut self, command: GameCommand) -> Result<(), mpsc::error::SendError<()>> {
        match command {
            GameCommand::Action { client_id, action } => {
                let samples = self.actions.entry(client_id).or_default();
                if samples.len() == INBOUND_BURST as usize {
                    samples.pop_front();
                    self.evicted += 1;
                }
                samples.push_back(action);
            }
            cmd if cmd.is_lifecycle() => self.lifecycle.push(cmd),
            _ => return Err(mpsc::error::SendError(())),
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct GameSender {
    tx: mpsc::Sender<GameCommand>,
    overflow: Arc<std::sync::Mutex<Overflow>>,
    probe: Option<Arc<std::sync::Mutex<InputPressure>>>,
}

pub fn game_channel() -> (GameSender, mpsc::Receiver<GameCommand>) {
    game_channel_with_probe(None)
}

pub(crate) fn game_channel_with_probe(
    probe: Option<Arc<std::sync::Mutex<InputPressure>>>,
) -> (GameSender, mpsc::Receiver<GameCommand>) {
    let (tx, rx) = mpsc::channel(GAME_COMMAND_CAPACITY);
    (
        GameSender {
            tx,
            overflow: Arc::default(),
            probe,
        },
        rx,
    )
}

impl GameSender {
    pub fn send(&self, command: GameCommand) -> Result<(), mpsc::error::SendError<()>> {
        let mut overflow = self.overflow.lock().unwrap_or_else(|e| e.into_inner());
        if self.tx.is_closed() {
            return Err(mpsc::error::SendError(()));
        }
        let queued = match &command {
            GameCommand::Action { client_id, .. } => {
                if self.probe.is_some() {
                    overflow
                        .first_action
                        .get_or_insert_with(std::time::Instant::now);
                    overflow.received += 1;
                }
                overflow.actions.contains_key(client_id)
            }
            _ => !overflow.lifecycle.is_empty() && command.is_lifecycle(),
        };
        if queued {
            return overflow.push(command);
        }
        match self.tx.try_send(command) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Closed(_)) => Err(mpsc::error::SendError(())),
            Err(mpsc::error::TrySendError::Full(cmd)) => overflow.push(cmd),
        }
    }

    /// Snapshot the FIFO boundary with the spill queues. A concurrent refill
    /// belongs to the next batch. Drop the lock before any gameplay or await.
    /// Resolve socket ownership after all pending detaches and resumes.
    pub(crate) fn drain_batch<'a>(
        &self,
        rx: &'a mut mpsc::Receiver<GameCommand>,
    ) -> impl Iterator<Item = GameCommand> + 'a {
        let (count, overflow) = {
            let mut guard = self.overflow.lock().unwrap_or_else(|e| e.into_inner());
            (rx.len(), std::mem::take(&mut *guard))
        };
        if let Some(probe) = &self.probe {
            if overflow.first_action.is_some() || !overflow.lifecycle.is_empty() {
                let now = std::time::Instant::now();
                probe
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .record(&overflow, now);
            }
        }
        let pending = overflow
            .actions
            .into_iter()
            .flat_map(|(client_id, samples)| {
                samples
                    .into_iter()
                    .map(move |action| GameCommand::Action { client_id, action })
            });
        std::iter::from_fn(move || rx.try_recv().ok())
            .take(count)
            .chain(overflow.lifecycle)
            .chain(pending)
    }
}

pub struct NetServer {
    listener: TcpListener,
    pub clients: Arc<Mutex<Vec<ClientSession>>>,
    game_tx: GameSender,
    geometry_version: u32,
    gameplay_version: u32,
    /// Shared arcade rooms drop `look_at` on a human socket. Campaign doors
    /// leave it, because the mission probe aims that way. Agents always keep it.
    client_aim: bool,
    /// This host keeps fun metrics; every Welcome says so before anyone fights.
    fun_metrics: bool,
    party_slots: Option<Arc<Semaphore>>,
    /// The mode whose fixed fighter seats `party_slots` holds: five versus
    /// five Sabotage or Duel. A full pool refuses with `match_full`.
    seat_mode: Option<crate::protocol::GameMode>,
    /// Duel seats held for the line's caller (`session::queue`).
    seat_holds: Option<crate::session::queue::SeatHolds>,
    auto_fill: bool,
    solo_run: bool,
    solo_bound_body: Option<crate::protocol::BodyKind>,
    admission: Arc<Admission>,
    status: Arc<tokio::sync::RwLock<crate::protocol::LiveStatus>>,
    join_secret: Option<std::sync::Arc<crate::join_ticket::JoinSecret>>,
    resume: std::sync::Arc<crate::resume::ResumeTable>,
    access: Option<AccessWatch>,
    traffic: Arc<crate::metrics::TrafficCounters>,
    writer_probe: Option<Arc<WriterProbe>>,
    preclass: crate::admission_bounds::PreclassGate,
    population: crate::admission_bounds::Population,
    origins: Arc<Vec<String>>,
    board_budget: crate::admission_bounds::BoardBudget,
    join_audience: Option<String>,
    spectator_tickets: bool,
    nonces: Arc<std::sync::Mutex<crate::join_ticket::NonceCache>>,
    trusted_proxies: Arc<Vec<crate::access::Network>>,
    active_sessions: Arc<std::sync::atomic::AtomicUsize>,
}

struct SessionCountGuard(Arc<std::sync::atomic::AtomicUsize>);

impl SessionCountGuard {
    fn enter(counter: Arc<std::sync::atomic::AtomicUsize>) -> Self {
        counter.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        Self(counter)
    }
}

impl Drop for SessionCountGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

type AccessWatch = watch::Receiver<Arc<crate::access::AccessPolicy>>;

pub struct JoinIdentity {
    pub client_id: Uuid,
    pub player_id: Uuid,
    pub role: Role,
    pub name: String,
    pub body: crate::protocol::BodyKind,
}

struct AutoJoinGuard {
    client_id: Uuid,
    gate: crate::bot_fill::AdmissionGate,
    game_tx: GameSender,
    resume: Arc<crate::resume::ResumeTable>,
    player_id: Option<Uuid>,
    armed: bool,
}

impl Drop for AutoJoinGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self.gate.lock().unwrap_or_else(|error| error.into_inner());
        if state.phase == crate::bot_fill::AdmissionPhase::Pending {
            state.phase = crate::bot_fill::AdmissionPhase::Cancelled;
        }
        if let Some(id) = self.player_id {
            self.resume.forget(id);
        }
        let _ = self.game_tx.send(GameCommand::CancelAutoJoin {
            client_id: self.client_id,
        });
    }
}

/// Releases a reserved seat when hello fails before the session owns it.
struct PopulationHold {
    population: crate::admission_bounds::Population,
    id: Uuid,
    spectator: bool,
    armed: bool,
}

impl PopulationHold {
    fn pawn(population: crate::admission_bounds::Population, id: Uuid) -> Self {
        Self {
            population,
            id,
            spectator: false,
            armed: true,
        }
    }

    fn spectator(population: crate::admission_bounds::Population, id: Uuid) -> Self {
        Self {
            population,
            id,
            spectator: true,
            armed: true,
        }
    }
}

impl Drop for PopulationHold {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if self.spectator {
            self.population.release_spectator(self.id);
        } else {
            self.population.release_pawn(self.id);
        }
    }
}

fn fill_rejection(reason: crate::bot_fill::FillRefusal) -> ServerMessage {
    let (code, message) = match reason {
        crate::bot_fill::FillRefusal::Full => (
            "match_full",
            "This match has ten occupied fighter seats. Join as a spectator or wait for a seat.",
        ),
        crate::bot_fill::FillRefusal::NextRound => (
            "bot_fill_next_round",
            "All fighter seats are currently committed. Watch or join at the next round.",
        ),
        crate::bot_fill::FillRefusal::Cancelled => (
            "bot_fill_cancelled",
            "Fighter admission expired. Please try joining again.",
        ),
    };
    ServerMessage::Error {
        code: code.into(),
        message: message.into(),
    }
}

pub enum GameCommand {
    PrepareAutoJoin {
        client_id: Uuid,
        gate: crate::bot_fill::AdmissionGate,
        reply: tokio::sync::oneshot::Sender<Result<(), crate::bot_fill::FillRefusal>>,
    },
    CommitAutoJoin {
        identity: JoinIdentity,
        reply: tokio::sync::oneshot::Sender<
            Result<OwnedSemaphorePermit, crate::bot_fill::FillRefusal>,
        >,
    },
    CancelAutoJoin {
        client_id: Uuid,
    },
    /// Recorded before Connected so a current human receives magazines.
    NoteClientVersion {
        client_id: Uuid,
        gameplay_version: u32,
    },
    Connected {
        id: Uuid,
        role: Role,
        name: String,
        player_id: Option<Uuid>,
        body: crate::protocol::BodyKind,
    },
    /// A fighter's requested look and accent, sent right after its join.
    Dress {
        player_id: Uuid,
        dress: crate::protocol::Dress,
    },
    Disconnected {
        id: Uuid,
    },
    Action {
        client_id: Uuid,
        action: crate::protocol::Action,
    },
    MissionReady {
        player_id: Uuid,
        ready: crate::protocol::MissionReady,
    },
    MissionContinue {
        player_id: Uuid,
        request: crate::protocol::MissionContinue,
    },
    Speak {
        player_id: Uuid,
        text: String,
    },
    SetDisplayBehavior {
        player_id: Uuid,
        behavior: String,
    },
    /// A pull on the process-local wire. Spectators use the same command.
    Board {
        client_id: Uuid,
        op: crate::protocol::BoardOp,
        board: Option<String>,
        text: Option<String>,
    },
    /// A Duel watcher joins or leaves the line for a seat.
    Queue {
        client_id: Uuid,
        wait: bool,
    },
    /// The socket died. The pawn stays until grace or an explicit leave.
    Detached {
        id: Uuid,
    },
    /// Bind an existing parked pawn. The session answers on `reply`.
    /// A dropped reply rolls the claim back inside the session.
    Resume {
        client_id: Uuid,
        player_id: Uuid,
        nonce: u64,
        role: Role,
        reply: tokio::sync::oneshot::Sender<Option<crate::resume::ResumeAccept>>,
    },
    /// The claim was delivered to this task, then the welcome never reached
    /// the socket. Restore the parked pawn and the previous token.
    AbortResume {
        client_id: Uuid,
        accepted: crate::resume::ResumeAccept,
    },
    /// Connecting address for the venue desk. Sent before the join command
    /// and never copied onto the public status line.
    NoteSeat {
        client_id: Uuid,
        peer: std::net::SocketAddr,
    },
}

impl GameCommand {
    /// Commands whose delivery owns a seat, pawn, or spectator slot. These
    /// never drop when the bounded command channel fills under flood.
    pub(crate) fn is_lifecycle(&self) -> bool {
        matches!(
            self,
            Self::PrepareAutoJoin { .. }
                | Self::CommitAutoJoin { .. }
                | Self::CancelAutoJoin { .. }
                | Self::NoteClientVersion { .. }
                | Self::Connected { .. }
                | Self::Disconnected { .. }
                | Self::Detached { .. }
                | Self::Resume { .. }
                | Self::AbortResume { .. }
                | Self::NoteSeat { .. }
        )
    }
}

/// Test readers of the command channel want the join, not the address note
/// that travels ahead of it. Production applies both, in order.
#[cfg(test)]
pub(crate) async fn skip_seat_notes(
    commands: &mut mpsc::Receiver<GameCommand>,
) -> Option<GameCommand> {
    loop {
        match commands.recv().await {
            Some(GameCommand::NoteSeat { .. } | GameCommand::NoteClientVersion { .. }) => continue,
            other => return other,
        }
    }
}

/// One line for a taken bind: the address, the next loopback port, and how to find the listener.
pub fn address_in_use_message(addr: &str) -> String {
    let port = addr.rsplit(':').next().unwrap_or("6767");
    let next = port
        .parse::<u16>()
        .ok()
        .filter(|port| (1..65535).contains(port))
        .map(|port| port + 1)
        .unwrap_or(6768);
    format!(
        "{addr} is already in use. Stop the other server or pass --bind 127.0.0.1:{next}. Find the listener with: ss -ltnp 'sport = :{port}'"
    )
}

/// `Some` when `error` is a taken bind, so the process can print the advice as its whole line.
pub fn address_in_use_line(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    fn find<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<&'a std::io::Error> {
        if let Some(io_error) = error.downcast_ref::<std::io::Error>() {
            return Some(io_error);
        }
        let mut source = error.source();
        while let Some(next) = source {
            if let Some(io_error) = next.downcast_ref::<std::io::Error>() {
                return Some(io_error);
            }
            source = next.source();
        }
        None
    }
    let io_error = find(error)?;
    (io_error.kind() == std::io::ErrorKind::AddrInUse).then(|| io_error.to_string())
}

impl NetServer {
    pub async fn bind(addr: &str, game_tx: GameSender) -> std::io::Result<Self> {
        Self::bind_with_geometry(addr, game_tx, crate::protocol::legacy_geometry_version()).await
    }

    pub async fn bind_with_geometry(
        addr: &str,
        game_tx: GameSender,
        geometry_version: u32,
    ) -> std::io::Result<Self> {
        Self::bind_with_requirements(addr, game_tx, geometry_version, 1).await
    }

    pub async fn bind_with_requirements(
        addr: &str,
        game_tx: GameSender,
        geometry_version: u32,
        gameplay_version: u32,
    ) -> std::io::Result<Self> {
        if !(1..=crate::protocol::GAMEPLAY_VERSION).contains(&gameplay_version) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unsupported server gameplay version",
            ));
        }
        if !(1..=crate::protocol::GEOMETRY_VERSION).contains(&geometry_version) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unsupported server geometry version",
            ));
        }
        let listener = match TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    address_in_use_message(addr),
                ));
            }
            Err(error) => return Err(error),
        };
        tracing::info!(target: crate::logging::STARTUP_TARGET, "WebSocket server listening on {}", addr);

        Ok(Self {
            listener,
            clients: Arc::new(Mutex::new(Vec::new())),
            game_tx,
            geometry_version,
            gameplay_version,
            client_aim: false,
            fun_metrics: false,
            solo_run: false,
            seat_mode: None,
            seat_holds: None,
            auto_fill: false,
            solo_bound_body: None,
            party_slots: (gameplay_version >= crate::protocol::MISSION_GAMEPLAY_VERSION)
                .then(|| Arc::new(Semaphore::new(crate::protocol::MISSION_PARTY_LIMIT))),
            admission: Arc::new(Admission::standard()),
            status: Arc::new(tokio::sync::RwLock::new(
                crate::protocol::LiveStatus::default(),
            )),
            join_secret: None,
            resume: std::sync::Arc::new(crate::resume::ResumeTable::new()),
            access: None,
            traffic: Arc::default(),
            writer_probe: None,
            preclass: crate::admission_bounds::PreclassGate::new(),
            population: crate::admission_bounds::Population::default(),
            origins: Arc::new(Vec::new()),
            board_budget: crate::admission_bounds::BoardBudget::default(),
            join_audience: None,
            spectator_tickets: false,
            nonces: Arc::new(std::sync::Mutex::new(
                crate::join_ticket::NonceCache::default(),
            )),
            trusted_proxies: Arc::new(Vec::new()),
            active_sessions: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        })
    }

    /// Trust `X-Forwarded-For` headers only from these proxy networks.
    pub fn set_trusted_proxies(&mut self, proxies: Vec<crate::access::Network>) {
        self.trusted_proxies = Arc::new(proxies);
    }

    /// Live socket tasks still draining (including their shutdown close frames).
    pub(crate) fn active_sessions(&self) -> Arc<std::sync::atomic::AtomicUsize> {
        Arc::clone(&self.active_sessions)
    }

    pub(crate) fn share_population(&mut self, population: crate::admission_bounds::Population) {
        self.population = population;
    }

    pub(crate) fn set_admission_policy(
        &mut self,
        audience: Option<String>,
        origins: Vec<String>,
        spectator_tickets: bool,
    ) {
        self.join_audience = audience;
        self.origins = Arc::new(origins);
        self.spectator_tickets = spectator_tickets;
    }

    /// Refuse listed addresses before a slot or seat, and close live sessions
    /// whose address a later edit bans.
    pub fn set_access(&mut self, access: AccessWatch) {
        self.access = Some(access);
    }

    pub(crate) fn share_resume(&mut self, resume: std::sync::Arc<crate::resume::ResumeTable>) {
        self.resume = resume;
    }

    pub(crate) fn set_auto_fill(&mut self) {
        self.auto_fill = true;
    }

    pub(crate) fn set_join_secret(
        &mut self,
        secret: std::sync::Arc<crate::join_ticket::JoinSecret>,
    ) {
        self.join_secret = Some(secret);
    }

    /// Payload totals for every session this listener admits, closed ones included.
    pub fn traffic_totals(&self) -> Arc<crate::metrics::TrafficCounters> {
        Arc::clone(&self.traffic)
    }

    /// Time every session writer's queue residence, encoding and socket send.
    /// Only a measuring harness sets this.
    pub fn set_writer_probe(&mut self, probe: Arc<WriterProbe>) {
        self.writer_probe = Some(probe);
    }

    /// Share the match line the tick loop refreshes. `GET /status` reads it.
    pub fn share_status(&mut self, status: Arc<tokio::sync::RwLock<crate::protocol::LiveStatus>>) {
        self.status = status;
    }

    /// Shrink the public caps for a test. Call it before `accept_loop`.
    #[cfg(test)]
    pub(crate) fn tighten_admission(
        &mut self,
        max_connections: usize,
        max_per_ip: usize,
        handshake_timeout: Duration,
        hello_timeout: Duration,
    ) {
        self.admission = Arc::new(Admission::new(
            max_connections,
            max_per_ip,
            handshake_timeout,
            hello_timeout,
        ));
    }

    /// Shrink liveness and conduct bounds for a test. Call it after
    /// `tighten_admission` and before `accept_loop`.
    #[cfg(test)]
    pub(crate) fn tighten_session(&mut self, limits: SessionLimits) {
        let admission = &self.admission;
        let mut replacement = Admission::new(
            admission.global.available_permits(),
            admission.max_per_ip,
            admission.handshake_timeout,
            admission.hello_timeout,
        );
        replacement.limits = limits;
        replacement.probes = Arc::clone(&admission.probes);
        replacement.status_slots = Arc::clone(&admission.status_slots);
        replacement.rejections = Arc::clone(&admission.rejections);
        self.admission = Arc::new(replacement);
    }

    /// Shrink in-flight status reads for a test. Call it before `accept_loop`.
    #[cfg(test)]
    pub(crate) fn tighten_status_slots(&mut self, slots: usize) {
        let admission = std::sync::Arc::get_mut(&mut self.admission)
            .expect("admission is still private to this listener");
        admission.status_slots = Arc::new(Semaphore::new(slots.max(1)));
    }

    /// Shrink refusal handshakes for a test. Zero drops a full server's extra
    /// connections without an explanation. Call it before `accept_loop`.
    #[cfg(test)]
    pub(crate) fn tighten_rejection_slots(&mut self, slots: usize) {
        let admission = std::sync::Arc::get_mut(&mut self.admission)
            .expect("admission is still private to this listener");
        admission.rejections = Arc::new(Semaphore::new(slots));
    }

    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.listener.local_addr()
    }

    /// A shared arcade room makes the human aim with yaw and pitch.
    pub(crate) fn require_client_aim(&mut self) {
        self.client_aim = true;
    }

    /// Tell every joining connection, in its Welcome, that this host keeps
    /// fun metrics (`fun_metrics.rs`).
    pub fn announce_fun_metrics(&mut self) {
        self.fun_metrics = true;
    }

    /// A shared arcade room, and an arena rule set, speak a contract above
    /// capability 4. That must not install the four-seat mission party.
    pub(crate) fn open_arena_seats(&mut self) {
        if !self.solo_run {
            self.party_slots = None;
        }
    }

    /// Rule bots and network fighters share the same bounded permit pool.
    pub(crate) fn set_fighter_seats(
        &mut self,
        slots: Arc<Semaphore>,
        mode: crate::protocol::GameMode,
    ) {
        self.party_slots = Some(slots);
        self.seat_mode = Some(mode);
    }

    /// The Duel line's seat holds, shared with the session that calls.
    pub(crate) fn set_seat_holds(&mut self, holds: crate::session::queue::SeatHolds) {
        self.seat_holds = Some(holds);
    }

    /// Only a completed admission consumes the run's lifetime combat seat.
    pub(crate) fn reserve_solo_run(&mut self) -> std::io::Result<()> {
        if self.gameplay_version < crate::protocol::CONTINUES_GAMEPLAY_VERSION {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "solo run requires continue capability",
            ));
        }
        self.solo_run = true;
        self.party_slots = Some(Arc::new(Semaphore::new(1)));
        Ok(())
    }

    pub(crate) fn set_solo_bound_body(&mut self, body: Option<crate::protocol::BodyKind>) {
        self.solo_bound_body = body;
    }

    pub async fn accept_loop(self) {
        loop {
            match self.listener.accept().await {
                Ok((mut stream, addr)) => {
                    // A snapshot is often one full segment plus a short tail.
                    // Nagle holds that tail until the ACK, which on a quiet
                    // LAN is the delay a player calls lag. Status probes use
                    // this same socket.
                    disable_nagle(&stream);
                    bound_send_buffer(&stream);
                    tracing::debug!("New connection from {}", addr);
                    let game_tx = self.game_tx.clone();
                    let clients = self.clients.clone();
                    let geometry_version = self.geometry_version;
                    let gameplay_version = self.gameplay_version;
                    let client_aim = self.client_aim;
                    let fun_metrics = self.fun_metrics;
                    let party_slots = self.party_slots.clone();
                    let solo_run = self.solo_run;
                    let seat_mode = self.seat_mode;
                    let seat_holds = self.seat_holds.clone();
                    let auto_fill = self.auto_fill;
                    let solo_bound_body = self.solo_bound_body;
                    let admission = Arc::clone(&self.admission);
                    let status = Arc::clone(&self.status);
                    let handshake_timeout = admission.handshake_timeout;
                    let hello_timeout = admission.hello_timeout;
                    let join_secret = self.join_secret.clone();
                    let resume_table = std::sync::Arc::clone(&self.resume);
                    let access = self.access.clone();
                    let traffic = Arc::clone(&self.traffic);
                    let writer_probe = self.writer_probe.clone();
                    let preclass_gate = self.preclass.clone();
                    let population = self.population.clone();
                    let origins = Arc::clone(&self.origins);
                    let board_budget = self.board_budget.clone();
                    let join_audience = self.join_audience.clone();
                    let spectator_tickets = self.spectator_tickets;
                    let nonces = Arc::clone(&self.nonces);
                    let trusted_proxies = Arc::clone(&self.trusted_proxies);
                    let active_sessions = Arc::clone(&self.active_sessions);

                    tokio::spawn(async move {
                        let Ok(probe) = Arc::clone(&admission.probes).try_acquire_owned() else {
                            return;
                        };
                        let raw_peer_ip = addr.ip().to_canonical();
                        let effective_ip =
                            peek_forwarded_ip(&stream, raw_peer_ip, &trusted_proxies).await;
                        let addr = std::net::SocketAddr::new(effective_ip, addr.port());
                        let verdict =
                            access
                                .as_ref()
                                .map_or(crate::access::Verdict::Admit, |policy| {
                                    policy
                                        .borrow()
                                        .check(addr.ip(), crate::join_ticket::unix_now())
                                });
                        if let Some(code) = verdict.code() {
                            drop(probe);
                            audit_refusal(addr, &verdict);
                            // Same bound as a full server: the explanation does not
                            // take a game slot. A banned or unlisted flood must not
                            // sit on the match cap for the handshake timeout.
                            if let Ok(_rejection) =
                                Arc::clone(&admission.rejections).try_acquire_owned()
                            {
                                reject_before_hello(stream, code, handshake_timeout, &origins)
                                    .await;
                            }
                            return;
                        }
                        let Ok(preclass) =
                            preclass_gate.try_acquire(addr.ip(), std::time::Instant::now())
                        else {
                            return;
                        };
                        let status_slots = Arc::clone(&admission.status_slots);
                        let Some(probe) = serve_status_if_requested(
                            &mut stream,
                            &status,
                            status_slots,
                            probe,
                            &preclass_gate,
                            addr.ip(),
                            raw_peer_ip,
                        )
                        .await
                        else {
                            drop(preclass);
                            return;
                        };
                        drop(probe);
                        drop(preclass);
                        let permit = match admission.try_admit(addr.ip()) {
                            Ok(permit) => permit,
                            Err(code) => {
                                audit_reject(addr, code);
                                if let Ok(_rejection) =
                                    Arc::clone(&admission.rejections).try_acquire_owned()
                                {
                                    reject_before_hello(stream, code, handshake_timeout, &origins)
                                        .await;
                                }
                                return;
                            }
                        };
                        let limits = admission.limits;
                        let _session_guard = SessionCountGuard::enter(active_sessions);
                        if let Err(e) = handle_connection(
                            stream,
                            game_tx,
                            clients,
                            HelloPolicy {
                                status,
                                required_geometry: geometry_version,
                                required_gameplay: gameplay_version,
                                client_aim,
                                fun_metrics,
                                party_slots,
                                solo_run,
                                seat_mode,
                                seat_holds,
                                auto_fill,
                                solo_bound_body,
                                handshake_timeout,
                                hello_timeout,
                                join_secret,
                                resume: resume_table,
                                peer: addr,
                                access,
                                limits,
                                traffic,
                                writer_probe,
                                population,
                                origins,
                                board_budget,
                                join_audience,
                                spectator_tickets,
                                nonces,
                            },
                        )
                        .await
                        {
                            tracing::warn!(
                                class = connection_error_class(e.as_ref()),
                                "Connection failed"
                            );
                        }
                        drop(permit);
                    });
                }
                Err(e) => {
                    tracing::error!("Accept error: {}", e);
                }
            }
        }
    }
}

/// Maximum HTTP header bytes peeked when resolving a trusted proxy's forwarded IP.
const PROXY_HEADER_PEEK_BYTES: usize = 4096;

/// Resolve the real client IP from `X-Forwarded-For` when the TCP peer is a
/// configured trusted reverse proxy. Untrusted peers always keep their socket IP.
///
/// Walks `X-Forwarded-For` hops strictly right-to-left and returns the first
/// valid IP not in `trusted`. Client-prepended spoofed or malformed leftmost
/// tokens are ignored once a valid untrusted hop is reached. If the rightmost
/// hop itself is missing or unparseable, falls back to `peer`.
pub(crate) fn resolve_forwarded_ip(
    headers_bytes: &[u8],
    peer: IpAddr,
    trusted: &[crate::access::Network],
) -> IpAddr {
    let canonical_peer = peer.to_canonical();
    if trusted.is_empty() || !trusted.iter().any(|net| net.contains(canonical_peer)) {
        return canonical_peer;
    }
    let header_end = headers_bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(headers_bytes.len());
    let Ok(text) = std::str::from_utf8(&headers_bytes[..header_end]) else {
        return canonical_peer;
    };
    let mut xff_tokens: Vec<&str> = Vec::new();
    for line in text.split("\r\n").skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("x-forwarded-for") {
            for raw in value.split(',') {
                let token = raw.trim();
                if !token.is_empty() {
                    xff_tokens.push(token);
                }
            }
        }
    }
    let mut last_trusted: Option<IpAddr> = None;
    for token in xff_tokens.into_iter().rev() {
        let Ok(ip) = token.parse::<IpAddr>() else {
            return last_trusted.unwrap_or(canonical_peer);
        };
        let ip = ip.to_canonical();
        if !trusted.iter().any(|net| net.contains(ip)) {
            return ip;
        }
        last_trusted = Some(ip);
    }
    last_trusted.unwrap_or(canonical_peer)
}

fn has_forwarded_header(headers_bytes: &[u8]) -> bool {
    let header_end = headers_bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(headers_bytes.len());
    let Ok(text) = std::str::from_utf8(&headers_bytes[..header_end]) else {
        return false;
    };
    text.split("\r\n").skip(1).any(|line| {
        line.split_once(':').is_some_and(|(name, _)| {
            let name = name.trim();
            name.eq_ignore_ascii_case("x-forwarded-for") || name.eq_ignore_ascii_case("forwarded")
        })
    })
}

async fn peek_forwarded_ip(
    stream: &TcpStream,
    peer: IpAddr,
    trusted: &[crate::access::Network],
) -> IpAddr {
    let canonical_peer = peer.to_canonical();
    if trusted.is_empty() || !trusted.iter().any(|net| net.contains(canonical_peer)) {
        return canonical_peer;
    }
    let mut buf = [0u8; PROXY_HEADER_PEEK_BYTES];
    let mut seen = 0usize;
    let deadline = tokio::time::Instant::now() + STATUS_CLASSIFY_BUDGET;
    while tokio::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, stream.peek(&mut buf)).await {
            Ok(Ok(n)) if n > seen => {
                seen = n;
                if seen >= PROXY_HEADER_PEEK_BYTES
                    || buf[..seen].windows(4).any(|w| w == b"\r\n\r\n")
                {
                    break;
                }
            }
            Ok(Ok(0)) => break,
            Ok(Ok(_)) => {
                tokio::time::sleep(Duration::from_millis(10).min(remaining)).await;
            }
            Ok(Err(_)) | Err(_) => break,
        }
    }
    resolve_forwarded_ip(&buf[..seen], canonical_peer, trusted)
}

/// How long a new socket may sit before its first bytes decide status or a
/// game handshake. The desktop probe connects and writes on a later frame.
const STATUS_CLASSIFY_BUDGET: Duration = Duration::from_millis(1000);

/// `Some(true)` once the bytes are a status GET. `Some(false)` once they are
/// anything else. `None` while the first line is still too short to tell,
/// including a `GET /status` whose next byte has not arrived yet.
fn classify_opening(buf: &[u8]) -> Option<bool> {
    if buf.len() < 4 {
        return None;
    }
    if !buf.starts_with(b"GET ") {
        return Some(false);
    }
    const PREFIX: &[u8] = b"GET /status";
    if buf.len() < PREFIX.len() {
        return None;
    }
    if !buf.starts_with(PREFIX) {
        return Some(false);
    }
    match buf.get(PREFIX.len()) {
        None => None,
        Some(b' ' | b'?' | b'\r' | b'\n') => Some(true),
        Some(_) => Some(false),
    }
}

/// `None` when this TCP connection was a status probe and has been answered
/// or closed. `Some` returns the pre-hello permit for a game handshake.
async fn serve_status_if_requested(
    stream: &mut TcpStream,
    status: &tokio::sync::RwLock<crate::protocol::LiveStatus>,
    status_slots: Arc<Semaphore>,
    probe: OwnedSemaphorePermit,
    gate: &crate::admission_bounds::PreclassGate,
    ip: IpAddr,
    raw_peer_ip: IpAddr,
) -> Option<OwnedSemaphorePermit> {
    let mut buf = [0u8; 24];
    let mut seen = 0usize;
    // The app connects, then writes the request on a later frame. A 50 ms
    // peek that gave up was already in the websocket handshake when those
    // bytes arrived, so Check host saw a closed host. Wait out the budget
    // instead. A line that is clearly not status still returns at once.
    let deadline = tokio::time::Instant::now() + STATUS_CLASSIFY_BUDGET;
    let mut status_get = false;
    while tokio::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match tokio::time::timeout(remaining, stream.peek(&mut buf)).await {
            Ok(Ok(n)) if n > seen => {
                seen = n;
                match classify_opening(&buf[..seen]) {
                    Some(true) => {
                        status_get = true;
                        break;
                    }
                    Some(false) => return Some(probe),
                    None => {}
                }
            }
            Ok(Ok(0)) => break,
            Ok(Ok(_)) => {
                // The same prefix is still all we have. A partial line must
                // not spin for the rest of the budget.
                tokio::time::sleep(Duration::from_millis(10).min(remaining)).await;
            }
            Ok(Err(_)) | Err(_) => break,
        }
    }
    if !status_get {
        return Some(probe);
    }
    let Ok(_address_status) = gate.try_status(ip) else {
        drop(probe);
        let _ = stream.shutdown().await;
        return None;
    };
    let Ok(_status_permit) = status_slots.try_acquire_owned() else {
        drop(probe);
        let _ = stream.shutdown().await;
        return None;
    };
    // The status cap, not the pre-hello cap, covers the header read.
    drop(probe);
    let mut header = Vec::with_capacity(256);
    let mut tmp = [0u8; 256];
    let read_deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    while tokio::time::Instant::now() < read_deadline && header.len() < 2048 {
        let n = match tokio::time::timeout(Duration::from_millis(200), stream.read(&mut tmp)).await
        {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => n,
            Ok(Err(_)) => break,
        };
        header.extend_from_slice(&tmp[..n]);
        if header.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    let direct_loopback = raw_peer_ip.to_canonical().is_loopback()
        && ip.to_canonical().is_loopback()
        && !has_forwarded_header(&header);
    let with_clients = direct_loopback && crate::metrics::status_client_list(raw_peer_ip, &header);
    let (code, reason, body) = status_http_body(status, with_clients).await;
    let response = http_json(code, reason, &body);
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
    None
}

/// Schema 2 busy body. It names no map, so a reader that ignores the HTTP
/// status still cannot treat it as a live match.
const STATUS_BUSY_BODY: &str = r#"{"schema_version":2,"busy":true}"#;

/// Copy the snapshot, then serialize it. A lock that stays busy for 50 ms
/// answers 503. This never answers schema 1 or an empty object.
async fn status_http_body(
    status: &tokio::sync::RwLock<crate::protocol::LiveStatus>,
    with_clients: bool,
) -> (u16, &'static str, String) {
    let snapshot = match status.try_read() {
        Ok(live) => live.clone(),
        Err(_) => match tokio::time::timeout(Duration::from_millis(50), status.read()).await {
            Ok(live) => live.clone(),
            Err(_) => return (503, "Service Unavailable", STATUS_BUSY_BODY.to_string()),
        },
    };
    match serde_json::to_string(&crate::metrics::served_status(
        &snapshot,
        with_clients,
        crate::metrics::process_uptime(),
    )) {
        Ok(body) => (200, "OK", body),
        Err(_) => (503, "Service Unavailable", STATUS_BUSY_BODY.to_string()),
    }
}

fn http_json(code: u16, reason: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    )
}

async fn reject_before_hello(
    stream: TcpStream,
    code: &str,
    handshake_timeout: Duration,
    origins: &[String],
) {
    let accepted = tokio::time::timeout(handshake_timeout, accept_limited(stream, origins)).await;
    let Ok(Ok(ws)) = accepted else {
        return;
    };
    let (sink, stream) = ws.split();
    let _ = close_with_error(
        sink,
        stream,
        ServerMessage::Error {
            code: code.into(),
            message: refusal_message(code).into(),
        },
    )
    .await;
}

fn audit_refusal(peer: std::net::SocketAddr, verdict: &crate::access::Verdict) {
    match verdict {
        crate::access::Verdict::Banned { line, reason } => tracing::info!(
            target: AUDIT_TARGET,
            event = "ban",
            peer = %peer,
            code = "address_banned",
            list_line = line,
            reason = ?reason,
        ),
        other => audit_reject(peer, other.code().unwrap_or("address_not_allowed")),
    }
}

struct HelloPolicy {
    status: Arc<tokio::sync::RwLock<crate::protocol::LiveStatus>>,
    required_geometry: u32,
    required_gameplay: u32,
    client_aim: bool,
    fun_metrics: bool,
    party_slots: Option<Arc<Semaphore>>,
    solo_run: bool,
    seat_mode: Option<crate::protocol::GameMode>,
    seat_holds: Option<crate::session::queue::SeatHolds>,
    auto_fill: bool,
    solo_bound_body: Option<crate::protocol::BodyKind>,
    handshake_timeout: Duration,
    hello_timeout: Duration,
    join_secret: Option<std::sync::Arc<crate::join_ticket::JoinSecret>>,
    resume: std::sync::Arc<crate::resume::ResumeTable>,
    peer: std::net::SocketAddr,
    access: Option<AccessWatch>,
    limits: SessionLimits,
    traffic: Arc<crate::metrics::TrafficCounters>,
    writer_probe: Option<Arc<WriterProbe>>,
    population: crate::admission_bounds::Population,
    origins: Arc<Vec<String>>,
    board_budget: crate::admission_bounds::BoardBudget,
    join_audience: Option<String>,
    spectator_tickets: bool,
    nonces: Arc<std::sync::Mutex<crate::join_ticket::NonceCache>>,
}

/// What the reader loop learned about the session as it ended.
struct SessionEnd {
    left: bool,
    kick: Option<Kick>,
}

/// One admitted frame after the idle timer has been refreshed.
enum InboundFrame {
    Text(tokio_tungstenite::tungstenite::Utf8Bytes),
    /// Binary, or any payload that is not a JSON client message, and its size.
    Junk(usize),
    /// Ping, pong, or a raw frame, and its size. Counted in the inbound
    /// budget, not as junk.
    Control(usize),
}

impl InboundFrame {
    fn size(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Junk(size) | Self::Control(size) => *size,
        }
    }
}

struct SessionIdentity {
    client_id: Uuid,
    role: Role,
    player_id: Option<Uuid>,
}

/// Read one admitted session until it closes, leaves, goes silent, or is
/// kicked. Every frame, including a pong, proves the client is still there.
async fn read_session(
    ws_stream: &mut futures_util::stream::SplitStream<ServerSocket>,
    shutdown_rx: &mut watch::Receiver<StopSignal>,
    game_tx: &GameSender,
    identity: SessionIdentity,
    policy: &HelloPolicy,
    traffic: &crate::metrics::ClientTraffic,
) -> SessionEnd {
    let SessionIdentity {
        client_id,
        role,
        player_id,
    } = identity;
    let limits = policy.limits;
    let mut inbound = InboundBudget::new();
    let started = std::time::Instant::now();
    let mut flood = Strikes::new(started);
    let mut junk = Strikes::new(started);
    let mut heavy = Strikes::new(started);
    let mut access = policy.access.clone();
    if let Some(watcher) = access.as_mut() {
        watcher.mark_unchanged();
    }
    let mut left = false;
    let mut board_window = crate::admission_bounds::fresh_board_window(std::time::Instant::now());
    let kick = loop {
        let msg = tokio::select! {
            msg = ws_stream.next() => msg,
            changed = shutdown_rx.changed() => {
                if changed.is_err() {
                    break None;
                }
                match *shutdown_rx.borrow_and_update() {
                    StopSignal::Open => continue,
                    StopSignal::Quiet => break None,
                    StopSignal::Venue { banned } => break Some(Kick::Venue { banned }),
                    StopSignal::SeatPassed => break Some(Kick::SeatPassed),
                    StopSignal::Idle => break Some(Kick::Idle),
                    StopSignal::Shutdown => break Some(Kick::Shutdown),
                }
            }
            changed = async {
                match access.as_mut() {
                    Some(watcher) => watcher.changed().await,
                    None => std::future::pending().await,
                }
            } => {
                let Some(watcher) = access.as_mut().filter(|_| changed.is_ok()) else {
                    access = None;
                    continue;
                };
                let verdict = watcher
                    .borrow_and_update()
                    .check(policy.peer.ip(), crate::join_ticket::unix_now());
                if verdict.code().is_some() {
                    break Some(Kick::Refused(verdict));
                }
                continue;
            }
        };
        let Some(msg) = msg else {
            break None;
        };
        let inbound_frame = match msg {
            Err(_) | Ok(Message::Close(_)) => break None,
            Ok(frame) => {
                match frame {
                    Message::Text(text) => {
                        traffic.received(text.len());
                        InboundFrame::Text(text)
                    }
                    Message::Binary(bytes) => {
                        traffic.received(bytes.len());
                        InboundFrame::Junk(bytes.len())
                    }
                    // Control frames used to skip the budget, so a ping flood
                    // never became rate_limited. Pongs that answer the server
                    // ping are rare enough to share the same bucket.
                    Message::Ping(payload) => {
                        traffic.received(payload.len());
                        InboundFrame::Control(payload.len())
                    }
                    // The answer to the writer's ping times the round trip
                    // the scoreboard shows.
                    Message::Pong(payload) => {
                        traffic.received(payload.len());
                        traffic.pong(&payload);
                        InboundFrame::Control(payload.len())
                    }
                    Message::Frame(frame) => {
                        traffic.received(frame.len());
                        InboundFrame::Control(frame.len())
                    }
                    Message::Close(_) => break None,
                }
            }
        };
        let now = std::time::Instant::now();
        match inbound.allow(inbound_frame.size()) {
            Budgeted::Allowed => {}
            Budgeted::TooMany => {
                if flood.add(now, limits.flood_drain_per_sec, limits.flood_limit) {
                    break Some(Kick::RateLimited);
                }
                continue;
            }
            Budgeted::TooLarge => {
                if heavy.add(
                    now,
                    limits.byte_flood_drain_per_sec,
                    limits.byte_flood_limit,
                ) {
                    break Some(Kick::RateLimited);
                }
                continue;
            }
        }
        let text = match inbound_frame {
            InboundFrame::Control(_) => continue,
            InboundFrame::Junk(_) => {
                if junk.add(now, limits.junk_drain_per_sec, limits.junk_limit) {
                    break Some(Kick::Malformed);
                }
                continue;
            }
            InboundFrame::Text(text) => text,
        };
        let message = match serde_json::from_str::<ClientMessage>(&text) {
            Ok(message) => message,
            Err(_) => {
                if is_junk(&text) && junk.add(now, limits.junk_drain_per_sec, limits.junk_limit) {
                    break Some(Kick::Malformed);
                }
                continue;
            }
        };
        if matches!(message, ClientMessage::Leave) {
            left = true;
            continue;
        }
        if let ClientMessage::WorldPresented { map_id } = message {
            traffic.world_presented(map_id);
            continue;
        }
        if let ClientMessage::Board(request) = &message {
            let posted = matches!(request.op, crate::protocol::BoardOp::Post);
            let bytes = if posted {
                request.text.as_ref().map(String::len).unwrap_or(0)
            } else {
                1
            };
            if posted && (bytes == 0 || bytes > crate::sim::SPEAK_MAX_CHARS * 4) {
                continue;
            }
            if !policy.board_budget.allow(
                policy.peer.ip(),
                &mut board_window,
                std::time::Instant::now(),
                bytes,
            ) {
                continue;
            }
            let _ = game_tx.send(GameCommand::Board {
                client_id,
                op: request.op,
                board: request.board.clone(),
                text: request.text.clone(),
            });
            continue;
        }
        if let ClientMessage::Queue(request) = &message {
            if role == Role::Spectator {
                let _ = game_tx.send(GameCommand::Queue {
                    client_id,
                    wait: request.wait,
                });
            }
            continue;
        }
        let Some(player_id) = player_id.filter(|_| role != Role::Spectator) else {
            continue;
        };
        let command = match message {
            ClientMessage::Action(mut action) => {
                // Yaw and pitch stay. look_at would make this process aim.
                if policy.client_aim && role == Role::Human {
                    action.look_at = None;
                }
                GameCommand::Action { client_id, action }
            }
            ClientMessage::MissionReady(ready) => GameCommand::MissionReady { player_id, ready },
            ClientMessage::MissionContinue(request) => {
                GameCommand::MissionContinue { player_id, request }
            }
            ClientMessage::Speak(speak) => GameCommand::Speak {
                player_id,
                text: speak.text,
            },
            // Further gated in sim (rule bots / humans ignored).
            ClientMessage::SetDisplayBehavior(msg) if role == Role::Agent => {
                GameCommand::SetDisplayBehavior {
                    player_id,
                    behavior: msg.behavior,
                }
            }
            _ => continue,
        };
        let _ = game_tx.send(command);
    };
    SessionEnd { left, kick }
}

/// A Duel fighter Hello while the line may hold a seat: refuse anybody but
/// the called watcher while the held seat is the only free one, and let the
/// called watcher wait for the passing fighter's socket to release the seat.
/// `Ok(true)` is the holder, whose hold is spent once the seat is taken.
/// The refusal is the `match_full` message text.
async fn admit_duel_seat(policy: &HelloPolicy, token: Option<&str>) -> Result<bool, &'static str> {
    let Some(holds) = policy.seat_holds.as_ref() else {
        return Ok(false);
    };
    match crate::session::queue::admit(holds, token, std::time::Instant::now()) {
        crate::session::queue::Admit::Held => {
            // One free seat is the caller's; a second free seat is anybody's.
            if policy
                .party_slots
                .as_ref()
                .is_some_and(|slots| slots.available_permits() > 1)
            {
                return Ok(false);
            }
            Err("This duel's next seat is called for the line. Watch, and join the line.")
        }
        crate::session::queue::Admit::Holder => {
            if !policy.auto_fill {
                if let Some(slots) = policy.party_slots.as_ref() {
                    let until =
                        tokio::time::Instant::now() + crate::session::queue::SEAT_RELEASE_WAIT;
                    while slots.available_permits() == 0 && tokio::time::Instant::now() < until {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
            Ok(true)
        }
        crate::session::queue::Admit::Open => Ok(false),
    }
}

/// Spend a called watcher's hold once its seat is taken.
fn release_duel_seat(policy: &HelloPolicy, token: Option<&str>, holder: bool) {
    if let (true, Some(holds), Some(token)) = (holder, policy.seat_holds.as_ref(), token) {
        crate::session::queue::release(holds, token);
    }
}

async fn send_welcome(
    sink: &mut futures_util::stream::SplitSink<ServerSocket, Message>,
    welcome: &ServerMessage,
    traffic: &crate::metrics::ClientTraffic,
) -> Result<(), Box<dyn std::error::Error>> {
    let text = serde_json::to_string(welcome)?;
    let bytes = text.len();
    sink.send(Message::Text(text.into())).await?;
    traffic.sent(bytes);
    Ok(())
}

async fn handle_connection(
    stream: TcpStream,
    game_tx: GameSender,
    clients: Arc<Mutex<Vec<ClientSession>>>,
    policy: HelloPolicy,
) -> Result<(), Box<dyn std::error::Error>> {
    let peer = policy.peer;
    let ws_stream = match tokio::time::timeout(
        policy.handshake_timeout,
        accept_limited(stream, &policy.origins),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => return Err(error.into()),
        Err(_) => {
            audit_reject(peer, "handshake_timeout");
            return Ok(());
        }
    };
    let (mut ws_sink, mut ws_stream) = ws_stream.split();

    let (tx, rx) = outbound_channel(OUTBOUND_QUEUE_CAPACITY);
    let (shutdown_tx, mut shutdown_rx) = watch::channel(StopSignal::Open);
    let client_id = Uuid::new_v4();

    let role;
    let player_id;
    let traffic;
    let first_draw_requested;
    // RAII returns seats after failed admission and development-party disconnect.
    // Solo admission consumes its permit for the server lifetime below.
    // A resume request parks the seat instead of returning it on a drop.
    let mut _party_seat;
    let mut keep_pawn = false;
    // The gameplay contract this reader named; it decides whether its writer
    // may send snapshot deltas.
    let reader_version;

    let first = match tokio::time::timeout(policy.hello_timeout, ws_stream.next()).await {
        Ok(message) => message,
        Err(_) => {
            audit_reject(peer, "hello_timeout");
            return Ok(());
        }
    };
    if let Some(Ok(Message::Text(text))) = first {
        match serde_json::from_str::<ClientMessage>(&text) {
            Ok(ClientMessage::Hello {
                role: r,
                name,
                geometry_version,
                gameplay_version,
                ticket,
                resume,
                body: requested_body,
                dress: requested_dress,
                seat: seat_token,
                world_presentation,
            }) => {
                first_draw_requested = world_presentation;
                let admitted = {
                    let mut nonces = policy
                        .nonces
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    crate::join_ticket::admit_presented(
                        policy.join_secret.as_deref(),
                        r,
                        ticket.as_deref(),
                        crate::join_ticket::unix_now(),
                        policy.join_audience.as_deref(),
                        policy.spectator_tickets,
                        &mut nonces,
                    )
                };
                if !admitted {
                    let rejection = ServerMessage::Error {
                        code: "join_rejected".into(),
                        message: "This server refused the join.".into(),
                    };
                    return reject_connection(ws_sink, ws_stream, rejection, peer).await;
                }
                if let Some(rejection) = version_refusal(
                    "gameplay",
                    gameplay_version,
                    policy.required_gameplay,
                    crate::protocol::GAMEPLAY_VERSION,
                ) {
                    return reject_connection(ws_sink, ws_stream, rejection, peer).await;
                }
                reader_version = gameplay_version;
                if let Some(rejection) = version_refusal(
                    "geometry",
                    geometry_version,
                    policy.required_geometry,
                    crate::protocol::GEOMETRY_VERSION,
                ) {
                    return reject_connection(ws_sink, ws_stream, rejection, peer).await;
                }
                traffic = crate::metrics::ClientTraffic::new(r, Arc::clone(&policy.traffic));
                traffic.received(text.len());
                let resume_rejected = || ServerMessage::Error {
                    code: "resume_rejected".into(),
                    message: "The previous pawn is gone.".into(),
                };
                let mut resumed: Option<crate::resume::ResumeAccept> = None;
                if r != Role::Spectator {
                    if let Some(token) = resume.as_deref().filter(|token| !token.is_empty()) {
                        let Some((claimed_id, claimed_role, nonce)) = policy.resume.open(token)
                        else {
                            return reject_connection(ws_sink, ws_stream, resume_rejected(), peer)
                                .await;
                        };
                        if claimed_role != r {
                            return reject_connection(ws_sink, ws_stream, resume_rejected(), peer)
                                .await;
                        }
                        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
                        clients.lock().await.push(ClientSession::with_shutdown(
                            client_id,
                            tx.clone(),
                            gameplay_version,
                            shutdown_tx.clone(),
                            Arc::clone(&traffic),
                        ));
                        if game_tx
                            .send(GameCommand::NoteSeat { client_id, peer })
                            .is_err()
                            || game_tx
                                .send(GameCommand::Resume {
                                    client_id,
                                    player_id: claimed_id,
                                    nonce,
                                    role: r,
                                    reply: reply_tx,
                                })
                                .is_err()
                        {
                            clients.lock().await.retain(|client| client.id != client_id);
                            return Ok(());
                        }
                        resumed = tokio::time::timeout(std::time::Duration::from_secs(2), reply_rx)
                            .await
                            .ok()
                            .and_then(Result::ok)
                            .flatten();
                        if resumed.is_none() {
                            clients.lock().await.retain(|client| client.id != client_id);
                            return reject_connection(ws_sink, ws_stream, resume_rejected(), peer)
                                .await;
                        }
                    }
                }
                if let Some(accepted) = resumed {
                    let welcome = ServerMessage::Welcome {
                        player_id: Some(accepted.player_id),
                        role: r,
                        mode_name: crate::protocol::default_mode_name(),
                        playlist: policy.status.read().await.map.clone(),
                        resume: Some(accepted.token.clone()),
                        body: Some(accepted.body),
                        duck: true,
                        fun_metrics: policy.fun_metrics,
                        world_presentation,
                    };
                    if send_welcome(&mut ws_sink, &welcome, &traffic)
                        .await
                        .is_err()
                    {
                        clients.lock().await.retain(|client| client.id != client_id);
                        let _ = game_tx.send(GameCommand::AbortResume {
                            client_id,
                            accepted,
                        });
                        return Ok(());
                    }
                    player_id = Some(accepted.player_id);
                    _party_seat = accepted.seat;
                    role = Some(r);
                    keep_pawn = true;
                    tracing::info!(
                        target: AUDIT_TARGET,
                        event = "resume",
                        peer = %peer,
                        client = %client_id,
                        role = ?r,
                        player = ?player_id,
                        name = ?audit_name(&name),
                    );
                } else {
                    let mut seat_holder = false;
                    if r != Role::Spectator
                        && policy.seat_mode == Some(crate::protocol::GameMode::Duel)
                    {
                        match admit_duel_seat(&policy, seat_token.as_deref()).await {
                            Ok(holder) => seat_holder = holder,
                            Err(message) => {
                                let rejection = ServerMessage::Error {
                                    code: "match_full".into(),
                                    message: message.into(),
                                };
                                return reject_connection(ws_sink, ws_stream, rejection, peer)
                                    .await;
                            }
                        }
                    }
                    let mut auto_join =
                        if policy.auto_fill && policy.seat_mode.is_some() && r != Role::Spectator {
                            let guard = AutoJoinGuard {
                                client_id,
                                gate: crate::bot_fill::admission_gate(),
                                game_tx: game_tx.clone(),
                                resume: Arc::clone(&policy.resume),
                                player_id: None,
                                armed: true,
                            };
                            let (reply, receiver) = tokio::sync::oneshot::channel();
                            game_tx.send(GameCommand::PrepareAutoJoin {
                                client_id,
                                gate: Arc::clone(&guard.gate),
                                reply,
                            })?;
                            let deadline = guard
                                .gate
                                .lock()
                                .unwrap_or_else(|error| error.into_inner())
                                .deadline;
                            let result = tokio::time::timeout_at(
                                tokio::time::Instant::from_std(deadline),
                                receiver,
                            )
                            .await
                            .ok()
                            .and_then(Result::ok)
                            .unwrap_or(Err(crate::bot_fill::FillRefusal::Cancelled));
                            if let Err(reason) = result {
                                drop(guard);
                                return reject_connection(
                                    ws_sink,
                                    ws_stream,
                                    fill_rejection(reason),
                                    peer,
                                )
                                .await;
                            }
                            Some(guard)
                        } else {
                            None
                        };
                    _party_seat = if r != Role::Spectator && auto_join.is_none() {
                        match policy.party_slots {
                            Some(ref slots) => match Arc::clone(slots).try_acquire_owned() {
                                Ok(seat) => Some(seat),
                                Err(_) => {
                                    let rejection = ServerMessage::Error {
                                    code: if policy.solo_run { "run_seat_closed" } else if policy.seat_mode.is_some() { "match_full" } else { "party_full" }.into(),
                                    message: if policy.solo_run {
                                        "This run already has an owner. Join as a spectator or start a new run."
                                    } else if policy.seat_mode == Some(crate::protocol::GameMode::Duel) {
                                        "This duel has two fighter seats. Watch, and join when one opens."
                                    } else if policy.seat_mode.is_some() {
                                        "This five versus five match has ten fighter seats. Join as a spectator or wait for a seat."
                                    } else {
                                        "This mission supports four participants; join as a spectator or wait for a seat."
                                    }.into(),
                                };
                                    return reject_connection(ws_sink, ws_stream, rejection, peer)
                                        .await;
                                }
                            },
                            None => None,
                        }
                    } else {
                        None
                    };
                    if auto_join.is_none() {
                        release_duel_seat(&policy, seat_token.as_deref(), seat_holder);
                    }
                    role = Some(r);

                    player_id = if r != Role::Spectator {
                        Some(Uuid::new_v4())
                    } else {
                        None
                    };
                    if let Some(guard) = auto_join.as_mut() {
                        guard.player_id = player_id;
                    }
                    let mut seat_hold = if r == Role::Spectator {
                        match policy.population.reserve_spectator(client_id, peer.ip()) {
                            Ok(()) => {
                                PopulationHold::spectator(policy.population.clone(), client_id)
                            }
                            Err(_) => {
                                return reject_connection(
                                    ws_sink,
                                    ws_stream,
                                    ServerMessage::Error {
                                        code: "spectator_limit".into(),
                                        message: "This server is not taking more spectators."
                                            .into(),
                                    },
                                    peer,
                                )
                                .await;
                            }
                        }
                    } else {
                        let Some(id) = player_id else {
                            return Ok(());
                        };
                        match policy.population.reserve_pawn(
                            id,
                            peer.ip(),
                            std::time::Instant::now(),
                        ) {
                            Ok(()) => PopulationHold::pawn(policy.population.clone(), id),
                            Err(_) => {
                                return reject_connection(
                                    ws_sink,
                                    ws_stream,
                                    ServerMessage::Error {
                                        code: "connection_limit".into(),
                                        message: "This server is not taking more players.".into(),
                                    },
                                    peer,
                                )
                                .await;
                            }
                        }
                    };
                    struct ResumeArmGuard {
                        resume: Arc<crate::resume::ResumeTable>,
                        player_id: Option<Uuid>,
                    }
                    impl Drop for ResumeArmGuard {
                        fn drop(&mut self) {
                            if let Some(id) = self.player_id.take() {
                                self.resume.forget(id);
                            }
                        }
                    }
                    let mut resume_arm = ResumeArmGuard {
                        resume: Arc::clone(&policy.resume),
                        player_id: None,
                    };
                    let issued = if r != Role::Spectator && resume.is_some() {
                        keep_pawn = true;
                        player_id.map(|id| {
                            let token = policy.resume.arm(id, r);
                            resume_arm.player_id = Some(id);
                            token
                        })
                    } else {
                        None
                    };

                    let accepted_body = policy
                        .solo_bound_body
                        .unwrap_or(requested_body.unwrap_or_default());
                    let welcome = ServerMessage::Welcome {
                        player_id,
                        role: r,
                        mode_name: crate::protocol::default_mode_name(),
                        playlist: policy.status.read().await.map.clone(),
                        resume: issued,
                        body: player_id.map(|_| accepted_body),
                        duck: true,
                        fun_metrics: policy.fun_metrics,
                        world_presentation,
                    };

                    if let Some(guard) = auto_join.as_ref() {
                        let deadline = guard
                            .gate
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .deadline;
                        tokio::time::timeout_at(
                            tokio::time::Instant::from_std(deadline),
                            send_welcome(&mut ws_sink, &welcome, &traffic),
                        )
                        .await??;
                    } else {
                        send_welcome(&mut ws_sink, &welcome, &traffic).await?;
                    }

                    let mut clients_lock = if let Some(guard) = auto_join.as_ref() {
                        let deadline = guard
                            .gate
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .deadline;
                        match tokio::time::timeout_at(
                            tokio::time::Instant::from_std(deadline),
                            clients.lock(),
                        )
                        .await
                        {
                            Ok(lock) => lock,
                            Err(_) => {
                                drop(auto_join);
                                return reject_connection(
                                    ws_sink,
                                    ws_stream,
                                    fill_rejection(crate::bot_fill::FillRefusal::Cancelled),
                                    peer,
                                )
                                .await;
                            }
                        }
                    } else {
                        clients.lock().await
                    };
                    clients_lock.push(ClientSession::with_shutdown(
                        client_id,
                        tx.clone(),
                        gameplay_version,
                        shutdown_tx.clone(),
                        Arc::clone(&traffic),
                    ));
                    drop(clients_lock);

                    let logged_name = audit_name(&name);
                    if let Some(guard) = auto_join.as_mut() {
                        let (reply, receiver) = tokio::sync::oneshot::channel();
                        if game_tx
                            .send(GameCommand::NoteSeat { client_id, peer })
                            .is_err()
                            || game_tx
                                .send(GameCommand::NoteClientVersion {
                                    client_id,
                                    gameplay_version,
                                })
                                .is_err()
                            || game_tx
                                .send(GameCommand::CommitAutoJoin {
                                    identity: JoinIdentity {
                                        client_id,
                                        player_id: player_id.expect("fighter admission"),
                                        role: r,
                                        name,
                                        body: accepted_body,
                                    },
                                    reply,
                                })
                                .is_err()
                        {
                            clients.lock().await.retain(|c| c.id != client_id);
                            return Ok(());
                        }
                        let deadline = guard
                            .gate
                            .lock()
                            .unwrap_or_else(|error| error.into_inner())
                            .deadline;
                        let result = tokio::time::timeout_at(
                            tokio::time::Instant::from_std(deadline),
                            receiver,
                        )
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or(Err(crate::bot_fill::FillRefusal::Cancelled));
                        match result {
                            Ok(seat) => {
                                _party_seat = Some(seat);
                                if let Some(dress) = requested_dress {
                                    let _ = game_tx.send(GameCommand::Dress {
                                        player_id: player_id.expect("fighter admission"),
                                        dress,
                                    });
                                }
                                guard.armed = false;
                                release_duel_seat(&policy, seat_token.as_deref(), seat_holder);
                            }
                            Err(reason) => {
                                clients.lock().await.retain(|c| c.id != client_id);
                                drop(auto_join);
                                return reject_connection(
                                    ws_sink,
                                    ws_stream,
                                    fill_rejection(reason),
                                    peer,
                                )
                                .await;
                            }
                        }
                    } else {
                        if game_tx
                            .send(GameCommand::NoteSeat { client_id, peer })
                            .is_err()
                            || game_tx
                                .send(GameCommand::NoteClientVersion {
                                    client_id,
                                    gameplay_version,
                                })
                                .is_err()
                            || game_tx
                                .send(GameCommand::Connected {
                                    id: client_id,
                                    role: r,
                                    name,
                                    player_id,
                                    body: accepted_body,
                                })
                                .is_err()
                        {
                            clients.lock().await.retain(|c| c.id != client_id);
                            return Ok(());
                        }
                        if let (Some(player_id), Some(dress)) = (player_id, requested_dress) {
                            let _ = game_tx.send(GameCommand::Dress { player_id, dress });
                        }
                    }
                    if policy.solo_run {
                        if let Some(seat) = _party_seat.take() {
                            seat.forget();
                        }
                    }
                    seat_hold.armed = false;
                    resume_arm.player_id = None;

                    tracing::info!(
                        target: AUDIT_TARGET,
                        event = "join",
                        peer = %peer,
                        client = %client_id,
                        role = ?r,
                        player = ?player_id,
                        name = ?logged_name,
                    );
                }
            }
            _ => {
                audit_reject(peer, "bad_hello");
                return Ok(());
            }
        }
    } else {
        audit_reject(peer, "bad_hello");
        return Ok(());
    }

    let role = role.unwrap();

    let (stop_writer, writer_stop) = tokio::sync::oneshot::channel();
    let mut send_task = tokio::spawn(run_outbound_writer(
        ws_sink,
        rx,
        shutdown_tx,
        WriterPolicy {
            send_timeout: OUTBOUND_SEND_TIMEOUT,
            stale_after: OUTBOUND_STALE_AFTER,
            read_behind_after: policy.limits.read_behind_after,
            load_grace: policy.limits.load_grace,
            world_presentation: first_draw_requested,
            deltas: reader_version >= crate::protocol::DELTA_GAMEPLAY_VERSION,
        },
        policy.limits.ping_every,
        writer_stop,
        WriterMeters {
            traffic: Arc::clone(&traffic),
            probe: policy.writer_probe.clone(),
        },
    ));

    let end = read_session(
        &mut ws_stream,
        &mut shutdown_rx,
        &game_tx,
        SessionIdentity {
            client_id,
            role,
            player_id,
        },
        &policy,
        &traffic,
    )
    .await;

    // A kick takes the write half back to send its reason. A stalled writer
    // gives up within its own send timeout or frame age.
    let sink = if end.kick.is_some() {
        let _ = stop_writer.send(());
        match tokio::time::timeout(
            OUTBOUND_STALE_AFTER.max(OUTBOUND_SEND_TIMEOUT) + Duration::from_millis(500),
            &mut send_task,
        )
        .await
        {
            Ok(Ok(sink)) => Some(sink),
            _ => {
                send_task.abort();
                None
            }
        }
    } else {
        send_task.abort();
        None
    };

    let removes_pawn = end.left || end.kick.as_ref().is_some_and(Kick::removes_pawn);
    if let Some(pid) = player_id {
        if keep_pawn && !removes_pawn {
            policy
                .resume
                .park(pid, _party_seat.take(), policy.resume.tick());
            let _ = game_tx.send(GameCommand::Detached { id: client_id });
        } else {
            policy.resume.forget(pid);
            let _ = game_tx.send(GameCommand::Disconnected { id: client_id });
        }
    } else {
        let _ = game_tx.send(GameCommand::Disconnected { id: client_id });
    }

    let mut clients_lock = clients.lock().await;
    clients_lock.retain(|c| c.id != client_id);
    drop(clients_lock);

    if let Some(kick) = end.kick {
        tracing::info!(
            target: AUDIT_TARGET,
            event = kick.audit_event(),
            peer = %peer,
            client = %client_id,
            role = ?role,
            player = ?player_id,
            code = kick.code(),
        );
        if let Some(sink) = sink {
            let reason = ServerMessage::Error {
                code: kick.code().into(),
                message: kick.message().into(),
            };
            let (echo_wait, outer_wait) = if matches!(kick, Kick::Shutdown) {
                (Duration::from_millis(250), Duration::from_millis(500))
            } else {
                (Duration::from_secs(2), Duration::from_secs(3))
            };
            let _ = tokio::time::timeout(
                outer_wait,
                close_with_error_code(sink, ws_stream, reason, kick.close_code(), echo_wait),
            )
            .await;
        }
    }

    tracing::info!("Client {:?} disconnected", client_id);

    Ok(())
}
