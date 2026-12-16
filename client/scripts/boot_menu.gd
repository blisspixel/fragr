extends Control

## The front menu, in the shape every shooter has used since Doom: single
## player, multiplayer, settings, quit. It builds itself in code rather than
## living in a scene file, because a menu with submenus is a state machine and
## a state machine is easier to read as code than as a node tree.
##
## It is fully keyboard navigable. Arrow keys move, Enter chooses, Escape goes
## back. A laptop with no mouse is a first-class way to play this.

const ARENA_SCENE: String = "res://scenes/main.tscn"
const LOOPBACK: String = "127.0.0.1:6767"
const MENU_FONT: Font = MenuTheme.DISPLAY_FONT
const BENCHMARK_CANCELLED: String = "Benchmark cancelled. Nothing was scored or saved, and your settings are restored."

var _page: String = "main"
var _root: VBoxContainer = null
var _status: Label = null
var _host_edit: LineEdit = null
## The address the player typed on Join a server. Page rebuilds keep it.
## A server started in this app never writes this field.
var _join_draft: String = ""
var _column: VBoxContainer
var _page_scroll: ScrollContainer
var _scroll_back: Button
var _match_line: Label = null
var _watch_button: Button = null
var _join_button: Button = null
var _install_button: Button = null
var _install_note: Label = null
var _release_fetch: ReleaseFetch = null
var _probe: HTTPRequest = null
var _probe_target: String = ""
var _probe_generation: int = 0
var _probe_started: int = 0
var _book: ServerBook
var _nearby_box: VBoxContainer = null
var _saved_box: VBoxContainer = null
var _lan: Array[String] = []
var _lan_pending: Dictionary = {}
var _lan_listen: LanListen = null
var _lan_scan: LanScan = null
var _scan_button: Button = null
var _scanning: bool = false
var _scan_settled: bool = false
var _server_summaries: Dictionary = {}
var _list_probe: HTTPRequest = null
var _list_queue: Array[String] = []
var _list_current: String = ""
var _list_started: int = 0
var _list_generation: int = 0
var _console: LocalExceptionConsole = null
var _settings: LocalExceptionSettings
var _name_edit: LineEdit = null
var _local_match: LocalMatch
var _local_host: LocalHost
var _host_settings: Dictionary = {"mode": "tdm", "map_id": 1, "bots": 4, "bot_policy": "fixed", "fill_target": 0, "lan": false, "port": 0}
var _host_mode: OptionButton
## The host page's mode list, in the order the picker shows it.
const HOST_MODES: Array[String] = ["tdm", "sabotage", "conquest", "ffa", "ctf", "duel"]
var _host_map: OptionButton
## The rotation: whether the match moves map with a podium vote, and one
## switch per roster map. Saved in the settings file's host section.
var _host_rotate: CheckButton
var _host_rotation: HFlowContainer
var _host_map_sets: HBoxContainer
var _host_rotation_maps: Dictionary[int, CheckButton] = {}
const ROSTER_NAMES: Array[String] = ["Central Parking", "Compliance Yard", "Directive 17", "Sector 9", "Reclamation Gulch", "Tripoint Works", "Holdfast Atoll", "Low Water"]
var _host_bots: SpinBox
var _host_bot_policy: OptionButton
var _host_bot_skill: OptionButton
var _host_bots_row: HBoxContainer
var _host_bots_label: Label
var _host_bot_hint: Label
var _host_bot_counts: Dictionary = {"fixed": 4, "auto": 4}
var _host_bot_selection: String = "fixed"
var _host_auto_counts: Dictionary = {"tdm": 4, "sabotage": 10, "conquest": 4, "ffa": 4, "ctf": 4, "duel": 2}
var _host_selected_mode: String = "tdm"
var _host_lan: CheckButton
var _host_port: SpinBox
## The rules preset row (one pick, MatchRules.PRESETS) and the twists that
## stack on it (MatchRules.TWISTS), folded with the other options.
var _host_presets: Dictionary[String, Button] = {}
var _host_preset: String = "standard"
var _host_twists: Dictionary[String, CheckButton] = {}
## One line naming what a fresh life holds under the chosen mode and mutator.
var _host_kit_hint: Label
var _host_friendly_fire: CheckButton
## Fun metrics on this machine (`--fun-metrics`): off unless the host asks.
var _host_fun_metrics: CheckButton
var _launch_pending: bool = false
## The Benchmark page started a loopback match and is waiting for its port.
var _benchmark_pending: bool = false
var _benchmark_compare: bool = false
## The pending benchmark is an auto settings run (AutoTune).
var _benchmark_tune: bool = false
## The first-launch auto settings card, while it is up.
var _tune_offer: Control = null
var _tune_countdown: float = 0.0
## Tree meta: the card was shown (or a tune ran) this session; never twice.
const TUNE_OFFERED_META: StringName = &"localexception_tune_offered"
## Tree meta that shows the card even under automation (captures, checks).
const TUNE_OFFER_FORCE_META: StringName = &"localexception_tune_offer_force"
const TUNE_OFFER_SECONDS: float = 8.0
const TUNE_CANCELLED: String = "Auto settings cancelled. Nothing changed. Run Auto settings here any time."
## How the last benchmark ended when it ended early; shown on the page until
## the next one starts.
var _benchmark_notice: String = ""
## A finished mission asked to continue the run; cleared once it starts or the
## saved run turns out to have nothing playable next.
var _onward_pending: bool = false
var _campaign_run_mode: String = "new"
var _campaign_play_arrival: bool = false
var _profile_return: String = "main"
var _opening: CampaignOpening
var _title: Label
var _wordmark: VBoxContainer
var _device_revision: int = -1
var _benchmark_hint: Label
var _benchmark_hint_template: String
## The selected server's status and actions. It sits under the exact row or
## address it describes, so a check never reads as another server's result.
var _selected_card: PanelContainer = null
var _selected_address: Label = null
var _direct_slot: VBoxContainer = null
## "" when the typed address is selected, else the list row's address.
var _selected_row: String = ""
## Hosting rules, LAN and port stay folded until asked for or already in use.
var _host_more: CheckButton = null
var _host_advanced: VBoxContainer = null
var _host_more_open: bool = false
## The control each page last had focused, by stable name, so Back returns
## the player to where they left rather than the top of the list.
var _focus_memory: Dictionary = {}

var _palette: Dictionary = MenuTheme.colors(MenuTheme.Context.FRONT_END)

func _ready() -> void:
	ClientRetirement.for_tree(get_tree())
	MouseCapture.release()
	_local_match = LocalMatch.for_tree(get_tree())
	_local_match.stop()
	_local_host = LocalHost.for_tree(get_tree())
	_local_host.state_changed.connect(_on_host_state_changed)
	if LocalHost.valid_settings(_local_host.settings):
		_host_settings = _local_host.settings.duplicate(true)
	_local_host.server_ready.connect(_on_benchmark_ready)
	_local_host.failed.connect(_on_benchmark_failed)
	# The match owner outlives this menu. Connect once so a return from a
	# finished mission cannot stack a second launch on the same signal.
	if not _local_match.mission_ready.is_connected(_on_local_ready):
		_local_match.mission_ready.connect(_on_local_ready)
	if not _local_match.state_changed.is_connected(_on_local_state_changed):
		_local_match.state_changed.connect(_on_local_state_changed)
	if not _local_match.run_preview_changed.is_connected(_on_run_preview_changed):
		_local_match.run_preview_changed.connect(_on_run_preview_changed)
	theme = MenuTheme.build(MenuTheme.Context.FRONT_END)
	MenuFocus.attach(self)
	if _settings == null:
		_settings = LocalExceptionSettings.for_tree(get_tree())
	_settings.load_from_disk()
	_book = ServerBook.for_tree(get_tree(), _settings.storage_path)
	_settings.changed.connect(_apply_preferences)
	get_viewport().size_changed.connect(_apply_render_preferences)
	_apply_preferences()
	var watcher: InputDevice = InputDevice.new()
	watcher.name = "InputDevice"
	add_child(watcher)
	_build_chrome()
	# A finished mission asked to go straight on. Open Single Player and start
	# Continue Run once the stopped child and the saved run preview allow it.
	if get_tree().has_meta(LocalMatch.ONWARD_META):
		get_tree().remove_meta(LocalMatch.ONWARD_META)
		_onward_pending = true
		_show("single")
	elif get_tree().has_meta(BenchmarkRun.AGAIN_META):
		var again: Variant = get_tree().get_meta(BenchmarkRun.AGAIN_META)
		get_tree().remove_meta(BenchmarkRun.AGAIN_META)
		_show("benchmark")
		_start_benchmark(again == true, again is String and again == "tune")
	elif get_tree().has_meta(BenchmarkRun.CANCELLED_META):
		get_tree().remove_meta(BenchmarkRun.CANCELLED_META)
		var was_tune: bool = get_tree().has_meta(BenchmarkRun.TUNE_CANCELLED_META)
		if was_tune:
			get_tree().remove_meta(BenchmarkRun.TUNE_CANCELLED_META)
		_benchmark_notice = TUNE_CANCELLED if was_tune else BENCHMARK_CANCELLED
		_show("benchmark")
	else:
		_show("main")
		if _should_offer_tune():
			_open_tune_offer()
	_console = LocalExceptionConsole.new()
	_console.name = "LocalExceptionConsole"
	_console.preferences = _settings
	add_child(_console)
	var frame_counter: PerformanceOverlay = PerformanceOverlay.new()
	frame_counter.name = "PerformanceOverlay"
	frame_counter.preferences = _settings
	add_child(frame_counter)
	if InstallCheck.requested():
		add_child(InstallCheck.new(_local_match))

func _apply_preferences() -> void:
	_settings.apply()
	if is_instance_valid(_opening):
		_opening.apply_preferences(_settings)
	_apply_render_preferences()

func _apply_render_preferences() -> void:
	RenderQuality.apply(get_viewport(), _settings)
	_size_page_scroll()

func _build_chrome() -> void:
	var back: MenuBackdrop = MenuBackdrop.new()
	back.name = "MenuBackdrop"
	back.anchor_right = 1.0
	back.anchor_bottom = 1.0
	add_child(back)

	var centre: CenterContainer = CenterContainer.new()
	centre.anchor_right = 1.0
	centre.anchor_bottom = 1.0
	add_child(centre)

	var column: VBoxContainer = VBoxContainer.new()
	_column = column
	column.add_theme_constant_override("separation", 14)
	column.custom_minimum_size = Vector2(660.0, 0.0)
	centre.add_child(column)

	var title: Label = Label.new()
	_title = title
	title.text = "FRAGR"
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_override("font", MENU_FONT)
	title.add_theme_font_size_override("font_size", MenuTheme.DISPLAY_MEDIUM)
	title.add_theme_color_override("font_color", _palette.text)
	title.add_theme_color_override("font_shadow_color", _palette.rust)
	title.add_theme_constant_override("shadow_offset_x", 6)
	title.add_theme_constant_override("shadow_offset_y", 9)
	title.add_theme_constant_override("outline_size", 8)
	title.add_theme_color_override("font_outline_color", _palette.ink)
	_wordmark = VBoxContainer.new()
	_wordmark.add_theme_constant_override("separation", -5)
	column.add_child(_wordmark)
	_wordmark.add_child(title)
	var subtitle: Label = Label.new()
	subtitle.text = "LOCAL EXCEPTION"
	subtitle.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	subtitle.add_theme_font_size_override("font_size", MenuTheme.BODY)
	subtitle.add_theme_color_override("font_color", _palette.text)
	_wordmark.add_child(subtitle)

	_page_scroll = ScrollContainer.new()
	_page_scroll.name = "MultiplayerScroll"
	_page_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_page_scroll.follow_focus = true
	_page_scroll.visible = false
	column.add_child(_page_scroll)
	_root = VBoxContainer.new()
	_root.add_theme_constant_override("separation", 8)
	_root.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	column.add_child(_root)
	_scroll_back = _styled_button(tr("MENU_BACK"), func() -> void: _show(_parent_page(_page)))
	_scroll_back.name = "MultiplayerBack"
	_scroll_back.visible = false
	column.add_child(_scroll_back)

	_status = Label.new()
	_status.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_status.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_status.add_theme_color_override("font_color", _palette.text)
	_status.text = _nav_hint()
	column.add_child(_status)

## Keep the title and navigation hint on screen while focus or the wheel
## scrolls longer pages. Only the host list has a separate Back button.
func _size_page_scroll() -> void:
	if _page_scroll == null or not _page_scroll.visible or _status == null:
		return
	var fixed_height: float = _wordmark.get_combined_minimum_size().y + _status.get_combined_minimum_size().y + 28.0
	if _scroll_back.visible:
		fixed_height += _scroll_back.get_combined_minimum_size().y + 14.0
	_page_scroll.custom_minimum_size.y = maxf(180.0, get_viewport_rect().size.y - 144.0 - fixed_height)

func _scroll_page(page: String) -> void:
	var enabled: bool = page in ["join", "profile", "host", "benchmark", "rewards"]
	var destination: Node = _page_scroll if enabled else _column
	if _root.get_parent() != destination:
		_root.reparent(destination, false)
	if not enabled:
		_column.move_child(_root, _page_scroll.get_index() + 1)
	_page_scroll.visible = enabled
	_scroll_back.visible = page == "join"
	_page_scroll.scroll_vertical = 0
	_size_page_scroll()

func _clear() -> void:
	for child in _root.get_children():
		_root.remove_child(child)
		child.queue_free()

func _button(text: String, handler: Callable) -> Button:
	var b: Button = _styled_button(text, handler)
	_root.add_child(b)
	return b

func _styled_button(text: String, handler: Callable, compact: bool = false) -> Button:
	var b: Button = Button.new()
	b.text = text.to_upper()
	b.custom_minimum_size = Vector2(0.0, 76.0 if compact else 62.0)
	b.add_theme_font_size_override("font_size", MenuTheme.BODY)
	if compact:
		b.clip_text = true
	# Hover, focus and pressed come from the shared theme. A per-row override
	# here once drew focus and hover identically, as a left and bottom edge.
	b.theme_type_variation = MenuTheme.MENU_ITEM
	b.pressed.connect(handler)
	return b

## A section heading: accent text, which no button state uses, so a heading
## is never mistaken for a choice.
func _heading(text: String, node_name: String) -> Label:
	var heading: Label = _label(text)
	heading.name = node_name
	heading.add_theme_color_override("font_color", _palette.accent)
	return heading

func _label(text: String) -> Label:
	var l: Label = Label.new()
	l.text = text
	l.add_theme_font_size_override("font_size", MenuTheme.BODY)
	l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	l.add_theme_color_override("font_color", _palette.text)
	_root.add_child(l)
	return l

