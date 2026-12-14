//! Match rule sets on the wire: the mode, its mutators, the sides and the
//! Host's reactions. The server validates a rule set once at start
//! (`crate::rules::RuleSet`); these are the shapes readers see.
use super::WeaponType;
use serde::{Deserialize, Serialize};

/// How a round is scored.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    /// Free-for-all: every fighter for themselves.
    #[default]
    Ffa,
    /// Team deathmatch: the Union against the free coalition.
    Tdm,
    /// Two-side capture the flag, scored by captures.
    Ctf,
    /// Round-based attack and defence: the free coalition plants a charge at
    /// one of two Union sites, one life per round, sides swap at half.
    Sabotage,
    /// Capture and hold a majority of sites to exhaust the other side's tickets.
    Conquest,
    /// One versus one: free-for-all rules with two fighter seats. Joiners
    /// past the two watch; a rule bot keeps an empty seat warm and gives it
    /// up to a person. Both fighters ready up for an instant rematch.
    Duel,
}

impl GameMode {
    pub const ALL: [Self; 6] = [
        Self::Ffa,
        Self::Tdm,
        Self::Ctf,
        Self::Sabotage,
        Self::Conquest,
        Self::Duel,
    ];

    /// The wire and command-line id.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ffa => "ffa",
            Self::Tdm => "tdm",
            Self::Ctf => "ctf",
            Self::Sabotage => "sabotage",
            Self::Conquest => "conquest",
            Self::Duel => "duel",
        }
    }

    /// The English label for logs and the status line. Clients key their own.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ffa => "Free-for-all",
            Self::Tdm => "Team Deathmatch",
            Self::Ctf => "Capture the Flag",
            Self::Sabotage => "Sabotage",
            Self::Conquest => "Conquest",
            Self::Duel => "Duel",
        }
    }

    /// Whether the Continuance leans on the round (the compliance ping and
    /// the drone). Objective modes have their own clock, and a Duel is two
    /// people settling something: nobody else walks in.
    pub const fn pressure(self) -> bool {
        !self.objective() && !matches!(self, Self::Duel)
    }

    /// Every fighter for themselves, scored by frags: free-for-all and Duel.
    pub const fn free_for_all(self) -> bool {
        matches!(self, Self::Ffa | Self::Duel)
    }

    /// Fighter seats a round can hold, when the mode caps them: Duel's two.
    /// Five versus five Sabotage caps its own through `SabotageConfig`.
    pub const fn seats(self) -> Option<usize> {
        match self {
            Self::Duel => Some(2),
            _ => None,
        }
    }

    pub const fn teams(self) -> bool {
        matches!(
            self,
            Self::Tdm | Self::Ctf | Self::Sabotage | Self::Conquest
        )
    }

    /// Modes decided by an objective rather than frags, so neither the frag
    /// limit nor the arena's Continuance pressure applies.
    pub const fn objective(self) -> bool {
        matches!(self, Self::Ctf | Self::Sabotage | Self::Conquest)
    }
}

/// A host rule twist on top of a mode. Every one is a host setting.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
#[value(rename_all = "kebab-case")]
pub enum Mutator {
    /// Everyone holds the Railgun with unlimited cells.
    RailOnly,
    /// Everyone holds the Shotgun with unlimited shells.
    ShotgunOnly,
    /// Fists only: the old Slappers Only.
    FistsOnly,
    /// Any hit that deals damage kills.
    LicenceToKill,
    /// One golden Railgun that kills in one hit and returns when its holder dies.
    GoldenRail,
    /// Two lives each per round; the last fighter or side standing wins.
    TwoLives,
    /// Free-for-all only: every life starts with the Rifle, Shotgun and
    /// Railgun instead of the Pistol and Fists, and weapon pads restock.
    FullArsenal,
}

impl Mutator {
    pub const ALL: [Self; 7] = [
        Self::RailOnly,
        Self::ShotgunOnly,
        Self::FistsOnly,
        Self::LicenceToKill,
        Self::GoldenRail,
        Self::TwoLives,
        Self::FullArsenal,
    ];

