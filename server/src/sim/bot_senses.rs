//! Bounded observations for ordinary arcade opponents. Hidden poses never aim.
//!
//! Every arcade mode's rule bots see through the same gates: a 120 degree
//! view cone, a sight range, authoritative cover and vehicle hulls, a 200 to
//! 400 ms reaction to a new sighting, bounded aim error and a turn limit. A
//! hit reveals where the shot came from, never where the shooter went, and
//! kicks the victim's aim for a few ticks. Pads are seen the same way and
//! remembered with their published clocks (`pads.rs`).

use super::bot_skill::{BotSkill, SkillProfile};
use super::{fighter_chest, fighter_eye, BotBehavior, BotController, BotIntent, GameState, Player};
use crate::navigation::NavigationGoal;
use crate::protocol::{Action, EquipmentPolicy, GameMode, WeaponType};
use crate::roster::{Habits, PadHabit};
use std::f32::consts::{FRAC_PI_3, PI, TAU};
use uuid::Uuid;

pub(crate) mod guard;
pub(crate) mod hunt;
mod pads;

const OBSERVE_EVERY: u64 = 2;
const MEMORY_TICKS: u64 = 40;
/// The default rung's numbers (`bot_skill.rs`), which every test without
/// a rung reads.
#[cfg(test)]
const SIGHT_RANGE: f32 = 64.0;
#[cfg(test)]
const AIM_ERROR: f32 = 0.055;
#[cfg(test)]
const TURN_PER_TICK: f32 = 0.1;
/// A hit is a clue to where the shooter stood for this long.
const HURT_MEMORY: u64 = 40;
/// Taking damage spoils the victim's aim for this long.
const FLINCH_TICKS: u64 = 6;
/// A bot leaves for a pad that is not back yet only when it would otherwise
/// arrive no more than this early.
const APPOINTMENT_SLACK: u64 = 40;
/// Extra ticks of slack for the pad a bot is already walking to.
const HEADING_SLACK: u64 = 20 * 6;
/// A pad errand is kept this long once set off on, unless the bot sees
/// somebody, hears a clue, or no longer needs or expects the pad. Choosing
/// afresh every tick between a pad and a patrol whose costs crossed sent
/// bots back and forth along one corridor for minutes.
const ERRAND_TICKS: u64 = 20 * 6;
/// The pad a bot is already walking to counts at this share of its cost.
const HEADING_KEEP: f32 = 0.8;
/// Below this a bot breaks off a search for health it knows about.
const HURT_HP: i32 = 50;
/// A habit pad breaks off a search only this close, in metres.
const HABIT_REACH: f32 = 20.0;
/// The fighter a bot owes is chosen over nearer ones as if this share of
/// their distance away.
const GRUDGE_PULL: f32 = 0.5;
/// A timed power pad outranks a fight only past this distance, in metres.
const APPOINTMENT_FIGHT: f32 = 12.0;
/// Meters of walking one tick of waiting is worth when choosing a pad.
const WAIT_COST: f32 = crate::movement::TOP_SPEED / 20.0;
/// Closer than this a bot never fires the Rocket. The splash reaches four
/// metres, but in the arena a fighter takes 0.6 of its own, so a blast three
/// metres off costs the shooter a few points and the target the rocket's
/// whole weight. On Central Parking at six bots, rockets fired inside 6.5 m hurt
/// someone four times in five, for about 50 damage each: the best shots the
/// launcher has, and the range where a holder was dying with it holstered.
const ROCKET_SAFE: f32 = 3.0;
/// The Rocket's band: from a step outside the safe distance to where a
/// strafing body has walked out of the splash before the rocket arrives. A
/// holder keeps the launcher up anywhere in it, but fires only as close as
/// `ROCKET_SURE` (or from height, `ROCKET_FROM_ABOVE`).
const ROCKET_BAND: (f32, f32) = (3.5, 32.0);
/// The furthest a bot fires the Rocket at a body on its own floor. Measured
/// on Central Parking at six bots, a rocket fired from 20 to 32 m hurt nobody four
/// times in five; inside 16 m two in three found a body. Past this a holder
/// closes in with the launcher up instead of spending its rack.
const ROCKET_SURE: f32 = 16.0;
/// A body at least this far below the shooter's floor is splashed off the
/// ground it stands on: from height the rocket is worth a longer shot.
const ROCKET_FROM_ABOVE: f32 = 1.5;
/// How far that longer shot from height reaches.
const ROCKET_FROM_ABOVE_REACH: f32 = 24.0;
/// A dropped Rocket the bot has seen this close, while it holds none,
/// outranks a fight across the lot the way a timed power pad does.
const ROCKET_DROP_REACH: f32 = 15.0;
/// A gun the sole free-for-all leader already owns, for a bot that is
/// behind. Above every habit discount and above a plain pad, so a different
/// gun at the same distance is the walk. The leader's gun remains when it
/// is the only one close enough to matter.
const LEADER_OWNED_WEIGHT: f32 = 2.0;
/// The furthest a bot leads a rocket, in metres.
const ROCKET_MAX_LEAD: f32 = 4.0;
/// Height above the feet a bot aims the Rocket at: the shins. High error
/// still strikes the body; low error strikes the floor beside it.
const ROCKET_AIM_HEIGHT: f32 = 0.4;
/// The distance a bot readies its gun for between fights: the lot's
/// typical first sighting.
const READY_DISTANCE: f32 = 15.0;
/// Guns a bot may hold, in its fallback order when the hand runs dry.
const GUNS: [WeaponType; 8] = [
    WeaponType::Flechette,
    WeaponType::Repeater,
    WeaponType::Rail,
    WeaponType::Sniper,
    WeaponType::Scatter,
    WeaponType::Rocket,
    WeaponType::Arc,
    WeaponType::Tack,
];

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    id: Uuid,
    feet: [f32; 3],
    chest: [f32; 3],
    /// The middle of the torso band for the stance the bot saw.
    centre: [f32; 3],
    /// The middle of the head band for the stance the bot saw.
    head: [f32; 3],
    /// Ground velocity in metres a second, from two sightings in a row. Zero
    /// on a first sighting: a lead is only what the bot actually watched.
    velocity: [f32; 2],
    seen_at: u64,
    ready_at: u64,
    visible: bool,
}

/// Where a damaging shot came from, at the moment it landed.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Hurt {
    from: Uuid,
    feet: [f32; 3],
    at: u64,
}

/// Where a bot is going for a pad.
#[derive(Debug, Clone, Copy)]
struct PadPlan {
    feet: [f32; 3],
    /// Already standing on it, early for the clock.
    waiting: bool,
    /// The power pad this callsign keeps time on, or a Rocket dropped close
    /// by while the bot holds none: worth leaving a long fight for.
    timed: bool,
    /// A gun for a bot that holds nothing better than the Pistol.
    arms: bool,
    /// Health or armour for a body that has been worn down.
    mend: bool,
}

/// How far an objective role may stray for a pad (`objective_pad`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Leash {
    /// Carrying the flag: only health, and only a step off the way home.
    Carrier,
    /// Beside the carrier: a step off its line.
    Escort,
    /// On the way to the enemy flag: a short detour.
    Runner,
    /// Holding its own stand: pads within reach of it.
    Defender([f32; 3]),
}

/// Metres a carrier or an escort may add to its route for a pad.
const OBJECTIVE_DETOUR_CLOSE: f32 = 6.0;
/// Metres a runner may add.
const OBJECTIVE_DETOUR_RUNNER: f32 = 14.0;
/// A defender takes pads this close to its stand.
const OBJECTIVE_DEFENDER_REACH: f32 = 24.0;
/// An objective bot wants health at or below this.
const OBJECTIVE_HEALTH_NEED: i32 = 70;
/// And armour below this.
const OBJECTIVE_ARMOR_NEED: i32 = 50;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BotSenses {
    target: Option<Observation>,
    observed_at: Option<u64>,
    hurt: Option<Hurt>,
    flinch_until: u64,
    pads: pads::PadMemory,
    hunt: hunt::Hunt,
    /// The pad this bot set off for last tick: kept to, so a walk toward a
    /// returning pad does not turn back halfway (see `pad_plan`).
    heading_for: Option<usize>,
    /// The pad errand this bot set off on and the tick it keeps it until:
    /// a bot that turns for a pad gets there unless something real changes
    /// (`kept_errand`).
    errand: Option<(usize, u64)>,
}

impl BotSenses {
    /// Horizontal distance to the fighter's currently visible sensed target,
    /// using the exact target observation available to the bot controller.
    pub(crate) fn visible_target_distance(&self, bot_x: f32, bot_z: f32) -> Option<f32> {
        let target = self.target.filter(|t| t.visible)?;
        Some((target.feet[0] - bot_x).hypot(target.feet[2] - bot_z))
    }
}

