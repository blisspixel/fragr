use crate::combat::{aim_at, line_of_sight};
use crate::navigation::NavigationGoal;
use crate::protocol::{
    Action, CampaignActor, CampaignDifficulty, EnemyKind, EnemyPhase, Snapshot, WeaponType,
};
use crate::sim::{BotIntent, GameState, PLAYER_FLOOR_Y};
use std::f32::consts::{PI, TAU};
use uuid::Uuid;
mod assessor;
mod awareness;
mod enforcer;
pub(crate) mod paver;
mod redactor;
mod spine_patrol;
pub(crate) mod squad;
pub(crate) mod surveyor;
pub(crate) use enforcer::{CHARGE_DAMAGE, CHARGE_SHOVE};

/// Ranged attackers in a tell or a burst at one participant at once. A
/// waking room staggers its volleys instead of landing them together.
pub(crate) const RANGED_ATTACK_TOKENS: usize = 2;
/// Ticks between the starts of two ranged attacks on one participant, so a
/// second tell reads as a second threat rather than one wall of fire.
pub(crate) const ATTACK_STAGGER_TICKS: u64 = 10;
/// A guard denied a token shifts across its lane this long before it asks
/// again.
const TOKEN_YIELD_TICKS: u64 = 12;

/// Ranged attack tokens per participant. Counts are rebuilt every tick from
/// the attacks actually committed; the tick the latest attack on each
/// participant began is kept across ticks for the stagger.
#[derive(Debug)]
pub(crate) struct AttackTokens {
    held: std::collections::HashMap<Uuid, usize>,
    started: std::collections::HashMap<Uuid, u64>,
    limit: Option<usize>,
    /// Participants with a guard in their view waiting to attack them.
    awaited: std::collections::HashSet<Uuid>,
}

impl Default for AttackTokens {
    fn default() -> Self {
        Self::limited(RANGED_ATTACK_TOKENS)
    }
}

impl AttackTokens {
    #[cfg(test)]
    pub(crate) fn unlimited() -> Self {
        Self {
            limit: None,
            ..Self::limited(0)
        }
    }

    pub(crate) fn limited(limit: usize) -> Self {
        Self {
            held: Default::default(),
            started: Default::default(),
            limit: Some(limit),
            awaited: Default::default(),
        }
    }

    /// Forget this tick's counts; the stagger clock stays.
    pub(crate) fn begin_tick(&mut self) {
        self.held.clear();
        self.awaited.clear();
    }

    /// A guard in `target`'s view is waiting to attack them this tick.
    pub(crate) fn await_in_view(&mut self, target: Uuid) {
        self.awaited.insert(target);
    }

    /// Whether a guard may begin an attack on `target` at `tick`, given
    /// whether it stands in their view. A guard out of view waits while one
    /// in view is waiting.
    pub(crate) fn free_for(&self, target: Uuid, tick: u64, in_view: bool) -> bool {
        self.free(target, tick) && (in_view || !self.awaited.contains(&target))
    }

    /// Whether a new attack on `target` may begin at `tick`.
    pub(crate) fn free(&self, target: Uuid, tick: u64) -> bool {
        let Some(limit) = self.limit else {
            return true;
        };
        self.held.get(&target).copied().unwrap_or(0) < limit
            && self
                .started
                .get(&target)
                .is_none_or(|latest| tick >= latest.saturating_add(ATTACK_STAGGER_TICKS))
    }

    /// An attack on `target` that began at `started`.
    pub(crate) fn take(&mut self, target: Uuid, started: u64) {
        *self.held.entry(target).or_default() += 1;
        let latest = self.started.entry(target).or_default();
        *latest = (*latest).max(started);
    }

    fn release(&mut self, target: Uuid) {
        if let Some(count) = self.held.get_mut(&target) {
            *count = count.saturating_sub(1);
        }
    }

    #[cfg(test)]
    pub(crate) fn held(&self, target: Uuid) -> usize {
        self.held.get(&target).copied().unwrap_or(0)
    }

    /// Account one controller's step at `tick`: the token it held before and
    /// after.
    pub(crate) fn settle(&mut self, before: Option<Uuid>, after: Option<Uuid>, tick: u64) {
        if before == after {
            return;
        }
        if let Some(target) = before {
            self.release(target);
        }
        if let Some(target) = after {
            self.take(target, tick);
        }
    }
}

/// Damage from one tick at or above this staggers an armored body. A Rail hit,
/// a close Scatter blast or several pellets landing together qualify; a single
/// pistol, rifle or fist hit does not.
pub(crate) const STAGGER_DAMAGE: i32 = 40;
/// Lower stagger threshold for armored heavies struck directly in their optic
/// or rear vent on the same combat tick.
pub(crate) const OPTIC_STAGGER_DAMAGE: i32 = 24;
/// Temporary limp duration (1.5 s at 20 Hz) after a leg hit on fast rushers.
pub(crate) const LIMP_TICKS: u64 = 30;
/// Gait multiplier while limping from a leg shot.
pub(crate) const LIMP_GAIT_SCALE: f32 = 0.6;
const GRENADE_SCATTER_RANGE: f32 = 5.5;
const GRENADE_SCATTER_FUSE: u32 = 30;
const GRENADE_FLEE_TICKS: u64 = 20;
/// At the reprieve every machine stops where it stands for 2.5 s before it
/// walks on to the next district.
pub(crate) const STAND_DOWN_HOLD: u64 = 50;
/// Sight distance shared by walking enemies. Tick memory is `pursuit_memory`.
const SIGHT_RANGE: f32 = 32.0;
const ENGAGE_RANGE: f32 = 24.0;
/// A walking guard further than this from its authored post walks back once
/// when its chase ends, or when its alarm search ends and it is the last of
/// its group still standing. Shorter trails stay where they end.
const POST_RADIUS: f32 = 8.0;
/// Bound on one walk home; a blocked guard idles once this lapses.
const POST_RETURN_TICKS: u64 = 400;
/// The turret reaches a little further because it cannot close the distance.
const TURRET_ENGAGE_RANGE: f32 = 28.0;
/// Idle head sweep either side of the authored facing, and its rate per tick.
const TURRET_SWEEP_ARC: f32 = 0.8;
const TURRET_SWEEP_RATE: f32 = 0.035;
/// Tracking turn rate per tick (2 rad/s). A close sideways run can outpace it.
const TURRET_TRACK_RATE: f32 = 0.1;
/// Half-angle either side of the head in which a turret notices a new target.
/// Anything behind the sweep is a flank.
const TURRET_ACQUIRE_CONE: f32 = 1.0;
/// The head must settle this close to its target before the spin-up starts.
const TURRET_LOCK: f32 = 0.06;
/// Sideways steps a Heavy Sweeper takes after each recovery before its next
/// burst. Slow gait makes this a short shuffle, not a dodge.
const HEAVY_REPOSITION_TICKS: u64 = 24;
/// Standard steps in between bursts when the fight is farther than this.
/// Severe uses two thirds of this distance. Assisted does not step in.
const PRESSURE_RANGE: f32 = 8.0;
/// Require enough of a low body to be visible for its leap tell to read.
const CRAWLER_EXPOSED_HALF_WIDTH: f32 = 0.6;
const CRAWLER_WINDUP_TICKS: u64 = 12;
const CRAWLER_RECOVERY_TICKS: u64 = 20;
/// A Ranged Sweeper reads the whole crater cut, inside the Sniper's reach.
const MARKSMAN_SIGHT_RANGE: f32 = 90.0;
const MARKSMAN_ENGAGE_RANGE: f32 = 88.0;
/// Half-angle either side of its authored facing in which a Ranged Sweeper
/// notices a new target. A platform's flank stays a flank.
const MARKSMAN_NOTICE_CONE: f32 = 1.0;

fn crawler_body_exposed(
    viewer: &crate::protocol::PlayerState,
    crawler_feet: [f32; 3],
    solids: &[crate::movement::Solid],
) -> bool {
    let origin = [
        viewer.x,
        viewer.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(viewer.campaign, viewer.ducking),
        viewer.z,
    ];
    let dx = crawler_feet[0] - viewer.x;
    let dz = crawler_feet[2] - viewer.z;
    let distance = dx.hypot(dz);
    let lateral = if distance > 0.001 {
        [-dz / distance, dx / distance]
    } else {
        [1.0, 0.0]
    };
    [-CRAWLER_EXPOSED_HALF_WIDTH, 0.0, CRAWLER_EXPOSED_HALF_WIDTH]
        .into_iter()
        .all(|offset| {
            line_of_sight(
                origin,
                [
                    crawler_feet[0] + lateral[0] * offset,
                    crawler_feet[1] + crate::combat::CRAWLER_HEIGHT * 0.5,
                    crawler_feet[2] + lateral[1] * offset,
                ],
                solids,
            )
        })
}

/// Spawned health and issued weapon. Difficulty never changes these.
pub(crate) fn body(kind: EnemyKind) -> (i32, WeaponType) {
    match kind {
        EnemyKind::Clerk => (60, WeaponType::Tack),
        EnemyKind::Sweeper => (80, WeaponType::Flechette),
        EnemyKind::HeavySweeper => (160, WeaponType::Flechette),
        EnemyKind::Turret => (100, WeaponType::Rail),
        EnemyKind::Crawler => (55, WeaponType::Fists),
        EnemyKind::Jammer => (90, WeaponType::Fists),
        EnemyKind::Notary => (50, WeaponType::Tack),
        EnemyKind::Auditor => (120, WeaponType::Tack),
        EnemyKind::RangedSweeper => (70, WeaponType::Sniper),
        EnemyKind::Enforcer => (140, WeaponType::Fists),
        EnemyKind::Redactor => (90, WeaponType::Shiv),
        EnemyKind::Assessor => (240, WeaponType::Fists),
        EnemyKind::Paver => (220, WeaponType::Fists),
        EnemyKind::Surveyor => (90, WeaponType::Fists),
    }
}

/// Share of participant top speed. Turrets are fixed equipment.
pub(crate) fn gait(kind: EnemyKind) -> f32 {
    match kind {
        EnemyKind::Clerk | EnemyKind::Sweeper => 0.5,
        EnemyKind::HeavySweeper => 0.3,
        EnemyKind::Turret
        | EnemyKind::Jammer
        | EnemyKind::Notary
        | EnemyKind::RangedSweeper
        | EnemyKind::Assessor
        | EnemyKind::Surveyor => 0.0,
        EnemyKind::Crawler => 0.7,
        EnemyKind::Auditor => 0.4,
        EnemyKind::Enforcer => 0.45,
        EnemyKind::Redactor => 0.6,
        EnemyKind::Paver => 0.28,
    }
}

/// Committed shots per attack.
fn burst(kind: EnemyKind) -> u8 {
    match kind {
        EnemyKind::Clerk
        | EnemyKind::Turret
        | EnemyKind::Crawler
        | EnemyKind::Jammer
        | EnemyKind::Auditor
        | EnemyKind::RangedSweeper
        | EnemyKind::Redactor
        | EnemyKind::Paver
        | EnemyKind::Surveyor => 1,
        EnemyKind::Enforcer => 1,
        EnemyKind::Sweeper | EnemyKind::Notary | EnemyKind::Assessor => 3,
        EnemyKind::HeavySweeper => 4,
    }
}

/// Hit stun in ticks. Armored bodies only enter it on a heavy hit.
fn stun(kind: EnemyKind) -> u64 {
    match kind {
        EnemyKind::Clerk
        | EnemyKind::Sweeper
        | EnemyKind::Crawler
        | EnemyKind::Jammer
        | EnemyKind::Notary
        | EnemyKind::Auditor
        | EnemyKind::RangedSweeper
        | EnemyKind::Redactor => 6,
        EnemyKind::HeavySweeper => 16,
        EnemyKind::Enforcer => 16,
        EnemyKind::Turret => 10,
        EnemyKind::Assessor => 16,
        EnemyKind::Paver => 16,
        EnemyKind::Surveyor => surveyor::LENS_STAGGER_TICKS,
    }
}

fn armored(kind: EnemyKind) -> bool {
    matches!(
        kind,
        EnemyKind::HeavySweeper
            | EnemyKind::Turret
            | EnemyKind::Enforcer
            | EnemyKind::Assessor
            | EnemyKind::Paver
            | EnemyKind::Surveyor
    )
}

/// Kinds whose attacks share the ranged tokens: every tell aimed at a
/// participant, including a Paver's strip and a Surveyor's lens. Melee leaps
/// and charges are not paced.
fn paced(kind: EnemyKind) -> bool {
    !matches!(kind, EnemyKind::Crawler | EnemyKind::Enforcer)
}

/// Signed shortest turn from `from` to `to`, in (-pi, pi].
fn turn(from: f32, to: f32) -> f32 {
    let delta = (to - from).rem_euclid(TAU);
    if delta > PI {
        delta - TAU
    } else {
        delta
    }
}

