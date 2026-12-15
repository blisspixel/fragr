extends SceneTree

## The chosen body: allowlist, Hello, Welcome and snapshot validation, the
## pawn that wears it, its gait, and the baked strips' freshness and palette.

class CaptureNetwork extends "res://scripts/net_client.gd":
	var sent: Array[Dictionary] = []
	func send_json(data: Dictionary) -> void:
		sent.append(data.duplicate(true))

const UNION_RED: Array[Color] = [Color8(140, 26, 30), Color8(226, 52, 48)]

var _failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	call_deferred("_run")

func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_player_body: " + message)

func _run() -> void:
	_check_allowlist()
	_check_hello_and_welcome()
	await _check_pawn()
	_check_bake()
	if _failures == 0:
		print("test_player_body: PASS allowlist, hello, welcome, snapshot, pawn body and gait, fresh free-palette bake")
	quit(0 if _failures == 0 else 1)

func _check_allowlist() -> void:
	for kind: String in PlayerBody.KINDS:
		_check(PlayerBody.valid(kind) and PlayerBody.preference(kind) == kind, "known body " + kind)
		_check(ResourceLoader.exists(PlayerBody.strip_path(kind)), "every body has baked art: " + kind)
	for bad: Variant in ["robot", "Human", "res://assets/characters/union/sweeper.png", 7, null, ["human"]]:
		_check(not PlayerBody.valid(bad) and PlayerBody.preference(bad) == PlayerBody.HUMAN,
			"unknown bodies narrow to human: " + str(bad))
	_check(PlayerBody.strip_path("res://x") == PlayerBody.strip_path(PlayerBody.HUMAN),
		"a path never reaches resource loading")
	_check(PlayerBody.label(PlayerBody.SYNTHETIC) == "FREE AGENT", "canon name in the menu")
	# Idle breathes at rest; the gait follows distance walked, not the clock.
	_check(PlayerBody.frame(5.0, 0.0, 0.0) == 1 and PlayerBody.frame(7.9, 99.0, 0.1) == 3, "idle cells at rest")
	var stride: float = EnemyAnimation.STRIDE_METRES / PlayerBody.WALK_FRAMES
	for step: int in range(8):
		var walking: int = PlayerBody.frame(0.0, stride * step + 0.01, 3.0)
		_check(walking == PlayerBody.IDLE_FRAMES + step % PlayerBody.WALK_FRAMES, "walk cell %d" % step)

