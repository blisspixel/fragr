extends SceneTree

## Still Here presentation from the native lifecycle fixture: the people the
## run brought stand in both worlds and the ones it did not are specific
## absences, never graves; lines are heard only by the walker; the board's
## fragment fits the board on a level baseline; the turn card waits for the
## server's world; the coda credits only who this run saw again and ends.
var failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	_run.call_deferred()

func _check(value: bool, message: String) -> void:
	if not value:
		failures += 1
		push_error("test_still_here_presentation: " + message)

## Tram number signs drawn in the presenter's current world.
static func _tram_numbers(view: StillHereRefuge) -> int:
	var count: int = 0
	for node: Node in view.find_children("*", "Label3D", true, false):
		if node is WorldSign and (node as WorldSign).message_key == "STILL_HERE_TRAM_NUMBER" and node.is_inside_tree():
			count += 1
	return count

static func _bicycles(view: StillHereRefuge) -> Array[Node3D]:
	var models: Array[Node3D] = []
	for node: Node in view.find_children("*", "Node3D", true, false):
		if node.scene_file_path == "res://assets/models/campaign/refuge_bicycle.glb":
			models.append(node as Node3D)
	return models

static func _ids(geometry: Dictionary, refuge: Dictionary) -> Array[String]:
	var result: Array[String] = []
	for person: Dictionary in EpilogueMissionState.people(geometry, refuge):
		result.append(str(person["id"]))
	return result

