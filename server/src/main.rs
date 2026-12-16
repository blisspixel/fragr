use clap::{CommandFactory, FromArgMatches, Parser};
use localexception_server::logging::{
    ansi_for_stream, init_logging, init_overview_logging, ColorChoice, OutputMode,
};
use localexception_server::run::{run_server, ServerOptions};
use std::io::IsTerminal;
use std::path::PathBuf;

// Eq is out because a threshold is a float; PartialEq still serves the tests.
#[derive(Parser, Debug, PartialEq)]
#[command(name = "localexception-server")]
#[command(about = "Fragr: Local Exception authoritative game server")]
#[command(version = env!("LOCALEXCEPTION_CLI_VERSION"))]
struct Args {
    /// Bind address for the WebSocket game server.
    #[arg(long, default_value = "0.0.0.0:6767", help_heading = "Match")]
    bind: String,

    /// Rule bots to spawn into the match.
    #[arg(long, default_value = "4", help_heading = "Match")]
    bots: usize,

    /// Fixed rule bots, no bots, or automatic total fighter population.
    #[arg(long, value_enum, default_value = "fixed", help_heading = "Match", conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"])]
    bot_policy: localexception_server::bot_fill::BotPolicy,

    /// How good the rule bots are, lowest first: tourist, walk-in, regular,
    /// headliner or no-crumbs. Every rung keeps the same honest eyes.
    #[arg(long, value_enum, default_value = "regular", help_heading = "Match", conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"])]
    bot_skill: localexception_server::sim::BotSkill,

    /// Desired total fighter count for automatic fill, 1 through 10.
    #[arg(long, default_value = "0", help_heading = "Match", conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"])]
    fill_target: usize,

    /// Map: 1/arena, 2/compliance-yard, 3/directive-17, 4/sector-9,
    /// 5/reclamation-gulch, 6/tripoint-works, 7/holdfast-atoll, 8/low-water.
    #[arg(long, default_value = "1", help_heading = "Match")]
    map: String,

    /// Load a local authored campaign development map. Requires --bots 0.
    #[arg(group = "campaign_source")]
    #[arg(long, help_heading = "Match", conflicts_with_all = ["map", "map_rotate", "solo_broadcast", "bench", "bench_verify_trace", "no_round_events"])]
    map_file: Option<PathBuf>,

    /// Run the bundled mission for a desktop parent. Readiness is JSON on stdout;
    /// stdin shutdown or EOF ends this loopback-only child.
    #[arg(group = "campaign_source")]
    #[arg(long, value_enum, hide = true, conflicts_with_all = ["bind", "bots", "map", "map_file", "map_rotate", "solo_broadcast", "no_round_events", "bench", "bench_verify_trace", "status_every_s"])]
    local_mission: Option<localexception_server::protocol::MissionId>,

    /// Own a desktop arcade server (FFA, TDM, CTF, Sabotage, Conquest, with mutators). Readiness is JSON
    /// on stdout; stdin shutdown or EOF ends only this explicit child.
    /// With --map-rotate, the podium votes on the next map.
    #[arg(long, hide = true, conflicts_with_all = ["campaign_source", "run_mode", "local_run_preview", "solo_broadcast", "no_round_events", "bench", "bench_verify_trace", "frag_limit", "capture_limit", "sabotage_format", "ready_line"])]
    desktop_host: bool,

    /// Loopback child for `localexception-agent-adapter mcp --local`. One flushed ArenaReady
    /// JSON line on stdout after bind; stdin shutdown or EOF stops only this child.
    /// Any arcade mode the dedicated server already accepts, including free-for-all.
    #[arg(long, hide = true, conflicts_with_all = ["campaign_source", "run_mode", "local_run_preview", "map_rotate", "solo_broadcast", "no_round_events", "bench", "bench_verify_trace", "console", "map_file", "campaign_run"])]
    ready_line: bool,

    /// Persist an owned desktop campaign run. Omit for ephemeral development runs.
    #[arg(long, value_enum, hide = true, requires = "local_mission")]
    run_mode: Option<localexception_server::local::LocalRunMode>,

    /// Read-only compatibility summary for the local campaign menu.
    #[arg(long, hide = true, conflicts_with_all = ["local_mission", "map_file", "map", "bots", "bind", "campaign_run", "difficulty", "bench", "bench_verify_trace"])]
    local_run_preview: bool,

    /// Shared campaign pressure. Fixed for this run; does not change arcade rules.
    #[arg(long, value_enum, requires = "campaign_source", help_heading = "Rules", conflicts_with_all = ["bench", "bench_verify_trace", "solo_broadcast", "map_rotate", "no_round_events"])]
    difficulty: Option<localexception_server::protocol::CampaignDifficulty>,

    /// One combatant, three mission-start continues. Leaving ends this run.
    #[arg(long, requires = "campaign_source", help_heading = "Rules")]
    campaign_run: bool,

    /// Move to the next map in the roster each round.
    #[arg(long, default_value_t = false, help_heading = "Match")]
    map_rotate: bool,

