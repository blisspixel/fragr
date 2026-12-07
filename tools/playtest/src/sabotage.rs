//! Seeded bots-only Sabotage survey: whole matches of rule bots on the
//! authoritative session, no sockets, as fast as the machine runs them. It
//! measures whether the round loop works for both sides (plants, defuses,
//! detonations, eliminations and clock wins) and whether any round sticks.
//! A survey is objective-loop evidence, never a human fun verdict.
use localexception_server::protocol::{
    GameEvent, GameMode, SabotageEventKind, SabotageFormat, SabotageReason, ServerMessage, SiteId,
    Team,
};
use localexception_server::rules::{RuleSet, SabotageConfig};
use localexception_server::session::GameSession;
use localexception_server::sim::{MapKind, MatchConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What to survey.
#[derive(Debug, Clone)]
pub struct SurveyConfig {
    /// A map with a Sabotage layout: Sector 9 or Low Water.
    pub map: MapKind,
    pub seeds: Vec<u64>,
    /// Rule bots in the match; they split evenly between the sides.
    pub bots: usize,
    pub format: SabotageFormat,
    /// The desktop five versus five profile (`--sabotage-five-v-five` on the
    /// server): ten seats and every life starts on the Pistol.
    pub five_vs_five: bool,
    /// Hard stop per match, in ticks, so a stuck match fails rather than hangs.
    pub max_ticks: u64,
}

impl Default for SurveyConfig {
    fn default() -> Self {
        Self {
            seeds: (40..56).collect(),
            map: MapKind::Sector9,
            bots: 8,
            format: SabotageFormat::Short,
            five_vs_five: false,
            max_ticks: 20 * 60 * 40,
        }
    }
}

/// One decided round.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoundRecord {
    pub seed: u64,
    pub round: u32,
    pub winner: Option<Team>,
    pub reason: SabotageReason,
    /// The round's length from the bell, seconds.
    pub seconds: f64,
    pub planted: bool,
    pub frags: u32,
    /// The site the attack went for, "a" or "b".
    pub site: String,
}

/// One match per seed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MatchRecord {
    pub seed: u64,
    pub rounds: u32,
    pub finished: bool,
    /// The uniform that won, absent for a draw or an unfinished match.
    pub winner: Option<Team>,
    pub seconds: f64,
    /// One group of fighters (followed across the side swap) stood 0 to 3.
    pub fell_behind_0_3: bool,
    /// That group went on to win the match.
    pub came_back: bool,
    /// One group stood three rounds behind at any score.
    pub fell_behind_3: bool,
    /// The first group three behind went on to win the match.
    pub came_back_3: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SurveyReport {
    pub matches: Vec<MatchRecord>,
    pub rounds: Vec<RoundRecord>,
    pub plants_started: u32,
    pub plants: u32,
    pub plants_interrupted: u32,
    pub defuses_started: u32,
    pub defuses: u32,
    pub detonations: u32,
    pub charge_drops: u32,
    pub charge_pickups: u32,
    pub swaps: u32,
    /// Round wins by side and by reason, as "side:reason".
    pub wins: BTreeMap<String, u32>,
    /// Deaths by the victim's side and the callout where they fell, as "side:callout".
    pub deaths: BTreeMap<String, u32>,
    /// Charge drops by the callout where the charge fell.
    pub drop_callouts: BTreeMap<String, u32>,
    /// Deaths by side on a 10 metre grid, as "side:x,z" of the cell's centre.
    pub death_grid: BTreeMap<String, u32>,
    /// The first death of each round by the site the attack went for, the
    /// victim's side and the 10 metre cell, as "site:side:x,z": who opens a
    /// round where, at each site.
    #[serde(default)]
    pub first_deaths_by_site: BTreeMap<String, u32>,
    /// Fighters without a usable gun when weapons went live, by side.
    pub unarmed_at_live: BTreeMap<String, u32>,
    /// Plants, detonations and defuses by site, as "a" or "b", so the two
    /// sites can be compared.
    pub plants_by_site: BTreeMap<String, u32>,
    pub detonations_by_site: BTreeMap<String, u32>,
    pub defuses_by_site: BTreeMap<String, u32>,
    pub attacker_round_share: f64,
    /// The attack's round share by the site it went for, "a" or "b".
    pub attacker_share_by_site: BTreeMap<String, f64>,
    /// Completed matches where one group of fighters stood 0 to 3, and how many of
    /// those that group still won.
    pub comeback_chances: u32,
    pub comebacks: u32,
    pub comeback_rate: Option<f64>,
    /// The same for a three-round deficit at any score.
    pub deficit3_chances: u32,
    pub deficit3_comebacks: u32,
    pub deficit3_rate: Option<f64>,
    pub mean_round_seconds: f64,
    pub longest_round_seconds: f64,
    /// Per-match simulation time limit in seconds.
    #[serde(default)]
    pub max_seconds: f64,
    /// Matches that hit `max_ticks` without finishing.
    #[serde(default)]
    pub time_capped_matches: u32,
    /// Unfinished matches where a group stood three rounds behind at any score.
    #[serde(default)]
    pub time_capped_deficit3: u32,
    /// Rounds played targeting each site, as "a" or "b".
    #[serde(default)]
    pub rounds_by_site: BTreeMap<String, u32>,
}

