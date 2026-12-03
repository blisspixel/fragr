extends "prepare_model_candidates.gd"

## Rebuild the selected Still Here bicycle offline from its retained source.
## godot --headless --path client --script ../tools/prepare_refuge_bicycle.gd -- <output-directory>
const REFERENCE: String = "art/production-20261003/prop_bicycle.png"
const REFERENCE_SHA: String = "e2cfa0bd004219b48683849fb85a9bcfdbbc7043a26edf881206e77c47e0f602"
const FIT: Dictionary = {
	"id": "refuge-bicycle", "file": "refuge-bicycle-20261202-0.glb",
	"sha256": "f6a3a7794773c3788f1d28aa2a7053ec2ee8b7033b38d86d93bc2fb9522a5006",
	"faction": "free", "axis": "longest", "metres": 1.72, "output": "refuge_bicycle",
}
# In the fitted model the front axle is on the negative X side. Keep tyre rings
# continuous when the original small UV islands collapse at gameplay distance.
const FRONT_AXLE := Vector2(-0.588, 0.272)
const REAR_AXLE := Vector2(0.533, 0.271)
enum Finish { RUBBER, WIRE, FRAME, CHAIN_GUARD, LEATHER, POST, STRAP, LAMP, REFLECTOR }
# Court tyre rubber, gunmetal ramps, Low Water rust/green/ochre, leather and bone.
const PAINT: Array[Color] = [
	Color("#1e1e1e"), Color("#625c55"), Color("#b26743"), Color("#4a655f"),
	Color("#552918"), Color("#5a554f"), Color("#bea169"), Color("#e8e2d6"), Color("#7a3a22"),
]

func _run() -> void:
	var args: PackedStringArray = OS.get_cmdline_user_args()
	if args.size() != 1 or FileAccess.get_sha256("res://" + REFERENCE) != REFERENCE_SHA:
		_fail("expected an output directory and the reviewed bicycle reference")
		return
	var output: String = ProjectSettings.globalize_path(args[0])
	var base: String = output.path_join("fit")
	var repo: String = ProjectSettings.globalize_path("res://..")
	if DirAccess.make_dir_recursive_absolute(base) != OK or not _load_palette(repo.path_join("docs/palette.json")):
		_fail("could not prepare output or palette")
		return
	if not _prepare(repo, repo.path_join("art/raw/meshy-pilot-20261003"), base, FIT):
		return
	var fitted: String = base.path_join("refuge_bicycle.glb")
	var receipt: Variant = JSON.parse_string(FileAccess.get_file_as_string(fitted + ".json"))
	if not receipt is Dictionary or receipt.get("prepared_sha256") != FileAccess.get_sha256(fitted):
		_fail("could not verify the fitted bicycle")
		return
	var state := GLTFState.new()
	state.handle_binary_image_mode = GLTFState.HANDLE_BINARY_IMAGE_MODE_EMBED_AS_UNCOMPRESSED
	var doc := GLTFDocument.new()
	if doc.append_from_file(fitted, state) != OK:
		_fail("could not load the fitted bicycle")
		return
	var source: Node3D = doc.generate_scene(state)
	root.add_child(source)
	var meshes: Array[Node] = source.find_children("*", "MeshInstance3D", true, false)
	if meshes.size() != 1 or (meshes[0] as MeshInstance3D).mesh.get_surface_count() != 1:
		source.free()
		_fail("expected one fitted bicycle surface")
		return
	var finished: ArrayMesh = _finish_mesh((meshes[0] as MeshInstance3D).mesh.surface_get_arrays(0))
	source.free()
	var result := Node3D.new()
	var model := MeshInstance3D.new()
	model.name = "CourtBicycle"
	model.mesh = finished
	result.add_child(model)
	model.owner = result
	var exporter := GLTFDocument.new()
	var glb := GLTFState.new()
	var path: String = output.path_join("refuge_bicycle.glb")
	var ok: bool = exporter.append_from_scene(result, glb) == OK and exporter.write_to_filesystem(glb, path) == OK and Metadata.clean(path)
	result.free()
	if not ok:
		_fail("could not export the finished bicycle")
		return
	var manifest: Dictionary = {
		"schema": 1, "id": FIT["id"], "runtime_selected": true, "raw_file": FIT["file"],
		"raw_sha256": FIT["sha256"], "fitted_sha256": receipt["prepared_sha256"],
		"prepared_sha256": FileAccess.get_sha256(path), "prepared_bounds_m": receipt["prepared_bounds_m"],
		"triangles": finished.surface_get_array_index_len(0) / 3, "vertices": finished.surface_get_array_len(0),
		"topology": receipt["topology"], "surfaces": finished.get_surface_count(), "texture_filter": "nearest",
		"finish": "Court tyre rubber, rust enamel, Low Water green chain guard, leather grips and saddle, metal rack and ochre straps",
		"provenance": {
			"model": "meshy-7.1", "job": "refuge-bicycle-20261202", "provider_task": "01a23923-5310-74c2-8c9b-78c6b66a557e",
			"source": "image", "reference": "client/" + REFERENCE, "reference_sha256": REFERENCE_SHA,
			"geometry_resolution": "standard", "texture_resolution": "2k", "target_polycount": 4500, "credits_consumed": 30,
			"finish_recipe": "tools/prepare_refuge_bicycle.gd",
		},
	}
	var file: FileAccess = FileAccess.open(path + ".json", FileAccess.WRITE)
	if file == null:
		_fail("could not record the bicycle provenance")
		return
	file.store_string(JSON.stringify(manifest, "\t") + "\n")
	file.close()
	print("prepare_refuge_bicycle: PASS ", manifest["prepared_sha256"])
	quit()

