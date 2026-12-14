class_name ScenePlayer
extends CanvasLayer

## Plays one story scene manifest (see StoryScene): a pixel still per shot with a
## subtle pan or zoom, a keyed caption, optional narration on the Voice bus and
## optional music and ambience beds. A shot without a loadable picture becomes
## the reader-paced text page; a shot without loadable narration waits for the
## reader. Completion is a request, never mission authority.
signal completed

## Seconds a reader-paced still drifts for; a narrated still drifts for its clip.
const DRIFT_SECONDS: float = 14.0
const DEFAULT_MOTION: float = 0.06
const DEFAULT_HOLD: float = 0.8
const VOICE_BUS: StringName = &"Voice"
const MUSIC_BUS: StringName = &"Radio"
const AMBIENCE_BUS: StringName = &"Effects"

var scene: Dictionary = {}
var page: int = 0
var finished: bool = false
## Captions hide only while narration is actually speaking; text-only shots always show.
var captions_enabled: bool = true
var reduced_motion: bool = false
var _title: Label
var _speaker: Label
var _body: Label
var _page_number: Label
var _mission_title: Label
var _back: Button
var _next: Button
var _skip: Button
var _captions: Button
var _scroll: ScrollContainer
var _scroll_hint: Label
var _panel: PanelContainer
var _progress: HBoxContainer
var _still_frame: Control
var _still: TextureRect
var _narration: AudioStreamPlayer
var _music: AudioStreamPlayer
var _ambience: AudioStreamPlayer
var _motion: Tween
## Seconds left before a narrated shot advances itself; negative when idle.
var _auto_advance: float = -1.0
var _voiced: bool = false
## Once a shot loses audible narration, only its reader may advance it.
var _reader_paced: bool = false
var _still_path: String = ""
## The loaded settings, so a score cue follows the Campaign score setting and take.
var _preferences: LocalExceptionSettings = null

func _init(manifest: Dictionary = {}) -> void:
	scene = manifest

func shots() -> Array:
	return scene.get("shots", [])

func shot() -> Dictionary:
	return shots()[page]