    /// Keep a map out of the rotation and the podium's map vote, repeatable:
    /// --map-off low-water --map-off 2. Takes the --map tokens. The map is not
    /// removed; the desk's rotation on brings it back.
    #[arg(
        long = "map-off",
        value_name = "MAP",
        requires = "map_rotate",
        help_heading = "Match"
    )]
    map_off: Vec<String>,

    /// Stay up and rotate the built-in night list of maps and modes.
    /// Sabotage plays its short match, including the half-time swap, before
    /// the list moves. Combines with `--friendly-fire` for an opt-in
    /// friendly-fire night; a fixed map, mode, mutator, or limit cannot combine.
    #[arg(long, default_value_t = false, help_heading = "Match", conflicts_with_all = ["map", "map_rotate", "map_file", "local_mission", "desktop_host", "solo_broadcast", "mode", "mutators", "preset", "frag_limit", "capture_limit", "sabotage_format", "sabotage_five_v_five", "no_round_events", "bench", "bench_verify_trace", "campaign_run", "difficulty", "run_mode", "local_run_preview"])]
    playlist: bool,

    /// Scrap League Solo Broadcast Episode 0 (Calibration / Central Parking).
    /// NODS clear + jammer dish + Auditor. MP unchanged when off.
    #[arg(long, default_value_t = false, help_heading = "Match")]
    solo_broadcast: bool,

    /// Disable timed compliance slowdowns and boss spawns for arena practice.
    #[arg(long, help_heading = "Rules", conflicts_with_all = ["solo_broadcast", "bench", "bench_verify_trace"])]
    no_round_events: bool,

    /// Match mode: ffa, tdm, ctf, sabotage, duel, or conquest. Conquest uses Holdfast Atoll.
    /// Capture the flag runs on Directive 17 or Sector 9; Sabotage runs on Sector 9 or Low Water.
    #[arg(long, value_enum, default_value_t = localexception_server::protocol::GameMode::Ffa, help_heading = "Match", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    mode: localexception_server::protocol::GameMode,

    /// A host rule twist, repeatable: rail-only, shotgun-only, fists-only,
    /// licence-to-kill, golden-rail, two-lives.
    #[arg(long = "mutator", value_enum, help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    mutators: Vec<localexception_server::protocol::Mutator>,

    /// A named rule package: standard, licence-to-kill, golden-rail,
    /// slappers-only, shotgun-wedding or rail-only. Any `--mutator` stacks on
    /// top.
    #[arg(long, value_enum, default_value_t = localexception_server::rules::preset::Preset::Standard, help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    preset: localexception_server::rules::preset::Preset,

    /// Team damage lands. Needs a team mode. Off by default.
    #[arg(long, help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    friendly_fire: bool,

    /// Frags that end a round: a fighter's in ffa, a side's in tdm.
    /// Defaults to 10 in ffa and 25 in tdm; unavailable in ctf.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=999), help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    frag_limit: Option<u32>,

    /// Captures that end a ctf round (default 3). Only valid with --mode ctf.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=99), help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    capture_limit: Option<u32>,

    /// Sabotage match length: short (halves of 4, first to 5, the default)
    /// or match (halves of 8, first to 9). Only valid with --mode sabotage.
    #[arg(long, value_enum, help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    sabotage_format: Option<localexception_server::protocol::SabotageFormat>,

    /// Limit Sabotage to ten seated fighters, five per side. Spectators remain welcome.
    #[arg(long, help_heading = "Rules", conflicts_with_all = ["campaign_source", "solo_broadcast", "bench", "bench_verify_trace"])]
    sabotage_five_v_five: bool,

    /// Benchmark instead of serving: run this many scripted fighters with no
    /// network, print one JSON report, and exit. The ruler for every change.
    #[arg(long, help_heading = "Benchmark")]
    bench: Option<usize>,

    /// Ticks to run in benchmark mode (20 per second of match time).
    #[arg(long, default_value_t = 1200, help_heading = "Benchmark", value_parser = clap::value_parser!(u64).range(1..))]
    bench_ticks: u64,

    /// Write a complete offline NDJSON recording to a new file. Parent directory
    /// must exist. No overwrite, network connection, or paid provider is involved.
    #[arg(long, requires = "bench", help_heading = "Benchmark")]
    bench_trace: Option<PathBuf>,

    /// Validate a recorded trace without opening a network connection.
    #[arg(long, conflicts_with = "bench", help_heading = "Benchmark")]
    bench_verify_trace: Option<PathBuf>,

    /// Run the benchmark twice and report whether the two matches agreed.
    #[arg(
        long,
        default_value_t = false,
        requires = "bench",
        help_heading = "Benchmark"
    )]
    bench_check: bool,

    /// Seed for the simulation's random stream. The same seed gives the same
    /// match, which is what makes two runs comparable.
    #[arg(long, default_value_t = 1, help_heading = "Benchmark")]
    seed: u64,

    /// Color mode for log output: auto, always, or never.
    #[arg(
        long,
        value_enum,
        default_value = "auto",
        help_heading = "Hosting and access"
    )]
    color: ColorChoice,

    /// Terminal output for a dedicated server: auto, overview, or log.
    /// Auto shows the operator overview when stdout and stderr are a
    /// terminal, and the full event log when redirected or run as a service.
    /// Log prints every frag, pickup and STATUS line. RUST_LOG still applies.
    #[arg(
        long,
        value_enum,
        help_heading = "Hosting and access",
        conflicts_with_all = [
            "desktop_host",
            "ready_line",
            "local_mission",
            "local_run_preview",
            "bench",
            "bench_verify_trace"
        ]
    )]
    output: Option<OutputMode>,

    /// Print the status report (tick time, bytes, budget use) this often, in
    /// seconds. The overview prints its one-line status at this cadence
    /// instead. Zero turns the periodic report off.
    #[arg(long, default_value_t = 60, help_heading = "Hosting and access")]
    status_every_s: u64,

    /// Write one NDJSON line per tick (lateness, skipped periods, simulation
    /// and delivery time) for stutter diagnosis. `LOCALEXCEPTION_TICK_TRACE` sets an
    /// absolute path when the host is launched by the client. Off by default.
    #[arg(long, value_name = "PATH", help_heading = "Hosting and access", conflicts_with_all = ["local_mission", "bench", "bench_verify_trace", "local_run_preview"])]
    tick_trace: Option<PathBuf>,

    /// Keep the head-to-head book (who has fragged whom, by callsign) in this
    /// file across restarts. A desktop host keeps it beside its runs without
    /// asking; a dedicated server keeps it in memory unless this is set.
    #[arg(long, value_name = "PATH", help_heading = "Hosting and access", conflicts_with_all = ["local_mission", "bench", "bench_verify_trace", "local_run_preview"])]
    head_to_head: Option<PathBuf>,

    /// Keep fun metrics: match-level tallies (frag pace, lead changes, gun
    /// shares, kill distances, time to contact, tick health), one file per
    /// match under the run directory (`LOCALEXCEPTION_RUN_DIR`), shredded after 67
    /// days. No callsign, id or address is recorded, every Welcome and
    /// `/status` says it is on, and nothing is sent anywhere. Off by default.
    #[arg(long, default_value_t = false, help_heading = "Hosting and access", conflicts_with_all = ["campaign_source", "local_mission", "local_run_preview", "bench", "bench_verify_trace", "solo_broadcast"])]
    fun_metrics: bool,

    /// Print a summary of the fun metrics in FOLDER (default: this host's own
    /// folder under the run directory) as the 1.0 bar's tables, and exit.
    /// Reads only; it never writes into the folder or sends anything.
    #[arg(long, value_name = "FOLDER", num_args = 0..=1, help_heading = "Hosting and access", conflicts_with_all = ["fun_metrics", "bench", "bench_verify_trace", "local_mission", "local_run_preview", "desktop_host", "ready_line", "console"])]
    fun_summary: Option<Option<PathBuf>>,

    /// Exit non-zero when a benchmark crosses a threshold below. This is what
    /// CI runs, so a regression is a failed build rather than a note nobody
    /// reads.
    #[arg(
        long,
        default_value_t = false,
        requires = "bench",
        help_heading = "Benchmark"
    )]
    bench_assert: bool,

    /// Largest share of the tick budget the p99 tick may use before
    /// `--bench-assert` fails. One tick in a hundred over half the budget
    /// means the next change has nowhere to go.
    #[arg(long, default_value_t = 0.5, help_heading = "Benchmark", value_parser = parse_budget_fraction)]
    bench_max_budget_p99: f64,

    /// Refuse these addresses. One IP or CIDR range per line, with optional
    /// `expires=YYYY-MM-DD` and `reason=...`. Read again every five seconds.
    #[arg(long, help_heading = "Hosting and access", conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"])]
    ban_list: Option<PathBuf>,

    /// Admit only these addresses, same format. A ban still wins.
    #[arg(long, help_heading = "Hosting and access", conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"])]
    allow_list: Option<PathBuf>,

    /// Reverse proxy IP or CIDR range allowed to supply `X-Forwarded-For` for
    /// client IP bans, allow lists and connection caps. Repeatable. Empty
    /// (default) trusts only the TCP peer address.
    #[arg(
        long = "trust-proxy",
        value_name = "CIDR",
        value_parser = localexception_server::access::Network::parse,
        help_heading = "Hosting and access",
        conflicts_with_all = ["local_mission", "local_run_preview", "bench", "bench_verify_trace"]
    )]
    trust_proxy: Vec<localexception_server::access::Network>,

    /// Drain open sockets and exit cleanly after this many seconds with no
    /// connected human fighters (for scale-to-zero containers). Off by default.
    #[arg(
        long,
        value_name = "SECONDS",
        value_parser = clap::value_parser!(u64).range(1..=86400),
        help_heading = "Hosting and access",
        conflicts_with_all = ["desktop_host", "ready_line", "local_mission", "local_run_preview", "bench", "bench_verify_trace"]
    )]
    idle_exit_seconds: Option<u64>,

    /// Local venue desk on this terminal: status, who, kick, ban, say, stats,
    /// shows, next, map and rotation. Type help. Closing the input leaves the match running.
    #[arg(
        long,
        default_value_t = false,
        help_heading = "Hosting and access",
        conflicts_with_all = [
            "desktop_host",
            "ready_line",
            "local_mission",
            "local_run_preview",
            "bench",
            "bench_verify_trace",
            "map_file"
        ]
    )]
    console: bool,
}

