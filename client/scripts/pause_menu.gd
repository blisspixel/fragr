extends CanvasLayer
class_name PauseMenu

## Escape opens the match menu. The server has no pause command yet, including
## solo sessions. Keep snapshots flowing and neutralize input in game_manager.

signal resume_requested
signal watch_requested
signal leave_requested
signal stop_server_requested

var _open: bool = false
var _panel: Panel = null
var _column: VBoxContainer = null
var _title: Label = null
var _note: Label = null
var _resume_button: Button = null
var _watch_button: Button
var _settings_button: Button = null
var _audio_button: Button = null
var _leave_button: Button = null
var _stop_server_button: Button = null
var _quit_button: Button = null
var _music_header: Label = null
var _music_volume_label: Label = null
var _score_label: Label = null
var _announcer_label: Label = null
var _announcer_volume_label: Label = null
## True only for the owned local campaign. Arena and joined servers keep the live-match note.
var local_campaign: bool = false
## A development mission keeps no run, so leaving never promises a save.
var development_mission: bool = false
## Still Here keeps no save of its own: leaving loses nothing.
var epilogue: bool = false
var hosting_server: bool = false
var preferences: LocalExceptionSettings
var _settings_panel: SettingsPanel
var _settings_frame: PanelContainer
var _centre: CenterContainer
var _hint: Label
## The match radio, when there is one. Buttons call the same methods as the
## shortcuts, and every label reads `radio.now_playing()`.
var radio: Node = null
var _music_box: VBoxContainer
var _music_station: Label
var _music_title: Label
var _music_buttons: Dictionary = {}
var _music_volume: HSlider
var _music_volume_note: Label
## Settings > Audio > Announcer, here too so the Host can be quieted mid-match.
var _announcer_mode: OptionButton
var _announcer_volume: HSlider
## Menu audio changes are heard at once and written on drag end or close.
## Only the keys this menu owns are copied, so the Audio page keeps the rest.
const MENU_AUDIO_KEYS: Array[String] = ["music", "announcer", "announcer_volume"]
var _audio_draft: LocalExceptionSettings = null
var _music_revision: int = -1
## The campaign score, when this is a campaign: On or Off and the A or B take
## for this level and for the last story cue, switched live.
var score: CampaignScore = null
var _score_row: HBoxContainer
var _score_toggle: Button
var _score_take: Button
## Footstep take A or B while both generated sets ship (Footsteps.take).
var _footsteps_take: Button
var _cue_take: Button

func _ready() -> void:
	layer = 100
	process_mode = Node.PROCESS_MODE_ALWAYS
	MenuFocus.attach(self)
	_build()
	visible = false

func _build() -> void:
	var veil: ColorRect = ColorRect.new()
	veil.color = MenuTheme.alpha(MenuTheme.INK, 0.75)
	veil.anchor_right = 1.0
	veil.anchor_bottom = 1.0
	veil.mouse_filter = Control.MOUSE_FILTER_STOP
	add_child(veil)

	var centre: CenterContainer = CenterContainer.new()
	centre.theme = MenuTheme.build(MenuTheme.Context.GAMEPLAY)
	centre.anchor_right = 1.0
	centre.anchor_bottom = 1.0
	_centre = centre
	add_child(centre)

	_panel = Panel.new()
	_panel.add_theme_stylebox_override("panel", MenuTheme.panel())
	_panel.custom_minimum_size = Vector2(700.0, 430.0)
	centre.add_child(_panel)

	var scroll: ScrollContainer = ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.follow_focus = true
	scroll.anchor_right = 1.0
	scroll.anchor_bottom = 1.0
	scroll.offset_left = 24.0
	scroll.offset_top = 24.0
	scroll.offset_right = -24.0
	scroll.offset_bottom = -24.0
	_panel.add_child(scroll)

	_column = VBoxContainer.new()
	_column.add_theme_constant_override("separation", 10)
	_column.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(_column)

	var title: Label = Label.new()
	_title = title
	title.text = tr("MENU_MATCH_TITLE")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_column.add_child(title)

	_note = Label.new()
	_note.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_note.custom_minimum_size = Vector2(640.0, 0.0)
	_note.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_note.add_theme_color_override("font_color", MenuTheme.EMBER)
	_column.add_child(_note)

	_resume_button = _add_button(tr("MENU_RESUME"), func() -> void: close())
	_watch_button = _add_button(tr("MENU_RETURN_TO_WATCHING"), func() -> void:
		close()
		watch_requested.emit()
	)
	_watch_button.name = "ReturnToWatching"
	_watch_button.visible = false
	var settings_row: HBoxContainer = HBoxContainer.new()
	settings_row.add_theme_constant_override("separation", 8)
	_column.add_child(settings_row)
	_settings_button = _add_button(tr("MENU_SETTINGS"), show_settings, settings_row)
	var audio_button: Button = _add_button(tr("SETTINGS_TAB_AUDIO"), show_settings.bind("AUDIO"), settings_row)
	_audio_button = audio_button
	audio_button.name = "AudioSettings"
	_leave_button = _add_button(tr("MENU_LEAVE_MATCH"), func() -> void:
		close()
		leave_requested.emit()
	)
	if hosting_server:
		_stop_server_button = _add_button(tr("HOST_STOP"), func() -> void:
			close()
			stop_server_requested.emit())
	_quit_button = _add_button(tr("MENU_QUIT_DESKTOP"), func() -> void: ClientRetirement.for_tree(get_tree()).request_quit())
	_build_music()

	var hint: Label = Label.new()
	_hint = hint
	hint.text = InputGlyphs.plain(tr("MENU_PAUSE_HINT"))
	hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	hint.add_theme_font_size_override("font_size", MenuTheme.BODY)
	hint.add_theme_color_override("font_color", MenuTheme.BONE)
	_column.add_child(hint)

	var spacer: Control = Control.new()
	spacer.custom_minimum_size = Vector2(0.0, 16.0)
	_column.add_child(spacer)

