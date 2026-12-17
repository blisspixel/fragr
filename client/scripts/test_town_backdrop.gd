extends SceneTree

var _failed: bool = false

func _initialize() -> void:
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failed = true
		push_error("test_town_backdrop: " + message)

func _run() -> void:
	var backdrop: ArenaBackdrop = ArenaBackdrop.new()
	root.add_child(backdrop)
	backdrop.build(1004, 40.0, "low_water")
	ArenaSky.mark_world(backdrop)
	await process_frame
	_check(backdrop.find_children("Home*", "Node3D", false, false).size() == 20, "town has bounded rows of homes")
	var meshes: Array[Node] = backdrop.find_children("*", "MeshInstance3D", true, false)
	_check(meshes.size() > 100, "upper windows and household details exist")
	for item: Node in meshes:
		var node: MeshInstance3D = item as MeshInstance3D
		var bounds: AABB = node.mesh.get_aabb()
		var world_bounds: AABB = node.global_transform * bounds
		var far: Vector3 = world_bounds.end
		_check(world_bounds.position.x >= 40.5 or far.x <= -40.5
			or world_bounds.position.z >= 40.5 or far.z <= -40.5,
			"scenery remains completely outside playable bounds")
		_check(node.layers == 2, "town uses authored world lighting")
		_check(node.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF, "scenery never shades the playable square (#540)")
		if node.name == "RiverWater":
			var water: ShaderMaterial = node.material_override as ShaderMaterial
			_check(water != null and water.shader == ArenaWater.SHADER and water.get_shader_parameter("river_mode") == true, "river has the lit nearest-sampled water material")
			var before: float = float(water.get_shader_parameter("ripple_time"))
			backdrop._process(0.25)
			_check(float(water.get_shader_parameter("ripple_time")) > before, "river ripples advance in the live backdrop")
		else:
			var material: StandardMaterial3D = node.material_override as StandardMaterial3D
			_check(material != null and material.texture_filter == BaseMaterial3D.TEXTURE_FILTER_NEAREST,
				"town preserves nearest surfaces")
	_check(backdrop.find_children("*", "CollisionObject3D", true, false).is_empty(), "town has no cosmetic collision")
	_check(backdrop.find_children("*", "Label3D", true, false).is_empty(), "town omits arena signs")
	var town: ShaderMaterial = ArenaMaterials.authored("enamel", "low_water") as ShaderMaterial
	var ordinary: ShaderMaterial = ArenaMaterials.authored("enamel") as ShaderMaterial
	_check(town.get_shader_parameter("surface_color") != ordinary.get_shader_parameter("surface_color"),
		"town treatment does not mutate ordinary mission materials")
	backdrop.free()
	var legacy: ArenaBackdrop = ArenaBackdrop.new()
	root.add_child(legacy)
	legacy.build(1, 40.0)
	for item: Node in legacy.find_children("*", "MeshInstance3D", true, false):
		_check((item as MeshInstance3D).cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF, "league skyline casts no shadow into the arena (#540)")
	var signs: Array[Node] = legacy.find_children("*", "Label3D", true, false)
	_check(signs.size() == 5, "arcade retains its signs and its Article Seven slogan")
	for sign: Node in signs:
		var words: String = (sign as Label3D).text
		# Radio is background flavour, never the venue's name (#437 visual QA).
		_check(not words.contains("FREQUENCY") and not words.contains("STATION"), "venue signage stays off radio vocabulary: " + words)
		_check((sign as Label3D).font == ArenaBackdrop.FONT, "venue signage uses the pixel face: " + words)
	_check(signs.any(func(sign: Node) -> bool: return (sign as Label3D).text.contains("67")), "the 67 ritual mark remains on the venue wall")
	legacy.free()
	_check_industrial_venues()
	_check_tripoint_works()
	for map_id: int in [1002, 1003, 1015, 1016, 1017, 1018]:
		var campaign: ArenaBackdrop = ArenaBackdrop.new()
		root.add_child(campaign)
		campaign.build(map_id, 40.0)
		_check(not campaign.find_children("*", "MeshInstance3D", true, false).is_empty(), "campaign keeps its skyline")
		_check(campaign.find_children("*", "Label3D", true, false).is_empty(), "campaign never borrows league notices: %d" % map_id)
		campaign.free()
	if not _failed:
		print("test_town_backdrop: PASS")
	quit(1 if _failed else 0)


