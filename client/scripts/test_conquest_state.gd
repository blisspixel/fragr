extends SceneTree

var failures: Array[String] = []
var accepted: int = 0
var refused: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	call_deferred("_run")

func _check(ok: bool, label: String) -> void:
	if not ok:
		failures.append(label)

static func snapshot() -> Dictionary:
	var points: Array = []
	var positions: Array = [[-105, 0, 65], [-100, 0, -35], [0, 0, -70], [100, 0, -35], [105, 0, 65]]
	for index: int in range(5):
		points.append({"id": ConquestState.SITES[index], "position": positions[index], "radius": 8.0,
			"owner": null, "capturing": null, "progress": 0, "contested": false})
	return {"type": "snapshot", "tick": 100, "players": [], "conquest": {"tickets": {"union": 200, "coalition": 200},
		"initial_tickets": 200, "capture_ticks": 160, "points": points}}

func _run() -> void:
	_check(ConquestState.validation_error({}).is_empty(), "ordinary snapshots remain compatible")
	_check(ConquestState.validation_error(snapshot()).is_empty(), "five neutral sites valid")
	_check(MatchRules.teams(MatchRules.parse({"mode": "conquest"})), "conquest assigns teams")
	for invalid: Array in [["radius", NAN], ["position", [0, INF, 0]], ["progress", 161],
		["owner", "other"], ["capturing", "other"], ["contested", 1], ["extra", true]]:
		var sample: Dictionary = snapshot()
		sample.conquest.points[0][invalid[0]] = invalid[1]
		_check(not ConquestState.validation_error(sample).is_empty(), "refuse malformed site " + str(invalid[0]))
	for key: String in ["tickets", "initial_tickets", "capture_ticks", "points"]:
		var sample: Dictionary = snapshot()
		sample.conquest.erase(key)
		_check(not ConquestState.validation_error(sample).is_empty(), "require " + key)
	var sample: Dictionary = snapshot()
	sample.conquest.points[1].id = "harbour"
	_check(not ConquestState.validation_error(sample).is_empty(), "duplicate site refused")
	sample = snapshot()
	sample.conquest.tickets.union = 201
	_check(not ConquestState.validation_error(sample).is_empty(), "ticket overflow refused")
	sample = snapshot()
	sample.conquest.points[0].progress = 1
	_check(not ConquestState.validation_error(sample).is_empty(), "progress requires capturing side")
	var network: Node = load("res://scripts/net_client.gd").new()
	network.snapshot_received.connect(func(_data: Dictionary) -> void: accepted += 1)
	network.server_error.connect(func(_problem: String) -> void: refused += 1)
	network._requires_conquest = true
	network._handle_message(JSON.stringify(snapshot()))
	_check(accepted == 1, "native boundary delivers complete conquest state")
	var absent: Dictionary = snapshot()
	absent.erase("conquest")
	network._handle_message(JSON.stringify(absent))
	_check(refused == 1 and accepted == 1, "conquest match refuses missing state")
	network.free()
	var markers: ArenaConquest = ArenaConquest.new()
	root.add_child(markers)
	var hud: ConquestHud = ConquestHud.new()
	root.add_child(hud)
	sample = snapshot()
	markers.apply(sample)
	hud.apply(sample)
	_check(markers.markers.size() == 5 and hud.visible, "five markers and HUD presented")
	sample.conquest.points[0].owner = "union"
	sample.conquest.points[0].capturing = "coalition"
	sample.conquest.points[0].progress = 80
	sample.conquest.points[0].contested = true
	markers.apply(sample)
	hud.apply(sample)
	_check(hud.state.points[0].progress == 80 and hud.state.points[0].contested, "contest retains exact server progress")
	# The bleed: under the line the counter pulses red on a level baseline,
	# a siren sounds at once and every four seconds, and the last tickets
	# add a heartbeat. The harness counts the cues; headless audio would keep
	# their playbacks past exit, so the streams are unloaded here.
	for cue: String in ["_siren", "_heartbeat"]:
		(hud.get(cue) as AudioStreamPlayer).stream = null
	sample = snapshot()
	sample.conquest.tickets.union = ConquestHud.BLEED_TICKETS
	hud.apply(sample)
	_check(not hud.bleeding, "at the line is not bleeding")
	sample.conquest.tickets.union = ConquestHud.BLEED_TICKETS - 1
	hud.apply(sample)
	_check(hud.bleeding and not hud.last_tickets, "under the line bleeds")
	hud._process(0.1)
	_check(hud.siren_count == 1, "the siren sounds on crossing")
	hud._process(0.4)
	var label: Label = hud.get("_tickets")
	var free_label: Label = hud.get("_tickets_free")
	var plate: ColorRect = hud.get("_flash_union")
	var colour: Color = label.get_theme_color("font_color")
	_check(label.rotation == 0.0 and plate.color.a > 0.5 and colour.get_luminance() < MenuTheme.BONE.get_luminance(), "the bleeding side flashes inverse without tilting")
	_check(not (colour.r > colour.g * 1.5) and not (plate.color.r > plate.color.g * 1.5), "the warning is not Union red")
	_check(free_label.get_theme_color("font_color") == MenuTheme.BONE and (hud.get("_flash_free") as ColorRect).color.a == 0.0, "the healthy side stays bone")
	hud._process(3.6)
	_check(hud.siren_count == 2, "the siren repeats every four seconds: %d" % hud.siren_count)
	_check(hud.heartbeat_count == 0, "no heartbeat before the last tickets")
	sample.conquest.tickets.union = ConquestHud.LAST_TICKETS
	hud.apply(sample)
	hud._process(0.1)
	_check(hud.last_tickets and hud.heartbeat_count == 1, "the last tickets beat")
	sample = snapshot()
	hud.apply(sample)
	_check(not hud.bleeding and label.get_theme_color("font_color") == MenuTheme.BONE and plate.color.a == 0.0, "a reset round stops the bleed")
	_check(is_equal_approx(ArenaConquest.pennant_height({"owner": null, "progress": 0}, 160), ArenaConquest.PENNANT_LOW), "neutral idle pennant rests at bottom of pole")
	_check(is_equal_approx(ArenaConquest.pennant_height({"owner": null, "progress": 80}, 160), (ArenaConquest.PENNANT_LOW + ArenaConquest.PENNANT_HIGH) * 0.5), "capturing raises pennant halfway at 50%")
	_check(is_equal_approx(ArenaConquest.pennant_height({"owner": "union", "progress": 0}, 160), ArenaConquest.PENNANT_HIGH), "owned flag flies at top of pole")
	_check(is_equal_approx(ArenaConquest.pennant_height({"owner": "union", "progress": 160}, 160), ArenaConquest.PENNANT_LOW), "neutralization lowers pennant to bottom")
	var harbour_marker: Node3D = markers.markers.get("harbour")
	_check(harbour_marker != null and harbour_marker.get_node_or_null("Flagpole") != null, "Conquest marker includes a flagpole")
	hud.apply({})
	markers.apply({})
	_check(not hud.visible and markers.markers.is_empty(), "leave removes state and markers")
	markers.queue_free()
	hud.queue_free()
	await process_frame
	# Stopped playbacks leave the audio server a few mixes later.
	await create_timer(0.3).timeout
	_check(Input.mouse_mode != Input.MOUSE_MODE_CAPTURED, "automated scene never captures pointer")
	if failures.is_empty():
		print("test_conquest_state: PASS")
	else:
		for failure: String in failures:
			push_error(failure)
	quit(0 if failures.is_empty() else 1)
