extends SceneTree

## Rebuild with godot --headless --path client --script ../tools/bake_sky.gd
## Offline sky plates. Sample a cylinder around the horizon so the two
## ends of the panorama meet. Only the sky hemisphere carries weather.
const WIDTH: int = 1536
const HEIGHT: int = WIDTH / 2
const SEEDS: Dictionary[String, int] = {
	"coast": 486, "dusk": 475, "dry": 464, "dust": 742, "stars": 2057, "front": 319,
}
const OUT: String = "res://assets/environment/sky/"
var noise: FastNoiseLite = FastNoiseLite.new()

func _initialize() -> void:
	if DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path(OUT)) != OK:
		quit(1)
		return
	noise.frequency = 1.0
	noise.fractal_octaves = 5
	for climate: String in SEEDS:
		var image: Image = Image.create(WIDTH, HEIGHT, false, Image.FORMAT_RGB8)
		image.fill(Color.BLACK)
		noise.seed = SEEDS[climate]
		if climate != "stars":
			_weather(image, climate)
		if climate in ["dusk", "stars"]:
			_stars(image, climate == "dusk")
		if image.save_png(OUT + climate + ".png") != OK:
			quit(1)
			return
	quit()

func _weather(image: Image, climate: String) -> void:
	var front: bool = climate == "front"
	var dust: bool = climate == "dust"
	var dry: bool = climate == "dry"
	var dusk: bool = climate == "dusk"
	var low: Color = Color("536683")
	var high: Color = Color("ecf2e3")
	if front:
		low = Color("465575")
		high = Color("b3c9db")
	elif dusk:
		low = Color("3b3252")
		high = Color("e67953")
	elif dry:
		low = Color("796b60")
		high = Color("ebc598")
	elif dust:
		low = Color("562e23")
		high = Color("bd7541")
	for x: int in WIDTH:
		var angle: float = TAU * float(x) / WIDTH
		var u: float = cos(angle)
		var v: float = sin(angle)
		var shore: float = noise.get_noise_2d(u * 2.0, v * 2.0)
		var base: float = 0.045 + 0.015 * shore
		var cap: float = base + (0.076 if dry or dust else (0.218 if front else 0.142)) + 0.13 * shore
		# Walk down the cloud, lighting its first edge and shading the layers below.
		var depth: float = 0.0
		for y: int in range(85, HEIGHT / 2):
			var h: float = (HEIGHT * 0.5 - y) * PI / WIDTH
			var elevation: float = h + 0.02 * sin(angle * 3.0)
			var n: float = noise.get_noise_3d(3.5 * u, 3.5 * v, h * (44.0 if dust else (26.0 if front else 14.0)))
			var wisp: float = noise.get_noise_3d(5.0 * u, 5.0 * v, 31.0 * elevation + 0.82 * n)
			var fringe: float = maxf(0.0, wisp - (0.14 if dust else 0.22))
			var edge: float = minf((h - base) * 9.0, (cap - h) * 2.6)
			var density: float = edge + n * (0.15 if dust else 0.29) + wisp * 0.13
			var value: float = fringe * 0.94
			var ink: Color = high
			var cirrus: float = noise.get_noise_3d(u * 3.0, v * 3.0, 17.0 * elevation + 1.7 * shore + 0.24 * wisp)
			if not dust and cirrus > 0.16 and h > 0.13:
				value += smoothstep(0.13, 0.23, h) * minf(0.4, (cirrus - 0.16) * 1.4)
			if density > 0.073:
				var side: float = (elevation - base) / maxf(cap - base, 0.1)
				var light: float = clampf(0.4 + 0.54 * side - density * 1.1 - depth * 0.32 + 0.19 * wisp, 0.0, 1.0)
				light = floorf(light * 6.0) / 6.0
				ink = low.lerp(high, light)
				value = 0.90
				depth = minf(1.0, depth + 0.05)
			else:
				depth = maxf(0.0, depth - 0.17)
			value *= smoothstep(0.0, 0.055, h) * (1.0 - smoothstep(0.48, 1.15, h))
			if value > 0.0:
				image.set_pixel(x, y, ink * (roundf(value * 32.0) / 32.0))

func _stars(image: Image, city: bool) -> void:
	var rng: RandomNumberGenerator = RandomNumberGenerator.new()
	rng.seed = SEEDS["stars"]
	for i: int in (450 if city else 3300):
		var x: int = rng.randi_range(1, WIDTH - 2)
		var y: int = roundi(acos(rng.randf_range(0.0, 1.0)) * WIDTH / TAU)
		if y < 4 or y >= HEIGHT / 2 - 6 or image.get_pixel(x, y).r > 0.09:
			continue
		var strength: float = rng.randf()
		var tint: Color = Color("b1cefa").lerp(Color("ffe4bc"), rng.randf())
		var flux: float = (0.13 + 0.83 * pow(strength, 5.0)) * (0.67 if city else 1.0)
		image.set_pixel(x, y, tint * flux)
		if strength > 0.986:
			for p: Vector2i in [Vector2i.LEFT, Vector2i.RIGHT, Vector2i.DOWN, Vector2i.UP]:
				image.set_pixel(x + p.x, y + p.y, tint * flux * 0.35)
