//! Command line front end for the agent playtest harness.

use clap::Parser;
use localexception_playtest::{
    check_contested_ctf, check_contested_sabotage, check_ctf_route_smoke,
    check_sabotage_route_smoke, check_thresholds, run, Config, Policy,
};
use std::path::{Path, PathBuf};
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(
    name = "localexception-playtest",
    version = env!("LOCALEXCEPTION_CLI_VERSION"),
    about = "Scripted agents play Local Exception rounds in-process and file a metrics report."
)]
struct Cli {
    /// Guided campaign trials with limited vision, reaction and aim.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "bot_survey", "sabotage_survey", "traffic",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke", "sabotage_contested",
        "survey_bots", "sabotage_format", "fanout_seconds", "agents", "rounds", "map",
        "frag_limit", "capture_limit", "time_limit_seconds", "mode", "mutators", "tiers",
        "soak_seconds", "soak_sample_seconds", "soak_bots", "soak_spectators",
        "soak_map_rotate", "soak_server", "soak_log", "traffic_fighters",
        "traffic_spectators", "traffic_seconds", "traffic_hz", "traffic_burst", "traffic_bots", "traffic_server"
    ])]
    campaign_survey: bool,
    /// Bounded campaign endpoint. M19 starts with its standalone discovery kit;
    /// m02-carry saves an earned M01 departure and reopens a bounded M02 window.
    #[arg(long, value_enum, requires = "campaign_survey", default_value_t = localexception_playtest::campaign::Scenario::RecallNotice)]
    survey_mission: localexception_playtest::campaign::Scenario,
    /// Prove a joined fighter takes and scores a flag through a real socket.
    #[arg(long, conflicts_with_all = [
        "ctf_contested", "fanout_matrix", "fanout_seconds", "soak",
        "agents", "rounds", "map", "frag_limit", "capture_limit",
        "time_limit_seconds", "max_seconds", "assert", "seed", "mode",
        "mutators", "tiers", "soak_seconds", "soak_sample_seconds",
        "soak_bots", "soak_spectators", "soak_map_rotate", "soak_server",
        "soak_log"
    ])]
    ctf_route_smoke: bool,
    /// Assert combat and flag replication in a contested CTF observation.
    #[arg(long, requires = "assert", conflicts_with_all = ["soak", "fanout_matrix"])]
    ctf_contested: bool,
    /// Prove an unopposed attacker plants and a defender defuses over a real
    /// socket on Sector 9, using the shared Sabotage controller.
    #[arg(long, conflicts_with_all = [
        "ctf_route_smoke", "ctf_contested", "sabotage_contested", "fanout_matrix",
        "soak", "agents", "rounds", "map", "frag_limit", "capture_limit",
        "time_limit_seconds", "max_seconds", "assert", "seed", "mode",
        "mutators", "tiers"
    ])]
    sabotage_route_smoke: bool,
    /// Assert a contested Sabotage round: results, frags, pickups and rules.
    #[arg(long, requires = "assert", conflicts_with_all = ["soak", "fanout_matrix", "ctf_contested"])]
    sabotage_contested: bool,
    /// Run the local fighter and spectator delivery matrix instead of a round.
    #[arg(long)]
    fanout_matrix: bool,
    /// With --fanout-matrix: the stress rows instead (slow and stalled
    /// watchers, steady and bursty input probes) on Tripoint Works.
    #[arg(long, requires = "fanout_matrix")]
    fanout_stress: bool,
    /// With --fanout-matrix: the link rows instead. Four watchers read
    /// through a simulated link (capacity, delay, jitter, loss, outages) in
    /// this process, on loopback; see `localexception_playtest::link`.
    #[arg(long, requires = "fanout_matrix", conflicts_with = "fanout_stress")]
    fanout_link: bool,
    /// Bots-only Sabotage survey on Sector 9: whole seeded matches of rule
    /// bots on the session, without sockets. Asserts plants, defuses, round
    /// wins for both sides and no stuck round when --assert is set.
    #[arg(long, conflicts_with_all = ["soak", "fanout_matrix", "ctf_route_smoke", "ctf_contested"])]
    sabotage_survey: bool,
    /// Bots-only arcade survey: seeded rounds of server rule bots across free
    /// for all, team, CTF and Conquest maps, without sockets. Reports frag
    /// pace, spawn deaths, pad timing and contest, focus fire and hits landed
    /// outside the shooter's view. --assert fails a silent or blind roster.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "ctf_route_smoke", "ctf_contested",
        "sabotage_route_smoke", "sabotage_contested", "sabotage_survey", "traffic"
    ])]
    bot_survey: bool,
    /// Matches the survey plays, one per seed from --seed upward.
    #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u64).range(1..=1000))]
    survey_seeds: u64,
    /// Rule bots in each surveyed match, split between the sides.
    #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u64).range(2..=16))]
    survey_bots: u64,
    /// With --bot-survey: survey only Central Parking (free-for-all at six and four,
    /// Duel at two). --assert then holds the six-bot row to the lot targets:
    /// Rocket frag share 15 to 25 percent, two or more Plate claims in three
    /// minutes, Flechette under 45 percent of shots, 18 or more frags a minute.
    #[arg(long, requires = "bot_survey")]
    survey_lot: bool,
    /// With --bot-survey: every map in every mode it hosts. --assert then
    /// fails a fighter inside a solid or outside the square, and prints the
    /// rows that miss the wave 19 targets (10 frags a minute, three lead
    /// changes per free-for-all, top gun under 45 percent of shots).
    #[arg(long, requires = "bot_survey", conflicts_with = "survey_lot")]
    survey_maps: bool,
    /// With --bot-survey: survey one map in the modes it hosts (free-for-all
    /// at six and eight, team deathmatch at eight, Sabotage at ten where it
    /// has sites). With --sabotage-survey: the Sabotage map, Sector 9 when
    /// absent. A map ID or server map name.
    #[arg(long, conflicts_with_all = ["survey_lot", "survey_maps"])]
    survey_map: Option<String>,
    /// With --bot-survey: the rung every surveyed bot plays at (tourist,
    /// walk-in, regular, headliner, no-crumbs), so one rung's headshot share,
    /// kill time and gun share can be read on its own.
    #[arg(long, value_enum, requires = "bot_survey", default_value_t = localexception_server::sim::BotSkill::Regular)]
    survey_skill: localexception_server::sim::BotSkill,
    /// With --bot-survey: keep only rows whose label contains one of these
    /// comma-separated pieces (for example `duel-,conquest-`).
    #[arg(long, requires = "bot_survey", value_delimiter = ',')]
    survey_only: Vec<String>,
    /// With --bot-survey: classify every Pistol shot and living tick by pre-shot
    /// primary availability and target range (`docs/plans/agent-playtest-loop.md`).
    #[arg(long, requires = "bot_survey")]
    pistol_audit: bool,
    /// With --sabotage-survey: play the desktop five versus five profile
    /// (the server's --sabotage-five-v-five): ten seats, every life on the
    /// Pistol. Use with --survey-bots 10.
    #[arg(long, requires = "sabotage_survey")]
    survey_five_v_five: bool,
    /// With --sabotage-survey: hard simulation limit per match in seconds
    /// (default 2400 = 40 minutes; raise to separate long matches from stalls).
    #[arg(long, requires = "sabotage_survey", default_value_t = 2400, value_parser = clap::value_parser!(u64).range(60..=86400))]
    survey_max_seconds: u64,
    /// Sabotage match length for --mode sabotage and the survey: short or match.
    #[arg(long, value_enum, default_value_t = localexception_server::protocol::SabotageFormat::Short)]
    sabotage_format: localexception_server::protocol::SabotageFormat,
    /// Seconds measured in each of the twelve fanout matrix rows.
    #[arg(long, default_value_t = 10)]
    fanout_seconds: u64,
    /// Number of scripted agents.
    #[arg(long, default_value_t = 4)]
    agents: usize,
    /// Rounds to complete before stopping.
    #[arg(long, default_value_t = 1)]
    rounds: u32,
    /// Map ID 1 through 6, or its server map name.
    #[arg(long, default_value = "1")]
    map: String,
    /// Frag limit for each round.
    #[arg(long, default_value_t = 5)]
    frag_limit: u32,
    /// Captures that end a capture the flag round.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=99))]
    capture_limit: u32,
    /// Round time limit in seconds.
    #[arg(long, default_value_t = 60)]
    time_limit_seconds: u32,
    /// Hard stop in match seconds; with --campaign-survey, 1..=1800 per trial.
    #[arg(long, default_value_t = 120)]
    max_seconds: u64,
    /// Where to write the JSON report.
    #[arg(long, default_value = ".agents/playtest/report.json")]
    report: PathBuf,
    /// Exit non-zero when a frustration threshold is crossed.
    #[arg(long)]
    assert: bool,
    /// Simulation seed, so a run can be reproduced and two runs compared.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Match mode: ffa, tdm, or ctf. Capture the flag runs on a map with stands.
    #[arg(long, value_enum, default_value_t = localexception_server::protocol::GameMode::Ffa)]
    mode: localexception_server::protocol::GameMode,
    /// A host rule twist, repeatable: rail-only, shotgun-only, fists-only,
    /// licence-to-kill, golden-rail, two-lives.
    #[arg(long = "mutator", value_enum)]
    mutators: Vec<localexception_server::protocol::Mutator>,
    /// Agent policies, dealt round robin: reflex, planner, or a comma
    /// separated mix such as `reflex,planner` for an even split.
    #[arg(long, default_value = "reflex")]
    tiers: String,
    /// Soak instead of a round: the real server binary with rule bots,
    /// `--agents` reflex agents and `--soak-spectators` spectators, sampled
    /// through `GET /status?clients=1` into NDJSON.
    #[arg(long, conflicts_with = "fanout_matrix")]
    soak: bool,
    /// Measured soak length in seconds.
    #[arg(long, default_value_t = 3600)]
    soak_seconds: u64,
    /// Seconds between status samples.
    #[arg(long, default_value_t = 60)]
    soak_sample_seconds: u64,
    /// Server rule bots during the soak.
    #[arg(long, default_value_t = 4)]
    soak_bots: usize,
    /// Spectators that read the whole stream during the soak.
    #[arg(long, default_value_t = 2)]
    soak_spectators: usize,
    /// Rotate maps each round during the soak.
    #[arg(long)]
    soak_map_rotate: bool,
    /// The `localexception-server` binary to soak. Defaults to the one beside this tool.
    #[arg(long)]
    soak_server: Option<PathBuf>,
    /// NDJSON sample log. The server's own log is written beside it.
    #[arg(long, default_value = ".agents/soak/soak.ndjson")]
    soak_log: PathBuf,
    /// Fill a local server with synthetic fighters and read-only spectators.
    /// Fighters send movement and fire. They do not pathfind.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "ctf_route_smoke", "ctf_contested",
        "sabotage_route_smoke", "sabotage_contested", "sabotage_survey"
    ])]
    traffic: bool,
    /// Synthetic humans. Together with spectators, at most 64.
    #[arg(long, default_value_t = 8)]
    traffic_fighters: usize,
    /// Spectators that only read the live stream.
    #[arg(long, default_value_t = 4)]
    traffic_spectators: usize,
    /// Seconds to hold the roster after every client has a snapshot.
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..=3600))]
    traffic_seconds: u64,
    /// Actions per fighter per second. The server allows 256 inbound messages.
    /// Zero holds the fighters idle: joined and reading, sending nothing.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(0..=120))]
    traffic_hz: u32,
    /// Actions each fighter writes back to back per send, at the same mean
    /// rate: 30 at 60 Hz is half a second of input every half second.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
    traffic_burst: u32,
    /// Rule bots beside the synthetic fighters. At most 96.
    #[arg(long, default_value_t = 4)]
    traffic_bots: usize,
    /// The `localexception-server` binary to stress. Defaults to the one beside this tool.
    #[arg(long, conflicts_with = "traffic_target")]
    traffic_server: Option<PathBuf>,
    /// Connect `--traffic` to an already-running server (`ws://host:port` or
    /// `host:port`) instead of spawning a local process.
    #[arg(long, requires = "traffic", conflicts_with = "traffic_server")]
    traffic_target: Option<String>,
    /// Deterministic lag-compensation matrix: in-process, no sockets. A still
    /// shooter fires at a strafer it drew where the client's interpolation
    /// would, at 0, 50, 100 and 150 ms round trips, with and without the
    /// reported view time. Writes `--report` and prints the table.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey"
    ])]
    rewind_matrix: bool,
    /// Walking times over each map's navigation graph at top speed: the
    /// corner to corner diagonals and, on the Sabotage maps, attackers and
    /// defenders to each site and the defenders' rotation. Writes `--report`.
    /// With --survey-map, one map. --assert fails a Sabotage time outside
    /// its band (attackers 15 to 25 s, defenders 8 to 12 s, rotation 10 to 18 s).
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix"
    ])]
    map_timing: bool,
    /// The rule bots' difficulty ladder: seeded Duels between every pair of
    /// rungs on Central Parking, Compliance Yard and Low Water, both seat orders
    /// per seed (--survey-seeds from --seed). Writes `--report` and prints
    /// the win matrix; --assert fails an adjacent step outside 65 to 80
    /// percent, a skipped rung losing its book, or a rung dithering in 5
    /// percent or more of its moving windows.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix", "map_timing"
    ])]
    bot_ladder: bool,
    /// With --rewind-matrix: trials per row.
    #[arg(long, requires = "rewind_matrix", default_value_t = 1000, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    rewind_trials: u32,
    /// With --rewind-matrix: every row again on modelled links with jitter
    /// and retransmission stalls (`localexception_playtest::rewind::JITTER_LINKS`).
    #[arg(long, requires = "rewind_matrix")]
    rewind_jitter: bool,
    /// Watcher movement delay over real sockets. A fighter and spectator join an
    /// in-process server through the loopback link shaper at 0, 50, 100 and
    /// 150 ms round trips; the peeker strafes out at a seeded tick phase and
    /// the holder's client is replayed over its stamped arrivals. Writes
    /// `--report` and prints the table. `--assert` requires complete pairs on
    /// every row and checks mean delay at 50 ms RTT with up to 5 ms jitter.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix", "ledge_scan"
    ])]
    peek_probe: bool,
    /// With --peek-probe: peeks per round trip.
    #[arg(long, requires = "peek_probe", default_value_t = 40, value_parser = clap::value_parser!(u32).range(1..=500))]
    peek_trials: u32,
    /// With --peek-probe: the round trips to measure, milliseconds.
    #[arg(long, requires = "peek_probe", value_delimiter = ',', default_values_t = localexception_playtest::peek::RTTS_MS, value_parser = clap::value_parser!(u32).range(0..=1000))]
    peek_rtt: Vec<u32>,
    /// With --peek-probe: extra one-way jitter rows on the link, milliseconds.
    #[arg(long, requires = "peek_probe", value_delimiter = ',', default_values_t = localexception_playtest::peek::JITTERS_MS, value_parser = clap::value_parser!(u32).range(0..=200))]
    peek_jitter_ms: Vec<u32>,
    /// Scan every arena map and campaign level for ledges a fighter can reach
    /// in the ambiguous bands: just above a step, just under a standing
    /// jump's reach, or between the reach and a 1.5 m wall. Writes
    /// `--report`, prints the table and fails on any ledge in those bands the
    /// allow-list does not name.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix"
    ])]
    ledge_scan: bool,
    /// Run the harness or soak server with fun metrics on, keeping them under
    /// this run directory (`<dir>/fun-metrics`), as `--fun-metrics` and
    /// `LOCALEXCEPTION_RUN_DIR` do for a host.
    #[arg(long, value_name = "RUN_DIR")]
    fun_metrics: Option<PathBuf>,
    /// Read a host's fun metrics folder and print the tables the bot survey
    /// and the 1.0 bar use, with the rows that miss the map targets. Writes
    /// `--report`. Reads only; nothing is sent anywhere.
    #[arg(long, value_name = "FOLDER", conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix", "ledge_scan",
        "fun_metrics", "interest_survey"
    ])]
    fun_summary: Option<PathBuf>,
    /// Pop-in at corners under interest filtering (gameplay 66): seeded rule
    /// bot matches on every arena map with every bot read as a fighter at
    /// each round trip; counts bodies that turn visible before their row is
    /// drawn. Writes `--report` and prints the table; `--assert` fails a round
    /// trip of 100 ms or less whose pooled late rate in fight range is over
    /// 1 percent.
    #[arg(long, conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix", "ledge_scan", "peek_probe"
    ])]
    interest_survey: bool,
    /// With --interest-survey: the round trips, milliseconds.
    #[arg(long, requires = "interest_survey", value_delimiter = ',', default_values_t = localexception_playtest::interest::RTTS_MS, value_parser = clap::value_parser!(u32).range(0..=1000))]
    interest_rtt: Vec<u32>,
    /// With --interest-survey: a world may arrive up to this many ticks late.
    #[arg(long, requires = "interest_survey", default_value_t = 0, value_parser = clap::value_parser!(u64).range(0..=10))]
    interest_jitter: u64,
    /// With --interest-survey: seconds per match.
    #[arg(long, requires = "interest_survey", default_value_t = 120, value_parser = clap::value_parser!(u32).range(5..=3600))]
    interest_seconds: u32,
    /// Compare seeded `--bench-check` reports and traces (plus optional
    /// `m19-departure` reports) collected across CI legs (#698). Writes
    /// `--report` (and optional `--summary-md`) and prints a table.
    /// Report-only by default; `--assert` fails on fewer than two legs or any
    /// trace or M19 outcome divergence.
    #[arg(long, value_name = "DIR", conflicts_with_all = [
        "soak", "fanout_matrix", "traffic", "bot_survey", "sabotage_survey",
        "ctf_route_smoke", "ctf_contested", "sabotage_route_smoke",
        "sabotage_contested", "campaign_survey", "rewind_matrix", "ledge_scan",
        "peek_probe", "map_timing", "bot_ladder", "interest_survey", "fun_summary"
    ])]
    compare_traces: Option<PathBuf>,
    /// With --compare-traces: write a Markdown comparison summary here
    /// (for example to append to `$GITHUB_STEP_SUMMARY`).
    #[arg(long, value_name = "PATH", requires = "compare_traces")]
    summary_md: Option<PathBuf>,
}

