use super::*;

#[test]
fn walker_floor_graze_keeps_splash_separate_from_registered_direct_hit() {
    let map = crate::maps::AuthoredMap::read(
        include_bytes!("../../../maps/test/walker_foundation_development.json").as_slice(),
    )
    .unwrap();
    let mut state = GameState::with_authored_map(map);
    let owner = Uuid::from_u128(481);
    state.add_player(owner, "Rocket contact".into(), crate::protocol::Role::Agent);
    state.walker.as_mut().unwrap().state.phase = crate::protocol::WalkerPhase::Recovery;
    let arena = state.current_arena().into_owned();
    for (ray, expected_direct, expected_damage) in [
        (
            Ray {
                origin: [-3.1205, 0.5, -1.4],
                direction: [0.0, -1.0, 0.0],
            },
            false,
            43,
        ),
        (
            Ray {
                origin: [-4.0, 1.0, -1.4],
                direction: [1.0, 0.0, 0.0],
            },
            true,
            108,
        ),
    ] {
        let (distance, direct) = state
            .earliest_rocket_contact(&ray, 2.0, &arena, &[], &[], owner)
            .unwrap();
        assert_eq!(
            matches!(direct, Some(Direct::Solid { index: 1 })),
            expected_direct
        );
        let position = ray.point((distance - grenade::CONTACT_EPSILON).max(0.0));
        let rocket = Rocket {
            id: 1,
            owner_id: owner,
            position: ray.origin,
            velocity: [0.0; 3],
            launched_at: 0,
            age_ticks: 0,
            blocked_origin: false,
        };
        let before = state.walker.as_ref().unwrap().state.hp;
        state.resolve_rocket(&rocket, ray.origin, position, direct, &arena);
        assert_eq!(
            before - state.walker.as_ref().unwrap().state.hp,
            expected_damage
        );
    }
}
use crate::inventory::Inventory;
use crate::protocol::{
    AmmoPool, CampaignActor, EnemyKind, EnemyPhase, EquipmentPolicy, Role, Team, WeaponType,
    NINE_COLUMN_RECORD_VERSION,
};
use crate::vehicles::Jeep;

fn world(solids: serde_json::Value) -> GameState {
    let document = serde_json::json!({
        "version": 1,
        "map_id": 1097,
        "name": "Rocket fixture",
        "half_extent": 80,
        "ground": "concrete",
        "equipment": "discovery",
        "solids": solids,
        "spawns": [{"id": "entry", "feet": [0.0, 0.0, 0.0], "yaw": 0.0}],
        "landmarks": [{"id": "exit", "feet": [20.0, 0.0, 0.0]}]
    });
    let map =
        crate::maps::AuthoredMap::read(serde_json::to_vec(&document).unwrap().as_slice()).unwrap();
    GameState::with_authored_map(map)
}

fn arm(state: &mut GameState, id: u128, x: f32, z: f32) -> Uuid {
    let id = Uuid::from_u128(id);
    state.add_player(id, format!("Fighter {id}"), Role::Agent);
    let player = state
        .players
        .iter_mut()
        .find(|player| player.id == id)
        .unwrap();
    player.x = x;
    player.z = z;
    player.y = PLAYER_FLOOR_Y;
    player.yaw = 0.0;
    player.pitch = 0.0;
    player.team = None;
    player.campaign = None;
    player.hp = 100;
    player.armor = 0;
    player.inventory = Inventory::new(EquipmentPolicy::Discovery);
    id
}

fn grant(state: &mut GameState, id: Uuid, rounds: u16) {
    let player = state
        .players
        .iter_mut()
        .find(|player| player.id == id)
        .unwrap();
    player.inventory = Inventory::new(EquipmentPolicy::Discovery);
    assert!(player.inventory.grant_weapon(WeaponType::Rocket));
    if rounds > 4 {
        assert!(player.inventory.grant_ammo(AmmoPool::Rockets, rounds - 4) > 0);
    }
    player.weapon = WeaponType::Rocket;
    player.fire_cooldown = 0;
}

