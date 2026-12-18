extends SceneTree

## Snapshot deltas rebuild exactly the world the server encoded
## (`client/golden/snapshot_delta_vectors.json`, written by the server's
## `protocol::delta` tests), and every malformed delta is refused.
const NET = preload("res://scripts/net_client.gd")
var _failures: int = 0

class BufferedPeer extends RefCounted:
	var packets: Array[PackedByteArray] = []
	var state: WebSocketPeer.State = WebSocketPeer.STATE_OPEN
	var polls: int = 0
	var sent: Array[Dictionary] = []

	func poll() -> void:
		polls += 1

	func get_available_packet_count() -> int:
		return packets.size()

	func get_packet() -> PackedByteArray:
		return packets.pop_front()

	func get_ready_state() -> WebSocketPeer.State:
		return state

	func get_close_reason() -> String:
		return ""

	func send_text(text: String) -> Error:
		sent.append(JSON.parse_string(text) as Dictionary)
		return OK

func _initialize() -> void:
	call_deferred("_run")

func _check(ok: bool, reason: String) -> void:
	if not ok:
		_failures += 1
		push_error("test_snapshot_delta: " + reason)

func _golden() -> Array:
	var file: FileAccess = FileAccess.open("res://golden/snapshot_delta_vectors.json", FileAccess.READ)
	if file == null:
		return []
	var parsed: Variant = JSON.parse_string(file.get_as_text())
	if not parsed is Dictionary or not (parsed as Dictionary).get("cases") is Array:
		return []
	return parsed["cases"]

func _run() -> void:
	var cases: Array = _golden()
	_check(cases.size() >= 4, "golden vectors load")
	for index: int in cases.size():
		var case: Dictionary = cases[index]
		var base: Dictionary = case["base"]
		var before: Dictionary = base.duplicate(true)
		var rebuilt: Dictionary = SnapshotDelta.apply(base, case["delta"])
		_check(rebuilt == case["world"], "case %d rebuilds the server's world" % index)
		_check(base == before, "case %d leaves the held world unchanged" % index)
		if index > 1:
			_check(ActorState.validation_error(rebuilt).is_empty(), "case %d rebuilds a valid fought world" % index)
	_refusals(cases[0]["base"] if not cases.is_empty() else {})
	_net_client()
	_first_world_receipt()
	if cases.size() > 2:
		_slow_drain(cases[2])
	if _failures == 0:
		print("test_snapshot_delta: PASS")
	quit(1 if _failures > 0 else 0)

func _refusals(base: Dictionary) -> void:
	var good: Dictionary = {"type": "snapshot_delta", "base": 7, "tick": 8, "players": []}
	_check(not SnapshotDelta.apply(base, good).is_empty(), "a minimal delta applies")
	# Carried entries by base position: swapped, one written out.
	var swapped: Dictionary = SnapshotDelta.apply(base, {"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"at": 1}, {"at": 0.0, "x": 3.0}]})
	var rows: Variant = swapped.get("players")
	_check(rows is Array and (rows as Array).size() == 2 and rows[0]["id"] == "b" and rows[1]["id"] == "a" \
			and rows[1]["x"] == 3.0 and not (rows[1] as Dictionary).has("at"), "carried entries follow their base position")
	var bad: Array[Dictionary] = [
		{"type": "snapshot", "base": 7, "tick": 8, "players": []},
		{"type": "snapshot_delta", "base": 6, "tick": 8, "players": []},
		{"type": "snapshot_delta", "base": 7, "tick": 7, "players": []},
		{"type": "snapshot_delta", "base": 7, "tick": -1, "players": []},
		{"type": "snapshot_delta", "base": 7, "tick": 8.5, "players": []},
		{"type": "snapshot_delta", "base": 7, "tick": 8},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "extra": 1},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "set": []},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "set": {"tick": 9}},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "set": {"players": []}},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "unset": "mvp"},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "unset": [1]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [], "unset": ["type"]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [3]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"id": 5}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"id": "z"}, {"id": "z"}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"id": "z", "at": 0}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"id": "a", "unset": ["id"]}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"unset": ["id"]}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"unset": "ping"}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"at": 2}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"at": -1}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"at": 0.5}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{"at": "0"}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{}, {}, {}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{}, {"at": 0}]},
		{"type": "snapshot_delta", "base": 7, "tick": 8, "players": [{}, {"id": "a"}]},
	]
	for index: int in bad.size():
		_check(SnapshotDelta.apply(base, bad[index]).is_empty(), "bad delta %d is refused" % index)
	var crowd: Array = []
	for index: int in ActorState.MAX_PLAYERS + 1:
		crowd.append({"id": "p%d" % index})
	_check(SnapshotDelta.apply(base, {"type": "snapshot_delta", "base": 7, "tick": 8, "players": crowd}).is_empty(), "an oversized roster is refused")
	_check(SnapshotDelta.apply({}, good).is_empty(), "no held world refuses a delta")

