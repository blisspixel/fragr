#[cfg(test)]
mod arc;
pub(crate) mod assessor;
pub(crate) mod blade;
mod booth;
pub(crate) mod bot_senses;
pub mod bot_skill;
pub use bot_skill::BotSkill;
mod callouts;
pub(crate) use bot_senses::guard::{guard_reaction, guard_sees};
/// Whether `distance` (metres) sits inside the rule bots' effective band for `weapon`.
pub fn bot_weapon_in_band(weapon: WeaponType, distance: f32) -> bool {
    bot_senses::in_effective_band(weapon, distance)
}
mod checkpoint;
pub(crate) use checkpoint::WorldSave;
mod conquest;
pub(crate) mod contact;
pub mod ctf;
#[cfg(test)]
mod death_lifecycle_tests;
pub mod drops;
#[cfg(test)]
mod enclosed_tests;
pub mod grenade;
mod grudge;
mod kit;
pub mod mine;
mod modes;
mod paver;
mod playlist;
mod podium;
mod spawn;
mod tally;
pub mod vote;
pub(crate) mod walker;
pub(crate) use playlist::slot_playable as validate_show;
pub mod remote_mine;
pub(crate) mod repeater;
pub mod rewind;
mod rocket;
pub mod sabotage;
pub mod traveling_shot;
mod vehicle;
use crate::movement::{EYE_HEIGHT, STEP_UP};
use crate::protocol::{
    boss_down_host_line, boss_host_line, boss_round_wipe_host_line, compliance_host_line,
    default_host_line, default_mode_name, empty_mvp_host_line, episode0_host_line_auditor,
    episode0_host_line_cold_open, episode0_host_line_fail, episode0_host_line_jammer,
    episode0_host_line_nods_tick, episode0_host_line_win, episode0_objective_chip,
    episode0_unlock_teaser, mvp_host_line, roster_host_line, round_open_host_line,
    rule_bot_taunt_line, warmup_host_line, Action, BotTauntKind, CampaignActor, CampaignSupply,
    EnemyPhase, GameEvent, IgnoredAction, LookAt, PelletTrace, PickupState, PlayerScore,
    PlayerState, Role, ServerMessage, ShotImpact, ShotResult, ShotTrace, Snapshot, WeaponType,
    AUDITOR_NAME, BOSS_NAME, EPISODE_ID_EP0, EPISODE_MAP_LARAK_LOT, EPISODE_TITLE_EP0, MODE_NAME,
};
use crate::protocol::{HitZone, HostReactionKind, Mutator, Team, TeamScores};
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use uuid::Uuid;

const MOVE_SPEED: f32 = crate::movement::TOP_SPEED;
/// The y a standing fighter reports when it is on the base floor. It is a
/// reference point rather than the floor: the client hangs the body below it
/// and the eye just above it. On a deck the fighter reports this plus the
/// deck's height, so `y - PLAYER_FLOOR_Y` is always the height of its feet.
pub const PLAYER_FLOOR_Y: f32 = 1.5;
const TURN_SPEED: f32 = 2.0;
pub const PLAYER_RADIUS: f32 = crate::movement::RADIUS;

/// One resolved ray. A scatter blast resolves several from the same origin.
struct ResolvedPellet {
    vehicle: Option<u32>,
    target: Option<usize>,
    solid: Option<usize>,
    distance: f32,
    end: [f32; 3],
    impact: ShotImpact,
    /// Feet height and stance the struck fighter was tested at: the
    /// present, or the rewound volume of a lag-compensated shot. The head
    /// band reads these so it matches the volume the ray met.
    struck_feet_y: f32,
    struck_ducking: bool,
}

/// The present cover a hitscan pellet meets. Cover never rewinds.
#[derive(Clone, Copy)]
struct ShotCover<'a> {
    arena: &'a crate::movement::Arena,
    civilians: &'a [crate::movement::contact::ContactBody],
    tableau: &'a [crate::movement::Solid],
}

struct ResolvedShot {
    vehicle_id: Option<u32>,
    weapon: WeaponType,
    origin: [f32; 3],
    pellets: Vec<ResolvedPellet>,
}

/// Ticks after a respawn during which a fighter cannot be hit (one second).
pub const SPAWN_SHIELD_TICKS: u32 = 20;
const HITSCAN_RANGE: f32 = 100.0;
/// The first seconds after a spawn that placement is judged over. The shield
/// covers the first; the playtest counts a death inside two as a spawn death.
const SPAWN_SAFE_SECONDS: f32 = 2.0;
/// How far a spawn point must be screened from a living opponent. No weapon
/// reaches beyond the rail (60 m), and an opponent just outside it walks
/// another ten metres inside the safe window. A longer lane cannot hurt the
/// arriving fighter; counting it would crowd out a slot that is only exposed to
/// someone too far away to shoot.
pub(crate) const SPAWN_THREAT_RANGE: f32 = 60.0 + crate::movement::TOP_SPEED * SPAWN_SAFE_SECONDS;
pub(crate) const PLAYER_MAX_HP: i32 = 100;
/// Max Unicode scalars in a speak/taunt line (after trim).
pub const SPEAK_MAX_CHARS: usize = 80;
/// Min ticks between successful speaks for one player (~3s at 20 Hz).
pub const SPEAK_COOLDOWN_TICKS: u64 = 60;
/// Chance (percent) a rule-bot killer speaks after a frag (not every scrap).
const RULE_BOT_TAUNT_FRAG_PCT: u64 = 35;
/// Chance a rule-bot victim speaks after death.
const RULE_BOT_TAUNT_DEATH_PCT: u64 = 25;
/// Chance a rule-bot speaks on killstreak tier 2/3/5.
const RULE_BOT_TAUNT_STREAK_PCT: u64 = 55;
/// Chance the Warmup cadence speaker actually talks.
const RULE_BOT_TAUNT_WARMUP_PCT: u64 = 40;
/// Warmup ticks between attempts to pick one rule bot to speak.
const RULE_BOT_WARMUP_TAUNT_EVERY: u32 = 20;
/// Continuance Compliance Drone hit points (tankier than scrap fighters).
pub const BOSS_MAX_HP: i32 = 200;
/// Touch radius for mid-map pickup pads.
pub const PICKUP_CLAIM_RADIUS: f32 = 1.75;
/// A CTF bot fights an opponent it sees inside this distance when that
/// opponent is near the point the bot guards.
const CTF_ENGAGE_RANGE: f32 = 25.0;
/// A defender fights only an opponent this close to its own flag stand, so
/// a runner that wins the approach can still take the flag. Chasing a thief
/// keeps the contact-range intercept.
const CTF_HOLD_RADIUS: f32 = 6.0;
/// A runner or escort clears opponents this close to the enemy flag or the
/// carrier.
const CTF_CLEAR_RADIUS: f32 = 10.0;
/// The point a CTF bot guards and how close an opponent must come to it.
type CtfGuard = Option<([f32; 3], f32)>;
/// How far above or below a pad's own floor a fighter may be and still claim
/// it. Generous enough to take a pad while jumping over it, tight enough that
/// a pad on a walkway is not free to whoever stands underneath.
pub const PICKUP_CLAIM_HEIGHT: f32 = 2.0;
/// Ticks until a claimed team-mode health or armour pad respawns (15 s).
/// Weapon clocks and the free-for-all sheet are `crate::rules`.
pub const HEALTH_PICKUP_RESPAWN_TICKS: u32 = 20 * 15;
/// Ammunition and explosive supply return after 10 s.
pub const SUPPLY_PICKUP_RESPAWN_TICKS: u32 = 20 * 10;
/// Max scrap armor (simple absorb-before-HP).
pub const PLAYER_MAX_ARMOR: i32 = 100;
/// The Custody Plate stacks armour past the ordinary cap to this, and what is
/// over `PLAYER_MAX_ARMOR` drains back one point a second.
pub const PLATE_MAX_ARMOR: i32 = 150;
/// Armour the Custody Plate adds.
pub const PLATE_AMOUNT: i32 = 100;
/// Ticks between each point of plated armour draining back.
pub const PLATE_DECAY_TICKS: u64 = 20;
/// Half-angle of an Auditor's frontal shield plate: 60 degrees either side.
pub const AUDITOR_SHIELD_HALF_ARC: f32 = std::f32::consts::FRAC_PI_3;
/// Health pad heal amount (capped at PLAYER_MAX_HP).
pub const HEALTH_PAD_AMOUNT: i32 = 40;
/// Armor scrap grant amount (capped at PLAYER_MAX_ARMOR).
pub const ARMOR_PAD_AMOUNT: i32 = 25;

/// Solo Broadcast Episode 0: NODS frags the meatbag must clear.
pub const EP0_NODS_GOAL: u32 = 5;
/// Soft-touch radius for the jammer dish (arena center).
/// Matches client ground ring (`RING_RADIUS` 6.2) plus player radius slack so
/// standing on the visible pad seizes; a 3.0 hub soft-locked first Calibration.
pub const EP0_JAMMER_RADIUS: f32 = 6.5;

/// The Scrap League map roster. Ids are stable and on the wire; the
/// layouts themselves live in `maps.rs`, which is the only place in the server
/// that knows what a map looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapKind {
    #[default]
    ArenaDuel = 1,
    ComplianceYard = 2,
    Directive17 = 3,
    Sector9 = 4,
    ReclamationGulch = 5,
    TripointWorks = 6,
    HoldfastAtoll = 7,
    LowWater = 8,
}

impl MapKind {
    /// The roster in rotation order.
    pub const ALL: [MapKind; 8] = [
        MapKind::ArenaDuel,
        MapKind::ComplianceYard,
        MapKind::Directive17,
        MapKind::Sector9,
        MapKind::ReclamationGulch,
        MapKind::TripointWorks,
        MapKind::HoldfastAtoll,
        MapKind::LowWater,
    ];

    pub fn from_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "1" | "arena" | "duel" | "arena-duel" | "central-parking" | "central parking"
            | "larak" | "lot" | "larak-lot" => Some(Self::ArenaDuel),
            "2" | "compliance" | "yard" | "compliance-yard" => Some(Self::ComplianceYard),
            "3" | "directive" | "substation" | "directive-17" | "directive-17-substation" => {
                Some(Self::Directive17)
            }
            "4" | "sector9" | "sector-9" | "transit" | "sector-9-transit-hall" => {
                Some(Self::Sector9)
            }
            "5" | "gulch" | "reclamation" | "reclamation-gulch" => Some(Self::ReclamationGulch),
            "6" | "tripoint" | "works" | "tripoint-works" => Some(Self::TripointWorks),
            "7" | "holdfast" | "atoll" | "holdfast-atoll" => Some(Self::HoldfastAtoll),
            "8" | "low-water" | "lowwater" => Some(Self::LowWater),
            _ => None,
        }
    }

    pub fn id(self) -> u32 {
        self as u32
    }

    /// Position in `ALL`, which is how `maps.rs` indexes its built layouts.
    pub fn index(self) -> usize {
        self as usize - 1
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ArenaDuel => "Central Parking",
            Self::ComplianceYard => "Compliance Yard",
            Self::Directive17 => "Directive 17 Substation",
            Self::Sector9 => "Sector 9 Transit Hall",
            Self::ReclamationGulch => "Reclamation Gulch",
            Self::TripointWorks => "Tripoint Works",
            Self::HoldfastAtoll => "Holdfast Atoll",
            Self::LowWater => "Low Water",
        }
    }

    /// One line on what the map is for, so a picker is not six names.
    pub fn blurb(self) -> &'static str {
        match self {
            Self::ArenaDuel => {
                "Car park. Plate on the roof, Rail down the low ramp, a cruiser hung over the Pit."
            }
            Self::ComplianceYard => {
                "Records block. Nine rooms, a gantry over the court, a corridor round it."
            }
            Self::Directive17 => "Transformer bowl. Four terraces down to a pit you can see into.",
            Self::Sector9 => "Freight interchange. Two halls, one door between them.",
            Self::ReclamationGulch => "Twin weigh stations, a dry riverbed and two ridge cuts.",
            Self::TripointWorks => "A truck scale, freight bays and a crossing between conveyors.",
            Self::HoldfastAtoll => "Coastal roads, five capture sites and a contested airfield.",
            Self::LowWater => {
                "Clinic, repair market and tram trench. Two plant sites, three bridges."
            }
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// Radius of the ring fighters spawn on.
    pub fn spawn_radius(self) -> f32 {
        crate::maps::def(self).spawn_radius
    }

    /// The map's solids in the shared wire shape, for the client and for
    /// agents that need to tell a clear shot from a wall.
    pub fn solids(self) -> Vec<crate::movement::Solid> {
        crate::maps::arena(self).solids.clone()
    }

    /// Sabotage sites, spawn zones and callouts, for a map built for the mode.
    pub(crate) fn sabotage_layout(self) -> Option<&'static crate::maps::SabotageLayout> {
        crate::maps::sabotage_layout(self)
    }

    /// The static Sabotage layout readers receive, when this map has one.
    pub fn sabotage_map(self) -> Option<crate::protocol::SabotageMap> {
        self.sabotage_layout().map(|layout| layout.wire.clone())
    }

    /// Flag stands for a league match, or none when this map has no proven
    /// two-base route. Union is index 0.
    pub fn ctf_stands(self) -> Option<[[f32; 3]; 2]> {
        crate::maps::ctf_stands(self)
    }

    /// Half width of the playable square, centred on the origin.
    pub fn half_extent(self) -> f32 {
        crate::maps::def(self).half_extent
    }

    #[cfg(test)]
    pub(crate) fn obstacles(self) -> &'static [crate::movement::Solid] {
        &crate::maps::def(self).solids
    }

    pub(crate) fn pickups(self) -> Vec<ArenaPickup> {
        crate::maps::def(self).pickups.clone()
    }

    /// The extra weapon pads a free-for-all lays on this map.
    pub(crate) fn scrap_pads(self) -> Vec<ArenaPickup> {
        crate::maps::def(self).scrap_pads.clone()
    }
}
/// Test-only view of the solid test, so a test can find clear ground instead
/// of hard-coding coordinates that move when a map is laid out again. Asks
/// the question a fighter standing on the base floor would ask.
#[cfg(test)]
pub fn circle_blocked_for_test(map: MapKind, x: f32, z: f32) -> bool {
    circle_blocked(map, x, z, STEP_UP)
}

/// Blocked for a fighter that can climb to `climb`. A solid whose top is at or
/// below that is walked onto rather than walked into, which is what makes a
/// staircase a staircase instead of a row of small walls.
fn circle_blocked(map: MapKind, x: f32, z: f32, climb: f32) -> bool {
    crate::maps::arena(map).blocked_at(x, z, climb)
}

/// Test-only view of the floor query, so a test can ask the map how high the
/// ground is instead of writing a number down.
#[cfg(test)]
pub fn floor_height_for_test(map: MapKind, x: f32, z: f32, ceiling: f32) -> f32 {
    floor_height(map, x, z, ceiling)
}

/// The height of the surface under `(x, z)` for a fighter that can reach
/// `ceiling`: a deck top, or the base floor when nothing qualifies.
fn floor_height(map: MapKind, x: f32, z: f32, ceiling: f32) -> f32 {
    crate::maps::support_height(map, x, z, ceiling)
}

/// A point on the spawn ring that is not inside a solid, and the height of the
/// ground there. The ring is sampled round from the requested angle; when
/// every sample is blocked the origin is the fallback, which is why the origin
/// being walkable is a rule the map validator enforces rather than a habit.
pub(crate) fn spawn_on_ring(map: MapKind, angle: f32) -> (f32, f32, f32, f32) {
    if map == MapKind::HoldfastAtoll {
        return crate::maps::holdfast::spawn(angle);
    }
    if map == MapKind::ArenaDuel {
        return crate::maps::larak_lot::spawn(angle);
    }
    if map == MapKind::LowWater {
        return crate::maps::low_water::spawn(angle);
    }
    let spawn_radius = map.spawn_radius();
    let mut a = angle;
    for _ in 0..16 {
        let x = a.cos() * spawn_radius;
        let z = a.sin() * spawn_radius;
        // A fighter is put down on top of whatever is there, so the question
        // is whether anything more than a step above that crowds the point.
        // Asking whether it is blocked from the base floor would reject every
        // point on a map whose spawn rim is itself a terrace.
        let floor = floor_height(map, x, z, f32::INFINITY);
        if !circle_blocked(map, x, z, floor + STEP_UP) {
            return (x, z, crate::movement::normalize_yaw(a + PI), floor);
        }
        a += PI / 8.0;
    }
    (0.0, 0.0, crate::movement::normalize_yaw(angle + PI), 0.0)
}

/// Result of attempting an off-tick speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeakOutcome {
    Sent,
    RateLimited,
    Rejected,
}

/// Solo Broadcast Episode 0 phase (Calibration on Central Parking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpisodePhase {
    Nods,
    Jammer,
    Auditor,
    Won,
    Failed,
}

impl EpisodePhase {
    pub fn wire(self) -> &'static str {
        match self {
            Self::Nods => "nods",
            Self::Jammer => "jammer",
            Self::Auditor => "auditor",
            Self::Won => "won",
            Self::Failed => "failed",
        }
    }
}

/// Scrap League Solo Broadcast Episode 0 runtime (off = MP unchanged).
#[derive(Debug, Clone)]
pub struct SoloBroadcastEp0 {
    pub enabled: bool,
    pub started: bool,
    pub nods_cleared: u32,
    pub nods_goal: u32,
    pub jammer_seized: bool,
    pub phase: EpisodePhase,
    /// Sticky Host line override while Solo Broadcast is live.
    pub host_line: Option<String>,
}

impl Default for SoloBroadcastEp0 {
    fn default() -> Self {
        Self {
            enabled: false,
            started: false,
            nods_cleared: 0,
            nods_goal: EP0_NODS_GOAL,
            jammer_seized: false,
            phase: EpisodePhase::Nods,
            host_line: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundState {
    Warmup,
    Active,
    Ended,
}

#[derive(Debug, Clone)]
pub struct MatchConfig {
    pub frag_limit: Option<u32>,
    /// Capture target for capture the flag, independent of frags.
    pub capture_limit: Option<u32>,
    pub time_limit_ticks: Option<u32>,
    pub warmup_ticks: u32,
    pub end_delay_ticks: u32,
    /// Tick into Active when Continuance compliance ping fires once (None = off).
    pub compliance_ping_ticks: Option<u32>,
    /// How long approved-lanes slow lasts after the ping.
    pub compliance_duration_ticks: u32,
    /// Tick into Active when Compliance Drone spawns once (None = off).
    pub boss_spawn_ticks: Option<u32>,
    /// The host's mode and mutators. Plain free-for-all by default.
    pub rules: crate::rules::RuleSet,
    /// Sabotage format and clocks. Read only when the mode is Sabotage.
    pub sabotage: crate::rules::SabotageConfig,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            frag_limit: Some(10),
            capture_limit: None,
            time_limit_ticks: Some(20 * 60 * 3),
            warmup_ticks: 20 * 2,
            end_delay_ticks: 20 * 8,
            // ~15s into Active so one round of play feels the pressure beat.
            compliance_ping_ticks: Some(20 * 15),
            compliance_duration_ticks: 20 * 6,
            // ~20s into Active: Continuance escalates with a killable drone.
            boss_spawn_ticks: Some(20 * 20),
            rules: crate::rules::RuleSet::default(),
            sabotage: crate::rules::SabotageConfig::default(),
        }
    }
}

/// The golden Railgun under the Golden Rail mutator: one on the map, on the
/// Railgun pad. Its holder's Railgun kills in one hit; it returns to the pad
/// when the holder dies or leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldenRail {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub floor: f32,
    pub holder: Option<Uuid>,
}

pub const GOLDEN_RAIL_PICKUP_ID: &str = "golden_rail";

/// Per-round Host reaction memory.
#[derive(Debug, Clone, Default)]
struct ReactionState {
    first_blood: bool,
    /// The last call of any weight, and the last big (voiced) one.
    last_tick: Option<u64>,
    last_big_tick: Option<u64>,
    /// Largest deficit each side has faced since it was last level.
    deficit: [u32; 2],
    last_standing: [bool; 2],
    /// Each fighter's current multikill chain: frags and the last one's tick.
    chains: HashMap<Uuid, (u32, u64)>,
    /// Who led the last time anybody did.
    leader: Option<Leader>,
    /// Match point called for each side, or for the free-for-all.
    match_point: [bool; 2],
    match_point_fighter: bool,
    sudden_death_called: bool,
    /// Conquest: each side's fall under the bleed line, called once.
    tickets_low: [bool; 2],
    /// Central Parking: ticks of the round's recent frags, oldest first, and when
    /// the Host last called the garage call.
    lot_frags: std::collections::VecDeque<u64>,
    lot_special: Option<u64>,
    /// Rule bots' objective callouts to their sides (`callouts.rs`).
    callouts: callouts::CalloutBook,
}

/// The front of a round, for the lead-change call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leader {
    Side(Team),
    Fighter(Uuid),
}

/// How a lives-limited round ended by elimination.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Standing {
    Fighter(Option<String>),
    Side(Option<Team>),
}

/// What a committed hit is, apart from its ray.
/// A blast stays off the frag. A gun names that gun. An absent gun is a
/// jammer pulse or a ram, and those stay off Continuance infight.
#[derive(Clone, Copy)]
pub(crate) enum HitCredit {
    Gun(Option<WeaponType>),
    Blast,
}

/// What a mid-map pad grants on claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PickupKind {
    Grenade {
        count: u16,
    },
    ProximityMine {
        count: u16,
    },
    RemoteMine {
        count: u16,
    },
    Ammo {
        pool: crate::protocol::AmmoPool,
        rounds: u16,
    },
    Weapon(WeaponType),
    Health,
    Armor,
    /// The Custody Plate, the arena's power item: +100 armour to 150.
    Plate,
}

impl PickupKind {
    pub fn wire_name(self) -> &'static str {
        match self {
            PickupKind::Grenade { .. } => "grenade",
            PickupKind::ProximityMine { .. } => "proximity_mine",
            PickupKind::RemoteMine { .. } => "remote_mine",
            PickupKind::Ammo { .. } => "ammo",
            PickupKind::Weapon(_) => "weapon",
            PickupKind::Health => "health",
            PickupKind::Armor => "armor",
            PickupKind::Plate => "plate",
        }
    }

    /// A pad worth timing: a gun better than the common Flechette or the
    /// sidearm, or plate.
    pub fn is_power(self) -> bool {
        match self {
            PickupKind::Weapon(weapon) => {
                !matches!(weapon, WeaponType::Flechette | WeaponType::Tack)
            }
            PickupKind::Armor | PickupKind::Plate => true,
            _ => false,
        }
    }

    pub fn weapon(self) -> Option<WeaponType> {
        match self {
            PickupKind::Weapon(w) => Some(w),
            _ => None,
        }
    }
}

/// Authoritative mid-map pad (weapon / health / armor; Quake chase energy).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArenaPickup {
    pub claim: crate::protocol::SupplyClaim,
    pub id: String,
    pub kind: PickupKind,
    pub amount: i32,
    pub x: f32,
    /// Where the pad is drawn: a little above the surface it lies on.
    pub y: f32,
    pub z: f32,
    /// The surface the pad lies on. A rail on a walkway cannot be claimed
    /// from the ground underneath it, which is what makes "the best thing in
    /// the worst place" a position worth taking rather than a coordinate.
    pub floor: f32,
    pub available: bool,
    pub respawn_timer: Option<u32>,
    /// An authored secret: optional, found by exploring, never required.
    pub secret: bool,
}

impl ArenaPickup {
    fn to_state(&self) -> PickupState {
        let weapon = self
            .kind
            .weapon()
            .map(|w| w.name().to_string())
            .unwrap_or_default();
        let amount = match self.kind {
            PickupKind::Grenade { count }
            | PickupKind::ProximityMine { count }
            | PickupKind::RemoteMine { count } => Some(i32::from(count)),
            PickupKind::Weapon(_) => None,
            PickupKind::Health | PickupKind::Armor | PickupKind::Plate => Some(self.amount),
            PickupKind::Ammo { rounds, .. } => Some(i32::from(rounds)),
        };
        PickupState {
            claim: self.claim,
            pool: match self.kind {
                PickupKind::Ammo { pool, .. } => Some(pool),
                _ => None,
            },
            id: self.id.clone(),
            kind: self.kind.wire_name().to_string(),
            weapon,
            amount,
            x: self.x,
            y: self.y,
            z: self.z,
            available: self.available,
            dropped: false,
        }
    }

    /// The pad's published return clock under this rule sheet: the clock the
    /// server runs and the one rule bots learn the way a regular does. Bots
    /// never read a live timer.
    /// The Custody Plate keeps the rule sheet's heavy plate clock in every
    /// mode; everything else asks the rule sheet, then the kind's default.
    pub(crate) fn clock(&self, rules: &crate::rules::RuleSet) -> u32 {
        if self.kind == PickupKind::Plate {
            return crate::rules::PLATE_RESPAWN_TICKS;
        }
        rules
            .pad_respawn_ticks(
                self.kind.weapon(),
                matches!(self.kind, PickupKind::Health | PickupKind::Armor),
            )
            .unwrap_or_else(|| self.respawn_ticks())
    }

    fn respawn_ticks(&self) -> u32 {
        match self.kind {
            PickupKind::Grenade { .. }
            | PickupKind::ProximityMine { .. }
            | PickupKind::RemoteMine { .. }
            | PickupKind::Ammo { .. } => SUPPLY_PICKUP_RESPAWN_TICKS,
            PickupKind::Weapon(_) => crate::rules::FFA_WEAPON_RESPAWN_TICKS,
            PickupKind::Health | PickupKind::Armor => HEALTH_PICKUP_RESPAWN_TICKS,
            PickupKind::Plate => crate::rules::PLATE_RESPAWN_TICKS,
        }
    }
}

