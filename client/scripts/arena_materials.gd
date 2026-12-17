extends RefCounted
class_name ArenaMaterials

## One palette and material set per map. Geometry stays owned by MapInfo.
const SURFACE: Shader = preload("res://assets/shaders/arena_surface.gdshader")
const PLASTER_DETAIL: Texture2D = preload("res://assets/environment/low_water/plaster_repairs.png")
const STEEL_DETAIL: Texture2D = preload("res://assets/environment/low_water/steel_repairs.png")
static var _moon_textures: Dictionary[String, Texture2D] = {}
static var _painted_unit: BoxMesh

## One unshadowed colour batch for flush details or distant scenery.
static func painted_boxes(frames: Array[Transform3D], colours: Array[Color]) -> MultiMeshInstance3D:
	if _painted_unit == null:
		_painted_unit = BoxMesh.new()
		var paint: StandardMaterial3D = StandardMaterial3D.new()
		paint.vertex_color_use_as_albedo = true
		paint.roughness = 1.0
		_painted_unit.material = paint
	var batch: MultiMesh = MultiMesh.new()
	batch.transform_format = MultiMesh.TRANSFORM_3D
	batch.use_colors = true
	batch.mesh = _painted_unit
	batch.instance_count = frames.size()
	for i: int in range(frames.size()):
		batch.set_instance_transform(i, frames[i])
		batch.set_instance_color(i, colours[i].srgb_to_linear())
	var detail: MultiMeshInstance3D = MultiMeshInstance3D.new()
	detail.multimesh = batch
	detail.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return detail

## Central Parking's surface classes: one 64 px tile each at 16 texels per metre
## (tools/larak_surfaces_20261025.json). A class names its top tile and its
## side tile; the shader reads them as the whole albedo and adds only light.
const LARAK: String = "res://assets/environment/larak/"
## Texels per metre on every Larak surface; a tile's repeat in metres is its
## pixel size over this.
const TEXELS_PER_METRE: float = 16.0
## class: [top tile, side tile, tint, band metres]. Tints are value trims
## under the venue's sodium light, never a hue change. The stairwell keeps
## the intake's green tile (128 px, an 8 m repeat at the same density).
const LARAK_CLASSES: Dictionary[String, Array] = {
	"wall": [LARAK + "deck.png", LARAK + "wall.png", Color(1.0, 1.0, 1.0), 0.0],
	"kerb": [LARAK + "deck.png", LARAK + "kerb.png", Color(1.0, 1.0, 1.0), 1.5],
	"shear": [LARAK + "deck.png", LARAK + "shear.png", Color(1.0, 1.0, 1.0), 0.0],
	"ramp": [LARAK + "ramp.png", LARAK + "ramp.png", Color(1.0, 1.0, 1.0), 0.0],
	# A raised steel deck (the Bridge, the Toll canopy): tread on top, its
	# beam and soffit the heavier structural concrete.
	"slab": [LARAK + "ramp.png", LARAK + "shear.png", Color(1.0, 1.0, 1.0), 0.0],
	"pit": [LARAK + "pit.png", LARAK + "kerb.png", Color(1.0, 1.0, 1.0), 1.5],
	"stairwell": [EnvironmentTextures.EARTH + "earth_intake_green_tile.png", EnvironmentTextures.EARTH + "earth_intake_green_tile.png", Color(1.0, 1.0, 1.0), 0.0],
}
static var _larak_classes: Dictionary[String, ShaderMaterial] = {}

## The shared material for one Central Parking surface class, or null when its tiles
## are missing from the build.
static func larak_class(id: String) -> ShaderMaterial:
	if _larak_classes.has(id):
		return _larak_classes[id]
	if not LARAK_CLASSES.has(id):
		return null
	var row: Array = LARAK_CLASSES[id]
	var top: Texture2D = EnvironmentTextures.texture_at(str(row[0]))
	var side: Texture2D = EnvironmentTextures.texture_at(str(row[1]))
	if top == null or side == null or top.get_size() != side.get_size() or top.get_width() != top.get_height():
		return null
	var material: ShaderMaterial = ShaderMaterial.new()
	material.shader = SURFACE
	material.set_shader_parameter("tile_albedo", true)
	material.set_shader_parameter("tile_enabled", true)
	material.set_shader_parameter("tile_floor", top)
	material.set_shader_parameter("tile_wall", side)
	# One tile texel per world texel: the repeat is the tile's own size.
	material.set_shader_parameter("tile_repeat_pixels", float(top.get_width()))
	material.set_shader_parameter("tile_tint", row[2])
	material.set_shader_parameter("band_metres", float(row[3]))
	material.set_shader_parameter("markings_enabled", false)
	material.set_shader_parameter("trim_glow", 0.0)
	material.set_shader_parameter("macro_variation", 0.06)
	material.set_shader_parameter("sector_variation", 0.04)
	material.set_shader_parameter("deck_spacing", 1.5)
	material.set_shader_parameter("base_shade", 0.22)
	_larak_classes[id] = material
	return material