fn reason_id(reason: SabotageReason) -> &'static str {
    reason.id()
}

fn site_id(site: Option<SiteId>) -> String {
    site.map_or("unknown", |site| match site {
        SiteId::A => "a",
        SiteId::B => "b",
    })
    .to_string()
}

/// Run every seed and fold the facts into one report.
pub fn run_survey(config: &SurveyConfig) -> SurveyReport {
    let mut report = SurveyReport {
        max_seconds: config.max_ticks as f64 / 20.0,
        ..SurveyReport::default()
    };
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let mut parts: Vec<Option<SurveyReport>> = vec![None; config.seeds.len()];
    for (chunk, slots) in config.seeds.chunks(workers).zip(parts.chunks_mut(workers)) {
        std::thread::scope(|scope| {
            for (&seed, slot) in chunk.iter().zip(slots.iter_mut()) {
                scope.spawn(move || {
                    let mut single = SurveyReport::default();
                    survey_seed(config, seed, &mut single);
                    *slot = Some(single);
                });
            }
        });
    }
    for part in parts.into_iter().flatten() {
        report.merge_seed(part);
    }
    let attacker = report
        .rounds
        .iter()
        .filter(|r| r.winner == Some(Team::Coalition))
        .count();
    let total = report.rounds.len().max(1);
    report.attacker_round_share = attacker as f64 / total as f64;
    for site in ["a", "b"] {
        let played: Vec<&RoundRecord> = report.rounds.iter().filter(|r| r.site == site).collect();
        if !played.is_empty() {
            report
                .rounds_by_site
                .insert(site.to_string(), played.len() as u32);
            let won = played
                .iter()
                .filter(|r| r.winner == Some(Team::Coalition))
                .count();
            report
                .attacker_share_by_site
                .insert(site.to_string(), won as f64 / played.len() as f64);
        }
    }
    report.time_capped_matches = report.matches.iter().filter(|m| !m.finished).count() as u32;
    report.time_capped_deficit3 = report
        .matches
        .iter()
        .filter(|m| !m.finished && m.fell_behind_3)
        .count() as u32;
    report.finish_comeback_counts();
    report.mean_round_seconds = report.rounds.iter().map(|r| r.seconds).sum::<f64>() / total as f64;
    report.longest_round_seconds = report.rounds.iter().map(|r| r.seconds).fold(0.0, f64::max);
    report
}

