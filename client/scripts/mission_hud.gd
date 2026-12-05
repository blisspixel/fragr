class_name MissionHud
extends Control

## The objective card introduces a beat, then leaves. Use prompts and the
## fallen-run choice stay for as long as they are true. A legal use sits on a
## plate under the crosshair and names the bound key. Standing at the panel
## before that aim is true asks you to aim, and does not name a key.
const STAGE_SECONDS: float = 8.0
## Horizontal metres from an approach. Farther than this, the panel stays quiet.
const NOTICE_RANGE: float = 4.0
const PROGRESS_KEYS: Array[String] = ["m02", "m03", "m04", "m05", "m06", "m07", "m08", "m09", "m10", "m11", "m12", "m13", "m14", "m15", "m16", "m17", "m18", "m19", "m20", "epilogue"]
const M02_KNOWN: Array[String] = ["ward_reached", "companion_released", "side_ward_secured", "party_departed"]
const M02_USES: Array[String] = ["companion_released"]
signal notice_requested(text: String)
var _notice_attempt: String = ""
var _notice_mast_hp: int = -1
var _notice_mast_fired: bool = false
var _notice_m04_attempt: String = ""
var _notice_m04_known: bool = false
var _notice_m04_market: bool = false
var _notice_m04_fired: bool = false
var _notice_m06_attempt: String = ""
var _notice_m06_customs: bool = false
var _notice_m06_known: bool = false
var state: Dictionary = {}
var player_id: String = ""
var _stage_phase: String = ""
var _stage_left: float = 0.0
var m02_ward: M02Ward
var _card: PanelContainer
var _copy: Label
var _run_badge: Label
var _evac_badge: Label
## Use and continue prompts carry the key or pad glyph for the device in the
## player's hands, so they are rich text. The plain strings are kept beside
## them for tests and for anything that reads the HUD as text.
var _prompt_plate: PanelContainer
var _prompt: RichTextLabel
## Stays after the intro card leaves. It is not that card, and a repeated
## mission packet must not bring the card back.
var _bearing: Label
var bearing_text: String = ""
var yaw: float = 0.0
var yaw_known: bool = false
## Map geometry and the local body's snapshot position. The server still
## decides whether Use lands. These only choose the aim hint.
var geometry: Dictionary = {}
var feet: Vector3 = Vector3(INF, INF, INF)
var _server_template: String = ""
var _shown_template: String = ""
var _recovery: PanelContainer
var _recovery_copy: RichTextLabel
var prompt_text: String = ""
var recovery_text: String = ""
var _prompt_template: String = ""
var _recovery_template: String = ""
var _device_revision: int = -1
var _run_wanted: bool = false
var _evac_wanted: bool = false
var _evac_seen: String = ""
var _status_left: float = 0.0
var _run_onward: bool = false
## The level has saved a checkpoint this session (a `checkpoint` event), so
## a continue returns there rather than to the level entry.
var has_checkpoint: bool = false
## Set by the game once the wipe's other ending will play for this run.
var wipe_ending: bool = false

func event_cover_regions() -> Array[Rect2]:
	var regions: Array[Rect2] = []
	if not is_visible_in_tree():
		return regions
	for owner: Control in [_card, _recovery, _prompt_plate, _bearing, _run_badge, _evac_badge]:
		if is_instance_valid(owner) and owner.is_visible_in_tree():
			regions.append(owner.get_global_rect())
	return regions

func _ready() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_card = PanelContainer.new()
	_card.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_card.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BORDER))
	add_child(_card)
	_copy = _label(MenuTheme.BODY)
	_copy.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_card.add_child(_copy)
	_run_badge = _label(MenuTheme.BODY)
	_run_badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	add_child(_run_badge)
	_evac_badge = _label(MenuTheme.BODY)
	_evac_badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_evac_badge.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_evac_badge.add_theme_color_override("font_color", MenuTheme.EMBER)
	add_child(_evac_badge)
	_prompt_plate = PanelContainer.new()
	_prompt_plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_prompt_plate.visible = false
	_prompt_plate.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BONE))
	add_child(_prompt_plate)
	_prompt = _rich(MenuTheme.BODY)
	_prompt_plate.add_child(_prompt)
	_bearing = _label(MenuTheme.BODY)
	_bearing.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_bearing.visible = false
	add_child(_bearing)
	_recovery = PanelContainer.new()
	_recovery.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_recovery.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BORDER))
	add_child(_recovery)
	_recovery_copy = _rich(MenuTheme.BODY)
	_recovery.add_child(_recovery_copy)
	_refresh()

func _label(font_size: int) -> Label:
	var label: Label = Label.new()
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.add_theme_font_override("font", MenuTheme.FONT)
	label.add_theme_font_size_override("font_size", font_size)
	label.add_theme_color_override("font_color", MenuTheme.BONE)
	label.add_theme_color_override("font_outline_color", MenuTheme.INK)
	label.add_theme_constant_override("outline_size", 4)
	return label

func _rich(font_size: int) -> RichTextLabel:
	var label: RichTextLabel = RichTextLabel.new()
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.fit_content = true
	label.scroll_active = false
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	label.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	label.add_theme_font_override("normal_font", MenuTheme.FONT)
	label.add_theme_font_size_override("normal_font_size", font_size)
	label.add_theme_color_override("default_color", MenuTheme.BONE)
	label.add_theme_color_override("font_outline_color", MenuTheme.INK)
	label.add_theme_constant_override("outline_size", 4)
	return label