func set_watch_available(available: bool) -> void:
	_watch_button.visible = available
	if _open:
		_fit_panel()

func _add_button(text: String, handler: Callable, row: Container = null) -> Button:
	var b: Button = Button.new()
	b.text = text
	b.custom_minimum_size = Vector2(0.0, 42.0)
	b.pressed.connect(handler)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	(row if row != null else _column).add_child(b)
	return b

## The panel is not a container, so grow it to the column it holds without overflowing 720p.
func _fit_panel() -> void:
	var content: Vector2 = _column.get_combined_minimum_size()
	var max_height: float = 672.0
	if get_viewport() != null:
		var view_y: float = get_viewport().get_visible_rect().size.y
		if view_y > 0.0:
			max_height = maxf(320.0, view_y - 48.0)
	_panel.custom_minimum_size = Vector2(maxf(700.0, content.x + 48.0), minf(maxf(430.0, content.y + 48.0), max_height))

## --- Music / Radio ------------------------------------------------------------

func _build_music() -> void:
	_music_box = VBoxContainer.new()
	_music_box.name = "Music"
	_music_box.add_theme_constant_override("separation", 6)
	_column.add_child(_music_box)
	var header: Label = Label.new()
	_music_header = header
	header.text = tr("MENU_MUSIC_HEADER")
	header.add_theme_font_size_override("font_size", MenuTheme.BODY)
	header.add_theme_color_override("font_color", MenuTheme.EMBER)
	_music_box.add_child(header)
	_music_station = _music_line("Station")
	_music_title = _music_line("Title")
	var grid: GridContainer = GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 6)
	_music_box.add_child(grid)
	for entry: Array in [["Prev", "radio_prev_station"], ["Next", "radio_next_station"], ["Skip", "radio_next_track"], ["Power", "radio_toggle"]]:
		var button: Button = Button.new()
		button.name = "Radio" + str(entry[0])
		button.custom_minimum_size = Vector2(316.0, 42.0)
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.pressed.connect(_on_music_button.bind(str(entry[1])))
		grid.add_child(button)
		_music_buttons[str(entry[1])] = button
	var volume_row: HBoxContainer = HBoxContainer.new()
	volume_row.add_theme_constant_override("separation", 12)
	_music_box.add_child(volume_row)
	var volume_label: Label = Label.new()
	_music_volume_label = volume_label
	volume_label.text = tr("MENU_MUSIC_VOLUME")
	volume_label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	volume_row.add_child(volume_label)
	_music_volume = HSlider.new()
	_music_volume.name = "MusicVolume"
	_music_volume.min_value = 0.0
	_music_volume.max_value = 1.0
	_music_volume.step = 0.05
	_music_volume.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_music_volume.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_music_volume.value_changed.connect(_on_music_volume)
	_music_volume.drag_ended.connect(func(_changed: bool) -> void: commit_audio())
	volume_row.add_child(_music_volume)
	_music_volume_note = _music_line("VolumeNote")
	_music_volume_note.add_theme_color_override("font_color", MenuTheme.MUTED)
	_build_score()
	_build_footsteps()
	_build_announcer()

