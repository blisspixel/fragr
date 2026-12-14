extends SceneTree

## The shared scene player: text fallback, stills, narration timing, captions,
## skip and replay, input consumption and the departure hook.

const STILL: String = "res://assets/factions/free_coalition/dont_tread_on_me.png"
const CLIP: String = "res://assets/audio/fire.wav"

## Stands in for menus and match shortcuts beneath a scene.
class Beneath extends Node:
	var heard: int = 0
	func _unhandled_input(event: InputEvent) -> void:
		if event.is_pressed():
			heard += 1

var failures: int = 0
var completions: int = 0
var settings_path: String

func _initialize() -> void:
	set_meta("fragr_automated", true)
	settings_path = "user://scene-player-%d.cfg" % OS.get_process_id()
	set_meta("localexception_settings_path", settings_path)
	call_deferred("_run")

func _finalize() -> void:
	MouseCapture.release()
	DirAccess.remove_absolute(ProjectSettings.globalize_path(settings_path))

func _expect(value: bool, message: String) -> void:
	if not value:
		failures += 1
		push_error("test_scene_player: " + message)

func _capture(name: String) -> void:
	var directory: String = OS.get_environment("LOCALEXCEPTION_SCENE_QA_DIR")
	if directory.is_empty() or DisplayServer.get_name() == "headless":
		return
	await RenderingServer.frame_post_draw
	_expect(DirAccess.make_dir_recursive_absolute(directory) == OK, "scene capture directory")
	_expect(root.get_texture().get_image().save_png(directory.path_join(name + ".png")) == OK, "scene capture saved")

func _key(code: Key, pressed: bool) -> void:
	var event: InputEventKey = InputEventKey.new()
	event.physical_keycode = code
	event.keycode = code
	event.pressed = pressed
	Input.parse_input_event(event)
	await process_frame

func _pad(button: JoyButton) -> void:
	for pressed: bool in [true, false]:
		var event: InputEventJoypadButton = InputEventJoypadButton.new()
		event.button_index = button
		event.pressed = pressed
		Input.parse_input_event(event)
		await process_frame

func _scene(shots: Array) -> Dictionary:
	return {"format": 1.0, "id": "harness", "title_key": "STORY_L02_TITLE", "skip_key": "STORY_SKIP_SCENE", "shots": shots}

func _start(manifest: Dictionary) -> ScenePlayer:
	completions = 0
	var player: ScenePlayer = ScenePlayer.new(manifest)
	player.completed.connect(func() -> void: completions += 1)
	root.add_child(player)
	await process_frame
	await process_frame
	var backdrop: MenuBackdrop = player.get_child(0) as MenuBackdrop
	_expect(backdrop != null and backdrop.theme_context == MenuTheme.Context.GAMEPLAY,
		"story backdrop and controls share the fixed gameplay appearance")
	return player

func _run() -> void:
	root.size = Vector2i(1280, 720)
	await _fallback()
	await _ending_pages()
	await _still_and_narration()
	await _reduced_motion()
	await _muted_narration()
	await _translated_narration()
	await _skip_and_replay()
	await _broken_scene()
	await _departure_hook()
	await process_frame
	await process_frame
	if failures == 0:
		print("test_scene_player: PASS text fallback, stills, narration timing, captions, skip, replay, input and departure")
	quit(0 if failures == 0 else 1)

