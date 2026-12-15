class_name SkinnedCharacter
extends Node3D

## Render-only skin. Callers own accepted feet, facing, health and equipment.
const SOURCES: Dictionary[String, String] = {
	"human": "res://assets/models/free_human_live.glb",
	"synthetic": "res://assets/models/free_synthetic_live.glb",
	"tern": "res://assets/models/tern_live.glb",
	"edda": "res://assets/models/edda_live.glb",
	"ascender": "res://assets/models/ascender_live.glb",
	"kneeler": "res://assets/models/kneeler_live.glb",
	"mara": "res://assets/models/mara_live.glb",
	"orrin": "res://assets/models/orrin_live.glb",
	"sorrel": "res://assets/models/sorrel_live.glb",
	"gardener": "res://assets/models/gardener_live.glb",
	"neighbour": "res://assets/models/neighbour_live.glb",
	"elder": "res://assets/models/elder_live.glb",
	"fitter": "res://assets/models/fitter_live.glb",
	"baker": "res://assets/models/baker_live.glb",
	"weaver": "res://assets/models/weaver_live.glb",
	"porter": "res://assets/models/porter_live.glb",
	"plum": "res://assets/models/plum_live.glb",
	"fern": "res://assets/models/fern_live.glb",
	"berry": "res://assets/models/berry_live.glb",
	"reed": "res://assets/models/reed_live.glb",
	"kite": "res://assets/models/kite_live.glb",
	"keeper": "res://assets/models/keeper_live.glb",
	"tailor": "res://assets/models/tailor_live.glb",
	"potter": "res://assets/models/potter_live.glb",
	"runner": "res://assets/models/runner_live.glb",
	"rower": "res://assets/models/rower_live.glb",
}
const METRE_RIGS: Array[String] = ["ascender", "kneeler", "mara", "orrin", "sorrel", "gardener", "neighbour", "elder", "kite", "reed", "berry", "fern", "plum", "porter", "weaver", "baker", "fitter", "rower", "runner", "potter", "tailor", "keeper"]
## Child rigs are authored at their own heights. Scale resting targets only.
const CHILD_HEIGHTS: Dictionary[String, float] = {"kite": 1.27, "reed": 1.36, "berry": 1.19, "fern": 1.40, "plum": 1.29}
const SUPPORT_PATH: String = "res://assets/models/character_support.json"
const FALL_SECONDS: float = 0.35
static var _packed: Dictionary[String, PackedScene] = {}
static var _supports: Dictionary = {}
var kind: String = ""
var source_body: Node3D
var skeleton: Skeleton3D
var aim_pitch: float = 0.0
var _source: LatchSource = LatchSource.new()
## Each instance material and the body texture it was authored with.
var _materials: Dictionary[StandardMaterial3D, Texture2D] = {}
## Faction presentation: the livery ("free" or "union") and the accent on the
## shoulder and arm tape. Empty until a caller dresses the body; civilians
## and named cast keep their authored art untouched.
var livery: String = ""
var accent: Color = Color(0, 0, 0, 0)
var _bands: Array[MeshInstance3D] = []
var _visor: MeshInstance3D = null
var _edges: Array[MeshInstance3D] = []
var _band_material: StandardMaterial3D = null
var _edge_material: StandardMaterial3D = null
var _visor_material: StandardMaterial3D = null
var _stride: float = 0.0
var _fall: float = 0.0
var _register_floor: bool = true

