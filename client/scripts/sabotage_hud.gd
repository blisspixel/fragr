class_name SabotageHud
extends Control

## Sabotage on the screen, as pictures rather than words: living fighters as
## pips per side, the planted charge's icon and draining timer, the held plant
## or defuse as a bar under the crosshair, and the charge in the carrier's own
## view. The one line of HUD text lives in the HUD's mode chip.

const PIP_SIZE := Vector2(9, 14)
const PIP_GAP: float = 3.0
const MAX_PIPS: int = 8
const TIMER_SIZE := Vector2(132, 8)
const PROGRESS_SIZE := Vector2(240, 12)
const ICON_SCALE: float = 3.0
const DARK: Color = MenuTheme.INK
const URGENT_TICKS: int = 200
const HEARTBEAT_SECONDS: float = 3.986
const HEARTBEAT_PATH: String = "res://assets/audio/conquest/heartbeat_loop.wav"
const SITE_BADGE_SIZE := Vector2(22, 24)

var _union_pips: Array[ColorRect] = []
var _coalition_pips: Array[ColorRect] = []
var _timer_icon: TextureRect = null
var _site_back: ColorRect = null
var _site_label: Label = null
var _timer_back: ColorRect = null
var _timer_fill: ColorRect = null
var _defuse_mark: ColorRect = null
var _progress_back: ColorRect = null
var _progress_fill: ColorRect = null
var _carried: TextureRect = null
var _heartbeat: AudioStreamPlayer = null
var _heartbeat_in: float = 0.0
var _urgent: bool = false
var _charge_ticks: int = 700
var reduced_motion: bool = false
## Last values applied, for tests and the tour.
var progress_shown: float = -1.0
var timer_shown: float = -1.0
var carrying: bool = false
var site_shown: String = ""
var defuse_viable: bool = true
var tension_active: bool = false
var heartbeat_count: int = 0
var header_origin: float = 16.0

func set_header_origin(value: float) -> void:
	if header_origin == value:
		return
	header_origin = value
	_layout()


func _ready() -> void:
	name = "Sabotage"
	set_anchors_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	for i: int in range(MAX_PIPS):
		_union_pips.append(_pip(MenuTheme.team_color("union")))
		_coalition_pips.append(_pip(MenuTheme.team_color("coalition")))
	_timer_icon = TextureRect.new()
	_timer_icon.texture = SabotageArt.charge()
	_timer_icon.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_timer_icon.stretch_mode = TextureRect.STRETCH_SCALE
	_timer_icon.size = Vector2(16, 12) * ICON_SCALE
	_timer_icon.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_timer_icon)
	_site_back = _bar(DARK)
	_site_back.size = SITE_BADGE_SIZE
	_site_label = Label.new()
	_site_label.size = SITE_BADGE_SIZE
	_site_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_site_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_site_label.add_theme_font_override("font", MenuTheme.FONT)
	_site_label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_site_label.add_theme_color_override("font_color", MenuTheme.BONE)
	_site_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_site_label)
	_timer_back = _bar(DARK)
	_timer_fill = _bar(MenuTheme.EMBER)
	_defuse_mark = _bar(MenuTheme.BONE)
	_defuse_mark.size = Vector2(2.0, TIMER_SIZE.y)
	_progress_back = _bar(DARK)
	_progress_fill = _bar(MenuTheme.EMBER)
	_carried = TextureRect.new()
	_carried.texture = SabotageArt.charge()
	_carried.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_carried.stretch_mode = TextureRect.STRETCH_SCALE
	_carried.size = Vector2(16, 12) * 6.0
	_carried.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_carried)
	_heartbeat = AudioStreamPlayer.new()
	_heartbeat.name = "SabotageClutchHeartbeat"
	_heartbeat.bus = &"Effects" if AudioServer.get_bus_index(&"Effects") >= 0 else &"Master"
	_heartbeat.volume_db = -3.0
	if ResourceLoader.exists(HEARTBEAT_PATH):
		_heartbeat.stream = load(HEARTBEAT_PATH)
	add_child(_heartbeat)
	hide_all()
	resized.connect(_layout)
	_layout()


