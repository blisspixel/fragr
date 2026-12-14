use super::*;
use crate::protocol::{AmmoPool, Role, Team};
use crate::sim::PLAYER_FLOOR_Y;

fn pair(id: u128) -> (GameState, BotController) {
    let mut state = GameState::arsenal();
    state.seed(42);
    state.start_round();
    let bot = BotController::new(Uuid::from_u128(id), BotBehavior::Balanced);
    state.add_player(bot.player_id, "Observer".into(), Role::Agent);
    state.add_player(Uuid::from_u128(id + 100), "Target".into(), Role::Human);
    for (player, x) in state.players.iter_mut().zip([-5.0, 5.0]) {
        player.x = x;
        player.z = 0.0;
        player.y = PLAYER_FLOOR_Y;
        player.yaw = 0.0;
        player.weapon = WeaponType::Flechette;
    }
    state.spawn_shields.clear();
    assert!(visible(
        &state,
        &state.players[0],
        &state.players[1],
        SIGHT_RANGE
    ));
    (state, bot)
}

fn observe(state: &mut GameState, bot: &BotController, tick: u64) {
    state.tick = tick;
    state.update_bot_senses(std::slice::from_ref(bot));
}

#[test]
fn conquest_keeps_capture_destination_and_uses_delayed_imperfect_observation() {
    let (mut state, bot) = pair(2);
    state.config.rules = crate::rules::RuleSet::new(GameMode::Conquest, &[], false).unwrap();
    state.conquest = Some(crate::sim::conquest::initial());
    state.players[0].team = Some(Team::Union);
    state.players[1].team = Some(Team::Coalition);
    let destination = bot.intent(&state).goal.unwrap().feet;
    observe(&mut state, &bot, 0);
    let first = bot.intent(&state);
    assert_eq!(first.goal.unwrap().feet, destination);
    assert!(
        !first.action.fire,
        "newly seen enemies cannot trigger an instant shot"
    );
    let observed = state.players[0].bot_senses.target.unwrap();
    let (ideal_yaw, ideal_pitch) =
        crate::combat::aim_at(fighter_eye(&state.players[0]), observed.chest).unwrap();
    assert_ne!(first.action.yaw.unwrap(), ideal_yaw);
    assert_ne!(first.action.pitch.unwrap(), ideal_pitch);
    assert!((first.action.yaw.unwrap() - ideal_yaw).abs() <= AIM_ERROR);
    observe(&mut state, &bot, 12);
    let ready = bot.intent(&state);
    assert!(bot.guard_sensed_action(&state, ready.action.clone()).fire);
    assert_eq!(ready.goal.unwrap().feet, destination);
    // Moving behind cover between observation ticks can veto a shot but
    // cannot feed a new hidden position into either aim or capture routing.
    state.players[1].x = 25.0;
    observe(&mut state, &bot, 13);
    let hidden = bot.intent(&state);
    assert_eq!(hidden.action.yaw, ready.action.yaw);
    assert_eq!(hidden.goal.unwrap().feet, destination);
    assert!(!bot.guard_sensed_action(&state, hidden.action).fire);
    observe(&mut state, &bot, 14);
    let lost = bot.intent(&state);
    assert!(!lost.action.fire);
    assert_eq!(lost.goal.unwrap().feet, destination);
}

#[test]
fn cone_and_authoritative_cover_refuse_acquisition() {
    let (mut state, bot) = pair(2);
    state.players[0].yaw = PI;
    observe(&mut state, &bot, 0);
    assert!(state.players[0].bot_senses.target.is_none());
    assert!(!bot.update(&state).fire);
    state.players[0].yaw = 0.0;
    // The map's east gantry blocks this ray across x=19.
    state.players[1].x = 25.0;
    assert!(!crate::combat::line_of_sight(
        fighter_eye(&state.players[0]),
        fighter_chest(&state.players[1]),
        &state.current_arena().solids,
    ));
    observe(&mut state, &bot, 2);
    assert!(state.players[0].bot_senses.target.is_none());
    assert!(!bot.update(&state).fire);
}

#[test]
fn seeded_eight_and_sixteen_observers_react_after_varied_delays() {
    for count in [8, 16] {
        let mut first_shots = std::collections::BTreeSet::new();
        let mut phases = [0; 2];
        for id in 1..=count {
            let (mut state, bot) = pair(id);
            let mut first = None;
            for tick in 0..12 {
                observe(&mut state, &bot, tick);
                let action = bot.guard_sensed_action(&state, bot.update(&state));
                if action.fire {
                    first = Some(tick);
                    break;
                }
                assert!(
                    tick < 10,
                    "bot failed to react to a stationary visible target"
                );
            }
            let first = first.unwrap();
            assert!((4..=9).contains(&first), "fired at {first}");
            first_shots.insert(first);
            phases[salt(bot.player_id) as usize % 2] += 1;
            let (mut repeat, repeated_bot) = pair(id);
            for tick in 0..=first {
                observe(&mut repeat, &repeated_bot, tick);
            }
            assert_eq!(
                serde_json::to_string(&bot.update(&state)).unwrap(),
                serde_json::to_string(&repeated_bot.update(&repeat)).unwrap()
            );
        }
        assert!(
            first_shots.len() >= 3,
            "opponents should not react in lockstep"
        );
        assert_eq!(phases[0], phases[1]);
    }
}

#[test]
fn aim_has_repeatable_bounded_error_and_turn_speed() {
    let (mut state, bot) = pair(2);
    observe(&mut state, &bot, 0);
    let observed = state.players[0].bot_senses.target.unwrap();
    for tick in 0..120 {
        let error = aim_error(bot.player_id, tick);
        assert_eq!(error, aim_error(bot.player_id, tick));
        assert!(error.iter().all(|value| value.abs() <= AIM_ERROR));
    }
    let action = bot.update(&state);
    let (ideal_yaw, ideal_pitch) =
        crate::combat::aim_at(fighter_eye(&state.players[0]), observed.chest).unwrap();
    assert_ne!(action.yaw.unwrap(), ideal_yaw);
    assert_ne!(action.pitch.unwrap(), ideal_pitch);
    assert!((action.yaw.unwrap() - ideal_yaw).abs() <= AIM_ERROR);
    assert!((action.pitch.unwrap() - ideal_pitch).abs() <= AIM_ERROR);
    state.players[0].yaw = 0.9;
    let action = bot.update(&state);
    assert!(angle_difference(action.yaw.unwrap(), 0.9).abs() <= TURN_PER_TICK + 0.00001);
    assert!(!action.fire);
}

#[test]
fn unseen_motion_does_not_update_memory_and_memory_expires() {
    let (mut state, bot) = pair(2);
    observe(&mut state, &bot, 0);
    let last = state.players[0].bot_senses.target.unwrap();
    state.players[1].x = 25.0;
    observe(&mut state, &bot, 2);
    let remembered = state.players[0].bot_senses.target.unwrap();
    assert!(!remembered.visible);
    assert_eq!(remembered.feet, last.feet);
    assert_eq!(bot.intent(&state).goal.unwrap().feet, last.feet);
    assert!(!bot.update(&state).fire);
    state.players[1].z = 1.0;
    observe(&mut state, &bot, 4);
    assert_eq!(state.players[0].bot_senses.target.unwrap().feet, last.feet);
    observe(&mut state, &bot, MEMORY_TICKS + 2);
    assert!(state.players[0].bot_senses.target.is_none());
    // The fighter is forgotten, not the place it was lost: the bot goes and
    // looks there (`hunt.rs`), walking, never aiming, until the clue is old.
    let search = bot.intent(&state).goal.unwrap();
    assert_eq!(search.feet, last.feet);
    assert!(!search.combat);
    assert!(!bot.update(&state).fire);
    observe(&mut state, &bot, 20 * 9);
    assert!(state.players[0].bot_senses.target.is_none());
    assert_ne!(bot.intent(&state).goal.unwrap().feet, last.feet);
}

#[test]
fn reacquisition_and_respawn_require_a_new_reaction() {
    let (mut state, bot) = pair(2);
    observe(&mut state, &bot, 0);
    observe(&mut state, &bot, 12);
    assert!(bot.guard_sensed_action(&state, bot.update(&state)).fire);
    state.players[1].x = 25.0;
    observe(&mut state, &bot, 14);
    state.players[1].x = 5.0;
    observe(&mut state, &bot, 16);
    assert!(state.players[0].bot_senses.target.unwrap().ready_at >= 20);
    assert!(!bot.update(&state).fire);
    state.players[0].respawn_timer = Some(1);
    observe(&mut state, &bot, 18);
    assert!(state.players[0].bot_senses.target.is_none());
    assert!(!bot.update(&state).fire);
    state.do_respawn(bot.player_id);
    assert!(state.players[0].bot_senses.target.is_none());
    let restored = state.players[0]
        .inventory
        .state(bot.player_id, WeaponType::Flechette, state.tick)
        .unwrap();
    assert_eq!(
        restored.ammo(AmmoPool::Bullets),
        AmmoPool::Bullets.arcade_spawn()
    );
}

#[test]
fn current_cover_vetoes_fire_between_observations() {
    let (mut state, bot) = pair(2);
    observe(&mut state, &bot, 0);
    observe(&mut state, &bot, 12);
    let aimed = bot.update(&state);
    assert!(bot.guard_sensed_action(&state, aimed.clone()).fire);
    state.players[1].x = 25.0;
    observe(&mut state, &bot, 13);
    assert!(state.players[0].bot_senses.target.unwrap().visible);
    assert!(!bot.guard_sensed_action(&state, aimed).fire);
    assert_eq!(state.players[0].bot_senses.target.unwrap().feet[0], 5.0);
}

