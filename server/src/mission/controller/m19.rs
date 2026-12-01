//! Planned Works wire control: ordered objectives, authored jetpack hops and
//! stepping out of a marked strip before it is worked.
use super::*;
use crate::movement::jetpack::{hop_input, hop_landed, HOP_TICKS};
use crate::protocol::{M19MapGeometry, PaverStripState};

/// A hop starts only with this much fuel; a part-empty pack walks instead.
const HOP_FUEL: u16 = 40;
/// Walk-to-launch tolerance before thrust begins.
const LAUNCH_REACH: f32 = 0.45;
/// A launch this far behind the body is a retreat, not the next hop.
const LAUNCH_RETREAT: f32 = 2.0;
/// Margin beyond a strip edge the escape aims for.
const STRIP_CLEARANCE: f32 = 1.2;
/// A dormant guard farther than this does not stop objective travel.
const DISTANT_IDLE: f32 = 12.0;
/// A hostile this far below the roof is another floor. Holding a sightline
/// there leaves the body on the lip, and the shot never arrives.
const ROOF_LOWER_FLOOR: f32 = 2.0;
/// Inside an arrival whose group still stands, close on hostiles this near.
const HUNT_RANGE: f32 = 60.0;
/// A same-floor ammunition pad this close is taken before a roof hop.
/// The dry survey already aims at the west-roof crate from farther away.
/// The hop walk closes that gap; only the last few metres yield to the crate.
const ROOF_AMMO_DETOUR: f32 = 10.0;
/// Vertical slack for that pad. One roof step is inside it; the ground is not.
const ROOF_AMMO_FLOOR: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct HopState {
    /// Index of the hop in flight and the tick it began.
    flying: Option<(usize, u64)>,
    /// Hops abandoned in this attempt; the walking route takes over.
    failed: [bool; crate::protocol::M19_MAX_JET_HOPS],
    attempt: u32,
    /// A gating straggler being hunted, kept until it falls or the objective moves.
    hunt: Option<(Uuid, usize)>,
    /// The side chosen to leave the strip currently stood in.
    exit: StripExit,
    /// Ammunition pad the roof hop yielded to. A stale launch route is
    /// cleared once when this changes, then the walk is allowed to finish.
    ammo_target: Option<[f32; 2]>,
}

/// One chosen way out per stay on a strip. The wall check depends on where
/// the body stands, so re-deciding every tick beside a corner can reverse the
/// escape each step and keep the body inside until it is worked. The choice
/// lasts while the body stays on the same half of the same strip geometry as
/// seen; crossing the centre line, for any reason, decides afresh.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct StripExit {
    /// Owner, origin, the half it was chosen from and the side to cross.
    chosen: Option<(Uuid, [f32; 3], f32, f32)>,
}

impl StripExit {
    pub(super) fn yaw(
        &mut self,
        strips: &[PaverStripState],
        feet: [f32; 3],
        solids: &[Solid],
    ) -> Option<f32> {
        let found = strips.iter().find_map(|strip| {
            let kept = self
                .chosen
                .filter(|(owner, origin, _, _)| *owner == strip.owner_id && *origin == strip.origin)
                .map(|(_, _, half, sign)| (half, sign));
            strip_exit(strip, feet, solids, kept).map(|exit| (strip, exit))
        });
        self.chosen =
            found.map(|(strip, (_, half, sign))| (strip.owner_id, strip.origin, half, sign));
        found.map(|(_, (yaw, _, _))| yaw)
    }
}

/// The direction out of a strip that contains `feet`: across its nearer
/// edge, or the farther one when the nearer side is walled within reach.
#[cfg(test)]
pub(crate) fn strip_escape(
    strip: &PaverStripState,
    feet: [f32; 3],
    solids: &[Solid],
) -> Option<f32> {
    strip_exit(strip, feet, solids, None).map(|(yaw, _, _)| yaw)
}