static func scenery_tile(path: String, base: Color) -> ShaderMaterial:
	var material: ShaderMaterial = ShaderMaterial.new()
	material.shader = SURFACE
	material.set_shader_parameter("surface_color", base)
	material.set_shader_parameter("markings_enabled", false)
	material.set_shader_parameter("base_shade", 0.0)
	var texture: Texture2D = EnvironmentTextures.texture_at(path)
	if texture != null:
		material.set_shader_parameter("tile_enabled", true)
		material.set_shader_parameter("tile_wall", texture)
		material.set_shader_parameter("tile_floor", texture)
		material.set_shader_parameter("tile_strength", 0.7)
		material.set_shader_parameter("tile_floor_strength", 0.7)
	return material

## Street decking has no issued warning signal. Duplicate only this material
## so the same authored steel on the post and barriers keeps its red markings.
static func ground(material: Material, surface: String, venue: String) -> Material:
	if venue == "larak_lot":
		# The Pit floor is the base ground: the bays that fell in, damp broken
		# slab under the lightwell rather than the swept decks above it.
		var pit: ShaderMaterial = larak_class("pit")
		return pit if pit != null else material
	if venue != "moon_town" or surface != "service_steel" or not material is ShaderMaterial:
		return material
	var deck: ShaderMaterial = material.duplicate() as ShaderMaterial
	deck.set_shader_parameter("surface_color", Color("505954"))
	deck.set_shader_parameter("accent_color", Color("7f8278"))
	deck.set_shader_parameter("warning_color", Color("7f8278"))
	deck.set_shader_parameter("trim_glow", 0.0)
	return deck

static func accent(map_id: int) -> Color:
	match map_id:
		2, 4: return Color("6e1218")
		3: return Color("4a8a92")
		5: return Color("6e7950")
		6: return Color("8a3a58")
		7: return Color("4d7870")
		1004, 1005: return Color("8b6850")
		1006, 1007, 1008: return Color("b7aea0")
		_: return Color("7a3a22")

static func make(map_id: int, kind: int) -> ShaderMaterial:
	var material: ShaderMaterial = ShaderMaterial.new()
	material.shader = SURFACE
	var base: Color = Color("676964") if kind == 0 else Color("727a79")
	if map_id == 2:
		base = Color("646965") if kind == 0 else Color("879184")
	elif map_id == 7:
		base = Color("b8ab7d") if kind == 0 else Color("b8c1aa")
	elif map_id in [1004, 1005]:
		base = Color("686f69") if kind == 0 else Color("8c796a")
	elif map_id in [1006, 1007, 1008]:
		base = Color("a9a698") if kind == 0 else Color("8b8e87")
	if kind == 2:
		base = base.darkened(0.15)
	material.set_shader_parameter("surface_color", base)
	material.set_shader_parameter("accent_color", accent(map_id))
	material.set_shader_parameter("surface_kind", kind)
	material.set_shader_parameter("panel_size", 3.0 if kind == 0 else (4.0 if kind == 1 else 2.0))
	if map_id in [3, 4, 5, 6]:
		# Dark, quiet ground under warm fighter rims. Preserve the lighter lip
		# on traversable kerbs and use the same tiles as the related Earth sites.
		var floor_ink: Color = {3: Color("364852"), 4: Color("48414a"), 5: Color("554235"), 6: Color("314645")}[map_id]
		var venue: String = {3: "earth_union", 4: "earth_yard", 5: "earth_scrap", 6: "earth_yard"}[map_id]
		var ink: Color = floor_ink.lightened(0.14) if kind == 3 else (floor_ink.darkened(0.12) if kind == 2 else floor_ink)
		material.set_shader_parameter("surface_color", ink)
		material.set_shader_parameter("surface_style", 1 if kind == 0 or kind == 3 else (2 if map_id == 4 else 3))
		material.set_shader_parameter("trim_glow", 0.0)
		EnvironmentTextures.apply(material, "concrete" if kind == 0 else "service_steel", venue)
		material.set_shader_parameter("tile_strength", 0.22)
		material.set_shader_parameter("tile_floor_strength", 0.16)
	if map_id == 7:
		material.set_shader_parameter("markings_enabled", kind != 0)
		material.set_shader_parameter("surface_style", 1)
		material.set_shader_parameter("trim_glow", 0.0)
		material.set_shader_parameter("warning_color", Color("73816c"))
		EnvironmentTextures.apply(material, "concrete", "low_water")
		material.set_shader_parameter("tile_strength", 0.25)
	if map_id == 1:
		EnvironmentTextures.apply(material, "concrete" if kind == 0 else "service_steel", "earth_scrap")
	return material

