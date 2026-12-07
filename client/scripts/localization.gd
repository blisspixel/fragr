extends RefCounted
class_name LocalExceptionLocalization

## Canonical locale catalog, setting validation, system-locale resolution,
## and live TranslationServer application.

const SYSTEM: String = "system"
const FALLBACK: String = "en"

## Supported locales in menu order. Draft catalogs stay marked unreviewed and
## fall back to English for any empty entry.
const LOCALES: Array[Dictionary] = [
	{"code": SYSTEM, "label_key": "SETTINGS_LANGUAGE_SYSTEM", "native": "", "draft": false},
	{"code": "en", "label_key": "", "native": "English", "draft": false},
	{"code": "es", "label_key": "", "native": "Español", "draft": true},
	{"code": "pt_BR", "label_key": "", "native": "Português (Brasil)", "draft": true},
	{"code": "zh_CN", "label_key": "", "native": "简体中文", "draft": true},
]

static func option_codes() -> Array[String]:
	var out: Array[String] = []
	for entry: Dictionary in LOCALES:
		out.append(str(entry["code"]))
	return out

static func available_locales() -> PackedStringArray:
	var out: PackedStringArray = PackedStringArray()
	for entry: Dictionary in LOCALES:
		var code: String = str(entry["code"])
		if code != SYSTEM:
			out.append(code)
	return out

static func option_labels() -> Array[String]:
	var out: Array[String] = []
	for entry: Dictionary in LOCALES:
		var key: String = str(entry["label_key"])
		if not key.is_empty():
			out.append(TranslationServer.translate(key))
		else:
			out.append(str(entry["native"]))
	return out

static func is_draft(code: String) -> bool:
	var normalized: String = normalize_locale(code)
	for entry: Dictionary in LOCALES:
		if str(entry["code"]).to_lower() == normalized.to_lower():
			return bool(entry["draft"])
	return false

static func valid_setting(value: Variant) -> String:
	if not value is String:
		return SYSTEM
	var raw: String = (value as String).strip_edges()
	if raw.is_empty() or raw.to_lower() == SYSTEM:
		return SYSTEM
	var normalized: String = normalize_locale(raw)
	for entry: Dictionary in LOCALES:
		var code: String = str(entry["code"])
		if code != SYSTEM and code.to_lower() == normalized.to_lower():
			return code
	return SYSTEM

## Normalize OS or CLI locale tags (e.g. "pt-BR.UTF-8", "zh-Hans-CN@euro")
## while preserving region and script subtags.
static func normalize_locale(raw: String) -> String:
	var cleaned: String = raw.strip_edges()
	var dot: int = cleaned.find(".")
	if dot >= 0:
		cleaned = cleaned.substr(0, dot)
	var at: int = cleaned.find("@")
	if at >= 0:
		cleaned = cleaned.substr(0, at)
	cleaned = cleaned.replace("-", "_")
	var parts: PackedStringArray = cleaned.split("_", false)
	if parts.is_empty():
		return ""
	var out: PackedStringArray = PackedStringArray()
	for index: int in range(parts.size()):
		var part: String = parts[index]
		if index == 0:
			out.append(part.to_lower())
		elif part.length() == 4:
			out.append(part.left(1).to_upper() + part.substr(1).to_lower())
		elif part.length() == 2 or part.length() == 3:
			out.append(part.to_upper())
		else:
			out.append(part)
	return "_".join(out)

static func _match_available(candidate: String, available: PackedStringArray) -> String:
	var norm: String = normalize_locale(candidate)
	if norm.is_empty():
		return ""
	var lower: String = norm.to_lower()
	for locale: String in available:
		if locale.to_lower() == lower:
			return locale
	var parts: PackedStringArray = norm.split("_", false)
	var lang: String = parts[0]
	# Simplified Chinese script/region mapping; keep Traditional Chinese on fallback
	# rather than serving the wrong script.
	if lang == "zh":
		var simplified: bool = parts.has("Hans") or parts.has("CN") or parts.has("SG")
		var traditional: bool = parts.has("Hant") or parts.has("TW") or parts.has("HK") or parts.has("MO")
		if simplified and not traditional:
			for locale: String in available:
				if locale.to_lower() == "zh_cn":
					return locale
		return ""
	# Direct language match (e.g. "es_MX" -> "es", "en_GB" -> "en").
	for locale: String in available:
		if locale.to_lower() == lang:
			return locale
	# Regional variant fallback for languages shipped with a regional catalog
	# (e.g. bare "pt" -> "pt_BR" when no generic "pt" catalog exists).
	if lang == "pt":
		for locale: String in available:
			if locale.to_lower() == "pt_br":
				return locale
	return ""

## Resolve the active locale from the saved setting and OS locale string.
## Preserves region and script tags so pt_BR and zh_CN survive System resolution.
static func resolve_locale(
	setting: String,
	system_locale: String,
	available: PackedStringArray = available_locales()
) -> String:
	var clean_setting: String = setting.strip_edges()
	if not clean_setting.is_empty() and clean_setting.to_lower() != SYSTEM:
		var chosen: String = _match_available(clean_setting, available)
		return chosen if not chosen.is_empty() else FALLBACK
	var matched: String = _match_available(system_locale, available)
	return matched if not matched.is_empty() else FALLBACK

## Optional command-line override (`--locale es` or `--locale=pt_BR`).
static func cli_locale_override(args: PackedStringArray = PackedStringArray()) -> String:
	var argv: PackedStringArray = args
	if argv.is_empty():
		argv = OS.get_cmdline_user_args()
		if argv.is_empty():
			argv = OS.get_cmdline_args()
	for index: int in range(argv.size()):
		var arg: String = argv[index]
		if arg.begins_with("--locale="):
			return arg.substr("--locale=".length()).strip_edges()
		if arg == "--locale" and index + 1 < argv.size():
			return argv[index + 1].strip_edges()
	return ""

static func apply(setting: String, system_locale: String = "") -> String:
	var override_code: String = cli_locale_override()
	var effective_setting: String = override_code if not override_code.is_empty() else setting
	var os_locale: String = system_locale if not system_locale.is_empty() else OS.get_locale()
	var resolved: String = resolve_locale(effective_setting, os_locale)
	if TranslationServer.get_locale() != resolved:
		TranslationServer.set_locale(resolved)
	return resolved