func _check_hello_and_welcome() -> void:
	for role: String in ["human", "agent", "spectator"]:
		for body: String in PlayerBody.KINDS:
			var network: CaptureNetwork = CaptureNetwork.new()
			network.role = role
			network.player_name = "Same name for every body"
			network.requested_body = body
			network.send_hello()
			var hello: Dictionary = network.sent[0]
			_check(hello["gameplay_version"] == network.GAMEPLAY_VERSION and int(hello["gameplay_version"]) >= PlayerBody.VERSION,
				"hello advertises the current gameplay and body capabilities")
			if role == "spectator":
				_check(not hello.has("body"), "a spectator asks for no body")
			else:
				_check(hello["body"] == body and hello["role"] == role, "the body never implies the control role")
			# A resumed pawn keeps its own body, whatever this profile asked.
			var other: String = PlayerBody.SYNTHETIC if body == PlayerBody.HUMAN else PlayerBody.HUMAN
			var welcome: Dictionary = {"type":"welcome", "role":role,
				"player_id":null if role == "spectator" else "self"}
			if role != "spectator":
				welcome["body"] = other
			welcome["playlist"] = "Compliance Yard"
			network._handle_message(JSON.stringify(welcome))
			_check(network.welcome_map == "Compliance Yard", "admission retains the server map")
			_check(network.accepted_body == ("" if role == "spectator" else other), "the server's body wins")
			network.free()
	var legacy: CaptureNetwork = CaptureNetwork.new()
	legacy.role = "human"
	legacy.requested_body = PlayerBody.SYNTHETIC
	legacy._handle_message('{"type":"welcome","role":"human","player_id":"self"}')
	_check(legacy.accepted_body == PlayerBody.HUMAN, "an older server's pawn is human, never inferred from the request")
	_check(not legacy.fun_metrics and not legacy.take_fun_metrics_notice(), "a Welcome without the notice keeps no tally")
	var tallied: CaptureNetwork = CaptureNetwork.new()
	tallied.role = "human"
	tallied._handle_message('{"type":"welcome","role":"human","player_id":"self","fun_metrics":true}')
	_check(tallied.fun_metrics and tallied.take_fun_metrics_notice() and not tallied.take_fun_metrics_notice(),
		"a fun tally is told once per Welcome")
	tallied.free()
	var garbled: CaptureNetwork = CaptureNetwork.new()
	garbled.role = "human"
	var garbled_errors: Array[String] = []
	garbled.server_error.connect(func(message: String) -> void: garbled_errors.append(message))
	garbled._handle_message('{"type":"welcome","role":"human","player_id":"self","fun_metrics":"yes"}')
	_check(garbled_errors.size() == 1 and not garbled.fun_metrics, "a notice that is not a boolean closes the connection")
	garbled.free()
	legacy.free()
	for case: Array in [["spectator", "human"], ["human", "robot"], ["agent", 4], ["human", "res://x.png"]]:
		var data: Dictionary = {"type":"welcome", "role":case[0], "player_id":"self", "body":case[1]}
		_check(not PlayerBody.welcome_error(data, case[0]).is_empty(), "inconsistent welcome rejected: " + str(case))
		var network: CaptureNetwork = CaptureNetwork.new()
		network.role = case[0]
		var errors: Array[String] = []
		network.server_error.connect(func(message: String) -> void: errors.append(message))
		network._handle_message(JSON.stringify(data))
		_check(errors.size() == 1 and network.accepted_body.is_empty(), "a bad welcome closes: " + str(case))
		network.free()
	for players: Array in [[{"id":"a", "body":12}], [{"id":"a", "body":"robot"}], [{"id":"a", "body":{}}]]:
		_check(not PlayerBody.snapshot_error({"players":players}).is_empty(), "bad snapshot body: " + str(players))
	_check(PlayerBody.snapshot_error({"players":[{"id":"a"}, {"id":"b", "body":"synthetic"}]}).is_empty(),
		"absent bodies (Union actors, the boss, older servers) are fine")