func _exit_tree() -> void:
	silence()


func silence() -> void:
	if _heartbeat != null:
		_heartbeat.stop()
		_heartbeat.stream = null


func _pip(color: Color) -> ColorRect:
	var pip: ColorRect = ColorRect.new()
	pip.color = color
	pip.size = PIP_SIZE
	pip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(pip)
	return pip


func _bar(color: Color) -> ColorRect:
	var bar: ColorRect = ColorRect.new()
	bar.color = color
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(bar)
	return bar


func hide_all() -> void:
	for pip: ColorRect in _union_pips + _coalition_pips:
		pip.visible = false
	_timer_icon.visible = false
	_timer_icon.modulate = MenuTheme.UNTINTED
	if _site_back != null:
		_site_back.visible = false
	if _site_label != null:
		_site_label.visible = false
	_timer_back.visible = false
	_timer_fill.visible = false
	if _defuse_mark != null:
		_defuse_mark.visible = false
	_progress_back.visible = false
	_progress_fill.visible = false
	_carried.visible = false
	if _heartbeat != null:
		_heartbeat.stop()
	_heartbeat_in = 0.0
	_urgent = false
	tension_active = false
	site_shown = ""
	defuse_viable = true
	progress_shown = -1.0
	timer_shown = -1.0
	carrying = false


func _layout() -> void:
	# The canvas the HUD draws on, whatever this Control's own rect became.
	var screen: Vector2 = get_viewport_rect().size if is_inside_tree() else Vector2(1280.0, 720.0)
	var width: float = screen.x if screen.x > 0.0 else 1280.0
	var height: float = screen.y if screen.y > 0.0 else 720.0
	var centre: float = width * 0.5
	var top: float = header_origin
	for i: int in range(MAX_PIPS):
		_union_pips[i].position = Vector2(centre - 44.0 - (i + 1) * (PIP_SIZE.x + PIP_GAP), top)
		_coalition_pips[i].position = Vector2(centre + 44.0 + i * (PIP_SIZE.x + PIP_GAP), top)
	_timer_icon.position = Vector2(centre - _timer_icon.size.x * 0.5, top - 4.0)
	if _site_back != null and _site_label != null:
		var badge_pos := Vector2(_timer_icon.position.x + _timer_icon.size.x + 6.0, top + 4.0)
		_site_back.position = badge_pos
		_site_label.position = badge_pos
	_timer_back.position = Vector2(centre - TIMER_SIZE.x * 0.5, top + _timer_icon.size.y)
	_timer_back.size = TIMER_SIZE
	_timer_fill.position = _timer_back.position + Vector2(1, 1)
	if _defuse_mark != null:
		var cutoff: float = clampf(float(SabotageState.DEFAULT_DEFUSE_TICKS) / maxf(float(_charge_ticks), 1.0), 0.0, 1.0)
		_defuse_mark.position = Vector2(_timer_fill.position.x + (TIMER_SIZE.x - 2.0) * cutoff - 1.0, _timer_back.position.y)
	_progress_back.position = Vector2(centre - PROGRESS_SIZE.x * 0.5, height * 0.5 + 64.0)
	_progress_back.size = PROGRESS_SIZE
	_progress_fill.position = _progress_back.position + Vector2(2, 2)
	_carried.position = Vector2(width * 0.27 - _carried.size.x * 0.5, height - _carried.size.y - 70.0)


