//! MCP request dispatch for observation, controls, party readiness and session tools.
//! (and initialize / tools/list).
//! Kept free of stdin/WebSocket I/O so behavioral unit tests can cover the real tool paths.

use localexception_server::protocol::{self as protocol, Action, Speak};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
pub struct McpRequest {
    pub jsonrpc: String,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct McpResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<McpError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct McpError {
    pub code: i32,
    pub message: String,
}

/// Mirrored speak cooldown (~3s at 20 Hz). Same as server SPEAK_COOLDOWN_TICKS.
pub const SPEAK_COOLDOWN_TICKS: u64 = 60;

/// Retained admission/transport failure, independent of the drainable event log.
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionError {
    pub code: String,
    pub message: String,
}

/// Server error codes that are final kicks or admission refusals and must never
/// trigger automatic session resume.
pub fn is_final_disconnect_code(code: &str) -> bool {
    matches!(
        code,
        "idle_timeout"
            | "rate_limited"
            | "malformed"
            | "address_banned"
            | "address_not_allowed"
            | "venue_kick"
            | "duel_seat_passed"
            | "server_shutdown"
            | "resume_rejected"
            | "party_full"
            | "match_full"
            | "unsupported_gameplay"
            | "unsupported_geometry"
            | "join_rejected"
    )
}

/// In-memory resume token scoped strictly to the issuing server URL.
/// Never written to disk and always redacted from Debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct ResumeSlot {
    pub server_url: String,
    token: String,
}

impl std::fmt::Debug for ResumeSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResumeSlot")
            .field("server_url", &self.server_url)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl ResumeSlot {
    pub fn new(server_url: String, token: String) -> Self {
        Self { server_url, token }
    }

    pub fn token_for(&self, server_url: &str) -> Option<&str> {
        (self.server_url == server_url && !self.token.is_empty()).then_some(self.token.as_str())
    }
}

/// In-memory MCP tool state mirrored from the WebSocket receive loop.
#[derive(Debug, Clone)]
pub struct ToolState {
    pub last_snapshot: Option<Value>,
    pub loadout: Option<protocol::LoadoutState>,
    pub aim: Option<protocol::AimState>,
    pub record: Option<protocol::PlayerRecord>,
    pub mission: localexception_server::mission::MissionClient,
    pub recent_events: Vec<Value>,
    /// Monotonic sequence number for each retained entry in `recent_events`.
    pub recent_event_seqs: Vec<u64>,
    /// Next sequence number to assign on `push_recent_event` (1-indexed).
    pub next_event_seq: u64,
    /// Highest event sequence evicted by the 50-event / 32 KiB ring caps.
    pub evicted_through_seq: u64,
    /// Highest event sequence explicitly cleared by `get_events(clear: true)`.
    pub cleared_through_seq: u64,
    /// Dropped requests to name on the next brief, then forget.
    pub ignored_notices: Vec<Value>,
    pub player_id: Option<Uuid>,
    /// A server frag survives get_events drains until this seat returns.
    pub fragged_player: Option<Uuid>,
    /// Tick of last MCP speak that was accepted for send (rate-limit honesty).
    pub last_speak_tick: Option<u64>,
    /// True after Welcome / successful join; false after leave or before join.
    pub connected: bool,
    pub connection_error: Option<ConnectionError>,
    /// Current target server URL, used to scope in-memory resume tokens.
    pub server_url: Option<String>,
    /// In-memory resume token issued by `server_url`. Never persisted or logged.
    pub resume_slot: Option<ResumeSlot>,
    /// True while auto-resume is actively reconnecting after a transient drop.
    pub resuming: bool,
    /// Number of successful auto-resumes during this adapter session.
    pub resume_count: u64,
    /// Total auto-resume reconnect attempts made during this adapter session.
    pub resume_attempts: u64,
    /// Display name from `--name` / `LOCALEXCEPTION_AGENT_NAME` (join reuses when args omit name).
    pub default_name: String,
    /// Name used for the current joined session.
    pub session_name: Option<String>,
    /// The arena's shape, from the server's MapInfo: bounds and the solids
    /// that block movement and shots. An agent needs it to tell a clear shot
    /// from a wall. Sent once on join, and again when the map changes.
    pub map: Option<Value>,
    /// Body the next Hello requests: `--body` at start, or the last `join`
    /// that named one. A resumed or already admitted pawn keeps its own.
    pub body: protocol::BodyKind,
    /// Look and accent the next Hello asks for: the last `join` that named
    /// one. `None` lets the server assign the least-worn look.
    pub dress: Option<protocol::Dress>,
    /// What the joined fighter has seen of the pads, for `observe`.
    pub pads: crate::pads::PadView,
    /// Hello as a spectator that never fights (`mcp --watch`): a caster's
    /// booth seat. `join` turns it into a fighter.
    pub watch: bool,
    /// The newest booth facts (`spectator_facts`), kept only while this
    /// session holds no fighter. The server sends them to nobody else.
    pub booth: Option<Value>,
    /// The last world the server sent, so a snapshot delta can be applied.
    pub world: protocol::WorldReader,
    /// The Welcome said this host keeps fun metrics: match-level tallies,
    /// never a callsign or id, shredded after 67 days.
    pub fun_metrics: bool,
    /// Per-round facts accumulated strictly from messages delivered to this socket.
    pub round_log: crate::debrief::RoundLog,
    /// Latest match debrief built at `RoundEnd` or `leave`, kept in `round_state`
    /// until the next round or session starts.
    pub latest_debrief: Option<crate::debrief::RenderedDebrief>,
    /// Leased 20 Hz intent handoff state and per-round action source counters.
    pub intent: crate::intent::IntentState,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            last_snapshot: None,
            loadout: None,
            aim: None,
            record: None,
            mission: Default::default(),
            recent_events: Vec::new(),
            recent_event_seqs: Vec::new(),
            next_event_seq: 1,
            evicted_through_seq: 0,
            cleared_through_seq: 0,
            ignored_notices: Vec::new(),
            player_id: None,
            fragged_player: None,
            last_speak_tick: None,
            connected: false,
            connection_error: None,
            server_url: None,
            resume_slot: None,
            resuming: false,
            resume_count: 0,
            resume_attempts: 0,
            default_name: "MCP Agent".to_string(),
            session_name: None,
            map: None,
            body: protocol::BodyKind::Human,
            dress: None,
            pads: crate::pads::PadView::default(),
            watch: false,
            booth: None,
            world: protocol::WorldReader::new(),
            fun_metrics: false,
            round_log: crate::debrief::RoundLog::default(),
            latest_debrief: None,
            intent: crate::intent::IntentState::default(),
        }
    }
}

impl ToolState {
    /// Return the in-memory resume token only when scoped to `server_url`.
    pub fn resume_token_for(&self, server_url: &str) -> Option<&str> {
        self.resume_slot
            .as_ref()
            .and_then(|slot| slot.token_for(server_url))
    }

    /// Clear buffered events during a fresh connect without rewinding monotonic cursors.
    pub fn clear_event_buffer_for_new_session(&mut self) {
        let last = last_event_seq(self);
        self.cleared_through_seq = self.cleared_through_seq.max(last);
        self.recent_events.clear();
        self.recent_event_seqs.clear();
    }
}

/// Outcome of handling one MCP request.
/// `pending_action` is set when `act` validated; `pending_speak` when `speak` validated.
/// `pending_join` / `pending_leave` drive WebSocket Hello reconnect / clean disconnect in main.
#[derive(Debug)]
pub struct HandleOutcome {
    pub response: McpResponse,
    /// False for a JSON-RPC notification (no `id`). The caller writes nothing.
    pub respond: bool,
    pub pending_action: Option<Action>,
    pub pending_mission_ready: Option<protocol::MissionReady>,
    pub pending_mission_continue: Option<protocol::MissionContinue>,
    pub pending_speak: Option<Speak>,
    pub pending_join: Option<String>,
    pub pending_leave: bool,
}

fn empty_outcome(response: McpResponse) -> HandleOutcome {
    HandleOutcome {
        response,
        respond: true,
        pending_action: None,
        pending_mission_ready: None,
        pending_mission_continue: None,
        pending_speak: None,
        pending_join: None,
        pending_leave: false,
    }
}

fn silent_outcome() -> HandleOutcome {
    empty_outcome(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: Value::Null,
        result: None,
        error: None,
    })
    .silence()
}

impl HandleOutcome {
    fn silence(mut self) -> Self {
        self.respond = false;
        self
    }
}

const ACT_ALLOWED_KEYS: &[&str] = &[
    "forward",
    "back",
    "left",
    "right",
    "jump",
    "dodge",
    "again",
    "vote",
    "duck",
    "turn_left",
    "turn_right",
    "fire",
    "interact",
    "throw_grenade",
    "place_mine",
    "place_remote_mine",
    "trigger_remote_mines",
    "weapon_swap",
    "seat",
    "look_at",
];

const LOOK_AT_ALLOWED_KEYS: &[&str] = &["x", "y", "z", "player_id"];

const JOIN_ALLOWED_KEYS: &[&str] = &["name", "body", "look", "accent"];

fn validate_mission_ready(
    arguments: Value,
    state: &ToolState,
) -> Result<Option<protocol::MissionReady>, String> {
    let ready: protocol::MissionReady = serde_json::from_value(arguments)
        .map_err(|error| format!("schema error: invalid mission readiness: {error}"))?;
    let mission = state
        .mission
        .state
        .as_ref()
        .ok_or("No current mission; observe first")?;
    if !state.connected || state.player_id.is_none() {
        return Err("Mission readiness requires a connected participant".into());
    }
    if ready.id != mission.id
        || ready.attempt != mission.attempt
        || mission.phase == protocol::MissionPhase::Departed
    {
        return Err("Mission readiness does not match the active attempt; observe again".into());
    }
    let member = mission
        .party
        .iter()
        .find(|member| Some(member.id) == state.player_id)
        .ok_or("Not a member of this mission party")?;
    Ok((!member.ready).then_some(ready))
}

fn optional_flag(arguments: &Value, tool: &str, key: &str) -> Result<bool, String> {
    match arguments.get(key) {
        None => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(format!(
            "schema error: {tool} field '{key}' must be a boolean"
        )),
    }
}

fn events_params(arguments: &Value) -> Result<(Option<u64>, bool), String> {
    if arguments.is_null() {
        return Ok((None, false));
    }
    let obj = arguments
        .as_object()
        .ok_or("schema error: get_events arguments must be an object")?;
    if let Some(key) = obj
        .keys()
        .find(|key| !matches!(key.as_str(), "clear" | "since"))
    {
        return Err(format!("schema error: unknown get_events field '{key}'"));
    }
    let since = match obj.get("since") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .ok_or("schema error: get_events field 'since' must be a non-negative integer")?,
        ),
    };
    let clear = optional_flag(arguments, "get_events", "clear")?;
    Ok((since, clear))
}

/// Validate MCP `act` arguments. Empty/missing args are OK (all defaults).
/// Reject unknown keys and wrong types before queuing any part of the action.
pub fn validate_act_arguments(arguments: &Value) -> Result<Action, String> {
    if arguments.is_null() {
        return Ok(Action::default());
    }

    let obj = match arguments.as_object() {
        Some(o) => o,
        None => return Err("schema error: act arguments must be an object".to_string()),
    };

    let mut unknowns: Vec<&str> = obj
        .keys()
        .filter(|k| !ACT_ALLOWED_KEYS.contains(&k.as_str()))
        .map(|k| k.as_str())
        .collect();
    unknowns.sort();
    if !unknowns.is_empty() {
        let listed = unknowns
            .iter()
            .map(|k| format!("'{}'", k))
            .collect::<Vec<_>>()
            .join(", ");
        if unknowns.len() == 1 {
            return Err(format!("schema error: unknown act field {}", listed));
        }
        return Err(format!("schema error: unknown act fields {}", listed));
    }

    let weapon_swap = if let Some(v) = obj.get("weapon_swap") {
        let s = v
            .as_str()
            .ok_or_else(|| "schema error: weapon_swap must be a string".to_string())?;
        Some(
            protocol::WeaponType::ALL
                .into_iter()
                .find(|weapon| serde_json::to_value(weapon).is_ok_and(|wire| wire == *v))
                .ok_or_else(|| format!("schema error: unsupported weapon_swap wire ID '{s}'"))?,
        )
    } else {
        None
    };

    let bool_field = |key| optional_flag(arguments, "act", key);

    let look_at = if let Some(v) = obj.get("look_at") {
        let look_obj = v
            .as_object()
            .ok_or_else(|| "schema error: look_at must be an object".to_string())?;
        let mut unknowns: Vec<&str> = look_obj
            .keys()
            .filter(|k| !LOOK_AT_ALLOWED_KEYS.contains(&k.as_str()))
            .map(|k| k.as_str())
            .collect();
        unknowns.sort();
        if !unknowns.is_empty() {
            let listed = unknowns
                .iter()
                .map(|k| format!("'{}'", k))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!("schema error: unknown look_at field(s) {}", listed));
        }

        let num_field = |key: &str| -> Result<Option<f32>, String> {
            match look_obj.get(key) {
                None => Ok(None),
                Some(val) => val
                    .as_f64()
                    .map(|n| n as f32)
                    .filter(|n| n.is_finite())
                    .map(Some)
                    .ok_or_else(|| {
                        format!("schema error: look_at.{} must be a finite f32 number", key)
                    }),
            }
        };
        let player_id = match look_obj.get("player_id") {
            None => None,
            Some(val) => {
                let s = val.as_str().ok_or_else(|| {
                    "schema error: look_at.player_id must be a uuid string".to_string()
                })?;
                Some(Uuid::parse_str(s).map_err(|_| {
                    format!(
                        "schema error: look_at.player_id must be a valid uuid, got '{}'",
                        s
                    )
                })?)
            }
        };
        let x = num_field("x")?;
        let y = num_field("y")?;
        let z = num_field("z")?;
        if player_id.is_none() && (x.is_none() || z.is_none()) {
            return Err("schema error: look_at requires player_id or both x and z".to_string());
        }
        Some(protocol::LookAt { x, y, z, player_id })
    } else {
        None
    };

    Ok(Action {
        seat: match obj.get("seat") {
            None => None,
            Some(value) => Some(match value.as_str() {
                Some("driver") => protocol::VehicleSeat::Driver,
                Some("gunner") => protocol::VehicleSeat::Gunner,
                _ => return Err("schema error: seat must be driver|gunner".into()),
            }),
        },
        forward: bool_field("forward")?,
        back: bool_field("back")?,
        left: bool_field("left")?,
        right: bool_field("right")?,
        turn_left: bool_field("turn_left")?,
        turn_right: bool_field("turn_right")?,
        fire: bool_field("fire")?,
        jump: bool_field("jump")?,
        dodge: bool_field("dodge")?,
        duck: bool_field("duck")?,
        again: bool_field("again")?,
        vote: match obj.get("vote") {
            None => None,
            Some(value) => Some(
                value
                    .as_u64()
                    .and_then(|id| u32::try_from(id).ok())
                    .filter(|id| *id >= 1)
                    .ok_or(
                        "schema error: vote must be a map_id from round_state.podium.vote.options",
                    )?,
            ),
        },
        interact: bool_field("interact")?,
        throw_grenade: bool_field("throw_grenade")?,
        place_mine: bool_field("place_mine")?,
        // Agents keep the single ammunition count. The schema refuses reload.
        reload: false,
        place_remote_mine: bool_field("place_remote_mine")?,
        trigger_remote_mines: bool_field("trigger_remote_mines")?,
        weapon_swap,
        look_at,
        // MCP agents aim with look_at and the turn bits; they do not own a
        // facing and do not predict, so absolute angles and seq are unset.
        // They aim at present server state, so they report no view tick and
        // the schema refuses one.
        yaw: None,
        pitch: None,
        seq: None,
        view_tick: None,
    })
}

pub const SPEAK_MAX_CHARS: usize = 80;

/// Validate MCP `speak` arguments. Returns a Speak payload or a clear schema error.
pub fn validate_speak_arguments(arguments: &Value) -> Result<Speak, String> {
    let obj = match arguments.as_object() {
        Some(o) => o,
        None => return Err("schema error: speak arguments must be an object".to_string()),
    };

    let mut unknowns: Vec<&str> = obj
        .keys()
        .filter(|k| k.as_str() != "text")
        .map(|k| k.as_str())
        .collect();
    unknowns.sort();
    if !unknowns.is_empty() {
        let listed = unknowns
            .iter()
            .map(|k| format!("'{}'", k))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!("schema error: unknown speak field(s) {}", listed));
    }

    let text_val = obj
        .get("text")
        .ok_or_else(|| "schema error: speak requires 'text'".to_string())?;
    let raw = text_val
        .as_str()
        .ok_or_else(|| "schema error: speak.text must be a string".to_string())?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("schema error: speak.text must be non-empty".to_string());
    }
    if trimmed.chars().count() > SPEAK_MAX_CHARS {
        return Err(format!(
            "schema error: speak.text max length is {} characters",
            SPEAK_MAX_CHARS
        ));
    }
    if trimmed.chars().any(protocol::text_char_blocks) {
        return Err(
            "schema error: speak.text must not contain control characters or hidden marks"
                .to_string(),
        );
    }

    Ok(Speak {
        text: trimmed.to_string(),
    })
}

/// Validate MCP `join` arguments. Optional `name`; otherwise reuse default_name.
/// Optional `join.body`: one allowlisted id, never a path or model name.
pub fn validate_join_body(arguments: &Value) -> Result<Option<protocol::BodyKind>, String> {
    match arguments.get("body") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => serde_json::from_value(value.clone())
            .map(Some)
            .map_err(|_| "schema error: join.body must be \"human\" or \"synthetic\"".to_string()),
    }
}

/// Optional `join.look` and `join.accent`: roster indices the server
/// checks again. `None` when neither is named.
pub fn validate_join_dress(arguments: &Value) -> Result<Option<protocol::Dress>, String> {
    let mut request = serde_json::Map::new();
    for key in ["look", "accent"] {
        match arguments.get(key) {
            None | Some(Value::Null) => {}
            Some(value) => {
                request.insert(key.into(), value.clone());
            }
        }
    }
    if request.is_empty() {
        return Ok(None);
    }
    serde_json::from_value(Value::Object(request))
        .map(Some)
        .map_err(|_| {
            format!(
                "schema error: join.look must be 0 to {} and join.accent 0 to {}",
                protocol::HUMAN_LOOKS.max(protocol::SYNTHETIC_LOOKS) - 1,
                protocol::ACCENTS - 1
            )
        })
}

pub fn validate_join_arguments(arguments: &Value, default_name: &str) -> Result<String, String> {
    if arguments.is_null() {
        return Ok(default_name.to_string());
    }

    let obj = match arguments.as_object() {
        Some(o) => o,
        None => return Err("schema error: join arguments must be an object".to_string()),
    };

    let mut unknowns: Vec<&str> = obj
        .keys()
        .filter(|k| !JOIN_ALLOWED_KEYS.contains(&k.as_str()))
        .map(|k| k.as_str())
        .collect();
    unknowns.sort();
    if !unknowns.is_empty() {
        let listed = unknowns
            .iter()
            .map(|k| format!("'{}'", k))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!("schema error: unknown join field(s) {}", listed));
    }

    match obj.get("name") {
        None => Ok(default_name.to_string()),
        Some(v) if v.is_null() => Ok(default_name.to_string()),
        Some(v) => {
            let s = v
                .as_str()
                .ok_or_else(|| "schema error: join.name must be a string".to_string())?;
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err("schema error: join.name must be non-empty".to_string());
            }
            Ok(trimmed.to_string())
        }
    }
}

/// Validate MCP `leave` / `round_state` arguments: empty object or null only.
pub fn validate_no_arg_tool(tool: &str, arguments: &Value) -> Result<(), String> {
    if arguments.is_null() {
        return Ok(());
    }
    let obj = match arguments.as_object() {
        Some(o) => o,
        None => {
            return Err(format!(
                "schema error: {} arguments must be an object",
                tool
            ))
        }
    };
    if !obj.is_empty() {
        let mut keys: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
        keys.sort();
        let listed = keys
            .iter()
            .map(|k| format!("'{}'", k))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "schema error: {} takes no fields; unknown field(s) {}",
            tool, listed
        ));
    }
    Ok(())
}

/// A joined fighter sees pads through its own eyes; a booth spectator that
/// never joined keeps the live pad view.
fn joined_fighter(state: &ToolState) -> bool {
    let Some(id) = state.player_id.map(|id| id.to_string()) else {
        return false;
    };
    state
        .last_snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.get("players"))
        .and_then(Value::as_array)
        .is_some_and(|players| {
            players
                .iter()
                .any(|player| player.get("id").and_then(Value::as_str) == Some(id.as_str()))
        })
}

fn waiting_after_frag(state: &ToolState) -> bool {
    state.connected && state.player_id.is_some() && state.fragged_player == state.player_id
}

pub fn build_observe_result(state: &ToolState) -> Value {
    if let Some(error) = &state.connection_error {
        return serde_json::json!({
            "status": "disconnected", "connection_error": error,
            "message": error.message, "self_player_id": null,
            "recent_events": state.recent_events,
        });
    }
    match state.last_snapshot.as_ref() {
        Some(snapshot) => {
            let mut observation = snapshot.clone();
            if let Some(obj) = observation.as_object_mut() {
                if waiting_after_frag(state) && !joined_fighter(state) {
                    obj.insert("self_status".into(), Value::from("dead"));
                }
                obj.insert(
                    "recent_events".to_string(),
                    serde_json::json!(state.recent_events.clone()),
                );
                obj.insert(
                    "self_player_id".to_string(),
                    serde_json::json!(state.player_id.map(|id| id.to_string())),
                );
                if let Some(map) = state.map.as_ref() {
                    obj.insert("map".to_string(), map.clone());
                }
                if joined_fighter(state) {
                    if let Some(pickups) = obj.get_mut("pickups") {
                        state.pads.redact(pickups);
                    }
                }
                if let Some(loadout) = state.loadout.as_ref() {
                    obj.insert("loadout".into(), serde_json::json!(loadout));
                }
                if let Some(aim) = state.aim.as_ref() {
                    obj.insert("aim".into(), serde_json::json!(aim));
                }
                if let Some(record) = state.record.as_ref() {
                    obj.insert("record".into(), serde_json::json!(record));
                }
                if let Some(mission) = state.mission.state.as_ref() {
                    obj.insert("mission".into(), serde_json::json!(mission));
                }
            }
            observation
        }
        None => serde_json::json!({
            "status": "connecting",
            "message": "Waiting for first snapshot from server",
            "self_player_id": state.player_id.map(|id| id.to_string()),
            "recent_events": state.recent_events.clone()
        }),
    }
}

pub fn last_event_seq(state: &ToolState) -> u64 {
    state.next_event_seq.saturating_sub(1)
}

pub fn events_dropped_since(state: &ToolState, since: u64) -> u64 {
    let effective_since = since.max(state.cleared_through_seq);
    state.evicted_through_seq.saturating_sub(effective_since)
}

#[cfg(test)]
pub fn build_get_events_result(state: &mut ToolState, clear: bool) -> Value {
    build_get_events_result_since(state, None, clear)
}

pub fn build_get_events_result_since(
    state: &mut ToolState,
    since: Option<u64>,
    clear: bool,
) -> Value {
    let cursor = since.unwrap_or(0);
    let dropped = events_dropped_since(state, cursor);
    let next_cursor = last_event_seq(state);
    let mut events_out = Vec::new();
    let mut any_truncated = false;
    for (index, ev) in state.recent_events.iter().enumerate() {
        let seq = state
            .recent_event_seqs
            .get(index)
            .copied()
            .unwrap_or((index + 1) as u64);
        if seq <= cursor {
            continue;
        }
        let mut item = match ev {
            Value::Object(map) => {
                let mut cloned = map.clone();
                cloned.insert("seq".to_string(), Value::from(seq));
                Value::Object(cloned)
            }
            other => serde_json::json!({
                "seq": seq,
                "value": other,
            }),
        };
        if item.get("truncated").and_then(Value::as_bool) == Some(true) {
            any_truncated = true;
        } else if let Some(obj) = item.as_object_mut() {
            obj.remove("truncated");
        }
        events_out.push(item);
    }
    if clear {
        state.cleared_through_seq = state.cleared_through_seq.max(next_cursor);
        state.recent_events.clear();
        state.recent_event_seqs.clear();
    }
    let structured = serde_json::json!({
        "events": events_out,
        "next_cursor": next_cursor,
        "dropped": dropped,
        "truncated": any_truncated,
    });
    let text = format!(
        "Recent events (next_cursor={}, dropped={}, truncated={}): {}",
        next_cursor,
        dropped,
        any_truncated,
        serde_json::to_string_pretty(&structured["events"]).unwrap_or_else(|_| "[]".to_string())
    );
    tool_text_result(text, structured)
}

fn build_tool_debrief(state: &ToolState, trigger: &'static str) -> crate::debrief::RenderedDebrief {
    crate::debrief::build_debrief(&crate::debrief::DebriefInput {
        trigger,
        player_id: state.player_id,
        session_name: state.session_name.as_deref(),
        record: state.record.as_ref(),
        last_snapshot: state.last_snapshot.as_ref(),
        map: state.map.as_ref(),
        log: &state.round_log,
    })
}

fn refresh_round_end_debrief(state: &mut ToolState) {
    if state.player_id.is_none() && state.record.is_none() {
        return;
    }
    let rendered = build_tool_debrief(state, "round_end");
    let updated_event = rendered.event.clone();
    let round = rendered.round;
    state.latest_debrief = Some(rendered);
    if let Some(slot) = state.recent_events.iter_mut().rev().find(|ev| {
        ev.get("event").and_then(Value::as_str) == Some("round_debrief")
            && ev.get("trigger").and_then(Value::as_str) == Some("round_end")
            && (round.is_none()
                || ev.get("round").and_then(Value::as_u64).map(|r| r as u32) == round)
    }) {
        *slot = updated_event;
    }
}