fn trace_compare_report(cli: &Cli, dir: &Path) -> Result<(), String> {
    use localexception_playtest::trace_compare;
    let report = trace_compare::compare_dir(dir)?;
    print!("{}", trace_compare::table(&report));
    write_json(&cli.report, &report)?;
    if let Some(summary_path) = &cli.summary_md {
        if let Some(parent) = summary_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let md = trace_compare::markdown_summary(&report);
        std::fs::write(summary_path, md)
            .map_err(|e| format!("cannot write {}: {e}", summary_path.display()))?;
    }
    println!("report: {}", cli.report.display());
    let problems = trace_compare::check_agreement(&report);
    for problem in &problems {
        println!("divergence: {problem}");
    }
    if cli.assert && !problems.is_empty() {
        return Err(problems.join("; "));
    }
    Ok(())
}

fn interest_report(cli: &Cli) -> Result<(), String> {
    use localexception_playtest::interest;
    let report = interest::run(
        &localexception_server::sim::MapKind::ALL,
        &cli.interest_rtt,
        cli.interest_jitter,
        cli.interest_seconds,
        cli.seed,
    );
    print!("{}", interest::table(&report));
    write_json(&cli.report, &report)?;
    let problems = interest::check(&report);
    if cli.assert && !problems.is_empty() {
        return Err(problems.join("; "));
    }
    Ok(())
}

async fn peek_report(cli: &Cli) -> Result<(), String> {
    use localexception_playtest::peek;
    let map = localexception_server::sim::MapKind::from_cli(&cli.map)
        .ok_or_else(|| format!("invalid --map {:?}", cli.map))?;
    let report = peek::run(
        map,
        &cli.peek_rtt,
        &cli.peek_jitter_ms,
        cli.peek_trials,
        cli.seed,
    )
    .await
    .map_err(|e| e.to_string())?;
    println!("rtt_ms | jitter_ms | watcher moves seen | press to watcher frame p50/mean/p95/max ms | buffer ms | two-tick mean/p95 ms | paired gain ms (n) | starved frames");
    for row in &report.rows {
        let pairs = row
            .observations
            .iter()
            .filter(|o| o.adaptive_ms.is_some() && o.fixed_ms.is_some())
            .count();
        let gain = row
            .paired_gain_ms
            .map_or_else(|| "n/a".to_string(), |ms| format!("{ms:.1}"));
        println!(
            "{} | {} | {}/{} | {:.0}/{:.0}/{:.0}/{:.0} | {:.0} | {:.0}/{:.0} | {gain} ({pairs}) | {}",
            row.rtt_ms,
            row.jitter_ms,
            row.measured,
            row.trials,
            row.p50_ms,
            row.mean_ms,
            row.p95_ms,
            row.max_ms,
            row.mean_buffer_ms,
            row.before_mean_ms,
            row.before_p95_ms,
            row.starved_frames
        );
    }
    write_json(&cli.report, &report)?;
    let problems = peek::check(&report);
    if cli.assert && !problems.is_empty() {
        return Err(problems.join("; "));
    }
    Ok(())
}

