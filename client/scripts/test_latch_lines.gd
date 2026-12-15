extends SceneTree

## Latch's lines in Levels 12, 13, 14 and 16 follow server facts: said once
## when a fact turns true in play, never for a fact already true when this
## client first saw the attempt, and again after a retry.
var failures: int = 0

func _initialize() -> void:
	set_meta("fragr_automated", true)
	_run.call_deferred()

func _check(value: bool, message: String) -> void:
	if not value:
		failures += 1
		push_error("test_latch_lines: " + message)

static func state(id: String, attempt: int, facts: Dictionary) -> Dictionary:
	return {"id": id, "attempt": attempt, "phase": "in_progress", facts.keys()[0]: facts.values()[0]}

func _said(lines: LatchLines) -> Array[String]:
	var said: Array[String] = []
	lines.caption.line_said.connect(func(text: String) -> void: said.append(text))
	return said

func _check_recordings() -> void:
	var keys: Array[String] = ["STILL_HERE_LINE_LATCH_SCORE", "STILL_HERE_LINE_MARA_VOTE_RESULT"]
	keys.append_array(LatchLines.LINES.values())
	keys.append_array(M17Office.VOSS_LINES)
	keys.append_array(M18Transit.ARRIVAL_LINES)
	keys.append_array(M18Transit.SUPERVISOR_LINES)
	keys.append_array(M18Transit.AFTER_LINES)
	keys.append_array(["M20_LATCH_EVEN", "M20_TERN_POLITE"])
	keys.append_array(StillHereRefuge.LINES.values())
	var original: String = TranslationServer.get_locale()
	var paths: Dictionary[String, bool] = {}
	for locale: String in LocalExceptionLocalization.available_locales():
		TranslationServer.set_locale(locale)
		for key: String in keys:
			var clip: AudioStream = SpeakerCaption.recording_for(key)
			_check(clip != null and clip.get_length() > 0.0, locale + " playable " + key)
			_check(not tr(key).is_empty() and tr(key) != key, locale + " translated " + key)
			if clip != null:
				_check(not paths.has(clip.resource_path), "distinct " + clip.resource_path)
				paths[clip.resource_path] = true
	TranslationServer.set_locale(original)
	var caption := SpeakerCaption.new()
	root.add_child(caption)
	caption.say_keys(["STILL_HERE_LINE_MORNING_NEWS", "STILL_HERE_LINE_SORREL_DOORS"])
	_check(caption.voice.bus == &"Voice" and caption.voice.playing, "recording uses Voice")
	var first: AudioStream = caption.voice.stream
	if first != null:
		caption.advance(first.get_length() - 0.1)
		_check(caption.showing() == tr("STILL_HERE_LINE_MORNING_NEWS"), "long line stays visible")
		caption.advance(SpeakerCaption.LINE_SECONDS + 1.0)
		_check(caption.voice.stream == SpeakerCaption.recording_for("STILL_HERE_LINE_SORREL_DOORS"), "reply starts with its caption")
	caption.clear()
	_check(not caption.voice.playing and caption.showing().is_empty(), "clear stops voice and text")
	caption.say(["A quiet line"])
	await process_frame
	var short_width: float = caption.label.size.x
	_check(caption.label.get_theme_stylebox("normal").get_content_margin(SIDE_LEFT) >= 16, "captions have a padded background")
	_check(caption.showing() == "A quiet line" and not caption.voice.playing, "caption-only scenes stay silent")
	caption.clear()
	caption.say(["A long translated sentence that wraps over more than one line. ".repeat(3)])
	await process_frame
	await process_frame
	var box: Rect2 = caption.label.get_global_rect()
	_check(box.size.x > short_width and box.size.x <= 1280.0 and caption.label.get_line_count() > 1, "long captions wrap and short ones fit their text")
	_check(box.end.y <= root.get_visible_rect().size.y - 300.0, "caption clears the spectator legend")
	_check(SpeakerCaption.recording_for("../wrong") == null, "invalid key refused")
	caption.free()

