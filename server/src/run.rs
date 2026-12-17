//! The authoritative tick loop, shared by the `localexception-server` binary and by
//! in-process harnesses such as the playtest tool. Binding on port 0 and the
//! `ready` channel let a caller learn the real address; `shutdown` ends the loop.

use crate::mission::run_file::store::RunStore;
use crate::mission::run_file::RunDocument;
use crate::net::NetServer;
use crate::protocol::CampaignDifficulty;
use crate::session::{send_unicasts, DeliveryStats, GameSession};
use crate::sim::{MapKind, MatchConfig};
use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;

/// Optional in-process measurements for a local delivery test. The production
/// tick does not lock or retain these histograms unless a harness requests it.
#[derive(Debug, Default)]
pub struct RunMetrics {
    session_ns: crate::bench::Histogram,
    broadcast_encode_ns: crate::bench::Histogram,
    fanout_ns: crate::bench::Histogram,
    /// The whole tick handler, start to the end of delivery queuing.
    tick_ns: crate::bench::Histogram,
    /// How long after its scheduled deadline each tick handler began.
    late_ns: crate::bench::Histogram,
    /// Whole periods the interval skipped because the loop fell behind.
    pub skipped_periods: u64,
    /// Handlers at or above the 50 ms budget.
    pub over_budget: u64,
    previous_deadline: Option<std::time::Instant>,
    pub queued_messages: u64,
    pub queue_high_water: usize,
    pub queue_overflows: u64,
    pub replaced_worlds: u64,
    writer: std::sync::Arc<crate::net::WriterProbe>,
    input: std::sync::Arc<std::sync::Mutex<crate::net::InputPressure>>,
    tick_starts: std::collections::VecDeque<(u64, std::time::Instant)>,
}

/// Enough tick starts for a two minute row at 20 Hz, twice over.
const TICK_STARTS_KEPT: usize = 4800;

#[derive(Debug, serde::Serialize)]
pub struct RunMetricsReport {
    pub session_ms: crate::bench::Summary,
    /// Encoding every broadcast once on the tick task, which also counts its bytes.
    pub broadcast_encode_ms: crate::bench::Summary,
    pub fanout_enqueue_ms: crate::bench::Summary,
    /// The whole tick handler: session, encode, enqueue and status refresh.
    pub tick_ms: crate::bench::Summary,
    /// Handler start after its scheduled deadline.
    pub late_ms: crate::bench::Summary,
    pub skipped_periods: u64,
    pub over_budget: u64,
    pub queued_messages: u64,
    pub queue_high_water: usize,
    pub queue_overflows: u64,
    pub replaced_worlds: u64,
    pub writer: crate::net::WriterReport,
    pub input: crate::net::InputPressure,
}

impl RunMetrics {
    pub fn report(&self) -> RunMetricsReport {
        RunMetricsReport {
            session_ms: self.session_ns.summary(1e-6),
            broadcast_encode_ms: self.broadcast_encode_ns.summary(1e-6),
            fanout_enqueue_ms: self.fanout_ns.summary(1e-6),
            tick_ms: self.tick_ns.summary(1e-6),
            late_ms: self.late_ns.summary(1e-6),
            skipped_periods: self.skipped_periods,
            over_budget: self.over_budget,
            queued_messages: self.queued_messages,
            queue_high_water: self.queue_high_water,
            queue_overflows: self.queue_overflows,
            replaced_worlds: self.replaced_worlds,
            writer: self.writer.report(),
            input: *self.input.lock().unwrap_or_else(|e| e.into_inner()),
        }
    }

    /// Start a measured window. Live writers keep reporting into the same probe.
    pub fn reset(&mut self) {
        self.session_ns.clear();
        self.broadcast_encode_ns.clear();
        self.fanout_ns.clear();
        self.tick_ns.clear();
        self.late_ns.clear();
        self.skipped_periods = 0;
        self.over_budget = 0;
        self.queued_messages = 0;
        self.queue_high_water = 0;
        self.queue_overflows = 0;
        self.replaced_worlds = 0;
        self.writer.reset();
        *self.input.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
        self.tick_starts.clear();
    }

    /// When each recent tick started, keyed by the Snapshot tick it built.
    pub fn tick_starts(&self) -> impl Iterator<Item = (u64, std::time::Instant)> + '_ {
        self.tick_starts.iter().copied()
    }

    fn record_tick_start(&mut self, tick: u64, started: std::time::Instant) {
        if self.tick_starts.len() == TICK_STARTS_KEPT {
            self.tick_starts.pop_front();
        }
        self.tick_starts.push_back((tick, started));
    }

    /// One served tick's deadline, lateness and whole handler duration.
    fn record_schedule(
        &mut self,
        deadline: std::time::Instant,
        started: std::time::Instant,
        total: Duration,
    ) {
        self.skipped_periods =
            self.skipped_periods
                .saturating_add(crate::tick_trace::skipped_periods(
                    self.previous_deadline,
                    deadline,
                    TICK,
                ));
        self.previous_deadline = Some(deadline);
        let nanos = |duration: Duration| u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        self.late_ns
            .record(nanos(started.saturating_duration_since(deadline)));
        self.tick_ns.record(nanos(total));
        self.over_budget += u64::from(total >= TICK);
    }

    fn record_delivery(&mut self, delivery: DeliveryStats) {
        self.queued_messages += delivery.queued_messages;
        self.queue_high_water = self.queue_high_water.max(delivery.queue_high_water);
        self.queue_overflows += delivery.queue_overflows;
        self.replaced_worlds += delivery.replaced_worlds;
    }
}

/// Fixed simulation step: 20 Hz.
pub const TICK: Duration = Duration::from_millis(50);

pub(crate) struct LocalRunConfig {
    pub directory: PathBuf,
    pub resume: bool,
    pub difficulty_ready: tokio::sync::oneshot::Sender<CampaignDifficulty>,
}

