extends SceneTree

const TOUR = preload("res://scripts/qa_tour.gd")
var _failures: int = 0

class ReceiptPeer extends RefCounted:
	var receipts: Array[Dictionary] = []
	var state := WebSocketPeer.STATE_OPEN

	func get_ready_state() -> WebSocketPeer.State:
		return state

	func close() -> void:
		state = WebSocketPeer.STATE_CLOSED

	func send_text(text: String) -> Error:
		receipts.append(JSON.parse_string(text) as Dictionary)
		return OK

func _initialize() -> void:
	set_meta("fragr_automated", true)
	set_meta("localexception_settings_path", "user://loading-first-%d.cfg" % OS.get_process_id())
	set_meta("localexception_records_memory", true)
	MouseCapture.release()
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_loading_first: " + message)

func _run() -> void:
	var card: LoadingCard = LoadingCard.new()
	card.begin_loading()
	root.add_child(card)
	card._process(10.0)
	card.dismiss()
	var key: InputEventKey = InputEventKey.new()
	key.keycode = KEY_SPACE
	key.pressed = true
	card._unhandled_input(key)
	_check(card.visible and card.waiting_for_world and not card._bar.visible,
		"elapsed time and early keys cannot reveal a pending world or claim progress")
	card.finish_loading(true)
	_check(not card.waiting_for_world and card.visible and card._bar.visible,
		"real readiness starts the existing controls card")
	card._process(0.4)
	card._unhandled_input(key)
	_check(not card.visible, "ready controls card permits dismissal")
	await process_frame

	set_meta("localexception_boot", {"mode": "spectate", "host": "127.0.0.1:1"})
	var scene: Node = load("res://scenes/main.tscn").instantiate()
	root.add_child(scene)
	# Stop polling the deliberately unreachable connection. Geometry and
	# snapshot ordering below are delivered at the real presenter boundaries.
	scene.net_client.set_process(false)
	var original_peer: Object = scene.net_client.socket
	scene._connect_after_shell_draw("spectator", "Cancelled", scene._world_load_generation)
	scene._begin_world_load()
	await process_frame
	await process_frame
	_check(scene.net_client.socket == original_peer and not scene.net_client.is_processing(), "cancelling a delayed first connection leaves the old socket untouched")
	var receipt_peer := ReceiptPeer.new()
	scene.net_client.socket = receipt_peer
	scene.net_client.presentation_map = 1
	card = scene.get_node_or_null("LoadingCard") as LoadingCard
	_check(card != null and card.visible and card.waiting_for_world and scene.controls_blocked(),
		"the main scene already covers its default arena before the first frame")
	var info: Dictionary = {"map_id": 1, "map_name": "Arena Duel", "half_extent": 20.0,
		"geometry_version": 2, "solids": [
			{"min_x": -3.0, "max_x": 3.0, "min_z": -3.0, "max_z": 3.0, "bottom": 0.0, "top": 2.0}]}
	scene._on_map_info(info)
	await process_frame
	_check(card.visible and card.waiting_for_world,
		"geometry alone does not expose a world without its matching snapshot")
	scene._queue_world_reveal({"map_id": 2})
	await process_frame
	_check(card.visible and card.waiting_for_world, "another map's snapshot cannot release the curtain")
	scene._queue_world_reveal({"map_id": 1})
	scene.net_client._handle_message(JSON.stringify({"type": "error", "code": "match_full", "message": "ignored remote text"}))
	await process_frame
	await process_frame
	_check(card.visible and card.failed and card._return.visible and card._hint.text == tr("SABOTAGE_MATCH_FULL"),
		"an error cancels queued reveal and offers return without exposing the world")
	_check(receipt_peer.receipts.is_empty(), "an aborted generation never acknowledges its world")
	scene._begin_world_load()
	receipt_peer = ReceiptPeer.new()
	scene.net_client.socket = receipt_peer
	scene.net_client.presentation_map = 1
	scene._queue_world_reveal({"map_id": 1})
	await process_frame
	_check(card.visible and card.waiting_for_world, "a new loading generation also requires geometry")
	scene._on_map_info(info)
	scene._queue_world_reveal({"map_id": 1})
	_check(receipt_peer.receipts.is_empty(), "the matching snapshot still waits for the first frame")
	for index: int in range(4):
		await process_frame
	_check(scene.get_node_or_null("LoadingCard") == null,
		"spectator world becomes visible after matching readiness and a completed frame")
	_check(receipt_peer.receipts.size() == 1 and receipt_peer.receipts[0].get("type") == "world_presented" and int(receipt_peer.receipts[0].get("map_id", -1)) == 1, "the matching draw acknowledges exactly its map")
	scene.net_client.socket = original_peer
	_check(scene.place_armed and scene.throw_armed,
		"released devices accept a fresh press immediately after reveal")
	Input.action_press("throw_grenade")
	scene._on_loading_dismissed()
	_check(not scene.throw_armed and scene.place_armed,
		"a device held through dismissal still requires release")
	Input.action_release("throw_grenade")
	scene.show_loading_card(true)
	card = scene.get_node("LoadingCard") as LoadingCard
	card.finish_loading(false)
	_check(not scene.controls_blocked() and scene.place_armed and scene.throw_armed,
		"dismissal cannot block and disarm the next action while deferred deletion is pending")
	_check(Input.mouse_mode == Input.MOUSE_MODE_VISIBLE, "automation never captures the pointer")
	await process_frame
	scene.show_loading_card(true)
	scene.net_client.disconnect_from_server()
	card = scene.get_node("LoadingCard") as LoadingCard
	_check(card.failed and scene.controls_blocked(), "disconnect keeps an unfinished world covered")
	await scene.change_role(true)
	scene.net_client.set_process(false)
	_check(not card.failed and card.waiting_for_world and scene.controls_blocked(),
		"a fresh human join resets a failed loading card while retaining the world gate")
	scene._queue_world_reveal({"map_id": 1})
	await process_frame
	_check(card.waiting_for_world, "reconnect cannot reveal a stale snapshot before new geometry")
	scene._on_map_info(info)
	scene._queue_world_reveal({"map_id": 1})
	for index: int in range(4):
		await process_frame
	_check(not card.waiting_for_world and not card.failed and card.visible,
		"fresh matching geometry and snapshot reach the ordinary human controls card")
	card._process(LoadingCard.HOLD_SECONDS)
	_check(not scene.controls_blocked(), "the ordinary controls-card timeout releases recovered input")
	var retiring: Array[WeakRef] = []
	for node: Node in scene.find_children("*", "AudioStreamPlayer", true, false):
		var voice: AudioStreamPlayer = node as AudioStreamPlayer
		if voice.has_stream_playback():
			retiring.append(weakref(voice.get_stream_playback()))
	_check(not retiring.is_empty(), "the actual radio playback is observed before scene retirement")
	scene.queue_free()
	await process_frame
	# Use the existing tour's actual mixer-retirement boundary. Process frames
	# and a guessed delay do not establish that an MP3 decoder has released.
	var deadline: int = Time.get_ticks_msec() + 2000
	while not retiring.is_empty() and Time.get_ticks_msec() < deadline:
		for index: int in range(retiring.size() - 1, -1, -1):
			if TOUR.audio_reference_retired(retiring[index]):
				retiring.remove_at(index)
		if not retiring.is_empty():
			await create_timer(0.01).timeout
	_check(retiring.is_empty(), "all actual radio playbacks retire within the existing two-second bound")
	remove_meta("localexception_boot")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(str(get_meta("localexception_settings_path"))))
	if _failures == 0:
		print("test_loading_first: PASS first frame, real readiness, stale snapshots, errors and spectator reveal")
	quit(0 if _failures == 0 else 1)