func _run() -> void:
	var retirement: ClientRetirement = ClientRetirement.for_tree(self)
	var fixture: Variant = JSON.parse_string(FileAccess.get_file_as_string("res://golden/epilogue_lifecycle.json"))
	if not fixture is Dictionary or not fixture.get("messages") is Array:
		push_error("test_still_here_presentation: missing native lifecycle fixture")
		quit(1)
		return
	var messages: Array = fixture["messages"]
	var first: Dictionary = fixture["map_info"]
	var later_info: Dictionary = fixture["map_info_later"]
	var refuge_view: StillHereRefuge = StillHereRefuge.new()
	root.add_child(refuge_view)
	var hidden: Array = []
	refuge_view.solids_hidden.connect(func(indices: Array[int]) -> void:
		hidden.clear()
		hidden.append_array(indices))
	refuge_view.configure_map(first)
	await process_frame
	_check(_bicycles(refuge_view).is_empty(), "the first-light court has no bicycles")
	var chair: Node3D = refuge_view.find_child("EmptyChair", true, false) as Node3D
	_check(chair != null and chair.scene_file_path.ends_with("/refuge_chair.glb") and is_zero_approx(chair.position.y), "the repaired empty chair stands on the court floor")
	var motor: Node3D = refuge_view.find_child("TramMotor", true, false) as Node3D
	_check(motor != null and motor.scene_file_path.ends_with("/tram_motor.glb"), "the workshop stand holds Splice's repaired motor")
	refuge_view.show_fragment(true)
	_check(not refuge_view.fragment and refuge_view.find_child("HarbourChime", true, false) == null, "the dark first-light board is silent")
	var hush: AudioStreamPlayer = refuge_view._ambience
	_check(hush.playing and hush.bus == &"Effects" and hush.stream.resource_path.ends_with("/refuge_first_light.wav"), "the first light plays the quiet quay on Effects")
	for index: int in first["epilogue"]["later_only"]:
		_check(index in hidden, "a later-only solid is not drawn in the first light: %d" % index)
	var spoken: Array[String] = []
	_check(refuge_view._water_pixels.instance_count == 1 and refuge_view._fountain_sound == null, "a lone drip falls in the quiet court")
	refuge_view._flow(1.45)
	_check(StillHereRefuge._drip(1.45).origin.y < 0.3, "the drop falls to the wet patch")
	_check(refuge_view.caption != null, "the presenter owns a speaker caption")
	refuge_view.caption.line_said.connect(func(text: String) -> void: spoken.append(text))

	# Everyone the run brought, in the first light.
	var everyone: Dictionary = messages[0]["state"]["epilogue"]["refuge"]
	refuge_view.apply_state(messages[0]["state"])
	var expected: Array[String] = _ids(first["epilogue"], everyone)
	_check(refuge_view.people.size() == expected.size(), "one figure per present person: %d of %d" % [refuge_view.people.size(), expected.size()])
	for who: String in ["edda", "splice", "orrin", "sorrel", "latch", "mara", "tern", "ascender", "kneeler", "car_family_a"]:
		_check(refuge_view.people.has(who), who + " stands in the first light")
	_check(not refuge_view.people["car_family_a"].find_children("CarTag", "MeshInstance3D", true, false).is_empty(), "the recall car family still wears its tags")
	_check_mara(refuge_view)
	_check_residents(refuge_view)
	var waiting: Skeleton3D = (refuge_view.people["sorrel"] as SkinnedCharacter).skeleton
	var edge: float = StillHereRefuge._center("crate_c").x - StillHereRefuge._size("crate_c").x * 0.5
	for side: String in ["Left", "Right"]:
		var foot: Vector3 = waiting.global_transform * waiting.get_bone_global_pose(waiting.find_bone(side + "Foot")).origin
		_check(foot.x < edge - 0.08, "Sorrel’s feet clear the crate " + str(foot))
	var kneeler: SkinnedCharacter = refuge_view.people["kneeler"] as SkinnedCharacter
	_check(kneeler != null and kneeler.kind == "kneeler" and kneeler.skeleton != null, "the Kneeler has his own body at the second door")
	if kneeler != null:
		var face: Vector3 = kneeler.global_position + Vector3.UP * 1.65
		for lamp: OmniLight3D in refuge_view.find_children("*", "OmniLight3D", true, false):
			_check(lamp.global_position.distance_to(face) > 0.65, "the window light stays clear of the Kneeler’s face")
	_check(refuge_view.people["splice"] is SpliceCharacter, "Splice stands in their own body, not a recoloured stand-in")
	var neighbour: SkinnedCharacter = refuge_view.people["ascender"] as SkinnedCharacter
	_check(neighbour != null and neighbour.kind == "ascender" and neighbour.skeleton != null, "the Ascender keeps her own face and patched work coat at the door")
	_check(not refuge_view.people.has("lamp_keeper"), "Edda lit the lamp herself")
	_check(refuge_view.find_children("NamedNote*", "MeshInstance3D", true, false).is_empty(), "nobody this run saw again is on the missing board")
	_check_children(refuge_view, first, 5)
	_check_clinic(refuge_view)
	_check(not refuge_view.people.has("clinic_keeper"), "Edda keeps the clinic herself")
	var counting: LatchView = refuge_view.people["latch"] as LatchView
	_check(counting != null and counting.face.state == "focused", "the morning after, Latch is still counting over the ledger, not smiling")
	_check(_tram_numbers(refuge_view) == 2, "the stalled tram carries its number on both ends")

	# A run that brought nobody: stand-ins fill the gaps, the board names who.
	# A world never changes who the run brought, so this is its own court.
	var nobody: Dictionary = {}
	for key: String in EpilogueMissionState.SURVIVORS:
		nobody[key] = false
	var alone: Dictionary = messages[0]["state"].duplicate(true)
	alone["epilogue"]["refuge"] = nobody
	var empty_view: StillHereRefuge = StillHereRefuge.new()
	root.add_child(empty_view)
	empty_view.configure_map(first)
	empty_view.apply_state(alone)
	await process_frame
	_check(empty_view.people.has("lamp_keeper") and not empty_view.people.has("edda"), "somebody else lit the lamp")
	_check((empty_view.people["lamp_keeper"] as SkinnedCharacter).kind == "keeper", "the keeper lights the lamp")
	_check(empty_view.people.has("mechanic") and not empty_view.people.has("splice"), "somebody else is at the motor")
	_check(not empty_view.people.has("car_family_a"), "nobody from the recall cars")
	_check(empty_view.find_children("NamedNote*", "MeshInstance3D", true, false).size() == 4, "four named notes on the board")
	_check(empty_view.find_children("*Grave*", "", true, false).is_empty(), "never a grave")
	_check(empty_view.find_child("CabWindscreen", true, false) == null, "the stalled tram the morning after has no glazed cab")
	# Years on, the seat Sorrel would take is kept: a card inside the
	# windscreen, clear of the tram's number plate under it.
	empty_view.configure_map(later_info)
	var alone_later: Dictionary = alone.duplicate(true)
	alone_later["epilogue"]["later"] = true
	empty_view.apply_state(alone_later)
	await process_frame
	var kept: MeshInstance3D = empty_view.find_child("CabCard", true, false) as MeshInstance3D
	_check(not empty_view.people.has("bus_gardener"), "the gardener only arrives with the bus")
	_check((empty_view.people["clinic_keeper"] as SkinnedCharacter).kind == "keeper", "the same keeper opens the clinic")
	_check(not empty_view.people.has("entrant") and empty_view.find_child("EntrantNumber", true, false) == null, "no door number without the entrants")
	_check(not empty_view.people.has("car_family"), "the family cannot return without the recall cars")
	_check(not empty_view.people.has("sorrel") and kept != null, "Sorrel's cab keeps a card years later")
	_check(kept != null and kept.global_position.y - 0.15 > 1.41 and kept.global_position.y + 0.15 < StillHereRefuge._size("tram_running").y * 0.88,
		"the card sits in the windscreen, clear of the number plate under it")
	empty_view.queue_free()
	await process_frame

	# Lines are heard by the walker in first person, not a passing camera.
	var eye: Camera3D = Camera3D.new()
	root.add_child(eye)
	eye.current = true
	var mara: Node3D = refuge_view.people["mara"]
	eye.global_position = mara.global_position + Vector3(1.0, 1.5, 0.0)
	refuge_view.hearing = false
	for _frame: int in range(6):
		await process_frame
	_check(refuge_view.caption.showing().is_empty() and spoken.is_empty(), "a spectator camera hears nothing")
	refuge_view.hearing = true
	for _frame: int in range(6):
		await process_frame
	_check(not refuge_view.caption.showing().is_empty(), "the walker hears Mara")

	# The world turns: the later court, the board shows the ferry.
	var placard: Label3D = refuge_view.people["entrant_b"].find_child("EntrantNumber", true, false) as Label3D
	var worn: String = placard.text if placard != null else ""
	refuge_view.configure_map(later_info)
	var later_message: Dictionary = {}
	for message: Dictionary in messages:
		if message["state"]["epilogue"]["later"]:
			later_message = message
			break
	refuge_view.apply_state(later_message["state"])
	_check_children(refuge_view, later_info, 3)
	_check(not refuge_view.people.has("clinic_keeper") and not refuge_view.people.has("patient_a") and not refuge_view.people.has("patient_b"), "Edda is back and the temporary beds are gone")
	_check_mara(refuge_view)
	_check_residents(refuge_view)
	await process_frame
	var bicycles: Array[Node3D] = _bicycles(refuge_view)
	var fountain: AudioStreamPlayer3D = refuge_view._fountain_sound
	_check(fountain != null and fountain.playing and fountain.bus == &"Effects" and fountain.max_distance == 9.0 and (fountain.stream as AudioStreamWAV).loop_mode == AudioStreamWAV.LOOP_FORWARD, "the working pumps have a local loop")
	_check(refuge_view._water_pixels.instance_count == 40, "the two jets and splashes share a bounded batch")
	refuge_view._flow(0.2)
	for jet: int in [0, 1]:
		var point: Vector3 = StillHereRefuge._jet(0.2, jet, 0).origin
		_check(absf(point.x) > 0.5 and absf(point.x) < 0.6 and point.y > 0.5 and point.y < 0.6, "water clears the post and falls inside the basin")
	_check(bicycles.size() == 2, "two bicycles stand in the years-later court")
	if bicycles.size() == 2:
		var anchors: Array[Vector3] = [bicycles[0].position, bicycles[1].position]
		_check(anchors.has(Vector3(-14.0, 0.0, -1.0)) and anchors.has(Vector3(8.0, 0.0, -2.0)),
			"both later court placements keep their original footprint")
		for bicycle: Node3D in bicycles:
			_check(bicycle.basis.x.is_equal_approx(Vector3.LEFT) and bicycle.scale.is_equal_approx(Vector3.ONE),
				"the finished bicycle faces along the court at its prepared scale")
	var bed: AudioStreamPlayer = refuge_view._ambience
	_check(not is_instance_valid(hush) or not hush.is_inside_tree(), "the first-light player leaves with its court")
	_check(bed != null and bed.playing and bed.bus == &"Effects" and bed.stream.resource_path.ends_with("/refuge_morning.wav") and (bed.stream as AudioStreamWAV).loop_mode == AudioStreamWAV.LOOP_FORWARD, "the later court loops the harbour bed on Effects")
	for index: int in later_info["epilogue"]["aftermath_only"]:
		_check(index in hidden, "an aftermath-only solid is not drawn years later: %d" % index)
	_check(refuge_view.people.size() == _ids(later_info["epilogue"], everyone).size(), "the later court is its own people")
	_check(refuge_view.people.has("sorrel"), "Sorrel drives the tram years later")
	var reader: Node3D = refuge_view.people["door_a"]
	var news: String = TranslationServer.translate("STILL_HERE_LINE_MORNING_NEWS")
	var heard_news: Array[String] = []
	refuge_view.caption.line_said.connect(func(line: String) -> void: heard_news.append(line))
	eye.global_position = reader.global_position + Vector3(0, 1.6, -4.0)
	refuge_view._hear()
	_check(not heard_news.has(news), "the street can pass the reader without hearing the news")
	eye.global_position = reader.global_position + Vector3(0, 1.6, -1.8)
	refuge_view._hear()
	refuge_view._hear()
	_check(news != "STILL_HERE_LINE_MORNING_NEWS" and heard_news.count(news) == 1, "the doorstep reader shares one translated bulletin")
	var resting: LatchView = refuge_view.people["latch"] as LatchView
	_check(resting != null and resting.face.state == "relaxed", "years later Latch's easy face is back on the bench")
	_check(_tram_numbers(refuge_view) == 2, "the running tram carries its number on both ends")
	# Sorrel in the repaired tram's cab, seen through a clean windscreen: the
	# driver's seat puts head and shoulders above the sill.
	var sorrel_feet: Vector3 = Vector3.INF
	for person: Dictionary in later_info["epilogue"]["people"]:
		if person["id"] == "sorrel" and person["stage"] == "later":
			sorrel_feet = Vector3(float(person["feet"][0]), float(person["feet"][1]), float(person["feet"][2]))
	_check(refuge_view.find_child("CabWindscreen", true, false) != null, "the running tram's cab is glazed years later")
	_check(refuge_view._in_cab(sorrel_feet) and is_equal_approx(refuge_view._seat_height(sorrel_feet), StillHereRefuge.CAB_SEAT.y), "Sorrel sits in the driver's seat")
	_check(StillHereRefuge.CAB_SEAT.y + 0.6 > StillHereRefuge._size("tram_running").y * 0.45, "Sorrel's head and shoulders clear the windscreen sill")
	var driver: SkinnedCharacter = refuge_view.people["sorrel"] as SkinnedCharacter
	var rig: Skeleton3D = driver.skeleton
	var hip: Vector3 = rig.global_transform * rig.get_bone_global_pose(rig.find_bone("Hips")).origin
	var head: Vector3 = rig.global_transform * rig.get_bone_global_pose(rig.find_bone("Head")).origin
	_check(hip.distance_to(StillHereRefuge.CAB_SEAT) < 0.18, "driver on cushion " + str(hip))
	_check(head.y > StillHereRefuge._size("tram_running").y * 0.45 and head.y < StillHereRefuge._size("tram_running").y, "driver behind glass " + str(head))
	_check(refuge_view.solid_index("tram_running") in hidden, "the presenter draws the tram round its cab, not the collision box")
	var nailed: Array[Node] = refuge_view.find_children("EntrantNumber", "Label3D", true, false)
	_check(not worn.is_empty() and nailed.size() == 1 and (nailed[0] as Label3D).text == worn,
		"the number over the door years later is the one an entrant wore the morning after")
	var lines: Array[Node] = refuge_view.find_children("BoardLine*", "Label3D", true, false)
	_check(lines.size() == 4, "four board lines")
	var timetable: Array[String] = []
	for node: Node in lines:
		timetable.append((node as Label3D).text)
	_check(TranslationServer.translate("STILL_HERE_BOARD_PIER") in timetable, "the board times the ferry")
	_check((lines[0] as Label3D).modulate == StillHereRefuge.FERRY_TEXT, "the ferry is timed in the refuge's warm amber")

	# The fragment fits the board, level, at one size; then the ferry again.
	var chime: AudioStreamPlayer3D = refuge_view.find_child("HarbourChime", true, false) as AudioStreamPlayer3D
	_check(chime != null and chime.get_parent().name == "FerryBoard" and chime.bus == &"Effects"
		and chime.stream.resource_path.ends_with("/epilogue/harbour_chime.wav")
		and (chime.stream as AudioStreamWAV).loop_mode == AudioStreamWAV.LOOP_DISABLED and not chime.playing,
		"the years-later timetable has one silent spatial Effects cue")
	var skipped_board: StillHereCoda = StillHereCoda.new()
	skipped_board.refuge = refuge_view
	root.add_child(skipped_board)
	var advance: InputEventAction = InputEventAction.new()
	advance.action = "ui_accept"
	advance.pressed = true
	skipped_board._input(advance)
	skipped_board._process(0.01)
	_check(not refuge_view.fragment and not chime.playing, "skipping the fragment before the board lights makes no sound")
	skipped_board.queue_free()
	var reveal: StillHereCoda = StillHereCoda.new()
	reveal.refuge = refuge_view
	root.add_child(reveal)
	reveal._process(StillHereCoda.FRAGMENT_AT + 0.5)
	_check(chime.playing, "the seated reveal sounds at the board")
	reveal._input(advance)
	reveal._process(0.01)
	_check(not chime.playing and not refuge_view.fragment, "skipping an active board ends the chime with the fragment")
	refuge_view.show_fragment(true)
	_check(not chime.playing, "presenting the same fragment again makes no sound")
	reveal.queue_free()
	var board_width: float = float(refuge_view.get("_ferry_width"))
	var size: float = -1.0
	var showing: Array[String] = []
	for node: Node in lines:
		var line: Label3D = node
		_check(is_zero_approx(line.rotation.z) and is_zero_approx(line.global_rotation.z), "board text is level")
		if not line.visible:
			continue
		showing.append(line.text)
		var wide: float = WorldSign.FONT.get_string_size(line.text, HORIZONTAL_ALIGNMENT_LEFT, -1, line.font_size).x * line.pixel_size
		_check(wide <= board_width + 0.001, "a fragment line runs off the board: " + line.text)
		_check(size < 0.0 or is_equal_approx(size, line.pixel_size), "one size for the fragment")
		size = line.pixel_size
	# The canonical two lines and nothing else: no verdict, no stamp that
	# settles whether anything was forecast.
	var canonical: Array[String] = [TranslationServer.translate("STILL_HERE_BOARD_FRAGMENT_A"), TranslationServer.translate("STILL_HERE_BOARD_FRAGMENT_B")]
	_check(showing == canonical, "the fragment is the two lines alone: %s" % [showing])
	for node: Node in lines:
		if (node as Label3D).visible:
			_check((node as Label3D).modulate == StillHereRefuge.DISPLAY_TEXT, "the fragment comes back in the pier's display voice")
	refuge_view.show_fragment(false)
	_check((lines[0] as Label3D).text == TranslationServer.translate("STILL_HERE_BOARD_PIER"), "the ferry again")

	# Latch is asked the score: one line, after the bench.
	spoken.clear()
	refuge_view.caption.clear()
	refuge_view.apply_state(messages.back()["state"])
	for _frame: int in range(3):
		await process_frame
	_check(refuge_view.caption.showing() == TranslationServer.translate("STILL_HERE_LINE_LATCH_SCORE"), "Latch stopped counting")
	_check(bed != null and not bed.playing, "the harbour bed stops for the coda")

	# The turn's cover waits for the server's world before it lifts.
	var turn: StillHereTurn = StillHereTurn.new()
	var covered: Array[bool] = []
	turn.covered.connect(func() -> void: covered.append(true))
	root.add_child(turn)
	await process_frame
	turn._process(6.0)
	_check(turn.covering() and covered.size() == 1, "the cover darkens the court and says so once")
	turn._process(6.0)
	_check(turn.covering(), "the cover never lifts before the world turns")
	turn.world_turned()
	for _step: int in range(8):
		turn._process(0.5)
	_check(not turn.covering(), "the cover lifts on the later world")
	turn.queue_free()
	# With the elapsed-time page open, the cover holds until the reader is done.
	var paged: StillHereTurn = StillHereTurn.new()
	paged.covered.connect(func() -> void: paged.page_opened())
	root.add_child(paged)
	await process_frame
	paged._process(1.0)
	paged.world_turned()
	for _step: int in range(12):
		paged._process(0.5)
	_check(paged.covering(), "the cover holds while the page is open")
	paged.page_closed()
	for _step: int in range(8):
		paged._process(0.5)
	_check(not paged.covering(), "the cover lifts once the page is read")
	paged.queue_free()

	# The coda: the fragment, the ring, the credits, then it ends.
	var named: String = "\n".join(StillHereCoda.credits(everyone))
	var bare: String = "\n".join(StillHereCoda.credits(nobody))
	for who: String in ["EDDA", "SPLICE", "ORRIN", "SORREL"]:
		var name: String = TranslationServer.translate("STILL_HERE_NAME_" + who)
		_check(name in named, who + " credited when the run saw them again")
		_check(name not in bare, who + " never credited when it did not")
	_check(TranslationServer.translate("STILL_HERE_NAME_LATCH") in bare, "Latch always")
	var coda: StillHereCoda = StillHereCoda.new()
	coda.refuge = refuge_view
	var ended: Array[bool] = []
	coda.finished.connect(func() -> void: ended.append(true))
	root.add_child(coda)
	await process_frame
	coda._process(StillHereCoda.FRAGMENT_AT + 0.5)
	_check(refuge_view.fragment, "the board speaks once in the coda")
	coda._process(StillHereCoda.FRAGMENT_END - StillHereCoda.FRAGMENT_AT)
	_check(not refuge_view.fragment, "and then times the ferry again")
	for _step: int in range(200):
		if not ended.is_empty():
			break
		coda._process(0.5)
	_check(ended.size() == 1, "the coda ends")
	coda.queue_free()

	# The other ending: no epilogue title, no names it never saw again, the
	# same two lines on black, the anomaly, and it ends.
	var last: Array[String] = StillHereCoda.credits_for(StillHereCoda.EXHAUSTION, everyone)
	_check(TranslationServer.translate("STILL_HERE_CREDITS_TITLE") not in last, "the exhaustion credits claim no walk")
	for who: String in ["EDDA", "SPLICE", "ORRIN", "SORREL"]:
		_check(TranslationServer.translate("STILL_HERE_NAME_" + who) not in "\n".join(last), who + " is not named by an ending that never reached the refuge")
	_check(TranslationServer.translate("STILL_HERE_NAME_LATCH") in "\n".join(last), "Latch in either ending")
	var other: StillHereCoda = StillHereCoda.new()
	refuge_view.clear_map()
	_check(not is_instance_valid(fountain) or not fountain.playing, "clearing the court retires the fountain loop")
	refuge_view.configure_map(later_info)
	refuge_view.show_fragment(true)
	chime = refuge_view.find_child("HarbourChime", true, false) as AudioStreamPlayer3D
	_check(not chime.playing, "rebuilding the later map after disconnect does not repeat the cue")
	refuge_view.configure_map(first)
	refuge_view.configure_map(later_info)
	chime = refuge_view.find_child("HarbourChime", true, false) as AudioStreamPlayer3D
	other.refuge = refuge_view
	other.ending = StillHereCoda.EXHAUSTION
	var closed: Array[bool] = []
	other.finished.connect(func() -> void: closed.append(true))
	root.add_child(other)
	await process_frame
	other._process(StillHereCoda.EXHAUSTION_FRAGMENT_AT + 1.0)
	var veil: ColorRect = other.get_node("Veil")
	var words: Label = other.get_node("Fragment")
	_check(not chime.playing and not refuge_view.fragment, "the exhaustion fragment leaves the physical board silent")
	_check(veil.color.a == 1.0 and other.fragment_showing(), "the exhaustion fragment shows on black")
	_check(words.text == "%s\n%s" % [TranslationServer.translate("STILL_HERE_BOARD_FRAGMENT_A"), TranslationServer.translate("STILL_HERE_BOARD_FRAGMENT_B")], "the same two lines, nothing more")
	_check(words.get_theme_color("font_color") == StillHereRefuge.DISPLAY_TEXT, "in the pier display's voice")
	other._process(StillHereCoda.EXHAUSTION_SPACE_AT - StillHereCoda.EXHAUSTION_FRAGMENT_AT)
	_check(not other.fragment_showing() and (other.get_node("DeepSpace") as Control).visible, "then the anomaly")
	for _step: int in range(200):
		if not closed.is_empty():
			break
		other._process(0.5)
	_check(closed.size() == 1, "the exhaustion coda ends")
	other.queue_free()
	refuge_view.show_fragment(true)
	_check(chime.playing, "a fresh walk from first light earns its own cue")
	var old_bed: AudioStreamPlayer = refuge_view._ambience
	_check(old_bed.has_stream_playback() and chime.has_stream_playback(), "the rebuilt court has two live voices before reconnect")
	var voices_at_exit: Array[bool] = []
	old_bed.tree_exiting.connect(func() -> void: voices_at_exit.append(old_bed.has_stream_playback()))
	chime.tree_exiting.connect(func() -> void: voices_at_exit.append(chime.has_stream_playback()))
	refuge_view.configure_map(later_info)
	_check(voices_at_exit == [false, false], "reconnecting stops both refuge voices before they leave the tree")

	# Audio is optional in both endings. Reader pages and coda controls still
	# close once with the master bus muted, including repeated skip input.
	var previously_muted: bool = AudioServer.is_bus_mute(0)
	AudioServer.set_bus_mute(0, true)
	for scene_id: String in ["still_here_arrival", StoryScene.STILL_HERE_LATER, StoryScene.WIPE_FAILURE]:
		var page: ScenePlayer = ScenePlayer.new(StoryScene.load_scene(scene_id))
		var page_ends: Array[bool] = []
		page.completed.connect(func() -> void: page_ends.append(true))
		root.add_child(page)
		await process_frame
		page._skip.pressed.emit()
		page.finish()
		_check(page_ends.size() == 1, scene_id + " can be skipped once without audio")
		page.queue_free()
	for ending: String in [StillHereCoda.SURVIVAL, StillHereCoda.EXHAUSTION]:
		var skipped: StillHereCoda = StillHereCoda.new()
		skipped.ending = ending
		var skip_ends: Array[bool] = []
		skipped.finished.connect(func() -> void: skip_ends.append(true))
		root.add_child(skipped)
		await process_frame
		var press: InputEventAction = InputEventAction.new()
		press.action = &"ui_accept"
		press.pressed = true
		for beat: int in range(12):
			skipped._input(press)
			skipped._process(0.01)
		_check(skip_ends.size() == 1, ending + " advances through every beat and ends once while muted")
		press.action = &"ui_cancel"
		skipped._input(press)
		_check(skip_ends.size() == 1, "repeat cancel cannot duplicate " + ending)
		skipped.queue_free()
	AudioServer.set_bus_mute(0, previously_muted)

	# Only a durable run that runs out of continues in levels 18 to 20 gets
	# that ending, once, and its pages close on the exhaustion coda.
	var manager: Node = load("res://scripts/game_manager.gd").new()
	var owned: LocalMatch = LocalMatch.new()
	manager.local_match = owned
	manager.is_human_player = true
	# The fall in the wipe holds without the generic run-over card once the
	# ending owns it, so nothing offers the menu before its pages; a retry in
	# the wipe keeps its card.
	var m20_fixture: Variant = JSON.parse_string(FileAccess.get_file_as_string("res://golden/m20_lifecycle.json"))
	var fallen: Dictionary = (m20_fixture["messages"][0]["state"] as Dictionary).duplicate(true)
	fallen["run"] = {"id": "8c1b6a3e-9a5d-4c1e-8f0b-2f2a6d0c7e11", "status": "failed", "continues": 0, "level_start_continues": 0}
	var display: MissionHud = MissionHud.new()
	root.add_child(display)
	display.apply(fallen, "player")
	await process_frame
	_check(display._recovery.visible and not display.recovery_text.is_empty(), "a failed run's card shows until the wipe's ending takes the screen")
	manager.mission_hud = display
	owned.set("_run_mode", "resume")
	var failed: Dictionary = {"id": MissionState.M20_ID, "run": {"status": "failed"}}
	manager._present_wipe_failure({"id": MissionState.M10_ID, "run": {"status": "failed"}})
	_check(not manager._wipe_failure_started, "a failure before the wipe is not the wipe's ending")
	manager._present_wipe_failure({"id": MissionState.M20_ID, "run": {"status": "continue"}})
	_check(not manager._wipe_failure_started, "a continue is not an ending")
	owned.set("_run_mode", "")
	manager._present_wipe_failure(failed)
	_check(not manager._wipe_failure_started, "a development child has no run to end")
	owned.set("_run_mode", "resume")
	for wipe: String in [MissionState.M18_ID, MissionState.M19_ID]:
		_check(wipe in StoryScene.WIPE_LEVELS, wipe + " is a wipe level")
	_check(not display.wipe_ending, "no ending owns the fall before one is due")
	manager._present_wipe_failure(failed)
	_check(manager._wipe_failure_started, "a durable run out of continues in the wipe ends here")
	_check(display.wipe_ending and not display._recovery.visible and display.recovery_text.is_empty(),
		"the wipe's ending owns the fall: no run-over card offers the menu first")
	var retry: Dictionary = fallen.duplicate(true)
	retry["run"]["status"] = "continue"
	retry["run"]["continues"] = 1
	display.apply(retry, "player")
	_check(display._recovery.visible, "a retry in the wipe keeps its card")
	manager._close_wipe_failure_pages()
	var closing: StillHereCoda = manager.wipe_failure_coda
	_check(closing != null and closing.ending == StillHereCoda.EXHAUSTION, "its pages close on the exhaustion coda")
	manager._present_wipe_failure(failed)
	manager._close_wipe_failure_pages()
	_check(manager.wipe_failure_coda == closing, "repeated failure facts and page completion keep one coda")
	for wipe: String in [MissionState.M18_ID, MissionState.M19_ID]:
		manager._wipe_failure_started = false
		manager._present_wipe_failure({"id": wipe, "run": {"status": "failed"}})
		_check(manager._wipe_failure_started, wipe + " exhaustion also selects the failure ending")
	manager.mission_hud = null
	display.queue_free()
	manager.free()
	owned.free()

	eye.queue_free()
	# The replay left the years-later ambience playing. Observe its playback
	# before clear_map removes the player, then let the mixer release it.
	retirement.track_audio(refuge_view)
	refuge_view.clear_map()
	for bicycle: Node3D in bicycles:
		_check(not is_instance_valid(bicycle) or not bicycle.is_inside_tree(), "clearing the court retires each bicycle")
	refuge_view.queue_free()
	await process_frame
	_check(await retirement.drain(), "the refuge mixer playbacks retired before exit")
	if failures == 0:
		print("test_still_here_presentation: PASS")
	quit(1 if failures > 0 else 0)