func _run() -> void:
	_check_recordings()
	var lines := LatchLines.new()
	root.add_child(lines)
	var said: Array[String] = _said(lines)
	var line := func(key: String) -> String: return TranslationServer.translate(key)

	# Level 12: the workers come out of their frames in play.
	var closed: Dictionary = state(MissionState.M12_ID, 1, {"m12": {"challenges": {"workers_released": false}}})
	var open: Dictionary = state(MissionState.M12_ID, 1, {"m12": {"challenges": {"workers_released": true}}})
	lines.apply_state(closed)
	_check(said.is_empty(), "nothing is said before the workers are out")
	lines.apply_state(open)
	lines.apply_state(open)
	_check(said == [line.call("M12_LATCH_FRAMES")], "the frames line is said once: %s" % [said])
	_check(not str(said[0] if not said.is_empty() else "").is_empty() and said[0] != "M12_LATCH_FRAMES", "the line is translated")
	# A retry says it again when it happens again.
	said.clear()
	var retry_closed: Dictionary = closed.duplicate(true)
	retry_closed["attempt"] = 2
	var retry_open: Dictionary = open.duplicate(true)
	retry_open["attempt"] = 2
	lines.apply_state(retry_closed)
	lines.apply_state(retry_open)
	_check(said.size() == 1, "a retry earns the line again")

	# A late join that finds the workers already out says nothing.
	said.clear()
	lines.clear()
	lines.apply_state(open)
	_check(said.is_empty(), "a late join restages nothing")

	# Level 13: the overseer surrenders, then the workers answer.
	said.clear()
	lines.clear()
	lines.apply_state(state(MissionState.M13_ID, 1, {"m13": {"overseer_surrendered": false, "challenges": {}}}))
	lines.apply_state(state(MissionState.M13_ID, 1, {"m13": {"overseer_surrendered": true, "challenges": {}}}))
	lines.apply_state(state(MissionState.M13_ID, 1, {"m13": {"overseer_surrendered": true, "challenges": {"workers": ["volunteer", "leave", "stay"]}}}))
	_check(said == [line.call("M13_LATCH_ASK"), line.call("M13_LATCH_THEIR_CALL")], "the quarters lines in order: %s" % [said])

	# Level 14: the depot is taken and the jeep is the party's.
	said.clear()
	lines.apply_state(state(MissionState.M14_ID, 1, {"m14": {"completed": ["arrival"]}}))
	lines.apply_state(state(MissionState.M14_ID, 1, {"m14": {"completed": ["arrival", "depot_secured"]}}))
	_check(said == [line.call("M14_LATCH_YOU_DRIVE")], "the jeep line: %s" % [said])

	# Level 16: Latch walks onto the forecourt; a snapshot that already has
	# Latch at first sight is a resume and says nothing.
	said.clear()
	var avenue: Dictionary = state(MissionState.M16_ID, 1, {"m16": {}})
	var latch: Dictionary = {"x": 16.0, "z": 16.0, "campaign": {"side": "companion", "phase": "following", "phase_started": 0}}
	var near_latch: Dictionary = {"x": 25.0, "z": 2.0, "campaign": {"side": "companion", "phase": "following", "phase_started": 0}}
	var party: Dictionary = {"x": 26.5, "z": 0.0, "campaign": {"side": "participant"}}
	lines.apply_state(avenue)
	lines.apply_snapshot({"players": [party]})
	_check(said.is_empty(), "nobody rides with the party")
	lines.apply_snapshot({"players": [party, latch]})
	_check(said.is_empty(), "Latch says nothing out of sight in the lane")
	lines.apply_snapshot({"players": [party, near_latch]})
	lines.apply_snapshot({"players": [party, near_latch]})
	_check(said == [line.call("M16_LATCH_NO_STEERING")], "the arrival line once, on reaching the party: %s" % [said])
	said.clear()
	lines.clear()
	lines.apply_state(avenue)
	lines.apply_snapshot({"players": [party, near_latch]})
	_check(said.is_empty(), "a resume past the arrival says nothing")

	# Another level clears it; malformed facts say nothing.
	said.clear()
	lines.apply_state({"id": MissionState.M17_ID, "attempt": 1, "phase": "in_progress"})
	lines.apply_state(state(MissionState.M12_ID, 1, {"m12": "broken"}))
	lines.apply_snapshot({"players": [party, near_latch]})
	_check(said.is_empty(), "malformed or foreign facts say nothing")

	lines.queue_free()
	await process_frame
	_check(await ClientRetirement.for_tree(self).drain(), "all speech retired")
	if failures == 0:
		print("test_latch_lines: PASS")
	quit(1 if failures > 0 else 0)
