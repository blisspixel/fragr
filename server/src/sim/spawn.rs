//! Placement against current authoritative cover and live bodies.
use super::*;
use crate::movement::{Arena, Solid, BODY_HEIGHT, CONTACT_EPSILON, RADIUS, STEP_UP};

type Spawn = (f32, f32, f32, f32);

struct Occupant {
    feet: [f32; 3],
    height: f32,
    eye: [f32; 3],
    hostile: bool,
}

fn fits(world: &Arena, (x, z, _, floor): Spawn) -> bool {
    x.abs() + RADIUS <= world.half
        && z.abs() + RADIUS <= world.half
        && !world.blocked_body_at(x, z, floor, floor)
}

fn fixed_fits(world: &Arena, hulls: &[Solid], (x, z, _, floor): Spawn) -> bool {
    // Established stair-edge bays use the ordinary walking step allowance.
    // A vehicle must still leave the entire standing spawn body clear.
    x.abs() + RADIUS <= world.half
        && z.abs() + RADIUS <= world.half
        && !world.blocked_body_at(x, z, floor, floor + STEP_UP)
        && !hulls.iter().any(|hull| {
            hull.top > floor
                && hull.bottom < floor + BODY_HEIGHT - CONTACT_EPSILON
                && hull.blocks(x, z, RADIUS)
        })
}

/// An opponent this close counts three times over with no line of sight: a
/// second of running plus a Scatter's reach closes it inside the shield.
const SPAWN_CORNER_RANGE: f32 = 12.0;
/// An opponent this close counts once with no line of sight: two seconds of
/// running plus a Flechette's reach would close it inside the safe window.
const SPAWN_NEAR_RANGE: f32 = 20.0;
/// A lane this short counts double: every weapon reaches down it at once.
const SPAWN_CLOSE_LANE: f32 = 30.0;

/// Whether a living body already stands where this spawn would put one.
fn occupied(others: &[Occupant], (sx, sz, _, floor): Spawn) -> bool {
    others.iter().any(|other| {
        other.feet[1] + other.height > floor + CONTACT_EPSILON
            && other.feet[1] < floor + BODY_HEIGHT - CONTACT_EPSILON
            && (other.feet[0] - sx).hypot(other.feet[2] - sz) < PLAYER_RADIUS * 2.0
    })
}

#[cfg(test)]
mod tests;

impl GameState {
    /// The current mode's authored bays, shared by placement and map knowledge.
    pub(super) fn spawn_at_angle(&self, angle: f32) -> Spawn {
        if self.map == MapKind::HoldfastAtoll
            && self.config.rules.mode() == crate::protocol::GameMode::Tdm
        {
            crate::maps::holdfast::tdm_spawn(angle)
        } else {
            self.map.spawn(angle)
        }
    }

