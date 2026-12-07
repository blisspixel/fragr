extends SceneTree

var _failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	set_meta("localexception_settings_path", "")
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_lazy_mission_controllers: " + message)

func _run() -> void:
	var game: Node = load("res://scenes/main.tscn").instantiate()
	var t0: int = Time.get_ticks_usec()
	root.add_child(game)
	var ready_us: int = Time.get_ticks_usec() - t0
	await process_frame

	# Arena boot must not eagerly allocate any campaign mission controller.
	for prop: String in [
		"m01_intake", "m02_ward", "m02_correction", "m03_dressing", "m03_yard",
		"m04_town", "m04_dressing", "m05_town", "m05_dressing", "m06_port",
		"m07_town", "m08_archive", "m09_berth", "m10_ship", "m11_tender",
		"m12_habitat", "m13_foundry", "m14_launch", "m15_stadium", "m16_avenue",
		"m17_office", "m18_transit", "m19_works", "m20_waterworks", "still_here",
		"latch_lines",
	]:
		_check(game.get(prop) == null, "arena boot eagerly created " + prop)

	# Empty mission id (arena map) keeps all campaign controllers unallocated.
	game._ensure_mission_controllers("")
	_check(game.get("m01_intake") == null and game.get("m19_works") == null, "arena MapInfo must not allocate campaign controllers")

	# Requesting a specific mission allocates only that mission's controllers.
	game._ensure_mission_controllers(MissionState.ID)
	_check(game.get("m01_intake") != null, "M01 must allocate m01_intake")
	_check(game.get("m02_ward") == null and game.get("m19_works") == null, "M01 must not allocate unrelated controllers")

	game._ensure_mission_controllers(MissionState.M02_ID)
	_check(game.get("m02_ward") != null and game.get("m02_correction") != null, "M02 must allocate ward and correction")
	_check(game.get("mission_hud").m02_ward == game.get("m02_ward"), "M02 must wire mission_hud.m02_ward")

	game._ensure_mission_controllers(MissionState.M12_ID)
	_check(game.get("m12_habitat") != null and game.get("latch_lines") != null, "M12 must allocate habitat and latch_lines")

	game._ensure_mission_controllers(MissionState.STILL_HERE_ID)
	_check(game.get("still_here") != null, "epilogue must allocate still_here")

	var retirement: ClientRetirement = ClientRetirement.for_tree(self)
	game.queue_free()
	await process_frame
	await retirement.drain()
	if _failures == 0:
		print("test_lazy_mission_controllers: PASS (main.tscn ready %d us)" % ready_us)
		quit(0)
	else:
		print("test_lazy_mission_controllers: FAIL (%d)" % _failures)
		quit(1)
