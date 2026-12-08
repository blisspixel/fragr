class_name DeathCard
extends Control
## The joined player's death indication (#441): who or what, the camera's
## actual perspective, and the server's respawn countdown. One plate below
## the aim point, where the hidden crosshair was, never over the result card.
## Under the headline, the recap (#528) says how and from where, what the
## killer has left, and the damage this life took and from whom.

## Fraction of the view height from the top where the plate's top sits.
const TOP_FRACTION: float = 0.56
## Wide enough for "FRAGGED BY" and a 16-character callsign on one line at
## the large pixel size; wrapping is the fallback for longer names.
const PLATE_WIDTH: float = 960.0
## In a teammate's seat the plate drops below their aim point and narrows,
## so the fight being watched stays clear.
const SEAT_TOP_FRACTION: float = 0.70
const SEAT_PLATE_WIDTH: float = 720.0

var _plate: PanelContainer
var _headline: Label
## The recap (#528): how and from where, then the damage this life took.
var _recap: Label
var _taken: Label
var _detail: Label
var _timing: Label
## The found weapons this life took with it. Hidden when nothing was lost.
var _loss: Label
var _seat: bool = false


func _ready() -> void:
	name = "DeathCard"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_plate = PanelContainer.new()
	_plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_plate.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.alpha(MenuTheme.INK, 0.86), MenuTheme.BORDER))
	add_child(_plate)
	var rows: VBoxContainer = VBoxContainer.new()
	rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rows.alignment = BoxContainer.ALIGNMENT_CENTER
	_plate.add_child(rows)
	_headline = _line(MenuTheme.LARGE, MenuTheme.DANGER)
	_headline.name = "Headline"
	rows.add_child(_headline)
	_recap = _line(MenuTheme.BODY, MenuTheme.BONE)
	_recap.name = "Recap"
	_recap.visible = false
	rows.add_child(_recap)
	_taken = _line(MenuTheme.BODY, MenuTheme.BONE)
	_taken.name = "Taken"
	_taken.visible = false
	rows.add_child(_taken)
	_detail = _line(MenuTheme.BODY, MenuTheme.BONE)
	_detail.name = "Detail"
	rows.add_child(_detail)
	_timing = _line(MenuTheme.BODY, MenuTheme.EMBER)
	_timing.name = "Timing"
	rows.add_child(_timing)
	_loss = _line(MenuTheme.PIXEL_SIZES[0], MenuTheme.MUTED)
	_loss.name = "Loss"
	_loss.visible = false
	rows.add_child(_loss)
	_plate.resized.connect(_place)
	resized.connect(_place)
	visible = false


## Every line is the HUD's pixel type; the headline is the large size.
func _line(size: int, colour: Color) -> Label:
	var label: Label = Label.new()
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	MenuTheme.pixel_text(label, size, colour, 4)
	return label


## Show cause, view and timing, then what was lost when a fourth line names
## it; anything shorter hides the card.
func present(lines: PackedStringArray, seat: bool = false, recap: PackedStringArray = PackedStringArray()) -> void:
	if lines.size() < 3:
		clear()
		return
	_seat = seat
	_headline.text = lines[0]
	_detail.text = lines[1]
	_timing.text = lines[2]
	_loss.text = lines[3] if lines.size() > 3 else ""
	_loss.visible = not _loss.text.is_empty()
	visible = true
	_recap.text = recap[0] if recap.size() > 0 else ""
	_taken.text = recap[1] if recap.size() > 1 else ""
	_recap.visible = not _recap.text.is_empty()
	_taken.visible = not _taken.text.is_empty()
	_place()


func seated() -> bool:
	return visible and _seat


func clear() -> void:
	visible = false
	_seat = false
	if _headline != null:
		_headline.text = ""
		_detail.text = ""
		_timing.text = ""
		_loss.text = ""
		_loss.visible = false
		_recap.text = ""
		_taken.text = ""
		_recap.visible = false
		_taken.visible = false

func headline() -> String:
	return _headline.text if _headline != null else ""


func recap() -> String:
	return _recap.text if _recap != null else ""


func taken() -> String:
	return _taken.text if _taken != null else ""


func detail() -> String:
	return _detail.text if _detail != null else ""


func timing() -> String:
	return _timing.text if _timing != null else ""


func loss() -> String:
	return _loss.text if _loss != null else ""


func plate_rect() -> Rect2:
	return _plate.get_global_rect() if _plate != null else Rect2()


func _place() -> void:
	if _plate == null:
		return
	var view: Vector2 = size
	var width: float = minf(SEAT_PLATE_WIDTH if _seat else PLATE_WIDTH, maxf(view.x - 32.0, 0.0))
	# Wrapped labels measure their height from a known width, not from zero.
	var text_width: float = maxf(64.0, width - 32.0)
	_headline.custom_minimum_size.x = text_width
	_detail.custom_minimum_size.x = text_width
	_timing.custom_minimum_size.x = text_width
	_loss.custom_minimum_size.x = text_width
	_recap.custom_minimum_size.x = text_width
	_taken.custom_minimum_size.x = text_width
	_plate.size = Vector2(width, _plate.get_combined_minimum_size().y)
	var desired_y: float = roundf(view.y * (SEAT_TOP_FRACTION if _seat else TOP_FRACTION))
	var clamped_y: float = clampf(desired_y, 16.0, maxf(16.0, view.y - _plate.size.y - 16.0))
	_plate.position = Vector2(roundf((view.x - _plate.size.x) * 0.5), clamped_y)
