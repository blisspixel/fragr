//! Sabotage rule bots. The attack carries the charge to the round's site,
//! takes it, plants and holds; the defence anchors both sites, rotates to the
//! one under attack, retakes a planted site and defuses. Every bot fights a
//! visible enemy with its own personality first and returns to the objective
//! when the lane is clear. Movement goes through the shared navigator.
use super::{feet, horizontal, spawn_point, Sabotage, DEFUSE_REACH};
use crate::maps::SabotageLayout;
use crate::navigation::NavigationGoal;
use crate::protocol::{Action, ProgressKind, SabotagePhase, SiteId, SupplyClaim, Team, WeaponType};
use crate::sim::{BotController, BotIntent, GameState, PickupKind, Player, PLAYER_FLOOR_Y};
use std::f32::consts::PI;

#[cfg(test)]
mod tests;

/// A carrier inside this much of the plant radius stops and plants.
const PLANT_MARGIN: f32 = 0.7;
/// A loose charge or a pickup this close counts as reached.
const ARRIVED: f32 = 0.9;
/// An armed bot detours for a better weapon only this close, with nobody in sight.
const UPGRADE_REACH: f32 = 12.0;
/// A defuser keeps working unless an enemy is this close and in sight.
const WORK_THREAT: f32 = 10.0;
/// A carrier only starts a plant with no enemy in sight this close: one shot
/// would interrupt it.
const PLANT_THREAT: f32 = 20.0;
/// On the way to its stage the attack keeps walking past enemies further than
/// this; chasing a far defender through a door was how attacks died.
const ROUTE_THREAT: f32 = 15.0;
/// A holding fighter stands its ground and only steps in this close.
const HOLD_BREAK: f32 = 8.0;
/// The attack pushes from its stage once gathered, or at the latest this long
/// after the round goes live, so a straggler never runs out the clock.
const PUSH_LATEST_TICKS: u64 = 20 * 40;
/// Gathered: within this of the stage.
const GATHERED: f32 = 12.0;
/// An attacker this close with a clear lane to its site means the push is on.
const PUSHED: f32 = 25.0;
/// The defence calls a site when it sees an attacker this close to it.
const CONTACT_RADIUS: f32 = 30.0;
/// A muster zone's own pad is always within this of its spawn points.
const MUSTER_REACH: f32 = 12.0;
/// Holders at a site that watch the attack's lane rather than where they
/// arrived (`sabotage_watch`).
const WATCHERS: usize = 1;
/// Bots do not start fights beyond this, even with a long weapon.
const ENGAGE_MAX: f32 = 45.0;

fn ranged(weapon: WeaponType) -> bool {
    weapon.ammo_pool().is_some()
}

/// The best usable weapon for a fight at `distance`.
fn best_weapon(bot: &Player, distance: f32) -> WeaponType {
    let order: [WeaponType; 8] = if distance < 10.0 {
        [
            WeaponType::Scatter,
            WeaponType::Repeater,
            WeaponType::Flechette,
            WeaponType::Tack,
            WeaponType::Rail,
            WeaponType::Sniper,
            WeaponType::Shiv,
            WeaponType::Fists,
        ]
    } else if distance < 30.0 {
        [
            WeaponType::Flechette,
            WeaponType::Repeater,
            WeaponType::Rail,
            WeaponType::Tack,
            WeaponType::Sniper,
            WeaponType::Scatter,
            WeaponType::Shiv,
            WeaponType::Fists,
        ]
    } else {
        [
            WeaponType::Sniper,
            WeaponType::Rail,
            WeaponType::Flechette,
            WeaponType::Repeater,
            WeaponType::Tack,
            WeaponType::Scatter,
            WeaponType::Shiv,
            WeaponType::Fists,
        ]
    };
    order
        .into_iter()
        .find(|weapon| bot.inventory.usable(*weapon))
        .or_else(|| {
            order
                .into_iter()
                .find(|weapon| bot.inventory.can_reload(*weapon))
        })
        .unwrap_or(WeaponType::Fists)
}