fn parse_budget_fraction(raw: &str) -> Result<f64, String> {
    let value: f64 = raw
        .parse()
        .map_err(|_| "expected a budget fraction".to_string())?;
    if value.is_finite() && value > 0.0 && value <= 1.0 {
        Ok(value)
    } else {
        Err("budget fraction must be finite and greater than zero, at most one".to_string())
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    localexception_server::metrics::mark_process_start();
    let matches = Args::command().get_matches();
    let args = Args::from_arg_matches(&matches)?;
    let head_to_head = head_to_head_path(&args);
    let fun_metrics = fun_metrics_dir(args.fun_metrics)?;
    if args.desktop_host
        && matches.value_source("bind") != Some(clap::parser::ValueSource::CommandLine)
    {
        return Err("--desktop-host requires an explicit --bind address".into());
    }
    // In benchmark mode the JSON report is the only thing on stdout, so logs
    // go to stderr and only warnings survive. A parent-owned child keeps the
    // plain log: its stdout carries machine readiness, not an operator card.
    let dedicated = !args.desktop_host
        && !args.ready_line
        && args.local_mission.is_none()
        && !args.local_run_preview
        && args.bench.is_none()
        && args.bench_verify_trace.is_none();
    let overview = dedicated && args.output.unwrap_or_default().resolve_overview();
    if overview {
        init_overview_logging(args.color);
    } else {
        init_logging(args.bench.is_some() || args.local_run_preview, args.color);
    }
    if args.local_run_preview {
        let preview = localexception_server::local::preview_run(
            localexception_server::protocol::MissionId::RecallNotice,
        )?;
        println!("{}", serde_json::to_string(&preview)?);
        return Ok(());
    }
    if let Some(mission) = args.local_mission {
        return localexception_server::local::serve_with_mode(
            mission,
            args.seed,
            args.difficulty.unwrap_or_default(),
            args.run_mode,
            std::io::stdin(),
            std::io::stdout(),
        )
        .await;
    }
    if let Some(folder) = &args.fun_summary {
        print!(
            "{}",
            localexception_server::fun_metrics::summary::host_report(folder.as_deref())?
        );
        return Ok(());
    }
    if let Some(path) = args.bench_verify_trace {
        let reader = std::io::BufReader::new(std::fs::File::open(path)?);
        let summary = localexception_server::trace::verify_trace(reader)?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }
    let map = localexception_server::sim::MapKind::from_cli(&args.map).ok_or_else(|| {
        let roster: Vec<String> = localexception_server::sim::MapKind::ALL
            .iter()
            .map(|m| format!("{} ({})", m.id(), m.name()))
            .collect();
        format!(
            "invalid --map {:?}; the roster is {}",
            args.map,
            roster.join(", ")
        )
    })?;
    let map_off = args
        .map_off
        .iter()
        .map(|raw| {
            localexception_server::sim::MapKind::from_cli(raw)
                .ok_or_else(|| format!("invalid --map-off {raw:?}; it takes the --map tokens"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(bots) = args.bench {
        let mut output = args
            .bench_trace
            .as_ref()
            .map(|path| {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map(std::io::BufWriter::new)
            })
            .transpose()?;
        let sink = output
            .as_mut()
            .map(|writer| writer as &mut dyn std::io::Write);
        let mut report = localexception_server::bench::run_bench_with_trace(
            bots,
            args.bench_ticks,
            map,
            args.seed,
            sink,
        )?;
        if args.bench_check {
            report = localexception_server::bench::check_repeated(report)?;
        }
        println!("{}", serde_json::to_string_pretty(&report)?);
        // A run that is not reproducible is a correctness failure, not a slow one.
        if report.deterministic == Some(false) {
            return Err("benchmark was not deterministic for this seed".into());
        }
        if args.bench_assert {
            let complaints =
                localexception_server::bench::check_thresholds(&report, args.bench_max_budget_p99);
            for complaint in &complaints {
                eprintln!("benchmark: {complaint}");
            }
            if !complaints.is_empty() {
                return Err("benchmark crossed a threshold".into());
            }
        }
        return Ok(());
    }

    let join_secret = match localexception_server::join_ticket::JoinSecret::from_process_env() {
        Ok(secret) => secret.map(std::sync::Arc::new),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let admission = localexception_server::admission_bounds::process_policy(join_secret.is_some());
    let access = localexception_server::access::AccessConfig {
        ban_list: args.ban_list,
        allow_list: args.allow_list,
    };
    if let Err(error) = localexception_server::access::validate(&access) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    let rules = match localexception_server::rules::RuleSet::new(
        args.mode,
        &args.preset.stack(&args.mutators),
        !args.playlist && args.friendly_fire,
    ) {
        Ok(rules) => rules,
        Err(error) => {
            eprintln!("invalid rule set: {error}");
            std::process::exit(2);
        }
    };
    if rules.mode() == localexception_server::protocol::GameMode::Ctf && args.frag_limit.is_some() {
        return Err("ctf uses --capture-limit, not --frag-limit".into());
    }
    if rules.mode() == localexception_server::protocol::GameMode::Conquest
        && args.frag_limit.is_some()
    {
        return Err("conquest is decided by tickets; --frag-limit does not apply".into());
    }
    if rules.mode() != localexception_server::protocol::GameMode::Ctf
        && args.capture_limit.is_some()
    {
        return Err("--capture-limit requires --mode ctf".into());
    }
    if rules.mode() == localexception_server::protocol::GameMode::Sabotage
        && args.frag_limit.is_some()
    {
        return Err("sabotage is won by rounds, not --frag-limit".into());
    }
    if rules.mode() != localexception_server::protocol::GameMode::Sabotage
        && args.sabotage_format.is_some()
    {
        return Err("--sabotage-format requires --mode sabotage".into());
    }
    let mut match_config = match_config(rules, args.frag_limit, args.no_round_events);
    // Plain free-for-all normally leaves defaults implicit. The desktop
    // child needs explicit rules to validate the match before reporting ready.
    if args.desktop_host {
        match_config.get_or_insert_with(Default::default);
    }
    if args.sabotage_five_v_five && args.mode != localexception_server::protocol::GameMode::Sabotage
    {
        return Err("--sabotage-five-v-five requires --mode sabotage".into());
    }
    if let Some(config) = match_config.as_mut() {
        config.sabotage.five_vs_five = args.sabotage_five_v_five;
        if let Some(format) = args.sabotage_format {
            config.sabotage.format = format;
        }
        if config.rules.mode() == localexception_server::protocol::GameMode::Ctf {
            config.capture_limit = Some(
                args.capture_limit
                    .unwrap_or(localexception_server::rules::CTF_CAPTURE_LIMIT),
            );
        }
    }
    let options = ServerOptions {
        bind: args.bind,
        bots: args.bots,
        bot_policy: args.bot_policy,
        fill_target: args.fill_target,
        bot_skill: args.bot_skill,
        map,
        authored: args
            .map_file
            .map(localexception_server::maps::AuthoredSource::File),
        difficulty: args.difficulty,
        campaign_run: args.campaign_run,
        map_rotate: args.map_rotate,
        map_off,
        playlist: args.playlist,
        playlist_friendly_fire: args.playlist && args.friendly_fire,
        match_config,
        solo_broadcast: args.solo_broadcast,
        seed: args.seed,
        status_every_s: args.status_every_s,
        join_secret,
        access,
        console: args.console,
        join_audience: admission.audience,
        origin_allow: admission.origins,
        spectator_tickets: admission.spectator_tickets,
        human_summary: !args.ready_line && !args.desktop_host,
        overview: overview.then(|| localexception_server::operator::Style {
            ansi: ansi_for_stream(args.color, std::io::stdout().is_terminal()),
        }),
        tick_trace: match args.tick_trace {
            Some(path) => Some(path),
            None => localexception_server::tick_trace::path_from_env()?,
        },
        head_to_head,
        fun_metrics,
        idle_exit_seconds: args.idle_exit_seconds,
        trusted_proxies: args.trust_proxy,
    };
    let started = if args.ready_line {
        localexception_server::local::serve_ready_line(options, std::io::stdin(), std::io::stdout())
            .await
    } else if args.desktop_host {
        localexception_server::local::serve_arena(options, std::io::stdin(), std::io::stdout())
            .await
    } else {
        run_server(options, localexception_server::run::stop_signal()?, None).await
    };
    started.map_err(|error| -> Box<dyn std::error::Error + Send + Sync> {
        if let Some(line) = localexception_server::net::address_in_use_line(error.as_ref()) {
            Box::new(PlainError(line))
        } else {
            error
        }
    })
}

/// `Termination` prints `Debug`. A taken port should be one readable line.
struct PlainError(String);

impl std::fmt::Debug for PlainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::fmt::Display for PlainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PlainError {}

/// Where the head-to-head book lives: the path asked for, beside the runs
/// for a desktop host, otherwise nowhere (a dedicated server keeps it in
/// memory).
/// The fun metrics folder under the run directory, when the host asked for
/// it. A run directory that cannot be named fails the start.
fn fun_metrics_dir(
    enabled: bool,
) -> Result<Option<PathBuf>, Box<dyn std::error::Error + Send + Sync>> {
    if !enabled {
        return Ok(None);
    }
    let store = localexception_server::fun_metrics::FunStore::for_host().map_err(|error| {
        format!("--fun-metrics needs a run directory (set LOCALEXCEPTION_RUN_DIR): {error}")
    })?;
    Ok(Some(store.dir().to_path_buf()))
}

fn head_to_head_path(args: &Args) -> Option<PathBuf> {
    match &args.head_to_head {
        Some(path) => Some(path.clone()),
        None if args.desktop_host => localexception_server::local::head_to_head_path().ok(),
        None => None,
    }
}

/// Arcade rules from the host's flags. None keeps the plain defaults, which
/// is also what an authored campaign map requires.
fn match_config(
    rules: localexception_server::rules::RuleSet,
    frag_limit: Option<u32>,
    no_round_events: bool,
) -> Option<localexception_server::sim::MatchConfig> {
    if rules.is_plain() && frag_limit.is_none() && !no_round_events {
        return None;
    }
    let defaults = localexception_server::sim::MatchConfig::default();
    let objective = rules.mode().objective();
    let sabotage = rules.mode() == localexception_server::protocol::GameMode::Sabotage;
    let conquest = rules.mode() == localexception_server::protocol::GameMode::Conquest;
    Some(localexception_server::sim::MatchConfig {
        frag_limit: (!objective).then(|| frag_limit.unwrap_or_else(|| rules.default_frag_limit())),
        // Sabotage runs its own muster, live and charge clocks.
        time_limit_ticks: if conquest {
            Some(20 * 60 * 10)
        } else {
            (!sabotage).then_some(defaults.time_limit_ticks).flatten()
        },
        boss_spawn_ticks: (!no_round_events && !objective)
            .then_some(defaults.boss_spawn_ticks)
            .flatten(),
        compliance_ping_ticks: (!no_round_events && !objective)
            .then_some(defaults.compliance_ping_ticks)
            .flatten(),
        rules,
        ..defaults
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conquest_match_config_has_ten_minute_ticket_clock_without_round_events() {
        for no_round_events in [false, true] {
            let rules = localexception_server::rules::RuleSet::new(
                localexception_server::protocol::GameMode::Conquest,
                &[],
                false,
            )
            .unwrap();
            let config = match_config(rules, None, no_round_events).unwrap();
            assert_eq!(config.time_limit_ticks, Some(600 * 20));
            assert_eq!(config.frag_limit, None);
            assert_eq!(config.capture_limit, None);
            assert_eq!(config.boss_spawn_ticks, None);
            assert_eq!(config.compliance_ping_ticks, None);
        }
    }
    use futures_util::{SinkExt, StreamExt};
    use std::net::SocketAddr;
    use std::time::Duration;
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    #[test]
    fn args_parse_color_choice() {
        let args = Args::try_parse_from(["localexception-server"]).expect("default args");
        assert_eq!(args.color, ColorChoice::Auto);

        let args = Args::try_parse_from(["localexception-server", "--color=always"])
            .expect("color always");
        assert_eq!(args.color, ColorChoice::Always);

        let args = Args::try_parse_from(["localexception-server", "--color", "never"])
            .expect("color never");
        assert_eq!(args.color, ColorChoice::Never);
    }

    #[test]
    fn output_is_a_dedicated_choice_and_parent_owned_children_refuse_it() {
        let args = Args::try_parse_from(["localexception-server"]).unwrap();
        assert_eq!(args.output, None, "auto is the unspoken default");
        for (word, mode) in [
            ("auto", OutputMode::Auto),
            ("overview", OutputMode::Overview),
            ("log", OutputMode::Log),
        ] {
            let args = Args::try_parse_from(["localexception-server", "--output", word]).unwrap();
            assert_eq!(args.output, Some(mode));
        }
        assert!(Args::try_parse_from(["localexception-server", "--output", "tui"]).is_err());
        assert!(Args::try_parse_from([
            "localexception-server",
            "--output",
            "overview",
            "--console"
        ])
        .is_ok());
        for refused in [
            &["localexception-server", "--output", "log", "--ready-line"][..],
            &["localexception-server", "--output", "log", "--desktop-host"][..],
            &["localexception-server", "--output", "log", "--bench", "4"][..],
            &[
                "localexception-server",
                "--output",
                "log",
                "--local-run-preview",
            ][..],
            &[
                "localexception-server",
                "--output",
                "overview",
                "--local-mission",
                "recall_notice",
            ][..],
        ] {
            assert!(Args::try_parse_from(refused).is_err(), "{refused:?}");
        }
        let mut help = Vec::new();
        Args::command().write_help(&mut help).unwrap();
        let help = String::from_utf8(help).unwrap();
        assert!(help.contains("--output <OUTPUT>"), "{help}");
        assert!(help.contains("status, who, kick"), "{help}");
    }

    #[test]
    fn the_head_to_head_book_is_kept_by_a_desktop_host_or_on_request() {
        let dedicated = Args::try_parse_from(["localexception-server"]).expect("default args");
        assert_eq!(head_to_head_path(&dedicated), None, "memory only");
        let asked = Args::try_parse_from(["localexception-server", "--head-to-head", "book.json"])
            .expect("hosted book");
        assert_eq!(head_to_head_path(&asked), Some(PathBuf::from("book.json")));
        let desktop =
            Args::try_parse_from(["localexception-server", "--desktop-host", "--mode", "tdm"])
                .expect("desktop host");
        assert_eq!(
            head_to_head_path(&desktop),
            localexception_server::local::head_to_head_path().ok()
        );
        assert!(head_to_head_path(&desktop).is_none_or(|path| path.ends_with("head-to-head.json")));
        assert!(
            Args::try_parse_from([
                "localexception-server",
                "--head-to-head",
                "b.json",
                "--bench",
                "4"
            ])
            .is_err(),
            "a benchmark keeps no book"
        );
    }

    #[test]
    fn tick_trace_is_off_by_default_and_refused_where_no_tick_loop_runs() {
        let args = Args::try_parse_from(["localexception-server"]).expect("default args");
        assert!(args.tick_trace.is_none());
        let args = Args::try_parse_from(["localexception-server", "--tick-trace", "ticks.ndjson"])
            .expect("hosted trace");
        assert_eq!(args.tick_trace, Some(PathBuf::from("ticks.ndjson")));
        for other in [
            ["--bench", "16"],
            ["--bench-verify-trace", "x.ndjson"],
            ["--local-mission", "recall_notice"],
        ] {
            let mut alone = vec!["localexception-server"];
            alone.extend(other);
            assert!(
                Args::try_parse_from(alone).is_ok(),
                "{other:?} parses alone"
            );
            let mut argv = vec!["localexception-server", "--tick-trace", "ticks.ndjson"];
            argv.extend(other);
            assert!(
                Args::try_parse_from(argv).is_err(),
                "--tick-trace with {other:?} would be silently ignored"
            );
        }
    }

    #[test]
    fn fun_metrics_are_off_unless_asked_and_never_ride_a_campaign_or_bench() {
        let plain = Args::try_parse_from(["localexception-server"]).unwrap();
        assert!(!plain.fun_metrics, "off by default");
        let on = Args::try_parse_from(["localexception-server", "--fun-metrics", "--mode", "tdm"])
            .unwrap();
        assert!(on.fun_metrics);
        assert!(
            Args::try_parse_from(["localexception-server", "--fun-metrics", "--playlist"]).is_ok()
        );
        assert!(
            Args::try_parse_from(["localexception-server", "--fun-metrics", "--console"]).is_ok()
        );
        assert!(Args::try_parse_from([
            "localexception-server",
            "--desktop-host",
            "--bind",
            "127.0.0.1:0",
            "--fun-metrics"
        ])
        .is_ok());
        for other in [
            vec!["--map-file", "mission.json"],
            vec!["--local-mission", "recall_notice"],
            vec!["--bench", "4"],
            vec!["--solo-broadcast"],
        ] {
            let mut argv = vec!["localexception-server", "--fun-metrics"];
            argv.extend(other.iter().copied());
            assert!(
                Args::try_parse_from(argv).is_err(),
                "--fun-metrics with {other:?}"
            );
        }
        assert_eq!(fun_metrics_dir(false).unwrap(), None);
        let mut help = Vec::new();
        Args::command().write_help(&mut help).unwrap();
        let help = String::from_utf8(help).unwrap();
        assert!(help.contains("--fun-metrics"), "a host can find it");
        assert!(help.contains("shredded after 67"));
    }

    #[test]
    fn a_host_reads_its_tally_from_the_release_binary() {
        let plain = Args::try_parse_from(["localexception-server"]).unwrap();
        assert_eq!(plain.fun_summary, None, "serving is the default");
        let own = Args::try_parse_from(["localexception-server", "--fun-summary"]).unwrap();
        assert_eq!(own.fun_summary, Some(None), "the host's own folder");
        let named =
            Args::try_parse_from(["localexception-server", "--fun-summary", "nights"]).unwrap();
        assert_eq!(named.fun_summary, Some(Some(PathBuf::from("nights"))));
        for other in [
            vec!["--fun-metrics"],
            vec!["--bench", "4"],
            vec!["--desktop-host"],
            vec!["--console"],
        ] {
            let mut argv = vec!["localexception-server", "--fun-summary"];
            argv.extend(other.iter().copied());
            assert!(
                Args::try_parse_from(argv).is_err(),
                "--fun-summary reads; it does not serve with {other:?}"
            );
        }
        let mut help = Vec::new();
        Args::command().write_help(&mut help).unwrap();
        assert!(String::from_utf8(help).unwrap().contains("--fun-summary"));
    }

    #[test]
    fn help_hides_child_process_flags_and_groups_match_hosting() {
        let mut help_buf = Vec::new();
        Args::command()
            .write_help(&mut help_buf)
            .expect("write help");
        let help_text = String::from_utf8(help_buf).expect("utf8 help");

        assert!(help_text.contains("Match:"));
        assert!(help_text.contains("Rules:"));
        assert!(help_text.contains("Hosting and access:"));
        assert!(help_text.contains("Benchmark:"));

        assert!(help_text.contains("--bind <BIND>"));
        assert!(help_text.contains("Bind address for the WebSocket game server"));
        assert!(help_text.contains("--bots <BOTS>"));
        assert!(help_text.contains("Rule bots to spawn into the match"));

        assert!(!help_text.contains("--local-mission"));
        assert!(!help_text.contains("--desktop-host"));
        assert!(!help_text.contains("--ready-line"));
        assert!(!help_text.contains("--run-mode"));
        assert!(!help_text.contains("--local-run-preview"));
    }

    #[test]
    fn difficulty_is_explicit_campaign_only_configuration() {
        for tier in ["assisted", "standard", "severe"] {
            assert!(Args::try_parse_from([
                "localexception-server",
                "--local-mission",
                "recall_notice",
                "--difficulty",
                tier
            ])
            .is_ok());
            assert!(Args::try_parse_from([
                "localexception-server",
                "--map-file",
                "mission.json",
                "--bots",
                "0",
                "--difficulty",
                tier
            ])
            .is_ok());
            assert!(Args::try_parse_from(["localexception-server", "--difficulty", tier]).is_err());
            assert!(Args::try_parse_from([
                "localexception-server",
                "--bench",
                "16",
                "--difficulty",
                tier
            ])
            .is_err());
        }
        assert!(Args::try_parse_from([
            "localexception-server",
            "--local-mission",
            "recall_notice",
            "--difficulty",
            "adaptive"
        ])
        .is_err());
    }

    #[test]
    fn local_mission_accepts_only_registered_bundled_missions() {
        for mission in localexception_server::protocol::MissionId::PLAYABLE {
            let name = serde_json::to_value(mission).unwrap();
            let args = Args::try_parse_from([
                "localexception-server",
                "--local-mission",
                name.as_str().unwrap(),
            ])
            .unwrap();
            assert_eq!(args.local_mission, Some(mission));
        }
        assert!(Args::try_parse_from(["localexception-server", "--local-mission", "m03"]).is_err());
        assert!(
            Args::try_parse_from(["localexception-server", "--local-mission", "epilogue"]).is_err()
        );
    }

    #[test]
    fn args_default_bind_and_bots() {
        let args = Args::try_parse_from(["localexception-server"]).expect("defaults");
        assert_eq!(args.bind, "0.0.0.0:6767");
        assert_eq!(args.bots, 4);
        assert_eq!(args.map, "1");
        assert!(!args.map_rotate);
        assert!(!args.solo_broadcast);
        assert_eq!(
            args.bot_skill,
            localexception_server::sim::BotSkill::Regular
        );
    }

    #[test]
    fn bot_skill_takes_every_rung_and_refuses_others() {
        for skill in localexception_server::sim::BotSkill::ALL {
            let args = Args::try_parse_from(["localexception-server", "--bot-skill", skill.id()])
                .expect("every rung parses");
            assert_eq!(args.bot_skill, skill);
        }
        assert!(Args::try_parse_from(["localexception-server", "--bot-skill", "elite"]).is_err());
        let args = Args::try_parse_from([
            "localexception-server",
            "--desktop-host",
            "--bind",
            "127.0.0.1:0",
            "--bot-skill",
            "no-crumbs",
        ])
        .expect("a desktop host picks its rung");
        assert_eq!(
            args.bot_skill,
            localexception_server::sim::BotSkill::NoCrumbs
        );
    }

    #[test]
    fn args_custom_bind_and_bots() {
        let args = Args::try_parse_from([
            "localexception-server",
            "--bind",
            "127.0.0.1:0",
            "--bots",
            "2",
        ])
        .expect("custom");
        assert_eq!(args.bind, "127.0.0.1:0");
        assert_eq!(args.bots, 2);
    }

    #[test]
    fn args_map_and_rotate() {
        let args = Args::try_parse_from([
            "localexception-server",
            "--map",
            "compliance-yard",
            "--map-rotate",
        ])
        .expect("map args");
        assert_eq!(args.map, "compliance-yard");
        assert!(args.map_rotate);
        assert!(localexception_server::sim::MapKind::from_cli(&args.map).is_some());
    }

    #[test]
    fn map_off_is_repeatable_and_needs_a_rotation() {
        let args = Args::try_parse_from([
            "localexception-server",
            "--map-rotate",
            "--map-off",
            "low-water",
            "--map-off",
            "7",
        ])
        .unwrap();
        assert_eq!(args.map_off, ["low-water", "7"]);
        assert!(Args::try_parse_from(["localexception-server", "--map-off", "2"]).is_err());
        let desktop = Args::try_parse_from([
            "localexception-server",
            "--desktop-host",
            "--map-rotate",
            "--map-off",
            "8",
        ]);
        assert!(desktop.is_ok(), "the desktop host may rotate");
    }

    #[test]
    fn playlist_is_a_night_list_not_a_fixed_mode() {
        let args = Args::try_parse_from(["localexception-server", "--playlist"]).unwrap();
        assert!(args.playlist);
        assert!(!args.friendly_fire);
        assert!(!args.map_rotate);
        let ff_playlist =
            Args::try_parse_from(["localexception-server", "--playlist", "--friendly-fire"])
                .unwrap();
        assert!(ff_playlist.playlist && ff_playlist.friendly_fire);
        for rejected in [
            &["localexception-server", "--playlist", "--map", "2"][..],
            &["localexception-server", "--playlist", "--mode", "tdm"][..],
            &["localexception-server", "--playlist", "--map-rotate"][..],
            &[
                "localexception-server",
                "--playlist",
                "--mutator",
                "rail-only",
            ][..],
            &["localexception-server", "--playlist", "--frag-limit", "5"][..],
            &["localexception-server", "--playlist", "--no-round-events"][..],
        ] {
            assert!(Args::try_parse_from(rejected).is_err(), "{rejected:?}");
        }
    }

    #[test]
    fn args_solo_broadcast() {
        let args =
            Args::try_parse_from(["localexception-server", "--solo-broadcast"]).expect("solo");
        assert!(args.solo_broadcast);
        let practice =
            Args::try_parse_from(["localexception-server", "--no-round-events"]).unwrap();
        assert!(practice.no_round_events);
        assert!(Args::try_parse_from([
            "localexception-server",
            "--solo-broadcast",
            "--no-round-events"
        ])
        .is_err());
    }

    #[test]
    fn host_picks_a_mode_and_repeatable_mutators() {
        use localexception_server::protocol::{GameMode, Mutator};
        let args = Args::try_parse_from([
            "localexception-server",
            "--mode",
            "tdm",
            "--mutator",
            "rail-only",
            "--mutator",
            "two-lives",
            "--friendly-fire",
            "--frag-limit",
            "30",
        ])
        .unwrap();
        assert_eq!(args.mode, GameMode::Tdm);
        assert_eq!(args.mutators, [Mutator::RailOnly, Mutator::TwoLives]);
        assert!(args.friendly_fire);
        let rules = localexception_server::rules::RuleSet::new(
            args.mode,
            &args.mutators,
            args.friendly_fire,
        )
        .unwrap();
        let config = match_config(rules, args.frag_limit, args.no_round_events).unwrap();
        assert_eq!(config.frag_limit, Some(30));
        assert!(config.boss_spawn_ticks.is_some());
        assert_eq!(config.rules.lives(), Some(2));

        let defaults = Args::try_parse_from(["localexception-server"]).unwrap();
        assert_eq!(defaults.mode, GameMode::Ffa);
        assert!(defaults.mutators.is_empty());
        assert!(match_config(Default::default(), None, false).is_none());
        let team = localexception_server::rules::RuleSet::new(GameMode::Tdm, &[], false).unwrap();
        assert_eq!(
            match_config(team, None, false).unwrap().frag_limit,
            Some(25)
        );
        let quiet = match_config(Default::default(), None, true).unwrap();
        assert_eq!(quiet.boss_spawn_ticks, None);
        assert_eq!(quiet.compliance_ping_ticks, None);
        assert_eq!(quiet.frag_limit, Some(10));

        let ctf = Args::try_parse_from([
            "localexception-server",
            "--mode",
            "ctf",
            "--map",
            "4",
            "--capture-limit",
            "2",
        ])
        .unwrap();
        assert_eq!(ctf.mode, GameMode::Ctf);
        assert_eq!(ctf.capture_limit, Some(2));
        let ctf_rules =
            localexception_server::rules::RuleSet::new(GameMode::Ctf, &[], false).unwrap();
        let ctf_config = match_config(ctf_rules, None, false).unwrap();
        assert_eq!(ctf_config.boss_spawn_ticks, None);
        assert_eq!(ctf_config.compliance_ping_ticks, None);

        let stacked = Args::try_parse_from([
            "localexception-server",
            "--preset",
            "shotgun-wedding",
            "--mutator",
            "licence-to-kill",
            "--mutator",
            "two-lives",
        ])
        .unwrap();
        let rules = localexception_server::rules::RuleSet::new(
            stacked.mode,
            &stacked.preset.stack(&stacked.mutators),
            stacked.friendly_fire,
        )
        .unwrap();
        assert_eq!(
            rules.mutators(),
            [
                Mutator::ShotgunOnly,
                Mutator::LicenceToKill,
                Mutator::TwoLives
            ]
        );
        let clash = Args::try_parse_from([
            "localexception-server",
            "--preset",
            "golden-rail",
            "--mutator",
            "licence-to-kill",
        ])
        .unwrap();
        assert!(localexception_server::rules::RuleSet::new(
            clash.mode,
            &clash.preset.stack(&clash.mutators),
            clash.friendly_fire
        )
        .is_err());
        assert_eq!(
            defaults.preset,
            localexception_server::rules::preset::Preset::Standard
        );

        for bad in [
            vec!["localexception-server", "--mutator", "low-gravity"],
            vec!["localexception-server", "--preset", "proximity-party"],
            vec![
                "localexception-server",
                "--playlist",
                "--preset",
                "golden-rail",
            ],
            vec![
                "localexception-server",
                "--preset",
                "golden-rail",
                "--bench",
                "4",
            ],
            vec!["localexception-server", "--frag-limit", "0"],
            vec!["localexception-server", "--mode", "tdm", "--solo-broadcast"],
            vec![
                "localexception-server",
                "--mutator",
                "rail-only",
                "--bench",
                "4",
            ],
            vec![
                "localexception-server",
                "--local-mission",
                "recall_notice",
                "--mode",
                "tdm",
            ],
        ] {
            assert!(Args::try_parse_from(&bad).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn ctf_refuses_an_unvalidated_map_with_or_without_rotation_before_binding() {
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Ctf,
            &[],
            false,
        )
        .unwrap();
        let config = match_config(rules, None, false).unwrap();
        for (map, rotate) in [
            (localexception_server::sim::MapKind::ComplianceYard, false),
            (localexception_server::sim::MapKind::ReclamationGulch, false),
            (localexception_server::sim::MapKind::TripointWorks, false),
            (localexception_server::sim::MapKind::LowWater, true),
            (localexception_server::sim::MapKind::ArenaDuel, true),
        ] {
            let error = run_server(
                ServerOptions {
                    map,
                    map_rotate: rotate,
                    match_config: Some(config.clone()),
                    bind: "127.0.0.1:0".to_string(),
                    ..ServerOptions::default()
                },
                std::future::pending::<()>(),
                None,
            )
            .await
            .unwrap_err();
            assert!(
                error.to_string().contains("validated flag stands"),
                "{map:?} rotate={rotate}: {error}"
            );
        }
    }

    #[tokio::test]
    async fn playlist_refuses_a_fixed_rule_set_before_binding() {
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Ffa,
            &[],
            false,
        )
        .unwrap();
        let error = run_server(
            ServerOptions {
                playlist: true,
                match_config: match_config(rules, None, true),
                bind: "127.0.0.1:0".to_string(),
                status_every_s: 0,
                ..ServerOptions::default()
            },
            std::future::pending::<()>(),
            None,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("night playlist"), "{error}");
    }

    #[tokio::test]
    async fn playlist_speaks_the_current_contract_and_keeps_arena_seats() {
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();
        let server = tokio::spawn(async move {
            run_server(
                ServerOptions {
                    bind: "127.0.0.1:0".to_string(),
                    bots: 0,
                    playlist: true,
                    status_every_s: 0,
                    ..Default::default()
                },
                async move {
                    let _ = shutdown_rx.await;
                },
                Some(ready_tx),
            )
            .await
            .map_err(|error| error.to_string())
        });
        let addr = tokio::time::timeout(Duration::from_secs(120), ready_rx)
            .await
            .expect("playlist ready timeout")
            .expect("playlist ready addr");
        let current = localexception_server::protocol::GAMEPLAY_VERSION;
        let geometry = localexception_server::protocol::GEOMETRY_VERSION;
        let mut held = Vec::new();
        for (version, geom, admitted) in [
            (current - 1, geometry, false),
            (current + 1, geometry, false),
            (current, 1, false),
            (current, geometry + 1, false),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
        ] {
            let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
            ws.send(Message::Text(
                serde_json::json!({
                    "type": "hello", "role": "human", "name": "Night",
                    "gameplay_version": version,
                    "geometry_version": geom,
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("playlist reply timeout");
            let welcomed = matches!(
                reply,
                Some(Ok(Message::Text(ref text))) if text.contains("\"welcome\"")
            );
            assert_eq!(
                welcomed, admitted,
                "capability {version} geometry {geom}: {reply:?}"
            );
            if admitted {
                held.push(ws);
            }
        }
        drop(held);
        let _ = shutdown_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    }

    /// A shared team room speaks this binary's contract. Six fighters fit
    /// because an arena rule set is not a four-seat mission party.
    #[tokio::test]
    async fn a_shared_rule_set_speaks_the_current_contract() {
        tokio::task::spawn_blocking(localexception_server::session::GameSession::new)
            .await
            .expect("navigation fixture");
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Tdm,
            &[],
            false,
        )
        .unwrap();
        let server = tokio::spawn(async move {
            run_server(
                ServerOptions {
                    bind: "127.0.0.1:0".to_string(),
                    bots: 0,
                    match_config: match_config(rules, None, true),
                    status_every_s: 0,
                    ..Default::default()
                },
                async move {
                    let _ = shutdown_rx.await;
                },
                Some(ready_tx),
            )
            .await
            .map_err(|e| e.to_string())
        });
        let addr = tokio::time::timeout(Duration::from_secs(5), ready_rx)
            .await
            .expect("ready timeout")
            .expect("ready addr");
        let current = localexception_server::protocol::GAMEPLAY_VERSION;
        let geometry = localexception_server::protocol::GEOMETRY_VERSION;
        let mut held = Vec::new();
        for (version, geom, admitted) in [
            (current - 1, geometry, false),
            (current + 1, geometry, false),
            (current, 1, false),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
            (current, geometry, true),
        ] {
            let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
            let hello = serde_json::json!({
                "type": "hello", "role": "human", "name": "Sided",
                "gameplay_version": version,
                "geometry_version": geom,
            });
            ws.send(Message::Text(hello.to_string().into()))
                .await
                .unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("reply timeout");
            let welcomed = matches!(
                reply,
                Some(Ok(Message::Text(ref text))) if text.contains("\"welcome\"")
            );
            assert_eq!(
                welcomed, admitted,
                "capability {version} geometry {geom}: {reply:?}"
            );
            if admitted {
                held.push(ws);
            }
        }
        drop(held);
        let _ = shutdown_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    }

    #[tokio::test]
    async fn ctf_speaks_the_current_contract_for_spectators_and_fighters() {
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Ctf,
            &[],
            false,
        )
        .unwrap();
        let mut config = match_config(rules, None, true).unwrap();
        config.capture_limit = Some(3);
        let server = tokio::spawn(async move {
            run_server(
                ServerOptions {
                    bind: "127.0.0.1:0".to_string(),
                    bots: 0,
                    map: localexception_server::sim::MapKind::Sector9,
                    map_rotate: true,
                    match_config: Some(config),
                    status_every_s: 0,
                    ..Default::default()
                },
                async move {
                    let _ = shutdown_rx.await;
                },
                Some(ready_tx),
            )
            .await
        });
        let addr = tokio::time::timeout(Duration::from_secs(20), ready_rx)
            .await
            .expect("ctf ready timeout")
            .expect("ctf ready addr");
        let current = localexception_server::protocol::GAMEPLAY_VERSION;
        let geometry = localexception_server::protocol::GEOMETRY_VERSION;
        for (version, geom, role, admitted) in [
            (current - 1, geometry, "spectator", false),
            (current - 1, geometry, "human", false),
            (current + 1, geometry, "human", false),
            (current, 1, "spectator", false),
            (current, geometry, "spectator", true),
            (current, geometry, "human", true),
        ] {
            let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
            ws.send(Message::Text(
                serde_json::json!({
                    "type": "hello", "role": role, "name": "FlagCheck",
                    "gameplay_version": version,
                    "geometry_version": geom,
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("ctf reply timeout");
            let welcomed = matches!(
                reply,
                Some(Ok(Message::Text(ref text))) if text.contains("\"welcome\"")
            );
            assert_eq!(
                welcomed, admitted,
                "{role} capability {version} geometry {geom}: {reply:?}"
            );
        }
        let _ = shutdown_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    }

    #[test]
    fn sabotage_takes_a_format_and_no_frag_or_capture_limit() {
        use localexception_server::protocol::GameMode;
        let args = Args::try_parse_from([
            "localexception-server",
            "--mode",
            "sabotage",
            "--map",
            "4",
            "--sabotage-format",
            "match",
        ])
        .unwrap();
        assert_eq!(args.mode, GameMode::Sabotage);
        assert_eq!(
            args.sabotage_format,
            Some(localexception_server::protocol::SabotageFormat::Match)
        );
        let rules =
            localexception_server::rules::RuleSet::new(GameMode::Sabotage, &[], false).unwrap();
        let config = match_config(rules, None, false).unwrap();
        assert_eq!(config.frag_limit, None, "rounds decide sabotage");
        assert_eq!(
            config.time_limit_ticks, None,
            "sabotage keeps its own clocks"
        );
        assert_eq!(config.boss_spawn_ticks, None);
        assert_eq!(config.compliance_ping_ticks, None);
        assert!(
            Args::try_parse_from(["localexception-server", "--sabotage-format", "pairs"]).is_err()
        );
    }

    #[tokio::test]
    async fn sabotage_refuses_a_map_without_sites_or_rotation_before_binding() {
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Sabotage,
            &[],
            false,
        )
        .unwrap();
        let config = match_config(rules, None, false).unwrap();
        for (map, rotate) in [
            (localexception_server::sim::MapKind::ArenaDuel, false),
            (localexception_server::sim::MapKind::Directive17, false),
            (localexception_server::sim::MapKind::Sector9, true),
        ] {
            let error = run_server(
                ServerOptions {
                    map,
                    map_rotate: rotate,
                    match_config: Some(config.clone()),
                    bind: "127.0.0.1:0".to_string(),
                    ..ServerOptions::default()
                },
                std::future::pending::<()>(),
                None,
            )
            .await
            .unwrap_err();
            assert!(
                error.to_string().contains("validated sites"),
                "{map:?} rotate={rotate}: {error}"
            );
        }
    }

    #[tokio::test]
    async fn sabotage_speaks_the_current_contract_for_spectators_and_fighters() {
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();
        let rules = localexception_server::rules::RuleSet::new(
            localexception_server::protocol::GameMode::Sabotage,
            &[],
            false,
        )
        .unwrap();
        let config = match_config(rules, None, true).unwrap();
        let server = tokio::spawn(async move {
            run_server(
                ServerOptions {
                    bind: "127.0.0.1:0".to_string(),
                    bots: 0,
                    map: localexception_server::sim::MapKind::Sector9,
                    match_config: Some(config),
                    status_every_s: 0,
                    ..Default::default()
                },
                async move {
                    let _ = shutdown_rx.await;
                },
                Some(ready_tx),
            )
            .await
        });
        let addr = tokio::time::timeout(Duration::from_secs(20), ready_rx)
            .await
            .expect("sabotage ready timeout")
            .expect("sabotage ready addr");
        let current = localexception_server::protocol::GAMEPLAY_VERSION;
        let geometry = localexception_server::protocol::GEOMETRY_VERSION;
        for (version, geom, role, admitted) in [
            (current - 1, geometry, "spectator", false),
            (current - 1, geometry, "agent", false),
            (current + 1, geometry, "agent", false),
            (current, 1, "spectator", false),
            (current, geometry, "spectator", true),
            (current, geometry, "agent", true),
        ] {
            let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
            ws.send(Message::Text(
                serde_json::json!({
                    "type": "hello", "role": role, "name": "SiteCheck",
                    "gameplay_version": version,
                    "geometry_version": geom,
                })
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(5), ws.next())
                .await
                .expect("sabotage reply timeout");
            let welcomed = matches!(
                reply,
                Some(Ok(Message::Text(ref text))) if text.contains("\"welcome\"")
            );
            assert_eq!(
                welcomed, admitted,
                "{role} capability {version} geometry {geom}: {reply:?}"
            );
        }
        let _ = shutdown_tx.send(());
        let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    }

    #[tokio::test]
    async fn run_server_ws_hello_welcome_tick_then_shutdown() {
        // This test times the wire handshake, not cold topology construction.
        // Prepare the same immutable roster before starting its network timers.
        tokio::task::spawn_blocking(localexception_server::session::GameSession::new)
            .await
            .expect("navigation fixture");
        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();

        let server = tokio::spawn(async move {
            run_server(
                ServerOptions {
                    campaign_run: false,
                    authored: None,
                    difficulty: None,
                    bind: "127.0.0.1:0".to_string(),
                    bots: 1,
                    bot_skill: localexception_server::sim::BotSkill::default(),
                    bot_policy: localexception_server::bot_fill::BotPolicy::Fixed,
                    fill_target: 0,
                    map: localexception_server::sim::MapKind::ArenaDuel,
                    map_rotate: false,
                    map_off: Vec::new(),
                    playlist: false,
                    playlist_friendly_fire: false,
                    match_config: None,
                    solo_broadcast: false,
                    seed: 1,
                    status_every_s: 0,
                    join_secret: None,
                    access: Default::default(),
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
                },
                async move {
                    let _ = shutdown_rx.await;
                },
                Some(ready_tx),
            )
            .await
            .map_err(|e| e.to_string())
        });

        let addr = tokio::time::timeout(Duration::from_secs(2), ready_rx)
            .await
            .expect("ready timeout")
            .expect("ready addr");

        let url = format!("ws://{}", addr);
        let (ws, _) = connect_async(&url).await.expect("connect");
        let (mut sink, mut stream) = ws.split();

        let hello = serde_json::json!({
            "type": "hello",
            "role": "agent",
            "name": "CovClimb",
            "gameplay_version": localexception_server::protocol::GAMEPLAY_VERSION,
            "geometry_version": localexception_server::protocol::GEOMETRY_VERSION,
        });
        sink.send(Message::Text(hello.to_string().into()))
            .await
            .expect("send hello");

        let welcome = tokio::time::timeout(Duration::from_secs(2), stream.next())
            .await
            .expect("welcome timeout")
            .expect("welcome msg")
            .expect("welcome ok");
        let Message::Text(text) = welcome else {
            panic!("expected text welcome, got {welcome:?}");
        };
        let v: serde_json::Value = serde_json::from_str(&text).expect("welcome json");
        assert_eq!(v["type"], "welcome");
        assert!(v["player_id"].is_string(), "player_id={}", v["player_id"]);

        let player_id = &v["player_id"];
        // Private equipment and aim updates can win the race with the first
        // broadcast. Neither may precede the session's initial map.
        let mut initial_map = None;
        let mut saw_startup_broadcast = false;
        let mut saw_tick = false;
        for _ in 0..8 {
            let msg = tokio::time::timeout(Duration::from_secs(2), stream.next())
                .await
                .expect("tick timeout")
                .expect("tick msg")
                .expect("tick ok");
            let Message::Text(text) = msg else {
                panic!("expected text broadcast, got {msg:?}");
            };
            let v: serde_json::Value = serde_json::from_str(&text).expect("json");
            match v["type"].as_str().unwrap_or("") {
                "map_info" => {
                    assert!(v["solids"].is_array(), "map_info carries solids: {text}");
                    assert!(v["half_extent"].as_f64().unwrap_or(0.0) > 0.0);
                    // A join before tick one gets both its private map
                    // and the session's one-time startup broadcast.
                    if let Some(first) = &initial_map {
                        assert!(!saw_startup_broadcast, "repeated startup broadcast");
                        assert_eq!(first, &v, "map changed during admission");
                        saw_startup_broadcast = true;
                    } else {
                        initial_map = Some(v);
                    }
                }
                "loadout" => {
                    assert!(initial_map.is_some(), "equipment before map");
                    assert_eq!(&v["player_id"], player_id, "another fighter's equipment");
                    assert!(v["weapons"].as_array().unwrap().contains(&v["selected"]));
                }
                "aim" => {
                    assert!(initial_map.is_some(), "aim before map");
                    let localexception_server::protocol::ServerMessage::Aim(aim) =
                        serde_json::from_str(&text).expect("aim message")
                    else {
                        panic!("expected private aim update");
                    };
                    let owner = serde_json::from_value(player_id.clone()).expect("welcome id");
                    aim.validate_for(Some(owner), None).expect("private aim");
                }
                "snapshot" | "event" => {
                    assert!(initial_map.is_some(), "broadcast before map");
                    saw_tick = true;
                }
                other => panic!("unexpected message type {other}: {text}"),
            }
            if saw_tick {
                break;
            }
        }
        assert!(
            initial_map.is_some(),
            "a joining fighter should get the map"
        );
        assert!(saw_tick, "and then receive tick broadcasts");

        let _ = shutdown_tx.send(());
        let result = tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .expect("server join timeout")
            .expect("server task");
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn server_options_default_matches_cli_defaults() {
        let options = ServerOptions::default();
        let args = Args::try_parse_from(["localexception-server"]).expect("defaults");
        assert_eq!(options.bind, args.bind);
        assert_eq!(options.bots, args.bots);
        assert!(options.match_config.is_none());
    }

    #[test]
    fn access_lists_are_dedicated_server_flags() {
        let args = Args::try_parse_from([
            "localexception-server",
            "--ban-list",
            "bans.txt",
            "--allow-list",
            "allow.txt",
        ])
        .unwrap();
        assert_eq!(args.ban_list, Some(PathBuf::from("bans.txt")));
        assert_eq!(args.allow_list, Some(PathBuf::from("allow.txt")));
        let defaults = Args::try_parse_from(["localexception-server"]).unwrap();
        assert!(defaults.ban_list.is_none() && defaults.allow_list.is_none());
        for flag in ["--ban-list", "--allow-list"] {
            assert!(Args::try_parse_from([
                "localexception-server",
                "--local-mission",
                "recall_notice",
                flag,
                "list.txt"
            ])
            .is_err());
            assert!(Args::try_parse_from([
                "localexception-server",
                "--bench",
                "4",
                flag,
                "list.txt"
            ])
            .is_err());
        }
    }

    #[tokio::test]
    async fn run_server_refuses_a_malformed_list_before_binding() {
        let path = std::env::temp_dir().join(format!(
            "localexception-main-ban-{}-{}.txt",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&path, "203.0.113.0/33\n").unwrap();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<SocketAddr>();
        let result = run_server(
            ServerOptions {
                bind: "127.0.0.1:0".to_string(),
                bots: 0,
                status_every_s: 0,
                access: localexception_server::access::AccessConfig {
                    ban_list: Some(path.clone()),
                    allow_list: None,
                },
                ..ServerOptions::default()
            },
            std::future::pending::<()>(),
            Some(ready_tx),
        )
        .await;
        let error = result
            .expect_err("a malformed list must not start")
            .to_string();
        assert!(error.contains("line 1"), "{error}");
        assert!(ready_rx.await.is_err(), "nothing was bound");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn benchmark_cli_rejects_invalid_limits_and_conflicting_operations() {
        for fraction in ["NaN", "inf", "0", "-0.5", "1.1", "garbage"] {
            assert!(Args::try_parse_from([
                "localexception-server",
                "--bench-max-budget-p99",
                fraction
            ])
            .is_err());
        }
        assert!(Args::try_parse_from([
            "localexception-server",
            "--bench",
            "4",
            "--bench-ticks",
            "0"
        ])
        .is_err());
        assert!(
            Args::try_parse_from(["localexception-server", "--bench-trace", "match.ndjson"])
                .is_err()
        );
        assert!(Args::try_parse_from([
            "localexception-server",
            "--bench",
            "4",
            "--bench-verify-trace",
            "match.ndjson"
        ])
        .is_err());
        let args = Args::try_parse_from([
            "localexception-server",
            "--bench",
            "16",
            "--bench-check",
            "--bench-assert",
            "--bench-trace",
            "match.ndjson",
        ])
        .unwrap();
        assert_eq!(args.bench, Some(16));
        assert!(args.bench_check && args.bench_assert);
        assert_eq!(args.bench_trace, Some(PathBuf::from("match.ndjson")));
    }

    #[test]
    fn hosting_flags_parse_trust_proxy_and_idle_exit_seconds() {
        let args = Args::try_parse_from([
            "localexception-server",
            "--trust-proxy",
            "127.0.0.1/32",
            "--trust-proxy",
            "10.0.0.0/8",
            "--idle-exit-seconds",
            "600",
        ])
        .unwrap();
        assert_eq!(args.trust_proxy.len(), 2);
        assert_eq!(args.idle_exit_seconds, Some(600));
        assert!(
            Args::try_parse_from(["localexception-server", "--trust-proxy", "not-a-cidr"]).is_err()
        );
        assert!(
            Args::try_parse_from(["localexception-server", "--idle-exit-seconds", "0"]).is_err()
        );
        assert!(Args::try_parse_from([
            "localexception-server",
            "--desktop-host",
            "--bind",
            "127.0.0.1:0",
            "--idle-exit-seconds",
            "60",
        ])
        .is_err());
    }
}