fn snap_field(snap: Option<&Value>, key: &str) -> Value {
    snap.and_then(|s| s.get(key))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Round summary from last snapshot + recent round_start / round_end (no observe scrape).
pub fn build_round_state_result(state: &ToolState) -> Value {
    let snap = state.last_snapshot.as_ref();
    let mut round_number = Value::Null;
    let mut last_round_start = Value::Null;
    let mut last_round_end = Value::Null;

    for ev in state.recent_events.iter().rev() {
        match ev.get("event").and_then(|e| e.as_str()) {
            Some("round_start") if last_round_start.is_null() => {
                last_round_start = ev.clone();
                if let Some(n) = ev.get("round_number") {
                    round_number = n.clone();
                }
            }
            Some("round_end") if last_round_end.is_null() => {
                last_round_end = ev.clone();
            }
            _ => {}
        }
    }

    // Prefer live snapshot mode/host/pressure; fall back to last round_start fields.
    let mode_name = match snap_field(snap, "mode_name") {
        Value::Null => last_round_start
            .get("mode_name")
            .cloned()
            .unwrap_or(Value::Null),
        other => other,
    };
    let host_line = match snap_field(snap, "host_line") {
        Value::Null => last_round_end
            .get("host_line")
            .cloned()
            .or_else(|| last_round_start.get("host_line").cloned())
            .unwrap_or(Value::Null),
        other => other,
    };
    let frag_limit = match snap_field(snap, "frag_limit") {
        Value::Null => last_round_start
            .get("frag_limit")
            .cloned()
            .unwrap_or(Value::Null),
        other => other,
    };
    // Prefer Snapshot MVP while Ended (mid-join); fall back to buffered round_end.
    let mvp = match snap_field(snap, "mvp") {
        Value::Null => last_round_end.get("mvp").cloned().unwrap_or(Value::Null),
        other => other,
    };
    let mvp_frags = match snap_field(snap, "mvp_frags") {
        Value::Null => last_round_end
            .get("mvp_frags")
            .cloned()
            .unwrap_or(Value::Null),
        other => other,
    };

    let map_id = snap_field(snap, "map_id");
    let map_name = snap_field(snap, "map_name");
    // The arena's rule set arrives once in map_info; a round_start repeats it.
    let rules = state
        .map
        .as_ref()
        .and_then(|map| map.get("rules"))
        .cloned()
        .or_else(|| last_round_start.get("rules").cloned())
        .unwrap_or(Value::Null);
    let me = state.player_id.and_then(|id| {
        snap.and_then(|s| s.get("players"))
            .and_then(Value::as_array)
            .and_then(|players| {
                players
                    .iter()
                    .find(|p| p.get("id").and_then(Value::as_str) == Some(&id.to_string()))
            })
    });
    let self_team = me
        .and_then(|p| p.get("team"))
        .cloned()
        .unwrap_or(Value::Null);
    let self_lives = me
        .and_then(|p| p.get("lives"))
        .cloned()
        .unwrap_or(Value::Null);
    let self_body = me
        .and_then(|p| p.get("body"))
        .cloned()
        .unwrap_or(Value::Null);
    let sabotage_map = state
        .map
        .as_ref()
        .and_then(|map| map.get("sabotage"))
        .cloned()
        .unwrap_or(Value::Null);
    let (sabotage_objective, self_callout) = sabotage_guidance(state, me, &sabotage_map);

    serde_json::json!({
        "connected": state.connected,
        "connection_error": state.connection_error,
        "self_player_id": state.player_id.map(|id| id.to_string()),
        "session_name": state.session_name,
        "round_state": snap_field(snap, "round_state"),
        "round_number": round_number,
        "round_time_left": snap_field(snap, "round_time_left"),
        // The clock stopped level: the next score wins. Omitted on the wire
        // when false, so a missing field reads false here.
        "sudden_death": snap
            .and_then(|s| s.get("sudden_death"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        "frag_limit": frag_limit,
        "mode_name": mode_name,
        "playlist": snap_field(snap, "playlist"),
        "host_line": host_line,
        "pressure": snap_field(snap, "pressure"),
        "mvp": mvp,
        "mvp_frags": mvp_frags,
        // Between rounds: who has pressed again, how many the room waits
        // for, and a Duel's series. Null mid-round.
        "podium": snap_field(snap, "podium"),
        "map_id": map_id,
        "map_name": map_name,
        "rules": rules,
        "team_scores": snap_field(snap, "team_scores"),
        "flags": snap_field(snap, "flags"),
        "capture_scores": snap_field(snap, "capture_scores"),
        "capture_limit": snap_field(snap, "capture_limit"),
        "sabotage": snap_field(snap, "sabotage"),
        "sabotage_map": sabotage_map,
        "sabotage_objective": sabotage_objective,
        "self_callout": self_callout,
        "self_team": self_team,
        "self_lives": self_lives,
        "self_body": self_body,
        // The host keeps fun metrics (match-level tallies, shredded after 67
        // days), as its Welcome said. False when it keeps nothing.
        "fun_metrics": state.fun_metrics,
        // The booth: live pad clocks, the Custody Plate, sprees and open
        // multikill chains. Present only for a session that watches and
        // never fights (`mcp --watch`); null for a fighter.
        "booth": if state.player_id.is_none() {
            state.booth.clone().unwrap_or(Value::Null)
        } else {
            Value::Null
        },
        "last_round_start": last_round_start,
        "last_round_end": last_round_end,
        "resumes": state.resume_count,
        "resume_attempts": state.resume_attempts,
        "resuming": state.resuming,
        "resume_armed": state.resume_slot.is_some(),
        "debrief": state
            .latest_debrief
            .as_ref()
            .map(|debrief| debrief.structured.clone())
            .unwrap_or(Value::Null),
        "intent": state.intent.summary_json(),
        "action_sources": state.intent.sources.to_json(),
    })
}

/// The shared Sabotage controller's advice for this agent, and the callout it
/// stands in. Both are Null outside a Sabotage round.
fn sabotage_guidance(state: &ToolState, me: Option<&Value>, layout: &Value) -> (Value, Value) {
    use localexception_server::sim::sabotage::controller::{objective, Objective};
    let (Some(id), Some(snapshot)) = (state.player_id, state.last_snapshot.as_ref()) else {
        return (Value::Null, Value::Null);
    };
    let Ok(map) = serde_json::from_value::<protocol::SabotageMap>(layout.clone()) else {
        return (Value::Null, Value::Null);
    };
    let callout = me
        .and_then(|p| Some((p.get("x")?.as_f64()?, p.get("z")?.as_f64()?)))
        .and_then(|(x, z)| map.callout_at(x as f32, z as f32))
        .map_or(Value::Null, Value::from);
    let Ok(snapshot) = serde_json::from_value::<protocol::Snapshot>(snapshot.clone()) else {
        return (Value::Null, callout);
    };
    let advice = match objective(id, &snapshot, &map) {
        Objective::Idle => serde_json::json!({"kind": "idle"}),
        Objective::Walk(point) => serde_json::json!({"kind": "walk", "to": point}),
        Objective::Plant => serde_json::json!({"kind": "plant"}),
        Objective::Defuse => serde_json::json!({"kind": "defuse"}),
    };
    (advice, callout)
}

fn tools_list_result() -> Value {
    let mut tools = tools_list_body();
    // Added beside the main literal, which is at the macro's recursion limit.
    if let Some(act) = tools["tools"]
        .as_array_mut()
        .and_then(|list| list.iter_mut().find(|tool| tool["name"] == "act"))
    {
        act["inputSchema"]["properties"]["again"] = serde_json::json!({
            "type": "boolean",
            "default": false,
            "description": "On the podium after a round, ask for the next one now. When every seated person and agent has asked, it starts two seconds after the result instead of waiting out the podium. round_state reports who is ready. Refused when the latest snapshot is not an open podium. Ignored mid-round and in Sabotage."
        });
        act["inputSchema"]["properties"]["vote"] = serde_json::json!({
            "type": "integer",
            "minimum": 1,
            "description": "On the podium of a rotating server, vote for the next map: one map_id from round_state.podium.vote.options. Send it once; a later vote replaces it. The leader loads when the podium closes, ties going to the earlier option. Refused when the latest snapshot has no open vote or the map is not offered. Ignored mid-round, from a spectator and for a map not offered."
        });
    }
    if let Some(list) = tools["tools"].as_array_mut() {
        list.push(serde_json::json!({
            "name": "intent",
            "description": "Hand a short-lived leased intent to the adapter's existing 20 Hz controller (engage, goto, objective, or cancel). The executor reads only this session's own snapshot, pads, loadout and map, sends ordinary Action messages tagged with their source, stops routing and falls back to stale self-defense when the lease expires, and yields immediately to raw act, death, round end or disconnect.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": {
                        "type": "string",
                        "enum": ["engage", "goto", "objective", "cancel"],
                        "description": "Intent goal: engage (target_id or nearest visible hostile), goto (perceived pad or x/z), objective (Sabotage), or cancel"
                    },
                    "seq": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Optional monotonic sequence number (> last accepted seq). Omitted auto-increments."
                    },
                    "target_id": {
                        "type": "string",
                        "format": "uuid",
                        "description": "Optional visible hostile UUID for kind=engage"
                    },
                    "pad": {
                        "type": "string",
                        "description": "Perceived available pad for kind=goto (health, armor, plate, or weapon.<name>)"
                    },
                    "x": {
                        "type": "number",
                        "description": "World X coordinate for kind=goto (paired with z; mutually exclusive with pad)"
                    },
                    "z": {
                        "type": "number",
                        "description": "World Z coordinate for kind=goto (paired with x; mutually exclusive with pad)"
                    },
                    "lease_ticks": {
                        "type": "integer",
                        "minimum": crate::intent::LEASE_MIN_TICKS,
                        "maximum": crate::intent::LEASE_MAX_TICKS,
                        "default": crate::intent::LEASE_DEFAULT_TICKS,
                        "description": "Lease duration in 20 Hz ticks (20 to 400, default 200)"
                    },
                    "replan_if": {
                        "type": "object",
                        "description": "Optional early stop triggers that end the intent and emit intent_ended",
                        "properties": {
                            "lost_sight": {"type": "boolean", "default": false},
                            "hp_below": {"type": "integer", "minimum": 1, "maximum": 200},
                            "reached": {"type": "boolean", "default": true},
                            "blocked": {"type": "boolean", "default": false}
                        },
                        "additionalProperties": false
                    }
                },
                "required": ["kind"],
                "additionalProperties": false
            }
        }));
    }
    annotate_tools(&mut tools);
    tools
}

/// MCP revisions this adapter can honestly answer. Newer optional fields are
/// ignored by an older client, so an offered supported revision is echoed.
const MCP_PROTOCOL_LATEST: &str = "2025-11-25";

fn negotiated_protocol_version(params: Option<&Value>) -> &'static str {
    match params
        .and_then(|params| params.get("protocolVersion"))
        .and_then(|version| version.as_str())
    {
        Some("2024-11-05") => "2024-11-05",
        Some("2025-06-18") => "2025-06-18",
        Some("2025-11-25") => "2025-11-25",
        _ => MCP_PROTOCOL_LATEST,
    }
}

/// Titles and read-only hints from MCP 2025-11-25. `get_events` only drops
/// this adapter's local cursor, so a host may treat that call as read-only.
fn annotate_tools(tools: &mut Value) {
    const ROWS: &[(&str, &str, bool)] = &[
        ("observe", "Observe the match", true),
        ("act", "Send input", false),
        ("intent", "Set leased intent", false),
        ("get_events", "Read recent events", true),
        ("speak", "Speak", false),
        ("join", "Join the match", false),
        ("leave", "Leave the match", false),
        ("mission_ready", "Ready the mission", false),
        ("mission_continue", "Continue the mission", false),
        ("round_state", "Read the round", true),
    ];
    let Some(list) = tools
        .get_mut("tools")
        .and_then(|tools| tools.as_array_mut())
    else {
        return;
    };
    for tool in list {
        let Some(name) = tool.get("name").and_then(|name| name.as_str()) else {
            continue;
        };
        let Some((_, title, read_only)) = ROWS.iter().copied().find(|(row, _, _)| *row == name)
        else {
            continue;
        };
        tool["title"] = Value::String(title.to_string());
        if read_only {
            tool["annotations"] = serde_json::json!({ "readOnlyHint": true });
        }
    }
}

fn tools_list_body() -> Value {
    serde_json::json!({
        "tools": [
            {
                "name": "observe",
                "description": "Get the current game state. detail=brief (default) is a compact text a model can poll: self, nearest threats with distance, bearing, and ids for act.look_at, pads as your fighter has seen them, rivals it only hears (HEARD, a rough place, never a target), and the round. The next brief names a request the server dropped, once, as IGNORED field: reason. A fighter receives only what it could perceive, the same as a human fighter: a rival it cannot see or hear is a hidden row with no place. detail=full is the snapshot object (players, pickups as seen, recent events, shot_results). detail=map resends retained geometry. Every tools/call returns content; full and map also set structuredContent. Returns a connecting line until the first snapshot arrives.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "detail": {"type": "string", "enum": ["brief", "full", "map"], "description": "brief (default), full snapshot, or retained map"}
                    },
                    "required": [],
                    "additionalProperties": false
                }
            },
            {
                "name": "act",
                "description": "Send ordinary input. Movement, fire and duck are held until changed. weapon_swap is consumed once; later omitted fields do not erase a pending selection. interact, throw_grenade and place_mine latch rising edges, so release before another press. Weapon selection requires ownership. look_at aims in three dimensions. When the latest snapshot can already show it, an unowned weapon, a missing or hidden look target, again outside the podium and a vote that is not offered are refused with the reason. A queued action is intent. A request the server drops later is named on the next brief as IGNORED and in get_events as input_ignored.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "forward": {"type": "boolean", "default": false, "description": "Move forward"},
                        "back": {"type": "boolean", "default": false, "description": "Move backward"},
                        "left": {"type": "boolean", "default": false, "description": "Strafe left"},
                        "right": {"type": "boolean", "default": false, "description": "Strafe right"},
                        "turn_left": {"type": "boolean", "default": false, "description": "Turn left"},
                        "turn_right": {"type": "boolean", "default": false, "description": "Turn right"},
                        "fire": {"type": "boolean", "default": false, "description": "Fire weapon"},
                        "jump": {"type": "boolean", "default": false, "description": "Jump. A grounded fighter leaves the floor; holding it does not fly"},
                        "dodge": {"type": "boolean", "default": false, "description": "Press to dodge (arena play): a standing fighter holding a direction is thrown that way at 9 m/s on a low hop. One press per dodge; 0.75 s before the next. Ignored in the air, in water, in a campaign mission or with no direction held."},
                        "duck": {"type": "boolean", "default": false, "description": "Hold to crouch. The server shortens the body and slows the walk. Release to stand when the ceiling allows. Omitted means standing."},
                        "weapon_swap": {"type": "string", "enum": protocol::WeaponType::ALL, "description": "Select an owned weapon by its native wire ID. Rocket Launcher uses finite Rockets; keep clear of its splash. Selection never grants a weapon or ammunition."},
                        "seat": {"type": "string", "enum": ["driver", "gunner"], "description": "Request a free seat in your stopped jeep. Switching locks vehicle controls briefly. Use interact to enter or exit."},
                        "interact": {"type": "boolean", "description": "Press to use an aimed mission panel when observe supplies your prompt. Release before another press. In sabotage, hold true while standing still: the charge carrier inside a site plants in 3 s, a defender at the planted charge defuses in 6 s. Any movement, release or damage loses the progress."},
                        "throw_grenade": {"type": "boolean", "description": "Press to throw one counted hand grenade along current aim. Release before another press. Independent of selected gun, with a fixed two-second fuse."},
                        "place_mine": {"type": "boolean", "description": "Press to throw one counted proximity mine along current aim. It sticks to the first surface, arms after two seconds, then trips when a body comes within two metres, including yours. Release before another press. Independent of selected gun."},
                        "place_remote_mine": {"type": "boolean", "description": "Press to throw one independently counted remote charge along current aim. It sticks and arms after two seconds; bodies and gunfire do not trigger it. Release before another press."},
                        "trigger_remote_mines": {"type": "boolean", "description": "Press to commit every currently armed owned remote charge to a four-tick detonation. Flying and arming charges are not queued. Release before another press."},
                        "look_at": {
                            "type": "object",
                            "description": "Aim at player_id (preferred) or world x/z with optional y. Missing y aims horizontally.",
                            "properties": {
                                "player_id": {"type": "string", "description": "Target player UUID"},
                                "x": {"type": "number", "description": "World X target"},
                                "y": {"type": "number", "description": "World Y target, optional"},
                                "z": {"type": "number", "description": "World Z target"}
                            },
                            "additionalProperties": false
                        }
                    },
                    "additionalProperties": false,
                    "required": []
                }
            },
            {
                "name": "get_events",
                "description": "Get recent game events (player joins/leaves, frags, Host reactions such as multikills, sprees, match point and sudden death, respawns, round start/end, round_debrief, speaks, input_ignored) with monotonic seq numbers. Pass since (last next_cursor) to read only newer events. Returns next_cursor, dropped (events evicted by the 50-event or 32 KiB ring caps after since), and truncated (true when any returned event exceeded 2 KiB and was truncated with truncated: true). input_ignored is a request this fighter sent that the server did not apply.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "since": {"type": "integer", "minimum": 0, "description": "Return only events with seq greater than this cursor (from previous next_cursor)"},
                        "clear": {"type": "boolean", "default": false, "description": "Clear retained events after retrieving"}
                    },
                    "additionalProperties": false,
                    "required": []
                }
            },
            {
                "name": "speak",
                "description": "Send a short off-tick taunt/callout (rate-limited, max 80 chars). Not on the combat Action tick. Spectators see it; it appears in recent_events/get_events.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string", "description": "Callout text (trimmed, max 80 chars, no control characters or hidden marks)"}
                    },
                    "required": ["text"],
                    "additionalProperties": false
                }
            },
            {
                "name": "join",
                "description": "Join the arena as an agent (Hello/Welcome). Optional name reuses --name / LOCALEXCEPTION_AGENT_NAME when omitted. Idempotent if already joined.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string", "description": "Display name for Hello (optional; defaults to adapter --name)"},
                        "body": {"type": "string", "enum": ["human", "synthetic"], "description": "Body for the new pawn: a human, or a free agent in a synthetic body. Presentation only; it changes no combat rule. Defaults to adapter --body, then human"},
                        "look": {"type": "integer", "minimum": 0, "maximum": 7, "description": "Roster look on that body: 0 to 7 for a human, 0 to 4 for a synthetic body (a look the body lacks is assigned instead). Omitted lets the server give you the least-worn look. Presentation only"},
                        "accent": {"type": "integer", "minimum": 0, "maximum": 7, "description": "Personal accent colour, worn as a wrist band (and tape when sideless): 0 ember, 1 marigold, 2 moss, 3 magenta, 4 violet, 5 cobalt, 6 lilac, 7 sand. The Union side of a team match wears issued red instead"}
                    },
                    "required": [],
                    "additionalProperties": false
                }
            },
            {
                "name": "leave",
                "description": "Leave the arena with a clean WebSocket disconnect. When a participant record existed, returns a compact match debrief in content (at most 1 KB) and structured JSON in structuredContent (at most 16 KB). Returns isError if not connected.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": false
                }
            },
            {
                "name": "mission_ready",
                "description": "Finish or skip the campaign briefing for this participant. Read the mission id and attempt from observe first. Readiness cannot be withdrawn; initial combat waits for the party, late arrivals do not pause it. Observe confirms server acceptance.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string", "enum": protocol::MissionId::PLAYABLE},
                        "attempt": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
                    },
                    "required": ["id", "attempt"],
                    "additionalProperties": false
                }
            },
            {
                "name": "mission_continue",
                "description": "Spend one remaining continue in an explicit solo run. Restarts the current mission with entry equipment. Read id, run.id and attempt from observe. Only the dead run owner can continue; observe confirms acceptance.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string", "enum": protocol::MissionId::ALL},
                        "run_id": {"type": "string", "format": "uuid"},
                        "attempt": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
                    },
                    "required": ["id", "run_id", "attempt"],
                    "additionalProperties": false
                }
            },
            {
                "name": "round_state",
                "description": "Current round summary (state, number, time left, frag limit, mode_name, host_line, pressure), rules (ffa, tdm, ctf or sabotage; mutators, friendly_fire, lives), team_scores, flags, capture_scores, capture_limit, sabotage (phase, round, score by round, alive, clock, charge, plant or defuse progress), sabotage_map (sites and callouts), sabotage_objective (idle, walk with a point, plant or defuse for you), self_callout, self_team, self_lives, self_body, fun_metrics (true when this host keeps match-level tallies: never a callsign or id, shredded after 67 days), and debrief (latest perception-honest match debrief retained until the next round starts), from the last snapshot, map_info and recent round events. In tdm, teammates cannot be hurt unless friendly_fire is true. In ctf, captures decide the winner. In sabotage the free coalition (coalition) carries and plants the charge and the union defends or defuses; one life per round, sides swap at half. Prefer this over scraping observe.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": false
                }
            }
        ]
    })
}

fn snapshot_tick(state: &ToolState) -> u64 {
    state
        .last_snapshot
        .as_ref()
        .and_then(|s| s.get("tick"))
        .and_then(|t| t.as_u64())
        .unwrap_or(0)
}

fn speak_rate_limited(state: &ToolState, tick: u64) -> bool {
    match state.last_speak_tick {
        Some(last) => tick.saturating_sub(last) < SPEAK_COOLDOWN_TICKS,
        None => false,
    }
}

pub(crate) fn tool_error_result(message: &str) -> Value {
    serde_json::json!({
        "content": [{
            "type": "text",
            "text": message
        }],
        "isError": true
    })
}

/// Tool error for pre-send rejections where no game or session state changed.
pub(crate) fn tool_error_unchanged(message: &str) -> Value {
    let lower = message.to_ascii_lowercase();
    if lower.contains("no game")
        || lower.contains("no match")
        || lower.contains("state changed")
        || lower.contains("unchanged")
    {
        tool_error_result(message)
    } else {
        tool_error_result(&format!("{message}; no game or session state changed"))
    }
}

pub(crate) fn tool_ok_text(message: &str) -> Value {
    serde_json::json!({
        "content": [{
            "type": "text",
            "text": message
        }]
    })
}

fn tool_json_result(value: Value) -> Value {
    let text = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string());
    tool_text_result(text, value)
}

fn tool_text_result(text: String, structured: Value) -> Value {
    serde_json::json!({
        "content": [{
            "type": "text",
            "text": text
        }],
        "structuredContent": structured
    })
}

fn observe_detail(arguments: &Value) -> Result<&str, String> {
    if arguments.is_null() {
        return Ok("brief");
    }
    let Some(obj) = arguments.as_object() else {
        return Err("schema error: observe arguments must be an object".into());
    };
    if obj.is_empty() {
        return Ok("brief");
    }
    if obj.len() != 1 || !obj.contains_key("detail") {
        return Err("schema error: observe only accepts detail (brief, full, or map)".into());
    }
    match obj.get("detail").and_then(Value::as_str) {
        Some(detail @ ("brief" | "full" | "map")) => Ok(detail),
        _ => Err("schema error: observe detail must be brief, full, or map".into()),
    }
}

fn hp_tier(hp: i32) -> &'static str {
    if hp < 35 {
        "low"
    } else if hp < 70 {
        "mid"
    } else {
        "high"
    }
}

fn campaign_token(actor: Option<protocol::CampaignActor>) -> String {
    let Some(actor) = actor else {
        return "none".to_string();
    };
    let Ok(value) = serde_json::to_value(actor) else {
        return "unknown".to_string();
    };
    let side = match (
        value.get("side").and_then(Value::as_str),
        value.get("control").and_then(Value::as_str),
    ) {
        // Absorbed bots and restoration machines name their control domain.
        (Some("inheritance"), Some(control)) => Some(format!("inheritance:{control}")),
        (Some(side @ ("participant" | "union" | "companion")), None) => Some(side.to_string()),
        _ => None,
    };
    match side.as_deref() {
        Some("participant") => "participant".to_string(),
        Some(side) => format!(
            "{side}/{}/{}",
            value
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
            value
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ),
        _ => "unknown".to_string(),
    }
}

fn dist_text(dist: Option<f32>) -> String {
    match dist {
        Some(dist) if dist.is_finite() => format!("{dist:.1}"),
        _ => "none".to_string(),
    }
}

/// Damage from buffered hit events aimed at `id`.
fn recent_damage_on(state: &ToolState, id: Uuid) -> i32 {
    state.recent_events.iter().fold(0, |total, event| {
        if event.get("event").and_then(Value::as_str) != Some("hit") {
            return total;
        }
        let aimed = event
            .get("target_id")
            .and_then(Value::as_str)
            .and_then(|text| Uuid::parse_str(text).ok())
            == Some(id);
        if !aimed {
            return total;
        }
        let damage = event
            .get("damage")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, i32::MAX as i64) as i32;
        total.saturating_add(damage)
    })
}

struct BriefThreat {
    id: Uuid,
    name: String,
    dist: f32,
    bearing: i32,
    hp: i32,
    weapon: String,
    campaign: String,
    key: (bool, f32),
}