    /// The wire and command-line id.
    pub const fn id(self) -> &'static str {
        match self {
            Self::RailOnly => "rail-only",
            Self::ShotgunOnly => "shotgun-only",
            Self::FistsOnly => "fists-only",
            Self::LicenceToKill => "licence-to-kill",
            Self::GoldenRail => "golden-rail",
            Self::TwoLives => "two-lives",
            Self::FullArsenal => "full-arsenal",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::RailOnly => "Rail Only",
            Self::ShotgunOnly => "Shotgun Only",
            Self::FistsOnly => "Fists Only",
            Self::LicenceToKill => "Licence to Kill",
            Self::GoldenRail => "Golden Rail",
            Self::TwoLives => "Two Lives",
            Self::FullArsenal => "Full Arsenal",
        }
    }

    /// The one weapon a weapon-only mutator hands everybody.
    pub const fn only_weapon(self) -> Option<WeaponType> {
        match self {
            Self::RailOnly => Some(WeaponType::Rail),
            Self::ShotgunOnly => Some(WeaponType::Scatter),
            Self::FistsOnly => Some(WeaponType::Fists),
            _ => None,
        }
    }
}

/// A side in a team mode. The Union wears black and red; the free coalition
/// wears bone, leather and ember.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    Union,
    Coalition,
}

impl Team {
    pub const ALL: [Self; 2] = [Self::Union, Self::Coalition];

    pub const fn index(self) -> usize {
        match self {
            Self::Union => 0,
            Self::Coalition => 1,
        }
    }

    pub const fn other(self) -> Self {
        match self {
            Self::Union => Self::Coalition,
            Self::Coalition => Self::Union,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Union => "union",
            Self::Coalition => "coalition",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Union => "The Union",
            Self::Coalition => "The Free Coalition",
        }
    }
}

/// Side frags for the current round.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamScores {
    pub union: u32,
    pub coalition: u32,
}

impl TeamScores {
    pub fn get(self, team: Team) -> u32 {
        match team {
            Team::Union => self.union,
            Team::Coalition => self.coalition,
        }
    }

    pub fn add(&mut self, team: Team) {
        match team {
            Team::Union => self.union = self.union.saturating_add(1),
            Team::Coalition => self.coalition = self.coalition.saturating_add(1),
        }
    }

    /// The side ahead, or None when level.
    pub fn leader(self) -> Option<Team> {
        match self.union.cmp(&self.coalition) {
            std::cmp::Ordering::Greater => Some(Team::Union),
            std::cmp::Ordering::Less => Some(Team::Coalition),
            std::cmp::Ordering::Equal => None,
        }
    }

    pub fn max(self) -> u32 {
        self.union.max(self.coalition)
    }

    pub fn is_zero(&self) -> bool {
        self.union == 0 && self.coalition == 0
    }

    pub fn set(&mut self, team: Team, value: u32) {
        match team {
            Team::Union => self.union = value,
            Team::Coalition => self.coalition = value,
        }
    }
}

/// The rule set a server runs, as every reader sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchRules {
    pub mode: GameMode,
    /// English label such as "Team Deathmatch: Rail Only". Clients key their own.
    pub name: String,
    /// Sorted and unique. Omitted when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutators: Vec<Mutator>,
    /// Team damage lands. Omitted when off, the default.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub friendly_fire: bool,
    /// Lives per fighter per round. Omitted when unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lives: Option<u8>,
    /// The weapons a fresh life holds under these rules, in wire order.
    /// Anything else is found on the map and lost at death. Free-for-all
    /// starts with `fists` and `tack`.
    pub start_kit: Vec<WeaponType>,
}