#[test]
fn allies_parked_dead_and_removed_targets_are_not_combat_goals() {
    let (mut state, bot) = pair(2);
    state.players[0].team = Some(Team::Union);
    state.players[1].team = Some(Team::Union);
    observe(&mut state, &bot, 0);
    assert!(state.players[0].bot_senses.target.is_none());
    state.players[1].team = Some(Team::Coalition);
    state.players[1].detached = true;
    observe(&mut state, &bot, 2);
    assert!(state.players[0].bot_senses.target.is_none());
    state.players[1].detached = false;
    state.players[1].hp = 0;
    observe(&mut state, &bot, 4);
    assert!(state.players[0].bot_senses.target.is_none());
    state.players[1].hp = 100;
    observe(&mut state, &bot, 6);
    assert!(state.players[0].bot_senses.target.is_some());
    state.players.pop();
    assert!(!bot.update(&state).fire);
    observe(&mut state, &bot, 8);
    assert!(state.players[0].bot_senses.target.is_none());
}

#[test]
fn arcade_bot_uses_human_bag_and_timed_reload_without_arming_other_agents() {
    let (mut state, bot) = pair(2);
    state.arm_joined_magazines(state.players[1].id);
    observe(&mut state, &bot, 0);
    let bot_loadout = state.players[0]
        .inventory
        .state(bot.player_id, WeaponType::Flechette, 0)
        .unwrap();
    let human_loadout = state.players[1]
        .inventory
        .state(state.players[1].id, WeaponType::Flechette, 0)
        .unwrap();
    assert_eq!(bot_loadout.loaded, human_loadout.loaded);
    assert_eq!(bot_loadout.ammo, human_loadout.ammo);
    for _ in 0..WeaponType::Flechette.magazine_size().unwrap() {
        assert!(state.players[0].inventory.try_fire(WeaponType::Flechette));
    }
    assert!(!state.players[0].inventory.try_fire(WeaponType::Flechette));
    observe(&mut state, &bot, 2);
    assert!(state.players[0].inventory.reloading());
    state.players[0].inventory.finish_reload(23);
    assert!(!state.players[0].inventory.usable(WeaponType::Flechette));
    state.players[0].inventory.finish_reload(24);
    assert!(state.players[0].inventory.usable(WeaponType::Flechette));
    let loadout = state.players[0]
        .inventory
        .state(bot.player_id, WeaponType::Flechette, 24)
        .unwrap();
    assert_eq!(loadout.ammo(AmmoPool::Bullets), 60);
    let external = Uuid::from_u128(1000);
    state.add_player(external, "External".into(), Role::Agent);
    observe(&mut state, &bot, 26);
    assert!(!state.players.last().unwrap().inventory.armed());
}

fn drain(inventory: &mut crate::inventory::Inventory, weapon: WeaponType) -> usize {
    let mut shots = 0;
    loop {
        if inventory.try_fire(weapon) {
            shots += 1;
            assert!(shots < 500, "finite inventory failed to empty");
        } else if inventory.request_reload(weapon, 0) {
            inventory.finish_reload(100);
        } else {
            return shots;
        }
    }
}

#[test]
fn exhausted_bag_switches_guns_then_routes_to_supply_and_restocks() {
    let (mut state, bot) = pair(2);
    observe(&mut state, &bot, 0);
    assert_eq!(
        drain(&mut state.players[0].inventory, WeaponType::Flechette),
        80
    );
    assert_eq!(bot.update(&state).weapon_swap, Some(WeaponType::Rail));
    assert_eq!(drain(&mut state.players[0].inventory, WeaponType::Rail), 16);
    assert_eq!(
        drain(&mut state.players[0].inventory, WeaponType::Scatter),
        24
    );
    let intent = bot.intent(&state);
    assert!(!intent.action.fire);
    let goal = intent.goal.unwrap();
    assert!(!goal.combat);
    let pad = state
        .pickups
        .iter()
        .find(|pad| [pad.x, pad.floor, pad.z] == goal.feet)
        .unwrap();
    let weapon = pad.kind.weapon().unwrap();
    let pool = weapon.ammo_pool().unwrap();
    state.players[0].x = goal.feet[0];
    state.players[0].y = goal.feet[1] + PLAYER_FLOOR_Y;
    state.players[0].z = goal.feet[2];
    state.tick(0.0);
    let bag = state.players[0]
        .inventory
        .state(bot.player_id, state.players[0].weapon, state.tick)
        .unwrap();
    assert!(
        bag.ammo(pool) > 0,
        "the bot must claim actual authoritative supply"
    );
    state.players[0].weapon = weapon;
    observe(&mut state, &bot, 2);
    assert!(state.players[0].inventory.reloading());
    state.players[0].inventory.finish_reload(100);
    assert!(state.players[0].inventory.usable(weapon));
}

#[test]
fn session_path_preserves_reaction_before_any_resolved_shot() {
    let mut session = crate::session::GameSession::new();
    session.state.seed(42);
    session.spawn_bots(1);
    session.state.start_round();
    session
        .state
        .add_player(Uuid::from_u128(100), "Target".into(), Role::Human);
    let id = session.bots[0].player_id;
    // Enter on this bot's observation phase, before route steering changes its
    // facing. The opposite phase is covered by the staggered reaction fixture.
    session.state.tick = salt(id) % OBSERVE_EVERY;
    for (player, x) in session.state.players.iter_mut().zip([-5.0, 5.0]) {
        player.x = x;
        player.z = 0.0;
        player.y = PLAYER_FLOOR_Y;
        player.yaw = 0.0;
    }
    for _ in 0..4 {
        session.tick_messages(0.05);
        assert!(!session
            .state
            .shot_results
            .iter()
            .any(|shot| shot.shooter_id == id));
    }
    let mut fired = false;
    for _ in 0..20 {
        session.tick_messages(0.05);
        fired |= session
            .state
            .shot_results
            .iter()
            .any(|shot| shot.shooter_id == id);
    }
    assert!(
        fired,
        "reaction gate must eventually permit an ordinary shot"
    );
}

#[test]
fn weapon_only_has_timed_magazines_and_mode_change_restores_single_count() {
    let (mut state, bot) = pair(2);
    state.players[0].inventory = crate::inventory::Inventory::restricted(WeaponType::Rail);
    state.players[0].weapon = WeaponType::Rail;
    observe(&mut state, &bot, 0);
    for _ in 0..4 {
        assert!(state.players[0].inventory.try_fire(WeaponType::Rail));
    }
    assert!(!state.players[0].inventory.try_fire(WeaponType::Rail));
    observe(&mut state, &bot, 2);
    state.players[0].inventory.finish_reload(29);
    assert!(!state.players[0].inventory.usable(WeaponType::Rail));
    state.players[0].inventory.finish_reload(30);
    assert!(state.players[0].inventory.usable(WeaponType::Rail));
    // Every arcade mode now senses; Solo Broadcast keeps the single count.
    state.solo_broadcast.enabled = true;
    observe(&mut state, &bot, 32);
    assert!(!state.players[0].inventory.armed());
    assert!(state.players[0].bot_senses.target.is_none());
    for _ in 0..40 {
        assert!(state.players[0].inventory.try_fire(WeaponType::Rail));
    }
}

#[test]
fn bot_senses_sees_vehicle_occupant_and_seated_bot_sees_target() {
    let (mut state, bot) = pair(2);
    state.add_jeep([5.0, 0.0, 0.0], 0.0).unwrap();
    state.vehicles[0].state.driver = Some(state.players[1].id);
    assert!(visible(
        &state,
        &state.players[0],
        &state.players[1],
        SIGHT_RANGE
    ));

    state.vehicles[0].state.driver = Some(bot.player_id);
    assert!(visible(
        &state,
        &state.players[0],
        &state.players[1],
        SIGHT_RANGE
    ));
}

fn sides(state: &mut GameState, mode: GameMode) {
    state.config.rules = crate::rules::RuleSet::new(mode, &[], false).unwrap();
    state.players[0].team = Some(Team::Union);
    state.players[1].team = Some(Team::Coalition);
}

#[test]
fn ctf_and_sabotage_bots_need_sight_before_they_fight() {
    for mode in [GameMode::Ctf, GameMode::Sabotage] {
        let (mut state, bot) = pair(2);
        sides(&mut state, mode);
        assert!(bot.uses_senses(&state, &state.players[0]), "{mode:?}");
        // Facing away: an opponent five metres behind is not there to fight.
        state.players[0].yaw = PI;
        for tick in 0..12 {
            observe(&mut state, &bot, tick);
            assert!(bot.sensed_enemy(&state, &state.players[0], 25.0).is_none());
            assert!(!bot.guard_sensed_action(&state, bot.update(&state)).fire);
        }
        // Behind the east gantry: still nobody to fight.
        state.players[0].yaw = 0.0;
        state.players[1].x = 25.0;
        for tick in 12..24 {
            observe(&mut state, &bot, tick);
            assert!(bot.sensed_enemy(&state, &state.players[0], 40.0).is_none());
        }
        // In view and in the clear: seen, then fought after a reaction.
        state.players[1].x = 5.0;
        observe(&mut state, &bot, 24);
        observe(&mut state, &bot, 25);
        let (seen, distance) = bot.sensed_enemy(&state, &state.players[0], 25.0).unwrap();
        assert_eq!(seen.id, state.players[1].id);
        assert!((distance - 10.0).abs() < 0.01);
        assert!(bot.sensed_enemy(&state, &state.players[0], 8.0).is_none());
        let fired = (26..40).any(|tick| {
            observe(&mut state, &bot, tick);
            bot.sensed_fight(&state, &state.players[0], None, false)
                .is_some_and(|fight| fight.action.fire)
        });
        assert!(fired, "{mode:?}: a seen opponent is fought");
    }
}

