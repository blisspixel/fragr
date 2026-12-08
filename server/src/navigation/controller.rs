//! Route memory and discrete movement intent, shared by local controllers.

use super::{Navigation, RouteStatus, SEARCH_LIMIT};
use crate::combat::{line_of_sight, FIGHTER_HEIGHT};
use crate::movement::{Solid, EYE_HEIGHT, STEP_UP};
use crate::protocol::{Action, Snapshot};
use crate::sim::PLAYER_FLOOR_Y;
use std::collections::VecDeque;
use uuid::Uuid;

#[cfg(test)]
mod stalled_observations;

/// Ticks of observed immobility in contact before the later body yields.
const YIELD_STALL_TICKS: u32 = 20;
/// How long a yielding body keeps backing away before it routes again.
const YIELD_LEASE_TICKS: u64 = 15;

#[derive(Debug, Clone, Copy)]
pub struct NavigationGoal {
    pub feet: [f32; 3],
    pub combat: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Navigator {
    points: VecDeque<[f32; 3]>,
    destination: Option<[f32; 3]>,
    last_position: Option<[f32; 3]>,
    last_tick: u64,
    next_search_tick: u64,
    stalled_ticks: u32,
    avoidance_side: i8,
    avoidance_until: u64,
    avoidance_position: Option<[f32; 3]>,
    avoidance_tick: u64,
    avoidance_stalled: u32,
    avoidance_motion: Option<[bool; 4]>,
    reanchor_after_escape: bool,
    crowd_obstacles: Vec<Solid>,
    crowd_keys: Vec<String>,
    crowd_obstacles_until: u64,
}

impl Navigator {
    /// Current destination and next waypoint, for route diagnostics.
    #[cfg(test)]
    pub(crate) fn debug_route(&self) -> (Option<[f32; 3]>, Option<[f32; 3]>, usize) {
        (
            self.destination,
            self.points.front().copied(),
            self.points.len(),
        )
    }
}

impl Navigation {
    pub(crate) fn planning_arena(&self) -> &crate::movement::Arena {
        &self.arena
    }
}

impl Navigator {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Resolve a wire controller's target without a second map or aim model.
    pub fn steer_snapshot(
        &mut self,
        world: &Navigation,
        id: Uuid,
        snapshot: &Snapshot,
        action: Action,
    ) -> Action {
        self.steer_snapshot_with_budget(world, id, snapshot, action, true)
    }

    pub fn steer_snapshot_with_budget(
        &mut self,
        world: &Navigation,
        id: Uuid,
        snapshot: &Snapshot,
        action: Action,
        allow_search: bool,
    ) -> Action {
        self.steer_snapshot_with_visibility(
            world,
            id,
            snapshot,
            action,
            allow_search,
            &world.arena.solids,
        )
    }

    /// Keep immutable route topology while checking combat against live cover.
    // The same steering pass needs its existing search budget and physical LOS
    // inputs together; a second controller would duplicate route memory.
    #[allow(clippy::too_many_arguments)]
    pub fn steer_snapshot_with_visibility(
        &mut self,
        world: &Navigation,
        id: Uuid,
        snapshot: &Snapshot,
        action: Action,
        allow_search: bool,
        visibility: &[Solid],
    ) -> Action {
        let arena = Self::snapshot_arena(world, snapshot, visibility);
        let steered = self.route_snapshot_with_visibility(
            world,
            id,
            snapshot,
            action,
            allow_search,
            &arena.solids,
        );
        let bodies = Self::snapshot_bodies(snapshot);
        self.avoid_bodies(&arena, id, &bodies, steered, snapshot.tick)
    }

    /// Route and local avoidance must share the same observed vehicle hulls.
    pub(crate) fn snapshot_arena(
        world: &Navigation,
        snapshot: &Snapshot,
        visibility: &[Solid],
    ) -> crate::movement::Arena {
        let mut arena = crate::movement::Arena {
            half: world.arena.half,
            solids: visibility.to_vec(),
        };
        arena
            .solids
            .extend(snapshot.vehicles.iter().map(crate::vehicles::hull));
        arena
    }

    pub(crate) fn snapshot_bodies(
        snapshot: &Snapshot,
    ) -> Vec<crate::movement::contact::ContactBody> {
        snapshot
            .players
            .iter()
            .filter(|p| p.collidable && p.hp > 0)
            .map(|p| {
                let from = crate::movement::MoveState {
                    x: p.x,
                    y: p.y - PLAYER_FLOOR_Y,
                    z: p.z,
                    vx: 0.0,
                    vz: 0.0,
                    vy: 0.0,
                    yaw: p.yaw,
                };
                crate::movement::contact::ContactBody {
                    key: p.id.to_string(),
                    from,
                    proposed: from,
                    height: crate::combat::body_height(p.campaign, p.ducking),
                    radius: crate::movement::RADIUS,
                    jump: false,
                }
            })
            .collect()
    }

    /// Session supplies its one authoritative body scene after resolving routes;
    /// external readers use the snapshot wrapper for the same local avoidance.
    #[allow(clippy::too_many_arguments)]
    pub fn route_snapshot_with_visibility(
        &mut self,
        world: &Navigation,
        id: Uuid,
        snapshot: &Snapshot,
        action: Action,
        allow_search: bool,
        visibility: &[Solid],
    ) -> Action {
        let Some(me) = snapshot.players.iter().find(|player| player.id == id) else {
            self.clear();
            return action;
        };
        let Some(aim) = &action.look_at else {
            self.points.clear();
            return action;
        };
        let from = [me.x, me.y - PLAYER_FLOOR_Y, me.z];
        let goal = if let Some(target) = aim.player_id.and_then(|id| {
            snapshot
                .players
                .iter()
                .find(|player| player.id == id && me.is_hostile_to(player))
        }) {
            if crate::combat::is_flying(target.campaign) && !action.forward {
                let origin = [from[0], from[1] + EYE_HEIGHT, from[2]];
                let centre = [
                    target.x,
                    target.y - PLAYER_FLOOR_Y + crate::combat::target_height(target.campaign) * 0.5,
                    target.z,
                ];
                if line_of_sight(origin, centre, visibility) {
                    self.clear();
                    return action;
                }
            }
            NavigationGoal {
                feet: [
                    target.x,
                    target.y - PLAYER_FLOOR_Y
                        + if crate::combat::is_flying(target.campaign) {
                            (crate::combat::target_height(target.campaign) - FIGHTER_HEIGHT) * 0.5
                        } else {
                            0.0
                        },
                    target.z,
                ],
                combat: true,
            }
        } else if let (Some(x), Some(z)) = (aim.x, aim.z) {
            let Some(floor) = world.coordinate_floor([x, aim.y.unwrap_or(from[1] + EYE_HEIGHT), z])
            else {
                self.points.clear();
                return Action::default();
            };
            NavigationGoal {
                feet: [x, floor, z],
                combat: false,
            }
        } else {
            return action;
        };
        self.steer_with_visibility(
            world,
            from,
            goal,
            action,
            snapshot.tick,
            allow_search,
            visibility,
        )
    }