static func authored(surface: String, venue: String = "") -> Material:
	if venue == "mars_foundry" and surface == "records_tile":
		# This venue reserves the registered surface for three shielded process
		# solids. Its steady light is appearance only, with no heat rule.
		var process: StandardMaterial3D = StandardMaterial3D.new()
		process.albedo_color = Color("d78d47")
		process.albedo_texture = EnvironmentTextures.texture_at(OffworldMaterials.DIRECTORY + "offworld_thermal_ceramic.png")
		process.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST
		process.roughness = 1.0
		process.metallic_specular = 0.0
		process.emission_enabled = true
		process.emission = Color("b05b22")
		process.emission_energy_multiplier = 1.3
		return process
	if surface == "inspection_glass":
		var glass: StandardMaterial3D = StandardMaterial3D.new()
		glass.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
		glass.albedo_color = Color(0.31, 0.52, 0.53, 0.38)
		glass.roughness = 0.85
		glass.metallic_specular = 0.0
		glass.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_OPAQUE_ONLY
		return glass
	if venue == "larak_lot" and surface in ["concrete", "service_steel", "lift_panel"]:
		# Cast concrete, steel treads and the stairwell take their class
		# tiles; the presenter refines kerbs and shear walls per solid.
		var tiled: ShaderMaterial = larak_class({"concrete": "wall", "service_steel": "ramp", "lift_panel": "stairwell"}[surface])
		if tiled != null:
			return tiled
	var material: ShaderMaterial = ShaderMaterial.new()
	material.shader = SURFACE
	var index: int = MapGeometry.SURFACES.find(surface)
	# Issued service steel retains its red markings. Civilian enamel receives
	# its venue's quiet paint rather than the shader's default warning pinline.
	var bases: Array[Color] = [Color("787468"), Color("c5c1a6"), Color("565753"), Color("82917f"), Color("343e40")]
	var accents: Array[Color] = [Color("686954"), Color("52664d"), Color("8b1e1e"), Color("354d42"), Color("7eaaa0")]
	if venue == "right_of_search":
		bases = [Color("777f7e"), Color("aeb9b6"), Color("3b494c"), Color("7e9995"), Color("263b40")]
		accents = [Color("4b6566"), Color("3d6264"), Color("708c8e"), Color("315557"), Color("91aca3")]
	elif venue == "common_carrier":
		bases = [Color("787468"), Color("c9bd9f"), Color("46514f"), Color("849283"), Color("394c4e")]
		accents = [Color("666756"), Color("82745f"), Color("798172"), Color("617164"), Color("71928c")]
	elif venue == "low_water":
		bases = [Color("788078"), Color("bd9c80"), Color("537574"), Color("adc0aa"), Color("49534c")]
		accents = [Color("5a655f"), Color("6f6554"), Color("aa7451"), Color("577165"), Color("b6a579")]
	elif venue in ["launch_works", "mars_habitat"]:
		bases = [Color("ab7961"), Color("c7c5b1"), Color("414b4b"), Color("a4b0a3"), Color("424f50")]
		accents = [Color("835d4d"), Color("7c8473"), Color("9a302a"), Color("657d6d"), Color("9aafa6")]
	elif venue == "mars_foundry":
		bases = [Color("818276"), Color("c5bda7"), Color("394749"), Color("d78d47"), Color("465552")]
		accents = [Color("636d65"), Color("7c8172"), Color("79928d"), Color("b05b22"), Color("99aaa1")]
	elif venue == "waterworks":
		# Weathered quay concrete, municipal green enamel, blue-grey works
		# steel with oxide trim, and the refuge's painted tile.
		bases = [Color("6f6d65"), Color("5f7d6c"), Color("4f5b61"), Color("a69a7d"), Color("4c5552")]
		accents = [Color("66665c"), Color("3f5a4d"), Color("8a5636"), Color("7a6a50"), Color("8fa59c")]
	elif venue in ["moon_port", "moon_town"]:
		bases = [Color("a9a698"), Color("d0cbb8"), Color("394144"), Color("9aa397"), Color("505954")]
		accents = [Color("6c6e64"), Color("7f8278"), Color("9a302a"), Color("4e5c55"), Color("a9ad99")]
	elif venue == "larak_lot":
		# Mid-value cast concrete, black booth enamel whose only red is its
		# seals, dark steel treads with yellow nosing, rust-brown wrecks and
		# the stairwell's green tile.
		bases = [Color("726c62"), Color("2e2f31"), Color("4c4f4e"), Color("6d5446"), Color("6f8a76")]
		accents = [Color("6b665c"), Color("45484b"), Color("c9a23a"), Color("4f3a2f"), Color("4d6655")]
	elif venue == "earth_intake":
		# Bone enamel over the palette's institutional green band, dark issued
		# steel with dark issued plates, green tile and cast street concrete.
		bases = [Color("7d796f"), Color("d3cdb6"), Color("4a4d4c"), Color("8e9b88"), Color("343a3c")]
		accents = [Color("62645a"), Color("4e5844"), Color("50524f"), Color("43543f"), Color("56575e")]
	elif venue == "earth_union":
		# Persons Unknown's correction rooms (docs/design/earth.md): bone enamel
		# over the institutional green band, issued dark steel with plates one
		# step lighter, and processing machinery in Union plate grey with worn
		# ochre safety paint, light enough that a black uniform never vanishes
		# into it. Nothing here glows red or cyan: red stays the Union
		# attack tell and cyan belongs to the Inheritance (faction contract).
		bases = [Color("777972"), Color("cbc6b0"), Color("5d6366"), Color("8e9b88"), Color("5a5e60")]
		accents = [Color("5e6058"), Color("4e5844"), Color("6b7073"), Color("43543f"), Color("7a6a44")]
	if venue == "forever_office":
		# The Forever Office near its fall (docs/campaign/l17-peace-without-interruption.md):
		# mid grey civic stone and plaster with a graphite dado band and one
		# painted red pinline, issued graphite steel with red plates, dark
		# walnut civic furniture. Every wall stays mid-value so a black-and-red
		# Union body reads against it; nothing is off-white, which belongs to
		# the Inheritance late in the story (art bible faction contract).
		bases = [Color("777570"), Color("7b7a76"), Color("45494c"), Color("5e4838"), Color("4a4d4c")]
		accents = [Color("67635c"), Color("3d3f42"), Color("7c2020"), Color("3f2f25"), Color("5c5f60")]
	if venue == "compliance_yard":
		# Compliance Yard, a working Union records block: mid grey civic stone
		# and plaster with one painted red pinline, graphite steel with red
		# plates, and cabinet-grey shelving and cages one step lighter than a
		# black uniform. Mid values throughout so black and red bodies read;
		# nothing off-white (the Inheritance's) and nothing emits red.
		bases = [Color("7a7872"), Color("7e7c77"), Color("494d50"), Color("6c7173"), Color("4a4d4c")]
		accents = [Color("67635c"), Color("3d3f42"), Color("7c2020"), Color("565b5e"), Color("5c5f60")]
	if venue == "earth_yard":
		# Scheduled Service's freight yard (docs/design/earth.md): weathered
		# mid-grey cast concrete, railway sage enamel, recall-car green-grey
		# steel and worn ochre safety paint. Mid values keep black-and-red
		# guards readable in the afternoon sun; nothing paints or glows red
		# except the mast, which stays the objective (faction contract).
		bases = [Color("8a857a"), Color("9aa08a"), Color("5c6253"), Color("8e9b88"), Color("5a5e60")]
		accents = [Color("75705f"), Color("4e5844"), Color("4c5245"), Color("43543f"), Color("7a6a44")]
	material.set_shader_parameter("surface_style", index + 1)
	material.set_shader_parameter("surface_color", bases[index])
	material.set_shader_parameter("accent_color", accents[index])
	if venue in ["low_water", "common_carrier", "right_of_search", "mars_foundry", "waterworks"] or (venue == "moon_town" and surface == "enamel") or (venue in ["launch_works", "mars_habitat"] and surface in ["concrete", "enamel", "records_tile"]):
		material.set_shader_parameter("warning_color", accents[index])
		material.set_shader_parameter("trim_glow", 0.0)
	if venue == "earth_union":
		# Enamel keeps one thin painted red pinline; steel and machinery paint
		# matches their own plate, and no marking emits.
		material.set_shader_parameter("warning_color", Color("8c1a1e") if surface == "enamel" else accents[index])
		material.set_shader_parameter("trim_glow", 0.0)
	if venue == "compliance_yard":
		# Painted marks only, as in the Forever Office; shelving and cages are
		# plain cabinet steel, not a tiled block.
		material.set_shader_parameter("warning_color", Color("8c1a1e") if surface == "enamel" else accents[index])
		material.set_shader_parameter("trim_glow", 0.0)
		if surface == "records_tile":
			material.set_shader_parameter("markings_enabled", false)
	if venue == "forever_office":
		# Painted marks only: red stays the Union attack tell, never a lamp here.
		material.set_shader_parameter("warning_color", Color("8c1a1e") if surface == "enamel" else accents[index])
		material.set_shader_parameter("trim_glow", 0.0)
		if surface == "records_tile":
			# Walnut civic furniture, not a tiled block.
			material.set_shader_parameter("markings_enabled", false)
			material.set_shader_parameter("panel_contrast", 0.3)
	if venue == "earth_intake":
		# One restrained red pinline painted on the enamel. No surface emits red,
		# so red light remains the Union attack tell (art bible faction table).
		material.set_shader_parameter("warning_color", Color("8c1a1e"))
		material.set_shader_parameter("trim_glow", 0.0)
	if venue == "earth_yard":
		material.set_shader_parameter("warning_color", Color("9a7c3e"))
		material.set_shader_parameter("trim_glow", 0.0)
	material.set_shader_parameter("panel_size", 2.0)
	EnvironmentTextures.apply(material, surface, venue)
	if venue == "larak_lot":
		# Paint, not light: the only glow in the lot is its fixtures and neon.
		material.set_shader_parameter("trim_glow", 0.0)
		material.set_shader_parameter("warning_color", Color("c9a23a"))
		material.set_shader_parameter("deck_spacing", 1.5)
		if surface == "records_tile":
			# Wrecks are plate and rust, never a tiled wall.
			material.set_shader_parameter("markings_enabled", false)
			material.set_shader_parameter("tile_strength", 0.8)
			material.set_shader_parameter("tile_floor_strength", 0.8)
	if venue == "launch_works" and surface == "concrete":
		# This venue uses dust and berm terrain. Keep
		# its pixel grain without painting an institutional slab grid over it.
		material.set_shader_parameter("markings_enabled", false)
		material.set_shader_parameter("panel_contrast", 0.2)
	if venue == "waterworks" and surface == "concrete":
		# Long poured quay slabs, not an institutional two-metre grid.
		material.set_shader_parameter("panel_size", 4.0)
		material.set_shader_parameter("panel_contrast", 0.45)
	if venue in ["low_water", "waterworks"] and surface in ["concrete", "enamel", "service_steel"]:
		material.set_shader_parameter("detail_enabled", true)
		material.set_shader_parameter("detail_texture", STEEL_DETAIL if surface == "service_steel" else PLASTER_DETAIL)
	elif venue in ["moon_port", "moon_town"] and surface in ["concrete", "enamel", "service_steel"] \
		and material.get_shader_parameter("tile_enabled") != true:
		var path: String = "res://assets/environment/moon/" + ("dust.png" if surface == "concrete" else "pressure_shell.png")
		if not _moon_textures.has(path) and ResourceLoader.exists(path):
			_moon_textures[path] = load(path) as Texture2D
		if _moon_textures.get(path) != null:
			material.set_shader_parameter("detail_enabled", true)
			material.set_shader_parameter("detail_texture", _moon_textures[path])
	return material