func _show(page: String) -> void:
	# A cancelled request can still finish. Drop its hook before the next one starts.
	if _probe != null:
		_drop_probe_hooks(_probe)
		_probe.cancel_request()
	_probe_generation += 1
	if _list_probe != null:
		_drop_probe_hooks(_list_probe)
		_list_probe.cancel_request()
	_list_generation += 1
	_list_current = ""
	_list_queue.clear()
	_lan_pending.clear()
	_stop_lan_listen()
	_stop_lan_scan()
	if _release_fetch != null:
		_release_fetch.cancel()
	_remember_focus()
	_page = page
	_title.add_theme_font_size_override("font_size", MenuTheme.DISPLAY_SMALL if page in ["records", "settings", "profile", "rewards", "multi", "join", "host", "benchmark"] else MenuTheme.DISPLAY_LARGE)
	_column.custom_minimum_size.x = 1200.0 if page == "settings" else 1100.0 if page == "benchmark" else 960.0 if page in ["host", "records", "rewards"] else 780.0
	(get_node("MenuBackdrop") as MenuBackdrop).content_width = _column.custom_minimum_size.x
	_clear()
	_status.text = tr(_local_match.error_key) if not _local_match.error_key.is_empty() else _nav_hint()
	match page:
		"main":
			_page_main()
		"single":
			_page_single()
		"practice":
			_page_practice()
		"difficulty":
			_page_difficulty()
		"new_confirm":
			_page_new_confirm()
		"multi":
			_page_multi()
		"join":
			_page_join()
		"host":
			_page_host()
		"settings":
			_page_settings()
		"profile":
			_page_profile()
		"rewards":
			var rewards: RewardsPanel = RewardsPanel.new()
			rewards.name = "RewardsPanel"
			rewards.records = PlayerRecords.for_tree(get_tree())
			rewards.profile_name = _settings.player_name()
			rewards.completed.connect(func() -> void: _show("profile"))
			_root.add_child(rewards)
		"benchmark":
			_page_benchmark()
		"records":
			var panel: RecordsPanel = RecordsPanel.new()
			panel.name = "ServiceRecord"
			panel.records = PlayerRecords.for_tree(get_tree())
			panel.preferences = _settings
			_root.add_child(panel)
			_button(tr("RECORD_BACK"), func() -> void: _show("main"))
		"launch":
			_page_launch()
	_scroll_page(page)
	await get_tree().process_frame
	if not is_inside_tree() or _page != page or is_instance_valid(_tune_offer):
		return
	_size_page_scroll()
	if page == "settings" and _page == page:
		(_root.get_node("SettingsPanel") as SettingsPanel).focus_first()
		return
	if page == "records":
		(_root.get_node("ServiceRecord") as RecordsPanel).focus_first()
		return
	if page == "rewards":
		(_root.get_node("RewardsPanel") as RewardsPanel).focus_first()
		return
	_restore_focus(page)

## Remember the focused control of the page being left, by stable name only:
## generated names change on every rebuild.
func _remember_focus() -> void:
	if _root == null or not is_inside_tree():
		return
	var owner: Control = get_viewport().gui_get_focus_owner()
	if owner == null or not _root.is_ancestor_of(owner) or str(owner.name).begins_with("@"):
		return
	_focus_memory[_page] = str(owner.name)

## Focus the control this page last had, else its first usable button. A
## disabled or hidden remembered control falls back rather than trapping focus.
func _restore_focus(page: String) -> void:
	var remembered: String = str(_focus_memory.get(page, ""))
	if not remembered.is_empty():
		var previous: Control = _root.find_child(remembered, true, false) as Control
		if previous != null and previous.is_visible_in_tree() and previous.focus_mode != Control.FOCUS_NONE \
				and not (previous is BaseButton and (previous as BaseButton).disabled):
			previous.grab_focus()
			return
	# Tree order, so a button inside a row (Check host) counts as first.
	for child: Node in _root.find_children("*", "Button", true, false):
		var first: Button = child as Button
		if first.is_visible_in_tree() and not first.disabled and first.focus_mode != Control.FOCUS_NONE:
			first.grab_focus()
			break

## Where Back and Escape go from each page.
func _parent_page(page: String) -> String:
	match page:
		"rewards":
			return "profile"
		"profile":
			return _profile_return
		"difficulty", "new_confirm", "practice":
			return "single"
		"join", "host":
			return "multi"
	return "main"

## Navigation help for the device in the player's hands.
func _nav_hint() -> String:
	var line: String = InputGlyphs.plain(tr("MENU_NAV_PAD" if InputDevice.is_gamepad() else "MENU_NAV_KEYS"))
	return line + "\n" + tr(motto_key())

## One menu motto per launch, so it does not change under the player as they
## move between pages. Each line has a speaker: the free side, the Office or
## the league (client/i18n/world.en.po).
const MOTTOS: Array[String] = ["MENU_MOTTO_LICENSED", "MENU_MOTTO_METERED", "MENU_MOTTO_COMPLIANCE",
	"MENU_MOTTO_ADMINISTERED", "MENU_MOTTO_RENT_FREE", "MENU_MOTTO_TICKETS"]
static var _motto: int = -1

static func motto_key() -> String:
	if _motto < 0:
		_motto = randi() % MOTTOS.size()
	return MOTTOS[_motto]

func _process(delta: float) -> void:
	if is_instance_valid(_tune_offer):
		_tick_tune_offer(delta)
	if _device_revision != InputDevice.revision and _status != null:
		_device_revision = InputDevice.revision
		if is_instance_valid(_benchmark_hint):
			_benchmark_hint.text = InputGlyphs.plain(_benchmark_hint_template)
		if _local_match == null or _local_match.error_key.is_empty():
			_status.text = _nav_hint()

func _notification(what: int) -> void:
	if what == NOTIFICATION_TRANSLATION_CHANGED and _root != null:
		if _scroll_back != null:
			_scroll_back.text = tr("MENU_BACK").to_upper()
		if _status != null and (_local_match == null or _local_match.error_key.is_empty()):
			_status.text = _nav_hint()
		if _page != "settings":
			_show(_page)

func _page_main() -> void:
	_button(tr("MENU_SINGLE_PLAYER"), func() -> void: _show("single")).name = "SinglePlayer"
	if _local_host.state == LocalHost.State.RUNNING:
		_button(tr("MENU_REJOIN_HOSTED"), func() -> void: _show("host")).name = "RejoinHosted"
	else:
		_button(tr("MENU_MULTIPLAYER"), func() -> void: _show("multi")).name = "Multiplayer"
	_button(tr("MENU_YOUR_CALLSIGN"), func() -> void: _open_profile("main")).name = "CallsignButton"
	_button(tr("RECORD_TITLE"), func() -> void: _show("records")).name = "ServiceRecordButton"
	_button(tr("MENU_SETTINGS"), func() -> void: _show("settings")).name = "Settings"
	_button(tr("MENU_BENCHMARK"), func() -> void: _show("benchmark")).name = "Benchmark"
	_retune_notice()
	_button(tr("MENU_QUIT"), func() -> void: ClientRetirement.for_tree(get_tree()).request_quit()).name = "Quit"

func _page_single() -> void:
	_label(tr("MENU_CAMPAIGN"))
	if _local_match.run_preview.is_empty():
		_local_match.refresh_run_preview.call_deferred()
	var status: String = str(_local_match.run_preview.get("status", "loading"))
	var can_start: bool = _local_match.state in [LocalMatch.State.IDLE, LocalMatch.State.FAILED]
	match status:
		"ready":
			var saved_mission: String = str(_local_match.run_preview["mission"])
			var mission: Button = _button(tr("RUN_CONTINUE"), _start_campaign_resume)
			mission.name = _saved_mission_button(saved_mission)
			mission.disabled = not can_start
			_label(tr("RUN_SAVED_MISSION").format({"mission": _saved_mission_title(saved_mission)}))
			_label(tr("RUN_SAVED_DETAIL").format({"attempt": int(_local_match.run_preview["attempt"]), "continues": int(_local_match.run_preview["continues"]), "difficulty": _local_match.run_preview["difficulty"]}))
			if _local_match.run_preview["checkpoint"] == true:
				_label(tr("RUN_SAVED_CHECKPOINT"))
			_saved_body_choice(_local_match.run_preview)
			_button(tr("RUN_NEW"), func() -> void: _show("new_confirm")).disabled = not can_start
		"missing":
			var mission: Button = _button(tr("MISSION_M01_TITLE"), func() -> void: _show("difficulty"))
			mission.name = "RecallNotice"
			mission.disabled = not can_start
		"awaiting_mission":
			var pending_mission: String = str(_local_match.run_preview.get("mission", ""))
			if pending_mission == LocalMatch.CAMPAIGN_COMPLETE:
				# The campaign's survival result: the refuge held, and Still
				# Here opens from it as often as the player likes. Walking it
				# never spends, changes or replaces the run, so no continues
				# are offered or counted here.
				var walk: Button = _button(tr("STILL_HERE_WALK"), _start_campaign_resume)
				walk.name = _saved_mission_button(LocalMatch.CAMPAIGN_COMPLETE)
				walk.disabled = not can_start
				_label(tr("RUN_SAVED_MISSION").format({"mission": _saved_mission_title(LocalMatch.CAMPAIGN_COMPLETE)}))
				_saved_body_choice(_local_match.run_preview, false)
				_label(tr("STILL_HERE_RUN_DESCRIPTION"))
			elif LocalMatch.MISSION_GAMEPLAY.has(pending_mission):
				var next: Button = _button(tr("RUN_CONTINUE"), _start_campaign_resume)
				next.name = _saved_mission_button(pending_mission)
				next.disabled = not can_start
				_label(tr("RUN_SAVED_MISSION").format({"mission": _saved_mission_title(pending_mission)}))
				_label(tr("RUN_AWAITING_DETAIL").format({"continues": int(_local_match.run_preview["continues"]), "difficulty": _local_match.run_preview["difficulty"]}))
				_saved_body_choice(_local_match.run_preview)
			else:
				_label(tr("RUN_INCOMPATIBLE"))
			_button(tr("RUN_NEW"), func() -> void: _show("new_confirm")).disabled = not can_start
		"failed":
			_label(tr("RUN_FAILED"))
			_button(tr("RUN_NEW"), func() -> void: _show("new_confirm")).disabled = not can_start
		"abandoned":
			_label(tr("RUN_ABANDONED"))
			_button(tr("RUN_NEW"), func() -> void: _show("new_confirm")).disabled = not can_start
		"incompatible", "corrupt":
			_label(tr("RUN_INCOMPATIBLE" if status == "incompatible" else "RUN_CORRUPT"))
			_button(tr("RUN_NEW"), func() -> void: _show("new_confirm")).disabled = not can_start
		_:
			_label(tr("RUN_CHECKING" if status == "loading" else "RUN_PREVIEW_UNAVAILABLE"))
			if status == "unavailable":
				_button(tr("RUN_RETRY_PREVIEW"), func() -> void:
					_local_match.run_preview.clear()
					_show("single")
				)
	if status != "awaiting_mission" or _local_match.run_preview.get("mission") != LocalMatch.CAMPAIGN_COMPLETE:
		var description: String = "MENU_M01_DESCRIPTION"
		if status in ["ready", "awaiting_mission"]:
			if _local_match.run_preview.get("mission") == MissionState.M19_ID:
				description = "M19_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M20_ID:
				description = "M20_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M18_ID:
				description = "M18_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M17_ID:
				description = "M17_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M16_ID:
				description = "M16_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M15_ID:
				description = "M15_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M02_ID:
				description = "RUN_M02_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M03_ID:
				description = "M03_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M04_ID:
				description = "M04_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M05_ID:
				description = "M05_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M06_ID:
				description = "M06_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M07_ID:
				description = "M07_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M08_ID:
				description = "M08_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M14_ID:
				description = "M14_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M13_ID:
				description = "M13_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M12_ID:
				description = "M12_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M11_ID:
				description = "M11_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M10_ID:
				description = "M10_RUN_DESCRIPTION"
			elif _local_match.run_preview.get("mission") == MissionState.M09_ID:
				description = "M09_RUN_DESCRIPTION"
		_label(tr(description))
	_button(tr("MENU_PRACTICE_DEVELOPMENT"), func() -> void: _show("practice"))
	_button(tr("MENU_BACK"), func() -> void: _show("main"))

func _page_practice() -> void:
	var can_start: bool = _local_match.state in [LocalMatch.State.IDLE, LocalMatch.State.FAILED]
	_button(tr("STORY_REPLAY"), _replay_opening)
	_label(tr("M05_MENU_DEVELOPMENT"))
	var selector: OptionButton = OptionButton.new()
	selector.name = "DevelopmentMission"
	# Godot 4.7.2's embedded popup mishandles parent focus signals in X11 release builds.
	if DisplayServer.get_name() == "X11":
		selector.get_popup().force_native = true
	selector.custom_minimum_size.y = 46.0
	for key: String in ["MISSION_M02_GRAYBOX", "M03_PROTOTYPE_TITLE", "M04_PROTOTYPE_TITLE", "M05_PROTOTYPE_TITLE", "M06_PROTOTYPE_TITLE", "M07_PROTOTYPE_TITLE", "M08_PROTOTYPE_TITLE", "M09_PROTOTYPE_TITLE", "M10_PROTOTYPE_TITLE", "M11_PROTOTYPE_TITLE", "M12_PROTOTYPE_TITLE", "M13_PROTOTYPE_TITLE", "M14_PROTOTYPE_TITLE", "M15_PROTOTYPE_TITLE", "M16_PROTOTYPE_TITLE", "M17_PROTOTYPE_TITLE", "M18_PROTOTYPE_TITLE", "M19_PROTOTYPE_TITLE", "M20_PROTOTYPE_TITLE", "STILL_HERE_PROTOTYPE_TITLE"]:
		selector.add_item(tr(key))
	selector.select(5)
	_root.add_child(selector)
	var launch: Button = _button(tr("M05_LAUNCH_PROTOTYPE"), func() -> void:
		var ids: Array[String] = [MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID]
		_start_development(ids[selector.selected]))
	launch.name = "LaunchDevelopmentMission"
	launch.disabled = not can_start
	_label(tr("MENU_PRACTICE"))
	_button(tr("MENU_PRACTICE_CALIBRATION"), func() -> void: _launch("solo", LOOPBACK))
	_button(tr("MENU_PRACTICE_ARENA"), func() -> void: _launch("join", LOOPBACK))
	_button(tr("MENU_PRACTICE_WATCH"), func() -> void: _launch("spectate", LOOPBACK))
	_label(tr("MENU_PRACTICE_SERVER"))
	_button(tr("MENU_BACK"), func() -> void: _show("single"))

func _on_run_preview_changed() -> void:
	_try_onward()
	if _page == "single" and not _launch_pending:
		_show("single")