    /// Local ordinary input around occupied routes and observed static corners.
    /// Every candidate uses map integration and the shared contact solver with
    /// immutable current bodies. A stalled retreat can request a bounded detour.
    pub fn avoid_bodies(
        &mut self,
        arena: &crate::movement::Arena,
        id: Uuid,
        bodies: &[crate::movement::contact::ContactBody],
        mut action: Action,
        tick: u64,
    ) -> Action {
        let key = id.to_string();
        let Some(me) = bodies.iter().find(|b| b.key == key) else {
            return action;
        };
        if tick >= self.crowd_obstacles_until {
            self.crowd_keys.clear();
            self.crowd_obstacles.clear();
        } else {
            self.crowd_keys.retain(|key| {
                bodies.iter().any(|body| {
                    body.key == *key
                        && body.from.y + body.height > me.from.y
                        && me.from.y + me.height > body.from.y
                        && line_of_sight(
                            [me.from.x, me.from.y + EYE_HEIGHT, me.from.z],
                            [body.from.x, body.from.y + body.height * 0.5, body.from.z],
                            &arena.solids,
                        )
                })
            });
            self.crowd_obstacles = bodies
                .iter()
                .filter(|body| self.crowd_keys.contains(&body.key))
                .map(body_obstacle)
                .collect();
        }
        // Cached grid waypoints can lie inside an occupied body. Keep the final
        // goal, but advance intermediate occupied points within this local
        // neighbourhood so a successful pass does not turn back into its peer.
        let mut advanced = false;
        while self.points.len() > 1 {
            let point = *self.points.front().unwrap();
            let occupied = bodies.iter().any(|b| {
                b.key != key
                    && point[1] + me.height > b.from.y
                    && b.from.y + b.height > point[1]
                    && (point[0] - b.from.x).hypot(point[2] - b.from.z) < me.radius + b.radius + 0.2
            });
            if !occupied || (point[0] - me.from.x).hypot(point[2] - me.from.z) > 2.0 {
                break;
            }
            if !self.points.get(1).is_some_and(|next| {
                Navigation::walkable_in(arena, [me.from.x, me.from.y, me.from.z], *next)
            }) {
                break;
            }
            self.points.pop_front();
            advanced = true;
        }
        if advanced && action.look_at.is_none() {
            if let Some(point) = self.points.front() {
                let path_yaw = (point[2] - me.from.z).atan2(point[0] - me.from.x);
                if action.pitch.is_some() {
                    if let Some(look_yaw) = action.yaw {
                        project_move_keys(&mut action, path_yaw, look_yaw);
                    }
                } else {
                    action.yaw = Some(path_yaw);
                }
            }
        }
        if !(action.forward || action.back || action.left || action.right) || action.jump {
            self.avoidance_stalled = 0;
            self.avoidance_position = None;
            self.avoidance_motion = None;
            return action;
        }
        let yaw = action.yaw.unwrap_or(me.from.yaw);
        let input = crate::movement::MoveInput {
            forward: action.forward,
            back: action.back,
            left: action.left,
            right: action.right,
            jump: false,
            dodge: false,
            yaw,
            speed_scale: 1.0,
        };
        let wanted = crate::movement::live_step_with_height(
            me.from,
            &input,
            crate::movement::ACTOR_REFERENCE_SPEED,
            0.05,
            arena,
            me.height,
        );
        let mut dx = wanted.x - me.from.x;
        let mut dz = wanted.z - me.from.z;
        let neighbours: Vec<_> = bodies
            .iter()
            .filter(|b| {
                b.key != key
                    && (b.from.x - me.from.x).hypot(b.from.z - me.from.z) < 2.5
                    && b.from.y + b.height > me.from.y
                    && me.from.y + me.height > b.from.y
            })
            .cloned()
            .collect();
        let recovering_static = self.avoidance_motion.is_some() && tick < self.avoidance_until;
        if !recovering_static {
            self.avoidance_motion = None;
            if self.reanchor_after_escape {
                self.points.clear();
                self.next_search_tick = tick;
                self.reanchor_after_escape = false;
            }
        }
        if tick != self.avoidance_tick {
            // Wire readers can receive a newer snapshot after intervening ones
            // were coalesced. Require six observed stationary positions, while
            // tolerating at most three missed ticks between observations.
            // Duplicate, reversed and stale clocks do not add evidence.
            self.avoidance_stalled = if tick > self.avoidance_tick
                && tick <= self.avoidance_tick.saturating_add(4)
                && self.avoidance_position.is_some_and(|previous| {
                    distance(previous, [me.from.x, me.from.y, me.from.z]) < 0.02
                }) {
                self.avoidance_stalled.saturating_add(1)
            } else {
                0
            };
            self.avoidance_position = Some([me.from.x, me.from.y, me.from.z]);
            self.avoidance_tick = tick;
        }
        let stalled = self.avoidance_stalled >= 6;
        // Wire rounding can put an observed body just outside a door jamb
        // while its authoritative position still touches it. A clear local
        // forecast must not erase consecutive observed immobility.
        let rounded_edge = stalled
            && arena.solids.iter().any(|solid| {
                solid.top > me.from.y + STEP_UP
                    && solid.bottom < me.from.y + me.height - crate::movement::CONTACT_EPSILON
                    && solid.blocks(
                        wanted.x,
                        wanted.z,
                        me.radius + 1.0 / crate::protocol::quantize::POSITION_SCALE,
                    )
            });
        let static_obstructed = dx.hypot(dz) < 0.01 || rounded_edge;
        if neighbours.is_empty() && !static_obstructed && !recovering_static {
            return action;
        }
        if dx.hypot(dz) < 0.01 {
            if !stalled && !recovering_static {
                return action;
            }
            // A repeatedly blocked corner still has an ordinary wished
            // direction. Use it only after observed immobility for recovery
            // scoring; every candidate retains map/contact integration.
            let (wish_x, wish_z) = crate::movement::wish_dir(&input, yaw);
            dx = wish_x * crate::movement::ACTOR_REFERENCE_SPEED * 0.05;
            dz = wish_z * crate::movement::ACTOR_REFERENCE_SPEED * 0.05;
        }
        let length = dx.hypot(dz);
        if length < 0.01 {
            return action;
        }
        let grounded = me.from.vy.abs() < 0.001
            && (me.from.y - arena.support_height(me.from.x, me.from.z, me.from.y)).abs() < 0.001;
        let forecast = |candidate: &Action| -> Option<[f32; 2]> {
            let mut pose = me.from;
            for _ in 0..6 {
                let proposed = crate::movement::live_step_with_height(
                    pose,
                    &crate::movement::MoveInput {
                        forward: candidate.forward,
                        back: candidate.back,
                        left: candidate.left,
                        right: candidate.right,
                        jump: false,
                        dodge: false,
                        yaw,
                        speed_scale: 1.0,
                    },
                    crate::movement::ACTOR_REFERENCE_SPEED,
                    0.05,
                    arena,
                    me.height,
                );
                if (proposed.y - pose.y).abs() > STEP_UP + 0.001 {
                    return None;
                }
                let mut scene = neighbours.clone();
                scene.push(crate::movement::contact::ContactBody {
                    key: key.clone(),
                    from: pose,
                    proposed,
                    height: me.height,
                    radius: me.radius,
                    jump: false,
                });
                let moved = crate::movement::contact::resolve(&scene, 0.05, arena)
                    .pop()
                    .unwrap_or(pose);
                if (moved.y - pose.y).abs() > STEP_UP + 0.001 || (grounded && moved.vy < -0.001) {
                    return None;
                }
                pose = moved;
            }
            Some([pose.x - me.from.x, pose.z - me.from.z])
        };
        let Some(original) = forecast(&action) else {
            // Preserve a deliberate route drop before any remembered escape.
            if recovering_static {
                self.avoidance_motion = None;
                self.avoidance_until = 0;
            }
            return action;
        };
        if recovering_static {
            if let Some([forward, back, left, right]) = self.avoidance_motion {
                let mut continued = action.clone();
                continued.forward = forward;
                continued.back = back;
                continued.left = left;
                continued.right = right;
                if forecast(&continued).is_some_and(|delta| delta[0].hypot(delta[1]) > 0.08) {
                    return continued;
                }
            }
            self.avoidance_motion = None;
        }
        // Bodies that push into each other from several sides can each find
        // a sidestep that the others' simultaneous moves cancel, and stay
        // wedged indefinitely. After a second of observed immobility in
        // contact, the body with the later id yields: it backs away from the
        // earliest neighbour for a short lease, so one body always proceeds.
        if self.avoidance_stalled >= YIELD_STALL_TICKS {
            let contact = me.radius * 2.0 + 0.3;
            let leader = neighbours
                .iter()
                .filter(|b| {
                    b.key < key && (b.from.x - me.from.x).hypot(b.from.z - me.from.z) < contact
                })
                .min_by(|a, b| a.key.cmp(&b.key));
            if let Some(leader) = leader {
                let away = [me.from.x - leader.from.x, me.from.z - leader.from.z];
                let mut best: Option<(f32, Action)> = None;
                for (forward, back, left, right) in [
                    (false, true, false, false),
                    (false, true, true, false),
                    (false, true, false, true),
                    (false, false, true, false),
                    (false, false, false, true),
                    (true, false, true, false),
                    (true, false, false, true),
                    (true, false, false, false),
                ] {
                    let mut candidate = action.clone();
                    candidate.forward = forward;
                    candidate.back = back;
                    candidate.left = left;
                    candidate.right = right;
                    let Some(moved) = forecast(&candidate) else {
                        continue;
                    };
                    let apart = moved[0] * away[0] + moved[1] * away[1];
                    if moved[0].hypot(moved[1]) > 0.08
                        && apart > 0.0
                        && best
                            .as_ref()
                            .is_none_or(|(score, _)| apart > *score + 0.001)
                    {
                        best = Some((apart, candidate));
                    }
                }
                if let Some((_, yielded)) = best {
                    self.avoidance_motion =
                        Some([yielded.forward, yielded.back, yielded.left, yielded.right]);
                    self.avoidance_until = tick.saturating_add(YIELD_LEASE_TICKS);
                    return yielded;
                }
            }
        }
        let progress = (original[0] * dx + original[1] * dz) / length;
        if progress >= length * 5.0 && !stalled {
            self.avoidance_until = 0;
            return action;
        }
        // Preserve a chosen side across successive contact ticks. Both facing
        // actors initially prefer their own right, giving a consistent pass.
        let side = if tick < self.avoidance_until {
            self.avoidance_side
        } else {
            1
        };
        let mut best = action.clone();
        // A static-neighbour forecast can look clear even when simultaneous
        // ordinary movers cancel each other. Real consecutive immobility must
        // permit a supported lateral escape rather than reusing that forecast.
        let mut best_score = if stalled { 0.0 } else { progress };
        // Leave a touching earlier body's tie-break to the established yield
        // lease. Starting a crowd escape first would postpone that decision.
        let awaiting_yield = neighbours.iter().any(|body| {
            body.key < key
                && (body.from.x - me.from.x).hypot(body.from.z - me.from.z) < me.radius * 2.0 + 0.3
        });
        let escaping = stalled && (static_obstructed || (progress < 0.08 && !awaiting_yield));
        for (forward, back, left, right) in [
            (true, false, false, true),
            (false, false, false, true),
            (true, false, true, false),
            (false, false, true, false),
            (false, true, false, true),
            (false, true, true, false),
            (false, true, false, false),
        ] {
            let mut candidate = action.clone();
            candidate.forward = forward;
            candidate.back = back;
            candidate.left = left;
            candidate.right = right;
            let Some(accepted) = forecast(&candidate) else {
                continue;
            };
            let along = (accepted[0] * dx + accepted[1] * dz) / length;
            let lateral = (accepted[0] * -dz + accepted[1] * dx) / length;
            let preferred = if (right && side > 0) || (left && side < 0) {
                0.025
            } else {
                0.0
            };
            let score = if escaping {
                // A corner or a gap between stationary people can require
                // stepping back before passing. Reward supported escape,
                // while preserving combat aim and the finite recovery lease.
                along * 0.15
                    + lateral.abs() * 0.35
                    + accepted[0].hypot(accepted[1]) * 0.75
                    + preferred
            } else {
                along + lateral.abs() * 0.35 + preferred
            };
            if score > best_score + 0.01 && accepted[0].hypot(accepted[1]) > 0.08 {
                best_score = score;
                best = candidate;
            }
        }
        if best.left != action.left
            || best.right != action.right
            || best.forward != action.forward
            || best.back != action.back
        {
            self.avoidance_side = if best.right { 1 } else { -1 };
            self.avoidance_until = tick.saturating_add(12);
            if escaping {
                self.avoidance_motion = Some([best.forward, best.back, best.left, best.right]);
                if !neighbours.is_empty() {
                    // Re-anchor after retreating from a crowded waypoint;
                    // retaining the point beyond the bodies repeats the pinch.
                    self.reanchor_after_escape = true;
                    self.crowd_keys = bodies
                        .iter()
                        .filter(|body| {
                            body.key != key
                                && (body.from.x - me.from.x).hypot(body.from.z - me.from.z) < 6.0
                                && body.from.y + body.height > me.from.y
                                && me.from.y + me.height > body.from.y
                                && line_of_sight(
                                    [me.from.x, me.from.y + EYE_HEIGHT, me.from.z],
                                    [body.from.x, body.from.y + body.height * 0.5, body.from.z],
                                    &arena.solids,
                                )
                        })
                        .take(16)
                        .map(|body| body.key.clone())
                        .collect();
                    self.crowd_obstacles = bodies
                        .iter()
                        .filter(|body| self.crowd_keys.contains(&body.key))
                        .map(body_obstacle)
                        .collect();
                    self.crowd_obstacles_until = tick.saturating_add(100);
                }
            }
        }
        best
    }