/// Everything the loop needs besides the shutdown signal.
#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub bind: String,
    pub bots: usize,
    pub bot_policy: crate::bot_fill::BotPolicy,
    pub fill_target: usize,
    /// The rung every rule bot plays at (`--bot-skill`).
    pub bot_skill: crate::sim::BotSkill,
    pub map: MapKind,
    /// Authored file or bundled mission, mutually exclusive with arcade rules.
    pub authored: Option<crate::maps::AuthoredSource>,
    /// An explicit difficulty is valid only for a mission, never arcade or bench.
    pub difficulty: Option<crate::protocol::CampaignDifficulty>,
    pub campaign_run: bool,
    pub map_rotate: bool,
    /// Roster maps the rotation and the podium vote skip (`--map-off`).
    pub map_off: Vec<MapKind>,
    /// Built-in night list. The process stays up and changes map and mode.
    pub playlist: bool,
    /// Opt-in friendly fire across every team-mode show in `--playlist`.
    pub playlist_friendly_fire: bool,
    /// Match rules override (frag limit, timers). `None` keeps the defaults.
    pub match_config: Option<MatchConfig>,
    /// Seed for the simulation's random stream, so a session can be reproduced.
    pub seed: u64,
    /// Seconds between status reports in the log; zero turns them off.
    pub status_every_s: u64,
    /// Set only by the dedicated or local process after reading the environment.
    /// Tests and the playtest harness leave this empty so hello stays open.
    pub join_secret: Option<std::sync::Arc<crate::join_ticket::JoinSecret>>,
    /// Host ban and allow list files. Empty leaves every address admissible.
    pub access: crate::access::AccessConfig,
    /// Scrap League Solo Broadcast Episode 0 (Calibration / Central Parking).
    pub solo_broadcast: bool,
    /// Opt-in local venue desk. Closing its input does not stop the match.
    pub console: bool,
    /// Exact ticket audience. Empty keeps replayable local v1 tickets.
    pub join_audience: Option<String>,
    /// Exact browser Origin values. Empty rejects every present Origin.
    pub origin_allow: Vec<String>,
    /// Spectators present a ticket only when a join secret is also set.
    pub spectator_tickets: bool,
    /// Dedicated server summary line for humans after preflight checks complete.
    pub human_summary: bool,
    /// Operator overview on stdout (ready card and pulse lines) in place of
    /// the STATUS JSON log line. `None` keeps the plain log stream.
    pub overview: Option<crate::operator::Style>,
    /// Opt-in per-tick timing file for stutter diagnosis (`tick_trace.rs`).
    pub tick_trace: Option<PathBuf>,
    /// The head-to-head book on disk (`statistics::HeadToHead`): loaded at
    /// start and saved when a round ends and at shutdown. A desktop host
    /// keeps it beside its runs; a dedicated server only when asked.
    pub head_to_head: Option<PathBuf>,
    /// Fun metrics folder (`fun_metrics.rs`, `docs/PRIVACY.md`). `None`, the
    /// default, records nothing. Arcade only: a campaign keeps its run file.
    pub fun_metrics: Option<PathBuf>,
    /// Optional idle-exit timeout in seconds for scale-to-zero hosting: when no
    /// human fighter is connected for this long, drain open sockets cleanly and
    /// stop the server. `None` (default) stays up indefinitely.
    pub idle_exit_seconds: Option<u64>,
    /// Reverse proxy CIDR ranges whose `X-Forwarded-For` header is trusted for
    /// bans, allow lists and per-IP caps. Empty by default (socket peer IP only).
    pub trusted_proxies: Vec<crate::access::Network>,
}

impl Default for ServerOptions {
    fn default() -> Self {
        ServerOptions {
            bind: "0.0.0.0:6767".to_string(),
            bots: 4,
            bot_policy: crate::bot_fill::BotPolicy::Fixed,
            fill_target: 0,
            bot_skill: crate::sim::BotSkill::default(),
            map: MapKind::default(),
            authored: None,
            difficulty: None,
            campaign_run: false,
            map_rotate: false,
            map_off: Vec::new(),
            playlist: false,
            playlist_friendly_fire: false,
            match_config: None,
            solo_broadcast: false,
            seed: 1,
            status_every_s: 60,
            join_secret: None,
            access: crate::access::AccessConfig::default(),
            console: false,
            join_audience: None,
            origin_allow: Vec::new(),
            spectator_tickets: false,
            human_summary: false,
            overview: None,
            tick_trace: None,
            head_to_head: None,
            fun_metrics: None,
            idle_exit_seconds: None,
            trusted_proxies: Vec::new(),
        }
    }
}

/// A dedicated server's stop: Ctrl+C (SIGINT) or SIGTERM, the signals a
/// terminal, a service manager and `docker stop` send. The handlers are
/// installed before this returns, so a signal that arrives before the loop
/// first polls the future still stops it cleanly: the loop then saves the
/// head-to-head book and files a half-played fun metrics match.
pub fn stop_signal() -> std::io::Result<impl Future<Output = ()>> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        Ok(async move {
            tokio::select! {
                _ = terminate.recv() => tracing::info!("SIGTERM received"),
                _ = interrupt.recv() => tracing::info!("Ctrl+C received"),
            }
        })
    }
    #[cfg(not(unix))]
    {
        Ok(async {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!("Ctrl+C received");
            } else {
                std::future::pending::<()>().await;
            }
        })
    }
}

/// Bind, accept clients, and tick the session until `shutdown` resolves.
/// When `ready` is Some, send the bound address only after loopback
/// `GET /status` has returned a schema 2 match line.
pub async fn run_server(
    options: ServerOptions,
    shutdown: impl Future<Output = ()>,
    ready: Option<tokio::sync::oneshot::Sender<SocketAddr>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_impl(options, shutdown, ready, None, None).await
}

pub(crate) async fn run_local_server(
    options: ServerOptions,
    shutdown: impl Future<Output = ()>,
    ready: tokio::sync::oneshot::Sender<SocketAddr>,
    local_run: LocalRunConfig,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_impl(options, shutdown, Some(ready), None, Some(local_run)).await
}

pub async fn run_server_with_metrics(
    options: ServerOptions,
    shutdown: impl Future<Output = ()>,
    ready: Option<tokio::sync::oneshot::Sender<SocketAddr>>,
    metrics: std::sync::Arc<std::sync::Mutex<RunMetrics>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_server_impl(options, shutdown, ready, Some(metrics), None).await
}