func _check_pawn() -> void:
	var strip: Dictionary[String, String] = {}
	for kind: String in PlayerBody.KINDS:
		strip[kind] = PlayerBody.strip_path(kind)
	var pawn: Node3D = load("res://scenes/player.tscn").instantiate()
	root.add_child(pawn)
	await process_frame
	pawn.call("set_player_data", "a1", "Dead Air Dan")
	var body: Sprite3D = pawn.get_node("Body")
	var legacy: Texture2D = body.texture
	var state: Dictionary = {"id":"a1", "name":"Dead Air Dan", "x":0.0, "y":1.5, "z":0.0, "yaw":0.0,
		"hp":100, "armor":0, "score":0, "weapon":"Rail"}
	pawn.call("update_state", state, 1)
	_check(body.texture == legacy and str(pawn.get("body_kind")).is_empty(), "no body keeps the legacy look")
	pawn.call("set_predicted_position", Vector3(2.0, 1.5, 0.0), 5.0)
	state["x"] = 1.0
	state["hp"] = 75
	state["weapon"] = "Tack"
	pawn.call("update_state", state, 2)
	pawn.call("_process", 1.0 / 60.0)
	_check(is_equal_approx(pawn.position.x, 2.0) and is_equal_approx(pawn.get("target_position").x, 1.0),
		"local prediction presents its own position while retaining snapshot position")
	_check(pawn.get("hp") == 75 and pawn.get("current_weapon") == "Tack",
		"authoritative snapshot health and weapon still update during prediction")
	_check(is_equal_approx(float(pawn.get("presentation_speed")), 5.0),
		"local movement feedback uses predicted velocity rather than a one-frame position jump")
	pawn.call("clear_predicted_position")
	_check(is_equal_approx(pawn.position.x, 1.0), "snapshot fallback snaps to retained authoritative position")
	pawn.call("_update_body_color", true)
	_check(not FactionPalette.is_red(body.modulate) and FactionPalette.is_warm_light(body.modulate),
		"a hit flashes a strip warm, never a red wash")
	pawn.set("hit_flash_timer", 0.0)
	state["x"] = 0.0
	state["hp"] = 100
	state["weapon"] = "Rail"
	state["body"] = PlayerBody.SYNTHETIC
	pawn.call("update_state", state, 2)
	_check(body.texture.resource_path == strip[PlayerBody.SYNTHETIC], "the accepted body is worn")
	var live: SkinnedCharacter = pawn.get("character_view") as SkinnedCharacter
	_check(live != null and live.kind == PlayerBody.SYNTHETIC and not body.visible,
		"accepted synthetic uses its live weighted mesh; strip remains a fallback")
	pawn.call("_process", 0.05)
	var hand: Transform3D = live.transform * live.hand_transform()
	_check((pawn.get("_held_root") as Node3D).position.distance_to(hand.origin) < 0.00001,
		"carried presentation follows the posed skinned hand")
	pawn.call("set_local_fp", true)
	_check(not live.visible and not (pawn.get("_held_root") as Node3D).visible and not body.visible,
		"first-person hides the full skin and carried effects")
	pawn.call("set_local_fp", false)
	_check(live.visible and (pawn.get("_held_root") as Node3D).visible and not body.visible,
		"leaving first-person restores only the live body")
	_check(body.hframes == 8 and body.vframes == 1, "idle and walk cells")
	_check(is_equal_approx(body.pixel_size, EnemyAnimation.VIEW_SIZE / EnemyAnimation.TILE),
		"the same field as the Union bake, never enlarged")
	_check(is_equal_approx(body.position.y + 1.5, EnemyAnimation.CENTRE_HEIGHT), "feet on the floor")
	_check((pawn.get_node("Label3D") as Label3D).position.y + 1.5 < 2.3, "the plate sits just over the head")
	_check(body.modulate == Color.WHITE, "a free body keeps its own palette")
	_check_live_dress(pawn, live)
	state["team"] = "coalition"
	pawn.call("update_state", state, 3)
	_check(body.modulate == Color.WHITE, "the free coalition side keeps the free palette")
	_check(pawn.get("player_color") == MatchRules.COALITION_LABEL, "the side still reads on the plate")
	_check(live.livery == "free" and live.accent == FactionPalette.FREE_AMBER and _tape_shown(live),
		"the free coalition wears warm amber tape over its own art")
	_check(_untinted(live), "no whole-body tint on the free coalition side")
	pawn.call("set_team_relation", "foe")
	_check(_untinted(live) and body.modulate == Color.WHITE and live.accent == FactionPalette.FREE_AMBER,
		"a free foe in first person is never washed toward Union red")
	_check((pawn.get_node("Label3D") as Label3D).modulate == MatchRules.COALITION_LABEL,
		"a free foe's THEIRS plate keeps the free side's amber")
	_check(_edge_shape(pawn) == "open" and _edge_accent(pawn) == FactionPalette.FREE_AMBER,
		"the free side's nameplate edge is an open amber frame, its side read by shape")
	var edge_node: Sprite3D = pawn.get_node_or_null("Label3D/PlateEdge") as Sprite3D
	_check(edge_node != null and edge_node.position.y > 0.0,
		"the nameplate edge sits over the words, so a plate grown with range never covers the head")
	pawn.call("set_team_relation", "mate")
	_check(_untinted(live) and body.modulate == Color.WHITE, "a mate is not brightened by a body tint either")
	pawn.call("set_team_relation", "")
	state["team"] = "union"
	pawn.call("update_state", state, 4)
	_check(body.modulate.get_luminance() < 0.8, "a strip on the Union side still approximates dark livery")
	_check(live.livery == "union" and live.accent == FactionPalette.UNION_RED and _tape_shown(live)
		and _visor_shown(live), "the Union side wears issued livery: red armbands and a red visor")
	var issued: StandardMaterial3D = _live_material(live)
	_check(issued.albedo_color == Color.WHITE and issued.albedo_texture != live._materials[issued],
		"issued livery recolours the art, not a multiply over it")
	pawn.call("set_team_relation", "foe")
	_check((pawn.get_node("Label3D") as Label3D).modulate == MatchRules.UNION_LABEL,
		"Union red marks an actual Union foe")
	_check(_edge_shape(pawn) == "solid" and _edge_accent(pawn) == FactionPalette.UNION_RED,
		"the Union side's nameplate edge is a solid red bar")
	pawn.call("set_team_relation", "")
	state.erase("team")
	pawn.call("update_state", state, 4)
	_check(live.livery == "free" and not _visor_shown(live) and _untinted(live), "leaving the side restores the free body")
	_check(_edge_shape(pawn) == "", "a sideless fighter wears no team edge")
	state["body"] = PlayerBody.HUMAN
	state["name"] = "COMPLIANCE-DRONE"
	pawn.call("update_state", state, 5)
	_check(body.texture.resource_path == strip[PlayerBody.HUMAN], "the body follows the server, never the callsign")
	_check((pawn.get("character_view") as SkinnedCharacter).kind == PlayerBody.HUMAN,
		"accepted body replacement changes the live model independently of callsign")
	state["body"] = "robot"
	pawn.call("update_state", state, 6)
	_check(pawn.get("body_kind") == PlayerBody.HUMAN, "an unknown body changes nothing")
	# A missing replacement model must restore the existing strip arrangement,
	# including carried nodes that previously followed a live hand.
	var retained_source: Variant = SkinnedCharacter._packed[PlayerBody.SYNTHETIC]
	state["body"] = PlayerBody.HUMAN
	state["weapon"] = "Tack"
	pawn.call("update_state", state, 7)
	pawn.call("_process", 0.05)
	var carried: MeshInstance3D = pawn.get("_held_model") as MeshInstance3D
	_check(carried != null and carried.visible and carried.mesh == GunModel.carried_mesh("Tack")
		and not (pawn.get("weapon_sprite") as Sprite3D).visible,
		"the accepted live pistol is the modelled gun itself, not a profile card")
	state["weapon"] = "Sniper"
	pawn.call("update_state", state, 7)
	pawn.call("_process", 0.05)
	_check((pawn.get("weapon_sprite") as Sprite3D).flip_h and (pawn.get("weapon_sprite") as Sprite3D).visible and not carried.visible,
		"the drawn Sniper profile, muzzle on image left, is reflected")
	SkinnedCharacter._packed[PlayerBody.SYNTHETIC] = null
	state["body"] = PlayerBody.SYNTHETIC
	state["weapon"] = "Rail"
	pawn.call("update_state", state, 8)
	_check(pawn.get("character_view") == null and pawn.get("_held_root") == null and body.visible,
		"failed replacement selects the visible strip and retires its old carried root")
	_check((pawn.get("weapon_sprite") as Node3D).get_parent() == body and (pawn.get("muzzle") as Node3D).get_parent() == body,
		"fallback weapon and muzzle return to the strip")
	_check((pawn.get("weapon_sprite") as Node3D).position.is_equal_approx(Vector3(0.34, 0.0, 0.02)),
		"fallback restores the strip weapon anchor")
	_check(not (pawn.get("weapon_sprite") as Sprite3D).flip_h,
		"fallback clears the previous live profile's reflected direction")
	SkinnedCharacter._packed[PlayerBody.SYNTHETIC] = retained_source
	pawn.queue_free()
	var enemy: Node3D = load("res://scenes/player.tscn").instantiate()
	root.add_child(enemy)
	await process_frame
	enemy.call("set_player_data", "u1", "clerk-1")
	enemy.call("update_state", {"id":"u1", "name":"clerk-1", "x":0.0, "y":1.5, "z":0.0, "yaw":0.0, "hp":60,
		"weapon":"Tack", "body":PlayerBody.SYNTHETIC, "campaign":{"side":"union", "kind":"clerk", "phase":"idle",
		"phase_started":1, "phase_ends":1}}, 1)
	_check(str(enemy.get("body_kind")).is_empty(), "a Union actor never wears a participant body")
	enemy.queue_free()
	await process_frame

