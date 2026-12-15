class_name ArenaHorizon
extends RefCounted

## Each elevation is one static batch. Local +Z faces the match. Keep parts
## behind the boundary, with no physics, shadow, animation or light nodes.
const IRON: Color = Color("26343d")
const ALLOY: Color = Color("718284")
const CERAMIC: Color = Color("d5ceaa")
const GLASS: Color = Color("18272f")
const OCHRE: Color = Color("c57939")
const BRASS: Color = Color("edb85b")
const ENAMEL: Color = Color("628c83")
var _frames: Array[Transform3D] = []
var _paints: Array[Color] = []


func build(parent: Node3D, map_id: int, half: float) -> void:
	var unit: BoxMesh = BoxMesh.new()
	var paint: StandardMaterial3D = StandardMaterial3D.new()
	paint.vertex_color_use_as_albedo = true
	paint.roughness = 1.0
	unit.material = paint
	for side: int in range(4):
		match map_id:
			3: _grid(side)
			4: _interchange(side)
			5: _quarry(side)
			6: _plant(side)
			7: _coast(side)
		if _frames.is_empty():
			continue
		var batch: MultiMesh = MultiMesh.new()
		batch.transform_format = MultiMesh.TRANSFORM_3D
		batch.use_colors = true
		batch.mesh = unit
		batch.instance_count = _frames.size()
		for i: int in range(_frames.size()):
			batch.set_instance_transform(i, _frames[i])
			batch.set_instance_color(i, _paints[i].srgb_to_linear())
		var elevation: MultiMeshInstance3D = MultiMeshInstance3D.new()
		elevation.name = "Horizon%d" % side
		elevation.multimesh = batch
		elevation.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		elevation.rotation.y = side * PI * 0.5
		elevation.position = elevation.basis * Vector3(0, 0, -half - (45.0 if map_id == 7 else 22.0))
		parent.add_child(elevation)
		_frames.clear()
		_paints.clear()


func _block(x: float, y: float, w: float, h: float, depth: float, color: Color, z: float = 0.0, angle: float = 0.0) -> void:
	_frames.append(Transform3D(Basis(Vector3.BACK, angle) * Basis.from_scale(Vector3(w, h, depth)), Vector3(x, y, z)))
	_paints.append(color)


func _beam(a: Vector2, b: Vector2, width: float, color: Color, z: float = 0.0) -> void:
	var mid: Vector2 = (a + b) * 0.5
	_block(mid.x, mid.y, a.distance_to(b), width, width, color, z, (b - a).angle())


func _shed(x: float, h: float, w: float, trim: Color) -> void:
	_block(x, h / 2, w, h, 14, IRON)
	_block(x, h, w + 2, 1, 16, trim)
	_block(x, h - 3, w - 2, 2, 0.4, GLASS, 7.1)
	for i: int in range(1, int(w / 4)):
		_block(x - w / 2 + 4 * i, h - 3, 2.5, 1.2, 0.4, BRASS if i % 4 != 1 else ALLOY, 7.4)


## A pair of open lattice pylons carry the lines past the transformer bowl.
## On the return route the porcelain bushings are much lower than the pylons.
func _grid(side: int) -> void:
	if side % 2 == 0:
		var top: float = 42 if side == 0 else 32
		for x: float in [-46, 46]:
			for sign_x: float in [-1, 1]:
				_beam(Vector2(x + sign_x * 7, 0), Vector2(x + sign_x, top + 4), 1.4, IRON)
				for level: int in range(4):
					var y: float = top * level / 4
					var span: float = 7 - level * 1.35
					_beam(Vector2(x - span * sign_x, y), Vector2(x + (span - 1.35) * sign_x, y + top / 4), 0.8, ALLOY)
			for y: float in [top, top - 8]:
				_block(x, y, 24, 1.5, 3, IRON)
				for offset: float in [-10, 10]:
					_block(x + offset, y - 2, 1.2, 3.5, 1.2, CERAMIC)
		for y: float in [top - 4, top - 12]:
			var last: Vector2 = Vector2(-36, y)
			for step: int in range(1, 9):
				var t: float = step / 8.0
				var point: Vector2 = Vector2(-36 + 72 * t, y - 24 * t * (1 - t))
				_beam(last, point, 0.38, IRON)
				last = point
		_shed(0, 14, 46, ENAMEL)
	elif side == 3:
		# Control room above the cable trench, with two aerials.
		_shed(-20, 16, 64, ALLOY)
		_shed(23, 27, 26, ENAMEL)
		_block(23, 28, 30, 1.2, 17, CERAMIC)
		for x: float in [17, 21]:
			_block(x, 34, 0.7, 12, 0.7, IRON)
		_block(21, 36, 6, 0.6, 1, IRON)
	else:
		for x: float in [-31, 0, 31]:
			_shed(x, 18, 26, ENAMEL)
			for offset: float in [-8, 0, 8]:
				_block(x + offset, 23, 2, 10, 2, IRON)
				for y: float in [20, 22, 24, 26]:
					_block(x + offset, y, 4, 0.9, 4, CERAMIC)


