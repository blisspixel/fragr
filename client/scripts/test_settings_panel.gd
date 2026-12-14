extends SceneTree

var _failures: int = 0
var _closes: int = 0

## Exercise real player setup without randomly starting a long catalog track.
class QuietRadio extends "res://scripts/radio.gd":
	func load_catalog(_stations_text: String = "", _manifest_text: String = "") -> void:
		super.load_catalog("{\"stations\":[]}", "{\"entries\":{}}")

func _initialize() -> void:
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_settings_panel: " + message)

func _panel(preferences: LocalExceptionSettings) -> SettingsPanel:
	var panel: SettingsPanel = SettingsPanel.new()
	panel.preferences = preferences
	panel.closed.connect(func() -> void: _closes += 1)
	root.add_child(panel)
	return panel

func _run() -> void:
	var path: String = "user://test-panel-%d.cfg" % OS.get_process_id()
	var preferences: LocalExceptionSettings = LocalExceptionSettings.new(path)
	preferences.apply_audio()
	_check(is_equal_approx(db_to_linear(AudioServer.get_bus_volume_db(AudioServer.get_bus_index("Effects"))), 0.8), "fresh effects mix reaches its bus")
	_check(is_equal_approx(db_to_linear(AudioServer.get_bus_volume_db(AudioServer.get_bus_index("Radio"))), 0.8), "fresh music mix reaches its bus")
	preferences.set_value("profile", "name", "Keep this callsign")
	preferences.save_to_disk()
	var panel: SettingsPanel = _panel(preferences)
	_check(panel.current_page() == "CONTROLS" and panel.find_child("bind_fire_0", true, false) is Button, "settings open on the Controls page with its rebinding rows")
	panel.show_page("LOOK")
	(panel.find_child("mouse_sensitivity", true, false) as HSlider).value = 2.25
	(panel.find_child("invert_y", true, false) as Button).button_pressed = true
	panel.show_page("DISPLAY")
	(panel.find_child("vertical_fov", true, false) as HSlider).value = 85
	var cap: OptionButton = panel.find_child("fps_cap", true, false) as OptionButton
	cap.select(6)
	_check(cap.get_item_text(2) == "40 FPS" and cap.get_item_text(3) == "45 FPS", "handheld caps are directly selectable")
	cap.item_selected.emit(6)
	(panel.find_child("vsync", true, false) as Button).button_pressed = true
	var counter: OptionButton = panel.find_child("show_fps", true, false) as OptionButton
	_check(counter != null and counter.item_count == 3 and counter.get_item_text(0) == tr("SETTINGS_SHOW_FPS_OFF") and tr("SETTINGS_SHOW_FPS_OFF") != "SETTINGS_SHOW_FPS_OFF", "display page offers the three frame counter modes from the catalogue")
	counter.select(2)
	counter.item_selected.emit(2)
	var resolution: OptionButton = panel.find_child("resolution_height", true, false) as OptionButton
	resolution.select(1)
	resolution.item_selected.emit(1)
	panel.show_page("GRAPHICS")
	var quality: OptionButton = panel.find_child("quality", true, false) as OptionButton
	quality.select(2)
	quality.item_selected.emit(2)
	_check((panel.find_child("upscaling", true, false) as OptionButton).disabled == not RenderQuality.supports_fsr(RenderingServer.get_current_rendering_method()), "upscaling control reflects the active renderer")
	var pixels: OptionButton = panel.find_child("pixel_scale", true, false) as OptionButton
	_check(pixels != null and pixels.item_count == RenderQuality.PIXEL_TARGETS.size(), "world pixel control offers every pixel look")
	pixels.select(3)
	pixels.item_selected.emit(3)
	var dither: Button = panel.find_child("dither", true, false) as Button
	_check(dither != null and not dither.button_pressed, "palette dither starts off")
	dither.button_pressed = true
	_check(pixels.get_item_text(0) == tr("SETTINGS_PIXEL_OFF") and tr("SETTINGS_PIXEL_OFF") != "SETTINGS_PIXEL_OFF", "graphics labels come from the translation catalogue")
	panel.show_page("AUDIO")
	(panel.find_child("music", true, false) as HSlider).value = 0.0
	(panel.find_child("effects", true, false) as HSlider).value = 0.35
	panel.show_page("ACCESSIBILITY")
	var flashes: OptionButton = panel.find_child("screen_flashes", true, false) as OptionButton
	_check(flashes != null and flashes.item_count == 3 and flashes.selected == 1, "screen flashes defaults to Reduced (index 1)")
	flashes.select(0)
	flashes.item_selected.emit(0)
	var motion: Button = panel.find_child("reduced_motion", true, false) as Button
	_check(motion != null and not motion.button_pressed, "shared accessibility page exposes reduced motion, off by default")
	motion.button_pressed = true
	var hud_scale_slider: HSlider = panel.find_child("hud_scale", true, false) as HSlider
	_check(hud_scale_slider != null and is_equal_approx(hud_scale_slider.value, 100.0), "hud scale slider defaults to 100")
	hud_scale_slider.value = 125.0
	var text_size_opt: OptionButton = panel.find_child("text_size", true, false) as OptionButton
	_check(text_size_opt != null and text_size_opt.item_count == 2 and text_size_opt.selected == 0, "text size defaults to Standard")
	text_size_opt.select(1)
	text_size_opt.item_selected.emit(1)
	var team_colours_opt: OptionButton = panel.find_child("team_colours", true, false) as OptionButton
	_check(team_colours_opt != null and team_colours_opt.item_count == 3 and team_colours_opt.selected == 0, "team colours defaults to Standard, with the red-green safe choice offered")
	team_colours_opt.select(1)
	team_colours_opt.item_selected.emit(1)
	_check(preferences.fov() == 75, "draft must not change active preferences")
	panel.save()
	_check(_closes == 1, "successful save closes the panel")
	var loaded: LocalExceptionSettings = LocalExceptionSettings.new(path)
	loaded.load_from_disk()
	_check(loaded.fov() == 85 and loaded.get_value("video", "fps_cap") == 120, "display settings survive a fresh store")
	_check(loaded.get_value("video", "vsync") == true, "VSync survives a fresh store")
	_check(loaded.screen_flashes() == 0, "screen flashes choice survives the shared draft save")
	_check(loaded.reduced_motion() == true, "accessibility choice survives the shared draft save")
	_check(loaded.hud_scale() == 125, "hud scale choice survives the shared draft save")
	_check(loaded.text_size() == 1, "text size choice survives the shared draft save")
	_check(loaded.team_colours() == 1, "team colours choice survives the shared draft save")
	_check(loaded.get_value("video", "show_fps") == 2, "the frame counter mode survives a fresh store")
	_check(loaded.get_value("controls", "mouse_sensitivity") == 2.25 and loaded.get_value("controls", "invert_y") == true, "control settings survive a fresh store")
	_check(loaded.player_name() == "Keep this callsign", "settings save preserves the profile")
	_check(loaded.get_value("video", "quality") == 2 and loaded.get_value("video", "resolution_height") == 720, "menu resolution and quality choices survive a fresh store")
	_check(loaded.get_value("video", "pixel_scale") == 3 and loaded.get_value("video", "dither") == true, "world pixel and dither choices survive a fresh store")
	panel.free()
	panel = _panel(preferences)
	panel.show_page("LOOK")
	(panel.find_child("mouse_sensitivity", true, false) as HSlider).value = 7.0
	panel.show_page("GRAPHICS")
	(panel.find_child("quality", true, false) as OptionButton).item_selected.emit(0)
	panel.cancel()
	loaded.load_from_disk()
	_check(preferences.get_value("controls", "mouse_sensitivity") == 2.25 and loaded.get_value("controls", "mouse_sensitivity") == 2.25, "Cancel preserves both active and saved preferences")
	_check(loaded.get_value("video", "quality") == 2, "Cancel preserves saved graphics choices")
	_check(loaded.pinned("resolution_height") and not loaded.pinned("quality"), "a changed resolution is pinned; an untouched tier is not")
	panel.free()
	panel = _panel(preferences)
	panel.show_page("GRAPHICS")
	for row: String in ["auto", "target_fps", "render_scale", "governor", "reset_auto"]:
		_check(panel.find_child(row, true, false) != null, "the Graphics page has " + row)
	_check((panel.find_child("quality", true, false) as OptionButton).item_count == 5, "five tiers are offered")
	var targets: OptionButton = panel.find_child("target_fps", true, false) as OptionButton
	_check(targets.get_item_text(1) == "Steam Deck" and targets.get_item_text(2).begins_with("Steam Machine"), "named handheld and TV targets")
	targets.item_selected.emit(2)
	(panel.find_child("quality", true, false) as OptionButton).item_selected.emit(3)
	panel.save()
	loaded.load_from_disk()
	_check(loaded.get_value("video", "quality") == RenderQuality.HIGH and loaded.pinned("quality"), "choosing a tier by hand pins it")
	_check(loaded.get_value("video", "target_fps") == LocalExceptionSettings.TARGET_MACHINE, "Steam Machine target survives reload")
	panel.free()
	panel = _panel(preferences)
	panel.show_page("GRAPHICS")
	(panel.find_child("reset_auto", true, false) as Button).pressed.emit()
	panel.save()
	loaded.load_from_disk()
	_check((loaded.get_value("video", "pinned") as Array).is_empty() and bool(loaded.get_value("video", "auto")), "Reset to auto clears every pin")
	panel.free()

	var bad: LocalExceptionSettings = LocalExceptionSettings.new("user://missing-directory-%d/settings.cfg" % OS.get_process_id())
	panel = _panel(bad)
	panel.show_page("LOOK")
	(panel.find_child("mouse_sensitivity", true, false) as HSlider).value = 4.0
	panel.save()
	_check(_closes == 4 and bad.get_value("controls", "mouse_sensitivity") == 1.5, "failed save must not close or apply")
	var note: Label = panel.get("_note")
	_check(note.text.begins_with("SAVE FAILED"), "write failure stays visible")
	panel.free()

	# The saved values drive the actual camera and audio buses, not only the store.
	var camera: Node3D = load("res://scripts/spectator_cam.gd").new()
	var lens: Camera3D = Camera3D.new()
	lens.name = "Camera3D"
	camera.add_child(lens)
	camera.apply_preferences(loaded)
	_check(lens.fov == 85 and lens.keep_aspect == Camera3D.KEEP_HEIGHT, "saved FOV reaches the camera in vertical units")
	_check(camera.mouse_sensitivity == 2.25 and camera.invert_y, "saved aim values reach the camera")
	loaded.set_value("accessibility", "reduced_motion", false)
	camera.apply_preferences(loaded)
	camera.camera_punch()
	_check(camera.camera_shake_intensity > 0.0, "ordinary camera feedback is active")
	loaded.set_value("accessibility", "reduced_motion", true)
	camera.apply_preferences(loaded)
	_check(camera.camera_shake_intensity == 0.0 and camera.camera_zoom_offset == 0.0, "reduced motion cancels active shake and zoom kick")
	camera.camera_punch()
	var followed: Node3D = Node3D.new()
	camera.available_targets = [followed]
	camera.cycle_next_target()
	_check(camera.camera_shake_intensity == 0.0 and camera.camera_zoom_offset == 0.0 and lens.fov == 85, "manual/automatic target cycle stays available without decorative motion or lost FOV")
	followed.free()
	camera.free()
	loaded.apply()
	var radio: int = AudioServer.get_bus_index("Radio")
	var effects: int = AudioServer.get_bus_index("Effects")
	_check(radio > 0 and effects > 0, "mix buses must exist")
	_check(AudioServer.is_bus_mute(radio), "zero radio volume must mute the radio bus")
	_check(is_equal_approx(db_to_linear(AudioServer.get_bus_volume_db(effects)), 0.35), "custom effects volume survives defaults and reaches its bus")
	_check(Engine.max_fps == 120, "saved frame cap reaches the engine")
	var pawn: Node = load("res://scenes/player.tscn").instantiate()
	_check(pawn.get_node("FireSound").bus == &"Effects" and pawn.get_node("HitSound").bus == &"Effects", "weapon and hit players route to effects")
	pawn.free()
	var radio_node: Node = QuietRadio.new()
	root.add_child(radio_node)
	_check(radio_node.player.bus == &"Radio", "radio playback routes to its bus")
	radio_node.free()

	var console: LocalExceptionConsole = LocalExceptionConsole.new()
	console.preferences = preferences
	console.run("sens 3.25")
	loaded.load_from_disk()
	_check(loaded.get_value("controls", "mouse_sensitivity") == 3.25, "console uses the persistent settings store")
	console.run("sens 2oops")
	console.run("sens nan")
	_check(preferences.get_value("controls", "mouse_sensitivity") == 3.25, "console rejects malformed numbers")
	console.free()
	var match_menu: PauseMenu = PauseMenu.new()
	match_menu.preferences = preferences
	root.add_child(match_menu)
	match_menu.open()
	await process_frame
	match_menu.show_settings()
	_check(match_menu.get("_settings_panel") is SettingsPanel, "match menu uses the same settings panel")
	match_menu.toggle()
	_check(match_menu.is_open() and match_menu.get("_settings_panel") == null, "Escape returns to the match menu before resuming")
	match_menu.close()
	match_menu.free()
	Engine.max_fps = 0
	LocalExceptionSettings.new().apply_audio()
	DirAccess.remove_absolute(path)
	await process_frame
	if _failures == 0:
		print("test_settings_panel: PASS save/cancel, failed write, runtime readers, console, match menu")
	quit(0 if _failures == 0 else 1)
