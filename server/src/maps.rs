//! The map roster, as data.
//!
//! Every layout lives here and nothing else in the server knows what a map
//! looks like. `sim.rs` asks this module for a `MapDef` and gets bounds, a
//! spawn ring, solids and pads; `MapInfo` carries the same solids to the
//! client and to agents, so there is exactly one copy of the geometry.
//!
//! Layouts are generated from the numbers that matter (ring radii, room
//! pitch, terrace depths) rather than listed box by box, because a list of a
//! hundred and fifty boxes hides the three numbers that actually decide how a
//! map plays. The builders below are the vocabulary: a wall with doors in it,
//! a flight of steps, a terrace ring with stair notches, a pocket of cover
//! around a spawn point.
//!
//! Two rules are absolute and have broken the playtest three times when they
//! were merely remembered instead of tested. The origin must stay walkable:
//! it is the drone's spawn and the fallback when every point on the spawn ring
//! is blocked. And no solid may sit on a spawn point. `validate` and the
//! reachability flood fill in `tests.rs` assert both for every map in the
//! roster, so a layout mistake fails a test rather than a round.

use crate::movement::{Solid, WALL_TOP};
#[cfg(test)]
use crate::movement::{RADIUS, STEP_UP};
use crate::protocol::WeaponType;
use crate::sim::{ArenaPickup, MapKind, PickupKind, ARMOR_PAD_AMOUNT, HEALTH_PAD_AMOUNT};
use std::f32::consts::PI;
use std::sync::OnceLock;

mod authored;
pub(crate) mod compliance_yard;
pub(crate) use authored::encounters::{EnemyPlacement, Hover};
pub(crate) use authored::m17::{Custody, CUSTODY_IN_PACE, CUSTODY_OUT_PACE};
pub(crate) mod holdfast;
pub(crate) mod larak_lot;
pub mod ledges;
pub(crate) mod low_water;
#[cfg(test)]
pub(crate) use authored::epilogue as epilogue_authored;
pub(crate) use authored::m11::SpinePatrol;
pub(crate) use authored::m12 as m12_authored;
pub(crate) use authored::m20 as m20_authored;
pub(crate) use authored::walker::overlaps as walker_solids_overlap;
mod runtime;
mod steps;
pub mod timing;
#[cfg(test)]
mod tour_tests;
pub use authored::AuthoredMap;
pub use runtime::RuntimeMap;
pub(crate) use steps::{MapStep, MAX_MAP_STEPS};

/// One authored-map loader for editable files and registered bundled missions.
#[derive(Debug, Clone)]
pub enum AuthoredSource {
    File(std::path::PathBuf),
    Mission(crate::protocol::MissionId),
}

impl AuthoredSource {
    /// Exact bundled bytes also hashed by the strict loader. Preview needs
    /// identity only and must not build two complete navigation topologies.
    pub(crate) fn bundled_content_sha256(mission: crate::protocol::MissionId) -> [u8; 32] {
        use sha2::Digest;
        let bytes: &[u8] = match mission {
            crate::protocol::MissionId::RecallNotice => {
                include_bytes!("../maps/m01-recall-notice.json")
            }
            crate::protocol::MissionId::PersonsUnknown => {
                include_bytes!("../maps/m02-persons-unknown.json")
            }
            crate::protocol::MissionId::ScheduledService => {
                include_bytes!("../maps/m03-scheduled-service.json")
            }
            crate::protocol::MissionId::NoticeToVacate => {
                include_bytes!("../maps/m04_notice_to_vacate.json")
            }
            crate::protocol::MissionId::NoForwardingAddress => {
                include_bytes!("../maps/m05_no_forwarding_address.json")
            }
            crate::protocol::MissionId::PortOfEntry => {
                include_bytes!("../maps/m06_port_of_entry.json")
            }
            crate::protocol::MissionId::CustodianOfRecord => {
                include_bytes!("../maps/m08_custodian_of_record.json")
            }
            crate::protocol::MissionId::DeclaredGoods => {
                include_bytes!("../maps/m07_declared_goods.json")
            }
            crate::protocol::MissionId::CommonCarrier => {
                include_bytes!("../maps/m10_common_carrier.json")
            }
            crate::protocol::MissionId::RightOfSearch => {
                include_bytes!("../maps/m11_right_of_search.json")
            }
            crate::protocol::MissionId::TermsOfCooperation => {
                include_bytes!("../maps/m12-terms-of-cooperation.json")
            }
            crate::protocol::MissionId::WeightOfPermission => {
                include_bytes!("../maps/m13-weight-of-permission.json")
            }
            crate::protocol::MissionId::LaunchAuthority => {
                include_bytes!("../maps/m14-launch-authority.json")
            }
            crate::protocol::MissionId::CivicPressureValve => {
                include_bytes!("../maps/m15-civic-pressure-valve.json")
            }
            crate::protocol::MissionId::FreedomOfMovement => {
                include_bytes!("../maps/m16-freedom-of-movement.json")
            }
            crate::protocol::MissionId::PeaceWithoutInterruption => {
                include_bytes!("../maps/m17-peace-without-interruption.json")
            }
            crate::protocol::MissionId::AllSystemsNormal => {
                include_bytes!("../maps/m18-all-systems-normal.json")
            }
            crate::protocol::MissionId::PlannedWorks => {
                include_bytes!("../maps/m19-planned-works.json")
            }
            crate::protocol::MissionId::PassengerManifest => {
                include_bytes!("../maps/m09_passenger_manifest.json")
            }
            crate::protocol::MissionId::LocalException => {
                include_bytes!("../maps/m20-local-exception.json")
            }
            crate::protocol::MissionId::StillHere => {
                include_bytes!("../maps/epilogue-still-here.json")
            }
        };
        sha2::Sha256::digest(bytes).into()
    }

