extends SceneTree

## A scene switch detaches the match immediately, during input dispatch.
## Use the real viewport and boot scene so both accepted keys exercise that boundary.
var _failures: int = 0

func _initialize() -> void:
	set_meta("localexception_settings_path", "")
	set_meta("localexception_records_path", "")
	_run.call_deferred()

func _check(value: bool, message: String) -> void:
	if not value:
		_failures += 1
		push_error("test_match_input_handoff: " + message)

func _press(action: StringName) -> void:
	var event: InputEventAction = InputEventAction.new()
	event.action = action
	event.pressed = true
	root.push_input(event)

func _run() -> void:
	var retirement: ClientRetirement = ClientRetirement.for_tree(self)
	var listener: TCPServer = TCPServer.new()
	if listener.listen(0, "127.0.0.1") != OK:
		push_error("test_match_input_handoff: loopback listener failed")
		quit(1)
		return
	var address: String = "ws://127.0.0.1:%d" % listener.get_local_port()
	OS.set_environment("LOCALEXCEPTION_RUN_DIR", ProjectSettings.globalize_path("user://test-handoff-%d" % OS.get_process_id()))
	set_meta("localexception_boot", BenchmarkRun.boot_for(address, false, true))
	change_scene_to_file("res://scenes/main.tscn")
	await scene_changed
	retirement.track_audio(current_scene)
	_press(&"ui_cancel")
	_check(current_scene == null and root.is_input_handled(), "benchmark Back consumes the event before detaching the match")
	if current_scene == null:
		await scene_changed
		_check(current_scene.get("_page") == "benchmark" and current_scene.get("_benchmark_notice") == current_scene.TUNE_CANCELLED, "cancelled tune returns to the benchmark page")

	set_meta("localexception_boot", {"mode": "spectate", "host": address})
	change_scene_to_file("res://scenes/main.tscn")
	await scene_changed
	var match_scene: Node = current_scene
	var owned: LocalMatch = LocalMatch.for_tree(self)
	owned._run_mode = "resume"
	match_scene.local_match = owned
	match_scene.is_human_player = true
	match_scene.net_client.mission = {"state": {"phase": "departed", "run": {"status": "complete"}}}
	_press(&"ui_accept")
	_check(current_scene == match_scene and not root.is_input_handled(), "Accept passes through before the onward prompt is armed")
	match_scene._onward_armed = true
	retirement.track_audio(match_scene)
	_press(&"ui_accept")
	_check(current_scene == null and root.is_input_handled(), "onward consumes Accept before detaching the match")
	if current_scene == null:
		await scene_changed
		_check(current_scene.get("_page") == "single" and not has_meta(LocalMatch.ONWARD_META), "the boot menu receives the durable onward request")
	listener.stop()
	if current_scene != null:
		current_scene.queue_free()
	await process_frame
	await process_frame
	_check(await retirement.drain(), "match audio retires before the harness exits")
	if _failures == 0:
		print("test_match_input_handoff: PASS")
	quit(0 if _failures == 0 else 1)