    pub fn steer(
        &mut self,
        world: &Navigation,
        from: [f32; 3],
        goal: NavigationGoal,
        action: Action,
        tick: u64,
        allow_search: bool,
    ) -> Action {
        self.steer_with_visibility(
            world,
            from,
            goal,
            action,
            tick,
            allow_search,
            &world.arena.solids,
        )
    }

    // Preserve the existing steering inputs while separating physical cover
    // from cached topology; this is the sole shared movement controller.
    #[allow(clippy::too_many_arguments)]
    pub fn steer_with_visibility(
        &mut self,
        world: &Navigation,
        from: [f32; 3],
        goal: NavigationGoal,
        mut action: Action,
        tick: u64,
        allow_search: bool,
        visibility: &[Solid],
    ) -> Action {
        if tick < self.last_tick
            || self
                .last_position
                .is_some_and(|last| distance(last, from) > 8.0)
        {
            self.clear();
        }
        // Runtime cover appends vehicle hulls to the immutable map. Moving
        // campaign worlds may replace solids, so retain a safe fallback there.
        let mut obstacles: std::borrow::Cow<'_, [Solid]> =
            if visibility.starts_with(&world.arena.solids) {
                std::borrow::Cow::Borrowed(&visibility[world.arena.solids.len()..])
            } else {
                std::borrow::Cow::Owned(
                    visibility
                        .iter()
                        .filter(|solid| !world.arena.solids.contains(solid))
                        .copied()
                        .collect(),
                )
            };
        if tick >= self.crowd_obstacles_until {
            self.crowd_obstacles.clear();
        } else if !goal.combat {
            // A supported retreat is only useful if the next route goes around
            // the bodies that caused it. Reuse bounded obstacle filtering on
            // cached topology, retaining close contacts for at most five seconds.
            obstacles.to_mut().extend(
                self.crowd_obstacles
                    .iter()
                    .filter(|body| {
                        !body.blocks(goal.feet[0], goal.feet[2], crate::movement::RADIUS + 0.2)
                    })
                    .copied(),
            );
        }
        if tick > self.last_tick {
            self.stalled_ticks = if self
                .last_position
                .is_some_and(|last| distance(last, from) < 0.02)
                && !self.points.is_empty()
            {
                self.stalled_ticks.saturating_add(1)
            } else {
                0
            };
        }
        self.last_position = Some(from);
        self.last_tick = tick;
        // Preserve explicit 3D combat aim (`yaw` + `pitch`) both when walking
        // to a non-combat destination (pad/flag/capture point) AND when
        // detouring around waist-high cover or ledges with a visible combat
        // target in sight. Occluded combat goals (`goal.combat && !visible`)
        // still clear fire and steer along the route.
        let visible = goal.combat
            && line_of_sight(
                [from[0], from[1] + EYE_HEIGHT, from[2]],
                [
                    goal.feet[0],
                    goal.feet[1] + FIGHTER_HEIGHT * 0.5,
                    goal.feet[2],
                ],
                visibility,
            );
        let preserve_aim =
            (visible || !goal.combat) && action.yaw.is_some() && action.pitch.is_some();
        if !preserve_aim {
            action.fire &= visible;
        }
        if visible && !action.forward {
            self.points.clear();
            return action;
        }
        let Some(floor) = world.floor_below(goal.feet) else {
            self.points.clear();
            return action;
        };
        let destination = [goal.feet[0], floor, goal.feet[2]];
        if visible
            && !self.points.is_empty()
            && tick.is_multiple_of(4)
            && distance(from, destination) <= 32.0
            && world.walkable(from, destination)
            && Navigation::obstacle_clear(from, destination, &obstacles)
        {
            self.points.clear();
            return action;
        }
        if self.points.is_empty() && visible {
            // Stay with the personality controller while its immediate approach
            // is walkable. Only route when cover or a ledge calls for a detour.
            let length = distance(from, destination);
            let fraction = (0.75 / length.max(0.001)).min(1.0);
            let mut probe = [
                from[0] + (destination[0] - from[0]) * fraction,
                from[1],
                from[2] + (destination[2] - from[2]) * fraction,
            ];
            probe[1] = world.floor_below(probe).unwrap_or(from[1]);
            if world.walkable(from, probe) && Navigation::obstacle_clear(from, probe, &obstacles) {
                return action;
            }
        }
        let changed = self.destination.is_none_or(|old| {
            distance(old, destination) > 4.0 || (old[1] - destination[1]).abs() > STEP_UP
        });
        let blocked = self
            .points
            .front()
            .is_some_and(|point| !Navigation::obstacle_clear(from, *point, &obstacles));
        let needs_search = self.points.is_empty() || changed || blocked || self.stalled_ticks >= 10;
        if needs_search && allow_search && tick >= self.next_search_tick {
            self.next_search_tick = tick.saturating_add(20);
            self.destination = Some(destination);
            self.stalled_ticks = 0;
            let route = world.route_avoiding(from, destination, SEARCH_LIMIT, &obstacles);
            self.points = if matches!(
                route.status,
                RouteStatus::Complete | RouteStatus::BudgetExhausted
            ) {
                route.points.into()
            } else {
                VecDeque::new()
            };
        }
        let near_radius = if preserve_aim { 0.85 } else { 0.3 };
        while let Some(&point) = self.points.front() {
            let near = distance(from, point) < near_radius && (from[1] - point[1]).abs() < 0.1;
            let can_continue = self.points.get(1).is_none_or(|next| {
                world.walkable(from, *next) && Navigation::obstacle_clear(from, *next, &obstacles)
            });
            if !near || !can_continue {
                break;
            }
            self.points.pop_front();
        }
        if let Some(point) = self.points.front() {
            let path_yaw = (point[2] - from[2]).atan2(point[0] - from[0]);
            if preserve_aim {
                if let Some(look_yaw) = action.yaw {
                    project_move_keys(&mut action, path_yaw, look_yaw);
                }
                action.turn_left = false;
                action.turn_right = false;
                action.look_at = None;
            } else {
                action.forward = true;
                action.back = false;
                action.left = false;
                action.right = false;
                action.turn_left = false;
                action.turn_right = false;
                action.look_at = None;
                action.yaw = Some(path_yaw);
                action.fire = false;
            }
        } else if preserve_aim
            && (action.forward || action.back || action.left || action.right)
            && distance(from, destination) >= 0.3
        {
            if let Some(look_yaw) = action.yaw {
                let path_yaw = (destination[2] - from[2]).atan2(destination[0] - from[0]);
                project_move_keys(&mut action, path_yaw, look_yaw);
            }
        }
        action
    }
}

/// Map a desired world travel heading `path_yaw` onto the nearest 8-way
/// movement keys in the fighter's current `look_yaw` frame so bots can walk
/// their route while aiming and firing elsewhere.
fn project_move_keys(action: &mut Action, path_yaw: f32, look_yaw: f32) {
    const OCTANT: f32 = 0.382_683_43; // sin(pi / 8)
    let rel = crate::movement::normalize_yaw(path_yaw - look_yaw);
    action.forward = rel.cos() > OCTANT;
    action.back = rel.cos() < -OCTANT;
    action.right = rel.sin() > OCTANT;
    action.left = rel.sin() < -OCTANT;
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn body_obstacle(body: &crate::movement::contact::ContactBody) -> Solid {
    Solid {
        min_x: body.from.x - body.radius,
        max_x: body.from.x + body.radius,
        min_z: body.from.z - body.radius,
        max_z: body.from.z + body.radius,
        bottom: body.from.y,
        top: body.from.y + body.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::{Arena, Solid};
    use crate::protocol::{LookAt, Role};
    use crate::sim::GameState;

    fn world() -> Navigation {
        Navigation::new(Arena {
            half: 10.0,
            solids: vec![Solid::from_center(0.0, 0.0, 0.1, 2.0)],
        })
        .unwrap()
    }

    #[test]
    fn search_permission_cadence_and_session_reset_are_enforced() {
        let world = world();
        let mut driver = Navigator::default();
        let from = [-4.0, 0.0, 0.0];
        let goal = NavigationGoal {
            feet: [4.0, 0.0, 0.0],
            combat: true,
        };
        let action = Action {
            forward: true,
            fire: true,
            ..Default::default()
        };
        let waiting = driver.steer(&world, from, goal, action.clone(), 1, false);
        assert!(
            !waiting.fire,
            "never fire into known cover while awaiting a route"
        );
        assert!(driver.points.is_empty());
        assert_eq!(driver.next_search_tick, 0);
        let walking = driver.steer(&world, from, goal, action.clone(), 2, true);
        assert!(!walking.fire && walking.forward && walking.yaw.is_some());
        assert!(!driver.points.is_empty());
        assert_eq!(driver.next_search_tick, 22);
        for tick in 3..22 {
            driver.steer(&world, from, goal, action.clone(), tick, true);
            assert_eq!(
                driver.next_search_tick, 22,
                "no repeated searches inside the cooldown"
            );
        }
        driver.steer(&world, from, goal, action.clone(), 22, true);
        assert_eq!(driver.next_search_tick, 42);
        driver.steer(&world, from, goal, action, 1, false);
        assert!(
            driver.points.is_empty(),
            "restarted ticks discard previous-session routes"
        );
        assert_eq!(driver.next_search_tick, 0);
        driver.clear();
        assert!(driver.destination.is_none() && driver.last_position.is_none());
    }

    #[test]
    fn snapshot_target_cover_death_and_pickup_paths_use_the_same_controller() {
        let world = world();
        let mut state = GameState::new();
        let me = Uuid::new_v4();
        let enemy = Uuid::new_v4();
        state.add_player(me, "Meat Proxy".into(), Role::Agent);
        state.add_player(enemy, "Target".into(), Role::Agent);
        // This small world is flat; stand both on its floor, not on a deck
        // of the default map's spawn slots.
        for (player, x) in state.players.iter_mut().zip([-4.0, 4.0]) {
            player.x = x;
            player.z = 0.0;
            player.y = crate::sim::PLAYER_FLOOR_Y;
        }
        let mut snapshot = state.snapshot();
        snapshot.tick = 1;
        let mut driver = Navigator::default();
        let action = Action {
            look_at: Some(LookAt {
                player_id: Some(enemy),
                x: None,
                y: None,
                z: None,
            }),
            fire: true,
            forward: true,
            ..Default::default()
        };
        let routed = driver.steer_snapshot(&world, me, &snapshot, action.clone());
        assert!(!routed.fire && routed.look_at.is_none() && routed.yaw.is_some());
        assert!(!driver.points.is_empty());
        let open = Navigation::new(Arena {
            half: 10.0,
            solids: vec![],
        })
        .unwrap();
        driver.clear();
        let clear = driver.steer_snapshot(&open, me, &snapshot, action);
        assert!(clear.fire && clear.look_at.as_ref().unwrap().player_id == Some(enemy));
        snapshot.tick = 30;
        let pickup = Action {
            look_at: Some(LookAt {
                player_id: None,
                x: Some(4.0),
                y: None,
                z: Some(0.0),
            }),
            forward: true,
            ..Default::default()
        };
        driver.steer_snapshot(&world, me, &snapshot, pickup);
        assert!(!driver.points.is_empty());
        snapshot.players.retain(|player| player.id != me);
        driver.steer_snapshot(&world, me, &snapshot, Action::default());
        assert!(driver.points.is_empty() && driver.destination.is_none());
    }

    #[test]
    fn occupied_route_uses_ordinary_sidestep_without_crossing_body_or_wall() {
        for reversed in [false, true] {
            let document = serde_json::json!({"version":1,"map_id":1911,"name":"Crowd route test","half_extent":12,
            "ground":"concrete","solids":[{"id":"lane_wall","min":[-10,0,-2],"max":[10,4,-1.6],"surface":"service_steel"}],
            "spawns":[{"id":"west","feet":[-3,0,0],"yaw":0},{"id":"centre","feet":[0,0,0],"yaw":0}],
            "landmarks":[{"id":"east","feet":[5,0,0]}]});
            let map =
                crate::maps::AuthoredMap::read(serde_json::to_vec(&document).unwrap().as_slice())
                    .unwrap();
            let mut session = crate::session::GameSession::with_authored_map(map);
            let mover = Uuid::from_u128(if reversed { 2 } else { 1 });
            let blocker = Uuid::from_u128(if reversed { 1 } else { 2 });
            session
                .state
                .add_player(mover, "route mover".into(), Role::Agent);
            session
                .state
                .add_player(blocker, "stationary blocker".into(), Role::Human);
            for p in &mut session.state.players {
                p.x = if p.id == mover { -3.0 } else { 0.0 };
                p.z = 0.0;
                p.y = PLAYER_FLOOR_Y;
            }
            let mut navigator = Navigator::default();
            let mut lateral = 0.0_f32;
            let mut reached = false;
            for _ in 0..180 {
                let snapshot = session.state.snapshot();
                let world = session.state.map.navigation();
                let action = navigator.steer_snapshot(
                    world,
                    mover,
                    &snapshot,
                    Action {
                        forward: true,
                        look_at: Some(LookAt {
                            player_id: None,
                            x: Some(5.0),
                            y: Some(EYE_HEIGHT),
                            z: Some(0.0),
                        }),
                        ..Default::default()
                    },
                );
                session.state.set_action(mover, action);
                session.tick_messages(0.05);
                let me = session
                    .state
                    .players
                    .iter()
                    .find(|p| p.id == mover)
                    .unwrap();
                let peer = session
                    .state
                    .players
                    .iter()
                    .find(|p| p.id == blocker)
                    .unwrap();
                assert!((me.x - peer.x).hypot(me.z - peer.z) >= 0.9999);
                assert!(!session.state.current_arena().blocked_body_at(
                    me.x,
                    me.z,
                    me.y - PLAYER_FLOOR_Y,
                    me.y - PLAYER_FLOOR_Y
                ));
                lateral = lateral.max(me.z.abs());
                if (me.x - 5.0).hypot(me.z) < 0.5 {
                    assert!(lateral > 0.8, "passing requires genuine lateral progress");
                    assert_eq!([peer.x, peer.z], [0.0, 0.0]);
                    reached = true;
                    break;
                }
            }
            assert!(
                reached,
                "ordinary controller failed to pass occupied route: {:?}",
                session.state.snapshot().players
            );
        }
    }

    fn crowd_body(
        id: u128,
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
    ) -> crate::movement::contact::ContactBody {
        let from = crate::movement::MoveState {
            x,
            y,
            z,
            yaw,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
        };
        crate::movement::contact::ContactBody {
            key: Uuid::from_u128(id).to_string(),
            from,
            proposed: from,
            height: FIGHTER_HEIGHT,
            radius: crate::movement::RADIUS,
            jump: false,
        }
    }

    #[test]
    fn occupied_m01_corner_keeps_required_world_turn() {
        let map = crate::maps::AuthoredMap::read(
            include_bytes!("../../maps/m01-recall-notice.json").as_slice(),
        )
        .unwrap();
        let runtime = crate::maps::RuntimeMap::Authored(map)
            .opened_route()
            .unwrap();
        let arena = runtime.arena();
        let from = [-14.0, 3.0, 33.8];
        let corner = [-14.0, 3.0, 35.0];
        let beyond = [-11.0, 3.0, 35.0];
        assert!(runtime.navigation().walkable(from, corner));
        assert!(!runtime.navigation().walkable(from, beyond));
        let bodies = [
            crowd_body(1, from[0], from[1], from[2], 0.0),
            crowd_body(2, corner[0], corner[1], corner[2], 0.0),
        ];
        let mut nav = Navigator {
            points: [corner, beyond, [9.5, 3.0, 24.5]].into(),
            ..Default::default()
        };
        nav.avoid_bodies(
            arena,
            Uuid::from_u128(1),
            &bodies,
            Action {
                forward: true,
                yaw: Some(std::f32::consts::FRAC_PI_2),
                ..Default::default()
            },
            1,
        );
        assert_eq!(nav.points.front(), Some(&corner));
    }

    #[test]
    fn recorded_m01_four_party_gallery_crowd_reaches_open_lift() {
        let map = crate::maps::AuthoredMap::read(
            include_bytes!("../../maps/m01-recall-notice.json").as_slice(),
        )
        .unwrap();
        let runtime = crate::maps::RuntimeMap::Authored(map)
            .opened_route()
            .unwrap();
        let arena = runtime.arena();
        let ids = [
            "76fb8f45-8cba-4066-8d7e-bbd39ef34f33",
            "3636996a-d877-4a98-840a-bd19e308aaf1",
            "e978ebea-c87b-4bf0-b88a-e331fbeb0b67",
            "b5b3f46a-6b36-4582-be98-f99c29795a22",
        ]
        .map(|value| Uuid::parse_str(value).unwrap());
        let feet = [
            [-14.331562, 3.0, 33.8146],
            [-14.033158, 3.0, 34.8321],
            [-14.7865715, 3.0, 35.499977],
            [9.495208, 3.0, 24.246563],
        ];
        let mut bodies: Vec<_> = ids
            .iter()
            .zip(feet)
            .map(|(id, feet)| crowd_body(id.as_u128(), feet[0], feet[1], feet[2], 0.0))
            .collect();
        let mut drivers: Vec<_> = ids.iter().map(|_| Navigator::default()).collect();
        let mut aboard = [false, false, false, true];
        for tick in 1..=1000 {
            let scene = bodies.clone();
            for index in 0..4 {
                if index == 3 {
                    bodies[index].proposed = bodies[index].from;
                    continue;
                }
                let from = bodies[index].from;
                let routed = drivers[index].steer(
                    runtime.navigation(),
                    [from.x, from.y, from.z],
                    NavigationGoal {
                        feet: [9.5, 3.0, 24.5],
                        combat: false,
                    },
                    Action::default(),
                    tick,
                    true,
                );
                let action = drivers[index].avoid_bodies(arena, ids[index], &scene, routed, tick);
                bodies[index].proposed = crate::movement::live_step_with_height(
                    from,
                    &crate::movement::MoveInput {
                        forward: action.forward,
                        back: action.back,
                        left: action.left,
                        right: action.right,
                        jump: action.jump,
                        dodge: false,
                        yaw: action.yaw.unwrap_or(from.yaw),
                        speed_scale: 1.0,
                    },
                    crate::movement::ACTOR_REFERENCE_SPEED,
                    0.05,
                    arena,
                    FIGHTER_HEIGHT,
                );
            }
            let accepted = crate::movement::contact::resolve(&bodies, 0.05, arena);
            for index in 0..4 {
                let pose = accepted[index];
                assert_eq!(pose.y, 3.0, "real upper route must retain support");
                assert!(!arena.blocked_body_at(pose.x, pose.z, pose.y, pose.y));
                for peer in &accepted[..index] {
                    assert!((pose.x - peer.x).hypot(pose.z - peer.z) >= 0.9999);
                }
                bodies[index].from = pose;
                bodies[index].proposed = pose;
                aboard[index] = runtime
                    .mission()
                    .unwrap()
                    .boarding
                    .contains([pose.x, pose.y, pose.z]);
            }
            if aboard.iter().all(|value| *value) {
                return;
            }
        }
        panic!("recorded party failed to recover: {bodies:?}; {drivers:?}");
    }

    #[test]
    fn crowd_pass_preserves_support_and_intent_on_a_raised_lane() {
        let arena = Arena {
            half: 12.0,
            solids: vec![Solid {
                min_x: -3.0,
                max_x: 3.0,
                min_z: -0.6,
                max_z: 2.0,
                bottom: 0.0,
                top: 3.0,
            }],
        };
        let mut mover = crowd_body(1, -1.2, 3.0, 0.0, 0.0);
        let peer = crowd_body(2, 0.0, 3.0, 0.0, 0.0);
        let mut nav = Navigator::default();
        let intent = Action {
            forward: true,
            fire: true,
            pitch: Some(0.2),
            look_at: Some(LookAt {
                player_id: Some(Uuid::from_u128(2)),
                x: None,
                y: None,
                z: None,
            }),
            ..Default::default()
        };
        let untouched = nav.avoid_bodies(
            &arena,
            Uuid::from_u128(1),
            &[mover.clone()],
            intent.clone(),
            0,
        );
        assert_eq!(
            serde_json::to_value(untouched).unwrap(),
            serde_json::to_value(&intent).unwrap(),
            "unoccupied intent is unchanged"
        );
        let mut lateral = 0.0_f32;
        for tick in 0..12 {
            let action = nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                &[mover.clone(), peer.clone()],
                intent.clone(),
                tick,
            );
            assert_eq!(action.fire, intent.fire);
            assert_eq!(action.pitch, intent.pitch);
            assert_eq!(action.look_at, intent.look_at);
            mover.proposed = crate::movement::live_step_with_height(
                mover.from,
                &crate::movement::MoveInput {
                    forward: action.forward,
                    back: action.back,
                    left: action.left,
                    right: action.right,
                    yaw: 0.0,
                    jump: false,
                    dodge: false,
                    speed_scale: 1.0,
                },
                crate::movement::ACTOR_REFERENCE_SPEED,
                0.05,
                &arena,
                mover.height,
            );
            let accepted =
                crate::movement::contact::resolve(&[mover.clone(), peer.clone()], 0.05, &arena)[0];
            assert_eq!(accepted.y, 3.0, "passing must retain real deck support");
            assert_eq!(accepted.vy, 0.0);
            assert!((accepted.x - peer.from.x).hypot(accepted.z - peer.from.z) >= 0.9999);
            mover.from = accepted;
            mover.proposed = accepted;
            lateral = lateral.max(accepted.z);
        }
        assert!(
            lateral > 0.8,
            "safe supported side must make ordinary progress"
        );
    }

    #[test]
    fn facing_crowd_passes_with_either_stable_body_order() {
        let arena = Arena {
            half: 12.0,
            solids: vec![],
        };
        for reverse in [false, true] {
            let mut bodies = vec![
                crowd_body(if reverse { 2 } else { 1 }, -2.0, 0.0, 0.0, 0.0),
                crowd_body(
                    if reverse { 1 } else { 2 },
                    2.0,
                    0.0,
                    0.0,
                    std::f32::consts::PI,
                ),
            ];
            let mut drivers = [Navigator::default(), Navigator::default()];
            for tick in 0..48 {
                let scene = bodies.clone();
                for (i, body) in bodies.iter_mut().enumerate() {
                    let id = Uuid::parse_str(&body.key).unwrap();
                    let action = drivers[i].avoid_bodies(
                        &arena,
                        id,
                        &scene,
                        Action {
                            forward: true,
                            yaw: Some(body.from.yaw),
                            ..Default::default()
                        },
                        tick,
                    );
                    body.proposed = crate::movement::live_step_with_height(
                        body.from,
                        &crate::movement::MoveInput {
                            forward: action.forward,
                            back: action.back,
                            left: action.left,
                            right: action.right,
                            jump: false,
                            dodge: false,
                            yaw: body.from.yaw,
                            speed_scale: 1.0,
                        },
                        crate::movement::ACTOR_REFERENCE_SPEED,
                        0.05,
                        &arena,
                        body.height,
                    );
                }
                let moved = crate::movement::contact::resolve(&bodies, 0.05, &arena);
                assert!((moved[0].x - moved[1].x).hypot(moved[0].z - moved[1].z) >= 0.9999);
                for (body, pose) in bodies.iter_mut().zip(moved) {
                    body.from = pose;
                    body.proposed = pose;
                }
            }
            assert!(
                bodies[0].from.x > 2.0 && bodies[1].from.x < -2.0,
                "both ordinary actors must pass instead of queueing: {bodies:?}"
            );
        }
    }

    #[test]
    fn nearby_bodies_do_not_replace_a_supported_stair_route() {
        let arena = Arena {
            half: 12.0,
            solids: vec![
                Solid {
                    min_x: -2.0,
                    max_x: 0.5,
                    min_z: -2.0,
                    max_z: 2.0,
                    bottom: 0.0,
                    top: 0.5,
                },
                Solid {
                    min_x: 0.5,
                    max_x: 1.5,
                    min_z: -2.0,
                    max_z: 2.0,
                    bottom: 0.0,
                    top: 1.0,
                },
                Solid {
                    min_x: 1.5,
                    max_x: 3.5,
                    min_z: -2.0,
                    max_z: 2.0,
                    bottom: 0.0,
                    top: 1.5,
                },
            ],
        };
        let mut me = crowd_body(1, 0.0, 0.5, 0.0, 0.0);
        let peer = crowd_body(2, -1.5, 0.5, 0.0, 0.0);
        let intent = Action {
            forward: true,
            yaw: Some(0.0),
            ..Default::default()
        };
        let mut nav = Navigator::default();
        for tick in 0..10 {
            let action = nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                &[me.clone(), peer.clone()],
                intent.clone(),
                tick,
            );
            assert!(action.forward && !action.back && !action.left && !action.right);
            me.from = crate::movement::live_step_with_height(
                me.from,
                &crate::movement::MoveInput {
                    forward: true,
                    yaw: 0.0,
                    speed_scale: 1.0,
                    ..Default::default()
                },
                crate::movement::ACTOR_REFERENCE_SPEED,
                0.05,
                &arena,
                me.height,
            );
            me.proposed = me.from;
            assert_eq!(me.from.vy, 0.0);
        }
        assert!(
            me.from.x >= 2.0 && me.from.y == 1.5,
            "ordinary stairs remain usable: {me:?}"
        );
    }

    #[test]
    fn rounded_tripoint_jamb_observations_cannot_hide_actual_immobility() {
        let runtime = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::TripointWorks);
        for route_to_gate in [false, true] {
            // Seed 49's actual body is a few micrometres inside the inflated
            // north gate edge. Its millimetre wire observation lies outside it.
            let mut mover = crowd_body(1, -3.5000098, 0.0, 90.51098, std::f32::consts::FRAC_PI_2);
            let mut nav = Navigator::default();
            let start = mover.from;
            let mut longest = 0;
            let mut stationary = 0;
            let goal = [0.0, 0.0, 95.0];
            let mut arrived = false;
            for tick in 1..=100 {
                let mut observed = mover.clone();
                observed.from.x = crate::protocol::quantize::position(mover.from.x);
                observed.from.z = crate::protocol::quantize::position(mover.from.z);
                // snapshot_bodies reconstructs ordinary stationary contacts.
                observed.from.vx = 0.0;
                observed.from.vz = 0.0;
                observed.from.vy = 0.0;
                observed.proposed = observed.from;
                if tick == 1 {
                    let predicted = crate::movement::live_step_with_height(
                        observed.from,
                        &crate::movement::MoveInput {
                            forward: true,
                            yaw: std::f32::consts::FRAC_PI_2,
                            speed_scale: 1.0,
                            ..Default::default()
                        },
                        crate::movement::ACTOR_REFERENCE_SPEED,
                        0.05,
                        runtime.arena(),
                        mover.height,
                    );
                    assert!(
                        predicted.z - observed.from.z > 0.2,
                        "rounded forecast must actually miss this jamb"
                    );
                }
                let intent = Action {
                    forward: true,
                    yaw: Some(std::f32::consts::FRAC_PI_2),
                    pitch: Some(0.125),
                    weapon_swap: Some(crate::protocol::WeaponType::Rail),
                    ..Default::default()
                };
                let routed = if route_to_gate {
                    nav.steer(
                        runtime.navigation(),
                        [observed.from.x, observed.from.y, observed.from.z],
                        NavigationGoal {
                            feet: goal,
                            combat: false,
                        },
                        intent.clone(),
                        tick,
                        true,
                    )
                } else {
                    intent.clone()
                };
                let driven = nav.avoid_bodies(
                    runtime.arena(),
                    Uuid::from_u128(1),
                    &[observed],
                    routed.clone(),
                    tick,
                );
                assert_eq!(driven.yaw, routed.yaw);
                assert_eq!(driven.pitch, intent.pitch);
                assert_eq!(driven.weapon_swap, intent.weapon_swap);
                let next = crate::movement::live_step_with_height(
                    mover.from,
                    &crate::movement::MoveInput {
                        forward: driven.forward,
                        back: driven.back,
                        left: driven.left,
                        right: driven.right,
                        yaw: driven.yaw.unwrap(),
                        speed_scale: 1.0,
                        ..Default::default()
                    },
                    crate::movement::ACTOR_REFERENCE_SPEED,
                    0.05,
                    runtime.arena(),
                    mover.height,
                );
                stationary = if (next.x - mover.from.x).hypot(next.z - mover.from.z) < 0.01 {
                    stationary + 1
                } else {
                    0
                };
                longest = longest.max(stationary);
                mover.from = next;
                mover.proposed = next;
                if route_to_gate && (next.x - goal[0]).hypot(next.z - goal[2]) < 0.4 {
                    arrived = true;
                    break;
                }
            }
            assert!(
                longest < 10,
                "actual movement must escape despite clear rounded forecasts: {mover:?}"
            );
            assert!(
                (mover.from.x - start.x).hypot(mover.from.z - start.z) > 4.0,
                "must make real supported progress: {mover:?}"
            );
            if route_to_gate {
                assert!(
                    arrived,
                    "full route must cross the gate, not only slide along its wall: {mover:?}"
                );
            }
        }
    }