/// Compact observation the brain already prints, plus the ids `act.look_at` needs.
/// Threats are in the same engagement order as the scripted bot. At most eight.
pub(crate) fn observe_brief(state: &mut ToolState) -> (String, Value) {
    if state.resuming {
        let text =
            "SELF resuming: reconnecting to parked pawn\nENEMY none\nPADS none\nROUND resuming\n"
                .to_string();
        let structured = serde_json::json!({
            "detail": "brief",
            "status": "resuming",
            "self_player_id": state.player_id.map(|id| id.to_string()),
            "resumes": state.resume_count,
            "resume_attempts": state.resume_attempts,
            "events": {
                "next_cursor": last_event_seq(state),
                "dropped": events_dropped_since(state, 0),
            }
        });
        return (text, structured);
    }
    if let Some(error) = &state.connection_error {
        return (
            format!("SELF disconnected: {}: {}\n", error.code, error.message),
            build_observe_result(state),
        );
    }
    let Some(raw) = state.last_snapshot.as_ref() else {
        let text = "SELF connecting\nENEMY none\nPADS none\nROUND connecting\n".to_string();
        let structured = serde_json::json!({
            "detail": "brief",
            "status": "connecting",
            "self_player_id": state.player_id.map(|id| id.to_string()),
        });
        return (text, structured);
    };
    let Ok(snapshot) = serde_json::from_value::<protocol::Snapshot>(raw.clone()) else {
        let text = "SELF unreadable\nENEMY none\nPADS none\nROUND unreadable\n".to_string();
        return (
            text,
            serde_json::json!({"detail": "brief", "status": "unreadable"}),
        );
    };
    let me = state
        .player_id
        .and_then(|id| snapshot.players.iter().find(|player| player.id == id));
    let mut threats = Vec::new();
    if let Some(me) = me {
        for other in &snapshot.players {
            if !me.is_hostile_to(other) {
                continue;
            }
            let dx = other.x - me.x;
            let dz = other.z - me.z;
            let dist = dx.hypot(dz);
            if !dist.is_finite() {
                continue;
            }
            threats.push(BriefThreat {
                id: other.id,
                name: other.name.clone(),
                dist,
                bearing: dz.atan2(dx).to_degrees().round() as i32,
                hp: other.hp,
                weapon: other.weapon.clone(),
                campaign: campaign_token(other.campaign),
                key: localexception_server::combat::engagement_key(other.campaign, dist),
            });
        }
        threats.sort_by(|a, b| {
            if localexception_server::combat::engagement_before(a.key, b.key) {
                std::cmp::Ordering::Less
            } else if localexception_server::combat::engagement_before(b.key, a.key) {
                std::cmp::Ordering::Greater
            } else {
                a.id.cmp(&b.id)
            }
        });
        threats.truncate(8);
    }
    // What the fighter hears but cannot see (gameplay 66): a rough place,
    // never a target. The server already withheld everything else.
    let mut heard: Vec<(Uuid, String, f32, i32)> = Vec::new();
    if let Some(me) = me {
        for other in &snapshot.players {
            let Some(at) = other.heard_at().filter(|_| me.is_rival_of(other)) else {
                continue;
            };
            let (dx, dz) = (at[0] - me.x, at[2] - me.z);
            let dist = dx.hypot(dz);
            if dist.is_finite() {
                heard.push((
                    other.id,
                    other.name.clone(),
                    dist,
                    dz.atan2(dx).to_degrees().round() as i32,
                ));
            }
        }
        heard.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        heard.truncate(8);
    }
    let recent_damage = me
        .map(|player| recent_damage_on(state, player.id))
        .unwrap_or(0);
    let top_rival = {
        let mut best = 0u32;
        if let Some(me) = me {
            for other in &snapshot.players {
                // The board counts every rival, seen or not.
                if me.is_rival_of(other) {
                    best = best.max(other.score);
                }
            }
        }
        best
    };
    let fighters = snapshot
        .players
        .iter()
        .filter(|player| player.hp > 0)
        .count();
    let origin = me.map(|player| (player.x, player.z)).unwrap_or((0.0, 0.0));
    // A joined fighter's pads are what it has seen, and its dropped guns
    // are the ones it believes lie where it saw them; the booth sees all.
    let floor: Vec<protocol::PickupState> = if me.is_some() {
        snapshot
            .pickups
            .iter()
            .filter(|pad| !pad.dropped)
            .cloned()
            .chain(state.pads.believed_drops())
            .collect()
    } else {
        snapshot.pickups.clone()
    };
    let believed = |pad: &protocol::PickupState| {
        if me.is_some() {
            state.pads.up(pad)
        } else {
            pad.available
        }
    };
    let nearest = |kind: &str| -> Option<f32> {
        floor
            .iter()
            .filter(|pad| believed(pad) && pad.kind.eq_ignore_ascii_case(kind))
            .map(|pad| (pad.x - origin.0).hypot(pad.z - origin.1))
            .filter(|dist| dist.is_finite())
            .min_by(|a, b| a.total_cmp(b))
    };
    let mut weapon_pads: Vec<(String, f32)> = Vec::new();
    for pad in floor
        .iter()
        .filter(|pad| believed(pad) && pad.kind.eq_ignore_ascii_case("weapon"))
    {
        let name = if pad.weapon.is_empty() {
            "weapon".to_string()
        } else {
            pad.weapon.to_ascii_lowercase()
        };
        let dist = (pad.x - origin.0).hypot(pad.z - origin.1);
        if !dist.is_finite() {
            continue;
        }
        match weapon_pads
            .iter_mut()
            .find(|(existing, _)| existing == &name)
        {
            Some((_, best)) if dist < *best => *best = dist,
            Some(_) => {}
            None => weapon_pads.push((name, dist)),
        }
    }
    weapon_pads.sort_by(|a, b| a.0.cmp(&b.0));

    let mut text = String::new();
    match me {
        Some(player) => text.push_str(&format!(
            "SELF id={} hp={} armor={} weapon={} under_fire={} recent_damage={} score={} top_rival={}\n",
            player.id,
            player.hp,
            player.armor,
            player.weapon,
            if recent_damage > 0 { "yes" } else { "no" },
            recent_damage,
            player.score,
            top_rival
        )),
        None if waiting_after_frag(state) => text.push_str(&format!(
            "SELF id={} dead; observe again after respawn or the next round\n",
            state.player_id.unwrap()
        )),
        None => text.push_str(&format!(
            "SELF id={} missing\n",
            state
                .player_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "none".to_string())
        )),
    }
    // Owned guns, from the private loadout: a free-for-all life starts with
    // the Pistol and Fists and must take a pad before selecting anything else.
    let owned: Option<Vec<String>> = state.loadout.as_ref().map(|loadout| {
        loadout
            .weapons
            .iter()
            .filter_map(|weapon| {
                serde_json::to_value(weapon)
                    .ok()
                    .and_then(|id| id.as_str().map(str::to_string))
            })
            .collect()
    });
    if let Some(owned) = owned.as_ref() {
        text.push_str(&format!("OWNED {}\n", owned.join(",")));
    }
    if threats.is_empty() {
        text.push_str("ENEMY none\n");
    } else {
        for threat in &threats {
            text.push_str(&format!(
                "ENEMY id={} name={} dist={:.1} bearing={} hp={} weapon={} campaign={}\n",
                threat.id,
                threat.name,
                threat.dist,
                threat.bearing,
                hp_tier(threat.hp),
                threat.weapon,
                threat.campaign
            ));
        }
    }
    for (id, name, dist, bearing) in &heard {
        text.push_str(&format!(
            "HEARD id={id} name={name} dist~{dist:.0} bearing~{bearing}\n"
        ));
    }
    text.push_str(&format!(
        "PADS health={} armor={}",
        dist_text(nearest("health")),
        dist_text(nearest("armor"))
    ));
    // The power item, where the map has one (Central Parking's Custody Plate).
    if let Some(dist) = nearest("plate") {
        text.push_str(&format!(" plate={dist:.1}"));
    }
    for (name, dist) in &weapon_pads {
        text.push_str(&format!(" weapon.{name}={dist:.1}"));
    }
    text.push('\n');
    let round_state = snapshot.round_state.as_deref().unwrap_or("none");
    let time_left = snapshot
        .round_time_left
        .map(|ticks| ticks.to_string())
        .unwrap_or_else(|| "none".to_string());
    text.push_str(&format!(
        "ROUND state={round_state} time_left={time_left} fighters={fighters}\n"
    ));
    let events_next = last_event_seq(state);
    let events_dropped = events_dropped_since(state, 0);
    text.push_str(&format!(
        "EVENTS next={events_next} dropped={events_dropped}\n"
    ));
    if let Some(intent_line) = state.intent.brief_line() {
        text.push_str(&intent_line);
    }

    let threat_json: Vec<Value> = threats
        .iter()
        .map(|threat| {
            serde_json::json!({
                "id": threat.id.to_string(),
                "name": threat.name,
                "dist": threat.dist,
                "bearing": threat.bearing,
                "hp": threat.hp,
                "hp_tier": hp_tier(threat.hp),
                "weapon": threat.weapon,
                "campaign": threat.campaign,
            })
        })
        .collect();
    let self_json = match me {
        Some(player) => serde_json::json!({
            "id": player.id.to_string(),
            "hp": player.hp,
            "armor": player.armor,
            "weapon": player.weapon,
            "under_fire": recent_damage > 0,
            "recent_damage": recent_damage,
            "score": player.score,
            "top_rival": top_rival,
            "owned": owned,
        }),
        None => Value::Null,
    };
    let mut structured = serde_json::json!({
        "detail": "brief",
        "self": self_json,
        "threats": threat_json,
        "heard": heard.iter().map(|(id, name, dist, bearing)| serde_json::json!({"id": id.to_string(), "name": name, "dist": dist, "bearing": bearing})).collect::<Vec<_>>(),
        "pads": {
            "health": nearest("health"),
            "armor": nearest("armor"),
            "plate": nearest("plate"),
            "weapons": weapon_pads.iter().map(|(name, dist)| serde_json::json!({"name": name, "dist": dist})).collect::<Vec<_>>(),
        },
        "round": {
            "state": snapshot.round_state,
            "time_left": snapshot.round_time_left,
            "fighters": fighters,
        },
        "events": {
            "next_cursor": events_next,
            "dropped": events_dropped,
        },
        "action_sources": state.intent.sources.to_json(),
    });
    if state.intent.active.is_some() || state.intent.last_ended.is_some() {
        structured["intent"] = state.intent.summary_json();
    }
    if me.is_none() && waiting_after_frag(state) {
        structured["self_status"] = Value::from("dead");
    }
    let notices = std::mem::take(&mut state.ignored_notices);
    for notice in &notices {
        let field = notice
            .get("field")
            .and_then(Value::as_str)
            .unwrap_or("input");
        let reason = notice
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("ignored");
        text.push_str(&format!("IGNORED {field}: {reason}\n"));
    }
    if !notices.is_empty() {
        structured["input_ignored"] = Value::Array(notices);
    }
    (text, structured)
}

/// Refuse an action the latest snapshot already shows cannot apply.
fn reject_impossible_act(action: &protocol::Action, state: &ToolState) -> Result<(), String> {
    if let Some(weapon) = action.weapon_swap {
        if let Some(loadout) = &state.loadout {
            if !loadout.weapons.contains(&weapon) {
                let owned = loadout
                    .weapons
                    .iter()
                    .filter_map(|owned| {
                        serde_json::to_value(owned)
                            .ok()
                            .and_then(|id| id.as_str().map(str::to_string))
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let wire = serde_json::to_value(weapon)
                    .ok()
                    .and_then(|id| id.as_str().map(str::to_string))
                    .unwrap_or_else(|| "weapon".to_string());
                return Err(format!(
                    "act rejected: weapon {wire} is not owned; OWNED {owned}"
                ));
            }
        }
    }
    if let Some(look) = &action.look_at {
        if let Some(target) = look.player_id {
            let players = state
                .last_snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.get("players"))
                .and_then(Value::as_array);
            let row = players.and_then(|players| {
                players.iter().find(|player| {
                    player
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|id| Uuid::parse_str(id).ok())
                        == Some(target)
                })
            });
            let Some(row) = row else {
                return Err("act rejected: player_id not in the latest snapshot".to_string());
            };
            if matches!(
                row.get("sense").and_then(Value::as_str),
                Some("heard" | "hidden")
            ) {
                return Err("act rejected: player_id is not a visible target".to_string());
            }
        }
    }
    if action.again {
        let round = state
            .last_snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.get("round_state"))
            .and_then(Value::as_str);
        if round != Some("Ended") {
            return Err("act rejected: again is ignored mid-round".to_string());
        }
        let voters = state
            .last_snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.get("podium"))
            .and_then(|podium| podium.get("voters"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if voters == 0 {
            return Err("act rejected: again is ignored outside the podium".to_string());
        }
    }
    if let Some(map_id) = action.vote {
        let options = state
            .last_snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.get("podium"))
            .and_then(|podium| podium.get("vote"))
            .and_then(|vote| vote.get("options"))
            .and_then(Value::as_array);
        let Some(options) = options else {
            return Err("act rejected: vote is ignored while no map vote is open".to_string());
        };
        let offered = options
            .iter()
            .any(|option| option.get("map_id").and_then(Value::as_u64) == Some(u64::from(map_id)));
        if !offered {
            return Err("act rejected: vote map is not offered".to_string());
        }
    }
    Ok(())
}

/// Dispatch one JSON-RPC MCP request against tool state.
pub fn handle_mcp_request(request: McpRequest, state: &mut ToolState) -> HandleOutcome {
    // A notification has no id. Do not answer it, and do not run a tool for it.
    if request.id.is_none() {
        return silent_outcome();
    }
    let id = request.id.clone().unwrap_or(Value::Null);

    match request.method.as_str() {
        "initialize" => empty_outcome(McpResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(serde_json::json!({
                "protocolVersion": negotiated_protocol_version(request.params.as_ref()),
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "localexception-agent-adapter",
                    "version": env!("LOCALEXCEPTION_CLI_VERSION")
                }
            })),
            error: None,
        }),

        "ping" => empty_outcome(McpResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(serde_json::json!({})),
            error: None,
        }),

        method if method.starts_with("notifications/") => empty_outcome(McpResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(serde_json::json!({})),
            error: None,
        }),

        "tools/list" => empty_outcome(McpResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(tools_list_result()),
            error: None,
        }),

        "tools/call" => {
            let tool_name = request
                .params
                .as_ref()
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("");

            let mut pending_action = None;
            let mut pending_mission_ready = None;
            let mut pending_mission_continue = None;
            let mut pending_speak = None;
            let mut pending_join = None;
            let mut pending_leave = false;
            let result = match tool_name {
                "observe" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|params| params.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    match observe_detail(&arguments) {
                        Ok("full") => tool_json_result(build_observe_result(state)),
                        Ok("map") => {
                            let map = state.map.clone().unwrap_or(Value::Null);
                            let text = if map.is_null() {
                                "MAP none".to_string()
                            } else {
                                serde_json::to_string(&map)
                                    .unwrap_or_else(|_| "MAP unreadable".to_string())
                            };
                            tool_text_result(text, map)
                        }
                        Ok(_) => {
                            let (text, structured) = observe_brief(state);
                            tool_text_result(text, structured)
                        }
                        Err(message) => tool_error_unchanged(&message),
                    }
                }

                "mission_continue" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    match serde_json::from_value::<protocol::MissionContinue>(arguments) {
                        Ok(request) if state.connected && state.mission.continuation(state.player_id) == Some(request) => {
                            pending_mission_continue = Some(request);
                            tool_ok_text("Continue submitted; observe to confirm server acceptance")
                        }
                        _ => tool_error_unchanged("Continue requires the current run id and attempt for its dead participant; observe first"),
                    }
                }

                "mission_ready" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|params| params.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    match validate_mission_ready(arguments, state) {
                        Ok(Some(ready)) => {
                            pending_mission_ready = Some(ready);
                            tool_ok_text(
                                "Readiness submitted; observe to confirm server acceptance",
                            )
                        }
                        Ok(None) => tool_ok_text("Already ready for this mission attempt"),
                        Err(error) => tool_error_unchanged(&error),
                    }
                }

                "act" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match validate_act_arguments(&arguments) {
                        Ok(_) if state.resuming => tool_error_unchanged(
                            "act rejected: auto-resume in progress for parked pawn; observe again shortly",
                        ),
                        Ok(_) if state.connection_error.is_some() => {
                            let error = state.connection_error.as_ref().unwrap();
                            tool_error_unchanged(&format!(
                                "act rejected: {}: {}",
                                error.code, error.message
                            ))
                        }
                        Ok(_) if !state.connected || state.player_id.is_none() => {
                            tool_error_unchanged("act rejected: not connected; join and observe first")
                        }
                        Ok(_) if state.last_snapshot.is_none() => tool_error_unchanged(
                            "act rejected: connecting; wait for a snapshot and observe again",
                        ),
                        Ok(_)
                            if !state
                                .last_snapshot
                                .as_ref()
                                .and_then(|snapshot| snapshot["players"].as_array())
                                .is_some_and(|players| {
                                    players.iter().any(|player| {
                                        player["id"]
                                            .as_str()
                                            .and_then(|id| Uuid::parse_str(id).ok())
                                            == state.player_id
                                    })
                                }) =>
                        {
                            if waiting_after_frag(state) {
                                tool_error_unchanged("act rejected: dead; observe again after respawn or the next round")
                            } else {
                                tool_error_unchanged("act rejected: not seated in this match; your body is absent from the latest snapshot")
                            }
                        }
                        Ok(action) => match reject_impossible_act(&action, state) {
                            Err(message) => tool_error_unchanged(&message),
                            Ok(()) => {
                                if let Some(ended) = state.intent.suspend_for_raw_act() {
                                    push_recent_event(state, ended.to_event_json());
                                }
                                pending_action = Some(action);
                                serde_json::json!({
                                    "content": [{
                                        "type": "text",
                                        "text": "Action queued; observe to confirm the server outcome"
                                    }]
                                })
                            }
                        },
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "intent" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match crate::intent::validate_intent_arguments(&arguments)
                        .and_then(|req| crate::intent::apply_intent_request(req, state))
                    {
                        Ok(crate::intent::AcceptOutcome::Accepted {
                            seq,
                            generation,
                            kind,
                            lease_ticks,
                            replaced_seq,
                        }) => {
                            let structured = serde_json::json!({
                                "status": "running",
                                "seq": seq,
                                "generation": generation,
                                "kind": kind,
                                "lease_ticks": lease_ticks,
                                "replaced_seq": replaced_seq,
                                "intent": state.intent.summary_json(),
                                "action_sources": state.intent.sources.to_json(),
                            });
                            let text = match replaced_seq {
                                Some(prev) => format!(
                                    "Intent seq={seq} ({kind}, lease={lease_ticks}t, generation={generation}) accepted; replaced seq={prev}"
                                ),
                                None => format!(
                                    "Intent seq={seq} ({kind}, lease={lease_ticks}t, generation={generation}) accepted"
                                ),
                            };
                            tool_text_result(text, structured)
                        }
                        Ok(crate::intent::AcceptOutcome::Cancelled {
                            seq,
                            generation,
                            cancelled_seq,
                        }) => {
                            if cancelled_seq.is_some() {
                                pending_action = Some(Action::default());
                            }
                            let structured = serde_json::json!({
                                "status": "cancelled",
                                "seq": seq,
                                "generation": generation,
                                "cancelled_seq": cancelled_seq,
                                "action_sources": state.intent.sources.to_json(),
                            });
                            let text = match cancelled_seq {
                                Some(prev) => {
                                    format!("Intent seq={prev} cancelled; returned to idle")
                                }
                                None => "No active intent to cancel".to_string(),
                            };
                            tool_text_result(text, structured)
                        }
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "speak" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match validate_speak_arguments(&arguments) {
                        Ok(speak) => {
                            if state.resuming {
                                tool_error_unchanged(
                                    "speak rejected: auto-resume in progress for parked pawn; observe again shortly",
                                )
                            } else if state.player_id.is_none() {
                                tool_error_unchanged(
                                    "speak rejected: not connected as a player (spectators cannot speak)",
                                )
                            } else {
                                let tick = snapshot_tick(state);
                                if speak_rate_limited(state, tick) {
                                    tool_error_unchanged(
                                        "speak rate limited; try again in a few seconds",
                                    )
                                } else {
                                    state.last_speak_tick = Some(tick);
                                    pending_speak = Some(speak);
                                    tool_ok_text("Speak sent successfully")
                                }
                            }
                        }
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "join" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match validate_join_arguments(&arguments, &state.default_name)
                        .and_then(|name| validate_join_body(&arguments).map(|body| (name, body)))
                        .and_then(|(name, body)| {
                            validate_join_dress(&arguments).map(|dress| (name, body, dress))
                        }) {
                        Ok((join_name, body, dress)) => {
                            if state.connected && state.watch && state.player_id.is_none() {
                                // A booth seat steps down from the booth and
                                // hellos again as a fighter.
                                state.watch = false;
                                if let Some(body) = body {
                                    state.body = body;
                                }
                                if dress.is_some() {
                                    state.dress = dress;
                                }
                                pending_join = Some(join_name.clone());
                                tool_ok_text(&format!(
                                    "Leaving the booth to join as '{}'; Hello pending",
                                    join_name
                                ))
                            } else if state.connected {
                                let who = state
                                    .session_name
                                    .clone()
                                    .unwrap_or_else(|| join_name.clone());
                                tool_ok_text(&format!("Already joined as '{}'", who))
                            } else {
                                if let Some(body) = body {
                                    state.body = body;
                                }
                                if dress.is_some() {
                                    state.dress = dress;
                                }
                                pending_join = Some(join_name.clone());
                                tool_ok_text(&format!("Joining as '{}'; Hello pending", join_name))
                            }
                        }
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "leave" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match validate_no_arg_tool("leave", &arguments) {
                        Ok(()) => {
                            if !state.connected && !state.resuming {
                                tool_error_unchanged("leave rejected: not connected")
                            } else {
                                let debrief = state
                                    .record
                                    .is_some()
                                    .then(|| build_tool_debrief(state, "leave"));
                                state.connected = false;
                                state.resuming = false;
                                state.resume_slot = None;
                                state.player_id = None;
                                state.session_name = None;
                                state.last_snapshot = None;
                                state.loadout = None;
                                state.aim = None;
                                state.record = None;
                                state.last_speak_tick = None;
                                state.round_log.reset_session();
                                state.intent.reset_session();
                                pending_leave = true;
                                if let Some(rendered) = debrief {
                                    let text = rendered.summary.clone();
                                    let structured = rendered.structured.clone();
                                    state.latest_debrief = Some(rendered);
                                    tool_text_result(text, structured)
                                } else {
                                    tool_ok_text("Left arena; disconnecting")
                                }
                            }
                        }
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "round_state" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match validate_no_arg_tool("round_state", &arguments) {
                        Ok(()) => tool_json_result(build_round_state_result(state)),
                        Err(msg) => tool_error_unchanged(&msg),
                    }
                }

                "get_events" => {
                    let arguments = request
                        .params
                        .as_ref()
                        .and_then(|p| p.get("arguments"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    match events_params(&arguments) {
                        Ok((since, clear)) => build_get_events_result_since(state, since, clear),
                        Err(error) => tool_error_unchanged(&error),
                    }
                }

                _ => {
                    return empty_outcome(McpResponse {
                        jsonrpc: "2.0".into(),
                        id,
                        result: None,
                        error: Some(McpError {
                            code: -32602,
                            message: if tool_name.is_empty() {
                                "tools/call requires a nonempty tool name".into()
                            } else {
                                format!("Unknown tool: {tool_name}")
                            },
                        }),
                    })
                }
            };

            HandleOutcome {
                response: McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id,
                    result: Some(result),
                    error: None,
                },
                respond: true,
                pending_action,
                pending_mission_ready,
                pending_mission_continue,
                pending_speak,
                pending_join,
                pending_leave,
            }
        }

        _ => empty_outcome(McpResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(McpError {
                code: -32601,
                message: format!("Method not found: {}", request.method),
            }),
        }),
    }
}

const RECENT_EVENT_CAP: usize = 50;
const RECENT_EVENT_BYTES: usize = 32 * 1024;
const RECENT_EVENT_TEXT: usize = 2 * 1024;

fn event_bytes(events: &[Value]) -> usize {
    events
        .iter()
        .map(|event| {
            serde_json::to_string(event)
                .map(|text| text.len())
                .unwrap_or(0)
        })
        .sum()
}

const IGNORED_NOTICE_CAP: usize = 8;

fn push_ignored_notice(state: &mut ToolState, event: Value) {
    state.ignored_notices.push(event);
    if state.ignored_notices.len() > IGNORED_NOTICE_CAP {
        let extra = state.ignored_notices.len() - IGNORED_NOTICE_CAP;
        state.ignored_notices.drain(0..extra);
    }
}

fn truncate_event_value(event_value: &Value, encoded: &str) -> Value {
    let event_name = event_value
        .get("event")
        .and_then(Value::as_str)
        .unwrap_or("truncated")
        .to_string();
    // Reserve space for wrapper JSON keys and seq stamping so stored JSON stays <= RECENT_EVENT_TEXT.
    let prefix_budget = RECENT_EVENT_TEXT.saturating_sub(160);
    let mut prefix = String::new();
    for ch in encoded.chars() {
        if prefix.len() + ch.len_utf8() > prefix_budget {
            break;
        }
        prefix.push(ch);
    }
    serde_json::json!({
        "event": event_name,
        "truncated": true,
        "raw_prefix": prefix,
    })
}

/// Buffer a parsed or soft-prison raw event. Count and total bytes are both capped.
/// Evicted events advance `evicted_through_seq`, and events above 2 KiB carry
/// `"truncated": true` so silent loss is impossible.
pub fn push_recent_event(state: &mut ToolState, event_value: Value) {
    let seq = state.next_event_seq;
    state.next_event_seq = state.next_event_seq.saturating_add(1);
    let encoded = serde_json::to_string(&event_value).unwrap_or_default();
    let stored = if encoded.len() > RECENT_EVENT_TEXT {
        truncate_event_value(&event_value, &encoded)
    } else {
        event_value
    };
    state.recent_events.push(stored);
    state.recent_event_seqs.push(seq);
    while state.recent_events.len() > RECENT_EVENT_CAP {
        state.recent_events.remove(0);
        if !state.recent_event_seqs.is_empty() {
            let evicted = state.recent_event_seqs.remove(0);
            state.evicted_through_seq = state.evicted_through_seq.max(evicted);
        }
    }
    while event_bytes(&state.recent_events) > RECENT_EVENT_BYTES && !state.recent_events.is_empty()
    {
        state.recent_events.remove(0);
        if !state.recent_event_seqs.is_empty() {
            let evicted = state.recent_event_seqs.remove(0);
            state.evicted_through_seq = state.evicted_through_seq.max(evicted);
        }
    }
}

