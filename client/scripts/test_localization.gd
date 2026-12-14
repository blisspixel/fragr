extends SceneTree

## Headless verification for localization (#607):
## - English catalog uniqueness and POT currency
## - Non-English catalog key parity, empty-fallback behavior, and placeholder match against English msgstr
## - System locale resolution preserving region and script (pt_BR, zh_CN, es, en)
## - Language setting persistence and live menu/HUD refresh without restart
## - Pseudolocalization audit with 30% expansion and keyboard/controller glyph switches

var _failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	_run.call_deferred()

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_localization: " + message)

func _run() -> void:
	var english_by_stem: Dictionary = {}
	var all_english: Dictionary = {}
	_check_english_and_pot(english_by_stem, all_english)
	_check_script_keys(all_english)
	_check_translated_catalogs(english_by_stem)
	_check_locale_resolution()
	await _check_settings_and_live_refresh()
	await _check_pseudolocalization()
	TranslationServer.pseudolocalization_enabled = false
	TranslationServer.set_locale("en")
	await process_frame
	if _failures == 0:
		print("test_localization: PASS catalogs, POT, placeholders, resolution, persistence, live refresh and pseudolocale")
	quit(0 if _failures == 0 else 1)

func _check_english_and_pot(english_by_stem: Dictionary, all_english: Dictionary) -> void:
	for stem: String in PoCatalog.CATALOG_STEMS:
		var path: String = "res://i18n/%s.en.po" % stem
		var parsed: Dictionary = PoCatalog.parse_file(path)
		_check(bool(parsed["ok"]), "parse " + path + ": " + str(parsed["error"]))
		var dups: PackedStringArray = parsed["duplicates"]
		_check(dups.is_empty(), path + " has duplicate keys: " + ", ".join(dups))
		var entries: Dictionary = parsed["entries"]
		for key: String in parsed["order"]:
			_check(not all_english.has(key), "duplicate English key across catalogs: " + key)
			_check(not str(entries[key]).is_empty(), "empty English msgstr for " + key)
			all_english[key] = str(entries[key])
		english_by_stem[stem] = parsed

	var expected_pot: String = PoCatalog.render_pot()
	_check(FileAccess.file_exists("res://i18n/messages.pot"), "res://i18n/messages.pot exists")
	if FileAccess.file_exists("res://i18n/messages.pot"):
		var actual_pot: String = FileAccess.get_file_as_string("res://i18n/messages.pot").replace("\r\n", "\n")
		_check(actual_pot == expected_pot, "res://i18n/messages.pot matches English catalogs (run tools/update_pot.gd)")

func _check_script_keys(all_english: Dictionary) -> void:
	var dir: DirAccess = DirAccess.open("res://scripts")
	_check(dir != null, "open res://scripts")
	if dir == null:
		return
	var rx: RegEx = RegEx.new()
	rx.compile("(?:\\btr|TranslationServer\\.translate)\\(\\s*\"([A-Z0-9_]+)\"\\s*\\)")
	var missing: Array[String] = []
	dir.list_dir_begin()
	var file_name: String = dir.get_next()
	while not file_name.is_empty():
		if file_name.ends_with(".gd") and not file_name.begins_with("test_"):
			var src: String = FileAccess.get_file_as_string("res://scripts/" + file_name)
			for m: RegExMatch in rx.search_all(src):
				var key: String = m.get_string(1)
				if not all_english.has(key) and not missing.has(key):
					missing.append(key)
		file_name = dir.get_next()
	dir.list_dir_end()
	_check(missing.is_empty(), "static tr() keys missing from English catalogs: " + ", ".join(missing))