pub(super) struct EnemyController {
    pub id: Uuid,
    kind: EnemyKind,
    phase: EnemyPhase,
    started: u64,
    until: u64,
    target: Option<Uuid>,
    /// Shooter of the pellet or blast that hurt this body, and the first tick
    /// the grudge no longer holds.
    infight: Option<(Uuid, u64)>,
    last_known: [f32; 3],
    search_until: u64,
    /// Authored post. A walking guard that lost its quarry returns here.
    home: [f32; 3],
    /// Set by a sighting; one walk home spends it.
    chased: bool,
    /// Set by an alarm; spent by a walk home as the group's last guard.
    alarmed: bool,
    /// The encounter reports whether every other member of this guard's
    /// group has fallen.
    pub(super) last_standing: bool,
    /// True while this guard's Union squad is reeling from losing an officer or
    /// heavy. Only Union Clerks and Redactors break composure.
    pub(super) morale_broken: bool,
    /// First tick this guard recovers full gait after a leg shot.
    limp_until: u64,
    /// Tick of the last precision optic/weak-spot hit on an armored heavy.
    critical_hit_tick: Option<u64>,
    /// Active escape point and deadline when scattering from a live grenade.
    grenade_flee: Option<([f32; 3], u64)>,
    aim: (f32, f32),
    next_shot: u64,
    shots_left: u8,
    /// Authored facing; the turret sweeps around it.
    home_yaw: f32,
    /// Current turret head facing, sent as the body's yaw.
    head: f32,
    sweep: f32,
    /// Authoritative health at the previous intent, for armored stagger.
    last_hp: i32,
    /// One stagger per attack cycle: rearmed when a windup begins.
    stagger_ready: bool,
    reposition_until: u64,
    /// Denied an attack token, this guard shifts across its lane until here.
    yield_until: u64,
    strafe_left: bool,
    seated: bool,
    /// A Ranged Sweeper whose antenna mast was shot off. Permanent for this
    /// body: it loses the long sight and the peeking-head rule.
    mast_broken: bool,
    /// A Crawler can connect once in each committed leap.
    contact_used: bool,
    hover: Option<crate::maps::Hover>,
    patrol_point: usize,
    hover_tick: Option<u64>,
    landed: bool,
    wreck_pending: bool,
    wreck_resolved: bool,
    canisters_left: u8,
    canister_target: Option<[f32; 3]>,
    photograph_pending: Option<Uuid>,
    /// Auditor only: completed repairs it may still make.
    repairs_left: u8,
    /// Auditor only: the disabled body its channel reaches.
    channel_target: Option<Uuid>,
    /// A disabled body's own end of presentation, before any channel hold.
    dead_until: u64,
    /// The charge's original supported height, retained through recovery.
    charge_floor: Option<f32>,
    /// Redactor only: one held, supported lateral approach per visible pursuit.
    redactor_approach: Option<(Uuid, [f32; 3])>,
    redactor_approach_until: u64,
    redactor_approached: bool,
    /// Only the authored tender's three-Clerk file, before combat is noticed.
    spine_march: Option<spine_patrol::SpineMarch>,
    /// Paver only: the strip fixed when its preparation began.
    paver_strip: Option<paver::Strip>,
    /// Paver only: damage landed on the body during the current preparation.
    prep_damage: i32,
    /// Paver only: preparations put out by damage, for mission receipts.
    paver_interruptions: u32,
    /// Who commands this body, from its authored placement.
    control: crate::protocol::ControlDomain,
    /// Surveyor only: the projected disc while its lens holds it.
    mark: Option<surveyor::Mark>,
    /// Surveyor only: discs that ended by broken sight or a hit before any
    /// machine reached them, drained by the encounter once per tick.
    marks_broken: u32,
    /// Surveyor only: discs cast so far. The first one that ends closes the
    /// lone lesson window.
    marks_cast: u32,
    /// Assessor only: volleys it has finished, launch and recovery both.
    volleys: u32,
    /// The tick this guard began holding its post while an Assessor of its
    /// group teaches alone; None before, and once it has let go.
    lesson_hold: Option<u64>,
    lesson_released: bool,
    /// Pressing toward a live Surveyor disc until this tick.
    converging: Option<([f32; 3], u64)>,
    /// After the reprieve: the exit this body walks to without attacking.
    stood_down: Option<[f32; 3]>,
    stood_down_at: u64,
    /// What this guard knows: on post, alarmed, reacting or in the fight.
    awareness: awareness::Awareness,
    /// Its group this tick, from the encounter.
    squad: squad::Squad,
    /// A skirmisher's flank point and its deadline.
    flank: Option<([f32; 3], u64)>,
    /// No new flank before this tick.
    flank_rest: u64,
    /// Something this guard would say, drained by the encounter.
    pending_bark: Option<crate::protocol::EnemyBarkKind>,
    /// Authored on one early lesson body: lob a grenade at a held doorway.
    lob: bool,
    /// The current cook. It finishes without line of sight.
    lobbing: bool,
    /// Earliest tick another cook may start.
    lob_ready_at: u64,
}

/// Tell before the Level 5 lesson Heavy lobs one grenade. Longer than its
/// gun windup, so the cook is its own signal.
pub(crate) const LOB_WINDUP_TICKS: u64 = 40;
/// Ticks before that Heavy may cook another.
pub(crate) const LOB_COOLDOWN_TICKS: u64 = 300;
const LOB_PITCH: f32 = 0.5;

/// (windup, recovery) ticks. Health, damage, burst length, locked aim and
/// hit stun stay identical. Pursuit memory and recovery steps are separate.
pub(crate) fn attack_timing(kind: EnemyKind, difficulty: CampaignDifficulty) -> (u64, u64) {
    match (kind, difficulty) {
        (EnemyKind::Clerk, CampaignDifficulty::Assisted) => (20, 30),
        (EnemyKind::Clerk, CampaignDifficulty::Standard) => (12, 20),
        (EnemyKind::Clerk, CampaignDifficulty::Severe) => (10, 16),
        (EnemyKind::Sweeper, CampaignDifficulty::Assisted) => (22, 38),
        (EnemyKind::Sweeper, CampaignDifficulty::Standard) => (14, 26),
        (EnemyKind::Sweeper, CampaignDifficulty::Severe) => (12, 20),
        (EnemyKind::HeavySweeper, CampaignDifficulty::Assisted) => (32, 46),
        (EnemyKind::HeavySweeper, CampaignDifficulty::Standard) => (24, 34),
        (EnemyKind::HeavySweeper, CampaignDifficulty::Severe) => (20, 28),
        (EnemyKind::Turret, CampaignDifficulty::Assisted) => (36, 40),
        (EnemyKind::Turret, CampaignDifficulty::Standard) => (26, 30),
        (EnemyKind::Turret, CampaignDifficulty::Severe) => (20, 24),
        (EnemyKind::Crawler, _) => (CRAWLER_WINDUP_TICKS, CRAWLER_RECOVERY_TICKS),
        (EnemyKind::Jammer, _) => (24, 40),
        (EnemyKind::Notary, CampaignDifficulty::Assisted) => (24, 36),
        (EnemyKind::Notary, CampaignDifficulty::Standard) => (16, 26),
        (EnemyKind::Notary, CampaignDifficulty::Severe) => (12, 20),
        (EnemyKind::Auditor, CampaignDifficulty::Assisted) => (22, 32),
        (EnemyKind::Auditor, CampaignDifficulty::Standard) => (14, 22),
        (EnemyKind::Auditor, CampaignDifficulty::Severe) => (12, 18),
        // The glint and hold: the whole windup is the reaction window. Severe
        // still gives more than one second to drop below a sill.
        (EnemyKind::RangedSweeper, CampaignDifficulty::Assisted) => (40, 50),
        (EnemyKind::RangedSweeper, CampaignDifficulty::Standard) => (30, 40),
        (EnemyKind::RangedSweeper, CampaignDifficulty::Severe) => (24, 32),
        (EnemyKind::Enforcer, CampaignDifficulty::Assisted) => (32, 44),
        (EnemyKind::Enforcer, CampaignDifficulty::Standard) => (24, 36),
        (EnemyKind::Enforcer, CampaignDifficulty::Severe) => (20, 30),
        // New role prototype tuning; the earlier roles retain their exact tells.
        (EnemyKind::Redactor, CampaignDifficulty::Assisted) => (24, 30),
        (EnemyKind::Redactor, CampaignDifficulty::Standard) => (18, 24),
        (EnemyKind::Redactor, CampaignDifficulty::Severe) => (14, 18),
        (EnemyKind::Assessor, CampaignDifficulty::Assisted) => (32, 50),
        (EnemyKind::Assessor, CampaignDifficulty::Standard) => (24, 40),
        (EnemyKind::Assessor, CampaignDifficulty::Severe) => (18, 32),
        // The Paver's preparation is the whole reaction window: long enough on
        // Severe to cross a 3.2 m strip or land two interrupting hits.
        (EnemyKind::Paver, CampaignDifficulty::Assisted) => (44, 50),
        (EnemyKind::Paver, CampaignDifficulty::Standard) => (34, 40),
        (EnemyKind::Paver, CampaignDifficulty::Severe) => (28, 32),
        // The lens opening is the whole tell; recovery is the shutter's
        // cooldown after a disc. The Surveyor never fires.
        (EnemyKind::Surveyor, CampaignDifficulty::Assisted) => (48, 70),
        (EnemyKind::Surveyor, CampaignDifficulty::Standard) => (36, 56),
        (EnemyKind::Surveyor, CampaignDifficulty::Severe) => (28, 44),
    }
}

/// Auditor repair channel length per tier: the window to snap it. Health,
/// damage, the two-repair limit and reach are identical on every tier.
pub(crate) fn channel_ticks(difficulty: CampaignDifficulty) -> u64 {
    match difficulty {
        CampaignDifficulty::Assisted => 60,
        CampaignDifficulty::Standard => 44,
        CampaignDifficulty::Severe => 36,
    }
}

/// How long a hurt Continuance unit keeps the shooter that landed a pellet
/// or a blast. Four seconds. Hit stun is at most 16 ticks and the slowest
/// return tell is 20, so one return shot fits on every difficulty. A later
/// pellet refreshes the bound. The shooter dying ends it sooner.
pub(crate) const INFIGHT_TICKS: u64 = 80;

/// Visual pursuit memory from the last seen feet. Alarm dispatch stays 600.
/// Every kind uses the tier, including Crawler and Jammer.
pub(crate) fn pursuit_memory(difficulty: CampaignDifficulty) -> u64 {
    match difficulty {
        CampaignDifficulty::Assisted => 40,
        CampaignDifficulty::Standard => 100,
        CampaignDifficulty::Severe => 160,
    }
}

/// Reach of a repair channel from the Auditor's eye to the disabled body.
pub(crate) const REPAIR_RANGE: f32 = 18.0;
/// A disabled body's phase window, hold included, never exceeds this many
/// ticks: readers bound every actor phase window to it.
pub(crate) const DISABLED_HOLD_LIMIT: u64 = 100;
/// A repaired body stands up slowly before it acts again.
pub(crate) const REPAIR_RECOVERY_TICKS: u64 = 20;
/// Recovery after a snapped channel, and after a completed one.
const CHANNEL_SNAP_TICKS: u64 = 12;
const CHANNEL_DONE_TICKS: u64 = 10;

/// Repair restores a disabled bot body, never a person.
pub(crate) fn repairable(kind: EnemyKind) -> bool {
    matches!(kind, EnemyKind::Sweeper | EnemyKind::HeavySweeper)
}

impl EnemyController {
    pub(super) fn kind(&self) -> EnemyKind {
        self.kind
    }

    pub(super) fn phase(&self) -> EnemyPhase {
        self.phase
    }

    pub(super) fn phase_started(&self) -> u64 {
        self.started
    }

    pub(super) fn phase_ends(&self) -> u64 {
        self.until
    }

    pub(super) fn repairs_left(&self) -> u8 {
        self.repairs_left
    }

    pub(super) fn channel_target(&self) -> Option<Uuid> {
        self.channel_target
            .filter(|_| self.phase == EnemyPhase::Channeling)
    }

    /// Free to begin a channel: not mid-attack, stunned or recovering.
    pub(super) fn can_channel(&self, tick: u64) -> bool {
        self.kind == EnemyKind::Auditor
            && self.repairs_left > 0
            && match self.phase {
                EnemyPhase::Idle | EnemyPhase::Moving => true,
                EnemyPhase::Recovery | EnemyPhase::Hit => tick >= self.until,
                _ => false,
            }
    }

    pub(super) fn start_channel(&mut self, body: Uuid, tick: u64, duration: u64) {
        self.shots_left = 0;
        self.target = None;
        self.channel_target = Some(body);
        self.enter(EnemyPhase::Channeling, tick, duration);
    }

    /// Broken sight, a missing body or an occupied spot ends the channel
    /// without spending a repair.
    pub(super) fn snap_channel(&mut self, tick: u64) {
        self.channel_target = None;
        self.enter(EnemyPhase::Recovery, tick, CHANNEL_SNAP_TICKS);
    }

    pub(super) fn complete_channel(&mut self, tick: u64) {
        self.channel_target = None;
        self.repairs_left = self.repairs_left.saturating_sub(1);
        self.enter(EnemyPhase::Recovery, tick, CHANNEL_DONE_TICKS);
    }

    /// Keep a disabled body while a channel reaches it; otherwise its own
    /// presentation window applies.
    pub(super) fn hold_disabled(&mut self, until: Option<u64>) {
        if self.phase == EnemyPhase::Dead {
            self.until = until.map_or(self.dead_until, |held| held.max(self.dead_until));
        }
    }

    /// A repaired bot stands up at the given health, ready after a recovery.
    pub(super) fn repaired(&mut self, tick: u64, hp: i32) {
        self.last_hp = hp;
        self.target = None;
        self.shots_left = 0;
        self.stagger_ready = true;
        self.contact_used = false;
        self.photograph_pending = None;
        self.enter(EnemyPhase::Recovery, tick, REPAIR_RECOVERY_TICKS);
    }

    pub fn new(
        id: Uuid,
        kind: EnemyKind,
        alarm_position: [f32; 3],
        yaw: f32,
        tick: u64,
        seated: bool,
    ) -> Self {
        Self {
            id,
            kind,
            phase: EnemyPhase::Idle,
            started: tick,
            until: tick,
            target: None,
            infight: None,
            last_known: alarm_position,
            home: alarm_position,
            chased: false,
            alarmed: false,
            last_standing: false,
            morale_broken: false,
            limp_until: 0,
            critical_hit_tick: None,
            grenade_flee: None,
            // Dispatch can require a full stair route to another floor. This
            // is a fixed alarm location, never the unseen participant's live
            // position. Visual pursuit below keeps its shorter memory.
            search_until: tick.saturating_add(600),
            aim: (0.0, 0.0),
            next_shot: 0,
            shots_left: 0,
            home_yaw: yaw,
            head: yaw,
            sweep: 1.0,
            last_hp: body(kind).0,
            stagger_ready: true,
            reposition_until: 0,
            yield_until: 0,
            strafe_left: false,
            seated,
            mast_broken: false,
            contact_used: false,
            hover: None,
            patrol_point: 0,
            hover_tick: None,
            landed: false,
            wreck_pending: false,
            wreck_resolved: false,
            canisters_left: 30,
            canister_target: None,
            photograph_pending: None,
            repairs_left: if kind == EnemyKind::Auditor {
                crate::protocol::AUDITOR_REPAIRS
            } else {
                0
            },
            channel_target: None,
            dead_until: tick,
            charge_floor: None,
            redactor_approach: None,
            redactor_approach_until: 0,
            redactor_approached: false,
            spine_march: None,
            paver_strip: None,
            prep_damage: 0,
            paver_interruptions: 0,
            control: if matches!(kind, EnemyKind::Paver | EnemyKind::Surveyor) {
                crate::protocol::ControlDomain::Restoration
            } else {
                crate::protocol::ControlDomain::Union
            },
            mark: None,
            marks_broken: 0,
            marks_cast: 0,
            volleys: 0,
            lesson_hold: None,
            lesson_released: false,
            converging: None,
            stood_down: None,
            stood_down_at: 0,
            awareness: awareness::Awareness::Aware,
            squad: squad::Squad::default(),
            flank: None,
            flank_rest: 0,
            pending_bark: None,
            lob: false,
            lobbing: false,
            lob_ready_at: 0,
        }
    }

    pub fn identity(&self) -> CampaignActor {
        CampaignActor::Hostile {
            kind: self.kind,
            phase: self.phase,
            phase_started: self.started,
            phase_ends: self.until,
            seated: self.seated,
            mast_broken: self.mast_broken,
            control: self.control,
        }
    }

    pub(super) fn with_spine_march(
        mut self,
        patrol: Option<crate::maps::SpinePatrol>,
        member: usize,
    ) -> Self {
        if self.kind == EnemyKind::Clerk && member < 3 {
            self.spine_march =
                patrol.map(|parameters| spine_patrol::SpineMarch::new(parameters, member));
        }
        self
    }

    pub(super) fn end_spine_march(&mut self) {
        self.spine_march = None;
    }

    pub fn alarm(&mut self, position: [f32; 3], tick: u64) {
        self.hear_alarm(tick);
        if let Some(march) = &mut self.spine_march {
            march.start(tick);
        }
        self.seated = false;
        self.alarmed = true;
        self.last_known = position;
        self.search_until = tick.saturating_add(600);
    }

