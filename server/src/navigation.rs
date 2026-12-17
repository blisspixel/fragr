//! Bounded walking routes over the authoritative solid volumes.
//!
//! Graph points are feet positions. Routes are advice to a controller; only
//! normal movement actions can move a fighter or decide collision outcomes.

#[cfg(test)]
use crate::movement::MAX_SOLIDS;
use crate::movement::{Arena, BODY_HEIGHT, CONTACT_EPSILON, MAX_HALF_EXTENT, RADIUS, STEP_UP};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

mod controller;
pub use controller::{NavigationGoal, Navigator};

const CELL: f32 = 1.0;
const MAX_HALF: f32 = MAX_HALF_EXTENT;
const MAX_LAYERS: usize = 8;
const MAX_NODES: usize = 524_288;
const MAX_EDGES: usize = 4_194_304;
const MAX_BUILD_WORK: usize = 256_000_000;
pub const SEARCH_LIMIT: usize = 16_384;
/// Cells around a point searched for a node it walks straight to.
const ANCHOR_REACH: i32 = 2;
/// Cells searched instead from a start with no node within `ANCHOR_REACH`.
const ANCHOR_ESCAPE: i32 = 6;
const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (2, 0),
    (0, 2),
    (-2, 0),
    (0, -2),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteStatus {
    Complete,
    Unreachable,
    BudgetExhausted,
    InvalidPoint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub status: RouteStatus,
    pub points: Vec<[f32; 3]>,
    pub expanded: usize,
}

/// Immutable topology, shared by controllers. Construction is outside the tick.
#[derive(Debug)]
pub struct Navigation {
    arena: Arena,
    span: i32,
    width: usize,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

#[derive(Debug)]
struct Node {
    cell: usize,
    height: f32,
    next_layer: Option<usize>,
    edges: std::ops::Range<usize>,
}

#[derive(Debug)]
struct Edge {
    target: usize,
    cost: usize,
}

struct BuildBudget(usize);

impl BuildBudget {
    fn charge(&mut self, work: usize) -> Result<(), &'static str> {
        self.0 = self
            .0
            .checked_sub(work)
            .ok_or("navigation construction work limit exceeded")?;
        Ok(())
    }
}

