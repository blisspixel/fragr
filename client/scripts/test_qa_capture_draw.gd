extends "res://scripts/qa_tour.gd"

class ProbeSocket extends RefCounted:
	var polls: int = 0

	func poll() -> void:
		polls += 1

class ProbeClient extends Node:
	var socket: ProbeSocket = ProbeSocket.new()
	var dispatched: int = 0

	func _process(_delta: float) -> void:
		dispatched += 1

class ProbeManager extends Node:
	var net_client: ProbeClient = ProbeClient.new()

func _run() -> void:
	if not _arena_contract():
		push_error("test_qa_capture_draw: arena accepted the wrong map, tick, role or camera")
		quit(1)
		return
	# Headless validation must never synthesize renderer work. The minimized
	# image and paused HUD controls require the separate rendered evidence.
	if DisplayServer.get_name() != "headless":
		push_error("test_qa_capture_draw: run with --headless")
		quit(1)
		return
	for _index: int in 8:
		super._process(0.5)
		await process_frame
	if _capture_forced_draws != 0:
		push_error("test_qa_capture_draw: headless capture requested a draw")
		quit(1)
		return
	if not await _settling_view() or not await _frozen_transport() or not await _saved_pixels():
		quit(1)
		return
	print("test_qa_capture_draw: PASS headless draw, frozen transport and exported pixels")
	quit(0)

func _settling_view() -> bool:
	var camera := Node3D.new()
	camera.rotation.x = 0.03
	await _wait_static_pitch(camera, 0.0, Time.get_ticks_msec())
	var unchanged: bool = is_equal_approx(camera.rotation.x, 0.03)
	camera.set_deferred("rotation", Vector3(0.0005, 0.0, 0.0))
	await _wait_static_pitch(camera, 0.0, Time.get_ticks_msec() + 600)
	var settled: bool = is_equal_approx(camera.rotation.x, 0.0005)
	camera.free()
	if not unchanged or not settled:
		push_error("test_qa_capture_draw: observe recoil settling without forcing the camera")
	return unchanged and settled

func _frozen_transport() -> bool:
	var manager: ProbeManager = ProbeManager.new()
	manager.name = "GameManager"
	manager.add_child(manager.net_client)
	root.add_child(manager)
	paused = true
	for _frame: int in 3:
		await process_frame
	var frozen: bool = manager.net_client.socket.polls > 0 and manager.net_client.dispatched == 0
	paused = false
	await process_frame
	await process_frame
	var resumed: bool = manager.net_client.dispatched > 0
	manager.free()
	if not frozen or not resumed:
		push_error("test_qa_capture_draw: the frozen comparison must poll transport and resume gameplay afterwards")
	return frozen and resumed

func _saved_pixels() -> bool:
	var world: Image = Image.create(12, 8, false, Image.FORMAT_RGBA8)
	world.fill(Color.SLATE_BLUE)
	var hud: Image = world.duplicate()
	hud.set_pixel(2, 3, Color.WHITE)
	var base: String = "user://qa_capture_%d_" % OS.get_process_id()
	_capture_images[base + "world.png"] = world
	_capture_images[base + "hud.png"] = hud
	if not await _flush_capture_images():
		return false
	var expected: Array[Image] = [world, hud]
	var paths: Array[String] = [base + "world.png", base + "hud.png"]
	var preserved: bool = true
	for i: int in paths.size():
		var saved: Image = Image.load_from_file(paths[i])
		if saved == null or saved.get_size() != expected[i].get_size() or saved.get_data() != expected[i].get_data():
			preserved = false
		DirAccess.remove_absolute(ProjectSettings.globalize_path(paths[i]))
	if not preserved:
		push_error("test_qa_capture_draw: the writer changed the HUD or world pixels")
	return preserved


func _arena_contract() -> bool:
	var frame: Dictionary = {"map_id": 8.0, "map_name": "Low Water", "welcome_map": "Low Water", "tick": 67.0, "round_state": "Active",
		"human": true, "self_alive": true, "fighters": 3, "eye_view": true, "camera_pitch": 0.0, "following": "subject"}
	if not _arena_frame(frame, "play", "8", 66) or _arena_frame(frame, "watch", "8", 66) \
			or _arena_frame(frame, "play", "1", 66) or _arena_frame(frame, "play", "8", 67):
		return false
	for change: Dictionary in [{"welcome_map": "Central Parking"}, {"round_state": "Warmup"}, {"human": false}, {"self_alive": false},
			{"fighters": 1}, {"eye_view": false}, {"camera_pitch": 1.27}, {"camera_pitch": -1.27}, {"following": ""}]:
		if _arena_frame(frame.merged(change, true), "play", "8", 66):
			return false
	frame["human"] = false
	frame["self_alive"] = false
	if not _arena_frame(frame, "watch", "8", 66) or _arena_frame(frame, "other", "8", 66) \
			or _arena_frame(frame, "overview", "8", 66):
		return false
	frame["eye_view"] = false
	frame["camera_pitch"] = -0.63
	return _arena_frame(frame, "overview", "8", 66)