impl SurveyReport {
    fn merge_seed(&mut self, other: SurveyReport) {
        let add_map = |dst: &mut BTreeMap<String, u32>, src: BTreeMap<String, u32>| {
            for (k, v) in src {
                *dst.entry(k).or_default() += v;
            }
        };
        self.matches.extend(other.matches);
        self.rounds.extend(other.rounds);
        self.plants_started += other.plants_started;
        self.plants += other.plants;
        self.plants_interrupted += other.plants_interrupted;
        self.defuses_started += other.defuses_started;
        self.defuses += other.defuses;
        self.detonations += other.detonations;
        self.charge_drops += other.charge_drops;
        self.charge_pickups += other.charge_pickups;
        self.swaps += other.swaps;
        add_map(&mut self.wins, other.wins);
        add_map(&mut self.deaths, other.deaths);
        add_map(&mut self.drop_callouts, other.drop_callouts);
        add_map(&mut self.death_grid, other.death_grid);
        add_map(&mut self.first_deaths_by_site, other.first_deaths_by_site);
        add_map(&mut self.unarmed_at_live, other.unarmed_at_live);
        add_map(&mut self.plants_by_site, other.plants_by_site);
        add_map(&mut self.detonations_by_site, other.detonations_by_site);
        add_map(&mut self.defuses_by_site, other.defuses_by_site);
    }
    fn finish_comeback_counts(&mut self) {
        let completed = self.matches.iter().filter(|record| record.finished);
        let chances = |opening_only: bool| {
            let mut count = 0;
            let mut wins = 0;
            for record in completed.clone() {
                let (trailed, won) = if opening_only {
                    (record.fell_behind_0_3, record.came_back)
                } else {
                    (record.fell_behind_3, record.came_back_3)
                };
                if trailed {
                    count += 1;
                    wins += u32::from(won);
                }
            }
            (
                count,
                wins,
                (count > 0).then(|| f64::from(wins) / f64::from(count)),
            )
        };
        (self.comeback_chances, self.comebacks, self.comeback_rate) = chances(true);
        (
            self.deficit3_chances,
            self.deficit3_comebacks,
            self.deficit3_rate,
        ) = chances(false);
    }
}