/// Escape yaw, the half the feet stand in and the side to cross. `kept` is an
/// earlier (half, side) choice, reused only from that same half.
fn strip_exit(
    strip: &PaverStripState,
    feet: [f32; 3],
    solids: &[Solid],
    kept: Option<(f32, f32)>,
) -> Option<(f32, f32, f32)> {
    let forward = [strip.yaw.cos(), strip.yaw.sin()];
    let lateral = [-forward[1], forward[0]];
    let dx = feet[0] - strip.origin[0];
    let dz = feet[2] - strip.origin[2];
    let across = dx * lateral[0] + dz * lateral[1];
    if !strip.contains(feet) {
        return None;
    }
    let side = if across >= 0.0 { 1.0 } else { -1.0 };
    let open = |sign: f32| {
        let reach = strip.half_width - across * sign + STRIP_CLEARANCE;
        let end = [
            feet[0] + lateral[0] * sign * reach,
            feet[1] + 1.0,
            feet[2] + lateral[1] * sign * reach,
        ];
        crate::combat::line_of_sight([feet[0], feet[1] + 1.0, feet[2]], end, solids)
    };
    let kept = kept.filter(|(half, _)| *half == side).map(|(_, sign)| sign);
    let sign = kept.unwrap_or_else(|| {
        if open(side) || !open(-side) {
            side
        } else {
            -side
        }
    });
    Some((
        (lateral[1] * sign).atan2(lateral[0] * sign).rem_euclid(TAU),
        side,
        sign,
    ))
}

use std::f32::consts::TAU;