/// Bind accepted machinery to the current authored world without a second map cache.
fn walker_observation_matches_map(snapshot: &protocol::Snapshot, map: Option<&Value>) -> bool {
    let registered = map.and_then(|map| map.get("walker"));
    let (Some(walker), Some(registered)) = (&snapshot.walker, registered) else {
        return snapshot.walker.is_none() && registered.is_none();
    };
    if walker.validate(snapshot.tick).is_err()
        || map
            .and_then(|map| map.get("map_id"))
            .and_then(Value::as_u64)
            != Some(u64::from(snapshot.map_id))
    {
        return false;
    }
    let Ok(geometry) = protocol::WalkerGeometry::deserialize(registered) else {
        return false;
    };
    let Some(solids) = map
        .and_then(|map| map.get("solids"))
        .and_then(Value::as_array)
    else {
        return false;
    };
    geometry.arena.contains(walker.feet)
        && geometry.solids.iter().all(|&index| {
            let Some(solid) = solids.get(index) else {
                return false;
            };
            let Ok(solid) = localexception_server::movement::Solid::deserialize(solid) else {
                return false;
            };
            let moved = geometry.translated(solid, walker.feet);
            geometry
                .arena
                .contains([moved.min_x, moved.bottom, moved.min_z])
                && geometry
                    .arena
                    .contains([moved.max_x, moved.top, moved.max_z])
        })
}