## One row: who speaks (On, Big moments only, Off) and how loud.
func _build_announcer() -> void:
	var row: HBoxContainer = HBoxContainer.new()
	row.name = "Announcer"
	row.add_theme_constant_override("separation", 12)
	_column.add_child(row)
	var label: Label = Label.new()
	_announcer_label = label
	label.text = tr("SETTINGS_ANNOUNCER")
	label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	row.add_child(label)
	_announcer_mode = OptionButton.new()
	_announcer_mode.name = "AnnouncerMode"
	_announcer_mode.custom_minimum_size = Vector2(260.0, 42.0)
	for text: String in LocalExceptionSettings.announcer_labels():
		_announcer_mode.add_item(text)
	_announcer_mode.item_selected.connect(func(index: int) -> void:
		_set_menu_audio("announcer", LocalExceptionSettings.ANNOUNCER_MODES[index])
		commit_audio())
	row.add_child(_announcer_mode)
	# Name the slider: without it the row reads as a second music control.
	var volume_label: Label = Label.new()
	_announcer_volume_label = volume_label
	volume_label.name = "AnnouncerVolumeLabel"
	volume_label.text = tr("MENU_ANNOUNCER_VOLUME")
	volume_label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	row.add_child(volume_label)
	_announcer_volume = HSlider.new()
	_announcer_volume.name = "AnnouncerVolume"
	_announcer_volume.min_value = 0.0
	_announcer_volume.max_value = 1.0
	_announcer_volume.step = 0.05
	_announcer_volume.custom_minimum_size.x = 180.0
	_announcer_volume.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_announcer_volume.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_announcer_volume.value_changed.connect(func(value: float) -> void: _set_menu_audio("announcer_volume", value))
	_announcer_volume.drag_ended.connect(func(_changed: bool) -> void: commit_audio())
	row.add_child(_announcer_volume)

func _music_line(node_name: String) -> Label:
	var line: Label = Label.new()
	line.name = node_name
	# Full text wraps here; the HUD toast only trims it.
	line.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	line.custom_minimum_size = Vector2(640.0, 0.0)
	line.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_music_box.add_child(line)
	return line

## One row under the radio: the score switch and the two take buttons.
func _build_score() -> void:
	_score_row = HBoxContainer.new()
	_score_row.name = "Score"
	_score_row.add_theme_constant_override("separation", 8)
	_score_row.visible = false
	_music_box.add_child(_score_row)
	var label: Label = Label.new()
	_score_label = label
	label.text = tr("MENU_SCORE")
	label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_score_row.add_child(label)
	_score_toggle = _score_button("ScoreToggle", func() -> void:
		if score != null:
			score.set_enabled(not score.enabled))
	_score_take = _score_button("ScoreTake", func() -> void:
		if score != null and not score.bed_slot().is_empty():
			score.toggle_take(score.bed_slot()))
	_cue_take = _score_button("CueTake", func() -> void:
		if score != null and not score.last_cue.is_empty():
			score.toggle_take(score.last_cue))

func _score_button(node_name: String, handler: Callable) -> Button:
	var button: Button = Button.new()
	button.name = node_name
	button.custom_minimum_size = Vector2(200.0, 42.0)
	button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	button.pressed.connect(func() -> void:
		handler.call()
		refresh_score())
	_score_row.add_child(button)
	return button

## Footsteps ship two generated takes until one is picked by ear; this
## switches every fighter's feet at once and saves the pick.
func _build_footsteps() -> void:
	_footsteps_take = Button.new()
	_footsteps_take.name = "FootstepsTake"
	_footsteps_take.custom_minimum_size = Vector2(200.0, 42.0)
	_footsteps_take.pressed.connect(toggle_footsteps_take)
	_music_box.add_child(_footsteps_take)
	refresh_footsteps()

func toggle_footsteps_take() -> void:
	var next: String = "b" if Footsteps.take == "a" else "a"
	if preferences != null:
		var candidate: LocalExceptionSettings = preferences.draft()
		candidate.set_value("footsteps", "take", next)
		if preferences.commit(candidate) != OK:
			push_warning("pause_menu: the footstep take could not be saved")
			return
		preferences.apply_audio()
	else:
		Footsteps.take = next
	refresh_footsteps()

