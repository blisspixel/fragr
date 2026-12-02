//! Isolate checkpoint custody from the outcome of an entire simulated firefight.
use super::*;
use localexception_server::protocol::{GameEvent, MissionObjectiveAction, Region3};

struct Evidence {
    id: Uuid,
    market: market::Recorder,
    teaching: teaching::Recorder,
}

impl Evidence {
    fn observe(&mut self, session: &GameSession) {
        let state = session.state.mission_state().unwrap();
        let snapshot = session.state.snapshot();
        self.market
            .observe(snapshot.tick, &state, market_status(session, self.id));
        let player = session.state.players.iter().find(|p| p.id == self.id);
        self.teaching.observe(
            &snapshot,
            &state,
            session.state.map.arena(),
            player.map(|p| p.vy),
            &session.state.map_info(),
        );
    }

    fn tick(&mut self, session: &mut GameSession) -> Vec<ServerMessage> {
        let messages = session.tick_messages(DT);
        self.observe(session);
        messages
    }
}

fn place(session: &mut GameSession, id: Uuid, feet: [f32; 3]) {
    let p = session
        .state
        .players
        .iter_mut()
        .find(|p| p.id == id)
        .unwrap();
    [p.x, p.y, p.z] = [feet[0], feet[1] + PLAYER_FLOOR_Y, feet[2]];
    p.vy = 0.0;
}

#[derive(Deserialize)]
struct MapAlarms {
    encounters: Vec<Encounter>,
}

#[derive(Deserialize)]
struct Encounter {
    id: String,
    regions: Vec<Region3>,
}

impl MapAlarms {
    fn entry(&self, name: &str) -> [f32; 3] {
        let region = &self
            .encounters
            .iter()
            .find(|e| e.id == name)
            .unwrap()
            .regions[0];
        [
            (region.min[0] + region.max[0]) * 0.5,
            region.min[1],
            (region.min[2] + region.max[2]) * 0.5,
        ]
    }
}

/// Fixture the intervening enemies and arrival positions. Only the server
/// advances the objectives, opens the hatch and decides when to save.
fn stage_hatch_checkpoint(session: &mut GameSession, evidence: &mut Evidence) {
    let id = evidence.id;
    let geometry = session.state.map.m19_geometry().unwrap();
    let mut state = session.state.mission_state().unwrap();
    assert_eq!(state.m19.as_ref().unwrap().completed.len(), 2);
    session.state.set_action(id, Action::default());
    let alarms: MapAlarms = serde_json::from_slice(include_bytes!(
        "../../../../server/maps/m19-planned-works.json"
    ))
    .unwrap();
    for arrival in &geometry.objectives[2..] {
        let MissionObjectiveAction::Arrival { feet, .. } = arrival.action else {
            panic!("expected arrival")
        };
        let alarm = match arrival.id.as_str() {
            "concourse_crossing" => Some("crossing_guard"),
            "tram_street" => Some("street_paver"),
            "market_strips" => Some("market_strip_crew"),
            "roof_loop" => Some("roof_watch"),
            "tram_trench" => Some("trench_works"),
            _ => None,
        };
        if let Some(name) = alarm {
            place(session, id, alarms.entry(name));
            evidence.tick(session);
        }
        place(session, id, feet);
        for _ in 0..8 {
            for body in &mut session.state.players {
                if body.is_campaign_enemy() {
                    body.hp = 0;
                }
            }
            evidence.tick(session);
            state = session.state.mission_state().unwrap();
            if state.m19.as_ref().unwrap().completed.contains(&arrival.id) {
                break;
            }
        }
        assert!(
            state.m19.as_ref().unwrap().completed.contains(&arrival.id),
            "missing {}",
            arrival.id
        );
    }
    assert!(state.m19.as_ref().unwrap().gate_open);
    place(session, id, geometry.departure.approach);
    // The checkpoint is announced only after the open hatch is safe.
    let saved = (0..1_300).any(|_| {
        evidence.tick(session).iter().any(|message| {
            matches!(
                message,
                ServerMessage::Event(GameEvent::Checkpoint { resumed: false, .. })
            )
        })
    });
    assert!(saved, "no checkpoint at the open waterworks");
}