    pub fn load(&self) -> std::io::Result<std::sync::Arc<AuthoredMap>> {
        match self {
            Self::File(path) => AuthoredMap::load(path),
            Self::Mission(crate::protocol::MissionId::RecallNotice) => {
                AuthoredMap::read(include_bytes!("../maps/m01-recall-notice.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::PersonsUnknown) => {
                AuthoredMap::read(include_bytes!("../maps/m02-persons-unknown.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::ScheduledService) => {
                AuthoredMap::read(include_bytes!("../maps/m03-scheduled-service.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::NoticeToVacate) => {
                AuthoredMap::read(include_bytes!("../maps/m04_notice_to_vacate.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::NoForwardingAddress) => AuthoredMap::read(
                include_bytes!("../maps/m05_no_forwarding_address.json").as_slice(),
            ),
            Self::Mission(crate::protocol::MissionId::PortOfEntry) => {
                AuthoredMap::read(include_bytes!("../maps/m06_port_of_entry.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::CustodianOfRecord) => {
                AuthoredMap::read(include_bytes!("../maps/m08_custodian_of_record.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::CommonCarrier) => {
                AuthoredMap::read(include_bytes!("../maps/m10_common_carrier.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::RightOfSearch) => {
                AuthoredMap::read(include_bytes!("../maps/m11_right_of_search.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::TermsOfCooperation) => AuthoredMap::read(
                include_bytes!("../maps/m12-terms-of-cooperation.json").as_slice(),
            ),
            Self::Mission(crate::protocol::MissionId::WeightOfPermission) => AuthoredMap::read(
                include_bytes!("../maps/m13-weight-of-permission.json").as_slice(),
            ),
            Self::Mission(crate::protocol::MissionId::LaunchAuthority) => {
                AuthoredMap::read(include_bytes!("../maps/m14-launch-authority.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::CivicPressureValve) => AuthoredMap::read(
                include_bytes!("../maps/m15-civic-pressure-valve.json").as_slice(),
            ),
            Self::Mission(crate::protocol::MissionId::FreedomOfMovement) => {
                AuthoredMap::read(include_bytes!("../maps/m16-freedom-of-movement.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::PeaceWithoutInterruption) => {
                AuthoredMap::read(
                    include_bytes!("../maps/m17-peace-without-interruption.json").as_slice(),
                )
            }
            Self::Mission(crate::protocol::MissionId::AllSystemsNormal) => {
                AuthoredMap::read(include_bytes!("../maps/m18-all-systems-normal.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::PlannedWorks) => {
                AuthoredMap::read(include_bytes!("../maps/m19-planned-works.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::PassengerManifest) => {
                AuthoredMap::read(include_bytes!("../maps/m09_passenger_manifest.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::DeclaredGoods) => {
                AuthoredMap::read(include_bytes!("../maps/m07_declared_goods.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::LocalException) => {
                AuthoredMap::read(include_bytes!("../maps/m20-local-exception.json").as_slice())
            }
            Self::Mission(crate::protocol::MissionId::StillHere) => {
                AuthoredMap::read(include_bytes!("../maps/epilogue-still-here.json").as_slice())
            }
        }
    }
}

/// Immutable collision geometry shared by live movement, navigation and the
/// wire map. Conversion from the authoring layout happens once per map.
pub(crate) fn arena(kind: MapKind) -> &'static crate::movement::Arena {
    static ARENAS: [OnceLock<crate::movement::Arena>; MapKind::ALL.len()] =
        [const { OnceLock::new() }; MapKind::ALL.len()];
    ARENAS[kind.index()].get_or_init(|| {
        let layout = def(kind);
        crate::movement::Arena {
            half: layout.half_extent,
            solids: layout.solids.clone(),
        }
    })
}

/// Ground-level flag stands for two-sided league scenarios. A map without
/// validated stands cannot run capture the flag. Union is the negative X
/// stand and Coalition the positive X stand, matching the spawn halves.
/// Compliance Yard and Central Parking have none. Gulch's compounds face north and
/// south.
/// Tripoint Works has three compounds.
pub(crate) fn ctf_stands(kind: MapKind) -> Option<[[f32; 3]; 2]> {
    match kind {
        MapKind::Directive17 => Some([[-68.0, 0.0, 0.0], [68.0, 0.0, 0.0]]),
        MapKind::Sector9 => Some([[-70.0, 0.0, 0.0], [70.0, 0.0, 0.0]]),
        // Central Parking is the FFA and Duel home; its decks have no two-base route.
        MapKind::ArenaDuel
        | MapKind::ComplianceYard
        | MapKind::ReclamationGulch
        | MapKind::TripointWorks
        | MapKind::HoldfastAtoll
        | MapKind::LowWater => None,
    }
}

/// Sabotage mode data for a map built for it: two plant sites, an attacker
/// yard and a defender hall with their spawn points, muster zones and pistol
/// pads, and the callouts every reader shares. It is mode data, not solids:
/// the geometry stays the one every mode plays.
#[derive(Debug, Clone)]
pub(crate) struct SabotageLayout {
    /// Sites and callouts as readers receive them.
    pub(crate) wire: crate::protocol::SabotageMap,
    /// Spawn points by side index, Union defenders first: x, floor, z, yaw.
    pub(crate) spawns: [Vec<[f32; 4]>; 2],
    /// Muster zone by side index: lowest x, lowest z, highest x, highest z.
    pub(crate) muster: [[f32; 4]; 2],
    /// Clear standing spots around each site, A first: where an anchor holds,
    /// an escort takes the site and a team guards a planted charge.
    pub(crate) holds: [Vec<[f32; 3]>; 2],
    /// Where the attack gathers out of the site's sight before it pushes, A
    /// first, with clear spots around it for a full side.
    pub(crate) stages: [Vec<[f32; 3]>; 2],
    /// The point in mid the attack passes on the way to each stage, A first,
    /// so the walk round never cuts through the defenders' hall.
    pub(crate) approaches: [[f32; 3]; 2],
    /// Whether this fighter still needs the lane approach before its stage.
    pub(crate) approach_needed: fn([f32; 3], [f32; 3]) -> bool,
    /// One personal Tack pad inside each muster zone, within two seconds of
    /// every spawn point: every life starts empty, and the pistol is the
    /// first thing a fighter picks up.
    pub(crate) pads: Vec<ArenaPickup>,
}

impl SabotageLayout {
    pub(crate) fn in_muster(&self, side: usize, x: f32, z: f32) -> bool {
        let [min_x, min_z, max_x, max_z] = self.muster[side];
        x >= min_x && x <= max_x && z >= min_z && z <= max_z
    }
}

pub(crate) fn sabotage_layout(kind: MapKind) -> Option<&'static SabotageLayout> {
    static SECTOR_9: OnceLock<SabotageLayout> = OnceLock::new();
    static LOW_WATER: OnceLock<SabotageLayout> = OnceLock::new();
    match kind {
        MapKind::Sector9 => Some(SECTOR_9.get_or_init(sector_9_sabotage)),
        MapKind::LowWater => Some(LOW_WATER.get_or_init(low_water::sabotage)),
        MapKind::ArenaDuel
        | MapKind::ComplianceYard
        | MapKind::Directive17
        | MapKind::ReclamationGulch
        | MapKind::TripointWorks
        | MapKind::HoldfastAtoll => None,
    }
}

/// Per site, A first: the two points a holding defender watches. One is
/// where the shortest walk from the attackers' spawn comes into view of the
/// site, the other where the walk from the attack's stage does. Both are read
/// off the navigation graph once per map: lanes, never sightings.
pub(crate) type SiteWatch = [[[f32; 3]; 2]; 2];

/// A watched lane is followed out from the site this far at most, metres.
const WATCH_REACH: f32 = 30.0;

pub(crate) fn sabotage_watch(kind: MapKind) -> Option<&'static SiteWatch> {
    static WATCH: [OnceLock<Option<SiteWatch>>; MapKind::ALL.len()] =
        [const { OnceLock::new() }; MapKind::ALL.len()];
    WATCH[kind.index()]
        .get_or_init(|| {
            let layout = sabotage_layout(kind)?;
            let world = navigation(kind);
            let eye = |p: [f32; 3]| [p[0], p[1] + 1.6, p[2]];
            let attack = &layout.spawns[1];
            let spawn = attack.iter().fold([0.0; 3], |sum, p| {
                [sum[0] + p[0], sum[1] + p[1], sum[2] + p[2]]
            });
            let count = attack.len().max(1) as f32;
            let spawn = [spawn[0] / count, spawn[1] / count, spawn[2] / count];
            let lane = |site: [f32; 3], from: [f32; 3]| {
                let route = world.route(site, from, crate::navigation::SEARCH_LIMIT);
                let mut seen = from;
                for point in route.points.iter().skip(1) {
                    let far = (point[0] - site[0]).hypot(point[2] - site[2]);
                    if far > WATCH_REACH || !world.line_of_sight(eye(site), eye(*point)) {
                        break;
                    }
                    seen = *point;
                }
                seen
            };
            let mut watch = [[[0.0; 3]; 2]; 2];
            for (index, site) in layout.wire.sites.iter().enumerate() {
                watch[index] = [
                    lane(site.center, spawn),
                    lane(site.center, layout.stages[index][0]),
                ];
            }
            Some(watch)
        })
        .as_ref()
}

fn personal_tack_pad(id: &str, x: f32, z: f32) -> ArenaPickup {
    ArenaPickup {
        claim: crate::protocol::SupplyClaim::Personal,
        ..weapon_pad(id, WeaponType::Tack, x, z, 0.0)
    }
}

/// Sector 9 as the first Sabotage map. The Union defends the West Hall
/// (parcel sort): A Frame, the correction frame, sits under the Sort Deck, and
/// B Server, the registry server, between the freight stacks. The free
/// coalition musters just inside the East Hall's center door. Mid Doors is the
/// fast route to either site; the north and south mid doors and the West
/// Hall's service door are the slow ones.
fn sector_9_sabotage() -> SabotageLayout {
    use crate::protocol::{Callout, SabotageMap, SabotageSite, SiteId, Team};
    let callout = |id: &str, min: [f32; 2], max: [f32; 2]| Callout {
        id: id.to_string(),
        min,
        max,
    };
    SabotageLayout {
        wire: SabotageMap {
            attackers: Team::Coalition,
            sites: [
                SabotageSite {
                    id: SiteId::A,
                    center: [-38.0, 0.0, -27.0],
                    radius: 3.0,
                },
                SabotageSite {
                    id: SiteId::B,
                    center: [-38.0, 0.0, 27.0],
                    radius: 3.0,
                },
            ],
            callouts: vec![
                callout("a_frame", [-44.0, -33.0], [-32.0, -21.0]),
                callout("b_server", [-44.0, 21.0], [-32.0, 33.0]),
                callout("sort_deck", [-66.0, -47.0], [-50.0, -21.0]),
                callout("mid_doors", [-30.0, -5.0], [30.0, 5.0]),
                callout("defender_hall", [-80.0, -16.0], [-56.0, 16.0]),
                callout("attacker_yard", [26.0, -16.0], [50.0, 16.0]),
                callout("north_mid", [-26.0, -80.0], [26.0, -26.0]),
                callout("south_mid", [-26.0, 26.0], [26.0, 80.0]),
                callout("mid", [-26.0, -26.0], [26.0, 26.0]),
                callout("west_hall", [-80.0, -80.0], [-26.0, 80.0]),
                callout("east_hall", [26.0, -80.0], [80.0, 80.0]),
                callout("service", [-100.0, -100.0], [100.0, 100.0]),
            ],
        },
        spawns: [
            vec![
                [-56.0, 0.0, -9.5, 0.0],
                [-56.0, 0.0, 9.5, 0.0],
                [-52.0, 0.0, -9.0, 0.0],
                [-52.0, 0.0, 9.0, 0.0],
                [-50.0, 0.0, -3.0, 0.0],
                [-50.0, 0.0, 3.0, 0.0],
            ],
            vec![
                [31.0, 0.0, -8.0, PI],
                [31.0, 0.0, 8.0, PI],
                [35.0, 0.0, -8.0, PI],
                [35.0, 0.0, 8.0, PI],
                [31.0, 0.0, -4.0, PI],
                [31.0, 0.0, 4.0, PI],
            ],
        ],
        muster: [[-74.0, -13.0, -48.0, 13.0], [28.0, -13.0, 44.0, 13.0]],
        approaches: [[0.0, 0.0, -42.0], [0.0, 0.0, 42.0]],
        approach_needed: |at, approach| {
            at[0] > -20.0 && (at[2] - approach[2]).abs() > 8.0 && at[2].abs() < approach[2].abs()
        },
        // Just inside the north and south mid doors, behind the freight and the
        // spawn bays, so a site's anchors cannot see the attack gather.
        stages: [
            vec![
                [-33.0, 0.0, -60.0],
                [-31.0, 0.0, -62.0],
                [-35.0, 0.0, -62.0],
                [-31.0, 0.0, -58.0],
                [-35.0, 0.0, -58.0],
                [-33.0, 0.0, -64.0],
            ],
            vec![
                [-33.0, 0.0, 60.0],
                [-31.0, 0.0, 62.0],
                [-35.0, 0.0, 62.0],
                [-31.0, 0.0, 58.0],
                [-35.0, 0.0, 58.0],
                [-33.0, 0.0, 64.0],
            ],
        ],
        holds: [
            vec![
                [-38.0, 0.0, -21.0],
                [-32.0, 0.0, -27.0],
                [-38.0, 0.0, -33.0],
                [-44.0, 0.0, -27.0],
                [-33.0, 0.0, -22.0],
                [-43.0, 0.0, -22.0],
            ],
            vec![
                [-38.0, 0.0, 21.0],
                [-32.0, 0.0, 27.0],
                [-38.0, 0.0, 33.0],
                [-44.0, 0.0, 27.0],
                [-33.0, 0.0, 22.0],
                [-43.0, 0.0, 22.0],
            ],
        ],
        pads: vec![
            personal_tack_pad("sabotage_tack_union", -55.0, 0.0),
            personal_tack_pad("sabotage_tack_coalition", 34.0, 0.0),
        ],
    }
}

struct NavigationCache {
    maps: [OnceLock<std::sync::Arc<crate::navigation::Navigation>>; MapKind::ALL.len()],
}

impl NavigationCache {
    const fn new() -> Self {
        Self {
            maps: [const { OnceLock::new() }; MapKind::ALL.len()],
        }
    }

    fn get(&self, kind: MapKind) -> &crate::navigation::Navigation {
        self.maps[kind.index()].get_or_init(|| {
            crate::navigation::Navigation::shared(arena(kind).clone())
                .expect("the tested map roster must satisfy navigation bounds")
        })
    }

    fn prepare(&self, kind: MapKind, rotate: bool) {
        if rotate {
            for map in MapKind::ALL {
                self.get(map);
            }
        } else {
            self.get(kind);
        }
    }
}

static NAVIGATION: NavigationCache = NavigationCache::new();

pub(crate) fn navigation(kind: MapKind) -> &'static crate::navigation::Navigation {
    NAVIGATION.get(kind)
}

/// Prepare only playable maps before readiness. A fixed-map session must not
/// wait for unrelated large maps, and rotation must not build during a tick.
pub(crate) fn prepare_navigation(kind: MapKind, rotate: bool) {
    NAVIGATION.prepare(kind, rotate);
}

#[cfg(test)]
mod navigation_cache_tests {
    use super::*;

    #[test]
    fn fixed_session_prepares_only_its_map_and_reuses_it() {
        let cache = NavigationCache::new();
        let chosen = MapKind::ArenaDuel;
        cache.prepare(chosen, false);
        for map in MapKind::ALL {
            assert_eq!(cache.maps[map.index()].get().is_some(), map == chosen);
        }
        assert!(std::ptr::eq(cache.get(chosen), cache.get(chosen)));
    }

    #[test]
    fn rotation_prepares_every_map_before_play() {
        let cache = NavigationCache::new();
        cache.prepare(MapKind::ComplianceYard, true);
        assert!(cache.maps.iter().all(|map| map.get().is_some()));
    }
}

/// Everything the simulation needs to run one map.
pub(crate) struct MapDef {
    /// Half width of the playable square, centred on the origin.
    pub(crate) half_extent: f32,
    /// Radius of the ring fighters spawn on.
    pub(crate) spawn_radius: f32,
    pub(crate) solids: Vec<Solid>,
    pub(crate) pickups: Vec<ArenaPickup>,
    /// Extra weapon pads a free-for-all lays down so every spawn is a fair
    /// walk from a gun: every life starts on the Pistol. Team and objective
    /// modes keep their own supply and never see these.
    pub(crate) scrap_pads: Vec<ArenaPickup>,
}

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

/// Depth of one tread, in metres. Two metres rather than a realistic step
/// because collision is a circle of half a metre: the next tread up blocks the
/// last half metre of the one below it, so a shallower tread leaves too little
/// standing room and the reachability flood fill cannot find a foot on it.
const TREAD: f32 = 2.0;
/// Tallest riser a flight of steps uses. Under `STEP_UP`, so every tread is
/// walked onto rather than jumped onto.
const RISE: f32 = 0.5;

/// How much ground a flight climbing `from` to `to` takes up.
fn stair_length(from: f32, to: f32) -> f32 {
    treads(from, to) as f32 * TREAD
}

fn treads(from: f32, to: f32) -> usize {
    (((to - from) / RISE).ceil() as usize).max(1)
}

/// A flight of steps starting at `(x, z)` and climbing in `(dx, dz)`, which
/// must be one of the four axis directions. The first tread's near edge is at
/// the start point and the last tread's far edge is `stair_length` away, at
/// `to`, which is where the deck it serves has to begin.
fn stair_run(x: f32, z: f32, dx: f32, dz: f32, half_across: f32, from: f32, to: f32) -> Vec<Solid> {
    let n = treads(from, to);
    let rise = (to - from) / n as f32;
    let (hx, hz) = if dx != 0.0 {
        (TREAD / 2.0, half_across)
    } else {
        (half_across, TREAD / 2.0)
    };
    (0..n)
        .map(|i| {
            let along = TREAD * (i as f32 + 0.5);
            Solid::from_center_top(
                x + dx * along,
                z + dz * along,
                hx,
                hz,
                from + rise * (i as f32 + 1.0),
            )
        })
        .collect()
}

/// Which way a wall runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Along {
    X,
    Z,
}

/// Where the openings in a wall are: their centres along the run, and how wide
/// each one is either side of that.
#[derive(Debug, Clone, Copy)]
struct Doors<'a> {
    at: &'a [f32],
    half: f32,
}

/// A wall on `line` running between the two ends of `span`, with an opening at
/// each door. Every room in the roster is made of these, which is how "no dead
/// ends" turns into arithmetic: a room with two doors in its walls has two
/// exits by construction.
fn wall_with_doors(
    along: Along,
    line: f32,
    span: (f32, f32),
    half_thick: f32,
    top: f32,
    doors: Doors<'_>,
) -> Vec<Solid> {
    let (from, to) = span;
    let mut cuts: Vec<(f32, f32)> = doors
        .at
        .iter()
        .map(|d| (d - doors.half, d + doors.half))
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Vec::new();
    let mut cursor = from;
    for (lo, hi) in cuts {
        if lo > cursor + 0.05 {
            out.push(segment(along, line, cursor, lo.min(to), half_thick, top));
        }
        cursor = cursor.max(hi);
    }
    if to > cursor + 0.05 {
        out.push(segment(along, line, cursor, to, half_thick, top));
    }
    out
}

fn segment(along: Along, line: f32, a: f32, b: f32, half_thick: f32, top: f32) -> Solid {
    let mid = (a + b) * 0.5;
    let half = (b - a) * 0.5;
    match along {
        Along::X => Solid::from_center_top(mid, line, half, half_thick, top),
        Along::Z => Solid::from_center_top(line, mid, half_thick, half, top),
    }
}

/// Which side of a deck a flight of steps arrives on.
#[derive(Debug, Clone, Copy)]
enum Side {
    North,
    South,
    East,
    West,
}

/// A pocket of cover around every point on the spawn ring: a block behind, and
/// a block off each shoulder, open toward the middle of the map.
///
/// This is the load-bearing piece of every layout. When the arena doubled once
/// before and the cover did not move with it, fighters arrived in open ground
/// and the harness reported four spawn deaths in eight frags. The blocks are
/// set back far enough that the spawn point itself stays clear with a
/// fighter's radius to spare, which is the thing `validate` checks.
///
/// `phase` turns the ring of pockets by that fraction of one pocket's spacing,
/// so a map can keep a pocket off a landmark. `top` is the blocks' upper
/// surface, which must clear a standing fighter's eye on any deck the ring
/// crosses.
fn spawn_pockets(count: usize, radius: f32, phase: f32, top: f32, out: &mut Vec<Solid>) {
    for i in 0..count {
        let angle = PI * 2.0 * (i as f32 + phase) / count as f32;
        let (ox, oz) = (angle.cos(), angle.sin());
        let (tx, tz) = (-oz, ox);
        let (sx, sz) = (ox * radius, oz * radius);
        out.push(Solid::from_center_top(
            sx + ox * 5.5,
            sz + oz * 5.5,
            2.5,
            2.5,
            top,
        ));
        out.push(Solid::from_center_top(
            sx + tx * 6.0,
            sz + tz * 6.0,
            1.8,
            1.8,
            top,
        ));
        out.push(Solid::from_center_top(
            sx - tx * 6.0,
            sz - tz * 6.0,
            1.8,
            1.8,
            top,
        ));
    }
}

/// A raised deck with a flight of steps up to it from each of `sides`. Returns
/// the deck and its stairs, so a caller gets a platform that is reachable by
/// construction rather than by hope.
fn deck_with_stairs(
    cx: f32,
    cz: f32,
    half_x: f32,
    half_z: f32,
    top: f32,
    stair_half: f32,
    sides: &[Side],
) -> Vec<Solid> {
    let mut out = vec![Solid::from_center_top(cx, cz, half_x, half_z, top)];
    for side in sides {
        let run = stair_length(0.0, top);
        let (x, z, dx, dz) = match side {
            Side::North => (cx, cz - half_z - run, 0.0, 1.0),
            Side::South => (cx, cz + half_z + run, 0.0, -1.0),
            Side::East => (cx + half_x + run, cz, -1.0, 0.0),
            Side::West => (cx - half_x - run, cz, 1.0, 0.0),
        };
        out.extend(stair_run(x, z, dx, dz, stair_half, 0.0, top));
    }
    out
}

fn weapon_pad(id: &str, weapon: WeaponType, x: f32, z: f32, floor: f32) -> ArenaPickup {
    ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: id.to_string(),
        kind: PickupKind::Weapon(weapon),
        amount: 0,
        x,
        y: floor + 0.4,
        z,
        floor,
        available: true,
        respawn_timer: None,
        secret: false,
    }
}

fn health_pad(id: &str, x: f32, z: f32, floor: f32) -> ArenaPickup {
    ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: id.to_string(),
        kind: PickupKind::Health,
        amount: HEALTH_PAD_AMOUNT,
        x,
        y: floor + 0.4,
        z,
        floor,
        available: true,
        respawn_timer: None,
        secret: false,
    }
}

fn armor_pad(id: &str, x: f32, z: f32, floor: f32) -> ArenaPickup {
    ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: id.to_string(),
        kind: PickupKind::Armor,
        amount: ARMOR_PAD_AMOUNT,
        x,
        y: floor + 0.4,
        z,
        floor,
        available: true,
        respawn_timer: None,
        secret: false,
    }
}

// ---------------------------------------------------------------------------
// The roster
// ---------------------------------------------------------------------------

/// Directive 17 Substation: a decommissioned transformer bowl.
///
/// Four raised quadrant decks surround a ground-level cross and exposed
/// central pickups. Stairs and drops connect the decks to the lower routes.
/// This is the current bowl layout, not the earlier concentric terraces.
fn directive_17() -> MapDef {
    let half = 75.0;
    let spawn = 50.0;
    let mut s = Vec::with_capacity(140);

    // Four quadrant decks around a pit, with a cross of ground corridors
    // between them on the axes. An earlier version of this map used concentric
    // terrace rings, which read beautifully and pinned the playtest agents
    // against a metre and a half of riser for forty seconds at a time: from a
    // quadrant deck every route to the bowl is either a ramp or a drop, and
    // there is no wall an agent can face and have no answer to.
    let deck_top = 3.0;
    let run = stair_length(0.0, deck_top);
    for (sx, sz) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let (cx, cz) = (sx * 40.0, sz * 40.0);
        s.push(Solid::from_center_top(cx, cz, 20.0, 20.0, deck_top));
        // Three flights up each inner face rather than one. With a single
        // flight per face an agent walking at a target across the pit meets
        // three metres of deck wall and has no way to know the stairs are
        // twenty metres to its left.
        for offset in [-12.0f32, 0.0, 12.0] {
            s.extend(stair_run(
                cx + offset,
                cz - sz * (20.0 + run),
                0.0,
                sz,
                4.0,
                0.0,
                deck_top,
            ));
            s.extend(stair_run(
                cx - sx * (20.0 + run),
                cz + offset,
                sx,
                0.0,
                4.0,
                0.0,
                deck_top,
            ));
        }
    }

    // Service cover: on the decks, which is the map's tight ground, and in
    // the corridors, which are its long ones.
    for (sx, sz) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        s.push(Solid::from_center_top(
            sx * 52.0,
            sz * 52.0,
            5.0,
            5.0,
            deck_top + 3.5,
        ));
        s.push(Solid::from_center_top(
            sx * 30.0,
            sz * 58.0,
            3.0,
            3.0,
            deck_top + 3.5,
        ));
    }
    for (cx, cz) in [(38.0f32, 0.0f32), (-38.0, 0.0), (0.0, 38.0), (0.0, -38.0)] {
        s.push(Solid::from_center(cx, cz, 3.0, 3.0));
    }
    // Loading bays on the spawn ring. Without them six fighters could not all
    // open out of each other's rail lanes. A half-step phase keeps the deck
    // diagonals, their health pads and the deck-to-pit shot open, and the
    // blocks stand a service stack high so they still screen on a deck.
    spawn_pockets(16, spawn, 0.5, deck_top + 3.5, &mut s);

    MapDef {
        half_extent: half,
        spawn_radius: spawn,
        solids: s,
        pickups: vec![
            weapon_pad("pad_rail", WeaponType::Rail, 0.0, -7.0, 0.0),
            weapon_pad("pad_scatter", WeaponType::Scatter, -60.0, 0.0, 0.0),
            weapon_pad("pad_flechette", WeaponType::Flechette, 60.0, 0.0, 0.0),
            health_pad("pad_health_n", -40.0, -40.0, deck_top),
            health_pad("pad_health_s", 40.0, 40.0, deck_top),
            armor_pad("pad_armor", 0.0, 7.0, 0.0),
        ],
        scrap_pads: vec![
            weapon_pad("scrap_scatter_s", WeaponType::Scatter, -1.0, 34.0, 0.0),
            weapon_pad("scrap_rocket_n", WeaponType::Rocket, 1.0, -34.0, 0.0),
        ],
    }
}

/// Sector 9 Transit Hall: a freight interchange.
///
/// Figure eight flow, and the Dust II answer. Two long halls either side of a
/// mid plaza, joined by three doors each way with the middle one on the
/// straight line between them, so two fighters holding forward from opposite
/// halls meet at Mid Doors after about five seconds. A service corridor runs
/// right round the outside of the building, which is what turns a chase into a
/// loop instead of a corner. The rail is on the East Hall inspection deck,
/// seen down the whole length of the hall.
fn sector_9() -> MapDef {
    let half = 100.0;
    let spawn = 55.0;
    let thick = 0.7;
    let mut s = Vec::with_capacity(120);

    // The building shell, with a service corridor between it and the boundary.
    for line in [-80.0f32, 80.0] {
        s.extend(wall_with_doors(
            Along::Z,
            line,
            (-80.0, 80.0),
            thick,
            WALL_TOP,
            Doors {
                at: &[-40.0, 40.0],
                half: 3.5,
            },
        ));
        s.extend(wall_with_doors(
            Along::X,
            line,
            (-80.0, 80.0),
            thick,
            WALL_TOP,
            Doors {
                at: &[-40.0, 0.0, 40.0],
                half: 3.5,
            },
        ));
    }
    // Mid Doors: the chokepoint, and two service doors well off the line.
    for line in [-26.0f32, 26.0] {
        s.extend(wall_with_doors(
            Along::Z,
            line,
            (-80.0, 80.0),
            thick,
            WALL_TOP,
            Doors {
                at: &[-58.0, 0.0, 58.0],
                half: 3.0,
            },
        ));
    }

    // One inspection deck per hall, placed through the origin from each other
    // rather than mirrored, so the halls read differently and still play fair.
    for (cx, cz) in [(58.0f32, 34.0f32), (-58.0, -34.0)] {
        s.extend(deck_with_stairs(
            cx,
            cz,
            8.0,
            5.0,
            2.0,
            2.5,
            &[Side::North, Side::South],
        ));
    }
    // Freight stacks down each hall.
    for (cx, cz) in [
        (40.0f32, -40.0f32),
        (66.0, -20.0),
        (44.0, 62.0),
        (-40.0, 40.0),
        (-66.0, 20.0),
        (-44.0, -62.0),
    ] {
        if (cx, cz) == (40.0, -40.0) || (cx, cz) == (-40.0, 40.0) {
            // A longer freight row screens the neighboring bay's approach
            // while both ends still lead around the load.
            s.push(Solid::from_center(cx, cz - cz.signum(), 4.0, 5.0));
        } else {
            s.push(Solid::from_center(cx, cz, 4.0, 4.0));
        }
    }
    // Mid, with the hub itself left open.
    for (cx, cz) in [(-12.0, -12.0), (12.0, -12.0), (-12.0, 12.0), (12.0, 12.0)] {
        s.push(Solid::from_center(cx, cz, 2.5, 2.5));
    }
    // Freight bays on the spawn ring: without them the halls could not open
    // eight fighters out of each other's rail lanes. The south flechette pad
    // sits behind the south bay rather than inside it.
    spawn_pockets(16, spawn, 0.0, WALL_TOP, &mut s);

    // Freight dividers extend the cardinal bays past their first step into
    // the hall. The old shoulder blocks screened the spawn but exposed the
    // next few metres to neighboring bays. Keep the middle loading aisle and
    // rear service approaches open, with a clear choice at each rack end.
    for x in [-6.0, 6.0] {
        for z in [-50.0, 50.0] {
            s.push(Solid::from_center(x, z, 1.8, 5.0));
            s.push(Solid::from_center(z, x, 5.0, 1.8));
        }
    }
    // Paired staging stacks break the diagonal hall-to-bay lane without
    // closing either side of the inspection-deck approach.
    for (x, z) in [(42.0, 10.0), (-42.0, -10.0)] {
        s.push(Solid::from_center(x, z, 2.0, 3.0));
    }
    // Inspection staging sits beside the decks, not across either stair.
    // It interrupts the side hall's uninterrupted north/south firing lane.
    // It stands flush against the deck's hall face: a body-wide slot between
    // them caught anyone who stepped off the deck there, with no way out.
    for (x, z) in [(47.0, 34.0), (-47.0, -34.0)] {
        s.push(Solid::from_center(x, z, 3.0, 3.0));
    }
    // B's freight approach has no inspection deck to break its firing lane.
    // A loading stack makes the entry turn, with a passage at either end.
    s.push(Solid::from_center_top(-31.75, 50.0, 1.75, 3.0, 2.5));

    MapDef {
        half_extent: half,
        spawn_radius: spawn,
        solids: s,
        pickups: vec![
            weapon_pad("pad_rail", WeaponType::Rail, 58.0, 34.0, 2.0),
            weapon_pad("pad_scatter", WeaponType::Scatter, -58.0, -34.0, 2.0),
            weapon_pad("pad_flechette", WeaponType::Flechette, 0.0, -66.0, 0.0),
            health_pad("pad_health_n", -90.0, 0.0, 0.0),
            health_pad("pad_health_s", 90.0, 0.0, 0.0),
            armor_pad("pad_armor", 0.0, 14.0, 0.0),
        ],
        scrap_pads: vec![
            weapon_pad("scrap_scatter_sw", WeaponType::Scatter, -15.05, 36.81, 0.0),
            weapon_pad("scrap_scatter_ne", WeaponType::Scatter, 15.05, -36.81, 0.0),
            weapon_pad(
                "scrap_scatter_west_hall",
                WeaponType::Scatter,
                -80.8,
                39.0,
                0.0,
            ),
            weapon_pad(
                "scrap_scatter_east_hall",
                WeaponType::Scatter,
                80.8,
                -39.0,
                0.0,
            ),
        ],
    }
}

/// Reclamation Gulch: a materials recovery site between two weighbridge
/// stations.
///
/// Weigh stations flank a winding wash. The exposed Rail knoll is the
/// fastest crossing. Cuts through the ridges lead to sheltered flank routes.
fn reclamation_gulch() -> MapDef {
    let half = 140.0;
    let spawn = 92.0;
    let mut s = Vec::with_capacity(120);
    // The old river bends twice between the weigh stations. Cut the
    // playable ground back to the banks. The point bars on opposite
    // sides face each other across the wash, with room for the scale
    // road to turn alongside each compound's side entrance.
    for sign in [-1.0_f32, 1.0] {
        for (near, far, bank, top) in [
            (-140.0, -111.0, 40.0, 16.0),
            (-111.0, -96.0, 54.0, 12.0),
            (-96.0, -77.0, 61.0, 10.0),
            (-77.0, -58.0, 79.0, 15.0),
            (-58.0, -44.0, 92.0, 12.0),
            (-44.0, -26.0, 103.0, 9.0),
            (-26.0, -14.0, 88.0, 13.0),
            (-14.0, 12.0, 102.0, 17.0),
            (12.0, 24.0, 85.0, 11.0),
            (24.0, 49.0, 98.0, 14.0),
            (49.0, 78.0, 76.0, 18.0),
            (78.0, 98.0, 49.0, 13.0),
            (98.0, 112.0, 56.0, 9.0),
            (112.0, 140.0, 40.0, 14.0),
        ] {
            s.push(Solid::from_center_top(
                sign * (half + bank) * 0.5,
                sign * (near + far) * 0.5,
                (half - bank) * 0.5,
                (far - near) * 0.5,
                top,
            ));
        }
        s.push(Solid::from_center_top(0.0, sign * 132.0, 40.0, 8.0, 15.0));

        // The gate overlooks a fork. Take the short inside turn to
        // contest the knoll or skirt the spur towards the ridge stairs.
        // Its hooked end hides movement from the opposite gate.
        for (x, z, hx, hz, height) in [
            (-1.5, 59.5, 2.5, 4.5, 5.0),
            (-6.0, 61.0, 2.0, 5.0, 6.5),
            (-10.0, 58.0, 2.0, 5.0, 9.5),
            (-14.0, 56.0, 2.0, 4.0, 7.0),
            (-13.0, 51.0, 6.0, 5.0, 8.0),
            (-17.0, 43.0, 4.0, 4.0, 5.5),
            (35.0, 62.0, 7.0, 6.0, 7.0),
            (43.0, 56.0, 5.0, 4.0, 5.0),
            (33.0, -18.0, 6.0, 8.0, 8.0),
            (26.0, -10.0, 5.0, 5.0, 6.0),
            (36.0, 22.0, 7.0, 4.0, 5.0),
        ] {
            s.push(Solid::from_center_top(sign * x, sign * z, hx, hz, height));
        }
    }

    // Two compounds, one at each end, identical and mirrored.
    for sign in [-1.0f32, 1.0] {
        let cz = 104.0 * sign;
        // Gulch-facing wall with a gate, back wall solid, flanks with gates.
        s.extend(wall_with_doors(
            Along::X,
            cz - 20.0 * sign,
            (-32.0, 32.0),
            0.8,
            WALL_TOP,
            Doors {
                at: &[0.0],
                half: 4.0,
            },
        ));
        s.extend(wall_with_doors(
            Along::X,
            cz + 20.0 * sign,
            (-32.0, 32.0),
            0.8,
            WALL_TOP,
            Doors { at: &[], half: 0.0 },
        ));
        let z_span = (
            (cz - 20.0 * sign).min(cz + 20.0 * sign),
            (cz - 20.0 * sign).max(cz + 20.0 * sign),
        );
        for x in [-32.0f32, 32.0] {
            s.extend(wall_with_doors(
                Along::Z,
                x,
                z_span,
                0.8,
                WALL_TOP,
                Doors {
                    at: &[cz],
                    half: 4.0,
                },
            ));
        }
        // The walkway along the back wall, with a flight up at each end.
        let top = 3.0;
        let run = stair_length(0.0, top);
        let deck_z = cz + 15.0 * sign;
        s.push(Solid::from_center_top(0.0, deck_z, 26.0, 3.0, top));
        for x in [-16.0f32, 16.0] {
            s.extend(stair_run(
                x,
                deck_z - (3.0 + run) * sign,
                0.0,
                sign,
                2.0,
                0.0,
                top,
            ));
        }
    }

    // The knoll in the middle of the gulch: the rail, and nowhere to hide.
    // 1.1 m: a plain jump onto its open sides, never the 1.2 m that only a
    // clean running jump cleared (#538).
    let knoll = 1.1;
    s.extend(deck_with_stairs(
        0.0,
        -14.0,
        6.0,
        6.0,
        knoll,
        2.0,
        &[Side::North, Side::South, Side::East, Side::West],
    ));

    // Opposing breaks in the ridges connect the outer wash to mid.
    for sign in [-1.0f32, 1.0] {
        let cx = 62.0 * sign;
        let top = 2.0;
        let run = stair_length(0.0, top);
        for (near, far) in [(-62.0, -20.0), (-8.0, 62.0)] {
            s.push(Solid::from_center_top(
                cx,
                sign * (near + far) * 0.5,
                7.0,
                (far - near) * 0.5,
                top,
            ));
        }
        for z in [-40.0f32, 0.0, 40.0] {
            s.extend(stair_run(
                cx - (7.0 + run) * sign,
                z,
                sign,
                0.0,
                2.5,
                0.0,
                top,
            ));
        }
        for z in [-24.0f32, 24.0] {
            s.extend(stair_run(
                cx + (7.0 + run) * sign,
                z,
                -sign,
                0.0,
                2.5,
                0.0,
                top,
            ));
        }
    }

    // Scrap piles scattered down the gulch.
    for (cx, cz) in [
        (-26.0f32, -52.0f32),
        (26.0, -52.0),
        (-26.0, 52.0),
        (26.0, 52.0),
        (-12.0, 34.0),
        (12.0, -34.0),
    ] {
        s.push(Solid::from_center(cx, cz, 3.5, 3.5));
    }
    // Weighbridge bays on the spawn ring: without them twelve fighters could
    // not open out of each other's rail lanes. The compound weapon pads sit
    // just behind the bays that cross the compounds.
    spawn_pockets(16, spawn, 0.0, WALL_TOP, &mut s);

    MapDef {
        half_extent: half,
        spawn_radius: spawn,
        solids: s,
        pickups: vec![
            weapon_pad("pad_rail", WeaponType::Rail, 0.0, -14.0, knoll),
            weapon_pad("pad_scatter", WeaponType::Scatter, 0.0, -104.0, 0.0),
            weapon_pad("pad_flechette", WeaponType::Flechette, 0.0, 104.0, 0.0),
            health_pad("pad_health_n", -62.0, 0.0, 2.0),
            health_pad("pad_health_s", 62.0, 0.0, 2.0),
            armor_pad("pad_armor", 0.0, 20.0, 0.0),
        ],
        scrap_pads: vec![
            weapon_pad("scrap_rail_e", WeaponType::Rail, 77.0, 5.0, 0.0),
            weapon_pad("scrap_rail_w", WeaponType::Rail, -77.0, -5.0, 0.0),
            weapon_pad("scrap_scatter_sw", WeaponType::Scatter, -95.0, 35.0, 0.0),
            weapon_pad("scrap_scatter_ne", WeaponType::Scatter, 95.0, -35.0, 0.0),
            weapon_pad("scrap_scatter_se", WeaponType::Scatter, 35.0, 35.0, 0.0),
            weapon_pad("scrap_scatter_nw", WeaponType::Scatter, -35.0, -35.0, 0.0),
        ],
    }
}

/// Tripoint Works is a reclamation plant. Receiving and dispatch flank the
/// northern approach. Sorting narrows into the south hall. The plaza is
/// a fast exposed link, with a longer return through each working yard.
fn tripoint_works() -> MapDef {
    let half = 160.0;
    let spawn = 105.0;
    let mut s = Vec::with_capacity(180);

    // Cut the playable outline into the surrounding plant. The two north
    // wings wrap around the scale house and freight sheds. The south narrows
    // to a sorting hall with a service lane around its back. Keep the
    // structural grid outside the yards solid, including the four corners.
    for sign in [-1.0_f32, 1.0] {
        for (edge, near, far, top) in [
            (19.0, -160.0, -115.0, 14.0),
            (55.0, -115.0, -101.0, 10.0),
            (111.0, -101.0, -96.0, 16.0),
            (140.0, -96.0, -24.0, 12.0),
            (122.0, -24.0, 20.0, 18.0),
            (113.0, 20.0, 52.0, 11.0),
            (94.0, 52.0, 81.0, 15.0),
            (58.0, 81.0, 110.0, 9.0),
            (37.0, 110.0, 160.0, 13.0),
        ] {
            s.push(Solid::from_center_top(
                sign * (half + edge) * 0.5,
                (near + far) * 0.5,
                (half - edge) * 0.5,
                (far - near) * 0.5,
                top,
            ));
        }
    }
    s.push(Solid::from_center_top(0.0, -145.0, 19.0, 15.0, 9.0));
    s.push(Solid::from_center_top(0.0, 157.0, 37.0, 3.0, 16.0));

    // Three compounds. Same shell, three different interiors.
    for (i, angle_deg) in [90.0f32, 210.0, 330.0].into_iter().enumerate() {
        let angle = angle_deg.to_radians();
        let (bx, bz) = (angle.cos() * 118.0, angle.sin() * 118.0);
        // The shell: four walls, a gate in each, so no compound is a trap and
        // none is easier to hold than another.
        for line in [bz - 26.0, bz + 26.0] {
            s.extend(wall_with_doors(
                Along::X,
                line,
                (bx - 26.0, bx + 26.0),
                0.8,
                WALL_TOP,
                Doors {
                    at: &[bx],
                    half: 4.0,
                },
            ));
        }
        for line in [bx - 26.0, bx + 26.0] {
            s.extend(wall_with_doors(
                Along::Z,
                line,
                (bz - 26.0, bz + 26.0),
                0.8,
                WALL_TOP,
                Doors {
                    at: &[bz],
                    half: 4.0,
                },
            ));
        }
        // A firing walkway inside every compound, same height, same two ways
        // up, so all three are equally defensible.
        s.extend(deck_with_stairs(
            bx,
            bz - 18.0,
            12.0,
            3.0,
            2.0,
            2.0,
            &[Side::East, Side::West],
        ));
        match i {
            // Sorting racks repeat at a fixed pitch.
            0 => {
                for dx in [-10.0f32, 10.0] {
                    for dz in [2.0f32, 14.0] {
                        s.push(Solid::from_center(bx + dx, bz + dz, 3.0, 2.0));
                    }
                }
            }
            // Receiving sorts mixed salvage, with no two loads quite like
            // each other.
            1 => {
                for (dx, dz, hx, hz) in [
                    (-13.0f32, 3.0f32, 4.5f32, 1.8f32),
                    (-2.0, 12.0, 2.2, 3.6),
                    (9.0, 1.0, 3.1, 2.7),
                    (14.0, 13.0, 1.6, 4.4),
                    (0.0, -2.0, 2.8, 1.5),
                ] {
                    s.push(Solid::from_center(bx + dx, bz + dz, hx, hz));
                }
            }
            // Dispatch has a single large drum beside the loading lane.
            _ => s.push(Solid::from_center(bx, bz + 8.0, 9.0, 9.0)),
        }
    }

    // Three yards on the arcs between the compounds. Each is a raised
    // pad with three ways up and four flanking blocks, so taking one is a
    // three-sided problem rather than a doorway.
    for angle_deg in [30.0f32, 150.0, 270.0] {
        let angle = angle_deg.to_radians();
        let (zx, zz) = (angle.cos() * 62.0, angle.sin() * 62.0);
        s.extend(deck_with_stairs(
            zx,
            zz,
            8.0,
            8.0,
            2.0,
            2.5,
            &[Side::North, Side::East, Side::West],
        ));
        for (dx, dz) in [(-17.0, -17.0), (17.0, -17.0), (-17.0, 17.0), (17.0, 17.0)] {
            s.push(Solid::from_center(zx + dx, zz + dz, 3.0, 3.0));
        }
    }

    // Three ridge spurs looking into the middle, with wide gaps between them,
    // so the plaza is covered from three sides and campable from none.
    for angle_deg in [90.0f32, 210.0, 330.0] {
        let angle = angle_deg.to_radians();
        let (rx, rz) = (angle.cos() * 30.0, angle.sin() * 30.0);
        s.extend(deck_with_stairs(
            rx,
            rz,
            9.0,
            9.0,
            2.0,
            2.5,
            &[Side::North, Side::South],
        ));
    }

    // Receiving. Take the truck scale for height or pass along either side.
    // The weighhouse breaks the diagonal from the northern Rail platform.
    s.extend(deck_with_stairs(
        -56.0,
        -59.0,
        9.0,
        5.0,
        1.5,
        2.5,
        &[Side::East, Side::West],
    ));
    s.push(Solid::from_center_top(-58.0, -72.0, 7.0, 3.0, 6.0));
    s.push(Solid::from_center_top(-46.0, -46.0, 6.0, 2.5, 3.0));

    // Dispatch. A straight loading lane between offset trailer bays has
    // two crossovers. Approach the Rail from the exposed apron or behind
    // the long trailer, then exit towards the east gate.
    for (x, z, hx, hz, height) in [
        (64.0, -67.0, 7.0, 3.0, 4.0),
        (52.0, -51.0, 8.0, 3.0, 3.5),
        (37.0, -68.0, 3.0, 7.0, 5.5),
        (77.0, -21.0, 4.0, 10.0, 6.0),
        (-77.0, -21.0, 4.0, 10.0, 6.0),
        (91.0, 13.0, 7.0, 3.0, 3.5),
        (-91.0, 13.0, 7.0, 3.0, 3.5),
    ] {
        s.push(Solid::from_center_top(x, z, hx, hz, height));
    }

    // Sorting. Split the conveyor runs to give both flanks a crossing.
    // A tall transfer tower screens the approach to each side deck.
    for sign in [-1.0_f32, 1.0] {
        for (x, z, hx, hz, height) in [
            (12.0, 60.0, 3.0, 8.0, 2.5),
            (12.0, 81.0, 3.0, 6.0, 2.5),
            (28.0, 71.0, 4.0, 5.0, 8.0),
            (54.0, 62.0, 7.0, 2.0, 3.5),
        ] {
            s.push(Solid::from_center_top(sign * x, z, hx, hz, height));
        }
    }

    // Sorting bays interrupt the outer ring's opening rail lanes. Their inward
    // mouths and shoulder gaps leave a choice of routes toward the yards.
    spawn_pockets(16, spawn, 0.0, WALL_TOP, &mut s);

    MapDef {
        half_extent: half,
        spawn_radius: spawn,
        solids: s,
        pickups: vec![
            weapon_pad("pad_rail", WeaponType::Rail, 0.0, -62.0, 2.0),
            weapon_pad("pad_scatter", WeaponType::Scatter, 53.7, 31.0, 2.0),
            weapon_pad("pad_flechette", WeaponType::Flechette, -53.7, 31.0, 2.0),
            health_pad("pad_health_n", 0.0, 130.0, 0.0),
            health_pad("pad_health_s", 0.0, -118.0, 0.0),
            armor_pad("pad_armor", -14.0, 0.0, 0.0),
        ],
        scrap_pads: vec![
            weapon_pad("scrap_rail_0", WeaponType::Rail, 0.0, 83.0, 0.0),
            weapon_pad("scrap_rail_1", WeaponType::Rail, -71.9, -41.5, 0.0),
            weapon_pad("scrap_rail_2", WeaponType::Rail, 71.9, -41.5, 0.0),
            weapon_pad("scrap_scatter_0", WeaponType::Scatter, 10.2, -91.0, 0.0),
            weapon_pad("scrap_scatter_1", WeaponType::Scatter, 73.7, 54.3, 0.0),
            weapon_pad("scrap_scatter_2", WeaponType::Scatter, -83.9, 36.7, 0.0),
        ],
    }
}

// ---------------------------------------------------------------------------
// Lookup
// ---------------------------------------------------------------------------

fn build(kind: MapKind) -> MapDef {
    match kind {
        MapKind::ArenaDuel => larak_lot::build(),
        MapKind::ComplianceYard => compliance_yard::build(),
        MapKind::Directive17 => directive_17(),
        MapKind::Sector9 => sector_9(),
        MapKind::ReclamationGulch => reclamation_gulch(),
        MapKind::TripointWorks => tripoint_works(),
        MapKind::HoldfastAtoll => holdfast::build(),
        MapKind::LowWater => low_water::build(),
    }
}

/// Every map, built once. Layouts are pure functions of constants, so building
/// them on first use and handing out references costs one allocation for the
/// life of the process instead of one per collision query.
pub(crate) fn def(kind: MapKind) -> &'static MapDef {
    static DEFS: OnceLock<Vec<MapDef>> = OnceLock::new();
    let defs = DEFS.get_or_init(|| MapKind::ALL.iter().copied().map(build).collect());
    &defs[kind.index()]
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// What is wrong with a layout. Empty means the map is safe to play, by the
/// rules that have actually broken playtests: cover on the origin, cover on a
/// spawn point, a pad inside a wall, a pad or a spawn nobody can walk to.
#[cfg(test)]
pub(crate) fn validate(kind: MapKind) -> Vec<String> {
    let def = def(kind);
    let name = kind.name();
    let mut problems = Vec::new();

    let origin_floor = origin_floor(kind);
    if blocked_at(kind, 0.0, 0.0, origin_floor + STEP_UP)
        || support_height(kind, 0.0, 0.0, origin_floor + STEP_UP) != origin_floor
    {
        problems.push(format!("{name}: the origin is not clear, walkable floor"));
    }

    if let Some(table) = spawn_table(kind) {
        for (slot, [x, floor, z, _]) in table.iter().copied().enumerate() {
            // A slot may stand under a bay ceiling, so ask from its own floor.
            if blocked_at(kind, x, z, floor + STEP_UP)
                || (support_height(kind, x, z, floor + STEP_UP) - floor).abs() > 0.01
            {
                problems.push(format!("{name}: spawn slot {slot} lacks clear floor"));
            }
            if x.abs() + RADIUS > def.half_extent || z.abs() + RADIUS > def.half_extent {
                problems.push(format!("{name}: spawn slot {slot} is outside the boundary"));
            }
        }
    } else {
        let mut clear_spawns = 0;
        let samples = 64;
        for i in 0..samples {
            let angle = PI * 2.0 * (i as f32) / samples as f32;
            let (x, z) = (
                angle.cos() * def.spawn_radius,
                angle.sin() * def.spawn_radius,
            );
            if can_stand(kind, x, z) {
                clear_spawns += 1;
            }
        }
        if clear_spawns < 8 {
            problems.push(format!(
                "{name}: only {clear_spawns} of {samples} spawn ring angles are clear"
            ));
        }
    }
    if def.spawn_radius + RADIUS >= def.half_extent {
        problems.push(format!("{name}: the spawn ring is outside the boundary"));
    }

    let mut ids = std::collections::HashSet::new();
    for pad in def.pickups.iter().chain(&def.scrap_pads) {
        if !ids.insert(pad.id.as_str()) {
            problems.push(format!("{name}: pad id {} is used twice", pad.id));
        }
    }
    for pad in def.pickups.iter().chain(&def.scrap_pads) {
        if pad.x.abs() + RADIUS > def.half_extent || pad.z.abs() + RADIUS > def.half_extent {
            problems.push(format!("{name}: pad {} is outside the boundary", pad.id));
        }
        if blocked_at(kind, pad.x, pad.z, pad.floor + STEP_UP) {
            problems.push(format!("{name}: pad {} is inside a solid", pad.id));
        }
        let stands_on = support_height(kind, pad.x, pad.z, pad.floor + STEP_UP);
        if (stands_on - pad.floor).abs() > 0.01 {
            problems.push(format!(
                "{name}: pad {} says floor {:.2} but the ground there is {stands_on:.2}",
                pad.id, pad.floor
            ));
        }
    }

    if let Some(stands) = ctf_stands(kind) {
        for (i, stand) in stands.iter().enumerate() {
            let [x, floor, z] = *stand;
            if x.abs() < def.half_extent / 3.0
                || x.abs() + RADIUS > def.half_extent
                || z.abs() + RADIUS > def.half_extent
            {
                problems.push(format!("{name}: flag stand {i} is outside its back third"));
            }
            if !can_stand(kind, x, z) || (stand_height(kind, x, z) - floor).abs() > 0.01 {
                problems.push(format!("{name}: flag stand {i} lacks clear ground"));
            }
            if def
                .pickups
                .iter()
                .any(|pad| (pad.x - x).hypot(pad.z - z) < 5.0)
            {
                problems.push(format!("{name}: flag stand {i} overlaps a pickup"));
            }
        }
    }

    problems.extend(unreachable(kind));
    problems
}

/// The height a fighter would stand at if it were put down at `(x, z)`: the
/// top of whatever is there, or the floor. Unlike `support_height` this has no
/// ceiling, because a spawn is placed on the surface rather than arriving at
/// it from somewhere.
#[cfg(test)]
pub(crate) fn stand_height(kind: MapKind, x: f32, z: f32) -> f32 {
    support_height(kind, x, z, f32::INFINITY)
}

/// Is there room to stand at `(x, z)`? True when nothing more than a step
/// above the local surface crowds the fighter, which is the question a spawn
/// point has to answer. Asking whether the point is blocked from the base
/// floor is the wrong question on a map whose rim is a terrace.
#[cfg(test)]
pub(crate) fn can_stand(kind: MapKind, x: f32, z: f32) -> bool {
    !blocked_at(kind, x, z, stand_height(kind, x, z) + STEP_UP)
}

/// Blocked for a fighter that can climb to `climb`.
#[cfg(test)]
pub(crate) fn blocked_at(kind: MapKind, x: f32, z: f32, climb: f32) -> bool {
    arena(kind).blocked_at(x, z, climb)
}

/// The surface under `(x, z)` for a fighter that can reach `ceiling`.
pub(crate) fn support_height(kind: MapKind, x: f32, z: f32, ceiling: f32) -> f32 {
    arena(kind).support_height(x, z, ceiling)
}

/// The floor at the origin: the drone's spawn and the last-resort fallback.
#[cfg(test)]
fn origin_floor(kind: MapKind) -> f32 {
    if kind == MapKind::HoldfastAtoll {
        holdfast::LAND_HEIGHT
    } else {
        0.0
    }
}

/// An explicit spawn table (x, floor, z, yaw) for a map that does not use a
/// ring.
#[cfg(test)]
pub(crate) fn spawn_table(kind: MapKind) -> Option<&'static [[f32; 4]]> {
    match kind {
        MapKind::ArenaDuel => Some(&larak_lot::SPAWNS[..]),
        MapKind::LowWater => Some(&low_water::SPAWNS[..]),
        _ => None,
    }
}

/// Every floor a fighter can walk to from the origin, by cell. A layered flood
/// fill: a cell can be reached at several heights, so a deck over a walkable
/// floor (a bridge over a pit) keeps both. It steps up and down by the same
/// rules the movement step uses and lets a fighter drop off any edge.
#[cfg(test)]
pub(crate) struct Reach {
    span: i32,
    width: usize,
    floors: Vec<Vec<f32>>,
}

#[cfg(test)]
impl Reach {
    pub(crate) fn from_origin(kind: MapKind) -> Self {
        let def = def(kind);
        let span = def.half_extent.floor() as i32;
        let width = (span * 2 + 1) as usize;
        let mut reach = Self {
            span,
            width,
            floors: vec![Vec::new(); width * width],
        };
        let mut queue = std::collections::VecDeque::new();
        let origin_floor = origin_floor(kind);
        let origin = reach.index(0, 0);
        reach.floors[origin].push(origin_floor);
        queue.push_back((0i32, 0i32, origin_floor));
        let arena = arena(kind);
        while let Some((ix, iz, floor)) = queue.pop_front() {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (ix + dx, iz + dz);
                if nx.abs() > span || nz.abs() > span {
                    continue;
                }
                let (wx, wz) = (nx as f32, nz as f32);
                let climb = floor + STEP_UP;
                if arena.blocked_body_at(wx, wz, floor, climb) {
                    continue;
                }
                let next = arena.support_height(wx, wz, climb);
                let cell = reach.index(nx, nz);
                if reach.floors[cell].iter().any(|f| (f - next).abs() < 0.01) {
                    continue;
                }
                reach.floors[cell].push(next);
                queue.push_back((nx, nz, next));
            }
        }
        reach
    }

    fn index(&self, ix: i32, iz: i32) -> usize {
        ((iz + self.span) as usize) * self.width + (ix + self.span) as usize
    }

    /// The reached floor nearest `floor` at the cell holding `(x, z)`.
    pub(crate) fn floor_near(&self, x: f32, z: f32, floor: f32) -> Option<f32> {
        let (ix, iz) = (x.round() as i32, z.round() as i32);
        if ix.abs() > self.span || iz.abs() > self.span {
            return None;
        }
        self.floors[self.index(ix, iz)]
            .iter()
            .copied()
            .min_by(|a, b| (a - floor).abs().total_cmp(&(b - floor).abs()))
    }
}

/// Reports anything a fighter cannot walk to from the origin. This is the
/// test that catches a sealed room, a deck with no stairs, and a pit nobody
/// can climb out of, before the playtest does.
#[cfg(test)]
pub(crate) fn unreachable(kind: MapKind) -> Vec<String> {
    let def = def(kind);
    let reach = Reach::from_origin(kind);
    let name = kind.name();
    let mut problems = Vec::new();
    for pad in def.pickups.iter().chain(&def.scrap_pads) {
        match reach.floor_near(pad.x, pad.z, pad.floor) {
            None => problems.push(format!("{name}: pad {} is unreachable", pad.id)),
            Some(floor) if (floor - pad.floor).abs() > STEP_UP => problems.push(format!(
                "{name}: pad {} sits at {:.2} but is only reachable at {floor:.2}",
                pad.id, pad.floor
            )),
            Some(_) => {}
        }
    }
    if let Some(stands) = ctf_stands(kind) {
        for (i, [x, floor, z]) in stands.into_iter().enumerate() {
            match reach.floor_near(x, z, floor) {
                None => problems.push(format!("{name}: flag stand {i} is unreachable")),
                Some(height) if (height - floor).abs() > STEP_UP => {
                    problems.push(format!("{name}: flag stand {i} has an unreachable floor"))
                }
                Some(_) => {}
            }
        }
    }
    if let Some(table) = spawn_table(kind) {
        for (slot, [x, floor, z, _]) in table.iter().copied().enumerate() {
            if !reach
                .floor_near(x, z, floor)
                .is_some_and(|reached| (reached - floor).abs() < 0.01)
            {
                problems.push(format!("{name}: spawn slot {slot} is unreachable"));
            }
        }
        return problems;
    }
    let mut reachable_spawns = 0;
    for i in 0..16 {
        let angle = PI * 2.0 * (i as f32) / 16.0;
        let (x, z) = (
            angle.cos() * def.spawn_radius,
            angle.sin() * def.spawn_radius,
        );
        if can_stand(kind, x, z) && reach.floor_near(x, z, stand_height(kind, x, z)).is_some() {
            reachable_spawns += 1;
        }
    }
    if reachable_spawns < 8 {
        problems.push(format!(
            "{name}: only {reachable_spawns} of 16 spawn points are reachable from the origin"
        ));
    }
    problems
}

/// Every place a fighter can walk off a ledge and land where no direction
/// moves it again. A fall keeps the body overlapping the ledge's inflated
/// footprint, and movement then only lets it out through that ledge's nearest
/// face; a wall closer than a body width beyond that face closes the only way
/// out, so the fighter stands frozen until it dies. Walks the live step off
/// every edge of every raised top, so it finds the trap the way a player does.
#[cfg(test)]
pub(crate) fn ledge_traps(kind: MapKind) -> Vec<String> {
    use crate::movement::{live_step, MoveInput, MoveState, DT_LIVE, TOP_SPEED};
    let arena = arena(kind);
    let reach = Reach::from_origin(kind);
    let name = kind.name();
    let walk = |state: MoveState, yaw: f32, ticks: usize| {
        let input = MoveInput {
            forward: true,
            yaw,
            ..MoveInput::default()
        };
        (0..ticks).fold(state, |s, _| {
            live_step(s, &input, TOP_SPEED, DT_LIVE, arena)
        })
    };
    let mut problems = Vec::new();
    for solid in &arena.solids {
        let top = solid.top;
        // (edge midpoint axis, outward yaw, fixed coordinate, span)
        let edges = [
            (true, 0.0, solid.max_x - 0.3, (solid.min_z, solid.max_z)),
            (true, PI, solid.min_x + 0.3, (solid.min_z, solid.max_z)),
            (
                false,
                PI / 2.0,
                solid.max_z - 0.3,
                (solid.min_x, solid.max_x),
            ),
            (
                false,
                -PI / 2.0,
                solid.min_z + 0.3,
                (solid.min_x, solid.max_x),
            ),
        ];
        for (along_z, yaw, fixed, (low, high)) in edges {
            let mut t = low + 0.25;
            while t < high - 0.25 {
                let (x, z) = if along_z { (fixed, t) } else { (t, fixed) };
                t += 0.5;
                let standing = (arena.support_height(x, z, top + STEP_UP) - top).abs() < 0.01
                    && !arena.blocked_body_at(x, z, top, top + STEP_UP)
                    && reach
                        .floor_near(x, z, top)
                        .is_some_and(|floor| (floor - top).abs() < 0.01);
                if !standing {
                    continue;
                }
                let start = MoveState {
                    x,
                    z,
                    y: top,
                    vx: 0.0,
                    vz: 0.0,
                    vy: 0.0,
                    yaw,
                };
                let landed = walk(start, yaw, 30);
                if landed.y >= top - STEP_UP {
                    continue; // never left the ledge
                }
                let free = (0..8).any(|turn| {
                    let out = walk(landed, PI / 4.0 * turn as f32, 10);
                    (out.x - landed.x).hypot(out.z - landed.z) > 0.25
                });
                if !free {
                    problems.push(format!(
                        "{name}: walking off the ledge at ({x:.2}, {z:.2}) top {top:.2} traps a fighter at ({:.2}, {:.2})",
                        landed.x, landed.z
                    ));
                }
            }
        }
    }
    problems
}

/// Pads the shared navigator cannot walk a fighter to from the open floor at
/// the map's origin within a minute: the route a rule bot would take to a pad
/// it wants. A pad the static reach check passes can still be a pad no bot
/// ever arrives at.
#[cfg(test)]
pub(crate) fn pad_route_failures(kind: MapKind) -> Vec<String> {
    use crate::navigation::{NavigationGoal, Navigator};
    use crate::protocol::{Action, Role};
    use crate::sim::{GameState, PLAYER_FLOOR_Y};
    let def = def(kind);
    let start = origin_floor(kind);
    let mut failures = Vec::new();
    for pad in def.pickups.iter().chain(&def.scrap_pads) {
        let mut state = GameState::with_map(kind, false);
        state.config.time_limit_ticks = None;
        state.config.boss_spawn_ticks = None;
        state.config.compliance_ping_ticks = None;
        let id = uuid::Uuid::from_u128(4242);
        state.add_player(id, "Pad route".into(), Role::Human);
        state.start_round();
        state.vehicles.clear();
        state.players[0].x = 0.0;
        state.players[0].y = start + PLAYER_FLOOR_Y;
        state.players[0].z = 0.0;
        let goal = [pad.x, pad.floor, pad.z];
        let mut navigator = Navigator::default();
        let mut arrived = false;
        for _ in 0..20 * 60 {
            let player = &state.players[0];
            let feet = [player.x, player.y - PLAYER_FLOOR_Y, player.z];
            if (feet[0] - goal[0]).hypot(feet[2] - goal[2]) <= 0.6
                && (feet[1] - goal[1]).abs() <= 0.1
            {
                arrived = true;
                break;
            }
            let action = navigator.steer(
                state.map.navigation(),
                feet,
                NavigationGoal {
                    feet: goal,
                    combat: false,
                },
                Action::default(),
                state.tick,
                true,
            );
            state.set_action(id, action);
            state.tick(0.05);
            state.take_events();
            state.players[0].hp = 100;
        }
        if !arrived {
            let p = &state.players[0];
            failures.push(format!(
                "{}: no walked route to {} at ({:.1}, {:.1}, {:.1}); stopped at ({:.1}, {:.1}, {:.1})",
                kind.name(),
                pad.id,
                pad.x,
                pad.floor,
                pad.z,
                p.x,
                p.y - PLAYER_FLOOR_Y,
                p.z
            ));
        }
    }
    failures
}

#[cfg(test)]
impl Reach {
    /// Every reached standing floor, as (x, floor, z) on the 1 m grid.
    pub(crate) fn floors(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.floors
            .iter()
            .enumerate()
            .flat_map(move |(index, floors)| {
                let ix = (index % self.width) as i32 - self.span;
                let iz = (index / self.width) as i32 - self.span;
                floors
                    .iter()
                    .map(move |floor| [ix as f32, *floor, iz as f32])
            })
    }
}

/// How far a level line of sight runs from `eye` along `dir` (a unit vector
/// in x and z) before a solid or the map's edge stops it. Solids are crossed
/// only where they span the eye's height, so a bridge overhead or a kerb
/// underfoot does not stop the line.
#[cfg(test)]
pub(crate) fn sight_length(kind: MapKind, eye: [f32; 3], dir: [f32; 2]) -> f32 {
    let arena = arena(kind);
    let half = arena.half;
    // Leaving the square.
    let mut best = f32::INFINITY;
    for (p, d) in [(eye[0], dir[0]), (eye[2], dir[1])] {
        if d > 1e-6 {
            best = best.min((half - p) / d);
        } else if d < -1e-6 {
            best = best.min((-half - p) / d);
        }
    }
    for solid in &arena.solids {
        if !(solid.bottom < eye[1] && eye[1] < solid.top) {
            continue;
        }
        let (mut near, mut far) = (0.0f32, best);
        let mut hit = true;
        for (p, d, lo, hi) in [
            (eye[0], dir[0], solid.min_x, solid.max_x),
            (eye[2], dir[1], solid.min_z, solid.max_z),
        ] {
            if d.abs() < 1e-6 {
                if p < lo || p > hi {
                    hit = false;
                    break;
                }
            } else {
                let (a, b) = ((lo - p) / d, (hi - p) / d);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if near > far {
                    hit = false;
                    break;
                }
            }
        }
        if hit {
            best = best.min(near);
        }
    }
    best.max(0.0)
}

/// The longest level sightline a standing fighter has anywhere on the map,
/// along the eight compass directions from every reached floor cell that
/// `keep` accepts: (length, eye, direction).
#[cfg(test)]
pub(crate) fn longest_sightline(
    kind: MapKind,
    keep: impl Fn([f32; 3]) -> bool,
) -> (f32, [f32; 3], [f32; 2]) {
    let reach = Reach::from_origin(kind);
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let dirs = [
        [1.0, 0.0],
        [-1.0, 0.0],
        [0.0, 1.0],
        [0.0, -1.0],
        [s, s],
        [s, -s],
        [-s, s],
        [-s, -s],
    ];
    let mut best = (0.0, [0.0; 3], [0.0; 2]);
    for [x, floor, z] in reach.floors().filter(|at| keep(*at)) {
        if arena(kind).blocked_body_at(x, z, floor, floor + STEP_UP) {
            continue;
        }
        let eye = [x, floor + 1.6, z];
        for dir in dirs {
            let length = sight_length(kind, eye, dir);
            if length > best.0 {
                best = (length, eye, dir);
            }
        }
    }
    best
}

/// Walk one fighter from `from` to `to` with the rule bots' own navigator
/// through the real 20 Hz tick, on plain walking: no jumps. Returns the ticks
/// taken, or `None` past `bound`.
#[cfg(test)]
pub(crate) fn walk_route(kind: MapKind, from: [f32; 3], to: [f32; 3], bound: u32) -> Option<u32> {
    use crate::navigation::{NavigationGoal, Navigator};
    use crate::protocol::{Action, Role};
    use crate::sim::{GameState, PLAYER_FLOOR_Y};
    let mut state = GameState::with_map(kind, false);
    state.config.time_limit_ticks = None;
    state.config.boss_spawn_ticks = None;
    state.config.compliance_ping_ticks = None;
    let id = uuid::Uuid::from_u128(100);
    state.add_player(id, "Route".into(), Role::Agent);
    state.start_round();
    {
        let p = &mut state.players[0];
        p.x = from[0];
        p.y = from[1] + PLAYER_FLOOR_Y;
        p.z = from[2];
        p.vy = 0.0;
    }
    let navigation = navigation(kind);
    let mut nav = Navigator::default();
    for elapsed in 0..bound {
        let p = &state.players[0];
        let here = [p.x, p.y - PLAYER_FLOOR_Y, p.z];
        if std::env::var_os("LOCALEXCEPTION_ROUTE_TRACE").is_some() && elapsed % 40 == 0 {
            eprintln!("route t{elapsed} {here:?}");
        }
        if (here[0] - to[0]).hypot(here[2] - to[2]) < 0.6 && (here[1] - to[1]).abs() < 0.2 {
            return Some(elapsed);
        }
        let walking = state.walking_arena(arena(kind));
        let action = nav.steer_with_visibility(
            navigation,
            here,
            NavigationGoal {
                feet: to,
                combat: false,
            },
            Action {
                forward: true,
                ..Default::default()
            },
            state.tick,
            true,
            &walking.solids,
        );
        assert!(!action.jump, "{} routes use ordinary walking", kind.name());
        state.set_action(id, action);
        state.tick(0.05);
        state.take_events();
    }
    None
}

/// Prints the layout measurements the wave 19 review compares before and
/// after: longest level sightlines, the navigation graph and crossing walks.
/// `cargo test -p localexception-server --lib yard_and_water_layout_table -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn yard_and_water_layout_table() {
    let fmt = |(length, eye, dir): (f32, [f32; 3], [f32; 2])| {
        format!(
            "{length:.1} m from ({:.0}, {:.1}, {:.0}) along ({:.2}, {:.2})",
            eye[0],
            eye[1] - 1.6,
            eye[2],
            dir[0],
            dir[1]
        )
    };
    for kind in [MapKind::ComplianceYard, MapKind::LowWater] {
        let name = kind.name();
        let street = if kind == MapKind::LowWater { 3.0 } else { 0.0 };
        eprintln!(
            "{name}: extent {:.0} m, {} solids",
            def(kind).half_extent * 2.0,
            def(kind).solids.len()
        );
        eprintln!(
            "{name}: longest line anywhere {}",
            fmt(longest_sightline(kind, |_| true))
        );
        eprintln!(
            "{name}: longest line from the main floor {}",
            fmt(longest_sightline(kind, |[_, floor, _]| (floor - street)
                .abs()
                < 0.01
                || floor < 0.01))
        );
        if kind == MapKind::LowWater {
            eprintln!(
                "{name}: longest trench line {}",
                fmt(longest_sightline(kind, |[_, floor, z]| floor < 0.5 && z.abs() < 4.0))
            );
        }
        let started = std::time::Instant::now();
        let navigation = crate::navigation::Navigation::shared(arena(kind).clone()).unwrap();
        let (nodes, edges) = navigation.size();
        eprintln!(
            "{name}: navigation {nodes} nodes, {edges} edges, built in {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
        let corner = def(kind).half_extent - 5.5;
        let floor = if kind == MapKind::LowWater {
            street
        } else {
            0.0
        };
        for (from, to) in [
            ([-corner, floor, -corner], [corner, floor, corner]),
            ([corner, floor, -corner], [-corner, floor, corner]),
        ] {
            let ticks = walk_route(kind, from, to, 20 * 60);
            eprintln!(
                "{name}: corner walk {from:?} -> {to:?}: {}",
                ticks.map_or("over 60 s".into(), |t| format!("{:.1} s", t as f32 / 20.0))
            );
        }
    }
}
