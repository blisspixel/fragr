use super::*;

fn arena(solids: Vec<Solid>) -> Arena {
    Arena { half: 20.0, solids }
}

fn grenade(position: [f32; 3], velocity: [f32; 3]) -> Grenade {
    Grenade {
        id: 1,
        owner_id: Uuid::from_u128(1),
        position,
        velocity,
        fuse_ticks: FUSE_TICKS,
        launched_at: 0,
        bounce_count: 0,
    }
}

#[test]
fn swept_contact_cannot_tunnel_through_thin_wall() {
    let mut world = arena(vec![Solid {
        min_x: 0.0,
        max_x: 0.01,
        min_z: -10.0,
        max_z: 10.0,
        bottom: 0.0,
        top: 10.0,
    }]);
    world.half = 200.0;
    let mut device = grenade([-3.0, 2.0, 0.0], [1000.0, 0.0, 0.0]);
    advance(&mut device, 0.05, &world);
    assert!(device.position[0] < -RADIUS);
    assert!(device.velocity[0] < 0.0);
    assert_eq!(device.bounce_count, 1);
    assert!(clear_sphere(device.position, &world));
}

#[test]
fn floor_roof_and_bounds_bounce_use_sphere_clearance() {
    let world = arena(vec![Solid {
        min_x: -5.0,
        max_x: 5.0,
        min_z: -5.0,
        max_z: 5.0,
        bottom: 3.0,
        top: 3.2,
    }]);
    let mut device = grenade([0.0, 2.0, 0.0], [0.0, 60.0, 0.0]);
    advance(&mut device, 0.05, &world);
    assert!(device.position[1] < 3.0 - RADIUS);
    assert!(device.velocity[1] < 0.0);
    let mut floor = grenade([18.0, 0.5, 0.0], [60.0, -20.0, 0.0]);
    advance(&mut floor, 0.05, &world);
    assert!(floor.position[0] < 20.0 - RADIUS);
    assert!(floor.position[1] > RADIUS);
    assert!(clear_sphere(floor.position, &world));
}

#[test]
fn a_resting_grenade_does_not_invent_repeated_bounces_and_bad_delta_is_safe() {
    let world = arena(vec![]);
    let mut device = grenade([0.0, RADIUS + CONTACT_EPSILON, 0.0], [0.0; 3]);
    for _ in 0..40 {
        advance(&mut device, 0.05, &world);
    }
    assert_eq!(device.bounce_count, 0);
    assert!(device.position[1] >= RADIUS);
    let position = device.position;
    advance(&mut device, f32::NAN, &world);
    advance(&mut device, -1.0, &world);
    assert_eq!(device.position, position);
}

#[test]
fn blast_distance_uses_actual_cylinder_and_raised_notary_box() {
    assert_eq!(
        closest_body_point_stance([0.0, 1.0, 0.0], [0.0; 3], None, false),
        [0.0, 1.0, 0.0]
    );
    assert_eq!(
        closest_body_point_stance([3.0, 5.0, 0.0], [0.0; 3], None, false),
        [0.5, 1.8, 0.0]
    );
    assert_eq!(
        closest_body_point_stance([3.0, 5.0, 0.0], [0.0; 3], None, true),
        [0.5, crate::movement::DUCK_HEIGHT, 0.0]
    );
    let notary = crate::protocol::CampaignActor::Hostile {
        kind: crate::protocol::EnemyKind::Notary,
        phase: crate::protocol::EnemyPhase::Idle,
        phase_started: 0,
        phase_ends: 0,
        seated: false,
        mast_broken: false,
        control: Default::default(),
    };
    let point = closest_body_point_stance([3.0, 0.0, 3.0], [0.0, 4.0, 0.0], Some(notary), false);
    assert_eq!(point, [0.65, 4.0, 0.65]);
}

fn combat() -> (GameState, Uuid, Uuid) {
    let map = crate::maps::AuthoredMap::read(
        serde_json::to_vec(&serde_json::json!({
            "version":1,"map_id":1099,"name":"Grenade fixture","half_extent":20,
            "ground":"concrete","equipment":"discovery","solids":[],
            "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":0}],
            "landmarks":[{"id":"exit","feet":[0,0,10]}]
        }))
        .unwrap()
        .as_slice(),
    )
    .unwrap();
    let mut state = GameState::with_authored_map(map);
    state.seed(42);
    let a = Uuid::from_u128(1);
    let b = Uuid::from_u128(2);
    state.add_player(a, "Thrower".into(), crate::protocol::Role::Human);
    state.add_player(b, "Target".into(), crate::protocol::Role::Agent);
    for (i, player) in state.players.iter_mut().enumerate() {
        player.x = i as f32 * 8.0;
        player.z = 0.0;
        player.y = PLAYER_FLOOR_Y;
        player.yaw = 0.0;
    }
    state.players[0].inventory.grant_grenades(6);
    (state, a, b)
}