## Draw a prompt template with glyphs for the active device.
## The server string wins. An empty one can still show the aim hint.
func _show_prompt(template: String) -> void:
	_server_template = template
	_render(_chosen())

func _chosen() -> String:
	if not _server_template.is_empty():
		return _server_template
	if _recovery != null and _recovery.visible:
		return ""
	return _look_hint()

func _render(template: String) -> void:
	_shown_template = template
	_prompt_template = template
	if _prompt == null:
		prompt_text = ""
		return
	prompt_text = InputGlyphs.render(_prompt, template, 48, true) if not template.is_empty() else ""
	if template.is_empty():
		_prompt.clear()
	_prompt.visible = not prompt_text.is_empty()
	if _prompt_plate != null:
		_prompt_plate.visible = _prompt.visible
	_place_prompt()

func _look_hint() -> String:
	if player_id.is_empty() or not is_finite(feet.x) or not is_finite(feet.z):
		return ""
	for point: Variant in approach_points(state, geometry):
		if not point is Array or point.size() != 3:
			continue
		if not is_finite(float(point[0])) or not is_finite(float(point[2])):
			continue
		if Vector2(feet.x - float(point[0]), feet.z - float(point[2])).length() <= NOTICE_RANGE:
			if state.get("id") == MissionState.STILL_HERE_ID and state.get("epilogue") is Dictionary:
				return _catalog("STILL_HERE_LOOK_LEDGER" if state["epilogue"]["completed"].is_empty() else "STILL_HERE_LOOK_BENCH")
			return _catalog("USE_AIM_PANEL")
	return ""

## Approaches for a use that the current phase can accept once the player aims.
## Presentation only. A point here does not make the press succeed.
static func approach_points(state: Dictionary, geometry: Dictionary) -> Array:
	var points: Array = []
	if state.is_empty() or str(state.get("phase", "")) in ["briefing", "departed"]:
		return points
	if str(state.get("id", "")) == MissionState.ID:
		var key: String = ""
		if state.get("phase") == "find_transfer":
			key = "record"
		elif state.get("phase") == "reach_lift" and _party_aboard(state):
			key = "departure"
		_push_approach(points, geometry.get(key, {}))
		return points
	for progress_key: String in PROGRESS_KEYS:
		var progress: Variant = state.get(progress_key)
		if not progress is Dictionary:
			continue
		var current: Variant = progress.get("current")
		if current is Dictionary:
			var action: Variant = current.get("action")
			if action is Dictionary and str(action.get("kind", "")) == "use":
				if progress_key == "m02" and current.get("id") == "companion_released" and not progress["ward_secured"]:
					return points
				if progress_key == "m03" and (not progress["train_secured"] or not _party_aboard(state)):
					return points
				_push_approach(points, action.get("target", {}))
		if progress_key == "m04" and progress.get("clinic_secured") == true and progress.get("clinic_open") != true:
			var block: Variant = geometry.get("m04", {})
			if block is Dictionary:
				var clinic: Variant = block.get("clinic", {})
				if clinic is Dictionary:
					_push_approach(points, clinic.get("control", {}))
	return points

static func _party_aboard(state: Dictionary) -> bool:
	var party: Variant = state.get("party")
	if not party is Array or (party as Array).is_empty():
		return false
	for member: Variant in party:
		if not member is Dictionary or member.get("aboard") != true:
			return false
	return true

## A bearing toward the live goal. Empty within 3 m, where the room and the
## use plate take over. Positive yaw is a left turn in the server frame.
static func bearing_aim(feet: Vector3, yaw_value: float, known: bool, approach: Variant) -> String:
	if not known or not approach is Array or approach.size() != 3:
		return ""
	if not is_finite(feet.x) or not is_finite(feet.z) or not is_finite(yaw_value):
		return ""
	if not is_finite(float(approach[0])) or not is_finite(float(approach[2])):
		return ""
	var dx: float = float(approach[0]) - feet.x
	var dz: float = float(approach[2]) - feet.z
	if dx * dx + dz * dz < 9.0:
		return ""
	var delta: float = wrapf(atan2(dz, dx) - yaw_value, -PI, PI)
	if absf(delta) <= 0.4:
		return "MISSION_BEARING_AHEAD"
	return "MISSION_BEARING_LEFT" if delta > 0.0 else "MISSION_BEARING_RIGHT"

func _update_bearing() -> void:
	if _bearing == null:
		return
	bearing_text = ""
	var phase: String = str(state.get("phase", ""))
	var key: String = ""
	var approach: Variant = null
	if phase == "find_transfer":
		key = "MISSION_BEARING_RECORD"
		approach = geometry.get("record", {}).get("approach") if geometry.get("record") is Dictionary else null
	elif phase == "reach_lift":
		key = "MISSION_BEARING_LIFT"
		approach = geometry.get("departure", {}).get("approach") if geometry.get("departure") is Dictionary else null
	var card_up: bool = _card != null and _card.visible
	if key.is_empty() or card_up or not prompt_text.is_empty() or not visible or player_id.is_empty():
		_bearing.visible = false
		_bearing.text = ""
		return
	bearing_text = tr(key)
	var aim: String = bearing_aim(feet, yaw, yaw_known, approach)
	if not aim.is_empty():
		bearing_text += "  " + tr(aim)
	_bearing.text = bearing_text
	_bearing.visible = true