func _ending_pages() -> void:
	var arrival: String = StoryScene.BEFORE_MISSION[MissionState.STILL_HERE_ID]
	for scene_id: String in [arrival, StoryScene.STILL_HERE_LATER, StoryScene.WIPE_FAILURE]:
		var player: ScenePlayer = await _start(StoryScene.load_scene(scene_id))
		var ending: bool = scene_id == StoryScene.WIPE_FAILURE
		if ending:
			_expect(player._music != null and player._music.playing, "the exhaustion pages own their score")
		for shot: Dictionary in player.shots():
			_expect(player._still.texture != null and player._still.texture.resource_path == shot["image"], "ending illustration matches " + shot["id"])
			_expect(player._narration.playing and player._narration.stream.resource_path == StoryScene.narration_path(shot), "ending narration matches " + shot["id"])
			if scene_id == arrival:
				_expect(player._panel.get_global_rect().end.x <= player._still_frame.size.x * 0.8, "the caption leaves the pier watch visible")
			if scene_id == StoryScene.STILL_HERE_LATER:
				_expect(player._scroll.custom_minimum_size.y < 236.0, "a short caption leaves room for the courtyard")
			await _capture(scene_id + "_" + str(shot["id"]))
			player.advance()
			await process_frame
		_expect(completions == 1 and not player._narration.playing, "the last page releases the voice")
		if ending:
			_expect(player._music != null and not player._music.playing, "the score stops before the coda")
		player.free()

func _reduced_motion() -> void:
	var prefs: LocalExceptionSettings = LocalExceptionSettings.new(settings_path)
	prefs.set_value("accessibility", "reduced_motion", true)
	_expect(prefs.save_to_disk() == OK, "save initial reduced-motion preference")
	var manifest: Dictionary = _scene([
		{"id":"ONE", "caption_key":"STORY_L01_L02_LEDGER", "image":STILL, "motion":{"kind":"zoom_in"}},
		{"id":"TWO", "caption_key":"STORY_L01_L02_SHIFT", "image":STILL, "motion":{"kind":"pan_left"}},
	])
	var player: ScenePlayer = await _start(manifest)
	_expect(player._motion == null and player._still.scale == Vector2.ONE, "initial preference reaches the first shot before motion")
	prefs.set_value("accessibility", "reduced_motion", false)
	player.apply_preferences(prefs)
	player.advance()
	_expect(player.page == 1 and player._motion == null, "reenable and shared-still advance do not restart cancelled motion")
	player.queue_free()
	await process_frame
	_expect(prefs.save_to_disk() == OK, "restore ordinary motion for fresh scene")
	player = await _start(manifest)
	_expect(player._motion != null, "fresh scene can move after reenable")
	prefs.set_value("accessibility", "reduced_motion", true)
	player.apply_preferences(prefs)
	_expect(player._motion == null and player._still.scale == Vector2.ONE and player._still.position == Vector2.ZERO, "active scene cancels to its resting pose")
	player.apply_preferences(prefs)
	_expect(player.page == 0 and not player.finished, "reapplying preferences does not advance or finish the story")
	player.queue_free()
	await process_frame
	DirAccess.remove_absolute(ProjectSettings.globalize_path(settings_path))

## Missing pictures and clips leave a complete reader-paced text page.
func _fallback() -> void:
	var fallback: Dictionary = StoryScene.load_scene("l01_l02")
	for shot: Dictionary in fallback["shots"]:
		shot["narration"] = "res://assets/story/voice/{locale}/missing.mp3"
	var player: ScenePlayer = await _start(fallback)
	_expect(not player._still_frame.visible and player._still.texture == null, "missing still falls back to the text page")
	_expect(player._panel.custom_minimum_size == Vector2(1180, 760), "text page keeps the opening's panel")
	_expect(not player._voiced and player._narration.stream == null, "missing narration leaves no clip")
	_expect(player._body.text.contains("You 3. Me 3.") and player._scroll.visible, "caption text is complete without audio")
	_expect(not player._captions.visible, "no caption switch without a voice clip")
	_expect(player._skip.text == tr("STORY_SKIP_SCENE") and player._mission_title.text == tr("STORY_L02_TITLE"), "scene keys label the page")
	_expect(player._progress.get_child_count() == 3, "progress shows one segment per shot")
	player._on_narration_finished()
	for frame: int in 4:
		await process_frame
	_expect(player.page == 0, "a text page never advances on its own")
	player.advance()
	_expect(player._speaker.visible and player._speaker.text == tr("STORY_SPEAKER_MARA"), "speaker label is shown with the line")
	_expect((player._progress.get_child(1) as ColorRect).color == MenuTheme.EMBER, "progress marks the current shot")
	player.free()

