extends SceneTree

const TOUR = preload("res://scripts/qa_tour.gd")

class Fighter extends Node3D:
	var player_id: String = ""
	var hp: int = 100
	var target_yaw: float = 0.0
	var target_pitch: float = 0.0
	var local_fp: bool = false
	func set_local_fp(enabled: bool) -> void:
		local_fp = enabled

class AuthoritativeFighter extends Fighter:
	var target_position: Vector3 = Vector3.ZERO
	var prediction_active: bool = false
	var ducking: bool = false

class BufferedFighter extends Fighter:
	var presentation_yaw: float = 0.0
	var presentation_pitch: float = 0.0

class InputBlocker extends Node3D:
	func controls_blocked() -> bool:
		return true

var _failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_spectator_camera: " + message)

func _check_watch_opening() -> void:
	var cam: Node3D = load("res://scripts/spectator_cam.gd").new()
	root.add_child(cam)
	cam.set_process(false)
	var roster: Array[BufferedFighter] = []
	for index: int in range(6):
		var actor: BufferedFighter = BufferedFighter.new()
		actor.player_id = str(index)
		actor.position = Vector3(19.0, 1.5, index * 2.0)
		actor.target_yaw = PI
		root.add_child(actor)
		roster.append(actor)
	roster[5].presentation_yaw = PI
	roster[2].presentation_yaw = PI
	roster[2].hp = 0
	cam.set_available_targets(roster)
	cam.director_check_view(20.0, 0)
	_check(cam.get_followed_target() == roster[0], "a fallen fighter cannot provide a clear view among the first four alternatives")
	cam.director_check_view(20.0, 250)
	_check(cam.get_followed_target() == roster[5], "a later group clears the perimeter using buffered facing")
	_check(cam.director_cut("0", cam.Cue.ROCKET, 4.0, "rocket"), "a real fight interrupts a clear-view cut")
	cam.director_check_view(20.0, 500)
	_check(cam.get_followed_target() == roster[0], "a held rocket cue outranks the wall check")
	cam._director_hold = 0.0
	roster[0].position = Vector3(0, 1.5, 0)
	cam.director_check_view(20.0, 5000)
	cam.assist_solids = [{"min_x": 1, "max_x": 2, "min_z": -1, "max_z": 1, "bottom": 0, "top": 3}]
	cam.director_check_view(20.0, 5250)
	cam.director_check_view(20.0, 6250)
	_check(cam.get_followed_target() == roster[0], "brief cover does not cut away")
	cam.set_available_targets([roster[0], roster[5]])
	cam.director_check_view(20.0, 6500)
	_check(cam.get_followed_target() == roster[5], "sustained cover yields a clear view")
	cam.follow_target_index = 0
	cam.director_rest()
	cam.director_check_view(20.0, 7000)
	_check(cam.get_followed_target() == roster[0], "manual choice survives a blocked view")
	cam._director_rest = 0.0
	for lock: String in ["seat_locked", "death_view", "fp_mode", "tip_pose_lock"]:
		cam.set(lock, true)
		cam.director_check_view(20.0, 25000)
		_check(cam.follow_target_index == 0, lock + " prevents wall cuts")
		cam.set(lock, false)
	cam.spectator_first_person = false
	cam.director_check_view(20.0, 26000)
	_check(cam.follow_target_index == 0, "chase framing is independent of fighter facing")
	cam.free()
	for actor: BufferedFighter in roster:
		actor.free()