static func _push_approach(points: Array, target: Variant) -> void:
	if not target is Dictionary:
		return
	var approach: Variant = target.get("approach")
	if approach is Array and approach.size() == 3:
		points.append(approach)

func _place_prompt() -> void:
	if _prompt_plate == null or not _prompt_plate.visible:
		return
	var viewport: Vector2 = get_viewport_rect().size
	if viewport.x < 1.0:
		return
	var text_size: Vector2 = _prompt.get_minimum_size()
	var inner: float = minf(maxf(text_size.x, 220.0), viewport.x * 0.72)
	_prompt.custom_minimum_size = Vector2(inner, 0.0)
	_prompt_plate.reset_size()
	var plate: Vector2 = _prompt_plate.get_combined_minimum_size()
	if plate.x < 8.0:
		plate.x = inner + 32.0
	if plate.y < 8.0:
		plate.y = maxf(text_size.y, 36.0) + 16.0
	_prompt_plate.size = plate
	_prompt_plate.position = Vector2((viewport.x - plate.x) * 0.5, viewport.y * 0.5 + 40.0)

func _show_recovery(template: String) -> void:
	_recovery_template = template
	recovery_text = InputGlyphs.render(_recovery_copy, template, MenuTheme.LARGE, true) if not template.is_empty() else ""
	if template.is_empty():
		_recovery_copy.clear()

func apply(value: Dictionary, owner_id: String) -> void:
	_update_mast_notice(value)
	_update_market_notice(value)
	_update_port_notice(value)
	var phase: String = _stage_key(value)
	if phase != _stage_phase:
		_stage_phase = phase
		_stage_left = STAGE_SECONDS
	state = value
	player_id = owner_id
	_refresh()

## MapInfo temporarily clears the card before ordered mission facts arrive.
## Keep notice history through that handoff; session teardown resets it.
func reset_notices() -> void:
	has_checkpoint = false
	_notice_attempt = ""
	_notice_mast_hp = -1
	_notice_mast_fired = false
	_notice_m04_attempt = ""
	_notice_m04_known = false
	_notice_m04_market = false
	_notice_m04_fired = false
	_notice_m06_attempt = ""
	_notice_m06_customs = false
	_notice_m06_known = false

func _update_port_notice(value: Dictionary) -> void:
	if value.is_empty():
		return
	if value.get("id") != MissionState.M06_ID:
		_notice_m06_attempt = ""
		_notice_m06_known = false
		_notice_m06_customs = false
		return
	var run: Dictionary = value.get("run", {})
	var identity: String = "%s:%s" % [str(run.get("id", "development")), str(value["attempt"])]
	if identity != _notice_m06_attempt:
		_notice_m06_attempt = identity
		_notice_m06_known = false
		_notice_m06_customs = false
	var cleared: bool = "customs_cleared" in value["m06"]["completed"]
	if cleared and _notice_m06_known and not _notice_m06_customs:
		notice_requested.emit(_catalog("WORLD_M06_TERN_LINE"))
	_notice_m06_customs = cleared
	_notice_m06_known = true

func _update_mast_notice(value: Dictionary) -> void:
	if value.is_empty():
		return
	if value.get("id") != MissionState.M03_ID:
		_notice_attempt = ""
		_notice_mast_hp = -1
		_notice_mast_fired = false
		return
	var run: Dictionary = value.get("run", {})
	var identity: String = "%s:%s" % [str(run.get("id", "development")), str(value["attempt"])]
	if identity != _notice_attempt:
		reset_notices()
		_notice_attempt = identity
	var hp: int = int(value["m03"]["mast_hp"])
	if hp == 0 and _notice_mast_hp > 0 and not _notice_mast_fired:
		_notice_mast_fired = true
		notice_requested.emit(_catalog("WORLD_M03_MARA_WARNING"))
	_notice_mast_hp = hp

func _update_market_notice(value: Dictionary) -> void:
	if value.is_empty():
		return
	if value.get("id") != MissionState.M04_ID:
		_notice_m04_attempt = ""
		_notice_m04_known = false
		_notice_m04_market = false
		_notice_m04_fired = false
		return
	var run: Dictionary = value.get("run", {})
	var identity: String = "%s:%s" % [str(run.get("id", "development")), str(value["attempt"])]
	if identity != _notice_m04_attempt:
		_notice_m04_attempt = identity
		_notice_m04_known = false
		_notice_m04_market = false
		_notice_m04_fired = false
	var cleared: bool = "market_wave_b_cleared" in value["m04"]["completed"]
	if cleared and _notice_m04_known and not _notice_m04_market and not _notice_m04_fired:
		_notice_m04_fired = true
		notice_requested.emit(_catalog("WORLD_M04_MARA_EVACUATE"))
	_notice_m04_market = cleared
	_notice_m04_known = true

func _notification(what: int) -> void:
	if what == NOTIFICATION_TRANSLATION_CHANGED:
		_refresh()