fn survey_seed(config: &SurveyConfig, seed: u64, report: &mut SurveyReport) {
    let mut session = GameSession::with_map(config.map, false);
    // Numbered fighters: aim error and reaction mix the fighter id, so random
    // ids would make two runs of one seed differ.
    session.state.use_replay_ids();
    session.state.seed(seed);
    session.state.apply_config(MatchConfig {
        frag_limit: None,
        time_limit_ticks: None,
        boss_spawn_ticks: None,
        compliance_ping_ticks: None,
        rules: RuleSet::new(GameMode::Sabotage, &[], false).expect("plain sabotage rules"),
        sabotage: SabotageConfig {
            format: config.format,
            five_vs_five: config.five_vs_five,
            ..SabotageConfig::default()
        },
        ..MatchConfig::default()
    });
    session.spawn_bots(config.bots);
    let Some(layout) = config.map.sabotage_map() else {
        return;
    };
    let callout = |x: f32, z: f32| layout.callout_at(x, z).unwrap_or("outside").to_string();
    let mut round_started: Option<u64> = None;
    let mut planted = false;
    let mut frags = 0;
    let mut rounds = 0;
    let mut finished = None;
    let mut people = PeopleScore::default();
    while session.state.tick < config.max_ticks {
        for message in session.tick_messages(0.05) {
            let ServerMessage::Event(event) = message else {
                continue;
            };
            match event {
                GameEvent::RoundStart { .. } => {
                    round_started = Some(session.state.tick);
                    planted = false;
                    frags = 0;
                }
                GameEvent::Frag {
                    ref victim,
                    victim_team,
                    ..
                } => {
                    frags += 1;
                    if let Some(p) = session.state.players.iter().find(|p| &p.name == victim) {
                        let side = victim_team.map_or("none", |t| t.id());
                        if frags == 1 {
                            let site = site_id(session.state.sabotage_attack_site());
                            let cell = |v: f32| (v / 10.0).floor() as i32 * 10 + 5;
                            *report
                                .first_deaths_by_site
                                .entry(format!("{}:{side}:{},{}", site, cell(p.x), cell(p.z)))
                                .or_default() += 1;
                        }
                        *report
                            .deaths
                            .entry(format!("{side}:{}", callout(p.x, p.z)))
                            .or_default() += 1;
                        let cell = |v: f32| (v / 10.0).floor() as i32 * 10 + 5;
                        *report
                            .death_grid
                            .entry(format!("{side}:{},{}", cell(p.x), cell(p.z)))
                            .or_default() += 1;
                    }
                }
                GameEvent::Sabotage {
                    kind: SabotageEventKind::Live,
                    ..
                } => {
                    for p in &session.state.players {
                        let armed = [
                            localexception_server::protocol::WeaponType::Tack,
                            localexception_server::protocol::WeaponType::Flechette,
                            localexception_server::protocol::WeaponType::Scatter,
                            localexception_server::protocol::WeaponType::Rail,
                        ]
                        .into_iter()
                        .any(|w| p.inventory.usable(w));
                        if !armed {
                            let side = p.team.map_or("none", |t| t.id());
                            *report.unarmed_at_live.entry(side.to_string()).or_default() += 1;
                        }
                    }
                }
                GameEvent::Sabotage { kind, site, .. } => match kind {
                    SabotageEventKind::PlantStarted => report.plants_started += 1,
                    SabotageEventKind::Planted => {
                        report.plants += 1;
                        *report.plants_by_site.entry(site_id(site)).or_default() += 1;
                        planted = true;
                    }
                    SabotageEventKind::PlantInterrupted => report.plants_interrupted += 1,
                    SabotageEventKind::DefuseStarted => report.defuses_started += 1,
                    SabotageEventKind::Defused => {
                        report.defuses += 1;
                        *report.defuses_by_site.entry(site_id(site)).or_default() += 1;
                    }
                    SabotageEventKind::Detonated => {
                        report.detonations += 1;
                        *report.detonations_by_site.entry(site_id(site)).or_default() += 1;
                    }
                    SabotageEventKind::ChargeDropped => {
                        report.charge_drops += 1;
                        if let Some(charge) = session
                            .state
                            .snapshot()
                            .sabotage
                            .and_then(|state| state.charge)
                        {
                            *report
                                .drop_callouts
                                .entry(callout(charge.position[0], charge.position[2]))
                                .or_default() += 1;
                        }
                    }
                    SabotageEventKind::ChargeTaken => report.charge_pickups += 1,
                    SabotageEventKind::SidesSwapped => report.swaps += 1,
                    _ => {}
                },
                GameEvent::RoundEnd {
                    winning_team,
                    sabotage: Some(result),
                    ..
                } => {
                    rounds += 1;
                    let seconds = round_started.map_or(0.0, |at| {
                        session.state.tick.saturating_sub(at) as f64 / 20.0
                    });
                    let side = winning_team.map_or("none", |t| t.id());
                    *report
                        .wins
                        .entry(format!("{side}:{}", reason_id(result.reason)))
                        .or_default() += 1;
                    report.rounds.push(RoundRecord {
                        seed,
                        round: result.round,
                        winner: winning_team,
                        reason: result.reason,
                        seconds,
                        planted,
                        frags,
                        site: site_id(session.state.sabotage_attack_site()),
                    });
                    people.round(winning_team, result.match_winner, result.match_over);
                    if result.sides_swap {
                        people.swap();
                    }
                    if result.match_over {
                        finished = Some(result.match_winner);
                    }
                }
                _ => {}
            }
        }
        if finished.is_some() {
            break;
        }
    }
    report.matches.push(MatchRecord {
        seed,
        rounds,
        finished: finished.is_some(),
        winner: finished.flatten(),
        seconds: session.state.tick as f64 / 20.0,
        fell_behind_0_3: people.trailed.is_some(),
        came_back: people.trailed.is_some() && people.trailed == people.winner,
        fell_behind_3: people.behind3.is_some(),
        came_back_3: people.behind3.is_some() && people.behind3 == people.winner,
    });
}