fn fly(state: &mut GameState, steps: u32) {
    for _ in 0..steps {
        state.tick += 1;
        let arena = state.current_arena().into_owned();
        state.tick_rockets(0.05, &arena, &[], &[]);
    }
}

fn launch_and_hold(state: &mut GameState, id: Uuid) {
    assert!(state.launch_rocket(id));
    let arena = state.current_arena().into_owned();
    state.tick_rockets(0.05, &arena, &[], &[]);
}

fn column(state: &GameState, id: Uuid) -> crate::protocol::WeaponCounts {
    *state
        .player_record(id)
        .unwrap()
        .total
        .weapon(WeaponType::Rocket)
}

#[test]
fn ordinary_tick_snapshot_age_recovers_the_authoritative_rocket_launch_tick() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    state.round_state = crate::sim::RoundState::Active;
    let previous = state.snapshot();
    state.set_action(
        shooter,
        crate::protocol::Action {
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let launched = state.snapshot();
    assert_eq!(launched.rockets.len(), 1);
    assert_eq!(launched.rockets[0].age_ticks, 0);
    let launch_tick = launched.tick - u64::from(launched.rockets[0].age_ticks);
    assert!(launch_tick > previous.tick);
    state.set_action(shooter, crate::protocol::Action::default());
    for age in 1..=3 {
        state.tick(0.05);
        let flying = state.snapshot();
        assert_eq!(flying.rockets.len(), 1);
        assert_eq!(flying.rockets[0].age_ticks, age);
        assert_eq!(
            flying.tick - u64::from(flying.rockets[0].age_ticks),
            launch_tick
        );
        assert!(
            launch_tick <= launched.tick,
            "already synchronized flight is not a new launch"
        );
    }
}

#[test]
fn launch_tick_does_not_hit_a_distant_body_and_later_flight_does() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 9.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    assert_eq!(state.players[1].hp, 100);
    assert!(state.explosion_results.is_empty());
    assert_eq!(state.rocket_states().len(), 1);
    assert_eq!(state.rocket_states()[0].age_ticks, 0);
    assert_eq!(column(&state, shooter).attacks, 1);
    fly(&mut state, 20);
    assert!(state.rockets.is_empty());
    assert_eq!(state.explosion_results.len(), 1);
    assert!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp
            < 100
    );
    let counts = column(&state, shooter);
    assert_eq!(counts.attacks, 1);
    assert_eq!(counts.damaging_attacks, 1);
    assert_eq!(counts.connects, 1);
    assert_eq!(counts.heads, 0);
    assert!(counts.hp_damage > 0);
}

#[test]
fn a_body_that_leaves_the_line_is_missed() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 12.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    for _ in 0..30 {
        let player = state
            .players
            .iter_mut()
            .find(|player| player.id == target)
            .unwrap();
        player.z += 3.0;
        state.tick += 1;
        let arena = state.current_arena().into_owned();
        state.tick_rockets(0.05, &arena, &[], &[]);
    }
    assert_eq!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp,
        100
    );
    assert!(state.explosion_results.is_empty());
}

#[test]
fn thin_wall_stops_the_rocket_and_blocks_splash() {
    let mut state = world(serde_json::json!([{
        "id": "pane",
        "min": [4.0, 0.0, -8.0],
        "max": [4.05, 4.0, 8.0],
        "surface": "service_steel"
    }]));
    let shooter = arm(&mut state, 1, -2.0, 0.0);
    let target = arm(&mut state, 2, 7.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    assert!(state.rockets.is_empty());
    assert_eq!(state.explosion_results.len(), 1);
    assert!(state.explosion_results[0].position[0] < 4.0);
    assert!(state.explosion_results[0].hits.is_empty());
    assert_eq!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp,
        100
    );
    assert_eq!(
        state
            .players
            .iter()
            .find(|player| player.id == shooter)
            .unwrap()
            .hp,
        100
    );
}

