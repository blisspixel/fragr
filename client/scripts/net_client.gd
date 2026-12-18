extends Node

# Version 49 connects Launch Authority and its fallen battlefield.
# Version 48 understands registered Walker machinery and its locked attacks.
# Version 47 connects M13 and its finite Rocket Launcher lesson.
# Version 33 understands completed mission elapsed time on private records.
# Version 32 understands M07 Declared Goods; 31 M08 Custodian of Record.
# Version 30 understands the found Sniper Rifle and the Ranged Sweeper; 29 the
# Proximity Mine and Auditor; 28 Sabotage rounds, presented in full;
# 27 the M06 lunar port; 23 to 26 the Jammer, M03 to M05 and grenades;
# 22 understands M02 ballistic inspection glass;
# 21 understands server-owned M02 captive evacuation;
# 20 understands the optional side ward fact in M02 state;
# 19 understands the autonomous Latch companion in M02 snapshots;
# 18 understands durable M02 runs and the per-level continue baseline;
# 17 understands the server-owned M02 ward and release facts;
# 16 understands the server-owned Crawler leap and M02 sound cue;
# 15 understands seated M02 Clerks, and 14 is capture the flag;
# 13 understands the chosen participant body;
# 12 match rule sets;
# 10 one ammunition count per type and scatter pellet traces; 9 M02
# objective and gate state; 8 private participant records. A shared arena
# 67 reads a shot it only hears (`sense` "heard", no line to draw) and a
# world that leaves out the shots, throws and pickups it could not perceive;
# 66 reads locational zones, the board's objective credits, the booth's whole
# pad clocks and the Welcome's fun metrics notice, and tells the player;
# 65 reads Voss's custody beat;
# 64 reads the podium story and map vote and may send `vote`;
# 63 applies snapshot deltas that carry fighters by base roster position;
# 62 may send the view tick it draws others at, for bounded lag compensation;
# 61 applies snapshot deltas: a world sent as the change from the one before;
# 60 understands speak lines said to one side (rule bots' objective calls);
# 59 understands guns dropped on death, the Duel line and its seat call, and
# the Conquest bleed and Duel hand-over Host calls;
# 58 understands the booth: `spectator_facts` for a watcher only, each
# fighter's measured ping, and pads without a live return clock;
# 57 connects Still Here: the survival-gated epilogue's two worlds, the
# people the run carried and the read-only survival entitlement;
# 56 connects Local Exception: the Surveyor's tracking disc, the pier hold
# clock, the refuge barricade, the reprieve and campaign victory;
# 55 connects Planned Works: Paver work strips, the jetpack and Low Water,
# and carries single-schema campaign receipts (untagged M08 outcome, unlinked
# M10 transit) and the free-for-all Pistol start;
# 54 connects All Systems Normal and its connected Recovery Square transit corridor;
# 53 connects Peace Without Interruption and its Forever Office chambers;
# 52 connects Freedom of Movement and its connected ceremonial avenue;
# 51 connects Civic Pressure Valve and its connected stadium bout;
# 50 understands Article Blade melee, plinth lifecycle, eleven-column records and range contract;
const GAMEPLAY_VERSION: int = 70
## Desktop builds and SHA256SUMS.txt. Join does not fetch this URL.
## The join page can fetch a published archive after the player asks.
const RELEASES_URL: String = "https://github.com/blisspixel/fragr/releases/latest"

signal connected_to_server
signal disconnected_from_server
signal server_error(message: String)
signal map_info_received(info: Dictionary)
signal snapshot_received(data)
signal event_received(data)
## Per-tick acknowledgement of the newest input the server applied to us.
signal ack_received(data)
signal loadout_received(data: Dictionary)
signal aim_received(data: Dictionary)
signal mission_received(data: Dictionary)
signal record_received(data: Dictionary)
## The booth's facts, typed by `SpectatorFacts.parse`. Only a watcher hears them.
signal spectator_facts_received(facts: Dictionary)

var equipment: Dictionary = {}
var aim: Dictionary = {}
var record: Dictionary = {}
var mission_geometry: Dictionary = {}
var _m14_intact_geometry: Dictionary = {}
var walker_geometry: Dictionary = {}
var mission: Dictionary = {}
var _mission_previous: Dictionary = {}
var _movement_ack_previous: Dictionary = {}
## The last world the server sent, whole or rebuilt: the base of the next
## snapshot delta. Cleared with every new connection, map and mission.
var _world: Dictionary = {}

## Leave room for world updates received while the main thread builds a map.
## The peer keeps this queue bounded even if presentation cannot catch up.
const RECEIVE_BUFFER_BYTES: int = 1024 * 1024
## Share frame time between queued gameplay messages, input and drawing.
const DRAIN_BUDGET_USEC: int = 8000
## A burst after a map load needs to retire faster than the new ticks arrive.
const CATCHUP_PACKETS: int = 16
const CATCHUP_BUDGET_USEC: int = 75000
var socket = _new_socket()
var connection_state = WebSocketPeer.STATE_CLOSED
var track_text_bytes: bool = false
## Opt-in stutter diagnosis. While it records, each poll that delivered
## messages reports how long the drain took, handlers included.
var stutter_trace: StutterTrace = null
var tx_text_bytes: int = 0
var rx_text_bytes: int = 0
var last_send_ok: bool = false
var server_url = "ws://127.0.0.1:6767"

