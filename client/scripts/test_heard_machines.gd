extends SceneTree

## Reviewed vehicle, jetpack, Paver and charge recordings replace the sine cues.
var _failures: int = 0

func _initialize() -> void:
	call_deferred("_run")

func _check(ok: bool, reason: String) -> void:
	if not ok:
		_failures += 1
		push_error("test_heard_machines: " + reason)

func _pcm(stream: AudioStreamWAV, looped: bool, reason: String) -> void:
	_check(stream != null, reason + " loads")
	if stream == null:
		return
	_check(stream.get_length() > 0.05, reason + " has a duration")
	if looped:
		_check(stream.loop_mode == AudioStreamWAV.LOOP_FORWARD and stream.loop_end > stream.loop_begin, reason + " loops")
	else:
		_check(stream.loop_mode == AudioStreamWAV.LOOP_DISABLED, reason + " plays once")

func _run() -> void:
	for kind: String in ["jeep", "motorcycle", "boat", "light_aircraft"]:
		_pcm(VehicleAudio._recorded(kind), true, kind)
	_pcm(WorksAudio.jet_thrust(), true, "jetpack")
	_pcm(WorksAudio.projector_charge(), false, "projector")
	_pcm(WorksAudio.work_thud(), false, "thud")
	var beep: AudioStreamWAV = SabotageAudio.beep()
	_pcm(beep, false, "beep")
	# The last five seconds beep twice a second. A longer take would smear.
	_check(beep == null or beep.get_length() < 0.45, "beep finishes inside the fast timer")
	_pcm(SabotageAudio.hum(), true, "hum")
	_pcm(SabotageAudio.arm(), false, "arm")
	_pcm(SabotageAudio.planted(), false, "planted")
	_pcm(SabotageAudio.defused(), false, "defused")
	_pcm(SabotageAudio.detonation(), false, "detonation")
	if _failures == 0:
		print("test_heard_machines: PASS")
	else:
		push_error("test_heard_machines: %d failure(s)" % _failures)
	quit(0 if _failures == 0 else 1)