#[test]
fn ingress_short_tap_held_and_duplicate_sequence_are_counted_once() {
    use crate::protocol::Action;
    let (mut state, owner, _) = combat();
    state.set_action(
        owner,
        Action {
            throw_grenade: true,
            seq: Some(1),
            ..Default::default()
        },
    );
    state.set_action(
        owner,
        Action {
            seq: Some(2),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(state.players[0].inventory.grenades(), 5);
    assert_eq!(state.grenades.len(), 1);
    assert_eq!(state.grenades[0].fuse_ticks, 40);
    state.set_action(
        owner,
        Action {
            throw_grenade: true,
            seq: Some(1),
            ..Default::default()
        },
    );
    for _ in 0..20 {
        state.tick(0.05);
    }
    assert_eq!(state.players[0].inventory.grenades(), 5);
    state.set_action(
        owner,
        Action {
            throw_grenade: true,
            seq: Some(3),
            ..Default::default()
        },
    );
    state.tick(0.05);
    for _ in 0..20 {
        state.tick(0.05);
    }
    assert_eq!(state.players[0].inventory.grenades(), 4);
    assert_eq!(
        state.player_record(owner).unwrap().total.grenades.attacks,
        2
    );
    state
        .player_record(owner)
        .unwrap()
        .validate_for(Some(owner), None)
        .unwrap();
}

#[test]
fn grenade_fuse_is_exact_and_a_dead_owner_keeps_the_launched_device() {
    let (mut state, owner, _) = combat();
    state.set_action(
        owner,
        crate::protocol::Action {
            throw_grenade: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    state.players[0].hp = 0;
    for _ in 0..39 {
        state.tick(0.05);
    }
    assert_eq!(state.grenades.len(), 1);
    assert_eq!(state.grenades[0].fuse_ticks, 1);
    state.tick(0.05);
    assert!(state.grenades.is_empty());
    assert_eq!(state.explosion_results.len(), 1);
    assert_eq!(state.explosion_results[0].owner_id, owner);
    state.tick(0.05);
    assert!(state.explosion_results.is_empty());
}

#[test]
fn explosion_effective_armor_hp_self_death_and_posthumous_credit() {
    let (mut state, owner, target) = combat();
    state.tick(0.05);
    state.players[0].hp = 30;
    state.players[0].armor = 20;
    state.players[0].killstreak = 3;
    state.players[1].x = 1.0;
    state.players[1].hp = 10;
    state.players[1].armor = 17;
    state.players[0].statistics.grenade_attack();
    state.resolve_explosion(&grenade([0.0, 0.5, 0.0], [0.0; 3]), &arena(vec![]));
    assert_eq!(state.explosion_results[0].hits.len(), 2);
    assert!(state.players[0].hp <= 0);
    assert!(state.players[1].hp <= 0);
    assert_eq!(state.scores[&owner], 1);
    assert_eq!(state.players[0].killstreak, 1);
    let record = state.player_record(owner).unwrap();
    assert_eq!(record.total.hp_lost, 30);
    assert_eq!(record.total.armor_lost, 20);
    assert_eq!(record.total.grenades.hp_damage, 10);
    assert_eq!(record.total.grenades.armor_damage, 17);
    assert_eq!(record.total.grenades.kills, 1);
    assert_eq!(record.total.grenades.damaging_attacks, 1);
    assert_eq!(
        record.total.weapons,
        [crate::protocol::WeaponCounts::default(); crate::protocol::WeaponType::ALL.len()]
    );
    record.validate_for(Some(owner), None).unwrap();
    let events = state.take_events();
    assert!(events.iter().any(|event| matches!(event,
        crate::protocol::GameEvent::Frag { killer_id: Some(k), victim_id: Some(v), weapon: None, .. }
            if *k == owner && *v == target)));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, crate::protocol::GameEvent::Frag { .. }))
            .count(),
        1
    );
    assert_eq!(state.player_record(target).unwrap().total.deaths, 1);
}

#[test]
fn full_cover_and_radius_limit_block_blast_and_leave_clears_devices() {
    let (mut state, owner, _) = combat();
    state.players[0].x = -8.0;
    state.players[1].x = 2.0;
    let wall = Solid {
        min_x: 0.8,
        max_x: 1.0,
        min_z: -5.0,
        max_z: 5.0,
        bottom: 0.0,
        top: 4.0,
    };
    state.resolve_explosion(&grenade([0.0, 0.5, 0.0], [0.0; 3]), &arena(vec![wall]));
    assert_eq!(state.players[1].hp, 100);
    assert!(state.explosion_results[0].hits.is_empty());
    state.set_action(
        owner,
        crate::protocol::Action {
            throw_grenade: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(state.grenades.len(), 1);
    state.remove_player(owner);
    assert!(state.grenades.is_empty());
}

#[test]
fn throw_and_gun_share_one_active_tick_and_refused_throw_does_not_block_gun() {
    let (mut state, owner, _) = combat();
    state.players[0]
        .inventory
        .grant_weapon(crate::protocol::WeaponType::Tack);
    state.players[0].weapon = crate::protocol::WeaponType::Tack;
    state.set_action(
        owner,
        crate::protocol::Action {
            throw_grenade: true,
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    let record = state.player_record(owner).unwrap();
    assert_eq!(record.total.attacks(), 1);
    assert_eq!(record.total.grenades.attacks, 1);
    assert!(state.shot_results.is_empty());
    state.tick(0.05);
    assert_eq!(
        state.player_record(owner).unwrap().total.weapons
            [crate::protocol::WeaponType::Tack.index()]
        .attacks,
        1
    );
    state.players[0].clear_input();
    assert!(!state.players[0].throw_requested);
    state.clear_traveling_shots();
    assert!(state.grenades.is_empty());
    assert!(state.explosion_results.is_empty());
}

#[test]
fn refused_launches_never_spend_a_count_and_dead_input_cannot_survive_respawn() {
    let (mut state, owner, _) = combat();
    let action = crate::protocol::Action {
        throw_grenade: true,
        ..Default::default()
    };
    for refusal in 0..5 {
        state.players[0].clear_input();
        state.players[0].hp = 100;
        state.players[0].detached = false;
        state.players[0].grenade_cooldown = 0;
        state.projectile_serial = 0;
        state.grenades.clear();
        match refusal {
            0 => state.players[0].hp = 0,
            1 => state.players[0].detached = true,
            2 => state.players[0].grenade_cooldown = 1,
            3 => state.projectile_serial = u32::MAX,
            _ => {
                for _ in 0..3 {
                    state.grenades.push(grenade([1.0, 2.0, 0.0], [0.0; 3]));
                }
            }
        }
        state.set_action(owner, action.clone());
        assert!(state.launch_grenades().is_empty());
        assert_eq!(state.players[0].inventory.grenades(), 6);
        assert!(!state.players[0].throw_requested);
    }
    state.clear_grenades();
    assert!(state.grenades.is_empty());
    state.projectile_serial = 1;
    state.players[0].detached = false;
    state.players[0].hp = 100;
    state.tick(0.05);
    assert_eq!(state.players[0].inventory.grenades(), 6);
    // An exhausted global budget and an invalid sphere pose are separate refusals.
    for id in 0..64 {
        let mut device = grenade([1.0, 2.0, 0.0], [0.0; 3]);
        device.owner_id = Uuid::from_u128(100 + id);
        state.grenades.push(device);
    }
    state.players[0].throw_requested = true;
    assert!(state.launch_grenades().is_empty());
    state.grenades.clear();
    state.players[0].x = f32::NAN;
    state.players[0].throw_requested = true;
    assert!(state.launch_grenades().is_empty());
    assert_eq!(state.players[0].inventory.grenades(), 6);
}

#[test]
fn empty_throw_allows_gun_fire_and_self_only_blast_has_no_outgoing_credit() {
    let (mut state, owner, _) = combat();
    while state.players[0].inventory.try_throw() {}
    state.players[0]
        .inventory
        .grant_weapon(crate::protocol::WeaponType::Tack);
    state.players[0].weapon = crate::protocol::WeaponType::Tack;
    state.set_action(
        owner,
        crate::protocol::Action {
            throw_grenade: true,
            fire: true,
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state.player_record(owner).unwrap().total.grenades.attacks,
        0
    );
    assert_eq!(state.player_record(owner).unwrap().total.attacks(), 1);
    state.players[0].hp = 20;
    state.players[0].killstreak = 4;
    state
        .spawn_shields
        .insert(owner, crate::sim::SPAWN_SHIELD_TICKS);
    state.resolve_explosion(&grenade([0.0, 0.5, 0.0], [0.0; 3]), &arena(vec![]));
    assert!(
        state.players[0].hp <= 0,
        "incoming spawn immunity must not cancel environmental self damage"
    );
    assert_eq!(state.scores[&owner], 0);
    assert_eq!(state.players[0].killstreak, 0);
    assert_eq!(state.player_record(owner).unwrap().total.grenades.kills, 0);
    assert_eq!(
        state.player_record(owner).unwrap().total.grenades.hp_damage,
        0
    );
    assert!(!state
        .take_events()
        .iter()
        .any(|e| matches!(e, crate::protocol::GameEvent::Frag { .. })));
}

#[test]
fn explicit_throw_preserves_world_lob_and_does_not_invent_ammunition() {
    let (state, owner, target) = combat();
    let snapshot = state.snapshot();
    let mut loadout = state.players[0]
        .inventory
        .state(owner, state.players[0].weapon, state.tick)
        .unwrap();
    let action = crate::protocol::Action {
        throw_grenade: true,
        look_at: Some(crate::protocol::LookAt {
            x: Some(10.0),
            y: Some(8.0),
            z: Some(0.0),
            player_id: None,
        }),
        ..Default::default()
    };
    let result = crate::inventory::control_action(owner, &snapshot, Some(&loadout), action.clone());
    assert!(result.throw_grenade);
    assert_eq!(
        serde_json::to_value(&result.look_at).unwrap(),
        serde_json::to_value(&action.look_at).unwrap()
    );
    loadout.grenades = 0;
    assert!(
        !crate::inventory::control_action(owner, &snapshot, Some(&loadout), action).throw_grenade
    );
    loadout.grenades = 6;
    let stale = crate::protocol::Action {
        throw_grenade: true,
        look_at: Some(crate::protocol::LookAt {
            player_id: Some(target),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(
        !crate::inventory::control_action_with_target_filter(
            owner,
            &snapshot,
            Some(&loadout),
            stale,
            false,
            |_, _| false
        )
        .throw_grenade
    );
}

#[test]
fn grenade_staggers_heavy_once_without_changing_difficulty_tells() {
    use crate::protocol::{CampaignActor, CampaignDifficulty, EnemyKind, EnemyPhase, Role};
    for difficulty in [
        CampaignDifficulty::Assisted,
        CampaignDifficulty::Standard,
        CampaignDifficulty::Severe,
    ] {
        let expected = match difficulty {
            CampaignDifficulty::Assisted => (32, 46),
            CampaignDifficulty::Standard => (24, 34),
            CampaignDifficulty::Severe => (20, 28),
        };
        assert_eq!(
            crate::encounters::enemy::attack_timing(EnemyKind::HeavySweeper, difficulty),
            expected
        );
        let doc = serde_json::json!({"version":1,"map_id":1098,"name":"Grenade heavy fixture","half_extent":12,"ground":"concrete","equipment":"discovery","solids":[],
            "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":1.5707964}],"landmarks":[{"id":"exit","feet":[0,0,10]}],
            "encounters":[{"id":"range","regions":[{"min":[-12,0,-12],"max":[12,2,12]}],"enemies":[{"id":"heavy","kind":"heavy_sweeper","feet":[0,0,4],"yaw":4.712389}]}]});
        let map =
            crate::maps::AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
        let mut session = crate::session::GameSession::with_authored_map(map);
        session.state.seed(42);
        session
            .state
            .add_player(Uuid::from_u128(1), "Thrower".into(), Role::Human);
        for _ in 0..10 {
            session.tick_messages(0.05);
            if session.state.players.iter().any(|p| {
                matches!(
                    p.campaign,
                    Some(CampaignActor::Hostile {
                        phase: EnemyPhase::Windup,
                        ..
                    })
                )
            }) {
                break;
            }
        }
        let state = &mut session.state;
        let heavy = state
            .players
            .iter()
            .position(|p| p.is_campaign_enemy())
            .unwrap();
        let CampaignActor::Hostile {
            phase: EnemyPhase::Windup,
            phase_started,
            phase_ends,
            ..
        } = state.players[heavy].campaign.unwrap()
        else {
            panic!("missing heavy tell");
        };
        assert_eq!(
            phase_ends - phase_started,
            crate::encounters::enemy::attack_timing(
                EnemyKind::HeavySweeper,
                CampaignDifficulty::Standard
            )
            .0
        );
        let center = [state.players[heavy].x, 0.5, state.players[heavy].z];
        state.resolve_explosion(&grenade(center, [0.0; 3]), &arena(vec![]));
        assert_eq!(state.players[heavy].hp, 60);
        session.tick_messages(0.05);
        let state = &mut session.state;
        let CampaignActor::Hostile {
            phase: EnemyPhase::Hit,
            phase_ends: stagger_end,
            ..
        } = state.players[heavy].campaign.unwrap()
        else {
            panic!("grenade did not stagger heavy");
        };
        // A further substantial, nonlethal blast during that same attack cannot
        // extend the interruption window.
        state.resolve_explosion(
            &grenade([center[0] + 2.7, center[1], center[2]], [0.0; 3]),
            &arena(vec![]),
        );
        session.tick_messages(0.05);
        assert!(
            matches!(session.state.players[heavy].campaign, Some(CampaignActor::Hostile { phase: EnemyPhase::Hit, phase_ends, .. }) if phase_ends == stagger_end)
        );
    }
}

#[test]
fn grenade_self_damage_stays_full_and_its_blast_pushes_whoever_survives() {
    let (mut state, _owner, _target) = combat();
    state.players[0].hp = 100;
    state.players[1].hp = 100;
    state.players[0].vy = 0.0;
    state.players[1].vy = 0.0;

    // Blast directly at owner's feet
    let feet = [state.players[0].x, 0.0, state.players[0].z];
    state.resolve_explosion(&grenade(feet, [0.0; 3]), &arena(vec![]));

    // Rocket mobility does not discount a grenade detonated at the owner's feet.
    assert_eq!(state.players[0].hp, 0);
    assert_eq!(state.players[0].vy, 0.0);

    // Target at x = 8.0 was beyond blast radius (4.5m), so target is untouched
    assert_eq!(state.players[1].hp, 100);

    // Now detonate near target (1.0m away from target's feet)
    let near_target = [state.players[1].x + 1.0, 0.0, state.players[1].z];
    state.resolve_explosion(&grenade(near_target, [0.0; 3]), &arena(vec![]));

    // Target takes undiscounted damage, and the same blast push as a
    // rocket's throws the survivor up and away from the blast.
    assert!(
        state.players[1].hp < 50,
        "target takes undiscounted blast damage"
    );
    assert!(
        state.players[1].vy > 0.0 && state.players[1].vx < 0.0,
        "a living target is thrown: vx {} vy {}",
        state.players[1].vx,
        state.players[1].vy
    );
}

/// One arena life, one grenade. It bounces, hurts a fighter the gun cannot
/// see, and hurts the thrower inside the blast. The next press does nothing.
#[test]
fn one_arena_grenade_bounces_around_a_corner_and_will_not_throw_twice() {
    let map = crate::maps::AuthoredMap::read(
        serde_json::to_vec(&serde_json::json!({
            "version":1,"map_id":1101,"name":"Corner grenade","half_extent":20,
            "ground":"concrete","equipment":"discovery",
            "solids":[
                {"id":"west","min":[-2.1,0.0,-1.6],"max":[-1.6,8.0,1.6],"surface":"concrete"},
                {"id":"east","min":[1.6,0.0,-1.6],"max":[2.1,8.0,1.6],"surface":"concrete"},
                {"id":"south","min":[-2.1,0.0,-2.1],"max":[2.1,8.0,-1.6],"surface":"concrete"},
                {"id":"north","min":[-2.1,0.0,1.6],"max":[2.1,8.0,2.1],"surface":"concrete"},
                {"id":"lip","min":[-0.2,0.0,-0.35],"max":[0.2,2.2,0.35],"surface":"concrete"}
            ],
            "spawns":[{"id":"entry","feet":[0,0,-8],"yaw":0}],
            "landmarks":[{"id":"exit","feet":[0,0,8]}]
        }))
        .unwrap()
        .as_slice(),
    )
    .unwrap();
    let mut state = GameState::with_authored_map(map);
    state.seed(3);
    state.config.warmup_ticks = 1;
    state.start_round();
    let thrower = Uuid::from_u128(1);
    let hidden = Uuid::from_u128(2);
    state.add_player(thrower, "Thrower".into(), crate::protocol::Role::Human);
    state.add_player(hidden, "Hidden".into(), crate::protocol::Role::Agent);
    {
        let body = state.players.iter_mut().find(|p| p.id == thrower).unwrap();
        body.x = -0.9;
        body.z = 0.0;
        body.y = PLAYER_FLOOR_Y;
        body.hp = 100;
        assert_eq!(body.inventory.grenades(), 1);
    }
    {
        let body = state.players.iter_mut().find(|p| p.id == hidden).unwrap();
        body.x = 0.9;
        body.z = 0.0;
        body.y = PLAYER_FLOOR_Y;
        body.hp = 100;
    }
    let arena = state.current_arena().into_owned();
    let eye = [-0.9, crate::combat::stance_eye(None, false), 0.0];
    let hidden_chest = [0.9, 1.0, 0.0];
    assert!(
        !crate::combat::line_of_sight(eye, hidden_chest, &arena.solids),
        "the corner blocks the gun"
    );
    state.set_action(
        thrower,
        crate::protocol::Action {
            throw_grenade: true,
            yaw: Some(1.833),
            pitch: Some(0.25),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state
            .players
            .iter()
            .find(|p| p.id == thrower)
            .unwrap()
            .inventory
            .grenades(),
        0
    );
    assert_eq!(state.grenades.len(), 1);
    let mut bounced = false;
    for _ in 0..FUSE_TICKS {
        if state
            .grenades
            .iter()
            .any(|grenade| grenade.bounce_count > 0)
        {
            bounced = true;
        }
        state.tick(0.05);
    }
    assert!(
        bounced,
        "the grenade never bounced: {:?}",
        state.explosion_results
    );
    let blast = state
        .explosion_results
        .last()
        .expect("grenade should have detonated");
    let hit = |id: Uuid| {
        blast
            .hits
            .iter()
            .any(|hit| hit.target_id == id && hit.hp_damage > 0)
    };
    assert!(hit(hidden), "hidden fighter was not hurt: {blast:?}");
    assert!(
        hit(thrower),
        "thrower inside the blast was not hurt: {blast:?}"
    );
    let attacks = state.player_record(thrower).unwrap().total.grenades.attacks;
    assert_eq!(attacks, 1);
    for _ in 0..THROW_COOLDOWN + 5 {
        state.tick(0.05);
    }
    state
        .players
        .iter_mut()
        .find(|p| p.id == thrower)
        .unwrap()
        .hp = 100;
    state.set_action(
        thrower,
        crate::protocol::Action {
            throw_grenade: true,
            yaw: Some(1.833),
            pitch: Some(0.25),
            ..Default::default()
        },
    );
    state.tick(0.05);
    assert_eq!(
        state
            .players
            .iter()
            .find(|p| p.id == thrower)
            .unwrap()
            .inventory
            .grenades(),
        0
    );
    assert!(state.grenades.is_empty());
    assert_eq!(
        state.player_record(thrower).unwrap().total.grenades.attacks,
        1
    );
}

#[test]
fn the_lesson_heavy_lobs_once_after_its_tell_and_not_before() {
    let doc = serde_json::json!({
        "version":1,"map_id":1102,"name":"Lob lesson","half_extent":16,
        "ground":"concrete","equipment":"discovery",
        "solids":[{"id":"lip","min":[2.0,0.0,-1.0],"max":[2.4,3.0,3.0],"surface":"concrete"}],
        "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":1.5707964}],
        "landmarks":[{"id":"exit","feet":[0,0,10]}],
        "encounters":[{
            "id":"lesson",
            "regions":[{"min":[-16,0,-16],"max":[16,3,16]}],
            "enemies":[{"id":"lesson_heavy","kind":"heavy_sweeper","feet":[0,0,4],"yaw":4.712389,"lob":true}]
        }]
    });
    let map = crate::maps::AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
    let mut session = crate::session::GameSession::with_authored_map(map);
    session.state.seed(9);
    let player = Uuid::from_u128(1);
    session
        .state
        .add_player(player, "Holder".into(), crate::protocol::Role::Human);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == player)
        .unwrap()
        .x = 0.0;
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == player)
        .unwrap()
        .z = -6.0;
    let mut saw_gun_tell = false;
    for _ in 0..30 {
        session.tick_messages(0.05);
        if session.state.players.iter().any(|p| {
            matches!(
                p.campaign,
                Some(crate::protocol::CampaignActor::Hostile {
                    phase: crate::protocol::EnemyPhase::Windup,
                    ..
                })
            )
        }) {
            saw_gun_tell = true;
            break;
        }
    }
    assert!(saw_gun_tell, "the heavy never raised its gun");
    assert!(session.state.snapshot().grenades.is_empty());
    let body = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == player)
        .unwrap();
    body.x = 5.0;
    body.z = 1.0;
    let mut cook: Option<(u64, u64)> = None;
    let mut threw_at = None;
    for _ in 0..120 {
        session.tick_messages(0.05);
        if let Some(heavy) = session.state.players.iter().find(|p| p.is_campaign_enemy()) {
            if let Some(crate::protocol::CampaignActor::Hostile {
                phase: crate::protocol::EnemyPhase::Windup,
                phase_started,
                phase_ends,
                ..
            }) = heavy.campaign
            {
                cook = Some((phase_started, phase_ends));
            }
        }
        if !session.state.snapshot().grenades.is_empty() {
            threw_at = Some(session.state.tick);
            break;
        }
    }
    let (started, ends) = cook.expect("no cook before the lob");
    assert_eq!(ends - started, crate::encounters::enemy::LOB_WINDUP_TICKS);
    let threw_at = threw_at.expect("the lesson heavy never threw");
    assert!(
        threw_at >= ends,
        "threw at {threw_at} before the tell ended at {ends}"
    );
    let mut thrown = std::collections::BTreeSet::new();
    for grenade in session.state.snapshot().grenades {
        thrown.insert(grenade.id);
    }
    assert_eq!(thrown.len(), 1);
    for _ in 0..80 {
        session.tick_messages(0.05);
        for grenade in session.state.snapshot().grenades {
            thrown.insert(grenade.id);
        }
        assert_eq!(thrown.len(), 1, "a second lob inside the cooldown");
    }
}

fn open_lot() -> GameState {
    let document = serde_json::json!({
        "version": 1,
        "map_id": 1103,
        "name": "Hull flight",
        "half_extent": 40,
        "ground": "concrete",
        "equipment": "discovery",
        "solids": [],
        "spawns": [{"id": "entry", "feet": [0.0, 0.0, -8.0], "yaw": 0.0}],
        "landmarks": [{"id": "exit", "feet": [0.0, 0.0, 8.0]}]
    });
    let map =
        crate::maps::AuthoredMap::read(serde_json::to_vec(&document).unwrap().as_slice()).unwrap();
    GameState::with_authored_map(map)
}

fn fast_grenade() -> Grenade {
    Grenade {
        id: 1,
        owner_id: Uuid::from_u128(1),
        position: [-6.0, 0.8, 0.0],
        velocity: [200.0, 0.0, 0.0],
        fuse_ticks: FUSE_TICKS,
        launched_at: 0,
        bounce_count: 0,
    }
}

#[test]
fn a_live_hull_stops_a_grenade_and_a_wreck_does_not() {
    let mut state = open_lot();
    state.tick = 4;
    state
        .vehicles
        .push(crate::vehicles::Jeep::new(1, [0.0, 0.0, 0.0], 0.0));
    state.grenades.push(fast_grenade());
    state.tick_grenades(0.05);
    let stopped = &state.grenades[0];
    assert!(
        stopped.position[0] < -crate::vehicles::HALF_LENGTH,
        "a live hull let the grenade through at x {}",
        stopped.position[0]
    );
    assert!(stopped.velocity[0] < 0.0);
    assert!(stopped.bounce_count >= 1);
    assert!(state.explosion_results.is_empty());

    state.vehicles[0].state.hp = 0;
    state.grenades[0] = fast_grenade();
    state.tick_grenades(0.05);
    let crossed = &state.grenades[0];
    assert!(
        crossed.position[0] > crate::vehicles::HALF_LENGTH,
        "a wreck stopped the grenade at x {}",
        crossed.position[0]
    );
    assert_eq!(crossed.bounce_count, 0);
}