impl MissionClient {
    pub fn replace_map_with_m19(
        &mut self,
        geometry: Option<&M19MapGeometry>,
        half: f32,
        solids: &[Solid],
        presentation: Option<&MapPresentation>,
    ) -> Result<(), &'static str> {
        let Some(g) = geometry else {
            self.m19_map = None;
            self.m19_points = None;
            self.m19_solids.clear();
            self.m19_pending = false;
            return Ok(());
        };
        if self.geometry.is_some()
            || self.m02_map.is_some()
            || self.m03_map.is_some()
            || self.m04_map.is_some()
            || self.m05_map.is_some()
            || self.m06_map.is_some()
            || self.m07_map.is_some()
            || self.m08_map.is_some()
            || self.m09_map.is_some()
            || self.m10_map.is_some()
            || self.m11_map.is_some()
            || self.m12_map.is_some()
            || self.m13_map.is_some()
            || self.m14_map.is_some()
            || self.m15_map.is_some()
            || self.m16_map.is_some()
            || self.m17_map.is_some()
            || self.m18_map.is_some()
        {
            return Err("M19 cannot share another mission map");
        }
        g.validate(half, solids, presentation)?;
        if let Some(old) = &self.m19_map {
            let mut same = old.clone();
            same.gate_open = g.gate_open;
            if &same != g {
                return Err("M19 static map contract changed");
            }
        }
        let present = presentation.ok_or("M19 presentation missing")?;
        self.m19_points = Some([
            g.stores
                .point(present, solids)
                .ok_or("M19 stores counter missing")?,
            g.departure
                .point(present, solids)
                .ok_or("M19 waterworks hatch missing")?,
        ]);
        self.m19_map = Some(g.clone());
        self.m19_solids = solids.to_vec();
        self.m19_pending = true;
        self.press_down = false;
        Ok(())
    }

    pub(super) fn validate_m19_target(&self, state: &MissionState) -> Result<(), &'static str> {
        let g = self.m19_map.as_ref().ok_or("M19 geometry missing")?;
        let f = state.m19.as_ref().ok_or("M19 facts missing")?;
        let done = f.completed.len();
        let expected = if done < g.objectives.len() {
            Some(g.objectives[done].clone())
        } else if done == g.objectives.len() {
            Some(g.departure_objective())
        } else {
            None
        };
        if f.current != expected || f.gate_open != g.gate_open {
            return Err("M19 objective or gate disagrees with map");
        }
        if let Some(old) = self.state.as_ref().filter(|s| s.id == state.id) {
            let old_f = old.m19.as_ref().ok_or("M19 prior facts missing")?;
            if old.attempt == state.attempt
                && (done < old_f.completed.len()
                    || old_f.challenges.paver_interrupted && !f.challenges.paver_interrupted
                    || old_f.challenges.strip_struck && !f.challenges.strip_struck
                    || old.phase != MissionPhase::Briefing && state.phase == MissionPhase::Briefing)
            {
                return Err("M19 attempt moved backwards");
            }
        }
        Ok(())
    }

    pub(super) fn steer_m19(
        &mut self,
        navigator: &mut Navigator,
        world: &Navigation,
        id: Uuid,
        snapshot: &Snapshot,
        action: Action,
    ) -> Action {
        let Some(me) = snapshot.players.iter().find(|p| p.id == id && p.hp > 0) else {
            return Action::default();
        };
        let feet = [me.x, me.y - PLAYER_FLOOR_Y, me.z];
        let attempt = self.state.as_ref().map_or(0, |s| s.attempt);
        if self.m19_hops.attempt != attempt {
            self.m19_hops = HopState {
                attempt,
                ..HopState::default()
            };
        }
        // A marked strip is the most urgent fact on the floor: step across
        // its nearer edge, still aiming and firing at the chosen target.
        if let Some(yaw) = self
            .m19_hops
            .exit
            .yaw(&snapshot.paver_strips, feet, &self.m19_solids)
        {
            self.m19_hops.flying = None;
            self.press_down = false;
            navigator.clear();
            return Action {
                yaw: Some(yaw),
                forward: true,
                back: false,
                left: false,
                right: false,
                jump: false,
                ..action
            };
        }
        // A dormant guard far down a sightline does not hold the party in
        // place: keep walking the objective while the aim stays on it.
        let distant_idle = action
            .look_at
            .as_ref()
            .and_then(|look| look.player_id)
            .and_then(|target| snapshot.players.iter().find(|p| p.id == target))
            .is_some_and(|target| {
                matches!(
                    target.campaign,
                    Some(crate::protocol::CampaignActor::Hostile {
                        phase: crate::protocol::EnemyPhase::Idle,
                        ..
                    })
                ) && (target.x - me.x).hypot(target.z - me.z) > DISTANT_IDLE
            });
        // A fight yields to a hop whose launch can still be walked. The combat
        // route toward a roof guard steps off the west roof into the gap.
        // The same hold at the workshop lip aims down at a body that has
        // already left the roof. Walk to that floor instead of standing there.
        let lower_floor = self.on_roof_loop()
            && action
                .look_at
                .as_ref()
                .and_then(|look| look.player_id)
                .and_then(|target| snapshot.players.iter().find(|p| p.id == target))
                .is_some_and(|target| feet[1] - (target.y - PLAYER_FLOOR_Y) > ROOF_LOWER_FLOOR);
        // The dry survey reaches the west-roof crate with an empty Flechette,
        // sees it, and aims at it. A ready hop used to discard that aim and
        // fly away. Walk to the crate first. The hop's cached launch route
        // points the other way, so drop it once when the crate becomes the
        // goal. A fight, a health pad and a hop already in the air keep the
        // old priority.
        let ammo_at = (self.on_roof_loop() && self.m19_hops.flying.is_none())
            .then(|| roof_ammo_before_hop(&snapshot.pickups, &action, feet))
            .flatten();
        if let Some(at) = ammo_at {
            let shifted = self
                .m19_hops
                .ammo_target
                .is_none_or(|old| (old[0] - at[0]).hypot(old[1] - at[2]) > 1.0);
            if shifted {
                navigator.clear();
                self.m19_hops.ammo_target = Some([at[0], at[2]]);
            }
        } else {
            self.m19_hops.ammo_target = None;
        }
        let hop_first = ammo_at.is_none() && self.m19_hop_ready(world, feet);
        if action.look_at.is_some()
            && self.m19_hops.flying.is_none()
            && !distant_idle
            && !hop_first
            && !lower_floor
        {
            self.press_down = false;
            return navigator.route_snapshot_with_visibility(
                world,
                id,
                snapshot,
                action,
                true,
                &world.planning_arena().solids,
            );
        }
        let aim = (action.look_at.clone(), action.fire);
        let Some(current) = self
            .state
            .as_ref()
            .and_then(|s| s.m19.as_ref())
            .and_then(|f| f.current.clone())
        else {
            return Action::default();
        };
        match current.action {
            MissionObjectiveAction::Arrival {
                region,
                feet: destination,
            } => {
                self.press_down = false;
                if let Some(mut input) =
                    self.m19_hop(navigator, world, snapshot, id, feet, (&region, destination))
                {
                    // Thrust is the whole hop action. A dry magazine's reload,
                    // and the swap that selects that gun, have to ride along
                    // or the rounds stay in the pool. A loaded kit does not
                    // set reload, so its combat swaps stay off the hop.
                    if action.reload {
                        input.reload = true;
                        input.weapon_swap = action.weapon_swap;
                    }
                    return input;
                }
                // Arrived while the group that gates this objective still
                // stands: close on the nearest living hostile the snapshot
                // shows, and keep that hunt until it falls or the objective moves.
                let objective = self
                    .state
                    .as_ref()
                    .and_then(|s| s.m19.as_ref())
                    .map_or(0, |f| f.completed.len());
                let alive = |target: Uuid| {
                    snapshot
                        .players
                        .iter()
                        .find(|p| p.id == target && p.hp > 0 && me.is_hostile_to(p))
                };
                if self
                    .m19_hops
                    .hunt
                    .is_some_and(|(target, at)| at != objective || alive(target).is_none())
                {
                    self.m19_hops.hunt = None;
                }
                if self.m19_hops.hunt.is_none() && region.contains(feet) {
                    self.m19_hops.hunt = snapshot
                        .players
                        .iter()
                        .filter(|p| {
                            p.hp > 0
                                && me.is_hostile_to(p)
                                && matches!(
                                    p.campaign,
                                    Some(crate::protocol::CampaignActor::Hostile { .. })
                                )
                                && (p.x - feet[0]).hypot(p.z - feet[2]) <= HUNT_RANGE
                        })
                        .min_by(|a, b| {
                            (a.x - feet[0])
                                .hypot(a.z - feet[2])
                                .total_cmp(&(b.x - feet[0]).hypot(b.z - feet[2]))
                        })
                        .map(|p| (p.id, objective));
                }
                let goal = self
                    .m19_hops
                    .hunt
                    .and_then(|(target, _)| alive(target))
                    .map_or(
                        NavigationGoal {
                            feet: destination,
                            combat: false,
                        },
                        // Walk the route to it rather than holding on sight: a
                        // dormant straggler across an open market is visible
                        // long before it is in engagement range, and holding
                        // there would wait on it forever. Inside that range the
                        // combat route above takes over.
                        |p| NavigationGoal {
                            feet: [p.x, p.y - PLAYER_FLOOR_Y, p.z],
                            combat: false,
                        },
                    );
                let mut moved = navigator.steer(
                    world,
                    feet,
                    goal,
                    Action {
                        weapon_swap: action.weapon_swap,
                        ..Action::default()
                    },
                    snapshot.tick,
                    true,
                );
                if aim.0.is_some() {
                    moved.look_at = aim.0;
                    moved.fire = aim.1;
                }
                if action.reload {
                    moved.reload = true;
                }
                moved
            }
            MissionObjectiveAction::Use { target } => {
                let Some(points) = self.m19_points else {
                    return Action::default();
                };
                let point = if current.id == "concourse_stores" {
                    points[0]
                } else {
                    points[1]
                };
                self.steer_m02_use(navigator, world, id, snapshot, action, feet, &target, point)
            }
            MissionObjectiveAction::Shoot { .. } => Action::default(),
        }
    }

    /// Walk to the nearest authored launch that moves toward the objective,
    /// then fly it. A landing inside the objective counts, and so does one
    /// that is strictly closer to the approach than the body is. A hop that
    /// runs out of time is abandoned for walking.
    fn m19_hop(
        &mut self,
        navigator: &mut Navigator,
        world: &Navigation,
        snapshot: &Snapshot,
        id: Uuid,
        feet: [f32; 3],
        objective: (&crate::protocol::Region3, [f32; 3]),
    ) -> Option<Action> {
        let (region, approach) = objective;
        let g = self.m19_map.as_ref()?;
        let fuel = snapshot
            .jetpacks
            .iter()
            .find(|pack| pack.player_id == id)
            .map(|pack| pack.fuel)?;
        let fly = |landing: [f32; 3]| {
            let input = hop_input(
                crate::movement::MoveState {
                    x: feet[0],
                    z: feet[2],
                    y: feet[1],
                    vx: 0.0,
                    vz: 0.0,
                    vy: 0.0,
                    yaw: 0.0,
                },
                landing,
            );
            Action {
                forward: input.forward,
                jump: input.jump,
                yaw: Some(input.yaw),
                ..Action::default()
            }
        };
        if let Some((index, started)) = self.m19_hops.flying {
            let hop = g.jet_hops.get(index)?;
            let arrived = region.contains(feet) || hop_landed(feet, hop.landing);
            if arrived || snapshot.tick.saturating_sub(started) > u64::from(HOP_TICKS) {
                if !arrived {
                    self.m19_hops.failed[index] = true;
                }
                self.m19_hops.flying = None;
                navigator.clear();
                return None;
            }
            return Some(fly(hop.landing));
        }
        let (index, at_launch) = self.m19_reachable_hop(world, feet, region, approach)?;
        let hop = g.jet_hops.get(index)?;
        if at_launch {
            if fuel < HOP_FUEL {
                // Refill on the roof. Walking on toward the objective from
                // here is the drop between the roofs.
                return Some(Action::default());
            }
            self.m19_hops.flying = Some((index, snapshot.tick));
            navigator.clear();
            return Some(fly(hop.landing));
        }
        Some(navigator.steer(
            world,
            feet,
            NavigationGoal {
                feet: hop.launch,
                combat: false,
            },
            Action::default(),
            snapshot.tick,
            true,
        ))
    }
}

