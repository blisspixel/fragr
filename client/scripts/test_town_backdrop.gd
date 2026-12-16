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