/// A beat the Host calls from an authoritative fact. The client owns the
/// words, keyed `HOST_REACTION_<KIND>_<VARIANT>`, and the name-free voiced
/// clip for a big moment. Calls are rare by design: [`Self::big`] marks the
/// few the Host voices, and the sim spaces every call
/// (`rules::REACTION_GAP_TICKS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostReactionKind {
    FirstBlood,
    StreakEnded,
    LastStanding,
    Comeback,
    GoldenRail,
    /// Two frags inside the multikill window. Text only.
    DoubleFrag,
    TripleFrag,
    QuadFrag,
    /// Five frags inside the multikill window.
    FragStorm,
    /// Spree tiers: one, two and three times the mode's spree step without
    /// dying.
    Rampage,
    Riot,
    Untouchable,
    /// The lead changes hands. Text only.
    LeadChange,
    /// Somebody lifts the enemy flag. Text only.
    FlagTaken,
    FlagCaptured,
    ChargePlanted,
    /// One score from the limit, or one round from the match.
    MatchPoint,
    /// Level at the clock: the next score decides.
    SuddenDeath,
    /// Central Parking only: the frag count spikes across the lot, and the Host
    /// calls it what the league calls it. Voiced.
    LarakLotSpecial,
    /// Duel: the head of the line takes a seat; `player` is who, `other`
    /// the winner who stays, when a round passed it. Text only, and always
    /// said: it is who fights next.
    NextUp,
    /// Conquest: a side falls under the bleed line
    /// (`rules::CONQUEST_BLEED_TICKETS`), once a round. `team` is that side.
    TicketsLow,
    /// Friendly fire: a fighter kills a teammate when friendly fire is on.
    /// Text only; `player` is the killer, `other` the teammate, `team` their side.
    FilingIncident,
}

impl HostReactionKind {
    pub const ALL: [Self; 22] = [
        Self::FirstBlood,
        Self::StreakEnded,
        Self::LastStanding,
        Self::Comeback,
        Self::GoldenRail,
        Self::DoubleFrag,
        Self::TripleFrag,
        Self::QuadFrag,
        Self::FragStorm,
        Self::Rampage,
        Self::Riot,
        Self::Untouchable,
        Self::LeadChange,
        Self::FlagTaken,
        Self::FlagCaptured,
        Self::ChargePlanted,
        Self::MatchPoint,
        Self::SuddenDeath,
        Self::LarakLotSpecial,
        Self::NextUp,
        Self::TicketsLow,
        Self::FilingIncident,
    ];

    /// Information rather than drama: never held back by the reaction gap.
    pub const fn always(self) -> bool {
        matches!(self, Self::GoldenRail | Self::SuddenDeath | Self::NextUp)
    }

    /// A big moment: the Host voices it and the announcer's Big moments only
    /// setting keeps it. Every other kind is a text caption.
    pub const fn big(self) -> bool {
        !matches!(
            self,
            Self::GoldenRail
                | Self::DoubleFrag
                | Self::LeadChange
                | Self::FlagTaken
                | Self::NextUp
                | Self::FilingIncident
        )
    }

    /// The multikill tier for `count` frags inside the window, if any.
    pub const fn multikill(count: u32) -> Option<Self> {
        match count {
            2 => Some(Self::DoubleFrag),
            3 => Some(Self::TripleFrag),
            4 => Some(Self::QuadFrag),
            5 => Some(Self::FragStorm),
            _ => None,
        }
    }

    /// The spree tier a streak of `streak` reaches exactly, for a mode whose
    /// spree step is `step`.
    pub const fn spree(streak: u32, step: u32) -> Option<Self> {
        if step == 0 || streak == 0 || !streak.is_multiple_of(step) {
            return None;
        }
        match streak / step {
            1 => Some(Self::Rampage),
            2 => Some(Self::Riot),
            3 => Some(Self::Untouchable),
            _ => None,
        }
    }
}