fn ledge_report(cli: &Cli) -> Result<(), String> {
    use localexception_server::maps::ledges;
    let report = ledges::scan_all().map_err(|e| e.to_string())?;
    print!("{}", ledges::table(&report));
    write_json(&cli.report, &report)?;
    // The scan is the regression gate (#538): any ledge in an ambiguous band
    // that the allow-list does not name fails the run.
    let mut problems = ledges::unexplained(&report);
    problems.extend(
        ledges::stale_allowances(&report)
            .into_iter()
            .map(|reason| format!("stale allowance: {reason}")),
    );
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, format!("{text}\n")).map_err(|e| e.to_string())
}

fn rewind_report(cli: &Cli) -> Result<(), String> {
    use localexception_playtest::rewind::{run_jitter_matrix, run_matrix, RewindMode};
    let modes = [RewindMode::Off, RewindMode::On];
    let report = if cli.rewind_jitter {
        run_jitter_matrix(cli.seed, cli.rewind_trials, &modes)
    } else {
        run_matrix(cli.seed, cli.rewind_trials, &modes)
    };
    println!("jitter_ms | loss_per_mille | rtt_ms | mode | on target (client) | server hits | miss | view lag mean/max ms | drawn offset mean/p95 m | buffer ms | starved | over 100 ms | beyond bound");
    for row in &report.rows {
        println!(
            "{} | {} | {} | {:?} | {} | {} | {:.1}% | {:.0}/{:.0} | {:.2}/{:.2} | {:.0} | {:.1}% | {:.1}% | {:.1}%",
            row.link.jitter_ms,
            row.link.loss_per_mille,
            row.rtt_ms,
            row.mode,
            row.client_on_target,
            row.server_hits,
            row.miss_rate * 100.0,
            row.mean_view_lag_ms,
            row.max_view_lag_ms,
            row.mean_offset_m,
            row.p95_offset_m,
            row.mean_buffer_ms,
            row.starved_share * 100.0,
            row.over_100ms_share * 100.0,
            row.beyond_bound_share * 100.0
        );
    }
    if let Some(parent) = cli.report.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&cli.report, text).map_err(|e| e.to_string())
}

fn soak_config(cli: &Cli) -> Result<localexception_playtest::soak::SoakConfig, String> {
    let map = localexception_server::sim::MapKind::from_cli(&cli.map)
        .ok_or_else(|| format!("invalid --map {:?}", cli.map))?;
    let binary = cli
        .soak_server
        .clone()
        .or_else(localexception_playtest::soak::default_server_binary)
        .ok_or("no localexception-server beside this tool; build it or pass --soak-server")?;
    Ok(localexception_playtest::soak::SoakConfig {
        seconds: cli.soak_seconds,
        sample_seconds: cli.soak_sample_seconds,
        bots: cli.soak_bots,
        agents: cli.agents,
        spectators: cli.soak_spectators,
        map,
        map_rotate: cli.soak_map_rotate,
        seed: cli.seed,
        launch: localexception_playtest::soak::Launch::Binary(binary),
        log: cli.soak_log.clone(),
        fun_metrics: cli.fun_metrics.clone(),
    })
}

fn traffic_config(cli: &Cli) -> Result<localexception_playtest::traffic::TrafficConfig, String> {
    let map = localexception_server::sim::MapKind::from_cli(&cli.map)
        .ok_or_else(|| format!("invalid --map {:?}", cli.map))?;
    let target = cli
        .traffic_target
        .as_deref()
        .map(localexception_playtest::traffic::parse_target_addr)
        .transpose()?;
    let launch = if target.is_some() {
        localexception_playtest::soak::Launch::InProcess
    } else {
        let binary = cli
            .traffic_server
            .clone()
            .or_else(localexception_playtest::soak::default_server_binary)
            .ok_or(
                "no localexception-server beside this tool; build it or pass --traffic-server",
            )?;
        localexception_playtest::soak::Launch::Binary(binary)
    };
    let report = if cli.report.as_path() == Path::new(".agents/playtest/report.json") {
        PathBuf::from(".agents/traffic/report.json")
    } else {
        cli.report.clone()
    };
    Ok(localexception_playtest::traffic::TrafficConfig {
        seconds: cli.traffic_seconds,
        fighters: cli.traffic_fighters,
        spectators: cli.traffic_spectators,
        bots: cli.traffic_bots,
        hz: cli.traffic_hz,
        burst: cli.traffic_burst,
        map,
        seed: cli.seed,
        launch,
        target,
        report,
    })
}

fn print_traffic(report: &localexception_playtest::traffic::TrafficReport) {
    println!(
        "traffic: {} fighters, {} spectators, {} bots, {} Hz for {} s, {} actions, {} fighter snapshots, {} spectator snapshots, {:.0} KiB in, ticks {} to {}, p99 {} ms, health {}",
        report.fighters,
        report.spectators,
        report.bots,
        report.hz,
        report.seconds,
        report.actions_sent,
        report.fighter_snapshots,
        report.spectator_snapshots,
        report.text_bytes as f64 / 1024.0,
        report.tick_start,
        report.tick_end,
        report
            .tick_p99_ms
            .map(|ms| format!("{ms:.2}"))
            .unwrap_or_else(|| "unavailable".into()),
        report.health.as_deref().unwrap_or("unavailable"),
    );
    let worlds = &report.worlds;
    println!(
        "worlds: {} whole ({:.0} KiB), {} delta ({:.0} KiB)",
        worlds.whole,
        worlds.whole_bytes as f64 / 1024.0,
        worlds.delta,
        worlds.delta_bytes as f64 / 1024.0,
    );
    let cost = &report.server;
    let mib = |bytes: Option<u64>| {
        bytes
            .map(|bytes| format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)))
            .unwrap_or_else(|| "-".into())
    };
    println!(
        "server: rss MiB {} before, {} connected, {} end, {} after leave; cpu {} cores; sockets {} KiB; ticks over budget {}, skipped {}, total p99 {} ms",
        mib(cost.rss_bytes.before_clients),
        mib(cost.rss_bytes.connected),
        mib(cost.rss_bytes.end),
        mib(cost.rss_bytes.after_leave),
        cost.cpu_cores
            .map(|cores| format!("{cores:.3}"))
            .unwrap_or_else(|| "-".into()),
        cost.sockets
            .map(|memory| format!("{:.0}", memory.total() as f64 / 1024.0))
            .unwrap_or_else(|| "-".into()),
        cost.ticks
            .as_ref()
            .map_or_else(|| "-".into(), |ticks| ticks.over_budget.to_string()),
        cost.ticks
            .as_ref()
            .map_or_else(|| "-".into(), |ticks| ticks.skipped_periods.to_string()),
        cost.ticks
            .as_ref()
            .map_or_else(|| "-".into(), |ticks| format!("{:.2}", ticks.total_ms.p99)),
    );
    for missing in &cost.unavailable {
        println!("server cost unavailable: {missing}");
    }
    for problem in &report.problems {
        println!("traffic problem: {problem}");
    }
}

fn print_soak(verdict: &localexception_playtest::soak::Verdict, log: &std::path::Path) {
    let s = &verdict.summary;
    let mib = |bytes: Option<u64>| {
        bytes.map_or("unavailable".to_string(), |b| {
            format!("{:.1} MiB", b as f64 / (1024.0 * 1024.0))
        })
    };
    println!(
        "soak: {} samples over {:.0} s, ticks {} to {} ({:.2} Hz), window p50/p95/p99 {:.2}/{:.2}/{:.2} ms at start and {:.2}/{:.2}/{:.2} ms at end, lifetime p99 {:.2} ms max {:.2} ms, {:.0} out and {:.0} in bytes per client per second, rss {} to {} (max {})",
        s.samples,
        s.measured_s,
        s.ticks_start,
        s.ticks_end,
        s.tick_rate_hz,
        s.window_start.p50_ms,
        s.window_start.p95_ms,
        s.window_start.p99_ms,
        s.window_end.p50_ms,
        s.window_end.p95_ms,
        s.window_end.p99_ms,
        s.lifetime_end.p99_ms,
        s.lifetime_end.max_ms,
        s.out_bytes_per_client_per_s,
        s.in_bytes_per_client_per_s,
        mib(s.rss_start),
        mib(s.rss_end),
        mib(s.rss_max),
    );
    for note in &verdict.notes {
        println!("note: {note}");
    }
    for problem in &verdict.problems {
        println!("soak problem: {problem}");
    }
    println!("log: {}", log.display());
}

fn map_timing_report(cli: &Cli) -> Result<(), String> {
    use localexception_server::maps::timing;
    let maps: Vec<localexception_server::sim::MapKind> = match &cli.survey_map {
        Some(raw) => vec![localexception_server::sim::MapKind::from_cli(raw)
            .ok_or_else(|| format!("invalid --survey-map {raw:?}"))?],
        None => localexception_server::sim::MapKind::ALL.to_vec(),
    };
    let rows: Vec<timing::MapTiming> = maps.into_iter().map(timing::map_timing).collect();
    write_report(&cli.report, &rows)?;
    let show = |value: Option<f32>| value.map_or("none".to_string(), |s| format!("{s:.1}"));
    println!("map timing at top speed, seconds");
    let mut misses = Vec::new();
    for row in &rows {
        let corners: Vec<String> = row
            .crossings
            .iter()
            .map(|leg| format!("{} to {} {}", leg.from, leg.to, show(leg.seconds)))
            .collect();
        println!("{}: corners {}", row.map, corners.join(", "));
        if let Some(sab) = &row.sabotage {
            println!(
                "{}: sabotage attackers A {} B {} (bot route A {} B {}), defenders A {} B {}, rotation {}",
                row.map,
                show(sab.attackers[0]),
                show(sab.attackers[1]),
                show(sab.attack_route[0]),
                show(sab.attack_route[1]),
                show(sab.defenders[0]),
                show(sab.defenders[1]),
                show(sab.rotation),
            );
        }
        misses.extend(timing::sabotage_misses(row));
    }
    for miss in &misses {
        println!("threshold: {miss}");
    }
    println!("report: {}", cli.report.display());
    if cli.assert && !misses.is_empty() {
        return Err(format!("{} map timing misses", misses.len()));
    }
    Ok(())
}