    /// Pressure toward a point on the refuge line. The point becomes this
    /// body's post, so a chase that loses its quarry walks back to the line.
    pub(super) fn march(&mut self, point: [f32; 3], tick: u64) {
        self.wake();
        self.home = point;
        self.alarmed = true;
        self.chased = true;
        if self.target.is_none() {
            self.last_known = point;
            self.search_until = tick.saturating_add(POST_RETURN_TICKS * 6);
        }
    }

    pub(super) fn marching_to(&self) -> [f32; 3] {
        self.home
    }

    /// The reprieve: stop every attack, close any disc, stand still for
    /// [`STAND_DOWN_HOLD`] and then walk to `exit`.
    pub(super) fn stand_down(&mut self, exit: [f32; 3], tick: u64) {
        if self.stood_down.is_some() {
            return;
        }
        self.wake();
        self.end_mark(surveyor::MarkEnd::Expired);
        self.stood_down = Some(exit);
        self.stood_down_at = tick;
        self.converging = None;
        self.target = None;
        self.shots_left = 0;
        self.photograph_pending = None;
        self.canister_target = None;
        self.channel_target = None;
        self.spine_march = None;
        if self.phase != EnemyPhase::Dead {
            self.enter(EnemyPhase::Idle, tick, STAND_DOWN_HOLD);
        }
    }

    /// Level 18's turn: every body stops where it stands. Any committed
    /// tell, burst, disc or channel ends without resolving; nothing attacks
    /// until the turn is over. A dead or reeling body keeps its phase.
    pub(super) fn freeze(&mut self, tick: u64) {
        self.end_mark(surveyor::MarkEnd::Expired);
        self.target = None;
        self.shots_left = 0;
        self.photograph_pending = None;
        self.canister_target = None;
        self.channel_target = None;
        self.spine_march = None;
        self.converging = None;
        if !matches!(
            self.phase,
            EnemyPhase::Dead | EnemyPhase::Hit | EnemyPhase::Idle
        ) {
            self.enter(EnemyPhase::Idle, tick, 0);
        }
    }

    /// Level 18 before the turn: placed at work, not on guard.
    pub(super) fn at_work_if(mut self, working: bool, tick: u64) -> Self {
        if working {
            self.enter(EnemyPhase::Working, tick, 0);
        }
        self
    }

    /// The turn hands a Union machine to the Inheritance in place: the same
    /// chassis, the same learned attacks, another master.
    pub(super) fn absorb(&mut self) -> bool {
        if self.control == crate::protocol::ControlDomain::Union
            && crate::protocol::ControlDomain::Absorbed.admits(self.kind)
        {
            self.control = crate::protocol::ControlDomain::Absorbed;
            return true;
        }
        false
    }

    pub(super) fn stood_down(&self) -> Option<(u64, [f32; 3])> {
        self.stood_down.map(|exit| (self.stood_down_at, exit))
    }

    fn walk_off(
        &mut self,
        exit: [f32; 3],
        me: &crate::protocol::PlayerState,
        tick: u64,
    ) -> BotIntent {
        if self.phase == EnemyPhase::Dead || gait(self.kind) <= 0.0 {
            return BotIntent::default();
        }
        if matches!(self.phase, EnemyPhase::Hit) && tick < self.until {
            return BotIntent::default();
        }
        // Every machine stops where it stands first; only then does the
        // work go around the line and on.
        if tick < self.stood_down_at.saturating_add(STAND_DOWN_HOLD) {
            if self.phase != EnemyPhase::Idle {
                self.enter(EnemyPhase::Idle, tick, 0);
            }
            return BotIntent::default();
        }
        if self.phase != EnemyPhase::Moving {
            self.enter(EnemyPhase::Moving, tick, 0);
        }
        let feet = [me.x, me.y - PLAYER_FLOOR_Y, me.z];
        BotIntent {
            action: Action {
                forward: true,
                yaw: Some((exit[2] - feet[2]).atan2(exit[0] - feet[0])),
                ..Default::default()
            },
            goal: Some(NavigationGoal {
                feet: exit,
                combat: false,
            }),
        }
    }

    fn enter(&mut self, phase: EnemyPhase, tick: u64, duration: u64) {
        self.phase = phase;
        self.started = tick;
        self.until = tick.saturating_add(duration);
    }

    /// The hurt unit holds this shooter. A later landed pellet refreshes it.
    pub(super) fn note_infight(&mut self, shooter: Uuid, tick: u64) {
        self.infight = Some((shooter, tick.saturating_add(INFIGHT_TICKS)));
    }

    pub fn hit(&mut self, tick: u64, died: bool) {
        self.wake();
        self.flank = None;
        self.grenade_flee = None;
        self.end_spine_march();
        self.redactor_approach = None;
        self.redactor_approached = false;
        self.photograph_pending = None;
        self.seated = false;
        if self.kind != EnemyKind::Enforcer || died {
            self.contact_used = true;
        }
        if self.phase == EnemyPhase::Dead {
            return;
        }
        // Any damaging hit snaps a repair channel.
        self.channel_target = None;
        if died {
            self.end_mark(surveyor::MarkEnd::Struck);
            self.shots_left = 0;
            self.paver_strip = None;
            self.enter(EnemyPhase::Dead, tick, 40);
            self.dead_until = self.until;
        } else if self.kind == EnemyKind::Surveyor {
            // An open lens is exposed: any hit staggers it and ends the
            // observation or the disc. A closed shutter shrugs it off.
            if Self::lens_open(self.phase) {
                self.end_mark(surveyor::MarkEnd::Struck);
                self.target = None;
                self.enter(EnemyPhase::Hit, tick, stun(self.kind));
            }
        } else if !armored(self.kind) {
            self.shots_left = 0;
            self.enter(EnemyPhase::Hit, tick, stun(self.kind));
        }
        // Armor shrugs off ordinary hits. The next intent reads the tick's
        // total damage from the body and staggers on a heavy one.
    }

    pub(super) fn limping(&self, tick: u64) -> bool {
        tick < self.limp_until
    }

    /// Apply locational hit reactions after the hit zone resolves on a living
    /// campaign enemy: walking guards limp after leg shots, unarmored enemies
    /// rock longer on head/weak hits, and armored heavies stagger at a lower
    /// threshold on precision optic/vent hits.
    pub(super) fn apply_hit_zone(&mut self, zone: crate::protocol::HitZone, tick: u64) {
        if self.phase == EnemyPhase::Dead {
            return;
        }
        match zone {
            crate::protocol::HitZone::Legs
                if matches!(self.kind, EnemyKind::Redactor | EnemyKind::Crawler) =>
            {
                self.limp_until = tick.saturating_add(LIMP_TICKS);
            }
            crate::protocol::HitZone::Head | crate::protocol::HitZone::Weak
                if self.control == crate::protocol::ControlDomain::Union
                    && matches!(self.kind, EnemyKind::HeavySweeper | EnemyKind::Enforcer) =>
            {
                self.critical_hit_tick = Some(tick);
            }
            _ => {}
        }
    }

