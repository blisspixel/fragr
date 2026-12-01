use crate::maps::AuthoredMap;
use crate::protocol::{
    Action, CampaignActor, EnemyKind, EnemyPhase, FigureKind, LookAt, Role, WeaponType,
};
use crate::session::GameSession;
use crate::sim::{HitCredit, PLAYER_FLOOR_Y};
use serde_json::json;
use uuid::Uuid;

fn session() -> (GameSession, Uuid) {
    fixture(false)
}

fn crawler_fixture() -> (GameSession, Uuid) {
    let doc = json!({
        "version":1,"map_id":1001,"name":"Crawler fixture","half_extent":12,
        "ground":"concrete","equipment":"discovery","solids":[],
        "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":1.5707964}],
        "landmarks":[{"id":"exit","feet":[0,0,10]}],
        "encounters":[{"id":"crawler","regions":[{"min":[-2,0,-2],"max":[2,2,2]}],
            "enemies":[{"id":"crawler_one","kind":"crawler","feet":[0,0,2],"yaw":4.712389}]}]
    });
    let map = AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
    let mut session = GameSession::with_authored_map(map);
    session.state.seed(42);
    let id = Uuid::from_u128(101);
    session.state.add_player(id, "Visitor".into(), Role::Human);
    (session, id)
}

fn fixture(cover: bool) -> (GameSession, Uuid) {
    let mut doc = json!({
        "version":1,"map_id":1000,"name":"Encounter fixture","half_extent":12,
        "ground":"concrete","equipment":"discovery","solids":[],
        "spawns":[{"id":"entry","feet":[0,0,-6],"yaw":1.5707964}],
        "landmarks":[{"id":"exit","feet":[0,0,10]}],
        "encounters":[{
            "id":"intake","regions":[{"min":[-2,0,-2],"max":[2,2,2]}],
            "enemies":[{"id":"clerk","kind":"clerk","feet":[0,0,4],"yaw":4.712389}]
        },{
            "id":"backup","after":"intake","regions":[{"min":[-2,0,-2],"max":[2,2,2]}],
            "enemies":[
                {"id":"sweeper_a","kind":"sweeper","feet":[-3,0,6],"yaw":4.712389},
                {"id":"sweeper_b","kind":"sweeper","feet":[3,0,6],"yaw":4.712389}
            ]
        }]
    });
    if cover {
        doc["solids"] = json!([{"id":"cover","min":[0.5,0,1],"max":[1.5,3,3],"surface":"enamel"}]);
    }
    let map = AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
    let mut session = GameSession::with_authored_map(map);
    session.state.seed(42);
    let id = Uuid::from_u128(100);
    session.state.add_player(id, "Visitor".into(), Role::Human);
    (session, id)
}

fn advance(session: &mut GameSession, ticks: usize) {
    for _ in 0..ticks {
        session.tick_messages(0.05);
    }
}

fn enter(session: &mut GameSession, id: Uuid) -> Uuid {
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    player.x = 0.0;
    player.z = 0.0;
    advance(session, 1);
    session
        .state
        .players
        .iter()
        .find(|p| p.is_campaign_enemy())
        .unwrap()
        .id
}

fn phase(session: &GameSession, id: Uuid) -> EnemyPhase {
    match session
        .state
        .players
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .campaign
        .unwrap()
    {
        CampaignActor::Hostile { phase, .. } => phase,
        _ => panic!("expected enemy"),
    }
}

#[test]
fn crawler_scrabble_precedes_a_single_contact_and_recovery() {
    let (mut session, id) = crawler_fixture();
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    player.x = 0.0;
    player.z = 0.0;
    let mut cues = 0;
    let mut first_leap = None;
    let mut first_hit = None;
    let mut recovery = None;
    let mut contact_results = 0;
    for _ in 0..80 {
        let messages = session.tick_messages(0.05);
        cues += messages
            .iter()
            .filter(|message| {
                matches!(
                    message,
                    crate::protocol::ServerMessage::Event(
                        crate::protocol::GameEvent::CrawlerScrabble { .. }
                    )
                )
            })
            .count();
        let crawler = session
            .state
            .players
            .iter()
            .find(|p| p.name == "crawler_one")
            .unwrap();
        let current = match crawler.campaign.unwrap() {
            CampaignActor::Hostile { phase, .. } => phase,
            _ => panic!("expected Crawler"),
        };
        if current == EnemyPhase::Leaping {
            first_leap.get_or_insert(session.state.tick);
        }
        if current == EnemyPhase::Recovery && first_leap.is_some() {
            recovery.get_or_insert(session.state.tick);
        }
        for shot in &session.state.shot_results {
            if shot.shooter == "crawler_one" && shot.hit {
                contact_results += 1;
                first_hit.get_or_insert(session.state.tick);
                assert_eq!(shot.trace.as_ref().unwrap().weapon, WeaponType::Fists);
                assert_eq!(shot.target_id, Some(id));
            }
        }
        if recovery.is_some() {
            break;
        }
    }
    assert_eq!(cues, 1);
    assert!(first_leap.is_some_and(|tick| tick > 1));
    assert!(first_hit.is_some_and(|tick| first_leap.is_some_and(|leap| tick >= leap)));
    assert_eq!(contact_results, 1, "one leap must connect at most once");
    assert!(recovery.is_some_and(|tick| tick <= first_leap.unwrap() + 16));
    assert!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .hp
            < 100
    );
}

