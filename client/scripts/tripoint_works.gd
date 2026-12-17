extends RefCounted

## Surface dressing for the reclamation plant. The server owns every step,
## wall and belt. Derive faces from the same boxes ArenaCover just placed.
## One static colour batch per yard, with no lights, shadows or collision.
const IRON: Color = ArenaHorizon.IRON
const STEEL: Color = ArenaHorizon.ALLOY
const GLASS: Color = ArenaHorizon.GLASS
const PAINT: Color = ArenaHorizon.CERAMIC
const SCALE: Color = ArenaHorizon.OCHRE
const FREIGHT: Color = ArenaHorizon.ENAMEL
const BELT: Color = Color("9b6650")
const WINDOW: Color = Color("99b1af")
const HALF: float = 160.0
const MAX_PARTS: int = 1600

var _frames: Array[Transform3D] = []
var _colours: Array[Color] = []


func build(parent: Node3D, views: Array[MeshInstance3D]) -> void:
	var walls: Array[AABB] = []
	var boxes: Array[AABB] = []
	var cladding: ShaderMaterial = ArenaMaterials.scenery_tile(
		EnvironmentTextures.EARTH + "earth_workshop_patched_steel.png", Color("44575a"))
	cladding.set_shader_parameter("tile_strength", 0.26)
	for view: MeshInstance3D in views:
		var box: AABB = view.transform * view.mesh.get_aabb()
		if not is_zero_approx(box.position.y):
			continue
		if box.size.y >= 9.0 and (absf(box.position.x) == HALF or absf(box.end.x) == HALF \
				or absf(box.position.z) == HALF or absf(box.end.z) == HALF):
			if walls.size() >= 32:
				return
			walls.append(box)
			view.material_override = cladding
		else:
			boxes.append(box)
	var unit: BoxMesh = BoxMesh.new()
	var paint: StandardMaterial3D = StandardMaterial3D.new()
	paint.vertex_color_use_as_albedo = true
	paint.roughness = 1.0
	unit.material = paint
	for yard: Color in [SCALE, FREIGHT, BELT]:
		for box: AABB in boxes:
			if _frames.size() < MAX_PARTS and _yard(box.get_center()) == yard:
				_equipment(box, yard)
		for wall: AABB in walls:
			if _frames.size() < MAX_PARTS and _yard(wall.get_center()) == yard:
				_factory(wall, walls, yard)
		if not _frames.is_empty():
			_submit(parent, unit, "Receiving" if yard == SCALE else ("Dispatch" if yard == FREIGHT else "Sorting"))


func _yard(point: Vector3) -> Color:
	if point.z >= 50.0:
		return BELT
	return SCALE if point.x < 0.0 else FREIGHT


func _submit(parent: Node3D, unit: BoxMesh, title: String) -> void:
	var batch: MultiMesh = MultiMesh.new()
	batch.transform_format = MultiMesh.TRANSFORM_3D
	batch.use_colors = true
	batch.mesh = unit
	batch.instance_count = _frames.size()
	for i: int in range(_frames.size()):
		batch.set_instance_transform(i, _frames[i])
		batch.set_instance_color(i, _colours[i].srgb_to_linear())
	var station: MultiMeshInstance3D = MultiMeshInstance3D.new()
	station.name = title
	station.multimesh = batch
	station.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(station)
	_frames.clear()
	_colours.clear()


func _part(at: Vector3, size: Vector3, colour: Color) -> void:
	if _frames.size() >= MAX_PARTS:
		return
	_frames.append(Transform3D(Basis.from_scale(size), at))
	_colours.append(colour)


## The long elevations step back at the yards. Trim the returns to the
## neighbouring building so even narrow alley walls keep whole windows.
func _factory(box: AABB, walls: Array[AABB], stripe: Color) -> void:
	var lo: Vector3 = box.position
	var hi: Vector3 = box.end
	var near_z: float = lo.z
	var far_z: float = hi.z
	# The north and south end blocks meet both side wings.
	for cap: AABB in walls:
		if cap.position.x != hi.x and cap.end.x != lo.x:
			continue
		if cap.position.z == -HALF and lo.z == -HALF:
			near_z = cap.end.z
		if cap.end.z == HALF and hi.z == HALF:
			far_z = cap.position.z
	if lo.x == -HALF:
		_facade(Vector3(hi.x, 0, near_z), Vector3.BACK, Vector3.RIGHT, far_z - near_z, hi.y, stripe)
	elif hi.x == HALF:
		_facade(Vector3(lo.x, 0, near_z), Vector3.BACK, Vector3.LEFT, far_z - near_z, hi.y, stripe)
	for side: Vector3 in [Vector3.FORWARD, Vector3.BACK]:
		var z: float = lo.z if side.z < 0 else hi.z
		if absf(z) == HALF:
			continue
		var left: float = lo.x
		var right: float = hi.x
		for other: AABB in walls:
			if (other.end.z if side.z < 0 else other.position.z) != z:
				continue
			if other.position.x <= left:
				left = maxf(left, other.end.x)
			if other.end.x >= right:
				right = minf(right, other.position.x)
		_facade(Vector3(left, 0, z), Vector3.RIGHT, side, right - left, hi.y, stripe)