func _check_mara(view: StillHereRefuge) -> void:
	var body: SkinnedCharacter = view.people.get("mara") as SkinnedCharacter
	_check(body != null and body.kind == "mara" and body.skeleton != null, "Mara keeps her own body across visits")
	if body == null or body.skeleton == null:
		return
	var grip: BoneAttachment3D = body.skeleton.get_node_or_null("RouteCase") as BoneAttachment3D
	_check(grip != null and grip.bone_name == &"RightHand" and grip.bone_idx >= 0, "Mara carries her route case in her right hand")
	if grip != null:
		var case: MeshInstance3D = grip.get_node_or_null("Case") as MeshInstance3D
		_check(case != null and case.mesh.get_aabb().size.is_equal_approx(Vector3(0.30, 0.22, 0.06)), "the folded case fits the metre rig")
		if case != null:
			var wrist: Transform3D = body.skeleton.get_bone_global_pose(grip.bone_idx)
			var held: Transform3D = wrist * case.transform
			_check(held.origin.y < wrist.origin.y - 0.20 and held.origin.x < -0.25, "the route case hangs below the hand and outside the thigh")
			_check(held.basis.y.dot(Vector3.UP) > 0.99 and held.basis.z.dot(Vector3.LEFT) > 0.99, "the flap faces out and the handle stays upright")