func _process(delta: float) -> void:
	if _device_revision != InputDevice.revision:
		_device_revision = InputDevice.revision
		# Plain objective/departure cards also contain input tokens. Refresh
		# copy without applying another mission packet or restarting its stage.
		_refresh()
	else:
		var chosen: String = _chosen()
		if chosen != _shown_template:
			_render(chosen)
	if _stage_left > 0.0:
		if not _side_ward_card_waits():
			_stage_left = maxf(0.0, _stage_left - delta)
		if _card != null:
			_card.visible = _stage_card_visible()
	_status_left = maxf(0.0, _status_left - delta)
	_stage_badges()
	if not visible:
		return
	var viewport: Vector2 = get_viewport_rect().size
	var width: float = minf(540.0, viewport.x - 48.0)
	_card.position = Vector2(viewport.x - width - 24.0, 70.0)
	_card.size = Vector2(width, 0.0)
	_copy.custom_minimum_size.x = width - 32.0
	_run_badge.position = Vector2(viewport.x - width - 24.0, 32.0)
	_run_badge.size = Vector2(width, 0.0)
	# Departure copy and translated objectives can wrap beyond two lines.
	# Field status belongs below the actual card rather than through its text.
	var field_top: float = maxf(132.0, _card.position.y + _card.size.y + 8.0) if _card.visible else 132.0
	_evac_badge.position = Vector2(viewport.x - width - 24.0, field_top)
	_evac_badge.size = Vector2(width, 0.0)
	_place_prompt()
	_update_bearing()
	if _bearing.visible:
		_bearing.position = Vector2(viewport.x * 0.15, 18.0)
		_bearing.size = Vector2(viewport.x * 0.7, 0.0)
	var recovery_width: float = minf(660.0, viewport.x - 48.0)
	_recovery_copy.custom_minimum_size.x = recovery_width - 32.0
	_recovery.size = Vector2(recovery_width, 0.0)
	_recovery.position = (viewport - _recovery.size) * 0.5

func _refresh() -> void:
	if _copy == null:
		return
	_refresh_content()
	# A completed local run can go straight on instead of through the menu.
	if _run_onward and str(state.get("phase", "")) == "departed":
		_show_prompt(tr("RUN_NEXT_MISSION_INPUT"))
	# Status badges are wanted by each mission; when they show is shared. A
	# changed status line gets its own few seconds, then rides with the card.
	_run_wanted = _run_badge.visible
	_evac_wanted = _evac_badge.visible
	if _evac_wanted and _evac_badge.text != _evac_seen:
		_status_left = STAGE_SECONDS
	_evac_seen = _evac_badge.text if _evac_wanted else ""
	_stage_badges()
	_update_bearing()

## The run allowance and optional-route status are facts a player checks, not
## something to read all mission. They appear with the objective card, on a
## change and during recovery, and otherwise leave the view.
func _stage_badges() -> void:
	if _run_badge == null or _evac_badge == null:
		return
	_run_badge.visible = _run_wanted and (_card.visible or _recovery.visible)
	_evac_badge.visible = _evac_wanted and (_card.visible or _status_left > 0.0)

func _refresh_content() -> void:
	visible = not state.is_empty()
	if not visible:
		_copy.text = ""
		_run_badge.visible = false
		_evac_badge.visible = false
		_show_prompt("")
		_card.visible = false
		return
	if state.get("id") == MissionState.M02_ID:
		_refresh_m02()
		return
	if state.get("id") == MissionState.M03_ID:
		_refresh_m03()
		return
	if state.get("id") == MissionState.M04_ID:
		_refresh_m04()
		return
	if state.get("id") == MissionState.M05_ID:
		_refresh_m05()
		return
	if state.get("id") == MissionState.M08_ID:
		_refresh_m08()
		return
	if state.get("id") == MissionState.M06_ID:
		_refresh_m06()
		return
	if state.get("id") == MissionState.M07_ID:
		_refresh_m07()
		return
	if state.get("id") == MissionState.M11_ID:
		_refresh_m11()
		return
	if state.get("id") == MissionState.STILL_HERE_ID:
		_refresh_still_here()
		return
	if state.get("id") == MissionState.M20_ID:
		_refresh_m20()
		return
	if state.get("id") == MissionState.M18_ID:
		_refresh_m18()
		return
	if state.get("id") == MissionState.M19_ID:
		_refresh_m19()
		return
	if state.get("id") == MissionState.M17_ID:
		_refresh_m17()
		return
	if state.get("id") == MissionState.M16_ID:
		_refresh_m16()
		return
	if state.get("id") == MissionState.M15_ID:
		_refresh_m15()
		return
	if state.get("id") == MissionState.M14_ID:
		_refresh_m14()
		return
	if state.get("id") == MissionState.M13_ID:
		_refresh_m13()
		return
	if state.get("id") == MissionState.M12_ID:
		_refresh_m12()
		return
	if state.get("id") == MissionState.M10_ID:
		_refresh_m10()
		return
	if state.get("id") == MissionState.M09_ID:
		_refresh_m09()
		return
	_evac_badge.visible = false
	_recovery.visible = false
	# The same quiet card as the later missions: the run allowance is a corner
	# badge, and play shows the objective rather than the title and tier.
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state.get("attempt", 1)), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var lines: Array[String] = []
	match state["phase"]:
		"briefing":
			lines.append(tr("MISSION_M01_TITLE"))
			lines.append(tr("DIFFICULTY_" + String(state["rules"]["difficulty"]).to_upper()))
			lines.append("")
			lines.append(tr("STORY_M01_RECAP"))
			lines.append(tr("STORY_WAITING"))
			for member: Dictionary in state["party"]:
				lines.append(tr("STORY_READY_MEMBER" if member["ready"] else "STORY_READING_MEMBER").format({"name": member["name"]}))
		"find_transfer":
			lines.append(tr("MISSION_FIND_RECORD"))
		"reach_lift":
			lines.append(tr("MISSION_REACH_LIFT"))
			lines.append(tr("MISSION_TRANSFER_RECORD"))
			# Only other people can keep the lift waiting. Listing the player
			# who is reading the card tells them they are waiting for themselves.
			var waiting: Array[String] = []
			for member: Dictionary in state["party"]:
				if not member["aboard"] and str(member["id"]) != player_id:
					waiting.append(member["name"])
			if not waiting.is_empty():
				lines.append(tr("MISSION_WAITING_FOR").format({"names": ", ".join(waiting)}))
		"departed":
			lines.append(InputGlyphs.plain(tr("MISSION_DEPARTED")))
	_copy.text = "\n".join(lines)
	_card.visible = _stage_card_visible()
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = tr("MISSION_USE_RECORD" if prompt["kind"] == "transfer_record" else "MISSION_USE_LIFT")
	_show_prompt(use)

