//! Cross-system seeded trace hash and campaign outcome comparator (#698).
//!
//! Reads per-leg artifacts emitted by `localexception-server --bench-check`
//! (`bench.json`, `trace.ndjson`, optional `meta.json`) and optional
//! `localexception-playtest --campaign-survey --survey-mission m19-departure`
//! (`m19-departure.json`). Every trace is verified for framing, schema,
//! contiguous ticks and SHA-256 integrity via `localexception_server::trace::verify_trace`
//! before comparing legs, and any digest disagreement is traced to the first
//! differing record, tick and JSON path.

use crate::campaign::Trial;
use localexception_server::bench::{BenchConfig, BenchReport};
use localexception_server::protocol::{CampaignDifficulty, MissionPhase};
use localexception_server::trace::verify_trace;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// Schema version for `ComparisonReport`.
pub const SCHEMA_VERSION: u32 = 1;
/// Match `server/src/trace.rs` bounded line limit when streaming trace diffs.
const MAX_RECORD_BYTES: u64 = 8 * 1024 * 1024;
/// Preferred baseline leg when present in a multi-leg CI run.
const PREFERRED_REFERENCE_LEG: &str = "ubuntu-24.04";
/// Maximum formatted value length kept in a divergence snippet.
const MAX_VALUE_SNIPPET: usize = 120;

/// Optional host metadata emitted beside `bench.json` and `trace.ndjson`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegMetadata {
    #[serde(default)]
    pub leg: Option<String>,
    #[serde(default)]
    pub runner: Option<String>,
    #[serde(default)]
    pub libc: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
}

/// Summary of the deliberate/Assisted `m19-departure` trial compared across Linux glibc legs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct M19TrialSummary {
    pub seed: u64,
    pub profile: String,
    pub difficulty: CampaignDifficulty,
    pub outcome: String,
    pub final_attempt: u32,
    pub seconds: f64,
    pub deaths: u32,
    pub continues_spent: u8,
    pub shots: u32,
    pub hits: u32,
    pub kills: u32,
    pub damage_received: i32,
    pub last_phase: MissionPhase,
}

impl M19TrialSummary {
    fn from_trial(trial: &Trial) -> Self {
        Self {
            seed: trial.seed,
            profile: trial.profile.clone(),
            difficulty: trial.difficulty,
            outcome: trial.outcome.clone(),
            final_attempt: trial.final_attempt,
            seconds: trial.seconds,
            deaths: trial.deaths,
            continues_spent: trial.continues_spent,
            shots: trial.shots,
            hits: trial.hits,
            kills: trial.kills,
            damage_received: trial.damage_received,
            last_phase: trial.last_phase,
        }
    }

    /// Exact equality including IEEE-754 bit identity on elapsed seconds.
    pub fn exact_eq(&self, other: &Self) -> bool {
        self.seed == other.seed
            && self.profile == other.profile
            && self.difficulty == other.difficulty
            && self.outcome == other.outcome
            && self.final_attempt == other.final_attempt
            && self.seconds.to_bits() == other.seconds.to_bits()
            && self.deaths == other.deaths
            && self.continues_spent == other.continues_spent
            && self.shots == other.shots
            && self.hits == other.hits
            && self.kills == other.kills
            && self.damage_received == other.damage_received
            && self.last_phase == other.last_phase
    }
}

/// Verified benchmark and optional M19 departure summary for one CI leg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegReport {
    pub leg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    pub os: String,
    pub arch: String,
    pub profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub config: BenchConfig,
    pub trace_sha256: String,
    pub ticks: u64,
    pub deterministic: bool,
    pub frags: Vec<(String, u32)>,
    pub matches_reference: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m19_deliberate_assisted: Option<M19TrialSummary>,
}

/// Which NDJSON trace record parted first between two verified recordings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivergenceKind {
    Header,
    Tick,
    Scores,
    Length,
}

impl DivergenceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Tick => "tick",
            Self::Scores => "scores",
            Self::Length => "length",
        }
    }
}

/// First record-level divergence between the reference leg and another leg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceDivergence {
    pub reference_leg: String,
    pub candidate_leg: String,
    pub reference_sha256: String,
    pub candidate_sha256: String,
    pub record_index: u64,
    pub record_kind: DivergenceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_json_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate_value: Option<String>,
    pub frags_equal: bool,
}

/// Outcome disagreement on the `m19-departure` deliberate/Assisted trial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct M19Divergence {
    pub reference_leg: String,
    pub candidate_leg: String,
    pub reference: M19TrialSummary,
    pub candidate: M19TrialSummary,
}

/// Decision signal from issue #698's go/no-go criteria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Recommendation {
    IncompleteLegs,
    NoGoRecordObservation,
    GoSharedMathModule,
}

impl Recommendation {
    fn as_str(self) -> &'static str {
        match self {
            Self::IncompleteLegs => "incomplete_legs",
            Self::NoGoRecordObservation => "no_go_record_observation",
            Self::GoSharedMathModule => "go_shared_math_module",
        }
    }
}

/// Complete cross-leg comparison report written by `--compare-traces`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub schema_version: u32,
    pub reference_leg: String,
    pub config: BenchConfig,
    pub legs: Vec<LegReport>,
    pub bench_hashes_agree: bool,
    pub divergences: Vec<TraceDivergence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m19_reference_leg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub m19_deliberate_assisted_agrees: Option<bool>,
    pub m19_divergences: Vec<M19Divergence>,
    pub recommendation: Recommendation,
}

#[derive(Deserialize)]
struct CampaignReportInput {
    scenario: String,
    trials: Vec<Trial>,
}

struct LoadedLeg {
    report: LegReport,
    trace_path: PathBuf,
}