#[test]
fn a_hit_from_out_of_view_turns_the_bot_toward_the_shot() {
    let (mut state, bot) = pair(2);
    state.pickups.clear();
    state.players[0].yaw = PI;
    for tick in 0..4 {
        observe(&mut state, &bot, tick);
    }
    assert!(state.players[0].bot_senses.target.is_none());
    let shooter = state.players[1].id;
    let from = [state.players[1].x, 0.0, state.players[1].z];
    state.players[0].bot_senses.hurt_by(shooter, from, 4);
    // The shooter moves on; the clue is where the shot came from.
    state.players[1].z = 12.0;
    for tick in 5..8 {
        observe(&mut state, &bot, tick);
    }
    let clue = state.players[0].bot_senses.target.unwrap();
    assert!(!clue.visible);
    assert_eq!(clue.feet, from);
    assert_eq!(bot.sensed_threat(&state, &state.players[0]), Some(from));
    let intent = bot.intent(&state);
    assert!(!intent.action.fire, "a clue is never a shot");
    assert_eq!(intent.goal.unwrap().feet, from);
    // The clue fades.
    observe(&mut state, &bot, 4 + HURT_MEMORY + 2);
    observe(&mut state, &bot, 4 + HURT_MEMORY + 3);
    assert!(bot.sensed_threat(&state, &state.players[0]).is_none());
}

#[test]
fn a_fresh_hit_spoils_the_aim_for_a_few_ticks() {
    let deviation = |hurt: bool| {
        let (mut state, bot) = pair(2);
        if hurt {
            let shooter = state.players[1].id;
            state.players[0]
                .bot_senses
                .hurt_by(shooter, [5.0, 0.0, 0.0], 0);
        }
        observe(&mut state, &bot, 0);
        observe(&mut state, &bot, 1);
        let observed = state.players[0].bot_senses.target.unwrap();
        let (ideal, _) =
            crate::combat::aim_at(fighter_eye(&state.players[0]), observed.chest).unwrap();
        let action = bot.update(&state);
        angle_difference(action.yaw.unwrap(), ideal).abs()
    };
    let steady = deviation(false);
    let flinched = deviation(true);
    assert!(steady > 0.0);
    assert!(
        flinched > steady * 2.0 || flinched >= TURN_PER_TICK - 0.0001,
        "steady {steady}, flinched {flinched}"
    );
}

fn full_bag(weapons: &[WeaponType]) -> crate::inventory::Inventory {
    let mut bag = crate::inventory::Inventory::new(EquipmentPolicy::Discovery);
    for weapon in weapons {
        bag.grant_weapon(*weapon);
    }
    for pool in AmmoPool::ALL {
        bag.grant_ammo(pool, 40);
    }
    bag
}

fn lone_bot_with_rail_pad(ahead: f32) -> (GameState, BotController, [f32; 3]) {
    let (mut state, bot) = pair(2);
    state.players.truncate(1);
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Flechette;
    let feet = [state.players[0].x + ahead, 0.0, state.players[0].z];
    state.pickups = vec![crate::sim::ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: "rail".into(),
        kind: crate::sim::PickupKind::Weapon(WeaponType::Rail),
        amount: 0,
        x: feet[0],
        y: 0.4,
        z: feet[2],
        floor: 0.0,
        available: false,
        respawn_timer: Some(crate::rules::FFA_POWER_WEAPON_RESPAWN_TICKS),
        secret: false,
    }];
    (state, bot, feet)
}

/// A lone free-for-all bot on the Pistol, with a Rocket dropped `ahead`
/// metres along +x, the bot facing `yaw`.
fn bot_and_drop(yaw: f32, ahead: f32) -> (GameState, BotController, [f32; 3]) {
    let mut state = GameState::new();
    state.seed(42);
    state.config.boss_spawn_ticks = None;
    state.config.compliance_ping_ticks = None;
    state.start_round();
    let bot = BotController::new(Uuid::from_u128(9), BotBehavior::Balanced);
    state.add_player(bot.player_id, "Observer".into(), Role::Agent);
    assert!(state.drops_guns());
    let (x, z, floor) = (-5.0, 0.0, 0.0);
    // Only the drop to want: no pads to weigh it against.
    state.pickups.clear();
    let player = &mut state.players[0];
    player.x = x;
    player.z = z;
    player.y = PLAYER_FLOOR_Y + floor;
    player.yaw = yaw;
    let feet = [x + ahead, floor, z];
    state.dropped_guns.push(crate::sim::drops::DroppedGun {
        serial: 1,
        weapon: WeaponType::Rocket,
        rounds: 3,
        x: feet[0],
        y: floor + 0.4,
        z: feet[2],
        floor,
        expires_at: 10_000,
    });
    (state, bot, feet)
}

fn look_around(state: &mut GameState, bot: &BotController, from: u64) {
    for tick in 0..16 {
        observe(state, bot, from + tick);
    }
}

#[test]
fn a_bot_knows_a_dropped_gun_only_once_it_has_seen_it() {
    // Behind the bot and past underfoot reach: unknown, so not a goal.
    let (mut state, bot, feet) = bot_and_drop(PI, 6.0);
    look_around(&mut state, &bot, 100);
    assert!(state.players[0].bot_senses.pads.drops().is_empty());
    let goal = bot.intent(&state).goal.map(|goal| goal.feet);
    assert_ne!(goal, Some(feet));

    // In view: a gun it cannot fire, close by, is where it goes.
    let (mut state, bot, feet) = bot_and_drop(0.0, 6.0);
    look_around(&mut state, &bot, 100);
    assert_eq!(state.players[0].bot_senses.pads.drops().len(), 1);
    assert_eq!(bot.intent(&state).goal.map(|goal| goal.feet), Some(feet));

    // Somebody takes it while the bot watches: it forgets the gun.
    state.dropped_guns.clear();
    look_around(&mut state, &bot, 120);
    assert!(state.players[0].bot_senses.pads.drops().is_empty());

    // Taken out of view: the bot still believes it is there, until it has
    // surely gone, and walks to see.
    let (mut state, bot, feet) = bot_and_drop(0.0, 6.0);
    look_around(&mut state, &bot, 100);
    state.dropped_guns.clear();
    state.players[0].yaw = PI;
    look_around(&mut state, &bot, 120);
    assert_eq!(bot.intent(&state).goal.map(|goal| goal.feet), Some(feet));
    let expiry = u64::from(crate::sim::drops::DROPPED_GUN_TICKS);
    look_around(&mut state, &bot, 200 + expiry);
    assert!(state.players[0].bot_senses.pads.drops().is_empty());
}

fn rail_eta(state: &GameState) -> Option<u64> {
    state.players[0]
        .bot_senses
        .pad_eta(state, &state.players[0], 0)
}

#[test]
fn a_taken_pad_is_known_only_once_seen_and_its_clock_is_learned() {
    let (mut state, bot, _) = lone_bot_with_rail_pad(10.0);
    // Facing away, the bot cannot know the Rail went.
    state.players[0].yaw = PI;
    for tick in 0..8 {
        observe(&mut state, &bot, tick);
    }
    assert_eq!(rail_eta(&state), Some(0));
    // Turned to it: empty, back on the published clock from now.
    state.players[0].yaw = 0.0;
    for tick in 8..16 {
        observe(&mut state, &bot, tick);
    }
    let eta = rail_eta(&state).unwrap();
    let clock = u64::from(crate::rules::FFA_POWER_WEAPON_RESPAWN_TICKS);
    assert!(eta > clock - 16 && eta <= clock, "eta {eta}");
    // The live timer says something else; the bot's belief does not move.
    state.pickups[0].respawn_timer = Some(5);
    observe(&mut state, &bot, 16);
    observe(&mut state, &bot, 17);
    assert!(rail_eta(&state).unwrap() > 100);
    // Unseen, the learned clock runs out and the pad is believed back.
    // The Railgun is a free-for-all power pad on the 25 s clock.
    let later = clock + 60;
    state.players[0].yaw = PI;
    for tick in later..later + 8 {
        observe(&mut state, &bot, tick);
    }
    assert_eq!(rail_eta(&state), Some(0));
    // A new body still knows the map; a new round puts every pad back.
    state.players[0].yaw = 0.0;
    for tick in later + 8..later + 16 {
        observe(&mut state, &bot, tick);
    }
    assert!(rail_eta(&state).unwrap() > 0);
    state.players[0].bot_senses.forget_fighters();
    assert!(rail_eta(&state).unwrap() > 0);
    state.round_number += 1;
    assert_eq!(rail_eta(&state), Some(0));
}

#[test]
fn a_bot_leaves_for_a_returning_rail_and_waits_on_it() {
    let (mut state, bot, feet) = lone_bot_with_rail_pad(10.0);
    for tick in 0..8 {
        observe(&mut state, &bot, tick);
    }
    let back_at = 8 + rail_eta(&state).unwrap();
    // Twelve seconds early is not an appointment. A quiet bot may still pass
    // by on patrol; it does not hold there for the clock.
    let appointment = bot.pad_plan(&state, &state.players[0], true, true);
    assert_ne!(appointment.map(|plan| plan.feet), Some(feet));
    // Inside the walk plus a little slack, it sets off before the return.
    state.players[0].yaw = PI;
    for tick in back_at - 70..back_at - 62 {
        observe(&mut state, &bot, tick);
    }
    let set_off = bot.intent(&state);
    assert_eq!(set_off.goal.unwrap().feet, feet);
    assert!(
        !state.pickups[0].available,
        "it left before the pad came back"
    );
    // Standing on the empty pad, it holds and sweeps instead of wandering.
    state.players[0].x = feet[0];
    state.players[0].z = feet[2];
    state.players[0].yaw = 0.0;
    for tick in back_at - 20..back_at - 12 {
        observe(&mut state, &bot, tick);
    }
    let waiting = bot.intent(&state);
    assert!(waiting.goal.is_none());
    assert!(waiting.action.turn_left || waiting.action.turn_right);
    assert!(!waiting.action.forward);
}