#[test]
fn a_blocked_origin_detonates_on_the_launch_tick() {
    let mut state = world(serde_json::json!([{
        "id": "muzzle",
        "min": [10.0, 0.0, -1.0],
        "max": [12.0, 3.0, 1.0],
        "surface": "service_steel"
    }]));
    let shooter = arm(&mut state, 1, 11.0, 0.0);
    grant(&mut state, shooter, 4);
    assert!(state.launch_rocket(shooter));
    let arena = state.current_arena().into_owned();
    state.tick_rockets(0.05, &arena, &[], &[]);
    assert!(state.rockets.is_empty());
    assert_eq!(state.explosion_results.len(), 1);
    assert_eq!(column(&state, shooter).attacks, 1);
}

#[test]
fn one_hull_commit_adds_direct_and_covered_splash() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    state.vehicles.push(Jeep::new(1, [8.0, 0.5, 0.0], 0.0));
    let before = state.vehicles[0].state.hp;
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    let after = state.vehicles[0].state.hp;
    let lost = before - after;
    assert!(lost > DIRECT, "direct damage is part of the one commit");
    assert!(lost <= DIRECT + SPLASH_PEAK as i32);
    assert!(state.explosion_results.len() <= 1);
}

#[test]
fn plate_applies_to_direct_damage_only() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 8.0, 0.0);
    grant(&mut state, shooter, 4);
    state
        .players
        .iter_mut()
        .find(|player| player.id == shooter)
        .unwrap()
        .campaign = Some(CampaignActor::Participant {});
    let player = state
        .players
        .iter_mut()
        .find(|player| player.id == target)
        .unwrap();
    player.hp = 200;
    player.yaw = std::f32::consts::PI;
    player.campaign = Some(CampaignActor::Hostile {
        kind: EnemyKind::Auditor,
        phase: EnemyPhase::Firing,
        phase_started: 0,
        phase_ends: 40,
        seated: false,
        mast_broken: false,
        control: Default::default(),
    });
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    let hp = state
        .players
        .iter()
        .find(|player| player.id == target)
        .unwrap()
        .hp;
    let lost = 200 - hp;
    assert!((60..=95).contains(&lost), "lost {lost}");
    assert_eq!(column(&state, shooter).hp_damage, lost as u64);
    assert_eq!(column(&state, shooter).heads, 0);
}

#[test]
fn splash_can_hurt_the_owner_and_armor_is_debited_once() {
    let mut state = world(serde_json::json!([{
        "id": "close",
        "min": [1.5, 0.0, -2.0],
        "max": [1.7, 4.0, 2.0],
        "surface": "service_steel"
    }]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    state.players[0].armor = 80;
    state.players[0].hp = 100;
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 8);
    let owner = state
        .players
        .iter()
        .find(|player| player.id == shooter)
        .unwrap();
    assert!(owner.hp + owner.armor < 180);
    let counts = column(&state, shooter);
    assert_eq!(counts.attacks, 1);
    assert_eq!(
        counts.hp_damage + counts.armor_damage,
        (100 - owner.hp + 80 - owner.armor) as u64
    );
    assert!(counts.hp_damage + counts.armor_damage > 0);
}

#[test]
fn friendly_fire_off_and_spawn_shield_connect_without_damage() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 8.0, 0.0);
    grant(&mut state, shooter, 4);
    for player in &mut state.players {
        player.team = Some(Team::Union);
    }
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    assert_eq!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp,
        100
    );
    assert!(state
        .explosion_results
        .iter()
        .all(|result| result.hits.is_empty()));
    assert_eq!(column(&state, shooter).connects, 1);
    assert_eq!(column(&state, shooter).damaging_attacks, 0);

    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 8.0, 0.0);
    grant(&mut state, shooter, 4);
    state.spawn_shields.insert(target, 8);
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    assert_eq!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp,
        100
    );
    assert_eq!(column(&state, shooter).connects, 1);
    assert!(state
        .explosion_results
        .iter()
        .all(|result| result.hits.is_empty()));
}