/// Discover leg subdirectories under `dir`, verify every trace and report, and
/// compare SHA-256 digests plus optional `m19-departure` deliberate/Assisted trials.
pub fn compare_dir(dir: &Path) -> Result<ComparisonReport, String> {
    let leg_dirs = discover_leg_dirs(dir)?;
    if leg_dirs.is_empty() {
        return Err(format!(
            "no leg directories containing bench.json found in {}",
            dir.display()
        ));
    }
    let mut loaded = Vec::with_capacity(leg_dirs.len());
    let mut seen_names = BTreeSet::new();
    for leg_dir in leg_dirs {
        let leg = load_leg(&leg_dir)?;
        if !seen_names.insert(leg.report.leg.clone()) {
            return Err(format!("duplicate leg name {:?}", leg.report.leg));
        }
        loaded.push(leg);
    }
    loaded.sort_by(|a, b| a.report.leg.cmp(&b.report.leg));

    let ref_index = loaded
        .iter()
        .position(|leg| leg.report.leg == PREFERRED_REFERENCE_LEG)
        .unwrap_or(0);
    let reference_config = loaded[ref_index].report.config.clone();
    let reference_leg = loaded[ref_index].report.leg.clone();
    let reference_sha = loaded[ref_index].report.trace_sha256.clone();
    let reference_frags = loaded[ref_index].report.frags.clone();
    let reference_trace_path = loaded[ref_index].trace_path.clone();

    for leg in &loaded {
        if leg.report.config != reference_config {
            return Err(format!(
                "leg {} ran incompatible benchmark config {:?} (reference {} ran {:?})",
                leg.report.leg, leg.report.config, reference_leg, reference_config
            ));
        }
    }

    let mut divergences = Vec::new();
    for leg in &mut loaded {
        let same_hash = leg.report.trace_sha256 == reference_sha;
        let same_frags = leg.report.frags == reference_frags;
        leg.report.matches_reference = same_hash && same_frags;
        if !leg.report.matches_reference {
            let divergence = find_first_divergence(
                &reference_leg,
                &reference_sha,
                &reference_trace_path,
                &leg.report.leg,
                &leg.report.trace_sha256,
                &leg.trace_path,
                same_frags,
            )?;
            divergences.push(divergence);
        }
    }

    let bench_hashes_agree = divergences.is_empty();

    let m19_indices: Vec<usize> = loaded
        .iter()
        .enumerate()
        .filter_map(|(idx, leg)| leg.report.m19_deliberate_assisted.as_ref().map(|_| idx))
        .collect();
    let mut m19_divergences = Vec::new();
    let (m19_reference_leg, m19_deliberate_assisted_agrees) = if m19_indices.len() >= 2 {
        let m19_ref_idx = m19_indices
            .iter()
            .copied()
            .find(|&idx| loaded[idx].report.leg == PREFERRED_REFERENCE_LEG)
            .unwrap_or(m19_indices[0]);
        let ref_m19 = loaded[m19_ref_idx]
            .report
            .m19_deliberate_assisted
            .as_ref()
            .expect("selected index has m19 trial");
        let ref_m19_leg = loaded[m19_ref_idx].report.leg.clone();
        for &idx in &m19_indices {
            if idx == m19_ref_idx {
                continue;
            }
            let cand_m19 = loaded[idx]
                .report
                .m19_deliberate_assisted
                .as_ref()
                .expect("selected index has m19 trial");
            if !ref_m19.exact_eq(cand_m19) {
                m19_divergences.push(M19Divergence {
                    reference_leg: ref_m19_leg.clone(),
                    candidate_leg: loaded[idx].report.leg.clone(),
                    reference: ref_m19.clone(),
                    candidate: cand_m19.clone(),
                });
            }
        }
        (Some(ref_m19_leg), Some(m19_divergences.is_empty()))
    } else if let Some(&only_idx) = m19_indices.first() {
        (Some(loaded[only_idx].report.leg.clone()), None)
    } else {
        (None, None)
    };

    let recommendation = if loaded.len() < 2 {
        Recommendation::IncompleteLegs
    } else if !bench_hashes_agree || m19_deliberate_assisted_agrees == Some(false) {
        Recommendation::GoSharedMathModule
    } else {
        Recommendation::NoGoRecordObservation
    };

    Ok(ComparisonReport {
        schema_version: SCHEMA_VERSION,
        reference_leg,
        config: reference_config,
        legs: loaded.into_iter().map(|l| l.report).collect(),
        bench_hashes_agree,
        divergences,
        m19_reference_leg,
        m19_deliberate_assisted_agrees,
        m19_divergences,
        recommendation,
    })
}

/// Gate complaints used when `--assert` is passed. Empty means at least two legs
/// agreed on every bench trace digest and every compared M19 departure trial.
pub fn check_agreement(report: &ComparisonReport) -> Vec<String> {
    let mut complaints = Vec::new();
    if report.legs.len() < 2 {
        complaints.push(format!(
            "need at least two legs to compare cross-system trace hashes (got {})",
            report.legs.len()
        ));
    }
    for div in &report.divergences {
        let where_text = match (div.record_kind, div.tick, div.first_json_path.as_deref()) {
            (DivergenceKind::Tick, Some(tick), Some(path)) => {
                format!("tick {tick} at {path}")
            }
            (DivergenceKind::Tick, Some(tick), None) => format!("tick {tick}"),
            (kind, _, Some(path)) => format!("{} at {path}", kind.as_str()),
            (kind, _, None) => format!("{} record {}", kind.as_str(), div.record_index),
        };
        complaints.push(format!(
            "leg {} diverged from {} at {} ({} vs {})",
            div.candidate_leg,
            div.reference_leg,
            where_text,
            short_hash(&div.candidate_sha256),
            short_hash(&div.reference_sha256)
        ));
    }
    for div in &report.m19_divergences {
        complaints.push(format!(
            "m19-departure deliberate/Assisted diverged on {} vs {}: {} attempt {} at {:.2}s vs {} attempt {} at {:.2}s",
            div.candidate_leg,
            div.reference_leg,
            div.candidate.outcome,
            div.candidate.final_attempt,
            div.candidate.seconds,
            div.reference.outcome,
            div.reference.final_attempt,
            div.reference.seconds
        ));
    }
    complaints
}