func _init():
	# Allow server URL override via environment variable for LAN or TLS hosts.
	var env_server = OS.get_environment("LOCALEXCEPTION_SERVER")
	if env_server != "":
		set_server_host(env_server)
		print("Using configured server.")

var role = "spectator"
var player_name = "Spectator"
var player_id = null
## True only after Welcome says this server accepts a held duck. An older
## welcome omits it, and the action must not carry the key or that server
## drops the whole input.
var duck_supported: bool = false
## Only a viewer that owns a draw hook requests the first-world receipt.
var presents_world: bool = false
var _awaiting_presentation_map: bool = false
var presentation_map: int = -1
## The Welcome said this host keeps fun metrics: match-level tallies on its
## own disk, shredded after 67 days. Absent reads false.
var fun_metrics: bool = false
var _fun_metrics_notice: bool = false
var remote_supported: bool = false
## Body the next participant Hello asks for, from the saved profile.
var requested_body: String = PlayerBody.HUMAN
## The look and accent the next Hello asks for (FighterLooks.request).
var requested_dress: Dictionary = {}
## The body the server accepted for our pawn; empty for a spectator or
## before Welcome. A resumed pawn keeps its own, whatever was requested.
var accepted_body: String = ""
## The map announced at admission. Later rotations use MapInfo and Snapshot.
var welcome_map: String = ""
var _resume_token: String = ""
## Canonical server URL that issued `_resume_token`. Empty refuses presentation.
var _resume_audience: String = ""
var _leaving: bool = false
var _resume_used: bool = false
var _version_told: bool = false
var _requires_flags: bool = false
var _requires_conquest: bool = false

signal session_resumed
## Duel winner-stays (capability 59). The server calls the watcher at the
## head of the queue to an open seat with a one-time token; the next Hello as
## a fighter carries it. A loser who passes the seat is closed with
## `duel_seat_passed` and comes back as a watcher.
signal seat_called(token: String)
signal seat_passed
## The server would not add this watcher to a full line (`queue_full`).
signal queue_refused(message: String)
## This watcher's place in the Duel line from the server (0: not in line),
## and the line's length. The shared `duel_queue` names can repeat.
var queue_place: int = 0
var queue_of: int = 0
## Sent once in the next fighter Hello to the server that called the seat,
## then forgotten. A Hello to any other server forgets it without sending it.
var seat_token: String:
	get:
		return _seat_token
	set(value):
		_seat_token = value
		_seat_audience = "" if value.is_empty() else audience_for(server_url)
var _seat_token: String = ""
var _seat_audience: String = ""
const SEAT_PASSED: String = "duel_seat_passed"

func _ready():
	set_process(false)

static func _new_socket() -> WebSocketPeer:
	var peer: WebSocketPeer = WebSocketPeer.new()
	peer.inbound_buffer_size = RECEIVE_BUFFER_BYTES
	return peer

func set_server_host(host: String) -> void:
	var endpoint: Dictionary = ServerEndpoint.parse(host)
	server_url = endpoint.get("game_url", "")

func connect_to_server(p_role: String = "spectator", p_name: String = "Player"):
	if server_url.is_empty():
		server_error.emit(tr("HOST_INVALID_ADDRESS"))
		return false
	role = p_role
	player_name = p_name
	player_id = null
	duck_supported = false
	remote_supported = false
	accepted_body = ""
	queue_place = 0
	queue_of = 0
	_leaving = false
	_resume_used = false
	_version_told = false
	record.clear()
	equipment.clear()
	aim.clear()
	mission.clear()
	mission_geometry.clear()
	_m14_intact_geometry.clear()
	walker_geometry.clear()
	_mission_previous.clear()
	_requires_flags = false
	_requires_conquest = false
	_movement_ack_previous.clear()
	_world.clear()

	# Godot WebSocketPeer is not reliably reusable after close. Always start fresh
	# so J/L join-leave-reconnect cannot soft-prison on a dead peer.
	if connection_state != WebSocketPeer.STATE_CLOSED:
		socket.close()
	socket = _new_socket()
	connection_state = WebSocketPeer.STATE_CLOSED

	var err = socket.connect_to_url(server_url)
	if err != OK:
		push_error("Failed to connect to server: " + str(err))
		return false

	connection_state = socket.get_ready_state()
	set_process(true)
	print("Connecting to server.")
	return true

func leave_match() -> void:
	_leaving = true
	if connection_state == WebSocketPeer.STATE_OPEN:
		send_json({"type": "leave"})
	disconnect_from_server()