## Dark kickplate, process stripe, two storeys of clerestory glass and a
## deep roof fascia. Stagger occupied bays rather than lighting a whole row.
func _facade(origin: Vector3, along: Vector3, normal: Vector3, width: float, height: float, stripe: Color) -> void:
	if width < 4.0 or _frames.size() >= MAX_PARTS:
		return
	var centre: Vector3 = origin + along * (width / 2.0)
	var plate: Vector3 = along * (width - 0.18) + normal.abs() * 0.07
	_part(centre + Vector3.UP * 0.58, plate + Vector3.UP * 1.1, IRON)
	_part(centre + Vector3.UP * 3.65, plate + Vector3.UP * 0.64, stripe)
	_part(centre + Vector3.UP * (height - 0.5), plate + Vector3.UP * 0.9, IRON)
	var count: int = clampi(floori(width / 6.0), 1, 54)
	var pitch: float = width / count
	var rows: int = clampi(floori((height - 4.0) / 3.5), 1, 4)
	var spacing: float = (height - 5.0) / rows
	for row: int in range(rows):
		var y: float = height - 1.0 - spacing * (row + 0.5)
		_part(centre + Vector3.UP * (y - 1.2), plate + Vector3.UP * 0.22, IRON)
		_part(centre + Vector3.UP * y, plate + Vector3.UP * 1.95, GLASS)
		for i: int in range(count):
			var bay: Vector3 = origin + along * ((i + 0.5) * pitch) + Vector3.UP * y
			var tint: Color = ArenaHorizon.BRASS if (row * 3 + i) % 7 == 2 else WINDOW
			_part(bay + normal * 0.063, along * (pitch - 0.85) + Vector3.UP * 1.51 + normal.abs() * 0.055, tint)
			_part(bay + normal * 0.11, along * 0.18 + Vector3.UP * 1.68 + normal.abs() * 0.06, IRON)
	for i: int in range(count):
		var rib: Vector3 = origin + along * (pitch * i + 0.15)
		_part(rib + Vector3.UP * (height / 2.0), along * 0.3 + Vector3.UP * (height - 0.1) + normal.abs() * 0.25, STEEL)
		if i % 3 == 1:
			var door: Vector3 = rib + along * (pitch / 2.0) + Vector3.UP * 1.61
			_part(door + normal * 0.055, along * 3.7 + Vector3.UP * 3.16 + normal.abs() * 0.08, GLASS)
			for slat: int in range(6):
				_part(door + normal * 0.11 + Vector3.UP * (slat - 2.5) * 0.47,
					along * 3.28 + Vector3.UP * 0.4 + normal.abs() * 0.065, STEEL)


func _equipment(box: AABB, yard: Color) -> void:
	var c: Vector3 = box.get_center()
	var s: Vector3 = box.size
	if s.is_equal_approx(Vector3(18, 1.5, 10)) and c.is_equal_approx(Vector3(-56, 0.75, -59)):
		_scale(box)
	elif yard == BELT and absf(c.x) == 12.0 and s.x == 6.0 and s.y == 2.5 and s.z >= 10.0:
		_conveyor(box)
	elif yard == FREIGHT and c.x == 64.0 and c.z == -67.0 and s.x == 14.0:
		_dispatch()
		_trailer(box, FREIGHT)
	elif s.y >= 5.5 and s.y <= 8.0 and minf(s.x, s.z) >= 5.0:
		_tower(box, yard)
	elif s.y >= 3.0 and s.y <= 4.0 and s.x >= 10.0 and s.z >= 4.0:
		_trailer(box, yard)


