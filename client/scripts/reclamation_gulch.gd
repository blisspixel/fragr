extends RefCounted

## Sediment continues across the cuts in the bank. The same loose stone
## covers the wash and the ridge tops. Keep steps and scrap visibly distinct.
const SIZE: int = 256
const MAX_PARTS: int = 896
const Workshop = preload("res://scripts/model_geometry.gd")
static var _stone: ShaderMaterial
var _frames: Array[Transform3D] = []
var _colours: Array[Color] = []


func build(parent: Node3D, views: Array[MeshInstance3D]) -> void:
	if _stone == null:
		_stone = _stone_material()
	(parent.get_node("MapFloor") as MeshInstance3D).material_override = _stone
	var panels: ShaderMaterial = ArenaMaterials.scenery_tile(
		EnvironmentTextures.EARTH + "earth_workshop_patched_steel.png", Color("4c5051"))
	panels.set_shader_parameter("tile_strength", 0.30)
	var cliffs: int = 0
	var gates: Array[int] = [0, 0]
	for view: MeshInstance3D in views:
		var box: AABB = view.transform * view.mesh.get_aabb()
		if not is_zero_approx(box.position.y):
			continue
		var centre: Vector3 = box.get_center()
		var ridge: bool = box.size.y == 2.0 and absf(centre.x) == 62.0 and box.size.x == 14.0
		if box.size.y >= 5.0 or ridge:
			view.material_override = _stone
			if not ridge and minf(box.size.x, box.size.z) >= 3.0 and cliffs < 80:
				var boundary: bool = absf(centre.x) + box.size.x * 0.5 == 140.0 or absf(centre.z) + box.size.z * 0.5 == 140.0
				view.mesh = _outcrop(box.size, cliffs + 71, boundary)
				cliffs += 1
		elif box.size.y == 4.5 and absf(centre.z) >= 84.0 and absf(centre.x) <= 34.0 \
				and minf(box.size.x, box.size.z) < 2.0 and maxf(box.size.x, box.size.z) >= 12.0:
			view.material_override = panels
			if _frames.size() < MAX_PARTS:
				_station(box)
				if absf(centre.z) == 84 and (box.end.x == -4 or box.position.x == 4):
					gates[0 if centre.z < 0 else 1] |= 1 if centre.x < 0 else 2
	for i: int in range(2):
		if gates[i] == 3:
			_scale(-1 if i == 0 else 1)
	if not _frames.is_empty():
		var trim: MultiMeshInstance3D = ArenaMaterials.painted_boxes(_frames, _colours)
		trim.name = "WeighStations"
		parent.add_child(trim)


## Keep the entire face at its true depth through the fight. A narrow
## bevel breaks each corner, with larger chips high up on the canyon rim.
## The summit and all four sides still reach the exact authoritative box.
static func _outcrop(size: Vector3, seed_value: int, boundary: bool) -> ArrayMesh:
	var rng: RandomNumberGenerator = RandomNumberGenerator.new()
	rng.seed = seed_value
	var half: Vector3 = size * 0.5
	var high: bool = boundary and size.y >= 9.0
	var base: Array[Vector3] = []
	var cut: Array[Vector3] = []
	var rim: Array[Vector3] = []
	var tool: SurfaceTool = SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var g: Workshop = Workshop.new()
	for normal: Vector3 in [Vector3.FORWARD, Vector3.RIGHT, Vector3.BACK, Vector3.LEFT]:
		var across: Vector3 = normal.cross(Vector3.UP)
		var span: float = half.dot(across.abs())
		var divisions: int = clampi(ceili(span * 0.65), 2, 12)
		for i: int in range(divisions + 1):
			var t: float = (2.0 * i / divisions) - 1.0
			var edge: Vector3 = normal * half + across * t * (span - 0.15)
			base.append(edge - Vector3.UP * half.y)
			cut.append(edge + Vector3.UP * (half.y - rng.randf_range(1.1, 3.1 if high else 1.7)))
			var inset: float = rng.randf_range(0.05, 0.9 if high else 0.26)
			var level: float = half.y - rng.randf_range(0.0, 0.85 if high else 0.18)
			rim.append(edge * (1.0 - inset / maxf(half.x, half.z)) + Vector3.UP * level)
	for i: int in range(base.size()):
		var j: int = (i + 1) % base.size()
		var outside: Vector3 = Vector3.UP.cross(base[j] - base[i]).normalized()
		g.quad(tool, base[i], cut[i], cut[j], base[j], outside)
		# Adjacent chips have different slopes. Sharing a normal across
		# both triangles can turn the second face inside out at a corner.
		_facet(g, tool, cut[i], rim[i], rim[j])
		_facet(g, tool, cut[i], rim[j], cut[j])
		g.triangle(tool, rim[i], Vector3.UP * half.y, rim[j], Vector3.UP)
		g.triangle(tool, base[i], base[j], Vector3.DOWN * half.y, Vector3.DOWN)
	return tool.commit()