func _check_residents(view: StillHereRefuge) -> void:
	for id: String in ["orrin", "sorrel"]:
		var person: SkinnedCharacter = view.people.get(id) as SkinnedCharacter
		_check(person != null and person.kind == id and person.skeleton != null, "own frame on both visits " + id)
	var residents: Dictionary[String, String] = {
		"bus_gardener" if view.later else "bus_b": "gardener",
		"kitchen" if view.later else "spared": "neighbour",
		"trees" if view.later else "next_district": "elder",
		"car_family" if view.later else "car_family_a": "porter",
		"entrant" if view.later else "entrant_b": "runner",
	}
	if not view.later:
		residents["car_family_b"] = "weaver"
		residents["bus_a"] = "baker"
		residents["entrant_a"] = "rower"
		residents["bus_c"] = "fitter"
		for member: String in ["car_family_a", "car_family_b", "car_family_c"]:
			var tag: MeshInstance3D = view.people[member].find_child("CarTag", true, false) as MeshInstance3D
			_check(tag != null and tag.position.y > 0.3 and tag.position.y < 1.55, "tag on coat " + member)
	for id: String in residents:
		var resident: SkinnedCharacter = view.people.get(id) as SkinnedCharacter
		_check(resident != null and resident.kind == residents[id], "recognizable across visits " + id)