fn ladder_report(cli: &Cli) -> Result<(), String> {
    use localexception_playtest::ladder;
    let config = ladder::LadderConfig {
        seeds: (cli.seed..cli.seed + cli.survey_seeds).collect(),
        round_ticks: cli.time_limit_seconds.saturating_mul(20),
        ..ladder::LadderConfig::default()
    };
    let report = ladder::run_ladder(&config);
    write_report(&cli.report, &report)?;
    println!(
        "bot ladder: {} seeds on {}, {:.0} s Duels, both seats",
        report.seeds.len(),
        report.maps.join(", "),
        report.round_seconds
    );
    for pair in &report.pairs {
        println!(
            "{} over {}: {:.0} percent of {} Duels ({} won, {} lost, {} level; frags {} to {})",
            pair.higher,
            pair.lower,
            pair.higher_share * 100.0,
            pair.duels,
            pair.higher_wins,
            pair.lower_wins,
            pair.level,
            pair.higher_frags,
            pair.lower_frags
        );
    }
    for rung in &report.rungs {
        println!(
            "{}: {:.1} frags/min, dither {:.1} percent of {} moving windows, sight to hit median {:.2} s (p25 {:.2}, p75 {:.2}, n {})",
            rung.rung,
            rung.frags_per_minute,
            rung.dither_share * 100.0,
            rung.moving_windows,
            rung.sight_to_hit_s.median,
            rung.sight_to_hit_s.p25,
            rung.sight_to_hit_s.p75,
            rung.sight_to_hit_s.count
        );
    }
    let misses = ladder::check_ladder(&report);
    for miss in &misses {
        println!("threshold: {miss}");
    }
    println!("report: {}", cli.report.display());
    if cli.assert && !misses.is_empty() {
        return Err(format!("{} ladder misses", misses.len()));
    }
    Ok(())
}