static func _facet(g: Workshop, tool: SurfaceTool, a: Vector3, b: Vector3, c: Vector3) -> void:
	var normal: Vector3 = (b - a).cross(c - a).normalized()
	g.triangle(tool, a, b, c, normal if normal.dot(a) >= 0 else -normal)


## Bake once at the arena's 16 texels per metre. The ripple closes over
## the repeat and each seam meanders by a different amount. Break the
## parting lines with lenses of grit and short, stepped fracture seams.
static func _stone_material() -> ShaderMaterial:
	var rng: RandomNumberGenerator = RandomNumberGenerator.new()
	rng.seed = 9127
	var bank: Image = Image.create(SIZE, SIZE, false, Image.FORMAT_RGB8)
	var gravel: Image = Image.create(SIZE, SIZE, false, Image.FORMAT_RGB8)
	gravel.fill(Color("836d56"))
	var beds: Array[Color] = [
		Color("775040"), Color("936249"), Color("966c50"), Color("7e5947"),
		Color("a57957"), Color("88573e"), Color("745443"), Color("956447"),
		Color("9b704e"), Color("84614f"), Color("ac7c56"), Color("82543e"),
		Color("996d52"), Color("7a594c"), Color("805840"), Color("97684a"),
	]
	# Where the final seam rises past the end, the first bed wraps underneath.
	bank.fill(beds[0])
	for x: int in range(SIZE):
		var phase: float = TAU * x / SIZE
		var wave: float = 6.0 * sin(phase) + 1.7 * sin(phase * 5.0) + sin(phase * 13.0)
		var start: int = -16
		for i: int in range(beds.size() + 1):
			var end: int = 16 * i + roundi(wave + 5.0 * sin(phase * 2.0 + i * PI * 0.625))
			var width: int = end - start
			bank.fill_rect(Rect2i(x, start, 1, width), beds[posmod(i - 1, beds.size())])
			bank.fill_rect(Rect2i(x, end - 2, 1, 2), beds[i % beds.size()].darkened(0.19))
			bank.fill_rect(Rect2i(x, end, 1, 1), beds[i % beds.size()].lightened(0.09))
			start = end + 1
	for seam: int in range(44):
		var x: int = rng.randi_range(0, SIZE - 1)
		var y: int = rng.randi_range(0, SIZE - 1)
		var slope: int = rng.randi_range(-2, 2)
		for j: int in range(rng.randi_range(3, 13)):
			bank.fill_rect(Rect2i(x, y, 2, 4), Color("604333"))
			x = posmod(x + slope + rng.randi_range(-1, 1), SIZE)
			y = (y + 4) % SIZE
	for i: int in range(4700):
		var x: int = rng.randi_range(0, SIZE - 1)
		var y: int = rng.randi_range(0, SIZE - 1)
		var ink: float = rng.randf_range(0.80, 1.18)
		bank.fill_rect(Rect2i(x, y, rng.randi_range(1, 11), rng.randi_range(1, 3)), bank.get_pixel(x, y) * ink)
		gravel.fill_rect(Rect2i(x, y, rng.randi_range(1, 4), rng.randi_range(1, 3)), Color("836d56") * ink)
	var mat: ShaderMaterial = ShaderMaterial.new()
	mat.shader = ArenaMaterials.SURFACE
	mat.set_shader_parameter("tile_enabled", true)
	mat.set_shader_parameter("tile_albedo", true)
	mat.set_shader_parameter("tile_floor", ImageTexture.create_from_image(gravel))
	mat.set_shader_parameter("tile_wall", ImageTexture.create_from_image(bank))
	mat.set_shader_parameter("tile_repeat_pixels", float(SIZE))
	mat.set_shader_parameter("macro_variation", 0.13)
	mat.set_shader_parameter("deck_spacing", 24.0)
	mat.set_shader_parameter("base_shade", 0.38)
	mat.set_shader_parameter("markings_enabled", false)
	return mat