#[test]
fn personalities_take_found_guns_to_their_distances() {
    let (mut state, _) = pair(2);
    state.players[0].inventory = full_bag(&[
        WeaponType::Flechette,
        WeaponType::Sniper,
        WeaponType::Repeater,
        WeaponType::Rocket,
    ]);
    let bot = &state.players[0];
    for weapon in [WeaponType::Sniper, WeaponType::Repeater, WeaponType::Rocket] {
        assert!(bot.inventory.usable(weapon), "{weapon:?} in the bag");
    }
    let own = |behavior| (behavior, crate::roster::behavior_habits(behavior));
    let pick = |(behavior, habits), distance| preferred_weapon(behavior, habits, bot, distance);
    assert_eq!(pick(own(BotBehavior::Defensive), 40.0), WeaponType::Sniper);
    assert_eq!(pick(own(BotBehavior::Aggressive), 15.0), WeaponType::Rocket);
    // Inside the Rocket's safe distance the rusher fights with the next gun.
    assert_eq!(
        pick(own(BotBehavior::Aggressive), 3.0),
        WeaponType::Repeater
    );
    // A launcher in the bag is every personality's mid-range gun...
    assert_eq!(pick(own(BotBehavior::Flanker), 15.0), WeaponType::Rocket);
    assert_eq!(pick(own(BotBehavior::Balanced), 15.0), WeaponType::Rocket);
    // ...except where canon names a favourite: Hangar Candy are flechette
    // mains, and the Night Watch keep the rail for a long lane.
    let candy = crate::roster::habits("Eyes Only", BotBehavior::Balanced);
    assert_eq!(
        pick((BotBehavior::Balanced, candy), 15.0),
        WeaponType::Flechette
    );
    assert_eq!(pick(own(BotBehavior::Flanker), 3.0), WeaponType::Flechette);
    // Past the Rifle's band every personality takes the Railgun it
    // carries; inside it the rusher and the flanker keep the Rifle.
    let (mut state, _) = pair(2);
    state.players[0].inventory = full_bag(&[WeaponType::Flechette, WeaponType::Rail]);
    let bot = &state.players[0];
    let pick = |(behavior, habits), distance| preferred_weapon(behavior, habits, bot, distance);
    let edge = WeaponType::Flechette.preferred_range().1;
    for behavior in [
        BotBehavior::Aggressive,
        BotBehavior::Flanker,
        BotBehavior::Balanced,
        BotBehavior::Defensive,
    ] {
        assert_eq!(
            pick(own(behavior), edge + 6.0),
            WeaponType::Rail,
            "{behavior:?}"
        );
    }
    for behavior in [BotBehavior::Aggressive, BotBehavior::Flanker] {
        assert_eq!(
            pick(own(behavior), 15.0),
            WeaponType::Flechette,
            "{behavior:?}"
        );
    }
    // The regulars take the Railgun from where its own band starts (wave 23:
    // team deathmatch Rifle share), and keep the Rifle short of it.
    let rail_from = WeaponType::Rail.preferred_range().0;
    assert_eq!(
        pick(own(BotBehavior::Balanced), rail_from + 1.0),
        WeaponType::Rail
    );
    assert_eq!(
        pick(own(BotBehavior::Balanced), rail_from - 1.0),
        WeaponType::Flechette
    );
    // A Rocket is never fired into a body at arm's length.
    let (mut state, bot) = pair(2);
    state.players[0].inventory = full_bag(&[WeaponType::Rocket]);
    state.players[0].weapon = WeaponType::Rocket;
    state.players[1].x = -3.0;
    for tick in 0..20 {
        observe(&mut state, &bot, tick);
        let observed = state.players[0].bot_senses.target.unwrap();
        let fight = bot.observed_combat_intent(&state, &state.players[0], observed, None, false);
        assert!(!fight.action.fire, "tick {tick}");
    }
}

/// Watch a target walk +z at `speed` metres a second for `ticks` ticks.
fn watch_strafe(state: &mut GameState, bot: &BotController, speed: f32, ticks: u64) {
    let start = state.players[1].z;
    for tick in 0..ticks {
        state.players[1].z = start + speed * tick as f32 / 20.0;
        observe(state, bot, tick);
    }
}

#[test]
fn the_rocket_goes_at_the_floor_where_a_strafing_body_will_be() {
    let (mut state, bot) = pair(30);
    open_ground(&mut state, &[10.0]);
    state.players[0].inventory = full_bag(&[WeaponType::Rocket]);
    state.players[0].weapon = WeaponType::Rocket;
    watch_strafe(&mut state, &bot, 3.0, 12);
    let observed = state.players[0].bot_senses.target.unwrap();
    // Two sightings in a row give the ground velocity it watched.
    assert!(
        (observed.velocity[1] - 3.0).abs() < 0.5,
        "{:?}",
        observed.velocity
    );
    assert!(observed.velocity[0].abs() < 0.1);
    let distance =
        (observed.feet[0] - state.players[0].x).hypot(observed.feet[2] - state.players[0].z);
    let aim = rocket_aim(&state, &state.players[0], &observed, distance);
    // At the shins, led by the flight time, on the body's own floor.
    let lead = observed.velocity[1] * distance / crate::sim::rocket::SPEED;
    assert!(
        (aim.point[2] - (observed.feet[2] + lead)).abs() < 0.01,
        "{aim:?}"
    );
    assert!((aim.point[1] - (observed.feet[1] + ROCKET_AIM_HEIGHT)).abs() < 0.01);
    assert!(aim.clear);
    // A long lead is capped.
    let mut quick = observed;
    quick.velocity = [0.0, 40.0];
    let capped = rocket_aim(&state, &state.players[0], &quick, distance);
    assert!((capped.point[2] - quick.feet[2] - ROCKET_MAX_LEAD).abs() < 0.01);
    // A body standing above the shooter's floor takes the led chest instead.
    let mut above = observed;
    above.feet[1] += 2.0;
    above.chest[1] += 2.0;
    let high = rocket_aim(&state, &state.players[0], &above, distance);
    assert!((high.point[1] - above.chest[1]).abs() < 0.01, "{high:?}");
    // And once ready, it fires at that point.
    let ready = bot.observed_combat_intent(&state, &state.players[0], observed, None, true);
    let (yaw, _) = crate::combat::aim_at(fighter_eye(&state.players[0]), aim.point).unwrap();
    assert!((ready.action.yaw.unwrap() - state.players[0].yaw).abs() <= TURN_PER_TICK + 1e-4);
    assert!(angle_difference(yaw, state.players[0].yaw).abs() < 0.6);
}

/// Put the observer on a stretch of the lot's ground floor with nothing
/// between its eye and the floor at each of `aheads` metres in front, across
/// a six metre strafe, so a floor aim is not refused by a kerb or a queue
/// rail. The target stands at the first distance.
fn open_ground(state: &mut GameState, aheads: &[f32]) {
    let arena = state.current_arena().into_owned();
    let flat = |x: f32, z: f32| arena.support_height(x, z, 3.0).abs() < 0.01;
    let eye_height = fighter_eye(&state.players[0])[1] - (state.players[0].y - PLAYER_FLOOR_Y);
    for x in (-40..=40).step_by(2).map(|x| x as f32) {
        for z in (-40..=40).step_by(2).map(|z| z as f32) {
            let eye = [x, eye_height, z];
            let clear = flat(x, z)
                && aheads.iter().all(|ahead| {
                    (0..=12).all(|step| {
                        let along = z + step as f32 * 0.5;
                        flat(x + ahead, along)
                            && [0.2, 1.6].iter().all(|height| {
                                crate::combat::line_of_sight(
                                    eye,
                                    [x + ahead, *height, along],
                                    &arena.solids,
                                )
                            })
                    })
                });
            if clear {
                state.players[0].x = x;
                state.players[0].z = z;
                state.players[1].x = x + aheads[0];
                state.players[1].z = z;
                return;
            }
        }
    }
    panic!("no open ground on the lot");
}

fn observe_for(state: &mut GameState, bot: &BotController, ticks: std::ops::Range<u64>) {
    for tick in ticks {
        observe(state, bot, tick);
    }
}