pub struct GameState {
    pub(crate) statistics_session: Uuid,
    pub(crate) statistics_round_started: u64,
    pub(crate) encounters: crate::encounters::Encounters,
    pub(crate) mission: Option<crate::mission::MissionRun>,
    /// Shared foundry gates; connected mission progress remains in MissionRun.
    pub(crate) foundry: Option<crate::mission::m13::Progress>,
    pub(crate) walker: Option<walker::Walker>,
    /// Offline recordings opt into stable entity identities. Live sessions keep
    /// UUIDv4; identity allocation must not consume the gameplay random stream.
    replay_id_counter: Option<u128>,
    /// Deterministic random state. Seeded from `seed()`; every draw in the sim
    /// goes through it, so a run can be reproduced and two runs compared.
    /// The generator lives here rather than in a crate so the value stream
    /// cannot change under a dependency upgrade.
    pub rng_state: u64,
    /// The seed last passed to `seed()`. A campaign retry derives its own
    /// stream from it, the run id and the attempt (`retry_seed`).
    seed_base: u64,
    pub tick: u64,
    pub players: Vec<Player>,
    pub vehicles: Vec<crate::vehicles::Jeep>,
    pub events: Vec<GameEvent>,
    /// Private notes for requests this fighter sent that did not apply.
    input_ignored: Vec<(Uuid, GameEvent)>,
    /// The last weapon refusal told to this fighter, so a repeated request
    /// is not announced on every tick.
    weapon_refusal: HashMap<Uuid, (WeaponType, String)>,
    again_refusal: HashSet<Uuid>,
    vote_refusal: HashMap<Uuid, u32>,
    look_refusal: HashMap<Uuid, LookAt>,
    pub bots: Vec<BotController>,
    pub scores: HashMap<Uuid, u32>,
    /// Objective credits for the hold-Tab board (`sim::tally`).
    pub(crate) objective_tally: HashMap<Uuid, crate::protocol::ObjectiveTally>,
    pub round_state: RoundState,
    pub round_ticks: u32,
    pub round_number: u32,
    pub config: MatchConfig,
    /// Cleared each tick; filled when weapons fire this tick.
    pub shot_results: Vec<ShotResult>,
    /// Points still in flight. Omitted from the snapshot while empty.
    traveling_shots: Vec<traveling_shot::TravelingShot>,
    grenades: Vec<grenade::Grenade>,
    assessor_canisters: Vec<assessor::Canister>,
    rockets: Vec<rocket::Rocket>,
    mines: Vec<mine::Mine>,
    remote_mines: Vec<remote_mine::RemoteMine>,
    explosion_results: Vec<crate::protocol::ExplosionResult>,
    projectile_serial: u32,
    /// Participants actually damaged by a Paver work pulse, ever. Missions
    /// compare against their own entry value.
    pub(crate) paver_strip_hits: u64,
    /// Remaining ticks of Continuance compliance slow (0 = none).
    pub compliance_ticks_left: u32,
    /// Whether this Active round already fired its compliance ping.
    pub compliance_fired: bool,
    /// Living Compliance Drone player id (None if not spawned or already down).
    pub boss_id: Option<Uuid>,
    /// Whether this Active round already spawned its drone.
    pub boss_spawned: bool,
    /// Mid-map pads: weapons, health, armor (Solo Scrap + MP).
    pub pickups: Vec<ArenaPickup>,
    /// Sticky Host line while RoundState::Ended (MVP podium bumper for mid-join).
    pub ended_host_line: Option<String>,
    /// Sticky MVP name while Ended (structured mid-join rehydrate).
    pub ended_mvp: Option<String>,
    /// Sticky MVP frag count while Ended.
    pub ended_mvp_frags: Option<u32>,
    /// Sticky Warmup / mid-join Host line naming dialed-in rule bots (None = default league line).
    pub roster_host_line: Option<String>,
    /// Dialed-in rule-bot callsigns for Warmup / RoundStart Host drama.
    pub roster_names: Vec<String>,
    /// Active Scrap League scrap layout.
    pub map: crate::maps::RuntimeMap,
    /// When true, alternate map each start_round.
    pub map_rotate: bool,
    /// Built-in night list. Owns map and mode changes, so `map_rotate` stays off.
    playlist: bool,
    playlist_friendly_fire: bool,
    playlist_index: usize,
    /// A desk choice waits until the current show, including Sabotage, ends.
    queued_show: Option<playlist::PlaylistSlot>,
    /// Fighters that just respawned and their remaining shield ticks.
    pub spawn_shields: HashMap<Uuid, u32>,
    /// Recent hit volumes of ordinary fighters, for bounded hitscan rewind.
    hit_history: rewind::HitHistory,
    pub rewind_stats: rewind::RewindStats,
    /// Solo Broadcast Episode 0 (Calibration / Central Parking). Off for MP.
    pub solo_broadcast: SoloBroadcastEp0,
    /// Side frags this round in a team mode.
    pub team_scores: TeamScores,
    /// Flag captures; frags stay in team_scores.
    pub capture_scores: TeamScores,
    flags: Option<[ctf::Flag; 2]>,
    /// The Sabotage match on a Sabotage server; None in every other mode.
    pub(crate) sabotage: Option<sabotage::Sabotage>,
    pub(crate) conquest: Option<crate::protocol::ConquestState>,
    conquest_orders: conquest::coordination::Orders,
    /// The golden Railgun when the Golden Rail mutator is on.
    pub golden_rail: Option<GoldenRail>,
    /// Guns fragged fighters dropped, until taken or gone (`drops.rs`).
    pub dropped_guns: Vec<drops::DroppedGun>,
    drop_serial: u32,
    pub(crate) article_blade: Option<blade::ArticleBladePlinth>,
    reactions: ReactionState,
    /// Reactions called per kind across the session, so variants rotate.
    reaction_counts: [u32; HostReactionKind::ALL.len()],
    /// The tick a level clock turned into sudden death this round.
    pub(crate) sudden_death: Option<u64>,
    /// Fighters who asked for the next round while the podium shows.
    pub(crate) again: std::collections::BTreeSet<Uuid>,
    /// A Duel's running series while the same two fighters play on.
    pub(crate) duel_series: Option<podium::DuelSeries>,
    /// The last Duel round's [winner, loser], when it had one.
    pub(crate) duel_result: Option<[Uuid; 2]>,
    /// Watchers waiting for a Duel seat, by name, first in line first. The
    /// session owns the line (`session/queue.rs`).
    pub duel_queue: Vec<String>,
    /// Who has fragged whom, by callsign: the grudges rule bots hold and
    /// the book the Host reads at a Duel. A desktop host loads and saves it.
    pub(crate) head_to_head: crate::statistics::HeadToHead,
    /// The same book for this process only, never saved: the podium's
    /// nemesis and rivals are this session's.
    pub(crate) session_book: crate::statistics::HeadToHead,
    /// Roster maps a host has switched on for the rotation.
    pub(crate) rotation: vote::Rotation,
    /// The podium's map vote while a rotating round has ended.
    pub(crate) map_vote: Option<vote::MapVoteState>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Player {
    pub(crate) statistics: crate::statistics::CombatLedger,
    pub campaign: Option<crate::protocol::CampaignActor>,
    pub id: Uuid,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Vertical speed. Positive is upward, zero while standing.
    pub vy: f32,
    pub hp: i32,
    /// Scrap armor; absorbs damage before HP (0 on spawn/respawn).
    pub armor: i32,
    pub pending_action: Action,
    /// A press survives newer released input until one simulation tick observes it.
    jump_requested: bool,
    /// A dodge press, latched like a jump.
    dodge_requested: bool,
    /// Ticks before the next dodge is allowed.
    pub(crate) dodge_cooldown: u32,
    pub(crate) interaction_requested: bool,
    throw_requested: bool,
    grenade_cooldown: u32,
    place_requested: bool,
    mine_cooldown: u32,
    /// A reload press survives newer released input until one tick observes it.
    reload_requested: bool,
    /// A trigger press, latched like a reload: a press and release between two
    /// ticks still reaches the next tick, which consumes it whether or not the
    /// weapon can fire then (a cooldown or empty magazine drops it).
    fire_requested: bool,
    /// The press this tick consumed, read by the shot pass alongside held fire.
    fire_tap: bool,
    remote_place_requested: bool,
    remote_trigger_requested: bool,
    remote_cooldown: u32,
    pub fire_cooldown: u32,
    pub(crate) repeater_cycle: repeater::RepeaterCycle,
    /// Share of the weapon's dispersion cone a held trigger has opened.
    /// Zero after a pause, so a stopped first shot is exact. A run or a jump
    /// opens the cone through `movement_cone_share` even while this is zero.
    /// A mounted gun does not, and treading water counts as ground.
    pub(crate) bloom: f32,
    /// The selected arena weapon cannot fire before this tick. A later valid
    /// selection starts a fresh raise; input ownership changes keep the deadline.
    pub(crate) weapon_ready_at: Option<u64>,
    /// Ticks since this fighter's last hitscan shot, saturating.
    pub(crate) since_shot: u32,
    pub respawn_timer: Option<u32>,
    pub just_fired: bool,
    pub role: Role,
    pub weapon: WeaponType,
    pub(crate) last_non_blade_weapon: WeaponType,
    pub(crate) fire_latched: bool,
    pub inventory: crate::inventory::Inventory,
    bot_senses: bot_senses::BotSenses,
    /// Tick of last successful speak (rate limit).
    pub last_speak_tick: Option<u64>,
    /// Continuance Compliance Drone (no respawn, distinct silhouette).
    pub is_boss: bool,
    /// Within-round killstreak (resets on death and round boundaries).
    pub killstreak: u32,
    /// Round trip to the connection driving this fighter, in milliseconds,
    /// from the server's WebSocket pings. None for rule bots, campaign
    /// actors and a fighter whose connection has not answered yet.
    pub ping_ms: Option<u16>,
    /// Agent-set observe chip (never used for combat). Rule bots use BotController.
    pub display_behavior: Option<String>,
    /// Newest input sequence applied to this fighter, echoed in the Ack.
    pub last_input_seq: Option<u32>,
    /// Newest numbered human Action admitted before a movement tick. Kept
    /// across resume and respawn so a stale sample cannot replace live input.
    last_received_seq: Option<u32>,
    /// Ticks between this human's admitted view of other fighters and the
    /// tick that consumes its newest Action, unclamped. None without a
    /// valid `view_tick`, so the shot tests the present.
    view_lag: Option<f64>,
    movement_epoch: u64,
    last_movement_tick: Option<u64>,
    /// Horizontal velocity the movement step carries into the next tick.
    /// Participants keep momentum through it; it is the Ack's `vx`/`vz`.
    pub(crate) vx: f32,
    pub(crate) vz: f32,
    last_move_speed: f32,
    last_jump_input: bool,
    /// A worn coalition jetpack and its fuel. Issued by a mission owner; the
    /// live step burns and refills it.
    pub(crate) jetpack: Option<crate::movement::jetpack::Pack>,
    /// The last live step burned jetpack thrust.
    pub(crate) jet_thrusting: bool,
    /// Side in a team mode.
    pub team: Option<Team>,
    /// Lives left this round when lives are limited, the current one included.
    pub lives: Option<u8>,
    /// Out of lives: watches until the round ends.
    pub eliminated: bool,
    /// A parked resume pawn remains in the world but cannot touch objectives.
    pub(crate) detached: bool,
    /// Holds the golden Railgun.
    pub golden: bool,
    /// Resolved crouch. The key, or already short under a ceiling that will
    /// not take the standing body. Enemies, Notaries, and bosses stay tall.
    pub ducking: bool,
    /// Chosen at admission and fixed for the pawn's life: respawn, resume
    /// and continue keep it. Nothing in combat reads it.
    pub body: crate::protocol::BodyKind,
    /// Look and accent on that body: assigned at admission (the least-worn
    /// look unless a Hello asked for one) and kept like the body. Nothing in
    /// combat reads it.
    pub dress: crate::protocol::Dress,
}

impl Player {
    /// Tick when the currently raising weapon becomes ready to fire, if any.
    pub fn weapon_ready_at(&self) -> Option<u64> {
        self.weapon_ready_at
    }

    /// Horizontal distance to the currently visible opponent in this bot's
    /// bounded senses, if any.
    pub fn sensed_target_distance(&self) -> Option<f32> {
        self.bot_senses.visible_target_distance(self.x, self.z)
    }

    pub(crate) fn handling_event(
        &self,
        tick: u64,
        kind: crate::protocol::WeaponHandlingKind,
    ) -> GameEvent {
        GameEvent::WeaponHandling {
            player_id: self.id,
            tick,
            kind,
            position: [self.x, self.y - PLAYER_FLOOR_Y, self.z],
        }
    }
    /// Every live carried-weapon change, from a press or a found gun, shares
    /// the same raise. A fresh spawn kit is issued separately.
    pub(crate) fn select_weapon(&mut self, weapon: WeaponType, arena: bool, tick: u64) {
        if !self.inventory.select(self.weapon, weapon) || self.weapon == weapon {
            return;
        }
        self.repeater_cycle.reset();
        if self.fighter_model(arena) {
            self.weapon_ready_at = Some(tick.saturating_add(u64::from(weapon.raise_ticks())));
        } else {
            self.bloom = 0.0;
        }
        self.inventory.cancel_reload();
        if self.weapon != WeaponType::ArticleBlade {
            self.last_non_blade_weapon = self.weapon;
        }
        self.weapon = weapon;
    }

    pub(crate) fn platform_jump_requested(&self) -> bool {
        self.jump_requested || self.pending_action.jump
    }
    pub(crate) fn reset_movement_baseline(&mut self) {
        // A new body forgets who it was fighting; it still knows the map.
        self.bot_senses.forget_fighters();
        self.movement_epoch = self.movement_epoch.saturating_add(1);
        self.last_movement_tick = None;
        self.vx = 0.0;
        self.vz = 0.0;
        self.last_move_speed = 0.0;
        self.last_jump_input = false;
    }

    pub(crate) fn clear_input(&mut self) {
        self.repeater_cycle.reset();
        if self.weapon_ready_at.is_none() {
            self.bloom = 0.0;
        }
        self.view_lag = None;
        self.pending_action = Action::default();
        self.jump_requested = false;
        self.dodge_requested = false;
        self.interaction_requested = false;
        self.throw_requested = false;
        self.place_requested = false;
        self.reload_requested = false;
        self.fire_requested = false;
        self.fire_tap = false;
        self.ducking = false;
        self.remote_place_requested = false;
        self.remote_trigger_requested = false;
        self.fire_latched = false;
        self.reset_movement_baseline();
    }

    pub fn is_campaign_enemy(&self) -> bool {
        self.campaign
            .is_some_and(crate::protocol::CampaignActor::is_enemy)
    }

    pub fn is_campaign_companion(&self) -> bool {
        self.campaign
            .is_some_and(crate::protocol::CampaignActor::is_companion)
    }

    pub fn is_participant(&self) -> bool {
        !self.is_boss
            && self
                .campaign
                .is_none_or(crate::protocol::CampaignActor::is_participant)
    }

    /// Fighters of standing height. A Crawler, a Notary, and a boss stay as authored.
    pub(crate) fn duck_eligible(&self) -> bool {
        !self.is_boss
            && !self.is_campaign_enemy()
            && !crate::combat::is_flying(self.campaign)
            && crate::combat::target_height(self.campaign) + 0.01 >= crate::movement::BODY_HEIGHT
    }

    pub(crate) fn at_spawn(
        id: Uuid,
        name: String,
        role: Role,
        (x, z, yaw, floor): (f32, f32, f32, f32),
        policy: crate::protocol::EquipmentPolicy,
    ) -> Self {
        Self {
            campaign: None,
            statistics: Default::default(),
            id,
            name,
            role,
            x,
            z,
            yaw,
            y: PLAYER_FLOOR_Y + floor,
            pitch: 0.0,
            vy: 0.0,
            hp: PLAYER_MAX_HP,
            armor: 0,
            pending_action: Action::default(),
            jump_requested: false,
            dodge_requested: false,
            dodge_cooldown: 0,
            interaction_requested: false,
            throw_requested: false,
            grenade_cooldown: 0,
            place_requested: false,
            mine_cooldown: 0,
            reload_requested: false,
            fire_requested: false,
            fire_tap: false,
            remote_place_requested: false,
            remote_trigger_requested: false,
            remote_cooldown: 0,
            fire_cooldown: 0,
            repeater_cycle: repeater::RepeaterCycle::default(),
            bloom: 0.0,
            weapon_ready_at: None,
            since_shot: u32::MAX,
            respawn_timer: None,
            just_fired: false,
            weapon: if policy == crate::protocol::EquipmentPolicy::Discovery {
                WeaponType::Fists
            } else {
                WeaponType::default()
            },
            last_non_blade_weapon: if policy == crate::protocol::EquipmentPolicy::Discovery {
                WeaponType::Fists
            } else {
                WeaponType::default()
            },
            fire_latched: false,
            inventory: crate::inventory::Inventory::new(policy),
            bot_senses: bot_senses::BotSenses::default(),
            last_speak_tick: None,
            is_boss: false,
            killstreak: 0,
            ping_ms: None,
            display_behavior: None,
            last_input_seq: None,
            last_received_seq: None,
            view_lag: None,
            movement_epoch: 1,
            last_movement_tick: None,
            vx: 0.0,
            vz: 0.0,
            last_move_speed: 0.0,
            last_jump_input: false,
            jetpack: None,
            jet_thrusting: false,
            team: None,
            lives: None,
            eliminated: false,
            detached: false,
            golden: false,
            ducking: false,
            body: crate::protocol::BodyKind::Human,
            dress: crate::protocol::Dress::default(),
        }
    }

    /// Whether this body runs the arena fighter model: momentum, dodge, and
    /// first-shot accuracy with bloom. `arena` is `GameState::arena_feel`.
    pub(crate) fn fighter_model(&self, arena: bool) -> bool {
        arena && self.is_participant()
    }

    /// Takes part in arena scoring: not a boss, not a campaign combatant.
    fn contestant(&self) -> bool {
        !self.is_boss && self.campaign.is_none()
    }
}

/// Earliest common interval of horizontal body contact and vertical overlap.
/// Both bodies move during the tick; closest approach alone can choose the
/// wrong victim or miss a falling Crawler that overlaps later in the frame.
fn crawler_contact_time(
    crawler_from: [f32; 3],
    crawler_to: [f32; 3],
    target_from: [f32; 3],
    target_to: [f32; 3],
    target_height: f32,
) -> Option<f32> {
    attack_contact_time(
        crawler_from,
        crawler_to,
        target_from,
        target_to,
        crate::combat::CRAWLER_HEIGHT,
        target_height,
    )
}

fn attack_contact_time(
    crawler_from: [f32; 3],
    crawler_to: [f32; 3],
    target_from: [f32; 3],
    target_to: [f32; 3],
    attacker_height: f32,
    target_height: f32,
) -> Option<f32> {
    let dx = crawler_from[0] - target_from[0];
    let dz = crawler_from[2] - target_from[2];
    let vx = crawler_to[0] - crawler_from[0] - (target_to[0] - target_from[0]);
    let vz = crawler_to[2] - crawler_from[2] - (target_to[2] - target_from[2]);
    let radius = PLAYER_RADIUS * 2.0;
    let a = vx * vx + vz * vz;
    let b = 2.0 * (dx * vx + dz * vz);
    let c = dx * dx + dz * dz - radius * radius;
    let (mut entry, mut exit) = if a <= f32::EPSILON {
        if c > 0.0 {
            return None;
        }
        (0.0, 1.0)
    } else {
        let discriminant = b * b - 4.0 * a * c;
        if discriminant < 0.0 {
            return None;
        }
        let root = discriminant.sqrt();
        ((-b - root) / (2.0 * a), (-b + root) / (2.0 * a))
    };
    entry = entry.max(0.0);
    exit = exit.min(1.0);
    if entry > exit {
        return None;
    }

    let dy = crawler_from[1] - target_from[1];
    let vy = crawler_to[1] - crawler_from[1] - (target_to[1] - target_from[1]);
    let lower = -attacker_height + crate::movement::CONTACT_EPSILON;
    let upper = target_height - crate::movement::CONTACT_EPSILON;
    if vy.abs() <= f32::EPSILON {
        if dy < lower || dy > upper {
            return None;
        }
    } else {
        let low_at = (lower - dy) / vy;
        let high_at = (upper - dy) / vy;
        entry = entry.max(low_at.min(high_at));
        exit = exit.min(low_at.max(high_at));
    }
    (entry <= exit).then_some(entry)
}

#[cfg(test)]
mod crawler_contact_tests {
    use super::crawler_contact_time;

