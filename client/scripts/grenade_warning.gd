class_name GrenadeWarning
extends Control

## Directional HUD warning for live grenades within danger range. Presentation
## only: reads the server's filtered `snapshot.grenades` list without inventing
## occluded threats. Pixel-snapped geometry, no tilted text.
const MAX_RANGE: float = 6.5
const CRITICAL_RANGE: float = 4.2
const URGENT_FUSE_TICKS: int = 15
const MAX_MARKS: int = 3
const PIXEL: float = 4.0

var entries: Array[Dictionary] = []
var view_basis: Basis = Basis.IDENTITY
var reduced_motion: bool = false
var _elapsed: float = 0.0


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	reset()


func reset() -> void:
	entries.clear()
	_elapsed = 0.0
	visible = false
	queue_redraw()


## Extract the closest live grenades within MAX_RANGE of `viewer_pos`.
func apply_snapshot(snapshot: Dictionary, viewer_pos: Vector3, basis: Basis, active: bool) -> void:
	if not active or not viewer_pos.is_finite() or not basis.is_finite():
		reset()
		return
	view_basis = basis
	entries.clear()
	var raw: Variant = snapshot.get("grenades")
	if not raw is Array:
		visible = false
		queue_redraw()
		return
	var found: Array[Dictionary] = []
	for item: Variant in raw:
		if not item is Dictionary:
			continue
		var pos_raw: Variant = (item as Dictionary).get("position")
		if not pos_raw is Array or (pos_raw as Array).size() != 3:
			continue
		var coords: Array = pos_raw as Array
		if not ((coords[0] is int or coords[0] is float)
				and (coords[1] is int or coords[1] is float)
				and (coords[2] is int or coords[2] is float)):
			continue
		var gpos: Vector3 = Vector3(float(coords[0]), float(coords[1]), float(coords[2]))
		if not gpos.is_finite():
			continue
		var delta_vec: Vector3 = gpos - viewer_pos
		var dist: float = delta_vec.length()
		if dist > MAX_RANGE:
			continue
		var fuse_raw: Variant = (item as Dictionary).get("fuse_ticks", 0)
		var fuse_ticks: int = int(fuse_raw) if (fuse_raw is int or fuse_raw is float) else 0
		var horiz: Vector3 = Vector3(delta_vec.x, 0.0, delta_vec.z)
		var underfoot: bool = horiz.length_squared() < 0.0225
		found.append({
			"direction": horiz.normalized() if not underfoot else Vector3.ZERO,
			"distance": dist,
			"fuse_ticks": maxi(fuse_ticks, 0),
			"underfoot": underfoot,
		})
	found.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return float(a["distance"]) < float(b["distance"])
	)
	for i: int in range(mini(found.size(), MAX_MARKS)):
		entries.append(found[i])
	visible = not entries.is_empty()
	queue_redraw()


func advance(delta: float, basis: Basis, is_reduced_motion: bool) -> void:
	reduced_motion = is_reduced_motion
	if not visible or not is_finite(delta) or delta < 0.0:
		return
	if basis.is_finite():
		view_basis = basis
	_elapsed += delta
	queue_redraw()


func _draw() -> void:
	if entries.is_empty():
		return
	var viewport_size: Vector2 = get_viewport_rect().size
	if viewport_size.x <= 0.0 or viewport_size.y <= 0.0:
		viewport_size = Vector2(1280.0, 720.0)
	var centre: Vector2 = viewport_size * 0.5
	var radius: Vector2 = viewport_size * Vector2(0.28, 0.26)
	for entry: Dictionary in entries:
		var dist: float = float(entry["distance"])
		var fuse: int = int(entry["fuse_ticks"])
		var urgent: bool = fuse <= URGENT_FUSE_TICKS
		var critical: bool = dist <= CRITICAL_RANGE or urgent
		if urgent and not reduced_motion and fmod(_elapsed * 8.0, 2.0) >= 1.0:
			continue
		var strength: float = clampf(1.0 - (dist / MAX_RANGE) * 0.45, 0.55, 1.0)
		var fill_col: Color = MenuTheme.DANGER if critical else MenuTheme.EMBER
		var point: Vector2
		var dir2: Vector2
		if bool(entry["underfoot"]):
			dir2 = Vector2(0.0, 1.0)
			point = (centre + Vector2(0.0, radius.y * 0.55)).snapped(Vector2.ONE * PIXEL)
		else:
			var bearing: float = DamageBearing.angle(entry["direction"] as Vector3, view_basis)
			if not is_finite(bearing):
				continue
			dir2 = Vector2(sin(bearing), -cos(bearing))
			point = (centre + dir2 * radius).snapped(Vector2.ONE * PIXEL)
		# Crisp pixel-snapped grenade body + directional pointer tip.
		var outline: Color = MenuTheme.alpha(MenuTheme.INK, 0.9 * strength)
		var body: Color = MenuTheme.alpha(fill_col, 0.95 * strength)
		var core: Color = MenuTheme.alpha(MenuTheme.BONE, 0.95 * strength)
		var tip: Vector2 = (point + dir2 * (PIXEL * 3.0)).snapped(Vector2.ONE * PIXEL)
		draw_rect(Rect2(point - Vector2.ONE * (PIXEL * 2.0), Vector2.ONE * (PIXEL * 4.0)), outline)
		draw_rect(Rect2(point - Vector2.ONE * PIXEL, Vector2.ONE * (PIXEL * 2.0)), body)
		draw_rect(Rect2(point - Vector2.ONE * (PIXEL * 0.5), Vector2.ONE * PIXEL), core)
		draw_rect(Rect2(tip - Vector2.ONE * PIXEL, Vector2.ONE * (PIXEL * 2.0)), outline)
		draw_rect(Rect2(tip - Vector2.ONE * (PIXEL * 0.5), Vector2.ONE * PIXEL), body)