## A sideless fighter: its own art, tape in its checked callsign colour.
func _check_live_dress(pawn: Node3D, live: SkinnedCharacter) -> void:
	var own: Color = pawn.get("player_color")
	_check(not FactionPalette.is_red(own) and not FactionPalette.is_cyan(own) and not FactionPalette.is_off_white(own),
		"a callsign colour avoids the reserved hues: " + own.to_html(false))
	_check(live.livery == "free" and live.accent == own and _tape_shown(live) and not _visor_shown(live),
		"a free-for-all body wears its callsign colour as tape, never a visor")
	_check(_untinted(live), "a free-for-all body carries no whole-body tint")
	_check(str(pawn.get("body_scheme_note")).is_empty(), "the composed body passes the colour picker rule as chosen")

static func _live_material(live: SkinnedCharacter) -> StandardMaterial3D:
	return live._materials.keys()[0] as StandardMaterial3D

static func _untinted(live: SkinnedCharacter) -> bool:
	for material: StandardMaterial3D in live._materials:
		if material.albedo_color != Color.WHITE or material.albedo_texture != live._materials[material]:
			return false
	return true

static func _tape_shown(live: SkinnedCharacter) -> bool:
	var shown: int = 0
	for part: MeshInstance3D in live.accent_parts():
		if part.name == "AccentTape" and part.visible:
			shown += 1
	return shown == 2