#[test]
fn death_retains_a_rocket_and_leave_removes_it() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    state.players[0].hp = 0;
    assert_eq!(state.rockets.len(), 1);
    state.remove_player(shooter);
    assert!(state.rockets.is_empty());
}

#[test]
fn reset_clears_rockets_and_expiry_has_no_blast() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    state.clear_grenades();
    assert!(state.rockets.is_empty());
    launch_and_hold(&mut state, shooter);
    fly(&mut state, LIFE_TICKS);
    assert!(state.rockets.is_empty());
    assert!(state.explosion_results.is_empty());
}

#[test]
fn live_caps_and_serial_overflow_refuse_before_ammo_or_stats_change() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 20);
    for _ in 0..8 {
        state.players[0].fire_cooldown = 0;
        assert!(state.launch_rocket(shooter));
    }
    let ammo = state.players[0]
        .inventory
        .state(shooter, WeaponType::Rocket, 0)
        .unwrap()
        .ammo(AmmoPool::Rockets);
    let attacks = column(&state, shooter).attacks;
    assert!(!state.launch_rocket(shooter));
    assert_eq!(
        state.players[0]
            .inventory
            .state(shooter, WeaponType::Rocket, 0)
            .unwrap()
            .ammo(AmmoPool::Rockets),
        ammo
    );
    assert_eq!(column(&state, shooter).attacks, attacks);

    state.rockets.clear();
    state.projectile_serial = u32::MAX;
    let ammo = state.players[0]
        .inventory
        .state(shooter, WeaponType::Rocket, 0)
        .unwrap()
        .ammo(AmmoPool::Rockets);
    assert!(!state.launch_rocket(shooter));
    assert_eq!(
        state.players[0]
            .inventory
            .state(shooter, WeaponType::Rocket, 0)
            .unwrap()
            .ammo(AmmoPool::Rockets),
        ammo
    );

    state.projectile_serial = 1;
    for index in 0..MAX_LIVE {
        state.rockets.push(Rocket {
            id: 10 + index as u32,
            owner_id: Uuid::from_u128(50 + index as u128),
            position: [0.0, 2.0, 0.0],
            velocity: [SPEED, 0.0, 0.0],
            launched_at: 0,
            age_ticks: 1,
            blocked_origin: false,
        });
    }
    assert!(!state.launch_rocket(shooter));
    assert_eq!(
        state.players[0]
            .inventory
            .state(shooter, WeaponType::Rocket, 0)
            .unwrap()
            .ammo(AmmoPool::Rockets),
        ammo
    );
}

#[test]
fn one_rocket_records_every_victim_once() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let first = arm(&mut state, 2, 8.0, 0.0);
    let second = arm(&mut state, 3, 8.0, 1.2);
    grant(&mut state, shooter, 4);
    state
        .players
        .iter_mut()
        .find(|player| player.id == first)
        .unwrap()
        .hp = 40;
    state
        .players
        .iter_mut()
        .find(|player| player.id == second)
        .unwrap()
        .hp = 20;
    launch_and_hold(&mut state, shooter);
    fly(&mut state, 20);
    assert!(
        state
            .players
            .iter()
            .find(|player| player.id == first)
            .unwrap()
            .hp
            <= 0
    );
    assert!(
        state
            .players
            .iter()
            .find(|player| player.id == second)
            .unwrap()
            .hp
            <= 0
    );
    let counts = column(&state, shooter);
    assert_eq!(counts.attacks, 1);
    assert_eq!(counts.kills, 2);
    assert_eq!(counts.connects, 1);
    assert_eq!(counts.heads, 0);
    let record = state.player_record(shooter).unwrap();
    assert!(record
        .record_for_version(NINE_COLUMN_RECORD_VERSION)
        .is_err());
    let v4 = record
        .record_for_version(crate::protocol::TEN_COLUMN_RECORD_VERSION)
        .unwrap();
    let v4_wire = serde_json::to_value(&v4).unwrap();
    assert_eq!(v4_wire["total"]["weapons"].as_array().unwrap().len(), 10);
    let wire = serde_json::to_value(&record).unwrap();
    assert_eq!(wire["total"]["weapons"].as_array().unwrap().len(), 11);
    assert_eq!(
        serde_json::from_value::<crate::protocol::PlayerRecord>(wire).unwrap(),
        record
    );
}