func disconnect_from_server():
	_leaving = true
	_resume_token = ""
	_resume_audience = ""
	_resume_used = false
	if connection_state != WebSocketPeer.STATE_CLOSED:
		socket.close()
	connection_state = WebSocketPeer.STATE_CLOSED
	player_id = null
	duck_supported = false
	remote_supported = false
	accepted_body = ""
	queue_place = 0
	queue_of = 0
	record.clear()
	equipment.clear()
	aim.clear()
	mission.clear()
	mission_geometry.clear()
	_m14_intact_geometry.clear()
	walker_geometry.clear()
	_mission_previous.clear()
	_requires_flags = false
	_requires_conquest = false
	_world.clear()
	set_process(false)
	disconnected_from_server.emit()

func join_ticket(for_role: String, secret: String, exp: int) -> String:
	if for_role != "human" and for_role != "agent":
		return ""
	var key := secret.strip_edges().to_utf8_buffer()
	if key.size() < 16 or key.size() > 256:
		return ""
	var payload := "localexception-join-v1\n%d\n%s" % [exp, for_role]
	var ctx := HMACContext.new()
	if ctx.start(HashingContext.HASH_SHA256, key) != OK:
		return ""
	if ctx.update(payload.to_utf8_buffer()) != OK:
		return ""
	var mac := ctx.finish()
	if mac.is_empty():
		return ""
	return "v1.%d.%s.%s" % [exp, for_role, mac.hex_encode()]

func join_ticket_v2(for_role: String, secret: String, exp: int, nonce: String, audience: String) -> String:
	if for_role != "human" and for_role != "agent" and for_role != "spectator":
		return ""
	if nonce.length() != 32:
		return ""
	var key := secret.strip_edges().to_utf8_buffer()
	if key.size() < 16 or key.size() > 256 or audience.is_empty():
		return ""
	var payload := "localexception-join-v2\n%d\n%s\n%s\n%s" % [exp, for_role, nonce, audience]
	var ctx := HMACContext.new()
	if ctx.start(HashingContext.HASH_SHA256, key) != OK or ctx.update(payload.to_utf8_buffer()) != OK:
		return ""
	var mac := ctx.finish()
	if mac.is_empty():
		return ""
	return "v2.%d.%s.%s.%s.%s" % [exp, for_role, nonce, _b64url(audience), mac.hex_encode()]

func audience_for(url: String) -> String:
	var endpoint: Dictionary = ServerEndpoint.parse(url)
	if endpoint.is_empty():
		return ""
	var scheme: String = "wss" if bool(endpoint["secure"]) else "ws"
	var host: String = str(endpoint["host"])
	var port: int = int(endpoint["port"])
	if host.contains(":"):
		return "%s://[%s]:%d" % [scheme, host, port]
	return "%s://%s:%d" % [scheme, host, port]

func ticket_transport_allowed(url: String) -> bool:
	var endpoint: Dictionary = ServerEndpoint.parse(url)
	if endpoint.is_empty():
		return false
	if bool(endpoint["secure"]):
		return true
	return _private_host(str(endpoint["host"]))

func presented_ticket(url: String, secret: String, exp: int, nonce: String) -> String:
	if not ticket_transport_allowed(url):
		return ""
	return join_ticket_v2("human", secret, exp, nonce, audience_for(url))

func _b64url(text: String) -> String:
	return Marshalls.raw_to_base64(text.to_utf8_buffer()).replace("+", "-").replace("/", "_").rstrip("=")

func _private_host(host: String) -> bool:
	var text: String = host.to_lower()
	if text == "localhost" or text.ends_with(".localhost"):
		return true
	if text.contains(":"):
		return _ipv6_private(text)
	var parts: PackedStringArray = text.split(".", false)
	if parts.size() != 4:
		return false
	var octets: Array[int] = []
	for part: String in parts:
		if not part.is_valid_int():
			return false
		var octet: int = part.to_int()
		if octet < 0 or octet > 255:
			return false
		octets.append(octet)
	if octets[0] == 10 or octets[0] == 127:
		return true
	if octets[0] == 169 and octets[1] == 254:
		return true
	if octets[0] == 172 and octets[1] >= 16 and octets[1] <= 31:
		return true
	return octets[0] == 192 and octets[1] == 168

## Loopback, unique-local fc00::/7, or link-local fe80::/10.
## The range is the address. `fc::1` and `fe8::1` are not in those blocks.
static func _ipv6_private(host: String) -> bool:
	var groups: Array[int] = _ipv6_groups(host)
	if groups.size() != 8:
		return false
	var loopback: bool = true
	for index: int in 7:
		if groups[index] != 0:
			loopback = false
			break
	if loopback and groups[7] == 1:
		return true
	var first: int = groups[0]
	if first >= 0xFC00 and first <= 0xFDFF:
		return true
	return first >= 0xFE80 and first <= 0xFEBF

static func _ipv6_groups(host: String) -> Array[int]:
	if host.contains("."):
		return []
	var halves: PackedStringArray = host.split("::", true)
	if halves.size() > 2:
		return []
	var left: Array[int] = _ipv6_side(halves[0])
	if not left.is_empty() and left[0] < 0:
		return []
	if halves.size() == 1:
		return left if left.size() == 8 else []
	var right: Array[int] = _ipv6_side(halves[1])
	if not right.is_empty() and right[0] < 0:
		return []
	var missing: int = 8 - left.size() - right.size()
	if missing < 1:
		return []
	var groups: Array[int] = []
	groups.append_array(left)
	for _pad: int in missing:
		groups.append(0)
	groups.append_array(right)
	return groups