    /// Walking aware guards scatter away from a live hostile grenade in view
    /// instead of standing on top of the fuse.
    fn grenade_scatter_intent(
        &mut self,
        state: &GameState,
        snapshot: &Snapshot,
        feet: [f32; 3],
        eye: [f32; 3],
        tick: u64,
    ) -> Option<BotIntent> {
        if gait(self.kind) <= 0.0
            || self.seated
            || self.control != crate::protocol::ControlDomain::Union
            || matches!(
                self.kind,
                EnemyKind::Enforcer
                    | EnemyKind::HeavySweeper
                    | EnemyKind::Notary
                    | EnemyKind::Paver
                    | EnemyKind::Surveyor
                    | EnemyKind::Assessor
            )
            || matches!(
                self.phase,
                EnemyPhase::Idle
                    | EnemyPhase::Dead
                    | EnemyPhase::Hit
                    | EnemyPhase::Leaping
                    | EnemyPhase::Charging
                    | EnemyPhase::Windup
                    | EnemyPhase::Firing
                    | EnemyPhase::Channeling
            )
        {
            return None;
        }
        let arena = state.current_arena();
        let threat = snapshot
            .grenades
            .iter()
            .filter(|g| g.owner_id != self.id && g.fuse_ticks <= GRENADE_SCATTER_FUSE)
            .filter_map(|g| {
                let d = (g.position[0] - feet[0]).hypot(g.position[2] - feet[2]);
                let dy = (g.position[1] - feet[1]).abs();
                if d <= GRENADE_SCATTER_RANGE
                    && dy <= 2.5
                    && line_of_sight(
                        eye,
                        [g.position[0], g.position[1] + 0.15, g.position[2]],
                        &arena.solids,
                    )
                {
                    Some((d, g.position))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, gpos)) = threat {
            let away = (feet[2] - gpos[2]).atan2(feet[0] - gpos[0]);
            let limit = arena.half - crate::movement::RADIUS - 0.6;
            let mut escape = None;
            for offset in [0.0_f32, 1.05, -1.05, 1.8, -1.8] {
                let angle = away + offset;
                let mx = (feet[0] + angle.cos() * 1.5).clamp(-limit, limit);
                let mz = (feet[2] + angle.sin() * 1.5).clamp(-limit, limit);
                let tx = (feet[0] + angle.cos() * 3.0).clamp(-limit, limit);
                let tz = (feet[2] + angle.sin() * 3.0).clamp(-limit, limit);
                let mid_floor = arena.support_height(mx, mz, feet[1] + crate::movement::STEP_UP);
                let floor = arena.support_height(tx, tz, feet[1] + crate::movement::STEP_UP);
                if (mid_floor - feet[1]).abs() <= 0.35
                    && (floor - feet[1]).abs() <= 0.35
                    && line_of_sight(
                        [feet[0], feet[1] + 0.35, feet[2]],
                        [tx, floor + 0.35, tz],
                        &arena.solids,
                    )
                    && line_of_sight(
                        [feet[0], feet[1] + 0.9, feet[2]],
                        [tx, floor + 0.9, tz],
                        &arena.solids,
                    )
                {
                    escape = Some([tx, floor, tz]);
                    break;
                }
            }
            if let Some(point) = escape {
                self.grenade_flee = Some((point, tick.saturating_add(GRENADE_FLEE_TICKS)));
            }
        }
        let (escape, until) = self.grenade_flee?;
        if tick >= until || (feet[0] - escape[0]).hypot(feet[2] - escape[2]) <= 0.8 {
            self.grenade_flee = None;
            return None;
        }
        if self.phase != EnemyPhase::Moving {
            self.enter(EnemyPhase::Moving, tick, 0);
        }
        let yaw = (escape[2] - feet[2]).atan2(escape[0] - feet[0]);
        Some(BotIntent {
            action: Action {
                forward: true,
                yaw: Some(yaw),
                ..Default::default()
            },
            goal: Some(NavigationGoal {
                feet: escape,
                combat: false,
            }),
        })
    }

    /// A shot took this marksman's antenna mast. True only the first time,
    /// and only for a Ranged Sweeper that still had one.
    pub fn break_mast(&mut self) -> bool {
        if self.kind != EnemyKind::RangedSweeper || self.mast_broken {
            return false;
        }
        self.mast_broken = true;
        true
    }

    /// Fixed equipment turns its head, never its feet.
    fn face(&mut self, action: &mut Action, toward: f32, rate: f32) -> f32 {
        let delta = turn(self.head, toward);
        self.head = crate::movement::normalize_yaw(self.head + delta.clamp(-rate, rate));
        action.yaw = Some(self.head);
        action.pitch = Some(0.0);
        delta
    }

    /// One pre-step observation without attack pacing (direct callers).
    #[cfg(test)]
    pub fn intent(&mut self, state: &GameState, snapshot: &Snapshot) -> BotIntent {
        self.paced_intent(state, snapshot, &AttackTokens::unlimited())
    }

    /// Whether this controller is holding a ranged attack token: a tell or a
    /// burst committed at a participant. Every kind that holds a token also
    /// asks for one before its tell starts, so a raised gun, a camera flash,
    /// a jammer pulse or a canister lob on screen always means one of the two
    /// attacks a participant can face at once.
    pub(super) fn holds_token(&self) -> Option<Uuid> {
        (paced(self.kind) && matches!(self.phase, EnemyPhase::Windup | EnemyPhase::Firing))
            .then_some(self.target)
            .flatten()
    }

    /// One pre-step observation for every controller. Attack aim commits at the
    /// start of the tell, so a strafe during windup can evade the actual ray.
    /// Ordinary infantry start a tell only while `tokens` has room on that
    /// participant; the rest hold their lane and sidestep.
    pub(super) fn paced_intent(
        &mut self,
        state: &GameState,
        snapshot: &Snapshot,
        tokens: &AttackTokens,
    ) -> BotIntent {
        let Some(me) = snapshot
            .players
            .iter()
            .find(|p| p.id == self.id && p.hp > 0)
        else {
            return BotIntent::default();
        };
        let tick = state.tick.saturating_add(1);
        if let Some(exit) = self.stood_down {
            return self.walk_off(exit, me, tick);
        }
        if !self.aware() {
            if let Some(intent) = self.unaware_intent(state, tick) {
                self.last_hp = me.hp;
                return intent;
            }
        }
        let (base_windup, recovery) = attack_timing(self.kind, state.campaign_rules().difficulty);
        let panicking = self.morale_broken
            && self.control == crate::protocol::ControlDomain::Union
            && matches!(self.kind, EnemyKind::Clerk | EnemyKind::Redactor)
            && !self.seated;
        let windup = base_windup.saturating_add(if panicking { 4 } else { 0 });
        if panicking {
            self.flank = None;
            self.redactor_approach = None;
        }
        let turret = self.kind == EnemyKind::Turret;
        let marksman = self.kind == EnemyKind::RangedSweeper;
        // The mast carries the marksman's long sight. Shot off, it sees like
        // any guard: ordinary range, and only an open body.
        let long_sight = marksman && !self.mast_broken;
        let surveyor = self.kind == EnemyKind::Surveyor;
        let sight_range = if long_sight {
            MARKSMAN_SIGHT_RANGE
        } else if surveyor {
            surveyor::SURVEYOR_SIGHT_RANGE
        } else {
            SIGHT_RANGE
        };
        let feet = [me.x, me.y - PLAYER_FLOOR_Y, me.z];
        let eye = [
            me.x,
            feet[1] + crate::combat::stance_eye(me.campaign, me.ducking),
            me.z,
        ];
        let chest = |p: &crate::protocol::PlayerState| {
            crate::combat::aim_point_for([p.x, p.y - PLAYER_FLOOR_Y, p.z], p.campaign, p.ducking)
        };
        // Chest when the fighter is clearly in the open. A counter or a lip that
        // still catches the belt keeps the shot on that line.
        let centre = |p: &crate::protocol::PlayerState| {
            crate::combat::shot_aim_for(
                [p.x, p.y - PLAYER_FLOOR_Y, p.z],
                p.campaign,
                p.ducking,
                eye,
                &state.current_arena().solids,
            )
        };
        let head_point = |p: &crate::protocol::PlayerState| {
            [
                p.x,
                p.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(p.campaign, p.ducking),
                p.z,
            ]
        };
        let visible = |p: &&crate::protocol::PlayerState| {
            let solids = &state.current_arena().solids;
            p.campaign == Some(CampaignActor::Participant {})
                && me.is_hostile_to(p)
                && crate::mission::actor_active(state.mission.as_ref(), p.id, p.campaign)
                && (p.x - me.x).hypot(p.z - me.z) <= sight_range
                && if long_sight {
                    // A marksman sees a peeking head as well as an open body:
                    // the participant must drop fully behind cover.
                    line_of_sight(eye, chest(p), solids)
                        || line_of_sight(eye, head_point(p), solids)
                } else {
                    line_of_sight(eye, centre(p), solids)
                        && (self.kind != EnemyKind::Notary
                            || line_of_sight(eye, head_point(p), solids))
                }
        };
        let head = self.head;
        let home = self.home_yaw;
        let noticed = |p: &&crate::protocol::PlayerState| {
            let bearing = (p.z - me.z).atan2(p.x - me.x);
            if turret {
                turn(head, bearing).abs() <= TURRET_ACQUIRE_CONE
            } else if surveyor {
                turn(head, bearing).abs() <= surveyor::NOTICE_CONE
            } else if marksman {
                turn(home, bearing).abs() <= MARKSMAN_NOTICE_CONE
            } else {
                true
            }
        };
        if self.infight.is_some_and(|(id, until)| {
            tick >= until
                || !snapshot.players.iter().any(|p| {
                    p.id == id && p.hp > 0 && p.campaign.is_some_and(CampaignActor::infight_target)
                })
        }) {
            self.infight = None;
        }
        let seen_shooter = self.infight.and_then(|(id, _)| {
            snapshot.players.iter().find(|p| p.id == id).filter(|p| {
                let solids = &state.current_arena().solids;
                p.hp > 0
                    && (p.x - me.x).hypot(p.z - me.z) <= sight_range
                    && line_of_sight(eye, centre(p), solids)
            })
        });
        // A committed attack never snaps to a replacement target. The
        // infight bound is the exception: the hurt unit holds the shooter
        // until that shooter dies or the bound ends, and does not trade
        // the shot back to a player it can still see.
        let target = if self.infight.is_some() {
            seen_shooter
        } else {
            self.target
                .and_then(|id| snapshot.players.iter().find(|p| p.id == id).filter(visible))
                .or_else(|| {
                    (!matches!(
                        self.phase,
                        EnemyPhase::Windup
                            | EnemyPhase::Firing
                            | EnemyPhase::Leaping
                            | EnemyPhase::Charging
                    ))
                    .then(|| {
                        snapshot
                            .players
                            .iter()
                            .filter(visible)
                            .filter(noticed)
                            .min_by(|a, b| {
                                (a.x - me.x)
                                    .hypot(a.z - me.z)
                                    .total_cmp(&(b.x - me.x).hypot(b.z - me.z))
                            })
                    })
                    .flatten()
                })
        };
        if let Some(target) = target {
            self.end_spine_march();
            self.target = Some(target.id);
            self.last_known = [target.x, target.y - PLAYER_FLOOR_Y, target.z];
            self.search_until =
                tick.saturating_add(pursuit_memory(state.campaign_rules().difficulty));
            self.chased = true;
        }

        // Armor reads the whole tick's damage from the authoritative body, so
        // several pellets or trading shooters add up to one heavy hit.
        let damage = self.last_hp.saturating_sub(me.hp);
        self.last_hp = me.hp;
        // A new tell starts only with a free token on its participant.
        let may_attack = target.is_none_or(|target| tokens.free(target.id, tick));
        if self.kind == EnemyKind::Paver {
            let arena = state.current_arena();
            let grounded = me.hp > 0
                && state
                    .players
                    .iter()
                    .find(|p| p.id == self.id)
                    .is_some_and(|p| {
                        p.vy <= 0.0
                            && (feet[1] - arena.support_height(feet[0], feet[2], feet[1] + 0.01))
                                .abs()
                                <= 0.02
                    });
            return self.paver(
                &arena,
                target,
                feet,
                grounded && may_attack,
                damage,
                (windup, recovery),
                tick,
            );
        }
        let stagger_threshold = if self
            .critical_hit_tick
            .is_some_and(|hit_tick| tick <= hit_tick.saturating_add(1))
        {
            OPTIC_STAGGER_DAMAGE
        } else {
            STAGGER_DAMAGE
        };
        if armored(self.kind)
            && damage >= stagger_threshold
            && self.stagger_ready
            && self.phase != EnemyPhase::Hit
        {
            self.critical_hit_tick = None;
            self.stagger_ready = false;
            self.shots_left = 0;
            self.end_mark(surveyor::MarkEnd::Struck);
            self.enter(EnemyPhase::Hit, tick, stun(self.kind));
            return BotIntent::default();
        }

        if surveyor {
            return self.surveyor(state, target, eye, (windup, recovery), tick, may_attack);
        }
        let mut action = Action::default();
        if self.kind == EnemyKind::Enforcer {
            let grounded = state
                .players
                .iter()
                .find(|p| p.id == self.id)
                .is_some_and(|p| {
                    p.vy <= 0.0
                        && (feet[1]
                            - state.current_arena().support_height(
                                feet[0],
                                feet[2],
                                feet[1] + 0.01,
                            ))
                        .abs()
                            <= 0.02
                });
            return self.enforcer(target, feet, grounded, (windup, recovery), tick);
        }
        if self.phase == EnemyPhase::Recovery
            && tick < self.until
            && self.kind == EnemyKind::Sweeper
        {
            // A Sweeper spends the recovery it would sidestep through walking
            // a flank while an anchor of its group holds the lane. Crawler and
            // Redactor recoveries stay planted: they are the punish window.
            if let Some(target) = target {
                if let Some(intent) = self.flank(state, target, feet, tick) {
                    return intent;
                }
            }
        }
        if matches!(self.phase, EnemyPhase::Hit | EnemyPhase::Recovery) && tick < self.until {
            // Hit stun stays planted. Between bursts a Clerk, Sweeper or Heavy
            // sidesteps. Standard steps in past PRESSURE_RANGE. Severe steps
            // in past two thirds of that range. Assisted holds still. The
            // raise and the burst stay planted. A seated clerk does not
            // shuffle the chair.
            if self.phase == EnemyPhase::Recovery
                && !self.seated
                && matches!(
                    self.kind,
                    EnemyKind::Clerk | EnemyKind::Sweeper | EnemyKind::HeavySweeper
                )
            {
                if let Some(target) = target {
                    let difficulty = state.campaign_rules().difficulty;
                    if difficulty != CampaignDifficulty::Assisted {
                        if tick == self.started.saturating_add(1) {
                            self.strafe_left = !self.strafe_left;
                        }
                        let distance = (target.x - me.x).hypot(target.z - me.z);
                        let step_in = match difficulty {
                            CampaignDifficulty::Severe => PRESSURE_RANGE * 2.0 / 3.0,
                            _ => PRESSURE_RANGE,
                        };
                        let action = Action {
                            yaw: Some((target.z - me.z).atan2(target.x - me.x)),
                            left: self.strafe_left,
                            right: !self.strafe_left,
                            forward: distance > step_in,
                            ..Default::default()
                        };
                        return BotIntent { action, goal: None };
                    }
                }
            }
            return BotIntent::default();
        }
        if let Some(destination) = self
            .spine_march
            .as_ref()
            .and_then(|march| march.destination(tick))
        {
            if self.phase != EnemyPhase::Moving {
                self.enter(EnemyPhase::Moving, tick, 0);
            }
            // The loader proves the entire straight file corridor. A moving
            // sub-grid march target must not be repeatedly snapped to routing
            // cells. Use ordinary walking; Session still forecasts body
            // avoidance and integration still owns walls, support and contact.
            let dx = destination[0] - feet[0];
            let dz = destination[2] - feet[2];
            let half_step = crate::movement::ACTOR_REFERENCE_SPEED
                * gait(self.kind)
                * crate::movement::DT_LIVE
                * 0.5;
            if dx.hypot(dz) > half_step {
                action.forward = true;
                action.yaw = Some(dz.atan2(dx));
            }
            return BotIntent { action, goal: None };
        }
        if self.phase == EnemyPhase::Channeling {
            // The Auditor holds still and faces the body, plate away from a flank.
            if let Some(body) = self
                .channel_target
                .and_then(|id| state.players.iter().find(|p| p.id == id))
            {
                if let Some(aim) = aim_at(eye, [body.x, body.y - PLAYER_FLOOR_Y + 0.4, body.z]) {
                    action.yaw = Some(aim.0);
                    action.pitch = Some(aim.1);
                    self.head = aim.0;
                }
            }
            return BotIntent { action, goal: None };
        }
        if self.kind == EnemyKind::HeavySweeper
            && self.phase == EnemyPhase::Recovery
            && target.is_some()
            && state.campaign_rules().difficulty != CampaignDifficulty::Assisted
        {
            // A slow sideways shuffle before the next burst: a flank opening,
            // and the heavy gait on screen.
            self.reposition_until = tick.saturating_add(HEAVY_REPOSITION_TICKS);
            self.strafe_left = !self.strafe_left;
        }
        let Some(body) = state.players.iter().find(|p| p.id == self.id) else {
            return BotIntent::default();
        };
        if let Some(intent) = self.grenade_scatter_intent(state, snapshot, feet, eye, tick) {
            return intent;
        }
        // Surviving Union Clerks and Redactors break off flanks, hesitate on
        // their shots, and recoil briefly on clear level ground when an
        // Auditor in their squad falls.
        if panicking {
            if let Some(target) = target {
                let distance = (target.x - me.x).hypot(target.z - me.z);
                if distance < 10.0 && !matches!(self.phase, EnemyPhase::Windup | EnemyPhase::Firing)
                {
                    let toward = (target.z - me.z).atan2(target.x - me.x);
                    let away = crate::movement::normalize_yaw(toward + std::f32::consts::PI);
                    let arena = state.current_arena();
                    let limit = arena.half - crate::movement::RADIUS - 0.6;
                    let rx = feet[0] + away.cos() * 2.0;
                    let rz = feet[2] + away.sin() * 2.0;
                    let in_bounds = rx.abs() <= limit && rz.abs() <= limit;
                    let floor = arena.support_height(rx, rz, feet[1] + crate::movement::STEP_UP);
                    let clear = in_bounds
                        && (floor - feet[1]).abs() <= 0.35
                        && line_of_sight(
                            [feet[0], feet[1] + 0.9, feet[2]],
                            [rx, floor + 0.9, rz],
                            &arena.solids,
                        );
                    if clear {
                        if self.phase != EnemyPhase::Moving {
                            self.enter(EnemyPhase::Moving, tick, 0);
                        }
                        action.back = true;
                        action.yaw = Some(toward);
                        return BotIntent { action, goal: None };
                    }
                }
            }
        }
        // While an anchor of its group fires at this participant, a
        // skirmisher goes around to a side of them before its own attack.
        if let Some(target) = target {
            if let Some(intent) = self.flank(state, target, feet, tick) {
                return intent;
            }
        }
        if self.kind == EnemyKind::Crawler {
            let support = state
                .current_arena()
                .support_height(feet[0], feet[2], feet[1] + 0.01);
            let grounded = body.vy <= 0.0 && (feet[1] - support).abs() <= 0.02;
            let exposed = target.is_some_and(|target| {
                crawler_body_exposed(target, feet, &state.current_arena().solids)
            });
            return self.crawler(target, grounded, exposed, feet, tick);
        }
        if self.kind == EnemyKind::Jammer {
            return self.jammer(target, eye, (windup, recovery), tick, state, may_attack);
        }
        if self.kind == EnemyKind::Assessor {
            return self.assessor(target, eye, (windup, recovery), tick, may_attack);
        }
        // Guards spend the same finite ammunition counts as participants.
        // An empty guard can still defend themselves at melee distance.
        if let Some(loadout) = body.inventory.state(body.id, body.weapon, state.tick) {
            if loadout.shots(body.weapon) == Some(0) {
                if turret || marksman || self.kind == EnemyKind::Notary {
                    // A dry turret or marksman has no melee. It stays still and
                    // harmless.
                    if self.phase != EnemyPhase::Idle {
                        self.enter(EnemyPhase::Idle, tick, 0);
                    }
                    return BotIntent::default();
                }
                action.weapon_swap = Some(WeaponType::Fists);
                self.enter(EnemyPhase::Recovery, tick, 6);
                return BotIntent { action, goal: None };
            }
        }
        if target.is_none() && self.begin_lob(eye, tick, &mut action) {
            return BotIntent { action, goal: None };
        }
        if matches!(self.phase, EnemyPhase::Windup | EnemyPhase::Firing) {
            if self.lobbing {
                action.yaw = Some(self.aim.0);
                action.pitch = Some(self.aim.1);
                if tick >= self.until {
                    action.throw_grenade = true;
                    self.lobbing = false;
                    self.lob_ready_at = tick.saturating_add(LOB_COOLDOWN_TICKS);
                    self.enter(EnemyPhase::Recovery, tick, 20);
                }
                return BotIntent { action, goal: None };
            }
            let suppressing = self.kind == EnemyKind::HeavySweeper
                && self.phase == EnemyPhase::Firing
                && self.shots_left > 0;
            if target.is_none() && !suppressing {
                // Broken sight cancels the committed attack, including the
                // turret's charged shot. A Heavy Sweeper's burst, once it has
                // begun, finishes down its lane into the cover: it pins.
                self.target = None;
                self.shots_left = 0;
                self.enter(EnemyPhase::Recovery, tick, 12);
                return BotIntent::default();
            }
            action.yaw = Some(self.aim.0);
            action.pitch = Some(self.aim.1);
            if self.phase == EnemyPhase::Windup && tick >= self.until {
                self.shots_left = if body.weapon == WeaponType::Fists {
                    1
                } else {
                    burst(self.kind)
                };
                self.next_shot = tick;
                if self.kind == EnemyKind::Notary {
                    self.photograph_pending = self.target;
                }
                self.enter(
                    EnemyPhase::Firing,
                    tick,
                    u64::from(body.weapon.cooldown_ticks()) * u64::from(self.shots_left - 1) + 1,
                );
            }
            if self.phase == EnemyPhase::Firing && tick >= self.next_shot && self.shots_left > 0 {
                action.fire = true;
                self.shots_left -= 1;
                self.next_shot = tick.saturating_add(u64::from(body.weapon.cooldown_ticks()));
            } else if self.phase == EnemyPhase::Firing && self.shots_left == 0 {
                self.enter(EnemyPhase::Recovery, tick, recovery);
            }
            return BotIntent { action, goal: None };
        }
        // Turrets and marksmen keep tracking, but start a tell only with a
        // free token, like the infantry below.
        if turret {
            return self.turret(target, eye, windup, tick, &centre, may_attack);
        }
        if marksman {
            let solids = &state.current_arena().solids;
            let aim_point = target.and_then(|target| {
                [chest(target), head_point(target)]
                    .into_iter()
                    .find(|point| line_of_sight(eye, *point, solids))
            });
            return self.marksman(target, aim_point.filter(|_| may_attack), eye, windup, tick);
        }
        if self.kind == EnemyKind::Notary {
            // A Notary denied a token keeps hovering on its patrol; the
            // camera flash is its tell and waits its turn like a raised gun.
            if let Some(target) = target.filter(|_| may_attack) {
                let horizontal = (target.x - me.x).hypot(target.z - me.z);
                let rise = eye[1] - centre(target)[1];
                if horizontal >= rise.max(0.0) && horizontal <= 24.0 {
                    if let Some(aim) = aim_at(eye, centre(target)) {
                        self.begin_windup(aim, tick, windup, &mut action);
                        return BotIntent { action, goal: None };
                    }
                }
            }
            if self.phase != EnemyPhase::Moving {
                self.enter(EnemyPhase::Moving, tick, 0);
            }
            return BotIntent::default();
        }
        // A live Surveyor disc pulls this machine in: it presses toward the
        // marked ground before it plants for an attack, so standing on the
        // disc brings the fight close and stepping off it leaves them a spot.
        if let Some((disc, until)) = self.converging {
            let remaining = (feet[0] - disc[0]).hypot(feet[2] - disc[2]);
            if tick > until || remaining <= surveyor::ARRIVAL_RADIUS {
                self.converging = None;
            } else {
                if self.phase != EnemyPhase::Moving {
                    self.enter(EnemyPhase::Moving, tick, 0);
                }
                action.forward = true;
                action.yaw = Some((disc[2] - feet[2]).atan2(disc[0] - feet[0]));
                return BotIntent {
                    action,
                    goal: Some(NavigationGoal {
                        feet: disc,
                        combat: true,
                    }),
                };
            }
        }
        if let Some(target) = target {
            let distance = (target.x - me.x).hypot(target.z - me.z);
            if self.kind == EnemyKind::HeavySweeper && tick < self.reposition_until {
                if self.phase != EnemyPhase::Moving {
                    self.enter(EnemyPhase::Moving, tick, 0);
                }
                action.yaw = Some((target.z - me.z).atan2(target.x - me.x));
                action.left = self.strafe_left;
                action.right = !self.strafe_left;
                return BotIntent { action, goal: None };
            }
            let in_range = distance <= body.weapon.range_units().min(ENGAGE_RANGE);
            let free = tokens.free_for(target.id, tick, self.in_view_of(state, target.id));
            if !(in_range && tick >= self.yield_until && free) {
                // An Auditor that cannot attack from here keeps its heavy
                // between itself and the participant.
                if let Some(intent) = self.hold_behind(target, feet, tick) {
                    return intent;
                }
            }
            if in_range {
                let yielding = tick < self.yield_until;
                if yielding || !free {
                    // Two guns are already on this participant, or one just
                    // began, or this guard is out of their view while one in
                    // it waits. Hold the lane and shift across it for a beat
                    // rather than adding a simultaneous tell; a free token
                    // after the shift starts one.
                    if !yielding {
                        self.yield_until = tick.saturating_add(TOKEN_YIELD_TICKS);
                        self.strafe_left = !self.strafe_left;
                    }
                    if self.phase != EnemyPhase::Moving {
                        self.enter(EnemyPhase::Moving, tick, 0);
                    }
                    let shuffle = !self.seated
                        && state.campaign_rules().difficulty != CampaignDifficulty::Assisted;
                    action.yaw = Some((target.z - me.z).atan2(target.x - me.x));
                    action.left = shuffle && self.strafe_left;
                    action.right = shuffle && !self.strafe_left;
                    return BotIntent { action, goal: None };
                }
                if let Some(aim) = aim_at(eye, centre(target)) {
                    self.begin_windup(aim, tick, windup, &mut action);
                    return BotIntent { action, goal: None };
                }
            }
        }
        if self.kind == EnemyKind::Redactor {
            if let Some(intent) = self.redactor_approach(state, target, feet, tick) {
                return intent;
            }
        }
        if tick <= self.search_until
            && (feet[0] - self.last_known[0]).hypot(feet[2] - self.last_known[2]) > 0.6
        {
            if self.phase != EnemyPhase::Moving {
                self.enter(EnemyPhase::Moving, tick, 0);
            }
            action.forward = true;
            action.yaw = Some((self.last_known[2] - feet[2]).atan2(self.last_known[0] - feet[0]));
            return BotIntent {
                action,
                goal: Some(NavigationGoal {
                    feet: self.last_known,
                    combat: target.is_some(),
                }),
            };
        }
        self.target = None;
        // A guard whose chase ended far from its post, or the last guard of a
        // group whose alarm search ended far away, walks back instead of
        // idling wherever the trail ran out. The last guard of a required
        // group then waits where the fight was staged, in view of the
        // objective, not alone at a far threshold nobody revisits. The post is
        // authored, never the unseen participant's live position. Other
        // alarmed guards keep their authored dispatch.
        let trail = self.chased || (self.alarmed && self.last_standing);
        if trail && (feet[0] - self.home[0]).hypot(feet[2] - self.home[2]) > POST_RADIUS {
            self.chased = false;
            self.alarmed = false;
            self.last_known = self.home;
            self.search_until = tick.saturating_add(POST_RETURN_TICKS);
            if self.phase != EnemyPhase::Moving {
                self.enter(EnemyPhase::Moving, tick, 0);
            }
            action.forward = true;
            action.yaw = Some((self.home[2] - feet[2]).atan2(self.home[0] - feet[0]));
            return BotIntent {
                action,
                goal: Some(NavigationGoal {
                    feet: self.home,
                    combat: false,
                }),
            };
        }
        if self.phase != EnemyPhase::Idle {
            self.enter(EnemyPhase::Idle, tick, 0);
        }
        BotIntent::default()
    }

    fn begin_windup(&mut self, aim: (f32, f32), tick: u64, windup: u64, action: &mut Action) {
        self.redactor_approach = None;
        self.photograph_pending = None;
        self.aim = aim;
        self.head = aim.0;
        self.stagger_ready = true;
        self.enter(EnemyPhase::Windup, tick, windup);
        action.yaw = Some(aim.0);
        action.pitch = Some(aim.1);
    }

    pub(super) fn with_hover(mut self, hover: Option<crate::maps::Hover>) -> Self {
        self.hover = hover;
        self
    }

    /// The Level 5 lesson Heavy, and only an authored body that says so.
    pub(super) fn with_lob(mut self, lob: bool) -> Self {
        self.lob = lob;
        self
    }

    /// Start one doorway lob when the participant has been seen and is now
    /// behind cover, inside a throw that can reach the last place they stood.
    fn begin_lob(&mut self, eye: [f32; 3], tick: u64, action: &mut Action) -> bool {
        if !self.lob || self.lobbing || tick < self.lob_ready_at || !self.chased {
            return false;
        }
        if matches!(
            self.phase,
            EnemyPhase::Windup
                | EnemyPhase::Firing
                | EnemyPhase::Leaping
                | EnemyPhase::Charging
                | EnemyPhase::Hit
                | EnemyPhase::Dead
                | EnemyPhase::Channeling
        ) {
            return false;
        }
        let dx = self.last_known[0] - eye[0];
        let dz = self.last_known[2] - eye[2];
        let distance = dx.hypot(dz);
        if !(4.0..=18.0).contains(&distance) {
            return false;
        }
        self.lobbing = true;
        self.begin_windup((dz.atan2(dx), LOB_PITCH), tick, LOB_WINDUP_TICKS, action);
        true
    }
    /// The authored control domain; validation already matched it to the kind.
    pub(super) fn with_control(mut self, control: crate::protocol::ControlDomain) -> Self {
        self.control = control;
        self
    }
    pub(super) fn control(&self) -> crate::protocol::ControlDomain {
        self.control
    }
    pub(super) fn claim_notary_photo_target(&mut self) -> Option<Uuid> {
        self.photograph_pending.take()
    }
    pub(super) fn advance_hover(&mut self, state: &mut GameState) {
        let Some(hover) = self.hover.as_ref() else {
            return;
        };
        if self.hover_tick == Some(state.tick) {
            return;
        }
        self.hover_tick = Some(state.tick);
        let target = self
            .target
            .and_then(|id| state.players.iter().find(|p| p.id == id && p.hp > 0))
            .map(|p| [p.x, p.y - PLAYER_FLOOR_Y, p.z]);
        let arena = state.current_arena().into_owned();
        let contacts = state.contact_bodies();
        let Some(player) = state.players.iter_mut().find(|p| p.id == self.id) else {
            return;
        };
        let floor = player.y - PLAYER_FLOOR_Y;
        if player.hp <= 0 {
            let support = arena.support_height(player.x, player.z, floor + 0.001);
            if self.landed && (floor - support).abs() <= 0.02 {
                return;
            }
            self.landed = false;
            player.vy -= crate::movement::GRAVITY * 0.05;
            let next = floor + player.vy * 0.05;
            player.y = PLAYER_FLOOR_Y + next.max(support);
            player.yaw = crate::movement::normalize_yaw(player.yaw + 0.12);
            if next <= support {
                self.landed = true;
                if self.kind == EnemyKind::Assessor && !self.wreck_resolved {
                    self.wreck_resolved = true;
                    self.wreck_pending = true;
                }
                player.vy = 0.0;
                self.until = state.tick.saturating_add(20);
            }
            player.campaign = Some(self.identity());
            return;
        }
        player.vy = 0.0;
        if matches!(self.phase, EnemyPhase::Windup | EnemyPhase::Firing) {
            return;
        }
        let mut point = hover.patrol[self.patrol_point];
        if let Some(target) = target {
            if (player.x - target[0]).hypot(player.z - target[2]) < (floor - target[1]).max(0.0) {
                if let Some(candidate) = hover.patrol.iter().max_by(|a, b| {
                    (a[0] - target[0])
                        .hypot(a[2] - target[2])
                        .total_cmp(&(b[0] - target[0]).hypot(b[2] - target[2]))
                }) {
                    point = *candidate;
                }
            }
        }
        let delta = [point[0] - player.x, point[1] - floor, point[2] - player.z];
        let length = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length <= 0.02 {
            self.patrol_point = (self.patrol_point + 1) % hover.patrol.len();
            return;
        }
        let step = 0.8_f32 * 0.05 / length;
        let scale = step.min(1.0);
        let from = crate::movement::MoveState {
            x: player.x,
            y: floor,
            z: player.z,
            vx: 0.0,
            vz: 0.0,
            vy: 0.0,
            yaw: player.yaw,
        };
        let mut body = crate::movement::contact::ContactBody {
            key: player.id.to_string(),
            from,
            proposed: crate::movement::MoveState {
                x: (player.x + delta[0] * scale).clamp(hover.volume.min[0], hover.volume.max[0]),
                z: (player.z + delta[2] * scale).clamp(hover.volume.min[2], hover.volume.max[2]),
                y: (floor + delta[1] * scale).clamp(hover.band[0], hover.band[1]),
                ..from
            },
            height: crate::combat::target_height(player.campaign),
            radius: if self.kind == EnemyKind::Assessor {
                crate::combat::ASSESSOR_HALF_WIDTH
            } else {
                crate::movement::RADIUS
            },
            jump: false,
        };
        let fraction = contacts
            .iter()
            .filter(|b| b.key != body.key)
            .filter_map(|b| crate::movement::contact::sweep_time(&body, b))
            .fold(1.0_f32, f32::min);
        body.proposed.x = from.x + (body.proposed.x - from.x) * fraction;
        body.proposed.y = from.y + (body.proposed.y - from.y) * fraction;
        body.proposed.z = from.z + (body.proposed.z - from.z) * fraction;
        player.x = body.proposed.x;
        player.z = body.proposed.z;
        player.y = PLAYER_FLOOR_Y + body.proposed.y;
    }

    fn jammer(
        &mut self,
        target: Option<&crate::protocol::PlayerState>,
        eye: [f32; 3],
        timing: (u64, u64),
        tick: u64,
        state: &GameState,
        may_attack: bool,
    ) -> BotIntent {
        let (windup, recovery) = timing;
        let mut action = Action::default();
        if self.phase == EnemyPhase::Firing {
            self.enter(EnemyPhase::Recovery, tick, recovery);
            return BotIntent::default();
        }
        if self.phase == EnemyPhase::Windup {
            if target.is_none() {
                self.target = None;
                self.enter(EnemyPhase::Recovery, tick, recovery);
                return BotIntent::default();
            }
            action.yaw = Some(self.aim.0);
            action.pitch = Some(self.aim.1);
            if tick >= self.until {
                action.fire = true;
                self.enter(EnemyPhase::Firing, tick, 1);
            }
            return BotIntent { action, goal: None };
        }
        if may_attack && !state.has_traveling_shot(self.id) {
            if let Some(target) =
                target.filter(|target| (target.x - eye[0]).hypot(target.z - eye[2]) <= ENGAGE_RANGE)
            {
                let centre = crate::combat::shot_aim_for(
                    [target.x, target.y - PLAYER_FLOOR_Y, target.z],
                    target.campaign,
                    target.ducking,
                    eye,
                    &state.current_arena().solids,
                );
                if let Some(aim) = aim_at(eye, centre) {
                    self.begin_windup(aim, tick, windup, &mut action);
                    return BotIntent { action, goal: None };
                }
            }
        }
        if self.phase != EnemyPhase::Idle {
            self.enter(EnemyPhase::Idle, tick, 0);
        }
        BotIntent::default()
    }

    fn crawler(
        &mut self,
        target: Option<&crate::protocol::PlayerState>,
        grounded: bool,
        exposed: bool,
        feet: [f32; 3],
        tick: u64,
    ) -> BotIntent {
        const LEAP_TICKS: u64 = 16;
        let mut action = Action::default();
        if self.phase == EnemyPhase::Windup {
            action.yaw = Some(self.aim.0);
            if tick >= self.until {
                self.enter(EnemyPhase::Leaping, tick, LEAP_TICKS);
                action.jump = true;
                action.forward = true;
            }
            return BotIntent { action, goal: None };
        }
        if self.phase == EnemyPhase::Leaping {
            if tick >= self.until || (tick > self.started + 1 && grounded) {
                self.enter(EnemyPhase::Recovery, tick, CRAWLER_RECOVERY_TICKS);
                return BotIntent::default();
            }
            action.yaw = Some(self.aim.0);
            action.forward = true;
            return BotIntent { action, goal: None };
        }
        let Some(target) = target else {
            if tick <= self.search_until
                && (feet[0] - self.last_known[0]).hypot(feet[2] - self.last_known[2]) > 0.6
            {
                if self.phase != EnemyPhase::Moving {
                    self.enter(EnemyPhase::Moving, tick, 0);
                }
                action.forward = true;
                action.yaw =
                    Some((self.last_known[2] - feet[2]).atan2(self.last_known[0] - feet[0]));
                return BotIntent {
                    action,
                    goal: Some(NavigationGoal {
                        feet: self.last_known,
                        combat: false,
                    }),
                };
            }
            if self.phase != EnemyPhase::Idle {
                self.enter(EnemyPhase::Idle, tick, 0);
            }
            return BotIntent::default();
        };
        let distance = (target.x - feet[0]).hypot(target.z - feet[2]);
        if grounded
            && exposed
            && distance <= 4.0
            && (target.y - PLAYER_FLOOR_Y - feet[1]).abs() <= 1.2
        {
            self.aim = (
                (target.z - feet[2])
                    .atan2(target.x - feet[0])
                    .rem_euclid(TAU),
                0.0,
            );
            self.last_known = [target.x, target.y - PLAYER_FLOOR_Y, target.z];
            self.contact_used = false;
            self.enter(EnemyPhase::Windup, tick, CRAWLER_WINDUP_TICKS);
            action.yaw = Some(self.aim.0);
            return BotIntent { action, goal: None };
        }
        if self.phase != EnemyPhase::Moving {
            self.enter(EnemyPhase::Moving, tick, 0);
        }
        action.forward = true;
        action.yaw = Some((target.z - feet[2]).atan2(target.x - feet[0]));
        BotIntent {
            action,
            goal: Some(NavigationGoal {
                feet: [target.x, target.y - PLAYER_FLOOR_Y, target.z],
                combat: true,
            }),
        }
    }

    pub(super) fn claim_crawler_contact(&mut self) -> bool {
        if self.kind != EnemyKind::Crawler || self.phase != EnemyPhase::Leaping || self.contact_used
        {
            return false;
        }
        self.contact_used = true;
        true
    }

    /// Hold the platform, face the authored line, and glint at a visible target
    /// in reach. The aim locks on the first windup tick; the shared windup rule
    /// fires on its last tick or cancels when sight breaks first.
    fn marksman(
        &mut self,
        target: Option<&crate::protocol::PlayerState>,
        aim_point: Option<[f32; 3]>,
        eye: [f32; 3],
        windup: u64,
        tick: u64,
    ) -> BotIntent {
        let mut action = Action::default();
        let mut facing = self.home_yaw;
        if let Some(target) = target {
            facing = (target.z - eye[2]).atan2(target.x - eye[0]);
            if (target.x - eye[0]).hypot(target.z - eye[2]) <= MARKSMAN_ENGAGE_RANGE {
                if let Some(aim) = aim_point.and_then(|point| aim_at(eye, point)) {
                    self.begin_windup(aim, tick, windup, &mut action);
                    return BotIntent { action, goal: None };
                }
            }
        } else {
            self.target = None;
        }
        self.head = crate::movement::normalize_yaw(facing);
        action.yaw = Some(self.head);
        action.pitch = Some(0.0);
        if self.phase != EnemyPhase::Idle {
            self.enter(EnemyPhase::Idle, tick, 0);
        }
        BotIntent { action, goal: None }
    }

    /// Idle sweep, bounded tracking, then a locked spin-up. The turret never
    /// walks, never searches and forgets a target the moment sight breaks.
    fn turret(
        &mut self,
        target: Option<&crate::protocol::PlayerState>,
        eye: [f32; 3],
        windup: u64,
        tick: u64,
        centre: &dyn Fn(&crate::protocol::PlayerState) -> [f32; 3],
        may_attack: bool,
    ) -> BotIntent {
        let mut action = Action::default();
        let Some(target) = target else {
            self.target = None;
            if self.phase != EnemyPhase::Idle {
                self.enter(EnemyPhase::Idle, tick, 0);
            }
            let edge = self.home_yaw + self.sweep * TURRET_SWEEP_ARC;
            if self.face(&mut action, edge, TURRET_SWEEP_RATE).abs() <= TURRET_SWEEP_RATE {
                self.sweep = -self.sweep;
            }
            return BotIntent { action, goal: None };
        };
        let bearing = (target.z - eye[2]).atan2(target.x - eye[0]);
        let remaining = self.face(&mut action, bearing, TURRET_TRACK_RATE);
        let distance = (target.x - eye[0]).hypot(target.z - eye[2]);
        if may_attack && remaining.abs() <= TURRET_LOCK && distance <= TURRET_ENGAGE_RANGE {
            if let Some(aim) = aim_at(eye, centre(target)) {
                self.begin_windup(aim, tick, windup, &mut action);
                return BotIntent { action, goal: None };
            }
        }
        if self.phase != EnemyPhase::Moving {
            self.enter(EnemyPhase::Moving, tick, 0);
        }
        BotIntent { action, goal: None }
    }
}

impl EnemyController {
    /// In the fight: holding a participant as target, telling or making an
    /// attack, or reeling from a hit. A guard walking a patrol, a search or
    /// its way back to post with nobody in its sights, or standing out a
    /// recovery after it lost them, is not; the checkpoint rule's twenty
    /// metres still counts any woken guard that close.
    pub(in crate::encounters) fn pressing(&self) -> bool {
        self.target.is_some()
            || matches!(
                self.phase,
                EnemyPhase::Windup
                    | EnemyPhase::Leaping
                    | EnemyPhase::Firing
                    | EnemyPhase::Charging
                    | EnemyPhase::Channeling
                    | EnemyPhase::Hit
            )
    }