func _ready() -> void:
	layer = 110
	MouseCapture.release()
	var reason: String = StoryScene.validation_error(scene)
	if not reason.is_empty():
		# A broken scene must never hold the player: report it and hand back.
		push_warning("scene_player: " + reason)
		finish.call_deferred()
		return
	var preferences: LocalExceptionSettings = LocalExceptionSettings.for_tree(get_tree())
	preferences.load_from_disk()
	_preferences = preferences
	captions_enabled = bool(preferences.get_value("gameplay", "story_captions"))
	reduced_motion = bool(preferences.get_value("accessibility", "reduced_motion"))
	var backdrop: MenuBackdrop = MenuBackdrop.new()
	backdrop.theme_context = MenuTheme.Context.GAMEPLAY
	backdrop.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(backdrop)
	var opening: bool = scene["id"] == "opening"
	if opening:
		var matte: ColorRect = ColorRect.new()
		matte.color = MenuTheme.INK
		matte.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		matte.mouse_filter = Control.MOUSE_FILTER_IGNORE
		add_child(matte)
	_still_frame = Control.new()
	_still_frame.clip_contents = true
	_still_frame.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_still_frame.gui_input.connect(_on_still_input)
	add_child(_still_frame)
	_still = TextureRect.new()
	_still.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_still.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	if opening:
		# The reader's finger, saved book and family's photo sit below the
		# faces. Give the prologue its own stage above the subtitle band.
		_still_frame.offset_bottom = -360
		_still.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	_still.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_still.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_still.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_still_frame.add_child(_still)
	var frame: MarginContainer = MarginContainer.new()
	frame.theme = MenuTheme.build(MenuTheme.Context.GAMEPLAY)
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	for side: String in ["left", "right"]:
		frame.add_theme_constant_override("margin_" + side, 100)
	for side: String in ["top", "bottom"]:
		frame.add_theme_constant_override("margin_" + side, 18 if opening else 64)
	add_child(frame)
	_panel = PanelContainer.new()
	_panel.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	frame.add_child(_panel)
	var inset: MarginContainer = MarginContainer.new()
	for side: String in ["left", "right", "top", "bottom"]:
		inset.add_theme_constant_override("margin_" + side, 18 if opening else 30)
	_panel.add_child(inset)
	var column: VBoxContainer = VBoxContainer.new()
	column.add_theme_constant_override("separation", 12 if opening else 22)
	inset.add_child(column)
	var heading: HBoxContainer = HBoxContainer.new()
	heading.add_theme_constant_override("separation", 18)
	column.add_child(heading)
	_mission_title = _label(MenuTheme.BODY)
	_mission_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_mission_title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	heading.add_child(_mission_title)
	_progress = HBoxContainer.new()
	_progress.add_theme_constant_override("separation", 6)
	_progress.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	for _index: int in shots().size():
		var segment: ColorRect = ColorRect.new()
		segment.custom_minimum_size = Vector2(22, 8)
		segment.mouse_filter = Control.MOUSE_FILTER_IGNORE
		_progress.add_child(segment)
	heading.add_child(_progress)
	_page_number = _label(MenuTheme.BODY)
	heading.add_child(_page_number)
	_title = _label(MenuTheme.LARGE)
	_title.add_theme_font_override("font", MenuTheme.DISPLAY_FONT)
	_title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_title.add_theme_color_override("font_color", MenuTheme.EMBER)
	if opening:
		_mission_title.hide()
		_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		heading.add_child(_title)
		heading.move_child(_title, 0)
	else:
		column.add_child(_title)
	var rule: ColorRect = ColorRect.new()
	rule.color = MenuTheme.BORDER
	rule.custom_minimum_size.y = 4
	column.add_child(rule)
	_speaker = _label(MenuTheme.BODY)
	_speaker.add_theme_color_override("font_color", MenuTheme.EMBER)
	column.add_child(_speaker)
	_scroll = ScrollContainer.new()
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_scroll.follow_focus = true
	column.add_child(_scroll)
	_body = _label(MenuTheme.BODY)
	_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_body.add_theme_constant_override("line_spacing", 10)
	_scroll.add_child(_body)
	_scroll_hint = _label(MenuTheme.BODY)
	column.add_child(_scroll_hint)
	_body.resized.connect(_update_scroll_hint)
	_scroll.resized.connect(_update_scroll_hint)
	var controls: HBoxContainer = HBoxContainer.new()
	controls.add_theme_constant_override("separation", 18)
	column.add_child(controls)
	_back = _button(controls, previous)
	_skip = _button(controls, finish)
	_captions = _button(controls, toggle_captions)
	# Text-only scenes keep the plain page; the switch appears once a clip exists.
	_captions.visible = _scene_has_voice()
	var spacer: Control = Control.new()
	spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	controls.add_child(spacer)
	_next = _button(controls, advance)
	_narration = _player(VOICE_BUS)
	# Leave headroom for decoded speech peaks before the bus mix.
	_narration.volume_db = -1.0
	_narration.finished.connect(_on_narration_finished)
	_music = _bed("music", MUSIC_BUS)
	_ambience = _bed("ambience", AMBIENCE_BUS)
	_enter_shot()
	_next.grab_focus.call_deferred()

func _label(font_size: int) -> Label:
	var label: Label = Label.new()
	label.add_theme_font_size_override("font_size", font_size)
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return label

func _button(parent: Control, callback: Callable) -> Button:
	var button: Button = Button.new()
	button.custom_minimum_size = Vector2(180, 62)
	button.pressed.connect(callback)
	parent.add_child(button)
	return button

func _player(bus: StringName) -> AudioStreamPlayer:
	var player: AudioStreamPlayer = AudioStreamPlayer.new()
	player.bus = bus if AudioServer.get_bus_index(bus) >= 0 else &"Master"
	add_child(player)
	return player