func _check_industrial_venues() -> void:
	var names: Array[String] = ["Directive 17 Substation", "Sector 9 Transit Hall", "Reclamation Gulch", "Tripoint Works", "Holdfast Atoll"]
	var skies: Array[Color] = [ArenaSky.scrapyard().sky_top]
	for map_id: int in range(3, 8):
		var sky: ArenaSky.Preset = ArenaSky.preset_for(names[map_id - 3])
		_check(not skies.has(sky.sky_top), "each approach has its own sky on %d" % map_id)
		skies.append(sky.sky_top)
		if map_id != 7:
			for kind: int in range(4):
				var surface: ShaderMaterial = ArenaMaterials.make(map_id, kind)
				_check(surface.get_shader_parameter("tile_enabled") == true, "missing arena tile %d on %d" % [kind, map_id])
		var shell: ArenaBackdrop = ArenaBackdrop.new()
		root.add_child(shell)
		var half: float = [75, 100, 140, 160, 220][map_id - 3]
		shell.build(map_id, half, "holdfast_atoll" if map_id == 7 else "")
		var pieces: Array[Node] = shell.find_children("*", "MultiMeshInstance3D", true, false)
		_check(pieces.size() == 4, "one static batch per elevation on %d" % map_id)
		_check(shell.find_children("*", "CollisionObject3D", true, false).is_empty(), "scenery cannot block players")
		for item: Node in pieces:
			var side: MultiMeshInstance3D = item as MultiMeshInstance3D
			var batch: MultiMesh = side.multimesh
			_check(side.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF, "no skyline shadows")
			_check(batch.instance_count > 0 and batch.instance_count <= 160, "bounded elevation geometry")
			for index: int in range(batch.instance_count):
				var pose: Transform3D = side.global_transform * batch.get_instance_transform(index)
				var area: AABB = pose * batch.mesh.get_aabb()
				_check(area.position.x >= half + 0.5 or area.end.x <= -half - 0.5 \
					or area.position.z >= half + 0.5 or area.end.z <= -half - 0.5, "scenery inside map %d" % map_id)
		shell.free()


## The headless renderer returns identity transforms for MultiMesh. Capture
## the geometry immediately before upload so these spatial checks still run.
class PlantProbe extends "res://scripts/tripoint_works.gd":
	var areas: Dictionary[String, Array] = {}

	func _submit(_parent: Node3D, unit: BoxMesh, title: String) -> void:
		var boxes: Array[AABB] = []
		for pose: Transform3D in _frames:
			boxes.append(pose * unit.get_aabb())
		areas[title] = boxes
		_frames.clear()
		_colours.clear()


func _check_tripoint_works() -> void:
	var arena: ArenaCover = ArenaCover.new()
	root.add_child(arena)
	var info: Dictionary = {"map_id": 6, "map_name": "Tripoint Works", "half_extent": 160.0, "solids": [
		{"min_x": -160, "max_x": -140, "min_z": -96, "max_z": -24, "top": 12},
		{"min_x": 140, "max_x": 160, "min_z": -96, "max_z": -24, "top": 12},
		{"min_x": 122, "max_x": 160, "min_z": -24, "max_z": 20, "top": 18},
		{"min_x": -37, "max_x": 37, "min_z": 154, "max_z": 160, "top": 16},
		{"min_x": -65, "max_x": -47, "min_z": -64, "max_z": -54, "top": 1.5},
		{"min_x": 57, "max_x": 71, "min_z": -70, "max_z": -64, "top": 4},
		{"min_x": 9, "max_x": 15, "min_z": 52, "max_z": 68, "top": 2.5},
		{"min_x": 24, "max_x": 32, "min_z": 66, "max_z": 76, "top": 8},
	]}
	arena.apply_map_info(info)
	var surfaces: Array[AABB] = []
	for view: MeshInstance3D in arena._solid_views:
		surfaces.append((view.transform * view.mesh.get_aabb()).grow(0.16))
	var probe: PlantProbe = PlantProbe.new()
	probe.build(arena, arena._solid_views)
	var upper_return: bool = false
	for yard: String in ["Receiving", "Dispatch", "Sorting"]:
		var detail: MultiMeshInstance3D = arena.get_node_or_null(yard) as MultiMeshInstance3D
		_check(detail != null, "missing Tripoint details in " + yard)
		if detail == null:
			continue
		_check(detail.layers == ArenaSky.WORLD_LAYERS, "yard lighting")
		_check(detail.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF, "no detail shadows")
		var batch: MultiMesh = detail.multimesh
		_check(batch.instance_count > 0 and batch.instance_count <= 1600, "bounded factory details")
		var marked: bool = false
		_check(probe.areas[yard].size() == batch.instance_count, "all faces uploaded in " + yard)
		for area: AABB in probe.areas[yard]:
			var at: Vector3 = area.get_center()
			var floor_mark: bool = yard == "Dispatch" and area.end.y <= 0.02 and absf(at.z + 59) <= 3
			_check(floor_mark or surfaces.any(func(surface: AABB) -> bool: return surface.encloses(area)),
				"yard detail must stay flush to a server surface in " + yard)
			if at.y > 12 and absf(at.z + 24) < 0.16 and at.x > 122 and at.x < 140:
				upper_return = true
			match yard:
				"Receiving":
					marked = marked or (is_equal_approx(at.y, 1.5) and at.x == -56)
				"Dispatch":
					marked = marked or (floor_mark and at.x == 68)
				"Sorting":
					marked = marked or (at.y > 2.5 and at.x == 12 and at.z < 68)
		_check(marked, "missing working surface in " + yard)
	_check(upper_return, "the exposed factory return carries upper storey trim")
	info["map_name"] = "Different plant"
	arena.apply_map_info(info)
	for yard: String in ["Receiving", "Dispatch", "Sorting"]:
		_check(not arena.has_node(yard), "rotation removes old " + yard)
	arena.free()