func _side_ward_card_waits() -> bool:
	return state.get("id") == MissionState.M02_ID and state.get("phase") == "in_progress" \
		and is_instance_valid(m02_ward) and m02_ward.showing_release_caption() \
		and state["m02"]["current"]["id"] == "side_ward_secured"

## Remind only the fighter at the blocked exit, using the server's aboard fact.
func _at_unfinished_rescue_exit() -> bool:
	match state.get("id"):
		MissionState.M02_ID:
			if state["m02"]["current"]["id"] != "side_ward_secured":
				return false
		MissionState.M03_ID:
			if state["m03"]["current"]["id"] != "siding_car":
				return false
		_: return false
	for member: Dictionary in state["party"]:
		if member["id"] == player_id:
			return member["aboard"]
	return false

func _stage_card_visible() -> bool:
	if _side_ward_card_waits():
		return false
	var phase := str(state.get("phase", ""))
	# Still Here says nothing while the world turns or once it has ended.
	if state.get("id") == MissionState.STILL_HERE_ID and (_copy == null or _copy.text.is_empty()):
		return false
	if state.get("id") in [MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID]:
		# One line at most: a legal prompt replaces the objective line.
		if phase == "in_progress":
			return prompt_text.is_empty() and (_stage_left > 0.0 or _at_unfinished_rescue_exit())
		return true
	if phase == "briefing" or phase == "departed":
		return true
	if phase == "find_transfer" or phase == "reach_lift":
		return _stage_left > 0.0
	return false

## GameManager owns whether the onward step is legal; the HUD only shows it.
func set_run_onward(available: bool) -> void:
	if available == _run_onward:
		return
	_run_onward = available
	_refresh()

## The wipe's other ending owns the screen once a durable run has run out of
## continues in levels 18 to 20: the fall holds without the generic run-over
## card, which would send the player to the menu before the ending's pages.
func set_wipe_ending(enabled: bool) -> void:
	if enabled == wipe_ending:
		return
	wipe_ending = enabled
	_refresh()

## M01 restages the card on a phase change. M02 stays `in_progress`, so its
## card restages on each new objective and on a retry.
static func _stage_key(value: Dictionary) -> String:
	if value.is_empty():
		return ""
	var phase: String = str(value.get("phase", ""))
	var progress_key: String = "epilogue" if value.get("id") == MissionState.STILL_HERE_ID else "m20" if value.get("id") == MissionState.M20_ID else "m19" if value.get("id") == MissionState.M19_ID else "m18" if value.get("id") == MissionState.M18_ID else ("m17" if value.get("id") == MissionState.M17_ID else ("m16" if value.get("id") == MissionState.M16_ID else ("m15" if value.get("id") == MissionState.M15_ID else ("m14" if value.get("id") == MissionState.M14_ID else ("m13" if value.get("id") == MissionState.M13_ID else ("m12" if value.get("id") == MissionState.M12_ID else ("m11" if value.get("id") == MissionState.M11_ID else ("m10" if value.get("id") == MissionState.M10_ID else ("m09" if value.get("id") == MissionState.M09_ID else ("m07" if value.get("id") == MissionState.M07_ID else ("m08" if value.get("id") == MissionState.M08_ID else ("m06" if value.get("id") == MissionState.M06_ID else ("m05" if value.get("id") == MissionState.M05_ID else "m04")))))))))))))
	if value.get("id") in [MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID] and value.get(progress_key) is Dictionary:
		var current: Variant = value[progress_key].get("current")
		var objective: String = str(current.get("id", "")) if current is Dictionary else ""
		return "%s:%s:%s" % [phase, objective, str(value.get("attempt", ""))]
	if value.get("id") == MissionState.M03_ID and value.get("m03") is Dictionary:
		var progress: Dictionary = value["m03"]
		return "%s:%s:%s:%s:%s" % [phase, str(progress.get("current", {}).get("id", "")), str(progress.get("mast_secured", false)), str(progress.get("train_secured", false)), str(value.get("attempt", ""))]
	if value.get("id") != MissionState.M02_ID or not value.get("m02") is Dictionary:
		return phase
	var current: Variant = value["m02"].get("current")
	var id: String = str(current.get("id", "")) if current is Dictionary else ""
	return "%s:%s:%s:%s" % [phase, id, str(value["m02"].get("ward_secured", false)), str(value.get("attempt", ""))]