async fn run_server_impl(
    options: ServerOptions,
    shutdown: impl Future<Output = ()>,
    ready: Option<tokio::sync::oneshot::Sender<SocketAddr>>,
    metrics: Option<std::sync::Arc<std::sync::Mutex<RunMetrics>>>,
    local_run: Option<LocalRunConfig>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Complete bounded topology construction before advertising readiness.
    options.validate_bot_policy()?;
    // Keep it off the async executor, including single-threaded local harnesses.
    let map = options.map;
    let rotate = options.map_rotate;
    let playlist = options.playlist;
    if playlist
        && (rotate
            || options.authored.is_some()
            || options.solo_broadcast
            || options.match_config.is_some()
            || options.campaign_run
            || options.difficulty.is_some())
    {
        return Err(
            "the night playlist owns the map and the mode for the life of the process".into(),
        );
    }
    if !playlist && options.playlist_friendly_fire {
        return Err("playlist friendly fire requires --playlist".into());
    }
    if playlist {
        crate::sim::GameState::validate_night_playlist().map_err(std::io::Error::other)?;
    }
    let rotation = checked_rotation(&options)?;
    if let Some(config) = options
        .match_config
        .as_ref()
        .filter(|config| config.sabotage.five_vs_five)
    {
        if config.rules.mode() != crate::protocol::GameMode::Sabotage || options.bots > 10 {
            return Err(
                "five versus five requires Sabotage and at most ten initial rule bots".into(),
            );
        }
        if config.rules.only_weapon().is_some() {
            return Err(
                "five versus five Sabotage requires the finite Pistol start, without weapon-only mutators"
                    .into(),
            );
        }
    }
    if options.match_config.as_ref().is_some_and(|config| {
        config.rules.mode() == crate::protocol::GameMode::Duel
            && (options.bots > 2 || config.sabotage.five_vs_five)
    }) {
        return Err("a duel has two fighter seats: at most two initial rule bots".into());
    }
    if options
        .match_config
        .as_ref()
        .is_some_and(|config| config.rules.mode() == crate::protocol::GameMode::Ctf)
        && (options.authored.is_some() || map.ctf_stands().is_none())
    {
        return Err("capture the flag requires a map with validated flag stands".into());
    }
    if options
        .match_config
        .as_ref()
        .is_some_and(|config| config.rules.mode() == crate::protocol::GameMode::Sabotage)
        && (rotate || options.authored.is_some() || map.sabotage_map().is_none())
    {
        return Err(
            "sabotage requires a map with validated sites (Sector 9 or Low Water) and no rotation"
                .into(),
        );
    }
    if options
        .match_config
        .as_ref()
        .is_some_and(|config| config.rules.mode() == crate::protocol::GameMode::Conquest)
        && (rotate || options.authored.is_some() || map != crate::sim::MapKind::HoldfastAtoll)
    {
        return Err("conquest requires Holdfast Atoll and no rotation".into());
    }
    if (options.difficulty.is_some() || options.campaign_run) && options.authored.is_none() {
        return Err("difficulty requires an authored mission".into());
    }
    if options.authored.is_some()
        && (rotate
            || options.solo_broadcast
            || options.bots > 0
            || options.match_config.is_some()
            || map != MapKind::default())
    {
        return Err(
            "authored traversal requires --bots 0 and no arcade map, rotation or rule overrides"
                .into(),
        );
    }
    // A list that does not parse refuses to start rather than opening the door.
    let access = if options.access.is_empty() {
        None
    } else {
        Some(crate::access::AccessControl::load(options.access.clone())?)
    };
    let authored = options.authored.clone();
    let playlist_friendly_fire = options.playlist_friendly_fire;
    let mut session = tokio::task::spawn_blocking(move || -> std::io::Result<GameSession> {
        match authored {
            Some(source) => Ok(GameSession::with_authored_map(source.load()?)),
            None if playlist => Ok(GameSession::with_playlist_friendly_fire(
                playlist_friendly_fire,
            )),
            None => Ok(GameSession::with_map(map, rotate)),
        }
    })
    .await??;
    session.state.rotation = rotation;
    let mut durable_run: Option<DurableRun> = None;
    let epilogue =
        session.state.map.campaign_mission_id() == Some(crate::protocol::MissionId::StillHere);
    if epilogue {
        // Still Here keeps no save and runs no solo run. A saved survival
        // opens it, read without the writer lock, and nothing writes it back.
        if options.campaign_run {
            return Err("Still Here runs no campaign run of its own".into());
        }
        if let Some(local_run) = local_run {
            if !local_run.resume {
                return Err("Still Here opens read-only from a saved survival".into());
            }
            let hashes = crate::mission::run_file::store::CAMPAIGN_MISSIONS
                .map(crate::maps::AuthoredSource::bundled_content_sha256);
            let saved = match RunStore::inspect_with_hashes(&local_run.directory, hashes)? {
                crate::mission::run_file::store::RunProbe::Compatible(document) => *document,
                _ => return Err("no saved campaign survival to open Still Here".into()),
            };
            session.state.load_epilogue_entitlement(
                &saved,
                hashes[crate::mission::run_file::store::stage_index(
                    crate::protocol::MissionId::LocalException,
                )],
            )?;
            let _ = local_run
                .difficulty_ready
                .send(session.state.campaign_rules().difficulty);
        } else if let Some(difficulty) = options.difficulty {
            session.state.set_campaign_difficulty(difficulty)?;
        }
    } else if let Some(local_run) = local_run {
        if !options.campaign_run
            || !matches!(
                options.authored,
                Some(crate::maps::AuthoredSource::Mission(_))
            )
        {
            return Err("durable local run requires a bundled campaign mission".into());
        }
        let run = DurableRun::open(
            &mut session,
            &local_run.directory,
            local_run.resume,
            options.difficulty,
        )?;
        let _ = local_run
            .difficulty_ready
            .send(session.state.campaign_rules().difficulty);
        durable_run = Some(run);
    } else {
        if let Some(difficulty) = options.difficulty {
            session.state.set_campaign_difficulty(difficulty)?;
        }
        if options.campaign_run {
            session.state.enable_campaign_run()?;
        }
    }
    if session.state.map.mission().is_some() {
        tracing::info!(rules = ?session.state.campaign_rules(), "Campaign rules selected");
    }
    let probe = metrics
        .as_ref()
        .map(|m| std::sync::Arc::clone(&m.lock().unwrap_or_else(|e| e.into_inner()).input));
    let (game_tx, mut game_rx) = crate::net::game_channel_with_probe(probe);

    // Rotation advertises the maximum requirement before a client joins, so
    // switching maps cannot strand a legacy client inside a misrendered slab.
    let required_geometry = if options.authored.is_some() {
        crate::protocol::geometry_version(&session.state.map.arena().solids)
    } else {
        MapKind::ALL
            .into_iter()
            .filter(|candidate| rotate || playlist || *candidate == map)
            .map(|candidate| {
                crate::protocol::geometry_version(&crate::maps::arena(candidate).solids)
            })
            .max()
            .unwrap_or_else(crate::protocol::legacy_geometry_version)
    };
    // Discovery equipment delivers the private loadout, whose weapons now
    // include the Shiv. The delivery mode is independent of client version.
    let discovery =
        session.state.map.equipment_policy() == crate::protocol::EquipmentPolicy::Discovery;
    // Sides, lives and the golden Railgun need a client that renders them.
    let twisted = options
        .match_config
        .as_ref()
        .is_some_and(|config| !config.rules.is_plain());
    // Every production door speaks one current gameplay contract. Content
    // capabilities describe map features, not compatibility with older builds.
    let required_gameplay = crate::protocol::GAMEPLAY_VERSION;
    let shared_room = !options.campaign_run && !session.state.map.is_campaign();
    let required_geometry = if shared_room {
        crate::protocol::GEOMETRY_VERSION
    } else {
        required_geometry
    };
    session.state.seed(options.seed);
    if let Some(config) = options.match_config {
        session.state.apply_config(config);
    }
    // Opened before the listener so a bad path fails the start, not the match.
    let mut tick_trace = match options.tick_trace.as_deref() {
        Some(path) => {
            let trace =
                crate::tick_trace::TickTrace::create(path, TICK, crate::metrics::build_info())
                    .map_err(|error| -> Box<dyn std::error::Error + Send + Sync> {
                        format!("Tick trace {} could not be opened: {error}", path.display()).into()
                    })?;
            tracing::info!("Tick trace: writing {}", path.display());
            Some(trace)
        }
        None => None,
    };
    // Opened before the listener for the same reason: a folder that cannot
    // be written fails the start. A campaign keeps its own run file instead.
    let mut fun_metrics = open_fun_metrics(
        options.fun_metrics.as_deref(),
        shared_room && options.authored.is_none(),
    )?;
    let mut first_live = session.state.live_status(0);
    first_live.fun_metrics = fun_metrics.is_some();
    let live = std::sync::Arc::new(tokio::sync::RwLock::new(first_live));
    let mut net_server = NetServer::bind_with_requirements(
        &options.bind,
        game_tx.clone(),
        required_geometry,
        required_gameplay,
    )
    .await?;
    if shared_room {
        net_server.require_client_aim();
    }
    if fun_metrics.is_some() {
        net_server.announce_fun_metrics();
    }
    // Capability 4 and above installs a four-seat mission party. A shared
    // room's contract is the current gameplay version, which is above that.
    // The arcade roster stays open. Sabotage replaces this with its own pool.
    if shared_room || (twisted && !discovery) || playlist {
        net_server.open_arena_seats();
    }
    if let Some(slots) = session.configure_fighter_seats() {
        net_server.set_fighter_seats(slots, session.state.config.rules.mode());
        net_server.set_seat_holds(session.seat_holds());
    }
    if options.bot_policy == crate::bot_fill::BotPolicy::Auto {
        session.set_auto_fill(options.fill_target);
        net_server.set_auto_fill();
    }
    net_server.share_status(std::sync::Arc::clone(&live));
    net_server.share_resume(std::sync::Arc::clone(&session.resume));
    if let Some(metrics) = &metrics {
        let metrics = metrics.lock().unwrap_or_else(|poison| poison.into_inner());
        net_server.set_writer_probe(std::sync::Arc::clone(&metrics.writer));
    }
    session.resume.note_tick(session.state.tick);
    if let Some(secret) = options.join_secret.clone() {
        net_server.set_join_secret(secret);
    }
    let population = crate::admission_bounds::Population::default();
    session.share_population(population.clone());
    net_server.share_population(population);
    net_server.set_admission_policy(
        options.join_audience.clone(),
        options.origin_allow.clone(),
        options.spectator_tickets,
    );
    if !options.trusted_proxies.is_empty() {
        net_server.set_trusted_proxies(options.trusted_proxies.clone());
    }
    if options.campaign_run {
        net_server.reserve_solo_run()?;
        net_server.set_solo_bound_body(session.state.campaign_run_body());
    }
    let access_reload = access.map(|control| {
        let (bans, allows) = control.summary();
        tracing::info!(
            target: crate::net::AUDIT_TARGET,
            event = "lists_loaded",
            bans = ?bans,
            allows = ?allows,
        );
        net_server.set_access(control.subscribe());
        AbortOnDrop(tokio::spawn(control.watch(crate::access::RELOAD_EVERY)))
    });
    let bound = net_server.local_addr()?;
    let clients = net_server.clients.clone();
    let active_sessions = net_server.active_sessions();
    crate::metrics::mark_process_start();
    let mut tracker = crate::metrics::StatusTracker::new(net_server.traffic_totals(), TICK);

    // Accept must be running before the probe, and ready must wait until the
    // probe succeeds. A client that connects the moment ready fires can then
    // read the same match line.
    let mut accept_task = AbortOnDrop(tokio::spawn(async move {
        net_server.accept_loop().await;
    }));
    let probe_addr = crate::preflight::loopback_probe_addr(bound);
    let facts = crate::preflight::require_status(probe_addr).await.map_err(
        |error| -> Box<dyn std::error::Error + Send + Sync> {
            format!("Status preflight failed: {error}").into()
        },
    )?;
    tracing::info!(
        target: crate::logging::STARTUP_TARGET,
        "Status preflight: {probe_addr} answered. {map}, {kind}.",
        map = facts.map,
        kind = facts.kind
    );
    let joins = crate::preflight::join_checks(bound).await;
    let desk_wanted = options.console && options.authored.is_none() && !options.campaign_run;
    if options.human_summary {
        let addr = joins.primary(bound);
        let map_name = session.state.map.name();
        let mode_name = if session.state.map.is_authored() {
            "Campaign"
        } else {
            session.state.config.rules.mode().name()
        };
        println!("ready ws://{addr} {map_name} {mode_name} Ctrl-C stops");
    }
    if let Some(style) = options.overview {
        let facts = crate::operator::ReadyFacts {
            version: env!("LOCALEXCEPTION_CLI_VERSION").to_string(),
            map: session.state.map.name().to_string(),
            rules: if session.state.map.is_authored() {
                "Campaign".to_string()
            } else {
                session.state.config.rules.name()
            },
            campaign: options.authored.is_some() || options.campaign_run,
            playlist,
            map_rotate: rotate,
            bot_policy: options.bot_policy,
            bots: options.bots,
            fill_target: options.fill_target,
            joins: joins.clone(),
            ticketed: options.join_secret.is_some(),
            spectator_tickets: options.spectator_tickets && options.join_secret.is_some(),
            ban_list: options.access.ban_list.is_some(),
            allow_list: options.access.allow_list.is_some(),
            connection_cap: crate::net::connection_cap(),
            address_cap: crate::net::address_cap(),
            desk: match (options.console, desk_wanted) {
                (false, _) => crate::operator::DeskState::Off,
                (true, true) => crate::operator::DeskState::On,
                (true, false) => crate::operator::DeskState::Unavailable,
            },
            status_every_s: options.status_every_s,
            lan_beacon: crate::announce::should_announce(bound),
            fun_metrics: fun_metrics.is_some(),
        };
        print!("{}", crate::operator::ready_card(&facts, style));
    }
    let mut pulse = options
        .overview
        .map(|_| crate::operator::PulseClock::new(options.status_every_s));
    let _beacon = crate::announce::should_announce(bound)
        .then(|| AbortOnDrop(tokio::spawn(crate::announce::broadcast_loop(bound.port()))));
    if let Some(tx) = ready {
        let _ = tx.send(bound);
    }

    if !session.state.map.is_authored() {
        tracing::info!(
            target: crate::logging::STARTUP_TARGET,
            "Rules: {}",
            session.state.config.rules.name()
        );
    }
    // The head-to-head book is arcade only: a campaign party has no frags
    // between callsigns to keep.
    let head_to_head = options
        .head_to_head
        .clone()
        .filter(|_| !session.state.map.is_campaign());
    if let Some(path) = head_to_head.as_deref() {
        let (book, refused) = crate::statistics::HeadToHead::load(path);
        if let Some(reason) = refused {
            tracing::warn!(
                "Head-to-head book refused ({reason}); starting a fresh one. The next save replaces the file."
            );
        }
        session.state.head_to_head = book;
    }
    let mut head_to_head_warned = false;
    session.set_bot_skill(options.bot_skill);
    session.spawn_bots(options.bots);
    if options.authored.is_none() && !options.campaign_run {
        tracing::info!(
            target: crate::logging::STARTUP_TARGET,
            "{}",
            crate::preflight::population_note(
                session.bots.len(),
                crate::net::connection_cap(),
                crate::net::address_cap(),
            )
        );
    }
    if options.solo_broadcast {
        session.enable_solo_broadcast_ep0();
        tracing::info!("Solo Broadcast Episode 0 armed (Calibration / Central Parking)");
    }
    tracing::info!(
        target: crate::logging::STARTUP_TARGET,
        "Map: {} (id {}){}",
        session.state.map.name(),
        session.state.map.id(),
        if playlist {
            ", night playlist"
        } else if options.map_rotate {
            ", rotate each round"
        } else {
            ""
        }
    );

    let mut tick_interval = tokio::time::interval(TICK);
    tick_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut stats = crate::bench::TickStats::new();
    // The overview's pulse replaces the STATUS JSON line on a terminal.
    let mut status_interval =
        (options.status_every_s > 0 && options.overview.is_none()).then(|| {
            let mut i = tokio::time::interval(Duration::from_secs(options.status_every_s));
            i.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            i
        });
    tracing::info!(
        target: crate::logging::STARTUP_TARGET,
        "Simulation seed: {}",
        options.seed
    );

    tracing::info!(
        target: crate::logging::STARTUP_TARGET,
        "Game loop starting (20 Hz tick)"
    );

    let mut desk_rx = None;
    let desk_task = if desk_wanted {
        match spawn_venue_desk(options.access.ban_list.clone()) {
            Ok((calls, task)) => {
                desk_rx = Some(calls);
                Some(AbortOnDrop(task))
            }
            Err(error) => {
                tracing::warn!("Venue desk did not open: {error}. The match continues.");
                None
            }
        }
    } else {
        if options.console {
            tracing::warn!(
                "Venue desk is only for a dedicated arcade match. The match continues without it."
            );
        }
        None
    };

    tokio::pin!(shutdown);
    // The last world the tick encoded, so the next is also sent as a delta.
    let mut worlds = crate::protocol::delta::WorldEncoder::default();
    let idle_exit = options.idle_exit_seconds.map(Duration::from_secs);
    let mut idle_since: Option<std::time::Instant> = None;

    loop {
        tokio::select! {
            deadline = tick_interval.tick() => {
                let started = std::time::Instant::now();
                let started_unix = tick_trace.is_some().then(std::time::SystemTime::now);
                for cmd in game_tx.drain_batch(&mut game_rx) {
                    if let crate::net::GameCommand::CancelAutoJoin { client_id } = &cmd {
                        clients.lock().await.retain(|client| client.id != *client_id);
                    }
                    session.apply_command(cmd);
                }
                let expired = session.resume.expire(session.state.tick);
                for player_id in expired {
                    session.drop_expired_pawn(player_id);
                }
                let messages = session.tick_messages(TICK.as_secs_f32());
                if let Some(recorder) = fun_metrics.as_mut() {
                    recorder.observe(&session, &messages);
                }
                persist_local_run(&session.state, durable_run.as_mut())?;
                if session.state.round_state == crate::sim::RoundState::Ended {
                    save_head_to_head(&mut session.state, head_to_head.as_deref(), &mut head_to_head_warned);
                }
                session.resume.note_tick(session.state.tick);
                let elapsed = started.elapsed();
                let broadcasts = crate::net::Broadcast::encode_tick(messages, &mut worlds)?;
                // Each fighter's own view of the world (`crate::interest`).
                let views = session.interest_views(&broadcasts)?;
                let bytes: usize = broadcasts.iter().map(|broadcast| broadcast.text().len()).sum();
                let measured = started.elapsed();
                stats.record_tick(elapsed, bytes);
                let fanout_started = std::time::Instant::now();
                // Booth facts reach only the connections that watch.
                let watchers = if broadcasts
                    .iter()
                    .any(|broadcast| broadcast.audience() == crate::net::Audience::Spectators)
                {
                    session.spectator_ids()
                } else {
                    std::collections::HashSet::new()
                };
                let delivery = crate::session::broadcast_views_to_clients(&clients, &broadcasts, &watchers, &views).await;
                let broadcast_elapsed = fanout_started.elapsed();
                let connections;
                {
                    let now = std::time::Instant::now();
                    let clients_lock = clients.lock().await;
                    connections = clients_lock.len();
                    let refreshed = tracker.due(now);
                    if refreshed {
                        let pings: Vec<(uuid::Uuid, u16)> = clients_lock
                            .iter()
                            .filter_map(|client| Some((client.id, client.traffic().ping_ms()?)))
                            .collect();
                        session.note_pings(&pings);
                        let samples: Vec<crate::metrics::ClientSample<'_>> = clients_lock
                            .iter()
                            .map(|client| crate::metrics::ClientSample {
                                id: client.id,
                                traffic: client.traffic(),
                                queue_depth: client.queue_depth(),
                            })
                            .collect();
                        tracker.refresh(now, &samples);
                    }
                    drop(clients_lock);
                    let mut next = session.state.live_status(connections);
                    next.fun_metrics = fun_metrics.is_some();
                    tracker.apply(&mut next, now);
                    // The tracker does not know the match. The session does.
                    session.stamp_ops(&mut next);
                    // Once a second, with the snapshot `/status` serves.
                    if let (Some(clock), Some(style), true) = (pulse.as_mut(), options.overview, refreshed) {
                        if clock.due(now, &next) {
                            println!("{}", crate::operator::pulse_line(&next, crate::metrics::process_uptime(), style));
                        }
                    }
                    if let Ok(mut slot) = live.try_write() {
                        *slot = next;
                    }
                }
                let passes = session.take_seat_passes();
                if !passes.is_empty() {
                    let clients_lock = clients.lock().await;
                    for client in clients_lock.iter().filter(|client| passes.contains(&client.id)) {
                        client.seat_passed();
                    }
                }
                let unicasts = session.take_unicasts();
                let unicast_started = std::time::Instant::now();
                let unicast_delivery = send_unicasts(&clients, &session.client_to_player, &unicasts).await;
                let fanout_elapsed = broadcast_elapsed.saturating_add(unicast_started.elapsed());
                let finished = std::time::Instant::now();
                tracker.record_overflows(finished, delivery.queue_overflows + unicast_delivery.queue_overflows);
                tracker.record_tick(finished, finished.saturating_duration_since(started));
                if let Some(recorder) = fun_metrics.as_mut() {
                    recorder.tick_took(finished.saturating_duration_since(started));
                    recorder.after_tick(std::time::SystemTime::now());
                }
                if let (Some(trace), Some(started_unix)) = (tick_trace.as_mut(), started_unix) {
                    let deadline = deadline.into_std();
                    let skipped = trace.deadline(deadline);
                    trace.record(tick_sample(TickTraceInput {
                        messages: &broadcasts,
                        fallback_tick: session.state.tick,
                        started_unix,
                        late: started.saturating_duration_since(deadline),
                        skipped,
                        sim: elapsed,
                        measure: measured.saturating_sub(elapsed),
                        fanout: fanout_elapsed,
                        total: finished.saturating_duration_since(started),
                        clients: connections,
                        bytes,
                        overflows: delivery.queue_overflows + unicast_delivery.queue_overflows,
                    }));
                }
                if let Some(metrics) = &metrics {
                    let mut metrics = metrics.lock().unwrap_or_else(|poison| poison.into_inner());
                    metrics.session_ns.record(elapsed.as_nanos().min(u64::MAX as u128) as u64);
                    let encode = measured.saturating_sub(elapsed);
                    metrics.broadcast_encode_ns.record(encode.as_nanos().min(u64::MAX as u128) as u64);
                    metrics.fanout_ns.record(fanout_elapsed.as_nanos().min(u64::MAX as u128) as u64);
                    metrics.record_schedule(deadline.into_std(), started, finished.saturating_duration_since(started));
                    if let Some(tick) = snapshot_tick(&broadcasts) {
                        metrics.record_tick_start(tick, started);
                    }
                    metrics.record_delivery(delivery);
                    metrics.record_delivery(unicast_delivery);
                }
                if let Some(limit) = idle_exit {
                    let has_human = session
                        .state
                        .players
                        .iter()
                        .any(|p| p.role == crate::protocol::Role::Human);
                    if has_human {
                        idle_since = None;
                    } else {
                        let since = *idle_since.get_or_insert_with(std::time::Instant::now);
                        if since.elapsed() >= limit {
                            tracing::info!(
                                idle_seconds = limit.as_secs(),
                                "No human fighters connected; draining clients for idle exit"
                            );
                            break;
                        }
                    }
                }
            }

            _ = async { status_interval.as_mut().expect("guarded").tick().await },
                if status_interval.is_some() && stats.ticks() > 0 =>
            {
                let fighters = session.state.players.iter().filter(|p| p.is_participant()).count();
                let client_count = clients.lock().await.len();
                let report = stats.report(fighters, client_count);
                match serde_json::to_string(&report) {
                    Ok(json) => tracing::info!("STATUS {json}"),
                    Err(err) => tracing::warn!("status report could not be encoded: {err}"),
                }
            }

            Some(call) = async { desk_rx.as_mut().expect("guarded").recv().await }, if desk_rx.is_some() => {
                let status = matches!(call.verb, crate::desk::DeskVerb::Status);
                let outcome = match call.verb {
                    crate::desk::DeskVerb::Status => {
                        let who = session.desk(crate::desk::DeskVerb::Who);
                        let snapshot = live.read().await.clone();
                        let style = crate::operator::Style { ansi: false };
                        crate::desk::DeskOutcome::Text(crate::operator::desk_status(
                            &crate::operator::pulse_line(&snapshot, crate::metrics::process_uptime(), style),
                            &joins,
                            who.text(),
                        ))
                    }
                    verb => session.desk(verb),
                };
                let outcome = if status { crate::operator::with_tally(outcome, fun_metrics.is_some()) } else { outcome };
                if let crate::desk::DeskOutcome::Close { client_id, banned, .. } = &outcome {
                    let clients_lock = clients.lock().await;
                    if let Some(client) = clients_lock.iter().find(|client| client.id == *client_id) {
                        client.venue_close(*banned);
                    }
                }
                let _ = call.reply.send(outcome);
                persist_local_run(&session.state, durable_run.as_mut())?;
            }

            Some(cmd) = game_rx.recv() => {
                if let crate::net::GameCommand::CancelAutoJoin { client_id } = &cmd {
                    clients.lock().await.retain(|client| client.id != *client_id);
                }
                session.apply_command(cmd);
                for cmd in game_tx.drain_batch(&mut game_rx) {
                    if let crate::net::GameCommand::CancelAutoJoin { client_id } = &cmd {
                        clients.lock().await.retain(|client| client.id != *client_id);
                    }
                    session.apply_command(cmd);
                }
                persist_local_run(&session.state, durable_run.as_mut())?;
                let unicasts = session.take_unicasts();
                let delivery = send_unicasts(&clients, &session.client_to_player, &unicasts).await;
                tracker.record_overflows(std::time::Instant::now(), delivery.queue_overflows);
                if let Some(metrics) = &metrics {
                    metrics.lock().unwrap_or_else(|poison| poison.into_inner()).record_delivery(delivery);
                }
            }

            _ = &mut shutdown => {
                tracing::info!("Server shutdown requested");
                break;
            }
        }
    }
    // Stop accepting new sockets first, then ask every live client to close
    // cleanly (`server_shutdown` + CloseCode::Away) and wait briefly for their
    // close handshakes before flushing persistence and returning.
    accept_task.0.abort();
    let _ = (&mut accept_task.0).await;
    {
        let clients_lock = clients.lock().await;
        for client in clients_lock.iter() {
            client.shutdown_close();
        }
    }
    let drain_deadline = tokio::time::Instant::now() + Duration::from_secs(1);
    while active_sessions.load(std::sync::atomic::Ordering::Acquire) > 0 {
        if tokio::time::Instant::now() >= drain_deadline {
            tracing::warn!(
                remaining = active_sessions.load(std::sync::atomic::Ordering::Acquire),
                "Shutdown drain timed out with sessions still closing"
            );
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    save_head_to_head(
        &mut session.state,
        head_to_head.as_deref(),
        &mut head_to_head_warned,
    );
    if let Some(recorder) = fun_metrics.as_mut() {
        recorder.finish(std::time::SystemTime::now());
    }
    if let Some(trace) = tick_trace.take() {
        match trace.finish() {
            Ok(summary) => tracing::info!(
                "Tick trace complete: {} ticks, {} over budget, {} skipped periods, {} dropped",
                summary.ticks,
                summary.over_budget,
                summary.skipped_periods,
                summary.dropped
            ),
            Err(error) => tracing::warn!("Tick trace did not finish cleanly: {error}"),
        }
    }
    drop(desk_task);
    drop(access_reload);

    Ok(())
}

/// The fun metrics recorder when the host asked for one: arcade only, its
/// folder opened (and shredded) before the listener binds.
fn open_fun_metrics(
    dir: Option<&Path>,
    arcade: bool,
) -> Result<Option<crate::fun_metrics::HostRecorder>, Box<dyn std::error::Error + Send + Sync>> {
    let Some(dir) = dir else {
        return Ok(None);
    };
    if !arcade {
        return Err("fun metrics are for arcade matches; a campaign keeps its own run file".into());
    }
    let store = crate::fun_metrics::FunStore::open(dir).map_err(|error| {
        format!(
            "Fun metrics folder {} could not be opened: {error}",
            dir.display()
        )
    })?;
    Ok(Some(crate::fun_metrics::HostRecorder::start(
        store,
        std::time::SystemTime::now(),
    )))
}

fn spawn_venue_desk(
    ban_list: Option<PathBuf>,
) -> std::io::Result<(
    mpsc::UnboundedReceiver<crate::desk::DeskCall>,
    tokio::task::JoinHandle<()>,
)> {
    let (line_tx, line_rx) = mpsc::unbounded_channel();
    let (call_tx, call_rx) = mpsc::unbounded_channel();
    // A blocked read must not sit on the async runtime. Dropping this handle
    // detaches the thread; process exit does not wait for it.
    std::thread::Builder::new()
        .name("venue-desk".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            let mut line = String::new();
            loop {
                line.clear();
                match stdin.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if line_tx.send(line.clone()).is_err() {
                            break;
                        }
                    }
                }
            }
        })?;
    let task = tokio::spawn(async move {
        println!(
            "Venue desk. help, status, who, kick <name>, ban <name> [reason], say <sentence>, stats, shows, next, map <map> <mode>. Closing this input leaves the match running."
        );
        let mut out = std::io::stdout();
        crate::desk::serve(line_rx, call_tx, ban_list, &mut out).await;
        println!("Venue desk closed. The match keeps running.");
    });
    Ok((call_rx, task))
}