func _run() -> void:
	_check_watch_opening()
	var body_feet: Vector3 = Vector3(8, 0, 0)
	var open_body: Vector3 = TOUR.body_camera_position(body_feet, [])
	_check(open_body.is_equal_approx(Vector3(5, 1.3, 0)), "body capture prefers the arena centre when clear")
	var far_body: Vector3 = TOUR.body_camera_position(body_feet, [], 15.0)
	_check(far_body.is_equal_approx(Vector3(-7, 1.3, 0)), "a readability still stands at the asked distance: " + str(far_body))
	var body_wall: Array = [{"min_x": 6, "max_x": 7, "min_z": -2, "max_z": 2, "bottom": 0, "top": 3}]
	var clear_body: Vector3 = TOUR.body_camera_position(body_feet, body_wall)
	_check(clear_body.is_finite() and not clear_body.is_equal_approx(open_body)
		and AimAssist.line_of_sight(clear_body, body_feet + Vector3(0, 0.12, 0), body_wall)
		and AimAssist.line_of_sight(clear_body, body_feet + Vector3(0, 1.85, 0), body_wall),
		"body capture moves around a wall and keeps feet and head visible")
	var hugged: Array = [{"min_x": 4.2, "max_x": 4.6, "min_z": -0.5, "max_z": 0.5, "bottom": 0, "top": 3}]
	var spaced: Vector3 = TOUR.body_camera_position(body_feet, hugged)
	_check(spaced.is_finite() and not spaced.is_equal_approx(open_body)
		and TOUR._clear_of_solids(spaced, hugged, TOUR.BODY_CAMERA_CLEARANCE),
		"body capture never stands against a crate that would fill the frame: " + str(spaced))
	_check(not TOUR.body_camera_position(body_feet, [{"min_x": 0, "max_x": 12, "min_z": -5,
		"max_z": 5, "bottom": 0, "top": 3}]).is_finite(), "an enclosed body cannot produce a passing still")
	var camera: Node3D = load("res://scripts/spectator_cam.gd").new()
	var first: Fighter = Fighter.new()
	var second: Fighter = Fighter.new()
	first.player_id = "first"
	second.player_id = "second"
	root.add_child(first)
	root.add_child(second)
	root.add_child(camera)
	camera.set_process(false)
	_check(camera.follow_mode and camera.spectator_first_person, "new spectators default to followed eyes")
	first.position = Vector3(4, 1.5, 7)
	second.position = Vector3(-3, 1.5, -9)
	for i in range(16):
		first.target_yaw = TAU * float(i) / 16.0
		first.target_pitch = -0.7 + float(i) / 15.0 * 1.4
		camera.set_fp_mode(false)
		camera.set_fp_mode(true, first)
		_check((-camera.transform.basis.z).distance_to(ServerYaw.aim_direction(first.target_yaw, first.target_pitch)) < 0.00001, "join facing must match server yaw and pitch")
		camera.fp_yaw = 2.1
		camera.fp_pitch = 0.3
		camera.set_fp_mode(true, first)
		_check(is_equal_approx(camera.fp_yaw, 2.1) and is_equal_approx(camera.fp_pitch, 0.3), "snapshot refresh must preserve local aim")
	camera.set_fp_mode(false)
	var buffered: BufferedFighter = BufferedFighter.new()
	root.add_child(buffered)
	buffered.player_id = "buffered"
	buffered.position = Vector3(5.0, 1.5, 6.0)
	buffered.target_yaw = 2.4
	buffered.target_pitch = 0.6
	buffered.presentation_yaw = 1.2
	buffered.presentation_pitch = -0.2
	camera.set_available_targets([buffered])
	camera._follow_target()
	_check((-camera.transform.basis.z).distance_to(ServerYaw.aim_direction(1.2, -0.2)) < 0.00001,
		"spectator eyes use buffered aim at the same time as rendered position")
	camera.set_fp_mode(true, buffered)
	_check(is_equal_approx(camera.fp_yaw, 2.4) and is_equal_approx(camera.fp_pitch, 0.6),
		"local joining still adopts latest authoritative aim instead of buffered spectator aim")
	camera.set_fp_mode(false)
	camera.set_available_targets([first, second])
	camera._follow_target()
	_check(camera.is_observing_first_person(), "spectator starts at eye level")
	_check(first.local_fp and not second.local_fp, "hide only the watched body")
	_check(is_equal_approx(camera.position.y, 1.6), "spectator eye height is 1.6 metres")
	_check((-camera.transform.basis.z).distance_to(ServerYaw.aim_direction(first.target_yaw, first.target_pitch)) < 0.00001, "spectator facing uses server yaw and pitch")
	_check(camera.position.distance_to(first.position + Vector3(0.0, 0.1, 0.0)) < 0.00001, "camera origin matches the server eye without a forward offset")
	var local: AuthoritativeFighter = AuthoritativeFighter.new()
	root.add_child(local)
	local.position = Vector3(-2.0, 1.5, 0.0)
	local.target_position = Vector3(4.0, 1.5, 0.0)
	camera.set_fp_mode(false)
	camera.set_fp_mode(true, local)
	camera.assist_solids = [{"min_x":-0.5, "max_x":0.5, "min_z":-1.0, "max_z":1.0, "bottom":0.0, "top":3.0}]
	camera._process(0.016)
	_check(camera.global_position.distance_to(local.target_position + Vector3(0.0, 0.1, 0.0)) < 0.00001,
		"local first-person eye snaps to the server body instead of smoothing through stair cover")
	camera.assist_solids = []
	camera.global_position = local.position + Vector3(0.0, 0.1, 0.0)
	camera._process(0.016)
	_check(camera.global_position.x > local.position.x and camera.global_position.x < local.target_position.x,
		"local first-person motion remains smoothed in open space")
	local.prediction_active = true
	local.position = Vector3(1.0, 1.5, 2.0)
	local.target_position = Vector3(4.0, 1.5, 0.0)
	camera.assist_solids = []
	camera.global_position = Vector3.ZERO
	camera._process(0.016)
	_check(camera.global_position.distance_to(local.position + Vector3(0.0, 0.1, 0.0)) < 0.00001,
		"predicted first person follows the rendered body between snapshots")
	local.ducking = true
	camera._process(0.016)
	_check(camera.global_position.distance_to(local.position + Vector3(0.0, 0.1 - 0.45, 0.0)) < 0.00001,
		"a duck lowers the eye by 0.45 metres")
	local.ducking = false
	local.prediction_active = false
	camera.set_fp_mode(false)
	camera.set("tip_pose_lock", true)
	camera.set("tip_has_locked_transform", true)
	camera.set_fp_mode(true, local)
	_check(not bool(camera.get("fp_mode")), "a detached spectator pose blocks human first-person mode")
	TOUR.release_camera_pose_lock(camera)
	camera.set_fp_mode(true, local)
	_check(bool(camera.get("fp_mode")) and camera.get("fp_target") == local,
		"tour clears the detached pose before restoring human first-person control")
	camera.set_fp_mode(false)
	local.queue_free()
	camera.set_available_targets([second, first])
	_check(camera.get_followed_target() == first, "roster order must not change the watched fighter")
	camera.cycle_next_target()
	camera._follow_target()
	_check(not first.local_fp and second.local_fp, "cycling restores the previous fighter")
	camera.toggle_follow_mode()
	camera._follow_target()
	_check(camera.follow_mode and not camera.is_observing_first_person() and not second.local_fp, "chase view restores the body")
	camera.toggle_follow_mode()
	_check(not camera.follow_mode and camera.get_followed_target() == null, "free camera has no watched fighter")
	camera.toggle_follow_mode()
	camera._follow_target()
	_check(camera.is_observing_first_person(), "view cycle returns to eyes")
	camera.set_available_targets([])
	_check(not second.local_fp and not camera.is_observing_first_person(), "empty roster clears hidden bodies")
	camera.set_available_targets([first, second])
	camera.auto_cycle_interval = 3.0
	camera.pin_player("second")
	_check(camera.get_followed_target() == second and camera.available_targets.size() == 1, "watch pin selects exact identity")
	camera.cycle_next_target()
	camera.toggle_follow_mode()
	_check(camera.get_followed_target() == second and camera.spectator_first_person, "watch pin ignores camera controls")
	camera._follow_target()
	camera.set_available_targets([first])
	_check(camera.get_followed_target() == null and not second.local_fp, "missing pin never switches fighter")
	var replacement: Fighter = Fighter.new()
	replacement.player_id = "second"
	root.add_child(replacement)
	camera.set_available_targets([first, replacement])
	_check(camera.get_followed_target() == replacement, "watch pin reacquires same identity")
	camera.pin_player("")
	_check(camera.available_targets.size() == 2, "clearing pin restores roster")
	_check(camera.auto_cycle_interval == 3.0, "clearing pin retains normal camera cycle setting")
	_check_chase_cadence(first)
	_check_chase_cover()
	_check_death_view_clear()
	_check_punch()
	await _check_board_browsing(first, second)
	var blocker: InputBlocker = InputBlocker.new()
	root.add_child(blocker)
	camera.reparent(blocker)
	camera.pin_player("second")
	replacement.position = Vector3(8, 1.5, 12)
	camera._process(0.05)
	_check(camera.global_position.distance_to(replacement.global_position + Vector3(0.0, 0.1, 0.0)) < 0.00001, "blocked chat input keeps first-person follow live")
	replacement.queue_free()
	camera.queue_free()
	blocker.queue_free()
	first.queue_free()
	second.queue_free()
	buffered.queue_free()
	await process_frame
	if _failures == 0:
		print("test_spectator_camera: PASS aim, facing, eye height, view cycle, roster changes")
	quit(0 if _failures == 0 else 1)


