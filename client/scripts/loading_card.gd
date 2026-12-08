extends CanvasLayer
class_name LoadingCard

## The card between deciding to play and playing. It shows the controls and one
## piece of advice from inside the world, of varying quality.
##
## It exists for two reasons. Joining a match used to drop you straight behind a
## gun with no statement of what any key did, which is a hard way to learn a
## control scheme. And a shooter that has a loading screen gets to put something
## in it, which every game worth copying has known since Doom.

signal dismissed
signal return_requested

const HOLD_SECONDS: float = 4.0

var _elapsed: float = 0.0
var _armed: bool = false
var _bar: ProgressBar = null
var _controls: Label = null
var _device_revision: int = -1
var waiting_for_world: bool = false
var failed: bool = false
var _hint: Label
var _return: Button

func begin_loading() -> void:
	waiting_for_world = true
	failed = false
	_elapsed = 0.0
	_armed = false
	_update_waiting()

func finish_loading(show_controls: bool) -> void:
	if not waiting_for_world or failed:
		return
	waiting_for_world = false
	_elapsed = 0.0
	_armed = false
	_update_waiting()
	if not show_controls:
		dismiss()

func show_error(message: String) -> void:
	waiting_for_world = true
	failed = true
	_armed = false
	_update_waiting()
	if _hint != null:
		_hint.text = message.left(200)
	if _return != null:
		_return.visible = true
		MouseCapture.release()
		_focus_return.call_deferred()

func _focus_return() -> void:
	if _return != null and _return.visible and _return.is_inside_tree():
		_return.grab_focus()

func _update_waiting() -> void:
	if _bar != null:
		_bar.visible = not waiting_for_world
	if _hint != null:
		_hint.text = tr("LOADING_WAIT" if waiting_for_world else "LOADING_BEGIN")
	if _return != null:
		_return.visible = failed

func _ready() -> void:
	layer = 90
	process_mode = Node.PROCESS_MODE_ALWAYS
	_build()

func _build() -> void:
	var back: ColorRect = ColorRect.new()
	back.color = MenuTheme.INK
	back.anchor_right = 1.0
	back.anchor_bottom = 1.0
	add_child(back)

	var centre: CenterContainer = CenterContainer.new()
	centre.theme = MenuTheme.build(MenuTheme.Context.GAMEPLAY)
	centre.anchor_right = 1.0
	centre.anchor_bottom = 1.0
	add_child(centre)

	var column: VBoxContainer = VBoxContainer.new()
	column.add_theme_constant_override("separation", 18)
	column.custom_minimum_size = Vector2(760.0, 0.0)
	centre.add_child(column)

	var title: Label = Label.new()
	title.text = str(ProjectSettings.get_setting("application/config/name")).to_upper()
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.add_theme_font_size_override("font_size", MenuTheme.LARGE)
	title.add_theme_font_override("font", MenuTheme.DISPLAY_FONT)
	title.add_theme_color_override("font_color", MenuTheme.BONE)
	column.add_child(title)

	var controls: Label = Label.new()
	_controls = controls
	_device_revision = InputDevice.revision
	controls.text = _controls_text()
	controls.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	controls.add_theme_font_size_override("font_size", MenuTheme.BODY)
	controls.add_theme_color_override("font_color", MenuTheme.BONE)
	column.add_child(controls)

	var rule: ColorRect = ColorRect.new()
	rule.color = MenuTheme.alpha(MenuTheme.EMBER, 0.5)
	rule.custom_minimum_size = Vector2(0.0, 2.0)
	column.add_child(rule)

	var tip: Label = Label.new()
	tip.text = Tips.random_tip()
	tip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	tip.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	tip.custom_minimum_size = Vector2(760.0, 0.0)
	tip.add_theme_font_size_override("font_size", MenuTheme.BODY)
	tip.add_theme_color_override("font_color", MenuTheme.BONE)
	column.add_child(tip)

	_bar = ProgressBar.new()
	_bar.max_value = HOLD_SECONDS
	_bar.value = 0.0
	_bar.show_percentage = false
	_bar.custom_minimum_size = Vector2(0.0, 6.0)
	column.add_child(_bar)

	var hint: Label = Label.new()
	_hint = hint
	hint.text = tr("LOADING_WAIT" if waiting_for_world else "LOADING_BEGIN")
	hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	hint.add_theme_font_size_override("font_size", MenuTheme.BODY)
	hint.add_theme_color_override("font_color", MenuTheme.MUTED)
	column.add_child(hint)
	_return = Button.new()
	_return.text = tr("LOADING_RETURN")
	_return.visible = false
	_return.pressed.connect(func() -> void: return_requested.emit())
	column.add_child(_return)
	_update_waiting()

## The control scheme, in the order a new player needs it, from the live
## bindings of the device in the player's hands.
static func _controls_text() -> String:
	return InputGlyphs.plain(TranslationServer.translate("LOADING_CONTROLS_PAD" if InputDevice.is_gamepad() else "LOADING_CONTROLS_KEYS"))

func _process(delta: float) -> void:
	if _controls != null and _device_revision != InputDevice.revision:
		_device_revision = InputDevice.revision
		_controls.text = _controls_text()
	if waiting_for_world:
		return
	_elapsed += delta
	if _bar != null:
		_bar.value = minf(_elapsed, HOLD_SECONDS)
	# A short arming delay, so the keypress that started the match does not
	# also dismiss the card before anyone has read a word of it.
	if _elapsed > 0.35:
		_armed = true
	if _elapsed >= HOLD_SECONDS:
		dismiss()

func _unhandled_input(event: InputEvent) -> void:
	if failed and event.is_action_pressed("ui_cancel") and not event.is_echo():
		return_requested.emit()
		get_viewport().set_input_as_handled()
		return
	if not _armed:
		return
	var pressed: bool = (
		(event is InputEventKey and (event as InputEventKey).pressed)
		or (event is InputEventMouseButton and (event as InputEventMouseButton).pressed)
		or (event is InputEventJoypadButton and (event as InputEventJoypadButton).pressed)
	)
	if pressed:
		dismiss()
		get_viewport().set_input_as_handled()

func dismiss() -> void:
	if not visible or waiting_for_world:
		return
	visible = false
	dismissed.emit()
	queue_free()