fn write_report<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
    }
    let json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    std::fs::write(path, format!("{json}\n"))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn print_survey(report: &localexception_playtest::sabotage::SurveyReport) {
    let finished = report.matches.iter().filter(|m| m.finished).count();
    println!(
        "sabotage survey: {} of {} matches finished ({} time-capped at {:.0} s, {} with 3-behind deficit), {} rounds, attackers won {:.1} percent, mean round {:.1} s, longest {:.1} s",
        finished,
        report.matches.len(),
        report.time_capped_matches,
        report.max_seconds,
        report.time_capped_deficit3,
        report.rounds.len(),
        report.attacker_round_share * 100.0,
        report.mean_round_seconds,
        report.longest_round_seconds
    );
    println!(
        "charge: {} plants started, {} planted, {} interrupted; {} defuses started, {} defused; {} detonations; {} drops, {} pickups; {} swaps",
        report.plants_started,
        report.plants,
        report.plants_interrupted,
        report.defuses_started,
        report.defuses,
        report.detonations,
        report.charge_drops,
        report.charge_pickups,
        report.swaps
    );
    let wins: Vec<String> = report
        .wins
        .iter()
        .map(|(key, count)| format!("{key} {count}"))
        .collect();
    println!("round wins: {}", wins.join(", "));
    let tally = |map: &std::collections::BTreeMap<String, u32>| {
        let mut rows: Vec<(&String, &u32)> = map.iter().collect();
        rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        rows.iter()
            .map(|(key, count)| format!("{key} {count}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("deaths: {}", tally(&report.deaths));
    println!("charge drops: {}", tally(&report.drop_callouts));
    let hot: std::collections::BTreeMap<String, u32> = report
        .death_grid
        .iter()
        .filter(|(_, count)| **count >= 3)
        .map(|(key, count)| (key.clone(), *count))
        .collect();
    println!("death cells (3 or more): {}", tally(&hot));
    println!("unarmed when live: {}", tally(&report.unarmed_at_live));
    for (deficit, wins, chances, rate) in [
        (
            "0 to 3",
            report.comebacks,
            report.comeback_chances,
            report.comeback_rate,
        ),
        (
            "three behind",
            report.deficit3_comebacks,
            report.deficit3_chances,
            report.deficit3_rate,
        ),
    ] {
        match rate {
            Some(share) => println!(
                "comeback after {deficit}: {wins} of {chances} ({:.0} percent)",
                share * 100.0
            ),
            None => println!("comeback after {deficit}: no completed match with this deficit"),
        }
    }
    println!(
        "by site: plants {}, detonations {}, defuses {}",
        tally(&report.plants_by_site),
        tally(&report.detonations_by_site),
        tally(&report.defuses_by_site)
    );
    let shares: Vec<String> = report
        .attacker_share_by_site
        .iter()
        .map(|(site, share)| {
            let n = report.rounds_by_site.get(site).copied().unwrap_or(0);
            format!("{site} {:.1} percent (n {n})", share * 100.0)
        })
        .collect();
    println!("attackers won by site: {}", shares.join(", "));
}

fn print_bot_survey(report: &localexception_playtest::bot_survey::BotSurveyReport) {
    println!(
        "bot survey: {} seeds, {:.0} s rounds, {} bots",
        report.seeds.len(),
        report.round_seconds,
        report.skill
    );
    for row in &report.scenarios {
        let shots: Vec<String> = row
            .shot_share
            .iter()
            .map(|(weapon, share)| format!("{weapon} {:.0}%", share * 100.0))
            .collect();
        println!(
            "{}: {:.1} frags/min, {} deaths within 3 s ({} exits, {} truncated), {:.1}% volley hits, {} focus frags, {:.1}% hits outside view, {:.1}% blindside frags, {:.1} pickups/min, {} power returns, {:.0}% appointments, {:.1} s power wait, pad contest {:.1}%, {} objective, shots {}",
            row.scenario,
            row.frags_per_minute,
            row.spawn_rate_range(),row.spawn_exits,row.spawn_truncated,
            row.volley_hit_share * 100.0,
            row.focus_frags,
            row.hits_outside_view_share * 100.0,
            row.blindside_share * 100.0,
            row.pickups_per_minute,
            row.power_returns,
            row.appointment_share * 100.0,
            row.mean_power_wait_s,
            row.pad_contest_index * 100.0,
            row.objective_events,
            shots.join(", ")
        );
        println!(
            "{}: Rocket {:.1}% of frags, {} Rocket claims, {} rockets fired ({} hurt), {:.1} Plate claims per 3 min, {} self deaths",
            row.scenario,
            row.rocket_frag_share * 100.0,
            row.rocket_claims,
            row.rocket_launches,
            row.rocket_damaging,
            row.plate_claims_per_3min,
            row.self_deaths
        );
        let contact = &row.respawn_to_contact_s;
        let distances: Vec<String> = row
            .kill_distance_m
            .iter()
            .map(|(weapon, metres)| {
                format!(
                    "{weapon} {:.1} m ({:.1} to {:.1}, n {})",
                    metres.median, metres.p25, metres.p75, metres.count
                )
            })
            .collect();
        let hit = &row.respawn_to_hit_s;
        println!(
            "{}: respawn to contact median {:.1} s (p25 {:.1}, p75 {:.1}, n {}), to first hit {:.1} s (p25 {:.1}, p75 {:.1}), dither {:.1}% of {} moving windows; kill distance {}",
            row.scenario,
            contact.median,
            contact.p25,
            contact.p75,
            contact.count,
            hit.median,
            hit.p25,
            hit.p75,
            row.dither_share * 100.0,
            row.moving_windows,
            distances.join(", ")
        );
        let zone_kills: u64 = row.kill_zones.values().sum();
        let frags: u64 = row.frag_weapons.values().sum();
        let kill_guns: Vec<String> = row
            .frag_weapons
            .iter()
            .map(|(weapon, count)| {
                format!(
                    "{weapon} {:.0}%",
                    *count as f64 * 100.0 / frags.max(1) as f64
                )
            })
            .collect();
        let ttk = &row.time_to_kill_s;
        println!(
            "{}: head kills {:.1}% of {} zoned kills ({:.1}% by single-ray guns), kill time median {:.2} s (p25 {:.2}, p75 {:.2}, n {}), kills {}",
            row.scenario,
            row.head_kill_share * 100.0,
            zone_kills,
            row.single_ray_head_kill_share * 100.0,
            ttk.median,
            ttk.p25,
            ttk.p75,
            ttk.count,
            kill_guns.join(", ")
        );
        println!(
            "{}: {} guns dropped on death, {} taken ({} Rockets)",
            row.scenario, row.guns_dropped, row.drop_claims, row.rocket_drop_claims
        );
        println!(
            "{}: {} Rocket lives of {:.1} s, {:.0}% ended by death, launcher in hand {:.0}% of the life, {:.2} side calls/min",
            row.scenario,
            row.rocket_lives,
            row.rocket_life_seconds,
            row.rocket_lives_died * 100.0,
            row.rocket_in_hand_share * 100.0,
            row.side_calls_per_minute
        );
        let (gun, share) = row.top_gun();
        println!(
            "{}: {:.1} lead changes per match, top gun {gun} {:.0}%, {} stalls over 5 s ({} pushing, longest {:.1} s), {} ticks inside a solid, {} outside the square, lowest feet {:.2}, {:.0} s in vehicles",
            row.scenario,
            row.lead_changes_per_match,
            share * 100.0,
            row.stalls,
            row.pushing_stalls,
            row.longest_stall_seconds,
            row.in_solid_ticks,
            row.out_of_bounds_ticks,
            row.lowest_feet,
            row.vehicle_seconds
        );
        let shares = |map: &std::collections::BTreeMap<String, f64>| {
            map.iter()
                .map(|(weapon, share)| format!("{weapon} {:.0}%", share * 100.0))
                .collect::<Vec<_>>()
                .join(", ")
        };
        println!(
            "{}: in hand {}; owned {}",
            row.scenario,
            shares(&row.hand_share),
            shares(&row.owned_share)
        );
        if !row.unclaimed_pads.is_empty() {
            println!(
                "{}: pads never claimed: {}",
                row.scenario,
                row.unclaimed_pads.join(", ")
            );
        }
        for spot in row.stall_spots.iter().chain(&row.in_solid_spots) {
            println!(
                "{}:   seed {} tick {} {} at ({:.2}, {:.2}, {:.2}){}{}",
                row.scenario,
                spot.seed,
                spot.tick,
                spot.fighter,
                spot.at[0],
                spot.at[1],
                spot.at[2],
                if spot.in_vehicle { " in a vehicle" } else { "" },
                if spot.pushing { " pushing" } else { "" }
            );
        }
        if let Some(audit) = report
            .pistol_audit
            .as_ref()
            .and_then(|map| map.get(&row.scenario))
        {
            let pct = |n: u64, d: u64| {
                if d == 0 {
                    0.0
                } else {
                    n as f64 * 100.0 / d as f64
                }
            };
            let shots = audit.pistol_shots;
            println!(
                "{}: pistol audit ({} shots, {} dmg, {} kills): no_primary {} ({:.1}%), unable {} ({:.1}%: no_ammo {}, reloading {}, raising {}), out_of_band {} ({:.1}%), suitable_ready {} ({:.1}%), insufficient {} ({:.1}%)",
                row.scenario,
                shots,
                audit.pistol_damage,
                audit.pistol_kills,
                audit.no_primary_owned.shots,
                pct(audit.no_primary_owned.shots, shots),
                audit.primary_unable.shots,
                pct(audit.primary_unable.shots, shots),
                audit.primary_unable_detail.no_ammo.shots,
                audit.primary_unable_detail.reloading.shots,
                audit.primary_unable_detail.raising.shots,
                audit.primary_out_of_band.shots,
                pct(audit.primary_out_of_band.shots, shots),
                audit.suitable_primary_ready.shots,
                pct(audit.suitable_primary_ready.shots, shots),
                audit.insufficient_evidence.shots,
                pct(audit.insufficient_evidence.shots, shots),
            );
            println!(
                "{}: pistol lives: {} started, {} acquired primary, {} ended before primary, {} ended before pickup, {} ended before first hit, {} alive at horn; {} fired pistol (mean {:.1}, max {})",
                row.scenario,
                audit.lives_started,
                audit.lives_acquired_primary,
                audit.lives_ended_before_primary,
                audit.lives_ended_before_pickup,
                audit.lives_ended_before_first_hit,
                audit.lives_alive_at_horn,
                audit.lives_with_pistol_shots,
                audit.pistol_shots_per_life_mean,
                audit.pistol_shots_per_life_max,
            );
            if !audit.out_of_band_weapons.is_empty() || !audit.suitable_ready_weapons.is_empty() {
                let fmt_map = |map: &std::collections::BTreeMap<String, u64>| {
                    map.iter()
                        .map(|(w, c)| format!("{w} {c}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                println!(
                    "{}: pistol audit weapons: out_of_band [{}]; suitable_ready [{}]",
                    row.scenario,
                    fmt_map(&audit.out_of_band_weapons),
                    fmt_map(&audit.suitable_ready_weapons),
                );
            }
        }
    }
}

fn config_from(cli: &Cli) -> Result<Config, String> {
    if cli.ctf_route_smoke {
        return Ok(Config {
            agents: 1,
            rounds: 1,
            map: localexception_server::sim::MapKind::Sector9,
            capture_limit: 1,
            time_limit_ticks: 20 * 180,
            max_ticks: 20 * 190,
            seed: 42,
            tiers: vec![Policy::RouteProbe],
            rules: localexception_server::rules::RuleSet::new(
                localexception_server::protocol::GameMode::Ctf,
                &[],
                false,
            )
            .map_err(|error| format!("invalid CTF route rules: {error}"))?,
            ..Config::default()
        });
    }
    if cli.sabotage_route_smoke {
        return Ok(Config {
            agents: 2,
            rounds: 1,
            map: localexception_server::sim::MapKind::Sector9,
            time_limit_ticks: 20 * 105,
            max_ticks: 20 * 140,
            seed: 42,
            tiers: vec![Policy::RouteProbe],
            rules: localexception_server::rules::RuleSet::new(
                localexception_server::protocol::GameMode::Sabotage,
                &[],
                false,
            )
            .map_err(|error| format!("invalid Sabotage route rules: {error}"))?,
            sabotage: localexception_server::rules::SabotageConfig {
                muster_ticks: 20 * 3,
                ..localexception_server::rules::SabotageConfig::default()
            },
            ..Config::default()
        });
    }
    if cli.ctf_contested && cli.mode != localexception_server::protocol::GameMode::Ctf {
        return Err("--ctf-contested requires --mode ctf".into());
    }
    if cli.sabotage_contested && cli.mode != localexception_server::protocol::GameMode::Sabotage {
        return Err("--sabotage-contested requires --mode sabotage".into());
    }
    let map = localexception_server::sim::MapKind::from_cli(&cli.map)
        .ok_or_else(|| format!("invalid --map {:?}", cli.map))?;
    if cli.mode == localexception_server::protocol::GameMode::Ctf && map.ctf_stands().is_none() {
        return Err("ctf requires a map with validated flag stands".into());
    }
    if cli.mode == localexception_server::protocol::GameMode::Sabotage
        && map.sabotage_map().is_none()
    {
        return Err("sabotage requires a map with validated sites (map 4, Sector 9)".into());
    }
    Ok(Config {
        agents: cli.agents,
        rounds: cli.rounds,
        map,
        frag_limit: cli.frag_limit,
        capture_limit: cli.capture_limit,
        time_limit_ticks: cli.time_limit_seconds * 20,
        max_ticks: cli.max_seconds * 20,
        seed: cli.seed,
        tiers: localexception_playtest::Policy::parse_list(&cli.tiers)
            .map_err(|e| format!("invalid --tiers {:?}: {e}", cli.tiers))?,
        rules: localexception_server::rules::RuleSet::new(cli.mode, &cli.mutators, false)
            .map_err(|e| format!("invalid rule set: {e}"))?,
        // Harness rounds muster for three seconds; the live clock is
        // --time-limit-seconds.
        sabotage: localexception_server::rules::SabotageConfig {
            format: cli.sabotage_format,
            muster_ticks: 20 * 3,
            ..localexception_server::rules::SabotageConfig::default()
        },
        fun_metrics: cli
            .fun_metrics
            .clone()
            .map(|run_dir| run_dir.join(localexception_server::fun_metrics::store::DIRECTORY)),
    })
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    if let Some(dir) = &cli.compare_traces {
        if let Err(error) = trace_compare_report(&cli, dir) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.peek_probe {
        if let Err(error) = peek_report(&cli).await {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.bot_ladder {
        if let Err(error) = ladder_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.interest_survey {
        if let Err(error) = interest_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.ledge_scan {
        if let Err(error) = ledge_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.map_timing {
        if let Err(error) = map_timing_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.rewind_matrix {
        if let Err(error) = rewind_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if cli.campaign_survey {
        if let Err(error) = campaign_report(&cli) {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(folder) = &cli.fun_summary {
        let summary = match localexception_server::fun_metrics::summary::summarise_folder(folder) {
            Ok(summary) => summary,
            Err(error) => {
                eprintln!("error: cannot read {}: {error}", folder.display());
                std::process::exit(2);
            }
        };
        if let Some(parent) = cli.report.parent().filter(|p| !p.as_os_str().is_empty()) {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("error: cannot create {}: {error}", parent.display());
                std::process::exit(2);
            }
        }
        let json = serde_json::to_string_pretty(&summary).expect("fun summary serializes");
        if let Err(error) = std::fs::write(&cli.report, format!("{json}\n")) {
            eprintln!("error: cannot write {}: {error}", cli.report.display());
            std::process::exit(2);
        }
        print!(
            "{}",
            localexception_server::fun_metrics::summary::table(&summary)
        );
        println!("report: {}", cli.report.display());
        return;
    }
    if cli.bot_survey {
        let mut config = localexception_playtest::bot_survey::BotSurveyConfig {
            seeds: (cli.seed..cli.seed + cli.survey_seeds).collect(),
            round_ticks: cli.time_limit_seconds.saturating_mul(20),
            skill: cli.survey_skill,
            pistol_audit: cli.pistol_audit,
            ..localexception_playtest::bot_survey::BotSurveyConfig::default()
        };
        if cli.survey_lot {
            config.scenarios = localexception_playtest::bot_survey::lot_scenarios();
        }
        if cli.survey_maps {
            config.scenarios = localexception_playtest::bot_survey::every_map_scenarios();
        }
        if let Some(map) = &cli.survey_map {
            let Some(map) = localexception_server::sim::MapKind::from_cli(map) else {
                eprintln!("error: invalid --survey-map {map:?}");
                std::process::exit(2);
            };
            config.scenarios = localexception_playtest::bot_survey::map_scenarios(map);
        }
        if !cli.survey_only.is_empty() {
            config.scenarios.retain(|scenario| {
                let label = scenario.label();
                cli.survey_only
                    .iter()
                    .any(|piece| label.contains(piece.as_str()))
            });
        }
        let report = localexception_playtest::bot_survey::run_bot_survey(&config);
        if let Some(parent) = cli.report.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = std::fs::create_dir_all(parent) {
                    eprintln!("error: cannot create {}: {error}", parent.display());
                    std::process::exit(2);
                }
            }
        }
        let json = serde_json::to_string_pretty(&report).expect("bot survey report serializes");
        if let Err(error) = std::fs::write(&cli.report, format!("{json}\n")) {
            eprintln!("error: cannot write {}: {error}", cli.report.display());
            std::process::exit(2);
        }
        print_bot_survey(&report);
        println!("report: {}", cli.report.display());
        let mut problems = localexception_playtest::bot_survey::check_bot_survey(&report);
        if cli.survey_lot {
            let lot = localexception_playtest::bot_survey::lot_scenario().label();
            for row in report.scenarios.iter().filter(|row| row.scenario == lot) {
                problems.extend(localexception_playtest::bot_survey::check_lot_targets(row));
            }
        }
        if cli.survey_maps {
            for (row, scenario) in report.scenarios.iter().zip(&config.scenarios) {
                if row.spawn_evidence.verdict
                    != localexception_playtest::bot_survey::SpawnVerdict::ObservedMiss
                {
                    println!("spawn: {}", row.spawn_finding());
                }
                for miss in
                    localexception_playtest::bot_survey::check_map_targets(row, scenario.mode)
                {
                    println!("target: {miss}");
                }
            }
        }
        for problem in &problems {
            println!("threshold: {problem}");
        }
        if cli.assert && !problems.is_empty() {
            std::process::exit(1);
        }
        return;
    }
    if cli.sabotage_survey {
        let map = match cli
            .survey_map
            .as_deref()
            .map(localexception_server::sim::MapKind::from_cli)
        {
            None => localexception_server::sim::MapKind::Sector9,
            Some(Some(map)) if map.sabotage_map().is_some() => map,
            Some(_) => {
                eprintln!("error: --survey-map needs a map with Sabotage sites");
                std::process::exit(2);
            }
        };
        let config = localexception_playtest::sabotage::SurveyConfig {
            map,
            seeds: (cli.seed..cli.seed + cli.survey_seeds).collect(),
            bots: cli.survey_bots as usize,
            format: cli.sabotage_format,
            five_vs_five: cli.survey_five_v_five,
            max_ticks: cli.survey_max_seconds.saturating_mul(20),
        };
        let report = localexception_playtest::sabotage::run_survey(&config);
        if let Some(parent) = cli.report.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = std::fs::create_dir_all(parent) {
                    eprintln!("error: cannot create {}: {error}", parent.display());
                    std::process::exit(2);
                }
            }
        }
        let json = serde_json::to_string_pretty(&report).expect("survey report serializes");
        if let Err(error) = std::fs::write(
            &cli.report,
            format!(
                "{json}
"
            ),
        ) {
            eprintln!("error: cannot write {}: {error}", cli.report.display());
            std::process::exit(2);
        }
        print_survey(&report);
        println!("report: {}", cli.report.display());
        let problems = localexception_playtest::sabotage::check_survey(&report);
        for problem in &problems {
            println!("threshold: {problem}");
        }
        if cli.assert && !problems.is_empty() {
            std::process::exit(1);
        }
        return;
    }
    if cli.traffic {
        let config = match traffic_config(&cli) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(2);
            }
        };
        let report_path = config.report.clone();
        let report = match localexception_playtest::traffic::run(config).await {
            Ok(report) => report,
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(2);
            }
        };
        print_traffic(&report);
        println!("report: {}", report_path.display());
        if cli.assert && !report.passed {
            std::process::exit(1);
        }
        return;
    }
    if cli.soak {
        let config = match soak_config(&cli) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(2);
            }
        };
        let log = config.log.clone();
        let verdict = match localexception_playtest::soak::run_soak(config).await {
            Ok(verdict) => verdict,
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(2);
            }
        };
        print_soak(&verdict, &log);
        if cli.assert && !verdict.passed {
            std::process::exit(1);
        }
        return;
    }
    if cli.fanout_matrix {
        let measured = if cli.fanout_stress {
            localexception_playtest::fanout::stress(cli.fanout_seconds).await
        } else if cli.fanout_link {
            localexception_playtest::fanout::links(cli.fanout_seconds).await
        } else {
            localexception_playtest::fanout::matrix(cli.fanout_seconds).await
        };
        let report = match measured {
            Ok(report) => report,
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(2);
            }
        };
        if let Some(parent) = cli.report.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("error: cannot create {}: {error}", parent.display());
                std::process::exit(2);
            }
        }
        let json = serde_json::to_string_pretty(&report).expect("fanout report serializes");
        if let Err(error) = std::fs::write(&cli.report, format!("{json}\n")) {
            eprintln!("error: cannot write {}: {error}", cli.report.display());
            std::process::exit(2);
        }
        for row in &report.rows {
            println!(
                "{} {}: {} fighters, {} spectators, {} frames, {:.0} text KiB/s, {} missing ticks, {} disconnects, {} connections lost",
                row.scenario,
                row.map,
                row.fighters,
                row.spectators,
                row.watcher_snapshots,
                row.watcher_text_bytes_per_second / 1024.0,
                row.missing_snapshot_ticks,
                row.watcher_disconnects,
                row.connection_losses_ms.len()
            );
        }
        println!("report: {}", cli.report.display());
        return;
    }
    let config = match config_from(&cli) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };
    let (report, observation) = match run(config).await {
        Ok(result) => result,
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    };
    if let Some(parent) = cli.report.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                eprintln!("error: cannot create {}: {err}", parent.display());
                std::process::exit(2);
            }
        }
    }
    match serde_json::to_string_pretty(&report) {
        Ok(json) => {
            if let Err(err) = std::fs::write(&cli.report, format!("{json}\n")) {
                eprintln!("error: cannot write {}: {err}", cli.report.display());
                std::process::exit(2);
            }
        }
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    }
    println!(
        "playtest: {} agents, {} round(s), {:.1} s, {} frags ({:.2} per minute), first frag {}, longest gap {:.1} s, {} spawn deaths ({} at the opening), {:.0} bytes per snapshot",
        report.agents,
        report.rounds_completed,
        report.seconds,
        report.frags,
        report.frags_per_minute,
        report
            .time_to_first_frag_s
            .map(|s| format!("{s:.1} s"))
            .unwrap_or_else(|| "never".to_string()),
        report.longest_gap_without_frag_s,
        report.spawn_deaths,
        report.opening_spawn_deaths,
        report.snapshot_bytes_per_tick
    );
    if let Some(rules) = report.rules.as_ref() {
        println!(
            "rules: {}, sides {:?}, {} host reactions, {} team kills",
            rules.name, report.sides, report.host_reactions, report.team_kills
        );
        if rules.mode == localexception_server::protocol::GameMode::Sabotage {
            let rounds: Vec<String> = report
                .sabotage_rounds
                .iter()
                .map(|(winner, result)| {
                    format!(
                        "{} {}",
                        winner.map_or("none", |t| t.id()),
                        result.reason.id()
                    )
                })
                .collect();
            println!(
                "sabotage: events {:?}, rounds [{}]",
                report.sabotage_events,
                rounds.join(", ")
            );
        }
        if rules.mode == localexception_server::protocol::GameMode::Ctf {
            println!(
                "flags: {} takes, {} drops, {} returns, {} captures, {:.1} carrier seconds, last round {:?} {:?}",
                report.flag_takes,
                report.flag_drops,
                report.flag_returns,
                report.captures,
                report.carrier_seconds,
                report.last_round_reason,
                report.last_round_capture_scores
            );
        }
    }
    println!("report: {}", cli.report.display());
    let problems = if cli.ctf_route_smoke {
        check_ctf_route_smoke(&report, &observation)
    } else if cli.sabotage_route_smoke {
        check_sabotage_route_smoke(&report)
    } else if cli.ctf_contested {
        check_contested_ctf(&report, &observation)
    } else if cli.sabotage_contested {
        check_contested_sabotage(&report)
    } else {
        check_thresholds(&report)
    };
    for problem in &problems {
        println!("threshold: {problem}");
    }
    if (cli.assert || cli.ctf_route_smoke || cli.sabotage_route_smoke) && !problems.is_empty() {
        std::process::exit(1);
    }
}