func _still_and_narration() -> void:
	var manifest: Dictionary = _scene([
		{"id": "ONE", "caption_key": "STORY_L01_L02_LEDGER", "image": STILL, "motion": {"kind": "zoom_in", "amount": 0.05},
			"narration": CLIP, "timing": "narration", "hold": 0.0},
		{"id": "TWO", "caption_key": "STORY_L01_L02_SHIFT", "speaker_key": "STORY_SPEAKER_MARA", "image": STILL,
			"motion": {"kind": "pan_left"}, "narration": CLIP, "timing": "narration"},
	])
	_expect(StoryScene.validation_error(manifest).is_empty(), "harness manifest is valid")
	var player: ScenePlayer = await _start(manifest)
	_expect(player._still_frame.visible and player._still.texture != null, "still is shown")
	_expect(player._still.texture_filter == CanvasItem.TEXTURE_FILTER_NEAREST, "still uses nearest filtering")
	_expect(player._panel.size_flags_vertical == Control.SIZE_SHRINK_END, "a still puts the caption in a band")
	_expect(player._voiced and player._narration.bus == &"Voice", "narration plays on the Voice bus")
	_expect(AudioServer.get_bus_index(&"Voice") >= 0, "the Voice bus exists")
	_expect(player._motion != null and player._motion.is_valid(), "the still drifts")
	var drift: Tween = player._motion
	_expect(player._captions.visible and player._scroll.visible, "captions show by default beside narration")
	await _key(KEY_C, true)
	await _key(KEY_C, false)
	_expect(not player.captions_enabled and not player._scroll.visible, "C hides captions while narration speaks")
	await _pad(JOY_BUTTON_Y)
	_expect(player.captions_enabled and player._scroll.visible, "controller Y restores captions")
	player._on_narration_finished()
	for frame: int in 4:
		await process_frame
	_expect(player.page == 1, "narration timing advances when the clip ends")
	_expect(player._motion == drift, "beats over the same still keep one drift")
	player.toggle_captions()
	_expect(not player._speaker.visible and not player._scroll.visible, "hidden captions hide the speaker during narration")
	player._on_narration_finished()
	_expect(player._speaker.visible and player._scroll.visible and not player._voiced, "completed speech restores text for the waiting reader even with captions disabled")
	for frame: int in 60:
		await process_frame
	_expect(player.page == 1 and completions == 0, "the last shot waits for the reader")
	player.toggle_captions()
	player.previous()
	_expect(player.page == 0 and player._auto_advance < 0.0, "back cancels a pending advance")
	var click: InputEventMouseButton = InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	player._on_still_input(click)
	_expect(player.page == 1, "clicking the still advances")
	player.advance()
	_expect(completions == 1 and player.finished and not player._narration.playing, "finishing stops narration and emits once")
	player.advance()
	player.finish()
	_expect(completions == 1, "completion never repeats")
	player.free()

	# Captions off in settings starts a voiced scene without captions.
	var preferences: LocalExceptionSettings = LocalExceptionSettings.for_tree(self)
	preferences.set_value("gameplay", "story_captions", false)
	preferences.save_to_disk()
	player = await _start(manifest)
	_expect(not player.captions_enabled and not player._scroll.visible, "the captions setting is honored")
	player.free()
	player = await _start(StoryScene.load_scene("l01_l02"))
	_expect(player._scroll.visible, "text-only shots show text even with captions off")
	player.free()
	preferences.set_value("gameplay", "story_captions", true)
	preferences.save_to_disk()