## "solid" or "open" for the shown nameplate edge, or empty when none shows.
static func _edge_shape(pawn: Node3D) -> String:
	var edge: Sprite3D = pawn.get_node_or_null("Label3D/PlateEdge") as Sprite3D
	if edge == null or not edge.visible or edge.texture == null:
		return ""
	var image: Image = edge.texture.get_image()
	var middle: Vector2i = image.get_size() / 2
	if image.get_pixelv(middle).is_equal_approx(image.get_pixel(1, 1)):
		return "solid"
	return "open" if image.get_pixelv(middle).is_equal_approx(image.get_pixel(0, 0)) else "?"

## The accent colour of the shown nameplate edge, one cell inside its ink rim.
static func _edge_accent(pawn: Node3D) -> Color:
	var edge: Sprite3D = pawn.get_node_or_null("Label3D/PlateEdge") as Sprite3D
	if edge == null or edge.texture == null:
		return Color(0, 0, 0, 0)
	return edge.texture.get_image().get_pixel(1, 1)

static func _visor_shown(live: SkinnedCharacter) -> bool:
	for part: MeshInstance3D in live.accent_parts():
		if part.name == "UnionVisor":
			return part.visible
	return false

func _check_bake() -> void:
	var folder: String = "res://assets/characters/free/"
	var manifest: Variant = JSON.parse_string(FileAccess.get_file_as_string(folder + "manifest.json"))
	if not manifest is Dictionary or not manifest.get("sources") is Dictionary or not manifest.get("entries") is Array:
		_check(false, "the bake manifest describes its sources and outputs")
		return
	for source: String in manifest["sources"]:
		_check(FileAccess.get_sha256(source) == manifest["sources"][source], "rebake after changing " + source)
	_check((manifest["entries"] as Array).size() == PlayerBody.KINDS.size(), "one strip per body")
	for entry: Dictionary in manifest["entries"]:
		var file: String = folder + str(entry["file"])
		_check(PlayerBody.KINDS.has(entry.get("body")) and FileAccess.get_sha256(file) == entry["sha256"],
			"strip matches its receipt: " + file)
		var image: Image = Image.load_from_file(ProjectSettings.globalize_path(file))
		if image == null:
			_check(false, "strip loads: " + file)
			continue
		image.convert(Image.FORMAT_RGBA8)
		_check(image.get_size() == Vector2i(EnemyAnimation.TILE * 8, EnemyAnimation.TILE), "strip layout: " + file)
		# The free palette never borrows the Union's red, and reads light where
		# issue reads black.
		var union_pixels: int = 0
		var opaque: int = 0
		var light: float = 0.0
		for y: int in range(image.get_height()):
			for x: int in range(image.get_width()):
				var colour: Color = image.get_pixel(x, y)
				if colour.a < 0.5:
					continue
				opaque += 1
				light += colour.get_luminance()
				for red: Color in UNION_RED:
					if _near(colour, red):
						union_pixels += 1
		_check(opaque > 4000 and union_pixels == 0, "%s has %d Union red pixels of %d" % [file, union_pixels, opaque])
		_check(light / maxf(opaque, 1.0) > 0.3, "%s reads light: mean luminance %.2f" % [file, light / maxf(opaque, 1.0)])

static func _near(a: Color, b: Color) -> bool:
	return absf(a.r - b.r) + absf(a.g - b.g) + absf(a.b - b.b) < 0.09