/// What the tick loop measured, before it becomes one trace record.
struct TickTraceInput<'a> {
    messages: &'a [std::sync::Arc<crate::net::Broadcast>],
    fallback_tick: u64,
    started_unix: std::time::SystemTime,
    late: Duration,
    skipped: u64,
    sim: Duration,
    measure: Duration,
    fanout: Duration,
    total: Duration,
    clients: usize,
    bytes: usize,
    overflows: u64,
}

/// The tick number clients see on this tick's Snapshot, if it built one.
fn snapshot_tick(messages: &[std::sync::Arc<crate::net::Broadcast>]) -> Option<u64> {
    messages.iter().find_map(|message| match message.message() {
        crate::protocol::ServerMessage::Snapshot(snapshot) => Some(snapshot.tick),
        _ => None,
    })
}

/// The record names the Snapshot tick the clients receive, so a client trace
/// joins on it. A tick without a Snapshot keeps the session's own counter.
fn tick_sample(input: TickTraceInput<'_>) -> crate::tick_trace::TickSample {
    use crate::tick_trace::micros;
    let tick = snapshot_tick(input.messages).unwrap_or(input.fallback_tick);
    crate::tick_trace::TickSample {
        tick,
        unix_us: crate::tick_trace::unix_micros(input.started_unix),
        late_us: micros(input.late),
        skipped: input.skipped,
        sim_us: micros(input.sim),
        measure_us: micros(input.measure),
        fanout_us: micros(input.fanout),
        total_us: micros(input.total),
        clients: u32::try_from(input.clients).unwrap_or(u32::MAX),
        messages: u32::try_from(input.messages.len()).unwrap_or(u32::MAX),
        bytes: u64::try_from(input.bytes).unwrap_or(u64::MAX),
        overflows: input.overflows,
    }
}