func _check_translated_catalogs(english_by_stem: Dictionary) -> void:
	var registered: PackedStringArray = ProjectSettings.get_setting("internationalization/locale/translations", PackedStringArray())
	for locale: String in LocalExceptionLocalization.available_locales():
		if locale == "en":
			continue
		for stem: String in PoCatalog.CATALOG_STEMS:
			var path: String = "res://i18n/%s.%s.po" % [stem, locale]
			_check(registered.has(path), "project.godot registers " + path)
			var parsed: Dictionary = PoCatalog.parse_file(path)
			_check(bool(parsed["ok"]), "parse " + path + ": " + str(parsed["error"]))
			if not bool(parsed["ok"]):
				continue
			var dups: PackedStringArray = parsed["duplicates"]
			_check(dups.is_empty(), path + " has duplicate keys: " + ", ".join(dups))
			var en_entries: Dictionary = (english_by_stem[stem] as Dictionary)["entries"]
			var tr_entries: Dictionary = parsed["entries"]
			for key: String in tr_entries:
				_check(en_entries.has(key), path + " has orphan msgid not in English: " + key)
			for key: String in en_entries:
				_check(tr_entries.has(key), path + " is missing English msgid: " + key)
				if not tr_entries.has(key):
					continue
				var tr_val: String = str(tr_entries[key])
				if key.begins_with("MISSION_M") and key.ends_with("_TITLE"):
					_check(not tr_val.strip_edges().is_empty(), path + " needs a localized mission title: " + key)
				if tr_val.is_empty():
					continue
				var en_ph: PackedStringArray = PoCatalog.extract_placeholders(str(en_entries[key]))
				var tr_ph: PackedStringArray = PoCatalog.extract_placeholders(tr_val)
				_check(en_ph == tr_ph, "%s placeholder mismatch on %s: expected %s got %s" % [path, key, str(en_ph), str(tr_ph)])

		# Verify Godot loads translated values and falls back to English for empty entries.
		TranslationServer.set_locale(locale)
		var save_en: String = str((english_by_stem["controls"] as Dictionary)["entries"]["SETTINGS_SAVE"])
		var save_tr: String = TranslationServer.translate("SETTINGS_SAVE")
		_check(save_tr != save_en and save_tr != "SETTINGS_SAVE", "locale " + locale + " translates SETTINGS_SAVE")
		var tip_key: String = (english_by_stem["tips"] as Dictionary)["order"][0]
		var tip_en: String = str((english_by_stem["tips"] as Dictionary)["entries"][tip_key])
		var tip_tr: String = TranslationServer.translate(tip_key)
		_check(tip_tr == tip_en, "locale " + locale + " falls back to English for untranslated " + tip_key)

	TranslationServer.set_locale("en")
	_check(TranslationServer.translate("SETTINGS_SAVE") == "SAVE", "English output unchanged for SETTINGS_SAVE")
	_check(TranslationServer.translate("MENU_SINGLE_PLAYER") == "Single Player", "English output unchanged for MENU_SINGLE_PLAYER")

func _check_locale_resolution() -> void:
	var avail: PackedStringArray = LocalExceptionLocalization.available_locales()
	_check(LocalExceptionLocalization.resolve_locale("system", "en_US", avail) == "en", "system en_US -> en")
	_check(LocalExceptionLocalization.resolve_locale("system", "en-GB.UTF-8", avail) == "en", "system en-GB -> en")
	_check(LocalExceptionLocalization.resolve_locale("system", "es_MX", avail) == "es", "system es_MX -> es")
	_check(LocalExceptionLocalization.resolve_locale("system", "es-ES", avail) == "es", "system es-ES -> es")
	_check(LocalExceptionLocalization.resolve_locale("system", "pt_BR", avail) == "pt_BR", "system pt_BR preserves region -> pt_BR")
	_check(LocalExceptionLocalization.resolve_locale("system", "pt-BR.UTF-8", avail) == "pt_BR", "system pt-BR.UTF-8 -> pt_BR")
	_check(LocalExceptionLocalization.resolve_locale("system", "zh_CN", avail) == "zh_CN", "system zh_CN preserves region -> zh_CN")
	_check(LocalExceptionLocalization.resolve_locale("system", "zh-Hans-CN", avail) == "zh_CN", "system zh-Hans-CN preserves script -> zh_CN")
	_check(LocalExceptionLocalization.resolve_locale("system", "zh_Hans", avail) == "zh_CN", "system zh_Hans -> zh_CN")
	_check(LocalExceptionLocalization.resolve_locale("system", "zh_TW", avail) == "en", "system zh_TW falls back to en rather than wrong script")
	_check(LocalExceptionLocalization.resolve_locale("system", "zh-Hant-HK", avail) == "en", "system zh-Hant-HK falls back to en")
	_check(LocalExceptionLocalization.resolve_locale("system", "fr_FR", avail) == "en", "unshipped system locale falls back to en")
	_check(LocalExceptionLocalization.resolve_locale("pt_BR", "en_US", avail) == "pt_BR", "explicit pt_BR overrides system")
	_check(LocalExceptionLocalization.resolve_locale("zh_CN", "en_US", avail) == "zh_CN", "explicit zh_CN overrides system")
	_check(LocalExceptionLocalization.resolve_locale("es", "en_US", avail) == "es", "explicit es overrides system")
	_check(LocalExceptionLocalization.resolve_locale("en", "es_ES", avail) == "en", "explicit en overrides non-English system")
	_check(LocalExceptionLocalization.valid_setting("pt-br") == "pt_BR", "valid_setting normalizes pt-br")
	_check(LocalExceptionLocalization.valid_setting("zh-cn") == "zh_CN", "valid_setting normalizes zh-cn")
	_check(LocalExceptionLocalization.valid_setting("invalid_xx") == "system", "unknown setting falls back to system")
	_check(LocalExceptionLocalization.cli_locale_override(PackedStringArray(["--locale=es"])) == "es", "CLI --locale=es parsed")
	_check(LocalExceptionLocalization.cli_locale_override(PackedStringArray(["--locale", "pt_BR"])) == "pt_BR", "CLI --locale pt_BR parsed")