## M02 keeps to one line outside menus: the use prompt while it is legal,
## otherwise the objective for a few seconds after it changes. Gates and
## panels in the world carry the rest.
func _refresh_m02() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m02"]
	var evacuation: Dictionary = progress.get("evacuation", {})
	var evac_phase: String = str(evacuation.get("phase", "held"))
	_evac_badge.visible = not evacuation.is_empty() and evac_phase != "held"
	if _evac_badge.visible:
		var key: String = "M02_EVAC_" + evac_phase.to_upper()
		if state["phase"] == "departed" and not evacuation["evacuated"]:
			key = "M02_EVAC_UNCONFIRMED"
		_evac_badge.text = _catalog(key)
	var line: String = ""
	match state["phase"]:
		"briefing":
			line = _catalog("M02_WAITING")
		"departed":
			line = InputGlyphs.plain(_catalog("M02_DEPARTED"))
		_:
			var objective_id: String = str(progress["current"]["id"])
			line = _catalog("M02_OBJECTIVE_COMPANION_SECURED" if objective_id == "companion_released" and progress["ward_secured"] else objective_key(objective_id))
	_copy.text = line
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog(use_key(str(progress["current"]["id"])))
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m03() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m03"]
	var freed: int = 0
	for car: Dictionary in progress["cars"]:
		if car["released"]:
			freed += 1
	_evac_badge.visible = freed > 0 or state["phase"] == "departed"
	_evac_badge.text = _catalog("M03_CARS_FREED").format({"count": freed, "total": progress["cars"].size()})
	var line: String
	match state["phase"]:
		"briefing":
			line = _catalog("M03_WAITING")
		"departed":
			line = InputGlyphs.plain(_catalog("M03_DEPARTED"))
		_:
			if int(progress["mast_hp"]) > 0:
				line = _catalog("M03_OBJECTIVE_SHOOT_MAST" if progress["mast_secured"] else "M03_OBJECTIVE_CLEAR_MAST")
			elif progress["current"]["id"] == "siding_car":
				line = _catalog("M03_OBJECTIVE_FREE_SIDING")
			else:
				line = _catalog("M03_OBJECTIVE_BOARD_TRAIN" if progress["train_secured"] else "M03_OBJECTIVE_CLEAR_TRAIN")
	_copy.text = line
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M03_USE_TRAIN")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m04() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m04"]
	_evac_badge.visible = progress["clinic_open"] or int(progress["photos_completed"]) > 0 or state["phase"] == "departed"
	var clinic: String = _catalog("M04_CLINIC_RELEASED" if progress["patients_released"] else ("M04_CLINIC_OPEN" if progress["clinic_open"] else "M04_CLINIC_UNCONFIRMED"))
	_evac_badge.text = _catalog("M04_FIELD_STATUS").format({"clinic": clinic, "photos": int(progress["photos_completed"])})
	var line: String
	match state["phase"]:
		"briefing": line = _catalog("M04_WAITING")
		"departed": line = InputGlyphs.plain(_catalog("M04_DEPARTED"))
		_: line = _catalog("M04_OBJECTIVE_" + str(progress["current"]["id"]).to_upper())
	_copy.text = line
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M04_USE_CLINIC" if prompt["kind"] == "clinic_shutter" else "M04_USE_ROOF")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_run_recovery(run: Dictionary) -> void:
	_recovery.visible = run["status"] in ["continue", "failed", "abandoned"] and not (wipe_ending and run["status"] == "failed")
	if not _recovery.visible:
		_show_recovery("")
		return
	var copy: Array[String] = [tr("RUN_FALLEN" if run["status"] == "continue" else "RUN_ENDED"), "", tr("RUN_CONTINUES").format({"count": int(run["continues"])}), ""]
	if run["status"] == "continue":
		copy.append(tr("RUN_RESTORE_CHECKPOINT" if has_checkpoint else "RUN_RESTORE_ENTRY"))
		copy.append(tr("RUN_CONTINUE_INPUT" if not player_id.is_empty() else "RUN_WAITING_OWNER"))
	else:
		copy.append(tr("RUN_FAILED" if run["status"] == "failed" else "RUN_ABANDONED"))
	copy.append("")
	copy.append(tr("RUN_MENU_INPUT"))
	_show_recovery("\n".join(copy))