fn armed(bot: &Player) -> bool {
    [
        WeaponType::Tack,
        WeaponType::Flechette,
        WeaponType::Scatter,
        WeaponType::Rail,
        WeaponType::Sniper,
        WeaponType::Repeater,
    ]
    .into_iter()
    .any(|weapon| {
        bot.inventory.usable(weapon)
            || bot.inventory.can_reload(weapon)
            || bot.inventory.reloading()
    })
}

/// Walk to a point; stop when there.
fn walk(bot: &Player, to: [f32; 3]) -> BotIntent {
    if horizontal(feet(bot), to) <= ARRIVED {
        return BotIntent::default();
    }
    let goal_angle = (to[2] - bot.z).atan2(to[0] - bot.x);
    let diff = (goal_angle - bot.yaw + PI).rem_euclid(2.0 * PI) - PI;
    let action = Action {
        forward: true,
        turn_right: diff > 0.18,
        turn_left: diff < -0.18,
        ..Action::default()
    };
    BotIntent {
        action,
        goal: Some(NavigationGoal {
            feet: to,
            combat: false,
        }),
    }
}

/// Stand still holding Use: a plant or a defuse.
fn work() -> BotIntent {
    BotIntent {
        action: Action {
            interact: true,
            ..Action::default()
        },
        goal: None,
    }
}

impl BotController {
    pub(crate) fn sabotage_intent(&self, state: &GameState, bot: &Player) -> BotIntent {
        let (Some(sab), Some(layout), Some(team)) = (
            state.sabotage.as_ref(),
            state.map.sabotage_layout(),
            bot.team,
        ) else {
            return BotIntent::default();
        };
        if !bot.standing()
            || bot.detached
            || state.round_state != crate::sim::RoundState::Active
            || sab.phase == SabotagePhase::Over
        {
            return BotIntent::default();
        }
        let slot = state
            .players
            .iter()
            .filter(|p| p.contestant() && p.team == Some(team))
            .position(|p| p.id == bot.id)
            .unwrap_or(0);
        let enemy = self.sensed_enemy(state, bot, reach(bot));
        let swap = |intent: BotIntent, distance: f32| {
            let wanted = best_weapon(bot, distance);
            let mut intent = intent;
            if wanted != bot.weapon {
                intent.action.weapon_swap = Some(wanted);
            }
            intent
        };

        if sab.phase == SabotagePhase::Muster {
            // Only the spawn zone's pad: muster holds everyone inside it.
            if let Some(pad) = supply(state, bot, MUSTER_REACH, !armed(bot)) {
                return swap(walk(bot, pad), 20.0);
            }
            let [x, floor, z, _] = spawn_point(layout, team.index(), slot);
            return swap(walk(bot, [x, floor, z]), 20.0);
        }

        let objective = match team {
            Team::Coalition => self.attack(state, sab, layout, bot, slot, enemy),
            Team::Union => self.defend(state, sab, layout, bot, slot, enemy),
        };
        let distance = enemy.map_or(20.0, |(_, d)| d);
        if let Some(intent) = objective {
            // Shot from out of view on the way: turn to the shot before the
            // next step. A carrier or a working bot keeps its job.
            if enemy.is_none() && !intent.action.interact && sab_carrier(sab) != Some(bot.id) {
                if let Some(threat) = self.sensed_threat(state, bot) {
                    return swap(face(bot, threat), distance);
                }
            }
            return swap(intent, distance);
        }
        // Nobody in sight and nothing pressing: arm up or upgrade nearby.
        if let Some(pad) = supply(state, bot, UPGRADE_REACH, !armed(bot)) {
            return swap(walk(bot, pad), distance);
        }
        swap(BotIntent::default(), distance)
    }