## A bed plays under the whole scene. A missing file is silence, not an error.
func _bed(key: String, bus: StringName) -> AudioStreamPlayer:
	if not scene.get(key) is Dictionary:
		return null
	var bed: Dictionary = scene[key]
	# A campaign score cue plays the chosen take, and nothing with the score off.
	var path: String = CampaignScore.scene_music_path(str(bed["path"]), _preferences) if key == "music" else str(bed["path"])
	var stream: AudioStream = _stream(path)
	if stream == null:
		return null
	var player: AudioStreamPlayer = _player(bus)
	player.stream = stream
	player.volume_db = float(bed.get("volume_db", -8.0))
	if key == "music":
		player.volume_db += CampaignScore.gain_for_path(path, CampaignScore.shipped_slots())
	player.play()
	return player

static func _stream(path: String) -> AudioStream:
	if path.is_empty() or not ResourceLoader.exists(path):
		return null
	return load(path) as AudioStream

static func _texture(path: String) -> Texture2D:
	if path.is_empty() or not ResourceLoader.exists(path):
		return null
	return load(path) as Texture2D

func _scene_has_voice() -> bool:
	for candidate: Dictionary in shots():
		if not StoryScene.narration_path(candidate).is_empty():
			return true
	return false

func _notification(what: int) -> void:
	if what == NOTIFICATION_TRANSLATION_CHANGED:
		_refresh()

## Picture, motion and sound for the current shot. Text lives in _refresh so a
## locale change never restarts a clip.
func _enter_shot() -> void:
	_auto_advance = -1.0
	var current: Dictionary = shot()
	var path: String = str(current.get("image", ""))
	var texture: Texture2D = _texture(path)
	# Several beats over one key image keep drifting instead of snapping back.
	var same_still: bool = texture != null and path == _still_path
	_still_path = path if texture != null else ""
	_still.texture = texture
	_still_frame.visible = texture != null
	_layout(texture != null)
	_stop_audio(_narration)
	_narration.stream = _stream(StoryScene.narration_path(current))
	_reader_paced = _narration.stream == null or not _voice_audible()
	_voiced = not _reader_paced
	if _voiced:
		_narration.play()
	if not same_still:
		_start_motion(current, texture != null)
	_refresh()

## Text pages keep the original centered panel; a still gets a caption band.
func _layout(has_still: bool) -> void:
	if has_still:
		# Tern stands at the right edge of the pier on the arrival page.
		var pier: bool = scene["id"] == StoryScene.BEFORE_MISSION[MissionState.STILL_HERE_ID]
		_panel.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN if pier else Control.SIZE_SHRINK_CENTER
		_panel.custom_minimum_size = Vector2(900 if pier else 1180, 0)
		if scene["id"] == "opening":
			_panel.custom_minimum_size = Vector2(1710, 300)
		_panel.size_flags_vertical = Control.SIZE_SHRINK_END
		_panel.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BORDER))
		_title.add_theme_font_size_override("font_size", MenuTheme.DISPLAY_SMALL)
		# Reserve up to two paragraphs. Short captions leave the art visible.
		_scroll.custom_minimum_size.y = 64.0
	else:
		_panel.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		_panel.custom_minimum_size = Vector2(1180, 760)
		_panel.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		_panel.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BORDER))
		_title.add_theme_font_size_override("font_size", MenuTheme.LARGE)
		_scroll.custom_minimum_size.y = 0

## Ken Burns, kept subtle: at most a few percent of drift, eased, never a cut.
func apply_preferences(preferences: LocalExceptionSettings) -> void:
	captions_enabled = bool(preferences.get_value("gameplay", "story_captions"))
	reduced_motion = bool(preferences.get_value("accessibility", "reduced_motion"))
	if reduced_motion and _still != null:
		_stop_motion()
	if _body != null:
		_refresh()