#[test]
fn the_rocket_holds_inside_its_safe_distance_and_gives_ground() {
    let (mut state, bot) = pair(31);
    open_ground(&mut state, &[2.5]);
    state.players[0].inventory = full_bag(&[WeaponType::Rocket, WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Rocket;
    observe_for(&mut state, &bot, 0..2);
    for tick in 2..20 {
        observe(&mut state, &bot, tick);
        let observed = state.players[0].bot_senses.target.unwrap();
        let distance =
            (observed.feet[0] - state.players[0].x).hypot(observed.feet[2] - state.players[0].z);
        assert!(!rocket_aim(&state, &state.players[0], &observed, distance).clear);
        let fight = bot.observed_combat_intent(&state, &state.players[0], observed, None, false);
        assert!(!fight.action.fire, "tick {tick}");
        assert!(fight.action.back && !fight.action.forward, "it backs off");
        // Preferring a gun, it changes hands instead.
        let prefer = bot.observed_combat_intent(&state, &state.players[0], observed, None, true);
        assert_eq!(prefer.action.weapon_swap, Some(WeaponType::Flechette));
    }
}

#[test]
fn the_rocket_fires_close_and_saves_its_rack_for_shots_that_land() {
    let (mut state, bot) = pair(33);
    open_ground(&mut state, &[4.5]);
    state.players[0].inventory = full_bag(&[WeaponType::Rocket, WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Rocket;
    observe_for(&mut state, &bot, 0..12);
    let observed = state.players[0].bot_senses.target.unwrap();
    let holder = &state.players[0];
    // Four and a half metres out the blast lands clear of the shooter: the
    // arena's own-splash share makes it the launcher's best shot.
    let close = (observed.feet[0] - holder.x).hypot(observed.feet[2] - holder.z);
    assert!(rocket_aim(&state, holder, &observed, close).clear);
    assert!(rocket_shot(holder, &observed, close));
    let fight = bot.observed_combat_intent(&state, holder, observed, None, true);
    assert_eq!(fight.action.weapon_swap, None, "the launcher stays up");

    // On the level past `ROCKET_SURE` it holds the rack and closes in with
    // the launcher still up.
    let mut far = observed;
    far.feet[0] = holder.x + 24.0;
    far.chest[0] = far.feet[0];
    assert!(!rocket_shot(holder, &far, 24.0));
    let press = bot.observed_combat_intent(&state, holder, far, None, true);
    assert!(!press.action.fire, "a long shot on the level waits");
    assert!(press.action.forward && !press.action.back, "it closes in");
    assert_eq!(press.action.weapon_swap, None, "and keeps the Rocket");
    // From height the floor under a body catches the splash: the same
    // distance is a shot.
    let mut below = far;
    below.feet[1] -= ROCKET_FROM_ABOVE;
    assert!(rocket_shot(holder, &below, 20.0));
    assert!(!rocket_shot(holder, &below, ROCKET_FROM_ABOVE_REACH + 1.0));
}

#[test]
fn a_rocket_dropped_close_by_outranks_a_long_fight() {
    let (mut state, bot) = pair(34);
    state.pickups.clear();
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    // Rocket regulars and everyone else: a launcher on the floor nearby is
    // worth walking off a long trade for while the bot holds none.
    let near = [state.players[0].x - 10.0, 0.0, state.players[0].z];
    state.players[0]
        .bot_senses
        .pads
        .remember_drop(WeaponType::Rocket, near);
    let plan = bot
        .pad_plan(&state, &state.players[0], true, true)
        .expect("a seen Rocket is a plan");
    assert!(plan.timed, "a close Rocket is an appointment");
    // A far one is a plan for a quiet moment, not an appointment.
    let far = [state.players[0].x - 40.0, 0.0, state.players[0].z];
    state.players[0].bot_senses.pads = Default::default();
    state.players[0]
        .bot_senses
        .pads
        .remember_drop(WeaponType::Rocket, far);
    let plan = bot.pad_plan(&state, &state.players[0], true, true);
    assert!(plan.is_some_and(|plan| !plan.timed), "a far one is not");
}

#[test]
fn between_fights_a_bot_readies_the_gun_for_the_next_one() {
    let (mut state, bot) = pair(32);
    state.players.truncate(1);
    state.players[0].inventory =
        full_bag(&[WeaponType::Tack, WeaponType::Flechette, WeaponType::Rocket]);
    state.players[0].weapon = WeaponType::Tack;
    observe_for(&mut state, &bot, 0..2);
    // The balanced regular reaches for the Rocket it carries.
    assert_eq!(
        bot.intent(&state).action.weapon_swap,
        Some(WeaponType::Rocket)
    );
    // Hangar Candy keep the Flechette in hand.
    state.players[0].name = "Need To Know".into();
    assert_eq!(
        bot.intent(&state).action.weapon_swap,
        Some(WeaponType::Flechette)
    );
}

fn pad_behind(state: &mut GameState, kind: crate::sim::PickupKind) -> [f32; 3] {
    let feet = [state.players[0].x - 30.0, 0.0, state.players[0].z];
    state.pickups = vec![crate::sim::ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: "behind".into(),
        kind,
        amount: 100,
        x: feet[0],
        y: 0.4,
        z: feet[2],
        floor: 0.0,
        available: true,
        respawn_timer: None,
        secret: false,
    }];
    feet
}

#[test]
fn a_plate_timer_walks_off_a_long_trade_for_the_plate_and_still_shoots() {
    let (mut state, _) = pair(33);
    open_ground(&mut state, &[20.0, 8.0]);
    let bot = BotController::new(state.players[0].id, BotBehavior::Aggressive);
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    let feet = pad_behind(&mut state, crate::sim::PickupKind::Plate);
    // A body in a long trade, past the appointment distance.
    observe_for(&mut state, &bot, 0..12);
    assert!(state.players[0].bot_senses.target.unwrap().visible);
    let walk = bot.intent(&state);
    assert_eq!(walk.goal.unwrap().feet, feet, "the Plate is due: it goes");
    assert!(walk.action.yaw.is_some(), "and keeps its aim on the fight");
    // Close in, the fight wins.
    state.players[1].x = state.players[0].x + 8.0;
    observe_for(&mut state, &bot, 12..24);
    assert!(bot.intent(&state).goal.unwrap().combat);
    // A balanced regular does not time the Plate: the long trade goes on.
    state.players[1].x = state.players[0].x + 20.0;
    let balanced = BotController::new(state.players[0].id, BotBehavior::Balanced);
    observe_for(&mut state, &balanced, 24..36);
    assert!(balanced.intent(&state).goal.unwrap().combat);
    // Crackpot, sitting a balanced seat here, times it by canon.
    state.players[0].name = "Crackpot".into();
    assert_eq!(balanced.intent(&state).goal.unwrap().feet, feet);
    // And anyone holding the gun they like goes for plate next.
    state.players[0].name = "Observer".into();
    state.players[0].inventory = full_bag(&[WeaponType::Flechette, WeaponType::Rocket]);
    assert_eq!(balanced.intent(&state).goal.unwrap().feet, feet);
}

#[test]
fn a_fresh_life_on_the_pistol_arms_up_before_a_long_trade() {
    let (mut state, bot) = pair(34);
    open_ground(&mut state, &[20.0]);
    state.players[0].inventory = full_bag(&[WeaponType::Tack]);
    state.players[0].weapon = WeaponType::Tack;
    let feet = pad_behind(
        &mut state,
        crate::sim::PickupKind::Weapon(WeaponType::Scatter),
    );
    observe_for(&mut state, &bot, 0..12);
    assert!(state.players[0].bot_senses.target.unwrap().visible);
    assert_eq!(bot.intent(&state).goal.unwrap().feet, feet);
    // With a real gun in hand the same trade is fought.
    state.players[0].inventory = full_bag(&[WeaponType::Tack, WeaponType::Flechette]);
    assert!(bot.intent(&state).goal.unwrap().combat);
}

#[test]
fn among_new_sightings_the_fighter_a_bot_owes_comes_first() {
    let (mut state, bot) = pair(35);
    open_ground(&mut state, &[6.0, 9.0]);
    let owed = Uuid::from_u128(36);
    state.add_player(owed, "Owed".into(), Role::Human);
    let (x, z) = (state.players[0].x, state.players[0].z);
    let last = state.players.len() - 1;
    state.players[last].x = x + 9.0;
    state.players[last].z = z;
    state.players[last].y = PLAYER_FLOOR_Y;
    state.spawn_shields.clear();
    observe_for(&mut state, &bot, 0..2);
    assert_eq!(
        state.players[0].bot_senses.target.unwrap().id,
        state.players[1].id,
        "with a clean book the nearest comes first"
    );
    state.players[0].bot_senses = BotSenses::default();
    state.head_to_head.record("Owed", "Observer");
    observe_for(&mut state, &bot, 2..4);
    assert_eq!(state.players[0].bot_senses.target.unwrap().id, owed);
}

/// The pair with the target hidden behind the east gantry, 30 m off, and
/// the observer facing away: nothing to see, only to hear.
fn unseen_pair() -> (GameState, BotController) {
    let (mut state, bot) = pair(7);
    state.players[0].yaw = PI;
    state.players[1].x = 25.0;
    assert!(!crate::combat::line_of_sight(
        fighter_eye(&state.players[0]),
        fighter_eye(&state.players[1]),
        &state.current_arena().solids,
    ));
    (state, bot)
}

#[test]
fn gunfire_through_a_wall_is_a_place_to_look_never_a_shot() {
    let (mut state, bot) = unseen_pair();
    observe(&mut state, &bot, 0);
    assert!(state.players[0]
        .bot_senses
        .hunt
        .quarry(0)
        .is_none_or(|quarry| !matches!(quarry, hunt::Quarry::Clue(_))));
    state.players[1].just_fired = true;
    observe(&mut state, &bot, 1);
    let Some(hunt::Quarry::Clue(heard)) = state.players[0].bot_senses.hunt.quarry(1) else {
        panic!("a shot 30 m off through one wall is heard");
    };
    let source = feet_of(&state.players[1]);
    let off = (heard[0] - source[0]).hypot(heard[2] - source[2]);
    let distance = (source[0] - state.players[0].x).hypot(source[2] - state.players[0].z);
    assert!(
        off <= distance * 0.15 + 0.01,
        "a sound is a rough place: {off}"
    );
    assert!(
        state.players[0].bot_senses.target.is_none(),
        "nobody was seen"
    );
    // The bot goes to look, and nothing it heard can pull a trigger.
    let intent = bot.intent(&state);
    let goal = intent.goal.expect("it walks toward the sound");
    assert!(!goal.combat);
    assert_eq!(goal.feet, heard);
    let mut action = intent.action;
    action.fire = true;
    assert!(!bot.guard_sensed_action(&state, action).fire);
}

#[test]
fn hearing_has_a_reach_and_a_crouch_walks_quietly() {
    // Gunfire past the walled reach, behind cover, is not heard.
    let (mut state, bot) = unseen_pair();
    state.players[1].x = 45.0;
    assert!(!crate::combat::line_of_sight(
        fighter_eye(&state.players[0]),
        fighter_eye(&state.players[1]),
        &state.current_arena().solids,
    ));
    state.players[1].just_fired = true;
    observe(&mut state, &bot, 1);
    assert!(state.players[0]
        .bot_senses
        .hunt
        .quarry(1)
        .is_none_or(|quarry| !matches!(quarry, hunt::Quarry::Clue(_))));
    // Running feet behind the bot, close, are heard; the same walk ducked is not.
    let (mut state, bot) = pair(8);
    state.players[0].yaw = PI;
    state.players[1].x = 8.0;
    state.players[1].vx = 5.0;
    state.players[1].ducking = true;
    observe(&mut state, &bot, 1);
    assert!(state.players[0].bot_senses.target.is_none());
    assert!(state.players[0]
        .bot_senses
        .hunt
        .quarry(1)
        .is_none_or(|quarry| !matches!(quarry, hunt::Quarry::Clue(_))));
    state.players[1].ducking = false;
    observe(&mut state, &bot, 2);
    assert!(matches!(
        state.players[0].bot_senses.hunt.quarry(2),
        Some(hunt::Quarry::Clue(_))
    ));
}

#[test]
fn a_quiet_bot_patrols_the_map_instead_of_standing_on_its_pads() {
    let (mut state, bot) = unseen_pair();
    state.players.truncate(1);
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Flechette;
    for tick in 0..=hunt::QUIET_TICKS + 2 {
        observe(&mut state, &bot, tick);
    }
    let tick = state.tick;
    assert!(state.players[0].bot_senses.hunt.quiet(tick));
    let Some(hunt::Quarry::Patrol(spot)) = state.players[0].bot_senses.hunt.quarry(tick) else {
        panic!("a quiet bot has a patrol leg");
    };
    let here = feet_of(&state.players[0]);
    assert!((spot[0] - here[0]).hypot(spot[2] - here[2]) >= 8.0);
    let goal = bot.intent(&state).goal.expect("it walks the leg");
    assert!(!goal.combat);
    // The leg is a pad or a spawn: map knowledge, never a fighter.
    let known = state
        .pickups
        .iter()
        .any(|pad| [pad.x, pad.floor, pad.z] == goal.feet)
        || (0..8).any(|index| {
            let (x, z, _, floor) = state.map.spawn(index as f32 / 8.0 * TAU);
            [x, floor, z] == goal.feet
        });
    assert!(known, "{goal:?}");
    // Walking it, the head checks either side and the feet keep the route.
    let walk = Action {
        forward: true,
        yaw: Some(0.4),
        ..Action::default()
    };
    let mut turned = 0;
    for tick in 0..64 {
        let glanced = hunt::glance(&state.players[0], tick, walk.clone());
        let keys = |action: &Action| crate::movement::MoveInput {
            forward: action.forward,
            back: action.back,
            left: action.left,
            right: action.right,
            ..crate::movement::MoveInput::default()
        };
        let before = crate::movement::wish_dir(&keys(&walk), 0.4);
        let after = crate::movement::wish_dir(&keys(&glanced), glanced.yaw.unwrap());
        assert!((before.0 - after.0).abs() < 1e-5 && (before.1 - after.1).abs() < 1e-5);
        if glanced.yaw != walk.yaw {
            turned += 1;
        }
    }
    assert!((16..=40).contains(&turned), "{turned} of 64 ticks glance");
}

#[test]
fn a_pad_already_set_off_for_is_kept_when_its_clock_runs_long() {
    let (mut state, bot, feet) = lone_bot_with_rail_pad(10.0);
    for tick in 0..8 {
        observe(&mut state, &bot, tick);
    }
    let back_at = 8 + rail_eta(&state).unwrap();
    // Twenty ticks past the ordinary slack: a fresh choice stays away...
    let tick = back_at - 30 - APPOINTMENT_SLACK - 20;
    state.players[0].yaw = PI;
    for tick in tick..tick + 2 {
        observe(&mut state, &bot, tick);
    }
    let plan = |state: &GameState| bot.pad_plan(state, &state.players[0], true, false);
    assert_ne!(plan(&state).map(|plan| plan.feet), Some(feet));
    // ...but a bot already walking to it keeps the errand.
    state.note_bot_goal(
        bot.player_id,
        Some(NavigationGoal {
            feet,
            combat: false,
        }),
    );
    assert_eq!(plan(&state).map(|plan| plan.feet), Some(feet));
    // A combat goal ends it.
    state.note_bot_goal(bot.player_id, Some(NavigationGoal { feet, combat: true }));
    assert_ne!(plan(&state).map(|plan| plan.feet), Some(feet));
}

#[test]
fn every_rung_reacts_inside_its_window_and_never_under_150_ms() {
    for skill in BotSkill::ALL {
        let profile = skill.profile();
        let mut seen = std::collections::BTreeSet::new();
        for tick in 0..400 {
            let ready = reaction_for(&profile, Uuid::from_u128(7), Uuid::from_u128(11), tick);
            let delay = ready - tick;
            assert!(
                delay >= crate::sim::bot_skill::REACTION_FLOOR,
                "{skill:?} reacted in {delay} ticks"
            );
            assert!(delay * 50 >= 150);
            assert!(
                delay <= profile.reaction_min + profile.reaction_spread,
                "{skill:?}"
            );
            seen.insert(delay);
        }
        // The draw covers the window rather than sitting on one value.
        assert_eq!(seen.len() as u64, profile.reaction_spread + 1, "{skill:?}");
    }
    // The default rung keeps the surveyed 200 to 400 ms.
    for tick in 0..100 {
        let delay = reaction(Uuid::from_u128(3), Uuid::from_u128(4), tick) - tick;
        assert!((4..=8).contains(&delay));
    }
}

#[test]
fn a_rung_sees_as_far_as_its_eyes_and_aims_inside_its_own_error() {
    // A long clear line on Low Water's banks: the walk from one eye to the
    // other chest passes no solid, so only the rung's reach decides.
    let mut state = GameState::with_map(crate::sim::MapKind::LowWater, false);
    state.seed(42);
    state.start_round();
    let bot = BotController::new(Uuid::from_u128(2), BotBehavior::Balanced);
    state.add_player(bot.player_id, "Observer".into(), Role::Agent);
    state.add_player(Uuid::from_u128(102), "Target".into(), Role::Human);
    state.spawn_shields.clear();
    let solids = state.current_arena().solids.clone();
    let floor = |x: f32, z: f32| state.current_arena().support_height(x, z, 40.0);
    let mut line = None;
    'scan: for z in (-40..=40).step_by(2) {
        for x in (-40..=-20).step_by(2) {
            let (x, z) = (x as f32, z as f32);
            let from = [x, floor(x, z), z];
            let to = [x + 70.0, floor(x + 70.0, z), z];
            if (from[1] - to[1]).abs() < 0.1
                && crate::combat::line_of_sight(
                    [from[0], from[1] + 1.6, from[2]],
                    [to[0], to[1] + 1.2, to[2]],
                    &solids,
                )
                && crate::combat::line_of_sight(
                    [from[0] + 50.0, from[1] + 1.2, from[2]],
                    [from[0], from[1] + 1.6, from[2]],
                    &solids,
                )
            {
                line = Some(from);
                break 'scan;
            }
        }
    }
    let from = line.expect("Low Water has a 70 m clear line");
    for (skill, distance, sees) in [
        (BotSkill::Tourist, 50.0, false),
        (BotSkill::Regular, 50.0, true),
        (BotSkill::Regular, 70.0, false),
        (BotSkill::NoCrumbs, 70.0, true),
    ] {
        let bot = bot.clone().with_skill(skill);
        state.players[0].bot_senses = BotSenses::default();
        for (player, x) in state.players.iter_mut().zip([from[0], from[0] + distance]) {
            player.x = x;
            player.z = from[2];
            player.y = from[1] + PLAYER_FLOOR_Y;
            player.yaw = 0.0;
            player.hp = 100;
            player.respawn_timer = None;
        }
        observe(&mut state, &bot, 2 * (distance as u64));
        assert_eq!(
            state.players[0]
                .bot_senses
                .target
                .is_some_and(|t| t.visible),
            sees,
            "{skill:?} at {distance} m"
        );
    }
    for skill in BotSkill::ALL {
        let bound = skill.profile().aim_error;
        for tick in 0..240 {
            let error = aim_error_within(Uuid::from_u128(9), tick, bound);
            assert!(
                error.iter().all(|value| value.abs() <= bound + 1e-6),
                "{skill:?}"
            );
        }
    }
}

#[test]
fn a_higher_rung_turns_faster_and_fires_sooner() {
    let mut first_shot = Vec::new();
    for skill in [BotSkill::Tourist, BotSkill::Regular, BotSkill::NoCrumbs] {
        let (mut state, bot) = pair(2);
        let bot = bot.with_skill(skill);
        // The target stands well off the bot's nose, inside its cone.
        state.players[1].z = 3.0;
        assert!(visible(
            &state,
            &state.players[0],
            &state.players[1],
            SIGHT_RANGE
        ));
        observe(&mut state, &bot, 0);
        let action = bot.update(&state);
        let turned = angle_difference(action.yaw.unwrap(), state.players[0].yaw).abs();
        assert!(turned <= skill.profile().turn_per_tick + 1e-5, "{skill:?}");
        let mut fired = None;
        for tick in 1..40 {
            if let Some(yaw) = bot.update(&state).yaw {
                state.players[0].yaw = yaw;
            }
            observe(&mut state, &bot, tick);
            if bot.guard_sensed_action(&state, bot.update(&state)).fire {
                fired = Some(tick);
                break;
            }
        }
        first_shot.push(fired.expect("every rung fires at a body in plain view"));
    }
    assert!(
        first_shot[0] > first_shot[1] && first_shot[1] > first_shot[2],
        "{first_shot:?}"
    );
}

#[test]
fn a_tourist_keeps_no_pad_clock_and_takes_the_gun_in_hand() {
    let (state, bot) = pair(2);
    assert!(bot.skill.profile().keeps_time && bot.skill.profile().picks_gun);
    let tourist = bot.with_skill(BotSkill::Tourist);
    let profile = tourist.skill.profile();
    assert!(!profile.keeps_time && !profile.picks_gun && !profile.leads);
    // Nothing in this arena is a timed appointment for a tourist.
    let plan = tourist.pad_plan(&state, &state.players[0], true, true);
    assert!(plan.is_none_or(|plan| !plan.timed));
}

#[test]
fn a_refused_pad_never_wins_the_choice_it_would_lose_after() {
    let (mut state, bot) = pair(2);
    state.players[0].hp = 40;
    let plain = bot.pad_plan(&state, &state.players[0], true, false);
    let Some(plain) = plain else {
        return;
    };
    // Refuse the pad the plain choice takes: the next best is chosen in its
    // place rather than nothing, so the bot never walks toward a pad it
    // will then refuse and turn back.
    let refused = plain.feet;
    let admitted = bot.pad_plan_admitting(&state, &state.players[0], true, false, &|plan, _| {
        plan.feet != refused
    });
    if let Some(admitted) = admitted {
        assert_ne!(admitted.feet, refused);
    }
    assert!(bot
        .pad_plan_admitting(&state, &state.players[0], true, false, &|_, _| false)
        .is_none());
}

#[test]
fn a_pad_errand_is_kept_until_it_runs_out_or_somebody_shows() {
    let (mut state, bot) = pair(2);
    let id = state.players[0].id;
    state.players[0].hp = 40;
    let index = state
        .pickups
        .iter()
        .position(|pad| pad.kind == crate::sim::PickupKind::Health)
        .expect("the lot has health");
    let pad = &state.pickups[index];
    let feet = [pad.x, pad.floor, pad.z];
    state.tick = 100;
    state.note_bot_goal(
        id,
        Some(NavigationGoal {
            feet,
            combat: false,
        }),
    );
    assert_eq!(
        state.players[0].bot_senses.errand,
        Some((index, 100 + ERRAND_TICKS))
    );
    let kept = bot.kept_errand(&state, &state.players[0], true, false);
    assert_eq!(kept.map(|plan| plan.feet), Some(feet));
    // Somebody in view breaks it, and so does a full body.
    assert!(bot
        .kept_errand(&state, &state.players[0], true, true)
        .is_none());
    state.players[0].hp = crate::sim::PLAYER_MAX_HP;
    assert!(bot
        .kept_errand(&state, &state.players[0], true, false)
        .is_none());
    state.players[0].hp = 40;
    // A patrol goal chosen the next tick does not wipe the errand.
    state.tick = 101;
    state.note_bot_goal(
        id,
        Some(NavigationGoal {
            feet: [0.0, 0.0, 0.0],
            combat: false,
        }),
    );
    assert_eq!(
        state.players[0].bot_senses.errand,
        Some((index, 100 + ERRAND_TICKS))
    );
    assert!(bot
        .kept_errand(&state, &state.players[0], true, false)
        .is_some());
    state.tick = 100 + ERRAND_TICKS;
    assert!(bot
        .kept_errand(&state, &state.players[0], true, false)
        .is_none());
    // A new body starts with no errand.
    state.players[0].bot_senses.forget_fighters();
    assert!(state.players[0].bot_senses.errand.is_none());
}

#[test]
fn a_rung_that_goes_for_the_head_pitches_at_the_head_band_and_a_tourist_at_the_torso() {
    // Twelve metres, the Railgun: a cone that fits the head. Find a target
    // id whose sighting draws the head for the top rung.
    let mut checked = [false; 2];
    for id in 2..60u128 {
        let (mut state, bot) = pair(id);
        state.players[1].x = 7.0;
        for player in &mut state.players {
            player.weapon = WeaponType::Rail;
        }
        for skill in [BotSkill::NoCrumbs, BotSkill::Tourist] {
            let bot = bot.clone().with_skill(skill);
            state.players[0].bot_senses = BotSenses::default();
            // Observers are staggered by id: look until this one has looked.
            for tick in 0..OBSERVE_EVERY * 2 {
                if state.players[0].bot_senses.target.is_none() {
                    observe(&mut state, &bot, tick);
                }
            }
            let observed = state.players[0].bot_senses.target.unwrap();
            let eye = fighter_eye(&state.players[0]);
            let profile = skill.profile();
            let zone = aim_zone(
                &profile,
                bot.player_id,
                observed.id,
                observed.ready_at,
                eye,
                observed.head,
                WeaponType::Rail,
            );
            let pitch = bot.update(&state).pitch.unwrap();
            let bound = profile.aim_error * PITCH_SHARE + 1e-5;
            let (_, at_head) = crate::combat::aim_at(eye, observed.head).unwrap();
            let (_, at_centre) = crate::combat::aim_at(eye, observed.centre).unwrap();
            match zone {
                AimZone::Head => {
                    assert!((pitch - at_head).abs() <= bound, "{skill:?}");
                    checked[0] = true;
                }
                AimZone::CentreMass => {
                    assert!((pitch - at_centre).abs() <= bound, "{skill:?}");
                    if skill == BotSkill::Tourist {
                        checked[1] = true;
                    }
                }
            }
            assert!(skill != BotSkill::Tourist || zone == AimZone::CentreMass);
        }
        if checked == [true; 2] {
            return;
        }
    }
    panic!("no sighting drew the head for the top rung: {checked:?}");
}

fn placed_gun(weapon: WeaponType, x: f32) -> crate::sim::ArenaPickup {
    crate::sim::ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: format!("{weapon:?}"),
        kind: crate::sim::PickupKind::Weapon(weapon),
        amount: 0,
        x,
        y: 0.4,
        z: 0.0,
        floor: 0.0,
        available: true,
        respawn_timer: None,
        secret: false,
    }
}

/// Nightfall times the Railgun. The Rail pad is the cheaper appointment
/// until somebody is strictly ahead and already owns one.
fn gulch_choice(state: &GameState, bot: &BotController) -> Option<[f32; 3]> {
    bot.pad_plan(state, &state.players[0], true, false)
        .map(|plan| plan.feet)
}

#[test]
fn a_trailing_free_for_all_bot_walks_to_a_gun_the_leader_does_not_own() {
    let (mut state, bot) = pair(2);
    state.config.rules = crate::rules::RuleSet::new(GameMode::Ffa, &[], false).unwrap();
    let trailer = state.players[0].id;
    let leader = state.players[1].id;
    state.players[0].name = "Nightfall".into();
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Flechette;
    state.players[1].inventory = full_bag(&[WeaponType::Rail]);
    state.players[1].weapon = WeaponType::Rail;
    state.scores.insert(trailer, 1);
    state.scores.insert(leader, 4);
    // Forty metres of Rail, timed at 0.3, costs 12. Seventy metres of
    // Scatter, a power pad at 0.8, costs 56. The appointment wins until
    // the leader already owns the Rail, which then costs 80. Central Parking
    // keeps the appointment: the walk is only on the two short floors.
    let rail = [40.0, 0.0, 0.0];
    let scatter = [70.0, 0.0, 0.0];
    state.pickups = vec![
        placed_gun(WeaponType::Rail, rail[0]),
        placed_gun(WeaponType::Scatter, scatter[0]),
    ];
    assert_eq!(gulch_choice(&state, &bot), Some(rail));
    state.map = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::ReclamationGulch);
    assert_eq!(gulch_choice(&state, &bot), Some(scatter));
    state.map = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::TripointWorks);
    assert_eq!(gulch_choice(&state, &bot), Some(scatter));
    state.map = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::ReclamationGulch);

    // Level on the board: the appointment stands.
    state.scores.insert(leader, 1);
    assert_eq!(gulch_choice(&state, &bot), Some(rail));

    // Behind, and the leader owns the Scatter instead: still time the Rail.
    state.scores.insert(leader, 4);
    state.players[1].inventory = full_bag(&[WeaponType::Scatter]);
    state.players[1].weapon = WeaponType::Scatter;
    assert_eq!(gulch_choice(&state, &bot), Some(rail));

    // Behind with the Rail again, but the other gun is across the map.
    state.players[1].inventory = full_bag(&[WeaponType::Rail]);
    state.players[1].weapon = WeaponType::Rail;
    state.pickups[1].x = 200.0;
    assert_eq!(gulch_choice(&state, &bot), Some(rail));

    // A full arsenal owns every gun, which names nothing to walk away from.
    state.pickups[1].x = scatter[0];
    state.players[1].inventory =
        crate::inventory::Inventory::new(crate::protocol::EquipmentPolicy::FullArsenal);
    assert_eq!(gulch_choice(&state, &bot), Some(rail));

    // The same lead in a team fight does not move the appointment.
    state.players[1].inventory = full_bag(&[WeaponType::Rail]);
    state.players[1].weapon = WeaponType::Rail;
    state.config.rules = crate::rules::RuleSet::new(GameMode::Tdm, &[], false).unwrap();
    assert_eq!(gulch_choice(&state, &bot), Some(rail));
}

