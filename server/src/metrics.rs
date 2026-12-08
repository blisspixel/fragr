//! The operator view behind `GET /status`: process clock, build identity,
//! tick timing over a sixty second window and the process lifetime, traffic
//! per session and in total, and the health verdict. Recording is a few
//! integer operations per tick or frame; the view is rebuilt once a second.
//!
//! Nothing here holds an address, a callsign, a ticket or a token.

use crate::bench::Histogram;
use crate::protocol::{
    BuildInfo, ClientRate, Health, HealthReason, HealthState, LiveStatus, NightTotals, OpsStatus,
    ProcessInfo, Role, RoleCounts, TickSummary, TickTiming, TrafficTotals, OPS_VERSION,
};
use rand::TryRng;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// One window slot. Six of them make the window.
pub const SLOT: Duration = Duration::from_secs(10);
const SLOTS: usize = 6;
/// The span health and rates describe: the last 50 to 60 seconds.
pub const WINDOW: Duration = Duration::from_secs(60);
/// Fewer window ticks than this never trip the p99 rule (a cold start).
pub const MIN_WINDOW_TICKS: u64 = 100;
/// The achieved tick rate is judged only over at least this much history.
pub const MIN_RATE_SPAN: Duration = Duration::from_secs(30);
/// Below this share of the nominal 20 Hz (19 Hz), ticks are being skipped.
pub const MIN_RATE_FRACTION: f64 = 0.95;
/// A served snapshot older than this is `stale`.
pub const STALE_AFTER: Duration = Duration::from_secs(2);
/// How often the tick loop rebuilds the operator block.
pub const REFRESH_EVERY: Duration = Duration::from_secs(1);
/// What a tick sample covers. See `TickTiming::scope`.
pub const TICK_SCOPE: &str = "tick_handler";

struct ProcessClock {
    started: Instant,
    started_unix_s: u64,
}

fn process_clock() -> &'static ProcessClock {
    static CLOCK: OnceLock<ProcessClock> = OnceLock::new();
    CLOCK.get_or_init(|| ProcessClock {
        started: Instant::now(),
        started_unix_s: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or(0),
    })
}

/// Fix the process start. The binary calls this first; later calls are no-ops.
pub fn mark_process_start() {
    let _ = process_clock();
}

pub fn process_uptime() -> Duration {
    process_clock().started.elapsed()
}

fn process_info(now: Instant) -> ProcessInfo {
    let clock = process_clock();
    ProcessInfo {
        started_unix_s: clock.started_unix_s,
        uptime_s: now.saturating_duration_since(clock.started).as_secs_f64(),
    }
}

/// Build identity. `LOCALEXCEPTION_BUILD_COMMIT` and `LOCALEXCEPTION_BUILD_VERSION` are read at
/// compile time. The build script sets the version to `LOCALEXCEPTION_BUILD_VERSION`
/// when a release build provides it, otherwise `git describe`, and that string
/// is also `--version`. The commit is `LOCALEXCEPTION_BUILD_COMMIT` or `git rev-parse`
/// when it is 7 to 40 hex digits. Absent values still report `unknown` and no
/// release.
pub fn build_info() -> BuildInfo {
    build_info_from(
        option_env!("LOCALEXCEPTION_BUILD_COMMIT"),
        option_env!("LOCALEXCEPTION_BUILD_VERSION"),
    )
}

fn build_info_from(commit: Option<&str>, release: Option<&str>) -> BuildInfo {
    let commit = commit
        .map(str::trim)
        .filter(|value| (7..=40).contains(&value.len()))
        .filter(|value| value.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "unknown".to_string());
    let release = release
        .map(str::trim)
        .filter(|value| (1..=64).contains(&value.len()))
        .filter(|value| {
            value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
        })
        .map(str::to_string);
    BuildInfo {
        crate_version: env!("CARGO_PKG_VERSION").to_string(),
        release,
        commit,
    }
}

/// Payload counts at one instant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    pub out_bytes: u64,
    pub out_msgs: u64,
    pub in_bytes: u64,
    pub in_msgs: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Rates {
    out_bytes: f64,
    out_msgs: f64,
    in_bytes: f64,
    in_msgs: f64,
}