func _part(at: Vector3, size: Vector3, colour: Color, angle: float = 0.0) -> void:
	if _frames.size() < MAX_PARTS:
		_frames.append(Transform3D(Basis(Vector3.UP, angle) * Basis.from_scale(size), at))
		_colours.append(colour)


## The steel scale sits flush between the gate posts. Paired wheel ruts
## carry the eye through the bend, fading into loose gravel past the fork.
func _scale(side: float) -> void:
	var origin: Vector3 = Vector3(0, 0, 84 * side)
	_part(origin, Vector3(5.4, 0.016, 8), ArenaHorizon.IRON)
	for i: int in range(8):
		_part(origin + Vector3(0, 0.01, i - 3.5), Vector3(4.8, 0.008, 0.94), Color("585854"))
	for wheel: float in [-1, 1]:
		_part(origin + Vector3(2.52 * wheel, 0.01, 0), Vector3(0.12, 0.01, 7.85), ArenaHorizon.BRASS)
		_part(origin + Vector3(1.4 * wheel, 0.016, 0), Vector3(0.42, 0.006, 7.85), Color("393b38"))
		var previous: Vector3 = Vector3(1.4 * wheel, 0, 80) * side
		for step: int in range(1, 32):
			var t: float = step / 31.0
			var point: Vector3 = Vector3(1.4 * wheel + 15.0 * smoothstep(0.0, 1.0, t), 0, 80 - step) * side
			var delta: Vector3 = point - previous
			var angle: float = atan2(delta.x, delta.z)
			var ink: Color = Color("614d3b").lerp(Color("806953"), t)
			var width: float = 0.41 if step % 3 == 0 else 0.49
			_part((point + previous) * 0.5, Vector3(width, 0.014, delta.length() - 0.03), ink, angle)
			previous = point


## Windows sit above head height. One ochre band marks the north scale,
## two cool stripes mark the south even when colour is hard to read.
func _station(box: AABB) -> void:
	var centre: Vector3 = box.get_center()
	centre.y = 0
	var along_x: bool = box.size.x > box.size.z
	var along: Vector3 = Vector3.RIGHT if along_x else Vector3.BACK
	var normal: Vector3 = Vector3.BACK if along_x else Vector3.RIGHT
	var width: float = box.size.dot(along)
	var depth: float = box.size.dot(normal)
	var north: bool = centre.z < 0
	var ink: Color = ArenaHorizon.BRASS if north else Color("68b6ac")
	for side: float in [-1, 1]:
		var face: Vector3 = centre + normal * (depth * 0.5 + 0.012) * side
		_part(face + Vector3.UP * 4.28, along * width + Vector3.UP * 0.4 + normal * 0.065, ink)
		if not north:
			_part(face + Vector3.UP * 3.89, along * width + Vector3.UP * 0.14 + normal * 0.065, ink)
		_part(face + Vector3.UP * 0.38, along * width + Vector3.UP * 0.75 + normal * 0.045, ArenaHorizon.IRON)
		var bays: int = int(width / 4)
		for k: int in range(bays):
			var pane: Vector3 = face + along * width * ((k + 0.5) / bays - 0.5)
			_part(pane + Vector3.UP * 3, along * 3.8 + Vector3.UP * 1.25 + normal * 0.05, ArenaHorizon.GLASS)
			_part(pane + Vector3.UP * 3.28 + normal * side * 0.034,
				along * 3.55 + Vector3.UP * 0.38 + normal * 0.03, ArenaHorizon.ALLOY)