func _check_settings_and_live_refresh() -> void:
	var path: String = "user://test-localization-%d.cfg" % OS.get_process_id()
	set_meta("localexception_settings_path", path)
	var prefs: LocalExceptionSettings = LocalExceptionSettings.new(path)
	_check(prefs.language() == "system", "language defaults to system")

	for code: String in ["es", "pt_BR", "zh_CN", "en", "system"]:
		prefs.set_value("accessibility", "language", code)
		_check(prefs.save_to_disk() == OK, "save language " + code)
		var reloaded: LocalExceptionSettings = LocalExceptionSettings.new(path)
		reloaded.load_from_disk()
		_check(reloaded.language() == code, "language persists across restart: " + code)

	# Verify live menu and pause-menu refresh without restarting.
	prefs.set_value("accessibility", "language", "en")
	prefs.save_to_disk()
	prefs.apply()
	var menu: Control = load("res://scenes/boot_menu.tscn").instantiate()
	menu.set("_settings", prefs)
	root.add_child(menu)
	menu._show("settings")
	await process_frame
	var panel: SettingsPanel = menu._root.get_node("SettingsPanel") as SettingsPanel
	panel.show_page("ACCESSIBILITY")
	await process_frame
	var lang_opt: OptionButton = panel.find_child("language", true, false) as OptionButton
	_check(lang_opt != null and lang_opt.item_count == LocalExceptionLocalization.LOCALES.size(), "Settings > Accessibility exposes Language picker")
	var es_idx: int = LocalExceptionLocalization.option_codes().find("es")
	lang_opt.select(es_idx)
	lang_opt.item_selected.emit(es_idx)
	_check(panel._note.text.contains(TranslationServer.translate("SETTINGS_LANGUAGE_DRAFT_NOTE")), "draft language displays draft notice")
	panel.save()
	await process_frame
	prefs.apply()
	await process_frame
	_check(TranslationServer.get_locale() == "es", "saving es switches TranslationServer live")
	var sp_btn: Button = menu._root.get_node("SinglePlayer") as Button
	_check(sp_btn != null and sp_btn.text == TranslationServer.translate("MENU_SINGLE_PLAYER").to_upper(), "boot menu updates to Spanish without restart")
	menu.queue_free()

	var pause: PauseMenu = PauseMenu.new()
	pause.preferences = prefs
	root.add_child(pause)
	pause.open()
	await process_frame
	_check((pause.get("_resume_button") as Button).text == TranslationServer.translate("MENU_RESUME"), "pause menu opens in Spanish")
	TranslationServer.set_locale("pt_BR")
	await process_frame
	_check((pause.get("_resume_button") as Button).text == TranslationServer.translate("MENU_RESUME"), "pause menu refreshes live on locale change")
	pause.close()
	pause.free()

	prefs.set_value("accessibility", "language", "en")
	prefs.save_to_disk()
	prefs.apply()
	DirAccess.remove_absolute(path)

func _is_allowed_literal(text: String) -> bool:
	var t: String = text.strip_edges()
	if t.is_empty():
		return true
	if t.begins_with("["):
		return true
	# Intentional non-translated literals: brand wordmark, pure numbers/units,
	# technical codec names, map proper names, addresses, language endonyms.
	if t in ["FRAGR", "LOCAL EXCEPTION", "FSR 1", "FSR 2", "English", "Español", "Português (Brasil)", "简体中文"]:
		return true
	if t.begins_with("ws://") or t.begins_with("127.0.0.1") or t.contains("127.0.0.1"):
		return true
	if t in ["Central Parking", "Sector 9", "Low Water", "Holdfast Atoll", "Directive 17", "Compliance Yard", "Tripoint Works", "Reclamation Gulch"]:
		return true
	var num_rx: RegEx = RegEx.new()
	num_rx.compile("^[0-9.,:%+\\-/ xXmsFPSHP°#]+$")
	if num_rx.search(t) != null:
		return true
	return false