impl MissionClient {
    fn on_roof_loop(&self) -> bool {
        self.state
            .as_ref()
            .and_then(|state| state.m19.as_ref())
            .and_then(|facts| facts.current.as_ref())
            .is_some_and(|current| current.id == "roof_loop")
    }

    /// A hop is ready when its launch can be walked from these feet. Combat
    /// steering then stays off that path.
    fn m19_hop_ready(&self, world: &Navigation, feet: [f32; 3]) -> bool {
        let Some(current) = self
            .state
            .as_ref()
            .and_then(|s| s.m19.as_ref())
            .and_then(|f| f.current.as_ref())
        else {
            return false;
        };
        let MissionObjectiveAction::Arrival {
            region,
            feet: approach,
        } = &current.action
        else {
            return false;
        };
        self.m19_reachable_hop(world, feet, region, *approach)
            .is_some()
    }

    /// Nearest useful hop whose launch is where the body stands or can be
    /// walked to. An unreachable launch is left for the ordinary route.
    fn m19_reachable_hop(
        &self,
        world: &Navigation,
        feet: [f32; 3],
        region: &crate::protocol::Region3,
        approach: [f32; 3],
    ) -> Option<(usize, bool)> {
        let g = self.m19_map.as_ref()?;
        let mut masked = self.m19_hops.failed;
        loop {
            let index = choose_m19_hop(
                &g.jet_hops,
                &masked,
                feet,
                region,
                approach,
                self.on_roof_loop(),
            )?;
            let hop = g.jet_hops.get(index)?;
            let at_launch = (feet[0] - hop.launch[0]).hypot(feet[2] - hop.launch[2])
                <= LAUNCH_REACH
                && (feet[1] - hop.launch[1]).abs() <= 0.05;
            if at_launch
                || world
                    .route(feet, hop.launch, crate::navigation::SEARCH_LIMIT)
                    .status
                    == crate::navigation::RouteStatus::Complete
            {
                return Some((index, at_launch));
            }
            masked[index] = true;
        }
    }
}