func _refresh_m05() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m05"]
	_evac_badge.visible = progress["group_released"] or state["phase"] == "departed"
	var freed: int = progress["captives"].size() if progress["group_released"] else 0
	# Boarding is supplied separately by the validated geometry, never inferred
	# from release or route timing.
	_evac_badge.text = _catalog("M05_WORKERS_STATUS").format({"freed": freed, "aboard": workers_aboard(state, boarding_region)})
	match state["phase"]:
		"briefing": _copy.text = _catalog("M05_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M05_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M05_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M05_USE_SHIP")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m06() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m06"]
	_evac_badge.visible = true
	_evac_badge.text = _catalog("M06_SERVICE_MARKED" if progress["prisoner_route_marked"] else "M06_SERVICE_OPTIONAL")
	match state["phase"]:
		"briefing": _copy.text = _catalog("M06_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M06_DEPARTED"))
		_: _copy.text = _catalog("M06_OBJECTIVE_" + str(progress["current"]["id"]).to_upper())
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M06_USE_TRANSIT")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

## The curfew town has one objective line and a legal freight prompt.
func _refresh_m07() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m07"]
	_evac_badge.visible = false
	match state["phase"]:
		"briefing": _copy.text = _catalog("M07_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M07_DEPARTED"))
		_: _copy.text = _catalog("M07_OBJECTIVE_" + str(progress["current"]["id"]).to_upper())
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M07_USE_FREIGHT")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m08() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m08"]
	# The optional rescues read only once the seal has lifted.
	_evac_badge.visible = progress["seal_open"]
	_evac_badge.text = _catalog("M08_BAYS_RELEASED" if progress["custody_released"] else "M08_BAYS_OPTIONAL") \
		+ "  " + _catalog("M08_CABINET_SECURED" if progress["recovered_mind_secured"] else "M08_CABINET_OPTIONAL")
	match state["phase"]:
		"briefing": _copy.text = _catalog("M08_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M08_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M08_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M08_USE_FREIGHT")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m09() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m09"]
	_evac_badge.visible = state["rules"]["difficulty"] == "severe" and state["phase"] == "in_progress"
	_evac_badge.text = _catalog("M09_OPTIONAL_FALL_DONE" if progress["charge_falls"] > 0 else "M09_OPTIONAL_FALL")
	match state["phase"]:
		"briefing": _copy.text = _catalog("M09_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M09_DEPARTED"))
		_: _copy.text = _catalog("M09_OBJECTIVE_" + str(progress["current"]["id"]).to_upper())
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M09_USE_DEPARTURE" if progress["current"]["id"] == "party_departed" else "M09_USE_CREW")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

var boarding_region: Dictionary = {}

static func workers_aboard(value: Dictionary, boarding: Dictionary) -> int:
	if value.get("id") != MissionState.M05_ID or boarding.is_empty() or not value["m05"]["group_released"]:
		return 0
	var count: int = 0
	for captive: Dictionary in value["m05"]["captives"]:
		if M03MissionState._inside(captive["feet"], boarding):
			count += 1
	return count

## Catalog copy only. A missing key is an error and shows nothing, never the key.
func _catalog(key: String) -> String:
	var copy: String = WorldSign.localized(key)
	if copy.is_empty():
		push_error("mission_hud: missing localized key " + key)
	return copy

static func objective_key(id: String) -> String:
	return "M02_OBJECTIVE_" + id.to_upper() if id in M02_KNOWN else "M02_OBJECTIVE_UNKNOWN"

static func use_key(id: String) -> String:
	return "M02_USE_" + id.to_upper() if id in M02_USES else "M02_USE_CONSOLE"

func _refresh_m10() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m10"]
	_evac_badge.visible = false
	match state["phase"]:
		"briefing": _copy.text = _catalog("M10_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M10_DEPARTED"))
		_: _copy.text = _catalog("M10_OBJECTIVE_" + str(progress["current"]["id"]).to_upper())
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M10_USE_DEPARTURE")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m11() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m11"]
	var receipts: PackedStringArray = PackedStringArray()
	if progress["challenges"]["transfer_released"]:
		receipts.append(_catalog("M11_TRANSFERS_RELEASED"))
	if progress["challenges"]["records_read"]:
		receipts.append(_catalog("M11_RECORDS_COPIED"))
	_evac_badge.visible = not receipts.is_empty()
	_evac_badge.text = "  ".join(receipts)
	match state["phase"]:
		"briefing": _copy.text = _catalog("M11_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M11_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M11_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M11_USE_PANEL")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m12() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt":int(state["attempt"]),"continues":int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m12"]
	var c: Dictionary = progress["challenges"]
	_evac_badge.visible = c["shelter_opened"] or c["workers_released"]
	var receipts := PackedStringArray()
	if c["shelter_opened"]:
		receipts.append(_catalog("M12_SHELTER_OPEN"))
	if c["workers_released"]:
		receipts.append(_catalog("M12_WORKERS_RELEASED"))
	_evac_badge.text = "  ".join(receipts)
	match state["phase"]:
		"briefing": _copy.text = _catalog("M12_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M12_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M12_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M12_USE_PANEL")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m13() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt":int(state["attempt"]),"continues":int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m13"]
	_evac_badge.visible = progress["challenges"].has("workers")
	_evac_badge.text = _catalog("M13_WORKERS_CHOSE") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M13_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M13_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M13_OBJECTIVE_"+str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M13_USE_PANEL")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m14() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m14"]
	_evac_badge.visible = progress["machine_fallen"]
	_evac_badge.text = _catalog("M14_MACHINE_FALLEN") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M14_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M14_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M14_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M14_USE_PANEL")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m15() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m15"]
	_evac_badge.visible = progress["broadcast_taken"]
	_evac_badge.text = _catalog("M15_BROADCAST_TAKEN") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M15_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M15_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M15_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			var n: int = progress["completed"].size()
			if n == 0:
				use = _catalog("M15_USE_ARMING")
			elif n == 4:
				use = _catalog("M15_USE_BOOTH")
			else:
				use = _catalog("M15_USE_DEPARTURE")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m16() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m16"]
	_evac_badge.visible = progress["bus_freed"]
	_evac_badge.text = _catalog("M16_BUS_FREED") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M16_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M16_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M16_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			var n: int = progress["completed"].size()
			if n < 6:
				use = _catalog("M16_USE_BUS")
			else:
				use = _catalog("M16_USE_DEPARTURE")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m17() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m17"]
	_evac_badge.visible = progress["kessel_secured"]
	_evac_badge.text = _catalog("M17_KESSEL_SECURED") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M17_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M17_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M17_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _m17_use_label(progress)
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _m17_use_label(progress: Dictionary) -> String:
	if not feet.is_finite() or not geometry.get("m17") is Dictionary:
		return ""
	var n: int = progress["completed"].size()
	var targets: Dictionary = {}
	if n >= 1 and not progress["kessel_secured"]:
		targets["kessel_desk"] = "M17_USE_KESSEL"
	if n >= 3 and not progress["core_unsealed"]:
		targets["core_override"] = "M17_USE_CORE"
	if n == 5 and not progress["voss_captured"] and progress.get("custody_started") == null:
		targets["voss_rostrum"] = "M17_USE_VOSS"
	if n == 6:
		targets["departure"] = "M17_USE_DEPARTURE"
	var nearest: float = INF
	var label: String = ""
	for target: String in targets:
		var approach: Array = geometry["m17"][target]["approach"]
		var distance: float = feet.distance_squared_to(Vector3(approach[0], approach[1], approach[2]))
		if distance < nearest:
			nearest = distance
			label = _catalog(targets[target])
	return label