#[test]
fn a_trailing_bot_leaves_the_leaders_dropped_gun_when_another_is_useful() {
    let (mut state, bot) = pair(2);
    state.config.rules = crate::rules::RuleSet::new(GameMode::Ffa, &[], false).unwrap();
    let trailer = state.players[0].id;
    let leader = state.players[1].id;
    state.players[0].name = "Nightfall".into();
    state.players[0].x = 0.0;
    state.players[0].z = 0.0;
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Flechette;
    state.players[1].inventory = full_bag(&[WeaponType::Rail]);
    state.players[1].weapon = WeaponType::Rail;
    state.scores.insert(trailer, 1);
    state.scores.insert(leader, 4);
    state.pickups = vec![placed_gun(WeaponType::Scatter, 50.0)];
    // A Rail on the ground thirty metres off is the habit, cost 15, against
    // a Scatter pad fifty metres off, cost 40. On the Gulch, once the leader
    // owns a Rail the drop costs 60. On Central Parking the habit still wins.
    let drop = [30.0, 0.0, 0.0];
    state.players[0]
        .bot_senses
        .pads
        .remember_drop(WeaponType::Rail, drop);
    assert_eq!(gulch_choice(&state, &bot), Some(drop));
    state.map = crate::maps::RuntimeMap::BuiltIn(crate::sim::MapKind::ReclamationGulch);
    assert_eq!(gulch_choice(&state, &bot), Some([50.0, 0.0, 0.0]));
    state.scores.insert(leader, 1);
    assert_eq!(gulch_choice(&state, &bot), Some(drop));
}