func refresh_footsteps() -> void:
	if _footsteps_take != null:
		_footsteps_take.text = tr("MENU_FOOTSTEPS_TAKE") % Footsteps.take.to_upper()

## Attach the campaign score, or null outside a campaign.
func bind_score(node: CampaignScore) -> void:
	if score != null and score.now_scoring_changed.is_connected(refresh_score):
		score.now_scoring_changed.disconnect(refresh_score)
	score = node
	if score != null:
		score.now_scoring_changed.connect(refresh_score)
	refresh_score()

## Labels from the score's own state, never from the last button pressed.
func refresh_score() -> void:
	if _score_row == null:
		return
	_score_row.visible = score != null
	if score == null:
		return
	_score_toggle.text = tr("MENU_SCORE_ON") if score.enabled else tr("MENU_SCORE_OFF")
	var slot: String = score.bed_slot()
	_score_take.text = tr("MENU_SCORE_TAKE") % score.take_for(slot).to_upper() if not slot.is_empty() else tr("MENU_SCORE_TAKE_NONE")
	_score_take.disabled = slot.is_empty()
	_cue_take.visible = not score.last_cue.is_empty()
	_cue_take.text = tr("MENU_SCORE_CUE_TAKE") % score.take_for(score.last_cue).to_upper()
	_cue_take.disabled = not score.enabled

## Attach the match radio. Safe before or after the menu enters the tree.
func bind_radio(node: Node) -> void:
	if radio != null and radio.has_signal("now_playing_changed") and radio.is_connected("now_playing_changed", _on_now_playing):
		radio.disconnect("now_playing_changed", _on_now_playing)
	_block_radio_shortcuts(false)
	radio = node
	if radio != null and radio.has_signal("now_playing_changed"):
		radio.connect("now_playing_changed", _on_now_playing)
	_block_radio_shortcuts(_open)
	refresh_music()

## While the menu is open its buttons own the radio; the station shortcuts
## (D-pad arms included) would otherwise act behind the focused button.
func _block_radio_shortcuts(on: bool) -> void:
	if is_instance_valid(radio) and "shortcuts_blocked" in radio:
		radio.set("shortcuts_blocked", on)

func _exit_tree() -> void:
	_block_radio_shortcuts(false)

func _on_now_playing(_info: Dictionary) -> void:
	if _open:
		refresh_music()

func _on_music_button(action: String) -> void:
	if radio == null:
		return
	match action:
		"radio_prev_station": radio.call("prev_station")
		"radio_next_station": radio.call("next_station")
		"radio_next_track": radio.call("next_track")
		"radio_toggle": radio.call("toggle")
	refresh_music()

## What a shortcut is on the device in use. On a gamepad without its own skip
## or power button, those are holds on the D-pad station arms.
static func radio_shortcut(action: String) -> String:
	if InputDevice.is_gamepad() and InputBindings.live_token(action, true).is_empty():
		var arm: String = str({"radio_next_track": "radio_next_station", "radio_toggle": "radio_prev_station"}.get(action, ""))
		if not arm.is_empty() and not InputBindings.live_token(arm, true).is_empty():
			return TranslationServer.translate("MENU_RADIO_HOLD").format({"input": InputGlyphs.action_name(arm)})
	return InputGlyphs.action_name(action)

func music_state() -> String:
	if radio == null or not radio.has_method("now_playing"):
		return "none"
	return str((radio.call("now_playing") as Dictionary).get("state", "none"))