#[test]
fn crawler_contact_respects_the_existing_spawn_shield() {
    let (mut session, id) = crawler_fixture();
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    player.x = 0.0;
    player.z = 0.0;
    session.state.spawn_shields.insert(id, 80);
    let mut leaped = false;
    let mut recovered = false;
    for _ in 0..60 {
        session.tick_messages(0.05);
        let crawler = session
            .state
            .players
            .iter()
            .find(|p| p.name == "crawler_one")
            .unwrap();
        let phase = match crawler.campaign.unwrap() {
            CampaignActor::Hostile { phase, .. } => phase,
            _ => panic!("expected Crawler"),
        };
        leaped |= phase == EnemyPhase::Leaping;
        recovered |= leaped && phase == EnemyPhase::Recovery;
        if recovered {
            break;
        }
    }
    assert!(leaped && recovered);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .hp,
        100
    );
    assert!(session
        .state
        .shot_results
        .iter()
        .all(|shot| shot.shooter != "crawler_one"));
}

fn shoot(session: &mut GameSession, shooter: Uuid, target: Uuid) {
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == shooter)
        .unwrap();
    player.inventory.grant_weapon(WeaponType::Tack);
    player.weapon = WeaponType::Tack;
    player.fire_cooldown = 0;
    session.state.set_action(
        shooter,
        Action {
            fire: true,
            look_at: Some(LookAt {
                player_id: Some(target),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    session.state.tick(0.05);
    session.state.set_action(shooter, Action::default());
}

#[test]
fn authored_enemies_activate_once_clear_in_order_and_never_respawn() {
    let (mut session, id) = session();
    advance(&mut session, 20);
    assert_eq!(session.state.players.len(), 4);
    assert_eq!(session.state.players[0].hp, 100);
    assert!(session.state.shot_results.is_empty());
    let prepared: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.is_campaign_enemy())
        .map(|p| p.id)
        .collect();
    for &enemy in &prepared {
        assert_eq!(phase(&session, enemy), EnemyPhase::Idle);
    }
    let clerk = enter(&mut session, id);
    assert_eq!(session.state.players.len(), 4);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .filter(|p| p.is_campaign_enemy())
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        prepared
    );
    assert_eq!(session.state.scores.len(), 1);
    for _ in 0..3 {
        shoot(&mut session, id, clerk);
    }
    assert_eq!(phase(&session, clerk), EnemyPhase::Dead);
    assert!(session
        .state
        .players
        .iter()
        .find(|p| p.id == clerk)
        .unwrap()
        .respawn_timer
        .is_none());
    let snapshot = session.state.snapshot();
    assert!(snapshot.players.iter().any(|p| p.id == clerk && p.hp == 0));
    assert_eq!(session.state.scores[&id], 0);
    assert!(session.state.take_events().iter().all(|event| !matches!(
        event,
        crate::protocol::GameEvent::Frag { .. } | crate::protocol::GameEvent::HostReaction { .. }
    )));
    advance(&mut session, 1);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .filter(|p| p.is_campaign_enemy() && p.hp > 0)
            .count(),
        2
    );
    // Freeze controller input so this checks lifecycle without killing the participant.
    for _ in 0..80 {
        session.state.tick(0.05);
    }
    assert!(!session.state.players.iter().any(|p| p.id == clerk));
    assert_eq!(session.state.players.len(), 3);
    assert_eq!(
        session
            .state
            .snapshot()
            .players
            .iter()
            .filter(|p| p.is_participant())
            .count(),
        1
    );
}

#[test]
fn shooting_a_dormant_group_wakes_existing_guards_without_waiting_for_its_dependency() {
    let (mut session, id) = session();
    advance(&mut session, 1);
    let guards: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.is_campaign_enemy())
        .map(|p| p.id)
        .collect();
    assert_eq!(guards.len(), 3);
    shoot(&mut session, id, guards[1]);
    assert_eq!(phase(&session, guards[1]), EnemyPhase::Hit);
    assert_eq!(phase(&session, guards[0]), EnemyPhase::Idle);
    advance(&mut session, 6);
    // Both woken guards attack, one tell at a time: the second shifts across
    // its lane until the stagger has passed.
    let telling = |session: &GameSession| {
        [guards[1], guards[2]]
            .into_iter()
            .filter(|guard| phase(session, *guard) == EnemyPhase::Windup)
            .count()
    };
    assert_eq!(telling(&session), 1);
    assert!([guards[1], guards[2]]
        .into_iter()
        .any(|guard| phase(&session, guard) == EnemyPhase::Moving));
    // Keep the participant standing through both bursts.
    if let Some(player) = session.state.players.iter_mut().find(|p| p.id == id) {
        player.hp = 1000;
    }
    let mut told = [false; 2];
    for _ in 0..40 {
        for (index, guard) in [guards[1], guards[2]].into_iter().enumerate() {
            told[index] |= phase(&session, guard) == EnemyPhase::Windup;
        }
        if told == [true, true] {
            break;
        }
        advance(&mut session, 1);
    }
    assert_eq!(told, [true, true], "the yielding guard takes its turn");
    assert_eq!(phase(&session, guards[0]), EnemyPhase::Idle);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .filter(|p| p.is_campaign_enemy())
            .map(|p| p.id)
            .collect::<Vec<_>>(),
        guards
    );
}