## The connection boundary: a delta needs a held world, and a held world
## rebuilds into an ordinary snapshot signal.
func _net_client() -> void:
	var client: Node = NET.new()
	root.add_child(client)
	var errors: Array[String] = []
	var worlds: Array[Dictionary] = []
	client.server_error.connect(func(message: String) -> void: errors.append(message))
	client.snapshot_received.connect(func(data: Variant) -> void: worlds.append(data))
	var cases: Array = _golden()
	var fought: Dictionary = cases[2] if cases.size() > 2 else {}
	client._handle_message(JSON.stringify(fought.get("delta", {}), "", true, true))
	_check(errors.size() == 1 and errors[0] == SnapshotDelta.INVALID, "a delta before any world closes the connection")
	_check(worlds.is_empty(), "a refused delta presents nothing")
	errors.clear()
	client._handle_message(JSON.stringify(fought.get("base", {}), "", true, true))
	client._handle_message(JSON.stringify(fought.get("delta", {}), "", true, true))
	_check(errors.is_empty(), "a held world takes its delta: %s" % [errors])
	_check(worlds.size() == 2 and worlds[1] == fought.get("world"), "the rebuilt world is presented whole")
	# A map starts a new world: the held one is forgotten.
	client._handle_message(JSON.stringify(fought.get("base", {}), "", true, true))
	var map: FileAccess = FileAccess.open("res://golden/larak_lot_map_info.json", FileAccess.READ)
	_check(map != null, "the Central Parking map golden loads")
	if map != null:
		client._handle_message(map.get_as_text())
	_check(errors.is_empty(), "the map is accepted: %s" % [errors])
	client._handle_message(JSON.stringify(fought.get("delta", {}), "", true, true))
	_check(errors.size() == 1 and errors[0] == SnapshotDelta.INVALID, "no delta reaches across a new map")
	client.queue_free()

func _first_world_receipt() -> void:
	var client: Node = NET.new()
	var peer := BufferedPeer.new()
	root.add_child(client)
	client.set_process(false)
	client.socket = peer
	client.role = "spectator"
	var map := FileAccess.get_file_as_string("res://golden/larak_lot_map_info.json")
	var map_id: int = int((JSON.parse_string(map) as Dictionary)["map_id"])
	client.send_hello()
	_check(not peer.sent.back().has("world_presentation"), "a consumer without a draw hook stays on ordinary liveness")
	client.presents_world = true
	client.send_hello()
	_check(peer.sent.back().get("world_presentation") == true, "a viewer negotiates the receipt on Hello")
	client._handle_message('{"type":"welcome","role":"spectator","player_id":null}')
	client._handle_message(map)
	client.world_presented(map_id)
	_check(peer.sent.size() == 2, "an older server receives no new message")
	client.send_hello()
	client._handle_message('{"type":"welcome","role":"spectator","player_id":null,"world_presentation":true}')
	client.world_presented(map_id)
	client._handle_message(map)
	client.world_presented(map_id + 1)
	_check(peer.sent.size() == 3, "no early receipt or receipt for another map")
	client.world_presented(map_id)
	client.world_presented(map_id)
	client._handle_message(map)
	client.world_presented(map_id)
	_check(peer.sent.size() == 4 and peer.sent.back().get("type") == "world_presented" and int(peer.sent.back().get("map_id", -1)) == map_id, "exactly one receipt despite duplicate calls and map resends")
	client.free()

## A slow map and first world fill two separate frames. The event and delta
## behind them still arrive in order, including when the next poll sees close.
func _slow_drain(fought: Dictionary) -> void:
	var client: Node = NET.new()
	root.add_child(client)
	var peer: BufferedPeer = BufferedPeer.new()
	var map_text: String = FileAccess.get_file_as_string("res://golden/larak_lot_map_info.json")
	var queue_refusal: Dictionary = {"type": "error", "code": "queue_full", "message": "Full"}
	peer.packets = [
		map_text.to_utf8_buffer(),
		JSON.stringify(fought["base"], "", true, true).to_utf8_buffer(),
		JSON.stringify(queue_refusal).to_utf8_buffer(),
		JSON.stringify(fought["delta"], "", true, true).to_utf8_buffer(),
		JSON.stringify(queue_refusal).to_utf8_buffer(),
	]
	client.socket = peer
	client.connection_state = WebSocketPeer.STATE_OPEN
	client.set_process(true)
	var order: Array[String] = []
	client.map_info_received.connect(func(_info: Dictionary) -> void:
		order.append("map")
		OS.delay_usec(NET.DRAIN_BUDGET_USEC + 1000))
	client.snapshot_received.connect(func(data: Dictionary) -> void:
		order.append(str(int(data["tick"])))
		OS.delay_usec(NET.DRAIN_BUDGET_USEC + 1000))
	client.queue_refused.connect(func(_message: String) -> void: order.append("queue"))
	client.disconnected_from_server.connect(func() -> void: order.append("closed"))
	client._process(0.0)
	_check(order == ["map"] and peer.polls == 2, "a long map handler services transport and yields before the world")
	client._process(0.0)
	var base_tick: String = str(int(fought["base"]["tick"]))
	var next_tick: String = str(int(fought["world"]["tick"]))
	_check(order == ["map", base_tick] and peer.polls == 4, "a second slow frame keeps the event and delta queued")
	peer.state = WebSocketPeer.STATE_CLOSED
	client.last_send_ok = true
	client.send_action({"forward": true})
	_check(not client.last_send_ok, "an action between socket closure and the final drain is refused")
	client._process(0.0)
	_check(order == ["map", base_tick, "queue", next_tick, "queue", "closed"] and peer.packets.is_empty(), "a closed peer drains through a slow dependent world to the last event")
	client.free()