static func _swatch(point: Vector3) -> Finish:
	var side := Vector2(point.x, point.y)
	var axle: Vector2 = FRONT_AXLE if point.x < 0.0 else REAR_AXLE
	var radius: float = side.distance_to(axle)
	if radius > 0.220 and radius < 0.307 and absf(point.z) < 0.036:
		return Finish.RUBBER
	if point.y > 0.77:
		return Finish.LEATHER if absf(point.z) > 0.155 else Finish.POST
	if point.y > 0.68 and point.x > 0.07:
		return Finish.LEATHER
	if point.x < -0.485 and point.y > 0.568:
		return Finish.LAMP
	if point.x > 0.756 and point.y > 0.31 and point.y < 0.473:
		return Finish.REFLECTOR
	if point.x > 0.36 and point.y > 0.55:
		return Finish.STRAP if point.x > 0.59 and point.x < 0.68 else Finish.POST
	if point.y <= 0.30 and point.x > -0.095 and point.x < 0.55 and (absf(point.z) > 0.030 or radius >= 0.3):
		return Finish.CHAIN_GUARD
	if radius < 0.225:
		var stem := Vector2(-0.402, 0.600) if point.x < 0.0 else Vector2(0.175, 0.654)
		var strut: Vector2 = Geometry2D.get_closest_point_to_segment(side, axle, stem)
		if side.distance_to(strut) > 0.019 or absf(point.z) < 0.012:
			return Finish.WIRE
	if radius < 0.32 and point.y >= 0.335 and absf(point.z) < 0.056:
		return Finish.CHAIN_GUARD
	var head_tube_band: bool = point.x < -0.31 and point.x > -0.46 and point.y > 0.52 and point.y < 0.563
	var seat_tube_band: bool = point.x > 0.08 and point.x < 0.24 and point.y > 0.47 and point.y < 0.508
	return Finish.STRAP if head_tube_band or seat_tube_band else Finish.FRAME

static func _finish_mesh(arrays: Array) -> ArrayMesh:
	var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var normals: PackedVector3Array = arrays[Mesh.ARRAY_NORMAL]
	var indices: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
	# Each triangle samples the centre of one padded swatch. The whole bicycle
	# shares the same surface, including its narrow spokes and brake cables.
	var paint := Image.create_empty(256, 16, false, Image.FORMAT_RGB8)
	for x: int in range(256):
		paint.fill_rect(Rect2i(x, 0, 1, 16), PAINT[mini(x / 24, PAINT.size() - 1)])
	var material := StandardMaterial3D.new()
	material.resource_name = "CourtEnamelSteelAndRubber"
	material.albedo_texture = ImageTexture.create_from_image(paint)
	material.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST
	material.roughness = 0.88
	material.metallic = 0.04
	var surface := SurfaceTool.new()
	surface.begin(Mesh.PRIMITIVE_TRIANGLES)
	surface.set_material(material)
	for offset: int in range(0, indices.size(), 3):
		var center: Vector3 = (points[indices[offset]] + points[indices[offset + 1]] + points[indices[offset + 2]]) / 3.0
		var uv := Vector2((float(_swatch(center) * 24) + 12.0) / 256.0, 0.5)
		for i: int in range(3):
			var vertex: int = indices[offset + i]
			surface.set_normal(normals[vertex])
			surface.set_uv(uv)
			surface.add_vertex(points[vertex])
	surface.index()
	return surface.commit()