#[test]
fn hidden_peers_investigate_a_hit_then_dispatch_once_on_room_entry() {
    let doc = json!({
        "version":1,"map_id":1000,"name":"Hidden alarm fixture","half_extent":16,
        "ground":"concrete","equipment":"discovery",
        "solids":[{"id":"divider","min":[-1,0,-8],"max":[1,3,8],"surface":"enamel"}],
        "spawns":[{"id":"entry","feet":[-6,0,-6],"yaw":1.5707964}],
        "landmarks":[{"id":"exit","feet":[0,0,12]}],
        "encounters":[{
            "id":"prior","regions":[{"min":[-14,0,-14],"max":[-12,2,-12]}],
            "enemies":[{"id":"clerk","kind":"clerk","feet":[0,0,-10],"yaw":0}]
        },{
            "id":"room","after":"prior","regions":[{"min":[-8,0,0],"max":[-4,2,2]}],
            "enemies":[
                {"id":"sentry","kind":"sweeper","feet":[-6,0,6],"yaw":4.712389},
                {"id":"hidden","kind":"sweeper","feet":[6,0,6],"yaw":4.712389}
            ]
        }]
    });
    let map = AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
    let mut session = GameSession::with_authored_map(map);
    let id = Uuid::from_u128(100);
    session.state.add_player(id, "Visitor".into(), Role::Human);
    advance(&mut session, 1);
    let guards: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.is_campaign_enemy())
        .map(|p| p.id)
        .collect();
    assert_eq!(guards.len(), 3);
    assert!(session.state.enemy_intents().is_empty());

    // Kill the sentry outside both entry regions. The surviving peer cannot
    // see the attacker across the divider, but must investigate the hit.
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == guards[1])
        .unwrap()
        .hp = 10; // one Pistol round even on a plate
    shoot(&mut session, id, guards[1]);
    assert_eq!(phase(&session, guards[1]), EnemyPhase::Dead);
    let investigation = session
        .state
        .enemy_intents()
        .into_iter()
        .find(|(enemy, _)| *enemy == guards[2])
        .unwrap()
        .1;
    assert_eq!(investigation.goal.unwrap().feet, [-6.0, 0.0, 6.0]);
    assert_eq!(phase(&session, guards[2]), EnemyPhase::Moving);
    assert_eq!(phase(&session, guards[0]), EnemyPhase::Idle);

    // The entry alarm dispatches this already active group even though its
    // ordinary dependency is incomplete. It must not track an unseen player.
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    player.x = -6.0;
    player.z = 1.0;
    session.state.update_encounters();
    let dispatched = session
        .state
        .enemy_intents()
        .into_iter()
        .find(|(enemy, _)| *enemy == guards[2])
        .unwrap()
        .1;
    assert_eq!(dispatched.goal.unwrap().feet, [-6.0, 0.0, 1.0]);
    session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap()
        .x = -7.0;
    session.state.update_encounters();
    let repeated = session
        .state
        .enemy_intents()
        .into_iter()
        .find(|(enemy, _)| *enemy == guards[2])
        .unwrap()
        .1;
    assert_eq!(repeated.goal.unwrap().feet, [-6.0, 0.0, 1.0]);
    assert_eq!(session.state.players.len(), 4);
    assert_eq!(phase(&session, guards[0]), EnemyPhase::Idle);
    assert!(session
        .state
        .shot_results
        .iter()
        .all(|shot| shot.shooter_id == id));
}

#[test]
fn clerk_windup_is_visible_and_aim_commits_before_a_dodge() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    advance(&mut session, 1);
    assert_eq!(phase(&session, clerk), EnemyPhase::Windup);
    advance(&mut session, 11);
    assert_eq!(session.state.players[0].hp, 100);
    assert!(session.state.shot_results.is_empty());
    session.state.players[0].x = 2.0;
    advance(&mut session, 1);
    assert!(session
        .state
        .shot_results
        .iter()
        .any(|shot| shot.shooter_id == clerk));
    assert_eq!(
        session.state.players[0].hp, 100,
        "windup must leave a real evasion opportunity"
    );
    advance(&mut session, 1);
    assert_eq!(phase(&session, clerk), EnemyPhase::Recovery);
}

