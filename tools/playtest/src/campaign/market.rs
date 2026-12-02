//! Observer-only market boundaries. Entry means the public market objective
//! began, not that its actors spawned or first took damage. Challenge flags
//! are monotone over an attempt; only their first observed transition after
//! this boundary has stage timing, and even that does not identify an owner.
use super::teaching::Stage;
use localexception_server::protocol::{
    CampaignRunStatus, InteractionKind, LoadoutState, MissionPhase, MissionState,
};
use serde::{Deserialize, Serialize};

pub(super) mod stage;
#[cfg(test)]
mod tests;

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Metrics {
    pub attempts: Vec<Attempt>,
}

impl Metrics {
    pub(super) fn earned_departure(
        &self,
        final_attempt: u32,
        teaching: &super::teaching::Metrics,
    ) -> bool {
        let Some(last) = self.attempts.last() else {
            return false;
        };
        if last.attempt != final_attempt
            || last.outcome != Outcome::Complete
            || !last.earned_departure()
        {
            return false;
        }
        // Each retry is an ordinary Continue. Carry a previously proven flight
        // only across an entry which already reports the gallery as completed.
        let mut earned_gallery = false;
        for (index, attempt) in self.attempts.iter().enumerate() {
            if attempt.attempt as usize != index + 1 {
                return false;
            }
            let restored_gallery = attempt.receipts.first().is_some_and(|entry| {
                entry.event == Event::Entry
                    && teaching.objectives.iter().any(|r| {
                        r.attempt == attempt.attempt
                            && r.objective == "broken_stair"
                            && r.tick == entry.tick
                    })
            });
            earned_gallery = (earned_gallery && restored_gallery)
                || teaching
                    .flights
                    .iter()
                    .any(|flight| flight.attempt == attempt.attempt && flight.gallery_landing);
        }
        earned_gallery
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attempt {
    pub attempt: u32,
    pub entered_market: bool,
    pub outcome: Outcome,
    pub receipts: Vec<Receipt>,
    pub interruption: Attribution,
    pub strip_damage: Attribution,
    /// Per-action market facts after public market entry. Absent before entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<stage::Facts>,
    /// Per-action facts on the continuation after market completion, only
    /// when the survey runs through the water tanks. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<stage::Facts>,
    /// Per-action facts after the water tanks, only when the survey runs
    /// through the roof loop. Absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roof: Option<stage::Facts>,
    /// Per-action facts from the roof completion tick to the trench arrival.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trench: Option<stage::Facts>,
    /// Actions after the waterworks gate opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departure: Option<stage::Facts>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    InProgress,
    Complete,
    Death,
    Exhausted,
    Timeout,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Attribution {
    /// No stage-attributable transition. This is not evidence of no hit.
    Unknown,
    /// A public flag first changed after market entry. Timing only, not a
    /// particular Paver, exclusive cause, or number of events.
    FirstObservedDuringMarket,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Entry,
    MarketEntry,
    MarketComplete,
    /// The next authored objective, `water_tanks`, completed with the body alive.
    TanksComplete,
    /// The next authored objective, `roof_loop`, completed with the body alive.
    RoofComplete,
    /// Arrival at the trench mouth opens the waterworks gate.
    TrenchComplete,
    WaterworksBoarded,
    WaterworksUse,
    PartyDeparted,
    Death,
    Exhausted,
    Timeout,
}

impl Event {
    pub(super) fn after(stage: Stage) -> Self {
        match stage {
            Stage::Teaching => Self::MarketEntry,
            Stage::Market => Self::MarketComplete,
            Stage::Tanks => Self::TanksComplete,
            Stage::Roof => Self::RoofComplete,
            Stage::Trench => Self::TrenchComplete,
            Stage::Departure => Self::PartyDeparted,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Receipt {
    pub event: Event,
    pub tick: u64,
    pub current_objective: Option<String>,
    pub continues: Option<u8>,
    /// Missing participant/equipment facts stay unknown, never fabricated.
    pub status: Option<Status>,
    pub attempt_paver_interrupted: bool,
    pub attempt_strip_struck: bool,
    /// Unmodified public mission facts at boarding, the submitted Use and departure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission_state: Option<Box<MissionState>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Status {
    pub feet: [f32; 3],
    pub hp: i32,
    pub armor: i32,
    /// Ammo pools already include loaded magazine rounds. Do not add them.
    pub loadout: LoadoutState,
}

impl Attempt {
    fn active_facts(&mut self) -> Option<&mut stage::Facts> {
        self.departure
            .as_mut()
            .or(self.trench.as_mut())
            .or(self.roof.as_mut())
            .or(self.continuation.as_mut())
            .or(self.stage.as_mut())
    }

    pub(super) fn earned_departure(&self) -> bool {
        let [.., board, used, end] = self.receipts.as_slice() else {
            return false;
        };
        board.event == Event::WaterworksBoarded
            && used.event == Event::WaterworksUse
            && end.event == Event::PartyDeparted
            && board.tick <= used.tick
            && used.tick.checked_add(1) == Some(end.tick)
            && end.mission_state.as_deref().is_some_and(departed)
    }
}

fn aboard(state: &MissionState) -> bool {
    !state.party.is_empty()
        && state
            .party
            .iter()
            .all(|member| member.ready && member.alive && member.aboard)
}

fn departed(state: &MissionState) -> bool {
    // A completed solo run freezes contact eligibility. The Use tick
    // records the live aboard flags immediately before this transition.
    state.phase == MissionPhase::Departed
        && state
            .run
            .is_some_and(|run| run.status == CampaignRunStatus::Complete)
        && state.m19.as_ref().is_some_and(|facts| {
            facts.gate_open
                && facts.current.is_none()
                && facts
                    .completed
                    .last()
                    .is_some_and(|objective| objective == Stage::Departure.objective())
        })
}

pub(super) struct Recorder {
    metrics: Metrics,
    previous_flags: [bool; 2],
    tracker: stage::Tracker,
    endpoint: Stage,
}

impl Recorder {
    pub(super) fn new(endpoint: Stage) -> Self {
        Self {
            metrics: Metrics::default(),
            previous_flags: [false; 2],
            tracker: stage::Tracker::default(),
            endpoint,
        }
    }

    pub(super) fn observe(&mut self, tick: u64, state: &MissionState, status: Option<Status>) {
        let Some(facts) = &state.m19 else {
            return;
        };
        let flags = [
            facts.challenges.paver_interrupted,
            facts.challenges.strip_struck,
        ];
        if self
            .metrics
            .attempts
            .last()
            .is_none_or(|row| row.attempt != state.attempt)
        {
            self.metrics.attempts.push(Attempt {
                attempt: state.attempt,
                entered_market: false,
                outcome: Outcome::InProgress,
                receipts: vec![receipt(Event::Entry, tick, state, status.clone())],
                interruption: Attribution::Unknown,
                strip_damage: Attribution::Unknown,
                stage: None,
                continuation: None,
                roof: None,
                trench: None,
                departure: None,
            });
            self.previous_flags = flags;
            self.tracker.reset();
        }
        let row = self.metrics.attempts.last_mut().expect("attempt inserted");
        if row.outcome != Outcome::InProgress {
            return;
        }
        if row.continuation.is_some() {
            // After market completion a new flag is not market timing.
        } else if row.entered_market {
            if !self.previous_flags[0] && flags[0] {
                row.interruption = Attribution::FirstObservedDuringMarket;
            }
            if !self.previous_flags[1] && flags[1] {
                row.strip_damage = Attribution::FirstObservedDuringMarket;
            }
        } else if facts.completed.iter().any(|id| id == "tram_street") {
            row.entered_market = true;
            row.stage = Some(stage::Facts {
                entry_ranged_rounds: status
                    .as_ref()
                    .map_or(0, |status| stage::ranged_rounds(&status.loadout)),
                ..Default::default()
            });
            row.receipts
                .push(receipt(Event::MarketEntry, tick, state, status.clone()));
        }
        self.previous_flags = flags;
        let run_status = state.run.map(|run| run.status);
        let terminal = if run_status == Some(CampaignRunStatus::Failed) {
            Some((Outcome::Exhausted, Event::Exhausted))
        } else if run_status == Some(CampaignRunStatus::Continue)
            || status.as_ref().is_some_and(|status| status.hp <= 0)
        {
            Some((Outcome::Death, Event::Death))
        } else if let Some(living) = status.as_ref().filter(|status| status.hp > 0) {
            let mut terminal = None;
            for stage in [Stage::Market, Stage::Tanks, Stage::Roof, Stage::Trench] {
                if !facts.completed.iter().any(|id| id == stage.objective()) {
                    break;
                }
                if self.endpoint == stage {
                    terminal = Some((Outcome::Complete, Event::after(stage)));
                    break;
                }
                // Capture each earned boundary once and keep contact/damage
                // attribution with the leg whose action actually produced it.
                let (closing, next) = match stage {
                    Stage::Market => (&mut row.stage, &mut row.continuation),
                    Stage::Tanks => (&mut row.continuation, &mut row.roof),
                    Stage::Roof => (&mut row.roof, &mut row.trench),
                    Stage::Trench => (&mut row.trench, &mut row.departure),
                    Stage::Teaching | Stage::Departure => break,
                };
                if next.is_none() {
                    if let Some(open) = closing {
                        self.tracker.close(open, tick);
                    }
                    row.receipts
                        .push(receipt(Event::after(stage), tick, state, status.clone()));
                    *next = Some(stage::Facts {
                        entry_ranged_rounds: stage::ranged_rounds(&living.loadout),
                        ..Default::default()
                    });
                }
            }
            if row.departure.is_some() {
                if departed(state) {
                    terminal = Some((Outcome::Complete, Event::PartyDeparted));
                } else if aboard(state)
                    && row
                        .receipts
                        .last()
                        .is_some_and(|r| r.event == Event::TrenchComplete)
                {
                    row.receipts.push(receipt(
                        Event::WaterworksBoarded,
                        tick,
                        state,
                        status.clone(),
                    ));
                }
            }
            terminal
        } else {
            None
        };
        if let Some((outcome, event)) = terminal {
            if let Some(open) = row.active_facts() {
                self.tracker.close(open, tick);
            }
            row.outcome = outcome;
            row.receipts.push(receipt(event, tick, state, status));
        }
    }

    /// Called only for a submitted ordinary interact action, after input filtering.
    pub(super) fn observe_use(
        &mut self,
        tick: u64,
        state: &MissionState,
        status: Option<Status>,
    ) -> bool {
        let Some(living) = status.as_ref().filter(|player| player.hp > 0) else {
            return false;
        };
        let Some(row) = self.metrics.attempts.last_mut().filter(|row| {
            row.outcome == Outcome::InProgress
                && row.attempt == state.attempt
                && row.departure.is_some()
        }) else {
            return false;
        };
        if state.prompts.iter().any(|prompt| {
            prompt.player_id == living.loadout.player_id
                && prompt.kind == InteractionKind::ObjectiveUse
        }) && aboard(state)
        {
            // Keep the last eligible edge if a previous submission was refused.
            if row
                .receipts
                .last()
                .is_some_and(|r| r.event == Event::WaterworksUse)
            {
                row.receipts.pop();
            }
            row.receipts
                .push(receipt(Event::WaterworksUse, tick, state, status));
            return true;
        }
        false
    }

    /// True while an attempt that entered the market is still unresolved.
    pub(super) fn in_market(&self) -> bool {
        self.metrics
            .attempts
            .last()
            .is_some_and(|row| row.outcome == Outcome::InProgress && row.stage.is_some())
    }

    /// Record one chosen action and its simulated result. Diagnostic only.
    pub(super) fn step(&mut self, decision: &stage::Decision<'_>, outcome: stage::Outcome<'_>) {
        if let Some(facts) = self
            .metrics
            .attempts
            .last_mut()
            .filter(|row| row.outcome == Outcome::InProgress)
            .and_then(Attempt::active_facts)
        {
            self.tracker.step(facts, decision, outcome);
        }
    }

    pub(super) fn finish_attempt(
        &mut self,
        tick: u64,
        state: &MissionState,
        status: Option<Status>,
    ) {
        if let Some(row) = self
            .metrics
            .attempts
            .last_mut()
            .filter(|row| row.attempt == state.attempt && row.outcome == Outcome::InProgress)
        {
            if let Some(open) = row.active_facts() {
                self.tracker.close(open, tick);
            }
            row.outcome = Outcome::Timeout;
            row.receipts
                .push(receipt(Event::Timeout, tick, state, status));
        }
    }

    pub(super) fn finish(self) -> Metrics {
        self.metrics
    }
}

fn receipt(event: Event, tick: u64, state: &MissionState, status: Option<Status>) -> Receipt {
    let facts = state.m19.as_ref();
    Receipt {
        event,
        tick,
        current_objective: facts
            .and_then(|facts| facts.current.as_ref())
            .map(|o| o.id.clone()),
        continues: state.run.map(|run| run.continues),
        status,
        attempt_paver_interrupted: facts.is_some_and(|facts| facts.challenges.paver_interrupted),
        attempt_strip_struck: facts.is_some_and(|facts| facts.challenges.strip_struck),
        mission_state: matches!(
            event,
            Event::WaterworksBoarded | Event::WaterworksUse | Event::PartyDeparted
        )
        .then(|| Box::new(state.clone())),
    }
}
