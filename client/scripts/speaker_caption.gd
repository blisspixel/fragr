class_name SpeakerCaption
extends CanvasLayer

## One spoken line in play: sentence case with its speaker label, low on the
## screen above the HUD strip, never a combat notice banner. Lines queue and
## each holds for a reading time. Presentation only; a server fact decides
## when a line is said.
const LINE_SECONDS: float = 3.6
signal line_said(text: String)

var label: Label
class Line:
	var text: String
	var recording: AudioStream

var voice: AudioStreamPlayer
var _queue: Array[Line] = []
var _left: float = 0.0

func _ready() -> void:
	layer = 4
	label = Label.new()
	label.name = "SpeakerLine"
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.set_anchors_preset(Control.PRESET_BOTTOM_WIDE)
	label.anchor_top = 1.0
	label.anchor_bottom = 1.0
	# Keep the watch legend and radio clear on both sides. Grow wrapped
	# translations upward instead of pushing the last line into the HUD.
	label.anchor_left = 0.5
	label.anchor_right = 0.5
	label.grow_vertical = Control.GROW_DIRECTION_BEGIN
	label.offset_bottom = -312.0
	var backing := StyleBoxFlat.new()
	backing.bg_color = Color(MenuTheme.INK, 0.88)
	backing.content_margin_left = 18.0
	backing.content_margin_right = 18.0
	backing.content_margin_top = 8.0
	backing.content_margin_bottom = 8.0
	label.add_theme_stylebox_override("normal", backing)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	label.add_theme_font_override("font", MenuTheme.FONT)
	label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	label.add_theme_color_override("font_color", MenuTheme.BONE)
	label.add_theme_color_override("font_outline_color", MenuTheme.INK)
	label.add_theme_constant_override("outline_size", 5)
	label.visible = false
	add_child(label)
	voice = AudioStreamPlayer.new()
	voice.bus = &"Voice"
	add_child(voice)

static func recording_for(key: String, locale: String = TranslationServer.get_locale()) -> AudioStream:
	if not key.is_valid_ascii_identifier():
		return null
	var folder: String = LocalExceptionLocalization.resolve_locale(locale, "").to_lower()
	var path: String = "res://assets/audio/lines/%s/%s.mp3" % [folder, key.to_lower()]
	return load(path) as AudioStream if ResourceLoader.exists(path) else null

## Capture text and voice together so a language change cannot split a reply.
func say_keys(keys: Array[String]) -> void:
	for key: String in keys:
		_enqueue(tr(key), recording_for(key))
	_start_if_idle()

## Queue already translated lines.
func say(lines: Array[String]) -> void:
	for line: String in lines:
		_enqueue(line, null)
	_start_if_idle()

func _enqueue(text: String, recording: AudioStream) -> void:
	var line := Line.new()
	line.text = text
	line.recording = recording
	_queue.append(line)
	line_said.emit(text)

func _start_if_idle() -> void:
	if label != null and not label.visible:
		_left = 0.0
		advance(0.0)

func clear() -> void:
	_queue.clear()
	_stop_voice()
	_left = 0.0
	if label != null:
		label.visible = false

func showing() -> String:
	return label.text if label != null and label.visible else ""

func _stop_voice() -> void:
	if voice == null or voice.stream == null:
		return
	if is_inside_tree() and voice.has_stream_playback():
		ClientRetirement.for_tree(get_tree()).track_audio(voice)
	voice.stop()
	voice.stream = null

func advance(delta: float) -> void:
	if label == null:
		return
	_left -= maxf(delta, 0.0)
	if _left > 0.0:
		return
	_stop_voice()
	if _queue.is_empty():
		label.visible = false
		return
	var line: Line = _queue.pop_front()
	label.text = line.text
	var width: float = MenuTheme.FONT.get_string_size(line.text, HORIZONTAL_ALIGNMENT_LEFT, -1, MenuTheme.BODY).x
	var half: float = minf(640.0, ceilf(width * 0.5) + 24.0)
	label.offset_left = -half
	label.offset_right = half
	label.offset_top = label.offset_bottom - 44.0
	label.visible = true
	_left = LINE_SECONDS
	if line.recording != null:
		voice.stream = line.recording
		_left = maxf(LINE_SECONDS, line.recording.get_length() + 0.15)
		voice.play()

func _process(delta: float) -> void:
	if is_finite(delta):
		advance(delta)