    /// The objective intent for an attacker, or None to fight what it sees.
    fn attack(
        &self,
        state: &GameState,
        sab: &Sabotage,
        layout: &SabotageLayout,
        bot: &Player,
        slot: usize,
        enemy: Option<(&Player, f32)>,
    ) -> Option<BotIntent> {
        let charge = sab.charge.as_ref()?;
        let threatened = enemy.is_some_and(|(_, d)| d < WORK_THREAT);
        let fight = |hold: bool| enemy.map(|(target, d)| self.fight(state, bot, target, d, hold));
        if let Some((site, _)) = charge.planted {
            // Post-plant: guard the charge from cover, and rush a defuser.
            let defuser = sab
                .hold
                .as_ref()
                .filter(|hold| hold.kind == ProgressKind::Defuse)
                .and_then(|hold| state.players.iter().find(|p| p.id == hold.player));
            if let Some(target) = defuser {
                if let Some((seen, dist)) = enemy.filter(|(seen, _)| seen.id == target.id) {
                    return Some(self.fight(state, bot, seen, dist, false));
                }
                return Some(walk(bot, charge.position));
            }
            if enemy.is_some() {
                return fight(enemy.is_some_and(|(_, d)| d >= HOLD_BREAK));
            }
            let spot = hold_spot(layout, site, slot);
            if horizontal(feet(bot), spot) <= ARRIVED {
                return Some(face(bot, charge.position));
            }
            return Some(walk(bot, spot));
        }
        let site = &layout.wire.sites[sab.attack_site.index()];
        // Gather out of sight first, then take the site together.
        let pushing = sab.bot_push;
        let stage = stage_spot(layout, sab.attack_site, slot);
        // Each venue owns the approach that reaches its stage without cutting
        // across the defended site. Sector 9 retains its existing mid predicate.
        let approach = layout.approaches[sab.attack_site.index()];
        let stage = if !pushing && (layout.approach_needed)(feet(bot), approach) {
            approach
        } else {
            stage
        };
        if charge.carrier == Some(bot.id) {
            let inside = horizontal(feet(bot), site.center) <= site.radius - PLANT_MARGIN;
            let planting = sab
                .hold
                .as_ref()
                .is_some_and(|hold| hold.kind == ProgressKind::Plant);
            if inside && (planting || !enemy.is_some_and(|(_, d)| d < PLANT_THREAT)) {
                return Some(work());
            }
            if enemy.is_some_and(|(_, d)| d < if pushing { 20.0 } else { ROUTE_THREAT }) {
                return fight(false);
            }
            return Some(walk(bot, if pushing { site.center } else { stage }));
        }
        if charge.carrier.is_none() {
            // Nearby humans and external agents have not promised to recover
            // it. Assign a controller we actually drive; ordinary touch still
            // lets any attacker take the charge first.
            let nearest = objective_bot(state, Team::Coalition, charge.position);
            if nearest == Some(bot.id) && !threatened {
                return Some(walk(bot, charge.position));
            }
        }
        let in_reach = if pushing { ENGAGE_MAX } else { ROUTE_THREAT };
        if enemy.is_some_and(|(_, d)| d <= in_reach) {
            // Pushing, trade from where contact was made: the attack's edge
            // is numbers, not walking into a held lane.
            return fight(pushing && enemy.is_some_and(|(_, d)| d >= HOLD_BREAK));
        }
        if !armed(bot) {
            if let Some(pad) = supply(state, bot, f32::MAX, true) {
                return Some(walk(bot, pad));
            }
        }
        if !pushing {
            return Some(walk(bot, stage));
        }
        Some(walk(bot, hold_spot(layout, sab.attack_site, slot)))
    }