    /// Prefer unoccupied slots, then fewer exposed firing lanes, then clearance.
    /// Cover matters even when the widest gap is inside another fighter's range.
    /// A lane only counts inside `SPAWN_THREAT_RANGE`: one longer than any
    /// weapon's reach must not push a respawn toward a closer covered corner.
    pub(crate) fn select_spawn(
        &mut self,
        player_id: Uuid,
        team: Option<Team>,
        initial_angle: Option<f32>,
    ) -> Option<Spawn> {
        let mut world = self.current_arena().into_owned();
        let hulls: Vec<_> = self
            .vehicles
            .iter()
            .map(|vehicle| crate::vehicles::hull(&vehicle.state))
            .collect();
        world.solids.extend(hulls.iter().copied());
        if let Some(spawn) = initial_angle.map(|angle| self.spawn_at_angle(angle)) {
            if fixed_fits(&world, &hulls, spawn) {
                return Some(spawn);
            }
        }
        let others: Vec<Occupant> = self
            .players
            .iter()
            .filter(|p| p.id != player_id && self.contact_eligible(p) && p.role != Role::Spectator)
            .map(|p| {
                let friendly = team.is_some() && p.team == team;
                Occupant {
                    feet: [p.x, p.y - PLAYER_FLOOR_Y, p.z],
                    height: crate::combat::body_height(p.campaign, p.ducking),
                    eye: [
                        p.x,
                        p.y - PLAYER_FLOOR_Y + crate::combat::stance_eye(p.campaign, p.ducking),
                        p.z,
                    ],
                    hostile: !friendly,
                }
            })
            .collect();
        let slots = self.map.spawn_slots();
        let angles: Vec<f32> = (0..slots)
            .map(|slot| slot as f32 * (2.0 * PI / slots as f32))
            .collect();
        // A side spawns in its own half of the map; a map without one falls
        // back to every slot rather than refusing to spawn.
        let own: Vec<f32> = team
            .map(|team| {
                angles
                    .iter()
                    .copied()
                    .filter(|angle| {
                        crate::rules::spawn_side(self.spawn_at_angle(*angle).0) == Some(team)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let own_half = !own.is_empty();
        let bases: Vec<Spawn> = if own_half { own } else { angles }
            .into_iter()
            .map(|angle| self.spawn_at_angle(angle))
            .collect();
        let mut candidates: Vec<Spawn> = bases
            .iter()
            .copied()
            .filter(|spawn| fixed_fits(&world, &hulls, *spawn))
            .collect();
        // Battlefield-style frontline spawns: in Conquest, owned uncontested
        // flags contribute safe cover bays around the point so holding ground
        // earns forward reinforcements while keeping coastal bays as fallback.
        if self.config.rules.mode() == crate::protocol::GameMode::Conquest {
            if let (Some(team), Some(conquest)) = (team, &self.conquest) {
                let arena = self.current_arena();
                for point in &conquest.points {
                    if point.owner != Some(team) || point.contested || point.capturing.is_some() {
                        continue;
                    }
                    for dir in 0..4 {
                        let angle = dir as f32 * (PI * 0.5) + PI * 0.25;
                        let sx = point.position[0] + angle.cos() * 10.0;
                        let sz = point.position[2] + angle.sin() * 10.0;
                        let ground = arena.support_height(sx, sz, point.position[1] + STEP_UP);
                        let yaw = (-sz).atan2(-sx);
                        let candidate = (sx, sz, yaw, ground);
                        if (ground - point.position[1]).abs() > 1.0
                            || !fixed_fits(&world, &hulls, candidate)
                        {
                            continue;
                        }
                        let supported = [-RADIUS, RADIUS].into_iter().all(|dx| {
                            [-RADIUS, RADIUS].into_iter().all(|dz| {
                                (arena.support_height(sx + dx, sz + dz, ground + CONTACT_EPSILON)
                                    - ground)
                                    .abs()
                                    <= CONTACT_EPSILON
                            })
                        });
                        let submerged = self
                            .map
                            .water_regions()
                            .iter()
                            .any(|water| water.contains(sx, sz) && ground < water.level);
                        if supported && !submerged {
                            candidates.push(candidate);
                        }
                    }
                }
            }
        }
        // Keep the original bays whenever one still fits. A crowded motorpool
        // may block all of them, so try a small supported area in the same half.
        // A map with a short explicit table (Central Parking's twelve slots) can also
        // have every bay standing occupied by more fighters than slots; then
        // the same bounded search finds clear floor beside them rather than
        // putting two bodies on one point. This work is bounded by 24 samples
        // per fixed bay, not a map search.
        // Authored maps keep their established party placement unchanged.
        let crowded =
            !self.map.is_authored() && candidates.iter().all(|spawn| occupied(&others, *spawn));
        if candidates.is_empty() || crowded {
            let arena = self.current_arena();
            for (x, z, yaw, floor) in bases {
                for radius in [2.0, 4.0, 6.0] {
                    for direction in 0..8 {
                        let angle = direction as f32 * PI / 4.0;
                        let (sx, sz) = (x + angle.cos() * radius, z + angle.sin() * radius);
                        if own_half && crate::rules::spawn_side(sx) != team {
                            continue;
                        }
                        let ground = arena.support_height(sx, sz, floor + STEP_UP);
                        let candidate = (sx, sz, yaw, ground);
                        if (ground - floor).abs() > STEP_UP || !fits(&world, candidate) {
                            continue;
                        }
                        let supported = [-RADIUS, RADIUS].into_iter().all(|dx| {
                            [-RADIUS, RADIUS].into_iter().all(|dz| {
                                (arena.support_height(sx + dx, sz + dz, ground + CONTACT_EPSILON)
                                    - ground)
                                    .abs()
                                    <= CONTACT_EPSILON
                            })
                        });
                        let submerged = self
                            .map
                            .water_regions()
                            .iter()
                            .any(|water| water.contains(sx, sz) && ground < water.level);
                        if supported && !submerged && !(crowded && occupied(&others, candidate)) {
                            candidates.push(candidate);
                        }
                    }
                }
            }
        }
        if candidates.is_empty() {
            return None;
        }
        let sheltered_ring =
            self.map == MapKind::TripointWorks || self.map == MapKind::ReclamationGulch;
        if others.is_empty() {
            if team.is_some() || sheltered_ring {
                let pick = self.next_u64() % candidates.len() as u64;
                return Some(candidates[pick as usize]);
            }
            let angle = self.next_f32() * 2.0 * PI;
            let spawn = self.map.spawn(angle);
            return Some(if fixed_fits(&world, &hulls, spawn) {
                spawn
            } else {
                candidates[0]
            });
        }
        // On these long industrial routes, prefer the nearest equally screened bay
        // with at least 50 m of clearance. Below that, keep maximizing space.
        const RETURN_DISTANCE: f32 = 50.0;
        let prefer_nearby = sheltered_ring
            && matches!(
                self.config.rules.mode(),
                crate::protocol::GameMode::Ffa | crate::protocol::GameMode::Duel
            );
        let mut best_spawn = None;
        let mut best: Option<(bool, usize, f32)> = None;
        for spawn in candidates {
            let (sx, sz, _, floor) = spawn;
            let nearest = others
                .iter()
                .map(|other| (other.feet[0] - sx).hypot(other.feet[2] - sz))
                .fold(f32::MAX, f32::min);
            let clear = !occupied(&others, spawn);
            let exposed = others
                .iter()
                .filter(|other| other.hostile)
                .map(|other| other.eye)
                .map(|eye| {
                    let distance = (eye[0] - sx).hypot(eye[2] - sz);
                    // An opponent just round the corner reaches the arrival
                    // inside the safe window whatever the walls say. On a
                    // compact map of decks this is the commoner spawn death,
                    // so it counts on top of any open lane, and more the
                    // closer it is: a body ten metres away round a pillar is
                    // a worse arrival than a lane fifty metres long.
                    let corner = if distance <= SPAWN_CORNER_RANGE {
                        3
                    } else {
                        usize::from(distance <= SPAWN_NEAR_RANGE)
                    };
                    // The longest weapon bounds relevant lanes even if the
                    // opponent swaps weapons immediately after this spawn.
                    let lane = distance <= SPAWN_THREAT_RANGE
                        && [crate::combat::FIGHTER_HEIGHT * 0.5, EYE_HEIGHT]
                            .into_iter()
                            .any(|height| {
                                crate::combat::line_of_sight(
                                    eye,
                                    [sx, floor + height, sz],
                                    &world.solids,
                                )
                            });
                    let lane = if !lane {
                        0
                    } else if distance <= SPAWN_CLOSE_LANE {
                        2
                    } else {
                        1
                    };
                    corner + lane
                })
                .sum::<usize>();
            let better_gap = |gap: f32| {
                if prefer_nearby && nearest >= RETURN_DISTANCE && gap >= RETURN_DISTANCE {
                    nearest < gap
                } else {
                    nearest > gap
                }
            };
            if best.is_none_or(|(was_clear, threats, gap)| {
                (clear && !was_clear)
                    || (clear == was_clear
                        && (exposed < threats || (exposed == threats && better_gap(gap))))
            }) {
                best = Some((clear, exposed, nearest));
                best_spawn = Some(spawn);
            }
        }
        best_spawn
    }

    pub(super) fn do_respawn(&mut self, player_id: Uuid) {
        let team = self
            .players
            .iter()
            .find(|p| p.id == player_id)
            .and_then(|p| p.team);
        // A found arsenal is lost at death; the next life starts on the kit.
        let owned = self.equipment_policy() == crate::protocol::EquipmentPolicy::Discovery;
        let fresh = owned.then(|| self.fresh_inventory());
        let Some((sx, sz, yaw, floor)) = self.select_spawn(player_id, team, None) else {
            if let Some(player) = self.players.iter_mut().find(|p| p.id == player_id) {
                player.hp = 0;
                player.respawn_timer = Some(1);
                player.clear_input();
            }
            self.spawn_shields.remove(&player_id);
            return;
        };
        if let Some(player) = self.players.iter_mut().find(|p| p.id == player_id) {
            player.reset_movement_baseline();

            player.x = sx;
            player.y = PLAYER_FLOOR_Y + floor;
            // A fighter that died mid-jump must not respawn still falling.
            player.vy = 0.0;
            player.z = sz;
            player.yaw = yaw;
            player.pitch = 0.0;
            player.ducking = false;
            player.hp = PLAYER_MAX_HP;
            player.armor = 0;
            player.respawn_timer = None;
            player.fire_cooldown = 0;
            player.weapon_ready_at = None;
            player.bloom = 0.0;
            player.repeater_cycle.reset();
            if let Some(weapon) = player.inventory.only() {
                player.weapon = weapon;
            }

            if let Some((mut inventory, weapon)) = fresh {
                if player.inventory.armed() {
                    inventory.arm_magazines();
                }
                // Revision and dry-fire counters keep counting forward.
                player.inventory.restore_entry(&inventory);
                player.weapon = weapon;
                player.last_non_blade_weapon = weapon;
                player.pending_action = Action::default();
                player.jump_requested = false;
                player.reload_requested = false;
                player.fire_requested = false;
                player.just_fired = false;
            } else {
                player.inventory.refill_if_armed();
            }

            self.events.push(GameEvent::Respawn {
                player: player.name.clone(),
            });
            self.spawn_shields.insert(player_id, SPAWN_SHIELD_TICKS);
        }
    }
}