## Rebuild every music label from the radio's own state.
func refresh_music() -> void:
	if _music_box == null:
		return
	_music_revision = InputDevice.revision
	var info: Dictionary = radio.call("now_playing") if radio != null and radio.has_method("now_playing") else {"state": "none"}
	var state: String = str(info.get("state", "none"))
	var station: String = str(info.get("station", "")).to_upper()
	if state == "none":
		_music_station.text = tr("RADIO_STATE_NONE")
	elif state == "off":
		_music_station.text = tr("RADIO_STATE_OFF") + "  //  " + station
	else:
		var dj: String = str(info.get("dj", ""))
		_music_station.text = "%s  %d/%d%s" % [station, int(info.get("index", 0)) + 1, int(info.get("count", 0)), ("  //  " + dj.to_upper()) if not dj.is_empty() else ""]
	_music_title.text = _state_line(info)
	_music_title.add_theme_color_override("font_color", MenuTheme.BONE if state == "playing" else MenuTheme.MUTED)
	var labels: Dictionary = {
		"radio_prev_station": tr("MENU_RADIO_PREV"),
		"radio_next_station": tr("MENU_RADIO_NEXT"),
		"radio_next_track": tr("MENU_RADIO_SKIP"),
		"radio_toggle": tr("MENU_RADIO_ON") if state == "off" else tr("MENU_RADIO_OFF"),
	}
	for action: String in _music_buttons:
		var button: Button = _music_buttons[action]
		button.text = "%s  [%s]" % [labels[action], radio_shortcut(action)]
		button.disabled = state == "none" or (action == "radio_next_track" and state in ["off", "off_air"])
	var volume: float = float(_menu_audio("music", 1.0))
	_music_volume.set_value_no_signal(volume)
	_music_volume.editable = preferences != null
	_update_volume_note(volume)
	_announcer_mode.select(maxi(0, LocalExceptionSettings.ANNOUNCER_MODES.find(int(_menu_audio("announcer", LocalExceptionSettings.ANNOUNCER_ON)))))
	_announcer_mode.disabled = preferences == null
	_announcer_volume.set_value_no_signal(float(_menu_audio("announcer_volume", 1.0)))
	_announcer_volume.editable = preferences != null
	_fit_panel()

func _state_line(info: Dictionary) -> String:
	var title: String = str(info.get("title", ""))
	match str(info.get("state", "")):
		"playing":
			return tr("MENU_RADIO_NOW_PLAYING").format({"title": title}) + (("  " + tr("MENU_RADIO_DUCKED")) if bool(info.get("ducked", false)) else "")
		"held":
			return tr("RADIO_STATE_HELD").format({"title": title})
		"off":
			return tr("MENU_RADIO_OFF_NOTE")
		"off_air":
			return tr("RADIO_STATE_OFF_AIR")
		"unavailable":
			return tr("RADIO_STATE_UNAVAILABLE")
		"idle":
			return tr("RADIO_STATE_IDLE")
	return ""

## Volume zero is not stopped playback, so say which one it is.
func _update_volume_note(volume: float) -> void:
	_music_volume_note.text = tr("MENU_MUSIC_VOLUME_ZERO") if volume <= 0.0 and music_state() == "playing" else ""
	_music_volume_note.visible = not _music_volume_note.text.is_empty()

func _on_music_volume(value: float) -> void:
	_set_menu_audio("music", value)
	_update_volume_note(value)

func _menu_audio(key: String, fallback: Variant) -> Variant:
	if _audio_draft != null:
		return _audio_draft.get_value("audio", key)
	if preferences != null:
		return preferences.get_value("audio", key)
	return fallback

func _set_menu_audio(key: String, value: Variant) -> void:
	if preferences == null:
		return
	if _audio_draft == null:
		_audio_draft = preferences.draft()
	_audio_draft.set_value("audio", key, value)
	# Heard at once; written when the drag ends or the menu closes.
	_audio_draft.apply_audio()

func commit_audio() -> void:
	if _audio_draft == null or preferences == null:
		return
	var draft: LocalExceptionSettings = _audio_draft
	_audio_draft = null
	var candidate: LocalExceptionSettings = preferences.draft()
	for key: String in MENU_AUDIO_KEYS:
		candidate.set_value("audio", key, draft.get_value("audio", key))
	if preferences.commit(candidate) != OK:
		push_warning("pause_menu: audio settings could not be saved")
		preferences.apply_audio()

func _process(_delta: float) -> void:
	if _open and _music_revision != InputDevice.revision:
		refresh_music()
		# The footer names the resume binding of the device in hand, too.
		_hint.text = InputGlyphs.plain(tr("MENU_PAUSE_HINT"))

func is_open() -> bool:
	return _open

## The owned Single Player process, or an explicit test flag. A joined server
## and an arena match leave local_match empty.
func _local_campaign_run() -> bool:
	if local_campaign:
		return true
	var node: Node = get_parent()
	while node != null:
		if node.get("local_match") != null:
			return true
		node = node.get_parent()
	return false

func _notification(what: int) -> void:
	if what == NOTIFICATION_TRANSLATION_CHANGED and _note != null:
		_refresh_translations()