    /// The objective intent for a defender, or None to fight what it sees.
    fn defend(
        &self,
        state: &GameState,
        sab: &Sabotage,
        layout: &SabotageLayout,
        bot: &Player,
        slot: usize,
        enemy: Option<(&Player, f32)>,
    ) -> Option<BotIntent> {
        let planted = sab
            .charge
            .as_ref()
            .and_then(|c| c.planted.map(|p| (p.0, c.position)));
        if let Some((site, at)) = planted {
            // Keep actual work, including human/agent Use, until the sim ends
            // the hold. Proximity alone must neither volunteer a guest nor
            // make a working bot abandon progress when a teammate passes it.
            let defuser = sab
                .hold
                .as_ref()
                .filter(|hold| hold.kind == ProgressKind::Defuse)
                .and_then(|hold| state.players.iter().find(|p| p.id == hold.player))
                .filter(|p| objective_eligible(state, p, Team::Union))
                .map(|p| p.id)
                .or_else(|| objective_bot(state, Team::Union, at));
            let defusing = sab
                .hold
                .as_ref()
                .is_some_and(|hold| hold.kind == ProgressKind::Defuse && hold.player == bot.id);
            let threatened = enemy.is_some_and(|(_, d)| d < WORK_THREAT);
            let fight =
                |hold: bool| enemy.map(|(target, d)| self.fight(state, bot, target, d, hold));
            if defuser == Some(bot.id) {
                let close = horizontal(feet(bot), at) <= DEFUSE_REACH - 0.5;
                if (defusing || close) && !threatened {
                    return Some(work());
                }
                if enemy.is_some() {
                    return fight(false);
                }
                return Some(walk(bot, at));
            }
            if enemy.is_some() {
                return fight(false);
            }
            let cover = hold_spot(layout, site, slot + 1);
            if horizontal(feet(bot), cover) <= ARRIVED {
                return Some(face(bot, at));
            }
            return Some(walk(bot, cover));
        }
        if let Some((target, d)) = enemy {
            // Before a plant the defence holds its angles rather than chasing.
            return Some(self.fight(state, bot, target, d, d >= HOLD_BREAK));
        }
        if !armed(bot) {
            if let Some(pad) = supply(state, bot, f32::MAX, true) {
                return Some(walk(bot, pad));
            }
        }
        let side = state
            .players
            .iter()
            .filter(|p| p.contestant() && p.team == Some(Team::Union))
            .count();
        let (site, spot) = defence_post(slot, side, hot_site(sab));
        let at = hold_spot(layout, site, spot);
        if horizontal(feet(bot), at) <= ARRIVED {
            // Holding: the first holder at a site watches the lane the
            // attack's shortest walk comes in by; the rest hold where the
            // walk left them facing, so a site is watched, never covered
            // from every side. On Sector 9 at four a side, no watcher left
            // the attack 72 percent of rounds, one 50, two 46.
            if let Some(watch) = state.map.sabotage_watch().filter(|_| spot < WATCHERS) {
                return Some(face(bot, watch[site.index()][spot]));
            }
        }
        Some(walk(bot, at))
    }

    /// Fight the enemy this bot is looking at with its personality, through
    /// the shared delayed and bounded aim. A holding fighter strafes and
    /// shoots but does not walk in or back off.
    fn fight(
        &self,
        state: &GameState,
        bot: &Player,
        target: &Player,
        dist: f32,
        hold: bool,
    ) -> BotIntent {
        let wanted = best_weapon(bot, dist);
        let swap = (wanted != bot.weapon).then_some(wanted);
        let Some(mut intent) = self.sensed_fight(state, bot, swap, false) else {
            // Outside the sensed path (a direct test caller): face the target
            // and hold fire rather than shooting a body nobody saw.
            return face(bot, feet(target));
        };
        // In clear sight and in reach, fight now. A navigator still walking an
        // objective route would hold the trigger until it searched again,
        // which handed every stationary defender the first shots.
        if dist <= bot.weapon.range_units() {
            intent.goal = None;
            if hold {
                intent.action.forward = false;
                intent.action.back = false;
            }
        }
        intent
    }
}