func configure(body_kind: String, register_floor: bool = true) -> bool:
	if not SOURCES.has(body_kind) or source_body != null:
		return false
	if not _packed.has(body_kind):
		if not ResourceLoader.exists(SOURCES[body_kind], "PackedScene"):
			return false
		_packed[body_kind] = load(SOURCES[body_kind]) as PackedScene
	if _packed[body_kind] == null:
		return false
	if register_floor and _supports.is_empty():
		var data: Variant = JSON.parse_string(FileAccess.get_file_as_string(SUPPORT_PATH)) \
			if FileAccess.file_exists(SUPPORT_PATH) else null
		if data is Dictionary and data.get("schema") == 1 and data.get("bodies") is Dictionary:
			_supports = data["bodies"]
	if register_floor and not _valid_support(_supports.get(body_kind)):
		return false
	var candidate: Node3D = _packed[body_kind].instantiate() as Node3D
	var rig: Skeleton3D = candidate.get_node_or_null("Armature/Skeleton3D") as Skeleton3D
	var player: AnimationPlayer = candidate.get_node_or_null("AnimationPlayer") as AnimationPlayer
	if rig == null or player == null:
		candidate.free()
		return false
	for bone: String in ["Hips", "RightArm", "RightForeArm", "RightHand", "LeftArm", "LeftForeArm", "LeftHand", "LeftUpLeg", "LeftLeg", "LeftFoot", "RightUpLeg", "RightLeg", "RightFoot"]:
		if rig.find_bone(bone) < 0:
			candidate.free()
			return false
	if not player.has_animation(&"walk"):
		for clip: StringName in player.get_animation_list():
			if str(clip).contains("walking_man") or clip == &"Walking":
				# Alias the retained keys in this instance, never edit the GLB.
				var animation: Animation = player.get_animation(clip)
				var library: AnimationLibrary = player.get_animation_library(&"").duplicate() as AnimationLibrary
				player.remove_animation_library(&"")
				library.add_animation(&"walk", animation)
				player.add_animation_library(&"", library)
				break
	if not player.has_animation(&"walk"):
		candidate.free()
		return false
	kind = body_kind
	_register_floor = register_floor
	source_body = candidate
	skeleton = rig
	source_body.name = "CharacterSkin"
	add_child(source_body)
	for node: Node in source_body.find_children("*", "MeshInstance3D", true, false):
		var part: MeshInstance3D = node as MeshInstance3D
		part.layers = ArenaSky.ACTOR_LAYERS
		for surface: int in range(part.mesh.get_surface_count()):
			var original: StandardMaterial3D = part.get_active_material(surface) as StandardMaterial3D
			if original == null:
				continue
			var material: StandardMaterial3D = original.duplicate() as StandardMaterial3D
			material.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST
			part.set_surface_override_material(surface, material)
			_materials[material] = material.albedo_texture
	pose(0.0, false, false, false)
	return true

static func _valid_support(value: Variant) -> bool:
	if not value is Dictionary or not value.get("floor") is Dictionary:
		return false
	for action: String in ["idle", "walk", "duck", "duck_walk", "fall"]:
		var curve: Variant = value["floor"].get(action)
		if not curve is Array or curve.size() < 2 or curve.size() > 257:
			return false
		for height: Variant in curve:
			if not (height is float or height is int) or not is_finite(float(height)) or absf(float(height)) > 2.0:
				return false
	return true

func advance(delta: float, travel: float, alive: bool, armed: bool, ducked: bool, seated: bool = false) -> void:
	var moving: bool = alive and travel > 0.0001 and travel < 2.0
	if moving:
		_stride = fposmod(_stride + travel / EnemyAnimation.STRIDE_METRES, 1.0)
	elif travel >= 2.0:
		_stride = 0.0
	_fall = 0.0 if alive else minf(1.0, _fall + maxf(0.0, delta) / FALL_SECONDS)
	pose(_stride, moving, armed, ducked, _fall, seated)

func rig_units_per_cm() -> float:
	return 0.01 if kind in METRE_RIGS else 1.0

