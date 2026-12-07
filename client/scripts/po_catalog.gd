extends RefCounted
class_name PoCatalog

## Minimal, strict gettext .po / .pot parser and validator for client/i18n.

const ENGLISH_FILES: PackedStringArray = [
	"res://i18n/world.en.po",
	"res://i18n/story.en.po",
	"res://i18n/controls.en.po",
	"res://i18n/match.en.po",
	"res://i18n/tips.en.po",
]

const CATALOG_STEMS: PackedStringArray = ["world", "story", "controls", "match", "tips"]

static func parse_file(path: String) -> Dictionary:
	if not FileAccess.file_exists(path):
		return {"ok": false, "error": "missing file: " + path, "header": "", "entries": {}, "order": PackedStringArray(), "duplicates": PackedStringArray()}
	return parse_text(FileAccess.get_file_as_string(path), path)

static func parse_text(text: String, source_name: String = "<memory>") -> Dictionary:
	var entries: Dictionary = {}
	var order: PackedStringArray = PackedStringArray()
	var duplicates: PackedStringArray = PackedStringArray()
	var header: String = ""
	var state: String = ""
	var has_id: bool = false
	var current_id: String = ""
	var current_str: String = ""
	var lines: PackedStringArray = text.replace("\r\n", "\n").split("\n")
	for raw_line: String in lines:
		var line: String = raw_line.strip_edges()
		if line.is_empty() or line.begins_with("#"):
			if has_id:
				header = _commit_entry(entries, order, duplicates, header, current_id, current_str)
				has_id = false
				current_id = ""
				current_str = ""
				state = ""
			continue
		if line.begins_with("msgid "):
			if has_id:
				header = _commit_entry(entries, order, duplicates, header, current_id, current_str)
			var parsed_id: Variant = _unquote(line.substr(6).strip_edges())
			if parsed_id == null:
				return {"ok": false, "error": source_name + ": bad msgid line: " + line, "header": "", "entries": {}, "order": PackedStringArray(), "duplicates": PackedStringArray()}
			current_id = str(parsed_id)
			current_str = ""
			has_id = true
			state = "id"
		elif line.begins_with("msgstr "):
			var parsed_str: Variant = _unquote(line.substr(7).strip_edges())
			if parsed_str == null:
				return {"ok": false, "error": source_name + ": bad msgstr line: " + line, "header": "", "entries": {}, "order": PackedStringArray(), "duplicates": PackedStringArray()}
			current_str = str(parsed_str)
			state = "str"
		elif line.begins_with("\""):
			var piece: Variant = _unquote(line)
			if piece == null:
				return {"ok": false, "error": source_name + ": bad continuation line: " + line, "header": "", "entries": {}, "order": PackedStringArray(), "duplicates": PackedStringArray()}
			if state == "id":
				current_id += str(piece)
			elif state == "str":
				current_str += str(piece)
			else:
				return {"ok": false, "error": source_name + ": stray string literal: " + line, "header": "", "entries": {}, "order": PackedStringArray(), "duplicates": PackedStringArray()}
	if has_id:
		header = _commit_entry(entries, order, duplicates, header, current_id, current_str)
	return {"ok": true, "error": "", "header": header, "entries": entries, "order": order, "duplicates": duplicates}

static func _commit_entry(
	entries: Dictionary,
	order: PackedStringArray,
	duplicates: PackedStringArray,
	header: String,
	current_id: String,
	current_str: String
) -> String:
	if current_id.is_empty():
		return current_str
	if entries.has(current_id):
		duplicates.append(current_id)
	else:
		order.append(current_id)
	entries[current_id] = current_str
	return header

static func _unquote(quoted: String) -> Variant:
	if quoted.length() < 2 or not quoted.begins_with("\"") or not quoted.ends_with("\""):
		return null
	var inner: String = quoted.substr(1, quoted.length() - 2)
	var out: String = ""
	var index: int = 0
	while index < inner.length():
		var ch: String = inner[index]
		if ch == "\\" and index + 1 < inner.length():
			var next_ch: String = inner[index + 1]
			match next_ch:
				"n":
					out += "\n"
				"t":
					out += "\t"
				"r":
					out += "\r"
				"\"":
					out += "\""
				"\\":
					out += "\\"
				_:
					out += next_ch
			index += 2
		else:
			out += ch
			index += 1
	return out

static func escape_po(text: String) -> String:
	return text.replace("\\", "\\\\").replace("\"", "\\\"").replace("\t", "\\t").replace("\r", "\\r").replace("\n", "\\n")

## Extract format and glyph placeholders (`{token}` and printf `%s`/`%d`/`%f`)
## in sorted order so translated msgstr values can be checked against English.
static func extract_placeholders(text: String) -> PackedStringArray:
	var tokens: Array[String] = []
	var index: int = 0
	var length: int = text.length()
	while index < length:
		var ch: String = text[index]
		if ch == "{":
			if index + 1 < length and text[index + 1] == "{":
				index += 2
				continue
			var close: int = text.find("}", index + 1)
			if close > index + 1:
				var name: String = text.substr(index + 1, close - index - 1)
				if _is_token_name(name):
					tokens.append("{" + name + "}")
					index = close + 1
					continue
		elif ch == "%":
			if index + 1 < length and text[index + 1] == "%":
				index += 2
				continue
			var spec: String = _read_printf(text, index)
			if not spec.is_empty():
				tokens.append(spec)
				index += spec.length()
				continue
		index += 1
	tokens.sort()
	return PackedStringArray(tokens)

static func _is_token_name(name: String) -> bool:
	for index: int in range(name.length()):
		var code: int = name.unicode_at(index)
		var is_alpha: bool = (code >= 65 and code <= 90) or (code >= 97 and code <= 122)
		var is_digit: bool = code >= 48 and code <= 57
		if not is_alpha and not is_digit and code != 95:
			return false
	return not name.is_empty()

static func _read_printf(text: String, start: int) -> String:
	var index: int = start + 1
	var length: int = text.length()
	if index < length and text[index] == ".":
		index += 1
		var digits: int = 0
		while index < length and text.unicode_at(index) >= 48 and text.unicode_at(index) <= 57:
			index += 1
			digits += 1
		if digits == 0:
			return ""
	if index < length and text[index] in ["s", "d", "i", "f"]:
		return text.substr(start, index - start + 1)
	return ""

static func render_pot(english_files: PackedStringArray = ENGLISH_FILES) -> String:
	var lines: PackedStringArray = PackedStringArray()
	lines.append("# Translation template for Fragr: Local Exception.")
	lines.append("# Generated by tools/update_pot.gd from client/i18n/*.en.po.")
	lines.append("msgid \"\"")
	lines.append("msgstr \"\"")
	lines.append("\"Project-Id-Version: Fragr: Local Exception\\n\"")
	lines.append("\"Content-Type: text/plain; charset=UTF-8\\n\"")
	lines.append("\"Content-Transfer-Encoding: 8bit\\n\"")
	for path: String in english_files:
		var parsed: Dictionary = parse_file(path)
		if not bool(parsed["ok"]):
			return ""
		var source_label: String = path.get_file()
		var entries: Dictionary = parsed["entries"]
		var order: PackedStringArray = parsed["order"]
		for key: String in order:
			lines.append("")
			lines.append("#: " + source_label)
			var en_value: String = str(entries[key]).replace("\n", "\\n")
			lines.append("#. EN: " + en_value)
			lines.append("msgid \"" + escape_po(key) + "\"")
			lines.append("msgstr \"\"")
	lines.append("")
	return "\n".join(lines)