/// Where defender `slot` of a side of `side` holds, and its hold spot there.
/// Even slots anchor A and odd slots B. Once the attack is called at a site,
/// the far site's anchors rotate to it, except the far site's last anchor in
/// a side of three or more, who keeps it. The call never changes how many
/// reach a site by which site it is: A and B get the same defence.
fn defence_post(slot: usize, side: usize, hot: Option<SiteId>) -> (SiteId, usize) {
    let site_of = |slot: usize| {
        if slot.is_multiple_of(2) {
            SiteId::A
        } else {
            SiteId::B
        }
    };
    let anchor = site_of(slot);
    let Some(hot) = hot.filter(|hot| *hot != anchor) else {
        return (anchor, slot / 2);
    };
    // The far site's anchors, by slot; the keeper is the last of them.
    let far: Vec<usize> = (0..side).filter(|s| site_of(*s) == anchor).collect();
    let keeper = (side >= 3).then(|| far.last().copied()).flatten();
    if keeper == Some(slot) {
        return (anchor, slot / 2);
    }
    let anchors_at_hot = (0..side).filter(|s| site_of(*s) == hot).count();
    let rank = far.iter().position(|s| *s == slot).unwrap_or(0);
    (hot, anchors_at_hot + rank)
}

/// The attacker carrying the charge, if any.
fn sab_carrier(sab: &Sabotage) -> Option<uuid::Uuid> {
    sab.charge.as_ref().and_then(|charge| charge.carrier)
}

/// Stand and turn toward `point` at the shared bot turn rate.
fn face(bot: &Player, point: [f32; 3]) -> BotIntent {
    let goal_angle = (point[2] - bot.z).atan2(point[0] - bot.x);
    let diff = (goal_angle - bot.yaw + PI).rem_euclid(2.0 * PI) - PI;
    BotIntent {
        action: Action {
            turn_right: diff > 0.18,
            turn_left: diff < -0.18,
            ..Action::default()
        },
        goal: None,
    }
}

fn objective_eligible(state: &GameState, player: &Player, team: Team) -> bool {
    state.contact_eligible(player)
        && player.contestant()
        && player.role != crate::protocol::Role::Spectator
        && player.team == Some(team)
}

/// Exactly one registered controller takes unclaimed work. Stable identity
/// breaks equal-distance ties independently of player storage order.
fn objective_bot(state: &GameState, team: Team, at: [f32; 3]) -> Option<uuid::Uuid> {
    state
        .players
        .iter()
        .filter(|p| objective_eligible(state, p, team) && state.is_rule_bot(p.id))
        .min_by(|a, b| {
            horizontal(feet(a), at)
                .total_cmp(&horizontal(feet(b), at))
                .then(a.id.cmp(&b.id))
        })
        .map(|p| p.id)
}

/// The site the defence should rotate to: a plant under way, or the site
/// where a defender has seen the attack.
fn hot_site(sab: &Sabotage) -> Option<SiteId> {
    if let Some(hold) = sab.hold.as_ref().filter(|h| h.kind == ProgressKind::Plant) {
        return Some(hold.site);
    }
    sab.bot_contact
}