/// Plain-text table suitable for stdout logs.
pub fn table(report: &ComparisonReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Cross-system trace comparison (map={} seed={} bots={} ticks={} reference={})\n",
        report.config.map,
        report.config.seed,
        report.config.bots,
        report.config.ticks,
        report.reference_leg
    ));
    out.push_str("leg | os/arch | libc | trace_sha256 | match | m19 deliberate/Assisted\n");
    for leg in &report.legs {
        let libc = leg.libc.as_deref().unwrap_or("unknown");
        let status = if leg.leg == report.reference_leg {
            "reference"
        } else if leg.matches_reference {
            "match"
        } else {
            "DIVERGED"
        };
        let m19 = leg.m19_deliberate_assisted.as_ref().map_or_else(
            || "n/a".to_string(),
            |trial| {
                format!(
                    "{} (attempt {}, {:.2}s, continues {})",
                    trial.outcome, trial.final_attempt, trial.seconds, trial.continues_spent
                )
            },
        );
        out.push_str(&format!(
            "{} | {}/{} | {} | {} | {} | {}\n",
            leg.leg,
            leg.os,
            leg.arch,
            libc,
            short_hash(&leg.trace_sha256),
            status,
            m19
        ));
    }
    for div in &report.divergences {
        out.push_str(&format!(
            "first divergence ({} vs {}): kind={} record={} tick={} path={} ref={} cand={}\n",
            div.reference_leg,
            div.candidate_leg,
            div.record_kind.as_str(),
            div.record_index,
            div.tick
                .map_or_else(|| "n/a".to_string(), |t| t.to_string()),
            div.first_json_path.as_deref().unwrap_or("n/a"),
            div.reference_value.as_deref().unwrap_or("n/a"),
            div.candidate_value.as_deref().unwrap_or("n/a"),
        ));
    }
    out.push_str(&format!(
        "recommendation: {}\n",
        report.recommendation.as_str()
    ));
    out
}

/// Markdown summary suitable for `$GITHUB_STEP_SUMMARY`.
pub fn markdown_summary(report: &ComparisonReport) -> String {
    let mut out = String::new();
    out.push_str("## Cross-system seeded trace comparison (#698)\n\n");
    out.push_str(&format!(
        "- Fixture: `--bench {} --bench-ticks {} --map {} ({}) --seed {}`\n",
        report.config.bots,
        report.config.ticks,
        report.config.map,
        report.config.map_name,
        report.config.seed
    ));
    out.push_str(&format!("- Reference leg: `{}`\n", report.reference_leg));
    out.push_str(&format!(
        "- Bench trace agreement: `{}`\n",
        report.bench_hashes_agree
    ));
    out.push_str(&format!(
        "- M19 departure (deliberate/Assisted) agreement: `{}`\n",
        report
            .m19_deliberate_assisted_agrees
            .map_or_else(|| "not_compared".to_string(), |v| v.to_string())
    ));
    out.push_str(&format!(
        "- Recommendation: `{}`\n\n",
        report.recommendation.as_str()
    ));
    out.push_str(
        "| Leg | OS / Arch | Libc | Trace SHA-256 | Matches ref | M19 deliberate/Assisted |\n",
    );
    out.push_str("|---|---|---|---|---|---|\n");
    for leg in &report.legs {
        let libc = leg.libc.as_deref().unwrap_or("unknown").replace('|', "/");
        let status = if leg.leg == report.reference_leg {
            "reference"
        } else if leg.matches_reference {
            "yes"
        } else {
            "NO (diverged)"
        };
        let m19 = leg.m19_deliberate_assisted.as_ref().map_or_else(
            || "n/a".to_string(),
            |trial| {
                format!(
                    "{} (attempt {}, {:.2}s, deaths {}, continues {})",
                    trial.outcome,
                    trial.final_attempt,
                    trial.seconds,
                    trial.deaths,
                    trial.continues_spent
                )
            },
        );
        out.push_str(&format!(
            "| `{}` | `{}/{}` | {} | `{}` | {} | {} |\n",
            leg.leg, leg.os, leg.arch, libc, leg.trace_sha256, status, m19
        ));
    }
    if !report.divergences.is_empty() {
        out.push_str("\n### First bench trace divergence\n\n");
        out.push_str("| Candidate | Record | Tick | First differing JSON path | Reference value | Candidate value | Frags equal |\n");
        out.push_str("|---|---|---|---|---|---|---|\n");
        for div in &report.divergences {
            out.push_str(&format!(
                "| `{}` | `{}` (#{}) | {} | `{}` | `{}` | `{}` | `{}` |\n",
                div.candidate_leg,
                div.record_kind.as_str(),
                div.record_index,
                div.tick
                    .map_or_else(|| "n/a".to_string(), |t| t.to_string()),
                div.first_json_path
                    .as_deref()
                    .unwrap_or("n/a")
                    .replace('|', "/"),
                div.reference_value
                    .as_deref()
                    .unwrap_or("n/a")
                    .replace('|', "/"),
                div.candidate_value
                    .as_deref()
                    .unwrap_or("n/a")
                    .replace('|', "/"),
                div.frags_equal
            ));
        }
    }
    if !report.m19_divergences.is_empty() {
        out.push_str("\n### M19 departure divergence (deliberate / Assisted)\n\n");
        for div in &report.m19_divergences {
            out.push_str(&format!(
                "- `{}` vs `{}`: `{}` attempt {} at {:.2}s (deaths {}, continues {}) vs `{}` attempt {} at {:.2}s (deaths {}, continues {})\n",
                div.candidate_leg,
                div.reference_leg,
                div.candidate.outcome,
                div.candidate.final_attempt,
                div.candidate.seconds,
                div.candidate.deaths,
                div.candidate.continues_spent,
                div.reference.outcome,
                div.reference.final_attempt,
                div.reference.seconds,
                div.reference.deaths,
                div.reference.continues_spent
            ));
        }
    }
    out
}