static func _ipv6_side(text: String) -> Array[int]:
	var groups: Array[int] = []
	if text.is_empty():
		return groups
	for part: String in text.split(":", true):
		var value: int = _hex_group(part)
		if value < 0:
			return [-1]
		groups.append(value)
	return groups

static func _hex_group(part: String) -> int:
	if part.is_empty() or part.length() > 4:
		return -1
	var value: int = 0
	for index: int in part.length():
		var code: int = part.unicode_at(index)
		var digit: int = -1
		if code >= 48 and code <= 57:
			digit = code - 48
		elif code >= 97 and code <= 102:
			digit = code - 87
		if digit < 0:
			return -1
		value = value * 16 + digit
	return value

func _try_resume() -> bool:
	if _leaving or _resume_used or _resume_for_this_server().is_empty() or (role != "human" and role != "agent"):
		return false
	_resume_used = true
	socket = _new_socket()
	var err := socket.connect_to_url(server_url)
	if err != OK:
		return false
	connection_state = socket.get_ready_state()
	set_process(true)
	return true

func send_hello():
	_awaiting_presentation_map = false
	presentation_map = -1
	var hello = {
		"type": "hello",
		"role": role,
		"name": player_name,
		"geometry_version": MapGeometry.VERSION,
		"gameplay_version": GAMEPLAY_VERSION
	}
	var ticket := ""
	if presents_world:
		hello["world_presentation"] = true
	if ticket_transport_allowed(server_url):
		var nonce := Crypto.new().generate_random_bytes(16).hex_encode()
		ticket = join_ticket_v2(role, OS.get_environment("LOCALEXCEPTION_JOIN_SECRET"), int(Time.get_unix_time_from_system()) + 60, nonce, audience_for(server_url))
	if ticket != "":
		hello["ticket"] = ticket
	if role == "human" or role == "agent":
		hello["resume"] = _resume_for_this_server()
		hello["body"] = PlayerBody.preference(requested_body)
		var dress: Dictionary = FighterLooks.request(int(requested_dress.get("look", FighterLooks.AUTO)),
			int(requested_dress.get("accent", FighterLooks.AUTO)), PlayerBody.preference(requested_body))
		if not dress.is_empty():
			hello["dress"] = dress
		if _seat_for_this_server():
			hello["seat"] = seat_token
	seat_token = ""
	send_json(hello)

func world_presented(map_id: int) -> void:
	if map_id < 0 or map_id != presentation_map:
		return
	send_json({"type": "world_presented", "map_id": map_id})
	if last_send_ok:
		presentation_map = -1

## The stored resume token, or empty when this Hello is for a different server.
## An empty string asks that server for its own token and keeps the old one.
func _resume_for_this_server() -> String:
	if _resume_token.is_empty() or _resume_audience.is_empty():
		return ""
	if _resume_audience != audience_for(server_url):
		return ""
	return _resume_token

## True only for the server that put this one-time seat token in our hand.
func _seat_for_this_server() -> bool:
	return not seat_token.is_empty() and not _seat_audience.is_empty() and _seat_audience == audience_for(server_url)

## A watcher asks to wait for a Duel seat, or leaves the queue.
func send_queue(wait: bool) -> void:
	if connection_state == WebSocketPeer.STATE_OPEN and role == "spectator":
		send_json({"type": "queue", "wait": wait})

## A one-time seat token is short and plain: anything else is not ours.
static func valid_seat_token(value: Variant) -> bool:
	if not value is String:
		return false
	var token: String = value
	if token.is_empty() or token.length() > 64:
		return false
	for index: int in token.length():
		var code: int = token.unicode_at(index)
		var ok: bool = (code >= 48 and code <= 57) or (code >= 97 and code <= 102) or code == 45
		if not ok:
			return false
	return true

func _pass_seat() -> void:
	disconnect_from_server()
	seat_passed.emit()