func _check_board_browsing(first: Fighter, second: Fighter) -> void:
	var camera: Node3D = load("res://scripts/spectator_cam.gd").new()
	root.add_child(camera)
	camera.set_process(false)
	camera.stick_source = func(right: bool) -> Vector2: return Vector2.ZERO if right else Vector2(0.5, 0)
	camera.set_available_targets([first, second])
	var original: Node3D = camera.get_followed_target()
	await process_frame
	var shared: InputEventKey = InputEventKey.new()
	shared.physical_keycode = KEY_F
	shared.keycode = KEY_F
	shared.pressed = true
	InputMap.action_add_event("weapon_next", shared)
	Input.action_press("scoreboard")
	Input.parse_input_event(shared.duplicate())
	Input.flush_buffered_events()
	_check(Input.is_action_just_pressed("weapon_next") and Input.is_action_just_pressed("cycle_cam"), "the supported cross-context remap activates both polled actions")
	camera._process(0.016)
	_check(camera.get_followed_target() == original and camera.spectator_first_person, "board browsing does not change the watched target or view")
	shared.pressed = false
	Input.parse_input_event(shared.duplicate())
	Input.flush_buffered_events()
	Input.action_release("scoreboard")
	await process_frame
	shared.pressed = true
	Input.parse_input_event(shared.duplicate())
	Input.flush_buffered_events()
	camera._process(0.016)
	_check(camera.get_followed_target() != original, "releasing the board restores spectator target cycling")
	shared.pressed = false
	Input.parse_input_event(shared.duplicate())
	Input.flush_buffered_events()
	InputMap.action_erase_event("weapon_next", shared)
	var back: InputEventJoypadButton = InputEventJoypadButton.new()
	back.button_index = JOY_BUTTON_BACK
	back.pressed = true
	Input.parse_input_event(back.duplicate())
	Input.flush_buffered_events()
	_check(Input.is_action_pressed("scoreboard") and not Input.is_action_pressed("toggle_follow"), "default Back opens only the board")
	var followed: Node3D = camera.get_followed_target()
	followed.position += Vector3(2, 0, 0)
	camera._process(0.016)
	_check(camera.spectator_first_person and camera.get_followed_target() == followed, "Back opens the board without toggling the view")
	_check(camera.global_position.distance_to(followed.global_position + Vector3(0, 0.1, 0)) < 0.00001, "the watched fighter continues moving while the board is held")
	back.pressed = false
	Input.parse_input_event(back.duplicate())
	Input.flush_buffered_events()
	await process_frame
	var view: InputEventJoypadButton = InputEventJoypadButton.new()
	view.button_index = JOY_BUTTON_Y
	view.pressed = true
	Input.parse_input_event(view.duplicate())
	Input.flush_buffered_events()
	camera._process(0.016)
	_check(camera.follow_mode and not camera.spectator_first_person, "default Y still switches the controller's watched view")
	view.pressed = false
	Input.parse_input_event(view.duplicate())
	Input.flush_buffered_events()
	await process_frame
	# Explicit older overrides remain usable; only browsing suppresses a switch.
	InputMap.action_add_event("toggle_follow", back.duplicate())
	back.pressed = true
	Input.parse_input_event(back.duplicate())
	Input.flush_buffered_events()
	camera._process(0.016)
	_check(not camera.follow_mode, "an explicit historical Back/view override still switches outside a scroll press")
	back.pressed = false
	Input.parse_input_event(back.duplicate())
	Input.flush_buffered_events()
	InputMap.action_erase_event("toggle_follow", back)
	camera.queue_free()
	await process_frame