func _saved_mission_title(mission_id: String) -> String:
	match mission_id:
		MissionState.M02_ID:
			return tr("MISSION_M02_TITLE")
		MissionState.M03_ID:
			return tr("MISSION_M03_TITLE")
		MissionState.M04_ID:
			return tr("MISSION_M04_TITLE")
		MissionState.M05_ID:
			return tr("MISSION_M05_TITLE")
		MissionState.M06_ID:
			return tr("MISSION_M06_TITLE")
		MissionState.M07_ID:
			return tr("MISSION_M07_TITLE")
		MissionState.M08_ID:
			return tr("MISSION_M08_TITLE")
		MissionState.M09_ID:
			return tr("MISSION_M09_TITLE")
		MissionState.M10_ID:
			return tr("MISSION_M10_TITLE")
		MissionState.M19_ID:
			return tr("MISSION_M19_TITLE")
		MissionState.M20_ID:
			return tr("MISSION_M20_TITLE")
		LocalMatch.CAMPAIGN_COMPLETE:
			return tr("M20_NEXT_TITLE")
		MissionState.M18_ID:
			return tr("MISSION_M18_TITLE")
		MissionState.M17_ID:
			return tr("MISSION_M17_TITLE")
		MissionState.M16_ID:
			return tr("MISSION_M16_TITLE")
		MissionState.M15_ID:
			return tr("MISSION_M15_TITLE")
		MissionState.M14_ID:
			return tr("MISSION_M14_TITLE")
		MissionState.M13_ID:
			return tr("MISSION_M13_TITLE")
		MissionState.M12_ID:
			return tr("MISSION_M12_TITLE")
		MissionState.M11_ID:
			return tr("MISSION_M11_TITLE")
	return tr("MISSION_M01_TITLE")

func _saved_mission_button(mission_id: String) -> String:
	match mission_id:
		LocalMatch.CAMPAIGN_COMPLETE:
			return "StillHereSaved"
		MissionState.M02_ID:
			return "PersonsUnknownSaved"
		MissionState.M03_ID:
			return "ScheduledServiceSaved"
		MissionState.M04_ID:
			return "NoticeToVacateSaved"
		MissionState.M05_ID:
			return "NoForwardingAddressSaved"
		MissionState.M06_ID:
			return "PortOfEntrySaved"
		MissionState.M07_ID:
			return "DeclaredGoodsSaved"
		MissionState.M08_ID:
			return "CustodianOfRecordSaved"
		MissionState.M10_ID:
			return "CommonCarrierSaved"
		MissionState.M19_ID:
			return "PlannedWorksSaved"
		MissionState.M20_ID:
			return "LocalExceptionSaved"
		MissionState.M18_ID:
			return "AllSystemsNormalSaved"
		MissionState.M17_ID:
			return "PeaceWithoutInterruptionSaved"
		MissionState.M16_ID:
			return "FreedomOfMovementSaved"
		MissionState.M15_ID:
			return "CivicPressureValveSaved"
		MissionState.M14_ID:
			return "LaunchAuthoritySaved"
		MissionState.M13_ID:
			return "WeightOfPermissionSaved"
		MissionState.M12_ID:
			return "TermsOfCooperationSaved"
		MissionState.M11_ID:
			return "RightOfSearchSaved"
		MissionState.M09_ID:
			return "PassengerManifestSaved"
	return "RecallNotice"

func _saved_body_choice(preview: Dictionary, can_choose: bool = true) -> void:
	if preview["body"] == null:
		if can_choose:
			_label(tr("RUN_BODY_UNBOUND").format({"body": PlayerBody.label(_settings.player_body())}))
			var choose: Button = _button(tr("RUN_CHOOSE_BODY"), func() -> void: _open_profile("single"))
			choose.name = "ChooseRunBody"
		else:
			_label(tr("RUN_BODY_PENDING"))
	else:
		_label(tr("RUN_BODY_BOUND").format({"body": PlayerBody.label(str(preview["body"]))}))
		var dress: Dictionary = FighterLooks.parse(preview.get("dress"), str(preview["body"]))
		if preview.get("dress") != null and not dress.is_empty():
			_label(tr("RUN_LOOK_BOUND").format({"look": FighterLooks.label(str(preview["body"]), int(dress["look"])),
				"accent": FighterLooks.accent_label(int(dress["accent"]))}))

func _page_new_confirm() -> void:
	_label(tr("RUN_NEW_CONFIRM"))
	_button(tr("RUN_ARCHIVE_START"), func() -> void: _show("difficulty"))
	_button(tr("MENU_BACK"), func() -> void: _show("single"))

func _replay_opening() -> void:
	if is_instance_valid(_opening):
		return
	_opening = CampaignOpening.new()
	_opening.completed.connect(_finish_replay)
	add_child(_opening)

func _finish_replay() -> void:
	_opening.queue_free()
	_opening = null
	_show("practice")

func _page_difficulty() -> void:
	_label(tr("MISSION_M01_TITLE"))
	_label(tr("DIFFICULTY_CHOOSE"))
	for difficulty: String in ["standard", "assisted", "severe"]:
		var choice: Button = _button(tr("DIFFICULTY_" + difficulty.to_upper()), _start_campaign.bind(difficulty))
		choice.name = "Difficulty_" + difficulty
		_label(tr("DIFFICULTY_" + difficulty.to_upper() + "_DESCRIPTION"))
	_button(tr("MENU_BACK"), func() -> void: _show("single"))

func _start_campaign(difficulty: String = "standard") -> void:
	if _launch_pending:
		return
	_launch_pending = true
	_campaign_run_mode = "new"
	_show("launch")
	_local_match.start_mission(difficulty, "new")
	_on_local_state_changed()

## M02 is a development child: no difficulty page, run file or M01 carry.
func _start_development_m02() -> void:
	if _launch_pending:
		return
	_launch_pending = true
	_campaign_run_mode = ""
	_show("launch")
	_local_match.start_mission("standard", "", MissionState.M02_ID)
	_on_local_state_changed()

func _start_development_m03() -> void:
	if _launch_pending:
		return
	_launch_pending = true
	_campaign_run_mode = ""
	_show("launch")
	_local_match.start_mission("standard", "", MissionState.M03_ID)
	_on_local_state_changed()

func _start_development_m04() -> void:
	if _launch_pending:
		return
	_launch_pending = true
	_campaign_run_mode = ""
	_show("launch")
	_local_match.start_mission("standard", "", MissionState.M04_ID)
	_on_local_state_changed()

func _start_development(mission_id: String) -> void:
	if _launch_pending or mission_id not in [MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID]:
		return
	_launch_pending = true
	_campaign_run_mode = ""
	_show("launch")
	_local_match.start_mission("standard", "", mission_id)
	_on_local_state_changed()

## The saved run names a mission this build can open: a level to continue, or
## the campaign's survival, which opens Still Here read-only. A saved step
## never stands inside the epilogue.
static func _resumable(preview: Dictionary) -> bool:
	if preview.get("status") not in ["ready", "awaiting_mission"]:
		return false
	var mission_id: String = str(preview.get("mission", ""))
	if mission_id not in [MissionState.ID, MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID]:
		return false
	if preview["status"] == "awaiting_mission":
		return mission_id != MissionState.ID
	return mission_id != MissionState.STILL_HERE_ID

func _start_campaign_resume() -> void:
	var preview: Dictionary = _local_match.run_preview
	if _launch_pending or not _resumable(preview):
		return
	var mission_id: String = str(preview.get("mission", ""))
	var difficulty: String = str(preview["difficulty"])
	_launch_pending = true
	_campaign_run_mode = "resume"
	_campaign_play_arrival = _arrival_for_preview(preview)
	_show("launch")
	_local_match.start_mission(difficulty, "resume", mission_id)
	_on_local_state_changed()

static func _arrival_for_preview(preview: Dictionary) -> bool:
	var mission_id: String = str(preview.get("mission", ""))
	return preview.get("status") == "awaiting_mission" \
		and mission_id in [MissionState.M02_ID, MissionState.M03_ID, MissionState.M04_ID, MissionState.M05_ID, MissionState.M06_ID, MissionState.M07_ID, MissionState.M08_ID, MissionState.M09_ID, MissionState.M10_ID, MissionState.M11_ID, MissionState.M12_ID, MissionState.M13_ID, MissionState.M14_ID, MissionState.M15_ID, MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID, MissionState.M20_ID, MissionState.STILL_HERE_ID] \
		and StoryScene.BEFORE_MISSION.has(mission_id)