impl Counters {
    fn per_second_since(&self, earlier: &Counters, seconds: f64) -> Rates {
        if seconds <= 0.0 {
            return Rates::default();
        }
        let rate = |now: u64, then: u64| now.saturating_sub(then) as f64 / seconds;
        Rates {
            out_bytes: rate(self.out_bytes, earlier.out_bytes),
            out_msgs: rate(self.out_msgs, earlier.out_msgs),
            in_bytes: rate(self.in_bytes, earlier.in_bytes),
            in_msgs: rate(self.in_msgs, earlier.in_msgs),
        }
    }
}

/// Process totals for one listener. Closed sessions stay counted.
#[derive(Debug, Default)]
pub struct TrafficCounters {
    out_bytes: AtomicU64,
    out_msgs: AtomicU64,
    in_bytes: AtomicU64,
    in_msgs: AtomicU64,
}

impl TrafficCounters {
    pub fn snapshot(&self) -> Counters {
        Counters {
            out_bytes: self.out_bytes.load(Ordering::Relaxed),
            out_msgs: self.out_msgs.load(Ordering::Relaxed),
            in_bytes: self.in_bytes.load(Ordering::Relaxed),
            in_msgs: self.in_msgs.load(Ordering::Relaxed),
        }
    }
}

/// A round trip no scoreboard shows past: three figures.
pub const MAX_PING_MS: u16 = 999;
/// No reading yet.
const NO_PING: u32 = u32::MAX;

/// One session's counters, updated by its reader and writer tasks.
#[derive(Debug)]
pub struct ClientTraffic {
    role: Role,
    connected: Instant,
    own: TrafficCounters,
    totals: Arc<TrafficCounters>,
    /// Smoothed round trip in microseconds, or `NO_PING`.
    rtt_us: AtomicU32,
    /// When the oldest ping the client has not answered left, as in
    /// `ping_payload`, or `NO_PING_OUT`. A client answers a ping only once it
    /// has read every frame before it, so this ages exactly as its backlog.
    unanswered_us: AtomicU64,
    /// One past the send time of the newest ping the client answered, or 0.
    answered_us: AtomicU64,
    /// Outstanding server-issued ping nonces mapped to their send timestamps.
    pending_pings: Mutex<VecDeque<(u64, u64)>>,
    /// The first MapInfo written to this negotiated viewer, or a sentinel.
    first_world: AtomicU64,
}

/// No ping awaits an answer.
const NO_PING_OUT: u64 = u64::MAX;
const NO_WORLD_SENT: u64 = u64::MAX;
const WORLD_PRESENTED: u64 = u64::MAX - 1;
const MAX_PENDING_PINGS: usize = 16;

impl ClientTraffic {
    pub fn new(role: Role, totals: Arc<TrafficCounters>) -> Arc<Self> {
        Arc::new(Self {
            role,
            connected: Instant::now(),
            own: TrafficCounters::default(),
            totals,
            rtt_us: AtomicU32::new(NO_PING),
            unanswered_us: AtomicU64::new(NO_PING_OUT),
            answered_us: AtomicU64::new(0),
            pending_pings: Mutex::new(VecDeque::new()),
            first_world: AtomicU64::new(NO_WORLD_SENT),
        })
    }

    pub(crate) fn first_world_sent(&self, map_id: u32) {
        self.first_world.store(u64::from(map_id), Ordering::Relaxed);
    }