## Cover on the chase boom keeps the followed fighter in view (#437 stills
## showed a crate top with the fighter hidden behind it).
func _check_chase_cover() -> void:
	var Cam: GDScript = load("res://scripts/spectator_cam.gd")
	var look: Vector3 = Vector3(0, 1.5, 0)
	var desired: Vector3 = Vector3(0, 7.0, 10.5)
	_check(Cam.chase_clear_position(look, desired, []) == desired, "an open boom keeps its full chase spot")
	var crate: Dictionary = {"min_x": -2.0, "max_x": 2.0, "min_z": 5.0, "max_z": 7.0, "bottom": 0.0, "top": 6.0}
	var raised: Vector3 = Cam.chase_clear_position(look, desired, [crate])
	_check(AimAssist.line_of_sight(look, raised, [crate]) and raised.y > desired.y and raised.y < look.y + desired.distance_to(look) * 0.9, "a crate on the boom raises the camera only as far as it needs")
	var wall: Dictionary = {"min_x": -6.0, "max_x": 6.0, "min_z": 0.6, "max_z": 2.0, "bottom": 0.0, "top": 4.0}
	var lifted: Vector3 = Cam.chase_clear_position(look, desired, [wall])
	_check(AimAssist.line_of_sight(look, lifted, [wall]) and lifted.y > 4.0, "cover right behind the fighter lifts the camera over it")
	_check(AimAssist.first_hit(look, desired, [crate]) > 0.0 and AimAssist.first_hit(look, desired, []) < 0.0, "first hit reports the nearest solid or none")
	# Under a deck every raised boom meets the slab: a low boom sees the
	# fighter along the floor rather than pulling in to stare at the ceiling.
	var deck: Dictionary = {"min_x": -30.0, "max_x": 30.0, "min_z": -30.0, "max_z": 30.0, "bottom": 3.2, "top": 3.6}
	var under: Vector3 = Cam.chase_clear_position(look, desired, [deck])
	_check(AimAssist.line_of_sight(look, under, [deck]) and under.y < 3.2 and look.distance_to(under) > 8.0, "under a deck the chase boom drops instead of staring up: " + str(under))