## High viaduct. The sawtooth roofs meet the line at right angles.
func _interchange(side: int) -> void:
	if side == 3:
		_shed(-36, 19, 64, OCHRE)
		_shed(42, 16, 61, OCHRE)
		_shed(4, 38, 17, CERAMIC)
		_block(4, 30, 12, 12, 1, GLASS, 7.4)
		# The shift clock above the public entrance.
		for i: int in range(12):
			var tick: Vector2 = Vector2.from_angle(i * TAU / 12.0) * 5
			_block(4 + tick.x, 30 + tick.y, 0.85, 0.85, 0.6, CERAMIC, 8)
		_beam(Vector2(4, 30), Vector2(7, 33), 0.75, CERAMIC, 8)
		_beam(Vector2(4, 30), Vector2(1, 31), 1, BRASS, 8)
		return
	if side % 2 == 1:
		for i: int in range(-3, 4):
			var x: float = i * 24
			_shed(x, 18, 24, ALLOY)
			_beam(Vector2(x - 12, 18), Vector2(x + 11, 28), 2, IRON)
			_block(x + 11, 23, 2, 10, 6, CERAMIC)
			_block(x + 6, 21, 7, 5, 6, ENAMEL)
		return
	for x: float in [-84, -42, 0, 42, 84]:
		_block(x, 9, 4, 18, 6, ALLOY)
		for sign_x: float in [-1, 1]:
			_beam(Vector2(x, 10), Vector2(x + sign_x * 9, 18), 3, ALLOY)
	_block(0, 18, 224, 3, 10, IRON)
	_block(0, 19, 224, 0.7, 11, OCHRE)
	for x: float in [-110, 110]:
		_shed(x, 30, 24, ALLOY)
	if side == 2:
		# The return track is empty. Two signal masts face the switch.
		for x: float in [-30, 32]:
			_block(x, 25, 1, 12, 1, IRON)
			_block(x, 31, 4, 7, 2, GLASS)
			_block(x, 32, 2, 2, 1, BRASS, 1.2)
		return
	for i: int in range(5):
		var x: float = (i - 2) * 23.0 + (-22 if side == 0 else 22)
		_block(x, 23, 22, 6, 6, CERAMIC)
		_block(x, 23.5, 22.2, 2.6, 6.1, GLASS)
		_block(x, 21.4, 22.2, 0.8, 6.2, OCHRE)
		_block(x, 26.4, 14, 1, 4, IRON)
		for offset: float in [-8, -5, -2, 2, 5, 8]:
			_block(x + offset, 23.6, 2, 1.6, 0.3, BRASS if i != 1 else ALLOY, 3.15)
		for offset: float in [-8, 8]:
			_block(x + offset, 19.8, 4, 1, 4, GLASS)


## Waste rock banks follow the long lanes. A steep conveyor rises to the
## weigh house at one end, a second drops away on the opposite bank.
func _quarry(side: int) -> void:
	var flip: float = -1 if side >= 2 else 1
	for i: int in range(-6, 7):
		var x: float = 23 * i
		var height: float = 12 + ((i + 7) * 17 + side * 11) % 23
		for layer: int in range(3):
			_block(x + layer * 2, height * (layer + 1) / 6, 38 - layer * 6,
				height * (layer + 1) / 3, 22 - layer * 5, [Color("604639"), Color("885a40"), Color("af7951")][layer], -17)
	if side % 2 == 0:
		_shed(60 * flip, 49, 22, OCHRE)
		for i: int in range(6):
			var x: float = -60 + 20 * i
			var h: float = 15 + 6 * i
			_block(x * flip, h / 2, 2.5, h, 4, IRON)
			_beam(Vector2(x * flip, h), Vector2((x + 20) * flip, h + 6), 4, IRON)
			_beam(Vector2(x * flip, h + 2), Vector2((x + 20) * flip, h + 8), 1, BRASS)
	else:
		for x: float in [-63, 45]:
			_shed(x, 27, 32, OCHRE)