/// The round score by the people rather than the uniform: group 0 wears the
/// Union in the first half. The survey follows each group across a swap.
#[derive(Debug, Clone, Default, PartialEq)]
struct PeopleScore {
    wins: [u32; 2],
    /// Group 0 wears the Coalition uniform (after an odd number of swaps).
    swapped: bool,
    /// The first group seen at 0 to 3.
    trailed: Option<usize>,
    /// The first group seen three rounds behind at any score.
    behind3: Option<usize>,
    /// The group that won the match.
    winner: Option<usize>,
}

impl PeopleScore {
    fn group(&self, uniform: Team) -> usize {
        usize::from((uniform == Team::Coalition) != self.swapped)
    }

    fn round(&mut self, winner: Option<Team>, match_winner: Option<Team>, over: bool) {
        if let Some(uniform) = winner {
            let group = self.group(uniform);
            self.wins[group] += 1;
        }
        if self.trailed.is_none() {
            self.trailed = (0..2).find(|&g| self.wins[g] == 0 && self.wins[1 - g] == 3);
        }
        if self.behind3.is_none() {
            self.behind3 = (0..2).find(|&g| self.wins[1 - g] >= self.wins[g] + 3);
        }
        if over {
            self.winner = match_winner.map(|uniform| self.group(uniform));
        }
    }

    fn swap(&mut self) {
        self.swapped = !self.swapped;
    }
}