static func _inside_any(point: Vector3, solids: Array, room: float) -> bool:
	for solid: Dictionary in solids:
		if point.x > float(solid["min_x"]) - room and point.x < float(solid["max_x"]) + room \
				and point.z > float(solid["min_z"]) - room and point.z < float(solid["max_z"]) + room \
				and point.y > float(solid["bottom"]) - room and point.y < float(solid["top"]) + room:
			return true
	return false

## The death view chased the killer from a fixed boom with no cover test, so
## a killer in Central Parking's Impound put the camera inside the viaduct wall or
## on the ceiling slab. It now keeps the chase view's clearance, with room for
## the near plane, and never glides through a wall from the dead eye.
func _check_death_view_clear() -> void:
	var Cam: GDScript = load("res://scripts/spectator_cam.gd")
	var solids: Array = [
		{"min_x": -38.0, "max_x": 38.0, "min_z": 28.0, "max_z": 38.0, "bottom": 0.0, "top": 9.0},
		{"min_x": 14.0, "max_x": 36.0, "min_z": 12.0, "max_z": 28.0, "bottom": 4.6, "top": 5.0},
	]
	var killer: Fighter = Fighter.new()
	killer.player_id = "killer"
	root.add_child(killer)
	killer.position = Vector3(24.0, 3.0, 20.0)
	var fixed: Vector3 = killer.position + Vector3(0, 5.5, 10.5)
	_check(_inside_any(fixed, solids, 0.0), "the old fixed death boom sat inside the viaduct: " + str(fixed))
	var body: Vector3 = killer.position + Vector3(0, Cam.CHASE_BODY_PROBE, 0)
	for reduced: bool in [false, true]:
		var camera: Node3D = Cam.new()
		root.add_child(camera)
		camera.set_process(false)
		camera.assist_solids = solids
		camera.reduced_motion = reduced
		camera.set_available_targets([killer])
		# The dead eye, across the Impound with the killer in sight.
		camera.global_position = Vector3(24.0, 3.1, 14.0)
		camera.begin_death_view("killer")
		var glided_clear: bool = true
		for frame: int in range(90):
			camera._process_death_view(1.0 / 60.0)
			if _inside_any(camera.global_position, solids, 0.05) or not AimAssist.line_of_sight(body, camera.global_position, solids):
				glided_clear = false
		var mode: String = "reduced motion" if reduced else "full motion"
		_check(glided_clear, mode + ": the death view never enters a wall or slab, nor loses the killer")
		_check(not _inside_any(camera.global_position, solids, 0.15)
			and camera.global_position.y < 4.6, mode + ": the death view settles under the ceiling with room: " + str(camera.global_position))
		camera.free()
	# A spot that only just clears a slab keeps room for the near plane.
	var slab: Array = [{"min_x": -5.0, "max_x": 5.0, "min_z": -5.0, "max_z": 5.0, "bottom": 7.05, "top": 7.5}]
	var look: Vector3 = Vector3(0, 1.5, 0)
	var spot: Vector3 = Cam.chase_clear_position(look, Vector3(0, 7.0, 4.5), slab)
	_check(spot.distance_to(Vector3(0, 7.0, 4.5)) > 0.1 and AimAssist.line_of_sight(look, spot, slab),
		"a boom ending against a slab moves off it: " + str(spot))
	killer.free()