#[test]
fn stationary_participant_is_damaged_by_the_same_authoritative_ray() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    advance(&mut session, 13);
    let shot = session
        .state
        .shot_results
        .iter()
        .find(|shot| shot.shooter_id == clerk)
        .unwrap();
    assert_eq!(shot.target_id, Some(id));
    assert_eq!(shot.damage, 20);
    assert_eq!(session.state.players[0].hp, 80);
    assert_eq!(shot.trace.as_ref().unwrap().weapon, WeaponType::Tack);
}

#[test]
fn a_lethal_trade_retains_the_dead_guards_resolved_shot() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    advance(&mut session, 12);
    for player in &mut session.state.players {
        player.hp = 20;
    }
    let participant = &mut session.state.players[0];
    participant.inventory.grant_weapon(WeaponType::Tack);
    participant.weapon = WeaponType::Tack;
    session.state.set_action(
        id,
        Action {
            fire: true,
            look_at: Some(LookAt {
                player_id: Some(clerk),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    advance(&mut session, 1);
    assert_eq!(session.state.shot_results.len(), 2);
    assert!(session.state.shot_results.iter().all(|shot| shot.killed));
    assert!(session
        .state
        .shot_results
        .iter()
        .any(|shot| shot.shooter_id == clerk && shot.target_id == Some(id)));
    assert_eq!(phase(&session, clerk), EnemyPhase::Dead);
    assert!(session.state.players[0].respawn_timer.is_some());
}

#[test]
fn participant_control_roles_are_allies_and_intercept_friendly_fire() {
    let (mut session, human) = session();
    let clerk = enter(&mut session, human);
    let agent = Uuid::from_u128(101);
    session
        .state
        .add_player(agent, "Partner".into(), Role::Agent);
    let ally = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == agent)
        .unwrap();
    ally.x = 0.0;
    ally.z = 2.0;
    shoot(&mut session, human, clerk);
    let shot = &session.state.shot_results[0];
    assert_eq!(shot.target_id, Some(agent));
    assert_eq!(shot.damage, 0);
    assert!(!shot.killed);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == agent)
            .unwrap()
            .hp,
        100
    );
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == clerk)
            .unwrap()
            .hp,
        60
    );
    let snapshot = session.state.snapshot();
    let me = snapshot.players.iter().find(|p| p.id == human).unwrap();
    assert!(me.is_hostile_to(snapshot.players.iter().find(|p| p.id == clerk).unwrap()));
    assert!(!me.is_hostile_to(snapshot.players.iter().find(|p| p.id == agent).unwrap()));
}

#[test]
fn damage_interrupts_an_attack_and_dead_enemies_cannot_move_or_fire() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    advance(&mut session, 10);
    shoot(&mut session, id, clerk);
    assert_eq!(phase(&session, clerk), EnemyPhase::Hit);
    advance(&mut session, 6);
    assert_eq!(session.state.players[0].hp, 100);
    assert_eq!(phase(&session, clerk), EnemyPhase::Windup);
    for _ in 0..2 {
        shoot(&mut session, id, clerk);
    }
    let enemy = session
        .state
        .players
        .iter()
        .find(|p| p.id == clerk)
        .unwrap();
    let feet = (enemy.x, enemy.y, enemy.z);
    session.state.set_action(
        clerk,
        Action {
            fire: true,
            forward: true,
            ..Default::default()
        },
    );
    session.state.tick(0.05);
    let enemy = session
        .state
        .players
        .iter()
        .find(|p| p.id == clerk)
        .unwrap();
    assert_eq!((enemy.x, enemy.y, enemy.z), feet);
    assert!(!session
        .state
        .shot_results
        .iter()
        .any(|shot| shot.shooter_id == clerk));
    shoot(&mut session, id, clerk);
    assert!(session
        .state
        .shot_results
        .iter()
        .all(|shot| shot.target_id != Some(clerk)));
}

#[test]
fn live_and_dead_enemies_cannot_consume_participant_supplies() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    session.state.pickups.push(crate::sim::ArenaPickup {
        claim: crate::protocol::SupplyClaim::Contested,
        id: "health".into(),
        kind: crate::sim::PickupKind::Health,
        amount: 25,
        x: 0.0,
        y: 0.1,
        z: 4.0,
        floor: 0.0,
        available: true,
        respawn_timer: None,
        secret: false,
    });
    session.state.tick(0.05);
    assert!(session.state.pickups[0].available);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == clerk)
            .unwrap()
            .hp,
        60
    );
    for _ in 0..3 {
        shoot(&mut session, id, clerk);
    }
    session.state.tick(0.05);
    assert!(session.state.pickups[0].available);
    session.state.players[0].hp = 50;
    session.state.set_action(
        id,
        Action {
            forward: true,
            yaw: Some(std::f32::consts::FRAC_PI_2),
            ..Default::default()
        },
    );
    for _ in 0..10 {
        session.state.tick(0.05);
    }
    assert!(!session.state.pickups[0].available);
    assert_eq!(session.state.players[0].hp, 75);
}

