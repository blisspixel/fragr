extends SceneTree

class Child extends LocalProcess:
	var alive: bool = false
	var output: PackedByteArray = PackedByteArray()
	var args: PackedStringArray = PackedStringArray()
	var stops: int = 0
	func start(_executable: String, arguments: PackedStringArray) -> bool:
		alive = true
		args = arguments
		return true
	func running() -> bool:
		return alive
	func read_output() -> PackedByteArray:
		var bytes: PackedByteArray = output
		output = PackedByteArray()
		return bytes
	func drain_errors() -> void:
		pass
	func request_stop() -> void:
		stops += 1
		alive = false
	func dispose() -> void:
		alive = false

class Owner extends LocalHost:
	func executable_path() -> String:
		return "fixture-native"

var failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		failures += 1
		push_error("test_host_menu: " + message)

func _run() -> void:
	var owner: Owner = Owner.new()
	owner.name = "LocalHost"
	var child: Child = Child.new()
	owner.process = child
	root.add_child(owner)
	var menu: Control = load("res://scenes/boot_menu.tscn").instantiate()
	menu.set("_settings", LocalExceptionSettings.new("user://test-host-menu-%d.cfg" % OS.get_process_id()))
	root.add_child(menu)
	await process_frame
	await menu._show("host")
	_check(menu._local_host == owner and menu._host_mode.selected == 0, "real menu resolves one existing root owner and defaults TDM")
	# The rotation: on by default for a team match, every map on and
	# switchable, the start map held in.
	_check(menu._host_rotate.visible and menu._host_rotate.button_pressed and menu._host_rotation_maps.size() == 8,
		"a team match offers the rotation and every map")
	_check(menu._host_rotation_maps[1].disabled and menu._host_rotation_maps[1].button_pressed, "the start map stays in the rotation")
	_check(menu._host_rotation_choice() == {"rotate": true}, "every map starts in the rotation: %s" % str(menu._host_rotation_choice()))
	_check(not menu._host_rotation_maps[7].disabled and menu._host_rotation_maps[7].button_pressed
		and not menu._host_rotation_maps[8].disabled and menu._host_rotation_maps[8].button_pressed, "Holdfast Atoll and Low Water are in and switchable")
	menu._host_rotation_maps[2].button_pressed = false
	_check(menu._host_rotation_choice()["maps_off"] == [2], "unticking a map keeps it out: %s" % str(menu._host_rotation_choice()))
	menu._host_rotation_maps[2].button_pressed = true
	var rotation_profile: Dictionary = {"mode": "tdm", "map_id": 1, "bots": 4, "bot_policy": "fixed", "fill_target": 0, "lan": false, "port": 0}
	rotation_profile.merge(menu._host_rotation_choice())
	_check(LocalHost.valid_settings(rotation_profile), "the menu's rotation is a legal host profile")
	menu._host_mode.select(4)
	menu._host_mode.item_selected.emit(4)
	_check(not menu._host_map_sets.visible, "CTF never offers unsupported sets")
	_check(not menu._host_rotation_maps[4].disabled and menu._host_rotation_maps[1].visible and menu._host_rotation_maps[1].disabled
		and menu._host_rotation_maps[1].button_pressed and menu._host_rotation_maps[1].text.contains(tr("HOST_ROTATION_NO_FLAGS")),
		"capture the flag dims maps without stands, with the reason, and leaves them on")
	_check(menu._host_rotation_choice().get("maps_off", []) == [], "a dimmed map is not switched off: %s" % str(menu._host_rotation_choice()))
	menu._host_mode.select(5)
	menu._host_mode.item_selected.emit(5)
	_check(not menu._host_rotate.visible and menu._host_rotation_choice().is_empty(), "a duel stays on its map")
	menu._host_mode.select(0)
	menu._host_mode.item_selected.emit(0)
	_check(menu._host_map.item_count == 8 and menu._host_map.get_selected_id() == 1,
		"TDM offers all eight registered maps with Central Parking default")
	_check(menu._host_map_sets.visible, "a rotating TDM room can choose a map set")
	menu._host_map_sets.get_node("HOST_LARGE_MAPS").pressed.emit()
	_check(menu._host_map.get_selected_id() == 4 and menu._host_rotation_choice()["maps_off"] == [1, 2, 3, 8],
		"large maps move a compact opener and exclude it from subsequent votes")
	menu._host_mode.select(5)
	menu._host_mode.item_selected.emit(5)
	menu._host_mode.select(4)
	menu._host_mode.item_selected.emit(4)
	_check(menu._host_map.get_selected_id() == 4 and menu._host_rotation_choice()["maps_off"] == [1, 2, 3, 8],
		"duel and the flag picker preserve excluded openers when Sector 9 is available")
	menu._host_mode.select(0)
	menu._host_mode.item_selected.emit(0)
	_check(menu._host_map.get_selected_id() == 4 and menu._host_rotation_choice()["maps_off"] == [1, 2, 3, 8],
		"rebuilding the team picker keeps the large rotation intact")
	menu._host_map.select(6)
	menu._host_map.item_selected.emit(6)
	menu._host_map_sets.get_node("HOST_ALL_MAPS").pressed.emit()
	_check(menu._host_map.get_selected_id() == 7 and menu._host_rotation_choice() == {"rotate": true},
		"all maps keeps the selected island opener")
	menu._host_mode.select(3)
	menu._host_mode.item_selected.emit(3)
	menu._host_map.select(7)
	menu._host_map.item_selected.emit(7)
	menu._host_map_sets.get_node("HOST_COMPACT_MAPS").pressed.emit()
	_check(menu._host_map.get_selected_id() == 8 and menu._host_rotation_maps[8].disabled
		and menu._host_rotation_choice()["maps_off"] == [4, 5, 6, 7],
		"Low Water starts a compact free-for-all and stays enabled")
	menu._host_rotation_maps[6].button_pressed = true
	_check(menu._host_rotation_choice()["maps_off"] == [4, 5, 7], "map sets stay editable")
	menu._host_map_sets.get_node("HOST_ALL_MAPS").pressed.emit()
	menu._host_mode.select(0)
	menu._host_mode.item_selected.emit(0)
	_check(not menu._host_lan.button_pressed and not menu._host_port.editable,
		"hosting defaults to this computer rather than opening LAN")
	_check(menu._host_bot_policy.selected == 0 and menu._host_bots.value == 4,
		"fixed four remains the initial bot profile")
	# The bot ladder: five rungs in order, Regular by default, beside the
	# bot policy and gone with it when there are no bots.
	_check(menu._host_bot_skill.item_count == 5 and LocalHost.BOT_SKILLS[menu._host_bot_skill.selected] == "regular"
		and menu._host_bot_skill.get_item_text(0) == tr("HOST_SKILL_TOURIST")
		and menu._host_bot_skill.get_item_text(4) == tr("HOST_SKILL_NO_CRUMBS")
		and menu._host_bot_skill.is_visible_in_tree(), "five named bot rungs, Regular first chosen")
	for skill: String in LocalHost.BOT_SKILLS:
		_check(tr(menu.host_bot_skill_key(skill)) != menu.host_bot_skill_key(skill), "every rung has a name: " + skill)
	menu._host_bot_policy.select(1)
	menu._host_bot_policy.item_selected.emit(1)
	_check(not menu._host_bot_skill.is_visible_in_tree(), "no bots, no bot skill")
	menu._host_bot_policy.select(0)
	menu._host_bot_policy.item_selected.emit(0)
	_check(menu._host_bot_skill.is_visible_in_tree(), "fixed bots show their skill again")
	_check(menu._host_bot_policy.is_visible_in_tree() and not menu._host_more.button_pressed and not menu._host_advanced.visible
		and menu._root.get_node("HostMoreOptions").get_index() < menu._root.get_node("StartServer").get_index(),
		"default hosting shows mode, map and an explicit bot policy; rules and network fold before Start")
	_check(menu._host_presets.size() == 6 and menu._host_presets["standard"].button_pressed
		and menu._host_presets["shotgun-wedding"].is_visible_in_tree()
		and menu._root.get_node("HostPresetRow").get_index() < menu._root.get_node("HostMoreOptions").get_index(),
		"the six presets are one visible pick, Standard first, above the fold")
	_check(menu._host_presets.has("rail-only"), "Rail Only stays on the menu as a preset")
	# Every mode's bot line says what is true for it: only Sabotage's five
	# versus five shares ten seats.
	for mode: String in ["tdm", "ffa", "ctf", "conquest"]:
		_check(menu.host_bot_hint_key(mode, "fixed") == "HOST_FIXED_BOTS", "fixed bots in %s are not a 5v5" % mode)
		_check(not tr(menu.host_bot_hint_key(mode, "fixed")).contains("5v5"), "no 5v5 copy in " + mode)
	_check(menu.host_bot_hint_key("sabotage", "fixed") == "HOST_FINITE_SEATS", "Sabotage keeps its ten seats")
	_check(menu.host_bot_hint_key("duel", "fixed") == "HOST_DUEL_SEATS" and menu.host_bot_hint_key("duel", "auto") == "HOST_DUEL_SEATS", "a duel names its two seats")
	_check(menu.host_bot_hint_key("tdm", "auto") == "HOST_AUTO_PRIORITY" and menu.host_bot_hint_key("ffa", "none") == "HOST_NO_BOTS_HINT", "automatic and no-bot lines")
	_check(not menu._host_bot_hint.text.contains("5v5"), "the default page does not claim 5v5 seats: " + menu._host_bot_hint.text)
	menu._host_more.button_pressed = true
	_check(menu._host_advanced.visible and menu._host_lan.is_visible_in_tree() and menu._host_twists["two-lives"].is_visible_in_tree(),
		"one switch discloses stacked rules, friendly fire, LAN and port")
	var tally: CheckButton = menu._root.find_child("HostFunMetrics", true, false) as CheckButton
	_check(tally != null and tally.is_visible_in_tree() and not tally.button_pressed
		and tally.text == tr("HOST_FUN_METRICS") and tally.text.contains("67 days"),
		"the fun tally sits under more options, off by default, and says what it keeps")
	# Presets and stacking follow the server's own compatibility (TDM here).
	_check(not menu._host_twists["licence-to-kill"].disabled and not menu._host_twists["two-lives"].disabled
		and menu._host_twists["full-arsenal"].disabled, "TDM stacks Licence to Kill and Two Lives, never Full Arsenal")
	menu._host_presets["golden-rail"].button_pressed = true
	_check(menu._host_twists["licence-to-kill"].disabled and str(menu._selected_mutators()) == str(["golden-rail"]),
		"Golden Rail refuses Licence to Kill")
	menu._host_presets["shotgun-wedding"].button_pressed = true
	menu._host_twists["licence-to-kill"].button_pressed = true
	menu._host_twists["two-lives"].button_pressed = true
	_check(str(menu._selected_mutators()) == str(["shotgun-only", "licence-to-kill", "two-lives"])
		and menu._host_kit_hint.text.begins_with(tr("PRESET_HINT_SHOTGUN_WEDDING")),
		"Shotgun Wedding stacks Licence to Kill and Two Lives and says what it is")
	menu._host_presets["licence-to-kill"].button_pressed = true
	_check(menu._host_twists["licence-to-kill"].disabled and str(menu._selected_mutators()) == str(["licence-to-kill", "two-lives"]),
		"a preset's own twist is not offered twice")
	menu._host_mode.select(2)
	menu._host_mode.item_selected.emit(2)
	_check(menu._host_twists["two-lives"].disabled and not menu._host_twists["two-lives"].button_pressed,
		"Conquest drops Two Lives")
	menu._host_mode.select(0)
	menu._host_mode.item_selected.emit(0)
	menu._host_presets["standard"].button_pressed = true
	await menu._show("host")
	_check(menu._host_advanced.visible, "the disclosure stays open across a page rebuild")
	menu._host_more.button_pressed = false
	_check(not menu._host_advanced.visible, "the disclosure folds again")
	# A failed start leaves the setup page with its reason, Start again and Back,
	# and Multiplayer does not claim a running match.
	owner.error_key = "LOCAL_SERVER_START_FAILED"
	await menu._show("host")
	var host_error: Label = menu._root.get_node_or_null("HostError") as Label
	var failed_start: Button = menu._root.get_node_or_null("StartServer") as Button
	_check(host_error != null and host_error.text == tr("LOCAL_SERVER_START_FAILED") and failed_start != null and not failed_start.disabled
		and menu._root.get_node_or_null("HostBack") != null and menu.get_viewport().gui_get_focus_owner() != null,
		"a failed start shows its reason beside a usable Start and Back")
	await menu._show("multi")
	_check(menu._root.get_node_or_null("RunningMatch") == null
		and (menu._root.get_node("RunServer") as Button).text == tr("HOST_CREATE").to_upper(),
		"after a failed start Multiplayer offers Run a match, not a running card")
	owner.error_key = ""
	# Leave the way a player does, through Run a match.
	var run_again: Button = menu._root.get_node("RunServer") as Button
	run_again.grab_focus()
	run_again.pressed.emit()
	await process_frame
	await process_frame
	_check(menu._page == "host" and menu._root.get_node_or_null("HostError") == null, "Run a match reopens setup without the old error")
	menu._host_bots.value = 7
	menu._host_bot_policy.select(2)
	menu._host_bot_policy.item_selected.emit(2)
	_check(menu._host_bots_label.text == tr("HOST_TOTAL_FIGHTERS") and menu._host_bots.value == 4
		and menu._host_bots.min_value == 1 and menu._host_bots_row.visible,
		"automatic fill clearly asks for desired total fighters")
	menu._host_bots.value = 10
	menu._host_bot_policy.select(1)
	menu._host_bot_policy.item_selected.emit(1)
	_check(not menu._host_bots_row.visible and menu._host_bots.value == 0,
		"explicit no bots hides the unused count")
	menu._host_bot_policy.select(0)
	menu._host_bot_policy.item_selected.emit(0)
	_check(menu._host_bots.value == 7 and menu._host_bots.min_value == 0
		and menu._host_bots_label.text == tr("HOST_BOT_COUNT"), "fixed count survives policy switching and accepts zero")
	menu._host_bot_policy.select(2)
	menu._host_bot_policy.item_selected.emit(2)
	_check(menu._host_bots.value == 10, "automatic target survives policy switching")
	menu._host_bot_policy.select(1)
	menu._host_bot_policy.item_selected.emit(1)
	menu._host_mode.select(2)
	menu._host_mode.item_selected.emit(2)
	_check(menu._host_map.item_count == 1 and menu._host_map.get_selected_id() == 7,
		"Conquest offers its registered island through the ordinary Host form")
	menu._host_mode.select(1)
	menu._host_mode.item_selected.emit(1)
	_check(menu._host_map.item_count == 2 and menu._host_map.get_item_id(0) == 4
		and menu._host_map.get_item_id(1) == 8 and menu._host_map.get_selected_id() == 4,
		"Sabotage offers exactly Sector 9 and Low Water, defaulting to Sector 9")
	menu._host_bot_policy.select(2)
	menu._host_bot_policy.item_selected.emit(2)
	_check(menu._host_bots.value == 10, "5v5 Sabotage defaults automatic fill to ten fighters")
	menu._host_bots.value = 8
	menu._host_mode.select(0)
	menu._host_mode.item_selected.emit(0)
	menu._host_mode.select(1)
	menu._host_mode.item_selected.emit(1)
	_check(menu._host_bots.value == 8, "deliberate per-mode automatic count survives mode switching")
	menu._host_bot_policy.select(1)
	menu._host_bot_policy.item_selected.emit(1)
	menu._host_map.select(1)
	_check(menu._host_map.get_selected_id() == 8, "Low Water is selectable through the ordinary Sabotage form")
	menu._host_map.select(0)
	menu._host_bots.value = 0
	menu._host_lan.button_pressed = true
	menu._host_lan.toggled.emit(true)
	menu._host_port.value = 16867
	_check(menu._host_port.editable, "LAN opt-in exposes the selected port")
	var start: Button = menu._root.get_node("StartServer")
	start.pressed.emit()
	_check(owner.state == LocalHost.State.STARTING and child.args == PackedStringArray([
		"--desktop-host", "--bind", "0.0.0.0:16867", "--mode", "sabotage", "--map", "4", "--bots", "0",
		"--bot-policy", "none", "--fill-target", "0", "--sabotage-five-v-five", "--bot-skill", "regular"]),
		"ordinary menu activation starts exact first preset through canonical native flags")
	_check(menu._root.get_node_or_null("JoinHosted") == null, "starting child is not presented as joinable")
	_check(menu._settings.get_value("host", "bot_skill") == "regular", "the chosen rung is kept in the one settings file")
	var ready: Dictionary = {"version": 1, "kind": "arena", "url": "ws://127.0.0.1:16867", "listen": "0.0.0.0:16867",
		"map_id": 4, "mode": "sabotage", "five_vs_five": true, "bots": 0, "bot_policy": "none", "fill_target": 0, "gameplay_version": LocalHost.GAMEPLAY_VERSION}
	child.output = (JSON.stringify(ready) + "\n").to_ascii_buffer()
	owner._process(0)
	await process_frame
	_check(menu._root.get_node_or_null("JoinHosted") != null and menu._root.get_node_or_null("StopServer") != null,
		"accepted actual-shaped readiness exposes Watch Join and Stop separately")
	await menu._show("main")
	_check(menu._root.get_node_or_null("RejoinHosted") != null, "main menu exposes the still-running match")
	await menu._show("multi")
	var run: Button = menu._root.get_node_or_null("RunServer") as Button
	var running_card: Label = menu._root.get_node_or_null("RunningMatch") as Label
	_check(running_card != null and running_card.text == tr("HOST_RUNNING") % tr("HOST_SABOTAGE"),
		"Multiplayer leads with a card for the match this app is running")
	_check(run != null and run.text == tr("HOST_YOUR_SERVER").to_upper() and run.get_index() < menu._root.get_node("FindMatch").get_index(),
		"the running match is managed from its own control, above Find / join")
	_check(menu.get_viewport().gui_get_focus_owner() == run, "the running match control owns focus on arrival")
	_check(child.alive and owner.state == LocalHost.State.RUNNING, "returning to Multiplayer keeps hosting")
	await menu._show("join")
	_check(menu._match_line.text == "Check this address to join a different server.", "an owned match does not automatically probe an unrelated join address")
	_check(menu._root.find_child("UseRunningServer", true, false) == null, "join page has no control that replaces the typed address")
	_check(menu._host_edit.text != owner.url, "the join address is not the owned server")
	_check(menu._watch_button.disabled and menu._join_button.disabled,
		"an unchecked remote address never inherits the running local match's admission")
	menu._host_edit.text = "remote.example:6767"
	menu._host_edit.text_changed.emit("remote.example:6767")
	await menu._show("multi")
	run = menu._root.get_node("RunServer") as Button
	run.pressed.emit()
	await process_frame
	_check(menu._page == "host" and menu._root.get_node_or_null("JoinHosted") != null and menu._root.find_child("HostAddress", true, false) == null,
		"your server opens its own page and does not use the join field")
	_check(menu._root.get_node("WatchHosted").get_index() < menu._root.get_node("JoinHosted").get_index()
		and menu._root.get_node("JoinHosted").get_index() < menu._root.get_node("StopServer").get_index(),
		"the running card keeps Watch, Join and Stop as separate explicit actions")
	var escape: InputEventKey = InputEventKey.new()
	escape.physical_keycode = KEY_ESCAPE
	escape.pressed = true
	menu._unhandled_input(escape)
	await process_frame
	_check(menu._page == "multi" and menu.get_viewport().gui_get_focus_owner() == menu._root.get_node("RunServer"),
		"Escape from the running card returns to Multiplayer with its control focused")
	await menu._show("join")
	_check(menu._host_edit.text == "remote.example:6767", "a typed join address survives the server page")
	_check(menu._root.find_child("UseRunningServer", true, false) == null, "the join page still does not replace that address")
	menu.queue_free()
	await process_frame
	_check(child.alive and owner.state == LocalHost.State.RUNNING, "boot scene retirement does not stop shared arena")
	var pause: PauseMenu = PauseMenu.new()
	pause.hosting_server = true
	var stops: Array[bool] = []
	pause.stop_server_requested.connect(func() -> void: stops.append(true))
	root.add_child(pause)
	await process_frame
	var stop_button: Button
	for node: Node in pause._column.get_children():
		if node is Button and (node as Button).text == tr("HOST_STOP"):
			stop_button = node as Button
	_check(stop_button != null, "owning host match menu has explicit Stop Server action")
	if stop_button != null:
		stop_button.pressed.emit()
	_check(stops == [true] and child.alive, "pause action emits its owning boundary without independently killing a server")
	pause.queue_free()
	owner.stop()
	owner._process(0)
	_check(owner.state == LocalHost.State.IDLE and not child.alive and child.stops == 1, "only explicit owner stop closes the native lease")
	var returned: Control = load("res://scenes/boot_menu.tscn").instantiate()
	returned.set("_settings", LocalExceptionSettings.new("user://test-host-return-%d.cfg" % OS.get_process_id()))
	root.add_child(returned)
	await process_frame
	await returned._show("host")
	_check(returned._host_mode.selected == 1 and returned._host_bot_policy.selected == 1
		and returned._host_lan.button_pressed and returned._host_port.value == 16867,
		"returning from a match restores its last host profile after stop")
	_check(returned._host_advanced.visible and returned._host_more.button_pressed,
		"a remembered LAN profile opens its folded options rather than hiding them")
	returned._host_bot_policy.select(2)
	returned._host_bot_policy.item_selected.emit(2)
	returned._host_bots.value = 8
	returned._start_host()
	returned.queue_free()
	await process_frame
	owner.stop()
	owner._process(0)
	var reopened: Control = load("res://scenes/boot_menu.tscn").instantiate()
	reopened.set("_settings", LocalExceptionSettings.new("user://test-host-reopen-%d.cfg" % OS.get_process_id()))
	root.add_child(reopened)
	await process_frame
	await reopened._show("host")
	_check(reopened._host_bot_policy.selected == 2 and reopened._host_bots.value == 8,
		"automatic fill and deliberate count survive menu replacement and server stop")
	reopened.queue_free()
	await process_frame
	owner.queue_free()
	await process_frame
	var campaign_owner: LocalMatch = root.get_node_or_null("LocalMatch") as LocalMatch
	if campaign_owner != null:
		campaign_owner.queue_free()
		await process_frame
	if failures == 0:
		print("test_host_menu: PASS")
	quit(0 if failures == 0 else 1)