    pub(crate) fn world_presented(&self, map_id: u32) {
        let _ = self.first_world.compare_exchange(
            u64::from(map_id),
            WORLD_PRESENTED,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    pub(crate) fn first_world_presented(&self) -> bool {
        self.first_world.load(Ordering::Relaxed) == WORLD_PRESENTED
    }

    /// Microseconds since the session opened, the clock pings carry.
    pub(crate) fn now_us(&self) -> u64 {
        u64::try_from(self.connected.elapsed().as_micros()).unwrap_or(NO_PING_OUT - 1)
    }

    /// The payload of the writer's next WebSocket ping: a random 8-byte token
    /// bound to when it left. The client's pong echoes it; unsolicited or
    /// replayed payloads are ignored.
    pub fn ping_payload(&self) -> Vec<u8> {
        let sent = self.now_us();
        let mut raw = [0u8; 8];
        rand::rngs::SysRng
            .try_fill_bytes(&mut raw)
            .expect("OS randomness for ping nonce");
        let token = u64::from_be_bytes(raw);
        let mut pending = self
            .pending_pings
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if pending.len() >= MAX_PENDING_PINGS {
            pending.pop_front();
        }
        pending.push_back((token, sent));
        drop(pending);
        let _ = self.unanswered_us.compare_exchange(
            NO_PING_OUT,
            sent,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
        raw.to_vec()
    }

    /// How long the oldest unanswered ping has waited: how far behind the
    /// stream this reader is, at least. None while every ping is answered.
    pub fn read_behind(&self) -> Option<Duration> {
        let since = self.unanswered_us.load(Ordering::Relaxed);
        (since != NO_PING_OUT).then(|| Duration::from_micros(self.now_us().saturating_sub(since)))
    }

    /// Whether the client has answered a ping sent at or after `since`
    /// (`now_us` time): it has read everything sent before that ping.
    pub(crate) fn answered_since(&self, since: u64) -> bool {
        self.answered_us.load(Ordering::Relaxed) > since
    }

    /// A pong arrived. Only payloads matching an outstanding server-issued ping
    /// are accepted; unsolicited, unknown, or replayed payloads are ignored.
    /// Readings are smoothed, a quarter of each new one, so one slow frame does
    /// not jump the board.
    pub fn pong(&self, payload: &[u8]) {
        let Ok(bytes) = <[u8; 8]>::try_from(payload) else {
            return;
        };
        let token = u64::from_be_bytes(bytes);
        let sent = {
            let mut pending = self
                .pending_pings
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let Some(pos) = pending.iter().position(|(id, _)| *id == token) else {
                return;
            };
            pending.remove(pos).map(|(_, sent)| sent)
        };
        let Some(sent) = sent else {
            return;
        };
        let now = self.now_us();
        let Some(sample) = now.checked_sub(sent) else {
            return;
        };
        // The answer to the oldest outstanding ping, or a later one, means
        // the client has read everything sent before it.
        let _ = self
            .unanswered_us
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |oldest| {
                (oldest != NO_PING_OUT && sent >= oldest).then_some(NO_PING_OUT)
            });
        self.answered_us
            .fetch_max(sent.saturating_add(1), Ordering::Relaxed);
        let sample = u32::try_from(sample)
            .unwrap_or(NO_PING - 1)
            .min(NO_PING - 1);
        let old = self.rtt_us.load(Ordering::Relaxed);
        let next = if old == NO_PING {
            sample
        } else {
            u32::try_from((u64::from(old) * 3 + u64::from(sample)) / 4).unwrap_or(NO_PING - 1)
        };
        self.rtt_us.store(next, Ordering::Relaxed);
    }

    /// The smoothed round trip in whole milliseconds, capped for a board, or
    /// None before the first pong.
    pub fn ping_ms(&self) -> Option<u16> {
        let rtt = self.rtt_us.load(Ordering::Relaxed);
        (rtt != NO_PING).then(|| {
            u16::try_from(rtt / 1000)
                .unwrap_or(MAX_PING_MS)
                .min(MAX_PING_MS)
        })
    }

    /// A text frame the session writer delivered.
    pub fn sent(&self, bytes: usize) {
        for counters in [&self.own, &*self.totals] {
            counters
                .out_bytes
                .fetch_add(bytes as u64, Ordering::Relaxed);
            counters.out_msgs.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// A data frame (text or binary) the reader took off the socket.
    pub fn received(&self, bytes: usize) {
        for counters in [&self.own, &*self.totals] {
            counters.in_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
            counters.in_msgs.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn snapshot(&self) -> Counters {
        self.own.snapshot()
    }
}

/// What the refresh reads from one live session.
pub struct ClientSample<'a> {
    pub id: Uuid,
    pub traffic: &'a ClientTraffic,
    pub queue_depth: usize,
}

/// Six ten second histograms plus the lifetime. Memory is fixed.
#[derive(Debug)]
struct TickWindow {
    slots: Vec<Histogram>,
    over: [u64; SLOTS],
    overflows: [u64; SLOTS],
    current: usize,
    slot_started: Instant,
    lifetime: Histogram,
    lifetime_over: u64,
    overflows_total: u64,
}

impl TickWindow {
    fn new(now: Instant) -> Self {
        Self {
            slots: (0..SLOTS).map(|_| Histogram::new()).collect(),
            over: [0; SLOTS],
            overflows: [0; SLOTS],
            current: 0,
            slot_started: now,
            lifetime: Histogram::new(),
            lifetime_over: 0,
            overflows_total: 0,
        }
    }

    fn advance(&mut self, now: Instant) {
        let behind = now.saturating_duration_since(self.slot_started);
        if behind >= WINDOW {
            for slot in &mut self.slots {
                slot.clear();
            }
            self.over = [0; SLOTS];
            self.overflows = [0; SLOTS];
            self.slot_started = now;
            return;
        }
        while now.saturating_duration_since(self.slot_started) >= SLOT {
            self.current = (self.current + 1) % SLOTS;
            self.slots[self.current].clear();
            self.over[self.current] = 0;
            self.overflows[self.current] = 0;
            self.slot_started += SLOT;
        }
    }

    fn record_tick(&mut self, now: Instant, elapsed: Duration, budget: Duration) {
        self.advance(now);
        let ns = elapsed.as_nanos().min(u64::MAX as u128) as u64;
        let over = u64::from(elapsed >= budget);
        self.slots[self.current].record(ns);
        self.over[self.current] += over;
        self.lifetime.record(ns);
        self.lifetime_over += over;
    }

    fn record_overflows(&mut self, now: Instant, count: u64) {
        if count == 0 {
            return;
        }
        self.advance(now);
        self.overflows[self.current] += count;
        self.overflows_total += count;
    }

    fn window(&mut self, now: Instant) -> (Histogram, u64, u64) {
        self.advance(now);
        let mut merged = Histogram::new();
        for slot in &self.slots {
            merged.merge(slot);
        }
        (merged, self.over.iter().sum(), self.overflows.iter().sum())
    }
}

fn summarize(histogram: &Histogram, over_budget: u64) -> TickSummary {
    let ms = |ns: u64| ns as f64 * 1e-6;
    TickSummary {
        count: histogram.count(),
        p50_ms: ms(histogram.quantile(0.50)),
        p95_ms: ms(histogram.quantile(0.95)),
        p99_ms: ms(histogram.quantile(0.99)),
        max_ms: ms(histogram.max()),
        over_budget,
    }
}

/// Achieved ticks per second over the window, once the window spans at
/// least `MIN_RATE_SPAN`. `None` before that.
fn tick_rate(history: &VecDeque<(Instant, u64)>) -> Option<f64> {
    let ((then, earlier), (now, latest)) = (history.front()?, history.back()?);
    let span = now.saturating_duration_since(*then);
    (span >= MIN_RATE_SPAN).then(|| latest.saturating_sub(*earlier) as f64 / span.as_secs_f64())
}

/// The documented thresholds. `stale` is applied when a snapshot is served.
/// `rate_hz` is the achieved tick rate once the window is long enough.
pub fn evaluate(
    window: &TickSummary,
    budget_ms: f64,
    overflows_window: u64,
    rate_hz: Option<f64>,
) -> Vec<HealthReason> {
    let mut reasons = Vec::new();
    if window.count >= MIN_WINDOW_TICKS && window.p99_ms >= budget_ms {
        reasons.push(HealthReason::TickP99OverBudget);
    }
    let expected_hz = 1000.0 / budget_ms;
    if rate_hz.is_some_and(|rate| rate < expected_hz * MIN_RATE_FRACTION) {
        reasons.push(HealthReason::TickRateLow);
    }
    if overflows_window > 0 {
        reasons.push(HealthReason::OutboundDrops);
    }
    reasons
}

/// Rolling per-session and total rates, sampled on each refresh.
#[derive(Debug)]
struct TrafficRates {
    clients: HashMap<Uuid, VecDeque<(Instant, Counters)>>,
    totals: VecDeque<(Instant, Counters)>,
}

fn push_sample<T>(history: &mut VecDeque<(Instant, T)>, now: Instant, counters: T) {
    history.push_back((now, counters));
    // Keep the newest sample that is at least a window old as the baseline.
    while history.len() > 2 && now.saturating_duration_since(history[1].0) >= WINDOW {
        history.pop_front();
    }
}

fn history_rate(history: &VecDeque<(Instant, Counters)>) -> Rates {
    match (history.front(), history.back()) {
        (Some((then, earlier)), Some((now, latest))) => {
            latest.per_second_since(earlier, now.saturating_duration_since(*then).as_secs_f64())
        }
        _ => Rates::default(),
    }
}

impl TrafficRates {
    fn new(started: Instant) -> Self {
        Self {
            clients: HashMap::new(),
            totals: VecDeque::from([(started, Counters::default())]),
        }
    }

    fn sample(
        &mut self,
        now: Instant,
        totals: Counters,
        clients: &[ClientSample<'_>],
    ) -> (Rates, Vec<ClientRate>) {
        push_sample(&mut self.totals, now, totals);
        self.clients
            .retain(|id, _| clients.iter().any(|client| client.id == *id));
        let mut rates = Vec::with_capacity(clients.len());
        for client in clients {
            let history = self.clients.entry(client.id).or_insert_with(|| {
                VecDeque::from([(client.traffic.connected, Counters::default())])
            });
            let counters = client.traffic.snapshot();
            push_sample(history, now, counters);
            let rate = history_rate(history);
            rates.push(ClientRate {
                role: client.traffic.role(),
                connected_s: now
                    .saturating_duration_since(client.traffic.connected)
                    .as_secs_f64(),
                out_bytes_per_s: rate.out_bytes,
                in_bytes_per_s: rate.in_bytes,
                out_msgs_per_s: rate.out_msgs,
                in_msgs_per_s: rate.in_msgs,
                out_bytes: counters.out_bytes,
                in_bytes: counters.in_bytes,
                queue_depth: client.queue_depth,
            });
        }
        // A stable, anonymous order: role, then the longest connected first.
        rates.sort_by(|a, b| {
            role_rank(a.role)
                .cmp(&role_rank(b.role))
                .then(b.connected_s.total_cmp(&a.connected_s))
        });
        (history_rate(&self.totals), rates)
    }
}

fn role_rank(role: Role) -> u8 {
    match role {
        Role::Human => 0,
        Role::Agent => 1,
        Role::Spectator => 2,
    }
}

/// Owned by the tick loop. Records every tick and rebuilds the operator
/// block on `REFRESH_EVERY`.
#[derive(Debug)]
pub struct StatusTracker {
    budget: Duration,
    ticks: TickWindow,
    rates: TrafficRates,
    tick_counts: VecDeque<(Instant, u64)>,
    totals: Arc<TrafficCounters>,
    build: BuildInfo,
    last_refresh: Option<Instant>,
    health: Option<Health>,
    ops: Option<OpsStatus>,
}

impl StatusTracker {
    pub fn new(totals: Arc<TrafficCounters>, budget: Duration) -> Self {
        let now = Instant::now();
        Self {
            budget,
            ticks: TickWindow::new(now),
            rates: TrafficRates::new(now),
            tick_counts: VecDeque::from([(now, 0)]),
            totals,
            build: build_info(),
            last_refresh: None,
            health: None,
            ops: None,
        }
    }

    pub fn record_tick(&mut self, now: Instant, elapsed: Duration) {
        self.ticks.record_tick(now, elapsed, self.budget);
    }

    pub fn record_overflows(&mut self, now: Instant, count: u64) {
        self.ticks.record_overflows(now, count);
    }

    pub fn due(&self, now: Instant) -> bool {
        self.last_refresh
            .is_none_or(|last| now.saturating_duration_since(last) >= REFRESH_EVERY)
    }

    /// Rebuild the operator block from the live sessions.
    pub fn refresh(&mut self, now: Instant, clients: &[ClientSample<'_>]) {
        self.last_refresh = Some(now);
        let budget_ms = self.budget.as_secs_f64() * 1000.0;
        let (window, window_over, overflows_window) = self.ticks.window(now);
        let window = summarize(&window, window_over);
        let lifetime = summarize(&self.ticks.lifetime, self.ticks.lifetime_over);
        let (total_rate, clients_rates) = self.rates.sample(now, self.totals.snapshot(), clients);
        let mut roles = RoleCounts::default();
        for client in clients {
            roles.add(client.traffic.role());
        }
        let per_client_max = clients_rates
            .iter()
            .map(|client| client.out_bytes_per_s)
            .fold(0.0, f64::max);
        let per_client_mean = if clients_rates.is_empty() {
            0.0
        } else {
            clients_rates
                .iter()
                .map(|client| client.out_bytes_per_s)
                .sum::<f64>()
                / clients_rates.len() as f64
        };
        let totals = self.totals.snapshot();
        push_sample(&mut self.tick_counts, now, self.ticks.lifetime.count());
        let rate_hz = tick_rate(&self.tick_counts);
        let health = Health::from_reasons(evaluate(&window, budget_ms, overflows_window, rate_hz));
        self.log_transition(&health);
        self.health = Some(health);
        self.ops = Some(OpsStatus {
            version: OPS_VERSION,
            build: self.build.clone(),
            process: process_info(now),
            tick: TickTiming {
                budget_ms,
                scope: TICK_SCOPE.to_string(),
                window_s: WINDOW.as_secs(),
                rate_hz,
                window,
                lifetime,
            },
            connections: roles,
            traffic: TrafficTotals {
                window_s: WINDOW.as_secs(),
                out_bytes_per_s: total_rate.out_bytes,
                in_bytes_per_s: total_rate.in_bytes,
                out_msgs_per_s: total_rate.out_msgs,
                in_msgs_per_s: total_rate.in_msgs,
                per_client_out_bytes_per_s_mean: per_client_mean,
                per_client_out_bytes_per_s_max: per_client_max,
                out_bytes: totals.out_bytes,
                in_bytes: totals.in_bytes,
                out_msgs: totals.out_msgs,
                in_msgs: totals.in_msgs,
                queue_overflows_window: overflows_window,
                queue_overflows_total: self.ticks.overflows_total,
            },
            clients: Some(clients_rates),
            // Replaced from the session sheet after apply. Zeros until then.
            night: NightTotals::default(),
            // Also from the session, after apply.
            rewind: Default::default(),
        });
    }

    fn log_transition(&self, next: &Health) {
        let previous = self.health.as_ref().map(|health| health.status);
        match (previous, next.status) {
            (Some(HealthState::Degraded), HealthState::Ok) => {
                tracing::info!("health ok");
            }
            (Some(HealthState::Ok) | None, HealthState::Degraded) => {
                tracing::warn!(reasons = ?next.reasons, "health degraded");
            }
            (Some(HealthState::Degraded), HealthState::Degraded)
                if self.health.as_ref().map(|health| &health.reasons) != Some(&next.reasons) =>
            {
                tracing::warn!(reasons = ?next.reasons, "health degraded");
            }
            _ => {}
        }
    }

    /// Stamp the latest operator block onto a fresh match line.
    pub fn apply(&self, live: &mut LiveStatus, now: Instant) {
        live.health.clone_from(&self.health);
        live.ops.clone_from(&self.ops);
        if let Some(ops) = live.ops.as_mut() {
            ops.process = process_info(now);
        }
    }

    pub fn health(&self) -> Option<&Health> {
        self.health.as_ref()
    }
}

/// What `GET /status` sends: the client list only when asked, and `stale`
/// when the tick loop has not refreshed the snapshot within `STALE_AFTER`.
pub fn served_status(live: &LiveStatus, with_clients: bool, uptime_now: Duration) -> LiveStatus {
    let mut served = live.clone();
    let Some(ops) = served.ops.as_mut() else {
        return served;
    };
    if !with_clients {
        ops.clients = None;
    }
    let age = uptime_now.as_secs_f64() - ops.process.uptime_s;
    if age > STALE_AFTER.as_secs_f64() {
        let health = served
            .health
            .get_or_insert_with(|| Health::from_reasons(Vec::new()));
        if !health.reasons.contains(&HealthReason::Stale) {
            health.reasons.push(HealthReason::Stale);
        }
        health.status = HealthState::Degraded;
    }
    served
}

/// Per-session rates stay on this machine. Another computer gets the same
/// body as a plain `GET /status`, even when it asks for the list.
/// An IPv4-mapped loopback address is this machine.
pub fn status_client_list(peer: std::net::IpAddr, request: &[u8]) -> bool {
    peer.to_canonical().is_loopback() && wants_clients(request)
}

/// `true` when the request line asks for the per-session list:
/// `GET /status?clients=1` (or a bare `clients` key) among other parameters.
pub fn wants_clients(request: &[u8]) -> bool {
    let line = request
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let line = String::from_utf8_lossy(line);
    let Some(target) = line.split_ascii_whitespace().nth(1) else {
        return false;
    };
    let Some((path, query)) = target.split_once('?') else {
        return false;
    };
    path == "/status"
        && query
            .split('&')
            .any(|pair| matches!(pair, "clients" | "clients=1" | "clients=true"))
}

#[cfg(test)]
mod tests;