## The camera punch is presentation: its peak is the asked-for angle, it has
## the same shape at any frame rate, it settles, and it never moves the aim.
func _check_punch() -> void:
	var script: GDScript = load("res://scripts/spectator_cam.gd")
	var peak: float = 0.0
	var value: Vector2 = Vector2(0.0, 1.0 * script.PUNCH_OMEGA * exp(1.0))
	for frame: int in range(240):
		value = script.spring_step(value.x, value.y, script.PUNCH_OMEGA, 1.0 / 240.0)
		peak = maxf(peak, value.x)
	_check(absf(peak - 1.0) < 0.01, "a punch peaks at the angle asked for: %f" % peak)
	var slow: Vector2 = Vector2(0.0, 3.0)
	for frame: int in range(6):
		slow = script.spring_step(slow.x, slow.y, script.PUNCH_OMEGA, 1.0 / 60.0)
	var fast: Vector2 = Vector2(0.0, 3.0)
	for frame: int in range(24):
		fast = script.spring_step(fast.x, fast.y, script.PUNCH_OMEGA, 1.0 / 240.0)
	_check(absf(slow.x - fast.x) < 0.00001, "the punch has one shape at 60 and 240 fps")
	_check(absf(value.x) < 0.001, "a punch settles inside a second")


func _check_chase_cadence(target: Fighter) -> void:
	var reference: Vector3 = Vector3.ZERO
	var reference_basis: Basis = Basis.IDENTITY
	var frag_reference: Vector3 = Vector3.ZERO
	for hz: int in [30, 60, 144]:
		var chase: Node3D = load("res://scripts/spectator_cam.gd").new()
		root.add_child(chase)
		chase.set_process(false)
		chase.spectator_first_person = false
		chase.set_available_targets([target])
		for frame: int in range(hz / 2):
			chase._follow_target(1.0 / float(hz))
		if hz == 30:
			reference = chase.position
		else:
			_check(chase.position.distance_to(reference) < 0.0001,
				"chase displacement agrees after equal time at %d Hz" % hz)
		# Isolate orientation from the changing chase origin.
		chase.position = target.position + Vector3(0, 5.5, 10.5).rotated(Vector3.UP, target.rotation.y)
		chase.rotation = Vector3.ZERO
		for frame: int in range(hz / 2):
			chase._follow_target(1.0 / float(hz))
		if hz == 30:
			reference_basis = chase.basis
		else:
			_check(chase.basis.x.distance_to(reference_basis.x) < 0.0001
				and chase.basis.z.distance_to(reference_basis.z) < 0.0001,
				"chase orientation agrees after equal time at %d Hz" % hz)
		chase.position = Vector3.ZERO
		chase.frag_follow_target_id = target.player_id
		for frame: int in range(hz / 2):
			chase._follow_frag_target(1.0 / float(hz))
		if hz == 30:
			frag_reference = chase.position
		else:
			_check(chase.position.distance_to(frag_reference) < 0.0001,
				"frag chase displacement agrees after equal time at %d Hz" % hz)
		chase.camera_shake_intensity = 0.3
		chase.camera_zoom_offset = -1.5
		chase._process(10.0)
		_check(chase.camera_shake_intensity >= 0.0 and chase.camera_zoom_offset <= 0.0,
			"a long frame does not invert camera decay")
		chase.queue_free()