func pose(phase: float, moving: bool, armed: bool, ducked: bool, fallen: float = 0.0, seated: bool = false) -> void:
	if source_body == null:
		return
	source_body.position = Vector3.ZERO
	source_body.rotation = Vector3.ZERO
	skeleton.reset_bone_poses()
	fallen = clampf(fallen, 0.0, 1.0)
	if moving and fallen == 0.0:
		_source._sample_walk(source_body, skeleton, phase)
	# The Pier 4 residents use metre rigs. Earlier skeletons store centimetres.
	var units_per_cm: float = rig_units_per_cm()
	var drop: float = 45.0 if ducked and fallen == 0.0 else 0.0
	if drop > 0.0:
		var feet: Dictionary = {}
		for side: String in ["Left", "Right"]:
			feet[side] = skeleton.get_bone_global_pose(skeleton.find_bone(side + "Foot")).origin
		var hips: int = skeleton.find_bone("Hips")
		var at: Vector3 = skeleton.get_bone_pose_position(hips)
		at.y -= drop * units_per_cm
		skeleton.set_bone_pose_position(hips, at)
		for side: String in ["Left", "Right"]:
			_source._two_bone(skeleton, side + "UpLeg", side + "Leg", side + "Foot", feet[side], feet[side] + Vector3(0, 60, 65) * units_per_cm)
	var sway: float = sin(phase * TAU) * 2.0 if moving else 0.0
	var right: Vector3 = Vector3(-24, 96 + sway - drop, 8)
	var left: Vector3 = Vector3(24, 96 - sway - drop, 8)
	var right_pole: Vector3 = Vector3(-44, 108 - drop, 2)
	var left_pole: Vector3 = Vector3(44, 108 - drop, 2)
	if kind == "edda":
		# Measured resting wrists stay outside her original left-hip satchel.
		right = Vector3(-27, 97 - drop, 8)
		left = Vector3(35, 97 - drop, 8)
		right_pole = Vector3(-46, 108 - drop, 2)
		left_pole = Vector3(49, 108 - drop, 2)
	elif kind == "mara":
		# Give the route case room to hang beside her hip.
		right = Vector3(-31, 96 + sway - drop, 8)
	if armed and fallen == 0.0:
		var pitch: float = clampf(aim_pitch, -ServerYaw.PITCH_LIMIT, ServerYaw.PITCH_LIMIT)
		var shoulder: Vector3 = Vector3(0, 122 - drop, 0)
		right = shoulder + Vector3(-18, 0, 35).rotated(Vector3.RIGHT, -pitch)
		left = shoulder + Vector3(12, -5, 38).rotated(Vector3.RIGHT, -pitch)
	elif seated and fallen == 0.0:
		# Mara works one-handed at the water station.
		if kind != "mara":
			right = Vector3(-18, 109 - drop, 32)
		left = Vector3(18, 109 - drop, 32)
	if (CHILD_HEIGHTS.has(kind) or kind == "porter") and not armed and not moving and not ducked and fallen == 0.0:
		var ratio: float = CHILD_HEIGHTS.get(kind, 1.77) / 1.75
		right = Vector3(-27, 76, 6) * ratio
		left = Vector3(27, 76, 6) * ratio
		right_pole = Vector3(-30, 100, -24) * ratio
		left_pole = Vector3(30, 100, -24) * ratio
	# Her accepted unarmed gait includes the retained walking arm tracks.
	if kind != "edda" or not moving or armed or seated or fallen > 0.0:
		_source._two_bone(skeleton, "RightArm", "RightForeArm", "RightHand", right * units_per_cm, right_pole * units_per_cm)
		_source._two_bone(skeleton, "LeftArm", "LeftForeArm", "LeftHand", left * units_per_cm, left_pole * units_per_cm)
	var action: String = ("duck_walk" if moving else "duck") if ducked else ("walk" if moving else "idle")
	var progress: float = phase
	if fallen > 0.0:
		action = "fall"
		progress = smoothstep(0.0, 1.0, fallen)
		source_body.rotation.x = -PI * 0.5 * progress
	if _register_floor:
		source_body.position.y = -_floor(action, progress)

func _floor(action: String, progress: float) -> float:
	var curve: Array = _supports[kind]["floor"][action]
	var index: float = clampf(progress, 0.0, 1.0) * (curve.size() - 1) if action == "fall" \
		else fposmod(progress, 1.0) * (curve.size() - 1)
	var start: int = mini(int(floor(index)), curve.size() - 2)
	return lerpf(float(curve[start]), float(curve[start + 1]), index - start)

func hand_transform() -> Transform3D:
	return source_body.transform * _source.bone_transform(source_body, "RightHand")

