//! Leased intent handoff for the adapter's 20 Hz controller (#696).
//!
//! An MCP agent may declare a short-lived intent (`engage`, `goto`, `objective`,
//! or `cancel`) with a monotonic sequence number and tick lease. The adapter
//! executes that intent strictly from the session's own interest-filtered
//! snapshot, perceived pads, loadout, mission state and shared `Navigator`,
//! sending ordinary `Action` messages at 20 Hz. Raw `act` always wins, leases
//! fall back to a non-routing stale policy on expiry, and every sent action is
//! tagged with its source (`raw`, `intent`, or `stale`).

use crate::mcp::{push_recent_event, ToolState};
use crate::pads::PadView;
use localexception_server::{
    navigation::{Navigation, Navigator},
    protocol::{self, Action, LookAt, PlayerState, Snapshot},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Minimum allowed intent lease in 20 Hz ticks (1.0 s).
pub const LEASE_MIN_TICKS: u64 = 20;
/// Maximum allowed intent lease in 20 Hz ticks (20.0 s).
pub const LEASE_MAX_TICKS: u64 = 400;
/// Default intent lease in 20 Hz ticks (10.0 s).
pub const LEASE_DEFAULT_TICKS: u64 = 200;

/// Distance in metres within which a `goto` intent counts as reached.
pub const GOTO_REACHED_RADIUS: f32 = 1.75;
/// Minimum displacement in metres over `BLOCKED_STALL_TICKS` before `blocked` fires.
pub const BLOCKED_PROGRESS_EPS: f32 = 0.15;
/// Number of ticks with negligible movement before `replan_if.blocked` fires.
pub const BLOCKED_STALL_TICKS: u64 = 20;
/// A Sabotage fighter turns to fight an enemy within this range (metres).
pub const SABOTAGE_FIGHT_RANGE: f32 = 20.0;

const INTENT_ALLOWED_KEYS: &[&str] = &[
    "kind",
    "seq",
    "target_id",
    "pad",
    "x",
    "z",
    "lease_ticks",
    "replan_if",
];

const REPLAN_ALLOWED_KEYS: &[&str] = &["lost_sight", "hp_below", "reached", "blocked"];

#[derive(Debug, Clone, PartialEq)]
pub enum IntentKind {
    Engage {
        target_id: Option<Uuid>,
    },
    Goto {
        pad: Option<String>,
        x: Option<f32>,
        z: Option<f32>,
    },
    Objective,
    Cancel,
}

impl IntentKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Engage { .. } => "engage",
            Self::Goto { .. } => "goto",
            Self::Objective => "objective",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplanIf {
    pub lost_sight: bool,
    pub hp_below: Option<i32>,
    pub reached: bool,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IntentRequest {
    pub seq: Option<u64>,
    pub kind: IntentKind,
    pub lease_ticks: u64,
    pub replan_if: ReplanIf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentStatus {
    Running,
    Stale,
}

impl IntentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stale => "stale",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionSource {
    Raw,
    Intent,
    Stale,
}

impl ActionSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Intent => "intent",
            Self::Stale => "stale",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionSourceCounts {
    pub raw: u64,
    pub intent: u64,
    pub stale: u64,
    pub last_source: Option<ActionSource>,
}

impl ActionSourceCounts {
    pub fn record(&mut self, source: ActionSource) {
        match source {
            ActionSource::Raw => self.raw = self.raw.saturating_add(1),
            ActionSource::Intent => self.intent = self.intent.saturating_add(1),
            ActionSource::Stale => self.stale = self.stale.saturating_add(1),
        }
        self.last_source = Some(source);
    }

    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "raw": self.raw,
            "intent": self.intent,
            "stale": self.stale,
            "last_source": self.last_source.map(ActionSource::as_str),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveIntent {
    pub seq: u64,
    pub generation: u64,
    pub owner_id: Uuid,
    pub kind: IntentKind,
    pub lease_ticks: u64,
    pub started_tick: u64,
    pub last_tick: u64,
    pub elapsed_ticks: u64,
    pub status: IntentStatus,
    pub replan_if: ReplanIf,
    pub resolved_goal: Option<[f32; 2]>,
    pub anchor_pos: Option<[f32; 2]>,
    pub stalled_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentEndRecord {
    pub seq: u64,
    pub generation: u64,
    pub kind: &'static str,
    pub reason: &'static str,
    pub elapsed_ticks: u64,
    pub lease_ticks: u64,
}

impl IntentEndRecord {
    pub fn to_event_json(&self) -> Value {
        serde_json::json!({
            "event": "intent_ended",
            "seq": self.seq,
            "generation": self.generation,
            "kind": self.kind,
            "reason": self.reason,
            "elapsed_ticks": self.elapsed_ticks,
            "lease_ticks": self.lease_ticks,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcceptOutcome {
    Accepted {
        seq: u64,
        generation: u64,
        kind: &'static str,
        lease_ticks: u64,
        replaced_seq: Option<u64>,
    },
    Cancelled {
        seq: u64,
        generation: u64,
        cancelled_seq: Option<u64>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct IntentState {
    pub active: Option<ActiveIntent>,
    pub last_seq: u64,
    pub generation: u64,
    pub last_ended: Option<IntentEndRecord>,
    pub sources: ActionSourceCounts,
}

impl IntentState {
    fn end_active(&mut self, reason: &'static str) -> Option<IntentEndRecord> {
        let active = self.active.take()?;
        let record = IntentEndRecord {
            seq: active.seq,
            generation: active.generation,
            kind: active.kind.as_str(),
            reason,
            elapsed_ticks: active.elapsed_ticks,
            lease_ticks: active.lease_ticks,
        };
        self.last_ended = Some(record.clone());
        Some(record)
    }

    /// Raw `act` always wins: suspend any active/stale intent and bump the generation fence.
    pub fn suspend_for_raw_act(&mut self) -> Option<IntentEndRecord> {
        self.sources.record(ActionSource::Raw);
        self.generation = self.generation.saturating_add(1);
        self.end_active("overridden_by_act")
    }

    /// Revoke any active intent (death, round end, disconnect, leave) and bump generation.
    pub fn revoke(&mut self, reason: &'static str) -> Option<IntentEndRecord> {
        if self.active.is_some() {
            self.generation = self.generation.saturating_add(1);
            self.end_active(reason)
        } else {
            None
        }
    }

    /// Clear per-round counters on `RoundStart` without rewinding sequence/generation fences.
    pub fn reset_round(&mut self) -> Option<IntentEndRecord> {
        let ended = self.revoke("round_ended");
        self.sources = ActionSourceCounts::default();
        ended
    }

    /// Clear session state on leave/fresh connect without rewinding the generation fence.
    pub fn reset_session(&mut self) -> Option<IntentEndRecord> {
        let ended = self.revoke("disconnected");
        self.sources = ActionSourceCounts::default();
        self.last_ended = None;
        ended
    }

    /// Compact single-line summary for `observe(detail="brief")`, omitted when never used.
    pub fn brief_line(&self) -> Option<String> {
        if let Some(active) = &self.active {
            let detail = match &active.kind {
                IntentKind::Engage {
                    target_id: Some(id),
                } => format!(" target={id}"),
                IntentKind::Goto { pad: Some(pad), .. } => format!(" pad={pad}"),
                IntentKind::Goto { .. } => {
                    if let Some([x, z]) = active.resolved_goal {
                        format!(" at={x:.1},{z:.1}")
                    } else {
                        String::new()
                    }
                }
                _ => String::new(),
            };
            return Some(format!(
                "INTENT {} {}{} {} {}/{}t\n",
                active.seq,
                active.kind.as_str(),
                detail,
                active.status.as_str(),
                active.elapsed_ticks,
                active.lease_ticks
            ));
        }
        self.last_ended.as_ref().map(|ended| {
            format!(
                "INTENT {} {} ended={} {}/{}t\n",
                ended.seq, ended.kind, ended.reason, ended.elapsed_ticks, ended.lease_ticks
            )
        })
    }

    pub fn summary_json(&self) -> Value {
        if let Some(active) = &self.active {
            return serde_json::json!({
                "seq": active.seq,
                "generation": active.generation,
                "kind": active.kind.as_str(),
                "status": active.status.as_str(),
                "elapsed_ticks": active.elapsed_ticks,
                "lease_ticks": active.lease_ticks,
                "target_id": match active.kind {
                    IntentKind::Engage { target_id } => target_id.map(|id| id.to_string()),
                    _ => None,
                },
                "pad": match &active.kind {
                    IntentKind::Goto { pad, .. } => pad.clone(),
                    _ => None,
                },
                "goal": active.resolved_goal,
                "replan_if": active.replan_if,
            });
        }
        if let Some(ended) = &self.last_ended {
            return serde_json::json!({
                "seq": ended.seq,
                "generation": ended.generation,
                "kind": ended.kind,
                "status": "ended",
                "reason": ended.reason,
                "elapsed_ticks": ended.elapsed_ticks,
                "lease_ticks": ended.lease_ticks,
            });
        }
        Value::Null
    }
}

/// Validate MCP `intent` arguments strictly before touching state.
pub fn validate_intent_arguments(arguments: &Value) -> Result<IntentRequest, String> {
    let obj = arguments
        .as_object()
        .ok_or_else(|| "schema error: intent arguments must be an object".to_string())?;

    let mut unknowns: Vec<&str> = obj
        .keys()
        .filter(|k| !INTENT_ALLOWED_KEYS.contains(&k.as_str()))
        .map(|k| k.as_str())
        .collect();
    unknowns.sort();
    if !unknowns.is_empty() {
        let listed = unknowns
            .iter()
            .map(|k| format!("'{k}'"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!("schema error: unknown intent field(s) {listed}"));
    }

    let kind_str = obj.get("kind").and_then(Value::as_str).ok_or_else(|| {
        "schema error: intent requires 'kind' (engage, goto, objective, or cancel)".to_string()
    })?;

    let seq = match obj.get("seq") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .filter(|&n| n >= 1)
                .ok_or_else(|| "schema error: intent.seq must be an integer >= 1".to_string())?,
        ),
    };

    let lease_ticks = match obj.get("lease_ticks") {
        None | Some(Value::Null) => LEASE_DEFAULT_TICKS,
        Some(value) => {
            let n = value.as_u64().ok_or_else(|| {
                format!(
                    "schema error: intent.lease_ticks must be an integer between {LEASE_MIN_TICKS} and {LEASE_MAX_TICKS}"
                )
            })?;
            if !(LEASE_MIN_TICKS..=LEASE_MAX_TICKS).contains(&n) {
                return Err(format!(
                    "schema error: intent.lease_ticks must be between {LEASE_MIN_TICKS} and {LEASE_MAX_TICKS}, got {n}"
                ));
            }
            n
        }
    };

    let replan_if = validate_replan_if(obj.get("replan_if"), kind_str == "goto")?;

    let target_id = match obj.get("target_id") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let raw = value.as_str().ok_or_else(|| {
                "schema error: intent.target_id must be a uuid string".to_string()
            })?;
            Some(Uuid::parse_str(raw).map_err(|_| {
                format!("schema error: intent.target_id must be a valid uuid, got '{raw}'")
            })?)
        }
    };

    let pad = match obj.get("pad") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let raw = value
                .as_str()
                .ok_or_else(|| "schema error: intent.pad must be a string".to_string())?;
            let trimmed = raw.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                return Err("schema error: intent.pad must be non-empty".to_string());
            }
            Some(trimmed)
        }
    };

    let parse_coord = |key: &str| -> Result<Option<f32>, String> {
        match obj.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(val) => val
                .as_f64()
                .map(|n| n as f32)
                .filter(|n| n.is_finite())
                .map(Some)
                .ok_or_else(|| format!("schema error: intent.{key} must be a finite number")),
        }
    };
    let x = parse_coord("x")?;
    let z = parse_coord("z")?;

    let kind = match kind_str {
        "engage" => {
            if pad.is_some() || x.is_some() || z.is_some() {
                return Err(
                    "schema error: intent kind 'engage' does not accept pad, x, or z".to_string(),
                );
            }
            IntentKind::Engage { target_id }
        }
        "goto" => {
            if target_id.is_some() {
                return Err(
                    "schema error: intent kind 'goto' does not accept target_id".to_string()
                );
            }
            match (&pad, x, z) {
                (Some(_), None, None) => IntentKind::Goto {
                    pad,
                    x: None,
                    z: None,
                },
                (None, Some(x), Some(z)) => IntentKind::Goto {
                    pad: None,
                    x: Some(x),
                    z: Some(z),
                },
                (Some(_), _, _) => {
                    return Err(
                        "schema error: intent kind 'goto' accepts either pad or x/z, not both"
                            .to_string(),
                    );
                }
                (None, _, _) => {
                    return Err(
                        "schema error: intent kind 'goto' requires pad or both x and z".to_string(),
                    );
                }
            }
        }
        "objective" => {
            if target_id.is_some() || pad.is_some() || x.is_some() || z.is_some() {
                return Err(
                    "schema error: intent kind 'objective' does not accept target_id, pad, x, or z"
                        .to_string(),
                );
            }
            IntentKind::Objective
        }
        "cancel" => {
            if target_id.is_some() || pad.is_some() || x.is_some() || z.is_some() {
                return Err(
                    "schema error: intent kind 'cancel' does not accept target_id, pad, x, or z"
                        .to_string(),
                );
            }
            IntentKind::Cancel
        }
        other => {
            return Err(format!(
                "schema error: unsupported intent.kind '{other}'; use engage, goto, objective, or cancel"
            ));
        }
    };

    Ok(IntentRequest {
        seq,
        kind,
        lease_ticks,
        replan_if,
    })
}

fn validate_replan_if(value: Option<&Value>, default_reached: bool) -> Result<ReplanIf, String> {
    let mut out = ReplanIf {
        lost_sight: false,
        hp_below: None,
        reached: default_reached,
        blocked: false,
    };
    let Some(val) = value else {
        return Ok(out);
    };
    if val.is_null() {
        return Ok(out);
    }
    let obj = val
        .as_object()
        .ok_or_else(|| "schema error: intent.replan_if must be an object".to_string())?;
    let mut unknowns: Vec<&str> = obj
        .keys()
        .filter(|k| !REPLAN_ALLOWED_KEYS.contains(&k.as_str()))
        .map(|k| k.as_str())
        .collect();
    unknowns.sort();
    if !unknowns.is_empty() {
        let listed = unknowns
            .iter()
            .map(|k| format!("'{k}'"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "schema error: unknown intent.replan_if field(s) {listed}"
        ));
    }
    for (key, target) in [
        ("lost_sight", &mut out.lost_sight),
        ("reached", &mut out.reached),
        ("blocked", &mut out.blocked),
    ] {
        if let Some(v) = obj.get(key) {
            *target = v
                .as_bool()
                .ok_or_else(|| format!("schema error: intent.replan_if.{key} must be a boolean"))?;
        }
    }
    if let Some(v) = obj.get("hp_below") {
        if !v.is_null() {
            let hp = v
                .as_i64()
                .filter(|&n| (1..=200).contains(&n))
                .ok_or_else(|| {
                    "schema error: intent.replan_if.hp_below must be an integer between 1 and 200"
                        .to_string()
                })?;
            out.hp_below = Some(hp as i32);
        }
    }
    Ok(out)
}

/// Resolve a named pad strictly from the fighter's own perceived `PadView` + snapshot.
fn resolve_perceived_pad(
    pad_name: &str,
    me: &PlayerState,
    snapshot: &Snapshot,
    pads: &PadView,
) -> Option<[f32; 2]> {
    let floor: Vec<protocol::PickupState> = snapshot
        .pickups
        .iter()
        .filter(|pad| !pad.dropped)
        .cloned()
        .chain(pads.believed_drops())
        .collect();
    let weapon_filter = pad_name.strip_prefix("weapon.");
    floor
        .iter()
        .filter(|pad| pads.up(pad))
        .filter(|pad| match weapon_filter {
            Some(weapon) => {
                pad.kind.eq_ignore_ascii_case("weapon") && pad.weapon.eq_ignore_ascii_case(weapon)
            }
            None => pad.kind.eq_ignore_ascii_case(pad_name),
        })
        .map(|pad| ([pad.x, pad.z], (pad.x - me.x).hypot(pad.z - me.z)))
        .filter(|(_, dist)| dist.is_finite())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(coords, _)| coords)
}

/// Validate a parsed `IntentRequest` against the session's live state and accept it.
pub fn apply_intent_request(
    req: IntentRequest,
    state: &mut ToolState,
) -> Result<AcceptOutcome, String> {
    if state.resuming {
        return Err(
            "intent rejected: auto-resume in progress for parked pawn; observe again shortly"
                .to_string(),
        );
    }
    if let Some(error) = &state.connection_error {
        return Err(format!(
            "intent rejected: {}: {}",
            error.code, error.message
        ));
    }
    let Some(owner_id) = state.player_id.filter(|_| state.connected) else {
        return Err("intent rejected: not connected as a seated fighter; join first".to_string());
    };
    let Some(raw_snap) = state.last_snapshot.as_ref() else {
        return Err(
            "intent rejected: connecting; wait for a snapshot and observe again".to_string(),
        );
    };
    let snapshot: Snapshot = serde_json::from_value(raw_snap.clone())
        .map_err(|_| "intent rejected: latest snapshot is unreadable".to_string())?;

    // Check monotonic sequence fence before mutating anything.
    let seq = match req.seq {
        Some(explicit) if explicit <= state.intent.last_seq => {
            return Err(format!(
                "intent rejected: stale seq {explicit} (last accepted seq is {})",
                state.intent.last_seq
            ));
        }
        Some(explicit) => explicit,
        None => state.intent.last_seq.saturating_add(1),
    };

    if matches!(req.kind, IntentKind::Cancel) {
        state.intent.last_seq = seq;
        state.intent.generation = state.intent.generation.saturating_add(1);
        let ended = state.intent.end_active("cancelled");
        let cancelled_seq = ended.as_ref().map(|e| e.seq);
        if let Some(record) = ended {
            push_recent_event(state, record.to_event_json());
        }
        return Ok(AcceptOutcome::Cancelled {
            seq,
            generation: state.intent.generation,
            cancelled_seq,
        });
    }

    let me = snapshot.players.iter().find(|p| p.id == owner_id);
    let Some(me) = me else {
        if state.fragged_player == Some(owner_id) {
            return Err(
                "intent rejected: dead; observe again after respawn or the next round".to_string(),
            );
        }
        return Err(
            "intent rejected: not seated in this match; your body is absent from the latest snapshot"
                .to_string(),
        );
    };
    if me.hp <= 0 {
        return Err(
            "intent rejected: dead; observe again after respawn or the next round".to_string(),
        );
    }
    if snapshot.round_state.as_deref() == Some("Ended") {
        return Err("intent rejected: round has ended; use act on the podium".to_string());
    }

    let mut resolved_goal = None;
    match &req.kind {
        IntentKind::Engage {
            target_id: Some(tid),
        } => {
            let Some(target) = snapshot.players.iter().find(|p| p.id == *tid) else {
                return Err("intent rejected: target_id not in the latest snapshot".to_string());
            };
            if target.heard_at().is_some() || target.sense == Some(protocol::PlayerSense::Hidden) {
                return Err("intent rejected: target_id is not a visible target".to_string());
            }
            if !me.is_hostile_to(target) {
                return Err("intent rejected: target_id is not a hostile fighter".to_string());
            }
        }
        IntentKind::Engage { target_id: None } => {}
        IntentKind::Goto {
            pad: Some(pad_name),
            ..
        } => {
            let coords =
                resolve_perceived_pad(pad_name, me, &snapshot, &state.pads).ok_or_else(|| {
                    format!(
                        "intent rejected: pad '{pad_name}' is not currently perceived as available"
                    )
                })?;
            resolved_goal = Some(coords);
        }
        IntentKind::Goto {
            pad: None,
            x: Some(x),
            z: Some(z),
        } => {
            if let Some(half) = state
                .map
                .as_ref()
                .and_then(|m| m.get("half_extent"))
                .and_then(Value::as_f64)
            {
                let limit = half as f32;
                if x.abs() > limit || z.abs() > limit {
                    return Err(format!(
                        "intent rejected: goto ({x:.1}, {z:.1}) is outside map half_extent {limit:.1}"
                    ));
                }
            }
            resolved_goal = Some([*x, *z]);
        }
        IntentKind::Goto { .. } => {
            return Err(
                "schema error: intent kind 'goto' requires pad or both x and z".to_string(),
            );
        }
        IntentKind::Objective => {
            let has_sabotage_map = state
                .map
                .as_ref()
                .and_then(|m| m.get("sabotage"))
                .is_some_and(|layout| {
                    serde_json::from_value::<protocol::SabotageMap>(layout.clone()).is_ok()
                });
            if snapshot.sabotage.is_none() || !has_sabotage_map {
                return Err(
                    "intent rejected: objective intent requires an active Sabotage round"
                        .to_string(),
                );
            }
        }
        IntentKind::Cancel => {}
    }

    let replaced = state.intent.end_active("replaced");
    let replaced_seq = replaced.as_ref().map(|r| r.seq);
    if let Some(record) = replaced {
        push_recent_event(state, record.to_event_json());
    }

    state.intent.last_seq = seq;
    state.intent.generation = state.intent.generation.saturating_add(1);
    let generation = state.intent.generation;
    let kind_name = req.kind.as_str();
    state.intent.active = Some(ActiveIntent {
        seq,
        generation,
        owner_id,
        kind: req.kind,
        lease_ticks: req.lease_ticks,
        started_tick: snapshot.tick,
        last_tick: snapshot.tick,
        elapsed_ticks: 0,
        status: IntentStatus::Running,
        replan_if: req.replan_if,
        resolved_goal,
        anchor_pos: Some([me.x, me.z]),
        stalled_ticks: 0,
    });

    Ok(AcceptOutcome::Accepted {
        seq,
        generation,
        kind: kind_name,
        lease_ticks: req.lease_ticks,
        replaced_seq,
    })
}

/// Result of one 20 Hz executor tick against the session's own state.
#[derive(Debug, Clone)]
pub enum ExecutorStep {
    /// No active intent (or disconnected/resuming); do not send an Action.
    Idle,
    /// Send this ordinary wire `Action` if the session's generation still matches `generation`.
    Send {
        generation: u64,
        action: Action,
        source: ActionSource,
    },
    /// Intent just terminated on a trigger/death/round-end; optionally send a clean stop action.
    Ended {
        generation: u64,
        reason: &'static str,
        stop_action: Option<Action>,
    },
}

/// Shared visibility check against solid geometry.
pub fn fighter_visible_in_solids(
    mine: &PlayerState,
    other: &PlayerState,
    solids: &[localexception_server::movement::Solid],
) -> bool {
    localexception_server::combat::line_of_sight(
        [
            mine.x,
            mine.y - localexception_server::sim::PLAYER_FLOOR_Y
                + localexception_server::movement::EYE_HEIGHT,
            mine.z,
        ],
        [
            other.x,
            other.y - localexception_server::sim::PLAYER_FLOOR_Y
                + localexception_server::combat::aim_height(other.campaign),
            other.z,
        ],
        solids,
    )
}

/// Compute an ordinary combat action against a preferred target (if visible) or nearest hostile.
pub fn compute_combat_action(
    bot_id: Uuid,
    snapshot: &Snapshot,
    preferred_target: Option<Uuid>,
    allow_forward: bool,
    visible: impl Fn(&PlayerState, &PlayerState) -> bool,
) -> Action {
    let Some(bot) = snapshot.players.iter().find(|p| p.id == bot_id) else {
        return Action::default();
    };

    let chosen = preferred_target.and_then(|tid| {
        snapshot.players.iter().find(|target| {
            target.id == tid
                && bot.is_hostile_to(target)
                && target.heard_at().is_none()
                && target.sense != Some(protocol::PlayerSense::Hidden)
                && visible(bot, target)
        })
    });

    let target = if let Some(t) = chosen {
        Some((t, (t.x - bot.x).hypot(t.z - bot.z)))
    } else {
        let mut nearest_dist = f32::MAX;
        let mut nearest_key = (true, f32::MAX);
        let mut nearest_target = None;
        for candidate in &snapshot.players {
            if !bot.is_hostile_to(candidate)
                || candidate.heard_at().is_some()
                || candidate.sense == Some(protocol::PlayerSense::Hidden)
                || !visible(bot, candidate)
            {
                continue;
            }
            let dist = (candidate.x - bot.x).hypot(candidate.z - bot.z);
            let key = localexception_server::combat::engagement_key(candidate.campaign, dist);
            if nearest_target.is_none()
                || localexception_server::combat::engagement_before(key, nearest_key)
            {
                nearest_dist = dist;
                nearest_key = key;
                nearest_target = Some(candidate);
            }
        }
        nearest_target.map(|t| (t, nearest_dist))
    };

    let Some((target, dist)) = target else {
        return Action::default();
    };

    Action {
        look_at: Some(LookAt {
            y: None,
            player_id: Some(target.id),
            x: None,
            z: None,
        }),
        forward: allow_forward && dist > 3.0,
        fire: dist < 20.0,
        ..Default::default()
    }
}

/// Shared Sabotage hold check (plant or defuse stands still with `interact: true`).
pub fn sabotage_hold(
    bot_id: Uuid,
    snapshot: &Snapshot,
    map: &protocol::SabotageMap,
) -> Option<Action> {
    use localexception_server::sim::sabotage::controller::{objective, Objective};
    matches!(
        objective(bot_id, snapshot, map),
        Objective::Plant | Objective::Defuse
    )
    .then(|| Action {
        interact: true,
        ..Action::default()
    })
}

/// Check if any living hostile fighter is within `range` metres in this snapshot.
pub fn enemy_within(bot_id: Uuid, snapshot: &Snapshot, range: f32) -> bool {
    let Some(me) = snapshot.players.iter().find(|p| p.id == bot_id) else {
        return false;
    };
    snapshot.players.iter().any(|p| {
        me.is_hostile_to(p)
            && p.hp > 0
            && p.heard_at().is_none()
            && p.sense != Some(protocol::PlayerSense::Hidden)
            && (p.x - me.x).hypot(p.z - me.z) < range
    })
}

/// Borrowed per-tick context for the shared 20 Hz controller pipeline.
pub struct ControllerContext<'a> {
    pub navigation: Option<&'a Navigation>,
    pub loadout: Option<&'a protocol::LoadoutState>,
    pub sabotage_map: Option<&'a protocol::SabotageMap>,
    pub preferred_target: Option<Uuid>,
}

/// Shared 20 Hz scripted controller pipeline reused by both `scripted-bot` and MCP intents.
pub fn compute_scripted_controller_action(
    bot_id: Uuid,
    snapshot: &Snapshot,
    navigator: &mut Navigator,
    mission_client: &mut localexception_server::mission::MissionClient,
    ctx: ControllerContext<'_>,
) -> Action {
    let sabotage = ctx.sabotage_map.filter(|_| snapshot.sabotage.is_some());
    if let Some(hold) = sabotage.and_then(|map| sabotage_hold(bot_id, snapshot, map)) {
        return hold;
    }
    let live_solids = mission_client.live_visibility_solids();
    let wanted = match live_solids.as_deref() {
        Some(solids) => {
            compute_combat_action(bot_id, snapshot, ctx.preferred_target, true, |m, o| {
                fighter_visible_in_solids(m, o, solids)
            })
        }
        None => compute_combat_action(bot_id, snapshot, ctx.preferred_target, true, |_, _| true),
    };
    let wanted = sabotage
        .filter(|_| !enemy_within(bot_id, snapshot, SABOTAGE_FIGHT_RANGE))
        .and_then(|map| {
            localexception_server::sim::sabotage::controller::objective_action(
                bot_id, snapshot, map,
            )
        })
        .unwrap_or(wanted);
    let wanted = localexception_server::inventory::control_action_with_target_filter(
        bot_id,
        snapshot,
        ctx.loadout,
        wanted,
        mission_client.state.is_some(),
        |mine, other| {
            live_solids
                .as_deref()
                .is_none_or(|solids| fighter_visible_in_solids(mine, other, solids))
        },
    );
    match ctx.navigation {
        Some(world) => mission_client.steer_with_equipment(
            navigator,
            world,
            bot_id,
            snapshot,
            wanted,
            ctx.loadout,
        ),
        None => wanted,
    }
}

/// Advance the active leased intent by one 20 Hz step using strictly `state`'s own snapshot.
pub fn step_mcp_intent(
    state: &mut ToolState,
    navigation: Option<&Navigation>,
    navigator: &mut Navigator,
) -> ExecutorStep {
    if !state.connected || state.resuming || state.connection_error.is_some() {
        if let Some(record) = state.intent.revoke("disconnected") {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Idle;
    }

    let Some(player_id) = state.player_id else {
        if let Some(record) = state.intent.revoke("disconnected") {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Idle;
    };

    // Owner fencing: never execute an intent owned by a different pawn.
    if let Some(active) = &state.intent.active {
        if active.owner_id != player_id {
            if let Some(record) = state.intent.revoke("disconnected") {
                push_recent_event(state, record.to_event_json());
            }
            return ExecutorStep::Idle;
        }
    } else {
        return ExecutorStep::Idle;
    }

    let Some(raw_snap) = state.last_snapshot.as_ref() else {
        return ExecutorStep::Idle;
    };
    let Ok(snapshot) = serde_json::from_value::<Snapshot>(raw_snap.clone()) else {
        return ExecutorStep::Idle;
    };

    let generation = state.intent.generation;
    if snapshot.round_state.as_deref() == Some("Ended") {
        if let Some(record) = state.intent.revoke("round_ended") {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Ended {
            generation,
            reason: "round_ended",
            stop_action: Some(Action::default()),
        };
    }

    let Some(me) = snapshot.players.iter().find(|p| p.id == player_id) else {
        if let Some(record) = state.intent.revoke("died") {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Ended {
            generation,
            reason: "died",
            stop_action: None,
        };
    };
    if me.hp <= 0 {
        if let Some(record) = state.intent.revoke("died") {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Ended {
            generation,
            reason: "died",
            stop_action: None,
        };
    }

    // Advance elapsed lease ticks monotonically from server tick delta (minimum 0).
    let mut just_expired_record: Option<IntentEndRecord> = None;
    let mut ended_reason: Option<&'static str> = None;
    let live_solids = state.mission.live_visibility_solids();

    if let Some(active) = state.intent.active.as_mut() {
        let delta = snapshot.tick.saturating_sub(active.last_tick);
        active.last_tick = snapshot.tick.max(active.last_tick);
        active.elapsed_ticks = snapshot.tick.saturating_sub(active.started_tick);

        // Evaluate `replan_if` triggers while running.
        if active.status == IntentStatus::Running {
            if let Some(threshold) = active.replan_if.hp_below {
                if me.hp < threshold {
                    ended_reason = Some("hp_below");
                }
            }
            if ended_reason.is_none() && active.replan_if.lost_sight {
                if let IntentKind::Engage {
                    target_id: Some(tid),
                } = active.kind
                {
                    let visible_now = snapshot.players.iter().any(|p| {
                        p.id == tid
                            && me.is_hostile_to(p)
                            && p.hp > 0
                            && p.heard_at().is_none()
                            && p.sense != Some(protocol::PlayerSense::Hidden)
                            && live_solids
                                .as_deref()
                                .is_none_or(|solids| fighter_visible_in_solids(me, p, solids))
                    });
                    if !visible_now {
                        ended_reason = Some("target_lost");
                    }
                }
            }
            if ended_reason.is_none() {
                if let IntentKind::Goto { .. } = &active.kind {
                    if let Some([gx, gz]) = active.resolved_goal {
                        let dist = (gx - me.x).hypot(gz - me.z);
                        if active.replan_if.reached && dist <= GOTO_REACHED_RADIUS {
                            ended_reason = Some("reached");
                        } else if active.replan_if.blocked {
                            match active.anchor_pos {
                                Some([ax, az])
                                    if (me.x - ax).hypot(me.z - az) < BLOCKED_PROGRESS_EPS =>
                                {
                                    active.stalled_ticks =
                                        active.stalled_ticks.saturating_add(delta.max(1));
                                    if active.stalled_ticks >= BLOCKED_STALL_TICKS {
                                        ended_reason = Some("blocked");
                                    }
                                }
                                _ => {
                                    active.anchor_pos = Some([me.x, me.z]);
                                    active.stalled_ticks = 0;
                                }
                            }
                        }
                    }
                }
            }
            // Lease expiry transitions Running -> Stale (emits one intent_ended{reason:"expired"}).
            if ended_reason.is_none() && active.elapsed_ticks >= active.lease_ticks {
                active.status = IntentStatus::Stale;
                just_expired_record = Some(IntentEndRecord {
                    seq: active.seq,
                    generation: active.generation,
                    kind: active.kind.as_str(),
                    reason: "expired",
                    elapsed_ticks: active.elapsed_ticks,
                    lease_ticks: active.lease_ticks,
                });
            }
        }
    }

    if let Some(reason) = ended_reason {
        if let Some(record) = state.intent.revoke(reason) {
            push_recent_event(state, record.to_event_json());
        }
        return ExecutorStep::Ended {
            generation,
            reason,
            stop_action: Some(Action::default()),
        };
    }

    if let Some(record) = just_expired_record {
        state.intent.last_ended = Some(record.clone());
        push_recent_event(state, record.to_event_json());
    }

    let Some(active) = state.intent.active.as_ref() else {
        return ExecutorStep::Idle;
    };
    let active_gen = active.generation;
    let status = active.status;
    let kind = active.kind.clone();
    let resolved_goal = active.resolved_goal;

    // Stale policy: stop all routing immediately; only engage a directly visible hostile
    // without moving forward, falling back to idle Action::default() if none is visible.
    let (action, source) = if status == IntentStatus::Stale {
        let preferred = match kind {
            IntentKind::Engage { target_id } => target_id,
            _ => None,
        };
        let action = match live_solids.as_deref() {
            Some(solids) => {
                compute_combat_action(player_id, &snapshot, preferred, false, |m, o| {
                    fighter_visible_in_solids(m, o, solids)
                })
            }
            None => compute_combat_action(player_id, &snapshot, preferred, false, |_, _| true),
        };
        (action, ActionSource::Stale)
    } else {
        let action = match kind {
            IntentKind::Engage { target_id } => compute_scripted_controller_action(
                player_id,
                &snapshot,
                navigator,
                &mut state.mission,
                ControllerContext {
                    navigation,
                    loadout: state.loadout.as_ref(),
                    sabotage_map: None,
                    preferred_target: target_id,
                },
            ),
            IntentKind::Goto { .. } => {
                let wanted = match resolved_goal {
                    Some([gx, gz]) => Action {
                        forward: true,
                        look_at: Some(LookAt {
                            x: Some(gx),
                            y: None,
                            z: Some(gz),
                            player_id: None,
                        }),
                        ..Default::default()
                    },
                    None => Action::default(),
                };
                let wanted = localexception_server::inventory::control_action_with_target_filter(
                    player_id,
                    &snapshot,
                    state.loadout.as_ref(),
                    wanted,
                    state.mission.state.is_some(),
                    |mine, other| {
                        live_solids
                            .as_deref()
                            .is_none_or(|solids| fighter_visible_in_solids(mine, other, solids))
                    },
                );
                match navigation {
                    Some(world) => state.mission.steer_with_equipment(
                        navigator,
                        world,
                        player_id,
                        &snapshot,
                        wanted,
                        state.loadout.as_ref(),
                    ),
                    None => wanted,
                }
            }
            IntentKind::Objective => {
                let sabotage_map = state
                    .map
                    .as_ref()
                    .and_then(|m| m.get("sabotage"))
                    .and_then(|v| serde_json::from_value::<protocol::SabotageMap>(v.clone()).ok());
                compute_scripted_controller_action(
                    player_id,
                    &snapshot,
                    navigator,
                    &mut state.mission,
                    ControllerContext {
                        navigation,
                        loadout: state.loadout.as_ref(),
                        sabotage_map: sabotage_map.as_ref(),
                        preferred_target: None,
                    },
                )
            }
            IntentKind::Cancel => Action::default(),
        };
        (action, ActionSource::Intent)
    };

    state.intent.sources.record(source);
    ExecutorStep::Send {
        generation: active_gen,
        action,
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::{
        build_round_state_result, handle_mcp_request, ingest_server_text, observe_brief, McpRequest,
    };
    use localexception_server::{
        protocol::{GameMode, Role, ServerMessage},
        rules::RuleSet,
        sim::{GameState, MapKind, MatchConfig},
    };
    use serde_json::json;

    fn call(tool: &str, args: Value) -> McpRequest {
        McpRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({ "name": tool, "arguments": args })),
        }
    }

    fn actor_json(id: Uuid, name: &str, x: f32, z: f32, hp: i32, extra: Value) -> Value {
        let mut obj = json!({
            "id": id,
            "name": name,
            "x": x,
            "y": 1.5,
            "z": z,
            "yaw": 0.0,
            "hp": hp,
            "just_fired": false,
            "score": 0,
            "weapon": "Flechette",
        });
        if let (Some(dst), Some(src)) = (obj.as_object_mut(), extra.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        obj
    }

    fn seated_state(me: Uuid, enemy: Uuid, tick: u64, me_hp: i32) -> ToolState {
        let mut state = ToolState {
            connected: true,
            player_id: Some(me),
            map: Some(json!({
                "map_id": 1,
                "map_name": "TestArena",
                "half_extent": 40.0,
                "solids": [],
                "geometry_version": 2,
            })),
            ..Default::default()
        };
        let snap = json!({
            "tick": tick,
            "round_state": "Active",
            "round_time_left": 600,
            "frag_limit": 10,
            "players": [
                actor_json(me, "Me", 0.0, 0.0, me_hp, json!({})),
                actor_json(enemy, "Foe", 10.0, 0.0, 100, json!({})),
            ],
            "pickups": [
                {
                    "id": "hp-1",
                    "kind": "health",
                    "x": 6.0,
                    "y": 0.5,
                    "z": 0.0,
                    "available": true,
                    "weapon": "",
                    "dropped": false
                },
                {
                    "id": "rail-1",
                    "kind": "weapon",
                    "x": -8.0,
                    "y": 0.5,
                    "z": 4.0,
                    "available": true,
                    "weapon": "Rail",
                    "dropped": false
                }
            ]
        });
        state.last_snapshot = Some(snap);
        state
    }

    #[test]
    fn intent_schema_validation_covers_all_kinds_bounds_and_rejections() {
        let target = Uuid::from_u128(42);
        // Valid forms across all 4 kinds.
        let r = validate_intent_arguments(&json!({
            "kind": "engage",
            "seq": 3,
            "target_id": target,
            "lease_ticks": 120,
            "replan_if": {"lost_sight": true, "hp_below": 40}
        }))
        .unwrap();
        assert_eq!(r.seq, Some(3));
        assert_eq!(r.lease_ticks, 120);
        assert_eq!(
            r.kind,
            IntentKind::Engage {
                target_id: Some(target)
            }
        );
        assert!(r.replan_if.lost_sight);
        assert_eq!(r.replan_if.hp_below, Some(40));
        assert!(!r.replan_if.reached);

        let g_pad = validate_intent_arguments(&json!({
            "kind": "goto",
            "pad": " Health ",
            "replan_if": {"blocked": true}
        }))
        .unwrap();
        assert_eq!(g_pad.lease_ticks, LEASE_DEFAULT_TICKS);
        assert!(g_pad.replan_if.reached);
        assert!(g_pad.replan_if.blocked);
        assert_eq!(
            g_pad.kind,
            IntentKind::Goto {
                pad: Some("health".into()),
                x: None,
                z: None
            }
        );

        let g_xz = validate_intent_arguments(&json!({
            "kind": "goto",
            "x": 5.5,
            "z": -3.0,
            "replan_if": null
        }))
        .unwrap();
        assert_eq!(
            g_xz.kind,
            IntentKind::Goto {
                pad: None,
                x: Some(5.5),
                z: Some(-3.0)
            }
        );

        assert_eq!(
            validate_intent_arguments(&json!({"kind": "objective"}))
                .unwrap()
                .kind,
            IntentKind::Objective
        );
        assert_eq!(
            validate_intent_arguments(&json!({"kind": "cancel", "seq": 1}))
                .unwrap()
                .kind,
            IntentKind::Cancel
        );

        // Invalid schemas must all return clear schema errors.
        for bad in [
            json!("not-an-object"),
            json!({}),
            json!({"kind": "flank"}),
            json!({"kind": "engage", "extra": 1}),
            json!({"kind": "engage", "seq": 0}),
            json!({"kind": "engage", "lease_ticks": 19}),
            json!({"kind": "engage", "lease_ticks": 401}),
            json!({"kind": "engage", "lease_ticks": "fast"}),
            json!({"kind": "engage", "target_id": 123}),
            json!({"kind": "engage", "target_id": "not-a-uuid"}),
            json!({"kind": "engage", "pad": "health"}),
            json!({"kind": "goto"}),
            json!({"kind": "goto", "x": 1.0}),
            json!({"kind": "goto", "pad": "   "}),
            json!({"kind": "goto", "pad": 12}),
            json!({"kind": "goto", "pad": "health", "x": 1.0, "z": 2.0}),
            json!({"kind": "goto", "target_id": target, "x": 1.0, "z": 2.0}),
            json!({"kind": "goto", "x": "bad", "z": 1.0}),
            json!({"kind": "objective", "pad": "health"}),
            json!({"kind": "cancel", "x": 1.0}),
            json!({"kind": "engage", "replan_if": "bad"}),
            json!({"kind": "engage", "replan_if": {"unknown": true}}),
            json!({"kind": "engage", "replan_if": {"lost_sight": "yes"}}),
            json!({"kind": "engage", "replan_if": {"hp_below": 0}}),
            json!({"kind": "engage", "replan_if": {"hp_below": 201}}),
        ] {
            let err = validate_intent_arguments(&bad).unwrap_err();
            assert!(err.starts_with("schema error:"), "bad={bad} -> {err}");
        }
    }

    #[test]
    fn intent_lifecycle_accept_replace_cancel_seq_fence_and_refusals() {
        let me = Uuid::from_u128(1);
        let foe = Uuid::from_u128(2);
        let hidden = Uuid::from_u128(3);
        let ally = Uuid::from_u128(4);

        // Pre-connection refusals: resuming, connection_error, disconnected, connecting.
        let mut s = ToolState::default();
        assert_eq!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut s)
                .response
                .result
                .unwrap()["isError"],
            json!(true)
        );
        s.resuming = true;
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut s)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("auto-resume")
        );
        s.resuming = false;
        s.connection_error = Some(crate::mcp::ConnectionError {
            code: "kicked".into(),
            message: "gone".into(),
        });
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut s)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("kicked")
        );
        s.connection_error = None;
        s.connected = true;
        s.player_id = Some(me);
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut s)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("connecting")
        );

        // Dead / unseated / round-ended refusals.
        let mut dead = seated_state(me, foe, 10, 0);
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut dead)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("dead")
        );
        dead.last_snapshot.as_mut().unwrap()["players"] =
            json!([actor_json(foe, "Foe", 10.0, 0.0, 100, json!({}))]);
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut dead)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("not seated")
        );
        dead.fragged_player = Some(me);
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut dead)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("dead")
        );

        let mut ended = seated_state(me, foe, 10, 100);
        ended.last_snapshot.as_mut().unwrap()["round_state"] = json!("Ended");
        assert!(
            handle_mcp_request(call("intent", json!({"kind": "engage"})), &mut ended)
                .response
                .result
                .unwrap()["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("round has ended")
        );

        // Semantic refusals on a live seated fighter: hidden target, ally target, unknown pad, out-of-bounds goto, non-sabotage objective.
        let mut state = seated_state(me, foe, 20, 100);
        state.last_snapshot.as_mut().unwrap()["players"]
            .as_array_mut()
            .unwrap()
            .extend([
                actor_json(hidden, "Ghost", 0.0, 0.0, 0, json!({"sense": "hidden"})),
                actor_json(ally, "Friend", 4.0, 0.0, 100, json!({"team": "union"})),
            ]);
        state.last_snapshot.as_mut().unwrap()["players"][0]["team"] = json!("union");
        state.last_snapshot.as_mut().unwrap()["players"][1]["team"] = json!("coalition");

        for (args, needle) in [
            (
                json!({"kind": "engage", "target_id": Uuid::from_u128(99)}),
                "not in the latest snapshot",
            ),
            (
                json!({"kind": "engage", "target_id": hidden}),
                "not a visible target",
            ),
            (
                json!({"kind": "engage", "target_id": ally}),
                "not a hostile fighter",
            ),
            (
                json!({"kind": "goto", "pad": "armor"}),
                "not currently perceived",
            ),
            (
                json!({"kind": "goto", "x": 99.0, "z": 0.0}),
                "outside map half_extent",
            ),
            (json!({"kind": "objective"}), "active Sabotage round"),
        ] {
            let res = handle_mcp_request(call("intent", args), &mut state)
                .response
                .result
                .unwrap();
            assert_eq!(res["isError"], json!(true));
            assert!(
                res["content"][0]["text"].as_str().unwrap().contains(needle),
                "expected '{needle}' in {res}"
            );
        }

        // Accept seq 2, reject stale seq 2 & seq 1, replace with seq 4, cancel, and verify brief + round_state.
        let acc = handle_mcp_request(
            call(
                "intent",
                json!({"kind": "engage", "seq": 2, "target_id": foe, "lease_ticks": 40}),
            ),
            &mut state,
        );
        assert_eq!(
            acc.response.result.as_ref().unwrap()["structuredContent"]["seq"],
            2
        );
        let stale = handle_mcp_request(
            call("intent", json!({"kind": "engage", "seq": 2})),
            &mut state,
        );
        assert_eq!(stale.response.result.unwrap()["isError"], json!(true));

        let (brief, brief_json) = observe_brief(&mut state);
        assert!(brief.contains("INTENT 2 engage target="));
        assert_eq!(brief_json["intent"]["status"], "running");

        let repl = handle_mcp_request(
            call(
                "intent",
                json!({"kind": "goto", "pad": "weapon.rail", "lease_ticks": 60}),
            ),
            &mut state,
        );
        assert_eq!(
            repl.response.result.as_ref().unwrap()["structuredContent"]["replaced_seq"],
            2
        );
        assert_eq!(
            repl.response.result.as_ref().unwrap()["structuredContent"]["seq"],
            3
        );
        assert!(state.recent_events.iter().any(|ev| {
            ev["event"] == "intent_ended" && ev["seq"] == 2 && ev["reason"] == "replaced"
        }));

        let rs = build_round_state_result(&state);
        assert_eq!(rs["intent"]["kind"], "goto");
        assert_eq!(rs["intent"]["pad"], "weapon.rail");

        // Cancel active intent queues stop Action::default() and emits intent_ended(cancelled).
        let cancel_out = handle_mcp_request(call("intent", json!({"kind": "cancel"})), &mut state);
        assert!(cancel_out.pending_action.is_some());
        assert_eq!(
            cancel_out.response.result.unwrap()["structuredContent"]["cancelled_seq"],
            3
        );
        // Second cancel when already idle sends no stop action.
        let cancel_idle = handle_mcp_request(call("intent", json!({"kind": "cancel"})), &mut state);
        assert!(cancel_idle.pending_action.is_none());
        assert!(observe_brief(&mut state).0.contains("ended=cancelled"));
    }

    #[test]
    fn intent_executor_replan_triggers_stale_policy_act_override_and_perception_honesty() {
        let me = Uuid::from_u128(10);
        let foe = Uuid::from_u128(20);
        let mut navigator = Navigator::default();

        // 1. Engage + replan_if.lost_sight + lease expiry -> stale self-defense -> idle when no foe.
        let mut state = seated_state(me, foe, 100, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({
                "kind": "engage",
                "target_id": foe,
                "lease_ticks": 20
            }))
            .unwrap(),
            &mut state,
        )
        .unwrap();

        let step1 = step_mcp_intent(&mut state, None, &mut navigator);
        match step1 {
            ExecutorStep::Send { action, source, .. } => {
                assert_eq!(source, ActionSource::Intent);
                assert!(action.fire && action.forward);
                assert_eq!(action.look_at.unwrap().player_id, Some(foe));
            }
            other => panic!("expected Send, got {other:?}"),
        }

        // Advance tick past lease_ticks (100 + 20 = 120): transitions to Stale, stops forward movement!
        state.last_snapshot.as_mut().unwrap()["tick"] = json!(120);
        let step_stale = step_mcp_intent(&mut state, None, &mut navigator);
        match step_stale {
            ExecutorStep::Send { action, source, .. } => {
                assert_eq!(source, ActionSource::Stale);
                assert!(!action.forward, "stale policy must stop routing forward");
                assert!(
                    action.fire,
                    "stale policy keeps engaging directly visible hostile"
                );
            }
            other => panic!("expected Stale Send, got {other:?}"),
        }
        assert!(state
            .recent_events
            .iter()
            .any(|ev| { ev["event"] == "intent_ended" && ev["reason"] == "expired" }));

        // When rival becomes hidden while Stale, executor falls back deterministically to idle Action::default()!
        state.last_snapshot.as_mut().unwrap()["tick"] = json!(121);
        state.last_snapshot.as_mut().unwrap()["players"][1]["sense"] = json!("hidden");
        let step_hidden = step_mcp_intent(&mut state, None, &mut navigator);
        match step_hidden {
            ExecutorStep::Send { action, source, .. } => {
                assert_eq!(source, ActionSource::Stale);
                assert!(!action.fire && !action.forward && action.look_at.is_none());
            }
            other => panic!("expected idle Stale Send, got {other:?}"),
        }

        // Raw `act` immediately suspends Stale intent and increments raw source count.
        let prev_gen = state.intent.generation;
        let act_res = handle_mcp_request(call("act", json!({"forward": true})), &mut state);
        assert!(act_res.pending_action.is_some());
        assert!(state.intent.active.is_none());
        assert!(state.intent.generation > prev_gen);
        assert_eq!(state.intent.sources.raw, 1);
        assert_eq!(state.intent.sources.intent, 1);
        assert_eq!(state.intent.sources.stale, 2);

        // 2. replan_if.lost_sight ends intent when target vanishes.
        let mut s_lost = seated_state(me, foe, 200, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({
                "kind": "engage",
                "target_id": foe,
                "replan_if": {"lost_sight": true}
            }))
            .unwrap(),
            &mut s_lost,
        )
        .unwrap();
        s_lost.last_snapshot.as_mut().unwrap()["tick"] = json!(201);
        s_lost.last_snapshot.as_mut().unwrap()["players"][1]["sense"] = json!("heard");
        s_lost.last_snapshot.as_mut().unwrap()["players"][1]["heard_at"] = json!([10.0, 1.5, 0.0]);
        let ended = step_mcp_intent(&mut s_lost, None, &mut navigator);
        assert!(matches!(
            ended,
            ExecutorStep::Ended {
                reason: "target_lost",
                ..
            }
        ));

        // 3. replan_if.hp_below ends intent when HP drops below threshold.
        let mut s_hp = seated_state(me, foe, 300, 80);
        apply_intent_request(
            validate_intent_arguments(&json!({
                "kind": "engage",
                "replan_if": {"hp_below": 50}
            }))
            .unwrap(),
            &mut s_hp,
        )
        .unwrap();
        s_hp.last_snapshot.as_mut().unwrap()["tick"] = json!(301);
        s_hp.last_snapshot.as_mut().unwrap()["players"][0]["hp"] = json!(40);
        let ended = step_mcp_intent(&mut s_hp, None, &mut navigator);
        assert!(matches!(
            ended,
            ExecutorStep::Ended {
                reason: "hp_below",
                ..
            }
        ));

        // 4. Goto reached & blocked triggers using real Navigation.
        let sim = GameState::with_map(MapKind::ArenaDuel, false);
        let nav = sim.map.navigation();
        let mut s_goto = seated_state(me, foe, 400, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({
                "kind": "goto",
                "x": 8.0,
                "z": 0.0,
                "replan_if": {"reached": true, "blocked": true}
            }))
            .unwrap(),
            &mut s_goto,
        )
        .unwrap();
        let moving = step_mcp_intent(&mut s_goto, Some(nav), &mut navigator);
        match moving {
            ExecutorStep::Send { action, source, .. } => {
                assert_eq!(source, ActionSource::Intent);
                assert!(action.forward || action.left || action.right);
                assert!(action.look_at.is_some() || action.yaw.is_some());
            }
            other => panic!("expected Goto Send, got {other:?}"),
        }
        // Stall at (0, 0) for BLOCKED_STALL_TICKS ticks -> blocked trigger fires!
        s_goto.last_snapshot.as_mut().unwrap()["tick"] = json!(400 + BLOCKED_STALL_TICKS);
        let blocked = step_mcp_intent(&mut s_goto, Some(nav), &mut navigator);
        assert!(matches!(
            blocked,
            ExecutorStep::Ended {
                reason: "blocked",
                ..
            }
        ));

        // Reached trigger fires when within GOTO_REACHED_RADIUS.
        let mut s_reach = seated_state(me, foe, 500, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({"kind": "goto", "x": 1.0, "z": 0.0})).unwrap(),
            &mut s_reach,
        )
        .unwrap();
        s_reach.last_snapshot.as_mut().unwrap()["tick"] = json!(501);
        let reached = step_mcp_intent(&mut s_reach, Some(nav), &mut navigator);
        assert!(matches!(
            reached,
            ExecutorStep::Ended {
                reason: "reached",
                ..
            }
        ));

        // 5. Death, round end, owner mismatch, and disconnect all fence cleanly.
        let mut s_fence = seated_state(me, foe, 600, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({"kind": "engage"})).unwrap(),
            &mut s_fence,
        )
        .unwrap();
        s_fence.player_id = Some(Uuid::from_u128(999));
        assert!(matches!(
            step_mcp_intent(&mut s_fence, None, &mut navigator),
            ExecutorStep::Idle
        ));
        assert!(s_fence.intent.active.is_none());

        let mut s_die = seated_state(me, foe, 700, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({"kind": "engage"})).unwrap(),
            &mut s_die,
        )
        .unwrap();
        s_die.last_snapshot.as_mut().unwrap()["players"][0]["hp"] = json!(0);
        assert!(matches!(
            step_mcp_intent(&mut s_die, None, &mut navigator),
            ExecutorStep::Ended {
                reason: "died",
                stop_action: None,
                ..
            }
        ));

        let mut s_end = seated_state(me, foe, 800, 100);
        apply_intent_request(
            validate_intent_arguments(&json!({"kind": "engage"})).unwrap(),
            &mut s_end,
        )
        .unwrap();
        s_end.last_snapshot.as_mut().unwrap()["round_state"] = json!("Ended");
        assert!(matches!(
            step_mcp_intent(&mut s_end, None, &mut navigator),
            ExecutorStep::Ended {
                reason: "round_ended",
                ..
            }
        ));

        // 6. Sabotage objective intent uses shared Sabotage controller.
        let mut sab_sim = GameState::with_map(MapKind::Sector9, false);
        sab_sim.apply_config(MatchConfig {
            rules: RuleSet::new(GameMode::Sabotage, &[], false).unwrap(),
            ..MatchConfig::default()
        });
        sab_sim.add_player(me, "Carrier".into(), Role::Agent);
        sab_sim.add_player(foe, "Defender".into(), Role::Agent);
        sab_sim.start_round();
        let mut s_sab = ToolState::default();
        ingest_server_text(
            &mut s_sab,
            &serde_json::to_string(&ServerMessage::Welcome {
                player_id: Some(me),
                role: Role::Agent,
                mode_name: "Sabotage".into(),
                playlist: "Warehouse".into(),
                resume: None,
                body: Some(protocol::BodyKind::Human),
                duck: true,
                fun_metrics: false,
                world_presentation: false,
            })
            .unwrap(),
        )
        .unwrap();
        ingest_server_text(
            &mut s_sab,
            &serde_json::to_string(&sab_sim.map_info()).unwrap(),
        )
        .unwrap();
        ingest_server_text(
            &mut s_sab,
            &serde_json::to_string(&ServerMessage::Snapshot(sab_sim.snapshot())).unwrap(),
        )
        .unwrap();
        apply_intent_request(
            validate_intent_arguments(&json!({"kind": "objective"})).unwrap(),
            &mut s_sab,
        )
        .unwrap();
        let sab_step = step_mcp_intent(&mut s_sab, Some(sab_sim.map.navigation()), &mut navigator);
        assert!(matches!(
            sab_step,
            ExecutorStep::Send {
                source: ActionSource::Intent,
                ..
            }
        ));
    }
}