func _translated_narration() -> void:
	var original: String = TranslationServer.get_locale()
	var preferences: LocalExceptionSettings = LocalExceptionSettings.for_tree(self)
	var saved: bool = bool(preferences.get_value("gameplay", "story_captions"))
	preferences.set_value("gameplay", "story_captions", false)
	preferences.save_to_disk()
	for locale: String in ["pt_BR", "zh_CN", "es"]:
		# A language change keeps the current recording until the next shot.
		TranslationServer.set_locale("en")
		var player: ScenePlayer = await _start(StoryScene.load_scene("m04_arrival"))
		TranslationServer.set_locale(locale)
		await process_frame
		_expect(player._narration.playing and player._narration.stream.resource_path.contains("/en/"), "audible English fallback")
		var translated: String = tr("STORY_M04_ARRIVAL_HOME")
		_expect(not translated.contains("The same afternoon") and translated.length() > 30, "catalog supplies a translated line")
		_expect(player._body.is_visible_in_tree() and player._body.text == translated and player._scroll.size.y > 0, "translation visible during fallback")
		player.toggle_captions()
		_expect(player._captions.disabled and not player.captions_enabled and player._scroll.visible, "fallback pins text without changing the preference")
		await _capture("fallback_" + locale)
		TranslationServer.set_locale("en")
		await process_frame
		_expect(not player._scroll.visible and not player._captions.disabled, "matching voice restores the preference")
		TranslationServer.set_locale(locale)
		await process_frame
		_expect(player._body.is_visible_in_tree(), "changing language mid-clip restores the translation")
		player.advance()
		await process_frame
		var localized: String = "/%s/m04_arrival/market.mp3" % locale.get_slice("_", 0)
		_expect(player._narration.playing and player._narration.stream.resource_path.ends_with(localized), "next beat speaks the selected language")
		_expect(not player._scroll.visible and not player._captions.disabled, "local speech restores the saved caption choice")
		player.finish()
		player.finish()
		_expect(completions == 1 and not player._narration.playing, "skip releases the fallback exactly once")
		player.free()
	TranslationServer.set_locale(original)
	preferences.set_value("gameplay", "story_captions", saved)
	preferences.save_to_disk()

func _muted_narration() -> void:
	var preferences: LocalExceptionSettings = LocalExceptionSettings.for_tree(self)
	var manifest: Dictionary = StoryScene.load_scene("m04_arrival")
	_expect(not manifest.is_empty(), "committed narrated arrival exists")
	for bus: StringName in [&"Voice", &"Master"]:
		var index: int = AudioServer.get_bus_index(bus)
		var setting: String = "voice" if bus == &"Voice" else "master"
		var volume: float = float(preferences.get_value("audio", setting))
		for captions: bool in [false, true]:
			preferences.set_value("gameplay", "story_captions", captions)
			preferences.save_to_disk()
			preferences.set_value("audio", setting, 0.0)
			preferences.apply_audio()
			var player: ScenePlayer = await _start(manifest)
			_expect(player._scroll.visible and not player._voiced, "%s mute reveals story immediately" % bus)
			_expect(player._speaker.visible == not player._speaker.text.is_empty(), "muted speaker is visible when present")
			await _capture("%s-muted-captions-%s" % [bus, captions])
			player._process(120.0)
			player._on_narration_finished()
			_expect(player.page == 0 and player._auto_advance < 0.0, "silent clips never impose a deadline")
			preferences.set_value("audio", setting, volume)
			preferences.apply_audio()
			player._process(120.0)
			_expect(player.page == 0 and player._scroll.visible, "unmute preserves reader ownership")
			player.advance()
			_expect(player.page == 1, "Next still works")
			player.previous()
			_expect(player._voiced, "new audible shot restores narration")
			await _capture("%s-audible-captions-%s" % [bus, captions])
			AudioServer.set_bus_mute(index, true)
			player._process(0.0)
			_expect(player._scroll.visible and not player._narration.playing, "mid-clip mute uses text fallback")
			await _capture("%s-muted-during-clip-%s" % [bus, captions])
			AudioServer.set_bus_mute(index, false)
			player.advance()
			player.previous()
			player._on_narration_finished()
			_expect(player._auto_advance >= 0.0, "audible narration schedules its hold")
			AudioServer.set_bus_mute(index, true)
			player._process(120.0)
			_expect(player.page == 0 and player._auto_advance < 0.0, "mute cancels a pending hold")
			_expect(preferences.get_value("gameplay", "story_captions") == captions, "fallback preserves saved caption preference")
			player.finish()
			player.finish()
			_expect(completions == 1, "muted skip completes only once")
			player.free()
			AudioServer.set_bus_mute(index, false)
	preferences.set_value("gameplay", "story_captions", true)
	preferences.save_to_disk()