    /// A woken guard a checkpoint kept, standing where it was saved: awake,
    /// idle, and searching from that spot until it sees someone.
    pub(in crate::encounters) fn resumed(
        id: Uuid,
        kind: EnemyKind,
        feet: [f32; 3],
        yaw: f32,
        tick: u64,
        control: crate::protocol::ControlDomain,
        hover: Option<crate::maps::Hover>,
    ) -> Self {
        let mut controller = Self::new(id, kind, feet, yaw, tick, false)
            .with_hover(hover)
            .with_control(control);
        controller.alarmed = true;
        controller
    }
}

#[cfg(test)]
impl EnemyController {
    /// A woken guard that has lost the party: idle, holding no target.
    pub(in crate::encounters) fn lose_track(&mut self, tick: u64) {
        self.target = None;
        self.enter(EnemyPhase::Idle, tick, 0);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_pursues_the_participant_even_when_latch_is_closer() {
        use crate::maps::AuthoredSource;
        use crate::protocol::{MissionId, Role};

        let mut state = GameState::with_authored_map(
            AuthoredSource::Mission(MissionId::PersonsUnknown)
                .load()
                .unwrap(),
        );
        let participant_id = Uuid::from_u128(0x02b0);
        state.add_player(participant_id, "Runner".into(), Role::Human);
        assert!(state.acknowledge_m02(participant_id, 1));
        let placement = state.map.encounters()[3]
            .enemies
            .iter()
            .find(|placement| placement.id == "ward_sweeper")
            .unwrap()
            .clone();
        let enemy_id = state.spawn_campaign_enemy(&placement);
        let companion_id = state.spawn_m02_companion().unwrap();
        let participant = state
            .players
            .iter_mut()
            .find(|p| p.id == participant_id)
            .unwrap();
        [participant.x, participant.y, participant.z] = [7.0, PLAYER_FLOOR_Y, -11.0];
        let companion = state
            .players
            .iter_mut()
            .find(|p| p.id == companion_id)
            .unwrap();
        [companion.x, companion.y, companion.z] = [5.5, PLAYER_FLOOR_Y, -11.0];
        let snapshot = state.snapshot();
        let enemy = snapshot.players.iter().find(|p| p.id == enemy_id).unwrap();
        let eye = [enemy.x, crate::movement::EYE_HEIGHT, enemy.z];
        for target_id in [companion_id, participant_id] {
            let target = snapshot.players.iter().find(|p| p.id == target_id).unwrap();
            assert!(line_of_sight(
                eye,
                crate::combat::aim_point([target.x, 0.0, target.z], target.campaign),
                &state.current_arena().solids,
            ));
        }
        let mut controller = EnemyController::new(
            enemy_id,
            placement.kind,
            placement.feet,
            placement.yaw,
            state.tick,
            false,
        );
        controller.intent(&state, &snapshot);
        assert_eq!(controller.target, Some(participant_id));

        state
            .players
            .iter_mut()
            .find(|p| p.id == participant_id)
            .unwrap()
            .hp = 0;
        let mut controller = EnemyController::new(
            enemy_id,
            placement.kind,
            placement.feet,
            placement.yaw,
            state.tick,
            false,
        );
        controller.intent(&state, &state.snapshot());
        assert_eq!(
            controller.target, None,
            "an invulnerable ally cannot distract Union fire"
        );
    }

    #[test]
    fn crawler_waits_for_visible_body_width_before_windup() {
        use crate::maps::AuthoredSource;
        use crate::protocol::{MissionId, Role};

        let mut state = GameState::with_authored_map(
            AuthoredSource::Mission(MissionId::PersonsUnknown)
                .load()
                .unwrap(),
        );
        let player_id = Uuid::from_u128(0x02c2);
        state.add_player(player_id, "Viewer".into(), Role::Human);
        let player = state
            .players
            .iter_mut()
            .find(|p| p.id == player_id)
            .unwrap();
        player.x = -10.810527;
        player.y = PLAYER_FLOOR_Y + 1.0;
        player.z = -29.530794;
        let snapshot = state.snapshot();
        let viewer = snapshot.players.iter().find(|p| p.id == player_id).unwrap();
        let solids = &state.current_arena().solids;
        let corner_feet = [-11.192674, 0.0, -27.475136];
        let eye = [viewer.x, 1.0 + crate::movement::EYE_HEIGHT, viewer.z];
        let centre = [
            corner_feet[0],
            crate::combat::CRAWLER_HEIGHT * 0.5,
            corner_feet[2],
        ];
        assert!(
            line_of_sight(eye, centre, solids),
            "the center ray clears the pillar edge"
        );
        assert!(
            !crawler_body_exposed(viewer, corner_feet, solids),
            "a center ray with one hidden flank is not a readable tell"
        );

        let mut crawler = EnemyController::new(
            Uuid::from_u128(0x02c3),
            EnemyKind::Crawler,
            corner_feet,
            0.0,
            0,
            false,
        );
        let hidden = crawler.crawler(Some(viewer), true, false, corner_feet, 20);
        assert_eq!(crawler.phase, EnemyPhase::Moving);
        assert!(hidden.action.forward);

        let open_feet = [-10.6, 0.0, -27.475136];
        assert!(crawler_body_exposed(viewer, open_feet, solids));
        let exposed = crawler.crawler(Some(viewer), true, true, open_feet, 21);
        assert_eq!(crawler.phase, EnemyPhase::Windup);
        assert!(!exposed.action.forward);
    }

    #[test]
    fn crawler_leap_lands_on_a_higher_support_and_holds_recovery() {
        let mut crawler = EnemyController::new(
            Uuid::nil(),
            EnemyKind::Crawler,
            [0.0, 0.0, 0.0],
            0.0,
            0,
            false,
        );
        crawler.aim = (0.0, 0.0);
        crawler.enter(EnemyPhase::Windup, 1, 12);
        let launch = crawler.crawler(None, true, false, [0.0, 0.0, 0.0], 13);
        assert!(launch.action.jump && launch.action.forward);
        assert_eq!(crawler.phase, EnemyPhase::Leaping);
        crawler.crawler(None, false, false, [0.5, 1.3, 0.0], 14);
        assert_eq!(crawler.phase, EnemyPhase::Leaping);
        let landed = crawler.crawler(None, true, false, [1.0, 1.0, 0.0], 15);
        assert!(!landed.action.forward && !landed.action.jump);
        assert_eq!(crawler.phase, EnemyPhase::Recovery);
        assert_eq!(crawler.until, 35);
        crawler.search_until = 0;
        let mut state = GameState::new();
        state.add_player(Uuid::nil(), "Crawler".into(), crate::protocol::Role::Human);
        state.players[0].campaign = Some(crawler.identity());
        state.tick = 33;
        let snapshot = state.snapshot();
        crawler.intent(&state, &snapshot);
        assert_eq!(
            crawler.phase,
            EnemyPhase::Recovery,
            "recovery holds through tick 34"
        );
        state.tick = 34;
        let snapshot = state.snapshot();
        crawler.intent(&state, &snapshot);
        assert_eq!(
            crawler.phase,
            EnemyPhase::Idle,
            "the next decision may leave recovery"
        );
        assert_eq!(
            attack_timing(EnemyKind::Crawler, CampaignDifficulty::Assisted),
            (12, 20)
        );
        assert_eq!(
            attack_timing(EnemyKind::Crawler, CampaignDifficulty::Severe),
            (12, 20)
        );
    }

    #[test]
    fn walking_guards_sidestep_between_bursts_and_stay_planted_on_the_tell() {
        use crate::protocol::Role;

        let enemy_id = Uuid::from_u128(0x0f1);
        let player_id = Uuid::from_u128(0x0f2);
        let mut state = GameState::new();
        state.add_player(enemy_id, "Clerk".into(), Role::Agent);
        state.add_player(player_id, "Runner".into(), Role::Human);
        let floor = state.players.iter().find(|p| p.id == enemy_id).unwrap().y;
        for (id, x) in [(enemy_id, 0.0), (player_id, 4.0)] {
            let body = state.players.iter_mut().find(|p| p.id == id).unwrap();
            body.x = x;
            body.z = 0.0;
            body.y = floor;
        }
        state
            .players
            .iter_mut()
            .find(|p| p.id == enemy_id)
            .unwrap()
            .campaign = Some(CampaignActor::Hostile {
            kind: EnemyKind::Clerk,
            phase: EnemyPhase::Recovery,
            phase_started: 0,
            phase_ends: 0,
            seated: false,
            mast_broken: false,
            control: Default::default(),
        });
        state
            .players
            .iter_mut()
            .find(|p| p.id == player_id)
            .unwrap()
            .campaign = Some(CampaignActor::Participant {});
        state.tick = 10;

        let mut guard = EnemyController::new(enemy_id, EnemyKind::Clerk, [0.0; 3], 0.0, 0, false);
        guard.enter(EnemyPhase::Recovery, 10, 20);
        let close = guard.intent(&state, &state.snapshot());
        assert!(
            close.action.left && !close.action.right && !close.action.forward && !close.action.fire,
            "a close recovery sidesteps and does not fire"
        );
        assert_eq!(guard.phase, EnemyPhase::Recovery);

        state
            .players
            .iter_mut()
            .find(|p| p.id == player_id)
            .unwrap()
            .x = 12.0;
        let mut far = EnemyController::new(enemy_id, EnemyKind::Sweeper, [0.0; 3], 0.0, 0, false);
        far.enter(EnemyPhase::Recovery, 10, 26);
        let closing = far.intent(&state, &state.snapshot());
        assert!(
            closing.action.forward && (closing.action.left ^ closing.action.right),
            "past 8 m the guard steps in while it sidesteps"
        );

        let mut heavy =
            EnemyController::new(enemy_id, EnemyKind::HeavySweeper, [0.0; 3], 0.0, 0, false);
        heavy.last_hp = 100;
        heavy.enter(EnemyPhase::Recovery, 10, 34);
        let shuffle = heavy.intent(&state, &state.snapshot());
        assert!(shuffle.action.left ^ shuffle.action.right);

        let mut seated = EnemyController::new(enemy_id, EnemyKind::Clerk, [0.0; 3], 0.0, 0, true);
        seated.enter(EnemyPhase::Recovery, 10, 20);
        let chair = seated.intent(&state, &state.snapshot());
        assert!(!chair.action.left && !chair.action.right && !chair.action.forward);

        let mut windup = EnemyController::new(enemy_id, EnemyKind::Clerk, [0.0; 3], 0.0, 0, false);
        // A committed raise does not acquire. The test has to hand it the target.
        windup.target = Some(player_id);
        windup.enter(EnemyPhase::Windup, 10, 12);
        let tell = windup.intent(&state, &state.snapshot());
        assert!(
            !tell.action.left && !tell.action.right && !tell.action.forward,
            "the raise stays planted"
        );
        assert_eq!(windup.phase, EnemyPhase::Windup);

        let mut stung = EnemyController::new(enemy_id, EnemyKind::Clerk, [0.0; 3], 0.0, 0, false);
        stung.enter(EnemyPhase::Hit, 10, 6);
        let pain = stung.intent(&state, &state.snapshot());
        assert!(!pain.action.left && !pain.action.right && !pain.action.forward);

        let mut turret = EnemyController::new(enemy_id, EnemyKind::Turret, [0.0; 3], 0.0, 0, false);
        turret.enter(EnemyPhase::Recovery, 10, 30);
        let planted = turret.intent(&state, &state.snapshot());
        assert!(!planted.action.left && !planted.action.right && !planted.action.forward);
    }

    #[test]
    fn every_kind_that_holds_a_token_waits_for_one_before_its_tell() {
        use crate::protocol::Role;

        let jammer_id = Uuid::from_u128(0x0b01);
        let player_id = Uuid::from_u128(0x0b02);
        let mut state = GameState::new();
        state.add_player(jammer_id, "Jammer".into(), Role::Agent);
        state.add_player(player_id, "Visitor".into(), Role::Human);
        let floor = state.players[0].y;
        for (id, x) in [(jammer_id, 0.0), (player_id, 6.0)] {
            let body = state.players.iter_mut().find(|p| p.id == id).unwrap();
            [body.x, body.y, body.z] = [x, floor, 0.0];
        }
        state.players[1].campaign = Some(CampaignActor::Participant {});
        state.players[0].campaign = Some(CampaignActor::Hostile {
            kind: EnemyKind::Jammer,
            phase: EnemyPhase::Idle,
            phase_started: 0,
            phase_ends: 0,
            seated: false,
            mast_broken: false,
            control: crate::protocol::ControlDomain::Union,
        });
        state.spawn_shields.clear();
        state.tick = 40;
        let snapshot = state.snapshot();

        // Two raised guns already hold both tokens on the participant.
        let mut tokens = AttackTokens::limited(RANGED_ATTACK_TOKENS);
        tokens.take(player_id, 0);
        tokens.take(player_id, 0);
        let mut jammer =
            EnemyController::new(jammer_id, EnemyKind::Jammer, [0.0; 3], 0.0, 0, false);
        jammer.last_hp = state.players[0].hp;
        jammer.paced_intent(&state, &snapshot, &tokens);
        assert_ne!(
            jammer.phase,
            EnemyPhase::Windup,
            "a jammer pulse is a third attack and waits like a third gun"
        );
        assert_eq!(jammer.holds_token(), None);

        // The guns lower; the pulse may begin and then holds a token itself.
        tokens.begin_tick();
        jammer.paced_intent(&state, &snapshot, &tokens);
        assert_eq!(jammer.phase, EnemyPhase::Windup);
        assert_eq!(jammer.holds_token(), Some(player_id));

        // Melee leaps and charges are not paced and never hold one.
        for kind in [EnemyKind::Crawler, EnemyKind::Enforcer] {
            let mut other = EnemyController::new(jammer_id, kind, [0.0; 3], 0.0, 0, false);
            other.target = Some(player_id);
            other.enter(EnemyPhase::Windup, 40, 20);
            assert_eq!(other.holds_token(), None, "{kind:?}");
        }
        for kind in [
            EnemyKind::Clerk,
            EnemyKind::Sweeper,
            EnemyKind::HeavySweeper,
            EnemyKind::Turret,
            EnemyKind::Notary,
            EnemyKind::Auditor,
            EnemyKind::RangedSweeper,
            EnemyKind::Redactor,
            EnemyKind::Jammer,
            EnemyKind::Assessor,
            EnemyKind::Paver,
            EnemyKind::Surveyor,
        ] {
            let mut other = EnemyController::new(jammer_id, kind, [0.0; 3], 0.0, 0, false);
            other.target = Some(player_id);
            other.enter(EnemyPhase::Windup, 40, 20);
            assert_eq!(other.holds_token(), Some(player_id), "{kind:?}");
        }
    }

    /// Two Clerks and a Jammer wake on one participant. Lit optics on screen
    /// are the attacks coming: never more than two at once, and every guard
    /// still gets its turn.
    #[test]
    fn a_mixed_room_never_lights_a_third_tell() {
        use crate::protocol::Role;

        let mut state = GameState::new();
        let player_id = Uuid::from_u128(0x0c10);
        state.add_player(player_id, "Visitor".into(), Role::Human);
        let room = [
            (Uuid::from_u128(0x0c00), EnemyKind::Clerk, -2.0_f32),
            (Uuid::from_u128(0x0c01), EnemyKind::Clerk, 2.0),
            (Uuid::from_u128(0x0c02), EnemyKind::Jammer, 0.0),
        ];
        for (id, kind, _) in room {
            state.add_player(id, format!("{kind:?}"), Role::Agent);
        }
        let floor = state.players[0].y;
        for player in state.players.iter_mut() {
            player.y = floor;
            if player.id == player_id {
                [player.x, player.z] = [6.0, 0.0];
                player.campaign = Some(CampaignActor::Participant {});
            } else {
                let (_, kind, z) = room.iter().find(|(id, _, _)| *id == player.id).unwrap();
                [player.x, player.z] = [0.0, *z];
                player.campaign = Some(CampaignActor::Hostile {
                    kind: *kind,
                    phase: EnemyPhase::Idle,
                    phase_started: 0,
                    phase_ends: 0,
                    seated: false,
                    mast_broken: false,
                    control: crate::protocol::ControlDomain::Union,
                });
            }
        }
        state.spawn_shields.clear();
        let mut controllers: Vec<EnemyController> = room
            .iter()
            .map(|(id, kind, z)| {
                let mut guard = EnemyController::new(*id, *kind, [0.0, 0.0, *z], 0.0, 0, false);
                guard.last_hp = state.players.iter().find(|p| p.id == *id).unwrap().hp;
                guard
            })
            .collect();
        let mut tokens = AttackTokens::limited(RANGED_ATTACK_TOKENS);
        let mut most = 0;
        let mut tells = [0_u32; 3];
        for tick in 10..410 {
            state.tick = tick;
            let snapshot = state.snapshot();
            tokens.begin_tick();
            for guard in &controllers {
                if let Some(target) = guard.holds_token() {
                    tokens.take(target, guard.phase_started());
                }
            }
            for (index, guard) in controllers.iter_mut().enumerate() {
                let before = guard.holds_token();
                let was = guard.phase;
                guard.paced_intent(&state, &snapshot, &tokens);
                tokens.settle(before, guard.holds_token(), tick);
                if guard.phase == EnemyPhase::Windup && was != EnemyPhase::Windup {
                    tells[index] += 1;
                }
            }
            let lit = controllers
                .iter()
                .filter(|guard| matches!(guard.phase, EnemyPhase::Windup | EnemyPhase::Firing))
                .count();
            most = most.max(lit);
        }
        eprintln!("mixed room: most lit at once {most}, tells per guard {tells:?}");
        assert!(most <= RANGED_ATTACK_TOKENS, "a third tell lit: {most}");
        assert!(tells.iter().all(|count| *count > 0), "{tells:?}");
    }

    #[test]
    fn a_waking_room_holds_two_tells_at_a_time_and_every_guard_still_fires() {
        use crate::protocol::Role;

        let mut state = GameState::new();
        let player_id = Uuid::from_u128(0x0a10);
        state.add_player(player_id, "Visitor".into(), Role::Human);
        let mut guards = Vec::new();
        for (index, z) in [-2.0_f32, 0.0, 2.0].into_iter().enumerate() {
            let id = Uuid::from_u128(0x0a00 + index as u128);
            state.add_player(id, format!("Clerk {index}"), Role::Agent);
            guards.push((id, z));
        }
        let floor = state.players[0].y;
        for player in state.players.iter_mut() {
            player.y = floor;
            if player.id == player_id {
                player.x = 6.0;
                player.z = 0.0;
                player.campaign = Some(CampaignActor::Participant {});
            } else {
                let z = guards.iter().find(|(id, _)| *id == player.id).unwrap().1;
                player.x = 0.0;
                player.z = z;
                player.campaign = Some(CampaignActor::Hostile {
                    kind: EnemyKind::Clerk,
                    phase: EnemyPhase::Idle,
                    phase_started: 0,
                    phase_ends: 0,
                    seated: false,
                    mast_broken: false,
                    control: crate::protocol::ControlDomain::Union,
                });
            }
        }
        state.spawn_shields.clear();
        // One room run with or without pacing: tells per guard, shots, the
        // most shots in any one second, the most attacks at once and the
        // closest two overlapping tell starts.
        let mut run = |limit: Option<usize>| {
            let mut controllers: Vec<EnemyController> = guards
                .iter()
                .map(|(id, z)| {
                    let mut guard =
                        EnemyController::new(*id, EnemyKind::Clerk, [0.0, 0.0, *z], 0.0, 0, false);
                    guard.last_hp = state.players.iter().find(|p| p.id == *id).unwrap().hp;
                    guard
                })
                .collect();
            let mut tells = [0_u32; 3];
            let mut shot_ticks = Vec::new();
            let mut most = 0;
            let mut closest_overlap = u64::MAX;
            let mut last_start: Option<u64> = None;
            let mut tokens = limit.map_or_else(AttackTokens::unlimited, AttackTokens::limited);
            for tick in 10..410 {
                state.tick = tick;
                let snapshot = state.snapshot();
                tokens.begin_tick();
                for guard in &controllers {
                    if let Some(target) = guard.holds_token() {
                        tokens.take(target, guard.phase_started());
                    }
                }
                for (index, guard) in controllers.iter_mut().enumerate() {
                    let before = guard.holds_token();
                    let was = guard.phase;
                    let attacking_before = before.is_some();
                    let intent = guard.paced_intent(&state, &snapshot, &tokens);
                    let others = tokens.held(player_id) - usize::from(attacking_before);
                    tokens.settle(before, guard.holds_token(), tick);
                    if guard.phase == EnemyPhase::Windup && was != EnemyPhase::Windup {
                        tells[index] += 1;
                        if others > 0 {
                            if let Some(start) = last_start {
                                closest_overlap = closest_overlap.min(tick - start);
                            }
                        }
                        last_start = Some(tick);
                    }
                    if intent.action.fire {
                        shot_ticks.push(tick);
                    } else if !matches!(guard.phase, EnemyPhase::Windup | EnemyPhase::Firing) {
                        assert!(!intent.action.fire, "only a committed burst fires");
                    }
                }
                most = most.max(tokens.held(player_id));
            }
            let peak = shot_ticks
                .iter()
                .map(|start| {
                    shot_ticks
                        .iter()
                        .filter(|t| (*start..start + 20).contains(*t))
                        .count()
                })
                .max()
                .unwrap_or(0);
            (tells, shot_ticks.len(), peak, most, closest_overlap)
        };
        let (tells, shots, peak, most, closest) = run(Some(RANGED_ATTACK_TOKENS));
        let (_, open_shots, open_peak, open_most, open_closest) = run(None);
        assert_eq!(open_most, 3, "unpaced, the whole room raises at once");
        assert_eq!(open_closest, 0, "unpaced, tells start on the same tick");
        assert_eq!(most, RANGED_ATTACK_TOKENS, "the room uses both tokens");
        assert!(
            closest >= ATTACK_STAGGER_TICKS,
            "overlapping tells {closest} ticks apart"
        );
        assert!(
            tells.iter().all(|count| *count >= 2),
            "every guard still gets turns: {tells:?}"
        );
        assert!(
            peak < open_peak,
            "the worst second is softer: {peak} vs {open_peak}"
        );
        assert!(
            shots <= open_shots,
            "pacing never adds fire: {shots} vs {open_shots}"
        );
        eprintln!("room shots paced {shots} peak {peak}; unpaced {open_shots} peak {open_peak}");
    }

    #[test]
    fn lost_guard_walks_back_to_its_post_once_then_waits() {
        use crate::maps::AuthoredSource;
        use crate::protocol::MissionId;

        let mut state = GameState::with_authored_map(
            AuthoredSource::Mission(MissionId::ScheduledService)
                .load()
                .unwrap(),
        );
        // The Scheduled Service straggler: a train Clerk that chased the
        // participant south and lost sight stood idle by the siding while
        // the party waited at the locomotive for the group to clear.
        let placement = state
            .map
            .encounters()
            .iter()
            .flat_map(|group| group.enemies.iter())
            .find(|placement| placement.id == "train_clerk_a")
            .unwrap()
            .clone();
        let enemy_id = state.spawn_campaign_enemy(&placement);
        let mut guard = EnemyController::new(
            enemy_id,
            placement.kind,
            placement.feet,
            placement.yaw,
            state.tick,
            false,
        );
        let stray = [-11.0, 0.0, 16.7];
        let move_body = |state: &mut GameState, x: f32, z: f32| {
            let body = state.players.iter_mut().find(|p| p.id == enemy_id).unwrap();
            [body.x, body.y, body.z] = [x, PLAYER_FLOOR_Y, z];
        };
        move_body(&mut state, stray[0], stray[2]);
        guard.search_until = 0;
        state.tick = 700;
        let unalarmed = guard.intent(&state, &state.snapshot());
        assert!(
            unalarmed.goal.is_none() && guard.phase == EnemyPhase::Idle,
            "a guard that was never alarmed or chasing stays put"
        );

        // An alarm search that ends far away keeps the authored dispatch
        // while other guards of the group still stand.
        guard.alarm([10.1, 0.0, 24.5], 700);
        guard.search_until = 0;
        state.tick = 700;
        assert!(guard.intent(&state, &state.snapshot()).goal.is_none());

        // As the group's last guard it is given a route home.
        guard.last_standing = true;
        state.tick = 701;
        let walk = guard.intent(&state, &state.snapshot());
        let goal = walk.goal.expect("the stray guard is given a route home");
        assert_eq!(goal.feet, placement.feet, "home is the authored post");
        assert!(!goal.combat && walk.action.forward && !walk.action.fire);
        assert_eq!(guard.phase, EnemyPhase::Moving);

        // Arriving at the post settles the guard.
        move_body(&mut state, placement.feet[0] + 0.3, placement.feet[2]);
        state.tick = 702;
        let settled = guard.intent(&state, &state.snapshot());
        assert!(settled.goal.is_none() && !settled.action.forward);
        assert_eq!(guard.phase, EnemyPhase::Idle);

        // A blocked walk home gives up after its bound instead of retrying,
        // and an ordinary chase that ends far away also walks home once.
        move_body(&mut state, stray[0], stray[2]);
        guard.search_until = 0;
        state.tick = 2000;
        let stuck = guard.intent(&state, &state.snapshot());
        assert!(stuck.goal.is_none() && guard.phase == EnemyPhase::Idle);
        guard.chased = true;
        state.tick = 2001;
        assert!(guard.intent(&state, &state.snapshot()).goal.is_some());

        // A short chase that ends near the post stays where it ended.
        move_body(&mut state, placement.feet[0] + 4.0, placement.feet[2]);
        guard.chased = true;
        guard.search_until = 0;
        state.tick = 2002;
        assert!(guard.intent(&state, &state.snapshot()).goal.is_none());
    }

    #[test]
    fn seated_clerk_stands_on_alarm_or_hit() {
        let seated = || EnemyController::new(Uuid::nil(), EnemyKind::Clerk, [0.0; 3], 0.0, 0, true);
        let mut alarmed = seated();
        assert!(matches!(
            alarmed.identity(),
            CampaignActor::Hostile { seated: true, .. }
        ));
        alarmed.alarm([1.0, 0.0, 0.0], 1);
        assert!(matches!(
            alarmed.identity(),
            CampaignActor::Hostile { seated: false, .. }
        ));

        let mut struck = seated();
        struck.hit(1, false);
        assert!(matches!(
            struck.identity(),
            CampaignActor::Hostile { seated: false, .. }
        ));
    }

    fn open_mission(difficulty: CampaignDifficulty) -> GameState {
        use crate::maps::AuthoredMap;

        let json = serde_json::json!({
            "version":1,"map_id":1001,"name":"Difficulty fixture","half_extent":8,"ground":"concrete",
            "equipment":"discovery",
            "solids":[
                {"id":"ceiling","min":[-8,3,-8],"max":[8,4,8],"surface":"enamel"},
                {"id":"west","min":[-8,0,0],"max":[-2,3,1],"surface":"enamel"},
                {"id":"east","min":[2,0,0],"max":[8,3,1],"surface":"enamel"},
                {"id":"gate","min":[-2,0,0],"max":[2,3,1],"surface":"lift_panel"},
                {"id":"desk","min":[-4,0,-3],"max":[-2,1.2,-2],"surface":"service_steel"},
                {"id":"exit","min":[2,0,4],"max":[4,1.2,5],"surface":"service_steel"}
            ],
            "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":0}],
            "landmarks":[{"id":"destination","feet":[0,0,3]}],
            "mission":{
                "id":"recall_notice",
                "gate":{"solid":"gate","lift":3},
                "boarding":{"min":[-6,0,1.5],"max":[6,0.5,7]},
                "record":{"panel":{"solid":"desk","face":"up","center":[0,0],"size":[1.8,0.8],"kind":"terminal"},"approach":[-3,0,-4]},
                "departure":{"panel":{"solid":"exit","face":"up","center":[0,0],"size":[1.8,0.8],"kind":"lift_control"},"approach":[3,0,3]}
            }
        });
        let map = AuthoredMap::read(serde_json::to_vec(&json).unwrap().as_slice()).unwrap();
        let mut state = GameState::with_authored_map(map);
        state.set_campaign_difficulty(difficulty).unwrap();
        state
    }