#[test]
fn waterworks_accepts_the_earned_gallery_across_real_checkpoint_restores() {
    let mission = MissionId::PlannedWorks;
    let mut session =
        GameSession::with_authored_map(AuthoredSource::Mission(mission).load().unwrap());
    session.state.use_replay_ids();
    session.state.seed(42);
    let difficulty = CampaignDifficulty::Assisted;
    session.state.set_campaign_difficulty(difficulty).unwrap();
    session.state.enable_campaign_run().unwrap();
    let id = admit(&mut session, mission, 1);
    let mut evidence = Evidence {
        id,
        teaching: teaching::Recorder::new(
            id,
            42,
            PROFILES[0],
            difficulty,
            Recording::None,
            teaching::Stage::Departure,
        ),
        market: market::Recorder::new(teaching::Stage::Departure),
    };
    // The survey controller borrows the pack and flies onto the gallery normally.
    drive(
        &mut session,
        id,
        Leg {
            scenario: Scenario::M19Departure,
            seed: 42,
            profile: PROFILES[0],
            difficulty,
            max_ticks: 260,
            recording: Recording::None,
            stop_at_pending: false,
        },
        |action| action,
        |s| {
            evidence.observe(s);
            Ok(())
        },
    )
    .unwrap();
    stage_hatch_checkpoint(&mut session, &mut evidence);
    for attempt in 1..=2 {
        let body = session
            .state
            .players
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        body.hp = 0;
        body.respawn_timer = Some(1);
        evidence.tick(&mut session);
        let run = session.state.mission_state().unwrap().run.unwrap();
        assert_eq!(run.status, CampaignRunStatus::Continue);
        assert!(session.state.continue_mission(
            id,
            MissionContinue {
                id: mission,
                attempt,
                run_id: run.id
            }
        ));
        evidence.observe(&session);
        let state = session.state.mission_state().unwrap();
        assert_eq!(state.attempt, attempt + 1);
        assert!(state.m19.unwrap().gate_open);
    }
    let aim = session
        .state
        .map
        .m19_geometry()
        .unwrap()
        .departure
        .point(
            session.state.map.presentation_ref().unwrap(),
            &session.state.map.arena().solids,
        )
        .unwrap();
    let mut action = Action {
        look_at: Some(LookAt {
            x: Some(aim[0]),
            y: Some(aim[1]),
            z: Some(aim[2]),
            player_id: None,
        }),
        ..Default::default()
    };
    session.state.set_action(id, action.clone());
    evidence.tick(&mut session);
    let state = session.state.mission_state().unwrap();
    assert!(evidence
        .market
        .observe_use(session.state.tick, &state, market_status(&session, id)));
    action.interact = true;
    session.state.set_action(id, action);
    evidence.tick(&mut session);
    let state = session.state.mission_state().unwrap();
    assert_eq!(state.phase, MissionPhase::Departed);
    assert_eq!(state.run.unwrap().status, CampaignRunStatus::Complete);
    let market = evidence.market.finish();
    let (mut teaching, _) = evidence.teaching.finish();
    assert_eq!(
        market
            .attempts
            .iter()
            .map(|a| a.outcome)
            .collect::<Vec<_>>(),
        [
            market::Outcome::Death,
            market::Outcome::Death,
            market::Outcome::Complete
        ]
    );
    assert_eq!(
        teaching
            .flights
            .iter()
            .filter(|flight| flight.gallery_landing)
            .map(|flight| flight.attempt)
            .collect::<Vec<_>>(),
        [1]
    );
    assert!(market.earned_departure(state.attempt, &teaching));
    teaching
        .objectives
        .retain(|receipt| receipt.attempt != 2 || receipt.objective != "broken_stair");
    assert!(
        !market.earned_departure(state.attempt, &teaching),
        "missing intermediate restore must break the gallery chain"
    );
}