## Tripoint's three stacks stand over the sorting floor. The others are
## distant silos, each with a common inspection gallery.
func _plant(side: int) -> void:
	if side == 3:
		# Outbound bays with the travelling hoist parked at the end.
		_shed(-54, 24, 102, ENAMEL)
		for x: float in [-109, -7]:
			_block(x, 20, 5, 40, 5, OCHRE, 10)
			_beam(Vector2(x - 8, 0), Vector2(x, 31), 3, IRON, 10)
		_block(-58, 41, 127, 6, 6, OCHRE, 10)
		_block(-26, 37, 15, 6, 9, IRON, 10)
		_block(-26, 37, 12, 3, 0.5, BRASS, 14.6)
		return
	var bays: int = 3 if side == 2 else 5
	var centre: float = [0, 64, 0, -64][side]
	for i: int in range(bays):
		var x: float = centre + (i - (bays - 1) * 0.5) * 22
		var h: float = 68 - 9 * i if side == 2 else 32 + 4 * side
		var w: float = 10 if side == 2 else 19
		_block(x, h / 2, w, h, w, ALLOY)
		_block(x, h - 5, w + 0.4, 5, w + 0.4, Color("803e38"))
		_block(x, h, w + 2, 2, w + 2, IRON)
		for offset: float in [-0.3, 0.3]:
			_block(x + offset * w, h / 2, 1, h, 1, IRON, w / 2 + 0.2)
	_block(centre, 25, 22 * bays + 4, 3, 5, IRON, 12)
	_block(centre, 27, 22 * bays + 4, 1, 5, BRASS, 12)
	_shed(centre, 17, 22 * bays + 12, CERAMIC)


## Outer anchorage. A ferry lies off the lagoon, with handling cranes on
## the opposite shore. The registered lighthouse remains on the island.
func _coast(side: int) -> void:
	if side == 2:
		_block(20, 7, 124, 12, 26, IRON)
		_block(20, 5, 125, 3, 27, OCHRE)
		for deck: int in range(3):
			var h: float = 15 + deck * 5
			_block(24, h, 89 - deck * 10, 5, 23, CERAMIC)
			_block(24, h, 86 - deck * 10, 2, 23.5, GLASS)
			for i: int in range(-7 + deck, 8 - deck):
				_block(24 + i * 5, h, 1.1, 2, 0.5, CERAMIC, 11.8)
		_block(5, 31, 11, 9, 12, OCHRE)
		_block(5, 36, 12, 2, 13, IRON)
		_block(53, 35, 2, 16, 2, IRON)
		_block(53, 41, 12, 1, 2, ALLOY)
	elif side == 0:
		_block(0, 4, 216, 5, 20, ALLOY)
		for x: float in [-58, 22]:
			_block(x, 25, 6, 38, 6, IRON)
			_block(x, 44, 70, 4, 6, OCHRE)
			_block(x - 23, 40, 14, 7, 9, IRON)
			_block(x, 50, 3, 12, 4, OCHRE)
			_beam(Vector2(x - 27, 45), Vector2(x, 56), 1, IRON)
			_beam(Vector2(x + 32, 45), Vector2(x, 56), 1, IRON)
			_block(x + 26, 33, 1, 20, 1, IRON)
			_block(x + 26, 23, 7, 2, 4, OCHRE)
	else:
		var x: float = -55 if side == 1 else 90
		_block(x, 6, 48, 10, 20, IRON)
		_block(x, 23, 12, 26, 12, CERAMIC)
		for h: float in [18, 30]:
			_block(x, h, 13, 6, 13, OCHRE)
		_block(x, 37, 18, 2, 18, IRON)
		_block(x, 41, 10, 6, 10, GLASS)
		_block(x, 45, 14, 2, 14, IRON)