func _refresh_translations() -> void:
	if _title != null:
		_title.text = tr("MENU_MATCH_TITLE")
	if _resume_button != null:
		_resume_button.text = tr("MENU_RESUME")
	if _watch_button != null:
		_watch_button.text = tr("MENU_RETURN_TO_WATCHING")
	if _settings_button != null:
		_settings_button.text = tr("MENU_SETTINGS")
	if _audio_button != null:
		_audio_button.text = tr("SETTINGS_TAB_AUDIO")
	if _stop_server_button != null:
		_stop_server_button.text = tr("HOST_STOP")
	if _quit_button != null:
		_quit_button.text = tr("MENU_QUIT_DESKTOP")
	if _music_header != null:
		_music_header.text = tr("MENU_MUSIC_HEADER")
	if _music_volume_label != null:
		_music_volume_label.text = tr("MENU_MUSIC_VOLUME")
	if _score_label != null:
		_score_label.text = tr("MENU_SCORE")
	if _announcer_label != null:
		_announcer_label.text = tr("SETTINGS_ANNOUNCER")
	if _announcer_volume_label != null:
		_announcer_volume_label.text = tr("MENU_ANNOUNCER_VOLUME")
	if _announcer_mode != null:
		var labels: Array[String] = LocalExceptionSettings.announcer_labels()
		for index: int in range(mini(_announcer_mode.item_count, labels.size())):
			_announcer_mode.set_item_text(index, labels[index])
	_refresh_note()
	refresh_music()
	refresh_score()
	refresh_footsteps()
	if _open:
		_fit_panel()

func _refresh_note() -> void:
	if epilogue:
		_note.text = tr("MENU_EXIT_STILL_HERE")
	elif development_mission:
		_note.text = tr("MENU_EXIT_DEVELOPMENT")
	else:
		_note.text = tr("MENU_EXIT_SAVES_RUN" if _local_campaign_run() else "MENU_LIVE_MATCH")
	_leave_button.text = tr("RUN_EXIT_MENU") if _local_campaign_run() else tr("MENU_LEAVE_MATCH")
	_hint.text = InputGlyphs.plain(tr("MENU_PAUSE_HINT"))

func open() -> void:
	if _open:
		return
	_open = true
	visible = true
	_block_radio_shortcuts(true)
	_refresh_note()
	refresh_music()
	refresh_score()
	_fit_panel()
	MouseCapture.release()
	await get_tree().process_frame
	if not _open or not is_inside_tree():
		return
	for child in _column.get_children():
		if child is Button and (child as Button).visible and not (child as Button).disabled:
			(child as Button).grab_focus()
			break

func close() -> void:
	if not _open:
		return
	_open = false
	_block_radio_shortcuts(false)
	_hide_settings()
	commit_audio()
	visible = false
	resume_requested.emit()

func toggle() -> void:
	if is_instance_valid(_settings_panel):
		_hide_settings()
	elif _open:
		close()
	else:
		open()

func show_settings(page: String = "") -> void:
	if preferences == null or is_instance_valid(_settings_panel):
		return
	# Save a pending menu slider change first, so the Audio page starts from
	# it and closing the menu later cannot write it over the page's choice.
	commit_audio()
	_panel.visible = false
	_settings_panel = SettingsPanel.new()
	_settings_panel.theme_context = MenuTheme.Context.GAMEPLAY
	_settings_panel.name = "SettingsPanel"
	_settings_panel.custom_minimum_size.x = 1200
	_settings_panel.preferences = preferences
	_settings_panel.closed.connect(_hide_settings)
	_settings_frame = PanelContainer.new()
	var frame: StyleBoxFlat = MenuTheme.panel()
	frame.content_margin_top = 24
	frame.content_margin_bottom = 24
	frame.content_margin_left = 24
	frame.content_margin_right = 24
	_settings_frame.add_theme_stylebox_override("panel", frame)
	_settings_frame.add_child(_settings_panel)
	_centre.add_child(_settings_frame)
	if page == "AUDIO":
		_settings_panel.show_page(page)
	else:
		_settings_panel.focus_first()

func _hide_settings() -> void:
	if is_instance_valid(_settings_panel):
		_centre.remove_child(_settings_frame)
		_settings_frame.queue_free()
		_settings_panel = null
		_settings_frame = null
	_panel.visible = true
	# The Audio page may have changed the music volume.
	refresh_music()
	if _open:
		for child: Node in _column.get_children():
			if child is Button:
				(child as Button).grab_focus()
				break