## Dress the body for its side. "free" keeps the body's own art and wears
## `accent_color` as shoulder and arm tape. "union" is the issued livery: the
## art recoloured to black cloth and plates one step lighter, red armbands and
## a red visor. Nothing tints the whole body toward a side colour.
func dress(next_livery: String, accent_color: Color) -> void:
	if source_body == null or skeleton == null:
		return
	var union: bool = next_livery == "union"
	var next_accent: Color = FactionPalette.UNION_RED if union else accent_color
	if _band_material != null and livery == ("union" if union else "free") and accent == next_accent:
		return
	livery = "union" if union else "free"
	accent = next_accent
	var fitting: Dictionary = BodyLivery.fitting_for(self)
	for material: StandardMaterial3D in _materials:
		var source: Texture2D = _materials[material]
		material.albedo_texture = BodyLivery.union_texture(source) if union and source != null else source
		material.albedo_color = FactionPalette.UNION_CLOTH if union and source == null else Color.WHITE
		material.emission_enabled = true
	if _band_material == null:
		_band_material = StandardMaterial3D.new()
		_band_material.roughness = 0.9
		_edge_material = StandardMaterial3D.new()
		_edge_material.albedo_color = BodyLivery.TAPE_EDGE
		_edge_material.roughness = 1.0
		for band: Dictionary in fitting.get("bands", []):
			var node: MeshInstance3D = _fit(str(band["bone"]), band["transform"], "AccentTape", BodyLivery.tape_mesh(), _band_material)
			if node == null:
				continue
			_bands.append(node)
			for end: float in [-0.5, 0.5]:
				var edge: MeshInstance3D = MeshInstance3D.new()
				edge.name = "TapeEdge"
				edge.mesh = BodyLivery.tape_mesh()
				edge.material_override = _edge_material
				edge.transform = Transform3D(Basis.from_scale(Vector3(1.04, 0.2, 1.04)), Vector3(0, end * 0.9, 0))
				edge.layers = ArenaSky.ACTOR_LAYERS
				edge.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
				node.add_child(edge)
				_edges.append(edge)
	if _visor_material == null:
		_visor_material = StandardMaterial3D.new()
		_visor_material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		_visor_material.albedo_color = FactionPalette.UNION_RED
		if fitting.has("visor"):
			var box: BoxMesh = BoxMesh.new()
			box.size = Vector3.ONE
			_visor = _fit(str(fitting["visor"]["bone"]), fitting["visor"]["transform"], "UnionVisor", box, _visor_material)
	_band_material.albedo_color = Color(accent.r, accent.g, accent.b)
	for band: MeshInstance3D in _bands:
		band.visible = accent.a > 0.0
	# Free tape carries ink edges; the Union armband is plain issued red.
	for edge: MeshInstance3D in _edges:
		edge.visible = not union
	if _visor != null:
		_visor.visible = union


## A short light over the whole body for hit and power cues, never paint. A
## transparent colour turns it off. Only a dressed body carries it.
func glow(color: Color) -> void:
	for material: StandardMaterial3D in _materials:
		if not material.emission_enabled:
			continue
		material.emission = Color(color.r, color.g, color.b) if color.a > 0.0 else Color.BLACK
		material.emission_energy_multiplier = color.a if color.a > 0.0 else 0.0


## The dominant colour of the body's own art, for the colour picker rule.
func base_color() -> Color:
	return BodyLivery.fitting_for(self).get("base", Color(0.5, 0.5, 0.5))


## The tape and visor nodes, for checks and reviews.
func accent_parts() -> Array[MeshInstance3D]:
	var parts: Array[MeshInstance3D] = _bands.duplicate()
	parts.append_array(_edges)
	if _visor != null:
		parts.append(_visor)
	return parts


func _fit(bone: String, at: Transform3D, node_name: String, mesh: Mesh, material: Material) -> MeshInstance3D:
	if skeleton.find_bone(bone) < 0:
		return null
	var attachment: BoneAttachment3D = BoneAttachment3D.new()
	attachment.name = node_name + bone
	attachment.bone_name = bone
	skeleton.add_child(attachment)
	var part: MeshInstance3D = MeshInstance3D.new()
	part.name = node_name
	part.mesh = mesh
	part.material_override = material
	part.transform = at
	part.layers = ArenaSky.ACTOR_LAYERS
	part.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	attachment.add_child(part)
	return part