## Escape and B skip the whole scene; input never reaches what lies beneath.
func _skip_and_replay() -> void:
	var beneath: Beneath = Beneath.new()
	root.add_child(beneath)
	var player: ScenePlayer = await _start(StoryScene.load_scene("l01_l02"))
	await _key(KEY_PAGEDOWN, true)
	await _key(KEY_PAGEDOWN, false)
	await _key(KEY_SPACE, true)
	await _key(KEY_SPACE, false)
	_expect(beneath.heard == 0, "keys under a scene are consumed")
	await _key(KEY_ESCAPE, true)
	_expect(completions == 1 and player.finished, "Escape skips the whole scene")
	await _key(KEY_ESCAPE, false)
	_expect(beneath.heard == 0, "the skip key is consumed too")
	player.free()
	player = await _start(StoryScene.load_scene("l01_l02"))
	player.advance()
	await _pad(JOY_BUTTON_B)
	_expect(completions == 1 and beneath.heard == 0, "controller B skips and is consumed")
	player.free()
	# Replay is a fresh presenter from the same manifest.
	player = await _start(StoryScene.load_scene("l01_l02"))
	_expect(player.page == 0 and not player.finished and completions == 0, "replay starts at the first shot")
	player.free()
	beneath.free()

## A broken manifest hands back at once rather than holding the player.
func _broken_scene() -> void:
	var player: ScenePlayer = ScenePlayer.new({"format": 1.0, "id": "broken", "shots": []})
	var ended: Array[bool] = [false]
	player.completed.connect(func() -> void: ended[0] = true)
	root.add_child(player)
	await process_frame
	await process_frame
	_expect(ended[0] and player.finished, "an invalid scene completes instead of blocking")
	player.free()

## The campaign plays the between-level scene once, after the server departs.
## The manager stays outside the tree: this checks the hook, not a live match.
func _departure_hook() -> void:
	var manager: Node = load("res://scripts/game_manager.gd").new()
	var owned: LocalMatch = LocalMatch.new()
	manager.set("local_match", owned)
	manager.set("is_human_player", true)
	var departed: Dictionary = {"id": MissionState.ID, "phase": "departed"}
	manager.call("play_departure_scene", {"id": MissionState.ID, "phase": "reach_lift"})
	_expect(manager.get("interlude") == null, "no scene before departure")
	manager.call("play_departure_scene", {"id": MissionState.M02_ID, "phase": "departed"})
	_expect(manager.get("interlude") == null, "a mission without a scene plays nothing")
	manager.set("is_human_player", false)
	manager.call("play_departure_scene", departed)
	_expect(manager.get("interlude") == null, "spectators do not get the scene")
	manager.set("is_human_player", true)
	manager.call("play_departure_scene", departed)
	var interlude: ScenePlayer = manager.get("interlude") as ScenePlayer
	_expect(interlude != null and interlude.scene.get("id") == "l01_l02", "departure plays the next scene")
	_expect(bool(manager.call("_mission_controls_blocked")), "the scene blocks match controls")
	manager.set("pending_jump", true)
	interlude.finish()
	_expect(manager.get("interlude") == null and not bool(manager.get("pending_jump")), "finishing releases the scene and drops queued actions")
	manager.call("play_departure_scene", departed)
	_expect(manager.get("interlude") == null, "a repeated departure state does not replay the scene")
	manager.set("local_match", null)
	manager.free()
	owned.free()