fn short_hash(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

fn discover_leg_dirs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read trace directory {}: {e}", dir.display()))?;
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() && path.join("bench.json").is_file() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn load_leg(leg_dir: &Path) -> Result<LoadedLeg, String> {
    let bench_path = leg_dir.join("bench.json");
    let trace_path = leg_dir.join("trace.ndjson");
    let meta_path = leg_dir.join("meta.json");
    let m19_path = leg_dir.join("m19-departure.json");

    let meta = if meta_path.is_file() {
        let text = std::fs::read_to_string(&meta_path)
            .map_err(|e| format!("cannot read {}: {e}", meta_path.display()))?;
        serde_json::from_str::<LegMetadata>(&text)
            .map_err(|e| format!("invalid metadata {}: {e}", meta_path.display()))?
    } else {
        LegMetadata::default()
    };

    let dir_name = leg_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown");
    let leg_name = meta
        .leg
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            dir_name
                .strip_prefix("trace-leg-")
                .unwrap_or(dir_name)
                .to_string()
        });

    let bench_text = std::fs::read_to_string(&bench_path)
        .map_err(|e| format!("cannot read {}: {e}", bench_path.display()))?;
    let bench: BenchReport = serde_json::from_str(&bench_text)
        .map_err(|e| format!("invalid bench report {}: {e}", bench_path.display()))?;

    if bench.deterministic != Some(true) {
        return Err(format!(
            "leg {leg_name} did not pass local --bench-check determinism (deterministic={:?})",
            bench.deterministic
        ));
    }

    let trace_file = File::open(&trace_path)
        .map_err(|e| format!("leg {leg_name} missing trace {}: {e}", trace_path.display()))?;
    let verified = verify_trace(BufReader::new(trace_file))
        .map_err(|e| format!("leg {leg_name} trace verification failed: {e}"))?;

    if verified.sha256 != bench.trace_sha256 {
        return Err(format!(
            "leg {leg_name} bench.json trace_sha256 {} disagrees with trace.ndjson {}",
            bench.trace_sha256, verified.sha256
        ));
    }
    if verified.config != bench.config {
        return Err(format!(
            "leg {leg_name} bench.json config disagrees with trace.ndjson header config"
        ));
    }
    if verified.frags != bench.frags {
        return Err(format!(
            "leg {leg_name} bench.json frags disagree with trace.ndjson scores"
        ));
    }

    let m19_deliberate_assisted = if m19_path.is_file() {
        Some(load_m19_deliberate_assisted(&m19_path, &leg_name)?)
    } else {
        None
    };

    Ok(LoadedLeg {
        report: LegReport {
            leg: leg_name,
            runner: meta.runner,
            os: bench.environment.os,
            arch: bench.environment.arch,
            profile: bench.environment.profile,
            libc: meta.libc,
            commit: meta.commit,
            config: bench.config,
            trace_sha256: verified.sha256,
            ticks: verified.ticks,
            deterministic: true,
            frags: verified.frags,
            matches_reference: false,
            m19_deliberate_assisted,
        },
        trace_path,
    })
}

fn load_m19_deliberate_assisted(path: &Path, leg_name: &str) -> Result<M19TrialSummary, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let parsed: CampaignReportInput = serde_json::from_str(&text)
        .map_err(|e| format!("invalid m19 report {}: {e}", path.display()))?;
    if parsed.scenario != "m19_departure" {
        return Err(format!(
            "leg {leg_name} m19-departure.json has scenario {:?}, expected \"m19_departure\"",
            parsed.scenario
        ));
    }
    let trial = parsed
        .trials
        .iter()
        .find(|t| t.profile == "deliberate" && t.difficulty == CampaignDifficulty::Assisted)
        .ok_or_else(|| {
            format!("leg {leg_name} m19-departure.json is missing deliberate/Assisted trial")
        })?;
    Ok(M19TrialSummary::from_trial(trial))
}

fn read_bounded_line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> Result<bool, String> {
    buf.clear();
    let read = reader
        .take(MAX_RECORD_BYTES + 1)
        .read_until(b'\n', buf)
        .map_err(|e| format!("failed reading trace line: {e}"))?;
    if read == 0 {
        return Ok(false);
    }
    if read as u64 > MAX_RECORD_BYTES || buf.last() != Some(&b'\n') {
        return Err("trace record exceeded limit or lacked LF terminator".to_string());
    }
    Ok(true)
}

fn find_first_divergence(
    reference_leg: &str,
    reference_sha256: &str,
    reference_path: &Path,
    candidate_leg: &str,
    candidate_sha256: &str,
    candidate_path: &Path,
    frags_equal: bool,
) -> Result<TraceDivergence, String> {
    let mut ref_reader = BufReader::new(
        File::open(reference_path)
            .map_err(|e| format!("cannot open {}: {e}", reference_path.display()))?,
    );
    let mut cand_reader = BufReader::new(
        File::open(candidate_path)
            .map_err(|e| format!("cannot open {}: {e}", candidate_path.display()))?,
    );
    let mut ref_line = Vec::new();
    let mut cand_line = Vec::new();
    let mut record_index = 0u64;

    loop {
        let has_ref = read_bounded_line(&mut ref_reader, &mut ref_line)?;
        let has_cand = read_bounded_line(&mut cand_reader, &mut cand_line)?;
        match (has_ref, has_cand) {
            (false, false) => {
                return Err(format!(
                    "internal error: {candidate_leg} and {reference_leg} have different hashes but identical trace bytes"
                ));
            }
            (true, false) | (false, true) => {
                return Ok(TraceDivergence {
                    reference_leg: reference_leg.to_string(),
                    candidate_leg: candidate_leg.to_string(),
                    reference_sha256: reference_sha256.to_string(),
                    candidate_sha256: candidate_sha256.to_string(),
                    record_index,
                    record_kind: DivergenceKind::Length,
                    tick: None,
                    first_json_path: None,
                    reference_value: Some(if has_ref { "present" } else { "eof" }.to_string()),
                    candidate_value: Some(if has_cand { "present" } else { "eof" }.to_string()),
                    frags_equal,
                });
            }
            (true, true) => {
                if ref_line != cand_line {
                    let ref_val: serde_json::Value = serde_json::from_slice(&ref_line)
                        .map_err(|e| format!("invalid JSON in reference trace: {e}"))?;
                    let cand_val: serde_json::Value = serde_json::from_slice(&cand_line)
                        .map_err(|e| format!("invalid JSON in candidate trace: {e}"))?;
                    let (record_kind, tick) = classify_record(&ref_val, &cand_val);
                    let diff = first_json_diff(&ref_val, &cand_val, String::new());
                    let (first_json_path, reference_value, candidate_value) = match diff {
                        Some((path, r, c)) => (Some(path), Some(r), Some(c)),
                        None => (None, None, None),
                    };
                    return Ok(TraceDivergence {
                        reference_leg: reference_leg.to_string(),
                        candidate_leg: candidate_leg.to_string(),
                        reference_sha256: reference_sha256.to_string(),
                        candidate_sha256: candidate_sha256.to_string(),
                        record_index,
                        record_kind,
                        tick,
                        first_json_path,
                        reference_value,
                        candidate_value,
                        frags_equal,
                    });
                }
                record_index += 1;
            }
        }
    }
}