impl Navigation {
    /// Nodes and edges, for the maps' build measurements.
    #[cfg(test)]
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.nodes.len(), self.edges.len())
    }

    /// Whether a fighter can see a point through this navigation world's solids.
    pub fn line_of_sight(&self, origin: [f32; 3], target: [f32; 3]) -> bool {
        crate::combat::line_of_sight(origin, target, &self.arena.solids)
    }

    /// Reuse identical immutable geometry across local sessions/controllers.
    /// Weak entries retain no unused maps; the index itself is capped. Serialize
    /// construction so simultaneous joins cannot multiply topology work.
    pub fn shared(arena: Arena) -> Result<Arc<Self>, &'static str> {
        static CACHE: OnceLock<Mutex<Vec<Weak<Navigation>>>> = OnceLock::new();
        let mut cache = CACHE
            .get_or_init(Mutex::default)
            .lock()
            .map_err(|_| "navigation cache unavailable")?;
        cache.retain(|entry| entry.strong_count() > 0);
        for entry in cache.iter().filter_map(Weak::upgrade) {
            if entry.arena == arena {
                return Ok(entry);
            }
        }
        let navigation = Arc::new(Self::new(arena)?);
        if cache.len() == 8 {
            cache.remove(0);
        }
        cache.push(Arc::downgrade(&navigation));
        Ok(navigation)
    }

    pub fn new(arena: Arena) -> Result<Self, &'static str> {
        crate::movement::validate_geometry(arena.half, &arena.solids)?;
        let span = (arena.half / CELL).floor() as i32;
        let width = (span * 2) as usize;
        let count = width * width;
        if count.saturating_mul(arena.solids.len()) > 64_000_000 {
            return Err("navigation construction work limit exceeded");
        }
        let mut budget = BuildBudget(MAX_BUILD_WORK);
        let mut navigation = Self {
            arena,
            span,
            width,
            // Keep the primary node's cell index stable on legacy maps. Lower
            // reachable layers are linked after the primary grid allocation.
            nodes: (0..count)
                .map(|cell| Node {
                    cell,
                    height: f32::NAN,
                    next_layer: None,
                    edges: 0..0,
                })
                .collect(),
            edges: Vec::new(),
        };
        // Cells are visited in row order. A body and all four support
        // probes fit within one radius of the row. Charge the full scan
        // once per row and retain candidate order for the exact tests.
        let mut row = Arena {
            half: navigation.arena.half,
            solids: Vec::new(),
        };
        for cell in 0..count {
            let [x, _, z] = navigation.point(cell);
            if cell % width == 0 {
                budget.charge(navigation.arena.solids.len())?;
                row.solids.clear();
                row.solids.extend(
                    navigation
                        .arena
                        .solids
                        .iter()
                        .copied()
                        .filter(|s| z >= s.min_z - RADIUS && z <= s.max_z + RADIUS),
                );
            }
            budget.charge(row.solids.len())?;
            let mut floors = vec![0.0];
            floors.extend(
                row.solids
                    .iter()
                    .filter(|solid| solid.covers(x, z))
                    .map(|solid| solid.top),
            );
            floors.sort_by(|a, b| b.total_cmp(a));
            floors.dedup();
            let mut previous: Option<usize> = None;
            let mut layers = 0;
            for floor in floors {
                // Base ground needs only the filled-volume and body scans.
                // Its four support probes below return before reading solids.
                let scans = if floor == 0.0 { 2 } else { 6 };
                budget.charge(row.solids.len().saturating_mul(scans))?;
                // A lower surface inside another filled volume is not a floor.
                if row
                    .solids
                    .iter()
                    .any(|solid| solid.bottom <= floor && solid.top > floor && solid.covers(x, z))
                {
                    continue;
                }
                // A waypoint needs support around its centre. An overhead
                // slab cannot masquerade as support for a lower balcony edge.
                let supported = [-0.3, 0.3].iter().all(|dx| {
                    [-0.3, 0.3].iter().all(|dz| {
                        floor == 0.0
                            || row.solids.iter().any(|solid| {
                                solid.bottom <= floor
                                    && solid.top >= floor
                                    && solid.covers(x + dx, z + dz)
                            })
                    })
                });
                if !supported || row.blocked_body_at(x, z, floor, floor + STEP_UP) {
                    continue;
                }
                layers += 1;
                if layers > MAX_LAYERS
                    || (previous.is_some() && navigation.nodes.len() >= MAX_NODES)
                {
                    return Err("navigation layer or node limit exceeded");
                }
                let index = if let Some(previous) = previous {
                    let index = navigation.nodes.len();
                    navigation.nodes.push(Node {
                        cell,
                        height: floor,
                        next_layer: None,
                        edges: 0..0,
                    });
                    navigation.nodes[previous].next_layer = Some(index);
                    index
                } else {
                    navigation.nodes[cell].height = floor;
                    cell
                };
                previous = Some(index);
            }
        }
        // At one-metre spacing, radius inflation makes any intervening flat
        // barrier cover at least one endpoint. Height transitions additionally
        // walk the segment to catch a taller riser before its supporting tread.
        const { assert!(CELL <= RADIUS * 2.0) };
        for index in 0..navigation.nodes.len() {
            let from = navigation.point(index);
            if !from[1].is_finite() {
                continue;
            }
            let first_edge = navigation.edges.len();
            for (direction, (dx, dz)) in DIRECTIONS.iter().enumerate() {
                // A descending edge may cross one cell that cannot support a
                // grounded body beside the ledge. Sweep to the landing beyond
                // it; ordinary flat ground needs no redundant long edges.
                if direction >= 4 {
                    let middle = navigation.neighbour_cell(index, dx / 2, dz / 2);
                    if middle.is_some_and(|cell| {
                        navigation.layers(cell).any(|middle| {
                            let height = navigation.nodes[middle].height;
                            height.is_finite() && height <= from[1] + STEP_UP
                        })
                    }) {
                        continue;
                    }
                }
                let Some(cell) = navigation.neighbour_cell(index, *dx, *dz) else {
                    continue;
                };
                let mut next_layer = Some(cell);
                while let Some(next) = next_layer {
                    next_layer = navigation.nodes[next].next_layer;
                    let to = navigation.point(next);
                    if !to[1].is_finite() || (direction < 4 && to[1] > from[1] + STEP_UP) {
                        continue;
                    }
                    let flat = direction < 4 && from[1] == to[1];
                    if !flat {
                        let steps = ((dx.abs() + dz.abs()) as f32 / (RADIUS * 0.5)).ceil() as usize;
                        budget.charge(
                            (steps * 5 + 3).saturating_mul(navigation.arena.solids.len()),
                        )?;
                    }
                    if flat || navigation.walkable(from, to) {
                        if navigation.edges.len() >= MAX_EDGES {
                            return Err("navigation edge limit exceeded");
                        }
                        navigation.edges.push(Edge {
                            target: next,
                            cost: (dx.abs() + dz.abs()) as usize,
                        });
                    }
                }
            }
            navigation.nodes[index].edges = first_edge..navigation.edges.len();
        }
        Ok(navigation)
    }

    fn point(&self, index: usize) -> [f32; 3] {
        let node = &self.nodes[index];
        [
            (node.cell % self.width) as f32 * CELL - self.span as f32 * CELL + CELL * 0.5,
            node.height,
            (node.cell / self.width) as f32 * CELL - self.span as f32 * CELL + CELL * 0.5,
        ]
    }

    fn layers(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(cell), |index| self.nodes[*index].next_layer)
    }

    fn neighbour_cell(&self, index: usize, dx: i32, dz: i32) -> Option<usize> {
        let cell = self.nodes[index].cell;
        let x = (cell % self.width) as i32 + dx;
        let z = (cell / self.width) as i32 + dz;
        (x >= 0 && z >= 0 && x < self.width as i32 && z < self.width as i32)
            .then(|| z as usize * self.width + x as usize)
    }

    fn valid_point(&self, point: [f32; 3]) -> bool {
        point.iter().all(|v| v.is_finite())
            && point[0].abs() <= self.arena.half - RADIUS
            && point[2].abs() <= self.arena.half - RADIUS
            && (0.0..=MAX_HALF * 2.0).contains(&point[1])
    }

    /// Conservative grounded walk, including the start/end connection to a grid
    /// node. Swept clearance catches corners and arbitrarily thin barriers;
    /// quarter-metre steps update the supporting tread before the next riser.
    pub fn walkable(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        Self::walkable_in(&self.arena, from, to)
    }

    pub(crate) fn walkable_in(arena: &Arena, from: [f32; 3], to: [f32; 3]) -> bool {
        let valid = |point: [f32; 3]| {
            point.iter().all(|value| value.is_finite())
                && point[0].abs() <= arena.half - RADIUS
                && point[2].abs() <= arena.half - RADIUS
                && (0.0..=MAX_HALF * 2.0).contains(&point[1])
        };
        if !valid(from) || !valid(to) {
            return false;
        }
        let mut floor = arena.support_height(from[0], from[2], from[1] + 0.01);
        if (from[1] - floor).abs() > 0.1 {
            return false;
        }
        // A fallen body can overlap a ledge's inflated edge while its feet are
        // outside the solid. Movement permits outward escape from that state;
        // an actual starting point inside a wall is still invalid.
        if arena.solids.iter().any(|solid| {
            solid.top > floor + STEP_UP
                && solid.bottom < floor + BODY_HEIGHT - CONTACT_EPSILON
                && solid.covers(from[0], from[2])
        }) {
            return false;
        }
        let dx = to[0] - from[0];
        let dz = to[2] - from[2];
        let steps = (dx.hypot(dz) / (RADIUS * 0.5)).ceil().max(1.0) as usize;
        let mut previous = from;
        for step in 1..=steps {
            let fraction = step as f32 / steps as f32;
            let x = from[0] + dx * fraction;
            let z = from[2] + dz * fraction;
            if arena.blocked_motion((previous[0], previous[2]), (x, z), floor + STEP_UP) {
                return false;
            }
            let delta = [x - previous[0], 0.0, z - previous[2]];
            let length = delta[0].hypot(delta[2]);
            if length > 0.0 {
                let ray = crate::combat::Ray {
                    origin: [previous[0], floor + STEP_UP, previous[2]],
                    direction: delta.map(|v| v / length),
                };
                if arena.solids.iter().any(|solid| {
                    solid.top > floor + STEP_UP
                        && solid.bottom < floor + BODY_HEIGHT - CONTACT_EPSILON
                        && !(solid.blocks(previous[0], previous[2], RADIUS)
                            && !solid.blocks_motion((previous[0], previous[2]), (x, z), RADIUS))
                        && ray
                            .solid(
                                &crate::movement::Solid {
                                    min_x: solid.min_x - RADIUS,
                                    max_x: solid.max_x + RADIUS,
                                    min_z: solid.min_z - RADIUS,
                                    max_z: solid.max_z + RADIUS,
                                    // Inflate downward so a horizontal ray at
                                    // step height also sweeps the body's head.
                                    bottom: solid.bottom
                                        - (BODY_HEIGHT - STEP_UP - CONTACT_EPSILON),
                                    top: solid.top,
                                },
                                length,
                            )
                            .is_some()
                }) {
                    return false;
                }
            }
            let support = arena.support_height(x, z, floor + STEP_UP);
            // A descending fighter keeps its height while its body clears the
            // ledge. Dropping the probe to ground immediately would collide
            // with the deck it just left and make every large drop unreachable.
            if support >= floor || to[1] >= floor || !arena.blocked_at(x, z, support + STEP_UP) {
                floor = support;
            }
            previous = [x, floor, z];
        }
        (floor - to[1]).abs() <= 0.1 && !arena.blocked_at(to[0], to[2], floor + STEP_UP)
    }

    pub fn floor_below(&self, point: [f32; 3]) -> Option<f32> {
        self.valid_point(point).then(|| {
            self.arena
                .support_height(point[0], point[2], point[1] + STEP_UP)
        })
    }

    /// Coordinate-only intent prefers the standing surface below its world
    /// height. If that surface is filled, use the lowest clear surface above.
    /// This preserves legacy raised pickups without targeting an overhead roof.
    pub fn coordinate_floor(&self, point: [f32; 3]) -> Option<f32> {
        if !self.valid_point(point) {
            return None;
        }
        let [x, reference, z] = point;
        let mut floors = vec![0.0];
        floors.extend(
            self.arena
                .solids
                .iter()
                .filter(|solid| solid.covers(x, z))
                .map(|solid| solid.top),
        );
        floors.sort_by(|a, b| {
            (a > &reference).cmp(&(b > &reference)).then_with(|| {
                if *a <= reference {
                    b.total_cmp(a)
                } else {
                    a.total_cmp(b)
                }
            })
        });
        floors.dedup();
        floors.into_iter().find(|floor| {
            !self
                .arena
                .solids
                .iter()
                .any(|solid| solid.bottom <= *floor && solid.top > *floor && solid.covers(x, z))
                && !self.arena.blocked_body_at(x, z, *floor, *floor + STEP_UP)
        })
    }

    fn anchor(
        &self,
        point: [f32; 3],
        starting: bool,
        obstacles: &[crate::movement::Solid],
    ) -> Option<usize> {
        if !self.valid_point(point) {
            return None;
        }
        self.anchor_within(point, starting, obstacles, ANCHOR_REACH)
            .or_else(|| {
                // A body can stand where no waypoint has room: a corridor
                // exactly two body widths across, its walls on whole metres,
                // leaves every cell centre touching a wall. From there the
                // nearest waypoint is a longer straight walk away. Only a
                // start widens; a goal keeps the usual reach.
                starting
                    .then(|| self.anchor_within(point, starting, obstacles, ANCHOR_ESCAPE))
                    .flatten()
            })
    }

    /// The nearest node within `reach` cells joined to `point` by a straight
    /// walk.
    fn anchor_within(
        &self,
        point: [f32; 3],
        starting: bool,
        obstacles: &[crate::movement::Solid],
        reach: i32,
    ) -> Option<usize> {
        let x = (point[0] / CELL + self.span as f32 - 0.5).round() as i32;
        let z = (point[2] / CELL + self.span as f32 - 0.5).round() as i32;
        let side = (reach * 2 + 1) as usize;
        let mut candidates = Vec::with_capacity(side * side);
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (nx, nz) = (x + dx, z + dz);
                if nx < 0 || nz < 0 || nx >= self.width as i32 || nz >= self.width as i32 {
                    continue;
                }
                let cell = nz as usize * self.width + nx as usize;
                for index in self.layers(cell) {
                    let candidate = self.point(index);
                    if candidate[1].is_finite() {
                        let distance = (point[0] - candidate[0]).hypot(point[2] - candidate[2]);
                        candidates.push((distance, index));
                    }
                }
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        candidates.into_iter().find_map(|(_, index)| {
            let candidate = self.point(index);
            let connected = if starting {
                self.walkable(point, candidate) && Self::obstacle_clear(point, candidate, obstacles)
            } else {
                self.walkable(candidate, point) && Self::obstacle_clear(candidate, point, obstacles)
            };
            connected.then_some(index)
        })
    }

    pub fn route(&self, from: [f32; 3], to: [f32; 3], limit: usize) -> Route {
        self.route_avoiding(from, to, limit, &[])
    }

    /// Filter the cached topology with current physical obstacles. This keeps
    /// the same search budget and never builds topology on the simulation tick.
    pub fn route_avoiding(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        limit: usize,
        obstacles: &[crate::movement::Solid],
    ) -> Route {
        let mut route = Route {
            status: RouteStatus::InvalidPoint,
            points: Vec::new(),
            expanded: 0,
        };
        let (Some(start), Some(goal)) = (
            self.anchor(from, true, obstacles),
            self.anchor(to, false, obstacles),
        ) else {
            return route;
        };
        let heuristic = |index: usize| {
            let cell = self.nodes[index].cell;
            let goal_cell = self.nodes[goal].cell;
            (cell % self.width).abs_diff(goal_cell % self.width)
                + (cell / self.width).abs_diff(goal_cell / self.width)
        };
        let mut costs = vec![usize::MAX; self.nodes.len()];
        let mut parents = vec![usize::MAX; self.nodes.len()];
        let mut queue = BinaryHeap::new();
        costs[start] = 0;
        queue.push(Reverse((heuristic(start), Reverse(0usize), start)));
        let mut nearest = start;
        route.status = RouteStatus::Unreachable;
        while let Some(Reverse((_, Reverse(cost), index))) = queue.pop() {
            if cost != costs[index] {
                continue;
            }
            if index == goal {
                nearest = goal;
                route.status = RouteStatus::Complete;
                break;
            }
            if route.expanded >= limit.min(SEARCH_LIMIT) {
                route.status = RouteStatus::BudgetExhausted;
                break;
            }
            route.expanded += 1;
            for edge in &self.edges[self.nodes[index].edges.clone()] {
                let next = edge.target;
                if !Self::obstacle_clear(self.point(index), self.point(next), obstacles) {
                    continue;
                }
                let next_cost = cost + edge.cost;
                if next_cost < costs[next] {
                    costs[next] = next_cost;
                    parents[next] = index;
                    if (heuristic(next), next) < (heuristic(nearest), nearest) {
                        nearest = next;
                    }
                    queue.push(Reverse((
                        next_cost + heuristic(next),
                        Reverse(next_cost),
                        next,
                    )));
                }
            }
        }
        // A bounded partial route is useful, but never reported as completion.
        if route.status == RouteStatus::Unreachable || nearest == start && nearest != goal {
            return route;
        }
        let mut index = nearest;
        route.points.push(self.point(index));
        while index != start {
            index = parents[index];
            route.points.push(self.point(index));
        }
        route.points.reverse();
        if route.status == RouteStatus::Complete {
            route.points.push(to);
        }
        route
    }

    pub(crate) fn obstacle_clear(
        from: [f32; 3],
        to: [f32; 3],
        obstacles: &[crate::movement::Solid],
    ) -> bool {
        let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let length = delta.iter().map(|value| value * value).sum::<f32>().sqrt();
        let ray = crate::combat::Ray {
            origin: from,
            direction: if length > 0.0 {
                delta.map(|value| value / length)
            } else {
                [0.0; 3]
            },
        };
        obstacles.iter().all(|solid| {
            let expanded = crate::movement::Solid {
                min_x: solid.min_x - RADIUS,
                max_x: solid.max_x + RADIUS,
                min_z: solid.min_z - RADIUS,
                max_z: solid.max_z + RADIUS,
                bottom: solid.bottom - BODY_HEIGHT + CONTACT_EPSILON,
                top: solid.top - CONTACT_EPSILON,
            };
            // At an inflated edge, permit the same outward escape as movement.
            if from[1] >= expanded.bottom
                && from[1] <= expanded.top
                && solid.blocks(from[0], from[2], RADIUS)
                && !solid.blocks_motion((from[0], from[2]), (to[0], to[2]), RADIUS)
            {
                return true;
            }
            ray.solid(&expanded, length).is_none()
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    mod enclosed;
    use super::*;
    use crate::movement::{self, MoveInput, MoveState, Solid};

    fn arena(solids: Vec<Solid>) -> Arena {
        Arena { half: 12.0, solids }
    }

    fn stairs() -> Arena {
        let mut solids = vec![Solid::from_center_top(4.0, 0.0, 3.0, 3.0, 2.0)];
        // Approach the deck from the south, rather than through its west face.
        for i in 0..4 {
            solids.push(Solid::from_center_top(
                4.0,
                -10.0 + i as f32 * 2.0,
                2.0,
                1.0,
                (i + 1) as f32 * 0.5,
            ));
        }
        arena(solids)
    }

    #[test]
    fn shared_geometry_reuses_live_topology_without_aliasing_different_maps() {
        let geometry = arena(vec![Solid::from_center(1.25, 2.75, 0.5, 0.75)]);
        let first = Navigation::shared(geometry.clone()).unwrap();
        let second = Navigation::shared(geometry.clone()).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        let mut changed = geometry;
        changed.solids[0].top += 1.0;
        let other = Navigation::shared(changed).unwrap();
        assert!(!Arc::ptr_eq(&first, &other));
        assert_ne!(first.arena.solids, other.arena.solids);
        assert!(Navigation::shared(Arena {
            half: f32::NAN,
            solids: vec![]
        })
        .is_err());
    }

    /// A corridor two body widths across, its walls on whole metres, has no
    /// waypoint inside: every cell centre touches a wall. A body that steps
    /// in still routes out along it; a goal inside still finds no route.
    #[test]
    fn a_body_in_a_corridor_without_waypoints_still_routes_out() {
        let navigation = Navigation::new(arena(vec![
            Solid::from_center(-4.0, -0.5, 4.0, 0.5),
            Solid::from_center(-4.0, 2.5, 4.0, 0.5),
            Solid::from_center(-8.5, 1.0, 0.5, 2.0),
        ]))
        .unwrap();
        let inside = [-3.6, 0.0, 1.0];
        let outside = [6.0, 0.0, 1.0];
        assert!(!navigation
            .arena
            .blocked_body_at(inside[0], inside[2], 0.0, STEP_UP));
        assert!(
            navigation
                .anchor_within(inside, true, &[], ANCHOR_REACH)
                .is_none(),
            "no waypoint within the usual reach"
        );
        let route = navigation.route(inside, outside, SEARCH_LIMIT);
        assert_eq!(route.status, RouteStatus::Complete);
        assert!(navigation.walkable(inside, route.points[0]));
        assert_ne!(
            navigation.route(outside, inside, SEARCH_LIMIT).status,
            RouteStatus::Complete
        );
    }

    /// Recall Notice seed 44: a sidestep from a tell left the participant in
    /// the pocket behind the dispatch screen. No route found a start there,
    /// so the shared controller stood still for the rest of the trial.
    #[test]
    fn recall_notice_dispatch_pocket_routes_to_the_transfer_record() {
        let map = crate::maps::AuthoredSource::Mission(crate::protocol::MissionId::RecallNotice)
            .load()
            .unwrap();
        let session = crate::session::GameSession::with_authored_map(map);
        let navigation = session.state.map.navigation();
        let record = [-7.5, 3.0, 21.5];
        let stranded = [-7.633_213_5, 3.0, 29.191_862];
        assert_eq!(
            navigation.route(stranded, record, SEARCH_LIMIT).status,
            RouteStatus::Complete
        );
        // Every standing spot along the pocket, not only the recorded one.
        let mut standing = 0;
        for tenth in -114..=-61 {
            let x = tenth as f32 / 10.0;
            for z in [28.6, 29.0, 29.4] {
                if navigation.arena.blocked_body_at(x, z, 3.0, 3.0 + STEP_UP) {
                    continue;
                }
                standing += 1;
                assert_eq!(
                    navigation.route([x, 3.0, z], record, SEARCH_LIMIT).status,
                    RouteStatus::Complete,
                    "stranded at [{x}, {z}]"
                );
            }
        }
        assert!(standing > 100);
    }

    #[test]
    fn temporary_vehicle_obstacles_filter_cached_routes_without_new_topology() {
        let navigation = Navigation::new(arena(vec![])).unwrap();
        let from = [-8.0, 0.0, 0.0];
        let to = [8.0, 0.0, 0.0];
        let hull = Solid::from_center_top(0.0, 0.0, 4.6, 4.0, 1.8);
        let clear = navigation.route(from, to, SEARCH_LIMIT);
        let route = navigation.route_avoiding(from, to, SEARCH_LIMIT, &[hull]);
        assert_eq!(route.status, RouteStatus::Complete);
        assert!(route.points.iter().any(|point| point[2].abs() > 4.5));
        for pair in route.points.windows(2) {
            assert!(Navigation::obstacle_clear(pair[0], pair[1], &[hull]));
        }
        assert_eq!(
            navigation.route_avoiding(from, to, SEARCH_LIMIT, &[]),
            clear
        );
        let bounded = navigation.route_avoiding(from, to, 2, &[hull]);
        assert_eq!(bounded.status, RouteStatus::BudgetExhausted);
        assert_eq!(bounded.expanded, 2);
        assert_eq!(
            navigation
                .route_avoiding(from, [0.0; 3], SEARCH_LIMIT, &[hull])
                .status,
            RouteStatus::InvalidPoint
        );
        assert!(
            !Navigation::obstacle_clear([-6.0, 0.0, 0.0], [6.0, 0.0, 0.0], &[hull]),
            "sweep catches a blocker even when both endpoints are clear"
        );
        let overhead = Solid {
            bottom: 2.0,
            top: 4.0,
            ..hull
        };
        assert!(Navigation::obstacle_clear(from, to, &[overhead]));
        assert!(!Navigation::obstacle_clear([0.0; 3], [0.0; 3], &[hull]));
        assert!(Navigation::obstacle_clear(
            [-5.09, 0.0, 0.0],
            [-5.2, 0.0, 0.0],
            &[hull]
        ));
    }

    fn assert_walks(navigation: &Navigation, from: [f32; 3], to: [f32; 3]) {
        let route = navigation.route(from, to, SEARCH_LIMIT);
        assert_eq!(
            route.status,
            RouteStatus::Complete,
            "{from:?} -> {to:?}: {route:?}"
        );
        let mut state = MoveState {
            x: from[0],
            y: from[1],
            z: from[2],
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw: 0.0,
        };
        let mut navigator = Navigator::default();
        let mut arrived = false;
        for tick in 0..4000 {
            if (state.x - to[0]).hypot(state.z - to[2]) < 0.3 && (state.y - to[1]).abs() < 0.1 {
                arrived = true;
                break;
            }
            let here = [state.x, state.y, state.z];
            let action = navigator.steer(
                navigation,
                here,
                NavigationGoal {
                    feet: to,
                    combat: false,
                },
                crate::protocol::Action {
                    forward: true,
                    ..Default::default()
                },
                tick,
                true,
            );
            state = movement::fighter_step(
                state,
                &MoveInput {
                    forward: action.forward,
                    back: action.back,
                    left: action.left,
                    right: action.right,
                    yaw: action.yaw.unwrap_or(state.yaw),
                    ..MoveInput::default()
                },
                movement::TOP_SPEED,
                0.05,
                &navigation.arena,
            );
        }
        assert!(arrived, "{from:?} -> {to:?}: stalled at {state:?}");
        assert!((state.x - to[0]).hypot(state.z - to[2]) < 0.3);
        assert!((state.y - to[1]).abs() < 0.1);
    }

    pub(crate) fn assert_server_walks(
        map: crate::sim::MapKind,
        navigation: &Navigation,
        from: [f32; 3],
        to: [f32; 3],
    ) {
        use crate::sim::{GameState, PLAYER_FLOOR_Y};
        let mut state = GameState::with_map(map, false);
        state.config.time_limit_ticks = None;
        state.config.boss_spawn_ticks = None;
        state.config.compliance_ping_ticks = None;
        let id = uuid::Uuid::from_u128(67);
        state.add_player(id, "Route Probe".into(), crate::protocol::Role::Human);
        state.start_round();
        state.players[0].x = from[0];
        state.players[0].y = from[1] + PLAYER_FLOOR_Y;
        state.players[0].z = from[2];
        let mut navigator = Navigator::default();
        for tick in 0..4000 {
            let player = &state.players[0];
            let here = [player.x, player.y - PLAYER_FLOOR_Y, player.z];
            if (here[0] - to[0]).hypot(here[2] - to[2]) < 0.3 && (here[1] - to[1]).abs() < 0.1 {
                return;
            }
            let walking = state.walking_arena(&navigation.arena);
            let action = navigator.steer_with_visibility(
                navigation,
                here,
                NavigationGoal {
                    feet: to,
                    combat: false,
                },
                crate::protocol::Action {
                    forward: true,
                    ..Default::default()
                },
                tick,
                true,
                &walking.solids,
            );
            assert!(
                !action.jump,
                "ordinary walking routes do not require jumping"
            );
            let action =
                navigator.avoid_bodies(&walking, id, &state.contact_bodies(), action, tick);
            state.set_action(id, action);
            state.tick(0.05);
            state.take_events();
        }
        let player = &state.players[0];
        panic!(
            "{map:?} server {from:?} -> {to:?}: stopped at ({}, {}, {})",
            player.x,
            player.y - PLAYER_FLOOR_Y,
            player.z
        );
    }

    #[test]
    fn route_finds_stairs_instead_of_walking_into_deck_face() {
        let navigation = Navigation::new(stairs()).unwrap();
        let from = [-2.0, 0.0, 0.0];
        let to = [4.0, 2.0, 0.0];
        assert!(!navigation.walkable(from, to));
        let route = navigation.route(from, to, SEARCH_LIMIT);
        assert!(route.points.iter().any(|point| point[2] < -9.0));
        assert_eq!(route, navigation.route(from, to, SEARCH_LIMIT));
        assert_walks(&navigation, from, to);
        assert_walks(&navigation, to, from);
    }

    #[test]
    fn route_recovers_after_falling_off_a_stair_side() {
        let map = crate::sim::MapKind::Directive17;
        let navigation = Navigation::new(Arena {
            half: map.half_extent(),
            solids: map.solids(),
        })
        .unwrap();
        for (x, z) in [(17.7, 44.3), (44.3, 13.8)] {
            for (sx, sz) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let from = [x * sx, 0.0, z * sz];
                let to = [40.0 * sx, 3.0, 40.0 * sz];
                assert_walks(&navigation, from, to);
                assert_server_walks(map, &navigation, from, to);
            }
        }
        assert_eq!(
            navigation
                .route([40.0, 0.0, 40.0], [0.0; 3], SEARCH_LIMIT)
                .status,
            RouteStatus::InvalidPoint,
            "escape from an inflated edge does not permit routes through a solid"
        );
    }

    #[test]
    fn ctf_bases_are_walkable_on_the_validated_maps() {
        use crate::sim::MapKind;
        for map in [MapKind::Directive17, MapKind::Sector9] {
            let stands = map.ctf_stands().expect("validated CTF map");
            let navigation = Navigation::new(Arena {
                half: map.half_extent(),
                solids: map.solids(),
            })
            .unwrap();
            assert_walks(&navigation, stands[0], stands[1]);
            assert_walks(&navigation, stands[1], stands[0]);
            assert_server_walks(map, &navigation, stands[0], stands[1]);
        }
        for map in [
            MapKind::ComplianceYard,
            MapKind::ReclamationGulch,
            MapKind::TripointWorks,
        ] {
            assert!(map.ctf_stands().is_none(), "{map:?} has no two-base route");
        }
    }

    #[test]
    fn thin_barrier_clearance_and_directed_drop_are_respected() {
        let navigation =
            Navigation::new(arena(vec![Solid::from_center(0.0, 0.0, 0.001, 3.0)])).unwrap();
        assert!(!navigation.walkable([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
        assert_walks(&navigation, [-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        let sealed =
            Navigation::new(arena(vec![Solid::from_center(0.0, 0.0, 0.001, 12.0)])).unwrap();
        assert_eq!(
            sealed
                .route([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], SEARCH_LIMIT)
                .status,
            RouteStatus::Unreachable
        );
        let deck =
            Navigation::new(arena(vec![Solid::from_center_top(0.0, 0.0, 2.0, 2.0, 2.0)])).unwrap();
        assert_eq!(
            deck.route([5.0, 0.0, 0.0], [0.0, 2.0, 0.0], SEARCH_LIMIT)
                .status,
            RouteStatus::Unreachable
        );
        assert_walks(&deck, [0.0, 2.0, 0.0], [5.0, 0.0, 0.0]);
        // Two walls leave less than the fighter's diameter between them.
        let narrow = Navigation::new(arena(vec![
            Solid::from_center(0.0, -6.0, 0.1, 5.7),
            Solid::from_center(0.0, 6.0, 0.1, 5.7),
        ]))
        .unwrap();
        assert_eq!(
            narrow
                .route([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], SEARCH_LIMIT)
                .status,
            RouteStatus::Unreachable
        );
    }

    #[test]
    fn row_filter_keeps_both_edges_of_body_contact() {
        // The thin barrier never covers a cell centre, but the two adjacent
        // rows touch it exactly at the body radius. Compare every base cell
        // with the full collision scan, including the rows beyond the wall.
        let layout = arena(vec![
            Solid::from_center(0.0, 0.125, 4.0, 0.125),
            Solid::from_center(0.0, 5.875, 4.0, 0.125),
        ]);
        let nav = Navigation::new(layout.clone()).unwrap();
        for cell in 0..nav.width * nav.width {
            let [x, _, z] = nav.point(cell);
            let ground = nav.layers(cell).any(|i| nav.nodes[i].height == 0.0);
            assert_eq!(
                ground,
                !layout.blocked_body_at(x, z, 0.0, STEP_UP),
                "{x}, {z}"
            );
        }
    }

    #[test]
    fn invalid_inputs_and_budget_exhaustion_are_explicit() {
        for half in [f32::NAN, f32::INFINITY, 0.0, MAX_HALF + 1.0] {
            assert!(Navigation::new(Arena {
                half,
                solids: vec![]
            })
            .is_err());
        }
        for solid in [
            Solid::from_center(f32::NAN, 0.0, 1.0, 1.0),
            Solid::from_center(0.0, 0.0, -1.0, 1.0),
            Solid::from_center_top(0.0, 0.0, 1.0, 1.0, -1.0),
        ] {
            assert!(Navigation::new(arena(vec![solid])).is_err());
        }
        assert!(Navigation::new(arena(vec![
            Solid::from_center(0.0, 0.0, 1.0, 1.0);
            MAX_SOLIDS + 1
        ]))
        .is_err());
        assert!(Navigation::new(Arena {
            half: MAX_HALF,
            solids: vec![Solid::from_center(0.0, 0.0, 1.0, 1.0); 300],
        })
        .is_err());
        let navigation = Navigation::new(arena(vec![])).unwrap();
        for point in [
            [f32::NAN; 3],
            [12.0, 0.0, 0.0],
            [0.0, 100.0, 0.0],
            [0.0, -1.0, 0.0],
        ] {
            assert_eq!(
                navigation.route(point, [0.0; 3], SEARCH_LIMIT).status,
                RouteStatus::InvalidPoint
            );
            assert_eq!(
                navigation.route([0.0; 3], point, SEARCH_LIMIT).status,
                RouteStatus::InvalidPoint
            );
        }
        let partial = navigation.route([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], 3);
        assert_eq!(partial.status, RouteStatus::BudgetExhausted);
        assert_eq!(partial.expanded, 3);
        assert!(!partial.points.is_empty());
        assert!(partial.points.last().unwrap()[0] < 10.0);
        let empty = navigation.route([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], 0);
        assert_eq!(empty.status, RouteStatus::BudgetExhausted);
        assert!(empty.points.is_empty());
        assert_eq!(
            navigation.route([0.0; 3], [0.0; 3], 0).status,
            RouteStatus::Complete
        );
    }

    #[test]
    fn every_map_pad_has_a_route_that_normal_movement_can_follow() {
        for map in crate::sim::MapKind::ALL {
            let start = std::time::Instant::now();
            let navigation = Navigation::new(Arena {
                half: map.half_extent(),
                solids: map.solids(),
            })
            .unwrap();
            eprintln!(
                "{}: {} nodes, {} solids, built in {:?}",
                map.name(),
                navigation.nodes.len(),
                navigation.arena.solids.len(),
                start.elapsed()
            );
            let ground = if map == crate::sim::MapKind::HoldfastAtoll {
                crate::maps::holdfast::LAND_HEIGHT
            } else {
                0.0
            };
            let centre = [0.0, ground, 0.0];
            for pad in map.pickups() {
                assert_walks(&navigation, centre, [pad.x, pad.floor, pad.z]);
                assert_server_walks(map, &navigation, centre, [pad.x, pad.floor, pad.z]);
            }
            let runtime = crate::maps::RuntimeMap::BuiltIn(map);
            for slot in 0..16 {
                let angle = slot as f32 * std::f32::consts::TAU / 16.0;
                let (x, z, _, floor) = runtime.spawn(angle);
                let from = [x, floor, z];
                assert_walks(&navigation, from, centre);
                assert_server_walks(map, &navigation, from, centre);
            }
        }
    }
}