/// True when the caller is aiming at an available ammunition pad on this
/// floor, close enough that the hop should wait. Player looks, weapon pads
/// and health pads stay on the combat and hop paths.
fn roof_ammo_before_hop(
    pickups: &[crate::protocol::PickupState],
    action: &Action,
    feet: [f32; 3],
) -> Option<[f32; 3]> {
    let look = action.look_at.as_ref()?;
    if look.player_id.is_some() {
        return None;
    }
    let (x, z) = (look.x?, look.z?);
    if (x - feet[0]).hypot(z - feet[2]) > ROOF_AMMO_DETOUR {
        return None;
    }
    pickups
        .iter()
        .any(|pad| {
            pad.available
                && pad.kind == "ammo"
                && (pad.x - x).abs() <= 0.5
                && (pad.z - z).abs() <= 0.5
                && (pad.y - feet[1]).abs() <= ROOF_AMMO_FLOOR
        })
        .then_some([x, feet[1], z])
}

/// The nearest unfailed hop that gets closer to the objective without
/// sending the body back the way it came. Already standing in the region
/// is arrival, not another flight. A landing outside the region counts only
/// on the roof loop, where the gap hop is the way onto the next roof.
fn choose_m19_hop(
    hops: &[crate::protocol::M19JetHop],
    failed: &[bool],
    feet: [f32; 3],
    region: &crate::protocol::Region3,
    approach: [f32; 3],
    allow_nearer_landing: bool,
) -> Option<usize> {
    if region.contains(feet) {
        return None;
    }
    let along = |point: [f32; 3]| (point[0] - approach[0]).hypot(point[2] - approach[2]);
    let here = along(feet);
    let mut best: Option<(usize, f32)> = None;
    for (index, hop) in hops.iter().enumerate() {
        if failed.get(index).copied().unwrap_or(true) {
            continue;
        }
        let progresses = region.contains(hop.landing)
            || (allow_nearer_landing && along(hop.landing) + 0.05 < here);
        let approaches = along(hop.launch) <= here + LAUNCH_RETREAT;
        if !progresses || !approaches {
            continue;
        }
        let distance = (hop.launch[0] - feet[0]).hypot(hop.launch[2] - feet[2]);
        if best.is_none_or(|(_, nearest)| distance < nearest) {
            best = Some((index, distance));
        }
    }
    best.map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_crosses_the_nearer_open_edge_and_ignores_bodies_outside() {
        let strip = PaverStripState {
            owner_id: Uuid::nil(),
            origin: [0.0, 0.0, 0.0],
            yaw: 0.0,
            length: 10.0,
            half_width: 1.6,
            working: false,
            phase_started: 0,
            phase_ends: 30,
        };
        // Strip runs +x; lateral is +z. Nearer edge is +z for a body at z 0.5.
        let yaw = strip_escape(&strip, [5.0, 0.0, 0.5], &[]).unwrap();
        assert!((yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        let yaw = strip_escape(&strip, [5.0, 0.0, -0.5], &[]).unwrap();
        assert!((yaw - 3.0 * std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        // A wall on the nearer side sends the body across the other edge.
        let wall = [Solid::from_center_top(5.0, 2.6, 4.0, 0.2, 4.5)];
        let yaw = strip_escape(&strip, [5.0, 0.0, 0.5], &wall).unwrap();
        assert!((yaw - 3.0 * std::f32::consts::FRAC_PI_2).abs() < 1e-4);
        for outside in [
            [5.0, 0.0, 2.0],
            [-1.0, 0.0, 0.0],
            [11.0, 0.0, 0.0],
            [5.0, 1.0, 0.0],
        ] {
            assert!(strip_escape(&strip, outside, &[]).is_none(), "{outside:?}");
        }
    }

    /// Recorded market geometry (#487, seed 42 deliberate/Standard attempt 3,
    /// ticks 4195 to 4227): a stall corner sits just past the nearer edge.
    /// The per-tick side choice flipped as the body moved, so it never left.
    fn market_corner() -> (PaverStripState, crate::movement::Arena) {
        let strip = PaverStripState {
            owner_id: Uuid::from_u128(0x1b),
            origin: [13.326_842, 0.0, 32.135_853],
            yaw: 2.191_645_9,
            length: 6.0,
            half_width: 1.6,
            working: false,
            phase_started: 4190,
            phase_ends: 4224,
        };
        let stall = Solid {
            min_x: 14.0,
            max_x: 20.0,
            min_z: 35.0,
            max_z: 35.6,
            bottom: 0.0,
            top: 3.2,
        };
        (
            strip,
            crate::movement::Arena {
                half: 64.0,
                solids: vec![stall],
            },
        )
    }

    fn walk_out(
        mut choose: impl FnMut(&PaverStripState, [f32; 3], &[Solid]) -> Option<f32>,
    ) -> Option<usize> {
        use crate::movement::{live_step, MoveInput, MoveState, ACTOR_REFERENCE_SPEED};
        let (strip, arena) = market_corner();
        let mut body = MoveState {
            x: 12.63,
            y: 0.0,
            z: 34.68,
            vx: 0.0,
            vz: 0.0,
            vy: 0.0,
            yaw: 0.0,
        };
        // The fighter keeps aiming at the Paver and strafes: ordinary keys
        // nearest the escape direction in that fixed facing.
        let facing = (31.4_f32 - 34.68).atan2(13.9 - 12.63).rem_euclid(TAU);
        for step in 0..34 {
            let Some(yaw) = choose(&strip, [body.x, body.y, body.z], &arena.solids) else {
                return Some(step);
            };
            let keys = [
                (true, false, false, false),
                (false, true, false, false),
                (false, false, true, false),
                (false, false, false, true),
                (true, false, true, false),
                (true, false, false, true),
                (false, true, true, false),
                (false, true, false, true),
            ];
            let input = |k: (bool, bool, bool, bool)| MoveInput {
                forward: k.0,
                back: k.1,
                left: k.2,
                right: k.3,
                yaw: facing,
                ..Default::default()
            };
            let score = |k: &(bool, bool, bool, bool)| {
                let (dx, dz) = crate::movement::wish_dir(&input(*k), facing);
                dx * yaw.cos() + dz * yaw.sin()
            };
            let best = keys
                .into_iter()
                .max_by(|a, b| score(a).total_cmp(&score(b)))
                .unwrap();
            body = live_step(body, &input(best), ACTOR_REFERENCE_SPEED, 0.05, &arena);
        }
        None
    }

    #[test]
    fn escape_beside_a_corner_leaves_before_the_strip_is_worked() {
        // Re-deciding the side every tick reproduces the recorded stay.
        assert_eq!(walk_out(strip_escape), None);
        let mut exit = StripExit::default();
        let left =
            walk_out(|strip, feet, solids| exit.yaw(std::slice::from_ref(strip), feet, solids));
        assert!(left.is_some_and(|step| step <= 8), "{left:?}");
        assert_eq!(exit, StripExit::default(), "leaving forgets the choice");
    }

    #[test]
    fn a_kept_exit_belongs_to_one_strip_geometry() {
        let (strip, arena) = market_corner();
        let mut exit = StripExit::default();
        let feet = [12.63, 0.0, 34.68];
        let first = exit.yaw(&[strip], feet, &arena.solids).unwrap();
        // From a spot where a fresh check would choose the far edge, the
        // stay keeps its first side.
        let later = [12.86, 0.0, 34.76];
        assert_ne!(strip_escape(&strip, later, &arena.solids), Some(first));
        assert_eq!(exit.yaw(&[strip], later, &arena.solids), Some(first));
        // A new preparation at another origin decides afresh.
        let mut moved = strip;
        moved.origin[0] += 0.5;
        assert_eq!(
            exit.yaw(&[moved], later, &arena.solids),
            strip_escape(&moved, later, &arena.solids)
        );
    }

    #[test]
    fn the_roof_hops_are_taken_nearest_launch_first_and_the_gallery_hop_stays_the_stair() {
        use crate::protocol::{M19JetHop, Region3};
        let hops = [
            M19JetHop {
                launch: [-49.0, 1.5, -14.5],
                landing: [-49.0, 4.5, -6.0],
            },
            M19JetHop {
                launch: [-3.0, 6.0, 45.0],
                landing: [5.5, 6.5, 45.0],
            },
            M19JetHop {
                launch: [23.0, 6.5, 44.0],
                landing: [28.5, 6.0, 45.0],
            },
        ];
        let failed = [false; 4];
        let roof = Region3 {
            min: [26.6, 0.0, 38.6],
            max: [45.4, 7.0, 51.4],
        };
        let stair = Region3 {
            min: [-58.0, 4.3, -7.6],
            max: [-36.0, 6.5, 2.0],
        };
        let roof_approach = [36.0, 0.0, 45.0];
        // On the tanks, and again at the west-roof launch, the gap hop is
        // nearer than the workshop hop. The gallery hop points the wrong way.
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [-36.0, 6.0, 26.0],
                &roof,
                roof_approach,
                true
            ),
            Some(1)
        );
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [-3.0, 6.0, 45.0],
                &roof,
                roof_approach,
                true
            ),
            Some(1)
        );
        // A step past that launch, still on the west roof, does not abandon
        // the gap for the workshop launch across it.
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [-2.4, 6.0, 45.0],
                &roof,
                roof_approach,
                true
            ),
            Some(1)
        );
        // After the gap, the workshop hop is the one ahead. The gap launch
        // is behind and is not flown again.
        assert_eq!(
            choose_m19_hop(&hops, &failed, [6.0, 6.5, 45.0], &roof, roof_approach, true),
            Some(2)
        );
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [30.0, 6.0, 45.0],
                &roof,
                roof_approach,
                true
            ),
            None
        );
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [-49.0, 1.5, -14.5],
                &stair,
                [-49.0, 4.5, -6.0],
                false
            ),
            Some(0)
        );
        // The roof chain is not a shortcut through the market. A body still
        // south of that objective keeps the ground route.
        let market = Region3 {
            min: [8.0, 0.0, 16.0],
            max: [40.0, 4.0, 36.0],
        };
        assert_eq!(
            choose_m19_hop(
                &hops,
                &failed,
                [2.5, 0.0, -14.0],
                &market,
                [18.0, 0.0, 24.0],
                false
            ),
            None
        );
    }

    #[test]
    fn roof_ammo_wait_is_a_near_same_floor_crate_and_nothing_else() {
        let pad = |kind: &str, x, y, z, available| crate::protocol::PickupState {
            claim: crate::protocol::SupplyClaim::Contested,
            pool: Some(crate::protocol::AmmoPool::Bullets),
            id: "roof_bullets".into(),
            kind: kind.into(),
            weapon: String::new(),
            amount: Some(40),
            x,
            y,
            z,
            available,
            dropped: false,
        };
        let aim = |x, y, z| Action {
            look_at: Some(LookAt {
                x: Some(x),
                y: Some(y),
                z: Some(z),
                player_id: None,
            }),
            ..Action::default()
        };
        let feet = [-7.0, 6.0, 43.4];
        let bullets = pad("ammo", -8.0, 6.0, 48.0, true);
        assert_eq!(
            roof_ammo_before_hop(std::slice::from_ref(&bullets), &aim(-8.0, 6.0, 48.0), feet),
            Some([-8.0, 6.0, 48.0])
        );
        // Seen from the tank roof, and still not a reason to leave that route.
        assert_eq!(
            roof_ammo_before_hop(
                std::slice::from_ref(&bullets),
                &aim(-8.0, 6.0, 48.0),
                [-36.0, 6.0, 25.5]
            ),
            None
        );
        assert_eq!(
            roof_ammo_before_hop(
                &[pad("ammo", -8.0, 6.0, 48.0, false)],
                &aim(-8.0, 6.0, 48.0),
                feet
            ),
            None
        );
        assert_eq!(
            roof_ammo_before_hop(
                &[pad("health", -8.0, 6.0, 48.0, true)],
                &aim(-8.0, 6.0, 48.0),
                feet
            ),
            None
        );
        assert_eq!(
            roof_ammo_before_hop(
                &[pad("weapon", -8.0, 6.0, 48.0, true)],
                &aim(-8.0, 6.0, 48.0),
                feet
            ),
            None
        );
        assert_eq!(
            roof_ammo_before_hop(
                &[pad("ammo", -8.0, 0.0, 48.0, true)],
                &aim(-8.0, 0.0, 48.0),
                feet
            ),
            None
        );
        let mut fight = aim(-8.0, 6.0, 48.0);
        fight.look_at.as_mut().unwrap().player_id = Some(Uuid::nil());
        assert_eq!(roof_ammo_before_hop(&[bullets], &fight, feet), None);
        assert_eq!(
            roof_ammo_before_hop(
                &[pad("ammo", -8.0, 6.0, 48.0, true)],
                &Action::default(),
                feet
            ),
            None
        );
        let edge = pad("ammo", 0.0, 6.0, 0.0, true);
        assert_eq!(
            roof_ammo_before_hop(
                std::slice::from_ref(&edge),
                &aim(0.0, 6.0, 0.0),
                [0.0, 6.0, 10.0]
            ),
            Some([0.0, 6.0, 0.0])
        );
        assert_eq!(
            roof_ammo_before_hop(&[edge], &aim(0.0, 6.0, 0.0), [0.0, 6.0, 10.1]),
            None
        );
    }
}