/// Ends an owned background task with the loop, including early error returns.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Save the head-to-head book when it has changed. A failed save keeps the
/// book in memory and warns once; the match never stops for it.
fn save_head_to_head(state: &mut crate::sim::GameState, path: Option<&Path>, warned: &mut bool) {
    let Some(path) = path else { return };
    if !state.head_to_head.is_dirty() || *warned {
        return;
    }
    if let Err(error) = state.head_to_head.save(path) {
        *warned = true;
        tracing::warn!(
            "Head-to-head book could not be saved to {}: {error}. It is kept for this session only.",
            path.display()
        );
    }
}

fn persist_local_run(
    state: &crate::sim::GameState,
    run: Option<&mut DurableRun>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run.map_or(Ok(()), |run| run.persist(state))
}

/// The one durable local run: the writer lock on `run.json`, how a session
/// opens a new run or resumes a saved one, and the write after each change.
/// The local child uses it, and in-process harnesses reach the same disk path
/// through it instead of a second save API.
pub struct DurableRun {
    store: RunStore,
    last: Option<RunDocument>,
}

impl DurableRun {
    /// Open `directory` for `session` before anyone is admitted. A new run
    /// must start at M01 and writes its initial document. A resume loads the
    /// saved entry or pending Continue, first promoting a saved departure
    /// into the next mission and writing that promotion.
    pub fn open(
        session: &mut GameSession,
        directory: &Path,
        resume: bool,
        difficulty: Option<CampaignDifficulty>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let content_sha256 = session
            .state
            .map
            .content_sha256()
            .ok_or("durable local run requires authored content")?;
        let current = session.state.map.campaign_mission_id();
        let hashes: crate::mission::run_file::store::ContentHashes = std::array::from_fn(|index| {
            let mission = crate::mission::run_file::store::CAMPAIGN_MISSIONS[index];
            if current == Some(mission) {
                content_sha256
            } else {
                crate::maps::AuthoredSource::bundled_content_sha256(mission)
            }
        });
        let store = RunStore::open_with_hashes(directory, hashes)?;
        let last = if resume {
            let mut saved = store.load()?.ok_or("no saved campaign run to resume")?;
            let target = current.ok_or("missing mission identity")?;
            if matches!(
                saved.step,
                crate::mission::run_file::SavedStep::AwaitingMission { .. }
            ) {
                if target == crate::protocol::MissionId::RecallNotice {
                    return Err("a saved transition cannot return to M01".into());
                }
                // Entering the next mission is the one gameplay transition a
                // resume writes: carried outcomes, refills and entry stock.
                saved = saved.promote_next(
                    target,
                    hashes[crate::mission::run_file::store::stage_index(target)],
                )?;
                store.save(&saved)?;
            } else if saved.stage_mission() != target {
                return Err("saved campaign run names another mission".into());
            }
            if !matches!(
                saved.step,
                crate::mission::run_file::SavedStep::MissionEntry { .. }
                    | crate::mission::run_file::SavedStep::PendingContinue { .. }
            ) {
                return Err("saved campaign run is not playable".into());
            }
            session.state.load_campaign_run(&saved)?;
            saved
        } else {
            if current != Some(crate::protocol::MissionId::RecallNotice) {
                return Err("new durable run must start at M01".into());
            }
            session
                .state
                .set_campaign_difficulty(difficulty.unwrap_or_default())?;
            session.state.enable_campaign_run()?;
            let mission = session
                .state
                .mission_state()
                .ok_or("campaign mission is missing")?;
            let initial = RunDocument::new(
                mission.run.ok_or("campaign run is missing")?.id,
                mission.rules,
                content_sha256,
            );
            store.save(&initial)?;
            initial
        };
        Ok(Self {
            store,
            last: Some(last),
        })
    }