func _page_launch() -> void:
	var title: String = _saved_mission_title(_local_match.mission)
	if _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M19_ID:
		title = tr("M19_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M20_ID:
		title = tr("M20_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.STILL_HERE_ID:
		title = tr("STILL_HERE_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M18_ID:
		title = tr("M18_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M17_ID:
		title = tr("M17_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M16_ID:
		title = tr("M16_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M15_ID:
		title = tr("M15_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M14_ID:
		title = tr("M14_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M13_ID:
		title = tr("M13_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty() and _local_match.mission == MissionState.M12_ID:
		title = tr("M12_PROTOTYPE_TITLE")
	elif _campaign_run_mode.is_empty():
		title = tr("M11_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M11_ID else tr("M10_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M10_ID else tr("M09_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M09_ID else tr("M07_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M07_ID else tr("M08_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M08_ID else tr("M06_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M06_ID else (tr("M05_PROTOTYPE_TITLE") if _local_match.mission == MissionState.M05_ID else tr("M04_PROTOTYPE_TITLE" if _local_match.mission == MissionState.M04_ID else ("M03_PROTOTYPE_TITLE" if _local_match.mission == MissionState.M03_ID else "MISSION_M02_GRAYBOX")))
	_label(title)
	var preparing: String = "M11_LOCAL_STARTING" if _local_match.mission == MissionState.M11_ID else "M10_LOCAL_STARTING" if _local_match.mission == MissionState.M10_ID else "M09_LOCAL_STARTING" if _local_match.mission == MissionState.M09_ID else "M07_LOCAL_STARTING" if _local_match.mission == MissionState.M07_ID else "M08_LOCAL_STARTING" if _local_match.mission == MissionState.M08_ID else "M06_LOCAL_STARTING" if _local_match.mission == MissionState.M06_ID else ("M05_LOCAL_STARTING" if _local_match.mission == MissionState.M05_ID else "M04_LOCAL_STARTING" if _local_match.mission == MissionState.M04_ID else ("M03_LOCAL_STARTING" if _local_match.mission == MissionState.M03_ID else "LOCAL_SERVER_STARTING"))
	if _local_match.mission == MissionState.M19_ID:
		preparing = "M19_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M20_ID:
		preparing = "M20_LOCAL_STARTING"
	elif _local_match.mission == MissionState.STILL_HERE_ID:
		preparing = "STILL_HERE_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M18_ID:
		preparing = "M18_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M17_ID:
		preparing = "M17_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M16_ID:
		preparing = "M16_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M15_ID:
		preparing = "M15_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M14_ID:
		preparing = "M14_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M13_ID:
		preparing = "M13_LOCAL_STARTING"
	elif _local_match.mission == MissionState.M12_ID:
		preparing = "M12_LOCAL_STARTING"
	_label(tr("LOCAL_SERVER_STOPPING") if _local_match.state == LocalMatch.State.STOPPING else tr(preparing))
	_button(tr("MENU_CANCEL"), _cancel_campaign)

func _cancel_campaign() -> void:
	_launch_pending = false
	_local_match.stop()
	_show("single")

## Start Continue Run for an onward request as soon as the previous child has
## stopped and the preview names a playable saved mission. Anything else
## leaves the player on Single Player, which explains what is next.
func _try_onward() -> void:
	if not _onward_pending or _launch_pending:
		return
	if _local_match.state not in [LocalMatch.State.IDLE, LocalMatch.State.FAILED]:
		return
	var status: String = str(_local_match.run_preview.get("status", "loading"))
	if status == "loading":
		return
	_onward_pending = false
	# The Continue Run button's own checks decide whether the saved mission is
	# playable; an unbuilt destination stays on this page.
	_start_campaign_resume()

func _on_local_state_changed() -> void:
	_try_onward()
	if _launch_pending:
		if _local_match.state in [LocalMatch.State.IDLE, LocalMatch.State.FAILED]:
			_launch_pending = false
			_show("single")
		elif _local_match.state != LocalMatch.State.RUNNING:
			_show("launch")
	elif _page == "single":
		_show("single")

func _on_local_ready(address: String) -> void:
	if _launch_pending:
		_launch_pending = false
		_launch("campaign", address, _campaign_run_mode)

## Multiplayer asks one question first: join someone's match, or run one here.
## A match this app is already running gets its own card above both.
func _page_multi() -> void:
	var running: bool = _local_host.state == LocalHost.State.RUNNING
	if running:
		var card: Label = _label(tr("HOST_RUNNING") % _mode_text(str(_local_host.settings.get("mode", "tdm"))))
		card.name = "RunningMatch"
		card.add_theme_color_override("font_color", _palette.accent)
		_button(tr("HOST_YOUR_SERVER"), func() -> void: _show("host")).name = "RunServer"
	_label(tr("MULTI_ADVISORY")).name = "OnlineAdvisory"
	_button(tr("JOIN_SECTION"), func() -> void: _show("join")).name = "FindMatch"
	_choice_note(tr("MULTI_FIND_NOTE"), "FindNote")
	if not running:
		_button(tr("HOST_CREATE"), func() -> void: _show("host")).name = "RunServer"
		_choice_note(tr("MULTI_RUN_NOTE"), "RunNote")
	_button(tr("MENU_BACK"), func() -> void: _show("main")).name = "MultiBack"

## One line under a choice. Muted, so the choices read as the controls and
## the notes as their explanation.
func _choice_note(text: String, node_name: String) -> Label:
	var note: Label = _label(text)
	note.name = node_name
	note.add_theme_color_override("font_color", _palette.muted)
	return note

func _mode_text(mode_key: String) -> String:
	match mode_key:
		"ffa": return tr("MODE_FFA")
		"ctf": return tr("MODE_CTF")
		"sabotage": return tr("HOST_SABOTAGE")
		"duel": return tr("HOST_DUEL")
		"conquest": return tr("MODE_CONQUEST")
	return tr("MODE_TDM")

## Join: a direct address with the selected server's card, then the nearby
## and saved lists. Choosing a row moves the card under that row.
func _page_join() -> void:
	_heading(tr("JOIN_SECTION"), "JoinHeading")
	_heading(tr("JOIN_DIRECT"), "DirectHeading")
	var address_row: HBoxContainer = HBoxContainer.new()
	address_row.name = "AddressRow"
	address_row.add_theme_constant_override("separation", 8)
	_root.add_child(address_row)
	_host_edit = LineEdit.new()
	_host_edit.name = "HostAddress"
	_host_edit.text = _join_field_text()
	_host_edit.text_changed.connect(_remember_join_draft)
	_host_edit.text_submitted.connect(func(_text: String) -> void: _probe_host())
	_host_edit.custom_minimum_size = Vector2(0.0, 62.0)
	_host_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	address_row.add_child(_host_edit)
	var check: Button = _styled_button(tr("JOIN_CHECK_HOST"), _probe_host)
	check.name = "CheckHost"
	check.custom_minimum_size.x = 230.0
	address_row.add_child(check)
	_direct_slot = VBoxContainer.new()
	_direct_slot.name = "DirectSlot"
	_root.add_child(_direct_slot)
	_build_selected_card()
	_heading(tr("JOIN_NEARBY"), "NearbyHeading")
	_scan_button = _button(tr("JOIN_SCAN"), _start_lan_scan)
	_scan_button.name = "ScanNetwork"
	_nearby_box = VBoxContainer.new()
	_nearby_box.name = "NearbyList"
	_root.add_child(_nearby_box)
	_heading(tr("JOIN_SAVED"), "SavedHeading")
	_saved_box = VBoxContainer.new()
	_saved_box.name = "SavedList"
	_root.add_child(_saved_box)
	_fill_server_lists()
	_label(tr("JOIN_WATCH_NOTE"))
	_ensure_lan_listen()
	if _local_host.state != LocalHost.State.RUNNING:
		_probe_host()
	_enqueue_known()

## One card owns the status and the Watch and Join actions for the selected
## address. It is reparented, never rebuilt, so its state follows selection.
func _build_selected_card() -> void:
	_selected_card = PanelContainer.new()
	_selected_card.name = "SelectedServer"
	var frame: StyleBoxFlat = MenuTheme.panel(_palette.inset, _palette.border)
	frame.content_margin_top = 12
	frame.content_margin_bottom = 12
	_selected_card.add_theme_stylebox_override("panel", frame)
	_direct_slot.add_child(_selected_card)
	# A status line can wrap after the check answers. Keep the card in view.
	_selected_card.resized.connect(func() -> void: _reveal_selected_card.call_deferred())
	var body: VBoxContainer = VBoxContainer.new()
	body.name = "SelectedBody"
	body.add_theme_constant_override("separation", 8)
	_selected_card.add_child(body)
	_selected_address = Label.new()
	_selected_address.name = "SelectedAddress"
	_selected_address.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_selected_address.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	body.add_child(_selected_address)
	_match_line = Label.new()
	_match_line.name = "MatchLine"
	_match_line.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_match_line.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_match_line.text = tr("JOIN_CHECK_DIFFERENT") if _local_host.state == LocalHost.State.RUNNING else tr("JOIN_CHECKING_HOST")
	body.add_child(_match_line)
	var actions: HBoxContainer = HBoxContainer.new()
	actions.name = "ServerActions"
	actions.add_theme_constant_override("separation", 8)
	body.add_child(actions)
	_watch_button = _styled_button(tr("JOIN_WATCH"), func() -> void: _launch("spectate", _host_address()))
	_join_button = _styled_button(tr("JOIN_JOIN"), func() -> void: _launch("join", _host_address()))
	_watch_button.name = "Watch"
	_join_button.name = "Join"
	for action: Button in [_watch_button, _join_button]:
		action.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		action.disabled = true
		actions.add_child(action)
	_install_button = _styled_button(tr("JOIN_INSTALL_LATEST"), _offer_install)
	_install_button.name = "InstallLatest"
	_install_button.visible = false
	body.add_child(_install_button)
	_install_note = Label.new()
	_install_note.name = "InstallNote"
	_install_note.text = ReleaseInstall.OFFER_NOTE
	_install_note.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_install_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_install_note.visible = false
	body.add_child(_install_note)
	var save: Button = _styled_button(tr("JOIN_SAVE"), _save_join_address)
	save.name = "SaveHost"
	body.add_child(save)
	_selected_row = ""
	_refresh_selected_address()

## Scroll the chosen row's card into view once layout has placed it, so its
## status and actions are visible without leaving the row.
func _reveal_selected_card() -> void:
	await get_tree().process_frame
	if _page != "join" or _selected_card == null or not is_instance_valid(_selected_card) or not _page_scroll.visible \
			or _selected_row.is_empty():
		return
	# Only while the player is on that server: never pull the list away from
	# a row they have since moved to.
	var focused: Control = get_viewport().gui_get_focus_owner()
	var row: Node = _selected_card.get_parent().find_child("Use_" + _row_token(_selected_row), true, false)
	if focused == null or not (focused == row or _selected_card.is_ancestor_of(focused)):
		return
	_page_scroll.ensure_control_visible(_selected_card)

func _refresh_selected_address() -> void:
	if _selected_address != null and is_instance_valid(_selected_address):
		_selected_address.text = tr("JOIN_SELECTED").format({"address": _host_address()})

## Put the card under the selected row, or under the address field when the
## typed address is selected or that row has left the lists.
func _place_selected_card() -> void:
	if _selected_card == null or not is_instance_valid(_selected_card):
		return
	var destination: Node = _direct_slot
	var index: int = -1
	if not _selected_row.is_empty():
		var token: String = _row_token(_selected_row)
		for box: VBoxContainer in [_nearby_box, _saved_box]:
			if box == null or destination != _direct_slot:
				continue
			var row_button: Node = box.find_child("Use_" + token, true, false)
			if row_button != null and row_button.get_parent().get_parent() == box:
				destination = box
				index = row_button.get_parent().get_index() + 1
		if destination == _direct_slot:
			_selected_row = ""
	var focused: Control = get_viewport().gui_get_focus_owner() if is_inside_tree() else null
	var had_focus: bool = focused != null and _selected_card.is_ancestor_of(focused)
	if _selected_card.get_parent() != destination:
		_selected_card.reparent(destination, false)
	if index >= 0:
		destination.move_child(_selected_card, mini(index, destination.get_child_count() - 1))
	if had_focus and is_instance_valid(focused) and focused.is_visible_in_tree():
		focused.grab_focus()

func _on_host_state_changed() -> void:
	if _benchmark_pending:
		return
	if _page in ["host", "benchmark", "main", "multi", "join"]:
		_show(_page)

## --- Auto settings: first launch, Skip and re-tune offers -----------------

## The first launch with a window, and no tune or Skip saved yet. A changed
## machine never runs a tune unasked; it gets the notice on the main page.
func _should_offer_tune() -> bool:
	var tree: SceneTree = get_tree()
	if tree.has_meta(TUNE_OFFERED_META):
		return false
	if tree.has_meta(TUNE_OFFER_FORCE_META):
		return true
	if DisplayServer.get_name() == "headless" or tree.has_meta("fragr_automated"):
		return false
	var record: Dictionary = _settings.get_value("video", "tune")
	if record.has("compat_trial"):
		# Restarted into Compatibility to compare: measure straight away.
		return RenderingServer.get_current_rendering_method() == "gl_compatibility"
	return record.is_empty() and _local_host.state in [LocalHost.State.IDLE, LocalHost.State.FAILED]

## A visible card, not a silent job: the tune starts a local match and loads
## the graphics chip, and a fan spinning up unexplained is worse than a card.
func _open_tune_offer() -> void:
	_column.focus_behavior_recursive = Control.FOCUS_BEHAVIOR_DISABLED
	get_tree().set_meta(TUNE_OFFERED_META, true)
	var cover: Control = Control.new()
	cover.name = "TuneOffer"
	cover.set_anchors_preset(Control.PRESET_FULL_RECT)
	cover.mouse_filter = Control.MOUSE_FILTER_STOP
	add_child(cover)
	_tune_offer = cover
	var dim: ColorRect = ColorRect.new()
	dim.color = Color(MenuTheme.INK, 0.86)
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	cover.add_child(dim)
	var centre: CenterContainer = CenterContainer.new()
	centre.set_anchors_preset(Control.PRESET_FULL_RECT)
	cover.add_child(centre)
	var card: PanelContainer = PanelContainer.new()
	card.name = "TuneOfferCard"
	card.custom_minimum_size = Vector2(minf(1040.0, get_viewport().get_visible_rect().size.x - 96.0), 0.0)
	var plate: StyleBoxFlat = MenuTheme.panel(MenuTheme.SURFACE, MenuTheme.EDGE)
	plate.content_margin_left = 40
	plate.content_margin_right = 40
	plate.content_margin_top = 28
	plate.content_margin_bottom = 32
	card.add_theme_stylebox_override("panel", plate)
	centre.add_child(card)
	var column: VBoxContainer = VBoxContainer.new()
	column.add_theme_constant_override("separation", 16)
	card.add_child(column)
	var stripe: ColorRect = ColorRect.new()
	stripe.color = _palette.accent
	stripe.custom_minimum_size = Vector2(0.0, 6.0)
	column.add_child(stripe)
	var title: Label = Label.new()
	title.text = tr("BENCH_TUNE_TITLE")
	title.add_theme_font_override("font", MenuTheme.DISPLAY_FONT)
	title.add_theme_font_size_override("font_size", MenuTheme.DISPLAY_MEDIUM)
	title.add_theme_color_override("font_color", _palette.text)
	title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	column.add_child(title)
	var record: Dictionary = _settings.get_value("video", "tune")
	var body: Label = Label.new()
	body.name = "TuneOfferBody"
	body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	body.add_theme_font_size_override("font_size", MenuTheme.BODY)
	body.add_theme_color_override("font_color", _palette.text)
	_set_benchmark_hint(body, (tr("BENCH_TUNE_COMPAT") + " " if record.has("compat_trial") else "") + tr("BENCH_TUNE_BODY").format({
		"seconds": roundi(BenchmarkRun.tune_seconds() / 10.0) * 10, "fps": _settings.target_fps()}))
	column.add_child(body)
	var count: Label = Label.new()
	count.name = "TuneOfferCount"
	count.add_theme_font_size_override("font_size", MenuTheme.BODY)
	count.add_theme_color_override("font_color", _palette.muted)
	column.add_child(count)
	var actions: HBoxContainer = HBoxContainer.new()
	actions.add_theme_constant_override("separation", 16)
	column.add_child(actions)
	var start: Button = _styled_button(tr("BENCH_TUNE_START"), _accept_tune_offer)
	start.name = "TuneOfferStart"
	start.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	actions.add_child(start)
	var skip: Button = _styled_button(tr("BENCH_TUNE_SKIP"), _skip_tune_offer)
	skip.name = "TuneOfferSkip"
	skip.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	actions.add_child(skip)
	var seeded: Dictionary = HardwareProfile.seed(HardwareProfile.read())
	var note: Label = Label.new()
	note.name = "TuneOfferSkipNote"
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	note.add_theme_font_size_override("font_size", MenuTheme.BODY)
	note.add_theme_color_override("font_color", _palette.muted)
	note.text = tr("BENCH_TUNE_SKIP_NOTE").format({"tier": RenderQuality.tier_name(int(seeded["tier"]))})
	column.add_child(note)
	_tune_countdown = TUNE_OFFER_SECONDS
	_tick_tune_offer(0.0)
	start.grab_focus.call_deferred()

func _set_benchmark_hint(label: Label, template: String) -> void:
	_benchmark_hint = label
	_benchmark_hint_template = template
	label.text = InputGlyphs.plain(template)

func _tick_tune_offer(delta: float) -> void:
	# The countdown waits while a capture or check holds the card open.
	if not get_tree().has_meta(TUNE_OFFER_FORCE_META):
		_tune_countdown -= delta
	var count: Label = _tune_offer_node("TuneOfferCount") as Label
	if count != null:
		count.text = tr("BENCH_TUNE_COUNT").format({"seconds": maxi(0, ceili(_tune_countdown))})
	if _tune_countdown <= 0.0:
		_accept_tune_offer()

func _tune_offer_node(node_name: String) -> Node:
	if not is_instance_valid(_tune_offer):
		_tune_offer = get_node_or_null("TuneOffer") as Control
	return _tune_offer.find_child(node_name, true, false) if is_instance_valid(_tune_offer) else null

func _close_tune_offer() -> void:
	_column.focus_behavior_recursive = Control.FOCUS_BEHAVIOR_INHERITED
	var cover: Node = get_node_or_null("TuneOffer")
	if cover != null:
		remove_child(cover)
		cover.queue_free()
	_tune_offer = null

func _accept_tune_offer() -> void:
	_close_tune_offer()
	_show("benchmark")
	_start_benchmark(false, true)

## Skip applies the hardware list's guess, marked as not measured, and leaves
## the measured tune one button away on the Benchmark page.
func _skip_tune_offer() -> void:
	_close_tune_offer()
	var record: Dictionary = _settings.get_value("video", "tune")
	if record.has("compat_trial"):
		# Skipping the comparison keeps Forward+.
		RendererOverride.clear()
		record.erase("compat_trial")
	else:
		record = AutoTune.lookup_record(HardwareProfile.read(), _settings.target_fps())
	var draft: LocalExceptionSettings = _settings.draft()
	AutoTune.apply_record(draft, record)
	draft.set_value("video", "tune", record)
	_settings.commit(draft)
	_show("main")

## A saved tune that no longer describes this machine: say why, and offer
## the tune. It never runs unasked.
func _retune_notice() -> void:
	var record: Dictionary = _settings.get_value("video", "tune")
	var reason: String = AutoTune.stale_reason(record, HardwareProfile.read()) if DisplayServer.get_name() != "headless" else ""
	if reason.is_empty():
		return
	var line: Label = _label(reason)
	line.name = "RetuneReason"
	line.add_theme_color_override("font_color", _palette.muted)
	_button(tr("BENCH_TUNE_AGAIN"), func() -> void:
		_show("benchmark")
		_start_benchmark(false, true)).name = "TuneAgain"

## The setup card: what the benchmark measures, what runs, how long it takes,
## what changes while it runs and where the results go, before anything starts.
func _page_benchmark() -> void:
	var current: String = BenchmarkRun.preset_label(int(_settings.get_value("video", "quality")))
	var record: Dictionary = _settings.get_value("video", "tune")
	_heading(tr("BENCH_PURPOSE"), "BenchmarkPurpose")
	if not _benchmark_notice.is_empty():
		_label(_benchmark_notice).name = "BenchmarkNotice"
	var card: PanelContainer = PanelContainer.new()
	card.name = "BenchmarkSetup"
	var plate: StyleBoxFlat = MenuTheme.panel(MenuTheme.INSET, MenuTheme.EDGE)
	plate.content_margin_left = 24
	plate.content_margin_right = 24
	plate.content_margin_top = 14
	plate.content_margin_bottom = 14
	card.add_theme_stylebox_override("panel", plate)
	_root.add_child(card)
	var grid: GridContainer = GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 24)
	grid.add_theme_constant_override("v_separation", 6)
	card.add_child(grid)
	var size: Vector2i = get_window().size if is_inside_tree() else Vector2i.ZERO
	var adapter: String = RenderingServer.get_video_adapter_name()
	for row: Array in [
			[tr("BENCH_ROW_SCENE"), tr("BENCH_SCENE_DESC")],
			[tr("BENCH_ROW_SCORED"), tr("BENCH_SCORED_DESC").format({"score": int(BenchmarkRun.SCORE_SECONDS), "prime": int(BenchmarkRun.PRIME_SECONDS)})],
			[tr("BENCH_ROW_TAKES"), tr("BENCH_TAKES_DESC").format({"current": current, "one": _minutes(BenchmarkRun.nominal_seconds(1)), "three": _minutes(BenchmarkRun.nominal_seconds(3))})],
			[tr("BENCH_ROW_AUTO"), tr("BENCH_AUTO_DESC").format({"seconds": roundi(BenchmarkRun.tune_seconds() / 10.0) * 10, "fps": _settings.target_fps()})],
			[tr("BENCH_ROW_LAST_TUNE"), _tune_summary(record)],
			[tr("BENCH_ROW_WHILE"), tr("BENCH_WHILE_DESC")],
			[tr("BENCH_ROW_RESULTS"), tr("BENCH_RESULTS_DESC")],
			[tr("BENCH_ROW_COMPUTER"), tr("BENCH_COMPUTER_DESC").format({"adapter": adapter if not adapter.is_empty() else tr("BENCH_ADAPTER_UNKNOWN"), "renderer": RenderQuality.renderer_name(RenderingServer.get_current_rendering_method()), "w": size.x, "h": size.y})]]:
		var key: Label = Label.new()
		key.text = str(row[0]).to_upper()
		key.add_theme_font_size_override("font_size", MenuTheme.BODY)
		key.add_theme_color_override("font_color", _palette.accent)
		key.custom_minimum_size.x = 250.0
		grid.add_child(key)
		var value: Label = Label.new()
		if str(row[1]).contains("{back}"):
			_set_benchmark_hint(value, row[1])
		else:
			value.text = row[1]
		value.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		value.custom_minimum_size.x = 740.0
		value.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		value.add_theme_font_size_override("font_size", MenuTheme.BODY)
		value.add_theme_color_override("font_color", _palette.text)
		grid.add_child(value)
	if _benchmark_pending and _local_host.state == LocalHost.State.STARTING:
		_label(tr("BENCH_STARTING_LOCAL"))
		_button(tr("MENU_CANCEL"), _cancel_benchmark).name = "CancelBenchmark"
		return
	if _local_host.state == LocalHost.State.FAILED and not _local_host.error_key.is_empty():
		_label(tr(_local_host.error_key))
	if _local_host.state not in [LocalHost.State.IDLE, LocalHost.State.FAILED]:
		_label(tr("BENCH_STOP_SERVER_FIRST"))
		_button(tr("MENU_BACK"), func() -> void: _show("main"))
		return
	_button(tr("BENCH_BTN_AUTO"), func() -> void: _start_benchmark(false, true)).name = "AutoSettings"
	_button(tr("BENCH_BTN_RUN_CURRENT").format({"current": current}), func() -> void: _start_benchmark(false)).name = "RunBenchmark"
	_button(tr("BENCH_BTN_COMPARE"), func() -> void: _start_benchmark(true)).name = "CompareBenchmark"
	_button(tr("MENU_BACK"), func() -> void: _show("main"))
	var scope: Label = _label(tr("BENCH_SCOPE"))
	scope.name = "BenchmarkScope"
	scope.add_theme_color_override("font_color", _palette.muted)

## The saved tune in one line for the setup card.
func _tune_summary(record: Dictionary) -> String:
	if record.is_empty():
		return tr("BENCH_TUNE_NONE")
	var lines: Array = record.get("lines", [])
	var first: String = str(lines[0]) if not lines.is_empty() else RenderQuality.tier_name(int(record.get("tier", 0)))
	var stale: String = AutoTune.stale_reason(record, HardwareProfile.read()) if DisplayServer.get_name() != "headless" else ""
	return first + ((" " + stale) if not stale.is_empty() else (" %s." % str(record.get("date", ""))))

static func _minutes(seconds: float) -> String:
	var whole: int = maxi(1, roundi(seconds / 60.0))
	return "1 minute" if whole == 1 else "%d minutes" % whole

func _start_benchmark(all_presets: bool = false, tune: bool = false) -> void:
	_benchmark_notice = ""
	_benchmark_compare = all_presets
	_benchmark_tune = tune
	if tune:
		get_tree().set_meta(TUNE_OFFERED_META, true)
	_benchmark_pending = true
	if not _local_host.start_host(BenchmarkRun.workload()):
		_benchmark_pending = false
		_show("benchmark")
		return
	_show("benchmark")

func _cancel_benchmark() -> void:
	var pending: bool = _benchmark_pending
	_benchmark_pending = false
	if pending and _local_host.state in [LocalHost.State.STARTING, LocalHost.State.RUNNING]:
		_local_host.stop()
	_show("main")

func _on_benchmark_ready(address: String) -> void:
	if not _benchmark_pending or _page != "benchmark":
		return
	var endpoint: Dictionary = ServerEndpoint.parse(address)
	if endpoint.is_empty():
		_benchmark_pending = false
		_status.text = tr("HOST_INVALID_ADDRESS")
		_show("benchmark")
		return
	_benchmark_pending = false
	BenchmarkRun.present_uncapped()
	get_tree().set_meta("localexception_boot", BenchmarkRun.boot_for(str(endpoint["game_url"]), _benchmark_compare, _benchmark_tune))
	var err: Error = get_tree().change_scene_to_file(ARENA_SCENE)
	if err != OK:
		get_tree().remove_meta("localexception_boot")
		BenchmarkRun.restore_presentation(_settings)
		push_error("boot_menu: failed to load arena scene: " + str(err))
		if _status != null:
			_status.text = "Failed to load arena (" + str(err) + ")"

func _on_benchmark_failed(_key: String) -> void:
	if not _benchmark_pending:
		return
	_benchmark_pending = false
	if is_inside_tree():
		_show("benchmark")

func _host_option(label: String, name_text: String, parent: Node = null) -> OptionButton:
	var row: HBoxContainer = HBoxContainer.new()
	(parent if parent != null else _root).add_child(row)
	var text: Label = Label.new()
	text.text = label
	text.custom_minimum_size.x = 210.0
	row.add_child(text)
	var option: OptionButton = OptionButton.new()
	option.name = name_text
	option.custom_minimum_size.y = 42.0
	option.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(option)
	return option

## Hosting starts simple: mode, map and an explicit bot policy, then Start.
## Rules, friendly fire, LAN and port fold behind one switch that opens by
## itself when the remembered profile already uses any of them.
func _page_host() -> void:
	if _local_host.state == LocalHost.State.RUNNING:
		var mode_text: String = _mode_text(str(_local_host.settings["mode"]))
		var running: Label = _label(tr("HOST_RUNNING") % mode_text)
		running.name = "RunningMatch"
		running.add_theme_color_override("font_color", _palette.accent)
		_label(_host_bot_summary(_local_host.settings))
		_label(_local_host.url).name = "HostedAddress"
		if _local_host.settings["lan"]:
			_label(tr("HOST_LAN_ADDRESS") % int(_local_host.settings["port"]))
		else:
			_label(tr("HOST_LOOPBACK_ONLY"))
		_label(tr("HOST_RUNNING_CHOICE"))
		_button(tr("JOIN_WATCH"), func() -> void: _launch("spectate", _local_host.url)).name = "WatchHosted"
		_button(tr("JOIN_JOIN"), func() -> void: _launch("join", _local_host.url)).name = "JoinHosted"
		_button(tr("HOST_STOP"), _local_host.stop).name = "StopServer"
		_button(tr("MENU_BACK"), func() -> void: _show("multi")).name = "HostBack"
		return
	if _local_host.state in [LocalHost.State.STARTING, LocalHost.State.STOPPING]:
		_label(tr("HOST_STARTING" if _local_host.state == LocalHost.State.STARTING else "HOST_STOPPING"))
		if _local_host.state == LocalHost.State.STARTING:
			_button(tr("MENU_CANCEL"), _local_host.stop).name = "CancelHost"
		_button(tr("MENU_BACK"), func() -> void: _show("multi")).name = "HostBack"
		return
	_heading(tr("HOST_CREATE"), "HostHeading")
	if not _local_host.error_key.is_empty():
		_label(tr(_local_host.error_key)).name = "HostError"
	_host_mode = _host_option(tr("HOST_MODE"), "HostMode")
	_host_mode.add_item(tr("MODE_TDM"))
	_host_mode.add_item(tr("HOST_SABOTAGE"))
	_host_mode.add_item(tr("MODE_CONQUEST"))
	_host_mode.add_item(tr("MODE_FFA"))
	_host_mode.add_item(tr("MODE_CTF"))
	_host_mode.add_item(tr("HOST_DUEL"))
	_host_selected_mode = _host_settings["mode"]
	_host_mode.select(HOST_MODES.find(_host_selected_mode))
	if _host_settings["bot_policy"] == "auto":
		_host_auto_counts[_host_selected_mode] = _host_settings["fill_target"]
	_host_bot_counts["auto"] = _host_auto_counts[_host_selected_mode]
	_host_map = _host_option(tr("HOST_MAP"), "HostMap")
	_build_host_rotation()
	var remembered: Array = _host_settings.get("mutators", [])
	_host_preset = MatchRules.preset_of(remembered)
	_build_host_presets()
	_host_kit_hint = _label("")
	_host_kit_hint.name = "HostKitHint"
	_host_bot_policy = _host_option(tr("HOST_BOTS"), "HostBotPolicy")
	for key: String in ["HOST_BOTS_FIXED", "HOST_BOTS_NONE", "HOST_BOTS_AUTO"]:
		_host_bot_policy.add_item(tr(key))
	_host_bot_selection = _host_settings["bot_policy"]
	_host_bot_policy.select(["fixed", "none", "auto"].find(_host_bot_selection))
	_host_bots_row = HBoxContainer.new()
	_root.add_child(_host_bots_row)
	_host_bots_label = Label.new()
	_host_bots_label.custom_minimum_size.x = 210.0
	_host_bots_row.add_child(_host_bots_label)
	_host_bots = SpinBox.new()
	_host_bots.name = "HostBots"
	_host_bots.min_value = 0
	_host_bots.max_value = 10
	_host_bots.step = 1
	_host_bots_row.add_child(_host_bots)
	if _host_bot_selection != "none":
		_host_bot_counts[_host_bot_selection] = _host_settings["fill_target"] if _host_bot_selection == "auto" else _host_settings["bots"]
	_host_bot_policy.item_selected.connect(func(_index: int) -> void: _rebuild_host_bots(true))
	# How good the bots are: the league's own ladder, Regular by default.
	_host_bot_skill = _host_option(tr("HOST_BOT_SKILL"), "HostBotSkill")
	for skill: String in LocalHost.BOT_SKILLS:
		_host_bot_skill.add_item(tr(host_bot_skill_key(skill)))
	var skill_saved: String = str(_host_settings.get("bot_skill", _settings.get_value("host", "bot_skill")))
	_host_bot_skill.select(maxi(0, LocalHost.BOT_SKILLS.find(skill_saved)))
	_host_bot_hint = _label(tr("HOST_FINITE_SEATS"))
	_host_more = CheckButton.new()
	_host_more.name = "HostMoreOptions"
	_host_more.text = tr("HOST_MORE_OPTIONS")
	_root.add_child(_host_more)
	_host_advanced = VBoxContainer.new()
	_host_advanced.name = "HostAdvanced"
	_host_advanced.add_theme_constant_override("separation", 8)
	_root.add_child(_host_advanced)
	var stacked: bool = _build_host_twists(remembered)
	_refresh_host_kit()
	_host_friendly_fire = CheckButton.new()
	_host_friendly_fire.name = "HostFriendlyFire"
	_host_friendly_fire.text = tr("HOST_FRIENDLY_FIRE")
	_host_friendly_fire.button_pressed = _host_settings.get("friendly_fire", false)
	_host_friendly_fire.visible = _host_selected_mode not in ["ffa", "duel"]
	_host_advanced.add_child(_host_friendly_fire)
	_host_lan = CheckButton.new()
	_host_lan.name = "HostLAN"
	_host_lan.text = tr("HOST_ALLOW_LAN")
	_host_lan.button_pressed = _host_settings["lan"]
	_host_advanced.add_child(_host_lan)
	_host_port = SpinBox.new()
	_host_port.name = "HostPort"
	_host_port.prefix = tr("HOST_PORT") + " "
	_host_port.min_value = 1
	_host_port.max_value = 65535
	_host_port.step = 1
	_host_port.value = _host_settings["port"] if _host_settings["lan"] else 6767
	_host_port.editable = _host_lan.button_pressed
	_host_advanced.add_child(_host_port)
	_host_lan.toggled.connect(func(enabled: bool) -> void: _host_port.editable = enabled)
	_host_fun_metrics = CheckButton.new()
	_host_fun_metrics.name = "HostFunMetrics"
	_host_fun_metrics.text = tr("HOST_FUN_METRICS")
	_host_fun_metrics.button_pressed = _host_settings.get("fun_metrics", false) == true
	_host_advanced.add_child(_host_fun_metrics)
	_rebuild_host_maps()
	_host_map.item_selected.connect(func(_index: int) -> void: _refresh_host_rotation())
	_host_mode.item_selected.connect(_change_host_mode)
	_rebuild_host_bots(false)
	# A profile already using an option shows it. Folding never hides state.
	if stacked or bool(_host_settings.get("friendly_fire", false)) or bool(_host_settings["lan"]) or _host_settings.get("fun_metrics", false) == true:
		_host_more_open = true
	_host_more.button_pressed = _host_more_open
	_host_advanced.visible = _host_more_open
	_host_more.toggled.connect(func(enabled: bool) -> void:
		_host_more_open = enabled
		_host_advanced.visible = enabled)
	_button(tr("HOST_START"), _start_host).name = "StartServer"
	_button(tr("MENU_BACK"), func() -> void: _show("multi")).name = "HostBack"

func _change_host_mode(_index: int) -> void:
	if _host_bot_selection == "auto":
		_host_auto_counts[_host_selected_mode] = int(_host_bots.value)
	_host_selected_mode = HOST_MODES[_host_mode.selected]
	_refresh_host_twists()
	_refresh_host_kit()
	_host_bot_counts["auto"] = _host_auto_counts[_host_selected_mode]
	if _host_friendly_fire != null:
		_host_friendly_fire.visible = _host_selected_mode not in ["ffa", "duel"]
	_rebuild_host_maps()
	_rebuild_host_bots(false)

func _rebuild_host_bots(remember: bool) -> void:
	if remember and _host_bot_selection != "none":
		_host_bot_counts[_host_bot_selection] = int(_host_bots.value)
		if _host_bot_selection == "auto":
			_host_auto_counts[_host_selected_mode] = int(_host_bots.value)
	_host_bot_selection = ["fixed", "none", "auto"][_host_bot_policy.selected]
	_host_bots_row.visible = _host_bot_selection != "none"
	if _host_bot_skill != null:
		_host_bot_skill.get_parent().visible = _host_bot_selection != "none"
	_host_bots_label.text = tr("HOST_TOTAL_FIGHTERS" if _host_bot_selection == "auto" else "HOST_BOT_COUNT")
	_host_bots.min_value = 1 if _host_bot_selection == "auto" else 0
	# A duel has two seats: one fixed bot leaves the other for you, and
	# automatic bots give theirs up as people join.
	_host_bots.max_value = (2 if _host_bot_selection == "auto" else 1) if _host_selected_mode == "duel" else 10
	_host_bots.value = _host_bot_counts[_host_bot_selection] if _host_bot_selection != "none" else 0
	_host_bot_hint.text = tr(host_bot_hint_key(_host_selected_mode, _host_bot_selection))

## The translation key for a bot rung's name.
static func host_bot_skill_key(skill: String) -> String:
	return "HOST_SKILL_" + skill.to_upper().replace("-", "_")

## The line under the bot count for a mode and bot policy. Only Sabotage's
## five versus five shares ten fixed seats; Duel has its own two.
static func host_bot_hint_key(mode: String, policy: String) -> String:
	if mode == "duel":
		return "HOST_DUEL_SEATS"
	if policy == "auto":
		return "HOST_AUTO_PRIORITY"
	if policy == "none":
		return "HOST_NO_BOTS_HINT"
	return "HOST_FINITE_SEATS" if mode == "sabotage" else "HOST_FIXED_BOTS"

func _host_bot_summary(profile: Dictionary) -> String:
	match profile["bot_policy"]:
		"auto": return tr("HOST_AUTO_SUMMARY") % int(profile["fill_target"])
		"none": return tr("HOST_BOTS_NONE")
	return tr("HOST_FIXED_SUMMARY") % int(profile["bots"])

func _rebuild_host_maps() -> void:
	_fill_host_maps()
	# Reopening the page must not put an excluded default map back in.
	# An explicit change in the picker still opts that opener in.
	var maps: Array[int] = host_rotation_maps(HOST_MODES[_host_mode.selected])
	if _host_rotate.button_pressed and not maps.is_empty() and not _host_rotation_maps[_host_map.get_selected_id()].button_pressed:
		for map_id: int in maps:
			if _host_rotation_maps[map_id].button_pressed:
				_host_map.select(_host_map.get_item_index(map_id))
				break
	_refresh_host_rotation()

func _fill_host_maps() -> void:
	_host_map.clear()
	if _host_mode.selected == 1:
		_host_map.add_item("Sector 9", 4)
		_host_map.add_item("Low Water", 8)
		_host_map.select(1 if _host_settings["map_id"] == 8 else 0)
		return
	if _host_mode.selected == 2:
		_host_map.add_item("Holdfast Atoll", 7)
		return
	if _host_mode.selected == 5:
		# A duel is fought on Central Parking, the Duel home.
		_host_map.add_item("Central Parking", 1)
		return
	if _host_mode.selected == 4:
		# Central Parking is the FFA and Duel home; it has no flag stands.
		_host_map.add_item("Directive 17", 3)
		_host_map.add_item("Sector 9", 4)
		var ctf_maps: Array[int] = [3, 4]
		var sel_idx: int = ctf_maps.find(_host_settings["map_id"])
		_host_map.select(sel_idx if sel_idx >= 0 else 0)
		return
	for index: int in ROSTER_NAMES.size():
		_host_map.add_item(ROSTER_NAMES[index], index + 1)
	_host_map.select(clampi(int(_host_settings["map_id"]) - 1, 0, ROSTER_NAMES.size() - 1))

## The rotation row under the map: a switch that rotates the match with a
## podium vote, then one switch per map the mode can visit. The start map
## always stays in. Nothing is removed; an unticked map is only skipped.
func _build_host_rotation() -> void:
	_host_rotate = CheckButton.new()
	_host_rotate.name = "HostRotate"
	_host_rotate.text = tr("HOST_ROTATE")
	_host_rotate.button_pressed = bool(_settings.get_value("host", "rotate"))
	_root.add_child(_host_rotate)
	_host_map_sets = HBoxContainer.new()
	_host_map_sets.name = "HostMapSets"
	_host_map_sets.add_theme_constant_override("separation", 8)
	_root.add_child(_host_map_sets)
	for key: String in ["HOST_COMPACT_MAPS", "HOST_LARGE_MAPS", "HOST_ALL_MAPS"]:
		var button: Button = Button.new()
		button.text = tr(key)
		button.pressed.connect(_apply_map_set.bind(key))
		button.name = key
		button.custom_minimum_size.y = 42.0
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		_host_map_sets.add_child(button)
	var row: HBoxContainer = HBoxContainer.new()
	row.name = "HostRotationRow"
	_root.add_child(row)
	var text: Label = Label.new()
	text.text = tr("HOST_ROTATION")
	text.custom_minimum_size.x = 210.0
	row.add_child(text)
	_host_rotation = HFlowContainer.new()
	_host_rotation.name = "HostRotation"
	_host_rotation.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_host_rotation.add_theme_constant_override("h_separation", 8)
	_host_rotation.add_theme_constant_override("v_separation", 4)
	row.add_child(_host_rotation)
	_host_rotation_maps.clear()
	var off: Array = _settings.get_value("host", "maps_off")
	for index: int in ROSTER_NAMES.size():
		var map_id: int = index + 1
		var check: CheckButton = CheckButton.new()
		check.name = "Rotation_%d" % map_id
		check.text = ROSTER_NAMES[index]
		check.button_pressed = not off.has(map_id)
		_host_rotation.add_child(check)
		_host_rotation_maps[map_id] = check
	_host_rotate.toggled.connect(func(_on: bool) -> void: _refresh_host_rotation())

## One-shot edits to the existing switches. The opener is required to stay
## in rotation, so move it only if it is outside the requested set.
func _apply_map_set(key: String) -> void:
	if not _host_map_sets.visible:
		return
	var chosen: Array[int] = []
	match key:
		"HOST_COMPACT_MAPS": chosen = [1, 2, 3, 8]
		"HOST_LARGE_MAPS": chosen = [4, 5, 6, 7]
		"HOST_ALL_MAPS": chosen = host_rotation_maps(HOST_MODES[_host_mode.selected])
		_: return
	if not chosen.has(_host_map.get_selected_id()):
		_host_map.select(_host_map.get_item_index(chosen[0]))
	for map_id: int in _host_rotation_maps:
		_host_rotation_maps[map_id].set_pressed_no_signal(chosen.has(map_id))
	_refresh_host_rotation()

## Maps a rotating mode can visit: flags need stands, the rest take all.
static func host_rotation_maps(mode: String) -> Array[int]:
	if mode == "ctf":
		return [3, 4]
	if mode in LocalHost.ROTATING_MODES:
		return [1, 2, 3, 4, 5, 6, 7, 8]
	return []

func _refresh_host_rotation() -> void:
	if _host_rotate == null or _host_mode == null:
		return
	var maps: Array[int] = host_rotation_maps(HOST_MODES[_host_mode.selected])
	_host_rotate.visible = not maps.is_empty()
	var row: Control = _host_rotation.get_parent() as Control
	row.visible = _host_rotate.visible and _host_rotate.button_pressed
	_host_map_sets.visible = row.visible and HOST_MODES[_host_mode.selected] in ["ffa", "tdm"]
	var start: int = _host_map.get_selected_id()
	var mode: String = HOST_MODES[_host_mode.selected]
	for map_id: int in _host_rotation_maps:
		var check: CheckButton = _host_rotation_maps[map_id]
		# Every map stays listed and keeps its switch. One that cannot host
		# this mode is dimmed with the reason; the rotation skips it anyway.
		var hosts: bool = maps.has(map_id)
		check.text = ROSTER_NAMES[map_id - 1] + ("" if hosts else " " + tr(host_rotation_reason(mode)))
		check.disabled = map_id == start or not hosts
		if map_id == start and hosts:
			check.set_pressed_no_signal(true)

## Why a map is dimmed in the rotation for a mode.
static func host_rotation_reason(mode: String) -> String:
	return "HOST_ROTATION_NO_FLAGS" if mode == "ctf" else "HOST_ROTATION_CANNOT_HOST"

## Rotation choices as the host profile and the settings file take them.
func _host_rotation_choice() -> Dictionary:
	var choice: Dictionary = {}
	if _host_rotate == null or not _host_rotate.visible or not _host_rotate.button_pressed:
		return choice
	choice["rotate"] = true
	var off: Array = []
	for map_id: int in _host_rotation_maps:
		if not _host_rotation_maps[map_id].button_pressed and map_id != _host_map.get_selected_id():
			off.append(map_id)
	off.sort()
	if not off.is_empty():
		choice["maps_off"] = off
	return choice

func _save_host_rotation() -> void:
	var draft: LocalExceptionSettings = _settings.draft()
	if _host_bot_skill != null:
		draft.set_value("host", "bot_skill", LocalHost.BOT_SKILLS[_host_bot_skill.selected])
	if _host_rotate != null and _host_rotate.visible:
		var off: Array = []
		for map_id: int in _host_rotation_maps:
			if not _host_rotation_maps[map_id].button_pressed:
				off.append(map_id)
		draft.set_value("host", "rotate", _host_rotate.button_pressed)
		draft.set_value("host", "maps_off", off)
	if _settings.commit(draft) != OK:
		push_warning("The host choices could not be saved.")

## The preset row: five named rule packages, one pressed at a time. It sits
## under the map because picking the rules is part of picking the match.
func _build_host_presets() -> void:
	var row: HBoxContainer = HBoxContainer.new()
	row.name = "HostPresetRow"
	_root.add_child(row)
	var text: Label = Label.new()
	text.text = tr("HOST_RULES")
	text.custom_minimum_size.x = 210.0
	row.add_child(text)
	var flow: HFlowContainer = HFlowContainer.new()
	flow.name = "HostPresets"
	flow.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	flow.add_theme_constant_override("h_separation", 8)
	flow.add_theme_constant_override("v_separation", 8)
	row.add_child(flow)
	var group: ButtonGroup = ButtonGroup.new()
	_host_presets.clear()
	for preset: String in MatchRules.PRESETS:
		var button: Button = Button.new()
		button.name = "Preset_" + preset.validate_node_name()
		button.text = MatchRules.preset_name(preset)
		button.toggle_mode = true
		button.button_group = group
		button.custom_minimum_size.y = 42.0
		button.button_pressed = preset == _host_preset
		# Toggled, not pressed: keyboard, pad and a set state all land here.
		button.toggled.connect(func(on: bool) -> void:
			if on:
				_pick_host_preset(preset))
		flow.add_child(button)
		_host_presets[preset] = button

func _pick_host_preset(preset: String) -> void:
	_host_preset = preset
	_refresh_host_twists()

## Twists that stack on the preset: each is offered only where the server
## would accept it with this mode and preset. Returns whether any was on.
func _build_host_twists(remembered: Array) -> bool:
	var row: HBoxContainer = HBoxContainer.new()
	row.name = "HostStackRow"
	_host_advanced.add_child(row)
	var text: Label = Label.new()
	text.text = tr("HOST_STACK")
	text.custom_minimum_size.x = 210.0
	row.add_child(text)
	var base: Array = MatchRules.PRESET_MUTATORS[_host_preset]
	var any: bool = false
	_host_twists.clear()
	for twist: String in MatchRules.TWISTS:
		var check: CheckButton = CheckButton.new()
		check.name = "Twist_" + twist.validate_node_name()
		check.text = tr("HOST_TWIST_" + twist.to_upper().replace("-", "_"))
		check.button_pressed = remembered.has(twist) and not base.has(twist)
		any = any or check.button_pressed
		check.toggled.connect(func(_on: bool) -> void: _refresh_host_kit())
		row.add_child(check)
		_host_twists[twist] = check
	_refresh_host_twists()
	return any

func _refresh_host_twists() -> void:
	for twist: String in _host_twists:
		var check: CheckButton = _host_twists[twist]
		var allowed: bool = MatchRules.twist_allowed(_host_selected_mode, _host_preset, twist)
		check.disabled = not allowed
		if not allowed:
			check.set_pressed_no_signal(false)
	_refresh_host_kit()

## The preset's mutators plus every stacked twist, as the server takes them.
func _selected_mutators() -> Array[String]:
	var mutators: Array[String] = []
	for mutator: Variant in MatchRules.PRESET_MUTATORS.get(_host_preset, []):
		mutators.append(str(mutator))
	for twist: String in _host_twists:
		if _host_twists[twist].button_pressed and not _host_twists[twist].disabled and not mutators.has(twist):
			mutators.append(twist)
	return mutators

## What every fresh life holds, said once under the mode: the free-for-all
## Pistol start, a weapon-only mutator's one gun, or the arena arsenal.
func _refresh_host_kit() -> void:
	if _host_kit_hint == null:
		return
	var mutators: Array[String] = _selected_mutators()
	var armed: bool = mutators.has("golden-rail") or mutators.has("full-arsenal")
	var key: String = "HOST_KIT_ARSENAL"
	if mutators.has("rail-only") or mutators.has("shotgun-only") or mutators.has("fists-only"):
		key = "HOST_KIT_ONE_WEAPON"
	elif _host_selected_mode == "sabotage":
		key = "HOST_KIT_SABOTAGE"
	elif _host_selected_mode == "duel" and not armed:
		key = "HOST_KIT_DUEL"
	elif _host_selected_mode == "ffa" and not armed:
		key = "HOST_KIT_SIDEARM"
	var preset: String = "" if _host_preset == "standard" else tr("PRESET_HINT_" + _host_preset.to_upper().replace("-", "_")) + " "
	_host_kit_hint.text = preset + tr(key)

func _start_host() -> void:
	var mutators: Array[String] = _selected_mutators()
	_host_settings = {"mode": HOST_MODES[_host_mode.selected],
		"map_id": _host_map.get_selected_id(), "bots": int(_host_bots.value) if _host_bot_selection == "fixed" else 0,
		"bot_policy": _host_bot_selection, "fill_target": int(_host_bots.value) if _host_bot_selection == "auto" else 0,
		"lan": _host_lan.button_pressed, "port": int(_host_port.value) if _host_lan.button_pressed else 0}
	if not mutators.is_empty():
		_host_settings["mutators"] = mutators
	if _host_friendly_fire != null and _host_friendly_fire.visible and _host_friendly_fire.button_pressed:
		_host_settings["friendly_fire"] = true
	_host_settings["bot_skill"] = LocalHost.BOT_SKILLS[_host_bot_skill.selected]
	if _host_fun_metrics != null and _host_fun_metrics.button_pressed:
		_host_settings["fun_metrics"] = true
	_host_settings.merge(_host_rotation_choice())
	_save_host_rotation()
	_local_host.start_host(_host_settings)

func _probe_host() -> void:
	_probe_generation += 1
	var generation: int = _probe_generation
	_refresh_selected_address()
	_set_install_offer(false)
	if _watch_button != null:
		_watch_button.disabled = true
	if _join_button != null:
		_join_button.disabled = true
	if _match_line != null:
		_match_line.text = tr("JOIN_CHECKING_HOST")
	if _probe == null:
		_probe = HTTPRequest.new()
		_probe.name = "StatusProbe"
		_probe.timeout = 2.0
		_probe.body_size_limit = 4096
		add_child(_probe)
	else:
		_drop_probe_hooks(_probe)
		_probe.cancel_request()
	var endpoint: Dictionary = ServerEndpoint.parse(_host_address())
	if endpoint.is_empty():
		if _match_line != null:
			_match_line.text = tr("HOST_INVALID_ADDRESS")
		return
	_probe_target = _probe_target_for(endpoint)
	# The cancel above can still emit on the next idle frame. Start after it.
	_start_field_probe.call_deferred(generation)

func _start_field_probe(generation: int) -> void:
	if generation != _probe_generation or _page != "join" or _probe == null:
		return
	var endpoint: Dictionary = ServerEndpoint.parse(_host_address())
	if endpoint.is_empty():
		if _match_line != null:
			_match_line.text = tr("HOST_INVALID_ADDRESS")
		return
	_probe_target = _probe_target_for(endpoint)
	_probe_started = Time.get_ticks_msec()
	_probe.request_completed.connect(
		func(result: int, code: int, _headers: PackedStringArray, body: PackedByteArray) -> void:
			if generation != _probe_generation:
				return
			_on_status_completed(result, code, _headers, body)
	, CONNECT_ONE_SHOT)
	var err: Error = _probe.request(str(endpoint["status_url"]))
	if err != OK:
		_drop_probe_hooks(_probe)
		_show_probe_failure(probe_failure_line(HTTPRequest.RESULT_CANT_CONNECT, 0, _probe_target))

func _drop_probe_hooks(probe: HTTPRequest) -> void:
	for conn: Dictionary in probe.request_completed.get_connections():
		var hook: Callable = conn["callable"]
		if probe.request_completed.is_connected(hook):
			probe.request_completed.disconnect(hook)

## The saved game URL Check host actually requested, including scheme and port.
func _probe_target_for(endpoint: Dictionary) -> String:
	return str(endpoint.get("game_url", ""))

## Empty when the body should be read. Otherwise the sentence for this result.
func probe_failure_line(result: int, code: int, target: String) -> String:
	var checked: String = ""
	if not target.is_empty():
		checked = " Checked %s." % target
	if result == HTTPRequest.RESULT_BODY_SIZE_LIMIT_EXCEEDED:
		return "This host answered, but the reply was too large." + checked
	if result == HTTPRequest.RESULT_SUCCESS and code == 503:
		return "This host was busy." + checked
	if result != HTTPRequest.RESULT_SUCCESS or code != 200:
		return "This host did not answer." + checked
	return ""

## Empty when `parsed` is an object the match line can validate.
func probe_body_line(parsed: Variant) -> String:
	if typeof(parsed) != TYPE_DICTIONARY:
		return "This host did not return a match line."
	return ""

func _show_probe_failure(line: String) -> void:
	_set_install_offer(false)
	if _watch_button != null:
		_watch_button.disabled = true
	if _join_button != null:
		_join_button.disabled = true
	if _match_line != null:
		_match_line.text = line

func _on_status_completed(result: int, code: int, _headers: PackedStringArray, body: PackedByteArray) -> void:
	if _page != "join":
		return
	var failure: String = probe_failure_line(result, code, _probe_target)
	if not failure.is_empty():
		_show_probe_failure(failure)
		return
	var parsed: Variant = JSON.parse_string(body.get_string_from_utf8())
	var body_line: String = probe_body_line(parsed)
	if not body_line.is_empty():
		_show_probe_failure(body_line)
		return
	_apply_status(parsed)
	if _watch_button == null or _watch_button.disabled:
		return
	var elapsed: int = maxi(0, Time.get_ticks_msec() - _probe_started)
	if _match_line != null:
		_match_line.text += " %d ms." % elapsed
	var detail: String = ServerBook.detail(parsed, elapsed)
	if _book != null and _book.remember(_probe_target):
		_fill_server_lists()
	if not detail.is_empty():
		_apply_summary(_probe_target, detail)

## A readable schema 2 match line enables Watch and Join. Anything else does not.
func _apply_status(parsed: Variant) -> void:
	if _match_line == null or _watch_button == null or _join_button == null:
		return
	_set_install_offer(false)
	_watch_button.disabled = true
	_join_button.disabled = true
	if typeof(parsed) != TYPE_DICTIONARY:
		_match_line.text = tr("JOIN_HOST_NO_ANSWER")
		return
	var data: Dictionary = parsed
	if not EquipmentState.integer(data.get("schema_version"), 2) or data["schema_version"] != 2:
		_match_line.text = tr("JOIN_HOST_NO_MATCH_LINE")
		return
	if not data.get("kind") is String or not data.get("map") is String \
		or not EquipmentState.integer(data.get("fighters"), 4294967295) \
		or not EquipmentState.integer(data.get("connections"), 4294967295):
		_match_line.text = tr("JOIN_HOST_NO_MATCH_LINE")
		return
	var kind: String = str(data.get("kind", ""))
	var map_name: String = str(data.get("map", ""))
	var fighters: int = int(data.get("fighters", -1))
	var connections: int = int(data.get("connections", -1))
	if (kind != "arena" and kind != "campaign") or map_name.is_empty() or fighters < 0 or connections < 0:
		_match_line.text = tr("JOIN_HOST_UNKNOWN_KIND")
		return
	var kind_line: String = tr("JOIN_KIND_MISSION") if kind == "campaign" else tr("JOIN_KIND_ARENA")
	_match_line.text = tr("JOIN_HOST_SUMMARY").format({"map": map_name, "kind": kind_line, "fighters": fighters, "connections": connections})
	if kind == "arena" and data.has("mode"):
		var rules: Dictionary = MatchRules.parse({"mode": data.get("mode", "ffa"), "mutators": data.get("mutators", [])})
		if rules.is_empty():
			_match_line.text = tr("HOST_INVALID_RULES")
			return
		_match_line.text += " " + MatchRules.chip_text(rules)
	if data.get("fun_metrics") == true:
		# Its own sentence after the rules chip, which carries no stop.
		if not _match_line.text.ends_with("."):
			_match_line.text += "."
		_match_line.text += " " + tr("HOST_STATUS_FUN_METRICS")
	var note: String = ServerBook.version_note(data)
	if not note.is_empty():
		_match_line.text += " " + note
	_watch_button.disabled = false
	_join_button.disabled = false
	if ServerBook.client_is_behind(data):
		_set_install_offer(true)

func _set_install_offer(show: bool) -> void:
	var busy: bool = _release_fetch != null and is_instance_valid(_release_fetch) and _release_fetch.is_busy()
	if _install_button != null and is_instance_valid(_install_button):
		_install_button.visible = show
		_install_button.disabled = show and busy
	if _install_note != null and is_instance_valid(_install_note):
		_install_note.visible = show

## The player asked. Nothing is fetched until this runs.
func _offer_install() -> void:
	if _install_button == null or _install_button.disabled:
		return
	var typed: String = ServerBook.canonical(_host_address())
	if typed.is_empty() or typed != _probe_target:
		_status.text = ReleaseInstall.CHECK_AGAIN
		return
	var endpoint: Dictionary = ServerEndpoint.parse(typed)
	if endpoint.is_empty():
		_status.text = tr("HOST_INVALID_ADDRESS")
		return
	var client_dir: String = ProjectSettings.globalize_path("res://").replace("\\", "/").simplify_path().trim_suffix("/")
	var parent: String = client_dir.get_base_dir()
	var blocked: String = ReleaseInstall.blocked_root(client_dir, FileAccess.file_exists(parent.path_join("Cargo.toml")), DirAccess.dir_exists_absolute(parent.path_join(".git")))
	var staging: String = ProjectSettings.globalize_path("user://").path_join("releases")
	if not blocked.is_empty() and ReleaseInstall.path_is_inside(staging, blocked):
		_status.text = ReleaseInstall.OUTSIDE
		return
	if ReleaseInstall.platform_id().is_empty():
		_status.text = ReleaseInstall.NO_BUILD
		return
	if _release_fetch == null:
		_release_fetch = ReleaseFetch.new()
		_release_fetch.name = "ReleaseFetch"
		_release_fetch.reported.connect(_on_release_reported)
		_release_fetch.failed.connect(_on_release_failed)
		_release_fetch.started.connect(_on_release_started)
		add_child(_release_fetch)
	_install_button.disabled = true
	_status.text = ReleaseInstall.CHECKING
	_release_fetch.start(str(endpoint["game_url"]), staging, blocked)

func _on_release_reported(text: String) -> void:
	if _page == "join" and _status != null:
		_status.text = text

func _on_release_failed(text: String) -> void:
	if _page != "join" or _status == null:
		return
	_status.text = text
	if _install_button != null and is_instance_valid(_install_button):
		_install_button.disabled = false

func _on_release_started(quit_after: bool) -> void:
	if _status == null:
		return
	if not quit_after:
		_status.text = ReleaseInstall.STARTED_BESIDE
		if _install_button != null and is_instance_valid(_install_button):
			_install_button.disabled = false
		return
	_status.text = ReleaseInstall.REPLACING
	var timer: SceneTreeTimer = get_tree().create_timer(0.4)
	timer.timeout.connect(func() -> void:
		if is_inside_tree():
			ClientRetirement.for_tree(get_tree()).request_quit()
	)

func _page_profile() -> void:
	_label(tr("MENU_CALLSIGN"))
	_name_edit = LineEdit.new()
	_name_edit.name = "Callsign"
	_name_edit.text = _settings.player_name()
	_name_edit.max_length = 24
	_name_edit.custom_minimum_size = Vector2(0, 58)
	_name_edit.add_theme_font_size_override("font_size", MenuTheme.BODY)
	_name_edit.alignment = HORIZONTAL_ALIGNMENT_CENTER
	_root.add_child(_name_edit)
	var taken: Label = _label(tr("MENU_CALLSIGN_NOTE"))
	taken.name = "CallsignNote"
	taken.add_theme_color_override("font_color", _palette.muted)
	_label(tr("PROFILE_RETICLE_COLOUR"))
	var colour: OptionButton = OptionButton.new()
	colour.name = "ReticleColour"
	colour.custom_minimum_size.y = 50
	colour.add_theme_font_size_override("font_size", MenuTheme.BODY)
	var choices: Array[String] = ["bone", "amber", "cyan"]
	for choice in choices:
		colour.add_item(tr("PROFILE_RETICLE_" + choice.to_upper()))
	colour.select(choices.find(str(_settings.get_value("profile", "reticle_colour"))))
	colour.item_selected.connect(func(index: int) -> void:
		_settings.set_value("profile", "reticle_colour", choices[index])
	)
	_root.add_child(colour)
	_label(tr("PROFILE_BODY"))
	var body_row: HBoxContainer = HBoxContainer.new()
	body_row.name = "LookRow"
	body_row.alignment = BoxContainer.ALIGNMENT_CENTER
	body_row.add_theme_constant_override("separation", 18)
	var choices_column: VBoxContainer = VBoxContainer.new()
	choices_column.add_theme_constant_override("separation", 8)
	var body: OptionButton = _profile_option("Body")
	for kind: String in PlayerBody.KINDS:
		body.add_item(PlayerBody.label(kind))
	body.select(PlayerBody.KINDS.find(_settings.player_body()))
	var look: OptionButton = _profile_option("Look")
	var accent: OptionButton = _profile_option("Accent")
	accent.add_item(tr("PROFILE_ACCENT_PREFIX").format({"name": FighterLooks.accent_label(FighterLooks.AUTO)}))
	for index: int in range(FighterLooks.ACCENTS.size()):
		accent.add_item(tr("PROFILE_ACCENT_PREFIX").format({"name": FighterLooks.accent_label(index)}))
	accent.select(_settings.player_accent() + 1)
	var preview: LookPreview = LookPreview.new()
	var refresh: Callable = func() -> void:
		preview.show_look(_settings.player_body(), _settings.player_look(), _settings.player_accent())
	var fill_looks: Callable = func() -> void:
		look.clear()
		look.add_item(tr("PROFILE_LOOK_AUTO"))
		for index: int in range(FighterLooks.count(_settings.player_body())):
			look.add_item(tr("PROFILE_LOOK_PREFIX").format({"name": FighterLooks.label(_settings.player_body(), index)}))
		look.select(_settings.player_look() + 1)
	fill_looks.call()
	body.item_selected.connect(func(index: int) -> void:
		_settings.set_value("profile", "body", PlayerBody.KINDS[index])
		if _settings.player_look() == FighterLooks.AUTO:
			_settings.set_value("profile", "look", FighterLooks.AUTO)
		fill_looks.call()
		refresh.call()
	)
	look.item_selected.connect(func(index: int) -> void:
		_settings.set_value("profile", "look", index - 1)
		refresh.call()
	)
	accent.item_selected.connect(func(index: int) -> void:
		_settings.set_value("profile", "accent", index - 1)
		refresh.call()
	)
	choices_column.add_child(body)
	choices_column.add_child(look)
	choices_column.add_child(accent)
	body_row.add_child(choices_column)
	body_row.add_child(preview)
	_root.add_child(body_row)
	refresh.call()
	_label(tr("MENU_BODY_PREFERENCE"))
	_label(tr("MENU_LOOK_SIDES"))
	var bob: CheckButton = CheckButton.new()
	bob.name = "WeaponBob"
	bob.text = tr("LOOK_WEAPON_BOB")
	bob.add_theme_font_size_override("font_size", MenuTheme.BODY)
	bob.button_pressed = bool(_settings.get_value("gameplay", "head_bob"))
	bob.toggled.connect(func(on: bool) -> void: _settings.set_value("gameplay", "head_bob", on))
	_root.add_child(bob)
	_button(tr("REWARD_TITLE"), _open_rewards)
	_button(tr("PROFILE_SAVE_BACK"), _save_profile)
	_button(tr("MENU_CANCEL"), func() -> void:
		_settings.load_from_disk()
		_show(_profile_return)
	)

func _open_profile(return_page: String) -> void:
	_profile_return = return_page
	_show("profile")

func _open_rewards() -> void:
	# Keep the profile draft while visiting its independent appearance page.
	_settings.set_value("profile", "name", _name_edit.text)
	_show("rewards")

## One choice row of the profile's look picker.
func _profile_option(node_name: String) -> OptionButton:
	var option: OptionButton = OptionButton.new()
	option.name = node_name
	option.custom_minimum_size = Vector2(340, 50)
	option.add_theme_font_size_override("font_size", MenuTheme.BODY)
	return option

func _save_profile() -> void:
	_settings.set_value("profile", "name", _name_edit.text)
	var result: Error = _settings.save_to_disk()
	if result != OK:
		_status.text = tr("PROFILE_SAVE_FAILED")
		return
	_show(_profile_return)

func _page_settings() -> void:
	var panel: SettingsPanel = SettingsPanel.new()
	panel.theme_context = MenuTheme.Context.FRONT_END
	panel.name = "SettingsPanel"
	panel.preferences = _settings
	panel.closed.connect(func() -> void: _show("main"))
	_root.add_child(panel)

func _remember_join_draft(value: String) -> void:
	_join_draft = value
	# Typing selects the typed address. Its card returns under the field, and
	# an earlier check no longer describes it, so Watch and Join wait.
	if not _selected_row.is_empty():
		_selected_row = ""
		_place_selected_card()
	_refresh_selected_address()
	if _match_line == null or not is_instance_valid(_match_line):
		return
	var typed: String = ServerBook.canonical(_host_address())
	if typed.is_empty() or typed != _probe_target:
		_probe_generation += 1
		_set_install_offer(false)
		if _watch_button != null:
			_watch_button.disabled = true
		if _join_button != null:
			_join_button.disabled = true
		_match_line.text = tr("JOIN_CHECK_PROMPT")

## Join field only. An owned server has its own page and its own URL.
func _join_field_text() -> String:
	if not _join_draft.strip_edges().is_empty():
		return _join_draft
	var env: String = OS.get_environment("LOCALEXCEPTION_SERVER").strip_edges()
	if not env.is_empty():
		return env
	return LOOPBACK

func _host_address() -> String:
	if _host_edit != null and not _host_edit.text.strip_edges().is_empty():
		return _host_edit.text.strip_edges()
	return LOOPBACK

func _save_join_address() -> void:
	var address: String = ServerBook.canonical(_host_address())
	if address.is_empty():
		if _watch_button != null:
			_watch_button.disabled = true
		if _join_button != null:
			_join_button.disabled = true
		if _match_line != null:
			_match_line.text = tr("HOST_INVALID_ADDRESS")
		return
	if _book != null:
		_book.keep(address)
	_fill_server_lists()
	_enqueue(address)
	_pump_list()
	_probe_host()

func _use_address(address: String) -> void:
	_join_draft = address
	if _host_edit != null:
		_host_edit.text = address
	_selected_row = address
	_place_selected_card()
	_probe_host()
	_reveal_selected_card.call_deferred()

func _keep_address(address: String) -> void:
	if _book != null:
		_book.keep(address)
	_fill_server_lists()

func _drop_address(address: String) -> void:
	if _book != null:
		_book.drop_address(address)
	_fill_server_lists()

func _hide_nearby(address: String) -> void:
	_lan.erase(address)
	_fill_server_lists()

func _fill_server_lists() -> void:
	if _nearby_box == null or _saved_box == null:
		return
	# Rows are rebuilt; the selected card and keyboard focus are not lost with them.
	var focused: Control = get_viewport().gui_get_focus_owner() if is_inside_tree() else null
	var focus_name: String = ""
	var focus_box: VBoxContainer = null
	# Moving the card out of a list drops focus inside it; hold that control.
	var card_focus: Control = null
	if focused != null and _selected_card != null and is_instance_valid(_selected_card) and _selected_card.is_ancestor_of(focused):
		card_focus = focused
	elif focused != null:
		for box: VBoxContainer in [_nearby_box, _saved_box]:
			if box.is_ancestor_of(focused):
				focus_name = str(focused.name)
				focus_box = box
	if _selected_card != null and is_instance_valid(_selected_card) and _selected_card.get_parent() != _direct_slot:
		_selected_card.reparent(_direct_slot, false)
	_clear_box(_nearby_box)
	_clear_box(_saved_box)
	if _lan.is_empty():
		var empty_key: String = "JOIN_SCANNING" if _scanning else ("JOIN_SCAN_EMPTY" if _scan_settled else "JOIN_NEARBY_EMPTY")
		_list_note(_nearby_box, tr(empty_key))
	else:
		for address: String in _lan:
			_add_nearby_row(address)
	var saved: Array[Dictionary] = _book.rows() if _book != null else []
	if saved.is_empty():
		_list_note(_saved_box, tr("JOIN_SAVED_EMPTY"))
	else:
		for row: Dictionary in saved:
			_add_saved_row(str(row["address"]), bool(row["kept"]))
	_place_selected_card()
	if card_focus != null and is_instance_valid(card_focus) and card_focus.is_visible_in_tree():
		card_focus.grab_focus()
	elif not focus_name.is_empty():
		# The same list first: an address can be both nearby and saved.
		var again: Control = focus_box.find_child(focus_name, true, false) as Control
		if again == null:
			var other: VBoxContainer = _saved_box if focus_box == _nearby_box else _nearby_box
			again = other.find_child(focus_name, true, false) as Control
		if again != null:
			again.grab_focus()
		elif _scan_button != null and is_instance_valid(_scan_button):
			# The focused row left the list. Keep focus inside the join view.
			_scan_button.grab_focus()

func _clear_box(box: VBoxContainer) -> void:
	for child: Node in box.get_children():
		box.remove_child(child)
		child.queue_free()

func _list_note(box: VBoxContainer, text: String) -> void:
	var note: Label = Label.new()
	note.text = text
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	note.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	note.add_theme_font_size_override("font_size", MenuTheme.BODY)
	note.add_theme_color_override("font_color", _palette.text)
	box.add_child(note)

func _row_token(address: String) -> String:
	var token: String = ""
	for index: int in address.length():
		var code: int = address.unicode_at(index)
		if (code >= 48 and code <= 57) or (code >= 65 and code <= 90) or (code >= 97 and code <= 122):
			token += address.substr(index, 1)
		else:
			token += "_"
	return token

func _row_label(address: String) -> String:
	var summary: String = tr("JOIN_NOT_CHECKED")
	if _server_summaries.has(address):
		summary = str(_server_summaries[address])
	return "%s\n%s" % [address, summary]

func _add_nearby_row(address: String) -> void:
	var row: HBoxContainer = HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	_nearby_box.add_child(row)
	var token: String = _row_token(address)
	var use: Button = _styled_button(_row_label(address), _use_address.bind(address), true)
	use.name = "Use_" + token
	use.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	use.clip_text = false
	use.custom_minimum_size = Vector2(0.0, 124.0)
	use.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_child(use)
	var hide: Button = _styled_button(tr("JOIN_HIDE"), _hide_nearby.bind(address), true)
	hide.name = "Hide_" + token
	hide.custom_minimum_size = Vector2(140.0, 76.0)
	row.add_child(hide)

func _add_saved_row(address: String, kept: bool) -> void:
	var row: HBoxContainer = HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	_saved_box.add_child(row)
	var token: String = _row_token(address)
	var use: Button = _styled_button(_row_label(address), _use_address.bind(address), true)
	use.name = "Use_" + token
	use.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	use.clip_text = false
	use.custom_minimum_size = Vector2(0.0, 124.0)
	use.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_child(use)
	if not kept:
		var keep: Button = _styled_button(tr("JOIN_KEEP"), _keep_address.bind(address), true)
		keep.name = "Keep_" + token
		keep.custom_minimum_size = Vector2(140.0, 76.0)
		row.add_child(keep)
	var drop: Button = _styled_button(tr("JOIN_DROP"), _drop_address.bind(address), true)
	drop.name = "Drop_" + token
	drop.custom_minimum_size = Vector2(140.0, 76.0)
	row.add_child(drop)

func _apply_summary(address: String, summary: String) -> void:
	_server_summaries[address] = summary
	var text: String = _row_label(address).to_upper()
	_refresh_row(_nearby_box, _row_token(address), text)
	_refresh_row(_saved_box, _row_token(address), text)

func _refresh_row(box: VBoxContainer, token: String, text: String) -> void:
	if box == null:
		return
	var button: Button = box.find_child("Use_" + token, true, false) as Button
	if button != null:
		button.text = text

func _ensure_lan_listen() -> void:
	if _lan_listen != null:
		return
	_lan_listen = LanListen.new()
	_lan_listen.name = "LanListen"
	_lan_listen.found.connect(_on_lan_found)
	add_child(_lan_listen)

func _stop_lan_listen() -> void:
	if _lan_listen == null:
		return
	_lan_listen.close()
	_lan_listen.queue_free()
	_lan_listen = null

func _scan_port() -> int:
	var endpoint: Dictionary = ServerEndpoint.parse(_host_address())
	if endpoint.is_empty():
		return 6767
	return int(endpoint["port"])

func _start_lan_scan() -> void:
	if _scanning:
		return
	_lan.clear()
	_scanning = true
	_scan_settled = false
	if _scan_button != null:
		_scan_button.disabled = true
		_scan_button.text = tr("JOIN_SCANNING")
	_fill_server_lists()
	if _lan_scan == null:
		_lan_scan = LanScan.new()
		_lan_scan.name = "LanScan"
		_lan_scan.found.connect(_on_scan_found)
		_lan_scan.finished.connect(_on_lan_scan_finished)
		add_child(_lan_scan)
	_lan_scan.start(ServerBook.scan_targets(IP.get_local_interfaces(), _scan_port()))

func _on_scan_found(address: String, summary: String) -> void:
	if address.is_empty() or address in _lan or _lan.size() >= 8:
		return
	_lan.append(address)
	_server_summaries[address] = summary
	if _page != "join":
		return
	_fill_server_lists()

func _on_lan_scan_finished() -> void:
	_scanning = false
	_scan_settled = true
	if _scan_button != null and is_instance_valid(_scan_button):
		_scan_button.disabled = false
		_scan_button.text = tr("JOIN_SCAN")
	if _page == "join":
		_fill_server_lists()

func _stop_lan_scan() -> void:
	_scanning = false
	if _lan_scan != null:
		_lan_scan.stop()
	if _scan_button != null and is_instance_valid(_scan_button):
		_scan_button.disabled = false
		_scan_button.text = tr("JOIN_SCAN")

func _remember_played(host: String) -> void:
	if _book == null:
		return
	var endpoint: Dictionary = ServerEndpoint.parse(host)
	if endpoint.is_empty():
		return
	if _book.remember(_probe_target_for(endpoint)):
		_fill_server_lists()

func _on_lan_found(address: String) -> void:
	# A packet is not a row. Eight unanswered beacons used to hide the real
	# server. The probe below is what earns a nearby slot.
	if not ServerBook.lan_beacon(address) or address in _lan or _lan_pending.has(address):
		return
	if _lan_pending.size() >= 8:
		return
	_lan_pending[address] = true
	_enqueue(address)
	_pump_list()

func _enqueue_known() -> void:
	for address: String in _lan:
		_enqueue(address)
	if _book != null:
		for row: Dictionary in _book.rows():
			_enqueue(str(row["address"]))
	_pump_list()

func _enqueue(address: String) -> void:
	if address.is_empty() or address == _list_current or address in _list_queue:
		return
	_list_queue.append(address)

func _pump_list() -> void:
	if _page != "join" or _list_current != "" or _list_queue.is_empty():
		return
	if _list_probe == null:
		_list_probe = HTTPRequest.new()
		_list_probe.name = "ListProbe"
		_list_probe.timeout = 2.0
		_list_probe.body_size_limit = 4096
		add_child(_list_probe)
	var address: String = _list_queue.pop_front()
	var endpoint: Dictionary = ServerEndpoint.parse(address)
	if endpoint.is_empty():
		_apply_summary(address, tr("JOIN_NO_ANSWER"))
		_pump_list()
		return
	_list_current = address
	_list_generation += 1
	var generation: int = _list_generation
	_drop_probe_hooks(_list_probe)
	_list_probe.cancel_request()
	_begin_list_probe.call_deferred(generation, address, str(endpoint["status_url"]))

func _begin_list_probe(generation: int, address: String, url: String) -> void:
	if generation != _list_generation or _page != "join" or _list_probe == null or _list_current != address:
		return
	_list_started = Time.get_ticks_msec()
	_list_probe.request_completed.connect(
		func(result: int, code: int, _headers: PackedStringArray, body: PackedByteArray) -> void:
			if generation != _list_generation:
				return
			_on_list_completed(address, result, code, body)
	, CONNECT_ONE_SHOT)
	var err: Error = _list_probe.request(url)
	if err != OK:
		_drop_probe_hooks(_list_probe)
		_finish_list(address, tr("JOIN_NO_ANSWER"))

func _on_list_completed(address: String, result: int, code: int, body: PackedByteArray) -> void:
	var elapsed: int = maxi(0, Time.get_ticks_msec() - _list_started)
	var summary: String = tr("JOIN_NO_ANSWER")
	var beacon_live: bool = false
	if result == HTTPRequest.RESULT_SUCCESS and code == 503:
		summary = tr("JOIN_BUSY")
		var busy: Variant = JSON.parse_string(body.get_string_from_utf8())
		beacon_live = ServerBook.busy_body(busy)
	elif result == HTTPRequest.RESULT_SUCCESS and code == 200:
		var parsed: Variant = JSON.parse_string(body.get_string_from_utf8())
		var detail: String = ServerBook.detail(parsed, elapsed)
		summary = detail if not detail.is_empty() else tr("JOIN_NOT_A_MATCH")
		beacon_live = not detail.is_empty()
	_finish_list(address, summary, beacon_live)

func _finish_list(address: String, summary: String, beacon_live: bool = false) -> void:
	var added: bool = false
	if _lan_pending.erase(address) and beacon_live and address not in _lan and _lan.size() < 8:
		_lan.append(address)
		added = true
	_apply_summary(address, summary)
	if added and _page == "join":
		_fill_server_lists()
	if _list_current == address:
		_list_current = ""
	_pump_list()

func _unhandled_input(event: InputEvent) -> void:
	if _console != null and _console.is_open():
		return
	if is_instance_valid(_tune_offer) and event.is_action_pressed("ui_cancel") and not event.is_echo():
		_skip_tune_offer()
		get_viewport().set_input_as_handled()
		return
	if event.is_action_pressed("ui_cancel") and not event.is_echo() and _page != "main":
		if _page != "rewards":
			_settings.load_from_disk()
		if _launch_pending:
			_cancel_campaign()
		elif _page == "benchmark":
			_cancel_benchmark()
		else:
			_show(_parent_page(_page))
		get_viewport().set_input_as_handled()

func _launch(mode: String, host: String, run_mode: String = "") -> void:
	var endpoint: Dictionary = ServerEndpoint.parse(host)
	if endpoint.is_empty():
		_status.text = tr("HOST_INVALID_ADDRESS")
		return
	if mode == "spectate" or mode == "join":
		_remember_played(host)
	var boot: Dictionary = {
		"mode": mode,
		"host": endpoint["game_url"],
	}
	if mode == "campaign":
		boot["run_mode"] = run_mode
		boot["play_arrival"] = run_mode == "resume" and _campaign_play_arrival
	get_tree().set_meta("localexception_boot", boot)
	var err: Error = get_tree().change_scene_to_file(ARENA_SCENE)
	if err != OK:
		get_tree().remove_meta("localexception_boot")
		if mode == "campaign":
			_local_match.stop()
		push_error("boot_menu: failed to load arena scene: " + str(err))
		if _status != null:
			_status.text = "Failed to load arena (" + str(err) + ")"

## Hears LAN presence while the join page is open. A bind failure stays quiet:
## the address field still reaches a host that does not announce.
class LanListen extends Node:
	const LAN_PORT: int = 6768
	signal found(address: String)
	var _udp: PacketPeerUDP

	func _ready() -> void:
		_udp = PacketPeerUDP.new()
		if _udp.bind(LAN_PORT) != OK:
			_udp = null
			set_process(false)
			return
		_udp.set_broadcast_enabled(true)
		set_process(true)

	func _process(_delta: float) -> void:
		if _udp == null:
			return
		while _udp.get_available_packet_count() > 0:
			var packet: PackedByteArray = _udp.get_packet()
			var port: int = ServerBook.beacon_port(packet)
			if port <= 0:
				continue
			var ip: String = _udp.get_packet_ip()
			if not ServerBook.lan_ipv4(ip):
				continue
			var text: String = "[%s]:%d" % [ip, port] if ip.contains(":") else "%s:%d" % [ip, port]
			var address: String = ServerBook.canonical(text)
			if not address.is_empty():
				found.emit(address)

	func close() -> void:
		set_process(false)
		if _udp != null:
			_udp.close()
			_udp = null

	func _exit_tree() -> void:
		close()