## Still Here: one quiet line, no run badge, no tally. While the world turns
## the card says nothing; the ending leaves the screen to the coda.
func _refresh_still_here() -> void:
	_recovery.visible = false
	_run_badge.visible = false
	_evac_badge.visible = false
	var progress: Dictionary = state["epilogue"]
	var turning: bool = progress.get("turning_at") != null and not progress["later"]
	match state["phase"]:
		"briefing": _copy.text = _catalog("STILL_HERE_WAITING")
		"departed": _copy.text = ""
		_: _copy.text = "" if turning else InputGlyphs.plain(_catalog("STILL_HERE_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("STILL_HERE_USE_LATCH" if progress["completed"].is_empty() else "STILL_HERE_USE_SCORE")
	_show_prompt(use)
	_card.visible = _stage_card_visible() and not _copy.text.is_empty()

func _refresh_m20() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m20"]
	var crossing: bool = progress["completed"].size() >= 2 and not progress["challenges"]["crew_crossed"]
	_evac_badge.visible = crossing or progress["challenges"]["crew_crossed"]
	_evac_badge.text = _catalog("M20_CREW_CROSSING_BADGE" if crossing else "M20_CREW_CROSSED_BADGE") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M20_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M20_DEPARTED"))
		_:
			var current: String = str(progress["current"]["id"])
			if current == "party_departed" and not progress["gate_open"]:
				current = "latch_returning"
			_copy.text = InputGlyphs.plain(_catalog("M20_OBJECTIVE_" + current.to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M20_USE_CROSSING")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m18() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m18"]
	_evac_badge.visible = progress["concourse_secured"]
	_evac_badge.text = _catalog("M18_CONCOURSE_SECURED") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M18_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M18_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M18_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			var n: int = progress["completed"].size()
			if n == 0:
				use = _catalog("M18_USE_DEPOT")
			elif n == 4:
				use = _catalog("M18_USE_OVERLOOK")
			else:
				use = _catalog("M18_USE_DEPARTURE")
	_show_prompt(use)
	_card.visible = _stage_card_visible()

func _refresh_m19() -> void:
	_recovery.visible = false
	_run_badge.visible = state.get("run") is Dictionary
	if _run_badge.visible:
		var run: Dictionary = state["run"]
		_run_badge.text = tr("RUN_LEVEL_BADGE").format({"attempt": int(state["attempt"]), "continues": int(run["continues"])})
		_refresh_run_recovery(run)
	var progress: Dictionary = state["m19"]
	_evac_badge.visible = progress["gate_open"]
	_evac_badge.text = _catalog("M19_WATERWORKS_OPEN") if _evac_badge.visible else ""
	match state["phase"]:
		"briefing": _copy.text = _catalog("M19_WAITING")
		"departed": _copy.text = InputGlyphs.plain(_catalog("M19_DEPARTED"))
		_: _copy.text = InputGlyphs.plain(_catalog("M19_OBJECTIVE_" + str(progress["current"]["id"]).to_upper()))
	var use: String = ""
	for prompt: Dictionary in state["prompts"]:
		if prompt["player_id"] == player_id:
			use = _catalog("M19_USE_STORES" if progress["completed"].is_empty() else "M19_USE_WATERWORKS")
	_show_prompt(use)
	_card.visible = _stage_card_visible()