fn angle_difference(to: f32, from: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

// Stateless mixing leaves gameplay RNG alone and repeats from the seeded roster.
fn mix(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn salt(id: Uuid) -> u64 {
    let value = id.as_u128();
    value as u64 ^ (value >> 64) as u64
}

/// Aim error per axis for `bound` radians, smoothly swaying between 0.3 s
/// control points while preserving the full RMS variance across the window.
fn aim_error_within(id: Uuid, tick: u64, bound: f32) -> [f32; 2] {
    let bucket = tick / 6;
    let sample_at = |step: u64| {
        let sample = mix(salt(id) ^ step.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let unit = |value: u64| ((value & 0xffff) as f32 / 32767.5 - 1.0) * bound;
        [unit(sample), unit(sample >> 32)]
    };
    let a = sample_at(bucket);
    let b = sample_at(bucket.wrapping_add(1));
    let u = (tick % 6) as f32 / 6.0;
    let s = u * u * (3.0 - 2.0 * u);
    let norm = ((1.0 - s) * (1.0 - s) + s * s).sqrt();
    let blend = |x: f32, y: f32| ((x * (1.0 - s) + y * s) / norm).clamp(-bound, bound);
    [blend(a[0], b[0]), blend(a[1], b[1])]
}

#[cfg(test)]
fn aim_error(id: Uuid, tick: u64) -> [f32; 2] {
    aim_error_within(id, tick, AIM_ERROR)
}

/// Vertical aim error as a share of the rung's bound. A fighter's sight
/// rides at a body's height far more steadily than it tracks a strafe, so a
/// centre-mass aim strays into the head or the legs less often than it
/// strays wide.
pub(crate) const PITCH_SHARE: f32 = 0.5;

/// The part of a body a rung puts its sight on for one engagement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AimZone {
    /// The middle of the torso band (`combat::torso_centre`), the body's
    /// widest: a gun's cone strays from it into the head or the legs alike.
    CentreMass,
    /// The middle of the head band (`combat::head_centre`).
    Head,
}

/// Where a rung aims for this sighting. Drawn once per sighting (its
/// `sighting` stamp is the reaction tick), from the bot and the target
/// alone, at the rung's `head_aim` share; and only where the gun's cone keeps
/// most of its shot on the head band from this eye (`combat::weak_point_fits`).
/// A wide cone far off keeps centre mass, where most pellets still land.
pub(crate) fn aim_zone(
    profile: &SkillProfile,
    bot: Uuid,
    target: Uuid,
    sighting: u64,
    eye: [f32; 3],
    head: [f32; 3],
    weapon: WeaponType,
) -> AimZone {
    let draw =
        mix(salt(bot) ^ salt(target).rotate_left(29) ^ sighting.wrapping_mul(0x9e37_79b9)) % 1000;
    let chooses = (draw as f32) < profile.head_aim * 1000.0;
    if chooses && crate::combat::weak_point_fits(eye, head, weapon.spread_radians()) {
        AimZone::Head
    } else {
        AimZone::CentreMass
    }
}

/// The rung's reaction after the observation, plus the staggered
/// observation wait: 200 to 400 ms for a regular, never under 150 ms.
/// Rotates the target salt so mutual same-tick sightings draw independently (#625).
fn reaction_for(profile: &SkillProfile, bot: Uuid, target: Uuid, tick: u64) -> u64 {
    let draw = mix(salt(bot) ^ salt(target).rotate_left(29) ^ tick) % (profile.reaction_spread + 1);
    tick.saturating_add(
        profile
            .reaction_min
            .max(super::bot_skill::REACTION_FLOOR)
            .saturating_add(draw),
    )
}

/// The default rung's reaction: 200 to 400 ms after the observation.
fn reaction(bot: Uuid, target: Uuid, tick: u64) -> u64 {
    reaction_for(&BotSkill::Regular.profile(), bot, target, tick)
}

fn hostile(state: &GameState, bot: &Player, target: &Player) -> bool {
    target.id != bot.id
        && state.contact_eligible(target)
        && crate::protocol::hostile(bot.campaign, target.campaign)
        && !(bot.team.is_some() && bot.team == target.team)
}

fn visible(state: &GameState, bot: &Player, target: &Player, range: f32) -> bool {
    let dx = target.x - bot.x;
    let dz = target.z - bot.z;
    dx.hypot(dz) <= range
        && angle_difference(dz.atan2(dx), bot.yaw).abs() <= FRAC_PI_3
        && crate::combat::line_of_sight(
            fighter_eye(bot),
            fighter_chest(target),
            &state.current_arena().solids,
        )
        && state.vehicles.iter().all(|vehicle| {
            if vehicle.state.seat(bot.id).is_some() || vehicle.state.seat(target.id).is_some() {
                return true;
            }
            crate::combat::line_of_sight(
                fighter_eye(bot),
                fighter_chest(target),
                std::slice::from_ref(&crate::vehicles::hull(&vehicle.state)),
            )
        })
}

fn feet_of(player: &Player) -> [f32; 3] {
    [player.x, player.y - super::PLAYER_FLOOR_Y, player.z]
}

/// Whether `distance` sits in the band where `weapon` is the right gun.
pub(crate) fn in_effective_band(weapon: WeaponType, distance: f32) -> bool {
    in_band(weapon, distance)
}

fn in_band(weapon: WeaponType, distance: f32) -> bool {
    match weapon {
        WeaponType::Scatter => distance < 8.0,
        WeaponType::Rocket => (ROCKET_BAND.0..=ROCKET_BAND.1).contains(&distance),
        WeaponType::Rail => distance >= 12.0,
        WeaponType::Sniper => distance >= 30.0,
        WeaponType::Flechette => (5.0..=28.0).contains(&distance),
        WeaponType::Repeater => (5.0..=26.0).contains(&distance),
        WeaponType::Arc => (4.0..=18.0).contains(&distance),
        _ => false,
    }
}

/// Slightly wider band used for hysteresis so a fighter already holding a
/// good gun does not thrash right on a range edge and eat raise lockouts,
/// while still swapping promptly when a fight changes range band.
fn in_band_hysteresis(weapon: WeaponType, distance: f32) -> bool {
    match weapon {
        WeaponType::Scatter => distance < 9.5,
        WeaponType::Rocket => (ROCKET_BAND.0..=ROCKET_BAND.1 + 2.0).contains(&distance),
        WeaponType::Rail => distance >= 10.5,
        WeaponType::Sniper => distance >= 26.0,
        WeaponType::Flechette => (4.0..=29.5).contains(&distance),
        WeaponType::Repeater => (4.0..=27.5).contains(&distance),
        WeaponType::Arc => (3.5..=19.5).contains(&distance),
        _ => false,
    }
}

/// The gun a personality wants for a fight at `distance`, among the guns it
/// can actually fire. The callsign's favourite comes first inside its own
/// band. New finds join each lane: the Sniper takes the longest sightlines,
/// the Repeater the middle, and the Rocket every mid-range fight it can win
/// clear of its own splash: a launcher left holstered dies with its owner.
fn preferred_weapon(
    behavior: BotBehavior,
    habits: Habits,
    bot: &Player,
    distance: f32,
) -> WeaponType {
    preferred_weapon_inner(behavior, habits, bot, distance, false)
}

/// Between fights, also consider owned guns whose magazine is empty but that
/// have reserve ammo (`can_reload`), so restocked primaries are pulled out and
/// reloaded rather than leaving the fighter stuck on the Pistol.
fn ready_weapon(behavior: BotBehavior, habits: Habits, bot: &Player, distance: f32) -> WeaponType {
    preferred_weapon_inner(behavior, habits, bot, distance, true)
}

fn preferred_weapon_inner(
    behavior: BotBehavior,
    habits: Habits,
    bot: &Player,
    distance: f32,
    allow_reload: bool,
) -> WeaponType {
    use WeaponType::{Flechette, Repeater, Rocket, Scatter, Sniper, Tack};
    let rail = WeaponType::Rail;
    let order: &[WeaponType] = match behavior {
        BotBehavior::Compliance => return bot.weapon,
        _ if bot.golden => &[rail],
        // Past the Rifle's own band every personality reaches for the
        // Railgun it carries: the long lane is the Railgun's one job.
        BotBehavior::Aggressive | BotBehavior::Flanker
            if distance > Flechette.preferred_range().1 =>
        {
            &[rail, Sniper, Rocket, Flechette, Repeater]
        }
        BotBehavior::Aggressive if distance < 10.0 => &[Scatter, Rocket, Repeater, Flechette],
        BotBehavior::Aggressive => &[Rocket, Repeater, Flechette, rail],
        BotBehavior::Defensive if distance > 30.0 => &[Sniper, rail, Flechette],
        BotBehavior::Defensive if distance > 12.0 => &[rail, Sniper, Rocket, Flechette],
        BotBehavior::Defensive => &[Rocket, Flechette, Repeater, Scatter],
        BotBehavior::Flanker if distance < 7.0 => &[Scatter, Flechette, Repeater],
        BotBehavior::Flanker => &[Rocket, Flechette, Repeater, rail],
        BotBehavior::Balanced if distance > 32.0 => &[Sniper, rail, Flechette],
        BotBehavior::Balanced if distance > rail.preferred_range().0 => {
            &[rail, Sniper, Rocket, Flechette]
        }
        BotBehavior::Balanced if distance < 6.0 => &[Scatter, Flechette],
        BotBehavior::Balanced => &[Rocket, Flechette, Repeater],
    };
    let ready = |weapon: &WeaponType| {
        bot.inventory.usable(*weapon) || (allow_reload && bot.inventory.can_reload(*weapon))
    };
    let fits = |weapon: &WeaponType| {
        ready(weapon)
            && (*weapon != Rocket || in_band(Rocket, distance))
            && *weapon != Tack
            && distance < weapon.range_units() * 0.95
    };
    let in_reach = |weapon: &WeaponType| {
        ready(weapon)
            && (*weapon != Rocket || distance >= ROCKET_BAND.0)
            && distance < weapon.range_units() * 0.95
    };
    // A free-for-all life owns only the Pistol and what it took from the
    // floor: past the lane's own picks it fights with the best gun it owns
    // that can actually reach the target, the Pistol last, and never brings
    // the Rocket inside its safe distance.
    Some(habits.favourite)
        .filter(|weapon| !bot.golden && in_band(*weapon, distance) && fits(weapon))
        .or_else(|| order.iter().copied().find(fits))
        .or_else(|| GUNS.into_iter().find(in_reach))
        .or_else(|| {
            GUNS.into_iter()
                .filter(|weapon| *weapon != Rocket || distance >= ROCKET_BAND.0)
                .find(ready)
        })
        .unwrap_or(bot.weapon)
}

/// Where a bot fires the Rocket, and whether it may.
#[derive(Debug, Clone, Copy)]
struct RocketAim {
    point: [f32; 3],
    /// The blast lands clear of the shooter's own splash.
    clear: bool,
}

/// Aim the Rocket at `observed`: at the shins of the body where the bot
/// expects it to be when the rocket arrives, led by the ground velocity it
/// watched. Aimed low, the splash off the floor at its feet catches a strafe
/// a body shot would miss, and a high error still strikes the body. A body
/// standing above the shooter's floor, or shins out of sight behind a kerb,
/// takes the led chest instead. Hold fire unless the impact and the first
/// metres of the flight are clear of the shooter's own splash.
fn rocket_aim(state: &GameState, bot: &Player, observed: &Observation, distance: f32) -> RocketAim {
    let flight = distance / super::rocket::SPEED;
    let mut lead = [observed.velocity[0] * flight, observed.velocity[1] * flight];
    let length = lead[0].hypot(lead[1]);
    if length > ROCKET_MAX_LEAD {
        lead = [
            lead[0] / length * ROCKET_MAX_LEAD,
            lead[1] / length * ROCKET_MAX_LEAD,
        ];
    }
    let eye = fighter_eye(bot);
    let solids = &state.current_arena().solids;
    let feet = [
        observed.feet[0] + lead[0],
        observed.feet[1] + ROCKET_AIM_HEIGHT,
        observed.feet[2] + lead[1],
    ];
    let floor = bot.y - super::PLAYER_FLOOR_Y;
    let splash =
        observed.feet[1] <= floor + 0.75 && crate::combat::line_of_sight(eye, feet, solids);
    let point = if splash {
        feet
    } else {
        [
            observed.chest[0] + lead[0],
            observed.chest[1],
            observed.chest[2] + lead[1],
        ]
    };
    let ray = [point[0] - eye[0], point[1] - eye[1], point[2] - eye[2]];
    let reach = (ray[0] * ray[0] + ray[1] * ray[1] + ray[2] * ray[2]).sqrt();
    let clear = distance >= ROCKET_SAFE
        && reach >= ROCKET_SAFE
        && crate::combat::line_of_sight(
            eye,
            [
                eye[0] + ray[0] / reach * ROCKET_SAFE,
                eye[1] + ray[1] / reach * ROCKET_SAFE,
                eye[2] + ray[2] / reach * ROCKET_SAFE,
            ],
            solids,
        );
    RocketAim { point, clear }
}

/// Whether a rocket at `observed`, `distance` away, is worth one of the four
/// in the rack: inside `ROCKET_SURE`, or from height at a body below, whose
/// floor catches the splash.
fn rocket_shot(bot: &Player, observed: &Observation, distance: f32) -> bool {
    let below = bot.y - super::PLAYER_FLOOR_Y - observed.feet[1];
    distance <= ROCKET_SURE || (below >= ROCKET_FROM_ABOVE && distance <= ROCKET_FROM_ABOVE_REACH)
}

/// The next gun when the one in hand is dry and cannot reload.
fn dry_swap(bot: &Player) -> Option<WeaponType> {
    if bot.inventory.usable(bot.weapon)
        || bot.inventory.reloading()
        || bot.inventory.can_reload(bot.weapon)
    {
        return None;
    }
    GUNS.into_iter()
        .find(|weapon| bot.inventory.usable(*weapon) || bot.inventory.can_reload(*weapon))
}

/// Whether `kind` is the pad these habits time (`roster::habits`): the
/// Plate (with ordinary armour on the way), the Railgun or Sniper, the
/// Scatter, the Rocket, or health.
fn habit(habits: Habits, kind: super::PickupKind) -> bool {
    use super::PickupKind;
    matches!(
        (habits.times, kind),
        (PadHabit::Plate, PickupKind::Armor | PickupKind::Plate)
            | (
                PadHabit::Rail,
                PickupKind::Weapon(WeaponType::Rail | WeaponType::Sniper)
            )
            | (PadHabit::Scatter, PickupKind::Weapon(WeaponType::Scatter))
            | (PadHabit::Rocket, PickupKind::Weapon(WeaponType::Rocket))
            | (PadHabit::Health, PickupKind::Health)
    )
}

/// A pad worth crossing the map for: the power pad a callsign times (not
/// the ordinary armour on the way to it), and the Custody Plate for anyone
/// already holding the gun they like: armed, the next thing worth having is
/// plate.
fn timed(habits: Habits, bot: &Player, kind: super::PickupKind) -> bool {
    let own = habit(habits, kind)
        && habits.times.map_wide()
        && kind.is_power()
        && kind != super::PickupKind::Armor;
    own || (kind == super::PickupKind::Plate && bot.inventory.usable(habits.favourite))
}

/// Cost of a pad or a seen drop. A gun the leader already owns sits above
/// every discount, including a plain pad.
fn pad_weight(timed: bool, habitual: bool, favourite: bool, power: bool, stacked: bool) -> f32 {
    if stacked {
        return LEADER_OWNED_WEIGHT;
    }
    if timed {
        0.3
    } else if habitual {
        0.5
    } else if favourite {
        0.6
    } else if power {
        0.8
    } else {
        1.0
    }
}

/// Guns the sole free-for-all leader already owns, when `bot` is strictly
/// behind on the Gulch or at Tripoint. Empty on every other map: the same
/// walk took a floor that already met the lead-change bar back under it.
/// Also empty when the scores are level, this bot leads, the mode is not
/// free-for-all, or the leader carries a full arsenal. The scoreboard is
/// public, and the body is the same sole leader the lead-change count names.
fn guns_the_leader_already_owns(state: &GameState, bot: &Player) -> [bool; WeaponType::ALL.len()] {
    let mut owned = [false; WeaponType::ALL.len()];
    if state.config.rules.mode() != GameMode::Ffa
        || (state.map != super::MapKind::ReclamationGulch
            && state.map != super::MapKind::TripointWorks)
    {
        return owned;
    }
    let mine = state.scores.get(&bot.id).copied().unwrap_or(0);
    let mut best: Option<(Uuid, u32)> = None;
    let mut level = false;
    for player in state.players.iter().filter(|player| !player.is_boss) {
        let score = state.scores.get(&player.id).copied().unwrap_or(0);
        match best {
            Some((_, top)) if score < top => {}
            Some((_, top)) if score == top => level = true,
            _ => {
                best = Some((player.id, score));
                level = false;
            }
        }
    }
    let Some((leader_id, _)) = best.filter(|(_, top)| !level && *top > mine) else {
        return owned;
    };
    let Some(leader) = state.players.iter().find(|player| player.id == leader_id) else {
        return owned;
    };
    if leader.inventory.policy() != EquipmentPolicy::Discovery {
        return owned;
    }
    for weapon in WeaponType::ALL {
        owned[weapon.index()] = leader.inventory.owns(weapon);
    }
    owned
}

impl BotSenses {
    /// A new body: no target, no hurt, no flinch. Pad memory survives.
    pub(super) fn forget_fighters(&mut self) {
        let pads = std::mem::take(&mut self.pads);
        let mut hunt = std::mem::take(&mut self.hunt);
        hunt.respawned();
        *self = Self {
            pads,
            hunt,
            ..Self::default()
        };
    }

    /// Ticks until this bot expects pad `index` to be claimable; zero when
    /// it believes the pad is up. Read from its own view, never a live timer.
    pub(super) fn pad_eta(&self, state: &GameState, bot: &Player, index: usize) -> Option<u64> {
        self.pads.eta(state, bot, index, state.tick)
    }

    /// The opponent in view at the latest observation, with the feet the
    /// bot saw: what a callout may name. Nothing older than one look.
    pub(super) fn sees_now(&self, tick: u64) -> Option<(Uuid, [f32; 3])> {
        self.target
            .filter(|target| target.visible && tick.saturating_sub(target.seen_at) < OBSERVE_EVERY)
            .map(|target| (target.id, target.feet))
    }

    /// A damaging hit from `from`, who stood at `feet` when it landed.
    pub(super) fn hurt_by(&mut self, from: Uuid, feet: [f32; 3], tick: u64) {
        self.hurt = Some(Hurt {
            from,
            feet,
            at: tick,
        });
        self.flinch_until = tick.saturating_add(FLINCH_TICKS);
    }

    fn observe(&self, state: &GameState, bot: &Player, profile: &SkillProfile) -> Self {
        if state.tick % OBSERVE_EVERY != salt(bot.id) % OBSERVE_EVERY
            || self.observed_at == Some(state.tick)
        {
            return self.clone();
        }
        let mut pads = self.pads.clone();
        if (state.tick / OBSERVE_EVERY) % (pads::LOOK_EVERY / OBSERVE_EVERY)
            == (salt(bot.id) >> 8) % (pads::LOOK_EVERY / OBSERVE_EVERY)
        {
            pads.look(state, bot);
        }
        let previous = self.target.filter(|target| {
            state.tick.saturating_sub(target.seen_at) <= MEMORY_TICKS
                && state
                    .players
                    .iter()
                    .any(|player| player.id == target.id && hostile(state, bot, player))
        });
        let hurt = self.hurt.filter(|hurt| {
            state.tick.saturating_sub(hurt.at) <= HURT_MEMORY
                && state
                    .players
                    .iter()
                    .any(|player| player.id == hurt.from && hostile(state, bot, player))
        });
        // Keep a visible opponent until cover breaks contact, EXCEPT when a
        // visible closer threat is actively shooting us or has closed inside
        // critical range (< 10 m and nearly half the previous distance).
        // Among new sightings the nearest wins, except the fighter this bot
        // owes (`grudge.rs`), who counts as much closer than they stand.
        let prev_visible = previous
            .and_then(|old| state.players.iter().find(|player| player.id == old.id))
            .filter(|target| visible(state, bot, target, profile.sight_range));
        let target = if let Some(prev) = prev_visible {
            let prev_dist = (prev.x - bot.x).hypot(prev.z - bot.z);
            let fresh_attacker = hurt
                .filter(|h| state.tick.saturating_sub(h.at) <= 12 && h.from != prev.id)
                .and_then(|h| state.players.iter().find(|p| p.id == h.from))
                .filter(|p| {
                    hostile(state, bot, p)
                        && visible(state, bot, p, profile.sight_range)
                        && (p.x - bot.x).hypot(p.z - bot.z) < prev_dist
                });
            let urgent_close = if fresh_attacker.is_some() {
                None
            } else {
                state
                    .players
                    .iter()
                    .filter(|p| {
                        p.id != prev.id
                            && hostile(state, bot, p)
                            && visible(state, bot, p, profile.sight_range)
                    })
                    .filter_map(|p| {
                        let d = (p.x - bot.x).hypot(p.z - bot.z);
                        (d < 10.0 && d < prev_dist * 0.55).then_some((d, p))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)))
                    .map(|(_, p)| p)
            };
            fresh_attacker.or(urgent_close).or(Some(prev))
        } else {
            let seen: Vec<&Player> = state
                .players
                .iter()
                .filter(|target| {
                    hostile(state, bot, target) && visible(state, bot, target, profile.sight_range)
                })
                .collect();
            // The book is read only when there is a choice to make.
            let owed = (seen.len() > 1)
                .then(|| state.grudge_of(&bot.name))
                .flatten();
            let reach = |target: &Player| {
                let distance = (target.x - bot.x).hypot(target.z - bot.z);
                if Some(target.id) == owed {
                    distance * GRUDGE_PULL
                } else {
                    distance
                }
            };
            seen.into_iter()
                .min_by(|a, b| reach(a).total_cmp(&reach(b)).then(a.id.cmp(&b.id)))
        };
        let target = if let Some(target) = target {
            let watched = previous.filter(|old| old.id == target.id && old.visible);
            let ready_at = watched
                .map(|old| old.ready_at)
                .unwrap_or_else(|| reaction_for(profile, bot.id, target.id, state.tick));
            let feet = feet_of(target);
            let velocity =
                watched
                    .filter(|old| state.tick > old.seen_at)
                    .map_or([0.0, 0.0], |old| {
                        let seconds = (state.tick - old.seen_at) as f32 / 20.0;
                        let step = |axis: usize, slot: usize| {
                            let now = (feet[axis] - old.feet[axis]) / seconds;
                            // Half the new reading: a dodge does not swing the lead.
                            (old.velocity[slot] + now) * 0.5
                        };
                        [step(0, 0), step(2, 1)]
                    });
            Some(Observation {
                id: target.id,
                feet,
                chest: fighter_chest(target),
                centre: crate::combat::torso_centre(feet, target.campaign, target.ducking),
                head: crate::combat::head_centre(feet, target.campaign, target.ducking),
                velocity,
                seen_at: state.tick,
                ready_at,
                visible: true,
            })
        } else if let Some(hurt) =
            hurt.filter(|hurt| previous.is_none_or(|old| old.seen_at < hurt.at))
        {
            // Shot by someone out of view: turn toward where the shot came
            // from. Reacquiring them still takes a fresh reaction.
            Some(Observation {
                id: hurt.from,
                feet: hurt.feet,
                chest: [hurt.feet[0], hurt.feet[1] + 1.2, hurt.feet[2]],
                centre: crate::combat::torso_centre(hurt.feet, None, false),
                head: crate::combat::head_centre(hurt.feet, None, false),
                velocity: [0.0, 0.0],
                seen_at: hurt.at,
                ready_at: reaction_for(profile, bot.id, hurt.from, state.tick),
                visible: false,
            })
        } else {
            previous.map(|mut old| {
                old.visible = false;
                old
            })
        };
        Self {
            target,
            observed_at: Some(state.tick),
            hurt,
            flinch_until: self.flinch_until,
            pads,
            hunt: self.hunt.clone(),
            heading_for: self.heading_for,
            errand: self.errand,
        }
    }
}

impl GameState {
    /// Remember which pad a rule bot is walking to, from the goal its
    /// controller chose this tick: a pad's own feet, or none. Holding at a
    /// pad early for its clock keeps the errand.
    pub(crate) fn note_bot_goal(&mut self, id: Uuid, goal: Option<NavigationGoal>) {
        let Some(index) = self.players.iter().position(|p| p.id == id) else {
            return;
        };
        let bot = &self.players[index];
        let heading_for = match goal {
            Some(goal) if !goal.combat => self
                .pickups
                .iter()
                .position(|pad| [pad.x, pad.floor, pad.z] == goal.feet),
            Some(_) => None,
            None => bot.bot_senses.heading_for.filter(|&pad| {
                self.pickups
                    .get(pad)
                    .is_some_and(|pad| (pad.x - bot.x).hypot(pad.z - bot.z) < 1.5)
            }),
        };
        let tick = self.tick;
        let senses = &mut self.players[index].bot_senses;
        if let Some(pad) = heading_for {
            if senses.errand.is_none_or(|(kept, _)| kept != pad) {
                senses.errand = Some((pad, tick.saturating_add(ERRAND_TICKS)));
            }
        }
        senses.heading_for = heading_for;
    }

    pub(crate) fn update_bot_senses(&mut self, controllers: &[BotController]) {
        for controller in controllers {
            let Some(index) = self
                .players
                .iter()
                .position(|p| p.id == controller.player_id)
            else {
                continue;
            };
            let bot = &self.players[index];
            if !controller.uses_senses(self, bot) {
                // A playlist can carry an armed rule bot into a mode whose
                // controller still uses the established single ammunition pool.
                self.players[index].inventory.disarm_magazines();
                self.players[index].bot_senses = BotSenses::default();
                continue;
            }
            if !self.contact_eligible(bot) {
                self.players[index].bot_senses.forget_fighters();
                continue;
            }
            let mut senses = bot
                .bot_senses
                .observe(self, bot, &controller.skill.profile());
            let tick = self.tick;
            let seen = senses.target.is_some_and(|target| {
                target.visible && tick.saturating_sub(target.seen_at) < OBSERVE_EVERY
            });
            let lost = senses
                .target
                .filter(|target| !target.visible)
                .map(|target| (target.feet, target.velocity, target.seen_at));
            let hurt = senses
                .hurt
                .is_some_and(|hurt| tick.saturating_sub(hurt.at) <= 1);
            senses
                .hunt
                .update(self, bot, seen, lost, hurt, &senses.pads);
            let bot = &mut self.players[index];
            bot.bot_senses = senses;
            if bot.contestant() && bot.inventory.policy() == EquipmentPolicy::FullArsenal {
                bot.inventory.arm_magazines();
                if !bot.inventory.reloading() {
                    let empty = !bot.inventory.usable(bot.weapon);
                    let top_off = !seen
                        && bot.weapon.magazine_size().is_some_and(|cap| {
                            bot.inventory
                                .magazine_rounds(bot.weapon)
                                .is_some_and(|loaded| loaded * 2 < cap)
                        });
                    if empty || top_off {
                        bot.inventory.request_reload(bot.weapon, self.tick);
                    }
                }
            }
        }
    }
}

impl BotController {
    pub(super) fn uses_senses(&self, state: &GameState, bot: &Player) -> bool {
        (bot.contestant() || self.behavior == BotBehavior::Compliance)
            && !state.map.is_campaign()
            && !state.solo_broadcast.enabled
            && matches!(
                state.config.rules.mode(),
                GameMode::Ffa
                    | GameMode::Duel
                    | GameMode::Tdm
                    | GameMode::Conquest
                    | GameMode::Ctf
                    | GameMode::Sabotage
            )
    }

    /// The opponent this bot is looking at right now, with its observed
    /// distance, if it is inside `reach`. Objective controllers fight what
    /// this returns; they never pick a body nobody could see.
    pub(super) fn sensed_enemy<'a>(
        &self,
        state: &'a GameState,
        bot: &Player,
        reach: f32,
    ) -> Option<(&'a Player, f32)> {
        if !self.uses_senses(state, bot) {
            return None;
        }
        let observed = bot.bot_senses.target.filter(|target| {
            target.visible && state.tick.saturating_sub(target.seen_at) < OBSERVE_EVERY
        })?;
        let distance = (observed.feet[0] - bot.x).hypot(observed.feet[2] - bot.z);
        if distance > reach {
            return None;
        }
        state
            .players
            .iter()
            .find(|player| player.id == observed.id && hostile(state, bot, player))
            .map(|player| (player, distance))
    }

    /// Where an opponent was last seen or last fired from, while that clue
    /// is fresh and nobody is in view.
    pub(super) fn sensed_threat(&self, state: &GameState, bot: &Player) -> Option<[f32; 3]> {
        if !self.uses_senses(state, bot) {
            return None;
        }
        bot.bot_senses
            .target
            .filter(|target| {
                !target.visible && state.tick.saturating_sub(target.seen_at) <= HURT_MEMORY
            })
            .map(|target| target.feet)
    }

    /// Fight the current observation with `swap` as the hand's next gun. With
    /// `prefer`, the personality may choose a better gun for the distance.
    pub(super) fn sensed_fight(
        &self,
        state: &GameState,
        bot: &Player,
        swap: Option<WeaponType>,
        prefer: bool,
    ) -> Option<BotIntent> {
        let observed = bot.bot_senses.target.filter(|target| {
            target.visible && state.tick.saturating_sub(target.seen_at) < OBSERVE_EVERY
        })?;
        Some(self.observed_combat_intent(state, bot, observed, swap, prefer))
    }

    /// This fighter's habits, read from the callsign it wears right now.
    pub(super) fn habits(&self, bot: &Player) -> Habits {
        crate::roster::habits(&bot.name, self.behavior)
    }

    /// Pad believed claimable soonest for its cost, with whether the bot is
    /// already standing at it waiting for the clock, and whether it is the
    /// power pad this callsign times.
    /// With `urgent`, only what is worth leaving a search for (see `gain`).
    #[cfg(test)]
    fn pad_plan(
        &self,
        state: &GameState,
        bot: &Player,
        supplied: bool,
        urgent: bool,
    ) -> Option<PadPlan> {
        self.pad_plan_admitting(state, bot, supplied, urgent, &|_, _| true)
    }

    /// `pad_plan` among only the pads `admit` takes, given each plan and its
    /// distance. The choice is made among what the bot will actually walk to:
    /// choosing first and refusing after sent a bot that two pads tied for
    /// back and forth between its patrol and the pad it would refuse.
    fn pad_plan_admitting(
        &self,
        state: &GameState,
        bot: &Player,
        supplied: bool,
        urgent: bool,
        admit: &dyn Fn(&PadPlan, f32) -> bool,
    ) -> Option<PadPlan> {
        if bot.is_boss {
            return None;
        }
        let habits = self.habits(bot);
        let ahead = guns_the_leader_already_owns(state, bot);
        let pistol_only = !GUNS
            .into_iter()
            .any(|gun| gun != WeaponType::Tack && bot.inventory.usable(gun));
        let mut best: Option<(f32, PadPlan)> = None;
        for (index, pad) in state.pickups.iter().enumerate() {
            let useful = match pad.kind {
                super::PickupKind::Weapon(weapon) => bot.inventory.weapon_pad_useful(weapon),
                super::PickupKind::Health => supplied && bot.hp < super::PLAYER_MAX_HP,
                super::PickupKind::Armor => supplied && bot.armor < super::PLAYER_MAX_ARMOR,
                super::PickupKind::Plate => supplied && bot.armor < super::PLATE_MAX_ARMOR,
                _ => false,
            };
            // Worth dropping a search for: a gun the bot cannot fire yet,
            // plate or health when hurt, or its own habit pad close by.
            // A top-up of a gun already in hand never breaks a chase.
            let gain = match pad.kind {
                super::PickupKind::Weapon(weapon) => {
                    !bot.inventory.usable(weapon) && !bot.inventory.can_reload(weapon)
                }
                // Plate when the body has actually been worn down.
                super::PickupKind::Armor | super::PickupKind::Plate => {
                    bot.hp + bot.armor < super::PLAYER_MAX_HP
                }
                super::PickupKind::Health => bot.hp < HURT_HP,
                _ => false,
            };
            let near = (pad.x - bot.x).hypot(pad.z - bot.z) <= HABIT_REACH;
            // The power pad a callsign times is an appointment from anywhere
            // on the map; its other habits only when they are close.
            // A gun the leader already owns is not that appointment: leaving
            // a fight to collect another copy is how one lead sticks.
            let owned = pad
                .kind
                .weapon()
                .is_some_and(|weapon| ahead[weapon.index()]);
            let timed = self.skill.profile().keeps_time && timed(habits, bot, pad.kind) && !owned;
            let habitual = habit(habits, pad.kind);
            let wanted = !urgent || gain || timed || (habitual && near);
            if !useful || !wanted {
                continue;
            }
            let Some(eta) = bot.bot_senses.pad_eta(state, bot, index) else {
                continue;
            };
            let distance = (pad.x - bot.x).hypot(pad.z - bot.z);
            let travel = (distance / WAIT_COST) as u64;
            // A pad already set off for keeps a longer slack: walking toward
            // it shortens the walk, and without this the same clock that sent
            // the bot would turn it back halfway, then send it again.
            let heading = bot.bot_senses.heading_for == Some(index);
            let slack = if heading {
                APPOINTMENT_SLACK + HEADING_SLACK
            } else {
                APPOINTMENT_SLACK
            };
            if eta > travel.saturating_add(slack) {
                continue;
            }
            // The favourite gun is worth a detour while the hand lacks it.
            let favourite = pad.kind.weapon() == Some(habits.favourite)
                && !bot.inventory.usable(habits.favourite);
            let weight = pad_weight(timed, habitual, favourite, pad.kind.is_power(), owned);
            // Time to the claim, walking or waiting, in metres: never cheaper
            // for walking away. Weighing the walk but not the wait made a
            // pad due later look cheaper with every step away from it.
            let reach = distance.max(eta as f32 * WAIT_COST);
            let cost = reach * weight * if heading { HEADING_KEEP } else { 1.0 };
            let plan = PadPlan {
                feet: [pad.x, pad.floor, pad.z],
                waiting: eta > 0 && distance < 1.5,
                timed,
                arms: pad.kind.weapon().is_some() && pistol_only,
                mend: pad.kind.weapon().is_none() && gain,
            };
            if admit(&plan, distance) && best.as_ref().is_none_or(|(old, _)| cost < *old) {
                best = Some((cost, plan));
            }
        }
        // A gun somebody dropped, where this bot saw it lying: there now
        // or never, so no clock, and valued by the same habits as a pad.
        for gun in bot.bot_senses.pads.drops() {
            let weapon = gun.weapon;
            if !bot.inventory.weapon_pad_useful(weapon) {
                continue;
            }
            let kind = super::PickupKind::Weapon(weapon);
            let distance = (gun.feet[0] - bot.x).hypot(gun.feet[2] - bot.z);
            let gain = !bot.inventory.usable(weapon) && !bot.inventory.can_reload(weapon);
            let habitual = habit(habits, kind);
            let favourite = weapon == habits.favourite && !bot.inventory.usable(weapon);
            if urgent && !gain && !(habitual && distance <= HABIT_REACH) {
                continue;
            }
            let owned = ahead[weapon.index()];
            let weight = pad_weight(false, habitual, favourite, kind.is_power(), owned);
            let cost = distance * weight;
            let plan = PadPlan {
                feet: gun.feet,
                waiting: false,
                timed: !owned
                    && weapon == WeaponType::Rocket
                    && gain
                    && distance <= ROCKET_DROP_REACH,
                arms: pistol_only,
                mend: false,
            };
            if admit(&plan, distance) && best.as_ref().is_none_or(|(old, _)| cost < *old) {
                best = Some((cost, plan));
            }
        }
        best.map(|(_, plan)| plan)
    }

    /// The pad errand this bot already set off on, while it is still kept
    /// (`ERRAND_TICKS`), nobody is in view, the pad would still be of use and
    /// the bot's own pad memory still expects it up by about the time it
    /// arrives.
    fn kept_errand(
        &self,
        state: &GameState,
        bot: &Player,
        supplied: bool,
        visible: bool,
    ) -> Option<PadPlan> {
        let (index, until) = bot.bot_senses.errand?;
        if visible || state.tick >= until || bot.is_boss {
            return None;
        }
        let pad = state.pickups.get(index)?;
        let useful = match pad.kind {
            super::PickupKind::Weapon(weapon) => bot.inventory.weapon_pad_useful(weapon),
            super::PickupKind::Health => supplied && bot.hp < super::PLAYER_MAX_HP,
            super::PickupKind::Armor => supplied && bot.armor < super::PLAYER_MAX_ARMOR,
            super::PickupKind::Plate => supplied && bot.armor < super::PLATE_MAX_ARMOR,
            _ => false,
        };
        let eta = bot.bot_senses.pad_eta(state, bot, index)?;
        let distance = (pad.x - bot.x).hypot(pad.z - bot.z);
        let travel = (distance / WAIT_COST) as u64;
        (useful && eta <= travel.saturating_add(APPOINTMENT_SLACK + HEADING_SLACK)).then_some(
            PadPlan {
                feet: [pad.x, pad.floor, pad.z],
                waiting: eta > 0 && distance < 1.5,
                timed: false,
                arms: false,
                mend: false,
            },
        )
    }

    /// A pad worth a short detour off an objective route to `goal`, within
    /// the role's `leash`. Only what the bot needs (health when hurt, armour
    /// when thin, rounds for a gun down to half its spawn kit) and only a pad
    /// it believes is up now, from its own view of the pads; never a live
    /// timer.
    pub(super) fn objective_pad(
        &self,
        state: &GameState,
        bot: &Player,
        goal: [f32; 3],
        leash: Leash,
    ) -> Option<[f32; 3]> {
        if !self.uses_senses(state, bot) || bot.is_boss {
            return None;
        }
        let (budget, anchor) = match leash {
            Leash::Carrier | Leash::Escort => (OBJECTIVE_DETOUR_CLOSE, None),
            Leash::Runner => (OBJECTIVE_DETOUR_RUNNER, None),
            Leash::Defender(stand) => (f32::MAX, Some(stand)),
        };
        let flat = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
        let here = feet_of(bot);
        let direct = flat(here, goal);
        let mut best: Option<(f32, [f32; 3])> = None;
        for (index, pad) in state.pickups.iter().enumerate() {
            let needed = match pad.kind {
                super::PickupKind::Health => bot.hp <= OBJECTIVE_HEALTH_NEED,
                super::PickupKind::Armor | super::PickupKind::Plate => {
                    leash != Leash::Carrier && bot.armor < OBJECTIVE_ARMOR_NEED
                }
                super::PickupKind::Weapon(weapon) => {
                    leash != Leash::Carrier
                        && bot.inventory.armed()
                        && bot.inventory.owns(weapon)
                        && bot.inventory.weapon_pad_useful(weapon)
                        && weapon.ammo_pool().is_some_and(|pool| {
                            bot.inventory.carried(pool) * 2 < pool.arcade_spawn()
                        })
                }
                _ => false,
            };
            if !needed || bot.bot_senses.pad_eta(state, bot, index) != Some(0) {
                continue;
            }
            let feet = [pad.x, pad.floor, pad.z];
            let distance = flat(here, feet);
            if anchor.is_some_and(|stand| flat(stand, feet) > OBJECTIVE_DEFENDER_REACH) {
                continue;
            }
            let extra = distance + flat(feet, goal) - direct;
            if extra > budget {
                continue;
            }
            if best.is_none_or(|(old, _)| distance < old) {
                best = Some((distance, feet));
            }
        }
        best.map(|(_, feet)| feet)
    }

    pub(super) fn sensed_intent(&self, state: &GameState, bot: &Player) -> BotIntent {
        if !state.contact_eligible(bot) {
            return BotIntent::default();
        }
        let observation = bot.bot_senses.target.filter(|target| {
            state.tick.saturating_sub(target.seen_at) <= MEMORY_TICKS
                && state
                    .players
                    .iter()
                    .any(|p| p.id == target.id && hostile(state, bot, p))
        });
        let swap = dry_swap(bot);
        let supplied = bot.inventory.usable(bot.weapon)
            || bot.inventory.reloading()
            || bot.inventory.can_reload(bot.weapon)
            || swap.is_some();

        let observed_distance = observation
            .filter(|target| target.visible)
            .map_or(f32::MAX, |target| {
                (target.feet[0] - bot.x).hypot(target.feet[2] - bot.z)
            });
        // Between fights a bot has the gun for the next one in hand, so a
        // Rocket or restocked primary is up and reloaded before the first body
        // shows. Cancel a Pistol reload immediately once a primary is owned.
        let swap = swap.or_else(|| {
            let can_ready = observed_distance == f32::MAX
                && (!bot.inventory.reloading() || bot.weapon == WeaponType::Tack);
            can_ready
                .then(|| ready_weapon(self.behavior, self.habits(bot), bot, READY_DISTANCE))
                .filter(|weapon| {
                    *weapon != bot.weapon
                        && (bot.inventory.usable(*weapon) || bot.inventory.can_reload(*weapon))
                })
        });
        if let Some(feet) = state.golden_rail_goal(bot, observed_distance) {
            let mut action = super::face_flag_goal(bot, feet);
            action.weapon_swap = swap;
            return BotIntent {
                action,
                goal: Some(NavigationGoal {
                    feet,
                    combat: false,
                }),
            };
        }

        let visible = observation.is_some_and(|observed| observed.visible);
        // A search can wait for the clock: a bot whose pad is due, or who is
        // hurt and near health, goes there first. A timed power pad, or a
        // first real gun, also outranks a fight across the lot: a regular who
        // keeps time on the Plate walks away from a long trade to be there
        // when it lands, and a fresh life arms up before it duels with the
        // Pistol; a Rocket somebody dropped close by is worth the same. A
        // badly hurt fighter also disengages toward an available nearby health
        // or armour pad. In every case it still shoots what it sees on the way.
        let profile = self.skill.profile();
        let hurt_low = profile.disengages
            && state.config.rules.mode() != GameMode::Duel
            && bot.hp < 45
            && bot.hp + bot.armor < 60;
        let heading_mend = bot.bot_senses.heading_for.is_some_and(|index| {
            state.pickups.get(index).is_some_and(|pad| {
                matches!(
                    pad.kind,
                    super::PickupKind::Health | super::PickupKind::Armor | super::PickupKind::Plate
                )
            })
        });
        // Hysteresis on hurt disengage: start retreating only from long trades
        // (> 12 m) so fighters never turn away in a close duel, and keep going
        // down to 6 m once committed to a nearby health/armour pad.
        let hurt_disengage = hurt_low && observed_distance > if heading_mend { 6.0 } else { 12.0 };
        let walk_off = !visible
            || (observed_distance > APPOINTMENT_FIGHT && bot.hp >= HURT_HP)
            || hurt_disengage;
        let hunting = supplied && bot.bot_senses.hunt.quiet(state.tick);
        let appointment = walk_off
            .then(|| {
                // A quiet round is hunted, not spent collecting every gun on
                // the floor: only the pad the callsign times, a first real
                // gun, or mending a worn body still comes first. The choice
                // is made among those, never made and then refused.
                self.pad_plan_admitting(state, bot, supplied, true, &|plan, distance| {
                    if visible && hurt_low {
                        let reach = if heading_mend { 18.0 } else { 14.0 };
                        plan.mend && !plan.waiting && distance <= reach
                    } else {
                        !hunting || plan.timed || plan.arms || plan.mend
                    }
                })
            })
            .flatten()
            .filter(|plan| !visible || plan.timed || plan.arms || (hurt_disengage && plan.mend));
        if let Some(evade) = self.evade_grenade_intent(state, bot, swap) {
            return evade;
        }
        if let Some(observed) = observation.filter(|_| supplied && appointment.is_none()) {
            if !observed.visible {
                if let Some(flush) = self.cover_flush_grenade_intent(state, bot, observed, swap) {
                    return flush;
                }
                let mut action = super::face_flag_goal(bot, observed.feet);
                action.weapon_swap = swap;
                if (observed.feet[0] - bot.x).hypot(observed.feet[2] - bot.z) < 1.5 {
                    action.forward = false;
                    action.turn_right = true;
                    return BotIntent { action, goal: None };
                }
                return BotIntent {
                    action,
                    goal: Some(NavigationGoal {
                        feet: observed.feet,
                        combat: false,
                    }),
                };
            }
            return self.observed_combat_intent(state, bot, observed, swap, true);
        }

        // Known supplies and spawn locations are navigation knowledge. No live
        // opponent coordinates or live pad timers enter this search. A quiet
        // round is hunted (`hunt.rs`): a sound or a lost sighting first, then
        // a patrol of the stalest pads and spawns. Top-ups wait for a pad on
        // the way; measured on Sector 9, two Duel bots each looping their own
        // pad circuit never met in twenty minutes.
        let hunt = &bot.bot_senses.hunt;
        let quarry = supplied.then(|| hunt.quarry(state.tick)).flatten();
        let clue = quarry.filter(|quarry| matches!(quarry, hunt::Quarry::Clue(_)));
        let quiet = supplied && hunt.quiet(state.tick);
        let top_up = || {
            self.pad_plan_admitting(state, bot, supplied, false, &|plan, distance| {
                !quiet
                    || plan.timed
                    || plan.arms
                    || (!plan.waiting && distance <= hunt::QUIET_PAD_REACH)
            })
        };
        let plan = appointment.or_else(|| {
            if clue.is_some() {
                None
            } else {
                top_up().or_else(|| self.kept_errand(state, bot, supplied, visible))
            }
        });
        if let Some(PadPlan {
            feet,
            waiting,
            arms,
            ..
        }) = plan
        {
            // Walking to an appointment past a fight still shoots what it
            // sees, the way an objective route does. A fresh life on the
            // Pistol only returns fire inside close self-defence range so it
            // arms up instead of trading long-range Pistol volleys.
            let aim = observation
                .filter(|observed| {
                    observed.visible && supplied && (!arms || observed_distance <= 14.0)
                })
                .map(|observed| {
                    self.observed_combat_intent(state, bot, observed, swap, true)
                        .action
                });
            if waiting {
                // Early for the appointment: hold the pad and sweep the
                // approaches rather than standing blind on it.
                let sweep_left = (state.tick / 30).is_multiple_of(2);
                let action = Action {
                    turn_left: sweep_left,
                    turn_right: !sweep_left,
                    weapon_swap: swap,
                    ..Action::default()
                };
                return BotIntent {
                    action: aim.map_or(action, |aim| Action {
                        forward: false,
                        back: false,
                        left: aim.left,
                        right: aim.right,
                        ..aim
                    }),
                    goal: None,
                };
            }
            let mut action = super::face_flag_goal(bot, feet);
            action.weapon_swap = swap;
            if let Some(aim) = aim {
                action.yaw = aim.yaw;
                action.pitch = aim.pitch;
                action.weapon_swap = aim.weapon_swap;
                action.turn_left = false;
                action.turn_right = false;
                action.fire = aim.fire;
            }
            return BotIntent {
                action,
                goal: Some(NavigationGoal {
                    feet,
                    combat: false,
                }),
            };
        }
        match quarry {
            Some(hunt::Quarry::Clue(feet) | hunt::Quarry::Patrol(feet)) => {
                let mut action = super::face_flag_goal(bot, feet);
                action.weapon_swap = swap;
                return BotIntent {
                    action,
                    goal: Some(NavigationGoal {
                        feet,
                        combat: false,
                    }),
                };
            }
            Some(hunt::Quarry::Sweep) => {
                // Arrived and found nobody: look around before moving on.
                return BotIntent {
                    action: Action {
                        turn_right: true,
                        weapon_swap: swap,
                        ..Action::default()
                    },
                    goal: None,
                };
            }
            None => {}
        }
        let slot = mix(salt(bot.id) ^ (state.tick / 80)) % 16;
        let (x, z, _, floor) = state.map.spawn(slot as f32 / 16.0 * TAU);
        let feet = [x, floor, z];
        let mut action = super::face_flag_goal(bot, feet);
        action.weapon_swap = swap;
        BotIntent {
            action,
            goal: Some(NavigationGoal {
                feet,
                combat: false,
            }),
        }
    }

    /// Objective routing keeps its destination while combat uses the same
    /// delayed, bounded observations as ordinary arcade opponents.
    pub(super) fn sensed_objective_aim(&self, state: &GameState, bot: &Player) -> Option<Action> {
        if !self.uses_senses(state, bot) || !state.contact_eligible(bot) {
            return None;
        }
        let observed = bot.bot_senses.target.filter(|target| {
            target.visible
                && state.tick.saturating_sub(target.seen_at) < OBSERVE_EVERY
                && state
                    .players
                    .iter()
                    .any(|player| player.id == target.id && hostile(state, bot, player))
        })?;
        Some(
            self.observed_combat_intent(state, bot, observed, dry_swap(bot), true)
                .action,
        )
    }

    fn observed_combat_intent(
        &self,
        state: &GameState,
        bot: &Player,
        observed: Observation,
        mut swap: Option<WeaponType>,
        prefer: bool,
    ) -> BotIntent {
        let distance = (observed.feet[0] - bot.x).hypot(observed.feet[2] - bot.z);
        let profile = self.skill.profile();
        let prefer = prefer && profile.picks_gun;
        if prefer
            && (!bot.inventory.reloading() || bot.weapon == WeaponType::Tack)
            && swap.is_none()
        {
            let preferred = preferred_weapon(self.behavior, self.habits(bot), bot, distance);
            if preferred != bot.weapon && bot.inventory.usable(preferred) {
                // Hysteresis: avoid raise-time thrashing across range edges
                // when the current gun is still comfortable, while still
                // swapping immediately to a decisive upgrade (Rocket, Scatter
                // close, Rail/Sniper far, or off Pistol).
                let current_ok = bot.inventory.usable(bot.weapon)
                    && !matches!(
                        bot.weapon,
                        WeaponType::Tack | WeaponType::Fists | WeaponType::Shiv
                    )
                    && in_band_hysteresis(bot.weapon, distance);
                let decisive = (preferred == WeaponType::Rocket
                    && in_band(WeaponType::Rocket, distance))
                    || (preferred == WeaponType::Scatter && distance < 6.5)
                    || (preferred == WeaponType::Sniper && distance > 30.0);
                if !current_ok || decisive {
                    swap = Some(preferred);
                }
            }
        }
        let profile = self.skill.profile();
        let rocket = (bot.weapon == WeaponType::Rocket && swap.is_none()).then(|| {
            // A rung that does not lead aims where the body stands.
            let observed = if profile.leads {
                observed
            } else {
                Observation {
                    velocity: [0.0, 0.0],
                    ..observed
                }
            };
            rocket_aim(state, bot, &observed, distance)
        });
        let eye = fighter_eye(bot);
        // Smoothly track a moving visible opponent across the 1-tick gap
        // between observations using only the velocity this bot already saw.
        let dt = state
            .tick
            .saturating_sub(observed.seen_at)
            .min(OBSERVE_EVERY) as f32
            / 20.0;
        let track = if observed.visible && profile.motion_track > 0.0 {
            [
                observed.velocity[0] * dt * profile.motion_track,
                observed.velocity[1] * dt * profile.motion_track,
            ]
        } else {
            [0.0, 0.0]
        };
        let point = rocket.map_or_else(
            || {
                let zone = aim_zone(
                    &profile,
                    bot.id,
                    observed.id,
                    observed.ready_at,
                    eye,
                    observed.head,
                    bot.weapon,
                );
                // Top-rung spray control: aim for the head on crisp low-bloom
                // openings and single-shot precision guns, then pull down to
                // centre mass once automatic bloom widens so bullets stay on
                // body instead of sailing over the head.
                let pull_down = profile.fire_discipline >= 3
                    && bot.weapon.bloom_per_shot() > 0.0
                    && bot.bloom > 0.25;
                let base = match zone {
                    AimZone::Head if !pull_down => observed.head,
                    _ => observed.centre,
                };
                [base[0] + track[0], base[1], base[2] + track[1]]
            },
            |aim| aim.point,
        );
        let Some((yaw, pitch)) = crate::combat::aim_at(eye, point) else {
            return BotIntent::default();
        };
        let [yaw_error, pitch_error] =
            aim_error_within(bot.id, observed.seen_at, profile.aim_error);
        // The Rocket's shin aim was tuned on the full error (`ROCKET_AIM_HEIGHT`).
        let pitch_error = if rocket.is_some() {
            pitch_error
        } else {
            pitch_error * PITCH_SHARE
        };
        // The arcade enforcer keeps its precise long-lane role. Its eyes,
        // reaction and turn speed are still subject to the same gates.
        let precision = if self.behavior == BotBehavior::Compliance {
            0.25
        } else {
            1.0
        };
        // A fresh hit spoils the aim for a few ticks: shots go wide.
        let precision = if state.tick < bot.bot_senses.flinch_until {
            precision * profile.flinch
        } else {
            precision
        };
        let wanted_yaw = yaw + yaw_error * precision;
        let difference = angle_difference(wanted_yaw, bot.yaw);
        let mut intent = self.engage_at(
            state,
            bot,
            observed.feet,
            distance,
            difference,
            Action {
                yaw: Some(
                    bot.yaw + difference.clamp(-profile.turn_per_tick, profile.turn_per_tick),
                ),
                pitch: crate::combat::clamp_pitch(pitch + pitch_error * precision),
                weapon_swap: swap,
                ..Action::default()
            },
        );
        intent.action.turn_left = false;
        intent.action.turn_right = false;
        intent.action.fire &= state.tick >= observed.ready_at
            && difference.abs() <= profile.turn_per_tick + 0.03
            && bot.inventory.usable(bot.weapon)
            && swap.is_none()
            // The Rocket's own splash: never fire it where the blast reaches
            // back, at a body inside the safe distance or into a wall in front.
            && rocket.is_none_or(|aim| aim.clear);
        if rocket.is_some() && distance < ROCKET_BAND.0 {
            // Too close for the launcher: give ground while the hand changes.
            intent.action.forward = false;
            intent.action.back = true;
        }
        if rocket.is_some() && !rocket_shot(bot, &observed, distance) {
            // A long shot on the level mostly hits nobody and empties a rack
            // of four: keep the launcher up and close to where it lands.
            intent.action.fire = false;
            intent.action.forward = true;
            intent.action.back = false;
        }
        // Crouch-strafing and bloom discipline for arena fighters:
        // `DUCK_SPEED_SCALE` (0.34) sits below `ACCURATE_SPEED_SCALE` (0.40),
        // so crouch-strafing collapses `movement_cone_share` to 0.0 and shrinks
        // the fighter's hitbox while still moving laterally.
        let precision_gun = matches!(bot.weapon, WeaponType::Rail | WeaponType::Sniper);
        let auto_hitscan = matches!(
            bot.weapon,
            WeaponType::Flechette | WeaponType::Repeater | WeaponType::Tack | WeaponType::Arc
        );
        if (precision_gun || auto_hitscan)
            && swap.is_none()
            && bot.inventory.usable(bot.weapon)
            && bot.fighter_model(state.arena_feel())
        {
            let pre_shot = state.tick.saturating_add(2) >= observed.ready_at;
            match profile.fire_discipline {
                3.. => {
                    // NoCrumbs begins its crouch-brake 2 ticks before the shot
                    // is ready (still respecting the 150 ms reaction floor) so
                    // horizontal speed settles below `ACCURATE_SPEED_SCALE`
                    // and `movement_cone_share` hits 0.0 on the very first shot
                    // of precision guns and low-bloom openings.
                    let want_laser = (precision_gun && distance > 6.0 && bot.fire_cooldown <= 2)
                        || (auto_hitscan && distance > 8.0 && bot.bloom <= 0.35);
                    if pre_shot && want_laser && difference.abs() <= profile.turn_per_tick + 0.12 {
                        intent.action.duck = true;
                    }
                    if state.tick >= observed.ready_at
                        && auto_hitscan
                        && distance > 22.0
                        && bot.bloom > 0.65
                    {
                        intent.action.fire = false;
                    }
                }
                2 => {
                    // Headliner crouch-strafes on long precision shots.
                    if state.tick >= observed.ready_at
                        && precision_gun
                        && distance > 16.0
                        && bot.fire_cooldown == 0
                        && difference.abs() <= profile.turn_per_tick + 0.05
                    {
                        intent.action.duck = true;
                    }
                    if state.tick >= observed.ready_at
                        && auto_hitscan
                        && distance > 24.0
                        && bot.bloom > 0.78
                    {
                        intent.action.fire = false;
                    }
                }
                1 if state.tick >= observed.ready_at
                    && auto_hitscan
                    && distance > 28.0
                    && bot.bloom > 0.85 =>
                {
                    intent.action.fire = false;
                }
                _ => {}
            }
        }
        // Tactical ground dodge: dodging hops airborne for 0.3 s where
        // `movement_cone_share` is 1.0, so skilled bots NEVER dodge while
        // ready to fire a hitscan gun. They dodge strictly during slow-weapon
        // cooldowns (`fire_cooldown >= 6`) or reloads (zero accuracy cost).
        if profile.dodge_skill > 0
            && !intent.action.duck
            && bot.dodge_cooldown == 0
            && !bot.pending_action.dodge
            && bot.fighter_model(state.arena_feel())
            && (intent.action.left || intent.action.right)
        {
            let feet = bot.y - super::PLAYER_FLOOR_Y;
            let floor =
                state
                    .current_arena()
                    .support_height(bot.x, bot.z, feet + crate::movement::STEP_UP);
            let grounded = (feet - floor).abs() <= 0.12 && bot.vy.abs() <= 0.1;
            let reloading = bot.inventory.reloading();
            let between_shots = bot.fire_cooldown >= 8 && bot.weapon != WeaponType::Scatter;
            let freshly_hit = state.tick < bot.bot_senses.flinch_until;
            let want_dodge = match profile.dodge_skill {
                1 => (reloading || between_shots) && freshly_hit && distance <= 24.0,
                2 => (reloading || (between_shots && freshly_hit)) && distance <= 26.0,
                _ => (reloading || between_shots) && distance <= 28.0,
            };
            if grounded && want_dodge {
                let look = intent.action.yaw.unwrap_or(bot.yaw);
                let side_angle = if intent.action.left {
                    look - std::f32::consts::FRAC_PI_2
                } else {
                    look + std::f32::consts::FRAC_PI_2
                };
                if super::lateral_clear(state, bot, side_angle, 3.0) {
                    intent.action.dodge = true;
                }
            }
        }
        intent
    }

    /// Sidestep or ground-dodge away from a live visible grenade within blast
    /// range (`4.5 m`) when the skill rung supports tactical movement.
    fn evade_grenade_intent(
        &self,
        state: &GameState,
        bot: &Player,
        swap: Option<WeaponType>,
    ) -> Option<BotIntent> {
        let profile = self.skill.profile();
        if !profile.keeps_time || state.vehicle_seat(bot.id).is_some() {
            return None;
        }
        let eye = fighter_eye(bot);
        let feet_y = bot.y - super::PLAYER_FLOOR_Y;
        let solids = &state.current_arena().solids;
        let threat = state
            .live_grenades()
            .filter(|(pos, fuse)| {
                *fuse <= 28
                    && (pos[0] - bot.x).hypot(pos[2] - bot.z) <= 4.5
                    && (pos[1] - feet_y).abs() <= 2.5
                    && crate::combat::line_of_sight(eye, [pos[0], pos[1] + 0.15, pos[2]], solids)
            })
            .min_by(|(a, _), (b, _)| {
                (a[0] - bot.x)
                    .hypot(a[2] - bot.z)
                    .total_cmp(&(b[0] - bot.x).hypot(b[2] - bot.z))
            })?;
        let away = (bot.z - threat.0[2]).atan2(bot.x - threat.0[0]);
        let left_angle = bot.yaw - std::f32::consts::FRAC_PI_2;
        let right_angle = bot.yaw + std::f32::consts::FRAC_PI_2;
        let back_angle = bot.yaw + std::f32::consts::PI;
        let prefer_left =
            angle_difference(away, left_angle).abs() <= angle_difference(away, right_angle).abs();
        let mut action = Action {
            weapon_swap: swap,
            ..Action::default()
        };
        let mut side_angle = None;
        if prefer_left && super::lateral_clear(state, bot, left_angle, 2.5) {
            action.left = true;
            side_angle = Some(left_angle);
        } else if super::lateral_clear(state, bot, right_angle, 2.5) {
            action.right = true;
            side_angle = Some(right_angle);
        } else if !prefer_left && super::lateral_clear(state, bot, left_angle, 2.5) {
            action.left = true;
            side_angle = Some(left_angle);
        } else if super::lateral_clear(state, bot, back_angle, 2.5) {
            action.back = true;
        } else {
            action.forward = true;
        }
        if let Some(angle) = side_angle {
            let floor = state.current_arena().support_height(
                bot.x,
                bot.z,
                feet_y + crate::movement::STEP_UP,
            );
            let grounded = (feet_y - floor).abs() <= 0.12 && bot.vy.abs() <= 0.1;
            if grounded
                && bot.dodge_cooldown == 0
                && !bot.pending_action.dodge
                && bot.fighter_model(state.arena_feel())
                && super::lateral_clear(state, bot, angle, 3.0)
            {
                action.dodge = true;
            }
        }
        Some(BotIntent { action, goal: None })
    }

    /// Flush a recently seen opponent who just ducked behind cover with a
    /// sensed grenade throw (blast-safe for teammates and self, bounded turn).
    fn cover_flush_grenade_intent(
        &self,
        state: &GameState,
        bot: &Player,
        observed: Observation,
        swap: Option<WeaponType>,
    ) -> Option<BotIntent> {
        let profile = self.skill.profile();
        if !profile.keeps_time
            || bot.inventory.grenades() == 0
            || bot.grenade_cooldown > 0
            || state.vehicle_seat(bot.id).is_some()
            || state.tick.saturating_sub(observed.seen_at) > 25
        {
            return None;
        }
        let target = observed.feet;
        let distance = (target[0] - bot.x).hypot(target[2] - bot.z);
        if !(6.0..=15.0).contains(&distance) {
            return None;
        }
        // Never throw near self or any living friendly teammate.
        let friendly_near = state.players.iter().any(|p| {
            p.hp > 0
                && !p.eliminated
                && p.respawn_timer.is_none()
                && (p.id == bot.id || (bot.team.is_some() && p.team == bot.team))
                && (p.x - target[0]).hypot(p.z - target[2]) < 5.5
        });
        if friendly_near {
            return None;
        }
        let eye = fighter_eye(bot);
        let loft_point = [target[0], target[1] + 1.2, target[2]];
        if !crate::combat::line_of_sight(eye, loft_point, &state.current_arena().solids) {
            return None;
        }
        let desired_yaw = (target[2] - bot.z).atan2(target[0] - bot.x);
        let diff = angle_difference(desired_yaw, bot.yaw);
        let step = diff.clamp(-profile.turn_per_tick, profile.turn_per_tick);
        let next_yaw = crate::movement::normalize_yaw(bot.yaw + step);
        let aligned = angle_difference(desired_yaw, next_yaw).abs() <= 0.18;
        Some(BotIntent {
            action: Action {
                yaw: Some(next_yaw),
                pitch: Some(-0.18),
                throw_grenade: aligned,
                weapon_swap: swap,
                ..Action::default()
            },
            goal: Some(NavigationGoal {
                feet: observed.feet,
                combat: false,
            }),
        })
    }

    /// A hunting walk checks either side as it goes (`hunt::glance`). Only in
    /// the deathmatch modes, only with nobody in view, and never in a seat.
    pub(crate) fn glance_while_walking(&self, state: &GameState, action: Action) -> Action {
        let Some(bot) = state.players.iter().find(|p| p.id == self.player_id) else {
            return action;
        };
        let deathmatch = matches!(
            state.config.rules.mode(),
            GameMode::Ffa | GameMode::Duel | GameMode::Tdm
        );
        let in_view = bot.bot_senses.target.is_some_and(|target| {
            target.visible && state.tick.saturating_sub(target.seen_at) < OBSERVE_EVERY
        });
        if !deathmatch
            || !self.uses_senses(state, bot)
            || in_view
            || state.vehicle_seat(bot.id).is_some()
        {
            return action;
        }
        hunt::glance(bot, state.tick, action)
    }

    /// Routing may remove combat intent but cannot restore a blind or early shot.
    /// This veto reads live visibility only, never feeds live coordinates to aim.
    pub(crate) fn guard_sensed_action(&self, state: &GameState, mut action: Action) -> Action {
        let Some(bot) = state.players.iter().find(|p| p.id == self.player_id) else {
            return Action::default();
        };
        if !self.uses_senses(state, bot) || !action.fire {
            return action;
        }
        action.fire = bot.bot_senses.target.is_some_and(|observed| {
            observed.visible
                && state.tick >= observed.ready_at
                && state.tick.saturating_sub(observed.seen_at) < OBSERVE_EVERY
                && state.players.iter().any(|target| {
                    target.id == observed.id
                        && hostile(state, bot, target)
                        && visible(state, bot, target, self.skill.profile().sight_range)
                })
        });
        action
    }
}

#[cfg(test)]
mod tests;