fn campaign_report(cli: &Cli) -> Result<(), String> {
    let end = cli
        .seed
        .checked_add(cli.survey_seeds)
        .ok_or("seed range overflow")?;
    let report = localexception_playtest::campaign::run_scenario(
        cli.survey_mission,
        cli.seed..end,
        cli.max_seconds.saturating_mul(20),
    )?;
    if let Some(parent) = cli.report.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&cli.report, format!("{json}\n")).map_err(|e| e.to_string())?;
    println!("report: {}", cli.report.display());
    if cli.assert
        && report
            .trials
            .iter()
            .any(|row| !cli.survey_mission.accepts(row))
    {
        return Err(
            "campaign trial did not pass its endpoint; see all outcomes in the report".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_survey_refuses_ignored_arena_options() {
        assert!(Cli::try_parse_from(["localexception-playtest", "--campaign-survey"]).is_ok());
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--survey-mission",
            "m19-teaching"
        ])
        .is_err());
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "unknown"
        ])
        .is_err());
        let m19 = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-teaching",
        ])
        .unwrap();
        assert_eq!(
            m19.survey_mission,
            localexception_playtest::campaign::Scenario::M19Teaching
        );
        let market = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-market",
        ])
        .unwrap();
        assert_eq!(
            market.survey_mission,
            localexception_playtest::campaign::Scenario::M19Market
        );
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--survey-mission", "m19-market"])
                .is_err()
        );
        let carry = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m02-carry",
        ])
        .unwrap();
        assert_eq!(
            carry.survey_mission,
            localexception_playtest::campaign::Scenario::M02Carry
        );
        let tanks = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-tanks",
        ])
        .unwrap();
        assert_eq!(
            tanks.survey_mission,
            localexception_playtest::campaign::Scenario::M19Tanks
        );
        let roof = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-roof",
        ])
        .unwrap();
        assert_eq!(
            roof.survey_mission,
            localexception_playtest::campaign::Scenario::M19Roof
        );
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--survey-mission", "m19-roof"])
                .is_err()
        );
        let trench = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-trench",
        ])
        .unwrap();
        assert_eq!(
            trench.survey_mission,
            localexception_playtest::campaign::Scenario::M19Trench
        );
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--survey-mission", "m19-trench"])
                .is_err()
        );
        let departure = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-mission",
            "m19-departure",
        ])
        .unwrap();
        assert_eq!(
            departure.survey_mission,
            localexception_playtest::campaign::Scenario::M19Departure
        );
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--survey-mission",
            "m19-departure"
        ])
        .is_err());
        for args in [
            ["--map", "2"],
            ["--mode", "tdm"],
            ["--survey-bots", "4"],
            ["--soak-seconds", "10"],
            ["--traffic-hz", "20"],
        ] {
            assert!(Cli::try_parse_from([
                "localexception-playtest",
                "--campaign-survey",
                args[0],
                args[1]
            ])
            .is_err());
        }
        for mode in ["--bot-survey", "--soak", "--fanout-matrix", "--traffic"] {
            assert!(
                Cli::try_parse_from(["localexception-playtest", "--campaign-survey", mode])
                    .is_err()
            );
        }
    }

    #[test]
    fn campaign_assert_preserves_failures_and_report_errors_are_fatal() {
        let dir =
            std::env::temp_dir().join(format!("localexception-campaign-{}", uuid::Uuid::new_v4()));
        let mut cli = Cli::try_parse_from([
            "localexception-playtest",
            "--campaign-survey",
            "--survey-seeds",
            "1",
            "--max-seconds",
            "1",
            "--assert",
        ])
        .unwrap();
        cli.report = dir.join("nested/report.json");
        assert!(campaign_report(&cli)
            .unwrap_err()
            .contains("did not pass its endpoint"));
        let report: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cli.report).unwrap()).unwrap();
        assert_eq!(report["trials"].as_array().unwrap().len(), 9);
        assert!(report["trials"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["outcome"] == "timeout"));
        assert!(report["review"].is_null());
        cli.survey_mission = localexception_playtest::campaign::Scenario::M19Market;
        assert!(campaign_report(&cli)
            .unwrap_err()
            .contains("did not pass its endpoint"));
        let market: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cli.report).unwrap()).unwrap();
        assert_eq!(market["schema"], 3);
        assert_eq!(market["scenario"], "m19_market");
        assert!(market["trials"].as_array().unwrap().iter().all(|row| {
            row["outcome"] == "timeout"
                && row["market"]["attempts"][0]["entered_market"] == false
                && row["market"]["attempts"][0]["outcome"] == "timeout"
        }));
        cli.assert = false;
        campaign_report(&cli).unwrap();
        cli.report = dir.clone();
        assert!(campaign_report(&cli).is_err());
        cli.seed = u64::MAX;
        assert_eq!(campaign_report(&cli).unwrap_err(), "seed range overflow");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn peek_probe_writes_its_report() {
        // Timing on a loaded test host is not the gate; `peek::check` is
        // tested on fixed rows and `--assert` runs it on a real probe.
        assert!(Cli::try_parse_from(["localexception-playtest", "--peek-trials", "2"]).is_err());
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--peek-probe", "--soak"]).is_err()
        );
        let defaults = Cli::try_parse_from(["localexception-playtest", "--peek-probe"]).unwrap();
        assert_eq!(
            defaults.peek_rtt,
            localexception_playtest::peek::RTTS_MS.to_vec()
        );
        let dir =
            std::env::temp_dir().join(format!("localexception-peek-{}", uuid::Uuid::new_v4()));
        let mut cli = Cli::try_parse_from([
            "localexception-playtest",
            "--peek-probe",
            "--peek-trials",
            "2",
            "--peek-rtt",
            "50",
        ])
        .unwrap();
        cli.report = dir.join("peek.json");
        peek_report(&cli).await.unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cli.report).unwrap()).unwrap();
        assert_eq!(written["rows"].as_array().unwrap().len(), 2);
        assert_eq!(written["rows"][0]["rtt_ms"], 50);
        assert_eq!(
            written["schema"],
            localexception_playtest::peek::PEEK_SCHEMA
        );
        assert_eq!(
            written["rows"][0]["observations"].as_array().unwrap().len(),
            2
        );
        assert_eq!(written["rows"][0]["jitter_ms"], 0);
        assert_eq!(written["rows"][1]["jitter_ms"], 5);
        cli.map = "nowhere".into();
        assert!(peek_report(&cli).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ledge_scan_writes_its_report() {
        let dir =
            std::env::temp_dir().join(format!("localexception-ledges-{}", uuid::Uuid::new_v4()));
        let mut cli = Cli::try_parse_from(["localexception-playtest", "--ledge-scan"]).unwrap();
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--ledge-scan",
            "--rewind-matrix"
        ])
        .is_err());
        cli.report = dir.join("nested").join("ledges.json");
        ledge_report(&cli).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&cli.report).unwrap()).unwrap();
        assert!(written["jump_reach"].as_f64().unwrap() > 1.0);
        assert!(written["maps"].as_array().unwrap().len() > 20);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rewind_matrix_writes_its_report_and_refuses_other_modes() {
        assert!(Cli::try_parse_from(["localexception-playtest", "--rewind-trials", "5"]).is_err());
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--rewind-matrix", "--soak"]).is_err()
        );
        let dir =
            std::env::temp_dir().join(format!("localexception-rewind-{}", uuid::Uuid::new_v4()));
        let report = dir.join("rewind.json");
        let mut cli = Cli::try_parse_from([
            "localexception-playtest",
            "--rewind-matrix",
            "--rewind-trials",
            "4",
            "--seed",
            "3",
        ])
        .unwrap();
        assert_eq!(cli.rewind_trials, 4);
        cli.report = report.clone();
        rewind_report(&cli).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
        assert_eq!(written["trials"], 4);
        assert_eq!(written["rows"].as_array().unwrap().len(), 8);
        assert!(Cli::try_parse_from(["localexception-playtest", "--rewind-jitter"]).is_err());
        cli.rewind_jitter = true;
        rewind_report(&cli).unwrap();
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
        assert_eq!(
            written["rows"].as_array().unwrap().len(),
            8 * localexception_playtest::rewind::JITTER_LINKS.len()
        );
        // A report path under a file cannot be created.
        cli.report = report.join("nested.json");
        assert!(rewind_report(&cli).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_defaults_and_map() {
        let cli = Cli::try_parse_from(["localexception-playtest"]).unwrap();
        let config = config_from(&cli).unwrap();
        assert_eq!(config.agents, 4);
        assert_eq!(config.rounds, 1);
        assert_eq!(config.frag_limit, 5);
        assert_eq!(config.time_limit_ticks, 1200);
        assert_eq!(config.max_ticks, 2400);
        assert_eq!(config.map, localexception_server::sim::MapKind::ArenaDuel);
        assert!(!cli.assert);
        assert!(!cli.fanout_matrix);
        assert!(!cli.fanout_stress);
        assert_eq!(cli.fanout_seconds, 10);
        // The stress rows are a variant of the matrix, never a mode alone.
        assert!(Cli::try_parse_from(["localexception-playtest", "--fanout-stress"]).is_err());
        let stress = Cli::try_parse_from([
            "localexception-playtest",
            "--fanout-matrix",
            "--fanout-stress",
        ])
        .unwrap();
        assert!(stress.fanout_matrix && stress.fanout_stress);
        assert!(!stress.fanout_link);
        let link = Cli::try_parse_from([
            "localexception-playtest",
            "--fanout-matrix",
            "--fanout-link",
        ])
        .unwrap();
        assert!(link.fanout_link && !link.fanout_stress);
        assert!(Cli::try_parse_from(["localexception-playtest", "--fanout-link"]).is_err());
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--fanout-matrix",
            "--fanout-link",
            "--fanout-stress"
        ])
        .is_err());
    }

    #[test]
    fn controlled_route_and_contested_ctf_have_distinct_gate_configs() {
        let route = Cli::try_parse_from(["localexception-playtest", "--ctf-route-smoke"]).unwrap();
        let config = config_from(&route).unwrap();
        assert_eq!(config.agents, 1);
        assert_eq!(config.map, localexception_server::sim::MapKind::Sector9);
        assert_eq!(config.tiers, vec![Policy::RouteProbe]);
        assert_eq!(config.capture_limit, 1);
        assert_eq!(
            config.rules.mode(),
            localexception_server::protocol::GameMode::Ctf
        );
        for extra in [["--map", "99"], ["--mode", "tdm"], ["--seed", "99"]] {
            assert!(Cli::try_parse_from([
                "localexception-playtest",
                "--ctf-route-smoke",
                extra[0],
                extra[1]
            ])
            .is_err());
        }

        let contested = Cli::try_parse_from([
            "localexception-playtest",
            "--mode",
            "ctf",
            "--map",
            "4",
            "--assert",
            "--ctf-contested",
        ])
        .unwrap();
        assert!(config_from(&contested).is_ok());
        assert!(Cli::try_parse_from(["localexception-playtest", "--ctf-contested"]).is_err());
        let wrong_mode =
            Cli::try_parse_from(["localexception-playtest", "--assert", "--ctf-contested"])
                .unwrap();
        assert!(config_from(&wrong_mode).is_err());
    }

    #[test]
    fn sabotage_gates_have_their_own_configs() {
        let route =
            Cli::try_parse_from(["localexception-playtest", "--sabotage-route-smoke"]).unwrap();
        let config = config_from(&route).unwrap();
        assert_eq!(config.agents, 2);
        assert_eq!(config.map, localexception_server::sim::MapKind::Sector9);
        assert_eq!(config.tiers, vec![Policy::RouteProbe]);
        assert_eq!(
            config.rules.mode(),
            localexception_server::protocol::GameMode::Sabotage
        );
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--sabotage-route-smoke",
            "--map",
            "1"
        ])
        .is_err());
        let contested = Cli::try_parse_from([
            "localexception-playtest",
            "--mode",
            "sabotage",
            "--map",
            "4",
            "--assert",
            "--sabotage-contested",
        ])
        .unwrap();
        let config = config_from(&contested).unwrap();
        assert_eq!(config.sabotage.muster_ticks, 60);
        assert!(Cli::try_parse_from(["localexception-playtest", "--sabotage-contested"]).is_err());
        let wrong_mode = Cli::try_parse_from([
            "localexception-playtest",
            "--assert",
            "--sabotage-contested",
        ])
        .unwrap();
        assert!(config_from(&wrong_mode).is_err());
        let no_sites =
            Cli::try_parse_from(["localexception-playtest", "--mode", "sabotage"]).unwrap();
        assert!(config_from(&no_sites).is_err(), "Arena Duel has no sites");
        let survey = Cli::try_parse_from([
            "localexception-playtest",
            "--sabotage-survey",
            "--survey-seeds",
            "3",
            "--survey-bots",
            "6",
        ])
        .unwrap();
        assert!(survey.sabotage_survey);
        assert_eq!((survey.survey_seeds, survey.survey_bots), (3, 6));
    }

    #[test]
    fn parses_custom_arguments() {
        let cli = Cli::try_parse_from([
            "localexception-playtest",
            "--agents",
            "8",
            "--rounds",
            "2",
            "--map",
            "compliance-yard",
            "--frag-limit",
            "3",
            "--time-limit-seconds",
            "45",
            "--max-seconds",
            "200",
            "--assert",
        ])
        .unwrap();
        let config = config_from(&cli).unwrap();
        assert_eq!(config.agents, 8);
        assert_eq!(config.rounds, 2);
        assert_eq!(
            config.map,
            localexception_server::sim::MapKind::ComplianceYard
        );
        assert_eq!(config.frag_limit, 3);
        assert_eq!(config.time_limit_ticks, 900);
        assert_eq!(config.max_ticks, 4000);
        assert!(cli.assert);
        let bad = Cli::try_parse_from(["localexception-playtest", "--map", "moon"]).unwrap();
        assert!(config_from(&bad).is_err());
    }

    #[test]
    fn parses_a_rule_set() {
        let cli = Cli::try_parse_from([
            "localexception-playtest",
            "--mode",
            "tdm",
            "--mutator",
            "rail-only",
            "--mutator",
            "licence-to-kill",
        ])
        .unwrap();
        let config = config_from(&cli).unwrap();
        assert!(config.rules.teams());
        assert_eq!(
            config.rules.name(),
            "Team Deathmatch: Rail Only, Licence to Kill"
        );
        let clash = Cli::try_parse_from([
            "localexception-playtest",
            "--mutator",
            "rail-only",
            "--mutator",
            "fists-only",
        ])
        .unwrap();
        assert!(config_from(&clash).is_err());
        let ctf_without_stands = Cli::try_parse_from([
            "localexception-playtest",
            "--mode",
            "ctf",
            "--map",
            "compliance-yard",
        ])
        .unwrap();
        assert!(
            config_from(&ctf_without_stands).is_err(),
            "Compliance Yard has no flag stands"
        );
        // Map 1 is Central Parking, the FFA and Duel home: no flag stands.
        let ctf_default =
            Cli::try_parse_from(["localexception-playtest", "--mode", "ctf"]).unwrap();
        assert!(
            config_from(&ctf_default).is_err(),
            "Central Parking has no flag stands"
        );
        let ctf = Cli::try_parse_from([
            "localexception-playtest",
            "--mode",
            "ctf",
            "--map",
            "4",
            "--capture-limit",
            "2",
        ])
        .unwrap();
        let ctf_config = config_from(&ctf).unwrap();
        assert_eq!(ctf_config.map, localexception_server::sim::MapKind::Sector9);
        assert_eq!(ctf_config.capture_limit, 2);
    }

    #[test]
    fn parses_soak_arguments_and_prints_a_verdict() {
        let cli = Cli::try_parse_from([
            "localexception-playtest",
            "--soak",
            "--soak-seconds",
            "120",
            "--soak-sample-seconds",
            "15",
            "--soak-bots",
            "6",
            "--soak-spectators",
            "3",
            "--agents",
            "5",
            "--soak-map-rotate",
            "--soak-server",
            "server-under-test",
            "--soak-log",
            ".agents/soak/ci.ndjson",
            "--map",
            "2",
        ])
        .unwrap();
        let config = soak_config(&cli).unwrap();
        assert_eq!((config.seconds, config.sample_seconds), (120, 15));
        assert_eq!((config.bots, config.agents, config.spectators), (6, 5, 3));
        assert!(config.map_rotate);
        assert_eq!(
            config.map,
            localexception_server::sim::MapKind::ComplianceYard
        );
        assert!(matches!(
            config.launch,
            localexception_playtest::soak::Launch::Binary(ref path) if path == std::path::Path::new("server-under-test")
        ));
        let defaults = Cli::try_parse_from(["localexception-playtest", "--soak"]).unwrap();
        assert_eq!(defaults.soak_seconds, 3600);
        assert_eq!(defaults.soak_sample_seconds, 60);
        assert_eq!(defaults.soak_log, PathBuf::from(".agents/soak/soak.ndjson"));
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--soak", "--fanout-matrix"]).is_err()
        );
        assert!(Cli::try_parse_from(["localexception-playtest", "--traffic", "--soak"]).is_err());
        let bad =
            Cli::try_parse_from(["localexception-playtest", "--soak", "--map", "moon"]).unwrap();
        assert!(soak_config(&bad).is_err());
        print_soak(
            &localexception_playtest::soak::check_soak(
                &[],
                localexception_playtest::soak::Expected {
                    agents: 1,
                    spectators: 0,
                },
            ),
            std::path::Path::new("x.ndjson"),
        );
    }

    #[test]
    fn parses_traffic_arguments() {
        let cli = Cli::try_parse_from([
            "localexception-playtest",
            "--traffic",
            "--traffic-fighters",
            "12",
            "--traffic-spectators",
            "20",
            "--traffic-seconds",
            "30",
            "--traffic-hz",
            "30",
            "--traffic-burst",
            "3",
            "--traffic-bots",
            "0",
            "--traffic-server",
            "server-under-test",
            "--map",
            "4",
            "--seed",
            "9",
            "--assert",
        ])
        .unwrap();
        let config = traffic_config(&cli).unwrap();
        assert_eq!(config.fighters, 12);
        assert_eq!(config.spectators, 20);
        assert_eq!(config.seconds, 30);
        assert_eq!(config.hz, 30);
        assert_eq!(config.burst, 3);
        assert_eq!(config.bots, 0);
        assert_eq!(config.seed, 9);
        assert_eq!(config.map, localexception_server::sim::MapKind::Sector9);
        assert_eq!(config.report, PathBuf::from(".agents/traffic/report.json"));
        assert!(cli.assert);
        let custom = Cli::try_parse_from([
            "localexception-playtest",
            "--traffic",
            "--report",
            ".agents/traffic/custom.json",
            "--traffic-server",
            "server-under-test",
        ])
        .unwrap();
        assert_eq!(
            traffic_config(&custom).unwrap().report,
            PathBuf::from(".agents/traffic/custom.json")
        );
        let bad =
            Cli::try_parse_from(["localexception-playtest", "--traffic", "--map", "moon"]).unwrap();
        assert!(traffic_config(&bad).is_err());
        let remote = Cli::try_parse_from([
            "localexception-playtest",
            "--traffic",
            "--traffic-target",
            "ws://127.0.0.1:6767",
        ])
        .unwrap();
        assert_eq!(
            traffic_config(&remote).unwrap().target,
            Some("127.0.0.1:6767".parse().unwrap())
        );
        assert!(Cli::try_parse_from([
            "localexception-playtest",
            "--traffic",
            "--traffic-target",
            "ws://127.0.0.1:6767",
            "--traffic-server",
            "server-under-test",
        ])
        .is_err());
    }

    #[test]
    fn parses_pistol_audit_and_sabotage_max_seconds() {
        let audit_cli =
            Cli::try_parse_from(["localexception-playtest", "--bot-survey", "--pistol-audit"])
                .unwrap();
        assert!(audit_cli.pistol_audit);
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--pistol-audit"]).is_err(),
            "--pistol-audit requires --bot-survey"
        );

        let sab_cli = Cli::try_parse_from([
            "localexception-playtest",
            "--sabotage-survey",
            "--survey-max-seconds",
            "7200",
        ])
        .unwrap();
        assert_eq!(sab_cli.survey_max_seconds, 7200);
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--survey-max-seconds", "7200"])
                .is_err(),
            "--survey-max-seconds requires --sabotage-survey"
        );

        // Exercise the print helpers on audited and site-counted reports.
        let mut audit = localexception_playtest::bot_survey::PistolAuditRow {
            pistol_shots: 2,
            ..Default::default()
        };
        audit.no_primary_owned.shots = 1;
        audit.primary_out_of_band.shots = 1;
        audit.out_of_band_weapons.insert("Scatter".into(), 1);
        let report = localexception_playtest::bot_survey::BotSurveyReport {
            scenarios: vec![localexception_playtest::bot_survey::ScenarioReport {
                scenario: "ffa-central-parking-6".into(),
                ..Default::default()
            }],
            pistol_audit: Some(
                [("ffa-central-parking-6".to_string(), audit)]
                    .into_iter()
                    .collect(),
            ),
            ..Default::default()
        };
        print_bot_survey(&report);

        let sab = localexception_playtest::sabotage::SurveyReport {
            max_seconds: 7200.0,
            rounds_by_site: [("a".to_string(), 10)].into_iter().collect(),
            attacker_share_by_site: [("a".to_string(), 0.5)].into_iter().collect(),
            ..Default::default()
        };
        print_survey(&sab);
    }

    #[test]
    fn compare_traces_cli_parses_and_handles_report_only_versus_assert() {
        let parsed = Cli::try_parse_from([
            "localexception-playtest",
            "--compare-traces",
            ".agents/trace-compare/legs",
            "--summary-md",
            ".agents/trace-compare/summary.md",
            "--report",
            ".agents/trace-compare/comparison.json",
        ])
        .unwrap();
        assert_eq!(
            parsed.compare_traces.as_deref(),
            Some(Path::new(".agents/trace-compare/legs"))
        );
        assert_eq!(
            parsed.summary_md.as_deref(),
            Some(Path::new(".agents/trace-compare/summary.md"))
        );
        assert!(
            Cli::try_parse_from(["localexception-playtest", "--summary-md", "out.md"]).is_err(),
            "--summary-md requires --compare-traces"
        );
        assert!(
            Cli::try_parse_from([
                "localexception-playtest",
                "--compare-traces",
                "legs",
                "--campaign-survey",
            ])
            .is_err(),
            "--compare-traces conflicts with other modes"
        );

        let dir = std::env::temp_dir().join(format!(
            "localexception-cli-trace-compare-{}",
            uuid::Uuid::new_v4()
        ));
        let legs = dir.join("legs");
        let mut trace = Vec::new();
        let report = localexception_server::bench::run_bench_with_trace(
            4,
            10,
            localexception_server::sim::MapKind::ArenaDuel,
            42,
            Some(&mut trace),
        )
        .unwrap();
        let checked = localexception_server::bench::check_repeated(report).unwrap();
        let leg_a = legs.join("ubuntu-24.04");
        let leg_b = legs.join("windows-2025");
        std::fs::create_dir_all(&leg_a).unwrap();
        std::fs::create_dir_all(&leg_b).unwrap();
        let bench_json = serde_json::to_string_pretty(&checked).unwrap();
        for leg in [&leg_a, &leg_b] {
            std::fs::write(leg.join("bench.json"), &bench_json).unwrap();
            std::fs::write(leg.join("trace.ndjson"), &trace).unwrap();
        }

        let mut cli = Cli::try_parse_from([
            "localexception-playtest",
            "--compare-traces",
            legs.to_str().unwrap(),
            "--assert",
        ])
        .unwrap();
        cli.report = dir.join("out/comparison.json");
        cli.summary_md = Some(dir.join("out/summary.md"));
        trace_compare_report(&cli, &legs).unwrap();
        assert!(cli.report.is_file());
        assert!(cli.summary_md.as_ref().unwrap().is_file());

        // Removing the second leg leaves an incomplete set: report-only passes, --assert fails.
        std::fs::remove_dir_all(&leg_b).unwrap();
        assert!(trace_compare_report(&cli, &legs)
            .unwrap_err()
            .contains("at least two legs"));
        cli.assert = false;
        trace_compare_report(&cli, &legs).unwrap();

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