#[test]
fn last_departure_and_party_wipe_reset_once_and_allow_retry() {
    let (mut session, id) = session();
    let first = enter(&mut session, id);
    session.state.players[0].hp = 0;
    session.state.players[0].respawn_timer = Some(5);
    advance(&mut session, 1);
    assert_eq!(session.state.players.len(), 1);
    advance(&mut session, 4);
    assert_eq!(session.state.players[0].hp, 100);
    assert_eq!(session.state.players[0].weapon, WeaponType::Fists);
    assert_eq!(session.state.players[0].y, PLAYER_FLOOR_Y);
    let second = enter(&mut session, id);
    assert_ne!(first, second);
    session.state.remove_player(id);
    assert!(session.state.players.is_empty());
    session.state.add_player(id, "Return".into(), Role::Agent);
    let third = enter(&mut session, id);
    assert_ne!(second, third);
    assert!(matches!(
        session.state.players[1].campaign,
        Some(CampaignActor::Hostile {
            kind: EnemyKind::Clerk,
            ..
        })
    ));
}

#[test]
fn losing_sight_cancels_the_attack_instead_of_snapping_to_an_ally() {
    let (mut session, id) = fixture(true);
    let clerk = enter(&mut session, id);
    let other = Uuid::from_u128(102);
    session
        .state
        .add_player(other, "Second visitor".into(), Role::Agent);
    let second = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == other)
        .unwrap();
    second.x = -4.0;
    second.z = 0.0;
    advance(&mut session, 12);
    assert_eq!(phase(&session, clerk), EnemyPhase::Windup);
    session.state.players[0].x = 3.0;
    advance(&mut session, 1);
    assert_eq!(phase(&session, clerk), EnemyPhase::Recovery);
    assert!(session.state.shot_results.is_empty());
    advance(&mut session, 12);
    assert_eq!(phase(&session, clerk), EnemyPhase::Windup);
    assert!(
        session.state.shot_results.is_empty(),
        "the replacement target receives a fresh tell"
    );
}

#[test]
fn sweeper_bursts_are_spaced_and_recovery_is_an_actual_opening() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    for _ in 0..3 {
        shoot(&mut session, id, clerk);
    }
    session.state.players[0].hp = 1000;
    advance(&mut session, 1);
    let sweepers: Vec<_> = session
        .state
        .players
        .iter()
        .filter(|p| p.is_campaign_enemy() && p.hp > 0)
        .map(|p| p.id)
        .collect();
    let started = session.state.tick;
    let mut shots = Vec::new();
    for _ in 0..50 {
        advance(&mut session, 1);
        for shot in &session.state.shot_results {
            if sweepers.contains(&shot.shooter_id) {
                shots.push((shot.shooter_id, session.state.tick));
            }
        }
    }
    // Attack pacing staggers the two tells: the first sweeper fires after
    // its full tell, the second only after the stagger has passed.
    let mut firsts = Vec::new();
    for id in sweepers {
        let ticks: Vec<_> = shots.iter().filter(|s| s.0 == id).map(|s| s.1).collect();
        assert_eq!(ticks.len(), 3, "one burst, then recovery and a new tell");
        firsts.push(ticks[0] - started);
        assert_eq!(
            ticks[1] - ticks[0],
            u64::from(WeaponType::Flechette.cooldown_ticks())
        );
        assert_eq!(
            ticks[2] - ticks[1],
            u64::from(WeaponType::Flechette.cooldown_ticks())
        );
    }
    firsts.sort_unstable();
    assert_eq!(firsts[0], 15);
    assert!(
        firsts[1] >= firsts[0] + crate::encounters::enemy::ATTACK_STAGGER_TICKS,
        "{firsts:?}"
    );
}

#[test]
fn guards_spend_finite_bullets_without_reloading_and_use_melee_when_empty() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    let guard = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == clerk)
        .unwrap();
    let loadout = guard
        .inventory
        .state(clerk, guard.weapon, session.state.tick)
        .unwrap();
    assert_eq!(
        loadout.shots(WeaponType::Tack),
        Some(WeaponType::Tack.pickup_rounds()),
        "a Clerk carries one Tack pickup's worth of bullets"
    );
    // One bullet short of empty: the guard keeps its Tack and has no reload pause.
    for _ in 1..WeaponType::Tack.pickup_rounds() {
        assert!(guard.inventory.try_fire(guard.weapon));
    }
    advance(&mut session, 1);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == clerk)
            .unwrap()
            .weapon,
        WeaponType::Tack
    );
    let guard = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == clerk)
        .unwrap();
    assert!(guard.inventory.try_fire(guard.weapon));
    advance(&mut session, 1);
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == clerk)
            .unwrap()
            .weapon,
        WeaponType::Fists
    );
    let before = session
        .state
        .players
        .iter()
        .find(|p| p.id == clerk)
        .unwrap()
        .z;
    advance(&mut session, 15);
    let after = session
        .state
        .players
        .iter()
        .find(|p| p.id == clerk)
        .unwrap()
        .z;
    assert!(
        after < before,
        "an exhausted guard closes to melee through normal movement"
    );
}