func _scale(box: AABB) -> void:
	var deck: Vector3 = box.get_center() + Vector3.UP * (box.size.y / 2.0)
	for side: float in [-1.0, 1.0]:
		_part(deck + Vector3.BACK * 3.9 * side, Vector3(17.88, 0.03, 0.28), SCALE)
		var rail: Vector3 = deck + Vector3.BACK * 1.43 * side
		_part(rail, Vector3(17.88, 0.03, 1.25), IRON)
		for mark: int in range(18):
			_part(rail + Vector3(mark - 8.5, 0.022, 0), Vector3(0.77, 0.018, 1.05), STEEL)
		_part(deck + Vector3(0, -0.3, side * 5), Vector3(17.88, 0.44, 0.08), SCALE)
	for mark: int in range(9):
		_part(deck + Vector3(mark * 2 - 8, 0, 0), Vector3(0.2, 0.03, 0.52), PAINT)


## Two stop lines face the open transfer lane between offset trailers.
func _dispatch() -> void:
	for side: float in [-1.0, 1.0]:
		_part(Vector3(55, 0, -59 + side * 3.0), Vector3(30, 0.03, 0.19), FREIGHT)
		_part(Vector3(55 + side * 13, 0, -59), Vector3(0.48, 0.03, 5.3), PAINT)
		for mark: int in range(5):
			_part(Vector3(55 + side * (mark * 2 + 3), 0, -59), Vector3(1.0, 0.03, 0.24), PAINT)


func _conveyor(box: AABB) -> void:
	var deck: Vector3 = box.get_center() + Vector3.UP * (box.size.y / 2.0)
	var run: float = minf(box.size.z, 32.0)
	_part(deck, Vector3(4.6, 0.04, run - 0.12), IRON)
	for step: int in range(int(run)):
		_part(deck + Vector3(0, 0.03, step + 0.5 - run / 2), Vector3(4.45, 0.035, 0.46), STEEL)
	for side: float in [-1.0, 1.0]:
		_part(deck + Vector3(side * 2.65, 0, 0), Vector3(0.32, 0.04, run - 0.12), SCALE)
		_part(deck + Vector3(side * 3, -0.45, 0), Vector3(0.09, 0.55, run - 0.12), BELT)
		for i: int in range(int(run / 2)):
			_part(deck + Vector3(side * 3, -1.25, 2 * i + 1 - run / 2), Vector3(0.18, 2.4, 0.31), STEEL)


func _tower(box: AABB, yard: Color) -> void:
	var c: Vector3 = box.get_center()
	var s: Vector3 = box.size
	for side: float in [-1.0, 1.0]:
		var x: float = side * s.x / 2.0
		var z: float = side * s.z / 2.0
		_part(c + Vector3(0, -0.17 * s.y, z), Vector3(s.x - 0.12, 0.65, 0.08), yard)
		_part(c + Vector3(x, -0.17 * s.y, 0), Vector3(0.08, 0.65, s.z - 0.12), yard)
		_part(c + Vector3(0, 0.19 * s.y, z), Vector3(s.x - 0.9, 1.64, 0.08), GLASS)
		_part(c + Vector3(x, 0.19 * s.y, 0), Vector3(0.08, 1.64, s.z - 0.9), GLASS)
		for end: float in [-1.0, 1.0]:
			_part(c + Vector3(x, 0, end * z), Vector3(0.24, s.y - 0.1, 0.24), STEEL)
			_part(c + Vector3(end * s.x * 0.21, s.y * 0.19, z + side * 0.065),
				Vector3(s.x * 0.31, 1.23, 0.07), WINDOW)


func _trailer(box: AABB, yard: Color) -> void:
	var c: Vector3 = box.get_center()
	var s: Vector3 = box.size
	for side: float in [-1.0, 1.0]:
		var face: Vector3 = c + Vector3.BACK * (side * s.z / 2.0)
		_part(face + Vector3.UP * (s.y / 2.0 - 0.5), Vector3(s.x - 0.12, 0.55, 0.07), yard)
		for i: int in range(mini(int(s.x / 2), 32)):
			_part(face + Vector3(i * 2 + 1 - s.x / 2, 0, 0), Vector3(0.17, s.y - 0.1, 0.16), STEEL)
		_part(c + Vector3.RIGHT * side * s.x / 2, Vector3(0.1, s.y - 0.35, s.z - 0.35), IRON)
		for end: float in [-1.0, 1.0]:
			_part(c + Vector3(side * (s.x / 2 + 0.08), 0, end * 0.35), Vector3(0.065, s.y - 0.58, 0.14), PAINT)