/// Once a tick before the bots think: the attack's push and the defence's
/// call. Both are sticky for the round and stay off the wire.
pub(super) fn coordinate(state: &GameState, sab: &mut Sabotage, layout: &SabotageLayout) {
    let attackers: Vec<&Player> = state
        .players
        .iter()
        .filter(|p| p.standing() && !p.detached && p.team == Some(Team::Coalition))
        .collect();
    if !sab.bot_push {
        let stage = layout.stages[sab.attack_site.index()][0];
        let site = layout.wire.sites[sab.attack_site.index()].center;
        let gathered = attackers
            .iter()
            .filter(|p| horizontal(feet(p), stage) <= GATHERED)
            .count();
        let late = state.tick.saturating_sub(sab.phase_started) >= PUSH_LATEST_TICKS;
        // Near through a dividing wall is not a foothold. That false signal
        // sent Sector 9's B attack back through Mid Doors before it staged.
        let arena = state.current_arena();
        let near = attackers.iter().any(|p| {
            horizontal(feet(p), site) <= PUSHED
                && crate::combat::line_of_sight(
                    [
                        p.x,
                        p.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(p.campaign, p.ducking),
                        p.z,
                    ],
                    [site[0], site[1] + crate::movement::EYE_HEIGHT, site[2]],
                    &arena.solids,
                )
        });
        let ready = !attackers.is_empty() && gathered + 1 >= attackers.len().max(2);
        sab.bot_push = late || near || ready;
    }
    if sab.bot_contact.is_none() {
        let defenders: Vec<&Player> = state
            .players
            .iter()
            .filter(|p| p.standing() && p.team == Some(Team::Union))
            .collect();
        for site in &layout.wire.sites {
            let seen = attackers.iter().any(|a| {
                horizontal(feet(a), site.center) <= CONTACT_RADIUS
                    && defenders.iter().any(|d| visible(state, d, a))
            });
            if seen {
                sab.bot_contact = Some(site.id);
                break;
            }
        }
    }
}

fn stage_spot(layout: &SabotageLayout, site: SiteId, slot: usize) -> [f32; 3] {
    let spots = &layout.stages[site.index()];
    spots[slot % spots.len()]
}

fn hold_spot(layout: &SabotageLayout, site: SiteId, slot: usize) -> [f32; 3] {
    let spots = &layout.holds[site.index()];
    spots[slot % spots.len()]
}

/// A defender sees an attacker: inside its 120 degree view and past cover.
/// The defence's site call uses the same eyes as the fight.
fn visible(state: &GameState, bot: &Player, target: &Player) -> bool {
    let bearing = (target.z - bot.z).atan2(target.x - bot.x);
    let facing = ((bearing - bot.yaw + PI).rem_euclid(2.0 * PI) - PI).abs();
    let eye = [
        bot.x,
        bot.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(bot.campaign, bot.ducking),
        bot.z,
    ];
    let centre = crate::combat::aim_point_for(
        [target.x, target.y - PLAYER_FLOOR_Y, target.z],
        target.campaign,
        target.ducking,
    );
    facing <= std::f32::consts::FRAC_PI_3
        && crate::combat::line_of_sight(eye, centre, &state.map.arena().solids)
}

/// How far a bot starts a fight: a gun's reach, or arm's length unarmed.
fn reach(bot: &Player) -> f32 {
    if armed(bot) {
        ENGAGE_MAX
    } else {
        4.0
    }
}

/// The nearest pad that would arm or upgrade this bot, within `reach`.
/// `any` accepts any useful weapon; otherwise only a weapon not yet owned.
fn supply(state: &GameState, bot: &Player, reach: f32, any: bool) -> Option<[f32; 3]> {
    if bot.inventory.only().is_some() {
        return None;
    }
    state
        .pickups
        .iter()
        .enumerate()
        // What the bot believes from its own view, never a live pad state.
        .filter(|(index, _)| bot.bot_senses.pad_eta(state, bot, *index) == Some(0))
        .map(|(_, pad)| pad)
        .filter(|pad| pad.claim != SupplyClaim::Personal || !bot.inventory.claimed(&pad.id))
        .filter(|pad| match pad.kind {
            PickupKind::Weapon(weapon) if ranged(weapon) => {
                !bot.inventory.owns(weapon)
                    || (any
                        && weapon
                            .ammo_pool()
                            .is_some_and(|pool| bot.inventory.needs_ammo(pool)))
            }
            _ => false,
        })
        .map(|pad| {
            (
                [pad.x, pad.floor, pad.z],
                horizontal(feet(bot), [pad.x, 0.0, pad.z]),
            )
        })
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(at, _)| at)
}