/// Problems that fail a survey: an unfinished match, a round longer than its
/// clocks allow, and a loop that never shows a plant, a defuse, or a round
/// won by either side.
pub fn check_survey(report: &SurveyReport) -> Vec<String> {
    let mut problems = Vec::new();
    let config = SabotageConfig::default();
    // Muster, the live clock and a full charge, plus a second of slack.
    let bound =
        f64::from(config.muster_ticks + config.live_ticks + config.charge_ticks) / 20.0 + 1.0;
    for record in &report.matches {
        if !record.finished {
            problems.push(format!(
                "seed {} did not finish its match ({} rounds in {:.0} s)",
                record.seed, record.rounds, record.seconds
            ));
        }
    }
    for round in &report.rounds {
        if round.seconds > bound {
            problems.push(format!(
                "seed {} round {} lasted {:.1} s, past the {:.0} s bound",
                round.seed, round.round, round.seconds, bound
            ));
        }
    }
    if report.plants == 0 {
        problems.push("no charge was planted".into());
    }
    if report.defuses == 0 {
        problems.push("no charge was defused".into());
    }
    for side in [Team::Union, Team::Coalition] {
        if !report.rounds.iter().any(|r| r.winner == Some(side)) {
            problems.push(format!("{} never won a round", side.id()));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(winner: Team, reason: SabotageReason, seconds: f64) -> RoundRecord {
        RoundRecord {
            seed: 1,
            round: 1,
            winner: Some(winner),
            reason,
            seconds,
            planted: reason != SabotageReason::Time,
            frags: 2,
            site: "a".to_string(),
        }
    }

    #[test]
    fn a_survey_needs_plants_defuses_both_winners_and_no_stuck_round() {
        let mut report = SurveyReport {
            matches: vec![MatchRecord {
                seed: 1,
                rounds: 2,
                finished: true,
                winner: Some(Team::Union),
                seconds: 200.0,
                fell_behind_0_3: false,
                came_back: false,
                fell_behind_3: false,
                came_back_3: false,
            }],
            rounds: vec![
                round(Team::Union, SabotageReason::Defused, 90.0),
                round(Team::Coalition, SabotageReason::Detonation, 120.0),
            ],
            plants: 2,
            defuses: 1,
            ..SurveyReport::default()
        };
        assert!(check_survey(&report).is_empty());
        report.defuses = 0;
        report.matches[0].finished = false;
        report.rounds[1].seconds = 500.0;
        report.rounds[1].winner = Some(Team::Union);
        let problems = check_survey(&report);
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    #[test]
    fn comeback_rates_require_finished_matches_with_the_relevant_deficit() {
        let mut report = SurveyReport::default();
        let mut record = MatchRecord {
            seed: 1,
            rounds: 3,
            finished: false,
            winner: None,
            seconds: 150.0,
            fell_behind_0_3: true,
            came_back: false,
            fell_behind_3: true,
            came_back_3: false,
        };
        report.matches.push(record.clone());
        report.finish_comeback_counts();
        assert_eq!((report.comeback_chances, report.comeback_rate), (0, None));
        assert_eq!((report.deficit3_chances, report.deficit3_rate), (0, None));
        assert!(serde_json::to_value(&report).unwrap()["comeback_rate"].is_null());

        record.finished = true;
        record.winner = Some(Team::Union);
        report.matches.push(record.clone());
        record.fell_behind_0_3 = false;
        record.came_back_3 = true;
        report.matches.push(record);
        report.finish_comeback_counts();
        assert_eq!(
            (report.comeback_chances, report.comeback_rate),
            (1, Some(0.0))
        );
        assert_eq!(
            (report.deficit3_chances, report.deficit3_rate),
            (2, Some(0.5))
        );
    }

    #[test]
    fn the_people_score_follows_each_group_across_the_swap() {
        let mut people = PeopleScore::default();
        // Group 0 (Union) takes three; group 1 is 0 to 3.
        for _ in 0..3 {
            people.round(Some(Team::Union), None, false);
        }
        assert_eq!(people.trailed, Some(1));
        assert_eq!(people.behind3, Some(1));
        people.round(Some(Team::Coalition), None, false);
        people.swap();
        // After the swap group 1 wears the Union and wins out.
        for _ in 0..3 {
            people.round(Some(Team::Union), None, false);
        }
        assert_eq!(people.wins, [3, 4]);
        people.round(Some(Team::Union), Some(Team::Union), true);
        assert_eq!(people.winner, Some(1));
        assert_eq!(people.trailed, people.winner);
        // A level round decides nothing and a later 0 to 3 is not recorded twice.
        let mut level = PeopleScore::default();
        level.round(None, None, false);
        assert_eq!(level.wins, [0, 0]);
        assert_eq!(level.trailed, None);
    }

    #[test]
    fn one_short_seed_finishes_with_real_round_results() {
        let report = run_survey(&SurveyConfig {
            seeds: vec![7],
            bots: 4,
            ..SurveyConfig::default()
        });
        assert_eq!(report.matches.len(), 1);
        let record = &report.matches[0];
        assert!(record.finished, "{report:?}");
        assert!(record.rounds >= 5);
        assert_eq!(report.rounds.len() as u32, record.rounds);
        assert!(report.rounds.iter().all(|r| r.seconds > 10.0));
    }

    #[test]
    fn low_water_surveys_with_plants_named_by_site() {
        let report = run_survey(&SurveyConfig {
            map: MapKind::LowWater,
            seeds: vec![7],
            bots: 4,
            ..SurveyConfig::default()
        });
        assert!(report.matches[0].finished, "{report:?}");
        let plants: u32 = report.plants_by_site.values().sum();
        assert_eq!(plants, report.plants);
        assert!(report
            .plants_by_site
            .keys()
            .all(|site| site == "a" || site == "b"));
    }

    #[test]
    fn a_map_without_sites_surveys_nothing() {
        let report = run_survey(&SurveyConfig {
            map: MapKind::ComplianceYard,
            seeds: vec![1],
            ..SurveyConfig::default()
        });
        assert!(report.matches.is_empty() && report.rounds.is_empty());
    }

    #[test]
    fn parallel_multi_seed_survey_preserves_seed_order_and_tracks_site_rounds() {
        let report = run_survey(&SurveyConfig {
            map: MapKind::Sector9,
            seeds: vec![40, 41],
            bots: 4,
            max_ticks: 20 * 60 * 40,
            ..SurveyConfig::default()
        });
        assert_eq!(report.max_seconds, 2400.0);
        let seeds: Vec<u64> = report.matches.iter().map(|m| m.seed).collect();
        assert_eq!(seeds, vec![40, 41]);
        assert_eq!(report.time_capped_matches, 0);
        let site_rounds: u32 = report.rounds_by_site.values().sum();
        assert_eq!(site_rounds as usize, report.rounds.len());
    }
}