    /// Write the session's current run document when it has changed.
    pub fn persist(
        &mut self,
        state: &crate::sim::GameState,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let Some(document) = state.campaign_run_document()? else {
            return Ok(());
        };
        if self.last.as_ref() != Some(&document) {
            self.store.save(&document)?;
            self.last = Some(document);
        }
        Ok(())
    }
}

#[cfg(test)]
mod head_to_head_tests {
    use super::save_head_to_head;
    use crate::sim::GameState;

    #[test]
    fn a_changed_book_is_saved_once_and_a_failed_save_warns_once() {
        let directory = std::env::temp_dir().join(format!(
            "localexception-run-book-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let path = directory.join("head-to-head.json");
        let mut state = GameState::new();
        let mut warned = false;
        // No path: nothing is written and nothing is said.
        state.head_to_head.record("Nightfall", "Pi");
        save_head_to_head(&mut state, None, &mut warned);
        assert!(state.head_to_head.is_dirty() && !warned);
        save_head_to_head(&mut state, Some(&path), &mut warned);
        assert!(!state.head_to_head.is_dirty() && !warned);
        let (book, refused) = crate::statistics::HeadToHead::load(&path);
        assert_eq!((book.frags("Nightfall", "Pi"), refused), (1, None));
        // Unchanged since: no second write.
        std::fs::remove_file(&path).unwrap();
        save_head_to_head(&mut state, Some(&path), &mut warned);
        assert!(!path.exists());
        // A path that cannot be written keeps the book in memory and warns once.
        std::fs::create_dir_all(&path).unwrap();
        state.head_to_head.record("Pi", "Nightfall");
        save_head_to_head(&mut state, Some(&path), &mut warned);
        assert!(warned && state.head_to_head.is_dirty());
        assert_eq!(state.head_to_head.frags("Pi", "Nightfall"), 1);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}

#[cfg(test)]
mod durable_run_tests {
    use super::DurableRun;
    use crate::maps::AuthoredSource;
    use crate::protocol::{CampaignDifficulty, MissionId, Role};
    use crate::session::GameSession;

    fn session(mission: MissionId) -> GameSession {
        GameSession::with_authored_map(AuthoredSource::Mission(mission).load().unwrap())
    }

    fn refusal(result: Result<DurableRun, Box<dyn std::error::Error + Send + Sync>>) -> String {
        result.err().unwrap().to_string()
    }

    #[test]
    fn one_run_file_opens_new_resumes_locks_and_writes_only_changes() {
        let directory = std::env::temp_dir().join(format!(
            "localexception-durable-run-{}",
            uuid::Uuid::new_v4()
        ));
        let mut m02 = session(MissionId::PersonsUnknown);
        assert_eq!(
            refusal(DurableRun::open(&mut m02, &directory, true, None)),
            "no saved campaign run to resume"
        );
        assert_eq!(
            refusal(DurableRun::open(&mut m02, &directory, false, None)),
            "new durable run must start at M01"
        );
        let mut m01 = session(MissionId::RecallNotice);
        let mut run = DurableRun::open(
            &mut m01,
            &directory,
            false,
            Some(CampaignDifficulty::Severe),
        )
        .unwrap();
        assert_eq!(
            m01.state.campaign_rules().difficulty,
            CampaignDifficulty::Severe
        );
        // The writer lock refuses a second owner of the same directory.
        let mut second = session(MissionId::RecallNotice);
        assert!(DurableRun::open(&mut second, &directory, true, None).is_err());
        // An unchanged document is not written again; a changed one is.
        std::fs::remove_file(directory.join("run.json")).unwrap();
        run.persist(&m01.state).unwrap();
        assert!(!directory.join("run.json").exists());
        m01.state
            .add_player(uuid::Uuid::from_u128(1), "Owner".into(), Role::Human);
        run.persist(&m01.state).unwrap();
        assert!(directory.join("run.json").exists());
        drop(run);
        let mut m01 = session(MissionId::RecallNotice);
        DurableRun::open(&mut m01, &directory, true, None).unwrap();
        assert_eq!(
            m01.state.campaign_rules().difficulty,
            CampaignDifficulty::Severe
        );
        let mut m02 = session(MissionId::PersonsUnknown);
        assert_eq!(
            refusal(DurableRun::open(&mut m02, &directory, true, None)),
            "saved campaign run names another mission"
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }
}

#[cfg(test)]
mod metrics_tests {
    use super::{RunMetrics, TICK};
    use std::time::Duration;
    #[test]
    fn input_pressure_counts_one_batch_through_churn_and_resets() {
        use crate::net::{game_channel_with_probe, GameCommand, InputPressure};
        let mut metrics = RunMetrics::default();
        let (tx, mut rx) = game_channel_with_probe(Some(metrics.input.clone()));
        let id = uuid::Uuid::from_u128(1);
        let send = || {
            tx.send(GameCommand::Action {
                client_id: id,
                action: Default::default(),
            })
            .unwrap()
        };
        let limit = rx.max_capacity();
        for _ in 0..limit + 66 {
            send();
        }
        for i in 1..=8 {
            tx.send(GameCommand::Detached {
                id: uuid::Uuid::from_u128(i),
            })
            .unwrap();
        }
        // The receive-first path has already taken one queued action.
        rx.try_recv().unwrap();
        send();
        assert_eq!(tx.drain_batch(&mut rx).count(), limit - 1 + 8 + 64);
        let input = metrics.report().input;
        assert_eq!(input.actions_received, limit as u64 + 67);
        assert_eq!(input.action_batches, 1);
        assert_eq!(input.actions_deferred, 67);
        assert_eq!(input.actions_evicted, 3);
        assert_eq!(input.peak_deferred, 64);
        assert_eq!(input.peak_lifecycle_backlog, 8);
        assert!(input.oldest_action_us.is_some());
        metrics.reset();
        assert_eq!(metrics.report().input, InputPressure::default());
        send();
        assert_eq!(tx.drain_batch(&mut rx).count(), 1);
        let recovered = metrics.report().input;
        assert_eq!(recovered.actions_received, 1);
        assert_eq!(
            (recovered.actions_deferred, recovered.peak_lifecycle_backlog),
            (0, 0)
        );
    }

    #[test]
    fn measured_ticks_count_lateness_skips_and_budget() {
        let mut metrics = RunMetrics::default();
        let first = std::time::Instant::now();
        metrics.record_schedule(
            first,
            first + Duration::from_millis(2),
            Duration::from_millis(4),
        );
        // The next deadline is three periods on: two were skipped.
        let late = first + TICK * 3;
        metrics.record_schedule(late, late + Duration::from_millis(10), TICK);
        let report = metrics.report();
        assert_eq!(report.tick_ms.count, 2);
        assert_eq!(report.late_ms.count, 2);
        assert!(report.late_ms.max >= 10.0 && report.late_ms.max < 11.0);
        assert_eq!(report.skipped_periods, 2);
        assert_eq!(report.over_budget, 1);
        // A measured window starts clean but keeps the deadline chain.
        metrics.reset();
        let next = late + TICK;
        metrics.record_schedule(next, next, Duration::from_millis(1));
        let report = metrics.report();
        assert_eq!((report.skipped_periods, report.over_budget), (0, 0));
        assert_eq!(report.tick_ms.count, 1);
    }
}

#[cfg(test)]
mod rotation_tests {
    use super::{run_server, ServerOptions};
    use crate::sim::MapKind;

    async fn refusal(options: ServerOptions) -> String {
        run_server(options, std::future::pending(), None)
            .await
            .expect_err("refused before bind")
            .to_string()
    }

    #[tokio::test]
    async fn a_rotation_that_cannot_start_is_refused_before_bind() {
        let base = ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 0,
            map_rotate: true,
            ..ServerOptions::default()
        };
        let every = refusal(ServerOptions {
            map_off: MapKind::ALL.to_vec(),
            ..base.clone()
        })
        .await;
        assert!(every.contains("every map"), "{every}");
        let start = refusal(ServerOptions {
            map_off: vec![MapKind::ArenaDuel],
            ..base.clone()
        })
        .await;
        assert!(start.contains("switched off"), "{start}");
        let fixed = refusal(ServerOptions {
            map_rotate: false,
            map_off: vec![MapKind::LowWater],
            ..base
        })
        .await;
        assert!(fixed.contains("--map-rotate"), "{fixed}");
    }
}

/// The map rotation a process may start with: `--map-off` only with
/// `--map-rotate` on a roster map, and never switching off the start map.
/// Called before any readiness lease, so a refused rotation never races a
/// parent closing stdin into a clean exit.
pub(crate) fn checked_rotation(
    options: &ServerOptions,
) -> Result<crate::sim::vote::Rotation, String> {
    let rotation = crate::sim::vote::Rotation::without(&options.map_off)?;
    if !options.map_off.is_empty() && (!options.map_rotate || options.authored.is_some()) {
        return Err("--map-off needs --map-rotate on a roster map".into());
    }
    if !rotation.is_on(options.map) {
        return Err(format!(
            "--map {} is switched off by --map-off; start on a map in the rotation",
            options.map.name()
        ));
    }
    Ok(rotation)
}