func send_action(action: Dictionary):
	var msg = {
		"type": "action",
		"forward": action.get("forward", false),
		"back": action.get("back", false),
		"left": action.get("left", false),
		"right": action.get("right", false),
		"turn_left": action.get("turn_left", false),
		"turn_right": action.get("turn_right", false),
		"fire": action.get("fire", false),
		"jump": action.get("jump", false)
	}
	# This rebuilds the action field by field rather than sending the dictionary
	# it was given, which means a new field has to be added in two places. Jump
	# was set by the input code and silently dropped here for exactly that
	# reason. Anything added to the action must be added to this list too.
	# Same Action path as keyboard; optional weapon_swap when cycling.
	var swap = action.get("weapon_swap", null)
	if action.get("interact", false):
		msg["interact"] = true
	if action.get("throw_grenade", false):
		msg["throw_grenade"] = true
	if action.get("place_mine", false):
		msg["place_mine"] = true
	# Omitted unless pressed. A server that has not sent magazines rejects the key.
	if action.get("reload", false):
		msg["reload"] = true
	# Omitted unless this server advertised duck and the key is held. An older
	# Action rejects unknown fields and would drop movement with the key.
	if action.get("duck", false) and duck_supported:
		msg["duck"] = true
	# Omitted unless pressed: one Action carries each dodge press.
	if action.get("dodge", false):
		msg["dodge"] = true
	# Omitted unless pressed on the podium: ask for one more round.
	if action.get("again", false):
		msg["again"] = true
	# Omitted unless pressed on the podium: one map id for the vote.
	var vote: Variant = action.get("vote")
	if (vote is int or vote is float) and int(vote) >= 1 and int(vote) <= 255:
		msg["vote"] = int(vote)
	if action.get("place_remote_mine", false) and remote_supported:
		msg["place_remote_mine"] = true
	if action.get("trigger_remote_mines", false) and remote_supported:
		msg["trigger_remote_mines"] = true
	if swap != null and str(swap) != "":
		msg["weapon_swap"] = str(swap)
	var seat: Variant = action.get("seat")
	if seat is String and VehicleState.SEATS.has(seat):
		msg["seat"] = seat
	# Client-owned facing and the input number the server acknowledges. Both are
	# optional on the wire; agents and older clients send neither.
	if action.has("yaw"):
		msg["yaw"] = float(action["yaw"])
	if action.has("pitch"):
		msg["pitch"] = float(action["pitch"])
	if action.has("seq"):
		msg["seq"] = int(action["seq"])
	# The server tick this client draws other fighters at. Omitted unless it
	# is a finite, non-negative number; the server decides any rewind.
	var view: Variant = action.get("view_tick")
	if view is float and is_finite(view) and float(view) >= 0.0:
		msg["view_tick"] = float(view)
	send_json(msg)

func send_mission_ready() -> bool:
	if connection_state != WebSocketPeer.STATE_OPEN or player_id == null or mission.is_empty():
		return false
	var state: Dictionary = mission["state"]
	if state["phase"] == "departed":
		return false
	for member: Dictionary in state["party"]:
		if member["id"] == player_id and not member["ready"]:
			send_json({"type": "mission_ready", "id": state["id"], "attempt": int(state["attempt"])})
			return last_send_ok
	return false

func send_mission_continue() -> bool:
	if connection_state != WebSocketPeer.STATE_OPEN or player_id == null or mission.is_empty():
		return false
	var state: Dictionary = mission["state"]
	if not state.get("run") is Dictionary or state["run"]["status"] != "continue":
		return false
	for member: Dictionary in state["party"]:
		if member["id"] == player_id and not member["alive"]:
			send_json({"type": "mission_continue", "id": state["id"], "run_id": state["run"]["id"], "attempt": int(state["attempt"])})
			return last_send_ok
	return false

func send_speak(text: String) -> void:
	var line = text.strip_edges()
	if line == "":
		return
	send_json({"type": "speak", "text": line})

func send_json(data: Dictionary):
	if socket.get_ready_state() != WebSocketPeer.STATE_OPEN:
		last_send_ok = false
		return
	var json = JSON.stringify(data)
	var result: Error = socket.send_text(json)
	last_send_ok = result == OK
	if track_text_bytes and result == OK:
		tx_text_bytes += json.to_utf8_buffer().size()

func _process(delta: float) -> void:
	socket.poll()
	var state = socket.get_ready_state()
	
	if state != connection_state:
		connection_state = state
		
		if state == WebSocketPeer.STATE_OPEN:
			send_hello()
	
	# A rejection and close frame may arrive in the same poll. Drain the final
	# messages before retiring the session so the useful error is not discarded.
	var traced: bool = stutter_trace != null and stutter_trace.recording
	var drain_started: int = Time.get_ticks_usec() if traced else 0
	var drained_packets: int = 0
	var drained_bytes: int = 0
	# A slow display receives several server ticks between frames. Let them
	# share the longer frame before a queue builds, retaining the hard ceiling.
	var budget: int = clampi(int(delta * 500000.0), DRAIN_BUDGET_USEC, CATCHUP_BUDGET_USEC)
	if socket.get_available_packet_count() >= CATCHUP_PACKETS:
		budget = CATCHUP_BUDGET_USEC
	var deadline: int = Time.get_ticks_usec() + budget
	var draining_peer: Object = socket
	while socket.get_available_packet_count() > 0:
		var packet = socket.get_packet()
		if track_text_bytes:
			rx_text_bytes += packet.size()
		drained_packets += 1
		drained_bytes += packet.size()
		var text = packet.get_string_from_utf8()
		_handle_message(text)
		if not is_processing() or socket != draining_peer:
			return
		if state != WebSocketPeer.STATE_CLOSED and Time.get_ticks_usec() >= deadline:
			# Poll answers control frames. Later gameplay packets remain in
			# wire order for the next frame, after this handler has returned.
			socket.poll()
			break
	if traced:
		# Parsing, validation and every handler the messages reached.
		stutter_trace.record_poll(drain_started, Time.get_ticks_usec() - drain_started, drained_packets, drained_bytes)
	if state == WebSocketPeer.STATE_CLOSED:
		var reason: String = socket.get_close_reason()
		if reason == SEAT_PASSED:
			_pass_seat()
			return
		if _admission_error(reason):
			return
		# A successful idle recovery should never open the failure card.
		if _try_resume():
			return
		print("Disconnected from server")
		disconnect_from_server()
		if reason == "idle_timeout":
			server_error.emit(_close_message(reason))