#[test]
fn a_hit_on_an_empty_guard_does_not_leave_an_expired_pain_pose() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    let guard = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == clerk)
        .unwrap();
    while guard.inventory.try_fire(guard.weapon) {}
    advance(&mut session, 1);
    shoot(&mut session, id, clerk);
    assert_eq!(phase(&session, clerk), EnemyPhase::Hit);
    advance(&mut session, 6);
    // The pain pose expires on time. An empty guard has no reload to wait
    // out, so it goes straight back to closing for melee.
    assert!(matches!(
        phase(&session, clerk),
        EnemyPhase::Moving | EnemyPhase::Recovery
    ));
    assert!(session.state.shot_results.is_empty());
    advance(&mut session, 20);
    assert!(matches!(
        phase(&session, clerk),
        EnemyPhase::Moving | EnemyPhase::Windup | EnemyPhase::Firing | EnemyPhase::Recovery
    ));
}

#[test]
fn one_fallen_participant_and_a_late_arrival_do_not_restart_active_groups() {
    let (mut session, id) = session();
    let clerk = enter(&mut session, id);
    let other = Uuid::from_u128(103);
    session
        .state
        .add_player(other, "Late visitor".into(), Role::Agent);
    session.state.players[0].hp = 0;
    session.state.players[0].respawn_timer = Some(60);
    advance(&mut session, 1);
    assert!(session.state.players.iter().any(|p| p.id == clerk));
    session.state.remove_player(id);
    assert!(session.state.players.iter().any(|p| p.id == clerk));
    session.state.remove_player(other);
    assert!(session.state.players.is_empty());
}

#[test]
fn alarm_arrival_routes_around_cover_using_the_shared_movement_controller() {
    let (mut session, id) = fixture(true);
    session.state.players[0].x = 2.0;
    session.state.players[0].z = -2.0;
    advance(&mut session, 1);
    let guard = session
        .state
        .players
        .iter()
        .find(|p| p.is_campaign_enemy())
        .unwrap()
        .id;
    let mut moving = false;
    let mut acquired = false;
    for _ in 0..120 {
        advance(&mut session, 1);
        let body = session
            .state
            .players
            .iter()
            .find(|p| p.id == guard)
            .unwrap();
        let floor = body.y - PLAYER_FLOOR_Y;
        assert!(!session
            .state
            .map
            .arena()
            .blocked_body_at(body.x, body.z, floor, floor));
        moving |= phase(&session, guard) == EnemyPhase::Moving;
        if phase(&session, guard) == EnemyPhase::Windup {
            acquired = true;
            break;
        }
    }
    assert!(
        moving && acquired,
        "alarm arrival must navigate to a real sightline"
    );
    assert_eq!(
        session
            .state
            .players
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .hp,
        100
    );
}

fn infight_map(enemies: serde_json::Value, solids: serde_json::Value) -> (GameSession, Uuid) {
    let doc = json!({
        "version": 1,
        "map_id": 1002,
        "name": "Infight fixture",
        "half_extent": 24,
        "ground": "concrete",
        "equipment": "discovery",
        "solids": solids,
        "spawns": [{"id": "entry", "feet": [0, 0, -6], "yaw": 1.5707964}],
        "landmarks": [{"id": "exit", "feet": [0, 0, 10]}],
        "encounters": [{
            "id": "lane",
            "regions": [{"min": [-6, 0, -6], "max": [6, 2, 2]}],
            "enemies": enemies
        }]
    });
    let map = AuthoredMap::read(serde_json::to_vec(&doc).unwrap().as_slice()).unwrap();
    let mut session = GameSession::with_authored_map(map);
    session.state.seed(42);
    let id = Uuid::from_u128(100);
    session.state.add_player(id, "Visitor".into(), Role::Human);
    (session, id)
}

fn named(session: &GameSession, name: &str) -> Uuid {
    session
        .state
        .players
        .iter()
        .find(|p| p.name == name)
        .unwrap()
        .id
}

fn body_hp(session: &GameSession, id: Uuid) -> i32 {
    session
        .state
        .players
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .hp
}

fn place_body(session: &mut GameSession, id: Uuid, x: f32, z: f32) {
    let player = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    player.x = x;
    player.z = z;
}

/// A token wait steps a clerk off the line before its tell. Put living bodies
/// back before the tick so the committed aim and the pellet stay on the lane.
/// The tell itself is planted, so the shot leaves from this place.
fn pin_lane(session: &mut GameSession, spots: &[(Uuid, f32, f32)]) {
    for &(id, x, z) in spots {
        let Some(body) = session.state.players.iter_mut().find(|p| p.id == id) else {
            continue;
        };
        if body.hp <= 0 {
            continue;
        }
        body.x = x;
        body.z = z;
        body.vx = 0.0;
        body.vz = 0.0;
    }
}

fn clerk_lane(front: [f32; 3], rear: [f32; 3], solids: serde_json::Value) -> (GameSession, Uuid) {
    infight_map(
        json!([
            {"id": "front", "kind": "clerk", "feet": front, "yaw": 4.712389},
            {"id": "rear", "kind": "clerk", "feet": rear, "yaw": 4.712389}
        ]),
        solids,
    )
}