#[test]
fn a_hurt_bot_disengages_to_nearby_health_while_shooting_back() {
    let (mut state, _) = pair(41);
    open_ground(&mut state, &[14.0]);
    let bot = BotController::new(state.players[0].id, BotBehavior::Balanced)
        .with_skill(BotSkill::NoCrumbs);
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].hp = 30;
    state.players[0].armor = 0;
    let _ = pad_behind(&mut state, crate::sim::PickupKind::Health);
    state.pickups[0].x = state.players[0].x - 10.0;
    let health = [
        state.pickups[0].x,
        state.pickups[0].floor,
        state.pickups[0].z,
    ];
    observe_for(&mut state, &bot, 0..12);
    assert!(state.players[0].bot_senses.target.unwrap().visible);
    let intent = bot.intent(&state);
    assert_eq!(
        intent.goal.unwrap().feet,
        health,
        "a hurt fighter retreats to an available nearby health pad"
    );
    assert!(!intent.goal.unwrap().combat);
    assert!(intent.action.yaw.is_some() && intent.action.pitch.is_some());
}

#[test]
fn full_arsenal_bot_reloads_opportunistically_between_fights() {
    let (mut state, bot) = pair(42);
    // Move the opponent out of sight so out-of-combat opportunistic reload fires.
    state.players[1].x = -20.0;
    observe(&mut state, &bot, 0);
    assert!(state.players[0].inventory.armed());
    let cap = WeaponType::Flechette.magazine_size().unwrap();
    for _ in 0..(cap / 2 + 1) {
        assert!(state.players[0].inventory.try_fire(WeaponType::Flechette));
    }
    observe(&mut state, &bot, 2);
    assert!(
        state.players[0].inventory.reloading(),
        "below half magazine out of combat triggers a proactive reload"
    );
}