## The releases page and the checksum file published beside the archives.
## Join does not request it.
static func release_check() -> String:
	return "Download a matching client from %s and check the archive against SHA256SUMS.txt." % RELEASES_URL

## The server sentence when it is one plain line. An older server that only
## says to update gains the releases page. A line break or a hidden mark
## uses the close text instead of the offered sentence.
func _version_refusal_text(message: Variant) -> String:
	var fallback: String = _close_message("unsupported_gameplay")
	var offered: String = _one_plain_line(message, 300)
	if offered.is_empty():
		return fallback
	if offered.contains("update your client") and not offered.contains(RELEASES_URL):
		return "%s %s" % [offered, release_check()]
	return offered

## Trimmed text when every scalar may sit on one status line, else "".
## `limit` counts Unicode scalars after trimming.
func _one_plain_line(message: Variant, limit: int) -> String:
	if not message is String:
		return ""
	var text: String = str(message).strip_edges()
	if text.is_empty() or text.length() > limit:
		return ""
	for index: int in text.length():
		if not LocalExceptionSettings.plain_scalar(text.unicode_at(index)):
			return ""
	return text

## A full Duel line. The server's sentence is shown only when it is one short
## plain line; anything else keeps the socket open and uses our own wording.
func _queue_full_line(message: Variant) -> String:
	var offered: String = _one_plain_line(message, 160)
	return offered if not offered.is_empty() else tr("NET_QUEUE_FULL")

## Localized text for a stable close/error code, or "" when the code is not
## one of ours. Shared by the hard-stop path below and the idle_timeout drop,
## which shows the same message without blocking a resume attempt.
func _close_message(code: String) -> String:
	match code:
		"run_seat_closed": return tr("RUN_SEAT_CLOSED")
		"party_full": return tr("MISSION_PARTY_FULL")
		"match_full": return tr("SABOTAGE_MATCH_FULL")
		"bot_fill_next_round": return tr("BOT_FILL_NEXT_ROUND")
		"bot_fill_cancelled": return tr("BOT_FILL_CANCELLED")
		"unsupported_geometry", "unsupported_gameplay":
			return "This server speaks a different version. " + release_check()
		"connection_limit": return "This server is not taking more connections."
		"spectator_limit": return "This server is not taking more spectators."
		"address_limit": return "Too many connections from this address."
		"join_rejected": return "This server refused the join."
		"resume_rejected": return "The previous pawn is gone."
		"server_shutdown": return "This server is shutting down."
		"idle_timeout": return tr("NET_IDLE_TIMEOUT")
		"rate_limited": return tr("NET_RATE_LIMITED")
		"malformed": return tr("NET_MALFORMED")
		"address_banned": return tr("NET_ADDRESS_BANNED")
		"address_not_allowed": return tr("NET_ADDRESS_NOT_ALLOWED")
		"venue_kick": return tr("NET_VENUE_KICK")
	return ""

## A hard stop: disconnects, shows the message, and never attempts to resume.
## idle_timeout is deliberately excluded here even though it has a message;
## a dropped-for-idleness pawn still gets its one automatic resume attempt,
## same as a plain drop. rate_limited, malformed, address_banned and
## address_not_allowed remove the pawn server-side, so an automatic resume
## would only be bounced; the client never makes that attempt.
## venue_kick is the same kind of stop: the desk already removed the pawn.
func _admission_error(code: String) -> bool:
	if code == "idle_timeout":
		return false
	if (code == "unsupported_gameplay" or code == "unsupported_geometry") and _version_told:
		return true
	if code == "unsupported_gameplay" or code == "unsupported_geometry":
		_version_told = true
	var message: String = _close_message(code)
	if message.is_empty():
		return false
	disconnect_from_server()
	server_error.emit(message)
	return true