#[test]
fn a_dead_owner_still_owns_the_impact() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 8.0, 0.0);
    grant(&mut state, shooter, 4);
    launch_and_hold(&mut state, shooter);
    state
        .players
        .iter_mut()
        .find(|player| player.id == target)
        .unwrap()
        .hp = 1;
    state
        .players
        .iter_mut()
        .find(|player| player.id == shooter)
        .unwrap()
        .weapon = WeaponType::Fists;
    state
        .players
        .iter_mut()
        .find(|player| player.id == shooter)
        .unwrap()
        .hp = 0;
    fly(&mut state, 20);
    assert!(
        state
            .players
            .iter()
            .find(|player| player.id == target)
            .unwrap()
            .hp
            < 100
    );
    assert_eq!(column(&state, shooter).damaging_attacks, 1);
    assert!(state.events.iter().any(|event| matches!(event,
        crate::protocol::GameEvent::Frag { killer_id: Some(k), victim_id: Some(v), weapon: Some(WeaponType::Rocket), .. }
            if *k == shooter && *v == target)));
}

#[test]
fn discovery_loads_four_rounds_and_a_one_round_tube() {
    let mut inventory = Inventory::new(EquipmentPolicy::Discovery);
    inventory.arm_magazines();
    assert!(inventory.grant_weapon(WeaponType::Rocket));
    let view = inventory.state(Uuid::nil(), WeaponType::Rocket, 0).unwrap();
    assert_eq!(view.ammo(AmmoPool::Rockets), 4);
    assert_eq!(view.shots(WeaponType::Rocket), Some(1));
    assert!(inventory.try_fire(WeaponType::Rocket));
    let spent = inventory.state(Uuid::nil(), WeaponType::Rocket, 1).unwrap();
    assert_eq!(spent.ammo(AmmoPool::Rockets), 3);
    assert_eq!(spent.shots(WeaponType::Rocket), Some(0));
    let dry = inventory.dry_fire_count();
    assert!(!inventory.try_fire(WeaponType::Rocket));
    assert!(inventory.dry_fire_count() > dry);
    assert!(inventory.grant_weapon(WeaponType::Rocket));
    let duplicate = inventory.state(Uuid::nil(), WeaponType::Rocket, 2).unwrap();
    assert_eq!(duplicate.shots(WeaponType::Rocket), Some(0));
    assert!(duplicate.ammo(AmmoPool::Rockets) > 3);
    assert!(inventory.request_reload(WeaponType::Rocket, 2));
    inventory.finish_reload(17);
    assert_eq!(
        inventory
            .state(Uuid::nil(), WeaponType::Rocket, 18)
            .unwrap()
            .shots(WeaponType::Rocket),
        Some(0)
    );
    inventory.finish_reload(18);
    assert_eq!(
        inventory
            .state(Uuid::nil(), WeaponType::Rocket, 18)
            .unwrap()
            .shots(WeaponType::Rocket),
        Some(1)
    );

    let mut agent = Inventory::new(EquipmentPolicy::Discovery);
    assert!(agent.grant_weapon(WeaponType::Rocket));
    assert_eq!(
        agent
            .state(Uuid::nil(), WeaponType::Rocket, 0)
            .unwrap()
            .shots(WeaponType::Rocket),
        Some(4)
    );
    assert!(agent.try_fire(WeaponType::Rocket));
    assert_eq!(
        agent
            .state(Uuid::nil(), WeaponType::Rocket, 1)
            .unwrap()
            .ammo(AmmoPool::Rockets),
        3
    );

    let mut arcade = Inventory::new(EquipmentPolicy::FullArsenal);
    arcade.arm_magazines();
    assert!(!arcade.grant_weapon(WeaponType::Rocket));
    assert_eq!(
        arcade
            .state(Uuid::nil(), WeaponType::Flechette, 0)
            .unwrap()
            .ammo(AmmoPool::Rockets),
        0
    );
}