    #[test]
    fn actual_gulch_static_corners_recover_sustained_combat_movement() {
        let runtime = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::ReclamationGulch);
        for feet in [[73.28353, 0.0, 21.406975], [54.56577, 0.0, 37.4444]] {
            let target = [feet[0], 0.0, feet[2] - 15.0];
            let mut mover = crowd_body(1, feet[0], feet[1], feet[2], -std::f32::consts::FRAC_PI_2);
            let mut nav = Navigator::default();
            let mut stationary = 0;
            let mut longest = 0;
            let mut first_escape = None;
            let intent = Action {
                back: true,
                fire: true,
                pitch: Some(0.125),
                weapon_swap: Some(crate::protocol::WeaponType::Rail),
                seq: Some(200),
                look_at: Some(LookAt {
                    player_id: Some(Uuid::from_u128(2)),
                    ..Default::default()
                }),
                ..Default::default()
            };
            for tick in 1..=120 {
                mover.from.yaw = (target[2] - mover.from.z).atan2(target[0] - mover.from.x);
                let routed = nav.steer(
                    runtime.navigation(),
                    [mover.from.x, mover.from.y, mover.from.z],
                    NavigationGoal {
                        feet: target,
                        combat: true,
                    },
                    intent.clone(),
                    tick,
                    true,
                );
                let before = routed.clone();
                let action = nav.avoid_bodies(
                    runtime.arena(),
                    Uuid::from_u128(1),
                    &[mover.clone()],
                    routed,
                    tick,
                );
                assert_eq!(action.fire, before.fire);
                assert_eq!(action.pitch, before.pitch);
                assert_eq!(action.weapon_swap, before.weapon_swap);
                assert_eq!(action.look_at, before.look_at);
                assert_eq!(action.seq, before.seq);
                let next = crate::movement::live_step_with_height(
                    mover.from,
                    &crate::movement::MoveInput {
                        forward: action.forward,
                        back: action.back,
                        left: action.left,
                        right: action.right,
                        yaw: action.yaw.unwrap_or(mover.from.yaw),
                        speed_scale: 1.0,
                        ..Default::default()
                    },
                    crate::movement::ACTOR_REFERENCE_SPEED,
                    0.05,
                    runtime.arena(),
                    mover.height,
                );
                let displacement = (next.x - mover.from.x).hypot(next.z - mover.from.z);
                if displacement > 0.08 && first_escape.is_none() {
                    first_escape = Some(tick);
                }
                if first_escape.is_some_and(|first| tick > first && tick <= first + 10) {
                    assert!(displacement > 0.08, "the first escape must continue rather than oscillate at tick {tick}: {mover:?}");
                }
                stationary = if displacement < 0.01 {
                    stationary + 1
                } else {
                    0
                };
                longest = longest.max(stationary);
                assert!(runtime
                    .arena()
                    .solids
                    .iter()
                    .all(|solid| !solid.covers(next.x, next.z) || solid.top <= next.y + STEP_UP));
                mover.from = next;
                mover.proposed = next;
            }
            assert!(
                longest < 10,
                "sustained escape must not alternate long stalls: {mover:?}"
            );
            assert!(
                (mover.from.x - feet[0]).hypot(mover.from.z - feet[2]) > 4.0,
                "recovery needs actual net progress: {mover:?}"
            );
            eprintln!("static corner start={feet:?}, final={:?}, longest_stationary={longest}, first_escape={first_escape:?}", mover.from);
        }
    }

    #[test]
    fn rounded_edge_recovery_ignores_cover_on_other_floors() {
        let arena = Arena {
            half: 20.0,
            solids: vec![
                Solid {
                    min_x: -5.0,
                    max_x: 5.0,
                    min_z: -5.0,
                    max_z: 5.0,
                    bottom: -1.0,
                    top: 0.0,
                },
                Solid {
                    min_x: -5.0,
                    max_x: 5.0,
                    min_z: -5.0,
                    max_z: 5.0,
                    bottom: 2.0,
                    top: 3.0,
                },
            ],
        };
        let mut nav = Navigator::default();
        let mover = crowd_body(1, 0.0, 0.0, 0.0, 0.0);
        let intent = Action {
            back: true,
            fire: true,
            ..Default::default()
        };
        for tick in 1..=20 {
            let driven = nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                std::slice::from_ref(&mover),
                intent.clone(),
                tick,
            );
            assert_eq!(
                serde_json::to_value(driven).unwrap(),
                serde_json::to_value(&intent).unwrap()
            );
        }
    }

    #[test]
    fn clear_retreat_and_explicit_reset_keep_existing_intent() {
        let arena = Arena {
            half: 20.0,
            solids: vec![],
        };
        let mut nav = Navigator::default();
        let mover = crowd_body(1, 0.0, 0.0, 0.0, 0.0);
        let action = Action {
            back: true,
            fire: true,
            pitch: Some(0.2),
            ..Default::default()
        };
        for tick in 1..=30 {
            let actual = nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                std::slice::from_ref(&mover),
                action.clone(),
                tick,
            );
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                serde_json::to_value(&action).unwrap(),
                "a clear retreat is not a static obstruction"
            );
        }
        nav.avoidance_motion = Some([true, false, true, false]);
        nav.avoidance_until = 100;
        nav.clear();
        assert!(nav.avoidance_motion.is_none());
        assert_eq!(nav.avoidance_until, 0);
        assert_eq!(
            serde_json::to_value(nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                &[mover],
                action.clone(),
                1
            ))
            .unwrap(),
            serde_json::to_value(action).unwrap()
        );
    }

    #[test]
    fn static_recovery_keeps_jump_release_and_unsupported_drop_intent() {
        let arena = Arena {
            half: 20.0,
            solids: vec![Solid::from_center_top(0.0, 0.0, 3.0, 3.0, 3.0)],
        };
        let mover = crowd_body(1, 2.9, 3.0, 0.0, 0.0);
        let mut nav = Navigator::default();
        let drop = Action {
            forward: true,
            fire: true,
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                std::slice::from_ref(&mover),
                drop.clone(),
                1
            ))
            .unwrap(),
            serde_json::to_value(&drop).unwrap()
        );
        nav.avoidance_motion = Some([false, true, false, true]);
        nav.avoidance_until = 20;
        assert_eq!(
            serde_json::to_value(nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                std::slice::from_ref(&mover),
                drop.clone(),
                2
            ))
            .unwrap(),
            serde_json::to_value(drop).unwrap(),
            "an active escape lease must not redirect a deliberate unsupported drop"
        );
        assert!(nav.avoidance_motion.is_none());
        assert_eq!(nav.avoidance_until, 0);
        nav.avoidance_motion = Some([false, true, false, true]);
        nav.avoidance_until = 20;
        let jump = Action {
            forward: true,
            jump: true,
            fire: true,
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(nav.avoid_bodies(
                &arena,
                Uuid::from_u128(1),
                &[mover],
                jump.clone(),
                3
            ))
            .unwrap(),
            serde_json::to_value(jump).unwrap()
        );
        assert!(nav.avoidance_motion.is_none());
    }

    #[test]
    fn non_combat_navigation_preserves_combat_aim_and_projects_movement_keys() {
        let open = Navigation::new(Arena {
            half: 12.0,
            solids: vec![],
        })
        .unwrap();
        let mut nav = Navigator::default();
        let from = [0.5, 0.0, 0.5];
        // Destination is due south (+z, angle +pi/2) while combat aim looks
        // due east (+x, angle 0.0). Moving right in look_yaw=0 walks +z.
        let goal = NavigationGoal {
            feet: [0.5, 0.0, 8.5],
            combat: false,
        };
        let action = Action {
            forward: true,
            yaw: Some(0.0),
            pitch: Some(-0.05),
            fire: true,
            ..Default::default()
        };
        let steered = nav.steer(&open, from, goal, action, 1, true);
        assert_eq!(steered.yaw, Some(0.0), "keep combat yaw while routing");
        assert_eq!(
            steered.pitch,
            Some(-0.05),
            "keep combat pitch while routing"
        );
        assert!(steered.fire, "keep combat fire while routing to a pad/flag");
        assert!(steered.right && !steered.left && !steered.forward && !steered.back);

        // Detouring around waist-high cover toward a VISIBLE combat target also
        // keeps combat aim and fire intact instead of looking away.
        let low_cover = Navigation::new(Arena {
            half: 12.0,
            solids: vec![Solid::from_center_top(0.0, 0.0, 0.6, 2.0, 0.9)],
        })
        .unwrap();
        let mut combat_nav = Navigator::default();
        let combat_goal = NavigationGoal {
            feet: [4.5, 0.0, 0.5],
            combat: true,
        };
        let combat_action = Action {
            forward: true,
            yaw: Some(0.0),
            pitch: Some(-0.02),
            fire: true,
            ..Default::default()
        };
        let detour = combat_nav.steer(
            &low_cover,
            [-4.5, 0.0, 0.5],
            combat_goal,
            combat_action,
            1,
            true,
        );
        assert_eq!(
            detour.yaw,
            Some(0.0),
            "keep combat yaw over waist-high cover"
        );
        assert!(
            detour.fire,
            "keep firing over waist-high cover while detouring"
        );
    }
}