/// Variants per reaction kind. A variant is `0..HOST_REACTION_VARIANTS`.
pub const HOST_REACTION_VARIANTS: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_serde_and_labels_are_distinct() {
        for mode in GameMode::ALL {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, format!("\"{}\"", mode.id()));
            assert_eq!(serde_json::from_str::<GameMode>(&json).unwrap(), mode);
        }
        let mut names = std::collections::HashSet::new();
        for mutator in Mutator::ALL {
            let json = serde_json::to_string(&mutator).unwrap();
            assert_eq!(json, format!("\"{}\"", mutator.id()));
            assert_eq!(serde_json::from_str::<Mutator>(&json).unwrap(), mutator);
            assert!(names.insert(mutator.name()));
        }
        assert!(serde_json::from_str::<Mutator>("\"low-gravity\"").is_err());
        for team in Team::ALL {
            assert_eq!(team.other().other(), team);
            assert_eq!(
                serde_json::to_string(&team).unwrap(),
                format!("\"{}\"", team.id())
            );
        }
    }

    #[test]
    fn only_weapon_mutators_name_one_weapon_each() {
        assert_eq!(Mutator::RailOnly.only_weapon(), Some(WeaponType::Rail));
        assert_eq!(
            Mutator::ShotgunOnly.only_weapon(),
            Some(WeaponType::Scatter)
        );
        assert_eq!(Mutator::FistsOnly.only_weapon(), Some(WeaponType::Fists));
        assert_eq!(Mutator::TwoLives.only_weapon(), None);
    }

    #[test]
    fn team_scores_lead_and_level() {
        let mut scores = TeamScores::default();
        assert_eq!(scores.leader(), None);
        scores.add(Team::Coalition);
        assert_eq!(scores.leader(), Some(Team::Coalition));
        scores.add(Team::Union);
        scores.add(Team::Union);
        assert_eq!(scores.leader(), Some(Team::Union));
        assert_eq!(
            (scores.get(Team::Union), scores.get(Team::Coalition)),
            (2, 1)
        );
        assert_eq!(scores.max(), 2);
    }

    #[test]
    fn match_rules_omit_defaults_on_the_wire() {
        let plain = MatchRules {
            mode: GameMode::Ffa,
            name: "Free-for-all".into(),
            mutators: vec![],
            friendly_fire: false,
            lives: None,
            start_kit: vec![WeaponType::Fists, WeaponType::Tack],
        };
        let json = serde_json::to_value(&plain).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"mode": "ffa", "name": "Free-for-all", "start_kit": ["fists", "tack"]})
        );
        let twisted = MatchRules {
            mode: GameMode::Tdm,
            name: "Team Deathmatch: Rail Only, Two Lives".into(),
            mutators: vec![Mutator::RailOnly, Mutator::TwoLives],
            friendly_fire: true,
            lives: Some(2),
            start_kit: vec![WeaponType::Rail],
        };
        let json = serde_json::to_string(&twisted).unwrap();
        assert!(json.contains("\"mutators\":[\"rail-only\",\"two-lives\"]"));
        assert_eq!(serde_json::from_str::<MatchRules>(&json).unwrap(), twisted);
        assert!(HostReactionKind::GoldenRail.always());
        assert!(!HostReactionKind::FirstBlood.always());
    }

    #[test]
    fn multikill_and_spree_tiers_name_each_rung_once() {
        use HostReactionKind as K;
        let multikills: Vec<Option<K>> = (0..=7).map(K::multikill).collect();
        assert_eq!(
            multikills,
            [
                None,
                None,
                Some(K::DoubleFrag),
                Some(K::TripleFrag),
                Some(K::QuadFrag),
                Some(K::FragStorm),
                None,
                None
            ]
        );
        let tiers: Vec<(u32, K)> = (0..=20)
            .filter_map(|streak| K::spree(streak, 5).map(|kind| (streak, kind)))
            .collect();
        assert_eq!(
            tiers,
            [(5, K::Rampage), (10, K::Riot), (15, K::Untouchable)]
        );
        assert_eq!(K::spree(3, 3), Some(K::Rampage));
        assert_eq!(K::spree(4, 0), None);
        // Only the text captions are small; the rest are voiced.
        let small: Vec<K> = K::ALL.into_iter().filter(|k| !k.big()).collect();
        assert_eq!(
            small,
            [
                K::GoldenRail,
                K::DoubleFrag,
                K::LeadChange,
                K::FlagTaken,
                K::NextUp,
                K::FilingIncident,
            ]
        );
        assert_eq!(
            serde_json::to_string(&K::FilingIncident).unwrap(),
            "\"filing_incident\""
        );
        assert!(K::TicketsLow.big() && !K::TicketsLow.always());
        assert!(K::NextUp.always());
        assert_eq!(serde_json::to_string(&K::NextUp).unwrap(), "\"next_up\"");
        assert_eq!(
            serde_json::to_string(&K::TicketsLow).unwrap(),
            "\"tickets_low\""
        );
        let ids: std::collections::HashSet<String> = K::ALL
            .iter()
            .map(|k| serde_json::to_string(k).unwrap())
            .collect();
        assert_eq!(ids.len(), K::ALL.len());
        assert_eq!(
            serde_json::to_string(&K::SuddenDeath).unwrap(),
            "\"sudden_death\""
        );
    }
}