## One snapshot. `progress_owner` is true when the plant or defuse under way
## belongs to whoever this view is looking through.
func apply(state: Dictionary, charge_ticks: int, progress_owner: bool, carried: bool) -> void:
	if state.is_empty():
		hide_all()
		return
	_charge_ticks = maxi(charge_ticks, 1)
	_layout()
	var alive: Dictionary = state.get("alive", {})
	_fill_pips(_union_pips, int(alive.get("union", 0)))
	_fill_pips(_coalition_pips, int(alive.get("coalition", 0)))
	var share: float = SabotageState.charge_fraction(state, charge_ticks)
	var planted: bool = share >= 0.0
	_timer_icon.visible = planted
	_timer_back.visible = planted
	_timer_fill.visible = planted
	timer_shown = share
	site_shown = SabotageState.planted_site(state)
	defuse_viable = SabotageState.defuse_possible(state)
	_timer_icon.modulate = MenuTheme.DANGER if (planted and not defuse_viable) else MenuTheme.UNTINTED
	if _site_back != null and _site_label != null:
		var show_site: bool = planted and not site_shown.is_empty()
		_site_back.visible = show_site
		_site_label.visible = show_site
		if show_site:
			_site_label.text = site_shown
			_site_back.color = MenuTheme.DANGER if not defuse_viable else MenuTheme.INK
			_site_label.add_theme_color_override("font_color", MenuTheme.BONE)
	if _defuse_mark != null:
		_defuse_mark.visible = planted
		var cutoff: float = clampf(float(SabotageState.DEFAULT_DEFUSE_TICKS) / maxf(float(_charge_ticks), 1.0), 0.0, 1.0)
		_defuse_mark.position = Vector2(_timer_fill.position.x + (TIMER_SIZE.x - 2.0) * cutoff - 1.0, _timer_back.position.y)
		_defuse_mark.color = MenuTheme.DANGER if not defuse_viable else MenuTheme.BONE
	_urgent = planted and int(state.get("clock_ticks", 0)) <= URGENT_TICKS
	var phase: String = str(state.get("phase", ""))
	var in_clutch: bool = not SabotageState.clutch_id(state).is_empty() and phase in ["live", "planted"]
	var next_tension: bool = in_clutch or _urgent
	if next_tension and not tension_active:
		_heartbeat_in = 0.0
	elif not next_tension and tension_active and _heartbeat != null:
		_heartbeat.stop()
	tension_active = next_tension
	if planted:
		_timer_fill.size = Vector2((TIMER_SIZE.x - 2.0) * share, TIMER_SIZE.y - 2.0)
		if not defuse_viable:
			_timer_fill.color = MenuTheme.MUTED
		else:
			_timer_fill.color = MenuTheme.EMBER
	var progress: float = SabotageState.progress_fraction(state) if progress_owner else -1.0
	_progress_back.visible = progress >= 0.0
	_progress_fill.visible = progress >= 0.0
	progress_shown = progress
	if progress >= 0.0:
		var kind: String = str((state.get("progress", {}) as Dictionary).get("kind", "plant"))
		_progress_fill.color = MenuTheme.EMBER if kind == "plant" else MenuTheme.BONE
		_progress_fill.size = Vector2((PROGRESS_SIZE.x - 4.0) * progress, PROGRESS_SIZE.y - 4.0)
	carrying = carried
	_carried.visible = carried


func _fill_pips(pips: Array[ColorRect], count: int) -> void:
	for i: int in range(pips.size()):
		pips[i].visible = i < count


func _process(delta: float) -> void:
	if tension_active and _heartbeat != null:
		_heartbeat_in -= delta
		if _heartbeat_in <= 0.0:
			_heartbeat_in = HEARTBEAT_SECONDS
			heartbeat_count += 1
			if _heartbeat.stream != null:
				_heartbeat.play()
	if _timer_fill == null or not _timer_fill.visible:
		return
	if not defuse_viable:
		# Point of no return: muted fill + solid danger icon so defenders and
		# watchers know immediately that time for a defuse has passed.
		_timer_fill.color = MenuTheme.MUTED
		_timer_icon.modulate = MenuTheme.DANGER
		return
	# The last ten seconds flash, in time with the faster beeps (held steady
	# when reduced motion is active).
	var on: bool = not _urgent or reduced_motion or fmod(Time.get_ticks_msec() / 250.0, 2.0) < 1.0
	_timer_fill.color = MenuTheme.DANGER if (_urgent and on) else (MenuTheme.BONE if _urgent else MenuTheme.EMBER)
	_timer_icon.modulate = MenuTheme.UNTINTED if on else MenuTheme.DANGER