func _check_children(view: StillHereRefuge, info: Dictionary, count: int) -> void:
	var seen: Dictionary[String, bool] = {}
	for person: Dictionary in info["epilogue"]["people"]:
		if person["pose"] != "child" or person["stage"] != ("later" if view.later else "aftermath"):
			continue
		var child: SkinnedCharacter = view.people.get(person["id"]) as SkinnedCharacter
		_check(child != null and SkinnedCharacter.CHILD_HEIGHTS.has(child.kind), "a human child with an age-specific rig " + str(person["id"]))
		if child != null:
			_check(child.scale == Vector3.ONE and not seen.has(child.kind), "distinct full-scale child " + child.kind)
			seen[child.kind] = true
	_check(seen.size() == count, "all children present on this visit")

func _check_clinic(view: StillHereRefuge) -> void:
	for id: String in ["patient_a", "patient_b"]:
		var body: SkinnedCharacter = view.people.get(id) as SkinnedCharacter
		var cot: String = "cot_a" if id == "patient_a" else "cot_b"
		_check(body != null and body.kind == ("potter" if id == "patient_a" else "tailor"), "patient on " + cot)
		if body == null:
			continue
		var rig: Skeleton3D = body.skeleton
		for bone: String in ["Head", "Hips", "LeftFoot", "RightFoot"]:
			var joint: Vector3 = rig.global_transform * rig.get_bone_global_pose(rig.find_bone(bone)).origin
			var offset: Vector3 = joint - StillHereRefuge._center(cot)
			_check(absf(offset.x) < 0.95 and absf(offset.z) < 0.34 and offset.y > 0.21 and offset.y < 0.55, cot + " supports " + bone + str(offset))
			if bone == "Head":
				_check(absf(offset.x + 0.73) < 0.16, cot + " head rests over pillow")
			elif bone.ends_with("Foot"):
				_check(offset.x > 0.5, cot + " feet point down the bed")