func _stop_motion() -> void:
	if _motion != null:
		_motion.kill()
		_motion = null
	_still.scale = Vector2.ONE
	_still.position = Vector2.ZERO

func _start_motion(current: Dictionary, has_still: bool) -> void:
	_stop_motion()
	var motion: Dictionary = current.get("motion", {})
	var kind: String = str(motion.get("kind", "none"))
	if reduced_motion or not has_still or kind == "none":
		return
	var amount: float = float(motion.get("amount", DEFAULT_MOTION))
	var size: Vector2 = _still_frame.size if _still_frame.size != Vector2.ZERO else get_viewport().get_visible_rect().size
	_still.pivot_offset = size / 2.0
	var start_scale: float = 1.0 + amount
	var end_scale: float = 1.0 + amount
	var drift: Vector2 = Vector2.ZERO
	match kind:
		"zoom_in":
			start_scale = 1.0
		"zoom_out":
			end_scale = 1.0
		"pan_left":
			drift = Vector2(-1, 0)
		"pan_right":
			drift = Vector2(1, 0)
		"pan_up":
			drift = Vector2(0, -1)
		"pan_down":
			drift = Vector2(0, 1)
	var travel: Vector2 = drift * size * amount * 0.5
	_still.scale = Vector2.ONE * start_scale
	_still.position = -travel
	var seconds: float = DRIFT_SECONDS
	if _voiced:
		seconds = maxf(_narration.stream.get_length() + float(current.get("hold", DEFAULT_HOLD)), 2.0)
	_motion = create_tween().set_parallel().set_trans(Tween.TRANS_SINE).set_ease(Tween.EASE_IN_OUT)
	_motion.tween_property(_still, "scale", Vector2.ONE * end_scale, seconds)
	_motion.tween_property(_still, "position", travel, seconds)

## The language can change during playback. Compare the clip actually
## playing with the selected language without restarting narration.
func _foreign_voice() -> bool:
	if not _voiced or _narration == null or _narration.stream == null:
		return false
	var template: String = str(shot().get("narration", ""))
	if not template.contains("{locale}"):
		return false
	var locale: String = TranslationServer.get_locale()
	var path: String = _narration.stream.resource_path
	return path != template.replace("{locale}", locale) and path != template.replace("{locale}", locale.get_slice("_", 0))

func _refresh() -> void:
	if _title == null or finished:
		return
	var current: Dictionary = shot()
	var total: int = shots().size()
	_mission_title.text = tr(scene["title_key"]) if scene.has("title_key") else ""
	_title.text = tr(current["title_key"]) if current.has("title_key") else ""
	_title.visible = not _title.text.is_empty()
	_speaker.text = tr(current["speaker_key"]) if current.has("speaker_key") else ""
	_body.text = tr(current["caption_key"])
	var pinned: bool = _foreign_voice()
	var show_caption: bool = captions_enabled or not _voiced or pinned
	_speaker.visible = show_caption and not _speaker.text.is_empty()
	_scroll.visible = show_caption
	_page_number.text = tr("STORY_PAGE").format({"current": page + 1, "total": total})
	for index: int in _progress.get_child_count():
		var segment: ColorRect = _progress.get_child(index) as ColorRect
		segment.color = MenuTheme.EMBER if index == page else (MenuTheme.BORDER if index < page else MenuTheme.SURFACE)
	_back.text = tr("STORY_BACK")
	_back.disabled = page == 0
	_next.text = tr("STORY_FINISH" if page == total - 1 else "STORY_NEXT")
	_skip.text = tr(scene.get("skip_key", "STORY_SKIP"))
	_captions.disabled = pinned
	_captions.text = tr("STORY_CAPTIONS_ON" if captions_enabled or pinned else "STORY_CAPTIONS_OFF")
	_scroll_hint.text = tr("STORY_SCROLL_HINT")
	_scroll.scroll_vertical = 0
	_update_scroll_hint()