#[test]
fn non_finite_aim_and_a_dry_tube_create_no_rocket() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    state.players[0].yaw = f32::NAN;
    assert!(!state.launch_rocket(shooter));
    assert!(state.rockets.is_empty());
    assert_eq!(column(&state, shooter).attacks, 0);
    state.players[0].yaw = 0.0;
    state.players[0].inventory = Inventory::new(EquipmentPolicy::Discovery);
    state.players[0].inventory.arm_magazines();
    assert!(state.players[0].inventory.grant_weapon(WeaponType::Rocket));
    assert!(state.players[0].inventory.try_fire(WeaponType::Rocket));
    assert!(!state.launch_rocket(shooter));
    assert!(state.rockets.is_empty());
    assert!(state.players[0].inventory.dry_fire_count() > 0);
}

#[test]
fn rocket_jumping_imparts_upward_impulse_and_reduced_self_damage() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    // Aim steeply downward at the floor
    state.players[0].pitch = -1.4;
    assert!(state.launch_rocket(shooter));
    assert_eq!(state.rockets.len(), 1);
    assert_eq!(state.players[0].vy, 0.0);
    assert_eq!(state.players[0].hp, 100);

    let arena = state.current_arena().into_owned();
    // Simulate flight until rocket impacts floor
    for _ in 0..10 {
        state.tick += 1;
        state.tick_rockets(0.05, &arena, &[], &[]);
        if state.rockets.is_empty() {
            break;
        }
    }
    assert!(state.rockets.is_empty(), "rocket should have detonated");
    // Verify upward impulse and reduced self damage (< 60% of 100 SPLASH_PEAK)
    assert!(
        state.players[0].vy > 2.0,
        "rocket jump should impart upward impulse: vy was {}",
        state.players[0].vy
    );
    assert!(
        state.players[0].hp > 40,
        "self damage should be reduced: hp was {}",
        state.players[0].hp
    );
}

#[test]
fn a_rocket_fired_at_the_floor_behind_throws_the_fighter_forward() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    grant(&mut state, shooter, 4);
    // Facing +x, aimed down and back at the floor behind the feet.
    state.players[0].yaw = std::f32::consts::PI;
    state.players[0].pitch = -1.1;
    assert!(state.launch_rocket(shooter));
    let arena = state.current_arena().into_owned();
    for _ in 0..10 {
        state.tick += 1;
        state.tick_rockets(0.05, &arena, &[], &[]);
        if state.rockets.is_empty() {
            break;
        }
    }
    assert!(state.rockets.is_empty(), "rocket should have detonated");
    let player = &state.players[0];
    assert!(player.vy > 2.0, "lifted: {}", player.vy);
    assert!(player.vx > 1.0, "thrown away from the blast: {}", player.vx);
    assert!(player.vx.hypot(player.vz) <= 14.0 + 1e-4);
}

fn burst_at(state: &mut GameState, owner: Uuid, position: [f32; 3]) {
    let rocket = Rocket {
        id: 9,
        owner_id: owner,
        position,
        velocity: [0.0; 3],
        launched_at: 0,
        age_ticks: 0,
        blocked_origin: false,
    };
    let arena = state.current_arena().into_owned();
    state.resolve_rocket(&rocket, position, position, None, &arena);
}

fn body(state: &GameState, id: Uuid) -> &crate::sim::Player {
    state.players.iter().find(|player| player.id == id).unwrap()
}