    fn place(
        state: &mut GameState,
        kind: EnemyKind,
        enemy_x: f32,
        player_x: f32,
        player_z: f32,
    ) -> (EnemyController, Uuid) {
        use crate::protocol::{MissionId, MissionReady, Role};

        let enemy_id = Uuid::from_u128(0x0d01);
        let player_id = Uuid::from_u128(0x0d02);
        state.add_player(player_id, "Visitor".into(), Role::Human);
        assert!(state.acknowledge_mission(
            player_id,
            MissionReady {
                id: MissionId::RecallNotice,
                attempt: 1,
            },
        ));
        state.add_player(enemy_id, "Guard".into(), Role::Agent);
        let campaign = CampaignActor::Hostile {
            kind,
            phase: EnemyPhase::Idle,
            phase_started: 0,
            phase_ends: 0,
            seated: false,
            mast_broken: false,
            control: Default::default(),
        };
        for (id, x, z, actor) in [
            (player_id, player_x, player_z, CampaignActor::Participant {}),
            (enemy_id, enemy_x, -6.0, campaign),
        ] {
            let body = state.players.iter_mut().find(|p| p.id == id).unwrap();
            body.x = x;
            body.z = z;
            body.y = PLAYER_FLOOR_Y;
            body.hp = 100;
            body.campaign = Some(actor);
        }
        let mut guard = EnemyController::new(enemy_id, kind, [enemy_x, 0.0, -6.0], 0.0, 0, false);
        guard.last_hp = 100;
        (guard, player_id)
    }

