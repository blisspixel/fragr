extends SceneTree

## Headless gate for directional live grenade proximity warnings.
## Run: godot --path client --headless --script res://scripts/test_grenade_warning.gd

var _failures: int = 0


func _initialize() -> void:
	call_deferred("_run")


func _check(condition: bool, message: String) -> void:
	if not condition:
		_failures += 1
		push_error("test_grenade_warning: " + message)


func _run() -> void:
	var warning: GrenadeWarning = GrenadeWarning.new()
	root.add_child(warning)
	await process_frame
	_check(not warning.visible and warning.entries.is_empty(), "starts hidden without grenades")

	# Filters range (> 6.5 m), rejects malformed entries, sorts closest-first, caps at MAX_MARKS.
	var snap: Dictionary = {
		"grenades": [
			{"id": 1, "position": [0.0, 0.0, -9.0], "fuse_ticks": 20},
			{"id": 2, "position": [5.0, 0.0, 0.0], "fuse_ticks": 30},
			{"id": 3, "position": [0.0, 0.0, -2.0], "fuse_ticks": 10},
			{"id": 4, "position": [-3.5, 0.0, 0.0], "fuse_ticks": 25},
			{"id": 5, "position": [0.0, 0.0, 4.0], "fuse_ticks": 12},
			{"id": 6, "position": [NAN, 0.0, 0.0], "fuse_ticks": 10},
			"bad-entry",
		]
	}
	warning.apply_snapshot(snap, Vector3.ZERO, Basis.IDENTITY, true)
	_check(warning.visible, "visible when live grenades are within danger range")
	_check(warning.entries.size() == GrenadeWarning.MAX_MARKS, "capped to closest MAX_MARKS threats: " + str(warning.entries.size()))
	_check(is_equal_approx(float(warning.entries[0]["distance"]), 2.0), "closest grenade sorted first")
	_check(int(warning.entries[0]["fuse_ticks"]) == 10, "retains fuse ticks for urgency")

	# Underfoot grenade never produces NaN direction.
	warning.apply_snapshot({"grenades": [{"id": 9, "position": [0.0, 0.0, 0.0], "fuse_ticks": 8}]}, Vector3.ZERO, Basis.IDENTITY, true)
	_check(warning.visible and warning.entries.size() == 1 and bool(warning.entries[0]["underfoot"]), "underfoot grenade handled cleanly")

	# Advancing with reduced_motion keeps entry state intact without errors.
	warning.advance(0.1, Basis.IDENTITY, true)
	_check(warning.reduced_motion and warning.visible, "advance respects reduced_motion")

	# Inactive view clears immediately.
	warning.apply_snapshot(snap, Vector3.ZERO, Basis.IDENTITY, false)
	_check(not warning.visible and warning.entries.is_empty(), "inactive view clears warnings")

	# HUD seam.
	var scene: Node = load("res://scenes/main.tscn").instantiate()
	var hud: CanvasLayer = scene.get_node("HUD")
	scene.remove_child(hud)
	scene.free()
	root.add_child(hud)
	await process_frame
	_check(hud.get("grenade_warning") is GrenadeWarning, "HUD owns one GrenadeWarning")
	hud.update_grenade_warning(snap, Vector3.ZERO, Basis.IDENTITY, true)
	var gw: GrenadeWarning = hud.get("grenade_warning") as GrenadeWarning
	_check(gw.visible and gw.entries.size() == GrenadeWarning.MAX_MARKS, "HUD updates GrenadeWarning from snapshot")
	hud.update_grenade_warning(snap, Vector3.ZERO, Basis.IDENTITY, false)
	_check(not gw.visible, "HUD clears GrenadeWarning when inactive")

	warning.queue_free()
	var retirement: ClientRetirement = ClientRetirement.for_tree(self)
	retirement.track_audio(hud)
	var chime: HitChime = hud.get("hit_chime") as HitChime
	if chime != null:
		chime.silence()
	var sab: SabotageHud = hud.get("sabotage_hud") as SabotageHud
	if sab != null:
		sab.silence()
	hud.queue_free()
	_check(await retirement.drain(), "HUD retires cleanly after grenade warning checks")
	if _failures == 0:
		print("test_grenade_warning: PASS")
	quit(0 if _failures == 0 else 1)