/// The rear Clerk's pellet, aimed through the front Clerk at the player,
/// drops the front Clerk. That Clerk fires back, and a player who has
/// stepped behind the screen takes no further hurt while they finish it.
#[test]
fn a_rear_clerk_pellet_hurts_the_front_clerk_and_the_player_is_left_alone() {
    let screen = json!([{
        "id": "screen",
        "min": [-2.0, 0.0, -3.0],
        "max": [2.0, 3.0, -2.0],
        "surface": "enamel"
    }]);
    let (mut session, player) = clerk_lane([0.0, 0.0, 3.0], [0.0, 0.0, 6.0], screen);
    enter(&mut session, player);
    let front = named(&session, "front");
    let rear = named(&session, "rear");
    let mut hurt = false;
    let mut held = 0;
    let mut answered = false;
    let mut player_z = 0.0;
    for _ in 0..90 {
        pin_lane(
            &mut session,
            &[(front, 0.0, 3.0), (rear, 0.0, 6.0), (player, 0.0, player_z)],
        );
        advance(&mut session, 1);
        if !hurt {
            let struck = session.state.shot_results.iter().any(|shot| {
                shot.shooter_id == rear && shot.target_id == Some(front) && shot.damage > 0
            });
            if struck {
                assert!(body_hp(&session, front) < 60);
                player_z = -8.0;
                place_body(&mut session, player, 0.0, player_z);
                held = body_hp(&session, player);
                hurt = true;
            }
            continue;
        }
        assert_eq!(body_hp(&session, player), held);
        if let Some(shot) = session
            .state
            .shot_results
            .iter()
            .find(|shot| shot.shooter_id == front)
        {
            assert_eq!(shot.target_id, Some(rear));
            assert!(shot.damage > 0);
            answered = true;
            break;
        }
    }
    assert!(hurt, "the rear pellet must meet the front clerk");
    assert!(answered, "the front clerk must fire on the rear clerk");
}

/// A grenade between two Clerks is an untyped blast, and it still starts the
/// same short fight. The rear Clerk stays outside the radius, so the front
/// Clerk has a living shooter to answer.
#[test]
fn a_clerk_blast_hurts_the_other_clerk_and_that_clerk_fires_back() {
    let (mut session, player) = clerk_lane([0.0, 0.0, 3.0], [0.0, 0.0, 6.0], json!([]));
    enter(&mut session, player);
    let front = named(&session, "front");
    let rear = named(&session, "rear");
    let player_hp = body_hp(&session, player);
    session.state.test_blast(rear, [0.0, 0.9, 3.2], 1.5, 40.0);
    let front_after = body_hp(&session, front);
    assert!(
        (1..60).contains(&front_after),
        "front hp after the blast is {front_after}"
    );
    assert_eq!(body_hp(&session, rear), 60);
    assert_eq!(body_hp(&session, player), player_hp);
    // The rear Clerk was aiming through the front Clerk at the player. Step
    // the player aside so that lane does not finish the wounded Clerk before
    // the grudge can answer.
    place_body(&mut session, player, 8.0, 0.0);
    let mut answered = false;
    for _ in 0..90 {
        pin_lane(
            &mut session,
            &[(front, 0.0, 3.0), (rear, 0.0, 6.0), (player, 8.0, 0.0)],
        );
        advance(&mut session, 1);
        assert!(
            body_hp(&session, front) > 0,
            "the wounded clerk must live to answer"
        );
        if session
            .state
            .shot_results
            .iter()
            .any(|shot| shot.shooter_id == front && shot.target_id == Some(rear) && shot.damage > 0)
        {
            answered = true;
            break;
        }
    }
    assert!(
        answered,
        "the hurt clerk must fire on the clerk who blasted it"
    );
}

#[test]
fn the_front_clerk_returns_to_a_visible_player_when_the_shooter_dies() {
    let (mut session, player) = clerk_lane([0.0, 0.0, 3.0], [0.0, 0.0, 6.0], json!([]));
    enter(&mut session, player);
    let front = named(&session, "front");
    let rear = named(&session, "rear");
    let mut hurt = false;
    for _ in 0..60 {
        pin_lane(
            &mut session,
            &[(front, 0.0, 3.0), (rear, 0.0, 6.0), (player, 0.0, 0.0)],
        );
        advance(&mut session, 1);
        if session
            .state
            .shot_results
            .iter()
            .any(|shot| shot.shooter_id == rear && shot.target_id == Some(front) && shot.damage > 0)
        {
            hurt = true;
            break;
        }
    }
    assert!(hurt, "the rear pellet must meet the front clerk");
    place_body(&mut session, rear, 30.0, 6.0);
    let rear_body = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == rear)
        .unwrap();
    rear_body.hp = 0;
    let mut returned = false;
    for _ in 0..50 {
        pin_lane(&mut session, &[(front, 0.0, 3.0), (player, 0.0, 0.0)]);
        advance(&mut session, 1);
        if session.state.shot_results.iter().any(|shot| {
            shot.shooter_id == front && shot.target_id == Some(player) && shot.damage > 0
        }) {
            returned = true;
            break;
        }
    }
    assert!(
        returned,
        "a visible player is the target again once the shooter is down"
    );
}