#[test]
fn splash_throws_an_opponent_away_and_up_through_the_movement_rule() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let target = arm(&mut state, 2, 6.0, 0.0);
    burst_at(&mut state, shooter, [4.5, 0.3, 0.0]);
    let thrown = body(&state, target);
    assert!(thrown.hp < 100, "the splash lands: {}", thrown.hp);
    let expected = crate::movement::blast_push(
        crate::movement::MoveState {
            x: 6.0,
            z: 0.0,
            y: 0.0,
            vx: 0.0,
            vz: 0.0,
            vy: 0.0,
            yaw: 0.0,
        },
        crate::movement::BODY_HEIGHT,
        [4.5, 0.3, 0.0],
        SPLASH_RADIUS,
        crate::movement::BLAST_PUSH,
    );
    assert_eq!(
        (thrown.vx, thrown.vy, thrown.vz),
        (expected.vx, expected.vy, expected.vz)
    );
    assert!(
        thrown.vx > 2.0 && thrown.vy > 0.0,
        "{} {}",
        thrown.vx,
        thrown.vy
    );
    // The shooter stood outside the radius and is not moved.
    let still = body(&state, shooter);
    assert_eq!((still.vx, still.vy, still.vz), (0.0, 0.0, 0.0));
}

#[test]
fn a_teammate_the_splash_cannot_hurt_is_not_thrown_and_a_kill_is_not_pushed() {
    let mut state = world(serde_json::json!([]));
    let shooter = arm(&mut state, 1, 0.0, 0.0);
    let mate = arm(&mut state, 2, 6.0, 0.0);
    let foe = arm(&mut state, 3, 6.0, 3.0);
    for (id, team) in [
        (shooter, Team::Union),
        (mate, Team::Union),
        (foe, Team::Coalition),
    ] {
        state.players.iter_mut().find(|p| p.id == id).unwrap().team = Some(team);
    }
    state.players.iter_mut().find(|p| p.id == foe).unwrap().hp = 1;
    burst_at(&mut state, shooter, [5.0, 0.3, 1.5]);
    let mate = body(&state, mate);
    assert_eq!((mate.hp, mate.vx, mate.vy), (100, 0.0, 0.0));
    let foe = body(&state, foe);
    assert!(foe.hp <= 0);
    assert_eq!((foe.vx, foe.vy, foe.vz), (0.0, 0.0, 0.0));
}

#[test]
fn a_rocket_jump_in_the_live_tick_lands_on_a_deck_a_jump_cannot_reach() {
    // A 1.5 m deck east of the fighter: Central Parking's Roof over its Gallery.
    let deck = serde_json::json!([
        {"id": "deck", "min": [2.5, 0.0, -4.0], "max": [12.0, 1.5, 4.0], "surface": "service_steel"}
    ]);
    let run = |rocket: bool| {
        let mut state = world(deck.clone());
        let shooter = arm(&mut state, 1, 0.0, 0.0);
        grant(&mut state, shooter, 4);
        state.round_state = crate::sim::RoundState::Active;
        for tick in 0..40 {
            let mut action = crate::protocol::Action {
                forward: true,
                yaw: Some(0.0),
                ..Default::default()
            };
            if tick == 2 {
                action.jump = true;
            }
            if rocket && tick == 3 {
                action.fire = true;
                action.pitch = Some(-1.45);
            }
            state.set_action(shooter, action);
            state.tick(0.05);
        }
        let player = body(&state, shooter);
        (player.x, player.y - PLAYER_FLOOR_Y, player.hp)
    };
    let (x, feet, _) = run(false);
    assert!(
        feet < 0.01 && x < 2.5,
        "a jump stops at the deck edge: {x} {feet}"
    );
    let (x, feet, hp) = run(true);
    assert!(
        (feet - 1.5).abs() < 1e-3 && x > 3.0,
        "on the deck: {x} {feet}"
    );
    assert!(hp < 100 && hp > 60, "a rocket jump costs some health: {hp}");
}