func _audit_pseudo_tree(node: Node, context: String, offenders: Array[String]) -> void:
	if node is Control and not (node as Control).visible:
		return
	if node is Label:
		var lbl: Label = node as Label
		if lbl.name not in ["Status", "Tick", "PlayerCount", "SelectedAddress", "HostedAddress", "Callsign", "MapChip", "HealthValue", "ArmorValue", "AmmoValue", "ReserveValue", "WeaponLabel"]:
			if not _is_allowed_literal(lbl.text):
				offenders.append(context + " Label:" + lbl.name + "=" + lbl.text.left(60))
	elif node is Button and not (node is OptionButton):
		var btn: Button = node as Button
		if not btn.name.begins_with("bind_") and not _is_allowed_literal(btn.text):
			offenders.append(context + " Button:" + btn.name + "=" + btn.text.left(60))
	for child: Node in node.get_children():
		_audit_pseudo_tree(child, context, offenders)

func _check_pseudolocalization() -> void:
	TranslationServer.set_locale("en")
	ProjectSettings.set_setting("internationalization/pseudolocalization/expansion_ratio", 0.3)
	ProjectSettings.set_setting("internationalization/pseudolocalization/prefix", "[")
	ProjectSettings.set_setting("internationalization/pseudolocalization/suffix", "]")
	ProjectSettings.set_setting("internationalization/pseudolocalization/replace_with_accents", false)
	ProjectSettings.set_setting("internationalization/pseudolocalization/skip_placeholders", true)
	TranslationServer.pseudolocalization_enabled = true
	TranslationServer.reload_pseudolocalization()

	var path: String = "user://test-pseudo-%d.cfg" % OS.get_process_id()
	set_meta("localexception_settings_path", path)
	var prefs: LocalExceptionSettings = LocalExceptionSettings.new(path)
	var offenders: Array[String] = []

	var menu: Control = load("res://scenes/boot_menu.tscn").instantiate()
	menu.set("_settings", prefs)
	root.add_child(menu)
	for page: String in ["main", "multi", "join", "profile", "settings", "host", "benchmark"]:
		menu._show(page)
		await process_frame
		_audit_pseudo_tree(menu, "boot:" + page, offenders)
		if page == "settings":
			var panel: SettingsPanel = menu._root.get_node("SettingsPanel") as SettingsPanel
			for tab: String in SettingsPanel.PAGES:
				panel.show_page(tab)
				await process_frame
				_audit_pseudo_tree(panel, "settings:" + tab, offenders)
				for row: Node in panel._rows.get_children():
					if row is HBoxContainer:
						_check((row as Control).size.x <= panel._scroll.size.x + 1.0,
							"pseudolocale 30% overflow on settings:" + tab + " row " + row.name)
	# Exercise live gamepad glyph change under pseudolocalization.
	var pad_ev: InputEventJoypadButton = InputEventJoypadButton.new()
	pad_ev.pressed = true
	pad_ev.button_index = JOY_BUTTON_A
	InputDevice.note(pad_ev)
	await process_frame
	var key_ev: InputEventKey = InputEventKey.new()
	key_ev.pressed = true
	key_ev.keycode = KEY_W
	InputDevice.note(key_ev)
	await process_frame
	menu.queue_free()
	await process_frame

	var pause: PauseMenu = PauseMenu.new()
	pause.preferences = prefs
	root.add_child(pause)
	pause.open()
	await process_frame
	_audit_pseudo_tree(pause, "pause", offenders)
	pause.close()
	pause.free()

	var game: Node = load("res://scenes/main.tscn").instantiate()
	var hud: CanvasLayer = game.get_node("HUD")
	game.remove_child(hud)
	hud.owner = null
	root.add_child(hud)
	hud.set_process(false)
	hud.set_mode("PLAYING")
	hud.replay_controls_hint()
	await process_frame
	_audit_pseudo_tree(hud, "hud:play", offenders)
	hud.free()
	game.free()

	_check(offenders.is_empty(), "untranslated literals under pseudolocalization: " + " | ".join(offenders))
	DirAccess.remove_absolute(path)
	TranslationServer.pseudolocalization_enabled = false
	TranslationServer.reload_pseudolocalization()
