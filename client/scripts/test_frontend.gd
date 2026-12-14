extends SceneTree

var _failures: int = 0

func _initialize() -> void:
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_frontend: " + message)

func _menu_text(column: VBoxContainer) -> String:
	var lines: Array[String] = []
	for node: Node in column.find_children("*", "Label", true, false):
		lines.append((node as Label).text)
	return "\n".join(lines)

func _run() -> void:
	var test_path: String = "user://test-profile-%d.cfg" % OS.get_process_id()
	var menu: Control = load("res://scenes/boot_menu.tscn").instantiate()
	menu.set("_settings", LocalExceptionSettings.new(test_path))
	root.add_child(menu)
	await process_frame
	await menu._show("profile")
	var column: VBoxContainer = menu.get("_root")
	var profile_scroll: ScrollContainer = menu.get("_page_scroll")
	_check(column.get_parent() == profile_scroll and profile_scroll.follow_focus, "profile actions can scroll into view as focus moves")
	var callsign: LineEdit = column.get_node("Callsign")
	callsign.text = "Patch 67"
	var colour: OptionButton = column.get_node("ReticleColour")
	colour.select(2)
	colour.item_selected.emit(2)
	var body: OptionButton = column.find_child("Body", true, false)
	var preview: LookPreview = column.find_child("LookPreview", true, false) as LookPreview
	_check(body != null and preview != null and preview.view != null and preview.body == PlayerBody.HUMAN,
		"profile shows a body choice with its live preview")
	body.select(1)
	body.item_selected.emit(1)
	_check(preview.body == PlayerBody.SYNTHETIC and preview.view.kind == PlayerBody.SYNTHETIC, "choosing a body previews that body")
	var look: OptionButton = column.find_child("Look", true, false)
	var accent: OptionButton = column.find_child("Accent", true, false)
	_check(look != null and look.item_count == FighterLooks.count(PlayerBody.SYNTHETIC) + 1 and look.selected == 0,
		"the look list follows the chosen body and starts on AUTO")
	look.select(3)
	look.item_selected.emit(3)
	_check(preview.look == 2 and FighterLooks.worn(preview.view) == FighterLooks.texture(PlayerBody.SYNTHETIC, 2) and FighterLooks.worn(preview.view) != null,
		"choosing a look previews that look")
	accent.select(5)
	accent.item_selected.emit(5)
	var band: Array[Node] = preview.view.find_children("PersonalBand", "MeshInstance3D", true, false)
	_check(preview.accent == 4 and band.size() == 1 and (band[0] as MeshInstance3D).visible,
		"choosing an accent previews it on the wrist band")
	for label: Node in column.find_children("*", "Label", true, false):
		_check(is_zero_approx((label as Label).rotation), "profile text sits on a level baseline")
	var bob: CheckButton = column.get_node("WeaponBob")
	bob.button_pressed = false
	menu._save_profile()
	await process_frame
	var saved: LocalExceptionSettings = LocalExceptionSettings.new(test_path)
	saved.load_from_disk()
	_check(saved.player_name() == "Patch 67", "profile save must persist the chosen callsign")
	_check(saved.reticle_colour() == Color("8ee9df"), "profile selection must persist the chosen reticle")
	_check(not bool(saved.get_value("gameplay", "head_bob")), "profile bob switch must persist")
	_check(saved.player_body() == "synthetic", "profile save must persist the chosen body")
	_check(saved.player_look() == 2 and saved.player_accent() == 4 and saved.player_dress() == {"look": 2, "accent": 4},
		"profile save must persist the chosen look and accent")
	var escape: InputEventKey = InputEventKey.new()
	escape.physical_keycode = KEY_ESCAPE
	escape.pressed = true
	var pad_cancel: InputEventJoypadButton = InputEventJoypadButton.new()
	pad_cancel.button_index = JOY_BUTTON_B
	pad_cancel.pressed = true
	for cancel: InputEvent in [escape, pad_cancel]:
		await menu._show("profile")
		column.get_node("Callsign").text = "Discard this"
		column.get_node("ReticleColour").item_selected.emit(0)
		(column.find_child("Body", true, false) as OptionButton).item_selected.emit(0)
		menu._unhandled_input(cancel)
		await process_frame
		_check(menu._page == "main", "keyboard and controller cancel return to the main menu")
		await menu._show("profile")
		_check(column.get_node("Callsign").text == "Patch 67", "back must discard unsaved callsign")
		_check(column.get_node("ReticleColour").selected == 2, "back must discard unsaved colour")
		_check((column.find_child("Body", true, false) as OptionButton).selected == 1, "back must discard an unsaved body")
	for page in ["single", "practice", "multi", "settings", "main"]:
		await menu._show(page)
		_check(column.get_child_count() > 0, "page should expose controls: " + page)
	var owned: LocalMatch = menu.get("_local_match")
	owned._preview_active = false
	owned.run_preview = {"status": "awaiting_mission", "mission": MissionState.M02_ID, "difficulty": "severe", "continues": 2.0, "body": null}
	menu._show("single")
	_check(column.get_node_or_null("PersonsUnknownSaved") != null, "M01 completion offers the saved M02 continuation")
	_check(_menu_text(column).contains("Body for this run: FREE AGENT"), "legacy unknown body shows the explicit current selection")
	_check(_menu_text(column).contains("2 continues left") and not _menu_text(column).contains("2.0 continues"), "saved M02 destination shows a whole-number allowance")
	var choose_body: Button = column.get_node("ChooseRunBody")
	choose_body.pressed.emit()
	await process_frame
	_check(menu._page == "profile", "unbound run opens the body selector")
	menu._unhandled_input(escape)
	await process_frame
	_check(menu._page == "single", "cancel from run body choice returns to Single Player")
	choose_body = column.get_node("ChooseRunBody")
	choose_body.pressed.emit()
	await process_frame
	menu._save_profile()
	await process_frame
	_check(menu._page == "single", "saving run body choice returns to Single Player")
	owned.run_preview = {"status": "ready", "mission": MissionState.M02_ID, "difficulty": "severe", "attempt": 1.0, "continues": 2.0, "pending_continue": false, "checkpoint": false, "body": PlayerBody.HUMAN}
	menu._show("single")
	_check(column.get_node_or_null("PersonsUnknownSaved") != null and _menu_text(column).contains("Run body: HUMAN"), "a bound run body wins over the current profile")
	_check(_menu_text(column).contains("attempt 1") and _menu_text(column).contains("2 continues left") and not _menu_text(column).contains(".0"), "ready run shows whole-number attempt and allowance")
	owned.run_preview = {"status": "awaiting_mission", "mission": MissionState.M03_ID, "difficulty": "severe", "continues": 2.0, "body": PlayerBody.HUMAN}
	menu._show("single")
	_check(column.get_node_or_null("ScheduledServiceSaved") != null and _menu_text(column).contains("SCHEDULED SERVICE"), "M02 completion offers the saved M03 continuation")
	owned.run_preview["mission"] = MissionState.M04_ID
	menu._show("single")
	_check(column.get_node_or_null("NoticeToVacateSaved") != null and _menu_text(column).contains("NOTICE TO VACATE"), "M03 completion offers saved M04 carry through the same menu")
	_check(menu._arrival_for_preview(owned.run_preview), "pending M03 to M04 entry requests its arrival scene")
	var existing_entry: Dictionary = owned.run_preview.duplicate(true)
	existing_entry["status"] = "ready"
	_check(not menu._arrival_for_preview(existing_entry), "restart of an existing M04 entry never requests the arrival again")
	_check(menu._arrival_for_preview({"status": "awaiting_mission", "mission": MissionState.M03_ID}) \
		and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M03_ID}) \
		and not menu._arrival_for_preview({"status": "awaiting_mission", "mission": MissionState.ID}),
		"same arrival selection covers M02 to M03 without replaying existing or unavailable missions")
	_check(_menu_text(column).contains("2 continues left") and _menu_text(column).contains("Run body: HUMAN"), "M04 carry displays retained allowance and saved body")
	owned.run_preview["mission"] = MissionState.M06_ID
	owned.run_preview["continues"] = 0
	menu._show("single")
	_check(column.get_node_or_null("PortOfEntrySaved") != null and _menu_text(column).contains("PORT OF ENTRY"), "completed M05 offers the real lunar continuation with spent old allowance")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M06_ID}), "new lunar transition plays arrival while an existing lunar entry does not")
	owned.run_preview["continues"] = 2
	owned.run_preview["mission"] = MissionState.M07_ID
	menu._show("single")
	_check(column.get_node_or_null("DeclaredGoodsSaved") != null and _menu_text(column).contains("DECLARED GOODS"), "completed M06 offers the real town continuation with retained allowance")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M07_ID}), "new town transition plays arrival while an existing town entry does not")
	owned.run_preview["mission"] = MissionState.M08_ID
	menu._show("single")
	_check(column.get_node_or_null("CustodianOfRecordSaved") != null and _menu_text(column).contains("CUSTODIAN OF RECORD"), "completed M07 offers the actual archive continuation")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M08_ID}), "new archive transition plays arrival while its existing entry does not")
	owned.run_preview["mission"] = MissionState.M09_ID
	menu._show("single")
	_check(column.get_node_or_null("PassengerManifestSaved") != null and _menu_text(column).contains("PASSENGER MANIFEST"), "completed M08 offers the actual launch berth continuation")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M09_ID}), "new berth transition plays arrival while its existing entry does not")
	owned.run_preview["mission"] = MissionState.M10_ID
	menu._show("single")
	_check(column.get_node_or_null("CommonCarrierSaved") != null and _menu_text(column).contains("COMMON CARRIER"), "completed M09 offers the actual ship continuation")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M10_ID}), "new ship transition plays arrival while its existing entry does not")
	owned.run_preview["mission"] = MissionState.M11_ID
	menu._show("single")
	_check(column.get_node_or_null("RightOfSearchSaved") != null and _menu_text(column).contains("RIGHT OF SEARCH"), "completed M10 offers the actual tender continuation")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M11_ID}), "new tender transition plays arrival while its existing entry does not")
	owned.run_preview["mission"] = MissionState.M12_ID
	menu._show("single")
	_check(column.get_node_or_null("TermsOfCooperationSaved") != null and _menu_text(column).contains("TERMS OF COOPERATION"), "completed M11 offers the actual habitat continuation")
	_check(menu._arrival_for_preview(owned.run_preview) and not menu._arrival_for_preview({"status": "ready", "mission": MissionState.M12_ID}), "new habitat transition plays arrival while its existing entry does not")
	owned.run_preview["mission"] = MissionState.M13_ID
	menu._show("single")
	_check(column.get_node_or_null("WeightOfPermissionSaved") != null and menu._arrival_for_preview(owned.run_preview), "completed M12 offers the foundry arrival and saved continuation")
	owned.run_preview["mission"] = MissionState.M14_ID
	menu._show("single")
	_check(column.get_node_or_null("LaunchAuthoritySaved") != null and menu._arrival_for_preview(owned.run_preview), "completed M13 offers the launch-work arrival and saved continuation")
	owned.run_preview["mission"] = MissionState.M15_ID
	menu._show("single")
	_check(column.get_node_or_null("CivicPressureValveSaved") != null and menu._arrival_for_preview(owned.run_preview), "completed M14 offers the stadium saved continuation and arrival")
	for mission: String in [MissionState.M16_ID, MissionState.M17_ID, MissionState.M18_ID, MissionState.M19_ID]:
		owned.run_preview["mission"] = mission
		menu._show("single")
		_check(column.get_node_or_null(menu._saved_mission_button(mission)) != null and menu._arrival_for_preview(owned.run_preview), "completed predecessor offers " + mission)
	owned.run_preview["mission"] = MissionState.M20_ID
	menu._show("single")
	_check(column.get_node_or_null("LocalExceptionSaved") != null and not menu._arrival_for_preview(owned.run_preview), "completed Planned Works offers Local Exception with no page in")
	owned.run_preview["mission"] = LocalMatch.CAMPAIGN_COMPLETE
	menu._show("single")
	var walk: Button = column.get_node_or_null("StillHereSaved") as Button
	_check(column.get_node_or_null("LocalExceptionSaved") == null and walk != null and walk.text == tr("STILL_HERE_WALK").to_upper() \
		and _menu_text(column).contains(tr("STILL_HERE_RUN_DESCRIPTION")), "the campaign's survival opens Still Here, never another level")
	_check(_menu_text(column).contains("NEXT: STILL HERE") and not _menu_text(column).contains("continues left") \
		and _menu_text(column).contains("Run body: HUMAN"), "the survived campaign previews Still Here and the saved body, never continues")
	# The survival is a playable destination: walking it, or handing on to it
	# from Local Exception's tally, plays its arrival page. A saved step can
	# never stand inside the epilogue itself.
	_check(menu._resumable(owned.run_preview) and menu._arrival_for_preview(owned.run_preview), "the survival opens Still Here with its arrival page")
	_check(not menu._resumable({"status": "ready", "mission": MissionState.STILL_HERE_ID, "difficulty": "severe"}), "no saved run stands inside the epilogue")
	_check(not menu._resumable({"status": "awaiting_mission", "mission": MissionState.ID, "difficulty": "severe"}), "nothing awaits Recall Notice")
	menu._onward_pending = true
	var saved_preview: Dictionary = owned.run_preview.duplicate(true)
	owned.run_preview = {"status": "loading"}
	menu._try_onward()
	_check(menu._onward_pending and not menu._launch_pending, "an onward request waits for the saved run preview")
	owned.run_preview = {"status": "failed"}
	owned.state = LocalMatch.State.STOPPING
	menu._try_onward()
	_check(menu._onward_pending and not menu._launch_pending, "an onward request waits for the finished child to stop")
	owned.state = LocalMatch.State.IDLE
	menu._try_onward()
	_check(not menu._onward_pending and not menu._launch_pending and menu._page == "single",
		"a run with nothing to open settles the onward request on Single Player without launching")
	owned.run_preview = saved_preview
	menu._show("single")
	owned.run_preview["body"] = null
	menu._show("single")
	_check(_menu_text(column).contains("Run body is not bound yet") and column.get_node_or_null("ChooseRunBody") == null,
		"pending M19 leaves an unbound body visible without an unavailable selector")
	menu._show("practice")
	var development: OptionButton = column.get_node("DevelopmentMission") as OptionButton
	_check(development.item_count == 20 and development.get_item_text(16) == tr("M18_PROTOTYPE_TITLE") and development.get_item_text(17) == tr("M19_PROTOTYPE_TITLE") and development.get_item_text(18) == tr("M20_PROTOTYPE_TITLE") and development.get_item_text(19) == tr("STILL_HERE_PROTOTYPE_TITLE") and development.get_item_text(4).contains("PORT OF ENTRY")
		and development.get_item_text(5).contains("DECLARED GOODS") and development.get_item_text(6).contains("CUSTODIAN OF RECORD")
		and development.get_item_text(7).contains("PASSENGER MANIFEST") and development.get_item_text(8) == tr("M10_PROTOTYPE_TITLE")
		and development.get_item_text(9) == tr("M11_PROTOTYPE_TITLE") and development.get_item_text(10) == tr("M12_PROTOTYPE_TITLE") and development.get_item_text(11) == tr("M13_PROTOTYPE_TITLE") and development.get_item_text(12) == tr("M14_PROTOTYPE_TITLE") and development.get_item_text(13) == tr("M15_PROTOTYPE_TITLE"), "compact practice selector retains old indices and includes the stadium")
	_check(column.get_node_or_null("DevelopmentMission") != null and _menu_text(column).contains("NO SAVE OVERWRITE"), "M03 development entry states save isolation")
	_check(column.get_node_or_null("LaunchDevelopmentMission") != null, "M04 has a separate labeled development entry")
	var previous_mission: String = owned.mission
	owned.mission = MissionState.M12_ID
	menu._campaign_run_mode = "resume"
	menu._show("launch")
	_check(_menu_text(column).contains(tr("MISSION_M12_TITLE")) and _menu_text(column).contains(tr("M12_LOCAL_STARTING")) and not _menu_text(column).contains(tr("LOCAL_SERVER_STARTING")), "saved M12 launch names and prepares the habitat")
	menu._campaign_run_mode = ""
	menu._show("launch")
	_check(_menu_text(column).contains(tr("M12_PROTOTYPE_TITLE")), "practice M12 launch retains the habitat prototype title")
	owned.mission = previous_mission
	await menu._show("main")
	_check(not _menu_text(menu._column).contains("CONTESTED FREQUENCY") and not _menu_text(menu._column).contains("PORT 6767"),
		"the main menu carries no decorative frequency or port line")
	await menu._show("multi")
	var find_match: Button = column.get_node_or_null("FindMatch") as Button
	var run_match: Button = column.get_node_or_null("RunServer") as Button
	_check(find_match != null and run_match != null and find_match.get_index() < run_match.get_index()
		and find_match.text == tr("JOIN_SECTION").to_upper() and run_match.text == tr("HOST_CREATE").to_upper(),
		"Multiplayer first asks join or run, as two primary choices")
	_check(column.find_child("HostAddress", true, false) == null and column.find_child("SavedList", true, false) == null
		and column.find_child("StartServer", true, false) == null, "the choice page is not a flat list of address and host controls")
	var advisory: Label = column.get_node_or_null("OnlineAdvisory") as Label
	_check(advisory != null and advisory.is_visible_in_tree() and advisory.text == tr("MULTI_ADVISORY") and advisory.get_index() < find_match.get_index(), "online advisory appears before connecting without taking focus")
	var find_note: Label = column.get_node_or_null("FindNote") as Label
	_check(find_note != null and find_note.get_theme_color("font_color") == MenuTheme.MUTED
		and find_match.get_theme_color("font_color") != MenuTheme.MUTED, "choice notes are quieter than the choices they explain")
	_check(column.get_node_or_null("RunningMatch") == null, "an idle menu does not claim a server is running")
	_check(menu.get_viewport().gui_get_focus_owner() == find_match, "the first choice owns focus on arrival")
	find_match.pressed.emit()
	await process_frame
	_check(menu._page == "join" and column.find_child("UseRunningServer", true, false) == null
		and column.find_child("CheckHost", true, false) != null, "Find / join opens the join view; nothing there replaces the address")
	var escape_join: InputEventKey = InputEventKey.new()
	escape_join.physical_keycode = KEY_ESCAPE
	escape_join.pressed = true
	menu._unhandled_input(escape_join)
	await process_frame
	_check(menu._page == "multi" and menu.get_viewport().gui_get_focus_owner() == column.get_node_or_null("FindMatch"),
		"Back from join returns to the choice with Find / join still focused")
	await menu._show("join")
	var typed_join: String = menu._host_edit.text
	menu._host_edit.text = "remote.example:6767"
	menu._host_edit.text_changed.emit("remote.example:6767")
	_check(menu._host_edit.text == "remote.example:6767", "a typed join address stays in the field")
	_check(menu._watch_button.disabled and menu._join_button.disabled and menu._match_line.text == tr("JOIN_CHECK_PROMPT"),
		"an edited address is not the checked one, so Watch and Join wait for a check")
	_check(menu._selected_address.text == tr("JOIN_SELECTED").format({"address": "remote.example:6767"}),
		"the card names the address its actions use")
	await menu._show("host")
	await menu._show("multi")
	await menu._show("join")
	_check(menu._host_edit.text == "remote.example:6767", "a typed join address survives the server page")
	menu._host_edit.text = typed_join
	menu._host_edit.text_changed.emit(typed_join)
	menu._apply_status({"schema_version": 2, "kind": "arena", "map": "Arena Duel", "fighters": 4, "connections": 2})
	_check(menu._match_line.text == "Arena Duel. Arena. 4 fighters. 2 connections.", "a live arena enables the match line")
	_check(not menu._watch_button.disabled and not menu._join_button.disabled, "watch and join stay in the app after a match line")
	menu._apply_status({"schema_version": 2, "kind": "campaign", "map": "Recall Notice", "fighters": 1, "connections": 1})
	_check(menu._match_line.text.begins_with("Recall Notice. Mission."), "a mission host is named as a mission")
	var with_ops: Dictionary = {"schema_version": 2, "kind": "arena", "map": "Tripoint Works", "fighters": 8, "connections": 6, "health": {"status": "degraded", "reasons": ["outbound_drops"]}, "ops": {"version": 1, "tick": {"window": {"p99_ms": 1.5}}}}
	menu._apply_status(with_ops)
	_check(menu._match_line.text == "Tripoint Works. Arena. 8 fighters. 6 connections.", "additive health and ops fields keep the schema 2 match line")
	_check(not menu._join_button.disabled, "operator fields do not close watch or join")
	var versioned: Dictionary = with_ops.duplicate()
	versioned["gameplay_version"] = 1
	menu._apply_status(versioned)
	_check(not menu._watch_button.disabled and not menu._join_button.disabled, "a different advertised version does not block join")
	_check(menu._match_line.text.contains("This server speaks an older version."), "an older server is named")
	_check(not menu._match_line.text.contains("SHA256SUMS.txt"), "an older server does not send this client to the release")
	versioned["gameplay_version"] = 99
	menu._apply_status(versioned)
	var offer: Button = column.find_child("InstallLatest", true, false) as Button
	var offer_note: Label = column.find_child("InstallNote", true, false) as Label
	_check(not menu._watch_button.disabled and not menu._join_button.disabled, "a newer server does not block join")
	_check(menu._match_line.text.contains("Update this client.") and menu._match_line.text.contains("https://github.com/blisspixel/fragr/releases/latest") and menu._match_line.text.contains("SHA256SUMS.txt"), "a newer server names the release and its checksum")
	_check(offer != null and offer.visible and not offer.disabled and offer.text == "INSTALL THE LATEST AND REJOIN", "a newer server offers to install and rejoin")
	_check(offer_note != null and offer_note.visible and offer_note.text == ReleaseInstall.OFFER_NOTE, "the offer says the latest build may still be older")
	_check(menu.get_node_or_null("ReleaseFetch") == null, "the offer does not download until it is chosen")
	_check(column.find_child("ServerActions", true, false).get_index() < offer.get_index() and offer.get_index() < column.find_child("SaveHost", true, false).get_index()
		and menu._selected_card.is_ancestor_of(offer), "the install offer follows Join inside the selected server card")
	versioned["gameplay_version"] = preload("res://scripts/net_client.gd").GAMEPLAY_VERSION
	versioned["geometry_version"] = 9
	menu._apply_status(versioned)
	_check(offer.visible and not menu._watch_button.disabled and not menu._join_button.disabled, "a newer geometry version offers the install and does not block join")
	versioned["gameplay_version"] = 1
	versioned.erase("geometry_version")
	menu._apply_status(versioned)
	_check(not offer.visible and not offer_note.visible, "an older server does not offer an install")
	versioned["gameplay_version"] = preload("res://scripts/net_client.gd").GAMEPLAY_VERSION
	versioned["geometry_version"] = 2
	menu._apply_status(versioned)
	_check(not menu._match_line.text.contains("different version"), "a matching version stays quiet")
	_check(not offer.visible, "a matching version hides the install offer")
	menu._apply_status(with_ops)
	_check(not menu._match_line.text.contains("different version") and not menu._join_button.disabled, "a missing version does not warn or block")
	_check(not offer.visible, "a missing version hides the install offer")
	with_ops["mode"] = "tdm"
	with_ops["mutators"] = ["rail-only"]
	menu._apply_status(with_ops)
	_check(menu._match_line.text.contains(tr("MODE_TDM")) and menu._match_line.text.contains(tr("MUTATOR_RAIL_ONLY")),
		"existing authoritative mode and mutators are visible before joining")
	with_ops["mode"] = "unknown-future-mode"
	menu._apply_status(with_ops)
	_check(menu._watch_button.disabled and menu._join_button.disabled, "unsupported status mode cannot advertise a readable match")
	with_ops["mode"] = "tdm"
	for invalid: Variant in ["8", true, 2.5, -1]:
		with_ops["fighters"] = invalid
		menu._apply_status(with_ops)
		_check(menu._watch_button.disabled and menu._join_button.disabled, "malformed fighter counts do not enable admission controls")
	menu._apply_status({"schema_version": 1, "map": "Arena Duel", "fighters": 1, "connections": 1})
	_check(menu._watch_button.disabled and menu._join_button.disabled, "schema 1 does not open watch or join")
	menu._apply_status(null)
	_check(menu._match_line.text == "This host did not answer.", "a missing host stays on the menu")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_TIMEOUT, 0, "192.168.44.46:6767") == "This host did not answer. Checked 192.168.44.46:6767.", "a timed-out check names the address")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_CANT_CONNECT, 0, "192.168.44.46:6767") == "This host did not answer. Checked 192.168.44.46:6767.", "a refused check names the address")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_BODY_SIZE_LIMIT_EXCEEDED, 0, "192.168.44.46:6767") == "This host answered, but the reply was too large. Checked 192.168.44.46:6767.", "an oversized reply is not a silent host")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_SUCCESS, 503, "192.168.44.46:6767") == "This host was busy. Checked 192.168.44.46:6767.", "a busy host is not a dead host")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_SUCCESS, 200, "192.168.44.46:6767").is_empty(), "a 200 still goes to the match line")
	_check(menu.probe_failure_line(HTTPRequest.RESULT_TIMEOUT, 0, "") == "This host did not answer.", "a failure without an address keeps the plain sentence")
	_check(menu.probe_body_line(null) == "This host did not return a match line.", "a 200 that is not an object is not a silent host")
	_check(menu.probe_body_line(["nope"]) == "This host did not return a match line.", "a 200 array is not a match line")
	_check(menu.probe_body_line({"schema_version": 2}).is_empty(), "an object still goes to the match line")
	_check(column.find_child("SaveHost", true, false) != null and column.get_node_or_null("NearbyList") != null \
		and column.get_node_or_null("SavedList") != null, "join page can save a host and lists nearby and saved ones")
	_check(menu._selected_card.get_parent() == menu._direct_slot and menu._direct_slot.get_index() == column.get_node("AddressRow").get_index() + 1
		and menu._selected_card.is_ancestor_of(menu._watch_button),
		"the typed address's Watch and Join sit directly under Check host")
	menu._host_edit.text = "192.0.2.10"
	menu._host_edit.text_changed.emit("192.0.2.10")
	var save_host: Button = column.find_child("SaveHost", true, false) as Button
	save_host.pressed.emit()
	_check(menu._book.favorites == ["ws://192.0.2.10:6767"], "save stores the typed host")
	var saved_list: VBoxContainer = column.get_node("SavedList") as VBoxContainer
	var use_saved: Button = saved_list.find_child("Use_ws___192_0_2_10_6767", true, false) as Button
	_check(use_saved != null and use_saved.text.contains("WS://192.0.2.10:6767") \
		and use_saved.text.contains(tr("JOIN_NOT_CHECKED").to_upper()), "a saved host is a row until it is checked")
	var line_before: String = menu._match_line.text
	menu._apply_summary("ws://192.0.2.10:6767", "Arena Duel. 4 fighters.")
	_check(use_saved.text.contains("ARENA DUEL") and menu._match_line.text == line_before,
		"a list check updates the row and leaves the join line alone")
	menu._host_edit.text = "192.0.2.11:6767"
	menu._host_edit.text_changed.emit("192.0.2.11:6767")
	use_saved.pressed.emit()
	_check(menu._host_edit.text == "ws://192.0.2.10:6767", "choosing a saved host fills the address")
	_check(menu._selected_card.get_parent() == saved_list and menu._selected_card.get_index() == use_saved.get_parent().get_index() + 1,
		"a chosen server owns the card: its status and Watch and Join sit under its row")
	var card_save: Button = menu._selected_card.find_child("SaveHost", true, false) as Button
	card_save.grab_focus()
	menu._fill_server_lists()
	_check(menu._selected_card.get_parent() == saved_list and is_instance_valid(menu._watch_button),
		"a list rebuild keeps the selected server card and its actions")
	_check(menu.get_viewport().gui_get_focus_owner() == card_save,
		"a list rebuild keeps keyboard focus on the selected card's action")
	card_save.pressed.emit()
	_check(menu.get_viewport().gui_get_focus_owner() == card_save and menu._selected_card.get_parent() == saved_list,
		"saving the selected host from its card keeps focus on Save")
	menu._host_edit.text = "192.0.2.12:6767"
	menu._host_edit.text_changed.emit("192.0.2.12:6767")
	_check(menu._selected_card.get_parent() == menu._direct_slot and menu._watch_button.disabled,
		"typing a different address moves the card back under the field and waits for a check")
	use_saved = saved_list.find_child("Use_ws___192_0_2_10_6767", true, false) as Button
	use_saved.pressed.emit()
	var drop_saved: Button = saved_list.find_child("Drop_ws___192_0_2_10_6767", true, false) as Button
	_check(drop_saved != null, "a saved host can be dropped")
	if drop_saved != null:
		drop_saved.pressed.emit()
	_check(menu._book.favorites.is_empty() and saved_list.find_child("Use_ws___192_0_2_10_6767", true, false) == null,
		"drop removes that host and its row")
	_check(menu._selected_card.get_parent() == menu._direct_slot and is_instance_valid(menu._join_button),
		"dropping the selected row returns its card, not a freed one, under the field")
	menu._lan.append("192.0.2.20:6767")
	menu._fill_server_lists()
	var nearby_list: VBoxContainer = column.get_node("NearbyList") as VBoxContainer
	var hide_nearby: Button = nearby_list.find_child("Hide_192_0_2_20_6767", true, false) as Button
	_check(hide_nearby != null, "a network host can be hidden for this visit")
	if hide_nearby != null:
		hide_nearby.pressed.emit()
	_check(menu._lan.is_empty() and _menu_text(column).contains(tr("JOIN_NEARBY_EMPTY")),
		"hiding the last network host leaves the empty line")
	# A scan that finds nothing settles to its own line, with the scan, the
	# address and Back still usable.
	var scan_button: Button = column.get_node("ScanNetwork") as Button
	scan_button.grab_focus()
	menu._scanning = true
	menu._on_lan_scan_finished()
	_check(menu._lan.is_empty() and _menu_text(column).contains(tr("JOIN_SCAN_EMPTY")) and not scan_button.disabled
		and menu.get_viewport().gui_get_focus_owner() == scan_button and menu._scroll_back.visible
		and menu._host_edit.editable and menu._selected_card.get_parent() == menu._direct_slot,
		"a scan that finds nothing says so and leaves scan, address and Back usable")
	menu._scan_settled = false
	var page_was: String = menu._page
	menu._page = "records"
	menu._on_lan_found("8.8.8.8:6767")
	_check(menu._lan.is_empty() and menu._lan_pending.is_empty(), "a public beacon is not a nearby row")
	menu._on_lan_found("192.168.44.46:6767")
	_check(menu._lan.is_empty() and menu._lan_pending.has("192.168.44.46:6767"), "a private beacon waits for status")
	menu._finish_list("192.168.44.46:6767", tr("JOIN_NO_ANSWER"))
	_check(menu._lan.is_empty() and not menu._lan_pending.has("192.168.44.46:6767"), "an unanswered beacon does not take a row")
	menu._on_lan_found("192.168.44.46:6767")
	menu._finish_list("192.168.44.46:6767", "Arena Duel. 4 fighters.", true)
	_check(menu._lan.size() == 1 and menu._lan[0] == "192.168.44.46:6767", "a confirmed beacon takes a nearby row")
	menu._lan.clear()
	menu._lan_pending.clear()
	menu._list_queue.clear()
	menu._list_current = ""
	menu._page = page_was
	_check(column.get_node_or_null("ScanNetwork") != null, "join page can scan this network")
	menu._remember_played("198.51.100.8")
	_check(not menu._book.recent.is_empty() and menu._book.recent[0] == "ws://198.51.100.8:6767",
		"watch or join remembers that host")
	var played: Button = saved_list.find_child("Use_ws___198_51_100_8_6767", true, false) as Button
	_check(played != null, "a played host is listed on this computer")
	menu._drop_address("198.51.100.8:6767")
	menu._host_edit.text = "not a host"
	menu._host_edit.text_changed.emit("not a host")
	save_host.pressed.emit()
	_check(menu._match_line.text == tr("HOST_INVALID_ADDRESS") and menu._book.favorites.is_empty(),
		"an unreadable address is not saved")
	_check(menu._lan_listen != null, "the join page listens for a beacon")
	await menu._show("main")
	_check(menu._lan_listen == null, "leaving the join page stops the beacon listen")
	menu.queue_free()
	await process_frame
	var pause_menu: PauseMenu = PauseMenu.new()
	root.add_child(pause_menu)
	pause_menu.open()
	await process_frame
	_check(pause_menu.is_open() and not paused, "match menu must keep server snapshots flowing")
	_check(pause_menu._note.text == tr("MENU_LIVE_MATCH"), "arena menu does not say leaving abandons a campaign run")
	pause_menu.close()
	pause_menu.local_campaign = true
	pause_menu.open()
	await process_frame
	_check(pause_menu.is_open() and pause_menu._note.text == tr("MENU_EXIT_SAVES_RUN"), "local campaign menu says exit preserves the run")
	_check(pause_menu._leave_button.text == tr("RUN_EXIT_MENU"), "local campaign action is exit to menu")
	_check(not pause_menu._note.text.contains("Prototype"), "campaign leave note is not a prototype disclaimer")
	pause_menu.close()
	_check(not pause_menu.is_open() and not paused, "closing the menu returns to the live match")
	pause_menu.queue_free()
	await process_frame
	# Exercise the real HUD independently of a network connection.
	var match_scene: Node = load("res://scenes/main.tscn").instantiate()
	var hud: CanvasLayer = match_scene.get_node("HUD")
	match_scene.remove_child(hud)
	match_scene.free()
	root.add_child(hud)
	hud.set_mode("SPECTATING")
	hud.set_fp_juice(true)
	hud.set_fp_weapon("Rail")
	hud.set_vitals(42, 17)
	_check(hud.get_node("Vitals").visible, "spectator eyes show the watched fighter's vitals")
	_check(hud.get_node("Vitals/HealthValue").text == "42", "spectator health is the observed value")
	_check(hud.get_node("Vitals/ArmorValue").text == "17", "spectator armour is the observed value")
	hud.set_fp_juice(false)
	_check(not hud.get_node("Vitals").visible and not hud.get_node("FpWeapon").visible, "chase view clears first-person presentation")
	hud.queue_free()
	await process_frame
	DirAccess.remove_absolute(test_path)
	DirAccess.remove_absolute(test_path + ".servers")
	if _failures == 0:
		print("test_frontend: PASS profile save/cancel, menu pages, live match overlay")
	quit(0 if _failures == 0 else 1)