#[test]
fn a_miss_and_a_turret_do_not_start_the_fight() {
    let (mut session, player) = clerk_lane([4.0, 0.0, 3.0], [0.0, 0.0, 6.0], json!([]));
    enter(&mut session, player);
    let front = named(&session, "front");
    let rear = named(&session, "rear");
    let mut rear_fired = false;
    for _ in 0..40 {
        advance(&mut session, 1);
        if session
            .state
            .shot_results
            .iter()
            .any(|shot| shot.shooter_id == rear && shot.damage > 0)
        {
            rear_fired = true;
            break;
        }
    }
    assert!(rear_fired, "the rear clerk must fire");
    assert_eq!(body_hp(&session, front), 60);
    for _ in 0..30 {
        advance(&mut session, 1);
        assert!(session
            .state
            .shot_results
            .iter()
            .all(|shot| { shot.target_id != Some(front) || shot.shooter_id == player }));
        assert!(session
            .state
            .shot_results
            .iter()
            .filter(|shot| shot.shooter_id == front)
            .all(|shot| shot.target_id == Some(player)));
    }

    let (mut session, player) = infight_map(
        json!([
            {"id": "front", "kind": "clerk", "feet": [0.0, 0.0, 3.0], "yaw": 4.712389},
            {"id": "side", "kind": "clerk", "feet": [4.0, 0.0, 3.0], "yaw": 4.712389},
            {"id": "gun", "kind": "turret", "feet": [0.0, 0.0, 6.0], "yaw": 4.712389}
        ]),
        json!([]),
    );
    enter(&mut session, player);
    let front = named(&session, "front");
    let side = named(&session, "side");
    let gun = named(&session, "gun");
    let mut turret_fired = false;
    for _ in 0..50 {
        pin_lane(
            &mut session,
            &[(front, 0.0, 3.0), (gun, 0.0, 6.0), (player, 0.0, 0.0)],
        );
        advance(&mut session, 1);
        if let Some(shot) = session
            .state
            .shot_results
            .iter()
            .find(|shot| shot.shooter_id == gun)
        {
            assert_eq!(shot.target_id, Some(front));
            assert_eq!(shot.damage, 0);
            turret_fired = true;
            break;
        }
    }
    assert!(turret_fired, "the turret must fire through the front clerk");
    assert_eq!(body_hp(&session, front), 60);
    for _ in 0..20 {
        pin_lane(
            &mut session,
            &[(front, 0.0, 3.0), (gun, 0.0, 6.0), (player, 0.0, 0.0)],
        );
        advance(&mut session, 1);
        assert!(session.state.shot_results.iter().all(|shot| {
            shot.target_id != Some(gun)
                && (shot.shooter_id != side || shot.target_id == Some(player))
        }));
    }
}

#[test]
fn a_figure_a_companion_and_a_body_at_work_stay_immune() {
    let (mut session, player) = clerk_lane([0.0, 0.0, 3.0], [0.0, 0.0, 6.0], json!([]));
    enter(&mut session, player);
    let front = named(&session, "front");
    let rear = named(&session, "rear");
    let rear_at = session
        .state
        .players
        .iter()
        .position(|p| p.id == rear)
        .unwrap();
    let front_at = session
        .state
        .players
        .iter()
        .position(|p| p.id == front)
        .unwrap();
    let CampaignActor::Hostile {
        kind,
        seated,
        mast_broken,
        control,
        ..
    } = session.state.players[front_at].campaign.unwrap()
    else {
        panic!("front clerk");
    };
    session.state.players[front_at].campaign = Some(CampaignActor::Hostile {
        kind,
        phase: EnemyPhase::Working,
        phase_started: 0,
        phase_ends: 0,
        seated,
        mast_broken,
        control,
    });
    let untouched = body_hp(&session, front);
    session.state.resolve_fighter_hit_for(
        rear_at,
        front_at,
        20,
        None,
        false,
        HitCredit::Gun(Some(WeaponType::Tack)),
    );
    assert_eq!(body_hp(&session, front), untouched);

    session.state.players[front_at].campaign = Some(CampaignActor::Figure {
        kind: FigureKind::Voss,
    });
    session.state.resolve_fighter_hit_for(
        rear_at,
        front_at,
        20,
        None,
        false,
        HitCredit::Gun(Some(WeaponType::Tack)),
    );
    assert_eq!(body_hp(&session, front), untouched);

    let companion = session
        .state
        .spawn_campaign_companion([0.0, 0.0, 1.5], false)
        .unwrap();
    let companion_at = session
        .state
        .players
        .iter()
        .position(|p| p.id == companion)
        .unwrap();
    let companion_hp = body_hp(&session, companion);
    session.state.resolve_fighter_hit_for(
        rear_at,
        companion_at,
        20,
        None,
        false,
        HitCredit::Gun(Some(WeaponType::Tack)),
    );
    assert_eq!(body_hp(&session, companion), companion_hp);
}