    #[test]
    fn difficulty_pursuit_memory_is_40_100_160_from_the_last_seen_feet() {
        use crate::protocol::Role;

        for (difficulty, memory) in [
            (CampaignDifficulty::Assisted, 40),
            (CampaignDifficulty::Standard, 100),
            (CampaignDifficulty::Severe, 160),
        ] {
            assert_eq!(pursuit_memory(difficulty), memory);
            let mut alarm =
                EnemyController::new(Uuid::nil(), EnemyKind::Sweeper, [0.0; 3], 0.0, 0, false);
            alarm.alarm([8.0, 1.0, 2.0], 15);
            assert_eq!(alarm.search_until, 615, "alarm dispatch stays 600 ticks");
            assert_eq!(alarm.last_known, [8.0, 1.0, 2.0]);

            for kind in [EnemyKind::Clerk, EnemyKind::Crawler, EnemyKind::Jammer] {
                let mut state = open_mission(difficulty);
                let (mut guard, _) = place(&mut state, kind, 0.0, 4.0, -6.0);
                state.tick = 0;
                guard.intent(&state, &state.snapshot());
                assert_eq!(guard.search_until, 1 + memory, "{difficulty:?} {kind:?}");
                assert_eq!(guard.last_known, [4.0, 0.0, -6.0]);
            }

            let mut state = open_mission(difficulty);
            let (mut guard, player_id) = place(&mut state, EnemyKind::Clerk, 0.0, 0.0, -4.0);
            state.tick = 0;
            guard.intent(&state, &state.snapshot());
            let seen = guard.last_known;
            let until = guard.search_until;
            assert_eq!(seen, [0.0, 0.0, -4.0]);
            let hidden = state
                .players
                .iter_mut()
                .find(|p| p.id == player_id)
                .unwrap();
            hidden.z = 2.0;
            state.tick = 30;
            guard.intent(&state, &state.snapshot());
            assert_eq!(
                guard.last_known, seen,
                "pursuit keeps the last seen feet, not the body behind the gate"
            );
            assert_eq!(guard.search_until, until);
        }

        let mut arcade = GameState::new();
        let enemy_id = Uuid::from_u128(0x0d11);
        let player_id = Uuid::from_u128(0x0d12);
        arcade.add_player(enemy_id, "Clerk".into(), Role::Agent);
        arcade.add_player(player_id, "Runner".into(), Role::Human);
        let floor = arcade.players.iter().find(|p| p.id == enemy_id).unwrap().y;
        for (id, x, actor) in [
            (
                enemy_id,
                0.0,
                CampaignActor::Hostile {
                    kind: EnemyKind::Clerk,
                    phase: EnemyPhase::Idle,
                    phase_started: 0,
                    phase_ends: 0,
                    seated: false,
                    mast_broken: false,
                    control: Default::default(),
                },
            ),
            (player_id, 4.0, CampaignActor::Participant {}),
        ] {
            let body = arcade.players.iter_mut().find(|p| p.id == id).unwrap();
            body.x = x;
            body.z = 0.0;
            body.y = floor;
            body.campaign = Some(actor);
        }
        arcade.tick = 7;
        let mut guard = EnemyController::new(enemy_id, EnemyKind::Clerk, [0.0; 3], 0.0, 0, false);
        guard.last_hp = 100;
        guard.intent(&arcade, &arcade.snapshot());
        assert_eq!(
            guard.search_until, 108,
            "a session without campaign difficulty keeps the Standard 100"
        );
    }