#[test]
fn bot_switches_target_to_close_visible_attacker() {
    let (mut state, bot) = pair(43);
    let close_id = Uuid::from_u128(303);
    state.add_player(close_id, "Rusher".into(), Role::Human);
    open_ground(&mut state, &[30.0, 7.0]);
    state.players[2].x = state.players[0].x + 7.0;
    state.players[2].z = state.players[0].z;
    state.players[2].y = state.players[0].y;
    let far_id = state.players[1].id;
    // Initially only the far target is alive and seen.
    state.players[2].hp = 0;
    observe_for(&mut state, &bot, 0..6);
    assert_eq!(state.players[0].bot_senses.target.unwrap().id, far_id);
    // The close attacker enters sight and lands a hit.
    state.players[2].hp = 100;
    let close_feet = [state.players[2].x, 0.0, state.players[2].z];
    state.players[0].bot_senses.hurt_by(close_id, close_feet, 6);
    observe_for(&mut state, &bot, 6..10);
    assert_eq!(
        state.players[0].bot_senses.target.unwrap().id,
        close_id,
        "a closer visible attacker breaks tunnel vision on a distant target"
    );
}

#[test]
fn upper_rungs_counter_strafe_and_dodge_when_grounded_and_clear() {
    let (mut state, base) = pair(44);
    // Pick a spot with open ground both ahead and laterally for a 3 m dodge.
    let arena = state.current_arena().into_owned();
    let mut spot = None;
    for x in (-20..=20).step_by(2).map(|v| v as f32) {
        for z in (-20..=20).step_by(2).map(|v| v as f32) {
            state.players[0].x = x;
            state.players[0].z = z;
            state.players[0].y = arena.support_height(x, z, 3.0) + PLAYER_FLOOR_Y;
            state.players[1].x = x + 18.0;
            state.players[1].z = z;
            state.players[1].y = arena.support_height(x + 18.0, z, 3.0) + PLAYER_FLOOR_Y;
            let clear_ahead = crate::combat::line_of_sight(
                fighter_eye(&state.players[0]),
                fighter_chest(&state.players[1]),
                &arena.solids,
            );
            let clear_side = super::super::lateral_clear(
                &state,
                &state.players[0],
                -std::f32::consts::FRAC_PI_2,
                3.0,
            ) && super::super::lateral_clear(
                &state,
                &state.players[0],
                std::f32::consts::FRAC_PI_2,
                3.0,
            );
            if clear_ahead && clear_side {
                spot = Some((x, z));
                break;
            }
        }
        if spot.is_some() {
            break;
        }
    }
    assert!(spot.is_some(), "arena has an open spot for dodge testing");
    state.players[0].yaw = 0.0;
    state.players[0].inventory = full_bag(&[WeaponType::Rail, WeaponType::Flechette]);
    state.players[0].weapon = WeaponType::Rail;
    let pro = base.clone().with_skill(BotSkill::NoCrumbs);
    observe_for(&mut state, &pro, 0..12);
    // Align facing so the shot is ready to fire and NoCrumbs crouch-strafes.
    state.players[0].yaw = 0.0;
    let settled = pro.intent(&state).action;
    assert!(
        settled.duck,
        "NoCrumbs crouch-strafes to zero movement cone when lining up a Rail shot"
    );
    assert!(
        !settled.dodge,
        "NoCrumbs never dodges airborne while ready to fire"
    );
    // During post-shot cooldown after taking a hit, NoCrumbs weaves and dodges safely.
    state.players[0].fire_cooldown = 8;
    let enemy_id = state.players[1].id;
    let enemy_feet = [state.players[1].x, 0.0, state.players[1].z];
    state.players[0]
        .bot_senses
        .hurt_by(enemy_id, enemy_feet, 12);
    let evading = pro.intent(&state).action;
    assert!(
        evading.left || evading.right,
        "NoCrumbs strafes during cooldown"
    );
    assert!(evading.dodge, "NoCrumbs ground-dodges on clear ground");
    // Tourist never dodges.
    let tourist = base.with_skill(BotSkill::Tourist);
    let calm = tourist.intent(&state).action;
    assert!(!calm.dodge);
}

#[test]
fn appending_sabotage_dropped_weapon_preserves_existing_pad_beliefs() {
    let (mut state, bot) = pair(12);
    state.start_round();
    assert!(!state.pickups.is_empty());
    state.players[0].x = state.pickups[0].x;
    state.players[0].z = state.pickups[0].z;
    state.players[0].y = state.pickups[0].floor + crate::sim::PLAYER_FLOOR_Y;
    state.pickups[0].available = false;
    for tick in 8..16 {
        observe(&mut state, &bot, tick);
    }
    let eta_before = state.players[0]
        .bot_senses
        .pads
        .eta(&state, &state.players[0], 0, 15);
    assert!(
        eta_before.is_some_and(|ticks| ticks > 0),
        "bot should remember pad 0 is down, got {eta_before:?}"
    );
    // Simulate Sabotage appending a dropped weapon pickup mid-round.
    let mut dropped = state.pickups[0].clone();
    dropped.id = "dropped_1".into();
    dropped.available = true;
    state.pickups.push(dropped);
    for tick in 16..24 {
        observe(&mut state, &bot, tick);
    }
    let eta_after = state.players[0]
        .bot_senses
        .pads
        .eta(&state, &state.players[0], 0, 23);
    assert!(
        eta_after.is_some_and(|ticks| ticks > 0),
        "appending a dropped pickup must not wipe pad 0's respawn belief: {eta_after:?}"
    );
}

#[test]
fn skilled_bot_flushes_cover_with_grenade_when_blast_safe_and_evades_incoming() {
    let (mut state, base) = pair(12);
    open_ground(&mut state, &[10.0, 11.0]);
    state.pickups.clear();
    let bot = base.with_skill(BotSkill::Regular);
    let bx = state.players[0].x;
    let bz = state.players[0].z;
    state.players[0].yaw = 0.0;
    state.players[0].inventory = full_bag(&[WeaponType::Flechette]);
    state.players[0].inventory.grant_grenades(2);
    state.players[0].weapon = WeaponType::Flechette;
    state.tick = 20;
    let enemy_id = state.players[1].id;
    state.players[0].bot_senses.target = Some(Observation {
        id: enemy_id,
        feet: [bx + 10.0, 0.0, bz],
        chest: [bx + 10.0, 1.0, bz],
        centre: [bx + 10.0, 1.0, bz],
        head: [bx + 10.0, 1.6, bz],
        velocity: [0.0, 0.0],
        seen_at: 16,
        ready_at: 16,
        visible: false,
    });
    let flush = bot.intent(&state).action;
    assert!(
        flush.throw_grenade,
        "Regular bot throws a cover-flush grenade toward recently seen cover"
    );

    // Friendly teammate near target vetoes the grenade throw.
    let mate = Uuid::new_v4();
    state.players[0].team = Some(Team::Coalition);
    state.add_player(mate, "Ally".into(), Role::Human);
    let m_idx = state.players.iter().position(|p| p.id == mate).unwrap();
    state.players[m_idx].team = Some(Team::Coalition);
    state.players[m_idx].x = bx + 11.0;
    state.players[m_idx].z = bz;
    state.players[m_idx].y = crate::sim::PLAYER_FLOOR_Y;
    let vetoed = bot.intent(&state).action;
    assert!(
        !vetoed.throw_grenade,
        "teammate within 5.5 m blast radius must veto cover-flush grenade"
    );
}

#[test]
fn mutual_sighting_reaction_draws_are_asymmetric() {
    let walk_in = BotSkill::WalkIn.profile();
    let regular = BotSkill::Regular.profile();
    let mut diffs = std::collections::HashSet::new();
    for pair_idx in 0u128..64 {
        let a = Uuid::from_u128(10_000 + pair_idx * 2);
        let b = Uuid::from_u128(10_001 + pair_idx * 2);
        let tick = 100 + pair_idx as u64;
        let ra = reaction_for(&walk_in, a, b, tick) as i64;
        let rb = reaction_for(&regular, b, a, tick) as i64;
        diffs.insert(ra - rb);
    }
    assert!(
        diffs.len() >= 4,
        "mutual same-tick sightings must vary across independent reaction draws, got {diffs:?}"
    );
}