    #[test]
    fn first_body_entry_beats_an_earlier_closest_approach() {
        let crawler = ([0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        let already_touching = ([0.8, 0.0, 0.0], [4.2, 0.0, 0.0]);
        let later_touching = ([2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        let first = crawler_contact_time(
            crawler.0,
            crawler.1,
            already_touching.0,
            already_touching.1,
            1.8,
        )
        .unwrap();
        let second = crawler_contact_time(
            crawler.0,
            crawler.1,
            later_touching.0,
            later_touching.1,
            1.8,
        )
        .unwrap();
        assert_eq!(first, 0.0);
        assert!((second - 0.25).abs() < 0.0001);
    }

    #[test]
    fn falling_into_a_stationary_body_contacts_after_horizontal_entry() {
        let time = crawler_contact_time(
            [0.5, 2.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            1.8,
        )
        .unwrap();
        assert!((0.09..0.11).contains(&time));
        assert!(crawler_contact_time(
            [0.5, 3.0, 0.0],
            [0.5, 2.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            1.8,
        )
        .is_none());
    }
}

impl GameState {
    pub(crate) fn current_projectile_serial(&self) -> u32 {
        self.projectile_serial
    }
    /// Number fighters from one upward instead of drawing random ids, so a
    /// seeded match (a replay, a survey) repeats exactly. Call before anyone joins.
    pub fn use_replay_ids(&mut self) {
        assert!(
            self.players.is_empty(),
            "set replay identity policy before spawning"
        );
        self.replay_id_counter = Some(0);
        self.statistics_session = Uuid::nil();
    }

    pub(crate) fn replay_ids(&self) -> bool {
        self.replay_id_counter.is_some()
    }

    pub(crate) fn new_entity_id(&mut self) -> Uuid {
        match self.replay_id_counter.as_mut() {
            Some(counter) => {
                *counter += 1;
                Uuid::from_u128(*counter)
            }
            None => Uuid::new_v4(),
        }
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Fix the random stream. Two states with the same seed that are given the
    /// same inputs produce the same match.
    pub fn seed(&mut self, seed: u64) {
        self.seed_base = seed;
        self.restart_stream(seed);
    }

    /// Restart the random stream at `seed` without changing the seed a retry
    /// derives from.
    pub(crate) fn restart_stream(&mut self, seed: u64) {
        // Any non-zero state works; mixing keeps small seeds from starting cold.
        self.rng_state = seed ^ 0x9E37_79B9_7F4A_7C15;
        if self.rng_state == 0 {
            self.rng_state = 0x2545_F491_4F6C_DD1D;
        }
    }

    /// The seed last passed to `seed()` (zero if never seeded).
    pub fn seed_base(&self) -> u64 {
        self.seed_base
    }

    /// xorshift64star: one multiply and three shifts, a long period, and a
    /// value stream that belongs to this repository rather than to a crate.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A random number in `[0, 1)`, from the top 24 bits so it is uniform.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / (1u32 << 24) as f32
    }

    pub fn with_map(map: MapKind, map_rotate: bool) -> Self {
        Self {
            map: crate::maps::RuntimeMap::BuiltIn(map),
            map_rotate,
            pickups: map.pickups().into_iter().chain(map.scrap_pads()).collect(),
            ..Self::default()
        }
    }

    /// Authored missions and traversal have no arcade clock or escalation.
    pub fn with_authored_map(map: std::sync::Arc<crate::maps::AuthoredMap>) -> Self {
        let map = crate::maps::RuntimeMap::Authored(map);
        let foundry = map.m13_gates().map(crate::mission::m13::Progress::new);
        let walker = map.walker_geometry().as_ref().map(walker::Walker::new);
        let article_blade = map.article_blade_info().map(blade::ArticleBladePlinth::new);
        let mut state = Self {
            mission: crate::mission::MissionRun::new(&map),
            foundry,
            walker,
            article_blade,
            pickups: map.pickups(),
            map,
            round_state: RoundState::Active,
            round_number: 1,
            config: MatchConfig {
                frag_limit: None,
                time_limit_ticks: None,
                boss_spawn_ticks: None,
                compliance_ping_ticks: None,
                ..Default::default()
            },
            ..Default::default()
        };
        state.reset_vehicles();
        state
    }

    pub fn start_round(&mut self) {
        // Every body is placed afresh; no shot rewinds into the last round.
        self.hit_history.clear();
        let previous_winner = if self.round_number > 0 {
            self.ranked_scores().first().map(|p| p.name.clone())
        } else {
            None
        };

        // The night list and map rotation move first. Sabotage then records
        // who fell in the show that is actually about to start.
        let map_before = self.map.clone();
        self.advance_rotation();
        let map_changed = self.map != map_before;

        // A Sabotage match keeps frags across its rounds, and remembers who
        // fell in the last round: survivors carry their equipment forward.
        let sabotage_new_match = self.sabotage_new_match();
        let carried_frags =
            (self.sabotage.is_some() && !sabotage_new_match).then(|| self.scores.clone());
        let fallen: std::collections::HashSet<Uuid> = self
            .players
            .iter()
            .filter(|p| p.eliminated || p.hp <= 0 || p.respawn_timer.is_some())
            .map(|p| p.id)
            .collect();
        let rematch = self.round_number > 0;
        self.round_number += 1;
        self.statistics_round_started = self.tick;
        self.round_state = RoundState::Active;
        self.round_ticks = 0;
        self.scores.clear();
        if carried_frags.is_none() {
            self.objective_tally.clear();
        }
        self.clear_traveling_shots();
        self.compliance_fired = false;
        self.compliance_ticks_left = 0;
        self.clear_boss();
        if self.solo_broadcast.enabled {
            self.solo_broadcast.nods_cleared = 0;
            self.solo_broadcast.jammer_seized = false;
            self.solo_broadcast.phase = EpisodePhase::Nods;
            self.solo_broadcast.started = false;
            self.solo_broadcast.host_line = Some(episode0_host_line_cold_open());
            self.relabel_rule_bots_as_nods();
        }
        self.reset_pickups();
        self.ended_host_line = None;
        self.ended_mvp = None;
        self.ended_mvp_frags = None;
        self.team_scores = TeamScores::default();
        self.reset_ctf();
        self.reset_conquest();
        self.reactions = ReactionState::default();
        self.sudden_death = None;
        self.again.clear();

        let lives = self.config.rules.lives();
        let mut revive = Vec::new();
        let sabotage = self.sabotage.is_some();
        for player in &mut self.players {
            player.reset_movement_baseline();
            let frags = carried_frags
                .as_ref()
                .and_then(|scores| scores.get(&player.id).copied())
                .unwrap_or(0);
            self.scores.insert(player.id, frags);
            player.killstreak = 0;
            player.statistics.begin(self.tick);
            // The golden Railgun returns to its pad every round.
            player.golden = false;
            if player.contestant() {
                player.lives = lives;
            }
            // A map change leaves a living fighter inside the old geometry.
            // Sabotage places its own side spawns and must not be moved twice.
            // A fighter still down from the last round's final frag starts
            // the new one alive with everybody else, so a rematch never opens
            // on one side's respawn clock. After a finished free-for-all or
            // Duel round everybody starts again from a spawn at full health,
            // never on last round's leftovers.
            let eliminated = std::mem::take(&mut player.eliminated);
            let down = player.contestant() && (player.hp <= 0 || player.respawn_timer.is_some());
            if !sabotage && (eliminated || down || (map_changed || rematch) && player.contestant())
            {
                revive.push(player.id);
            }
        }
        for id in revive {
            self.do_respawn(id);
        }
        // A free-for-all round starts every fighter on the Pistol again; last
        // round's Railgun stays in last round.
        if self.sidearm_start() {
            let ids: Vec<Uuid> = self
                .players
                .iter()
                .filter(|p| p.contestant())
                .map(|p| p.id)
                .collect();
            for id in ids {
                self.issue_kit(id);
            }
        }
        if sabotage {
            self.begin_sabotage_round();
        }
        if self.config.rules.teams() {
            self.balance_teams();
        }
        if sabotage {
            self.place_sabotage_round(&fallen, sabotage_new_match);
        }

        let players: Vec<String> = self.players.iter().map(|p| p.name.clone()).collect();

        self.events.push(GameEvent::RoundStart {
            round_number: self.round_number,
            frag_limit: self.config.frag_limit,
            time_limit: self.config.time_limit_ticks.map(|t| t / 20),
            players,
            previous_winner,
            mode_name: default_mode_name(),
            playlist: self.display_map_name(),
            host_line: if self.solo_broadcast.enabled {
                episode0_host_line_cold_open()
            } else if let Some(line) = self.duel_open_line() {
                line
            } else if let Some(line) = self.duel_intro_line() {
                line
            } else {
                round_open_host_line(self.map.name(), &self.roster_names)
            },
            rules: self.wire_rules(),
        });

        tracing::info!(
            "Round {} started ({}, frag_limit: {:?}, time_limit: {:?}s)",
            self.round_number,
            self.config.rules.name(),
            self.config.frag_limit,
            self.config.time_limit_ticks.map(|t| t / 20)
        );
    }

    /// Start a round the way the live game clock does: Warmup running out, or
    /// the post-round intermission running out. A respawn has always shielded
    /// a fighter for `SPAWN_SHIELD_TICKS` the instant it puts them back in
    /// danger; a round opening is the same moment, for every fighter still
    /// waiting in Warmup, but nothing granted it the same shield. On a dense
    /// roster the nearest opponent can be one open pocket away, well inside
    /// rail reach, so two bots that each beeline for the other close the gap
    /// and trade a kill inside the two-second safe window this shield covers.
    /// That is what let two of Reclamation Gulch's twelve fighters die at the
    /// opening: adjacent spawn pockets on that ring sit about 36 m apart, and
    /// the roster packs enough of them that some pair always is. Tests that
    /// call `start_round` directly to stage a scenario skip this on purpose:
    /// they are not exercising the game clock's own opening.
    fn open_round(&mut self) {
        self.start_round();
        for player in &self.players {
            if player.contestant() {
                self.spawn_shields.insert(player.id, SPAWN_SHIELD_TICKS);
            }
        }
    }

    fn ranked_scores(&self) -> Vec<PlayerScore> {
        let mut final_scores: Vec<PlayerScore> = self
            .scores
            .iter()
            .filter_map(|(id, &score)| {
                self.players
                    .iter()
                    .find(|p| p.id == *id)
                    .map(|p| PlayerScore {
                        name: p.name.clone(),
                        score,
                    })
            })
            .collect();

        // HashMap iteration must not pick the podium or order tied scores.
        // Alphabetical callsign order is the stable presentation tiebreak.
        final_scores.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
        final_scores
    }

    pub fn end_round(&mut self, reason: String) {
        self.finish_round(reason, None);
    }

    fn finish_round(&mut self, reason: String, standing: Option<Standing>) {
        self.clear_traveling_shots();
        // Dismiss a live drone before podium so Ended mid-join is not soft-prisoned
        // with compliance_drone pressure and MCP gets boss_down (killer null).
        self.wipe_boss_for_round_end();
        let final_scores = self.ranked_scores();
        // A level Duel has no winner: the callsign order that sorts a tie on
        // a free-for-all podium would otherwise crown one of two people for
        // a draw (a goalless Duel named its MVP). Free-for-all keeps it.
        let decided = self.config.rules.mode() != crate::protocol::GameMode::Duel
            || final_scores.first().is_some_and(|top| {
                top.score > 0
                    && final_scores
                        .get(1)
                        .is_none_or(|next| next.score < top.score)
            });
        let (mut winner, mut winner_score) = final_scores
            .first()
            .filter(|_| decided)
            .map(|score| (score.name.clone(), score.score))
            .unzip();

        // MVP is top score / frags (same selection as winner).
        let mvp = winner.clone();
        let mvp_frags = winner_score;
        if self.config.rules.mode().objective() {
            winner = None;
            winner_score = None;
        }
        let teams = self.config.rules.teams();
        let winning_team = match &standing {
            Some(Standing::Side(side)) => *side,
            _ if self.config.rules.mode() == crate::protocol::GameMode::Ctf => {
                self.capture_scores.leader()
            }
            _ if self.conquest.is_some() => self
                .conquest
                .as_ref()
                .and_then(|state| state.tickets.leader()),
            _ if teams => self.team_scores.leader(),
            _ => None,
        };
        self.settle_duel(match &standing {
            Some(Standing::Fighter(survivor)) => survivor.as_deref(),
            _ => None,
        });
        self.again.clear();
        if let Some(Standing::Fighter(survivor)) = &standing {
            winner_score = survivor
                .as_ref()
                .and_then(|name| final_scores.iter().find(|s| &s.name == name))
                .map(|s| s.score);
            winner = survivor.clone();
        }
        let host_line = match (&standing, &mvp, mvp_frags) {
            _ if self.sabotage.is_some() => self
                .sabotage_host_line(winning_team)
                .unwrap_or_else(empty_mvp_host_line),
            _ if self.config.rules.mode() == crate::protocol::GameMode::Ctf => format!(
                "HOST: FLAG ROUND. UNION {} : {} FREE COALITION.",
                self.capture_scores.union, self.capture_scores.coalition
            ),
            _ if self.conquest.is_some() => {
                let tickets = self.conquest.as_ref().expect("Conquest state").tickets;
                format!(
                    "HOST: ISLAND SECURED. UNION {} : {} FREE COALITION TICKETS.",
                    tickets.union, tickets.coalition
                )
            }
            _ if teams => crate::protocol::team_round_host_line(winning_team, self.team_scores),
            (Some(Standing::Fighter(survivor)), _, _) => {
                crate::protocol::last_fighter_host_line(survivor.as_deref())
            }
            (_, Some(name), Some(frags)) => mvp_host_line(name, frags),
            _ => empty_mvp_host_line(),
        };
        self.ended_host_line = Some(host_line.clone());
        self.ended_mvp = mvp.clone();
        self.ended_mvp_frags = mvp_frags;

        self.round_state = RoundState::Ended;
        self.round_ticks = 0;
        for player in &mut self.players {
            player.killstreak = 0;
        }
        self.open_map_vote();

        self.events.push(GameEvent::RoundEnd {
            winner: winner.clone(),
            reason: reason.clone(),
            final_scores,
            winner_score,
            mvp: mvp.clone(),
            mvp_frags,
            host_line: host_line.clone(),
            winning_team,
            team_scores: (self.config.rules.mode() == crate::protocol::GameMode::Tdm)
                .then_some(self.team_scores),
            capture_scores: (self.config.rules.mode() == crate::protocol::GameMode::Ctf)
                .then_some(self.capture_scores),
            sabotage: self.sabotage.as_ref().and_then(|sab| sab.result.clone()),
        });

        tracing::info!(
            "Round {} ended: {} (mvp: {:?}, frags: {:?}{})",
            self.round_number,
            reason,
            mvp,
            mvp_frags,
            match self.config.rules.mode() {
                crate::protocol::GameMode::Ctf => format!(
                    ", captures union {} coalition {}, winner {:?}",
                    self.capture_scores.union, self.capture_scores.coalition, winning_team
                ),
                crate::protocol::GameMode::Tdm => format!(
                    ", frags union {} coalition {}, winner {:?}",
                    self.team_scores.union, self.team_scores.coalition, winning_team
                ),
                crate::protocol::GameMode::Sabotage => self
                    .sabotage
                    .as_ref()
                    .and_then(|sab| sab.result.as_ref())
                    .map(|result| format!(
                        ", round {} {:?}, rounds union {} coalition {}, winner {:?}{}",
                        result.round,
                        result.reason,
                        result.score.union,
                        result.score.coalition,
                        winning_team,
                        if result.match_over {
                            ", match over"
                        } else {
                            ""
                        }
                    ))
                    .unwrap_or_default(),
                crate::protocol::GameMode::Conquest => format!(
                    ", tickets {:?}",
                    self.conquest.as_ref().map(|state| state.tickets)
                ),
                crate::protocol::GameMode::Ffa | crate::protocol::GameMode::Duel => String::new(),
            }
        );
    }

    /// Fighter seats when the rules cap them: ten in five versus five
    /// Sabotage, two in a Duel. Rule bots and people share them.
    pub(crate) fn fighter_seats(&self) -> Option<usize> {
        if self.config.rules.mode() == crate::protocol::GameMode::Sabotage
            && self.config.sabotage.five_vs_five
        {
            return Some(10);
        }
        self.config.rules.mode().seats()
    }

    pub fn add_player(&mut self, id: Uuid, name: String, role: Role) {
        self.add_player_with_body(id, name, role, crate::protocol::BodyKind::Human);
    }

    /// The least-worn look for `body` among the participants already in the
    /// world, so a lobby of bots and agents is never a row of clones.
    pub(crate) fn least_worn_look(&self, body: crate::protocol::BodyKind) -> u8 {
        crate::protocol::Dress::least_worn(
            body,
            self.players
                .iter()
                .filter(|player| player.is_participant() && player.body == body)
                .filter_map(|player| player.dress.look),
        )
    }

    /// A participant's requested look and accent. A look its body lacks keeps
    /// the assigned one. A campaign run's owner wears the dress the run first
    /// bound, and binds this one when the run has none yet.
    pub fn dress_player(&mut self, id: Uuid, request: crate::protocol::Dress) {
        let Some(index) = self.players.iter().position(|player| player.id == id) else {
            return;
        };
        if !self.players[index].is_participant() {
            return;
        }
        if let Some(bound) = self.campaign_run_dress_for(id) {
            self.players[index].dress = bound;
            return;
        }
        let player = &mut self.players[index];
        if let Some(look) = request.look_for(player.body) {
            player.dress.look = Some(look);
        }
        player.dress.accent = request.accent;
        let dress = player.dress;
        self.bind_campaign_run_dress(id, dress);
    }

    /// Arm magazines for a human who joined at the reload contract, then keep
    /// a just-captured campaign entry on that same equipment.
    pub fn arm_joined_magazines(&mut self, id: Uuid) {
        let Some(player) = self.players.iter_mut().find(|player| player.id == id) else {
            return;
        };
        if player.role != Role::Human {
            return;
        }
        player.inventory.arm_magazines();
        self.refresh_campaign_entry_equipment(id);
    }

    /// Admit a participant with its chosen body. The body changes nothing the
    /// simulation decides: side, spawn, equipment and lives ignore it.
    pub fn add_player_with_body(
        &mut self,
        id: Uuid,
        name: String,
        role: Role,
        body: crate::protocol::BodyKind,
    ) {
        if self.fighter_seats().is_some_and(|seats| {
            self.players
                .iter()
                .filter(|player| player.contestant())
                .count()
                >= seats
        }) {
            return;
        }
        if !self.admit_campaign_owner(id) {
            return;
        }
        let team = self.joining_team();
        let angle = (self.players.len() as f32) * (2.0 * PI / 8.0);
        // Warmup is placement for the opening fight. It needs the same cover
        // and clearance policy as a live join, even before weapons activate.
        // A side always spawns in its own half. Preserve a lone opening's
        // placement unless the current collision world has obstructed it.
        let select = team.is_some()
            || self
                .players
                .iter()
                .any(|other| other.respawn_timer.is_none());
        let spawn = self.select_spawn(id, team, (!select).then_some(angle));
        let mut player = Player::at_spawn(
            id,
            name,
            role,
            spawn.unwrap_or_else(|| self.spawn_at_angle(angle)),
            self.equipment_policy(),
        );
        // Keep an admitted seat while an obstructed world waits for room.
        // The ordinary respawn path retries without presenting a live body.
        if spawn.is_none() {
            player.hp = 0;
            player.respawn_timer = Some(1);
        }
        player.body = body;
        player.dress = crate::protocol::Dress {
            look: Some(self.least_worn_look(body)),
            accent: None,
        };
        if self.map.is_campaign() {
            player.campaign = Some(crate::protocol::CampaignActor::Participant {});
        } else {
            player.team = team;
            // A join, and a reconnect, which is a new participant, start on
            // the same kit as a respawn.
            let (inventory, weapon) = self.fresh_inventory();
            player.inventory = inventory;
            player.weapon = weapon;
            player.last_non_blade_weapon = weapon;
            // A fighter who joins a live round enters with one life.
            player.lives = self.config.rules.lives().map(|lives| {
                if self.round_state == RoundState::Active {
                    1
                } else {
                    lives
                }
            });
        }
        self.restore_campaign_owner(&mut player)
            .expect("validated campaign owner equipment must restore");
        // A run that bound another body keeps its look inside that body.
        if player.dress.look_for(player.body).is_none() {
            player.dress.look = Some(self.least_worn_look(player.body));
        }
        player.statistics.begin(self.tick);
        self.players.push(player);

        self.scores.entry(id).or_insert(0);
        self.admit_sabotage_joiner(id);
    }

    pub(crate) fn spawn_campaign_enemy(&mut self, placement: &crate::maps::EnemyPlacement) -> Uuid {
        use crate::protocol::{CampaignActor, EnemyPhase, EquipmentPolicy};
        let id = self.new_entity_id();
        let [x, floor, z] = placement.feet;
        let mut player = Player::at_spawn(
            id,
            placement.id.clone(),
            Role::Agent,
            (x, z, placement.yaw, floor),
            EquipmentPolicy::Discovery,
        );
        let (hp, weapon) = crate::encounters::enemy_body(placement.kind);
        player.hp = hp;
        player.armor = i32::from(placement.armor.unwrap_or(0));
        player.weapon = weapon;
        player.inventory.grant_weapon(weapon);
        player.campaign = Some(CampaignActor::Hostile {
            kind: placement.kind,
            phase: EnemyPhase::Idle,
            phase_started: self.tick,
            phase_ends: self.tick,
            seated: placement.seated,
            mast_broken: false,
            control: placement.control,
        });
        self.players.push(player);
        id
    }

    pub(crate) fn spawn_m02_companion(&mut self) -> Option<Uuid> {
        self.map.m02_objectives()?;
        self.spawn_campaign_companion(crate::mission::LATCH_SECOND_FEET, true)
    }

    pub(crate) fn spawn_campaign_companion(
        &mut self,
        feet: [f32; 3],
        releasing: bool,
    ) -> Option<Uuid> {
        use crate::protocol::{CampaignActor, CompanionKind, CompanionPhase, EquipmentPolicy};
        if self.players.iter().any(Player::is_campaign_companion) {
            return None;
        }
        let id = self.new_entity_id();
        let [x, floor, z] = feet;
        let mut player = Player::at_spawn(
            id,
            "Latch".into(),
            Role::Agent,
            (x, z, std::f32::consts::PI, floor),
            EquipmentPolicy::Discovery,
        );
        player.weapon = WeaponType::Tack;
        player.inventory.grant_weapon(WeaponType::Tack);
        player.campaign = Some(CampaignActor::Companion {
            kind: CompanionKind::Latch,
            phase: if releasing {
                CompanionPhase::Releasing
            } else {
                CompanionPhase::Following
            },
            phase_started: self.tick,
        });
        self.players.push(player);
        Some(id)
    }

    fn update_m02_companion_phase(&mut self) {
        use crate::protocol::{CampaignActor, CompanionPhase};
        for player in &mut self.players {
            if let Some(CampaignActor::Companion {
                kind,
                phase: CompanionPhase::Releasing,
                phase_started,
            }) = player.campaign
            {
                if self.tick.saturating_sub(phase_started) >= crate::mission::LATCH_RELEASE_TICKS {
                    player.campaign = Some(CampaignActor::Companion {
                        kind,
                        phase: CompanionPhase::Following,
                        phase_started: self.tick,
                    });
                }
            }
        }
    }

    pub(crate) fn owns_committed_devices(&self, id: Uuid) -> bool {
        self.grenades.iter().any(|grenade| grenade.owner_id == id)
            || self.mines.iter().any(|mine| mine.owner_id == id)
            || self.rockets.iter().any(|rocket| rocket.owner_id == id)
    }

    pub fn remove_player(&mut self, id: Uuid) {
        for jeep in &mut self.vehicles {
            jeep.release(id);
        }
        self.drop_flag_from(id);
        self.drop_charge_from(id);
        if let Some(player) = self.players.iter().find(|p| p.id == id) {
            if player.role == Role::Human {
                tracing::info!("Human player left, bots keep fighting");
            }
        }
        self.return_golden_rail_from(id);
        if let Some(blade) = self.article_blade.as_mut() {
            blade.on_player_leave(id, self.tick);
        }
        self.players.retain(|p| p.id != id);
        self.grenades.retain(|grenade| grenade.owner_id != id);
        self.assessor_canisters
            .retain(|canister| canister.owner_id() != id);
        self.rockets.retain(|rocket| rocket.owner_id != id);
        self.mines.retain(|mine| mine.owner_id != id);
        self.remote_mines.retain(|mine| mine.state().owner_id != id);
        self.scores.remove(&id);
        self.weapon_refusal.remove(&id);
        self.again_refusal.remove(&id);
        self.vote_refusal.remove(&id);
        self.look_refusal.remove(&id);
        self.input_ignored.retain(|(player, _)| *player != id);
        self.refresh_mission_readiness();
        self.update_encounters();
    }

    pub fn set_action(&mut self, id: Uuid, action: Action) {
        self.set_actor_action(id, action, false);
    }

    pub(crate) fn set_companion_action(&mut self, id: Uuid, action: Action) {
        self.set_actor_action(id, action, true);
    }

    /// Admit one numbered human sample, or refuse it before any side effect.
    ///
    /// A repeated, older, or unnumbered sample after a numbered one must not
    /// change a ballot, a ready-up, or the body. The number is consumed even
    /// while the fighter is eliminated or waiting, so a podium press still
    /// counts and cannot be replayed into the next life.
    fn admit_human_sample(&mut self, id: Uuid, seq: Option<u32>, companion_intent: bool) -> bool {
        let Some(player) = self.players.iter_mut().find(|p| p.id == id) else {
            return true;
        };
        if player.is_campaign_companion() != companion_intent || player.role != Role::Human {
            return true;
        }
        match (seq, player.last_received_seq) {
            (Some(incoming), Some(previous)) => {
                let distance = incoming.wrapping_sub(previous);
                if distance == 0 || distance >= (1_u32 << 31) {
                    return false;
                }
                player.last_received_seq = Some(incoming);
                true
            }
            (Some(incoming), None) => {
                player.last_received_seq = Some(incoming);
                true
            }
            // A legacy human that never numbered inputs still plays.
            // Once numbered, a mixed unnumbered Action cannot have a
            // replayable selected sequence and must not change input.
            (None, Some(_)) => false,
            (None, None) => true,
        }
    }

    fn set_actor_action(&mut self, id: Uuid, mut action: Action, companion_intent: bool) {
        if !self.admit_human_sample(id, action.seq, companion_intent) {
            return;
        }
        // The podium's ready-up counts before anything about this body: an
        // eliminated or waiting fighter can still ask for the next round.
        if action.again && !companion_intent {
            if self.note_again(id) {
                self.again_refusal.remove(&id);
            } else {
                self.note_again_ignored(id);
            }
        }
        if let Some(map_id) = action.vote.filter(|_| !companion_intent) {
            if let Some(reason) = self.note_vote(id, map_id) {
                self.note_vote_ignored(id, map_id, reason);
            } else {
                self.vote_refusal.remove(&id);
            }
        }
        enum Gate {
            Skip,
            Down {
                weapon: Option<WeaponType>,
                look: Option<LookAt>,
            },
            Apply,
        }
        let gate = {
            let Some(player) = self.players.iter_mut().find(|p| p.id == id) else {
                return;
            };
            if player.is_campaign_companion() != companion_intent {
                Gate::Skip
            } else if player.eliminated
                || !crate::mission::actor_active(self.mission.as_ref(), player.id, player.campaign)
            {
                let weapon = action.weapon_swap;
                let look = action.look_at.clone();
                if player.eliminated {
                    player.clear_input();
                    player.just_fired = false;
                }
                Gate::Down { weapon, look }
            } else {
                Gate::Apply
            }
        };
        match gate {
            Gate::Skip => return,
            Gate::Down { weapon, look } => {
                if let Some(weapon) = weapon {
                    self.note_weapon_refusal(
                        id,
                        weapon,
                        "weapon selection is ignored while this body cannot act",
                    );
                }
                if let Some(look) = look {
                    self.note_look_miss(id, &look, "look_at is ignored while this body cannot act");
                }
                return;
            }
            Gate::Apply => {}
        }
        let waiting_weapon = {
            let Some(player) = self.players.iter_mut().find(|p| p.id == id) else {
                return;
            };
            if player.role == Role::Human {
                // The view rides with the Action that carried it. A refused
                // or absent view means this input's shots test the present.
                player.view_lag = match action
                    .view_tick
                    .map(|view| rewind::admit_view(view, self.tick))
                {
                    Some(Ok(lag)) => {
                        self.rewind_stats.accepted += 1;
                        Some(lag)
                    }
                    Some(Err(refusal)) => {
                        self.rewind_stats.refused += 1;
                        tracing::debug!(player = %player.id, ?refusal, "view tick refused");
                        None
                    }
                    None => None,
                };
            }
            // Only a human client draws others on a delayed timeline.
            action.view_tick = None;
            if player.respawn_timer.is_some() {
                // Awaiting respawn: keep only the newest held state. Presses
                // made while dead are not queued into the next life, and a
                // trigger held now must be released after the respawn.
                let waiting = action.weapon_swap.take();
                action.seat = None;
                player.fire_latched = action.fire;
                player.fire_requested = false;
                player.pending_action = action;
                waiting
            } else {
                // Continuous input takes the newest value. A discrete weapon choice
                // must survive later frames until the simulation consumes it.
                action.weapon_swap = action.weapon_swap.or(player.pending_action.weapon_swap);
                action.seat = action.seat.or(player.pending_action.seat);
                player.jump_requested |= action.jump;
                player.dodge_requested |= action.dodge && !player.pending_action.dodge;
                player.interaction_requested |= action.interact && !player.pending_action.interact;
                player.throw_requested |=
                    action.throw_grenade && !player.pending_action.throw_grenade;
                player.place_requested |= action.place_mine && !player.pending_action.place_mine;
                player.reload_requested |= action.reload && !player.pending_action.reload;
                player.fire_requested |= action.fire && !player.pending_action.fire;
                player.remote_place_requested |=
                    action.place_remote_mine && !player.pending_action.place_remote_mine;
                player.remote_trigger_requested |=
                    action.trigger_remote_mines && !player.pending_action.trigger_remote_mines;
                player.pending_action = action;
                None
            }
        };
        if let Some(weapon) = waiting_weapon {
            self.note_weapon_refusal(
                id,
                weapon,
                "weapon selection is ignored while this body cannot act",
            );
        }
    }

    /// Max Unicode scalars for an Agent display-behavior chip.
    pub const DISPLAY_BEHAVIOR_MAX_CHARS: usize = 32;

    /// Set observe-only behavior label for an Agent. Ignores humans, spectators,
    /// rule bots (players with a BotController), empty/overlong/control text.
    /// Never influences combat.
    pub fn set_display_behavior(&mut self, id: Uuid, raw: &str) -> bool {
        if self.bots.iter().any(|b| b.player_id == id) {
            return false;
        }
        let trimmed: String = raw
            .trim()
            .chars()
            .take(Self::DISPLAY_BEHAVIOR_MAX_CHARS + 1)
            .collect();
        if trimmed.is_empty() || trimmed.chars().count() > Self::DISPLAY_BEHAVIOR_MAX_CHARS {
            return false;
        }
        if trimmed.chars().any(crate::protocol::text_char_blocks) {
            return false;
        }
        let Some(player) = self.players.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if player.role != Role::Agent {
            return false;
        }
        player.display_behavior = Some(trimmed);
        true
    }

    /// The arena's shape as a message.
    pub fn map_info(&self) -> ServerMessage {
        ServerMessage::MapInfo {
            article_blade: self.map.article_blade_info(),
            m04: self.map.m04_geometry(),
            m05: self.map.m05_geometry(),
            m06: self.map.m06_geometry(),
            m08: self.map.m08_geometry(),
            m07: self.map.m07_geometry(),
            m09: self.map.m09_geometry(),
            m10: self.map.m10_geometry(),
            m11: self.map.m11_geometry(),
            m12: self.map.m12_geometry(),
            m13: self.map.m13_geometry(),
            m14: self.map.m14_geometry(),
            m15: self.map.m15_geometry(),
            m16: self.map.m16_geometry(),
            m17: self.map.m17_geometry(),
            m18: self.map.m18_geometry(),
            m19: self.map.m19_geometry(),
            walker: self.map.walker_geometry(),
            m20: self.map.m20_geometry(),
            epilogue: self.map.epilogue_geometry(),
            m03: self.map.m03_geometry(),
            geometry_version: crate::protocol::geometry_version(&self.map.arena().solids),
            presentation: self.map.presentation(),
            mission: self.map.mission().cloned(),
            m02_objectives: self
                .map
                .m02_objectives()
                .and_then(|objectives| u8::try_from(objectives.len()).ok()),
            m02_side_ward: self.map.has_m02_side_ward(),
            map_id: self.map.id(),
            map_name: self.map.name().to_string(),
            half_extent: self.map.half_extent(),
            solids: self.map.solids(),
            rules: self.wire_rules(),
            sabotage: self.wire_sabotage_map(),
            water_regions: self.map.water_regions().to_vec(),
        }
    }

    /// The rule set for readers. Authored campaign maps have none.
    pub fn wire_rules(&self) -> Option<crate::protocol::MatchRules> {
        if self.map.is_authored() {
            return None;
        }
        let kit = self.start_kit()?;
        let mut rules = self.config.rules.wire(&self.config.sabotage);
        rules.start_kit = kit.weapons();
        Some(rules)
    }

    /// Replace the match rules and refit the pads they govern.
    pub fn apply_config(&mut self, config: MatchConfig) {
        self.config = config;
        self.reset_ctf();
        self.reset_conquest();
        self.reset_sabotage();
        self.reset_pickups();
    }

    /// Arena play (no campaign mission) uses the feel pass: participants run
    /// the fighter model and fire first shots exact. A campaign mission keeps
    /// the immediate 5 m/s step and the table cones its encounters, route
    /// proofs and rules revision were tuned against.
    pub(crate) fn arena_feel(&self) -> bool {
        self.mission.is_none()
    }

    /// One Ack per fighter whose client numbers its inputs. Built after a
    /// tick so the state it carries is the state that input produced.
    pub fn input_acks(&self) -> Vec<(Uuid, ServerMessage)> {
        let arena_feel = self.arena_feel();
        let movement_open = self.round_state == RoundState::Active
            && !self.mission_departed()
            && !self.campaign_run_frozen();
        self.players
            .iter()
            .filter(|p| p.role == Role::Human)
            .filter_map(|p| {
                p.last_input_seq.map(|seq| {
                    let applied = movement_open
                        && p.last_movement_tick == Some(self.tick)
                        && p.hp > 0
                        && p.respawn_timer.is_none()
                        && !p.eliminated;
                    (
                        p.id,
                        ServerMessage::Ack {
                            seq,
                            tick: self.tick,
                            x: p.x,
                            z: p.z,
                            yaw: p.yaw,
                            pitch: p.pitch,
                            movement: Some(crate::protocol::MovementAck {
                                // 2 is the fighter model, 1 the immediate step.
                                version: if p.fighter_model(arena_feel) { 2 } else { 1 },
                                epoch: p.movement_epoch,
                                applied,
                                y: p.y,
                                vx: if applied { p.vx } else { 0.0 },
                                vy: p.vy,
                                vz: if applied { p.vz } else { 0.0 },
                                effective_speed: if applied { p.last_move_speed } else { 0.0 },
                                jump_input: applied && p.last_jump_input,
                                dodge_cooldown: p.dodge_cooldown,
                                jet_fuel: p.jetpack.map(|pack| pack.fuel),
                            }),
                            respawn_ticks: p.respawn_timer.filter(|_| !p.eliminated),
                        },
                    )
                })
            })
            .collect()
    }

    pub fn tick(&mut self, dt: f32) {
        self.advance(dt);
        self.record_hit_history();
    }

    /// Keep this tick's ordinary fighter volumes, exactly as the snapshot
    /// that follows publishes them, for a later bounded rewind.
    fn record_hit_history(&mut self) {
        let mut history = std::mem::take(&mut self.hit_history);
        let bodies = self
            .players
            .iter()
            .filter(|p| p.campaign.is_none() && self.contact_eligible(p))
            .map(|p| rewind::Volume {
                id: p.id,
                feet: [p.x, p.y - PLAYER_FLOOR_Y, p.z],
                ducking: p.ducking,
                epoch: p.movement_epoch,
            });
        history.record(self.tick, bodies);
        self.hit_history = history;
    }

    /// Where each fighter is tested by a hitscan shot from `shooter_idx`:
    /// feet and stance, by player index. The present unless the shooter is a
    /// human with an admitted view, when ordinary fighters move back to that
    /// view, at most `MAX_REWIND_TICKS`, while their history is unbroken.
    /// None means every fighter is tested where it stands now.
    fn shot_volumes(&mut self, shooter_idx: usize) -> Option<Vec<([f32; 3], bool)>> {
        let lag = self.players[shooter_idx]
            .view_lag
            .filter(|_| self.players[shooter_idx].role == Role::Human)?;
        let mut volumes: Vec<([f32; 3], bool)> = self
            .players
            .iter()
            .map(|p| ([p.x, p.y - PLAYER_FLOOR_Y, p.z], p.ducking))
            .collect();
        let bound = rewind::MAX_REWIND_TICKS as f64;
        if lag > bound {
            self.rewind_stats.clamped += 1;
        }
        let view = self.tick as f64 - lag.min(bound);
        self.rewind_stats.rewinds += 1;
        for (index, target) in self.players.iter().enumerate() {
            // A seated rider stays with its vehicle, which is tested in the
            // present: rewinding the body alone would pull it out of cover
            // the shooter saw it inside.
            if index == shooter_idx
                || target.campaign.is_some()
                || !self.contact_eligible(target)
                || self.vehicle_seat(target.id).is_some()
            {
                continue;
            }
            let present = rewind::Volume {
                id: target.id,
                feet: volumes[index].0,
                ducking: target.ducking,
                epoch: target.movement_epoch,
            };
            match self.hit_history.volume_at(present, self.tick, view) {
                Some(volume) => volumes[index] = volume,
                None => self.rewind_stats.discontinuities += 1,
            }
        }
        Some(volumes)
    }

    /// Resolve one hitscan shot from `shooter_idx` as the next tick would,
    /// against an explicit arena and without moving anyone. The first
    /// pellet's struck fighter index.
    #[cfg(test)]
    pub(crate) fn hitscan_target_next_tick(
        &mut self,
        shooter_idx: usize,
        arena: &crate::movement::Arena,
    ) -> Option<usize> {
        self.tick += 1;
        let shot = self.check_hitscan(shooter_idx, arena, &[], &[]);
        shot.pellets.first().and_then(|pellet| pellet.target)
    }

    fn advance(&mut self, dt: f32) {
        self.tick += 1;
        self.update_m02_companion_phase();
        self.shot_results.clear();
        self.explosion_results.clear();
        self.spawn_shields.retain(|_, ticks| {
            *ticks = ticks.saturating_sub(1);
            *ticks > 0
        });
        // Do not clear events here. Join/leave are pushed from the net loop between
        // ticks; clearing would drop them before main broadcasts take_events().
        // take_events() in the game loop is the drain.

        match self.round_state {
            RoundState::Warmup => {
                self.round_ticks += 1;
                self.maybe_warmup_rule_bot_taunts();
                self.tick_solo_broadcast();
                if self.round_ticks >= self.config.warmup_ticks {
                    self.open_round();
                }
                return;
            }
            RoundState::Active => {
                self.round_ticks += 1;
                self.tick_solo_broadcast();

                if self.compliance_ticks_left > 0 {
                    self.compliance_ticks_left -= 1;
                }
                if !self.compliance_fired && self.config.rules.mode().pressure() {
                    if let Some(at) = self.config.compliance_ping_ticks {
                        if self.round_ticks >= at {
                            self.fire_compliance_ping();
                        }
                    }
                }
                if !self.boss_spawned
                    && !self.solo_broadcast.enabled
                    && self.config.rules.lives().is_none()
                    && self.config.rules.mode().pressure()
                {
                    if let Some(at) = self.config.boss_spawn_ticks {
                        if self.round_ticks >= at {
                            self.spawn_compliance_drone();
                        }
                    }
                }

                if let Some(time_limit) = self
                    .config
                    .time_limit_ticks
                    .filter(|_| self.sabotage.is_none())
                {
                    if self.round_ticks >= time_limit {
                        if self.solo_broadcast.enabled {
                            self.fail_episode("Calibration timed out".to_string());
                            return;
                        }
                        match self.sudden_death {
                            // The clock stays stopped until somebody scores.
                            Some(_) if !self.level_at_the_clock() => {
                                self.end_round("Sudden death decided".to_string());
                                return;
                            }
                            Some(since)
                                if self.tick.saturating_sub(since)
                                    >= u64::from(crate::rules::SUDDEN_DEATH_LIMIT_TICKS) =>
                            {
                                self.end_round("Level after sudden death".to_string());
                                return;
                            }
                            Some(_) => {}
                            None if self.level_at_the_clock() => self.begin_sudden_death(),
                            None => {
                                self.end_round("Time limit reached".to_string());
                                return;
                            }
                        }
                    }
                }

                if let Some(frag_limit) = self
                    .config
                    .frag_limit
                    .filter(|_| !self.config.rules.mode().objective())
                {
                    let max_score = if self.config.rules.teams() {
                        Some(self.team_scores.max())
                    } else {
                        self.scores.values().max().copied()
                    };
                    if max_score.is_some_and(|max_score| max_score >= frag_limit) {
                        self.end_round("Frag limit reached".to_string());
                        return;
                    }
                }

                if let Some(standing) = self.elimination().filter(|_| self.sabotage.is_none()) {
                    let reason = if self.config.rules.teams() {
                        "Last side standing"
                    } else {
                        "Last fighter standing"
                    };
                    self.finish_round(reason.to_string(), Some(standing));
                    return;
                }
                self.react_to_match_point();
            }
            RoundState::Ended => {
                self.round_ticks += 1;
                let delay = self
                    .sabotage_end_delay()
                    .unwrap_or(if self.map_vote.is_some() {
                        self.vote_window()
                    } else {
                        self.config.end_delay_ticks
                    });
                self.tick_map_vote();
                // The next round loads on its own clock, or at once when
                // everyone seated has asked for another.
                if self.round_ticks >= delay || self.again_ready() {
                    self.open_round();
                }
                return;
            }
        }

        self.update_encounters();
        if self.mission_departed() || self.campaign_run_frozen() {
            // A frozen continue never advances device fuses. Dead ownership
            // still retires Remote Mines immediately, without a late blast.
            self.retire_dead_remote_owners();
            for player in &mut self.players {
                player.just_fired = false;
            }
            return;
        }
        self.advance_m05_tram(dt);
        self.advance_foundry_lift(dt);
        self.tick_walker(dt);
        let map = self.map.clone();
        if map.m05_objectives().is_some() || self.foundry.is_some() || self.walker.is_some() {
            let arena = self.current_arena().into_owned();
            self.tick_active(dt, &arena);
        } else {
            self.tick_active(dt, map.arena());
        }
        self.update_campaign_checkpoint();
    }

    /// Publish the crouch before contact and movement read the body.
    /// `arena` is the movement world, so a vehicle hull keeps a duck the
    /// same way a low ceiling does. Prediction already fits against that hull.
    fn resolve_stances(&mut self, arena: &crate::movement::Arena, occupied: &[Uuid]) {
        for player in &mut self.players {
            if occupied.contains(&player.id) {
                continue;
            }
            let live = player.duck_eligible()
                && player.hp > 0
                && player.respawn_timer.is_none()
                && !player.eliminated
                && !player.detached;
            if !live {
                player.ducking = false;
                continue;
            }
            let feet = player.y - PLAYER_FLOOR_Y;
            let fits = arena.fits_height(player.x, player.z, feet, crate::movement::BODY_HEIGHT);
            player.ducking =
                crate::movement::ducked_stance(player.pending_action.duck, player.ducking, fits);
        }
    }

    /// Resolve the active frame against one immutable world. Movement and shots
    /// must consume the same volumes, including their lower vertical bounds.
    fn tick_active(&mut self, dt: f32, arena: &crate::movement::Arena) {
        self.tick_vehicles(dt, arena);
        let occupied: Vec<Uuid> = self
            .vehicles
            .iter()
            .flat_map(|v| [v.state.driver, v.state.gunner])
            .flatten()
            .collect();
        let vehicle_arena = (!self.vehicles.is_empty()).then(|| {
            let mut world = arena.clone();
            world.solids.extend(
                self.vehicles
                    .iter()
                    .map(|v| crate::vehicles::hull(&v.state)),
            );
            world
        });
        let movement_arena = vehicle_arena.as_ref().unwrap_or(arena);
        self.drain_plate();
        self.resolve_stances(movement_arena, &occupied);
        let mut respawn_ids = Vec::new();
        let contact_before = self.contact_bodies();
        let before: Vec<[f32; 3]> = self
            .players
            .iter()
            .map(|p| [p.x, p.y - PLAYER_FLOOR_Y, p.z])
            .collect();
        let move_speed = if self.compliance_ticks_left > 0 {
            MOVE_SPEED * 0.5
        } else {
            MOVE_SPEED
        };
        let arena_feel = self.arena_feel();
        // Sabotage muster: weapons are not live and nobody leaves the zone.
        self.hold_muster_fire();
        let muster = self.muster_hold();
        let mut accepted_weapons = Vec::new();
        let mut refused_weapons = Vec::new();
        let mut down_weapons = Vec::new();
        for player in &mut self.players {
            player.just_fired = false;
            // Consumed by this tick in every case: a dead, waiting, inactive or
            // eliminated body drops it rather than firing on a later life.
            let fire_requested = std::mem::take(&mut player.fire_requested);
            player.fire_tap = false;
            if player.eliminated {
                if let Some(weapon) = player.pending_action.weapon_swap {
                    down_weapons.push((player.id, weapon));
                }
                player.clear_input();
                continue;
            }
            if matches!(
                player.campaign,
                Some(CampaignActor::Companion {
                    phase: crate::protocol::CompanionPhase::Releasing,
                    ..
                })
            ) {
                continue;
            }
            if !crate::mission::actor_active(self.mission.as_ref(), player.id, player.campaign) {
                continue;
            }
            let jump_requested = std::mem::take(&mut player.jump_requested);
            let dodge_requested = std::mem::take(&mut player.dodge_requested);
            player.dodge_cooldown = player.dodge_cooldown.saturating_sub(1);

            if player.fire_cooldown > 0 {
                player.fire_cooldown -= 1;
            }
            // The cone recovers once the trigger has rested a little longer
            // than the weapon's cadence: a held trigger never recovers, a
            // deliberate tap rhythm does.
            player.since_shot = player.since_shot.saturating_add(1);
            if player
                .weapon_ready_at
                .is_some_and(|ready| self.tick >= ready)
            {
                player.weapon_ready_at = None;
                player.bloom = 0.0;
                player.since_shot = u32::MAX;
            }
            if player.weapon_ready_at.is_none()
                && player.since_shot
                    > player.weapon.cooldown_ticks() + crate::protocol::BLOOM_GRACE_TICKS
            {
                player.bloom = (player.bloom - crate::protocol::BLOOM_RECOVERY_PER_TICK).max(0.0);
            }
            player.grenade_cooldown = player.grenade_cooldown.saturating_sub(1);
            player.mine_cooldown = player.mine_cooldown.saturating_sub(1);
            player.remote_cooldown = player.remote_cooldown.saturating_sub(1);

            if let Some(timer) = player.respawn_timer.as_mut() {
                *timer = timer.saturating_sub(1);
                if *timer == 0 {
                    respawn_ids.push(player.id);
                }
                continue;
            }

            if player.hp <= 0 {
                player.weapon_ready_at = None;
                player.inventory.cancel_reload();
                continue;
            }

            player.statistics.alive_tick();
            if !player.pending_action.fire {
                player.fire_latched = false;
            }
            // A tap released before this tick still pulls the trigger once.
            // A trigger held into this life stays latched until released.
            player.fire_tap = fire_requested && !player.pending_action.fire;
            player.inventory.tick(player.pending_action.fire);
            player.inventory.finish_reload(self.tick);

            if let Some(new_weapon) = player.pending_action.weapon_swap.take() {
                if player.inventory.owns(new_weapon) {
                    player.select_weapon(new_weapon, arena_feel, self.tick);
                    accepted_weapons.push(player.id);
                } else {
                    refused_weapons.push((player.id, new_weapon));
                }
            }
            if std::mem::take(&mut player.reload_requested)
                && player.weapon_ready_at.is_none()
                && player.inventory.request_reload(player.weapon, self.tick)
            {
                self.events.push(
                    player.handling_event(
                        self.tick,
                        crate::protocol::WeaponHandlingKind::ReloadStart,
                    ),
                );
            }

            let action = &player.pending_action;

            if let Some(seq) = action.seq {
                player.last_input_seq = Some(seq);
            }

            // Client-owned yaw wins and is applied before the move, so the
            // fighter travels in the direction the client predicted for this
            // same input. Without it, the turn bits still turn at a fixed rate
            // after the move, which is how agents and older clients aim.
            let client_yaw = action.yaw.filter(|y| y.is_finite());
            if let Some(yaw) = client_yaw {
                player.yaw = crate::movement::normalize_yaw(yaw);
            }
            if let Some(pitch) = action.pitch.and_then(crate::combat::clamp_pitch) {
                player.pitch = pitch;
            }

            if occupied.contains(&player.id) {
                player.last_movement_tick = None;
                continue;
            }
            // Arena participants run the fighter model at the frozen top
            // speed. Campaign bodies, the participant included, and authored
            // actors keep the immediate step at the pace the encounters were
            // tuned against.
            let fighter = player.fighter_model(arena_feel);
            let move_speed = if fighter {
                move_speed
            } else {
                move_speed * crate::movement::ACTOR_REFERENCE_SPEED / MOVE_SPEED
                    * self
                        .encounters
                        .gait_for(player.id, player.campaign, self.tick)
            };
            if crate::combat::is_flying(player.campaign) {
                continue;
            }
            // Momentum only carries across consecutive moved ticks; a frozen,
            // seated or respawned body starts again from rest.
            let carried =
                fighter && self.tick > 0 && player.last_movement_tick == Some(self.tick - 1);
            let (carry_x, carry_z) = if carried {
                (player.vx, player.vz)
            } else {
                (0.0, 0.0)
            };
            let jump_input = action.jump || jump_requested;
            let dodge_input = fighter && dodge_requested && player.dodge_cooldown == 0;
            // The ack keeps the pre-duck speed. Prediction applies the scale
            // again from the resolved stance, so baking it here would halve twice.
            let travel = if player.ducking {
                move_speed * crate::movement::DUCK_SPEED_SCALE
            } else {
                move_speed
            };
            let body_height = if player.ducking {
                crate::movement::DUCK_HEIGHT
            } else {
                crate::combat::target_height(player.campaign)
            };
            let body = crate::movement::MoveState {
                x: player.x,
                z: player.z,
                y: player.y - PLAYER_FLOOR_Y,
                vx: carry_x,
                vz: carry_z,
                vy: player.vy,
                yaw: player.yaw,
            };
            let input = crate::movement::MoveInput {
                forward: action.forward,
                back: action.back,
                left: action.left,
                right: action.right,
                jump: jump_input,
                dodge: dodge_input,
                yaw: player.yaw,
                speed_scale: 1.0,
            };
            if dodge_input
                && crate::movement::water::dodge_applies(
                    &body,
                    &input,
                    movement_arena,
                    self.map.water_regions(),
                )
            {
                player.dodge_cooldown = crate::movement::DODGE_COOLDOWN_TICKS;
            }
            // Campaign gear: a worn jetpack steps through its own fuel model
            // (Planned Works); every other body takes its ordinary step.
            let moved = if let Some(pack) = player.jetpack {
                let (moved, pack, thrusting) = crate::movement::jetpack::live_step(
                    body,
                    &input,
                    travel,
                    dt,
                    movement_arena,
                    body_height,
                    self.map.water_regions(),
                    pack,
                    self.map.jetpack_ceiling(),
                );
                player.jetpack = Some(pack);
                player.jet_thrusting = thrusting;
                moved
            } else {
                crate::movement::water::step(
                    if fighter {
                        crate::movement::water::Model::Fighter
                    } else {
                        crate::movement::water::Model::Actor
                    },
                    body,
                    &input,
                    travel,
                    dt,
                    movement_arena,
                    body_height,
                    self.map.water_regions(),
                )
            };
            let held = muster.zip(player.team).is_some_and(|(layout, team)| {
                player.contestant()
                    && layout.in_muster(team.index(), player.x, player.z)
                    && !layout.in_muster(team.index(), moved.x, moved.z)
            });
            if !held {
                player.x = moved.x;
                player.z = moved.z;
            }
            player.y = PLAYER_FLOOR_Y + moved.y;
            player.vy = moved.vy;
            player.last_movement_tick = Some(self.tick);
            player.vx = if held { 0.0 } else { moved.vx };
            player.vz = if held { 0.0 } else { moved.vz };
            player.last_move_speed = move_speed;
            player.last_jump_input = jump_input;

            if client_yaw.is_none() {
                if action.turn_left {
                    player.yaw -= TURN_SPEED * dt;
                }
                if action.turn_right {
                    player.yaw += TURN_SPEED * dt;
                }
            }

            while player.yaw < 0.0 {
                player.yaw += 2.0 * PI;
            }
            while player.yaw >= 2.0 * PI {
                player.yaw -= 2.0 * PI;
            }
        }
        for id in accepted_weapons {
            self.weapon_refusal.remove(&id);
        }
        for (id, weapon) in refused_weapons {
            let wire = weapon_wire_id(weapon);
            self.note_weapon_refusal(id, weapon, &format!("weapon {wire} is not owned"));
        }
        for (id, weapon) in down_weapons {
            self.note_weapon_refusal(
                id,
                weapon,
                "weapon selection is ignored while this body cannot act",
            );
        }

        self.tick_foundry_hazards();
        // Commit leap contacts from actual server movement, including both
        // bodies' displacement this tick. Record before gunfire so a Crawler
        // shot on the same frame can still trade its already-landed contact.
        let crawler_contacts = self.crawler_contacts(&before, arena);
        self.resolve_player_contacts(contact_before, dt, arena);
        self.follow_vehicle_seats();
        let fallen: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter_map(|(index, p)| {
                (p.hp > 0
                    && crate::mission::actor_active(self.mission.as_ref(), p.id, p.campaign)
                    && self
                        .encounters
                        .enforcer_fell(p.id, [p.x, p.y - PLAYER_FLOOR_Y, p.z]))
                .then_some(index)
            })
            .collect();
        for index in fallen {
            // A real committed descent defeats this heavy suit. Resolve normal
            // self damage: it awards no invented participant frag or gun hit.
            let damage = self.players[index]
                .hp
                .saturating_add(self.players[index].armor);
            self.resolve_fighter_hit(index, index, damage, None);
            if self.players[index].hp <= 0 {
                self.note_m09_charge_fall();
            }
        }

        // Target intent takes precedence after movement, for every controller role.
        // Applied after movement/turn so agents can still strafe while locking aim.
        let look_intents: Vec<(Uuid, crate::protocol::LookAt)> = self
            .players
            .iter()
            .filter(|p| p.respawn_timer.is_none())
            .filter(|p| crate::mission::actor_active(self.mission.as_ref(), p.id, p.campaign))
            .filter_map(|p| p.pending_action.look_at.clone().map(|look| (p.id, look)))
            .collect();
        let look_solids = if look_intents.is_empty() {
            Vec::new()
        } else {
            self.current_arena().solids.clone()
        };
        let mut look_hits = Vec::new();
        let mut look_misses: Vec<(Uuid, LookAt, &'static str)> = Vec::new();
        for (aimer_id, look) in look_intents {
            let target_point: Option<[f32; 3]> = if let Some(pid) = look.player_id {
                let aimer = self.players.iter().find(|p| p.id == aimer_id);
                let eye = aimer.map(fighter_eye);
                let spread = aimer.map_or(0.0, |p| p.weapon.spread_radians());
                self.players
                    .iter()
                    .find(|p| {
                        p.id == pid
                            && p.hp > 0
                            && !p.eliminated
                            && p.respawn_timer.is_none()
                            && crate::mission::actor_active(self.mission.as_ref(), p.id, p.campaign)
                    })
                    .filter(|p| {
                        // Shared arcade rooms enforce visibility so `look_at.player_id`
                        // cannot act as a wallhack oracle against hidden or heard enemies.
                        if self.mission.is_some() {
                            return true;
                        }
                        let Some(aimer) = aimer else {
                            return false;
                        };
                        let same_team = aimer.team.is_some() && aimer.team == p.team;
                        let flag_carrier = self.flags.as_ref().is_some_and(|flags| {
                            flags.iter().any(|flag| flag.carrier == Some(p.id))
                        });
                        let charge_carrier = self.sabotage.as_ref().is_some_and(|sab| {
                            sab.charge
                                .as_ref()
                                .is_some_and(|charge| charge.carrier == Some(p.id))
                        });
                        let always_visible = p.id == aimer_id
                            || same_team
                            || p.campaign.is_some()
                            || !p.contestant()
                            || self.vehicle_seat(p.id).is_some()
                            || flag_carrier
                            || charge_carrier;
                        if always_visible {
                            return true;
                        }
                        let Some(eye) = eye else {
                            return false;
                        };
                        let feet = [p.x, p.y - PLAYER_FLOOR_Y, p.z];
                        let chest = crate::combat::aim_point_for(feet, p.campaign, p.ducking);
                        let crown = [
                            feet[0],
                            feet[1] + crate::combat::stance_eye(p.campaign, p.ducking) + 0.15,
                            feet[2],
                        ];
                        crate::combat::line_of_sight(eye, chest, &look_solids)
                            || crate::combat::line_of_sight(eye, crown, &look_solids)
                    })
                    .map(|p| {
                        let feet = [p.x, p.y - PLAYER_FLOOR_Y, p.z];
                        // A lock on a plated campaign machine takes its weak spot
                        // when the aimer can see it and the gun's cone fits it:
                        // the learned counter. A wide cone far off keeps centre
                        // mass, where most pellets still land.
                        let weak = crate::combat::weak_point(feet, p.campaign, p.ducking).filter(
                            |point| {
                                eye.is_some_and(|eye| {
                                    crate::combat::weak_point_fits(eye, *point, spread)
                                        && crate::combat::line_of_sight(eye, *point, &look_solids)
                                })
                            },
                        );
                        if let Some(point) = weak {
                            return point;
                        }
                        eye.map_or_else(
                            || crate::combat::aim_point_for(feet, p.campaign, p.ducking),
                            |eye| {
                                crate::combat::shot_aim_for(
                                    feet,
                                    p.campaign,
                                    p.ducking,
                                    eye,
                                    &look_solids,
                                )
                            },
                        )
                    })
            } else if let (Some(x), Some(z)) = (look.x, look.z) {
                self.players.iter().find(|p| p.id == aimer_id).map(|p| {
                    [
                        x,
                        look.y.unwrap_or(
                            p.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(p.campaign, p.ducking),
                        ),
                        z,
                    ]
                })
            } else {
                None
            };
            let mut aimed = false;
            if let Some(target) = target_point {
                if let Some(aimer) = self.players.iter_mut().find(|p| p.id == aimer_id) {
                    let eye = fighter_eye(aimer);
                    if let Some((yaw, pitch)) = crate::combat::aim_at(eye, target) {
                        aimer.yaw = yaw;
                        aimer.pitch = pitch;
                        aimed = true;
                    }
                }
            }
            if aimed {
                look_hits.push(aimer_id);
            } else if look.player_id.is_some() && target_point.is_none() {
                look_misses.push((aimer_id, look, "player_id is not a living fighter"));
            } else {
                look_misses.push((aimer_id, look, "look_at could not change aim"));
            }
        }
        for id in look_hits {
            self.look_refusal.remove(&id);
        }
        for (id, look, reason) in look_misses {
            self.note_look_miss(id, &look, reason);
        }

        self.tick_pickups();
        self.tick_dropped_guns();
        self.advance_m04_patients(dt);
        self.advance_m05_captives(dt);
        self.advance_m09_crew(dt);

        let mut civilian_shot_bodies = Vec::new();
        self.append_civilian_contacts(&mut civilian_shot_bodies);
        let mut tableau_shot_boxes = Vec::new();
        self.append_m02_tableau_shots(&mut civilian_shot_bodies, &mut tableau_shot_boxes);

        let grenade_launches = self.launch_grenades();
        let mine_placements = self.place_mines(&grenade_launches);
        let previous_placements: Vec<Uuid> = grenade_launches
            .iter()
            .chain(&mine_placements)
            .copied()
            .collect();
        let remote_placements = self.place_remote_mines(&previous_placements);
        self.trigger_remote_mines();
        let mut hits = Vec::new();
        let mut jammer_launches = Vec::new();
        let mut assessor_launches = Vec::new();
        let mut rocket_launches = Vec::new();
        for i in 0..self.players.len() {
            if let Some((index, seat)) = self.vehicle_seat(self.players[i].id) {
                if seat == crate::protocol::VehicleSeat::Gunner
                    && self.players[i].hp > 0
                    && (self.players[i].pending_action.fire || self.players[i].fire_tap)
                    && self.vehicles[index].fire(self.tick)
                {
                    let original = self.players[i].weapon;
                    self.players[i].weapon = WeaponType::Flechette;
                    self.players[i].statistics.attack(WeaponType::Flechette);
                    let mut shot =
                        self.check_hitscan(i, arena, &civilian_shot_bodies, &tableau_shot_boxes);
                    self.players[i].weapon = original;
                    shot.vehicle_id = Some(self.vehicles[index].state.id);
                    hits.push((i, shot, None));
                }
                continue;
            }
            let player = &mut self.players[i];

            if player.respawn_timer.is_some()
                || player.hp <= 0
                || !crate::mission::actor_active(self.mission.as_ref(), player.id, player.campaign)
            {
                player.repeater_cycle.reset();
                continue;
            }

            let suppressed = player.weapon_ready_at.is_some()
                || grenade_launches.contains(&player.id)
                || mine_placements.contains(&player.id)
                || remote_placements.contains(&player.id);
            let fire_permitted = player.repeater_cycle.step(
                player.weapon,
                player.pending_action.fire || player.fire_tap,
                true,
                suppressed,
                player.inventory.usable(player.weapon),
                self.tick,
            );
            if fire_permitted
                && player.fire_cooldown == 0
                && !player.fire_latched
                && player.weapon_ready_at.is_none()
            {
                if crate::combat::is_assessor(player.campaign) {
                    assessor_launches.push(player.id);
                    continue;
                }
                if matches!(
                    player.campaign,
                    Some(CampaignActor::Hostile {
                        kind: crate::protocol::EnemyKind::Jammer,
                        ..
                    })
                ) {
                    jammer_launches.push(player.id);
                    continue;
                }
                if player.weapon == WeaponType::Rocket {
                    rocket_launches.push(player.id);
                    continue;
                }
                let dry_before = player.inventory.dry_fire_count();
                if player.inventory.try_fire(player.weapon) {
                    player.statistics.attack(player.weapon);
                    let shooter = player.id;
                    let photo_target = self.encounters.claim_notary_photo_target(shooter);
                    hits.push((
                        i,
                        self.check_hitscan(i, arena, &civilian_shot_bodies, &tableau_shot_boxes),
                        photo_target,
                    ));
                } else if player.inventory.dry_fire_count() > dry_before {
                    player.statistics.dry_trigger();
                    self.events.push(
                        player.handling_event(
                            self.tick,
                            crate::protocol::WeaponHandlingKind::DryFire,
                        ),
                    );
                }
            }
        }

        for id in jammer_launches {
            if self.launch_jammer_pulse(id) {
                if let Some(player) = self.players.iter_mut().find(|player| player.id == id) {
                    player.just_fired = true;
                    player.fire_cooldown = 1;
                }
            }
        }

        for id in assessor_launches {
            if self.launch_assessor_canister(id) {
                if let Some(player) = self.players.iter_mut().find(|player| player.id == id) {
                    player.just_fired = true;
                    player.fire_cooldown = 1;
                }
            }
        }

        for id in rocket_launches {
            self.launch_rocket(id);
        }

        let mut mast_hits = Vec::new();
        let mut vehicle_hits = Vec::new();
        for (shooter_idx, shot, photo_target) in hits {
            let weapon = shot.weapon;
            if let Some(original) = photo_target {
                if shot
                    .pellets
                    .first()
                    .and_then(|p| p.target)
                    .is_some_and(|index| {
                        let p = &self.players[index];
                        p.id == original
                            && p.hp > 0
                            && p.is_participant()
                            && crate::mission::actor_active(self.mission.as_ref(), p.id, p.campaign)
                            && !self
                                .spawn_shields
                                .get(&p.id)
                                .is_some_and(|ticks| *ticks > 0)
                    })
                {
                    self.note_notary_photograph();
                }
            }
            {
                let shooter = &mut self.players[shooter_idx];
                shooter.fire_cooldown = weapon.cooldown_ticks();
                shooter.just_fired = true;
                if shot.vehicle_id.is_none() {
                    shooter.since_shot = 0;
                    shooter.bloom = (shooter.bloom + weapon.bloom_per_shot()).min(1.0);
                }
            }
            // Pellets group by struck fighter in firing order; pellets that hit
            // cover or run out of range share one miss result after them.
            let mut groups: Vec<(Option<usize>, Vec<ResolvedPellet>)> = Vec::new();
            for pellet in shot.pellets {
                if let Some(id) = pellet.vehicle {
                    vehicle_hits.push((
                        id,
                        weapon.damage_at(pellet.distance),
                        self.players[shooter_idx].id,
                    ));
                }
                if let (Some(solid), ShotImpact::Solid { normal }) = (pellet.solid, &pellet.impact)
                {
                    mast_hits.push((
                        self.players[shooter_idx].id,
                        solid,
                        pellet.end,
                        *normal,
                        weapon.damage_at(pellet.distance),
                    ));
                }
                match groups
                    .iter_mut()
                    .find(|(target, _)| *target == pellet.target)
                {
                    Some((_, members)) => members.push(pellet),
                    None => groups.push((pellet.target, vec![pellet])),
                }
            }
            groups.sort_by_key(|(target, _)| target.is_none());
            let (mut hp_total, mut armor_total, mut kills) = (0, 0, 0);
            // One attack, one connect if any pellet found a body, one head if
            // any of those pellets is in the head band. Damage is summed apart
            // from that, so a shield still counts.
            let mut connected = false;
            let mut headed = false;
            for (target, members) in groups {
                // Falloff follows each pellet's own 3D distance to the surface.
                // Each pellet takes its zone's multiplier before the sum, so
                // armour and an Auditor plate still see one total. Weapons
                // without zones stay flat. A miss group has no victim and no zone.
                let mut zone: Option<HitZone> = None;
                let mut struck_head = false;
                let mut struck_mast = false;
                let damage = members
                    .iter()
                    .map(|pellet| {
                        let base = weapon.damage_at(pellet.distance);
                        let Some(victim_idx) = target else {
                            return base;
                        };
                        let victim = &self.players[victim_idx];
                        let band = crate::combat::band_for(
                            pellet.struck_feet_y,
                            pellet.end[1],
                            victim.campaign,
                            pellet.struck_ducking,
                        );
                        struck_head |= band == Some(crate::combat::Band::Head);
                        struck_mast |= band == Some(crate::combat::Band::Mast);
                        let rear = match pellet.impact {
                            ShotImpact::Fighter { normal } => {
                                crate::combat::rear_face(normal, victim.yaw)
                            }
                            _ => false,
                        };
                        let (damage, struck) =
                            crate::combat::zoned_damage(weapon, base, victim.campaign, band, rear);
                        if let Some(struck) = struck {
                            zone = Some(HitZone::most_telling(zone, struck));
                        }
                        damage
                    })
                    .sum::<i32>();
                let trace = ShotTrace {
                    vehicle_id: shot.vehicle_id,
                    weapon,
                    origin: shot.origin,
                    end: members[0].end,
                    impact: members[0].impact.clone(),
                    pellets: if weapon.pellets() > 1 {
                        members
                            .iter()
                            .map(|pellet| PelletTrace {
                                end: pellet.end,
                                impact: pellet.impact.clone(),
                            })
                            .collect()
                    } else {
                        Vec::new()
                    },
                };
                match target {
                    Some(victim_idx) => {
                        connected = true;
                        headed |= struck_head;
                        // A plate or shutter that turns part of the hit names
                        // the zone the shooter hears.
                        let shield = self.shielded_zoned(victim_idx, damage, Some(&trace)).1;
                        let reported = self.shot_results.len();
                        let (hp, armor, died) =
                            self.resolve_fighter_hit(shooter_idx, victim_idx, damage, Some(trace));
                        let mut landed = false;
                        let mut applied_zone = None;
                        if let Some(result) = self.shot_results.get_mut(reported) {
                            landed = result.damage > 0;
                            result.zone = shield.or(zone).filter(|_| landed);
                            applied_zone = result.zone;
                        }
                        if landed && !died {
                            if let Some(hit_zone) = applied_zone {
                                let id = self.players[victim_idx].id;
                                self.encounters.apply_hit_zone(id, hit_zone, self.tick);
                            }
                        }
                        // A marksman's mast does not survive a landed hit.
                        if struck_mast && landed {
                            let id = self.players[victim_idx].id;
                            if let Some(identity) = self.encounters.break_mast(id) {
                                self.players[victim_idx].campaign = Some(identity);
                            }
                        }
                        hp_total += hp;
                        armor_total += armor;
                        kills += u64::from(died);
                    }
                    None => {
                        let shooter = &self.players[shooter_idx];
                        self.shot_results.push(ShotResult {
                            sense: None,
                            shooter_id: shooter.id,
                            shooter: shooter.name.clone(),
                            hit: false,
                            target_id: None,
                            target: None,
                            damage: 0,
                            target_hp_after: None,
                            trace: Some(trace),
                            killed: false,
                            zone: None,
                        });
                    }
                }
            }
            // One attack is one damaging attack however many fighters it struck.
            // `headed` is the band, including a shield. Fist contacts never reach
            // this path, so they do not invent a head.
            self.players[shooter_idx].statistics.hit(
                weapon,
                hp_total,
                armor_total,
                kills,
                connected,
                headed,
            );
        }
        let mut blade_exhausted = false;
        for player in &mut self.players {
            if player.weapon == WeaponType::ArticleBlade
                && player.inventory.article_blade_uses() == 0
            {
                player.inventory.remove_article_blade();
                let fallback = if player.inventory.owns(player.last_non_blade_weapon) {
                    player.last_non_blade_weapon
                } else if player.inventory.owns(WeaponType::Shiv) {
                    WeaponType::Shiv
                } else {
                    WeaponType::Fists
                };
                player.weapon = fallback;
                player.inventory.release_trigger();
                player.fire_latched = true;
                blade_exhausted = true;
            }
        }
        if blade_exhausted {
            if let Some(blade) = self.article_blade.as_mut() {
                blade.on_exhausted(self.tick);
            }
        }
        for (shooter, solid, end, normal, damage) in mast_hits {
            self.damage_m03_mast(shooter, solid, end, normal, damage);
            self.damage_m08_node(shooter, solid, end, normal, damage);
            self.damage_m12_pump(shooter, solid, end, normal, damage);
            self.damage_foundry_relay(shooter, solid, end, normal, damage);
            self.damage_walker_shot(shooter, solid, damage);
        }
        for (id, damage, attacker) in vehicle_hits {
            self.damage_vehicle(id, damage, Some(attacker));
        }
        for (attacker, victim, trace) in crawler_contacts {
            let enforcer = matches!(
                self.players[attacker].campaign,
                Some(CampaignActor::Hostile {
                    kind: crate::protocol::EnemyKind::Enforcer,
                    ..
                })
            );
            let damage = if enforcer {
                crate::encounters::enemy::CHARGE_DAMAGE
            } else {
                WeaponType::Fists.damage()
            };
            self.players[attacker].statistics.attack(WeaponType::Fists);
            let (hp, armor, died) = self.resolve_fighter_hit(attacker, victim, damage, Some(trace));
            self.players[attacker].statistics.hit(
                WeaponType::Fists,
                hp,
                armor,
                u64::from(died),
                true,
                false,
            );
            if enforcer && hp + armor > 0 && !died {
                self.enforcer_knockback(attacker, victim, arena);
            }
        }

        // Strips work bodies where actual movement and contact left them.
        self.tick_paver_strips();
        self.tick_grenades(dt);
        self.tick_assessor_canisters(dt, arena, &civilian_shot_bodies, &tableau_shot_boxes);
        self.tick_rockets(dt, arena, &civilian_shot_bodies, &tableau_shot_boxes);
        self.tick_mines(dt);
        self.tick_remote_mines(dt);
        self.update_campaign_run();
        self.advance_mission();
        self.advance_m02_evacuation(dt);
        self.advance_m03_captives(dt);
        for id in respawn_ids {
            self.do_respawn(id);
        }

        self.reap_dead_boss();
        self.react_to_last_standing();
        self.tick_ctf();
        self.tick_traveling_shots(dt, arena, &civilian_shot_bodies, &tableau_shot_boxes);
        // Last: every death this tick, including traveling shots, counts.
        self.tick_sabotage();
        self.tick_conquest();
        self.tick_callouts();
    }

    fn crawler_contacts(
        &mut self,
        before: &[[f32; 3]],
        arena: &crate::movement::Arena,
    ) -> Vec<(usize, usize, ShotTrace)> {
        let mut contacts = Vec::new();
        for attacker in 0..self.players.len() {
            let crawler = &self.players[attacker];
            let enforcer = matches!(
                crawler.campaign,
                Some(CampaignActor::Hostile {
                    kind: crate::protocol::EnemyKind::Enforcer,
                    phase: EnemyPhase::Charging,
                    ..
                })
            );
            if crawler.hp <= 0
                || !crate::mission::actor_active(
                    self.mission.as_ref(),
                    crawler.id,
                    crawler.campaign,
                )
                || crawler.respawn_timer.is_some()
                || crawler.detached
                || (!enforcer
                    && !matches!(
                        crawler.campaign,
                        Some(CampaignActor::Hostile {
                            kind: crate::protocol::EnemyKind::Crawler,
                            phase: EnemyPhase::Leaping,
                            ..
                        })
                    ))
            {
                continue;
            }
            let a0 = before[attacker];
            let a1 = [crawler.x, crawler.y - PLAYER_FLOOR_Y, crawler.z];
            let best = self
                .players
                .iter()
                .enumerate()
                .filter_map(|(victim, target)| {
                    if attacker == victim
                        || target.hp <= 0
                        || target.is_campaign_companion()
                        || target.respawn_timer.is_some()
                        || !crate::mission::actor_active(
                            self.mission.as_ref(),
                            target.id,
                            target.campaign,
                        )
                        || self
                            .spawn_shields
                            .get(&target.id)
                            .is_some_and(|ticks| *ticks > 0)
                        || !self.damage_lands(attacker, victim)
                    {
                        return None;
                    }
                    let b0 = before[victim];
                    let b1 = [target.x, target.y - PLAYER_FLOOR_Y, target.z];
                    let attacker_height = crate::combat::target_height(crawler.campaign);
                    let t = if enforcer {
                        attack_contact_time(
                            a0,
                            a1,
                            b0,
                            b1,
                            attacker_height,
                            crate::combat::target_height(target.campaign),
                        )
                    } else {
                        crawler_contact_time(
                            a0,
                            a1,
                            b0,
                            b1,
                            crate::combat::target_height(target.campaign),
                        )
                    }?;
                    let af = a0[1] + (a1[1] - a0[1]) * t;
                    let bf = b0[1] + (b1[1] - b0[1]) * t;
                    let ax = a0[0] + (a1[0] - a0[0]) * t;
                    let az = a0[2] + (a1[2] - a0[2]) * t;
                    let bx = b0[0] + (b1[0] - b0[0]) * t;
                    let bz = b0[2] + (b1[2] - b0[2]) * t;
                    let horizontal = (bx - ax).hypot(bz - az);
                    let origin = [ax, af + attacker_height * 0.5, az];
                    let end = [
                        bx,
                        bf + crate::combat::target_height(target.campaign) * 0.5,
                        bz,
                    ];
                    if !crate::combat::line_of_sight(origin, end, &arena.solids) {
                        return None;
                    }
                    let normal = if horizontal > 0.001 {
                        [(bx - ax) / horizontal, 0.0, (bz - az) / horizontal]
                    } else {
                        [1.0, 0.0, 0.0]
                    };
                    let trace = ShotTrace {
                        vehicle_id: None,
                        weapon: WeaponType::Fists,
                        origin,
                        end,
                        impact: ShotImpact::Fighter { normal },
                        pellets: Vec::new(),
                    };
                    Some((t, target.id, victim, trace))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            if let Some((_, _, victim, trace)) = best {
                if if enforcer {
                    self.encounters.claim_enforcer_contact(crawler.id)
                } else {
                    self.encounters.claim_crawler_contact(crawler.id)
                } {
                    contacts.push((attacker, victim, trace));
                }
            }
        }
        contacts
    }

    /// Move the victim through the same swept solids and living contacts as
    /// ordinary movement. The shove cannot teleport through cover or a person.
    fn enforcer_knockback(
        &mut self,
        attacker: usize,
        victim: usize,
        arena: &crate::movement::Arena,
    ) {
        let yaw = self.players[attacker].yaw;
        let player = &self.players[victim];
        let mut moved = crate::movement::MoveState {
            x: player.x,
            y: player.y - PLAYER_FLOOR_Y,
            z: player.z,
            vx: yaw.cos() * crate::encounters::enemy::CHARGE_SHOVE / 0.05,
            vz: yaw.sin() * crate::encounters::enemy::CHARGE_SHOVE / 0.05,
            vy: player.vy,
            yaw: player.yaw,
        };
        let height = crate::combat::target_height(player.campaign);
        let blockers = self.contact_bodies();
        // Six fixed small sweeps retain a partial shove up to a wall instead
        // of refusing the entire 1.5 m displacement. No global movement rule
        // changes, extra navigation searches or unbounded collision loop.
        for _ in 0..6 {
            moved.vx = yaw.cos() * crate::encounters::enemy::CHARGE_SHOVE / 0.05;
            moved.vz = yaw.sin() * crate::encounters::enemy::CHARGE_SHOVE / 0.05;
            let proposed =
                crate::movement::integrate_with_height(moved, false, 0.05 / 6.0, arena, height);
            moved = contact::move_body(
                &player.id.to_string(),
                moved,
                proposed,
                height,
                0.05 / 6.0,
                arena,
                &blockers,
            );
        }
        let player = &mut self.players[victim];
        player.x = moved.x;
        player.y = moved.y + PLAYER_FLOOR_Y;
        player.z = moved.z;
        player.vy = moved.vy;
        player.reset_movement_baseline();
    }

    /// An Auditor's shield plate halves traced damage arriving within
    /// `AUDITOR_SHIELD_HALF_ARC` of its facing. Blasts wrap the plate.
    pub(crate) fn shielded(&self, victim: usize, damage: i32, trace: Option<&ShotTrace>) -> i32 {
        self.shielded_zoned(victim, damage, trace).0
    }

    /// [`Self::shielded`] with the zone a plate or shutter names: `plate`
    /// when it turned part of the hit, `weak` for a Surveyor's open lens.
    /// `None` leaves the zone the pellets found.
    pub(crate) fn shielded_zoned(
        &self,
        victim: usize,
        damage: i32,
        trace: Option<&ShotTrace>,
    ) -> (i32, Option<HitZone>) {
        let player = &self.players[victim];
        let Some(trace) = trace else {
            return (damage, None);
        };
        if damage <= 1 || trace.weapon.ignores_armor() {
            return (damage, None);
        }
        // A Surveyor's closed shutter turns two thirds of a traced hit. Its
        // open lens, while observing or projecting, takes the whole hit.
        if let Some(CampaignActor::Hostile {
            kind: crate::protocol::EnemyKind::Surveyor,
            phase,
            ..
        }) = player.campaign
        {
            return if matches!(phase, EnemyPhase::Windup | EnemyPhase::Firing) {
                (damage, Some(HitZone::Weak))
            } else {
                ((damage + 2) / 3, Some(HitZone::Plate))
            };
        }
        if crate::combat::is_assessor(player.campaign) {
            let recovery = matches!(
                player.campaign,
                Some(CampaignActor::Hostile {
                    phase: EnemyPhase::Recovery,
                    ..
                })
            );
            let protected = |impact: &ShotImpact| {
                let ShotImpact::Fighter { normal } = impact else {
                    return false;
                };
                let facing = normal[0] * player.yaw.cos() + normal[2] * player.yaw.sin();
                normal[1] < -0.5 || facing > 0.25 || (facing < -0.25 && !recovery)
            };
            if trace.pellets.is_empty() {
                return self.plated_direct_zoned(victim, damage, trace.origin, &trace.impact);
            }
            let feet_y = player.y - PLAYER_FLOOR_Y;
            let mut plated = false;
            let total = trace
                .pellets
                .iter()
                .map(|pellet| {
                    let distance = grenade::distance(trace.origin, pellet.end);
                    let band = crate::combat::band_for(
                        feet_y,
                        pellet.end[1],
                        player.campaign,
                        player.ducking,
                    );
                    let (damage, _) = crate::combat::zoned_damage(
                        trace.weapon,
                        trace.weapon.damage_at(distance),
                        player.campaign,
                        band,
                        false,
                    );
                    if protected(&pellet.impact) {
                        plated = true;
                        (damage + 1) / 2
                    } else {
                        damage
                    }
                })
                .sum();
            return (total, plated.then_some(HitZone::Plate));
        }
        self.plated_direct_zoned(victim, damage, trace.origin, &trace.impact)
    }

    /// Plate on one direct impact. Assessor plates use the struck face.
    /// Auditor plates use the arrival angle. Splash never calls this.
    pub(super) fn plated_direct_damage(
        &self,
        victim: usize,
        damage: i32,
        origin: [f32; 3],
        impact: &ShotImpact,
    ) -> i32 {
        self.plated_direct_zoned(victim, damage, origin, impact).0
    }

    fn plated_direct_zoned(
        &self,
        victim: usize,
        damage: i32,
        origin: [f32; 3],
        impact: &ShotImpact,
    ) -> (i32, Option<HitZone>) {
        if damage <= 1 {
            return (damage, None);
        }
        let halved = ((damage + 1) / 2, Some(HitZone::Plate));
        let player = &self.players[victim];
        if crate::combat::is_assessor(player.campaign) {
            let ShotImpact::Fighter { normal } = impact else {
                return (damage, None);
            };
            let normal = *normal;
            let recovery = matches!(
                player.campaign,
                Some(CampaignActor::Hostile {
                    phase: EnemyPhase::Recovery,
                    ..
                })
            );
            let facing = normal[0] * player.yaw.cos() + normal[2] * player.yaw.sin();
            let protected = normal[1] < -0.5 || facing > 0.25 || (facing < -0.25 && !recovery);
            return if protected { halved } else { (damage, None) };
        }
        if !matches!(
            player.campaign,
            Some(CampaignActor::Hostile {
                kind: crate::protocol::EnemyKind::Auditor,
                ..
            })
        ) {
            return (damage, None);
        }
        let (dx, dz) = (origin[0] - player.x, origin[2] - player.z);
        if dx.hypot(dz) <= f32::EPSILON {
            return (damage, None);
        }
        let arrival = dz.atan2(dx);
        let delta = (arrival - player.yaw).rem_euclid(std::f32::consts::TAU);
        let off_axis = delta.min(std::f32::consts::TAU - delta);
        if off_axis <= AUDITOR_SHIELD_HALF_ARC {
            halved
        } else {
            (damage, None)
        }
    }

    /// Commit one fighter's share of a shot: every pellet that struck them,
    /// summed, so armour absorbs once and one death awards one frag.
    /// Machinery and other self hits. A participant frag is not awarded.
    pub(crate) fn environmental_self_damage(&mut self, index: usize, damage: i32) -> (u64, u64) {
        let (hp, armor, _) = self.resolve_fighter_hit(index, index, damage, None);
        (hp, armor)
    }

    fn resolve_fighter_hit(
        &mut self,
        shooter_idx: usize,
        victim_idx: usize,
        damage: i32,
        trace: Option<ShotTrace>,
    ) -> (u64, u64, bool) {
        self.resolve_fighter_hit_for(
            shooter_idx,
            victim_idx,
            damage,
            trace,
            false,
            HitCredit::Gun(None),
        )
    }

    pub(crate) fn resolve_fighter_hit_for(
        &mut self,
        shooter_idx: usize,
        victim_idx: usize,
        damage: i32,
        trace: Option<ShotTrace>,
        assessor_wreck: bool,
        credit: HitCredit,
    ) -> (u64, u64, bool) {
        // Provenance does not manufacture ray semantics for a resolved blast.
        // A blast is a Continuance shot and stays off the frag. A rocket
        // splash names Rocket. A jammer pulse and a ram name nothing.
        let (weapon, blast) = match credit {
            HitCredit::Gun(source) => (trace.as_ref().map(|trace| trace.weapon).or(source), false),
            HitCredit::Blast => (None, true),
        };
        let damage = self.shielded(victim_idx, damage, trace.as_ref());
        let shooter_campaign = self.players[shooter_idx].campaign;
        let victim_campaign = self.players[victim_idx].campaign;
        let shooter_name = self.players[shooter_idx].name.clone();
        let shooter_id = self.players[shooter_idx].id;
        let self_hit = shooter_idx == victim_idx && trace.is_none();
        // Incoming immunity does not remove a living body from ray collision.
        // Environmental self damage retains the existing explosive rule.
        let immune = !self_hit
            && (self.players[victim_idx].is_campaign_companion()
                || self
                    .spawn_shields
                    .get(&self.players[victim_idx].id)
                    .is_some_and(|ticks| *ticks > 0));
        // A staged story figure (Level 17's custody) is never hurt, not even
        // by the world.
        let figure = self.players[victim_idx]
            .campaign
            .is_some_and(crate::protocol::CampaignActor::is_figure);
        // A pellet, a rocket or an untyped blast between active Continuance
        // units lands. A Turret or a Notary is not a shooter here, so one clip
        // does not wake the room. Melee, a jammer pulse and a ram stay on
        // damage_lands.
        let infight = !self_hit
            && !assessor_wreck
            && !figure
            && !immune
            && crate::protocol::continuance_infight(shooter_campaign, victim_campaign)
            && (blast || weapon.is_some_and(crate::protocol::WeaponType::is_continuance_shot));
        let hostile = !figure
            && (self_hit
                || (!immune
                    && (infight
                        || if assessor_wreck {
                            self.players[victim_idx].is_campaign_enemy()
                        } else {
                            self.damage_lands(shooter_idx, victim_idx)
                        })));
        let shooter_team = self.players[shooter_idx].team;
        let victim_team = self.players[victim_idx].team;
        let teammates = shooter_team.is_some() && shooter_team == victim_team;
        // Licence to Kill, or the golden Railgun: any damaging hit is a kill.
        let lethal = self.config.rules.has(Mutator::LicenceToKill)
            || trace.as_ref().is_some_and(|trace| {
                self.players[shooter_idx].golden && trace.weapon == WeaponType::Rail
            });
        let mut ended_streak = 0;
        let mut lost_golden = false;
        // Campaign maps keep the default (FFA) rule sheet, so they take their
        // own value: an FFA pacing change must not move campaign deaths.
        let respawn_delay = if self.map.is_campaign() {
            crate::rules::CAMPAIGN_RESPAWN_DELAY_TICKS
        } else {
            self.config.rules.respawn_delay_ticks()
        };
        let (
            target_id,
            target_name,
            target_hp_after,
            died,
            victim_was_boss,
            boss_id,
            damage,
            hp_damage,
            armor_damage,
        ) = {
            let victim = &mut self.players[victim_idx];
            let target_id = victim.id;
            let target_name = victim.name.clone();
            // Rays commit together, including trades. A body already
            // killed by an earlier ray this tick cannot award another frag.
            let was_alive = victim.hp > 0;
            let damage = if was_alive && hostile { damage } else { 0 };
            let damage = if lethal && damage > 0 {
                damage.max(victim.hp + victim.armor)
            } else {
                damage
            };
            let absorbed = if trace
                .as_ref()
                .is_some_and(|shot| shot.weapon.ignores_armor())
            {
                0
            } else {
                damage.min(victim.armor)
            };
            let hp_damage = (damage - absorbed).min(victim.hp.max(0)) as u64;
            victim.armor -= absorbed;
            victim.hp -= damage - absorbed;
            let target_hp_after = victim.hp;
            let died = was_alive && victim.hp <= 0;
            victim.statistics.hurt(hp_damage, absorbed as u64, died);
            let victim_was_boss = victim.is_boss;
            if died {
                // The dead life's input ends here (#441). Held movement or a
                // queued press must not drive the next body; a trigger still
                // held at death stays latched until the client releases it.
                let trigger_held = victim.pending_action.fire;
                victim.clear_input();
                victim.fire_latched = trigger_held;
                victim.inventory.release_trigger();
                // Victim streak dies with them; boss does not respawn.
                ended_streak = std::mem::take(&mut victim.killstreak);
                lost_golden = std::mem::take(&mut victim.golden);
                if let Some(lives) = victim.lives.as_mut() {
                    *lives = lives.saturating_sub(1);
                }
                if victim_was_boss || victim.is_campaign_enemy() {
                    victim.respawn_timer = None;
                } else if victim.lives == Some(0) {
                    // Out of lives: watches until the round ends.
                    victim.respawn_timer = None;
                    victim.eliminated = true;
                } else {
                    victim.respawn_timer = Some(respawn_delay);
                }
            }
            (
                target_id,
                target_name,
                target_hp_after,
                died,
                victim_was_boss,
                target_id,
                damage,
                hp_damage,
                absorbed as u64,
            )
        };

        if damage > 0 && !died && shooter_idx != victim_idx {
            // The victim learns where the shot came from, and flinches.
            let shooter = &self.players[shooter_idx];
            let from = [shooter.x, shooter.y - PLAYER_FLOOR_Y, shooter.z];
            let tick = self.tick;
            self.players[victim_idx]
                .bot_senses
                .hurt_by(shooter_id, from, tick);
        }
        if damage > 0 {
            let victim = &self.players[victim_idx];
            let feet = [victim.x, victim.y - PLAYER_FLOOR_Y, victim.z];
            if let Some(identity) = self.encounters.hit(target_id, feet, self.tick, died) {
                self.players[victim_idx].campaign = Some(identity);
                self.encounters.sync_identities(&mut self.players);
            }
            // The hurt unit, and only that unit, holds the shooter until the
            // shooter dies or the short bound expires.
            if infight && !died {
                self.encounters
                    .note_infight(target_id, shooter_id, self.tick);
            }
        }
        self.record_m15_damage(
            shooter_id,
            target_id,
            trace.as_ref().map(|t| t.weapon),
            damage,
            died,
        );

        if let Some(trace) = trace {
            self.shot_results.push(ShotResult {
                sense: None,
                shooter_id,
                shooter: shooter_name.clone(),
                hit: true,
                target_id: Some(target_id),
                target: Some(target_name.clone()),
                damage,
                target_hp_after: Some(target_hp_after),
                trace: Some(trace),
                killed: died,
                zone: None,
            });
        }
        if damage > 0 {
            self.events.push(GameEvent::Hit {
                shooter: shooter_name.clone(),
                shooter_id,
                target: target_name.clone(),
                target_id,
                damage,
                target_hp_after,
            });
        }

        if lost_golden {
            self.return_golden_rail_from(target_id);
        }
        if died {
            self.drop_flag_from(target_id);
            self.conquest_death(victim_team);
            self.drop_charge_from(target_id);
            self.drop_gun_from(victim_idx);
            self.drop_primary_from(victim_idx);
            let victim = &mut self.players[victim_idx];
            if victim.inventory.article_blade_uses() > 0 {
                victim.inventory.remove_article_blade();
                let fallback = if victim.inventory.owns(victim.last_non_blade_weapon) {
                    victim.last_non_blade_weapon
                } else if victim.inventory.owns(WeaponType::Shiv) {
                    WeaponType::Shiv
                } else {
                    WeaponType::Fists
                };
                victim.weapon = fallback;
                victim.inventory.release_trigger();
                victim.fire_latched = true;
            }
            if let Some(blade) = self.article_blade.as_mut() {
                blade.on_holder_death(target_id, self.tick);
            }
        }
        if self_hit {
            return (hp_damage, armor_damage, died);
        }
        if died {
            // Campaign casualties have no arcade streaks, taunts or
            // participant scores. ShotResult remains the kill evidence.
            if self.players[shooter_idx].campaign.is_some() {
                tracing::info!(target: crate::logging::FEED_TARGET, shooter = %shooter_name, target = %target_name, "Campaign combatant down");
                return (hp_damage, armor_damage, died);
            }
            if teammates {
                // Friendly fire is on and landed: a team kill scores nothing.
                self.events.push(GameEvent::Frag {
                    killer: shooter_name.clone(),
                    victim: target_name.clone(),
                    killer_score: *self.scores.get(&shooter_id).unwrap_or(&0),
                    killer_id: Some(shooter_id),
                    victim_id: Some(target_id),
                    weapon,
                    killer_team: shooter_team,
                    victim_team,
                });
                self.react(
                    crate::protocol::HostReactionKind::FilingIncident,
                    Some(shooter_name.clone()),
                    Some(target_name.clone()),
                    shooter_team,
                );
                tracing::info!(target: crate::logging::FEED_TARGET, "TEAM KILL: {} -> {}", shooter_name, target_name);
                return (hp_damage, armor_damage, died);
            }
            *self.scores.entry(shooter_id).or_insert(0) += 1;
            let killer_score = self.scores[&shooter_id];
            // The book, read before this frag lands: a rule bot fragging the
            // fighter it owed most has settled a score.
            let payback = self.settles_grudge(shooter_id, &shooter_name, &target_name);
            if !victim_was_boss && !self.solo_broadcast.enabled {
                self.head_to_head.record(&shooter_name, &target_name);
                self.session_book.record(&shooter_name, &target_name);
            }

            self.events.push(GameEvent::Frag {
                killer: shooter_name.clone(),
                victim: target_name.clone(),
                killer_score,
                killer_id: Some(shooter_id),
                victim_id: Some(target_id),
                weapon,
                killer_team: shooter_team,
                victim_team,
            });
            let team_frag = match (shooter_team, victim_team) {
                (Some(side), Some(_))
                    if self.config.rules.mode() == crate::protocol::GameMode::Tdm =>
                {
                    Some(side)
                }
                _ => None,
            };
            // Killer streak (victim already reset); at most one Host call.
            let killer_streak = {
                let killer = &mut self.players[shooter_idx];
                killer.killstreak = killer.killstreak.saturating_add(1);
                killer.killstreak
            };
            self.react_to_frag(modes::FragFacts {
                killer: shooter_id,
                killer_name: shooter_name.clone(),
                killer_team: shooter_team,
                victim_name: target_name.clone(),
                victim_team,
                killer_streak,
                ended_streak,
                team_frag,
            });

            // Named rule bots: an occasional callout (off-tick). A settled
            // grudge is always worth saying, to the fighter it was owed.
            if payback {
                self.try_rule_bot_grudge(shooter_id, &target_name, target_id);
            } else if matches!(killer_streak, 2 | 3 | 5) {
                self.maybe_rule_bot_taunt(
                    shooter_id,
                    BotTauntKind::Killstreak,
                    RULE_BOT_TAUNT_STREAK_PCT,
                    None,
                );
            } else {
                // A frag taunt is said to the fighter it fragged.
                self.maybe_rule_bot_taunt(
                    shooter_id,
                    BotTauntKind::Frag,
                    RULE_BOT_TAUNT_FRAG_PCT,
                    Some(target_id),
                );
            }
            self.maybe_rule_bot_taunt(
                target_id,
                BotTauntKind::Death,
                RULE_BOT_TAUNT_DEATH_PCT,
                None,
            );

            if victim_was_boss {
                let boss_msg = if self.solo_broadcast.enabled {
                    episode0_host_line_win()
                } else {
                    boss_down_host_line()
                };
                self.events.push(GameEvent::BossDown {
                    name: target_name.clone(),
                    boss_id,
                    killer: Some(shooter_name.clone()),
                    message: boss_msg,
                });
                tracing::info!(target: crate::logging::FEED_TARGET,
                    "BOSS DOWN: {} fragged {} (score: {})",
                    shooter_name,
                    target_name,
                    killer_score
                );
                if self.solo_broadcast.enabled && self.solo_broadcast.phase == EpisodePhase::Auditor
                {
                    self.complete_episode("Auditor down. The league stays open.".to_string());
                }
            } else {
                self.note_nods_frag(shooter_id, target_id);
                tracing::info!(target: crate::logging::FEED_TARGET,
                    "FRAG: {} -> {} (score: {})",
                    shooter_name,
                    target_name,
                    killer_score
                );
            }
        }
        (hp_damage, armor_damage, died)
    }

    /// Floor under an aim check. Dry support, or the buoyant surface when the
    /// feet are on the water. The movement step stands on that surface too;
    /// without it a tread is a jump and the whole cone opens.
    fn aim_floor(&self, arena: &crate::movement::Arena, x: f32, z: f32, feet: f32) -> f32 {
        let mut floor = arena.support_height(x, z, feet);
        for region in self.map.water_regions() {
            if !region.contains(x, z) {
                continue;
            }
            let surface = region.level - crate::movement::water::SWIM_DRAFT;
            if surface > floor && surface <= feet + crate::movement::CONTACT_EPSILON {
                floor = surface;
            }
        }
        floor
    }

    /// One owner for both the simulated ray and the private aim readout.
    fn shot_cone(
        &self,
        shooter: &Player,
        weapon: WeaponType,
        arena: &crate::movement::Arena,
    ) -> f32 {
        let fighter = shooter.fighter_model(self.arena_feel());
        let moving = if self.vehicle_seat(shooter.id).is_some() || !fighter {
            0.0
        } else {
            let feet = shooter.y - PLAYER_FLOOR_Y;
            let grounded = crate::movement::grounded(
                feet,
                self.aim_floor(arena, shooter.x, shooter.z, feet),
                shooter.vy,
            );
            crate::movement::movement_cone_share(shooter.vx.hypot(shooter.vz), grounded)
        };
        if crate::combat::is_notary(shooter.campaign) {
            0.0
        } else if fighter && weapon != WeaponType::Scatter {
            weapon.spread_radians() * shooter.bloom.clamp(0.0, 1.0).max(moving)
        } else if fighter {
            weapon.spread_radians() * (1.0 + moving)
        } else {
            weapon.spread_radians()
        }
    }

    pub fn aim_state(&self, id: Uuid) -> Option<crate::protocol::AimState> {
        self.aim_state_in(id, &self.current_arena())
    }

    pub(crate) fn aim_state_in(
        &self,
        id: Uuid,
        arena: &crate::movement::Arena,
    ) -> Option<crate::protocol::AimState> {
        let player = self
            .players
            .iter()
            .find(|p| p.id == id && p.is_participant())?;
        let mounted = self
            .vehicle_seat(id)
            .is_some_and(|(_, seat)| seat == crate::protocol::VehicleSeat::Gunner);
        let weapon = if mounted {
            WeaponType::Flechette
        } else {
            player.weapon
        };
        Some(crate::protocol::AimState {
            player_id: id,
            tick: self.tick,
            weapon,
            cone_microradians: (self.shot_cone(player, weapon, arena) * 1_000_000.0).round() as u32,
            raise_ready_at: if mounted {
                None
            } else {
                player.weapon_ready_at.filter(|ready| *ready > self.tick)
            },
        })
    }

    /// Seeded 3D rays for both cover and targets, one per pellet. No height
    /// auto-aim or forgiveness cone: a ray must intersect the finite fighter volume.
    fn check_hitscan(
        &mut self,
        shooter_idx: usize,
        arena: &crate::movement::Arena,
        civilians: &[crate::movement::contact::ContactBody],
        tableau: &[crate::movement::Solid],
    ) -> ResolvedShot {
        let (origin, yaw, pitch, weapon, spread) = {
            let shooter = &self.players[shooter_idx];
            (
                [
                    shooter.x,
                    shooter.y - PLAYER_FLOOR_Y
                        + crate::combat::stance_eye(shooter.campaign, shooter.ducking),
                    shooter.z,
                ],
                shooter.yaw,
                shooter.pitch,
                shooter.weapon,
                self.shot_cone(shooter, shooter.weapon, arena),
            )
        };
        let volumes = self.shot_volumes(shooter_idx);
        let pellets = (0..weapon.pellets())
            .map(|_| {
                let samples = [self.next_f32(), self.next_f32()];
                let ray = crate::combat::Ray::dispersed(origin, yaw, pitch, spread, samples);
                let cover = ShotCover {
                    arena,
                    civilians,
                    tableau,
                };
                self.resolve_pellet(shooter_idx, cover, ray, weapon, volumes.as_deref())
            })
            .collect();
        ResolvedShot {
            vehicle_id: None,
            weapon,
            origin,
            pellets,
        }
    }

    fn resolve_pellet(
        &self,
        shooter_idx: usize,
        cover: ShotCover<'_>,
        ray: crate::combat::Ray,
        weapon: WeaponType,
        volumes: Option<&[([f32; 3], bool)]>,
    ) -> ResolvedPellet {
        let ShotCover {
            arena,
            civilians,
            tableau,
        } = cover;
        let mut closest_dist = weapon.range_units().min(HITSCAN_RANGE);
        let mut cover_distance = f32::INFINITY;
        let mut cover_solid = None;
        let mut cover_vehicle = None;
        let mut impact = ShotImpact::Range;
        if let Some(distance) = ray.floor(closest_dist) {
            cover_distance = distance;
            impact = ShotImpact::Solid {
                normal: [0.0, 1.0, 0.0],
            };
        }
        for (index, solid) in arena.solids.iter().enumerate() {
            if let Some(hit) = ray.solid(solid, closest_dist) {
                if hit.distance < cover_distance {
                    cover_distance = hit.distance;
                    cover_solid = Some(index);
                    impact = ShotImpact::Solid { normal: hit.normal };
                }
            }
        }
        for jeep in &self.vehicles {
            if jeep.state.seat(self.players[shooter_idx].id).is_some() {
                continue;
            }
            if let Some(hit) = crate::vehicles::ray_hit(&jeep.state, ray, closest_dist) {
                if hit.distance < cover_distance {
                    cover_distance = hit.distance;
                    cover_solid = None;
                    cover_vehicle = Some(jeep.state.id);
                    impact = ShotImpact::Solid { normal: hit.normal };
                }
            }
        }
        let mut closest_idx = None;
        // The struck fighter's tested feet height and stance, for the head band.
        let mut struck = (0.0, false);
        for body in tableau {
            if let Some(hit) = ray.solid(body, closest_dist) {
                if hit.distance < cover_distance
                    && (hit.distance < closest_dist || matches!(impact, ShotImpact::Range))
                {
                    closest_dist = hit.distance;
                    impact = ShotImpact::Fighter { normal: hit.normal };
                }
            }
        }
        for civilian in civilians {
            if let Some(hit) = ray.fighter_with_height(
                [civilian.from.x, civilian.from.y, civilian.from.z],
                civilian.radius,
                civilian.height,
                closest_dist,
            ) {
                if hit.distance < cover_distance
                    && (hit.distance < closest_dist || matches!(impact, ShotImpact::Range))
                {
                    closest_dist = hit.distance;
                    impact = ShotImpact::Fighter { normal: hit.normal };
                }
            }
        }
        for (i, target) in self.players.iter().enumerate() {
            if i == shooter_idx || !self.contact_eligible(target) {
                continue;
            }
            let (feet, ducking) = volumes.map_or(
                (
                    [target.x, target.y - PLAYER_FLOOR_Y, target.z],
                    target.ducking,
                ),
                |volumes| volumes[i],
            );
            if let Some(hit) = ray.actor_stance(feet, target.campaign, ducking, closest_dist) {
                if hit.distance < cover_distance
                    && (hit.distance < closest_dist || matches!(impact, ShotImpact::Range))
                {
                    closest_dist = hit.distance;
                    closest_idx = Some(i);
                    struck = (feet[1], ducking);
                    impact = ShotImpact::Fighter { normal: hit.normal };
                }
            }
        }
        let distance = closest_dist.min(cover_distance);
        ResolvedPellet {
            struck_feet_y: struck.0,
            struck_ducking: struck.1,
            vehicle: if matches!(impact, ShotImpact::Solid { .. }) {
                cover_vehicle
            } else {
                None
            },
            target: closest_idx,
            solid: if matches!(impact, ShotImpact::Solid { .. }) {
                cover_solid
            } else {
                None
            },
            distance,
            end: ray.point(distance),
            impact,
        }
    }
    /// Worn packs of living bodies, for the snapshot.
    fn jetpack_states(&self) -> Vec<crate::protocol::JetpackState> {
        self.players
            .iter()
            .filter(|p| p.hp > 0 && p.respawn_timer.is_none())
            .filter_map(|p| {
                p.jetpack.map(|pack| crate::protocol::JetpackState {
                    player_id: p.id,
                    fuel: pack.fuel,
                    thrusting: p.jet_thrusting,
                })
            })
            .collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        let sabotage = self.wire_sabotage();
        let sudden_death = self.round_state == RoundState::Active && self.sudden_death.is_some();
        let round_time_left = if let Some(state) = sabotage
            .as_ref()
            .filter(|_| self.round_state == RoundState::Active)
        {
            // Muster, then the live clock, then the charge's own clock.
            Some(state.clock_ticks.div_ceil(20))
        } else if sudden_death {
            // The clock stopped level; the next score decides.
            None
        } else if self.round_state == RoundState::Active {
            self.config
                .time_limit_ticks
                .map(|limit| (limit.saturating_sub(self.round_ticks)) / 20)
        } else if self.round_state == RoundState::Warmup {
            let remaining = self.config.warmup_ticks.saturating_sub(self.round_ticks);
            Some(remaining.div_ceil(20).max(1))
        } else {
            None
        };

        Snapshot {
            walker: self.walker.as_ref().map(|w| w.state.clone()),
            vehicles: self.vehicle_facts(),
            tick: self.tick,
            players: self
                .players
                .iter()
                .filter(|p| p.respawn_timer.is_none() && !p.eliminated && !p.detached)
                .map(|p| {
                    let behavior = self
                        .bots
                        .iter()
                        .find(|b| b.player_id == p.id)
                        .map(|b| format!("{:?}", b.behavior))
                        .or_else(|| p.display_behavior.clone());
                    let board = p.statistics.board();

                    PlayerState {
                        collidable: self.contact_eligible(p) && self.vehicle_seat(p.id).is_none(),
                        campaign: p.campaign,
                        id: p.id,
                        name: p.name.clone(),
                        x: p.x,
                        y: p.y,
                        z: p.z,
                        yaw: p.yaw,
                        pitch: p.pitch,
                        hp: p.hp,
                        armor: p.armor,
                        just_fired: p.just_fired,
                        behavior,
                        score: *self.scores.get(&p.id).unwrap_or(&0),
                        deaths: published_count(board.0),
                        attacks: published_count(board.1),
                        connects: published_count(board.2),
                        heads: published_count(board.3),
                        damage: published_count(board.4),
                        weapon: p.weapon.name().to_string(),
                        team: p.team,
                        lives: p.lives,
                        golden: p.golden,
                        ducking: p.ducking,
                        airborne: p.vy != 0.0,
                        body: p.is_participant().then_some(p.body),
                        dress: p.is_participant().then_some(p.dress),
                        ping: p.ping_ms,
                        objective: self.objective_tally(p.id),
                        sense: None,
                    }
                })
                .collect(),
            round_state: Some(format!("{:?}", self.round_state)),
            round_time_left,
            sudden_death,
            frag_limit: self.config.frag_limit,
            shot_results: self.shot_results.clone(),
            projectiles: self.projectile_states(),
            grenades: self.grenade_states(),
            assessor_canisters: self.assessor_canister_states(),
            rockets: self.rocket_states(),
            mines: self.mine_states(),
            remote_mines: self.remote_mine_states(),
            auditors: self.encounters.auditor_states(),
            paver_strips: self.encounters.paver_strips(),
            jetpacks: self.jetpack_states(),
            surveyor_marks: self.encounters.surveyor_marks(),
            explosions: self.explosion_results.clone(),
            mode_name: if self.map.is_authored() {
                "Campaign development"
            } else {
                MODE_NAME
            }
            .to_string(),
            playlist: if self.map.is_authored() {
                "Campaign development"
            } else {
                self.map.name()
            }
            .to_string(),
            pressure: if self.boss_id.is_some() {
                Some("compliance_drone".to_string())
            } else if self.compliance_ticks_left > 0 {
                Some("compliance".to_string())
            } else {
                None
            },
            // The epilogue is quiet: no Host, no development notice.
            host_line: if self.map.mission().is_some()
                || self.map.campaign_mission_id() == Some(crate::protocol::MissionId::StillHere)
            {
                String::new()
            } else if self.map.is_authored() {
                if self.map.has_encounters() || self.map.walker_geometry().is_some() {
                    "Campaign development: this mission slice is still being built."
                } else {
                    "Campaign development: encounters and objectives are not implemented."
                }
                .to_string()
            } else if self.round_state == RoundState::Ended {
                self.ended_host_line
                    .clone()
                    .unwrap_or_else(|| self.active_host_line())
            } else if let Some(line) = self.solo_broadcast.host_line.as_ref() {
                line.clone()
            } else if self.boss_id.is_some() {
                boss_host_line()
            } else if self.compliance_ticks_left > 0 {
                compliance_host_line()
            } else if self.round_state == RoundState::Warmup {
                let remaining = self.config.warmup_ticks.saturating_sub(self.round_ticks);
                let secs = remaining.div_ceil(20).max(1);
                match self.duel_intro_line() {
                    Some(intro) => format!("{intro} GOES LIVE IN {secs}."),
                    None => warmup_host_line(&self.display_map_name(), &self.roster_names, secs),
                }
            } else {
                self.active_host_line()
            },
            mvp: if self.round_state == RoundState::Ended {
                self.ended_mvp.clone()
            } else {
                None
            },
            mvp_frags: if self.round_state == RoundState::Ended {
                self.ended_mvp_frags
            } else {
                None
            },
            pickups: self
                .pickups
                .iter()
                .map(|p| p.to_state())
                .chain(self.dropped_guns.iter().map(drops::DroppedGun::to_state))
                .chain(self.golden_rail.as_ref().map(|gold| PickupState {
                    claim: crate::protocol::SupplyClaim::Contested,
                    pool: None,
                    id: GOLDEN_RAIL_PICKUP_ID.to_string(),
                    kind: GOLDEN_RAIL_PICKUP_ID.to_string(),
                    weapon: WeaponType::Rail.name().to_string(),
                    amount: None,
                    x: gold.x,
                    y: gold.y,
                    z: gold.z,
                    available: gold.holder.is_none(),
                    dropped: false,
                }))
                .chain(
                    self.article_blade
                        .as_ref()
                        .map(|blade| blade.pickup_state()),
                )
                .collect(),
            map_id: self.map.id(),
            map_name: self.display_map_name(),
            episode_id: if self.solo_broadcast.enabled {
                Some(EPISODE_ID_EP0.to_string())
            } else {
                None
            },
            episode_title: if self.solo_broadcast.enabled {
                Some(EPISODE_TITLE_EP0.to_string())
            } else {
                None
            },
            episode_objective: if self.solo_broadcast.enabled {
                Some(episode0_objective_chip())
            } else {
                None
            },
            episode_progress: if self.solo_broadcast.enabled {
                Some(self.episode_progress_chip())
            } else {
                None
            },
            episode_phase: if self.solo_broadcast.enabled {
                Some(self.solo_broadcast.phase.wire().to_string())
            } else {
                None
            },
            jammer_dish: self.jammer_dish_state(),
            team_scores: (self.config.rules.mode() == crate::protocol::GameMode::Tdm)
                .then_some(self.team_scores),
            flags: self.wire_flags(),
            capture_scores: (self.config.rules.mode() == crate::protocol::GameMode::Ctf)
                .then_some(self.capture_scores),
            capture_limit: (self.config.rules.mode() == crate::protocol::GameMode::Ctf).then_some(
                self.config
                    .capture_limit
                    .unwrap_or(crate::rules::CTF_CAPTURE_LIMIT),
            ),
            sabotage,
            conquest: self.conquest.clone(),
            article_blade: self.article_blade_snapshot(),
            podium: self.podium(),
            duel_queue: self.duel_queue.clone(),
        }
    }

    fn article_blade_snapshot(&self) -> Option<crate::protocol::ArticleBladeState> {
        let blade = self.article_blade.as_ref()?;
        let uses = blade
            .holder()
            .and_then(|id| self.players.iter().find(|p| p.id == id))
            .map(|p| p.inventory.article_blade_uses())
            .unwrap_or(0);
        Some(blade.state(uses))
    }

    fn jammer_dish_state(&self) -> Option<crate::protocol::JammerDishState> {
        if !self.solo_broadcast.enabled {
            return None;
        }
        let sb = &self.solo_broadcast;
        match sb.phase {
            EpisodePhase::Jammer => Some(crate::protocol::JammerDishState {
                x: 0.0,
                y: 0.35,
                z: 0.0,
                live: true,
                seized: false,
            }),
            EpisodePhase::Auditor | EpisodePhase::Won if sb.jammer_seized => {
                Some(crate::protocol::JammerDishState {
                    x: 0.0,
                    y: 0.35,
                    z: 0.0,
                    live: false,
                    seized: true,
                })
            }
            _ => None,
        }
    }

    /// Refresh sticky Warmup Host roster line from current rule-bot display names.
    /// Clears when `names` is empty so mid-join falls back to the default league line.
    pub fn set_roster_host_line_from_names(&mut self, names: &[String]) {
        self.roster_names = names.to_vec();
        if names.is_empty() {
            self.roster_host_line = None;
        } else {
            self.roster_host_line = Some(roster_host_line(names));
        }
    }

    /// Enable Scrap League Solo Broadcast Episode 0 (Calibration / Central Parking).
    /// Relabels rule bots as NODS, disables timed Compliance Drone (Auditor is gated),
    /// and arms episode chrome. Safe to call once at boot.
    pub fn enable_solo_broadcast_ep0(&mut self) {
        self.solo_broadcast = SoloBroadcastEp0 {
            enabled: true,
            started: false,
            nods_cleared: 0,
            nods_goal: EP0_NODS_GOAL,
            jammer_seized: false,
            phase: EpisodePhase::Nods,
            host_line: Some(episode0_host_line_cold_open()),
        };
        // Auditor spawns after jammer seize, not on a timed mid-round drone.
        self.config.boss_spawn_ticks = None;
        // Insanely-fun: time-to-first-frag under ~30s. Short Warmup, keep guns loud.
        self.config.warmup_ticks = 20; // 1s
                                       // Slightly earlier compliance ping as Continuance probe-van flavor.
        self.config.compliance_ping_ticks = Some(20 * 8);
        self.relabel_rule_bots_as_nods();
    }

    pub(crate) fn relabel_rule_bots_as_nods(&mut self) {
        let mut n = 0u32;
        for player in &mut self.players {
            if player.is_boss || player.role == Role::Human {
                continue;
            }
            if self.bots.iter().any(|b| b.player_id == player.id) {
                n += 1;
                player.name = format!("NODS-{n:02}");
            }
        }
        let names: Vec<String> = self
            .players
            .iter()
            .filter(|p| self.bots.iter().any(|b| b.player_id == p.id) && !p.is_boss)
            .map(|p| p.name.clone())
            .collect();
        self.set_roster_host_line_from_names(&names);
    }

    /// Humans and fighters in the room. Spectators are neither. Rule bots count
    /// as fighters, matching [`Self::live_status`].
    pub(crate) fn participant_counts(&self) -> (u32, u32) {
        let mut humans = 0u32;
        let mut fighters = 0u32;
        for player in &self.players {
            if !player.is_participant() {
                continue;
            }
            match player.role {
                Role::Human => {
                    humans = humans.saturating_add(1);
                    fighters = fighters.saturating_add(1);
                }
                Role::Agent => fighters = fighters.saturating_add(1),
                Role::Spectator => {}
            }
        }
        (humans, fighters)
    }

    /// Directory line. Bots are the server's own fighters. Agents joined.
    pub fn live_status(&self, connections: usize) -> crate::protocol::LiveStatus {
        let mut humans = 0;
        let mut agents = 0;
        let mut bots = 0;
        for player in &self.players {
            if !player.is_participant() {
                continue;
            }
            match player.role {
                Role::Human => humans += 1,
                Role::Agent if self.is_rule_bot(player.id) => bots += 1,
                Role::Agent => agents += 1,
                Role::Spectator => {}
            }
        }
        crate::protocol::LiveStatus {
            schema_version: 2,
            kind: if self.map.is_campaign() {
                "campaign"
            } else {
                "arena"
            }
            .to_string(),
            map: self.display_map_name(),
            round: self.round_number,
            tick: self.tick,
            fighters: humans + agents + bots,
            humans,
            agents,
            bots,
            connections,
            mode: self.config.rules.mode().id().to_string(),
            mutators: self
                .config
                .rules
                .mutators()
                .iter()
                .map(|m| m.id().to_string())
                .collect(),
            health: None,
            ops: None,
            gameplay_version: Some(crate::protocol::GAMEPLAY_VERSION),
            geometry_version: Some(crate::protocol::GEOMETRY_VERSION),
            fun_metrics: false,
        }
    }

    fn active_host_line(&self) -> String {
        // A Duel with both seats taken keeps its intro up, the book live.
        if let Some(intro) = self.duel_intro_line() {
            return intro;
        }
        if self.map == MapKind::ArenaDuel
            && self.config.rules.mode() == crate::protocol::GameMode::Ffa
        {
            default_host_line()
        } else {
            round_open_host_line(
                &format!("{} / {}", self.display_map_name(), self.config.rules.name()),
                &self.roster_names,
            )
        }
    }

    fn display_map_name(&self) -> String {
        // Episode 0 face "Central Parking" only when geometry is Arena Duel (map 1).
        // Compliance Yard (map 2) must not lie as Central Parking.
        if self.solo_broadcast.enabled && self.map == MapKind::ArenaDuel {
            EPISODE_MAP_LARAK_LOT.to_string()
        } else {
            self.map.name().to_string()
        }
    }

    fn episode_progress_chip(&self) -> String {
        let sb = &self.solo_broadcast;
        let nods = format!(
            "NODS {}/{}",
            sb.nods_cleared.min(sb.nods_goal),
            sb.nods_goal
        );
        let jammer = if sb.jammer_seized {
            "JAMMER OK"
        } else if sb.phase == EpisodePhase::Jammer {
            "SEIZE JAMMER"
        } else {
            "JAMMER"
        };
        let auditor = match sb.phase {
            EpisodePhase::Auditor => "AUDITOR LIVE",
            EpisodePhase::Won => "AUDITOR DOWN",
            EpisodePhase::Failed => "FAILED",
            _ => "AUDITOR",
        };
        format!("{nods} | {jammer} | {auditor}")
    }

    pub(crate) fn maybe_start_episode(&mut self) {
        if !self.solo_broadcast.enabled || self.solo_broadcast.started {
            return;
        }
        self.solo_broadcast.started = true;
        self.solo_broadcast.host_line = Some(episode0_host_line_cold_open());
        self.events.push(GameEvent::EpisodeStart {
            id: EPISODE_ID_EP0.to_string(),
            title: EPISODE_TITLE_EP0.to_string(),
            objective: episode0_objective_chip(),
            host_line: episode0_host_line_cold_open(),
            map_name: self.display_map_name(),
        });
        tracing::info!(
            "Solo Broadcast Episode 0 started (Calibration / {})",
            self.display_map_name()
        );
    }

    /// True when `id` is a server rule-bot controller (not MCP/Agent meatbag).
    fn is_rule_bot(&self, id: Uuid) -> bool {
        self.bots.iter().any(|b| b.player_id == id)
    }

    /// Meatbag scrap path: Human, or Agent that is not a rule bot / Auditor.
    fn is_meatbag_id(&self, id: Uuid) -> bool {
        let Some(player) = self.players.iter().find(|p| p.id == id) else {
            return false;
        };
        match player.role {
            Role::Human => true,
            Role::Agent => !player.is_boss && !self.is_rule_bot(id),
            Role::Spectator => false,
        }
    }

    /// NODS rule-bot victim: NODS-* name or bot controller, never boss/Auditor.
    fn is_nods_victim_id(&self, id: Uuid) -> bool {
        let Some(player) = self.players.iter().find(|p| p.id == id) else {
            return false;
        };
        if player.is_boss {
            return false;
        }
        player.name.starts_with("NODS-") || self.is_rule_bot(id)
    }

    /// Credit Calibration NODS progress for a meatbag frag of a NODS victim.
    pub(crate) fn note_nods_frag(&mut self, killer_id: Uuid, victim_id: Uuid) {
        if !self.solo_broadcast.enabled {
            return;
        }
        if self.solo_broadcast.phase != EpisodePhase::Nods {
            return;
        }
        if !self.is_meatbag_id(killer_id) {
            return;
        }
        if !self.is_nods_victim_id(victim_id) {
            return;
        }
        self.solo_broadcast.nods_cleared = self.solo_broadcast.nods_cleared.saturating_add(1);
        let cleared = self.solo_broadcast.nods_cleared;
        let goal = self.solo_broadcast.nods_goal;
        // Rate-sane Host bump: one sticky line per credited clear. Goal clear
        // hands Host to jammer only (no double booth beat).
        if cleared < goal {
            self.solo_broadcast.host_line = Some(episode0_host_line_nods_tick(cleared, goal));
        }
        if cleared >= goal {
            self.solo_broadcast.phase = EpisodePhase::Jammer;
            self.solo_broadcast.host_line = Some(episode0_host_line_jammer());
            tracing::info!("Episode 0: NODS cleared, jammer dish is live");
        }
    }

    pub(crate) fn try_seize_jammer(&mut self) {
        if !self.solo_broadcast.enabled || self.solo_broadcast.phase != EpisodePhase::Jammer {
            return;
        }
        let meatbag_near = self
            .players
            .iter()
            .filter(|p| p.respawn_timer.is_none())
            .filter(|p| (p.x * p.x + p.z * p.z).sqrt() <= EP0_JAMMER_RADIUS)
            .any(|p| match p.role {
                Role::Human => true,
                Role::Agent => !p.is_boss && !self.bots.iter().any(|b| b.player_id == p.id),
                Role::Spectator => false,
            });
        if !meatbag_near {
            return;
        }
        self.solo_broadcast.jammer_seized = true;
        self.solo_broadcast.phase = EpisodePhase::Auditor;
        self.solo_broadcast.host_line = Some(episode0_host_line_auditor());
        self.spawn_auditor();
        tracing::info!("Episode 0: jammer seized, Auditor inbound");
    }

    /// Continuance Auditor elite (clipboard shield). Reuses Compliance AI path.
    pub fn spawn_auditor(&mut self) -> Option<Uuid> {
        if self.boss_spawned || self.boss_id.is_some() {
            return None;
        }
        if self.round_state != RoundState::Active {
            return None;
        }
        let id = self.new_entity_id();
        let name = AUDITOR_NAME.to_string();
        self.players.push(Player {
            statistics: Default::default(),
            campaign: None,
            id,
            name: name.clone(),
            x: 0.0,
            y: 2.2,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            vy: 0.0,
            hp: BOSS_MAX_HP,
            armor: 50,
            pending_action: Action::default(),
            jump_requested: false,
            dodge_requested: false,
            dodge_cooldown: 0,
            fire_cooldown: 0,
            repeater_cycle: repeater::RepeaterCycle::default(),
            bloom: 0.0,
            weapon_ready_at: None,
            since_shot: u32::MAX,
            interaction_requested: false,
            throw_requested: false,
            grenade_cooldown: 0,
            place_requested: false,
            mine_cooldown: 0,
            reload_requested: false,
            fire_requested: false,
            fire_tap: false,
            remote_place_requested: false,
            remote_trigger_requested: false,
            remote_cooldown: 0,
            respawn_timer: None,
            just_fired: false,
            role: Role::Agent,
            weapon: WeaponType::Rail,
            last_non_blade_weapon: WeaponType::Rail,
            fire_latched: false,
            inventory: crate::inventory::Inventory::new(
                crate::protocol::EquipmentPolicy::FullArsenal,
            ),
            bot_senses: bot_senses::BotSenses::default(),
            last_speak_tick: None,
            is_boss: true,
            killstreak: 0,
            ping_ms: None,
            display_behavior: None,
            last_input_seq: None,
            last_received_seq: None,
            view_lag: None,
            movement_epoch: 1,
            last_movement_tick: None,
            vx: 0.0,
            vz: 0.0,
            last_move_speed: 0.0,
            last_jump_input: false,
            jetpack: None,
            jet_thrusting: false,
            team: None,
            lives: None,
            eliminated: false,
            detached: false,
            golden: false,
            ducking: false,
            body: crate::protocol::BodyKind::Human,
            dress: crate::protocol::Dress::default(),
        });
        self.bots
            .push(BotController::new(id, BotBehavior::Compliance));
        self.scores.insert(id, 0);
        self.boss_id = Some(id);
        self.boss_spawned = true;
        self.events.push(GameEvent::BossSpawn {
            name: name.clone(),
            boss_id: id,
            message: episode0_host_line_auditor(),
            hp: BOSS_MAX_HP,
        });
        tracing::info!(target: crate::logging::FEED_TARGET, "Auditor spawned ({})", id);
        Some(id)
    }

    pub(crate) fn complete_episode(&mut self, reason: String) {
        if !self.solo_broadcast.enabled || self.solo_broadcast.phase == EpisodePhase::Won {
            return;
        }
        self.solo_broadcast.phase = EpisodePhase::Won;
        let host = episode0_host_line_win();
        self.solo_broadcast.host_line = Some(host.clone());
        self.events.push(GameEvent::EpisodeComplete {
            id: EPISODE_ID_EP0.to_string(),
            reason: reason.clone(),
            host_line: host,
            unlock_teaser: episode0_unlock_teaser(),
        });
        tracing::info!("Episode 0 complete: {reason}");
        self.end_round(reason);
    }

    pub(crate) fn fail_episode(&mut self, reason: String) {
        if !self.solo_broadcast.enabled {
            self.end_round(reason);
            return;
        }
        if self.solo_broadcast.phase == EpisodePhase::Won
            || self.solo_broadcast.phase == EpisodePhase::Failed
        {
            return;
        }
        self.solo_broadcast.phase = EpisodePhase::Failed;
        let host = episode0_host_line_fail();
        self.solo_broadcast.host_line = Some(host.clone());
        self.events.push(GameEvent::EpisodeFail {
            id: EPISODE_ID_EP0.to_string(),
            reason: reason.clone(),
            host_line: host,
        });
        tracing::info!("Episode 0 fail: {reason}");
        self.end_round("Citizen Handle assigned".to_string());
    }

    pub(crate) fn tick_solo_broadcast(&mut self) {
        if !self.solo_broadcast.enabled {
            return;
        }
        self.maybe_start_episode();
        if self.round_state == RoundState::Active {
            self.try_seize_jammer();
        }
    }

    fn reset_pickups(&mut self) {
        self.reset_vehicles();
        self.pickups = self.map.pickups();
        self.golden_rail = None;
        self.dropped_guns.clear();
        if let Some(blade) = self.article_blade.as_mut() {
            blade.reset(self.tick);
        }
        if self.map.is_campaign() {
            return;
        }
        self.add_sabotage_pads();
        // Every free-for-all life starts on the Pistol, so the floor carries
        // enough guns that no spawn is a long walk from one. An armed start
        // (Full Arsenal, Golden Rail, a weapon-only mutator) has no use for
        // them, and its bag could not hold a gun outside the arsenal.
        if self.sidearm_start() && !self.solo_broadcast.enabled {
            self.pickups.extend(self.map.scrap_pads());
        }
        if self.config.rules.has(Mutator::GoldenRail) {
            let pad = self
                .pickups
                .iter()
                .position(|pad| pad.kind == PickupKind::Weapon(WeaponType::Rail));
            let (x, y, z, floor) = match pad {
                Some(index) => {
                    let pad = self.pickups.remove(index);
                    (pad.x, pad.y, pad.z, pad.floor)
                }
                None => (0.0, 0.4, 0.0, 0.0),
            };
            self.golden_rail = Some(GoldenRail {
                x,
                y,
                z,
                floor,
                holder: None,
            });
        }
        if self.config.rules.only_weapon().is_some() {
            // One weapon for everybody: nothing on the floor to change it.
            self.pickups.retain(|pad| {
                !matches!(
                    pad.kind,
                    PickupKind::Weapon(_)
                        | PickupKind::Ammo { .. }
                        | PickupKind::Grenade { .. }
                        | PickupKind::ProximityMine { .. }
                        | PickupKind::RemoteMine { .. }
                )
            });
        }
    }

    /// Decrement pad respawn timers and claim available pads on touch.
    fn tick_pickups(&mut self) {
        let arena_feel = self.arena_feel();
        self.claim_golden_rail();
        if self.round_state == RoundState::Active {
            if let Some(blade) = self.article_blade.as_mut() {
                blade.tick_active(self.tick);
            }
        }
        let mut blade_outside = Vec::new();
        let mut blade_claim = None;
        if let Some(blade) = &self.article_blade {
            let feet = blade.feet();
            let arena = self.current_arena();
            for player in &self.players {
                if player.respawn_timer.is_some()
                    || player.hp <= 0
                    || player.detached
                    || player.is_boss
                    || player.eliminated
                    || player.is_campaign_enemy()
                    || player.is_campaign_companion()
                    || !crate::mission::actor_active(
                        self.mission.as_ref(),
                        player.id,
                        player.campaign,
                    )
                {
                    continue;
                }
                let dx = player.x - feet[0];
                let dz = player.z - feet[2];
                let dy = (player.y - PLAYER_FLOOR_Y - feet[1]).abs();
                let inside = (dx * dx + dz * dz <= PICKUP_CLAIM_RADIUS * PICKUP_CLAIM_RADIUS)
                    && (dy <= PICKUP_CLAIM_HEIGHT);
                if !inside {
                    blade_outside.push(player.id);
                } else if blade.is_eligible_outside(player.id) && blade_claim.is_none() {
                    let eye = [
                        player.x,
                        player.y - PLAYER_FLOOR_Y
                            + crate::combat::stance_eye(player.campaign, player.ducking),
                        player.z,
                    ];
                    let pad_pos = [feet[0], feet[1] + 0.4, feet[2]];
                    if crate::combat::line_of_sight(eye, pad_pos, &arena.solids) {
                        blade_claim = Some(player.id);
                    }
                }
            }
        }
        if let Some(blade) = self.article_blade.as_mut() {
            for id in blade_outside {
                blade.record_outside(id);
            }
            if let Some(winner_id) = blade_claim {
                blade.claim(winner_id, self.tick);
            }
        }
        if let Some(winner_id) = blade_claim {
            if let Some(player) = self.players.iter_mut().find(|p| p.id == winner_id) {
                if player.weapon != WeaponType::ArticleBlade {
                    player.last_non_blade_weapon = player.weapon;
                }
                player.inventory.grant_article_blade(12);
                player.inventory.release_trigger();
                player.weapon = WeaponType::ArticleBlade;
            }
        }
        for pad in &mut self.pickups {
            if let Some(timer) = pad.respawn_timer.as_mut() {
                *timer = timer.saturating_sub(1);
                if *timer == 0 {
                    pad.respawn_timer = None;
                    pad.available = true;
                }
            }
        }

        // Collect claims (player_id, pad index) without holding dual borrows.
        // A parked pawn keeps its last position. It must not take the pad
        // it is standing on while the player is gone.
        let mut claims: Vec<(Uuid, usize)> = Vec::new();
        for player in &self.players {
            if player.respawn_timer.is_some()
                || player.hp <= 0
                || player.detached
                || player.is_boss
                || player.eliminated
                || player.is_campaign_enemy()
                || player.is_campaign_companion()
                || !crate::mission::actor_active(self.mission.as_ref(), player.id, player.campaign)
            {
                continue;
            }
            for (pi, pad) in self.pickups.iter().enumerate() {
                if !pad.available {
                    continue;
                }
                if pad.claim == crate::protocol::SupplyClaim::Personal
                    && player.inventory.claimed(&pad.id)
                {
                    continue;
                }
                let useful = match pad.kind {
                    PickupKind::Weapon(weapon) => player.inventory.weapon_pad_useful(weapon),
                    PickupKind::Ammo { pool, .. } => player.inventory.needs_ammo(pool),
                    PickupKind::Grenade { .. } => {
                        let cap = if self.arena_grenade_life() { 1 } else { 6 };
                        player.inventory.only().is_none() && player.inventory.grenades() < cap
                    }
                    PickupKind::ProximityMine { .. } => {
                        player.inventory.only().is_none()
                            && player.inventory.mines() < crate::protocol::MINE_CARRY_CAP
                    }
                    PickupKind::RemoteMine { .. } => {
                        player.inventory.only().is_none()
                            && player.inventory.remote_mines()
                                < crate::protocol::REMOTE_MINE_CARRY_CAP
                    }
                    PickupKind::Health => player.hp < PLAYER_MAX_HP,
                    PickupKind::Armor => player.armor < PLAYER_MAX_ARMOR,
                    PickupKind::Plate => player.armor < PLATE_MAX_ARMOR,
                };
                if !useful {
                    continue;
                }
                let dx = player.x - pad.x;
                let dz = player.z - pad.z;
                // On roughly the pad's floor, not merely over its footprint.
                if (player.y - PLAYER_FLOOR_Y - pad.floor).abs() > PICKUP_CLAIM_HEIGHT {
                    continue;
                }
                if dx * dx + dz * dz <= PICKUP_CLAIM_RADIUS * PICKUP_CLAIM_RADIUS
                    && (!self.map.is_authored()
                        || crate::combat::line_of_sight(
                            [
                                player.x,
                                player.y - PLAYER_FLOOR_Y
                                    + crate::combat::stance_eye(player.campaign, player.ducking),
                                player.z,
                            ],
                            [pad.x, pad.y, pad.z],
                            &self.current_arena().solids,
                        ))
                {
                    claims.push((player.id, pi));
                    break; // one pad per player per tick
                }
            }
        }

        for (player_id, pad_idx) in claims {
            let pad = &mut self.pickups[pad_idx];
            if !pad.available {
                continue; // raced / already taken this tick
            }
            let kind = pad.kind;
            let amount = pad.amount;
            let secret = pad.secret;
            let claim = pad.claim;
            let pickup_id = pad.id.clone();
            // Campaign stock is consumed until the authoritative party reset.
            // Arcade pads retain their timed circulation around the map.
            let respawn = (!self.map.is_campaign()).then(|| pad.clock(&self.config.rules));
            if claim == crate::protocol::SupplyClaim::Contested {
                pad.available = false;
                pad.respawn_timer = respawn;
            }
            let scaled_rounds = match kind {
                PickupKind::Ammo { rounds, .. } => self.supply_rounds(rounds, secret),
                PickupKind::Weapon(weapon) => self.supply_rounds(weapon.pickup_rounds(), secret),
                _ => 0,
            };
            let scaled_amount = match kind {
                PickupKind::Health => {
                    self.campaign_supply_amount(CampaignSupply::Health, amount, secret)
                }
                PickupKind::Armor => {
                    self.campaign_supply_amount(CampaignSupply::Armor, amount, secret)
                }
                _ => amount,
            };

            let arena_grenade = self.arena_grenade_life();
            let Some(player) = self.players.iter_mut().find(|p| p.id == player_id) else {
                continue;
            };
            if claim == crate::protocol::SupplyClaim::Personal {
                player.inventory.record_claim(pickup_id.clone());
            }
            if secret {
                player.statistics.secret(&pickup_id);
            }
            let (weapon_wire, amount_wire, label) = match kind {
                PickupKind::Grenade { count } => {
                    let gained = if arena_grenade {
                        player.inventory.grant_grenades_capped(count, 1)
                    } else {
                        player.inventory.grant_grenades(count)
                    };
                    (
                        String::new(),
                        Some(i32::from(gained)),
                        format!("+{gained} grenades"),
                    )
                }
                PickupKind::ProximityMine { count } => {
                    let gained = player.inventory.grant_mines(count);
                    (
                        String::new(),
                        Some(i32::from(gained)),
                        format!("+{gained} proximity mines"),
                    )
                }
                PickupKind::RemoteMine { count } => {
                    let gained = player.inventory.grant_remote_mines(count);
                    (
                        String::new(),
                        Some(i32::from(gained)),
                        format!("+{gained} remote mines"),
                    )
                }
                PickupKind::Weapon(w) => {
                    let discovered = !player.inventory.owns(w);
                    player.inventory.grant_weapon_rounds(w, scaled_rounds);
                    // An armed arcade human already chose a gun. The pad fills
                    // the bag. An unarmed arsenal has no other switch, and a
                    // newly found discovery weapon still becomes current.
                    let switches = discovered
                        || (player.inventory.policy()
                            == crate::protocol::EquipmentPolicy::FullArsenal
                            && !player.inventory.armed());
                    if switches {
                        player.select_weapon(w, arena_feel, self.tick);
                    }
                    (w.name().to_string(), None, w.name().to_string())
                }
                PickupKind::Ammo { pool, .. } => {
                    let gained = player.inventory.grant_ammo(pool, scaled_rounds);
                    (
                        String::new(),
                        Some(i32::from(gained)),
                        format!("{pool:?} ammunition"),
                    )
                }
                PickupKind::Health => {
                    let before = player.hp;
                    player.hp = (player.hp + scaled_amount).min(PLAYER_MAX_HP);
                    let gained = player.hp - before;
                    (String::new(), Some(gained), format!("+{} HP", gained))
                }
                PickupKind::Armor => {
                    let before = player.armor;
                    player.armor = (player.armor + scaled_amount).min(PLAYER_MAX_ARMOR);
                    let gained = player.armor - before;
                    (String::new(), Some(gained), format!("+{} armor", gained))
                }
                PickupKind::Plate => {
                    let before = player.armor;
                    player.armor = (player.armor + amount).min(PLATE_MAX_ARMOR);
                    let gained = player.armor - before;
                    (
                        String::new(),
                        Some(gained),
                        format!("Custody Plate +{gained}"),
                    )
                }
            };
            let name = player.name.clone();
            self.events.push(GameEvent::Pickup {
                player: name.clone(),
                player_id,
                kind: kind.wire_name().to_string(),
                weapon: weapon_wire,
                amount: amount_wire,
                pickup_id: pickup_id.clone(),
                secret,
            });
            tracing::info!(target: crate::logging::FEED_TARGET, "PICKUP: {} claimed {} ({})", name, label, pickup_id);
        }
    }

    /// Plated armour over the ordinary cap drains back a point a second, so
    /// the Custody Plate is worth taking again before it has run out.
    fn drain_plate(&mut self) {
        if !self.tick.is_multiple_of(PLATE_DECAY_TICKS) {
            return;
        }
        for player in &mut self.players {
            if player.armor > PLAYER_MAX_ARMOR {
                player.armor -= 1;
            }
        }
    }

    fn fire_compliance_ping(&mut self) {
        self.compliance_fired = true;
        self.compliance_ticks_left = self.config.compliance_duration_ticks;
        self.events.push(GameEvent::CompliancePing {
            message: compliance_host_line(),
            duration_ticks: self.config.compliance_duration_ticks,
        });
        tracing::info!(target: crate::logging::FEED_TARGET,
            "Compliance ping fired (duration {} ticks)",
            self.config.compliance_duration_ticks
        );
    }

    /// Drop the Continuance Compliance Drone into the Active scrap (once per round).
    pub fn spawn_compliance_drone(&mut self) -> Option<Uuid> {
        if self.boss_spawned || self.boss_id.is_some() {
            return None;
        }
        if self.round_state != RoundState::Active {
            return None;
        }
        let id = self.new_entity_id();
        self.players.push(Player {
            statistics: Default::default(),
            campaign: None,
            id,
            name: BOSS_NAME.to_string(),
            x: 0.0,
            y: 2.2 + self.current_arena().support_height(0.0, 0.0, f32::INFINITY),
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            vy: 0.0,
            hp: BOSS_MAX_HP,
            armor: 0,
            pending_action: Action::default(),
            jump_requested: false,
            dodge_requested: false,
            dodge_cooldown: 0,
            fire_cooldown: 0,
            repeater_cycle: repeater::RepeaterCycle::default(),
            bloom: 0.0,
            weapon_ready_at: None,
            since_shot: u32::MAX,
            interaction_requested: false,
            throw_requested: false,
            grenade_cooldown: 0,
            place_requested: false,
            mine_cooldown: 0,
            reload_requested: false,
            fire_requested: false,
            fire_tap: false,
            remote_place_requested: false,
            remote_trigger_requested: false,
            remote_cooldown: 0,
            respawn_timer: None,
            just_fired: false,
            role: Role::Agent,
            weapon: WeaponType::Rail,
            last_non_blade_weapon: WeaponType::Rail,
            fire_latched: false,
            inventory: crate::inventory::Inventory::new(
                crate::protocol::EquipmentPolicy::FullArsenal,
            ),
            bot_senses: bot_senses::BotSenses::default(),
            last_speak_tick: None,
            is_boss: true,
            killstreak: 0,
            ping_ms: None,
            display_behavior: None,
            last_input_seq: None,
            last_received_seq: None,
            view_lag: None,
            movement_epoch: 1,
            last_movement_tick: None,
            vx: 0.0,
            vz: 0.0,
            last_move_speed: 0.0,
            last_jump_input: false,
            jetpack: None,
            jet_thrusting: false,
            team: None,
            lives: None,
            eliminated: false,
            detached: false,
            golden: false,
            ducking: false,
            body: crate::protocol::BodyKind::Human,
            dress: crate::protocol::Dress::default(),
        });
        self.bots
            .push(BotController::new(id, BotBehavior::Compliance));
        self.scores.insert(id, 0);
        self.boss_id = Some(id);
        self.boss_spawned = true;
        self.events.push(GameEvent::BossSpawn {
            name: BOSS_NAME.to_string(),
            boss_id: id,
            message: boss_host_line(),
            hp: BOSS_MAX_HP,
        });
        tracing::info!(target: crate::logging::FEED_TARGET, "Compliance Drone spawned ({})", id);
        Some(id)
    }

    /// Round-end dismiss: emit boss_down (no killer) then scrub the drone.
    fn wipe_boss_for_round_end(&mut self) {
        let Some(id) = self.boss_id else {
            return;
        };
        let alive = self
            .players
            .iter()
            .any(|p| p.id == id && p.hp > 0 && p.respawn_timer.is_none());
        if !alive {
            self.clear_boss();
            return;
        }
        let name = self
            .players
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| BOSS_NAME.to_string());
        self.events.push(GameEvent::BossDown {
            name,
            boss_id: id,
            killer: None,
            message: boss_round_wipe_host_line(),
        });
        self.clear_boss();
        tracing::info!(target: crate::logging::FEED_TARGET, "Boss wiped on round end ({})", id);
    }

    fn clear_boss(&mut self) {
        if let Some(id) = self.boss_id.take() {
            self.players.retain(|p| p.id != id);
            self.bots.retain(|b| b.player_id != id);
            self.scores.remove(&id);
        }
        self.boss_spawned = false;
        // Also scrub any orphaned boss players (round recycle safety).
        let orphan_ids: Vec<Uuid> = self
            .players
            .iter()
            .filter(|p| p.is_boss)
            .map(|p| p.id)
            .collect();
        for id in orphan_ids {
            self.players.retain(|p| p.id != id);
            self.bots.retain(|b| b.player_id != id);
            self.scores.remove(&id);
        }
    }

    fn reap_dead_boss(&mut self) {
        let Some(boss_id) = self.boss_id else {
            return;
        };
        let dead = self
            .players
            .iter()
            .find(|p| p.id == boss_id)
            .map(|p| p.hp <= 0)
            .unwrap_or(true);
        if !dead {
            return;
        }
        self.players.retain(|p| p.id != boss_id);
        self.bots.retain(|b| b.player_id != boss_id);
        self.scores.remove(&boss_id);
        self.boss_id = None;
    }

    /// True when `id` is a named scrap rule bot (not Continuance Compliance).
    pub fn is_named_rule_bot(&self, id: Uuid) -> bool {
        self.bots
            .iter()
            .any(|b| b.player_id == id && b.behavior != BotBehavior::Compliance)
    }

    fn taunt_roll(tick: u64, player_id: Uuid, salt: u64) -> u64 {
        tick.wrapping_mul(2654435761)
            .wrapping_add(player_id.as_u128() as u64)
            .wrapping_add(salt)
            % 100
    }

    /// Probabilistic callout for a named rule bot.
    /// Silent on miss / RateLimited / Rejected (no Error unicast spam for bots).
    pub fn maybe_rule_bot_taunt(
        &mut self,
        player_id: Uuid,
        kind: BotTauntKind,
        chance_pct: u64,
        to_id: Option<Uuid>,
    ) {
        if !self.is_named_rule_bot(player_id) {
            return;
        }
        let salt = match kind {
            BotTauntKind::Frag => 11,
            BotTauntKind::Death => 22,
            BotTauntKind::Killstreak => 33,
            BotTauntKind::Warmup => 44,
        };
        if Self::taunt_roll(self.tick, player_id, salt) >= chance_pct {
            return;
        }
        let _ = self.try_rule_bot_taunt_to(player_id, kind, to_id);
    }

    /// Always attempt a callsign-flavored speak (still respects SPEAK_COOLDOWN).
    pub fn try_rule_bot_taunt(&mut self, player_id: Uuid, kind: BotTauntKind) -> SpeakOutcome {
        self.try_rule_bot_taunt_to(player_id, kind, None)
    }

    /// A callsign-flavored speak said to one fighter (`to_id`), or to the room.
    pub fn try_rule_bot_taunt_to(
        &mut self,
        player_id: Uuid,
        kind: BotTauntKind,
        to_id: Option<Uuid>,
    ) -> SpeakOutcome {
        if !self.is_named_rule_bot(player_id) {
            return SpeakOutcome::Rejected;
        }
        let name = match self.players.iter().find(|p| p.id == player_id) {
            Some(p) => p.name.clone(),
            None => return SpeakOutcome::Rejected,
        };
        let salt = self.tick ^ (player_id.as_u128() as u64);
        let line = rule_bot_taunt_line(&name, kind, salt);
        self.try_speak_to(player_id, &line, to_id)
    }

    /// During Warmup, occasionally one dialed-in rule bot speaks a tuning-in line.
    fn maybe_warmup_rule_bot_taunts(&mut self) {
        if self.round_ticks == 0 || !self.round_ticks.is_multiple_of(RULE_BOT_WARMUP_TAUNT_EVERY) {
            return;
        }
        let rule_bots: Vec<Uuid> = self
            .bots
            .iter()
            .filter(|b| b.behavior != BotBehavior::Compliance)
            .map(|b| b.player_id)
            .collect();
        if rule_bots.is_empty() {
            return;
        }
        let idx = (self.tick as usize) % rule_bots.len();
        self.maybe_rule_bot_taunt(
            rule_bots[idx],
            BotTauntKind::Warmup,
            RULE_BOT_TAUNT_WARMUP_PCT,
            None,
        );
    }

    /// Validate and emit an off-tick speak event.
    pub fn try_speak(&mut self, player_id: Uuid, raw_text: &str) -> SpeakOutcome {
        self.try_speak_to(player_id, raw_text, None)
    }

    /// A callout said to one fighter (`to_id`), such as a frag taunt to its
    /// victim. Same limits as `try_speak`.
    pub fn try_speak_to(
        &mut self,
        player_id: Uuid,
        raw_text: &str,
        to_id: Option<Uuid>,
    ) -> SpeakOutcome {
        self.speak_addressed(player_id, raw_text, to_id, None)
    }

    /// A line said to one side (`team`), such as a rule bot's objective
    /// callout. Same limits as `try_speak`.
    pub(crate) fn try_speak_to_side(
        &mut self,
        player_id: Uuid,
        raw_text: &str,
        team: Team,
    ) -> SpeakOutcome {
        self.speak_addressed(player_id, raw_text, None, Some(team))
    }

    fn speak_addressed(
        &mut self,
        player_id: Uuid,
        raw_text: &str,
        to_id: Option<Uuid>,
        team: Option<Team>,
    ) -> SpeakOutcome {
        let trimmed: String = raw_text.trim().chars().take(SPEAK_MAX_CHARS + 1).collect();
        if trimmed.is_empty() {
            return SpeakOutcome::Rejected;
        }
        if trimmed.chars().count() > SPEAK_MAX_CHARS {
            return SpeakOutcome::Rejected;
        }
        if trimmed.chars().any(crate::protocol::text_char_blocks) {
            return SpeakOutcome::Rejected;
        }

        let tick = self.tick;
        let player = match self.players.iter_mut().find(|p| p.id == player_id) {
            Some(p) => p,
            None => return SpeakOutcome::Rejected,
        };

        if let Some(last) = player.last_speak_tick {
            if tick.saturating_sub(last) < SPEAK_COOLDOWN_TICKS {
                return SpeakOutcome::RateLimited;
            }
        }

        let name = player.name.clone();
        player.last_speak_tick = Some(tick);
        self.events.push(GameEvent::Speak {
            player: name,
            player_id,
            text: trimmed,
            to_id,
            team,
        });
        SpeakOutcome::Sent
    }

    pub fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }

    pub(crate) fn take_input_ignored(&mut self) -> Vec<(Uuid, GameEvent)> {
        std::mem::take(&mut self.input_ignored)
    }

    fn push_ignored(&mut self, id: Uuid, field: IgnoredAction, reason: &str) {
        const CAP: usize = 64;
        self.input_ignored.push((
            id,
            GameEvent::InputIgnored {
                field,
                reason: reason.to_string(),
            },
        ));
        if self.input_ignored.len() > CAP {
            let extra = self.input_ignored.len() - CAP;
            self.input_ignored.drain(0..extra);
        }
    }

    fn note_weapon_refusal(&mut self, id: Uuid, weapon: WeaponType, reason: &str) {
        let key = (weapon, reason.to_string());
        if self.weapon_refusal.get(&id) == Some(&key) {
            return;
        }
        self.weapon_refusal.insert(id, key);
        self.push_ignored(id, IgnoredAction::WeaponSwap, reason);
    }

    fn note_again_ignored(&mut self, id: Uuid) {
        if !self.again_refusal.insert(id) {
            return;
        }
        self.push_ignored(
            id,
            IgnoredAction::Again,
            "again is ignored until the podium is open",
        );
    }

    fn note_vote_ignored(&mut self, id: Uuid, map_id: u32, reason: &'static str) {
        if self.vote_refusal.get(&id) == Some(&map_id) {
            return;
        }
        self.vote_refusal.insert(id, map_id);
        self.push_ignored(id, IgnoredAction::Vote, reason);
    }

    fn note_look_miss(&mut self, id: Uuid, look: &LookAt, reason: &'static str) {
        if self.look_refusal.get(&id) == Some(look) {
            return;
        }
        self.look_refusal.insert(id, look.clone());
        self.push_ignored(id, IgnoredAction::LookAt, reason);
    }

    pub fn push_event(&mut self, event: GameEvent) {
        self.events.push(event);
    }
}

fn weapon_wire_id(weapon: WeaponType) -> String {
    serde_json::to_value(weapon)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "weapon".to_owned())
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            statistics_session: Uuid::new_v4(),
            statistics_round_started: 0,
            encounters: crate::encounters::Encounters::default(),
            mission: None,
            foundry: None,
            walker: None,
            replay_id_counter: None,
            rng_state: 0x2545_F491_4F6C_DD1D,
            seed_base: 0,
            tick: 0,
            players: Vec::new(),
            vehicles: Vec::new(),
            events: Vec::new(),
            input_ignored: Vec::new(),
            weapon_refusal: HashMap::new(),
            again_refusal: HashSet::new(),
            vote_refusal: HashMap::new(),
            look_refusal: HashMap::new(),
            bots: Vec::new(),
            scores: HashMap::new(),
            objective_tally: HashMap::new(),
            round_state: RoundState::Warmup,
            round_ticks: 0,
            round_number: 0,
            config: MatchConfig::default(),
            shot_results: Vec::new(),
            traveling_shots: Vec::new(),
            grenades: Vec::new(),
            assessor_canisters: Vec::new(),
            rockets: Vec::new(),
            mines: Vec::new(),
            remote_mines: Vec::new(),
            explosion_results: Vec::new(),
            projectile_serial: 0,
            paver_strip_hits: 0,
            compliance_ticks_left: 0,
            compliance_fired: false,
            boss_id: None,
            boss_spawned: false,
            pickups: MapKind::ArenaDuel
                .pickups()
                .into_iter()
                .chain(MapKind::ArenaDuel.scrap_pads())
                .collect(),
            ended_host_line: None,
            ended_mvp: None,
            ended_mvp_frags: None,
            roster_host_line: None,
            roster_names: Vec::new(),
            map: crate::maps::RuntimeMap::BuiltIn(MapKind::ArenaDuel),
            map_rotate: false,
            playlist: false,
            playlist_friendly_fire: false,
            playlist_index: 0,
            queued_show: None,
            spawn_shields: HashMap::new(),
            hit_history: rewind::HitHistory::default(),
            rewind_stats: rewind::RewindStats::default(),
            solo_broadcast: SoloBroadcastEp0::default(),
            team_scores: TeamScores::default(),
            capture_scores: TeamScores::default(),
            flags: None,
            sabotage: None,
            conquest: None,
            conquest_orders: conquest::coordination::Orders::default(),
            golden_rail: None,
            dropped_guns: Vec::new(),
            drop_serial: 0,
            duel_result: None,
            duel_queue: Vec::new(),
            article_blade: None,
            reactions: ReactionState::default(),
            reaction_counts: [0; HostReactionKind::ALL.len()],
            sudden_death: None,
            again: std::collections::BTreeSet::new(),
            duel_series: None,
            head_to_head: crate::statistics::HeadToHead::default(),
            session_book: crate::statistics::HeadToHead::default(),
            rotation: vote::Rotation::default(),
            map_vote: None,
        }
    }
}

fn face_flag_goal(bot: &Player, feet: [f32; 3]) -> Action {
    let goal_angle = (feet[2] - bot.z).atan2(feet[0] - bot.x);
    let diff = (goal_angle - bot.yaw + PI).rem_euclid(2.0 * PI) - PI;
    let mut action = Action {
        forward: true,
        ..Action::default()
    };
    if diff > 0.18 {
        action.turn_right = true;
    }
    if diff < -0.18 {
        action.turn_left = true;
    }
    action
}

/// Walk toward `feet`, or hold position cleanly once inside `hold_radius`
/// while scanning the approach toward `watch_toward`. Touch goals (picking up
/// or capping a flag) pass `hold_radius = 0.0` so they always walk through.
fn hold_or_walk_ctf(
    bot: &Player,
    feet: [f32; 3],
    watch_toward: [f32; 3],
    tick: u64,
    hold_radius: f32,
) -> (Action, Option<crate::navigation::NavigationGoal>) {
    let horizontal = (feet[0] - bot.x).hypot(feet[2] - bot.z);
    let vertical = (feet[1] - (bot.y - PLAYER_FLOOR_Y)).abs();
    if hold_radius > 0.0 && horizontal <= hold_radius && vertical <= 2.0 {
        let base_yaw = (watch_toward[2] - bot.z).atan2(watch_toward[0] - bot.x);
        let phase = ((tick / 30).wrapping_add(bot.id.as_u128() as u64 % 8)) % 4;
        let offset = match phase {
            0 => -0.45,
            1 | 3 => 0.0,
            _ => 0.45,
        };
        let desired = crate::movement::normalize_yaw(base_yaw + offset);
        let diff = (desired - bot.yaw + PI).rem_euclid(2.0 * PI) - PI;
        let mut action = Action::default();
        if diff > 0.18 {
            action.turn_right = true;
        } else if diff < -0.18 {
            action.turn_left = true;
        }
        return (action, None);
    }
    (
        face_flag_goal(bot, feet),
        Some(crate::navigation::NavigationGoal {
            feet,
            combat: false,
        }),
    )
}

fn published_count(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn fighter_eye(p: &Player) -> [f32; 3] {
    [
        p.x,
        p.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(p.campaign, p.ducking),
        p.z,
    ]
}

fn fighter_chest(p: &Player) -> [f32; 3] {
    crate::combat::aim_point_for([p.x, p.y - PLAYER_FLOOR_Y, p.z], p.campaign, p.ducking)
}

fn aim_contact(action: &mut Action, bot: &Player, target: &Player) {
    let eye = fighter_eye(bot);
    let centre = fighter_chest(target);
    action.pitch = crate::combat::aim_at(eye, centre).map(|(_, pitch)| pitch);
    let aim = (target.z - bot.z).atan2(target.x - bot.x);
    action.fire = ((aim - bot.yaw + PI).rem_euclid(2.0 * PI) - PI).abs() < 0.25;
}

fn nearest_contact<'a>(state: &'a GameState, bot: &Player) -> Option<&'a Player> {
    let mut best: Option<(&Player, f32)> = None;
    for target in &state.players {
        // A parked resume pawn still has a body and hit points. Shots already
        // ignore it. Chasing it spends the round on a ghost.
        if target.id == bot.id || !state.contact_eligible(target) {
            continue;
        }
        if !crate::protocol::hostile(bot.campaign, target.campaign)
            || (bot.team.is_some() && target.team == bot.team)
        {
            continue;
        }
        let dist = (target.x - bot.x).hypot(target.z - bot.z);
        if dist < 1.5 && best.is_none_or(|(_, previous)| dist < previous) {
            best = Some((target, dist));
        }
    }
    best.map(|(target, _)| target)
}

/// Four metres behind the carrier, on the side away from home. Once the
/// carrier is inside six metres of home, hold six metres short of the stand
/// so the escort is outside the flag touch.
fn trail_behind(carrier: [f32; 3], home: [f32; 3], enemy_stand: [f32; 3]) -> [f32; 3] {
    let away_x = carrier[0] - home[0];
    let away_z = carrier[2] - home[2];
    let away = (away_x * away_x + away_z * away_z).sqrt();
    if away <= 6.0 {
        let toward_x = enemy_stand[0] - home[0];
        let toward_z = enemy_stand[2] - home[2];
        let toward = (toward_x * toward_x + toward_z * toward_z)
            .sqrt()
            .max(0.001);
        return [
            home[0] + toward_x / toward * 6.0,
            carrier[1],
            home[2] + toward_z / toward * 6.0,
        ];
    }
    [
        carrier[0] + away_x / away * 4.0,
        carrier[1],
        carrier[2] + away_z / away * 4.0,
    ]
}

#[derive(Clone)]
pub struct BotController {
    pub player_id: Uuid,
    pub behavior: BotBehavior,
    /// The rung this bot plays at (`bot_skill.rs`).
    pub skill: BotSkill,
}

#[derive(Default)]
pub(crate) struct BotIntent {
    pub action: Action,
    pub goal: Option<crate::navigation::NavigationGoal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotBehavior {
    Aggressive,
    Defensive,
    Flanker,
    Balanced,
    /// Continuance Compliance Drone: mid-range Rail enforcer.
    Compliance,
}

impl BotController {
    pub fn new(player_id: Uuid, behavior: BotBehavior) -> Self {
        Self {
            player_id,
            behavior,
            skill: BotSkill::default(),
        }
    }

    /// The same controller at another rung.
    pub fn with_skill(self, skill: BotSkill) -> Self {
        Self { skill, ..self }
    }

    /// Capture-the-flag goals for a side with at least three rule bots, with
    /// the point this bot guards and how close an opponent must come to it:
    /// the defender its own stand, the escort the carrier, a runner the flag
    /// it came for. Two-bot sides keep the older branch in `ctf_intent`.
    fn ctf_support_intent(
        &self,
        state: &GameState,
        bot: &Player,
        team: Team,
        flags: &[ctf::Flag; 2],
    ) -> (BotIntent, CtfGuard, Option<bot_senses::Leash>) {
        let own = &flags[team.index()];
        let enemy = &flags[team.other().index()];
        let living =
            |player: &Player| player.hp > 0 && player.respawn_timer.is_none() && !player.detached;
        if !living(bot) {
            return (BotIntent::default(), None, None);
        }
        let feet_of = |player: &Player| [player.x, player.y - PLAYER_FLOOR_Y, player.z];
        let carrier = enemy.carrier.and_then(|id| {
            state
                .players
                .iter()
                .find(|player| player.id == id && player.team == Some(team) && living(player))
        });
        let mut eligible = Vec::new();
        for controller in &state.bots {
            if let Some(player) = state.players.iter().find(|player| {
                player.id == controller.player_id
                    && player.team == Some(team)
                    && living(player)
                    && enemy.carrier != Some(player.id)
            }) {
                eligible.push(player);
            }
        }
        let carrying = carrier.is_some_and(|player| player.id == bot.id);
        let defending = eligible.first().is_some_and(|player| player.id == bot.id);
        let escorting =
            carrier.is_some() && eligible.get(1).is_some_and(|player| player.id == bot.id);
        let (feet, hold_radius, watch) = if carrying {
            if own.dropped_at.is_some() {
                (own.position, 0.0, enemy.stand)
            } else if own.carrier.is_some() {
                (own.stand, 1.8, enemy.stand)
            } else {
                (own.stand, 0.0, enemy.stand)
            }
        } else if defending {
            if own.dropped_at.is_some() {
                (own.position, 0.0, enemy.stand)
            } else if let Some(thief) = own
                .carrier
                .and_then(|id| state.players.iter().find(|player| player.id == id))
            {
                (feet_of(thief), 0.0, enemy.stand)
            } else {
                (own.stand, 1.8, enemy.stand)
            }
        } else if let Some(runner) = carrier.filter(|_| escorting) {
            (
                trail_behind(feet_of(runner), own.stand, enemy.stand),
                1.6,
                enemy.stand,
            )
        } else if carrier.is_some() {
            (enemy.stand, 1.8, own.stand)
        } else {
            (enemy.position, 0.0, own.stand)
        };
        let (mut action, mut goal) = hold_or_walk_ctf(bot, feet, watch, state.tick, hold_radius);
        if defending && !carrying {
            if let Some(thief) = own.carrier.and_then(|id| {
                state.players.iter().find(|player| {
                    player.id == id && player.hp > 0 && player.respawn_timer.is_none()
                })
            }) {
                if (thief.x - bot.x).hypot(thief.z - bot.z) < 1.5 {
                    goal = Some(crate::navigation::NavigationGoal { feet, combat: true });
                    aim_contact(&mut action, bot, thief);
                }
            }
        } else if escorting {
            if let Some(runner) = carrier {
                let beside = (runner.x - bot.x).hypot(runner.z - bot.z) <= 6.0;
                if beside {
                    if let Some(target) = nearest_contact(state, bot) {
                        let eye = fighter_eye(bot);
                        let centre = fighter_chest(target);
                        if crate::combat::line_of_sight(eye, centre, &state.current_arena().solids)
                        {
                            goal = Some(crate::navigation::NavigationGoal { feet, combat: true });
                            aim_contact(&mut action, bot, target);
                        }
                    }
                }
            }
        }
        let guard = if carrying {
            None
        } else if defending {
            Some((own.stand, CTF_HOLD_RADIUS))
        } else if escorting {
            carrier.map(|runner| (feet_of(runner), CTF_CLEAR_RADIUS))
        } else {
            Some((enemy.position, CTF_CLEAR_RADIUS))
        };
        // Pads stay off every errand that cannot wait: a stolen or dropped
        // flag of our own.
        let errand = own.carrier.is_some() || own.dropped_at.is_some();
        let leash = if carrying {
            Some(bot_senses::Leash::Carrier)
        } else if defending {
            (!errand).then_some(bot_senses::Leash::Defender(own.stand))
        } else if escorting {
            (!errand).then_some(bot_senses::Leash::Escort)
        } else {
            (!errand).then_some(bot_senses::Leash::Runner)
        };
        (BotIntent { action, goal }, guard, leash)
    }

    /// Capture-the-flag objective intent, or None without a side and flags.
    fn ctf_intent(&self, state: &GameState, bot: &Player) -> Option<BotIntent> {
        // Objective movement runs through the same bounded navigator as combat.
        // It must work even when no enemy is in sight.
        let (Some(team), Some(flags)) = (bot.team, state.flags.as_ref()) else {
            return None;
        };
        let own = &flags[team.index()];
        let enemy = &flags[team.other().index()];
        // A side of two keeps one defender and one flag runner.
        // A larger side elects one defender and one escort.
        let side_count = state
            .bots
            .iter()
            .filter(|controller| {
                state
                    .players
                    .iter()
                    .any(|player| player.id == controller.player_id && player.team == Some(team))
            })
            .count();
        if side_count >= 3 {
            let (objective, guard, leash) = self.ctf_support_intent(state, bot, team, flags);
            return Some(self.ctf_combat(state, bot, guard, objective, leash));
        }
        // Keep one stable defender per side. The other rule bots stay
        // on the flag route even when the roster grows.
        let defender = state
            .bots
            .iter()
            .find(|controller| {
                state
                    .players
                    .iter()
                    .any(|player| player.id == controller.player_id && player.team == Some(team))
            })
            .is_some_and(|controller| controller.player_id == bot.id);
        let (feet, hold_radius, watch) = if enemy.carrier == Some(bot.id) {
            if own.dropped_at.is_some() {
                (own.position, 0.0, enemy.stand)
            } else if let Some(carrier) = own.carrier {
                (
                    state
                        .players
                        .iter()
                        .find(|p| p.id == carrier)
                        .map(|p| [p.x, p.y - PLAYER_FLOOR_Y, p.z])
                        .unwrap_or(own.stand),
                    0.0,
                    enemy.stand,
                )
            } else {
                (own.stand, 0.0, enemy.stand)
            }
        } else if own.dropped_at.is_some() {
            (own.position, 0.0, enemy.stand)
        } else if let Some(carrier) = own.carrier.filter(|_| defender) {
            (
                state
                    .players
                    .iter()
                    .find(|p| p.id == carrier)
                    .map(|p| [p.x, p.y - PLAYER_FLOOR_Y, p.z])
                    .unwrap_or(own.stand),
                0.0,
                enemy.stand,
            )
        } else if defender {
            (own.stand, 1.8, enemy.stand)
        } else if enemy.carrier.is_none() {
            (enemy.position, 0.0, own.stand)
        } else {
            (own.stand, 1.8, enemy.stand)
        };
        let (mut action, mut goal) = hold_or_walk_ctf(bot, feet, watch, state.tick, hold_radius);
        let thief = own.carrier.and_then(|carrier| {
            state
                .players
                .iter()
                .find(|p| p.id == carrier && p.hp > 0 && p.respawn_timer.is_none())
        });
        // A carrier already pursuing its own flag thief can defend at
        // the same contact range as the side's ordinary defender.
        let intercept = (defender || enemy.carrier == Some(bot.id))
            && thief.is_some_and(|target| (target.x - bot.x).hypot(target.z - bot.z) < 1.5);
        if let Some(target) = thief.filter(|_| intercept) {
            aim_contact(&mut action, bot, target);
            goal = Some(crate::navigation::NavigationGoal { feet, combat: true });
        }
        let objective = BotIntent { action, goal };
        // The defender holds its own flag; the runner clears the flag it came
        // for. The carrier only runs.
        let guard = if enemy.carrier == Some(bot.id) {
            None
        } else if defender {
            Some((own.stand, CTF_HOLD_RADIUS))
        } else {
            Some((enemy.position, CTF_CLEAR_RADIUS))
        };
        let errand = own.carrier.is_some() || own.dropped_at.is_some();
        let leash = if enemy.carrier == Some(bot.id) {
            Some(bot_senses::Leash::Carrier)
        } else if errand {
            None
        } else if defender {
            Some(bot_senses::Leash::Defender(own.stand))
        } else {
            Some(bot_senses::Leash::Runner)
        };
        Some(self.ctf_combat(state, bot, guard, objective, leash))
    }

    /// A CTF bot keeps its objective route and shoots what it actually sees
    /// along it. With a `guard` point it turns and fights an opponent it sees
    /// close to that point: a defender at its stand, an escort beside the
    /// carrier, a runner at the flag it came for. Nobody chases a fight
    /// elsewhere; measured on Sector 9, every bot
    /// fighting whatever it saw inside 25 m cut 2v2 captures from 16 of 16
    /// seeded rounds to 3. A contact-range intercept of the flag thief keeps
    /// its own aim. All of it uses the shared delayed observations. Off the
    /// fight, a bot takes a pad it needs inside its role's `leash` (a step off
    /// the way for a carrier or escort, a short detour for a runner, near the
    /// stand for a defender), from what it believes about the pads.
    fn ctf_combat(
        &self,
        state: &GameState,
        bot: &Player,
        guard: CtfGuard,
        mut objective: BotIntent,
        leash: Option<bot_senses::Leash>,
    ) -> BotIntent {
        if objective.goal.is_some_and(|goal| goal.combat) {
            return objective;
        }
        let threat = guard.and_then(|(point, radius)| {
            self.sensed_enemy(state, bot, CTF_ENGAGE_RANGE)
                .filter(|(enemy, _)| (enemy.x - point[0]).hypot(enemy.z - point[2]) <= radius)
        });
        if threat.is_some() {
            if let Some(fight) = self.sensed_fight(state, bot, None, true) {
                return fight;
            }
        }
        let pad_anchor = objective
            .goal
            .map(|goal| goal.feet)
            .or_else(|| guard.map(|(point, _)| point));
        let pad = leash
            .zip(pad_anchor)
            .and_then(|(leash, anchor)| self.objective_pad(state, bot, anchor, leash));
        if let Some(feet) = pad {
            let swap = objective.action.weapon_swap;
            objective.action = face_flag_goal(bot, feet);
            objective.action.weapon_swap = swap;
            objective.goal = Some(crate::navigation::NavigationGoal {
                feet,
                combat: false,
            });
        }
        let transit_range = if objective.goal.is_none() { 16.0 } else { 6.0 };
        if let Some(combat) = self
            .sensed_enemy(state, bot, transit_range)
            .and_then(|_| self.sensed_objective_aim(state, bot))
        {
            objective.action.yaw = combat.yaw;
            objective.action.pitch = combat.pitch;
            objective.action.weapon_swap = combat.weapon_swap;
            objective.action.turn_left = false;
            objective.action.turn_right = false;
            objective.action.fire = combat.fire;
            if objective.goal.is_none() {
                // Keep moving while trading fire from a held anchor instead of
                // becoming a stationary turret.
                objective.action.left = combat.left;
                objective.action.right = combat.right;
                if !objective.action.left && !objective.action.right {
                    let phase = ((state.tick / 18).wrapping_add(bot.id.as_u128() as u64)) % 2;
                    objective.action.left = phase == 0;
                    objective.action.right = phase != 0;
                }
            }
        } else if self.uses_senses(state, bot) {
            // A close aim helper must not restore a shot nobody saw.
            objective.action.fire = false;
        }
        objective
    }

    pub fn update(&self, state: &GameState) -> Action {
        self.intent(state).action
    }

    pub(crate) fn intent(&self, state: &GameState) -> BotIntent {
        let Some(bot) = state.players.iter().find(|p| p.id == self.player_id) else {
            return BotIntent::default();
        };

        if bot.respawn_timer.is_some() {
            return BotIntent::default();
        }
        if state.sabotage.is_some() && bot.contestant() {
            return self.sabotage_intent(state, bot);
        }

        if state.conquest.is_some() && bot.contestant() {
            return self.conquest_intent(state, bot);
        }
        if state.config.rules.mode() == crate::protocol::GameMode::Ctf && bot.contestant() {
            if let Some(intent) = self.ctf_intent(state, bot) {
                return intent;
            }
        }
        if self.uses_senses(state, bot) {
            return self.sensed_intent(state, bot);
        }

        let mut nearest_dist = f32::MAX;
        let mut nearest_target: Option<&Player> = None;

        for target in &state.players {
            if target.id == self.player_id
                || !state.contact_eligible(target)
                || !crate::protocol::hostile(bot.campaign, target.campaign)
                || (bot.team.is_some() && target.team == bot.team)
            {
                continue;
            }

            let dx = target.x - bot.x;
            let dz = target.z - bot.z;
            let dist = (dx * dx + dz * dz).sqrt();

            if dist < nearest_dist {
                nearest_dist = dist;
                nearest_target = Some(target);
            }
        }

        let Some(target) = nearest_target else {
            return BotIntent::default();
        };

        let dx = target.x - bot.x;
        let dz = target.z - bot.z;
        let target_angle = dz.atan2(dx);

        let mut angle_diff = target_angle - bot.yaw;
        while angle_diff > PI {
            angle_diff -= 2.0 * PI;
        }
        while angle_diff < -PI {
            angle_diff += 2.0 * PI;
        }

        let eye = fighter_eye(bot);
        let target_centre = fighter_chest(target);
        let mut action = Action {
            pitch: crate::combat::aim_at(eye, target_centre).map(|(_, pitch)| pitch),
            ..Action::default()
        };

        // The golden Railgun is worth a detour when nobody is close.
        if self.behavior != BotBehavior::Compliance {
            if let Some(feet) = state.golden_rail_goal(bot, nearest_dist) {
                let pad_angle = (feet[2] - bot.z).atan2(feet[0] - bot.x);
                let mut pad_diff = pad_angle - bot.yaw;
                while pad_diff > PI {
                    pad_diff -= 2.0 * PI;
                }
                while pad_diff < -PI {
                    pad_diff += 2.0 * PI;
                }
                if pad_diff.abs() > 0.2 {
                    if pad_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }
                action.forward = true;
                return BotIntent {
                    action,
                    goal: Some(crate::navigation::NavigationGoal {
                        feet,
                        combat: false,
                    }),
                };
            }
        }

        // Seek a role pad when Flechette and a better weapon is nearby.
        // Prefer Scatter when the fight is close; Rail when it is long.
        if bot.weapon == WeaponType::Flechette && self.behavior != BotBehavior::Compliance {
            let want_scatter = nearest_dist < 12.0;
            let mut best: Option<(f32, f32, f32, f32)> = None;
            for pad in &state.pickups {
                let Some(pad_weapon) = pad.kind.weapon() else {
                    continue;
                };
                if !pad.available || pad_weapon == WeaponType::Flechette {
                    continue;
                }
                let pdx = pad.x - bot.x;
                let pdz = pad.z - bot.z;
                let pdist = (pdx * pdx + pdz * pdz).sqrt();
                if pdist < 28.0 {
                    // Soft preference: matching role is closer in score space.
                    let role_bonus = match (want_scatter, pad_weapon) {
                        (true, WeaponType::Scatter) => 0.0,
                        (false, WeaponType::Rail) => 0.0,
                        _ => 6.0,
                    };
                    let score = pdist + role_bonus;
                    let take = match best {
                        Some((s, _, _, _)) => score < s,
                        None => true,
                    };
                    if take {
                        best = Some((score, pad.x, pad.z, pad.floor));
                    }
                }
            }
            if let Some((_, px, pz, floor)) = best {
                let pdx = px - bot.x;
                let pdz = pz - bot.z;
                let pdist = (pdx * pdx + pdz * pdz).sqrt();
                if nearest_dist > 10.0 || pdist < nearest_dist * 0.7 {
                    let pad_angle = pdz.atan2(pdx);
                    let mut pad_diff = pad_angle - bot.yaw;
                    while pad_diff > PI {
                        pad_diff -= 2.0 * PI;
                    }
                    while pad_diff < -PI {
                        pad_diff += 2.0 * PI;
                    }
                    if pad_diff.abs() > 0.2 {
                        if pad_diff > 0.0 {
                            action.turn_right = true;
                        } else {
                            action.turn_left = true;
                        }
                    }
                    action.forward = true;
                    if pad_diff.abs() < 0.5 && nearest_dist < 18.0 {
                        action.fire = true;
                    }
                    return BotIntent {
                        action,
                        goal: Some(crate::navigation::NavigationGoal {
                            feet: [px, floor, pz],
                            combat: false,
                        }),
                    };
                }
            }
        }

        self.engage(state, bot, target, nearest_dist, angle_diff, action)
    }

    /// Fight one target with this controller's personality: hold the weapon's
    /// lane, strafe, and fire when the aim is inside the weapon's slack. The
    /// goal is the target, as a combat goal for the shared navigator.
    pub(crate) fn engage(
        &self,
        state: &GameState,
        bot: &Player,
        target: &Player,
        nearest_dist: f32,
        angle_diff: f32,
        action: Action,
    ) -> BotIntent {
        self.engage_at(
            state,
            bot,
            [target.x, target.y - PLAYER_FLOOR_Y, target.z],
            nearest_dist,
            angle_diff,
            action,
        )
    }

    fn engage_at(
        &self,
        state: &GameState,
        bot: &Player,
        feet: [f32; 3],
        nearest_dist: f32,
        angle_diff: f32,
        mut action: Action,
    ) -> BotIntent {
        // Hold the role lane for the weapon in hand.
        let (prefer_min, prefer_max) = bot.weapon.preferred_range();
        let fire_range = bot.weapon.range_units() * 0.95;
        let aim_slack = match bot.weapon {
            WeaponType::Fists | WeaponType::Shiv | WeaponType::ArticleBlade => 0.55,
            WeaponType::Tack => 0.40,
            WeaponType::Rail => 0.22,
            WeaponType::Sniper => 0.12,
            WeaponType::Scatter => 0.55,
            WeaponType::Flechette | WeaponType::Repeater => 0.40,
            WeaponType::Arc => 0.30,
            WeaponType::Rocket => 0.35,
        };

        let profile = self.skill.profile();
        let look_yaw = action.yaw.unwrap_or(bot.yaw);
        let strafe_period: u64 = match (self.behavior, profile.strafe_tier) {
            (BotBehavior::Aggressive | BotBehavior::Flanker, 3..) => 15,
            (BotBehavior::Aggressive | BotBehavior::Flanker, _) => 22,
            (_, 3..) => 17,
            _ => 24,
        };
        let prefer_left = bot_strafe_left(bot.id, state.tick, strafe_period);
        let apply_strafe = |action: &mut Action, min_tier: u8| {
            if profile.strafe_tier < min_tier {
                return;
            }
            let (left, right) = pick_safe_strafe(state, bot, look_yaw, prefer_left);
            action.left = left;
            action.right = right;
        };

        match self.behavior {
            BotBehavior::Aggressive => {
                // Rush toward preferred band; Scatter push-in, Rail less so,
                // weaving laterally at higher rungs so rushers are not
                // straight-line targets.
                if angle_diff.abs() > 0.2 {
                    if angle_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }
                if nearest_dist > prefer_min {
                    action.forward = true;
                } else if nearest_dist < prefer_min * 0.6 && bot.weapon != WeaponType::Scatter {
                    action.back = true;
                } else {
                    action.forward = true;
                }
                // Do not slow a close-range rush with diagonal strafing until
                // inside effective band (especially Scatter closing on Rail).
                let strafe_band = if bot.weapon == WeaponType::Scatter {
                    8.0
                } else {
                    prefer_max
                };
                if nearest_dist <= strafe_band {
                    apply_strafe(&mut action, 2);
                }
                if angle_diff.abs() < aim_slack && nearest_dist < fire_range {
                    action.fire = true;
                }
            }

            BotBehavior::Defensive => {
                // Hold preferred band, weave laterally, precise shots (Rail-friendly).
                if angle_diff.abs() > 0.15 {
                    if angle_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }

                if nearest_dist < prefer_min {
                    action.back = true;
                    apply_strafe(&mut action, 2);
                } else if nearest_dist > prefer_max {
                    action.forward = true;
                } else {
                    apply_strafe(&mut action, 1);
                }

                if angle_diff.abs() < aim_slack.min(0.3) && nearest_dist < fire_range {
                    action.fire = true;
                }
            }

            BotBehavior::Flanker => {
                if angle_diff.abs() > 0.25 {
                    if angle_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }

                if nearest_dist > prefer_max {
                    action.forward = true;
                } else {
                    action.forward = nearest_dist > prefer_min;
                    apply_strafe(&mut action, 1);
                    if action.yaw.is_none() {
                        action.turn_left = action.left;
                        action.turn_right = action.right;
                    }
                }

                if angle_diff.abs() < aim_slack && nearest_dist < fire_range {
                    action.fire = true;
                }
            }

            BotBehavior::Balanced => {
                if angle_diff.abs() > 0.3 {
                    if angle_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }

                if nearest_dist > prefer_min {
                    action.forward = true;
                } else if nearest_dist < prefer_min * 0.7 {
                    action.back = true;
                }
                if nearest_dist <= prefer_max {
                    apply_strafe(&mut action, 2);
                }

                if angle_diff.abs() < aim_slack && nearest_dist < fire_range {
                    action.fire = true;
                }
            }

            BotBehavior::Compliance => {
                // Mid-range Rail enforcer: hold orbit, precise shots.
                if angle_diff.abs() > 0.12 {
                    if angle_diff > 0.0 {
                        action.turn_right = true;
                    } else {
                        action.turn_left = true;
                    }
                }
                if nearest_dist < prefer_min {
                    action.back = true;
                } else if nearest_dist > prefer_max {
                    action.forward = true;
                } else if (state.tick % 50) < 25 {
                    action.left = true;
                } else {
                    action.right = true;
                }
                if angle_diff.abs() < 0.25 && nearest_dist < fire_range {
                    action.fire = true;
                }
            }
        }

        BotIntent {
            action,
            goal: Some(crate::navigation::NavigationGoal { feet, combat: true }),
        }
    }
}

/// Per-bot irregular strafe side so bots do not all reverse on the same global
/// tick. Alternates between two periods salted by `id`.
fn bot_strafe_left(id: Uuid, tick: u64, base_period: u64) -> bool {
    let raw = id.as_u128();
    let salt = (raw as u64) ^ ((raw >> 64) as u64);
    let period = base_period + (salt % 9);
    let shifted = tick.wrapping_add(salt % (period * 2));
    let cycle = shifted / period;
    // Flip an irregular beat every few cycles so strafes are harder to predict.
    let irregular = (cycle.wrapping_mul(0x9e37_79b9) ^ salt) & 3 == 0;
    cycle.is_multiple_of(2) ^ irregular
}

/// Whether a step of `reach` metres along world angle `angle` stays inside the
/// arena, clear of waist-high solids, and without dropping off a steep ledge.
pub(super) fn lateral_clear(state: &GameState, bot: &Player, angle: f32, reach: f32) -> bool {
    let arena = state.current_arena();
    let feet = bot.y - PLAYER_FLOOR_Y;
    let nx = bot.x + angle.cos() * reach;
    let nz = bot.z + angle.sin() * reach;
    let limit = arena.half - crate::movement::RADIUS - 0.5;
    if nx.abs() > limit || nz.abs() > limit {
        return false;
    }
    let next_floor = arena.support_height(nx, nz, feet + crate::movement::STEP_UP);
    if feet - next_floor > 1.5 {
        return false;
    }
    let waist = feet + 0.9;
    crate::combat::line_of_sight([bot.x, waist, bot.z], [nx, waist, nz], &arena.solids)
}

/// Pick a safe lateral strafe side (`(left, right)`) in `yaw`'s frame,
/// bouncing cleanly off nearby cover or drops instead of grinding into walls.
fn pick_safe_strafe(state: &GameState, bot: &Player, yaw: f32, prefer_left: bool) -> (bool, bool) {
    let left_angle = yaw - std::f32::consts::FRAC_PI_2;
    let right_angle = yaw + std::f32::consts::FRAC_PI_2;
    let left_ok = lateral_clear(state, bot, left_angle, 1.6);
    let right_ok = lateral_clear(state, bot, right_angle, 1.6);
    if prefer_left {
        if left_ok {
            (true, false)
        } else if right_ok {
            (false, true)
        } else {
            (false, false)
        }
    } else if right_ok {
        (false, true)
    } else if left_ok {
        (true, false)
    } else {
        (false, false)
    }
}

#[cfg(test)]
mod live_status_tests {
    use super::GameState;
    use crate::protocol::Role;
    use uuid::Uuid;

    #[test]
    fn live_status_counts_joined_agents_apart_from_humans() {
        let mut state = GameState::new();
        state.add_player(Uuid::new_v4(), "Ada".into(), Role::Human);
        state.add_player(Uuid::new_v4(), "Probe".into(), Role::Agent);
        let live = state.live_status(3);
        assert_eq!(live.schema_version, 2);
        assert_eq!(live.kind, "arena");
        assert_eq!(live.humans, 1);
        assert_eq!(live.agents, 1);
        assert_eq!(live.bots, 0);
        assert_eq!(live.fighters, 2);
        assert_eq!(live.connections, 3);
        assert_eq!(live.map, "Central Parking");
    }
}