func _update_scroll_hint() -> void:
	if _still_frame.visible and _scroll.visible:
		_scroll.custom_minimum_size.y = clampf(_body.get_combined_minimum_size().y, 64.0, 236.0)
	_scroll_hint.visible = _scroll.visible and _body.size.y > _scroll.size.y

func previous() -> void:
	if finished or page == 0:
		return
	page -= 1
	_enter_shot()
	if page == 0:
		_next.grab_focus()

func advance() -> void:
	if finished:
		return
	if page == shots().size() - 1:
		finish()
	else:
		page += 1
		_enter_shot()

func _stop_audio(player: AudioStreamPlayer) -> void:
	# The mixer can retain a decoder past stop, even after the scene is gone.
	if is_inside_tree() and player.has_stream_playback():
		ClientRetirement.for_tree(get_tree()).track_audio(player)
	player.stop()

func finish() -> void:
	if finished:
		return
	finished = true
	_auto_advance = -1.0
	for player: AudioStreamPlayer in [_narration, _music, _ambience]:
		if player != null:
			_stop_audio(player)
	if _motion != null:
		_motion.kill()
	completed.emit()

func toggle_captions() -> void:
	if _foreign_voice():
		return
	captions_enabled = not captions_enabled
	_refresh()

## Narration timing advances once the clip ends, after a short hold. The last
## shot never finishes on its own: leaving the scene is always the reader's call.
func _on_narration_finished() -> void:
	if finished or _reader_paced:
		return
	if not _voice_audible():
		_use_text_fallback()
		return
	_voiced = false
	_refresh()
	if shot().get("timing", "reader") != "narration" or page == shots().size() - 1:
		return
	_auto_advance = float(shot().get("hold", DEFAULT_HOLD))

func _process(delta: float) -> void:
	if not finished and not _reader_paced and _narration != null and not _voice_audible():
		_use_text_fallback()
	if _auto_advance < 0.0 or finished:
		return
	_auto_advance -= delta
	if _auto_advance < 0.0:
		advance()

static func _voice_audible() -> bool:
	var index: int = AudioServer.get_bus_index(VOICE_BUS)
	for step: int in AudioServer.bus_count:
		if index < 0 or AudioServer.is_bus_mute(index) or AudioServer.get_bus_volume_linear(index) <= 0.0:
			return false
		if index == 0:
			return true
		index = AudioServer.get_bus_index(AudioServer.get_bus_send(index))
	return false

func _use_text_fallback() -> void:
	_reader_paced = true
	_voiced = false
	_auto_advance = -1.0
	_stop_audio(_narration)
	_refresh()

func _on_still_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and (event as InputEventMouseButton).pressed and (event as InputEventMouseButton).button_index == MOUSE_BUTTON_LEFT:
		_still_frame.accept_event()
		advance()

func _input(event: InputEvent) -> void:
	if event.is_action_pressed("ui_cancel"):
		get_viewport().set_input_as_handled()
		finish()

func _unhandled_input(event: InputEvent) -> void:
	if event.is_pressed() and _scroll != null:
		var down: bool = event.is_action("ui_page_down") or (event is InputEventJoypadButton and event.button_index == JOY_BUTTON_RIGHT_SHOULDER)
		var up: bool = event.is_action("ui_page_up") or (event is InputEventJoypadButton and event.button_index == JOY_BUTTON_LEFT_SHOULDER)
		if down or up:
			_scroll.scroll_vertical += int(_scroll.size.y * 0.8) * (1 if down else -1)
		var caption_key: bool = (event is InputEventKey and (event as InputEventKey).physical_keycode == KEY_C) \
			or (event is InputEventJoypadButton and event.button_index == JOY_BUTTON_Y)
		if caption_key and _captions.visible and not event.is_echo():
			toggle_captions()
	# Menu/console shortcuts beneath the story must not react to its input.
	get_viewport().set_input_as_handled()