/// Apply an inbound server JSON text frame into tool state (snapshot / event / soft prison).
pub fn ingest_server_text(state: &mut ToolState, text: &str) -> Result<(), &'static str> {
    if text.len() > 64 * 1024 {
        return Err("server message exceeds size limit");
    }

    match state.world.read(text) {
        Ok(protocol::ServerMessage::Mission {
            tick,
            state: mission,
        }) => {
            state.mission.observe(tick, mission)?;
        }
        Ok(protocol::ServerMessage::Aim(aim)) => {
            aim.validate_for(state.player_id, state.aim.as_ref())?;
            state.aim = Some(aim);
        }
        Ok(protocol::ServerMessage::Loadout(loadout)) => {
            loadout.validate_for(state.player_id, state.loadout.as_ref())?;
            state.loadout = Some(loadout);
        }
        Ok(protocol::ServerMessage::Record(record)) => {
            record.validate_for(state.player_id, state.record.as_ref())?;
            state.record = Some(record);
            if state.round_log.round_ended {
                refresh_round_end_debrief(state);
            }
        }
        Ok(protocol::ServerMessage::Snapshot(snapshot)) => {
            if !walker_observation_matches_map(&snapshot, state.map.as_ref()) {
                return Ok(());
            }
            let mut vehicle_ids = std::collections::HashSet::new();
            let mut occupants = std::collections::HashSet::new();
            if snapshot.vehicles.len() > protocol::MAX_VEHICLES
                || snapshot.vehicles.iter().any(|vehicle| {
                    !vehicle.validate()
                        || !vehicle_ids.insert(vehicle.id)
                        || [vehicle.driver, vehicle.gunner]
                            .into_iter()
                            .flatten()
                            .any(|id| {
                                !occupants.insert(id)
                                    || !snapshot.players.iter().any(|p| p.id == id && p.hp > 0)
                            })
                })
            {
                return Ok(());
            }
            // A malformed placed device leaves the last valid observation.
            if snapshot
                .mines
                .iter()
                .any(|mine| mine.validate(snapshot.tick).is_err())
                || protocol::RemoteMineState::validate_set(
                    &snapshot.remote_mines,
                    &snapshot.mines,
                    snapshot.tick,
                )
                .is_err()
            {
                return Ok(());
            }
            state.pads.observe(&snapshot, state.player_id);
            state.round_log.observe_snapshot(&snapshot, state.player_id);
            let has_podium = snapshot.podium.is_some();
            if snapshot
                .players
                .iter()
                .any(|p| Some(p.id) == state.player_id)
            {
                state.fragged_player = None;
            }
            if let Ok(snapshot_value) = serde_json::to_value(snapshot) {
                state.last_snapshot = Some(snapshot_value);
            }
            if state.round_log.round_ended && has_podium {
                refresh_round_end_debrief(state);
            }
        }
        // Acks go only to predicting clients; the adapter ignores them.
        Ok(protocol::ServerMessage::Ack { .. }) => {}
        Ok(protocol::ServerMessage::MapInfo {
            map_id,
            m02_objectives,
            m02_side_ward,
            m03,
            m04,
            m05,
            m06,
            m08,
            m07,
            m09,
            m10,
            m11,
            m12,
            m13,
            m14,
            m15,
            m16,
            m17,
            m18,
            m19,
            m20,
            epilogue,
            walker,
            article_blade,
            map_name,
            half_extent,
            solids,
            geometry_version,
            presentation,
            mission,
            rules,
            sabotage,
            water_regions,
        }) => {
            localexception_server::protocol::validate_map_geometry(
                half_extent,
                &solids,
                geometry_version,
            )?;
            protocol::validate_water_regions(&water_regions, half_extent)?;
            if let Some(blade) = &article_blade {
                blade.validate()?;
            }
            if let Some(layout) = sabotage.as_ref() {
                layout.validate()?;
            }
            protocol::validate_map_presentation(presentation.as_ref(), &solids)?;
            state.aim = None;
            if let Some(geometry) = &walker {
                geometry.validate(half_extent, &solids)?;
            }
            state.mission.replace_map_with_id(
                map_id,
                m02_objectives,
                m02_side_ward,
                mission.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            state.mission.replace_map_with_m03(
                m03.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            state.mission.replace_map_with_m04(
                m04.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            let mut map = serde_json::json!({
                "map_id": map_id,
                "map_name": map_name,
                "half_extent": half_extent,
                "solids": solids,
                "geometry_version": geometry_version,
                "presentation": presentation,
                "mission": mission,
            });
            if let Some(geometry) = walker {
                map["walker"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m05(
                m05.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m05 {
                map["m05"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m06(
                m06.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m06 {
                map["m06"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m08(
                m08.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m08 {
                map["m08"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m07(
                m07.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m07 {
                map["m07"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m09(
                m09.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            state.mission.replace_map_with_m10(
                m10.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m10 {
                map["m10"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m11(
                m11.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m11 {
                map["m11"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m12(
                m12.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m12 {
                map["m12"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m13(
                m13.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m13 {
                map["m13"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m14(
                m14.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m14 {
                map["m14"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m15(
                m15.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m15 {
                map["m15"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m16(
                m16.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m16 {
                map["m16"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m17(
                m17.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m17 {
                map["m17"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m18(
                m18.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m18 {
                map["m18"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m19(
                m19.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m19 {
                map["m19"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_m20(
                m20.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = m20 {
                map["m20"] = serde_json::json!(geometry);
            }
            state.mission.replace_map_with_epilogue(
                epilogue.as_ref(),
                half_extent,
                &solids,
                presentation.as_ref(),
            )?;
            if let Some(geometry) = epilogue {
                map["epilogue"] = serde_json::json!(geometry);
            }
            if let Some(geometry) = m09 {
                map["m09"] = serde_json::json!(geometry);
            }
            if let Some(count) = m02_objectives {
                map["m02_objectives"] = serde_json::json!(count);
            }
            if m02_side_ward {
                map["m02_side_ward"] = serde_json::json!(true);
            }
            if let Some(m03) = m03 {
                map["m03"] = serde_json::json!(m03);
            }
            if let Some(m04) = m04 {
                map["m04"] = serde_json::json!(m04);
            }
            let teams = rules.as_ref().is_some_and(|rules| rules.mode.teams());
            // Arcade pads return on their published clocks; campaign stock,
            // on a map without a rule sheet, stays gone until the party reset.
            state.pads.reset_map(solids.clone(), teams, rules.is_some());
            if let Some(rules) = rules {
                map["rules"] = serde_json::json!(rules);
            }
            if let Some(layout) = sabotage {
                map["sabotage"] = serde_json::json!(layout);
            }
            if !water_regions.is_empty() {
                map["water_regions"] = serde_json::json!(water_regions);
            }
            // A newly registered machine cannot be paired with observations
            // from the previous world. An identical repeat keeps fresh facts.
            if state.map.as_ref() != Some(&map)
                && (map.get("walker").is_some()
                    || state
                        .map
                        .as_ref()
                        .is_some_and(|map| map.get("walker").is_some()))
            {
                state.last_snapshot = None;
            }
            state.fragged_player = None;
            state.map = Some(map);
        }
        Ok(protocol::ServerMessage::Event(event)) => {
            let tick = snapshot_tick(state);
            if let protocol::GameEvent::Frag {
                victim_id: Some(id),
                ..
            } = &event
            {
                if Some(*id) == state.player_id {
                    state.fragged_player = Some(*id);
                    if let Some(ended) = state.intent.revoke("died") {
                        push_recent_event(state, ended.to_event_json());
                    }
                }
            }
            if matches!(event, protocol::GameEvent::InputIgnored { .. }) {
                if let Ok(notice) = serde_json::to_value(&event) {
                    push_ignored_notice(state, notice);
                }
            }
            if matches!(event, protocol::GameEvent::RoundStart { .. }) {
                state.fragged_player = None;
                state.pads.reset_round();
                state.latest_debrief = None;
                if let Some(ended) = state.intent.reset_round() {
                    push_recent_event(state, ended.to_event_json());
                }
            }
            // A joined fighter does not hear a dropped gun taken out of its
            // sight; the booth (no seat) still hears every claim.
            if let (
                protocol::GameEvent::Pickup {
                    pickup_id,
                    player_id,
                    ..
                },
                Some(me),
            ) = (&event, state.player_id)
            {
                if !state.pads.hears_pickup(pickup_id, *player_id == me) {
                    return Ok(());
                }
            }
            let is_round_end = matches!(event, protocol::GameEvent::RoundEnd { .. });
            state.round_log.observe_event(
                &event,
                state.player_id,
                state.session_name.as_deref(),
                tick,
            );
            if let Ok(event_value) = serde_json::to_value(event) {
                push_recent_event(state, event_value);
            }
            if is_round_end {
                if let Some(ended) = state.intent.revoke("round_ended") {
                    push_recent_event(state, ended.to_event_json());
                }
            }
            if is_round_end && (state.player_id.is_some() || state.record.is_some()) {
                let rendered = build_tool_debrief(state, "round_end");
                let debrief_event = rendered.event.clone();
                state.latest_debrief = Some(rendered);
                push_recent_event(state, debrief_event);
            }
        }
        Ok(protocol::ServerMessage::Welcome {
            player_id,
            resume,
            fun_metrics,
            ..
        }) => {
            let same_resumed_pawn =
                state.resuming && player_id.is_some() && state.player_id == player_id;
            state.fun_metrics = fun_metrics;
            state.fragged_player = None;
            state.connection_error = None;
            state.resuming = false;
            state.map = None;
            state.last_snapshot = None;
            if !same_resumed_pawn {
                state.loadout = None;
                state.aim = None;
                state.record = None;
            }
            state.mission = Default::default();
            // The map follows the Welcome; a new seat has seen nothing yet.
            state.pads = Default::default();
            state.booth = None;
            state.player_id = player_id;
            state.connected = true;
            state.ignored_notices.clear();
            if player_id.is_some() {
                if let (Some(url), Some(token)) = (
                    state.server_url.clone(),
                    resume.filter(|token| !token.is_empty()),
                ) {
                    state.resume_slot = Some(ResumeSlot::new(url, token));
                }
            } else {
                state.resume_slot = None;
            }
            if !state.resuming {
                state.round_log.reset_session();
                state.latest_debrief = None;
                if !same_resumed_pawn {
                    state.intent.reset_session();
                }
            }
        }
        Ok(protocol::ServerMessage::Error { code, message }) => {
            push_recent_event(
                state,
                serde_json::json!({
                    "event": "server_error", "code": code, "message": message,
                }),
            );
            if !state.connected || is_final_disconnect_code(&code) {
                state.connected = false;
                state.resuming = false;
                state.resume_slot = None;
                state.player_id = None;
                state.map = None;
                state.last_snapshot = None;
                state.loadout = None;
                state.aim = None;
                state.record = None;
                state.mission = Default::default();
                let rendered_message = if code == "resume_rejected" {
                    format!(
                        "{message} (previous pawn expired or gone; no new pawn created; call join to enter)"
                    )
                } else {
                    message
                };
                state.connection_error = Some(ConnectionError {
                    code,
                    message: rendered_message,
                });
                state.ignored_notices.clear();
                state.round_log.reset_session();
                if let Some(ended) = state.intent.revoke("disconnected") {
                    push_recent_event(state, ended.to_event_json());
                }
            }
        }
        Ok(protocol::ServerMessage::Board(_)) => {}
        // The Duel line is a watcher queue for people; MCP has no queue tool,
        // so an agent is never called. Joining stays `join`.
        Ok(
            protocol::ServerMessage::SeatCall { .. } | protocol::ServerMessage::QueuePlace { .. },
        ) => {}
        Ok(protocol::ServerMessage::SpectatorFacts(facts)) => {
            // The booth is never a fighter's business. The server does not
            // send it to one; a seat that somehow hears it still drops it.
            if state.player_id.is_some() {
                state.booth = None;
                return Ok(());
            }
            if facts.pads.len() > protocol::MAX_SPECTATOR_PADS
                || facts.sprees.len() > protocol::MAX_SPECTATOR_RUNS
                || facts.chains.len() > protocol::MAX_SPECTATOR_RUNS
            {
                return Ok(());
            }
            let stale = state
                .booth
                .as_ref()
                .and_then(|booth| booth.get("tick"))
                .and_then(Value::as_u64)
                .is_some_and(|tick| tick > facts.tick);
            if !stale {
                state.booth = serde_json::to_value(facts).ok();
            }
        }
        Err(protocol::delta::ReadError::Delta(_)) => return Err("invalid snapshot delta"),
        Err(_) => {
            let raw = serde_json::from_str::<Value>(text).map_err(|_| "invalid server JSON")?;
            if !raw.is_object() {
                return Err("invalid server message object");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("map_info") {
                return Err("invalid map geometry message");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("loadout") {
                return Err("invalid loadout message");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("aim") {
                return Err("invalid aim message");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("record") {
                return Err("invalid record message");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("mission") {
                return Err("invalid mission message");
            }
            if raw.get("type").and_then(|v| v.as_str()) == Some("event") {
                push_recent_event(state, raw);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod mcp_tests {
    use super::*;

    #[test]
    fn private_aim_is_validated_and_retained_in_full_observe() {
        let owner = Uuid::from_u128(69);
        let mut state = ToolState {
            player_id: Some(owner),
            connected: true,
            last_snapshot: Some(serde_json::json!({"tick": 30, "players": []})),
            ..Default::default()
        };
        let valid = serde_json::json!({"type":"aim", "player_id":owner, "tick":30,
            "weapon":"rail", "cone_microradians":12000, "raise_ready_at":37});
        ingest_server_text(&mut state, &valid.to_string()).unwrap();
        let held = state.aim.clone();
        let observed = build_observe_result(&state);
        assert_eq!(observed["aim"]["cone_microradians"], 12000);
        assert_eq!(observed["aim"]["raise_ready_at"], 37);
        for patch in [
            serde_json::json!({"tick":29}),
            serde_json::json!({"player_id":Uuid::nil()}),
            serde_json::json!({"cone_microradians":190001}),
            serde_json::json!({"cone_microradians":"0"}),
            serde_json::json!({"raise_ready_at":38}),
            serde_json::json!({"weapon":"unknown"}),
        ] {
            let mut bad = valid.clone();
            bad.as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            assert!(ingest_server_text(&mut state, &bad.to_string()).is_err());
            assert_eq!(state.aim, held);
        }
    }

    #[test]
    fn walker_observation_requires_its_current_registered_world() {
        let map = localexception_server::maps::AuthoredMap::read(
            include_bytes!("../../server/maps/test/walker_foundation_development.json").as_slice(),
        )
        .unwrap();
        let sim = localexception_server::sim::GameState::with_authored_map(map);
        let map_text = serde_json::to_string(&sim.map_info()).unwrap();
        let mut snapshot = sim.snapshot();
        let wire = |snapshot: &protocol::Snapshot| {
            serde_json::to_string(&protocol::ServerMessage::Snapshot(snapshot.clone())).unwrap()
        };
        let mut state = ToolState::default();
        ingest_server_text(&mut state, &wire(&snapshot)).unwrap();
        assert!(
            state.last_snapshot.is_none(),
            "machine facts require their map first"
        );
        ingest_server_text(&mut state, &map_text).unwrap();
        ingest_server_text(&mut state, &wire(&snapshot)).unwrap();
        let dormant = state.last_snapshot.clone();
        assert!(dormant.is_some());
        let mut missing = snapshot.clone();
        missing.walker = None;
        ingest_server_text(&mut state, &wire(&missing)).unwrap();
        assert_eq!(
            state.last_snapshot, dormant,
            "registered machine cannot disappear"
        );

        snapshot.tick = 10;
        let walker = snapshot.walker.as_mut().unwrap();
        walker.phase = protocol::WalkerPhase::Recovery;
        walker.phase_started = 10;
        walker.phase_ends = 10 + protocol::WALKER_RECOVERY;
        walker.feet = [8.0, 0.0, 0.0];
        ingest_server_text(&mut state, &wire(&snapshot)).unwrap();
        let accepted = state.last_snapshot.clone();
        assert_eq!(accepted.as_ref().unwrap()["walker"]["feet"][0], 8.0);
        for feet in [[31.0, 0.0, 0.0], [40.0, 0.0, 0.0]] {
            let mut invalid = snapshot.clone();
            invalid.walker.as_mut().unwrap().feet = feet;
            // Both shapes pass the independent state validator. The first
            // center is inside the arena but its translated body crosses it.
            invalid
                .walker
                .as_ref()
                .unwrap()
                .validate(invalid.tick)
                .unwrap();
            ingest_server_text(&mut state, &wire(&invalid)).unwrap();
            assert_eq!(
                state.last_snapshot, accepted,
                "reject translated body at {feet:?}"
            );
        }
        let mut malformed = snapshot.clone();
        malformed.walker.as_mut().unwrap().stage = 2;
        ingest_server_text(&mut state, &wire(&malformed)).unwrap();
        assert_eq!(state.last_snapshot, accepted);
        let mut other_world = snapshot.clone();
        other_world.map_id += 1;
        ingest_server_text(&mut state, &wire(&other_world)).unwrap();
        assert_eq!(
            state.last_snapshot, accepted,
            "a different map cannot reuse these solids"
        );

        let ordinary = localexception_server::sim::GameState::new();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&ordinary.map_info()).unwrap(),
        )
        .unwrap();
        assert!(
            state.last_snapshot.is_none(),
            "map rotation retires old machine observations"
        );
        ingest_server_text(&mut state, &wire(&snapshot)).unwrap();
        assert!(
            state.last_snapshot.is_none(),
            "ordinary map cannot publish an unregistered machine"
        );
        ingest_server_text(&mut state, &wire(&ordinary.snapshot())).unwrap();
        assert!(state.last_snapshot.is_some());
        ingest_server_text(&mut state, &map_text).unwrap();
        assert!(
            state.last_snapshot.is_none(),
            "entering the range waits for matching facts"
        );
        ingest_server_text(&mut state, &wire(&sim.snapshot())).unwrap();
        let matching = state.last_snapshot.clone();
        ingest_server_text(&mut state, &map_text).unwrap();
        assert_eq!(
            state.last_snapshot, matching,
            "identical map delivery retains accepted facts"
        );
    }

    #[test]
    fn vehicle_seat_requests_use_the_existing_strict_action_schema() {
        for (name, seat) in [
            ("driver", protocol::VehicleSeat::Driver),
            ("gunner", protocol::VehicleSeat::Gunner),
        ] {
            assert_eq!(
                validate_act_arguments(&serde_json::json!({"seat":name}))
                    .unwrap()
                    .seat,
                Some(seat)
            );
        }
        for value in [
            serde_json::json!("pilot"),
            serde_json::json!(1),
            serde_json::Value::Null,
        ] {
            assert!(validate_act_arguments(&serde_json::json!({"seat":value})).is_err());
        }
        assert!(validate_act_arguments(&serde_json::json!({"vehicle_id":1})).is_err());
    }

    #[test]
    fn act_refuses_a_view_tick_and_never_sends_one() {
        // Agents aim at present server state; lag compensation is a human
        // client's fact, so the slow control plane neither accepts nor sends it.
        let refused = validate_act_arguments(&serde_json::json!({"fire":true,"view_tick":10.5}));
        assert_eq!(
            refused.unwrap_err(),
            "schema error: unknown act field 'view_tick'"
        );
        let action = validate_act_arguments(&serde_json::json!({"fire":true})).unwrap();
        assert_eq!(action.view_tick, None);
        let wire = serde_json::to_string(&action).unwrap();
        assert!(!wire.contains("view_tick"), "{wire}");
    }

    #[test]
    fn vehicle_observation_preserves_water_and_rejects_invalid_facts() {
        let mut sim = localexception_server::sim::GameState::with_map(
            localexception_server::sim::MapKind::HoldfastAtoll,
            false,
        );
        sim.start_round();
        let mut state = ToolState::default();
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        assert_eq!(
            state.map.as_ref().unwrap()["water_regions"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        let snapshot = sim.snapshot();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Snapshot(snapshot.clone())).unwrap(),
        )
        .unwrap();
        let valid = state.last_snapshot.clone();
        let mut invalid = snapshot.clone();
        invalid.vehicles[0].hp = 401;
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Snapshot(invalid)).unwrap(),
        )
        .unwrap();
        assert_eq!(state.last_snapshot, valid);
        let mut duplicate = snapshot;
        duplicate.vehicles.push(duplicate.vehicles[0].clone());
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Snapshot(duplicate)).unwrap(),
        )
        .unwrap();
        assert_eq!(state.last_snapshot, valid);
    }

    #[test]
    fn m04_bundled_wire_observe_tools_and_clinic_handoff_share_the_contract() {
        let map = localexception_server::maps::AuthoredSource::Mission(
            protocol::MissionId::NoticeToVacate,
        )
        .load()
        .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        sim.enable_campaign_run().unwrap();
        let id = Uuid::from_u128(104);
        sim.add_player(id, "Town partner".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        let map_wire = serde_json::to_value(sim.map_info()).unwrap();
        let mission_wire = serde_json::to_value(sim.mission_message().unwrap()).unwrap();
        for message in [
            sim.map_info(),
            sim.mission_message().unwrap(),
            protocol::ServerMessage::Snapshot(sim.snapshot()),
        ] {
            ingest_server_text(&mut state, &serde_json::to_string(&message).unwrap()).unwrap();
        }
        let call = |name: &str, arguments: Value| {
            req(
                "tools/call",
                Some(serde_json::json!({"name":name,"arguments":arguments})),
            )
        };
        let observed = tool_structured(
            handle_mcp_request(
                call("observe", serde_json::json!({"detail": "full"})),
                &mut state,
            )
            .response
            .result
            .unwrap(),
        );
        assert_eq!(observed["map"]["map_id"], 1004);
        assert_eq!(observed["map"]["m04"], map_wire["m04"]);
        assert_eq!(observed["mission"]["m04"], mission_wire["state"]["m04"]);
        assert_eq!(
            observed["mission"]["rules"],
            serde_json::json!({"difficulty":"standard","revision":localexception_server::protocol::CAMPAIGN_RULES_REVISION})
        );
        let tools = handle_mcp_request(req("tools/list", None), &mut state)
            .response
            .result
            .unwrap();
        for name in ["mission_ready", "mission_continue"] {
            let schema = tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap();
            assert!(schema["inputSchema"]["properties"]["id"]["enum"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!("notice_to_vacate")));
        }
        let ready = handle_mcp_request(
            call(
                "mission_ready",
                serde_json::json!({"id":"notice_to_vacate","attempt":1}),
            ),
            &mut state,
        )
        .pending_mission_ready
        .unwrap();
        assert_eq!(ready.id, protocol::MissionId::NoticeToVacate);
        assert!(!state.mission.state.as_ref().unwrap().party[0].ready);
        assert!(sim.acknowledge_mission(id, ready));
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();

        // Use the prepared bundled shutter world and a shared typed state fixture.
        // The server owns gate completion; this adapter test checks wire ordering.
        let mut handoff = state.clone();
        let mut clinic = sim.mission_message().unwrap();
        let protocol::ServerMessage::Mission { state: facts, .. } = &mut clinic else {
            panic!("bundled mission message required");
        };
        facts.m04.as_mut().unwrap().clinic_secured = true;
        ingest_server_text(&mut handoff, &serde_json::to_string(&clinic).unwrap()).unwrap();
        let action = protocol::Action {
            weapon_swap: Some(protocol::WeaponType::Flechette),
            ..Default::default()
        };
        let mut navigator = localexception_server::navigation::Navigator::default();
        assert_eq!(
            handoff
                .mission
                .steer(
                    &mut navigator,
                    sim.map.navigation(),
                    id,
                    &sim.snapshot(),
                    action.clone()
                )
                .weapon_swap,
            action.weapon_swap
        );
        let closed_map = sim.map.clone();
        sim.map = sim.map.prepared_m04_world().unwrap();
        let opened_map = sim.map_info();
        ingest_server_text(&mut handoff, &serde_json::to_string(&opened_map).unwrap()).unwrap();
        assert!(build_observe_result(&handoff)["map"]["m04"]["clinic_open"]
            .as_bool()
            .unwrap());
        let blocked = handoff.mission.steer(
            &mut navigator,
            sim.map.navigation(),
            id,
            &sim.snapshot(),
            action.clone(),
        );
        assert_eq!(
            serde_json::to_value(blocked).unwrap(),
            serde_json::to_value(protocol::Action::default()).unwrap()
        );
        assert!(
            ingest_server_text(&mut handoff, &serde_json::to_string(&clinic).unwrap()).is_err()
        );
        let protocol::ServerMessage::Mission { state: facts, .. } = &mut clinic else {
            panic!("bundled mission message required");
        };
        facts.m04.as_mut().unwrap().clinic_open = true;
        ingest_server_text(&mut handoff, &serde_json::to_string(&clinic).unwrap()).unwrap();
        assert_eq!(
            handoff
                .mission
                .steer(
                    &mut navigator,
                    sim.map.navigation(),
                    id,
                    &sim.snapshot(),
                    action.clone()
                )
                .weapon_swap,
            action.weapon_swap
        );
        assert_eq!(
            build_observe_result(&handoff)["mission"]["m04"]["clinic_open"],
            true
        );

        sim.map = closed_map;
        sim.players
            .iter_mut()
            .find(|player| player.id == id)
            .unwrap()
            .hp = 0;
        sim.tick(0.05);
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        let continued = state.mission.continuation(Some(id)).unwrap();
        let outcome = handle_mcp_request(
            call("mission_continue", serde_json::to_value(continued).unwrap()),
            &mut state,
        );
        assert_eq!(
            outcome.pending_mission_continue.unwrap().id,
            protocol::MissionId::NoticeToVacate
        );
        assert!(sim.continue_mission(id, outcome.pending_mission_continue.unwrap()));
        assert!(!sim.continue_mission(id, outcome.pending_mission_continue.unwrap()));
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["mission"]["attempt"], 2);
        assert_eq!(observed["mission"]["run"]["continues"], 2);
        assert_eq!(observed["mission"]["m04"]["clinic_open"], false);
        assert_eq!(
            observed["mission"]["m04"]["completed"],
            serde_json::json!([])
        );
    }

    #[test]
    fn custody_range_observation_carries_placed_mines_and_auditor_budgets() {
        let map = localexception_server::maps::AuthoredMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../server/maps/test/custody-range.json"),
        )
        .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        let id = Uuid::from_u128(92);
        sim.add_player(id, "Free agent".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        // Walk into the audit bay so its Auditor is placed, then press the
        // ordinary placement through the same validated act arguments.
        let place = validate_act_arguments(&serde_json::json!({"place_mine": true})).unwrap();
        assert!(place.place_mine);
        for _ in 0..3 {
            sim.tick(0.05);
        }
        let snapshot = protocol::ServerMessage::Snapshot(sim.snapshot());
        ingest_server_text(&mut state, &serde_json::to_string(&snapshot).unwrap()).unwrap();
        let observed = build_observe_result(&state);
        let auditors = observed["auditors"].as_array().unwrap();
        assert_eq!(auditors.len(), 1);
        assert_eq!(auditors[0]["repairs_left"], 2);
        assert!(auditors[0].get("channel_target").is_none());
        assert!(
            observed.get("mines").is_none(),
            "omitted while nothing is placed"
        );
        let mut forged = serde_json::to_value(&snapshot).unwrap();
        forged["mines"] = serde_json::json!([{"id":1,"owner_id":id,"position":[0,1,0],
            "normal":[0,1,0],"phase":"armed","phase_started":0,"phase_ends":0,"extra":true}]);
        ingest_server_text(&mut state, &forged.to_string()).unwrap();
        assert!(build_observe_result(&state).get("mines").is_none());
        forged["mines"][0].as_object_mut().unwrap().remove("extra");
        forged["mines"][0]["phase"] = serde_json::json!("arming");
        ingest_server_text(&mut state, &forged.to_string()).unwrap();
        assert!(
            build_observe_result(&state).get("mines").is_none(),
            "an empty arming window is refused"
        );
        forged["mines"][0]["phase_ends"] = serde_json::json!(40);
        ingest_server_text(&mut state, &forged.to_string()).unwrap();
        assert_eq!(build_observe_result(&state)["mines"][0]["phase"], "arming");
    }

    #[test]
    fn observe_full_carries_a_jumping_fighter_as_airborne_and_omits_it_grounded() {
        let mut sim = localexception_server::sim::GameState::new();
        sim.start_round();
        let id = Uuid::from_u128(93);
        sim.add_player(id, "Hopper".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        sim.tick(0.05);
        let grounded = protocol::ServerMessage::Snapshot(sim.snapshot());
        ingest_server_text(&mut state, &serde_json::to_string(&grounded).unwrap()).unwrap();
        assert!(build_observe_result(&state)["players"][0]
            .get("airborne")
            .is_none());
        sim.set_action(
            id,
            protocol::Action {
                seq: Some(1),
                jump: true,
                ..Default::default()
            },
        );
        sim.tick(0.05);
        let rising = protocol::ServerMessage::Snapshot(sim.snapshot());
        ingest_server_text(&mut state, &serde_json::to_string(&rising).unwrap()).unwrap();
        assert_eq!(
            build_observe_result(&state)["players"][0]["airborne"],
            serde_json::json!(true)
        );
    }

    #[test]
    fn observe_full_keeps_a_heard_shot_cut_as_the_server_sent_it() {
        // Gameplay 67: a shot from a rival the fighter only hears arrives cut
        // to where the rival sounds; observe passes it on as received.
        let mut sim = localexception_server::sim::GameState::new();
        sim.start_round();
        let (me, rival) = (Uuid::from_u128(96), Uuid::from_u128(97));
        sim.add_player(me, "Me".into(), protocol::Role::Agent);
        sim.add_player(rival, "Rival".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(me),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        let mut snapshot = sim.snapshot();
        let heard = localexception_server::interest::coarsen(
            &protocol::ShotResult {
                sense: None,
                shooter_id: rival,
                shooter: "Rival".into(),
                hit: false,
                target_id: None,
                target: None,
                damage: 0,
                target_hp_after: None,
                trace: Some(protocol::ShotTrace {
                    vehicle_id: None,
                    weapon: protocol::WeaponType::Scatter,
                    origin: [10.0, 1.6, 4.0],
                    end: [2.0, 1.6, 4.0],
                    impact: protocol::ShotImpact::Range,
                    pellets: Vec::new(),
                }),
                killed: false,
                zone: None,
            },
            [12.0, 1.6, 5.0],
        );
        snapshot.shot_results = vec![heard];
        let text = serde_json::to_string(&protocol::ServerMessage::Snapshot(snapshot)).unwrap();
        ingest_server_text(&mut state, &text).unwrap();
        let observed = build_observe_result(&state);
        let shot = &observed["shot_results"][0];
        assert_eq!(shot["sense"], "heard", "{shot}");
        assert_eq!(shot["trace"]["origin"], shot["trace"]["end"], "{shot}");
        assert_eq!(shot["trace"]["weapon"], "scatter", "{shot}");
        assert!(shot["trace"].get("pellets").is_none(), "{shot}");
    }

    #[test]
    fn observe_full_names_the_zone_a_shot_struck_and_omits_it_on_a_miss() {
        let mut sim = localexception_server::sim::GameState::new();
        sim.start_round();
        sim.pickups.clear();
        let (shooter, target) = (Uuid::from_u128(94), Uuid::from_u128(95));
        sim.add_player(shooter, "Shooter".into(), protocol::Role::Agent);
        sim.add_player(target, "Target".into(), protocol::Role::Agent);
        let floor = localexception_server::sim::PLAYER_FLOOR_Y;
        for (index, x) in [(0, 0.0), (1, 8.0)] {
            let p = &mut sim.players[index];
            [p.x, p.y, p.z] = [x, floor, 0.0];
            p.vy = 0.0;
            p.weapon = protocol::WeaponType::Tack;
        }
        sim.spawn_shields.clear();
        let mut state = ToolState {
            player_id: Some(shooter),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        for (height, zone) in [(0.45, Some("legs")), (4.0, None)] {
            sim.players[0].fire_cooldown = 0;
            sim.set_action(
                shooter,
                protocol::Action {
                    seq: Some(1),
                    fire: true,
                    look_at: Some(protocol::LookAt {
                        x: Some(8.0),
                        y: Some(height),
                        z: Some(0.0),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            sim.tick(0.05);
            let snapshot = protocol::ServerMessage::Snapshot(sim.snapshot());
            ingest_server_text(&mut state, &serde_json::to_string(&snapshot).unwrap()).unwrap();
            let observed = build_observe_result(&state);
            let shot = &observed["shot_results"][0];
            assert_eq!(shot.get("zone").and_then(|z| z.as_str()), zone, "{shot}");
            assert!(shot.get("head").is_none(), "the old flag is gone: {shot}");
            sim.set_action(shooter, protocol::Action::default());
            for _ in 0..6 {
                sim.tick(0.05);
            }
        }
    }

    #[test]
    fn remote_controls_preserve_world_aim_and_strict_observation() {
        let placement = validate_act_arguments(&serde_json::json!({
            "place_remote_mine":true,"look_at":{"x":3,"y":0,"z":0}
        }))
        .unwrap();
        assert!(placement.place_remote_mine && placement.look_at.is_some());
        assert!(
            !placement.place_mine && !placement.throw_grenade && !placement.trigger_remote_mines
        );
        let trigger =
            validate_act_arguments(&serde_json::json!({"trigger_remote_mines":true})).unwrap();
        assert!(trigger.trigger_remote_mines && !trigger.place_remote_mine);
        for field in ["place_remote_mine", "trigger_remote_mines"] {
            for value in [
                serde_json::json!(1),
                serde_json::json!("true"),
                serde_json::Value::Null,
            ] {
                let mut arguments = serde_json::Map::new();
                arguments.insert(field.into(), value);
                assert!(validate_act_arguments(&arguments.into()).is_err());
            }
        }
        let mut sim = localexception_server::sim::GameState::new();
        sim.start_round();
        let id = Uuid::from_u128(93);
        sim.add_player(id, "Free agent".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        let mut snapshot =
            serde_json::to_value(protocol::ServerMessage::Snapshot(sim.snapshot())).unwrap();
        snapshot["remote_mines"] = serde_json::json!([{
            "id":1,"owner_id":id,"position":[0,0.12,0],"normal":[0,1,0],
            "phase":"armed","phase_started":0,"phase_ends":0
        }]);
        ingest_server_text(&mut state, &snapshot.to_string()).unwrap();
        assert_eq!(
            build_observe_result(&state)["remote_mines"][0]["phase"],
            "armed"
        );
        let valid = state.last_snapshot.clone();
        for patch in [
            serde_json::json!({"phase":"tripped"}),
            serde_json::json!({"phase_started":1}),
            serde_json::json!({"normal":[0,0,0]}),
        ] {
            let mut invalid = snapshot.clone();
            invalid["remote_mines"][0]
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            ingest_server_text(&mut state, &invalid.to_string()).unwrap();
            assert_eq!(state.last_snapshot, valid);
        }
        let mut duplicate = snapshot.clone();
        duplicate["remote_mines"]
            .as_array_mut()
            .unwrap()
            .push(snapshot["remote_mines"][0].clone());
        ingest_server_text(&mut state, &duplicate.to_string()).unwrap();
        assert_eq!(state.last_snapshot, valid);
    }

    #[test]
    fn m02_observation_readiness_and_panel_validation_share_the_server_contract() {
        let map = localexception_server::maps::AuthoredMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../server/maps/test/m02-wire-fixture.json"),
        )
        .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        let id = Uuid::from_u128(91);
        sim.add_player(id, "Free agent".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            last_snapshot: Some(serde_json::json!({"tick": 0, "players": []})),
            ..Default::default()
        };
        let map_text = serde_json::to_string(&sim.map_info()).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&map_text).unwrap()["m02_objectives"],
            3
        );
        let mut legacy_map: Value = serde_json::from_str(&map_text).unwrap();
        legacy_map.as_object_mut().unwrap().remove("m02_objectives");
        let mut unmarked = ToolState::default();
        ingest_server_text(&mut unmarked, &legacy_map.to_string()).unwrap();
        assert!(ingest_server_text(
            &mut unmarked,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap()
        )
        .is_err());
        ingest_server_text(&mut state, &map_text).unwrap();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            build_observe_result(&state)["mission"]["m02"]["current"]["id"],
            "ward_reached"
        );
        assert_eq!(
            build_observe_result(&state)["mission"]["m02"]["ward_secured"],
            false
        );
        assert_eq!(build_observe_result(&state)["mission"]["phase"], "briefing");
        let mut missing_ward_fact: Value =
            serde_json::to_value(sim.mission_message().unwrap()).unwrap();
        missing_ward_fact["state"]["m02"]
            .as_object_mut()
            .unwrap()
            .remove("ward_secured");
        assert!(ingest_server_text(&mut state, &missing_ward_fact.to_string()).is_err());
        let request = || McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(91)),
            method: "tools/call".into(),
            params: Some(
                serde_json::json!({"name":"mission_ready","arguments":{"id":"persons_unknown","attempt":1}}),
            ),
        };
        let outcome = handle_mcp_request(request(), &mut state);
        assert_eq!(
            outcome.pending_mission_ready.unwrap().id,
            protocol::MissionId::PersonsUnknown
        );
        assert!(sim.acknowledge_mission(id, outcome.pending_mission_ready.unwrap()));
        sim.tick(0.05);
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["mission"]["phase"], "in_progress");
        assert_eq!(observed["mission"]["m02"]["completed"][0], "ward_reached");
        assert_eq!(
            observed["mission"]["m02"]["current"]["id"],
            "correction_stopped"
        );
        assert!(handle_mcp_request(request(), &mut state)
            .pending_mission_ready
            .is_none());
        let mut bad = serde_json::to_value(sim.mission_message().unwrap()).unwrap();
        // Index 0 is a gate signal lamp, never a usable panel.
        bad["state"]["m02"]["current"]["action"]["target"]["decoration"] = serde_json::json!(0);
        assert!(ingest_server_text(&mut state, &bad.to_string()).is_err());
        assert_eq!(
            build_observe_result(&state)["mission"]["m02"]["current"]["action"]["target"]
                ["decoration"],
            2
        );
    }

    #[test]
    fn participant_record_is_validated_and_shared_with_observe() {
        let record: protocol::PlayerRecord =
            serde_json::from_str(include_str!("../../client/golden/player_record.json")).unwrap();
        let mut state = ToolState {
            player_id: Some(record.player_id),
            connected: true,
            last_snapshot: Some(serde_json::json!({"tick": record.tick, "players": []})),
            ..Default::default()
        };
        let message =
            serde_json::to_string(&protocol::ServerMessage::Record(record.clone())).unwrap();
        ingest_server_text(&mut state, &message).unwrap();
        ingest_server_text(&mut state, &message).unwrap();
        assert_eq!(
            build_observe_result(&state)["record"],
            serde_json::to_value(&record).unwrap()
        );
        let mut invalid = record.clone();
        invalid.total.weapons[0].kills = 10;
        assert!(ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Record(invalid)).unwrap()
        )
        .is_err());
        assert_eq!(state.record, Some(record));
        assert!(ingest_server_text(&mut state, r#"{"type":"record","version":99}"#).is_err());
        ingest_server_text(
            &mut state,
            r#"{"type":"welcome","role":"spectator","player_id":null}"#,
        )
        .unwrap();
        assert!(state.record.is_none());
        assert!(
            ingest_server_text(&mut state, &message).is_err(),
            "spectators cannot receive participant records"
        );
    }

    #[test]
    fn m06_observation_retains_geometry_and_rejects_invented_carried_passengers() {
        let map =
            localexception_server::maps::AuthoredSource::Mission(protocol::MissionId::PortOfEntry)
                .load()
                .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        let id = Uuid::new_v4();
        sim.add_player(id, "Port reader".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        let map_text = serde_json::to_string(&sim.map_info()).unwrap();
        ingest_server_text(&mut state, &map_text).unwrap();
        assert_eq!(state.map.as_ref().unwrap()["map_id"], 1006);
        assert_eq!(
            state.map.as_ref().unwrap()["m06"]["objectives"]
                .as_array()
                .unwrap()
                .len(),
            6
        );
        let mission_text = serde_json::to_string(&sim.mission_message().unwrap()).unwrap();
        ingest_server_text(&mut state, &mission_text).unwrap();
        assert_eq!(
            state.mission.readiness(Some(id)).unwrap().id,
            protocol::MissionId::PortOfEntry
        );
        let mut forged: Value = serde_json::from_str(&mission_text).unwrap();
        forged["state"]["m06"]["carried_evacuated_workers"] = serde_json::json!(["splice"]);
        assert!(ingest_server_text(&mut state, &forged.to_string()).is_err());
        ingest_server_text(&mut state, &mission_text).unwrap();
        let mut unknown: Value = serde_json::from_str(&map_text).unwrap();
        unknown["m06"]["fake_gate"] = true.into();
        assert!(ingest_server_text(&mut ToolState::default(), &unknown.to_string()).is_err());
        let mut absent: Value = serde_json::from_str(&map_text).unwrap();
        absent.as_object_mut().unwrap().remove("m06");
        let mut missing = ToolState::default();
        ingest_server_text(&mut missing, &absent.to_string()).unwrap();
        assert!(ingest_server_text(&mut missing, &mission_text).is_err());
    }

    #[test]
    fn continue_tool_requires_current_dead_owner_and_server_confirmation() {
        let map =
            localexception_server::maps::AuthoredSource::Mission(protocol::MissionId::RecallNotice)
                .load()
                .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        sim.enable_campaign_run().unwrap();
        let id = Uuid::new_v4();
        sim.add_player(id, "Runner".into(), protocol::Role::Agent);
        sim.acknowledge_mission(
            id,
            protocol::MissionReady {
                id: protocol::MissionId::RecallNotice,
                attempt: 1,
            },
        );
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        sim.players[0].hp = 0;
        sim.tick(0.05);
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        let args = serde_json::to_value(state.mission.continuation(Some(id)).unwrap()).unwrap();
        let call = |args| McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(1.into()),
            method: "tools/call".into(),
            params: Some(serde_json::json!({"name":"mission_continue", "arguments":args})),
        };
        for patch in [
            serde_json::json!({"attempt":2}),
            serde_json::json!({"run_id":Uuid::nil()}),
            serde_json::json!({"extra":true}),
        ] {
            let mut invalid = args.clone();
            for (key, value) in patch.as_object().unwrap() {
                invalid[key] = value.clone();
            }
            let result = handle_mcp_request(call(invalid), &mut state);
            assert!(result.pending_mission_continue.is_none());
            assert_eq!(result.response.result.unwrap()["isError"], true);
        }
        for (connected, player_id) in [
            (false, Some(id)),
            (true, None),
            (true, Some(Uuid::new_v4())),
        ] {
            let mut denied = state.clone();
            denied.connected = connected;
            denied.player_id = player_id;
            assert!(handle_mcp_request(call(args.clone()), &mut denied)
                .pending_mission_continue
                .is_none());
        }
        let request = handle_mcp_request(call(args.clone()), &mut state)
            .pending_mission_continue
            .unwrap();
        assert_eq!(
            state.mission.state.as_ref().unwrap().run.unwrap().continues,
            3
        );
        assert!(sim.continue_mission(id, request));
        assert!(!sim.continue_mission(id, request));
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Snapshot(sim.snapshot())).unwrap(),
        )
        .unwrap();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            build_observe_result(&state)["mission"]["run"]["continues"],
            2
        );
        assert!(handle_mcp_request(call(args), &mut state)
            .pending_mission_continue
            .is_none());
    }

    #[test]
    fn mission_observe_and_use_share_the_server_contract() {
        let map = localexception_server::maps::AuthoredMap::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../server/maps/m01-recall-notice.json"),
        )
        .unwrap();
        let mut sim = localexception_server::sim::GameState::with_authored_map(map);
        sim.set_campaign_difficulty(localexception_server::protocol::CampaignDifficulty::Assisted)
            .unwrap();
        let id = Uuid::from_u128(1);
        sim.add_player(id, "Partner".into(), protocol::Role::Agent);
        let mut state = ToolState {
            player_id: Some(id),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&protocol::ServerMessage::Snapshot(sim.snapshot())).unwrap(),
        )
        .unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["mission"]["phase"], "briefing");
        assert_eq!(
            observed["mission"]["rules"],
            serde_json::json!({"difficulty":"assisted","revision":localexception_server::protocol::CAMPAIGN_RULES_REVISION})
        );
        assert_eq!(observed["mission"]["party"][0]["ready"], false);
        assert_eq!(observed["mission"]["party"][0]["id"], id.to_string());
        assert_eq!(observed["map"]["mission"]["id"], "recall_notice");
        let request = |arguments| McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(serde_json::json!(1)),
            method: "tools/call".into(),
            params: Some(serde_json::json!({"name":"mission_ready","arguments":arguments})),
        };
        let arguments = serde_json::json!({"id":"recall_notice","attempt":1});
        for invalid in [
            Value::Null,
            serde_json::json!({}),
            serde_json::json!({"id":"unknown","attempt":1}),
            serde_json::json!({"id":"recall_notice","attempt":0}),
            serde_json::json!({"id":"recall_notice","attempt":2}),
            serde_json::json!({"id":"recall_notice","attempt":"1"}),
            serde_json::json!({"id":"recall_notice","attempt":1,"ready":false}),
        ] {
            let result = handle_mcp_request(request(invalid), &mut state);
            assert!(result.pending_mission_ready.is_none());
            assert_eq!(result.response.result.unwrap()["isError"], true);
        }
        for (connected, player) in [
            (false, Some(id)),
            (true, None),
            (true, Some(Uuid::new_v4())),
        ] {
            let mut rejected = state.clone();
            rejected.connected = connected;
            rejected.player_id = player;
            let result = handle_mcp_request(request(arguments.clone()), &mut rejected);
            assert!(result.pending_mission_ready.is_none());
            assert_eq!(result.response.result.unwrap()["isError"], true);
        }
        let outcome = handle_mcp_request(request(arguments.clone()), &mut state);
        assert!(
            !state.mission.state.as_ref().unwrap().party[0].ready,
            "sending is not acceptance"
        );
        assert!(sim.acknowledge_mission(id, outcome.pending_mission_ready.unwrap()));
        ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            build_observe_result(&state)["mission"]["phase"],
            "find_transfer"
        );
        let repeat = handle_mcp_request(request(arguments), &mut state);
        assert!(repeat.pending_mission_ready.is_none());
        assert_ne!(repeat.response.result.unwrap()["isError"], true);
        assert!(
            validate_act_arguments(&serde_json::json!({"interact":true}))
                .unwrap()
                .interact
        );
        assert!(
            !validate_act_arguments(&serde_json::json!({"interact":false}))
                .unwrap()
                .interact
        );
        for value in [
            serde_json::json!("true"),
            serde_json::json!(1),
            serde_json::Value::Null,
        ] {
            assert!(validate_act_arguments(&serde_json::json!({"interact":value})).is_err());
            assert!(validate_act_arguments(&serde_json::json!({"throw_grenade":value})).is_err());
            assert!(validate_act_arguments(&serde_json::json!({"place_mine":value})).is_err());
        }
        assert!(
            validate_act_arguments(&serde_json::json!({"throw_grenade":true}))
                .unwrap()
                .throw_grenade
        );
        assert!(
            !validate_act_arguments(&serde_json::json!({"throw_grenade":false}))
                .unwrap()
                .throw_grenade
        );
        let placed = validate_act_arguments(&serde_json::json!({"place_mine":true})).unwrap();
        assert!(placed.place_mine && !placed.throw_grenade);
        assert!(
            !validate_act_arguments(&serde_json::json!({"place_mine":false}))
                .unwrap()
                .place_mine
        );
        assert!(ingest_server_text(&mut state, r#"{"type":"mission","state":[]}"#).is_err());
        let legacy = localexception_server::sim::GameState::new().map_info();
        ingest_server_text(&mut state, &serde_json::to_string(&legacy).unwrap()).unwrap();
        assert!(state.mission.state.is_none());
        assert!(ingest_server_text(
            &mut state,
            &serde_json::to_string(&sim.mission_message().unwrap()).unwrap()
        )
        .is_err());
    }

    #[test]
    fn m11_map_and_mission_use_the_existing_observation_connection() {
        let map = localexception_server::maps::AuthoredSource::Mission(
            protocol::MissionId::RightOfSearch,
        )
        .load()
        .unwrap();
        let sim = localexception_server::sim::GameState::with_authored_map(map);
        let mut state = ToolState::default();
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        let message = sim.mission_message().unwrap();
        ingest_server_text(&mut state, &serde_json::to_string(&message).unwrap()).unwrap();
        assert_eq!(
            state.mission.state.as_ref().unwrap().id,
            protocol::MissionId::RightOfSearch
        );
        assert!(state.map.as_ref().unwrap().get("m11").is_some());
    }

    #[test]
    fn m14_observation_retains_ordered_fall_and_refuses_stale_facts() {
        let vectors: Value =
            serde_json::from_str(include_str!("../../client/golden/m14_fact_vectors.json"))
                .unwrap();
        let mut state = ToolState {
            player_id: Some(serde_json::from_value(vectors["participant"].clone()).unwrap()),
            connected: true,
            ..Default::default()
        };
        ingest_server_text(&mut state, &vectors["map_info"].to_string()).unwrap();
        let mut fell = false;
        for sample in vectors["valid"].as_array().unwrap() {
            if sample["name"] == "retry_briefing" {
                continue;
            }
            if sample["state"]["m14"]["machine_fallen"] == true && !fell {
                ingest_server_text(&mut state, &vectors["fallen_map_info"].to_string()).unwrap();
                assert!(
                    state.last_snapshot.is_none(),
                    "fall retires stale live Walker observation"
                );
                fell = true;
            }
            let message = serde_json::json!({"type":"mission", "tick":sample["tick"], "state":sample["state"]});
            ingest_server_text(&mut state, &message.to_string()).unwrap();
            let snapshot: protocol::Snapshot =
                serde_json::from_value(sample["snapshot"].clone()).unwrap();
            ingest_server_text(
                &mut state,
                &serde_json::to_string(&protocol::ServerMessage::Snapshot(snapshot)).unwrap(),
            )
            .unwrap();
            let observation = build_observe_result(&state);
            assert_eq!(observation["mission"]["id"], "launch_authority");
            assert_eq!(observation["mission"]["m14"], sample["state"]["m14"]);
            assert_eq!(observation["map"]["m14"]["fallen"], fell);
            if sample["name"] == "briefing" {
                let ready = validate_mission_ready(
                    serde_json::json!({"id":"launch_authority","attempt":1}),
                    &state,
                )
                .unwrap()
                .unwrap();
                assert_eq!(ready.id, protocol::MissionId::LaunchAuthority);
            }
        }
        assert!(fell);
        assert_eq!(
            state.mission.state.as_ref().unwrap().phase,
            protocol::MissionPhase::Departed
        );
        let before = build_observe_result(&state);
        let stale = serde_json::json!({"type":"mission","tick":vectors["valid"][1]["tick"],"state":vectors["valid"][1]["state"]});
        assert!(ingest_server_text(&mut state, &stale.to_string()).is_err());
        assert_eq!(build_observe_result(&state), before);
    }

    #[test]
    fn campaign_tool_schemas_offer_every_built_mission_and_ready_the_epilogue() {
        let tools = tools_list_result();
        for name in ["mission_ready", "mission_continue"] {
            let tool = tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap();
            let ids = tool["inputSchema"]["properties"]["id"]["enum"]
                .as_array()
                .unwrap();
            // The epilogue can be readied for; it has no continues to spend.
            let epilogue = name == "mission_ready";
            assert_eq!(
                ids.len(),
                if epilogue {
                    protocol::MissionId::PLAYABLE.len()
                } else {
                    protocol::MissionId::ALL.len()
                }
            );
            for id in [
                "recall_notice",
                "no_forwarding_address",
                "port_of_entry",
                "declared_goods",
                "custodian_of_record",
                "passenger_manifest",
                "common_carrier",
                "right_of_search",
                "terms_of_cooperation",
                "weight_of_permission",
                "launch_authority",
                "civic_pressure_valve",
                "freedom_of_movement",
                "peace_without_interruption",
                "all_systems_normal",
                "planned_works",
                "local_exception",
            ] {
                assert!(ids.contains(&serde_json::json!(id)), "{name} omits {id}");
            }
            assert_eq!(ids.contains(&serde_json::json!("still_here")), epilogue);
            for id in ids {
                let mission: protocol::MissionId = serde_json::from_value(id.clone()).unwrap();
                let ready: protocol::MissionReady =
                    serde_json::from_value(serde_json::json!({"id":id,"attempt":1})).unwrap();
                assert_eq!(ready.id, mission);
                let retry: protocol::MissionContinue = serde_json::from_value(
                    serde_json::json!({"id":id,"attempt":1,"run_id":Uuid::new_v4()}),
                )
                .unwrap();
                assert_eq!(retry.id, mission);
            }
        }
    }

    #[test]
    fn map_versions_are_validated_before_observation_is_replaced() {
        let mut state = ToolState::default();
        let mut map = serde_json::json!({"type":"map_info", "map_id":67, "map_name":"Balcony",
        "half_extent":12.0, "geometry_version":2, "solids":[
            {"min_x":-2.0,"max_x":2.0,"min_z":-2.0,"max_z":2.0,"bottom":2.4,"top":3.0}
        ]});
        ingest_server_text(&mut state, &map.to_string()).unwrap();
        assert_eq!(state.map.as_ref().unwrap()["geometry_version"], 2);
        assert_eq!(
            state.map.as_ref().unwrap()["solids"][0]["bottom"],
            serde_json::json!(2.4_f32)
        );
        map["presentation"] = serde_json::json!({"ground":"concrete","solids":["enamel"]});
        ingest_server_text(&mut state, &map.to_string()).unwrap();
        assert_eq!(
            state.map.as_ref().unwrap()["presentation"]["solids"][0],
            "enamel"
        );
        let panel = serde_json::json!({"solid":0,"face":"north","center":[0.0,0.0],
            "size":[1.0,0.5],"kind":"property_sign"});
        map["presentation"]["decorations"] = serde_json::json!([panel]);
        ingest_server_text(&mut state, &map.to_string()).unwrap();
        assert_eq!(
            state.map.as_ref().unwrap()["presentation"]["decorations"][0],
            panel
        );
        let previous = state.map.clone();
        for change in [
            serde_json::json!({"solid":1}),
            serde_json::json!({"size":[1,1]}),
            serde_json::json!({"kind":"res://untrusted"}),
        ] {
            let mut invalid = map.clone();
            invalid["presentation"]["decorations"][0]
                .as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            assert!(ingest_server_text(&mut state, &invalid.to_string()).is_err());
            assert_eq!(state.map, previous);
        }
        let mut invalid = map.clone();
        invalid["presentation"]["solids"] = serde_json::json!([]);
        assert!(ingest_server_text(&mut state, &invalid.to_string()).is_err());
        assert_eq!(state.map, previous);
        for version in [0, 1, 3] {
            map["geometry_version"] = version.into();
            assert!(ingest_server_text(&mut state, &map.to_string()).is_err());
            assert_eq!(state.map, previous);
        }
        assert!(ingest_server_text(&mut state, r#"{"type":"map_info","solids":"bad"}"#).is_err());
        ingest_server_text(
            &mut state,
            r#"{"type":"error","code":"unsupported_geometry","message":"Update"}"#,
        )
        .unwrap();
        assert_eq!(
            state.connection_error.as_ref().unwrap().code,
            "unsupported_geometry"
        );
        assert!(state.map.is_none());
        assert!(ingest_server_text(&mut state, &"x".repeat(1_000_001)).is_err());
        for malformed in ["{broken", "[]", "null"] {
            assert!(ingest_server_text(&mut state, malformed).is_err());
            assert!(state.map.is_none());
        }
    }

    fn req(method: &str, params: Option<Value>) -> McpRequest {
        McpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Value::from(1)),
            method: method.into(),
            params,
        }
    }

    /// tools/call puts the old object in `structuredContent` and a text copy in `content`.
    fn tool_structured(result: Value) -> Value {
        result.get("structuredContent").cloned().unwrap_or(result)
    }

    #[test]
    fn brief_names_the_weapons_this_free_for_all_life_owns() {
        use localexception_server::sim::GameState;
        let id = Uuid::from_u128(5);
        let mut game = GameState::new();
        game.add_player(id, "Agent".into(), protocol::Role::Agent);
        let player = game.players.iter().find(|p| p.id == id).unwrap();
        let loadout = player
            .inventory
            .state(id, player.weapon, game.tick)
            .expect("the free-for-all start is owned equipment");
        let mut state = ToolState {
            player_id: Some(id),
            last_snapshot: Some(serde_json::to_value(game.snapshot()).unwrap()),
            loadout: Some(loadout),
            ..Default::default()
        };
        // The brief names what this life owns, so a polling model knows the
        // Rifle is a pad away rather than a weapon_swap away.
        let (text, structured) = observe_brief(&mut state);
        assert!(text.contains("OWNED fists,tack\n"), "{text}");
        assert!(text.contains("weapon.flechette="), "{text}");
        assert!(text.len() < 1024, "{}", text.len());
        assert_eq!(
            structured["self"]["owned"],
            serde_json::json!(["fists", "tack"])
        );
        state.loadout = None;
        let (text, structured) = observe_brief(&mut state);
        assert!(!text.contains("OWNED"));
        assert!(structured["self"]["owned"].is_null());
    }

    #[test]
    fn private_equipment_reaches_observation_and_invalid_updates_preserve_it() {
        use localexception_server::inventory::Inventory;
        use protocol::{EquipmentPolicy, WeaponType};
        let id = Uuid::nil();
        let mut state = ToolState {
            player_id: Some(id),
            last_snapshot: Some(serde_json::json!({"tick":10})),
            ..Default::default()
        };
        let mut inventory = Inventory::new(EquipmentPolicy::Discovery);
        inventory.grant_weapon(WeaponType::Tack);
        inventory.try_fire(WeaponType::Tack);
        let loadout = inventory.state(id, WeaponType::Tack, 10).unwrap();
        let wire = serde_json::to_value(protocol::ServerMessage::Loadout(loadout.clone())).unwrap();
        ingest_server_text(&mut state, &wire.to_string()).unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["loadout"]["selected"], "tack");
        assert_eq!(
            observed["loadout"]["weapons"],
            serde_json::json!(["fists", "tack"])
        );
        assert_eq!(
            observed["loadout"]["ammo"],
            serde_json::json!([
                {"pool": "bullets", "rounds": 49},
                {"pool": "shells", "rounds": 0},
                {"pool": "cells", "rounds": 0},
                {"pool": "rockets", "rounds": 0}
            ])
        );
        assert!(observed["loadout"].get("reload").is_none());
        for patch in [
            serde_json::json!({"player_id":Uuid::new_v4()}),
            serde_json::json!({"tick":9}),
            serde_json::json!({"weapons":[]}),
            serde_json::json!({"reload":{"weapon":"tack","complete_at":29}}),
            serde_json::json!({"personal_claims":["bad/path"]}),
            serde_json::json!({"ammo":"bad"}),
            serde_json::json!({"ammo":[{"pool":"darts","rounds":1}]}),
            serde_json::json!({"reserves":[]}),
        ] {
            let mut invalid = wire.clone();
            invalid
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            assert!(ingest_server_text(&mut state, &invalid.to_string()).is_err());
            assert_eq!(state.loadout, Some(loadout.clone()));
        }
        for weapon in [
            "fists",
            "shiv",
            "tack",
            "flechette",
            "scatter",
            "rail",
            "sniper",
            "repeater",
            "arc",
        ] {
            let action =
                validate_act_arguments(&serde_json::json!({"weapon_swap":weapon,"fire":true}))
                    .unwrap();
            assert_eq!(action.weapon_swap.unwrap().name().to_lowercase(), weapon);
        }
        // Agents keep one ammunition count. The act schema does not offer reload.
        for reload in [serde_json::json!(true), serde_json::json!(false)] {
            assert!(validate_act_arguments(&serde_json::json!({"reload":reload})).is_err());
        }
        ingest_server_text(
            &mut state,
            r#"{"type":"error","code":"unsupported_gameplay","message":"Update"}"#,
        )
        .unwrap();
        assert_eq!(
            state.connection_error.as_ref().unwrap().code,
            "unsupported_gameplay"
        );
    }

    #[test]
    fn observe_connecting_until_snapshot() {
        let mut state = ToolState {
            player_id: Some(Uuid::nil()),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"observe","arguments":{"detail":"full"}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["status"], "connecting");
        assert!(result["self_player_id"].is_string());
    }

    #[test]
    fn admission_failure_survives_event_drain_and_clears_on_welcome() {
        for code in [
            "match_full",
            "party_full",
            "bot_fill_next_round",
            "join_rejected",
            "unsupported_gameplay",
            "unsupported_geometry",
        ] {
            let mut state = ToolState::default();
            ingest_server_text(&mut state, &serde_json::json!({
                "type":"error", "code":code, "message":"No fighter seat; watching remains available",
            }).to_string()).unwrap();
            assert!(!state.connected);
            assert_eq!(
                build_observe_result(&state)["connection_error"]["code"],
                code
            );
            assert!(observe_brief(&mut state).0.contains(code));
            assert_eq!(
                build_round_state_result(&state)["connection_error"]["code"],
                code
            );
            assert!(build_round_state_result(&state)["map_name"].is_null());
            assert!(build_get_events_result(&mut state, true)
                .to_string()
                .contains(code));
            assert!(state.recent_events.is_empty());
            assert!(observe_brief(&mut state).0.contains(code));
            let result = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name":"act", "arguments":{"forward":true}})),
                ),
                &mut state,
            );
            assert!(result.pending_action.is_none());
            assert!(result.response.result.unwrap().to_string().contains(code));
            ingest_server_text(
                &mut state,
                &serde_json::json!({"type":"welcome", "player_id":Uuid::nil(), "role":"agent"})
                    .to_string(),
            )
            .unwrap();
            assert!(state.connected && state.connection_error.is_none());
            ingest_server_text(
                &mut state,
                r#"{"type":"error","code":"speak_rejected","message":"Cooldown"}"#,
            )
            .unwrap();
            assert!(state.connected && state.connection_error.is_none());
            assert_eq!(state.recent_events[0]["code"], "speak_rejected");
        }
    }

    #[test]
    fn observe_includes_snapshot_events_and_self_id() {
        let mut state = ToolState {
            last_snapshot: Some(serde_json::json!({"tick": 3, "players": []})),
            recent_events: vec![serde_json::json!({"event":"frag"})],
            player_id: Some(Uuid::nil()),
            last_speak_tick: None,
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"observe","arguments":{"detail":"full"}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["tick"], 3);
        assert_eq!(result["recent_events"].as_array().unwrap().len(), 1);
        assert!(result["self_player_id"].is_string());
    }

    #[test]
    fn act_weapon_schema_and_pending_selection_cover_native_arsenal() {
        let listed = tools_list_result();
        let act = listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "act")
            .unwrap();
        assert_eq!(
            act["inputSchema"]["properties"]["weapon_swap"]["enum"],
            serde_json::to_value(protocol::WeaponType::ALL).unwrap()
        );
        for weapon in protocol::WeaponType::ALL {
            let mut state = ToolState {
                connected: true,
                player_id: Some(Uuid::nil()),
                last_snapshot: Some(
                    serde_json::json!({"players": [{"id": Uuid::nil(), "hp": 100}]}),
                ),
                ..Default::default()
            };
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(
                        serde_json::json!({"name":"act","arguments":{"weapon_swap":weapon,"fire":true}}),
                    ),
                ),
                &mut state,
            );
            let action = out
                .pending_action
                .expect("owned selection reaches the action channel");
            assert_eq!(action.weapon_swap, Some(weapon));
            assert!(action.fire);
        }
        for bad in [
            serde_json::json!("Rocket"),
            serde_json::json!("plasma_cannon"),
            serde_json::json!(7),
        ] {
            assert!(validate_act_arguments(&serde_json::json!({"weapon_swap":bad})).is_err());
        }
    }

    #[test]
    fn act_valid_sets_pending_action() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({"players": [{"id": Uuid::nil(), "hp": 0}]})),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "act",
                    "arguments": {"forward": true, "fire": true, "weapon_swap": "rail"}
                })),
            ),
            &mut state,
        );
        let action = out.pending_action.expect("pending");
        assert!(action.forward && action.fire);
        assert_eq!(action.weapon_swap, Some(protocol::WeaponType::Rail));
        let text = out.response.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("Action queued"));
    }

    fn seated(round_state: &str, extra: Value) -> ToolState {
        let mut snapshot = serde_json::json!({
            "round_state": round_state,
            "players": [{"id": Uuid::nil(), "hp": 100}]
        });
        if let (Some(object), Some(extra)) = (snapshot.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                object.insert(key.clone(), value.clone());
            }
        }
        ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(snapshot),
            ..Default::default()
        }
    }

    fn act_text(
        state: &mut ToolState,
        arguments: Value,
    ) -> (Option<protocol::Action>, String, bool) {
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "act", "arguments": arguments})),
            ),
            state,
        );
        let result = out.response.result.unwrap();
        let text = result["content"][0]["text"].as_str().unwrap().to_string();
        let error = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        (out.pending_action, text, error)
    }

    #[test]
    fn self_frag_survives_event_drain_until_the_body_returns() {
        let id = Uuid::from_u128(25);
        let mut state = ToolState {
            connected: true,
            player_id: Some(id),
            ..Default::default()
        };
        let mut game = localexception_server::sim::GameState::new();
        let snapshot = |game: &localexception_server::sim::GameState| {
            serde_json::to_string(&protocol::ServerMessage::Snapshot(game.snapshot())).unwrap()
        };
        ingest_server_text(&mut state, &snapshot(&game)).unwrap();
        let frag = |victim: Option<Uuid>| {
            serde_json::json!({
                "type":"event", "event":"frag", "killer":"Other", "killer_score":1,
                "victim":"Agent", "victim_id":victim
            })
            .to_string()
        };
        for other in [None, Some(Uuid::from_u128(26))] {
            ingest_server_text(&mut state, &frag(other)).unwrap();
            assert!(observe_brief(&mut state).0.contains("missing"));
            assert!(build_observe_result(&state).get("self_status").is_none());
        }
        ingest_server_text(&mut state, &frag(Some(id))).unwrap();
        build_get_events_result(&mut state, true);
        assert!(state.recent_events.is_empty());
        let (brief, structured) = observe_brief(&mut state);
        assert!(
            brief.contains("dead") && brief.contains("respawn"),
            "{brief}"
        );
        assert_eq!(structured["self_status"], "dead");
        assert!(structured["self"].is_null());
        assert_eq!(build_observe_result(&state)["self_status"], "dead");
        let movement = serde_json::json!({"forward":true});
        let (action, message, refused) = act_text(&mut state, movement.clone());
        assert!(action.is_none() && refused && message.contains("dead"));
        game.add_player(id, "Agent".into(), protocol::Role::Agent);
        game.tick += 1;
        ingest_server_text(&mut state, &snapshot(&game)).unwrap();
        assert!(state.fragged_player.is_none());
        assert!(observe_brief(&mut state).1.get("self_status").is_none());
        assert!(act_text(&mut state, movement).0.is_some());
    }

    #[test]
    fn act_rejects_requests_the_snapshot_already_rules_out() {
        use localexception_server::sim::GameState;
        let id = Uuid::nil();
        let mut game = GameState::new();
        game.add_player(id, "Agent".into(), protocol::Role::Agent);
        let player = game.players.iter().find(|p| p.id == id).unwrap();
        let loadout = player
            .inventory
            .state(id, player.weapon, game.tick)
            .expect("free-for-all owns its start kit");
        let mut state = seated("Active", serde_json::json!({}));
        state.loadout = Some(loadout);
        let (pending, text, error) =
            act_text(&mut state, serde_json::json!({"weapon_swap": "rocket"}));
        assert!(pending.is_none());
        assert!(error, "{text}");
        assert!(text.contains("weapon rocket is not owned"), "{text}");
        assert!(text.contains("OWNED fists,tack"), "{text}");

        let (pending, text, error) =
            act_text(&mut state, serde_json::json!({"weapon_swap": "fists"}));
        assert!(pending.is_some(), "{text}");
        assert!(!error, "{text}");

        let (pending, text, error) = act_text(
            &mut state,
            serde_json::json!({"look_at": {"player_id": "00000000-0000-0000-0000-000000000001"}}),
        );
        assert!(pending.is_none());
        assert!(error);
        assert!(
            text.contains("player_id not in the latest snapshot"),
            "{text}"
        );

        let heard = Uuid::from_u128(2);
        state.last_snapshot = Some(serde_json::json!({
            "round_state": "Active",
            "players": [
                {"id": id, "hp": 100},
                {"id": heard, "hp": 80, "sense": "heard"}
            ]
        }));
        let (pending, text, error) = act_text(
            &mut state,
            serde_json::json!({"look_at": {"player_id": heard}}),
        );
        assert!(pending.is_none());
        assert!(error);
        assert!(text.contains("player_id is not a visible target"), "{text}");

        state.last_snapshot.as_mut().unwrap()["players"][1]["sense"] = serde_json::json!("hidden");
        let (_, text, error) = act_text(
            &mut state,
            serde_json::json!({"look_at": {"player_id": heard}}),
        );
        assert!(error);
        assert!(text.contains("not a visible target"), "{text}");

        let (pending, text, error) = act_text(&mut state, serde_json::json!({"again": true}));
        assert!(pending.is_none());
        assert!(error);
        assert!(text.contains("again is ignored mid-round"), "{text}");

        state.last_snapshot.as_mut().unwrap()["round_state"] = serde_json::json!("Ended");
        state.last_snapshot.as_mut().unwrap()["podium"] = serde_json::json!({"voters": 0});
        let (_, text, error) = act_text(&mut state, serde_json::json!({"again": true}));
        assert!(error);
        assert!(
            text.contains("again is ignored outside the podium"),
            "{text}"
        );

        let (_, text, error) = act_text(&mut state, serde_json::json!({"vote": 4}));
        assert!(error);
        assert!(
            text.contains("vote is ignored while no map vote is open"),
            "{text}"
        );

        state.last_snapshot.as_mut().unwrap()["podium"]["vote"] = serde_json::json!({
            "options": [{"map_id": 2, "votes": 0}]
        });
        let (_, text, error) = act_text(&mut state, serde_json::json!({"vote": 4}));
        assert!(error);
        assert!(text.contains("vote map is not offered"), "{text}");
        let (pending, text, error) = act_text(&mut state, serde_json::json!({"vote": 2}));
        assert_eq!(pending.unwrap().vote, Some(2), "{text}");
        assert!(!error, "{text}");

        state.loadout = None;
        let (pending, text, error) =
            act_text(&mut state, serde_json::json!({"weapon_swap": "rocket"}));
        assert!(
            pending.is_some(),
            "without a loadout the adapter cannot decide: {text}"
        );
        assert!(!error, "{text}");
    }

    #[test]
    fn input_ignored_is_named_on_the_next_brief_and_kept_for_events() {
        use localexception_server::sim::GameState;
        let id = Uuid::from_u128(5);
        let mut game = GameState::new();
        game.add_player(id, "Agent".into(), protocol::Role::Agent);
        let mut state = ToolState {
            connected: true,
            player_id: Some(id),
            last_snapshot: Some(serde_json::to_value(game.snapshot()).unwrap()),
            ..Default::default()
        };
        ingest_server_text(
            &mut state,
            &serde_json::json!({
                "type": "event",
                "event": "input_ignored",
                "field": "weapon_swap",
                "reason": "weapon rocket is not owned"
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(state.recent_events[0]["event"], "input_ignored");
        assert_eq!(state.recent_events[0]["field"], "weapon_swap");
        let (text, structured) = observe_brief(&mut state);
        assert!(
            text.contains("IGNORED weapon_swap: weapon rocket is not owned"),
            "{text}"
        );
        assert_eq!(
            structured["input_ignored"][0]["reason"],
            "weapon rocket is not owned"
        );
        let (again, structured) = observe_brief(&mut state);
        assert!(!again.contains("IGNORED"), "{again}");
        assert!(structured.get("input_ignored").is_none());
        assert_eq!(state.recent_events.len(), 1);
        let events = build_get_events_result(&mut state, false);
        assert!(events.to_string().contains("input_ignored"));
    }

    #[test]
    fn act_again_queues_the_podium_ready_up_and_round_state_shows_the_podium() {
        let podium = serde_json::json!({
            "again": [Uuid::nil()],
            "voters": 2,
            "duel": [
                {"id": Uuid::nil(), "name": "Probe", "wins": 1},
                {"id": Uuid::from_u128(2), "name": "Nightfall", "wins": 2}
            ]
        });
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "round_state": "Ended",
                "players": [{"id": Uuid::nil(), "hp": 50}],
                "podium": podium
            })),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "act", "arguments": {"again": true}})),
            ),
            &mut state,
        );
        assert!(out.pending_action.expect("pending").again);
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "act", "arguments": {"again": "yes"}})),
            ),
            &mut state,
        );
        assert!(out.pending_action.is_none(), "again must be a boolean");
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["podium"], podium);
        let tools = tools_list_result();
        let act = tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "act")
            .unwrap();
        assert_eq!(act["inputSchema"]["properties"]["again"]["type"], "boolean");
        assert_eq!(act["inputSchema"]["properties"]["vote"]["type"], "integer");
    }

    #[test]
    fn act_vote_carries_a_map_id_and_round_state_shows_the_vote() {
        let podium = serde_json::json!({
            "voters": 1,
            "story": [{"id": Uuid::nil(), "name": "Probe", "kind": "agent",
                "nemesis": "Aunt Linda",
                "rivals": [{"name": "Aunt Linda", "kind": "bot", "won": 1, "lost": 3}]}],
            "vote": {
                "options": [
                    {"map_id": 2, "map_name": "Compliance Yard", "votes": 0},
                    {"map_id": 4, "map_name": "Sector 9 Transit Hall", "votes": 1}
                ],
                "ballots": [{"id": Uuid::nil(), "map_id": 4}],
                "leader": 4,
                "closes_in": 180,
                "bots_vote": false
            }
        });
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "round_state": "Ended",
                "players": [{"id": Uuid::nil(), "hp": 50}],
                "podium": podium
            })),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "act", "arguments": {"vote": 4}})),
            ),
            &mut state,
        );
        assert_eq!(out.pending_action.expect("pending").vote, Some(4));
        for bad in [
            serde_json::json!("Sector 9"),
            serde_json::json!(0),
            serde_json::json!(-1),
            serde_json::json!(4.5),
            serde_json::json!(u64::from(u32::MAX) + 1),
        ] {
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name": "act", "arguments": {"vote": bad}})),
                ),
                &mut state,
            );
            assert!(out.pending_action.is_none(), "vote {bad} must be refused");
        }
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["podium"]["vote"]["leader"], 4);
        assert_eq!(result["podium"]["story"][0]["nemesis"], "Aunt Linda");
        // The wire type reads the same podium.
        let wire: localexception_server::protocol::Podium =
            serde_json::from_value(result["podium"].clone()).unwrap();
        assert_eq!(wire.vote.unwrap().options.len(), 2);
    }

    #[test]
    fn act_rejects_disconnected_connecting_and_unseated_participants() {
        for (connected, player_id, snapshot, expected) in [
            (false, None, None, "not connected"),
            (true, Some(Uuid::nil()), None, "connecting"),
            (
                true,
                Some(Uuid::nil()),
                Some(serde_json::json!({"players": []})),
                "not seated",
            ),
            (
                true,
                Some(Uuid::nil()),
                Some(serde_json::json!({"players": [{"id": Uuid::new_v4()}]})),
                "not seated",
            ),
        ] {
            let mut state = ToolState {
                connected,
                player_id,
                last_snapshot: snapshot,
                ..Default::default()
            };
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name":"act", "arguments":{"fire":true}})),
                ),
                &mut state,
            );
            assert!(out.pending_action.is_none());
            let result = out.response.result.unwrap();
            assert_eq!(result["isError"], true);
            assert!(result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(expected));
        }
    }

    #[test]
    fn act_enforces_every_advertised_boolean_before_queueing() {
        use serde_json::json;
        let tools = tools_list_result();
        let schema = |name: &str| {
            &tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap()["inputSchema"]
        };
        for name in ["act", "get_events"] {
            assert_eq!(schema(name)["additionalProperties"], false);
        }
        let props = schema("act")["properties"].as_object().unwrap();
        assert_eq!(props.len(), ACT_ALLOWED_KEYS.len());
        for &field in ACT_ALLOWED_KEYS {
            assert!(props.contains_key(field));
            if props[field]["type"] != "boolean" {
                continue;
            }
            for flag in [true, false] {
                let action = validate_act_arguments(&json!({(field):flag})).unwrap();
                // Some false flags are omitted on the server wire.
                let wire = serde_json::to_value(action).unwrap();
                assert_eq!(
                    wire.get(field).and_then(Value::as_bool).unwrap_or(false),
                    flag,
                    "{field}"
                );
            }
            for bad in [
                json!("true"),
                json!("no"),
                json!(0),
                json!(1),
                json!(null),
                json!([]),
                json!({}),
            ] {
                let mut args = json!({"forward":true});
                args[field] = bad;
                let out = handle_mcp_request(
                    req("tools/call", Some(json!({"name":"act","arguments":args}))),
                    &mut ToolState::default(),
                );
                assert!(out.pending_action.is_none());
                let result = out.response.result.unwrap();
                assert_eq!(result["isError"], true);
                assert_eq!(
                    result["content"][0]["text"],
                    format!(
                        "schema error: act field '{field}' must be a boolean; no game or session state changed"
                    )
                );
            }
        }
        for field in ["seat", "weapon_swap", "vote", "look_at"] {
            assert!(validate_act_arguments(&json!({(field):null})).is_err());
        }
        for field in LOOK_AT_ALLOWED_KEYS {
            let mut target = json!({"x":1,"z":2});
            target[*field] = Value::Null;
            assert!(validate_act_arguments(&json!({"look_at":target})).is_err());
        }
    }

    #[test]
    fn malformed_event_requests_never_clear_history() {
        use serde_json::json;
        let mut state = ToolState {
            recent_events: vec![json!({"event":"round_start"})],
            ..Default::default()
        };
        let mut call = |args: Value| {
            handle_mcp_request(
                req(
                    "tools/call",
                    Some(json!({"name":"get_events","arguments":args})),
                ),
                &mut state,
            )
            .response
            .result
            .unwrap()
        };
        for bad in [
            json!([]),
            json!({"clear":true,"limit":-1}),
            json!({"clear":null}),
            json!({"clear":"false"}),
            json!({"clear":1}),
        ] {
            let response = call(bad);
            assert_eq!(response["isError"], true);
            assert!(response["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("schema error"));
        }
        for args in [
            Value::Null,
            json!({}),
            json!({"clear":false}),
            json!({"clear":true}),
        ] {
            assert!(call(args)["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("round_start"));
        }
        assert!(state.recent_events.is_empty());
    }
    #[test]
    fn act_schema_error_sets_is_error() {
        let mut state = ToolState::default();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "act",
                    "arguments": {"laser": true}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_action.is_none());
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("schema error"));
    }

    #[test]
    fn a_found_shiv_reaches_observation_and_its_secret_event_is_kept() {
        use localexception_server::inventory::Inventory;
        use protocol::{EquipmentPolicy, GameEvent, WeaponType};
        let id = Uuid::nil();
        let mut state = ToolState {
            player_id: Some(id),
            last_snapshot: Some(serde_json::json!({"tick":10})),
            ..Default::default()
        };
        let mut inventory = Inventory::new(EquipmentPolicy::Discovery);
        inventory.grant_weapon(WeaponType::Shiv);
        let loadout = inventory.state(id, WeaponType::Shiv, 10).unwrap();
        let wire = serde_json::to_value(protocol::ServerMessage::Loadout(loadout)).unwrap();
        ingest_server_text(&mut state, &wire.to_string()).unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["loadout"]["selected"], "shiv");
        assert_eq!(
            observed["loadout"]["weapons"],
            serde_json::json!(["fists", "shiv"])
        );
        let event = protocol::ServerMessage::Event(GameEvent::Pickup {
            player: "Probe".into(),
            player_id: id,
            kind: "weapon".into(),
            weapon: "Shiv".into(),
            amount: None,
            pickup_id: "alcove_shiv".into(),
            secret: true,
        });
        ingest_server_text(&mut state, &serde_json::to_string(&event).unwrap()).unwrap();
        let found = state
            .recent_events
            .iter()
            .find(|e| e["event"] == "pickup")
            .unwrap();
        assert_eq!(found["secret"], true);
        assert_eq!(found["weapon"], "Shiv");
    }

    #[test]
    fn a_joined_fighter_does_not_hear_an_unseen_dropped_gun_taken() {
        use protocol::GameEvent;
        let me = Uuid::from_u128(1);
        let other = Uuid::from_u128(2);
        let claim = |player_id: Uuid, pickup_id: &str| {
            serde_json::to_string(&protocol::ServerMessage::Event(GameEvent::Pickup {
                player: "Someone".into(),
                player_id,
                kind: "weapon".into(),
                weapon: "Rocket".into(),
                amount: Some(3),
                pickup_id: pickup_id.into(),
                secret: false,
            }))
            .unwrap()
        };
        let mut joined = ToolState {
            player_id: Some(me),
            ..Default::default()
        };
        ingest_server_text(&mut joined, &claim(other, "drop_4")).unwrap();
        assert!(
            joined.recent_events.is_empty(),
            "an unseen drop's claim is not heard"
        );
        ingest_server_text(&mut joined, &claim(me, "drop_5")).unwrap();
        ingest_server_text(&mut joined, &claim(other, "larak_rocket_pit")).unwrap();
        let ids: Vec<&str> = joined
            .recent_events
            .iter()
            .filter_map(|e| e["pickup_id"].as_str())
            .collect();
        assert_eq!(
            ids,
            ["drop_5", "larak_rocket_pit"],
            "own claims and pads are heard"
        );
        let mut booth = ToolState::default();
        ingest_server_text(&mut booth, &claim(other, "drop_4")).unwrap();
        assert_eq!(booth.recent_events.len(), 1, "a watcher hears every claim");
    }

    #[test]
    fn addressed_speak_keeps_its_addressee_in_mcp_events() {
        let mut state = ToolState::default();
        let bot = Uuid::from_u128(7);
        let victim = Uuid::from_u128(8);
        let addressed = protocol::ServerMessage::Event(protocol::GameEvent::Speak {
            player: "Scout Ant".into(),
            player_id: bot,
            text: "scout ant deleted you".into(),
            to_id: Some(victim),
            team: None,
        });
        ingest_server_text(&mut state, &serde_json::to_string(&addressed).unwrap()).unwrap();
        let side_call = protocol::ServerMessage::Event(protocol::GameEvent::Speak {
            player: "Nightfall".into(),
            player_id: bot,
            text: "CARRIER MID".into(),
            to_id: None,
            team: Some(protocol::Team::Union),
        });
        ingest_server_text(&mut state, &serde_json::to_string(&side_call).unwrap()).unwrap();
        ingest_server_text(
            &mut state,
            r#"{"type":"event","event":"speak","player":"Probe","player_id":"00000000-0000-0000-0000-000000000009","text":"gg"}"#,
        )
        .unwrap();
        let speaks: Vec<&Value> = state
            .recent_events
            .iter()
            .filter(|e| e["event"] == "speak")
            .collect();
        assert_eq!(speaks.len(), 3);
        assert_eq!(speaks[0]["to_id"], victim.to_string());
        assert!(speaks[0].get("team").is_none(), "a taunt is said to one");
        assert_eq!(speaks[1]["team"], "union", "a side call keeps its side");
        assert!(
            speaks[2].get("to_id").is_none() && speaks[2].get("team").is_none(),
            "a room-wide line names nobody"
        );
    }

    /// The adapter forwards what its own session received. The server sends
    /// a side call only to that side's fighters and the booth, so an agent
    /// on the other side never hears it, and the booth hears both sides.
    #[test]
    fn a_side_call_reaches_only_the_sessions_the_server_sent_it_to() {
        use localexception_server::net::GameCommand;
        use localexception_server::session::{GameSession, Recipient};
        let mut session =
            GameSession::with_map(localexception_server::sim::MapKind::Sector9, false);
        session.min_bots = 0;
        session
            .state
            .apply_config(localexception_server::sim::MatchConfig {
                rules: localexception_server::rules::RuleSet::new(
                    protocol::GameMode::Ctf,
                    &[],
                    false,
                )
                .unwrap(),
                capture_limit: Some(3),
                ..Default::default()
            });
        let seats: Vec<(Uuid, Uuid)> = (1..=2)
            .map(|n| (Uuid::from_u128(100 + n), Uuid::from_u128(n)))
            .collect();
        for (n, (client, player)) in seats.iter().enumerate() {
            session.apply_command(GameCommand::Connected {
                body: protocol::BodyKind::Synthetic,
                id: *client,
                role: protocol::Role::Agent,
                name: format!("Probe{n}"),
                player_id: Some(*player),
            });
        }
        let booth = Uuid::from_u128(900);
        session.apply_command(GameCommand::Connected {
            body: protocol::BodyKind::Human,
            id: booth,
            role: protocol::Role::Spectator,
            name: "Booth".into(),
            player_id: None,
        });
        session.state.start_round();
        let team = |player: Uuid| {
            session
                .state
                .players
                .iter()
                .find(|p| p.id == player)
                .and_then(|p| p.team)
                .unwrap()
        };
        let (speaker, listener) = (seats[0], seats[1]);
        let side = team(speaker.1);
        assert_ne!(team(listener.1), side, "one agent a side");
        let _ = session.tick_messages(0.05);
        let _ = session.take_unicasts();
        session.state.push_event(protocol::GameEvent::Speak {
            player: "Probe0".into(),
            player_id: speaker.1,
            text: "i have the flag. walk me home".into(),
            to_id: None,
            team: Some(side),
        });
        let shared = session.tick_messages(0.05);
        let targeted = session.take_unicasts();
        let heard = |client: Uuid, player: Option<Uuid>| {
            let mut state = ToolState {
                player_id: player,
                connected: true,
                ..ToolState::default()
            };
            let own = targeted
                .iter()
                .filter(|(recipient, _)| *recipient == Recipient::Client(client))
                .map(|(_, message)| message);
            for message in shared.iter().chain(own) {
                ingest_server_text(&mut state, &serde_json::to_string(message).unwrap()).unwrap();
            }
            state
                .recent_events
                .iter()
                .filter(|e| e["event"] == "speak" && e["team"] == serde_json::json!(side))
                .count()
        };
        assert_eq!(heard(speaker.0, Some(speaker.1)), 1, "own side hears it");
        assert_eq!(
            heard(listener.0, Some(listener.1)),
            0,
            "the other side never does"
        );
        assert_eq!(heard(booth, None), 1, "the booth hears both sides");
    }

    #[test]
    fn optional_frag_provenance_reaches_mcp_events_and_legacy_events_stay_optional() {
        let mut state = ToolState::default();
        let killer = Uuid::from_u128(1);
        let victim = Uuid::from_u128(2);
        let event = protocol::ServerMessage::Event(protocol::GameEvent::Frag {
            killer: "Same".into(),
            victim: "Same".into(),
            killer_score: 1,
            killer_id: Some(killer),
            victim_id: Some(victim),
            weapon: Some(protocol::WeaponType::Rocket),
            killer_team: None,
            victim_team: None,
        });
        ingest_server_text(&mut state, &serde_json::to_string(&event).unwrap()).unwrap();
        ingest_server_text(
            &mut state,
            r#"{"type":"event","event":"frag","killer":"Old","victim":"Other","killer_score":1}"#,
        )
        .unwrap();
        assert_eq!(state.recent_events[0]["killer_id"], killer.to_string());
        assert_eq!(state.recent_events[0]["victim_id"], victim.to_string());
        assert_eq!(state.recent_events[0]["weapon"], "rocket");
        assert!(state.recent_events[1].get("weapon").is_none());
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"get_events","arguments":{"clear":true}})),
            ),
            &mut state,
        );
        let result = out.response.result.unwrap();
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains(&killer.to_string())
                && text.contains(&victim.to_string())
                && text.contains("rocket")
        );
        assert!(state.recent_events.is_empty());
    }

    #[test]
    fn get_events_lists_and_optional_clear() {
        let mut state = ToolState {
            recent_events: vec![
                serde_json::json!({"event":"player_joined","player":"A"}),
                serde_json::json!({"event":"round_start","round_number":1}),
            ],
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"get_events","arguments":{"clear":false}})),
            ),
            &mut state,
        );
        let text = out.response.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("player_joined"));
        assert_eq!(state.recent_events.len(), 2);

        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"get_events","arguments":{"clear":true}})),
            ),
            &mut state,
        );
        assert!(out.response.result.is_some());
        assert!(state.recent_events.is_empty());
    }

    #[test]
    fn crawler_warning_keeps_its_position_for_agent_observation() {
        use protocol::GameEvent;
        let mut state = ToolState::default();
        let wire = protocol::ServerMessage::Event(GameEvent::CrawlerScrabble {
            position: [-11.5, 0.0, -28.5],
        });
        ingest_server_text(&mut state, &serde_json::to_string(&wire).unwrap()).unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(observed["recent_events"][0]["event"], "crawler_scrabble");
        assert_eq!(
            observed["recent_events"][0]["position"],
            serde_json::json!([-11.5, 0.0, -28.5])
        );
    }

    #[test]
    fn campaign_checkpoint_reaches_agents_as_a_bare_event() {
        let mut state = ToolState::default();
        let wire =
            protocol::ServerMessage::Event(protocol::GameEvent::Checkpoint { resumed: false });
        let text = serde_json::to_string(&wire).unwrap();
        assert_eq!(text, r#"{"type":"event","event":"checkpoint"}"#);
        ingest_server_text(&mut state, &text).unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(
            observed["recent_events"][0],
            serde_json::json!({"event": "checkpoint"})
        );
    }

    #[test]
    fn a_resumed_checkpoint_reaches_agents_with_its_flag() {
        let mut state = ToolState::default();
        let wire =
            protocol::ServerMessage::Event(protocol::GameEvent::Checkpoint { resumed: true });
        let text = serde_json::to_string(&wire).unwrap();
        assert_eq!(
            text,
            r#"{"type":"event","event":"checkpoint","resumed":true}"#
        );
        ingest_server_text(&mut state, &text).unwrap();
        let observed = build_observe_result(&state);
        assert_eq!(
            observed["recent_events"][0],
            serde_json::json!({"event": "checkpoint", "resumed": true})
        );
        // A reader without the flag still reads the event as a checkpoint.
        let bare: protocol::GameEvent = serde_json::from_str(r#"{"event":"checkpoint"}"#).unwrap();
        assert!(matches!(
            bare,
            protocol::GameEvent::Checkpoint { resumed: false }
        ));
    }

    #[test]
    fn campaign_barks_reach_agents_as_keyed_facts() {
        use protocol::{BarkRegister, CompanionBarkKind, EnemyBarkKind, EnemyKind, GameEvent};
        let mut state = ToolState::default();
        for event in [
            GameEvent::EnemyBark {
                kind: EnemyBarkKind::Sighting,
                register: BarkRegister::Personnel,
                variant: 1,
                speaker_id: uuid::Uuid::from_u128(9),
                position: [3.0, 0.0, 8.0],
            },
            GameEvent::CompanionBark {
                kind: CompanionBarkKind::PriorityTarget,
                subject: Some(EnemyKind::Turret),
                variant: 0,
                speaker_id: uuid::Uuid::from_u128(10),
                position: [1.0, 0.0, 0.0],
            },
        ] {
            let wire = protocol::ServerMessage::Event(event);
            ingest_server_text(&mut state, &serde_json::to_string(&wire).unwrap()).unwrap();
        }
        let observed = build_observe_result(&state);
        let events = &observed["recent_events"];
        assert_eq!(events[0]["event"], "enemy_bark");
        assert_eq!(events[0]["kind"], "sighting");
        assert_eq!(events[0]["register"], "personnel");
        assert_eq!(events[0]["position"], serde_json::json!([3.0, 0.0, 8.0]));
        assert_eq!(events[1]["event"], "companion_bark");
        assert_eq!(events[1]["kind"], "priority_target");
        assert_eq!(events[1]["subject"], "turret");
        // The words stay with the client: no caption text on the wire.
        assert!(events[0].get("text").is_none() && events[1].get("text").is_none());
    }

    #[test]
    fn initialize_and_tools_list_and_unknown_method() {
        let mut state = ToolState::default();
        let init = handle_mcp_request(req("initialize", None), &mut state);
        assert!(init.response.result.unwrap()["serverInfo"]["name"]
            .as_str()
            .unwrap()
            .contains("localexception-agent-adapter"));

        let list = handle_mcp_request(req("tools/list", None), &mut state);
        let list_result = list.response.result.unwrap();
        let tools = list_result["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"observe"));
        assert!(names.contains(&"act"));
        assert!(names.contains(&"get_events"));
        let act = tools.iter().find(|tool| tool["name"] == "act").unwrap();
        let properties = act["inputSchema"]["properties"].as_object().unwrap();
        assert!(properties.contains_key("fire") && properties.contains_key("weapon_swap"));
        assert_eq!(properties["throw_grenade"]["type"], "boolean");
        assert_eq!(properties["place_mine"]["type"], "boolean");
        assert!(
            !properties.contains_key("reload"),
            "no magazines, so there is nothing to reload"
        );
        let mut schema_keys: Vec<&str> = properties.keys().map(String::as_str).collect();
        let mut allowed = ACT_ALLOWED_KEYS.to_vec();
        schema_keys.sort_unstable();
        allowed.sort_unstable();
        assert_eq!(schema_keys, allowed, "the schema and the validator agree");

        let bad = handle_mcp_request(req("nope", None), &mut state);
        assert_eq!(bad.response.error.unwrap().code, -32601);
    }

    #[test]
    fn initialize_echoes_a_supported_revision_and_tools_carry_titles() {
        let mut state = ToolState::default();
        for (offered, expected) in [
            (Some("2024-11-05"), "2024-11-05"),
            (Some("2025-06-18"), "2025-06-18"),
            (Some("2025-11-25"), "2025-11-25"),
            (Some("1999-01-01"), "2025-11-25"),
            (None, "2025-11-25"),
        ] {
            let params = offered.map(|version| serde_json::json!({"protocolVersion": version}));
            let init = handle_mcp_request(req("initialize", params), &mut state);
            assert_eq!(
                init.response.result.unwrap()["protocolVersion"],
                expected,
                "offered {offered:?}"
            );
        }
        let list = handle_mcp_request(req("tools/list", None), &mut state);
        let tools = list.response.result.unwrap()["tools"].clone();
        let tools = tools.as_array().unwrap();
        let read_only = ["observe", "get_events", "round_state"];
        assert_eq!(tools.len(), 10);
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let title = tool["title"].as_str().unwrap();
            assert!(!title.is_empty(), "{name}");
            if read_only.contains(&name) {
                assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
            } else {
                assert!(tool.get("annotations").is_none(), "{name}");
            }
        }
    }

    #[test]
    fn ingest_snapshot_event_and_soft_prison() {
        let mut state = ToolState::default();
        ingest_server_text(
            &mut state,
            r#"{"type":"snapshot","tick":9,"players":[],"round_state":"active","round_time_left":100,"frag_limit":10}"#,
        ).unwrap();
        assert_eq!(state.last_snapshot.as_ref().unwrap()["tick"], 9);

        ingest_server_text(
            &mut state,
            r#"{"type":"event","event":"player_joined","player":"X","role":"agent","round_number":1,"player_count":3}"#,
        ).unwrap();
        assert_eq!(state.recent_events.len(), 1);

        // Soft prison: unknown event shape still buffers when type=event.
        ingest_server_text(
            &mut state,
            r#"{"type":"event","event":"future_thing","payload":1}"#,
        )
        .unwrap();
        assert_eq!(state.recent_events.len(), 2);
    }

    #[test]
    fn push_recent_event_rotates_at_50() {
        let mut state = ToolState::default();
        for i in 0..55 {
            push_recent_event(&mut state, serde_json::json!({"i": i}));
        }
        assert_eq!(state.recent_events.len(), 50);
        assert_eq!(state.recent_events[0]["i"], 5);
    }

    #[test]
    fn event_cursor_tracks_eviction_by_count_and_bytes_and_marks_truncation() {
        let mut state = ToolState::default();
        for i in 0..65u64 {
            push_recent_event(
                &mut state,
                serde_json::json!({"event": "tick_note", "i": i}),
            );
        }
        // 65 pushed, cap 50 -> seq 1..=15 evicted, 16..=65 retained.
        let r0 = build_get_events_result_since(&mut state, None, false);
        assert_eq!(r0["structuredContent"]["next_cursor"], 65);
        assert_eq!(r0["structuredContent"]["dropped"], 15);
        assert_eq!(r0["structuredContent"]["truncated"], false);
        let events0 = r0["structuredContent"]["events"].as_array().unwrap();
        assert_eq!(events0.len(), 50);
        assert_eq!(events0[0]["seq"], 16);
        assert_eq!(events0[49]["seq"], 65);

        // Cursor inside evicted window reports exact remaining dropped count.
        let r10 = build_get_events_result_since(&mut state, Some(10), false);
        assert_eq!(r10["structuredContent"]["dropped"], 5);
        assert_eq!(
            r10["structuredContent"]["events"].as_array().unwrap().len(),
            50
        );

        // Cursor at evicted boundary reports zero dropped and exact unseen tail.
        let r60 = build_get_events_result_since(&mut state, Some(60), false);
        assert_eq!(r60["structuredContent"]["dropped"], 0);
        assert_eq!(
            r60["structuredContent"]["events"].as_array().unwrap().len(),
            5
        );

        // >2 KiB event carries explicit truncated: true marker on entry and envelope.
        push_recent_event(
            &mut state,
            serde_json::json!({"event": "huge", "payload": "a".repeat(3000)}),
        );
        let r65 = build_get_events_result_since(&mut state, Some(65), false);
        assert_eq!(r65["structuredContent"]["next_cursor"], 66);
        assert_eq!(r65["structuredContent"]["truncated"], true);
        let huge = &r65["structuredContent"]["events"][0];
        assert_eq!(huge["seq"], 66);
        assert_eq!(huge["truncated"], true);
        assert!(serde_json::to_string(huge).unwrap().len() <= RECENT_EVENT_TEXT);

        // Byte-cap (32 KiB) eviction advances dropped explicitly.
        let mut byte_state = ToolState::default();
        for i in 0..30u64 {
            push_recent_event(
                &mut byte_state,
                serde_json::json!({"event": "wide", "i": i, "pad": "b".repeat(1500)}),
            );
        }
        let rb = build_get_events_result_since(&mut byte_state, Some(0), false);
        let dropped = rb["structuredContent"]["dropped"].as_u64().unwrap();
        let kept = rb["structuredContent"]["events"].as_array().unwrap().len() as u64;
        assert!(dropped > 0, "32 KiB byte cap must evict oldest wide events");
        assert_eq!(dropped + kept, 30, "no silent event gap on byte eviction");

        // Explicit clear is not miscounted as dropped.
        let _ = build_get_events_result_since(&mut byte_state, None, true);
        let after_clear = build_get_events_result_since(&mut byte_state, None, false);
        assert_eq!(after_clear["structuredContent"]["dropped"], 0);
        assert!(after_clear["structuredContent"]["events"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn resume_slot_is_server_scoped_and_redacted_in_debug() {
        let secret = "v1.super-secret-resume-token-12345";
        let slot = ResumeSlot::new("ws://127.0.0.1:6767".into(), secret.into());
        assert_eq!(slot.token_for("ws://127.0.0.1:6767"), Some(secret));
        assert_eq!(slot.token_for("ws://127.0.0.1:6768"), None);
        let dbg = format!("{slot:?}");
        assert!(dbg.contains("<redacted>"), "{dbg}");
        assert!(
            !dbg.contains(secret),
            "debug output leaked resume token: {dbg}"
        );
    }

    #[test]
    fn hello_name_resolution_used_in_client_message() {
        // Behavioral: Hello payload carries the resolved --name (not the default).
        let name = "ArenaFox";
        let hello = protocol::ClientMessage::Hello {
            body: None,
            dress: None,
            seat: None,
            world_presentation: false,
            gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
            geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
            role: protocol::Role::Agent,
            name: name.to_string(),

            ticket: None,
            resume: None,
        };
        let json = serde_json::to_string(&hello).unwrap();
        assert!(json.contains("ArenaFox"));
        assert!(!json.contains("MCP Agent"));
    }

    #[test]
    fn look_at_player_id_ok() {
        let id = Uuid::new_v4();
        let args = serde_json::json!({"look_at": {"player_id": id.to_string()}, "fire": true});
        let action = validate_act_arguments(&args).expect("valid look_at");
        assert!(action.fire);
        let look = action.look_at.expect("look_at");
        assert_eq!(look.player_id, Some(id));
    }

    #[test]
    fn look_at_xz_ok() {
        let args = serde_json::json!({"look_at": {"x": 1.5, "z": -2.0}});
        let action = validate_act_arguments(&args).expect("valid look_at xz");
        let look = action.look_at.expect("look_at");
        assert_eq!(look.x, Some(1.5));
        assert_eq!(look.z, Some(-2.0));
        assert_eq!(look.y, None);
    }

    #[test]
    fn look_at_accepts_world_height_and_rejects_float_overflow() {
        let args = serde_json::json!({"look_at":{"x":1.0,"y":4.5,"z":2.0}});
        let action = validate_act_arguments(&args).unwrap();
        assert_eq!(action.look_at.unwrap().y, Some(4.5));
        for bad in [serde_json::json!(1e100), serde_json::json!("high")] {
            let args = serde_json::json!({"look_at":{"x":1.0,"y":bad,"z":2.0}});
            assert!(validate_act_arguments(&args).is_err());
        }
    }

    #[test]
    fn look_at_unknown_field_errors() {
        let args = serde_json::json!({"look_at": {"x": 1.0, "z": 2.0, "laser": true}});
        let err = validate_act_arguments(&args).unwrap_err();
        assert!(err.contains("look_at"), "{err}");
        assert!(err.contains("laser") || err.contains("unknown"), "{err}");
    }

    #[test]
    fn look_at_incomplete_xz_errors() {
        let args = serde_json::json!({"look_at": {"x": 1.0}});
        let err = validate_act_arguments(&args).unwrap_err();
        assert!(err.contains("look_at"), "{err}");
    }

    #[test]
    fn speak_valid_sets_pending_speak() {
        let mut state = ToolState {
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({"tick": 10})),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "  nice scrap  "}
                })),
            ),
            &mut state,
        );
        let speak = out.pending_speak.expect("pending speak");
        assert_eq!(speak.text, "nice scrap");
        assert!(out.pending_action.is_none());
        let result = out.response.result.unwrap();
        assert!(result.get("isError").is_none() || result["isError"] == false);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Speak sent successfully"));
        assert_eq!(state.last_speak_tick, Some(10));
    }

    #[test]
    fn speak_rate_limited_sets_is_error() {
        let mut state = ToolState {
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({"tick": 100})),
            last_speak_tick: Some(90),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "again"}
                })),
            ),
            &mut state,
        );
        assert!(
            out.pending_speak.is_none(),
            "rate-limited must not queue speak"
        );
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("rate limited"), "{text}");
        assert!(!text.contains("Speak sent successfully"), "{text}");
    }

    #[test]
    fn speak_after_cooldown_ok() {
        let mut state = ToolState {
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({"tick": 200})),
            last_speak_tick: Some(100),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "back"}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_some());
        let result = out.response.result.unwrap();
        assert!(result.get("isError").is_none() || result["isError"] == false);
    }

    #[test]
    fn speak_overlong_sets_is_error() {
        let mut state = ToolState {
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({"tick": 1})),
            ..Default::default()
        };
        let long = "x".repeat(SPEAK_MAX_CHARS + 1);
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": long}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_none());
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(state.last_speak_tick.is_none());
        let hidden = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "hi\u{2028}there"}
                })),
            ),
            &mut state,
        );
        assert!(hidden.pending_speak.is_none());
        assert_eq!(hidden.response.result.unwrap()["isError"], true);
    }

    #[test]
    fn speak_spectator_sets_is_error() {
        let mut state = ToolState {
            player_id: None,
            last_snapshot: Some(serde_json::json!({"tick": 1})),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "hi"}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_none());
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("spectator")
                || result["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains("not connected")
        );
    }

    #[test]
    fn speak_schema_errors() {
        let mut state = ToolState::default();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": "hi", "laser": true}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_none());
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("schema error"));

        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": ""}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_none());

        let long = "x".repeat(SPEAK_MAX_CHARS + 1);
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "speak",
                    "arguments": {"text": long}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_speak.is_none());
    }

    #[test]
    fn tools_list_includes_speak() {
        let mut state = ToolState::default();
        let list = handle_mcp_request(req("tools/list", None), &mut state);
        let result = list.response.result.unwrap();
        let tools = result["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"speak"), "names={:?}", names);
    }

    #[test]
    fn tools_list_includes_join_leave_round_state() {
        let mut state = ToolState::default();
        let list = handle_mcp_request(req("tools/list", None), &mut state);
        let result = list.response.result.unwrap();
        let tools = result["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"join"), "names={:?}", names);
        assert!(names.contains(&"leave"), "names={:?}", names);
        assert!(names.contains(&"round_state"), "names={:?}", names);
    }

    #[test]
    fn join_idempotent_when_connected() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            session_name: Some("ArenaFox".into()),
            default_name: "ArenaFox".into(),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"join","arguments":{}})),
            ),
            &mut state,
        );
        assert!(out.pending_join.is_none());
        assert!(!out.pending_leave);
        let result = out.response.result.unwrap();
        assert!(result.get("isError").is_none() || result["isError"] == false);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Already joined"));
    }

    #[test]
    fn join_pending_when_not_connected() {
        let mut state = ToolState {
            default_name: "MCP Agent".into(),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "join",
                    "arguments": {"name": "  ScrapFox  "}
                })),
            ),
            &mut state,
        );
        assert_eq!(out.pending_join.as_deref(), Some("ScrapFox"));
        let result = out.response.result.unwrap();
        assert!(result.get("isError").is_none() || result["isError"] == false);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Joining as 'ScrapFox'"));
    }

    #[test]
    fn join_reuses_default_name() {
        let mut state = ToolState {
            default_name: "FromFlag".into(),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"join","arguments":{}})),
            ),
            &mut state,
        );
        assert_eq!(out.pending_join.as_deref(), Some("FromFlag"));
    }

    #[test]
    fn join_look_and_accent_select_the_next_hello_dress() {
        let mut state = ToolState::default();
        assert_eq!(state.dress, None);
        for (arguments, accepted) in [
            (serde_json::json!({"look": 8}), false),
            (serde_json::json!({"accent": -1}), false),
            (serde_json::json!({"look": "res://look.png"}), false),
            (serde_json::json!({"look": 1.5}), false),
            (serde_json::json!({"colour": "red"}), false),
            (serde_json::json!({"look": 6, "accent": 3}), true),
        ] {
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name":"join","arguments":arguments})),
                ),
                &mut state,
            );
            assert_eq!(out.pending_join.is_some(), accepted, "{arguments}");
        }
        let chosen = protocol::Dress {
            look: Some(6),
            accent: Some(3),
        };
        assert_eq!(state.dress, Some(chosen));
        // A join without a look keeps the last choice.
        handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"join","arguments":{"body":"human"}})),
            ),
            &mut state,
        );
        assert_eq!(state.dress, Some(chosen));
        // The look rides the snapshot beside the body, untouched.
        state.last_snapshot = Some(serde_json::json!({"tick":1, "players":[
            {"id":Uuid::nil().to_string(), "body":"human", "dress":{"look":6,"accent":3}}]}));
        assert_eq!(
            build_observe_result(&state)["players"][0]["dress"],
            serde_json::json!({"look":6,"accent":3})
        );
    }

    #[test]
    fn join_body_selects_the_next_hello_and_round_state_reports_it() {
        let mut state = ToolState::default();
        assert_eq!(state.body, protocol::BodyKind::Human);
        for (body, accepted) in [
            (serde_json::json!("robot"), false),
            (serde_json::json!("res://body.png"), false),
            (serde_json::json!(3), false),
            (serde_json::json!("synthetic"), true),
        ] {
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name":"join","arguments":{"body":body}})),
                ),
                &mut state,
            );
            assert_eq!(out.pending_join.is_some(), accepted, "{body}");
        }
        assert_eq!(state.body, protocol::BodyKind::Synthetic);
        // A null body keeps the last choice rather than resetting it.
        handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"join","arguments":{"body":null}})),
            ),
            &mut state,
        );
        assert_eq!(state.body, protocol::BodyKind::Synthetic);
        // Joined already: a body argument cannot restyle the live pawn.
        state.connected = true;
        state.player_id = Some(Uuid::nil());
        handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"join","arguments":{"body":"human"}})),
            ),
            &mut state,
        );
        assert_eq!(state.body, protocol::BodyKind::Synthetic);
        state.last_snapshot = Some(serde_json::json!({"tick":1, "players":[
            {"id":Uuid::nil().to_string(), "body":"synthetic"}]}));
        assert_eq!(build_round_state_result(&state)["self_body"], "synthetic");
        assert_eq!(
            build_observe_result(&state)["players"][0]["body"],
            "synthetic"
        );
        let tools = tools_list_result();
        let join = tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "join")
            .unwrap();
        assert_eq!(
            join["inputSchema"]["properties"]["body"]["enum"],
            serde_json::json!(["human", "synthetic"])
        );
    }

    #[test]
    fn join_schema_unknown_field_errors() {
        let mut state = ToolState::default();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "join",
                    "arguments": {"name": "A", "laser": true}
                })),
            ),
            &mut state,
        );
        assert!(out.pending_join.is_none());
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("schema error"));
    }

    #[test]
    fn leave_when_connected_sets_pending_leave() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            session_name: Some("ArenaFox".into()),
            last_snapshot: Some(serde_json::json!({"tick": 1})),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"leave","arguments":{}})),
            ),
            &mut state,
        );
        assert!(out.pending_leave);
        assert!(!state.connected);
        assert!(state.player_id.is_none());
        assert!(state.last_snapshot.is_none());
        let result = out.response.result.unwrap();
        assert!(result.get("isError").is_none() || result["isError"] == false);
    }

    #[test]
    fn leave_when_not_connected_is_error() {
        let mut state = ToolState::default();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"leave","arguments":{}})),
            ),
            &mut state,
        );
        assert!(!out.pending_leave);
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("not connected"));
    }

    #[test]
    fn leave_schema_unknown_field_errors() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "leave",
                    "arguments": {"force": true}
                })),
            ),
            &mut state,
        );
        assert!(!out.pending_leave);
        assert!(state.connected);
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("schema error"));
    }

    /// Agents read the same rule set a human's client shows: from map_info,
    /// the snapshot's side scores, and their own side and lives.
    #[test]
    fn round_state_reports_rules_teams_and_lives() {
        let mut sim = localexception_server::sim::GameState::new();
        sim.apply_config(localexception_server::sim::MatchConfig {
            rules: localexception_server::rules::RuleSet::new(
                localexception_server::protocol::GameMode::Tdm,
                &[
                    localexception_server::protocol::Mutator::TwoLives,
                    localexception_server::protocol::Mutator::RailOnly,
                ],
                false,
            )
            .unwrap(),
            ..Default::default()
        });
        let me = Uuid::from_u128(7);
        sim.add_player(
            me,
            "Probe".into(),
            localexception_server::protocol::Role::Agent,
        );
        sim.add_player(
            Uuid::from_u128(8),
            "Rival".into(),
            localexception_server::protocol::Role::Agent,
        );
        let mut state = ToolState {
            connected: true,
            player_id: Some(me),
            ..Default::default()
        };
        ingest_server_text(&mut state, &serde_json::to_string(&sim.map_info()).unwrap()).unwrap();
        let snapshot = localexception_server::protocol::ServerMessage::Snapshot(sim.snapshot());
        ingest_server_text(&mut state, &serde_json::to_string(&snapshot).unwrap()).unwrap();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["rules"]["mode"], "tdm");
        assert_eq!(
            result["rules"]["mutators"],
            serde_json::json!(["rail-only", "two-lives"])
        );
        assert_eq!(result["rules"]["lives"], 2);
        assert_eq!(
            result["rules"]["name"],
            "Team Deathmatch: Rail Only, Two Lives"
        );
        assert_eq!(
            result["team_scores"],
            serde_json::json!({"union": 0, "coalition": 0})
        );
        assert_eq!(result["self_team"], "coalition");
        assert_eq!(result["self_lives"], 2);
        let observed = build_observe_result(&state);
        assert_eq!(observed["map"]["rules"]["mode"], "tdm");
        assert_eq!(observed["players"][1]["team"], "union");

        // Before map_info, a buffered round_start still names the rules;
        // a free-for-all snapshot has no sides.
        let fallback = ToolState {
            connected: true,
            last_snapshot: Some(serde_json::json!({"tick": 1, "players": []})),
            recent_events: vec![serde_json::json!({
                "event": "round_start",
                "round_number": 1,
                "rules": {"mode": "ffa", "name": "Free-for-all", "mutators": ["licence-to-kill"]}
            })],
            ..Default::default()
        };
        let result = build_round_state_result(&fallback);
        assert_eq!(result["rules"]["mutators"][0], "licence-to-kill");
        assert!(result["team_scores"].is_null());
        assert!(result["self_team"].is_null());
        assert!(build_round_state_result(&ToolState::default())["rules"].is_null());
    }

    #[test]
    fn the_welcome_s_fun_metrics_notice_reaches_round_state() {
        let mut state = ToolState::default();
        let round_state = |state: &mut ToolState| {
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name":"round_state","arguments":{}})),
                ),
                state,
            );
            tool_structured(out.response.result.unwrap())
        };
        assert_eq!(round_state(&mut state)["fun_metrics"], false);
        let welcome = |on: bool| {
            serde_json::json!({
                "type": "welcome", "player_id": Uuid::nil(), "role": "agent",
                "duck": true, "fun_metrics": on,
            })
            .to_string()
        };
        ingest_server_text(&mut state, &welcome(true)).unwrap();
        assert!(state.connected && state.fun_metrics);
        assert_eq!(round_state(&mut state)["fun_metrics"], true);
        // A later Welcome from a host that keeps nothing says so.
        ingest_server_text(&mut state, &welcome(false)).unwrap();
        assert_eq!(round_state(&mut state)["fun_metrics"], false);
    }

    #[test]
    fn round_state_from_snapshot_and_events() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 42,
                "round_state": "Active",
                "round_time_left": 90,
                "frag_limit": 10,
                "mode_name": "Scrap League",
                "playlist": "Arena Duel",
                "host_line": "HOST: LIVE.",
                "pressure": "compliance"
            })),
            recent_events: vec![
                serde_json::json!({
                    "event": "round_start",
                    "round_number": 3,
                    "frag_limit": 10,
                    "mode_name": "Scrap League",
                    "host_line": "HOST: START."
                }),
                serde_json::json!({
                    "event": "frag",
                    "killer": "A",
                    "victim": "B"
                }),
            ],
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["round_state"], "Active");
        assert_eq!(result["round_number"], 3);
        assert_eq!(result["round_time_left"], 90);
        assert_eq!(result["sudden_death"], false);
        assert_eq!(result["frag_limit"], 10);
        assert_eq!(result["mode_name"], "Scrap League");
        assert_eq!(result["host_line"], "HOST: LIVE.");
        assert_eq!(result["pressure"], "compliance");
        assert_eq!(result["connected"], true);
        assert_eq!(result["last_round_start"]["round_number"], 3);
        assert!(result["mvp"].is_null());
        assert!(result["mvp_frags"].is_null());
        // Soft: map fields always present (defaults when snapshot omits them).
        assert!(result["map_id"].is_null());
        assert!(result["map_name"].is_null());
    }

    #[test]
    fn round_state_surfaces_sudden_death_with_the_clock_stopped() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 900,
                "round_state": "Active",
                "sudden_death": true,
                "frag_limit": 10
            })),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["sudden_death"], true);
        assert!(result["round_time_left"].is_null());
        state.last_snapshot = Some(serde_json::json!({"tick": 1, "sudden_death": "yes"}));
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["sudden_death"], false, "only a true flag counts");
    }

    #[test]
    fn round_state_surfaces_map_from_snapshot() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 7,
                "round_state": "Warmup",
                "map_id": 2,
                "map_name": "Compliance Yard"
            })),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["round_state"], "Warmup");
        assert_eq!(result["map_id"], 2);
        assert_eq!(result["map_name"], "Compliance Yard");
    }

    #[test]
    fn round_state_surfaces_warmup_host_drama() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 3,
                "round_state": "Warmup",
                "round_time_left": 2,
                "map_id": 1,
                "map_name": "Arena Duel",
                "host_line": "HOST: ARENA DUEL. GRANDMA RIZZ ON THE SCRAP. GOES LIVE IN 2."
            })),
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["round_state"], "Warmup");
        assert_eq!(result["round_time_left"], 2);
        assert!(result["host_line"]
            .as_str()
            .unwrap()
            .contains("GOES LIVE IN 2"));
        assert!(result["host_line"].as_str().unwrap().contains("ARENA DUEL"));
        assert!(result["host_line"]
            .as_str()
            .unwrap()
            .contains("ON THE SCRAP"));
    }

    #[test]
    fn round_state_surfaces_mvp_from_round_end() {
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 99,
                "round_state": "Ended",
                "host_line": "HOST: ROUND MVP. Rusher WITH 10 FRAGS. CONTINUANCE DENIES THE PODIUM."
            })),
            recent_events: vec![serde_json::json!({
                "event": "round_end",
                "winner": "Rusher",
                "reason": "Frag limit reached",
                "mvp": "Rusher",
                "mvp_frags": 10,
                "host_line": "HOST: ROUND MVP. Rusher WITH 10 FRAGS. CONTINUANCE DENIES THE PODIUM.",
                "final_scores": [{"name": "Rusher", "score": 10}]
            })],
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["round_state"], "Ended");
        assert_eq!(result["mvp"], "Rusher");
        assert_eq!(result["mvp_frags"], 10);
        assert!(result["host_line"].as_str().unwrap().contains("ROUND MVP"));
        assert_eq!(result["last_round_end"]["mvp"], "Rusher");
        assert_eq!(result["last_round_end"]["mvp_frags"], 10);
    }

    #[test]
    fn round_state_prefers_snapshot_mvp_for_mid_join() {
        // Mid-join during Ended: Snapshot carries structured mvp; no buffered round_end.
        let mut state = ToolState {
            connected: true,
            player_id: Some(Uuid::nil()),
            last_snapshot: Some(serde_json::json!({
                "tick": 120,
                "round_state": "Ended",
                "mvp": "Anchor",
                "mvp_frags": 7,
                "host_line": "HOST: ROUND MVP. Anchor WITH 7 FRAGS. CONTINUANCE DENIES THE PODIUM."
            })),
            recent_events: vec![],
            ..Default::default()
        };
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name":"round_state","arguments":{}})),
            ),
            &mut state,
        );
        let result = tool_structured(out.response.result.unwrap());
        assert_eq!(result["round_state"], "Ended");
        assert_eq!(result["mvp"], "Anchor");
        assert_eq!(result["mvp_frags"], 7);
        assert!(result["host_line"].as_str().unwrap().contains("Anchor"));
        assert!(result["last_round_end"].is_null());
    }

    #[test]
    fn round_state_schema_unknown_field_errors() {
        let mut state = ToolState::default();
        let out = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({
                    "name": "round_state",
                    "arguments": {"extra": 1}
                })),
            ),
            &mut state,
        );
        let result = out.response.result.unwrap();
        assert_eq!(result["isError"], true);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("schema error"));
    }

    #[test]
    fn ingest_welcome_sets_connected() {
        let mut state = ToolState::default();
        assert!(!state.connected);
        ingest_server_text(
            &mut state,
            r#"{"type":"welcome","player_id":"00000000-0000-0000-0000-000000000000","role":"agent","mode_name":"Scrap League","playlist":"Arena Duel"}"#,
        ).unwrap();
        assert!(state.connected);
        assert!(state.player_id.is_some());
    }

    #[test]
    fn ctf_round_state_exposes_flags_and_captures() {
        let state = ToolState {
            connected: true,
            last_snapshot: Some(serde_json::json!({
                "tick": 10, "players": [],
                "flags": [
                    {"team":"union","stand":[-70,0,0],"position":[-70,0,0],"status":"home"},
                    {"team":"coalition","stand":[70,0,0],"position":[70,0,0],"status":"home"}
                ],
                "capture_scores": {"union":1,"coalition":0},
                "capture_limit":3
            })),
            ..Default::default()
        };
        let round = build_round_state_result(&state);
        assert_eq!(round["flags"][0]["status"], "home");
        assert_eq!(round["capture_scores"]["union"], 1);
        assert_eq!(round["capture_limit"], 3);
    }

    /// A real Sabotage server's map and snapshot, read the way the adapter
    /// reads the wire, reach `round_state` with the shared controller's advice.
    #[test]
    fn sabotage_round_state_reports_sites_charge_and_the_objective() {
        use localexception_server::sim::{GameState, MapKind, MatchConfig};
        let mut server = GameState::with_map(MapKind::Sector9, false);
        server.seed(3);
        server.apply_config(MatchConfig {
            frag_limit: None,
            time_limit_ticks: None,
            boss_spawn_ticks: None,
            compliance_ping_ticks: None,
            rules: localexception_server::rules::RuleSet::new(
                protocol::GameMode::Sabotage,
                &[],
                false,
            )
            .unwrap(),
            sabotage: localexception_server::rules::SabotageConfig {
                muster_ticks: 2,
                ..Default::default()
            },
            ..MatchConfig::default()
        });
        let me = Uuid::from_u128(9);
        server.add_player(me, "Planter".into(), protocol::Role::Agent);
        server.start_round();
        for _ in 0..4 {
            server.tick(0.05);
        }
        let mut state = ToolState {
            player_id: Some(me),
            connected: true,
            ..Default::default()
        };
        let map = serde_json::to_string(&server.map_info()).unwrap();
        ingest_server_text(&mut state, &map).unwrap();
        let snapshot =
            serde_json::to_string(&protocol::ServerMessage::Snapshot(server.snapshot())).unwrap();
        ingest_server_text(&mut state, &snapshot).unwrap();
        let round = build_round_state_result(&state);
        assert_eq!(round["rules"]["mode"], "sabotage");
        assert_eq!(round["sabotage"]["phase"], "live");
        assert_eq!(round["sabotage"]["charge"]["status"], "carried");
        assert_eq!(round["sabotage"]["charge"]["carrier"], me.to_string());
        assert_eq!(round["sabotage_map"]["sites"][0]["id"], "a");
        assert_eq!(round["self_callout"], "attacker_yard");
        assert_eq!(round["sabotage_objective"]["kind"], "walk");
        assert_eq!(round["self_team"], "coalition");
        assert!(
            round["sabotage"].get("resupply").is_none()
                && round["sabotage"].get("clutch").is_none(),
            "an even round names no resupply and no clutch"
        );
        // A trailing side's resupply rung and the clutch fighter reach agents.
        let mut trailing = server.snapshot();
        let sabotage = trailing.sabotage.as_mut().unwrap();
        sabotage.resupply = protocol::TeamScores {
            union: 0,
            coalition: 2,
        };
        sabotage.clutch = Some(me);
        let text = serde_json::to_string(&protocol::ServerMessage::Snapshot(trailing)).unwrap();
        ingest_server_text(&mut state, &text).unwrap();
        let round = build_round_state_result(&state);
        assert_eq!(round["sabotage"]["resupply"]["coalition"], 2);
        assert_eq!(round["sabotage"]["clutch"], me.to_string());
        // Off a Sabotage server the fields stay null.
        let plain = build_round_state_result(&ToolState::default());
        assert!(plain["sabotage"].is_null() && plain["sabotage_objective"].is_null());
        // A malformed layout is refused before it replaces the map.
        let mut bad: Value = serde_json::from_str(&map).unwrap();
        bad["sabotage"]["sites"][0]["radius"] = serde_json::json!(40.0);
        let mut fresh = ToolState::default();
        assert!(ingest_server_text(&mut fresh, &bad.to_string()).is_err());
        assert!(fresh.map.is_none());
    }

    #[test]
    fn every_tool_call_returns_content_and_ping_and_notifications() {
        let mut state = ToolState::default();
        let list = handle_mcp_request(req("tools/list", None), &mut state);
        let tools = list.response.result.unwrap()["tools"]
            .as_array()
            .unwrap()
            .clone();
        assert!(!tools.is_empty());
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let arguments = match name {
                "speak" => serde_json::json!({"text": "hi"}),
                "intent" => serde_json::json!({"kind": "cancel"}),
                "mission_ready" => serde_json::json!({"id": "recall_notice", "attempt": 1}),
                "mission_continue" => serde_json::json!({
                    "id": "recall_notice",
                    "run_id": "00000000-0000-0000-0000-000000000000",
                    "attempt": 1
                }),
                _ => serde_json::json!({}),
            };
            let out = handle_mcp_request(
                req(
                    "tools/call",
                    Some(serde_json::json!({"name": name, "arguments": arguments})),
                ),
                &mut state,
            );
            assert!(out.respond, "{name}");
            let result = out.response.result.expect(name);
            let content = result["content"]
                .as_array()
                .unwrap_or_else(|| panic!("{name} result has no content array: {result}"));
            assert!(!content.is_empty(), "{name}");
            assert_eq!(content[0]["type"], "text", "{name}");
            assert!(content[0]["text"].is_string(), "{name}");
        }

        let unknown = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "not_a_tool", "arguments": {}})),
            ),
            &mut state,
        );
        assert!(unknown.pending_action.is_none());
        let wire = serde_json::to_value(unknown.response).unwrap();
        assert_eq!(wire["id"], 1);
        assert!(wire.get("result").is_none());
        assert_eq!(wire["error"]["code"], -32602);
        assert_eq!(wire["error"]["message"], "Unknown tool: not_a_tool");
        for params in [
            serde_json::json!({}),
            serde_json::json!({"name": 12}),
            serde_json::json!({"name": ""}),
        ] {
            let out = handle_mcp_request(req("tools/call", Some(params)), &mut state);
            assert_eq!(out.response.error.unwrap().code, -32602);
            assert!(out.response.result.is_none());
        }

        let ping = handle_mcp_request(req("ping", None), &mut state);
        assert!(ping.respond);
        assert_eq!(ping.response.result, Some(serde_json::json!({})));
        assert!(ping.response.error.is_none());

        let mut noted = req("notifications/initialized", None);
        noted.id = None;
        let silent = handle_mcp_request(noted, &mut state);
        assert!(!silent.respond);
        assert!(silent.pending_action.is_none());
        assert!(!silent.pending_leave);

        let answered = handle_mcp_request(req("notifications/initialized", None), &mut state);
        assert!(answered.respond);
        assert_eq!(answered.response.result, Some(serde_json::json!({})));
        assert!(answered.response.error.is_none());

        let mut leave = req(
            "tools/call",
            Some(serde_json::json!({"name": "leave", "arguments": {}})),
        );
        leave.id = None;
        state.connected = true;
        let ignored = handle_mcp_request(leave, &mut state);
        assert!(!ignored.respond);
        assert!(state.connected, "a notification must not run the tool");

        let bad_detail = handle_mcp_request(
            req(
                "tools/call",
                Some(serde_json::json!({"name": "observe", "arguments": {"detail": "nope"}})),
            ),
            &mut state,
        );
        assert_eq!(bad_detail.response.result.unwrap()["isError"], true);
    }

    #[test]
    fn campaign_tokens_name_the_inheritance_control_domain() {
        use protocol::{CampaignActor, ControlDomain, EnemyKind, EnemyPhase};
        let body = |kind, control| {
            Some(CampaignActor::Hostile {
                kind,
                phase: EnemyPhase::Windup,
                phase_started: 1,
                phase_ends: 9,
                seated: false,
                mast_broken: false,
                control,
            })
        };
        assert_eq!(
            campaign_token(body(EnemyKind::Sweeper, ControlDomain::Union)),
            "union/sweeper/windup"
        );
        assert_eq!(
            campaign_token(body(EnemyKind::Sweeper, ControlDomain::Absorbed)),
            "inheritance:absorbed/sweeper/windup"
        );
        assert_eq!(
            campaign_token(body(EnemyKind::Paver, ControlDomain::Restoration)),
            "inheritance:restoration/paver/windup"
        );
        assert_eq!(
            campaign_token(Some(CampaignActor::Participant {})),
            "participant"
        );
        assert_eq!(campaign_token(None), "none");
    }
}