    #[test]
    fn difficulty_assisted_recovery_holds_still_and_standard_still_sidesteps() {
        for (difficulty, distance, sidestep, step_in) in [
            (CampaignDifficulty::Assisted, 4.0, false, false),
            (CampaignDifficulty::Assisted, 6.0, false, false),
            (CampaignDifficulty::Assisted, 12.0, false, false),
            (CampaignDifficulty::Standard, 4.0, true, false),
            (CampaignDifficulty::Standard, 6.0, true, false),
            (CampaignDifficulty::Standard, 12.0, true, true),
            (CampaignDifficulty::Severe, 4.0, true, false),
            (CampaignDifficulty::Severe, 6.0, true, true),
            (CampaignDifficulty::Severe, 12.0, true, true),
        ] {
            let enemy_x = if distance > 8.0 { -6.0 } else { 0.0 };
            let mut state = open_mission(difficulty);
            let (mut guard, player_id) = place(
                &mut state,
                EnemyKind::Clerk,
                enemy_x,
                enemy_x + distance,
                -6.0,
            );
            guard.enter(EnemyPhase::Recovery, 10, 20);
            state.tick = 10;
            let intent = guard.intent(&state, &state.snapshot());
            assert_eq!(
                intent.action.left ^ intent.action.right,
                sidestep,
                "{difficulty:?} at {distance} m"
            );
            assert_eq!(
                intent.action.forward, step_in,
                "{difficulty:?} at {distance} m"
            );
            assert!(!intent.action.fire);
            if !sidestep {
                assert!(!intent.action.left && !intent.action.right && !intent.action.forward);
            }

            let mut planted = EnemyController::new(
                guard.id,
                EnemyKind::Clerk,
                [enemy_x, 0.0, -6.0],
                0.0,
                0,
                false,
            );
            planted.last_hp = 100;
            planted.target = Some(player_id);
            planted.enter(EnemyPhase::Windup, 10, 12);
            let tell = planted.intent(&state, &state.snapshot());
            assert!(
                !tell.action.left && !tell.action.right && !tell.action.forward,
                "{difficulty:?} windup stays planted"
            );
            assert_eq!(planted.phase, EnemyPhase::Windup);
        }

        let mut state = open_mission(CampaignDifficulty::Assisted);
        let (mut heavy, _) = place(&mut state, EnemyKind::HeavySweeper, 0.0, 6.0, -6.0);
        heavy.enter(EnemyPhase::Recovery, 10, 34);
        state.tick = 10;
        let held = heavy.intent(&state, &state.snapshot());
        assert!(!held.action.left && !held.action.right && !held.action.forward);

        let mut state = open_mission(CampaignDifficulty::Standard);
        let (mut heavy, _) = place(&mut state, EnemyKind::HeavySweeper, 0.0, 6.0, -6.0);
        heavy.enter(EnemyPhase::Recovery, 10, 34);
        state.tick = 10;
        let shuffle = heavy.intent(&state, &state.snapshot());
        assert!(shuffle.action.left ^ shuffle.action.right);
        assert!(!shuffle.action.forward);
    }

    #[test]
    fn locational_hit_reactions_limp_legs_rock_heads_and_stagger_optics() {
        let mut state = open_mission(CampaignDifficulty::Standard);
        let (mut rusher, _) = place(&mut state, EnemyKind::Redactor, 0.0, 8.0, -6.0);
        assert!(!rusher.limping(10));
        rusher.hit(10, false);
        rusher.apply_hit_zone(crate::protocol::HitZone::Legs, 10);
        assert!(rusher.limping(10));
        assert!(rusher.limping(10 + LIMP_TICKS - 1));
        assert!(!rusher.limping(10 + LIMP_TICKS));

        // An armored heavy shrugs off a 26-damage torso hit, but staggers on a
        // 26-damage precision optic/weak-spot hit.
        let mut heavy_state = open_mission(CampaignDifficulty::Standard);
        let (mut heavy, _) = place(&mut heavy_state, EnemyKind::HeavySweeper, 0.0, 8.0, -6.0);
        heavy.enter(EnemyPhase::Moving, 10, 0);
        heavy_state.tick = 10;
        let heavy_player = heavy_state
            .players
            .iter_mut()
            .find(|p| p.id == heavy.id)
            .unwrap();
        heavy_player.hp = heavy.last_hp - 26;
        heavy.apply_hit_zone(crate::protocol::HitZone::Weak, 10);
        let _ = heavy.intent(&heavy_state, &heavy_state.snapshot());
        assert_eq!(
            heavy.phase,
            EnemyPhase::Hit,
            "optic/weak-spot hit lowers armored stagger threshold to {OPTIC_STAGGER_DAMAGE}"
        );
    }

    #[test]
    fn morale_break_makes_union_clerks_retreat_and_leaves_machines_unaffected() {
        let mut state = open_mission(CampaignDifficulty::Standard);
        let (mut clerk, _) = place(&mut state, EnemyKind::Clerk, 0.0, 8.0, -6.0);
        clerk.enter(EnemyPhase::Moving, 10, 0);
        clerk.morale_broken = true;
        state.tick = 10;
        let retreat = clerk.intent(&state, &state.snapshot());
        assert!(
            retreat.action.back,
            "panicking Union Clerk backpedals from close contact"
        );
        assert!(!retreat.action.fire);

        // Absorbed / Restoration machines never break morale.
        let mut machine_state = open_mission(CampaignDifficulty::Standard);
        let (mut absorbed, _) = place(&mut machine_state, EnemyKind::Clerk, 0.0, 8.0, -6.0);
        absorbed = absorbed.with_control(crate::protocol::ControlDomain::Absorbed);
        absorbed.enter(EnemyPhase::Moving, 10, 0);
        absorbed.morale_broken = true;
        machine_state.tick = 10;
        let steady = absorbed.intent(&machine_state, &machine_state.snapshot());
        assert!(
            !steady.action.back,
            "absorbed units keep advancing instead of panicking"
        );
    }

    #[test]
    fn aware_guard_scatters_from_live_hostile_grenade_in_view() {
        let mut state = open_mission(CampaignDifficulty::Standard);
        let (mut clerk, player_id) = place(&mut state, EnemyKind::Clerk, 0.0, 12.0, -6.0);
        clerk.enter(EnemyPhase::Moving, 10, 0);
        state.tick = 10;
        let mut snap = state.snapshot();
        snap.grenades.push(crate::protocol::GrenadeState {
            id: 1,
            owner_id: player_id,
            position: [1.5, 0.2, -6.0],
            fuse_ticks: 20,
            bounce_count: 1,
        });
        let flee = clerk.intent(&state, &snap);
        let goal = flee
            .goal
            .expect("guard should route away from a live hostile grenade");
        assert!(
            goal.feet[0] < -1.0,
            "guard escapes opposite the grenade at x=1.5, got {:?}",
            goal.feet
        );
        assert!(!goal.combat);
    }
}