fn classify_record(
    ref_val: &serde_json::Value,
    cand_val: &serde_json::Value,
) -> (DivergenceKind, Option<u64>) {
    let tag = ref_val
        .get("record")
        .and_then(serde_json::Value::as_str)
        .or_else(|| cand_val.get("record").and_then(serde_json::Value::as_str));
    match tag {
        Some("header") => (DivergenceKind::Header, None),
        Some("tick") => {
            let tick = ref_val
                .get("tick")
                .and_then(serde_json::Value::as_u64)
                .or_else(|| cand_val.get("tick").and_then(serde_json::Value::as_u64));
            (DivergenceKind::Tick, tick)
        }
        Some("scores") => (DivergenceKind::Scores, None),
        _ => (DivergenceKind::Length, None),
    }
}

fn truncate_snippet(value: &serde_json::Value) -> String {
    let text = value.to_string();
    if text.len() <= MAX_VALUE_SNIPPET {
        text
    } else {
        let mut end = MAX_VALUE_SNIPPET;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &text[..end])
    }
}

fn first_json_diff(
    a: &serde_json::Value,
    b: &serde_json::Value,
    prefix: String,
) -> Option<(String, String, String)> {
    if a == b {
        return None;
    }
    match (a, b) {
        (serde_json::Value::Object(ma), serde_json::Value::Object(mb)) => {
            let mut keys: Vec<&str> = ma.keys().chain(mb.keys()).map(String::as_str).collect();
            keys.sort_unstable();
            keys.dedup();
            for key in keys {
                let path = if prefix.is_empty() {
                    key.to_string()
                } else {
                    format!("{prefix}.{key}")
                };
                match (ma.get(key), mb.get(key)) {
                    (Some(va), Some(vb)) => {
                        if let Some(found) = first_json_diff(va, vb, path) {
                            return Some(found);
                        }
                    }
                    (Some(va), None) => {
                        return Some((path, truncate_snippet(va), "<missing>".to_string()));
                    }
                    (None, Some(vb)) => {
                        return Some((path, "<missing>".to_string(), truncate_snippet(vb)));
                    }
                    (None, None) => {}
                }
            }
            None
        }
        (serde_json::Value::Array(aa), serde_json::Value::Array(ab)) => {
            let common = aa.len().min(ab.len());
            for idx in 0..common {
                let path = format!("{prefix}[{idx}]");
                if let Some(found) = first_json_diff(&aa[idx], &ab[idx], path) {
                    return Some(found);
                }
            }
            if aa.len() != ab.len() {
                let path = if prefix.is_empty() {
                    "length".to_string()
                } else {
                    format!("{prefix}.length")
                };
                return Some((path, aa.len().to_string(), ab.len().to_string()));
            }
            None
        }
        _ => {
            let path = if prefix.is_empty() {
                "$".to_string()
            } else {
                prefix
            };
            Some((path, truncate_snippet(a), truncate_snippet(b)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use localexception_server::bench::{check_repeated, run_bench_with_trace};
    use localexception_server::protocol::ServerMessage;
    use localexception_server::sim::MapKind;
    use localexception_server::trace::TraceRecord;
    use std::fs;
    use uuid::Uuid;

    /// Minimal FIPS 180-4 SHA-256 used only in tests to re-seal perturbed
    /// traces so planted negative controls exercise valid, integrity-passing
    /// cross-platform drift without adding any crate dependency.
    fn sha256_hex(data: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let bit_len = (data.len() as u64) * 8;
        let mut padded = data.to_vec();
        padded.push(0x80);
        while (padded.len() % 64) != 56 {
            padded.push(0);
        }
        padded.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in padded.as_chunks::<64>().0 {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[4 * i],
                    chunk[4 * i + 1],
                    chunk[4 * i + 2],
                    chunk[4 * i + 3],
                ]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = hh
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);
                hh = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
                *slot = slot.wrapping_add(delta);
            }
        }
        h.iter().map(|word| format!("{word:08x}")).collect()
    }

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "localexception-trace-compare-{label}-{}",
            Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_bench(ticks: u64, seed: u64) -> (BenchReport, Vec<u8>) {
        let mut trace = Vec::new();
        let report =
            run_bench_with_trace(4, ticks, MapKind::ArenaDuel, seed, Some(&mut trace)).unwrap();
        let checked = check_repeated(report).unwrap();
        assert_eq!(checked.deterministic, Some(true));
        (checked, trace)
    }

    fn write_leg(
        root: &Path,
        dir_name: &str,
        meta: Option<&LegMetadata>,
        report: &BenchReport,
        trace: &[u8],
        m19_json: Option<&str>,
    ) {
        let leg_dir = root.join(dir_name);
        fs::create_dir_all(&leg_dir).unwrap();
        fs::write(
            leg_dir.join("bench.json"),
            serde_json::to_string_pretty(report).unwrap(),
        )
        .unwrap();
        fs::write(leg_dir.join("trace.ndjson"), trace).unwrap();
        if let Some(meta) = meta {
            fs::write(
                leg_dir.join("meta.json"),
                serde_json::to_string_pretty(meta).unwrap(),
            )
            .unwrap();
        }
        if let Some(m19) = m19_json {
            fs::write(leg_dir.join("m19-departure.json"), m19).unwrap();
        }
    }

    fn reseal_trace(lines: &[String], ticks: u64) -> (Vec<u8>, String) {
        let mut body = Vec::new();
        for line in lines {
            body.extend_from_slice(line.as_bytes());
            body.push(b'\n');
        }
        let sha256 = sha256_hex(&body);
        let footer = serde_json::to_string(&TraceRecord::Complete {
            ticks,
            sha256: sha256.clone(),
        })
        .unwrap();
        body.extend_from_slice(footer.as_bytes());
        body.push(b'\n');
        (body, sha256)
    }

    fn m19_json(outcome: &str, final_attempt: u32, seconds: f64, last_phase: &str) -> String {
        format!(
            r#"{{
  "schema": 3,
  "scenario": "m19_departure",
  "trials": [
    {{
      "seed": 49,
      "profile": "deliberate",
      "difficulty": "assisted",
      "outcome": "{outcome}",
      "deaths": 3,
      "continues_spent": 3,
      "seconds": {seconds},
      "first_contact_seconds": 12.5,
      "first_contact_distance": 18.0,
      "shots": 120,
      "hits": 64,
      "kills": 9,
      "damage_received": 250,
      "resolved_damage_outside_view": 0,
      "hits_received": [],
      "hits_omitted": 0,
      "reloads": 8,
      "longest_no_progress_seconds": 4.2,
      "checkpoint_seconds": [110.0, 240.0],
      "longest_checkpoint_gap_seconds": 110.0,
      "last_phase": "{last_phase}",
      "last_feet": [1.0, 0.0, 2.0],
      "hp": 85,
      "bullets": 14,
      "weapons": ["flechette"],
      "final_attempt": {final_attempt},
      "teaching": null,
      "market": null
    }}
  ]
}}"#
        )
    }

    #[test]
    fn matching_legs_pass_verification_and_report_no_go() {
        let root = temp_root("matching");
        let (report, trace) = sample_bench(25, 42);
        // Cross-check the test SHA-256 helper against server's real digest.
        let body_lines: Vec<String> = String::from_utf8(trace.clone())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let (resealed, resealed_sha) = reseal_trace(&body_lines[..body_lines.len() - 1], 25);
        assert_eq!(resealed_sha, report.trace_sha256);
        assert_eq!(resealed, trace);

        let m19 = m19_json("departed", 4, 391.6, "departed");
        let mut mac_report = report.clone();
        mac_report.environment.os = "macos".to_string();
        mac_report.environment.arch = "aarch64".to_string();
        let mut win_report = report.clone();
        win_report.environment.os = "windows".to_string();

        write_leg(
            &root,
            "trace-leg-ubuntu-24.04",
            Some(&LegMetadata {
                leg: Some("ubuntu-24.04".into()),
                runner: Some("ubuntu-24.04".into()),
                libc: Some("ldd (Ubuntu GLIBC 2.39) 2.39".into()),
                commit: Some("abc1234".into()),
            }),
            &report,
            &trace,
            Some(&m19),
        );
        write_leg(
            &root,
            "trace-leg-linux-newer-glibc",
            Some(&LegMetadata {
                leg: Some("linux-newer-glibc".into()),
                runner: Some("archlinux:latest".into()),
                libc: Some("ldd (GNU libc) 2.44".into()),
                commit: Some("abc1234".into()),
            }),
            &report,
            &trace,
            Some(&m19),
        );
        write_leg(
            &root,
            "trace-leg-windows-2025",
            None,
            &win_report,
            &trace,
            None,
        );
        write_leg(&root, "trace-leg-macos-26", None, &mac_report, &trace, None);

        let cmp = compare_dir(&root).unwrap();
        assert_eq!(cmp.reference_leg, "ubuntu-24.04");
        assert_eq!(cmp.legs.len(), 4);
        assert!(cmp.bench_hashes_agree);
        assert!(cmp.divergences.is_empty());
        assert_eq!(cmp.m19_deliberate_assisted_agrees, Some(true));
        assert!(cmp.m19_divergences.is_empty());
        assert_eq!(cmp.recommendation, Recommendation::NoGoRecordObservation);
        assert!(check_agreement(&cmp).is_empty());

        let text = table(&cmp);
        assert!(text.contains("ubuntu-24.04"));
        assert!(text.contains("no_go_record_observation"));
        let md = markdown_summary(&cmp);
        assert!(md.contains("Cross-system seeded trace comparison (#698)"));
        assert!(md.contains("`no_go_record_observation`"));
        assert!(!md.contains("First bench trace divergence"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn planted_single_tick_drift_is_pinpointed_and_triggers_go_and_assert_failure() {
        let root = temp_root("single-tick-drift");
        let (report, trace) = sample_bench(25, 42);
        let mut lines: Vec<String> = String::from_utf8(trace.clone())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        // Line index 0 is Header, line index 12 is Tick 12.
        let mut tick12: TraceRecord = serde_json::from_str(&lines[12]).unwrap();
        if let TraceRecord::Tick {
            tick, broadcast, ..
        } = &mut tick12
        {
            assert_eq!(*tick, 12);
            for msg in broadcast {
                if let ServerMessage::Snapshot(snapshot) = msg {
                    // Snapshot coordinates quantize to millimetres (wave 16), so a 1 cm
                    // perturbation represents a real wire-visible single-tick drift.
                    snapshot.players[0].x += 0.01;
                }
            }
        } else {
            panic!("expected tick 12");
        }
        lines[12] = serde_json::to_string(&tick12).unwrap();
        let (drifted_trace, drifted_sha) = reseal_trace(&lines[..lines.len() - 1], 25);
        assert_ne!(drifted_sha, report.trace_sha256);

        let mut drifted_report = report.clone();
        drifted_report.trace_sha256 = drifted_sha;
        drifted_report.environment.os = "macos".to_string();
        drifted_report.environment.arch = "aarch64".to_string();

        write_leg(
            &root,
            "ubuntu-24.04",
            Some(&LegMetadata {
                leg: Some("ubuntu-24.04".into()),
                libc: Some("glibc 2.39".into()),
                ..LegMetadata::default()
            }),
            &report,
            &trace,
            None,
        );
        write_leg(
            &root,
            "macos-26",
            Some(&LegMetadata {
                leg: Some("macos-26".into()),
                libc: Some("libSystem".into()),
                ..LegMetadata::default()
            }),
            &drifted_report,
            &drifted_trace,
            None,
        );

        let cmp = compare_dir(&root).unwrap();
        assert!(!cmp.bench_hashes_agree);
        assert_eq!(cmp.recommendation, Recommendation::GoSharedMathModule);
        assert_eq!(cmp.divergences.len(), 1);
        let div = &cmp.divergences[0];
        assert_eq!(div.candidate_leg, "macos-26");
        assert_eq!(div.record_index, 12);
        assert_eq!(div.record_kind, DivergenceKind::Tick);
        assert_eq!(div.tick, Some(12));
        assert!(
            div.first_json_path
                .as_deref()
                .unwrap()
                .ends_with(".players[0].x"),
            "unexpected path: {:?}",
            div.first_json_path
        );
        assert!(div.frags_equal);

        let complaints = check_agreement(&cmp);
        assert_eq!(complaints.len(), 1);
        assert!(complaints[0].contains("macos-26"));
        assert!(complaints[0].contains("tick 12"));

        let text = table(&cmp);
        assert!(text.contains("DIVERGED"));
        assert!(text.contains("tick=12"));
        let md = markdown_summary(&cmp);
        assert!(md.contains("First bench trace divergence"));
        assert!(md.contains("`go_shared_math_module`"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn planted_score_divergence_and_m19_glibc_split_are_caught() {
        let root = temp_root("scores-and-m19");
        let (report, trace) = sample_bench(15, 42);
        let mut lines: Vec<String> = String::from_utf8(trace.clone())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let score_idx = lines.len() - 2;
        let mut new_frags = report.frags.clone();
        new_frags[0].1 += 1;
        lines[score_idx] = serde_json::to_string(&TraceRecord::Scores {
            frags: new_frags.clone(),
        })
        .unwrap();
        let (score_trace, score_sha) = reseal_trace(&lines[..lines.len() - 1], 15);
        let mut score_report = report.clone();
        score_report.trace_sha256 = score_sha;
        score_report.frags = new_frags;

        // Reproduce #698's documented seed 49 split: ubuntu-24.04 hits 400s timeout
        // while newer glibc departs on attempt 4 at 391.6s.
        let m19_ubuntu = m19_json("timeout", 4, 400.0, "in_progress");
        let m19_newer = m19_json("departed", 4, 391.6, "departed");

        write_leg(
            &root,
            "ubuntu-24.04",
            None,
            &report,
            &trace,
            Some(&m19_ubuntu),
        );
        write_leg(
            &root,
            "linux-newer-glibc",
            None,
            &report,
            &trace,
            Some(&m19_newer),
        );
        write_leg(
            &root,
            "windows-2025",
            None,
            &score_report,
            &score_trace,
            None,
        );

        let cmp = compare_dir(&root).unwrap();
        assert!(!cmp.bench_hashes_agree);
        assert_eq!(cmp.divergences.len(), 1);
        assert_eq!(cmp.divergences[0].record_kind, DivergenceKind::Scores);
        assert!(!cmp.divergences[0].frags_equal);
        assert_eq!(cmp.m19_deliberate_assisted_agrees, Some(false));
        assert_eq!(cmp.m19_divergences.len(), 1);
        assert_eq!(cmp.recommendation, Recommendation::GoSharedMathModule);

        let complaints = check_agreement(&cmp);
        assert_eq!(complaints.len(), 2);
        assert!(complaints.iter().any(|c| c.contains("scores")));
        assert!(complaints.iter().any(|c| c.contains("m19-departure")));
        let md = markdown_summary(&cmp);
        assert!(md.contains("M19 departure divergence"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn corrupt_tampered_and_mismatched_legs_fail_closed() {
        let (report, trace) = sample_bench(10, 42);

        // 1. Empty directory fails.
        let empty = temp_root("empty");
        assert!(compare_dir(&empty)
            .unwrap_err()
            .contains("no leg directories"));
        fs::remove_dir_all(empty).unwrap();

        // 2. Single leg reports incomplete_legs and fails --assert.
        let single = temp_root("single");
        write_leg(&single, "ubuntu-24.04", None, &report, &trace, None);
        let single_cmp = compare_dir(&single).unwrap();
        assert_eq!(single_cmp.recommendation, Recommendation::IncompleteLegs);
        assert!(check_agreement(&single_cmp)[0].contains("at least two legs"));
        fs::remove_dir_all(single).unwrap();

        // 3. Tampered trace (1 flipped byte without updating SHA-256) fails closed.
        let tampered = temp_root("tampered");
        let mut bad_trace = trace.clone();
        bad_trace[2] = b'X';
        write_leg(&tampered, "ubuntu-24.04", None, &report, &bad_trace, None);
        assert!(compare_dir(&tampered)
            .unwrap_err()
            .contains("trace verification failed"));
        fs::remove_dir_all(tampered).unwrap();

        // 4. bench.json hash disagreeing with trace.ndjson fails closed.
        let mismatch_sha = temp_root("mismatch-sha");
        let mut bad_report = report.clone();
        bad_report.trace_sha256 = "0".repeat(64);
        write_leg(
            &mismatch_sha,
            "ubuntu-24.04",
            None,
            &bad_report,
            &trace,
            None,
        );
        assert!(compare_dir(&mismatch_sha)
            .unwrap_err()
            .contains("disagrees with trace.ndjson"));
        fs::remove_dir_all(mismatch_sha).unwrap();

        // 5. Non-deterministic local leg (deterministic != Some(true)) fails closed.
        let nondet = temp_root("nondet");
        let mut nondet_report = report.clone();
        nondet_report.deterministic = Some(false);
        write_leg(&nondet, "ubuntu-24.04", None, &nondet_report, &trace, None);
        assert!(compare_dir(&nondet)
            .unwrap_err()
            .contains("did not pass local --bench-check"));
        fs::remove_dir_all(nondet).unwrap();

        // 6. Incompatible seeds across legs fail closed.
        let bad_seed = temp_root("bad-seed");
        let (other_report, other_trace) = sample_bench(10, 99);
        write_leg(&bad_seed, "ubuntu-24.04", None, &report, &trace, None);
        write_leg(
            &bad_seed,
            "macos-26",
            None,
            &other_report,
            &other_trace,
            None,
        );
        assert!(compare_dir(&bad_seed)
            .unwrap_err()
            .contains("incompatible benchmark config"));
        fs::remove_dir_all(bad_seed).unwrap();

        // 7. Duplicate leg label fails closed.
        let dup = temp_root("dup");
        let meta = LegMetadata {
            leg: Some("ubuntu-24.04".into()),
            ..LegMetadata::default()
        };
        write_leg(&dup, "dir-a", Some(&meta), &report, &trace, None);
        write_leg(&dup, "dir-b", Some(&meta), &report, &trace, None);
        assert!(compare_dir(&dup)
            .unwrap_err()
            .contains("duplicate leg name"));
        fs::remove_dir_all(dup).unwrap();
    }

    #[test]
    fn json_diff_handles_missing_keys_array_lengths_and_long_snippets() {
        let a = serde_json::json!({"a": [1, 2], "b": "x".repeat(200), "only_a": 1});
        let b = serde_json::json!({"a": [1, 2, 3], "b": "x".repeat(200), "only_a": 1});
        let (path, va, vb) = first_json_diff(&a, &b, String::new()).unwrap();
        assert_eq!(path, "a.length");
        assert_eq!(va, "2");
        assert_eq!(vb, "3");

        let c = serde_json::json!({"a": [1, 2], "only_b": "z"});
        let (path, va, vb) = first_json_diff(&a, &c, String::new()).unwrap();
        assert_eq!(path, "b");
        assert!(va.ends_with("..."));
        assert_eq!(vb, "<missing>");

        let d = serde_json::json!({"only_a": 1});
        let e = serde_json::json!({"only_a": 1, "only_b": 2});
        let (path, va, vb) = first_json_diff(&d, &e, String::new()).unwrap();
        assert_eq!(path, "only_b");
        assert_eq!(va, "<missing>");
        assert_eq!(vb, "2");
    }

    #[test]
    fn bad_m19_and_mismatched_bench_fields_fail_closed() {
        let (report, trace) = sample_bench(6, 42);

        // Wrong scenario in m19-departure.json fails closed.
        let wrong_scenario = temp_root("wrong-scenario");
        write_leg(
            &wrong_scenario,
            "ubuntu-24.04",
            None,
            &report,
            &trace,
            Some(r#"{"schema":3,"scenario":"recall_notice","trials":[]}"#),
        );
        assert!(compare_dir(&wrong_scenario)
            .unwrap_err()
            .contains("expected \"m19_departure\""));
        fs::remove_dir_all(wrong_scenario).unwrap();

        // Missing deliberate/Assisted trial fails closed.
        let missing_trial = temp_root("missing-trial");
        write_leg(
            &missing_trial,
            "ubuntu-24.04",
            None,
            &report,
            &trace,
            Some(r#"{"schema":3,"scenario":"m19_departure","trials":[]}"#),
        );
        assert!(compare_dir(&missing_trial)
            .unwrap_err()
            .contains("missing deliberate/Assisted"));
        fs::remove_dir_all(missing_trial).unwrap();

        // bench.json frags disagreeing with trace.ndjson fails closed.
        let bad_frags = temp_root("bad-frags");
        let mut altered = report.clone();
        altered.frags.push(("Forged".into(), 99));
        write_leg(&bad_frags, "ubuntu-24.04", None, &altered, &trace, None);
        assert!(compare_dir(&bad_frags)
            .unwrap_err()
            .contains("frags disagree"));
        fs::remove_dir_all(bad_frags).unwrap();

        // bench.json config disagreeing with trace.ndjson fails closed.
        let bad_cfg = temp_root("bad-cfg");
        let mut altered_cfg = report.clone();
        altered_cfg.config.seed = 999;
        write_leg(&bad_cfg, "ubuntu-24.04", None, &altered_cfg, &trace, None);
        assert!(compare_dir(&bad_cfg)
            .unwrap_err()
            .contains("config disagrees"));
        fs::remove_dir_all(bad_cfg).unwrap();

        // Single M19 leg beside another bench-only leg reports m19 agreement as None.
        let one_m19 = temp_root("one-m19");
        let m19 = m19_json("departed", 4, 391.6, "departed");
        write_leg(&one_m19, "ubuntu-24.04", None, &report, &trace, Some(&m19));
        write_leg(&one_m19, "windows-2025", None, &report, &trace, None);
        let cmp = compare_dir(&one_m19).unwrap();
        assert_eq!(cmp.m19_reference_leg.as_deref(), Some("ubuntu-24.04"));
        assert_eq!(cmp.m19_deliberate_assisted_agrees, None);
        assert_eq!(cmp.recommendation, Recommendation::NoGoRecordObservation);
        fs::remove_dir_all(one_m19).unwrap();

        // classify_record covers header and unknown tags cleanly.
        assert_eq!(
            classify_record(
                &serde_json::json!({"record": "header"}),
                &serde_json::json!({"record": "header"})
            ),
            (DivergenceKind::Header, None)
        );
        assert_eq!(
            classify_record(
                &serde_json::json!({"record": "other"}),
                &serde_json::json!({"record": "other"})
            ),
            (DivergenceKind::Length, None)
        );
    }
}
