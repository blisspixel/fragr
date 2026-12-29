//! A seed is the independent unit. Lives in one match share routes and opponents.
use super::{wilson_upper_95, ScenarioReport, MAP_SPAWN_DEATH_SHARE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnMatch {
    pub seed: u64,
    pub deaths: u64,
    pub spawns: u64,
    pub unresolved: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpawnVerdict {
    ObservedMiss,
    #[default]
    InsufficientEvidence,
    SupportedUnderTarget,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpawnEvidence {
    pub verdict: SpawnVerdict,
    /// Confirmed deaths per start, the smallest possible final share.
    pub observed: Option<f64>,
    pub unresolved: u64,
    /// Both upper bounds count every unresolved window as an early death.
    pub worst_case: Option<f64>,
    pub wilson_upper_95: Option<f64>,
    pub independent_seed_upper_95: Option<f64>,
    pub distinct_seeds: Option<usize>,
    pub blocks: Vec<SpawnMatch>,
}

impl SpawnEvidence {
    pub fn assess(
        deaths: u64,
        spawns: u64,
        unresolved: u64,
        matches: u32,
        blocks: Vec<SpawnMatch>,
    ) -> Self {
        let observed = (spawns > 0 && deaths <= spawns).then_some(deaths as f64 / spawns as f64);
        let worst_deaths = deaths
            .checked_add(unresolved)
            .filter(|&n| spawns > 0 && n <= spawns);
        let worst_case = worst_deaths.map(|n| n as f64 / spawns as f64);
        let wilson = worst_deaths.map(|n| wilson_upper_95(n, spawns));
        let seeds = blocks.iter().map(|b| b.seed).collect::<BTreeSet<_>>().len();
        // Hosts do not record seeds. Replays or incomplete attribution can
        // describe an observed miss but cannot establish independent coverage.
        let complete = seeds == matches as usize
            && seeds == blocks.len()
            && blocks.iter().all(|b| {
                b.spawns > 0 && b.deaths <= b.spawns && b.unresolved <= b.spawns - b.deaths
            })
            && blocks
                .iter()
                .map(|b| u128::from(b.unresolved))
                .sum::<u128>()
                == u128::from(unresolved)
            && blocks.iter().map(|b| u128::from(b.spawns)).sum::<u128>() == u128::from(spawns)
            && blocks.iter().map(|b| u128::from(b.deaths)).sum::<u128>() == u128::from(deaths);
        let largest = blocks.iter().map(|b| b.spawns).max().unwrap_or_default();
        let upper = worst_case
            .filter(|_| complete)
            .map(|rate| seed_upper(rate, largest as f64 / spawns as f64));
        let verdict = if observed.is_some_and(|p| p >= MAP_SPAWN_DEATH_SHARE) {
            SpawnVerdict::ObservedMiss
        } else if upper.is_some_and(|p| p < MAP_SPAWN_DEATH_SHARE)
            && wilson.is_some_and(|p| p < MAP_SPAWN_DEATH_SHARE)
        {
            SpawnVerdict::SupportedUnderTarget
        } else {
            SpawnVerdict::InsufficientEvidence
        };
        Self {
            verdict,
            observed,
            unresolved,
            worst_case,
            wilson_upper_95: wilson,
            independent_seed_upper_95: upper,
            distinct_seeds: (!blocks.is_empty()).then_some(seeds),
            blocks,
        }
    }
}

// Conditional on fixed exposure weights w, each seed fraction is in [0,1].
// Convexity bounds the MGF of (w/max_w)*X by the Bernoulli MGF raised to
// w/max_w (first apply log-MGF convexity in the exponent, then the chord
// bound in X). Jensen across seeds gives the Chernoff exponent KL/max_w.
// Invert its lower tail, keeping the conservative end of the bracket.
fn seed_upper(rate: f64, max_weight: f64) -> f64 {
    let threshold = 20.0_f64.ln() * max_weight;
    if rate == 0.0 {
        return -(-threshold).exp_m1();
    }
    let (mut low, mut high) = (rate, 1.0);
    for _ in 0..64 {
        let p = (low + high) * 0.5;
        if p == low || p == high {
            break;
        }
        let divergence = rate * (rate / p).ln() + (1.0 - rate) * ((1.0 - rate) / (1.0 - p)).ln();
        if divergence < threshold {
            low = p;
        } else {
            high = p;
        }
    }
    high
}

impl ScenarioReport {
    pub fn spawn_finding(&self) -> String {
        let evidence = &self.spawn_evidence;
        let verdict = match evidence.verdict {
            SpawnVerdict::ObservedMiss => "observed miss",
            SpawnVerdict::SupportedUnderTarget => "supported under target",
            SpawnVerdict::InsufficientEvidence => "insufficient evidence",
        };
        let pct = |p: Option<f64>| {
            p.map_or_else(|| "unavailable".into(), |v| format!("{:.4}%", v * 100.0))
        };
        let rate = if self.spawns == 0 {
            "unmeasured".into()
        } else {
            pct(evidence.observed)
        };
        let seeds = evidence
            .distinct_seeds
            .map_or_else(|| "unknown".into(), |n| n.to_string());
        format!(
            "{}: {verdict}, {}/{} spawns die within 3 s (best case {rate}), {} unresolved, \
             worst case {}, target <2%, {} matches, {seeds} distinct seeds, \
             worst-case pooled Wilson 95% upper {}, independent seed KL 95% upper {}",
            self.scenario,
            self.spawn_deaths,
            self.spawns,
            evidence.unresolved,
            pct(evidence.worst_case),
            self.matches,
            pct(evidence.wilson_upper_95),
            pct(evidence.independent_seed_upper_95)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SpawnVerdict::*;

    fn sample(count: u32, deaths: u64, size: u64) -> SpawnEvidence {
        let blocks = (0..u64::from(count))
            .map(|seed| SpawnMatch {
                seed,
                deaths: u64::from(seed < deaths),
                spawns: size,
                unresolved: 0,
            })
            .collect();
        SpawnEvidence::assess(deaths, u64::from(count) * size, 0, count, blocks)
    }

    #[test]
    fn wilson_is_only_an_arithmetic_check() {
        assert!(wilson_upper_95(0, 188) >= 0.02);
        assert!(wilson_upper_95(0, 189) < 0.02);
        let empty = sample(1, 0, 0);
        assert_eq!(empty.verdict, InsufficientEvidence);
        assert_eq!(empty.observed, None);
        assert_eq!(empty.independent_seed_upper_95, None);
        assert!(ScenarioReport::default()
            .spawn_finding()
            .contains("unmeasured"));
        assert_eq!(sample(1, 0, 20).verdict, InsufficientEvidence);
        assert_eq!(sample(10, 2, 20).verdict, InsufficientEvidence);
        assert_eq!(sample(10, 4, 20).verdict, ObservedMiss);
        assert_eq!(sample(1, 1, 1).independent_seed_upper_95, Some(1.0));
    }

    #[test]
    fn a_single_unresolved_window_can_change_support_without_becoming_a_death() {
        let mut blocks = sample(149, 0, 20).blocks;
        blocks[0].unresolved = 1;
        let evidence = SpawnEvidence::assess(0, 2980, 1, 149, blocks);
        let worst = sample(149, 1, 20);
        assert_eq!(evidence.observed, Some(0.0));
        assert_eq!(evidence.worst_case, worst.observed);
        assert_eq!(evidence.wilson_upper_95, worst.wilson_upper_95);
        assert_eq!(
            evidence.independent_seed_upper_95,
            worst.independent_seed_upper_95
        );
        assert_eq!(evidence.verdict, InsufficientEvidence);
        let row = ScenarioReport {
            spawns: 2980,
            matches: 149,
            spawn_evidence: evidence,
            ..Default::default()
        };
        let finding = row.spawn_finding();
        assert!(finding.contains("0/2980 spawns die within 3 s"));
        assert!(finding.contains("1 unresolved, worst case 0.0336%"));

        // More independent seeds can support the target even in the worst case.
        let mut blocks = sample(400, 0, 20).blocks;
        blocks[0].unresolved = 1;
        assert_eq!(
            SpawnEvidence::assess(0, 8000, 1, 400, blocks).verdict,
            SupportedUnderTarget
        );
    }

    #[test]
    fn incomplete_lives_only_count_as_deaths_for_the_upper_bounds() {
        let mut blocks = sample(200, 0, 1).blocks;
        for block in &mut blocks {
            block.unresolved = 1;
        }
        let unresolved = SpawnEvidence::assess(0, 200, 200, 200, blocks);
        assert_eq!(unresolved.worst_case, Some(1.0));
        assert_eq!(unresolved.independent_seed_upper_95, Some(1.0));
        assert_eq!(unresolved.verdict, InsufficientEvidence);
        let mut blocks = sample(200, 4, 1).blocks;
        blocks[4].unresolved = 1;
        assert_eq!(
            SpawnEvidence::assess(4, 200, 1, 200, blocks).verdict,
            ObservedMiss
        );
    }

    #[test]
    fn inconsistent_window_counts_cannot_support_a_pass() {
        let mut blocks = sample(400, 1, 5).blocks;
        blocks[0].unresolved = 5; // Already has one death in five starts.
        let invalid = SpawnEvidence::assess(1, 2000, 5, 400, blocks);
        assert_eq!(invalid.independent_seed_upper_95, None);
        assert_eq!(invalid.verdict, InsufficientEvidence);
        let missing = SpawnEvidence::assess(0, 2000, 1, 400, sample(400, 0, 5).blocks);
        assert_eq!(missing.independent_seed_upper_95, None);
        assert_eq!(missing.verdict, InsufficientEvidence);
        let overflow = SpawnEvidence::assess(1, u64::MAX, u64::MAX, 0, vec![]);
        assert_eq!(overflow.worst_case, None);
        assert_eq!(overflow.wilson_upper_95, None);
        assert_eq!(overflow.verdict, InsufficientEvidence);
    }

    #[test]
    fn require_independent_blocks_and_account_for_unequal_exposure() {
        let replay = SpawnMatch {
            seed: 42,
            deaths: 0,
            spawns: 20,
            unresolved: 0,
        };
        let evidence = SpawnEvidence::assess(0, 4000, 0, 200, vec![replay; 200]);
        assert_eq!(evidence.distinct_seeds, Some(1));
        assert_eq!(evidence.independent_seed_upper_95, None);
        assert_eq!(evidence.verdict, InsufficientEvidence);
        assert_eq!(sample(1, 0, 4000).verdict, InsufficientEvidence);
        assert_eq!(sample(148, 0, 20).verdict, InsufficientEvidence);
        assert_eq!(sample(149, 0, 20).verdict, SupportedUnderTarget);
        assert_eq!(sample(400, 1, 20).verdict, SupportedUnderTarget);
        let mut uneven = sample(200, 0, 1).blocks;
        uneven[0].spawns = 1000;
        assert_eq!(
            SpawnEvidence::assess(0, 1199, 0, 200, uneven).verdict,
            InsufficientEvidence
        );
        assert_eq!(
            SpawnEvidence::assess(0, 5000, 0, 250, vec![]).verdict,
            InsufficientEvidence
        );
    }
}