func _handle_message(text: String):
	var json = JSON.new()
	var error = json.parse(text)
	if error != OK:
		disconnect_from_server()
		server_error.emit("The server sent an unreadable message. Connection closed.")
		return
	
	var data = json.data
	if not data is Dictionary:
		disconnect_from_server()
		server_error.emit("The server sent an invalid message. Connection closed.")
		return
	
	var msg_type = data.get("type", "")
	if msg_type == SnapshotDelta.TYPE:
		# Rebuild the whole world first; it then meets every snapshot check.
		var rebuilt: Dictionary = SnapshotDelta.apply(_world, data)
		if rebuilt.is_empty():
			disconnect_from_server()
			server_error.emit(SnapshotDelta.INVALID)
			return
		data = rebuilt
		msg_type = "snapshot"

	match msg_type:
		"queue_place":
			var place: Variant = data.get("place")
			var of: Variant = data.get("of")
			if role == "spectator" and (place is int or place is float) and (of is int or of is float) \
					and float(place) >= 0.0 and float(of) >= float(place) and float(of) <= 64.0:
				queue_place = int(place)
				queue_of = int(of)
		"seat_call":
			if role == "spectator" and valid_seat_token(data.get("seat")):
				seat_called.emit(str(data["seat"]))
		"welcome":
			var body_problem: String = PlayerBody.welcome_error(data, role)
			if not body_problem.is_empty():
				disconnect_from_server()
				server_error.emit(body_problem)
				return
			var tally: Variant = data.get("fun_metrics", false)
			var presentation: Variant = data.get("world_presentation", false)
			var token: Variant = data.get("resume", "")
			var resumed: bool = _resume_used
			var pawn: Variant = data.get("player_id")
			var valid_pawn: bool = pawn == null if role == "spectator" else (pawn is String and not pawn.is_empty() and pawn.length() <= 64)
			if not tally is bool or not presentation is bool or not token is String \
					or data.get("role") != role or not valid_pawn or token.length() > 256 \
					or (role == "spectator" and not token.is_empty()):
				disconnect_from_server()
				server_error.emit("The server sent an invalid welcome. Connection closed.")
				return
			# An open WebSocket alone does not confirm the previous pawn.
			if resumed and (token.is_empty() or player_id == null or pawn != player_id \
					or _resume_for_this_server().is_empty()):
				_admission_error("resume_rejected")
				return
			_movement_ack_previous.clear()
			_world.clear()
			accepted_body = PlayerBody.accepted(data, role)
			_resume_token = token
			_resume_audience = "" if token.is_empty() else audience_for(server_url)
			_resume_used = false
			equipment.clear()
			aim.clear()
			mission.clear()
			mission_geometry.clear()
			_m14_intact_geometry.clear()
			walker_geometry.clear()
			_mission_previous.clear()
			player_id = pawn
			fun_metrics = tally
			_awaiting_presentation_map = presents_world and presentation
			_fun_metrics_notice = tally
			duck_supported = data.get("duck") == true
			welcome_map = data["playlist"] if data.get("playlist") is String else ""
			print("Connected to server!")
			connected_to_server.emit()
			if resumed:
				session_resumed.emit()
		
		"map_info":
			var problem: String = MapGeometry.validation_error(data)
			if problem.is_empty():
				problem = MissionState.map_error(data)
			if problem.is_empty():
				problem = SabotageState.map_error(data)
			if problem.is_empty():
				var rules: Dictionary = MatchRules.parse(data.get("rules"))
				_requires_flags = rules.get("mode", "") == "ctf"
				_requires_conquest = rules.get("mode", "") == "conquest"
				if rules.get("mode", "") == "sabotage" and not data.get("sabotage") is Dictionary:
					problem = "sabotage map has no sites"
			if problem != "":
				disconnect_from_server()
				server_error.emit(problem)
				return
			var geometry: Dictionary = MissionState.geometry_for(data)
			remote_supported = data.get("m11") is Dictionary
			if geometry.get("id") == MissionState.M19_ID and mission_geometry.get("id") == MissionState.M19_ID and not M19MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.STILL_HERE_ID and mission_geometry.get("id") == MissionState.STILL_HERE_ID and not EpilogueMissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M20_ID and mission_geometry.get("id") == MissionState.M20_ID and not M20MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M18_ID and mission_geometry.get("id") == MissionState.M18_ID and not M18MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M17_ID and mission_geometry.get("id") == MissionState.M17_ID and not M17MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M16_ID and mission_geometry.get("id") == MissionState.M16_ID and not M16MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M15_ID and mission_geometry.get("id") == MissionState.M15_ID and not M15MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M14_ID and mission_geometry.get("id") == MissionState.M14_ID and not M14MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M14_ID and not geometry["m14"]["fallen"] and not _m14_intact_geometry.is_empty() and not M14MissionState.same_contract(_m14_intact_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M13_ID and mission_geometry.get("id") == MissionState.M13_ID and not M13MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M12_ID and mission_geometry.get("id") == MissionState.M12_ID and not M12MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M11_ID and mission_geometry.get("id") == MissionState.M11_ID and not M11MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M10_ID and mission_geometry.get("id") == MissionState.M10_ID and not M10MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M09_ID and mission_geometry.get("id") == MissionState.M09_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M09MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			# Only the archive's two stage flags may move; a retry returns them.
			if geometry.get("id") == MissionState.M08_ID and mission_geometry.get("id") == MissionState.M08_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M08MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M07_ID and mission_geometry.get("id") == MissionState.M07_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M07MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M06_ID and mission_geometry.get("id") == MissionState.M06_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M06MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M05_ID and mission_geometry.get("id") == MissionState.M05_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M05MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M04_ID and mission_geometry.get("id") == MissionState.M04_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M04MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M03_ID and mission_geometry.get("id") == MissionState.M03_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and not M03MissionState.same_contract(mission_geometry, geometry):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.get("id") == MissionState.M02_ID and mission_geometry.get("id") == MissionState.M02_ID \
				and geometry.get("map_id") == mission_geometry.get("map_id") \
				and geometry.get("side_ward") != mission_geometry.get("side_ward"):
				disconnect_from_server()
				server_error.emit(MissionState.INVALID)
				return
			if geometry.is_empty() or geometry.get("id") != mission_geometry.get("id") \
				or (geometry.get("id") in [MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID] and geometry.get("map_id") != mission_geometry.get("map_id")):
				_mission_previous.clear()
			mission.clear()
			if geometry.get("id") != MissionState.M14_ID:
				_m14_intact_geometry.clear()
			elif not geometry["m14"]["fallen"]:
				_m14_intact_geometry = geometry.duplicate(true)
			mission_geometry = geometry
			walker_geometry = data.duplicate(true) if data.get("walker") is Dictionary else {}
			_movement_ack_previous.clear()
			_world.clear()
			aim.clear()
			if _awaiting_presentation_map:
				presentation_map = int(data["map_id"])
				_awaiting_presentation_map = false
			elif presentation_map != int(data["map_id"]):
				presentation_map = -1
			map_info_received.emit(data)
			mission_received.emit({})
		"mission":
			_world.clear()
			var problem: String = MissionState.validation_error(data, mission_geometry, _mission_previous)
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			mission = data
			_mission_previous = data.duplicate(true)
			mission_received.emit(data["state"])
		"aim":
			var problem: String = AimState.validation_error(data, player_id, aim)
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			aim = data
			aim_received.emit(data)
		"loadout":
			var problem: String = EquipmentState.validation_error(data, player_id, equipment)
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			equipment = data
			remote_supported = remote_supported or data.has("remote_mines")
			loadout_received.emit(data)
		"record":
			var problem: String = PlayerRecord.validation_error(data, player_id, record)
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			record = data.duplicate(true)
			record_received.emit(record)
		"error":
			if data.get("code") is String:
				var code: String = str(data["code"])
				if code == SEAT_PASSED:
					_pass_seat()
					return
				if code == "queue_full":
					queue_refused.emit(_queue_full_line(data.get("message", "")))
					return
				if code == "unsupported_gameplay" or code == "unsupported_geometry":
					if not _version_told:
						_version_told = true
						disconnect_from_server()
						server_error.emit(_version_refusal_text(data.get("message", "")))
					return
				_admission_error(code)

		"snapshot":
			var problem: String = ActorState.validation_error(data)
			if problem.is_empty():
				problem = WalkerFacts.validation_error(data, walker_geometry)
				if data.get("walker") != null and walker_geometry.is_empty():
					problem = WalkerFacts.INVALID
			if problem.is_empty():
				problem = AssessorFacts.validation_error(data)
			if problem.is_empty():
				problem = WorksFacts.validation_error(data)
			if problem.is_empty():
				problem = SurveyorMarks.validation_error(data)
			if problem.is_empty():
				problem = GrenadeFacts.validation_error(data)
			if problem.is_empty():
				problem = RocketFacts.validation_error(data)
			if problem.is_empty():
				problem = CustodyFacts.validation_error(data)
			if problem.is_empty():
				problem = PlayerBody.snapshot_error(data)
			if problem.is_empty():
				problem = FlagState.snapshot_error(data)
			if problem.is_empty():
				problem = SabotageState.snapshot_error(data)
			if problem.is_empty():
				problem = VehicleState.validation_error(data)
			if problem.is_empty():
				problem = ConquestState.validation_error(data)
			if problem.is_empty() and _requires_flags and data.get("flags") == null:
				problem = "ctf snapshot has no flags"
			if problem.is_empty() and _requires_conquest and data.get("conquest") == null:
				problem = "conquest snapshot has no capture state"
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			# A private copy: presenters may keep or change what they receive.
			_world = data.duplicate(true)
			snapshot_received.emit(data)
		
		"ack":
			var problem: String = MovementAck.validation_error(data, _movement_ack_previous)
			if not problem.is_empty():
				disconnect_from_server()
				server_error.emit(problem)
				return
			_movement_ack_previous = data.duplicate(true) if MovementAck.has_replay_body(data) else {}
			ack_received.emit(data)
		
		"spectator_facts":
			# The server sends the booth to watchers only. A fighter's client
			# drops it anyway, and a malformed one changes nothing.
			if player_id != null:
				return
			var facts: Dictionary = SpectatorFacts.parse(data)
			if not facts.is_empty():
				spectator_facts_received.emit(facts)

		"event":
			event_received.emit(data)

## True once per Welcome from a host that keeps fun metrics, so the match
## feed says so before the first fight.
func take_fun_metrics_notice() -> bool:
	var due: bool = _fun_metrics_notice
	_fun_metrics_notice = false
	return due
