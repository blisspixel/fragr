extends Node

@onready var net_client = $NetClient
@onready var hud = $HUD
@onready var arena = $Arena
@onready var camera = $SpectatorCamera
@onready var frag_sound = $AudioPlayers/FragSound
@onready var round_start_sound = $AudioPlayers/RoundStartSound
@onready var round_end_sound = $AudioPlayers/RoundEndSound

var players = {}
var pickups = {}
## Rejoin the Duel line once the watcher connection is up (after passing a seat).
var _queue_after_connect: bool = false
var jammer_dish_node = null
var arena_flags: ArenaFlags = null
var arena_vehicles: ArenaVehicles = null
var vehicle_hud: VehicleHud = null
var vehicle_prediction: VehiclePrediction = VehiclePrediction.new()
var pending_seat: String = ""
var arena_conquest: ArenaConquest = null
var conquest_hud: ConquestHud = null
## Sabotage sites and charge; empty outside a Sabotage server.
var arena_sabotage: ArenaSabotage = null
var sabotage_layout: Dictionary = {}
## The joined fighter's side, kept through a death so a fallen fighter still
## watches its own living teammates.
var _sabotage_team: String = ""
## The longest charge clock seen in this plant, for the HUD's draining timer.
var _sabotage_charge_ticks: int = 700
var _sabotage_watching_mates: bool = false
## Respawning team modes (TDM, CTF, Conquest): a fallen fighter's seat. The
## death view shows the killer for a beat, then the camera rides a living
## teammate's eyes until the server returns the body, the way the
## Counter-Strike death camera shows the killer and then a teammate.
const TEAM_SEAT_KILLER_BEAT_USEC: int = 1250000
var _team_seat: bool = false
## The joined fighter's side and last position, kept through a death.
var _seat_team: String = ""
var _seat_spot: Vector3 = Vector3.ZERO
## The teammate a new seat starts on: the one nearest where the fighter fell.
var _seat_pick: Node3D = null
var _seat_down_usec: int = -1
## A side-swap notice waiting for its round to open.
var _sabotage_swap_notice: String = ""
## The round and fighter whose clutch was stamped, and the round whose
## resupply was called, so each is shown once.
var _sabotage_clutch_key: String = ""
var _sabotage_resupply_round: int = -1
var traveling_shots: TravelingShots = null
var jammer_audio: JammerAudio = null
var notary_audio: NotaryAudio = null
var marksman_audio: RangedSweeperAudio = null
# tip_capture latch: keep forced live dish through nods-phase Snapshot nulls.
var tip_force_jammer_dish = false
const JammerDishBuilderScript = preload("res://scripts/jammer_dish.gd")
const StanceChipScript = preload("res://scripts/stance_chip.gd")
const NameplateLayoutScript = preload("res://scripts/nameplate_layout.gd")
var pickup_scene = preload("res://scenes/weapon_pickup.tscn")
var player_scene = preload("res://scenes/player.tscn")
var arena_duel_scene = preload("res://scenes/arena.tscn")
var compliance_yard_scene = preload("res://scenes/arena_compliance_yard.tscn")
var current_map_id := 1

var is_human_player = false
var radio = null
## The optional ambient campaign score; null outside a local campaign.
var campaign_score: CampaignScore = null
## The Host's voiced calls on the Announcer bus, under AudioPlayers.
var host_voice: HostVoice = null
var local_fp_pawn_id = ""
var local_hp_seen = -1
var fp_spawn_flashed = false
## The joined arcade life: alive, down, awaiting respawn, or out (#441).
var local_life: LocalLife = LocalLife.new()
var _frag_identity := FragIdentity.new()
var _joined_ui_team: String = ""
# Mid-join Ended podium shown once per Ended phase.
var ended_podium_shown = false
var action_state = {
	"forward": false,
	"back": false,
	"left": false,
	"right": false,
	"turn_left": false,
	"turn_right": false,
	"fire": false,
	"jump": false,
	"interact": false,
	"throw_grenade": false,
	"place_mine": false,
	"place_remote_mine": false,
	"trigger_remote_mines": false,
	"weapon_swap": null,
	"yaw": 0.0,
	"pitch": 0.0,
	"seq": 0
}

const SPEAK_LINES = [
	"Bricked that clanker.",
	"Six-seven, clear.",
	"Meatproxy down.",
	"Watch the wirehead.",
	"Soft-shell cracked.",
	"Clean 67.",
	"Loophead zeroed.",
	"Scrap on.",
]
var speak_line_index = 0
var pending_weapon_swap = null
var pending_jump: bool = false
## A dodge press waits here until an Action carries it, like a jump tap.
var pending_dodge: bool = false
var _dodge_was_down: bool = false
var pending_fire: bool = false
## A fire press on the podium asks for one more round (`Action.again`).
var pending_again: bool = false
## A ballot in the podium's map vote (`Action.vote`): the map id, or 0.
var pending_vote: int = 0
## The personal bests this round set in the service record, for the podium.
var podium_bests: Array[Dictionary] = []
## A trigger or jump held into a new life stays dead until it is released.
var fire_armed: bool = true
var jump_armed: bool = true
var pending_interact: bool = false
var interact_held: bool = false
var pending_throw: bool = false
var throw_armed: bool = true
var pending_place: bool = false
var place_armed: bool = true
var pending_reload: bool = false
var reload_armed: bool = true
var pending_remote_place: bool = false
var remote_place_armed: bool = true
var pending_remote_trigger: bool = false
var remote_trigger_armed: bool = true
var mission_hud: MissionHud
var m01_intake: M01Intake
var m20_hold: M20HoldStrip
var m02_ward: M02Ward
var m02_correction: M02Correction
var m03_dressing: M03Dressing
var m03_yard: M03Yard
var m04_town: M04Town
var m04_dressing: M04Dressing
var m05_town: M05Town
var m05_dressing: M05Dressing
var m06_port: M06Port
var m08_archive: M08Archive
var m07_town: M07Town
var m09_berth: M09Berth
var m10_ship: M10Ship
var m11_tender: M11Tender
var m13_foundry: M13Foundry
var m14_launch: M14Launch
var m15_stadium: M15Stadium
var m16_avenue: M16Avenue
var m17_office: M17Office
var m18_transit: M18Transit
var m19_works: M19Works
var m20_waterworks: M20Waterworks
## Still Here: the refuge in two worlds, the cover and page between them and
## the ending.
var still_here: StillHereRefuge
var still_here_turn: StillHereTurn
var still_here_page: ScenePlayer
var still_here_coda: StillHereCoda
## The wipe's other ending, for a durable run out of continues in levels 18
## to 20: its pages, then the same fragment, anomaly and credits.
var wipe_failure_page: ScenePlayer
var wipe_failure_coda: StillHereCoda
var _wipe_failure_started: bool = false
## Seconds the fall stays on screen before the ending's pages open.
const WIPE_FAILURE_DELAY: float = 3.0
var surveyor_marks: SurveyorMarks
var m12_habitat: M12Habitat
## Latch's lines in Levels 12, 13, 14 and 16.
var latch_lines: LatchLines
var departure_review: DepartureReview
var _continue_armed: bool = false
var _continue_context: String = ""
var _continue_attempt_sent: int = -1
## A completed local run can go straight on to its saved next mission. The
## boot menu reads LocalMatch.ONWARD_META once and opens Continue Run.
var _onward_released: bool = false
var _onward_armed: bool = false
## Set when a finished durable run has asked to open the next mission.
var onward_requested: bool = false
var _presented_attempt: int = 0
var _event_mission_receipt: String = ""
var _retry_snapshot_tick: int = -1

var arena_cover: ArenaCover = null
var current_map_info: Dictionary = {}
var latest_snapshot: Dictionary = {}
var console: LocalExceptionConsole = null
var pause_menu: PauseMenu = null
var settings: LocalExceptionSettings
var records: PlayerRecords
var _record_save_warning: bool = false
var role_transition: bool = false
var shot_effects: ShotEffects = null
var incoming_feedback: IncomingCombatFeedback = null
var grenade_effects: GrenadeEffects
var walker_view: WalkerView
var auditor_channels: AuditorChannels
var last_shot_tick: int = -1
var _last_damage_flash_tick: int = -1
var local_fire: LocalFireFeedback = LocalFireFeedback.new()
var _local_fire_allowed_last_frame: bool = false
var _receiving_snapshot: bool = false
var _reset_fire_after_snapshot: bool = false
var mouse_capture: MouseCapture
var local_match: LocalMatch
var _leaving: bool = false
## Main-menu Benchmark: score frames, then leave. The owned loopback match
## stops on the way out. A server left up for other people is a different process.
var _benchmark: bool = false
var _benchmark_started: bool = false
var _benchmark_compare: bool = false
## The benchmark is an auto settings run (AutoTune).
var _benchmark_tune: bool = false
## Auto settings' in-match safety valve; null while it is off.
var frame_governor: FrameGovernor = null
var _governor_usec: int = -1
var opening: ScenePlayer
## The between-level scene played once the server reports a departure.
var interlude: ScenePlayer
var campaign_results: CampaignResults
var _results_played: Dictionary[String, bool] = {}
var _interludes_played: Dictionary[String, bool] = {}
var _opening_finished: bool = false
var _opening_release: bool = false
var _readiness_attempt_sent: int = 0
var _awaiting_map: bool = false
var _world_load_generation: int = 0
var _world_reveal_pending: bool = false
var input_device: InputDevice
var local_prediction: LocalPrediction = LocalPrediction.new()
## Remote fighters' presentation timeline as a clock: every snapshot tick, no
## pose. Its render tick is the view tick an Action reports.
var view_clock: RemotePresentation = RemotePresentation.new()
var _adopt_local_spawn_snapshot: bool = false
var _retired_environments: Array[Environment] = []

## Private pickup confirmation for the fighter this screen belongs to.
const PICKUP_SOUND_PATHS: Dictionary[String, String] = {
	"weapon": "res://assets/audio/pickup/weapon.wav",
	"ammo": "res://assets/audio/pickup/ammo.wav",
	"cells": "res://assets/audio/pickup/cells.wav",
	"health": "res://assets/audio/pickup/health.wav",
	"armor": "res://assets/audio/pickup/armor.wav",
	"plate": "res://assets/audio/pickup/armor.wav",
}
var pickup_streams: Dictionary[String, AudioStream] = {}
var pickup_sound: AudioStreamPlayer = null
var handling_audio: WeaponHandlingAudio
var pickup_cue_count: int = 0
var dry_fire_cue_count: int = 0
var scope_sound: AudioStreamPlayer = null
var scope_cue_count: int = 0
## Magazine seating remains private feedback. Reload starts and dry triggers
## arrive as spatial server events through WeaponHandlingAudio.
const RELOAD_COMPLETE_SOUND_PATH: String = "res://assets/audio/sniper/scope_in.wav"
const RELOAD_COMPLETE_DB: float = -8.0
const RELOAD_COMPLETE_PITCH: float = 1.08
var reload_sound: AudioStreamPlayer = null
var reload_complete_stream: AudioStream = null
var reload_start_cue_count: int = 0
var reload_complete_cue_count: int = 0
## Whether the last action that reached the socket carried reload. The server
## starts a reload only on that rising edge, so the client asks on it too.
var _reload_sent_down: bool = false
## Whether the reload presentation context was live on the last refresh.
var _reload_context_live: bool = false

const CRAWLER_SOUND_PATH: String = "res://assets/audio/crawler_scrabble.wav"
const CRAWLER_SOUND_VOICES: int = 4
const CRAWLER_CUE_DISTANCE: float = 24.0
var crawler_sound_stream: AudioStream = null
var crawler_sound_players: Array[AudioStreamPlayer3D] = []
var bark_voice: BarkVoice = null
var crawler_sound_next: int = 0
var crawler_scrabble_count: int = 0
var crawler_last_position: Vector3 = Vector3.INF
var crawler_last_ms: int = -1000

func _ready():
	ClientRetirement.for_tree(get_tree())
	hud.event_cover_query = _event_full_cover
	hud.event_region_query = _event_cover_regions
	_begin_world_load()
	mission_hud = MissionHud.new()
	hud.add_child(mission_hud)
	m20_hold = M20HoldStrip.new()
	m20_hold.name = "M20HoldStrip"
	hud.add_child(m20_hold)
	mission_hud.notice_requested.connect(func(text: String) -> void:
		hud.combat_feed.push(text, MenuTheme.BONE))
	mouse_capture = MouseCapture.new()
	add_child(mouse_capture)
	input_device = InputDevice.new()
	input_device.name = "InputDevice"
	add_child(input_device)
	shot_effects = ShotEffects.new()
	incoming_feedback = IncomingCombatFeedback.new()
	incoming_feedback.name = "IncomingCombatFeedback"
	add_child(incoming_feedback)
	incoming_feedback.setup(hud)
	shot_effects.name = "ShotEffects"
	add_child(shot_effects)
	shot_effects.decals = VfxDecals.new()
	add_child(shot_effects.decals)
	shot_effects.fighter_surface = func(id: String) -> String:
		var struck: Node = players.get(id)
		return struck.impact_surface() if is_instance_valid(struck) and struck.has_method("impact_surface") else ShotVfx.FLESH
	shot_effects.first_person_muzzle = func() -> Vector2:
		var flash: Variant = hud.get("fp_muzzle") if is_instance_valid(hud) else null
		return (flash as Control).global_position + (flash as Control).size * 0.5 if flash is Control else Vector2.INF
	arena_vehicles = ArenaVehicles.new()
	arena_vehicles.name = "Vehicles"
	arena_vehicles.clock = view_clock
	add_child(arena_vehicles)
	vehicle_hud = VehicleHud.new()
	vehicle_hud.name = "VehicleHud"
	hud.add_child(vehicle_hud)
	hud.regions.vehicle = vehicle_hud
	vehicle_hud.geometry_changed.connect(hud.regions.layout)
	vehicle_hud.visibility_changed.connect(hud.regions.layout)
	arena_conquest = ArenaConquest.new()
	add_child(arena_conquest)
	conquest_hud = ConquestHud.new()
	hud.add_child(conquest_hud)
	hud.regions.conquest = conquest_hud
	grenade_effects = GrenadeEffects.new()
	grenade_effects.name = "GrenadeEffects"
	grenade_effects.thrown.connect(func(owner_id: String) -> void:
		if is_human_player and owner_id == str(net_client.player_id):
			hud.show_grenade_throw())
	grenade_effects.placed.connect(func(owner_id: String) -> void:
		if is_human_player and owner_id == str(net_client.player_id):
			hud.show_mine_place())
	grenade_effects.set_decals(shot_effects.decals)
	grenade_effects.exploded.connect(func(at: Vector3, radius: float) -> void:
		var eye: Camera3D = get_viewport().get_camera_3d()
		var kick: float = ShotVfx.blast_kick(eye.global_position.distance_to(at), radius) if is_instance_valid(eye) else 0.0
		if kick > 0.0 and camera != null:
			camera.punch_view(ShotVfx.BLAST_KICK_DEGREES * kick)
			camera.camera_shake_intensity = maxf(camera.camera_shake_intensity, ShotVfx.BLAST_KICK_SHAKE * kick))
	add_child(grenade_effects)
	walker_view = WalkerView.new()
	walker_view.name = "WalkerPresentation"
	walker_view.notice_requested.connect(func(text: String) -> void:
		if hud != null:
			hud.combat_feed.push(text, MenuTheme.BONE))
	add_child(walker_view)
	auditor_channels = AuditorChannels.new()
	auditor_channels.name = "AuditorChannels"
	auditor_channels.pawns = players
	add_child(auditor_channels)
	surveyor_marks = SurveyorMarks.new()
	surveyor_marks.name = "SurveyorMarks"
	add_child(surveyor_marks)
	jammer_audio = JammerAudio.new()
	jammer_audio.name = "JammerAudio"
	add_child(jammer_audio)
	marksman_audio = RangedSweeperAudio.new()
	marksman_audio.name = "MarksmanAudio"
	add_child(marksman_audio)
	notary_audio = NotaryAudio.new()
	notary_audio.name = "NotaryAudio"
	notary_audio.notice_requested.connect(func(text: String) -> void:
		hud.combat_feed.push(text, MenuTheme.BONE))
	add_child(notary_audio)
	if settings == null:
		settings = LocalExceptionSettings.for_tree(get_tree())
	settings.load_from_disk()
	records = PlayerRecords.for_tree(get_tree())
	settings.changed.connect(_apply_preferences)
	get_viewport().size_changed.connect(_apply_render_preferences)
	hud.controls_hint_shown.connect(_on_controls_hint_shown)
	_apply_preferences()
	net_client.snapshot_received.connect(_on_snapshot_traced)
	net_client.stutter_trace = stutter_trace
	net_client.loadout_received.connect(_on_loadout_received)
	net_client.aim_received.connect(_on_aim_received)
	net_client.record_received.connect(_on_record_received)
	net_client.mission_received.connect(_on_mission_received)
	net_client.map_info_received.connect(_on_map_info)
	net_client.event_received.connect(_on_event_received)
	net_client.spectator_facts_received.connect(_on_spectator_facts)
	net_client.ack_received.connect(_on_ack_received)
	net_client.connected_to_server.connect(_on_connected)
	net_client.session_resumed.connect(_on_session_resumed)
	net_client.disconnected_from_server.connect(_on_disconnected)
	net_client.server_error.connect(_on_server_error)
	net_client.seat_called.connect(_on_seat_called)
	net_client.seat_passed.connect(_on_seat_passed)
	net_client.queue_refused.connect(func(message: String) -> void: hud.set_status(message))
	
	_load_audio_streams()
	
	var boot = _resolve_boot()
	_benchmark = bool(boot.get("benchmark", false))
	_benchmark_compare = bool(boot.get("benchmark_compare", false))
	_benchmark_tune = bool(boot.get("benchmark_tune", false))
	if _benchmark:
		_prepare_benchmark_presentation()
	if boot.get("mode") == "campaign":
		local_match = LocalMatch.for_tree(get_tree())
		_opening_finished = boot.get("run_mode") == "resume" and not bool(boot.get("play_arrival", false))
		if local_match.state != LocalMatch.State.RUNNING or local_match.url != boot.get("host"):
			_on_local_failure("LOCAL_SERVER_STOPPED")
			return
		local_match.failed.connect(_on_local_failure)
	var role = str(boot.get("role", "spectator"))
	var player_name = str(boot.get("name", "Spectator"))
	is_human_player = role == "human"
	
	if boot.has("host") and str(boot["host"]) != "":
		net_client.set_server_host(str(boot["host"]))
	
	_awaiting_map = true
	net_client.requested_body = settings.player_body()
	net_client.requested_dress = settings.player_dress()
	net_client.presents_world = true
	if DisplayServer.get_name() == "headless":
		net_client.connect_to_server(role, player_name)
	else:
		_connect_after_shell_draw(role, player_name, _world_load_generation)
	hud.set_mode(str(boot.get("hud_mode", "SPECTATING")))
	_setup_radio()
	_setup_host_voice()
	_setup_frontend()
	if pause_menu != null and str(boot.get("mode", "")) == "campaign":
		pause_menu.local_campaign = true

	# Cover is built from what the server sends, never from a second copy in
	# the scene. See arena_cover.gd for why that matters. Campaign mission
	# controllers are created lazily in _ensure_mission_controllers() when a
	# campaign MapInfo or Mission arrives so arena startup avoids 26 unused
	# scene nodes and a duplicate pre-MapInfo sky build.
	arena_cover = ArenaCover.new()
	var arena_root: Node = get_node_or_null("Arena")
	if arena_root != null:
		arena_root.add_child(arena_cover)
		arena_flags = ArenaFlags.new()
		arena_flags.name = "ArenaFlags"
		arena_root.add_child(arena_flags)
		arena_sabotage = ArenaSabotage.new()
		arena_sabotage.name = "ArenaSabotage"
		arena_root.add_child(arena_sabotage)
		traveling_shots = TravelingShots.new()
		traveling_shots.name = "TravelingShots"
		arena_root.add_child(traveling_shots)
	else:
		add_child(arena_cover)
		arena_flags = ArenaFlags.new()
		arena_flags.name = "ArenaFlags"
		add_child(arena_flags)
		arena_sabotage = ArenaSabotage.new()
		arena_sabotage.name = "ArenaSabotage"
		add_child(arena_sabotage)
		traveling_shots = TravelingShots.new()
		traveling_shots.name = "TravelingShots"
		add_child(traveling_shots)

## Instantiate only the mission controller(s) for `mission_id` on demand.
## Arena matches pass an empty `mission_id` and pay none of this setup cost.
func _ensure_mission_controllers(mission_id: String) -> void:
	if mission_id.is_empty():
		return
	match mission_id:
		MissionState.ID:
			if m01_intake == null:
				m01_intake = M01Intake.new()
				m01_intake.name = "M01Intake"
				add_child(m01_intake)
		MissionState.M02_ID:
			if m02_ward == null:
				m02_ward = M02Ward.new()
				m02_ward.pause_menu = pause_menu
				var arena_root: Node = get_node_or_null("Arena")
				if arena_root != null:
					arena_root.add_child(m02_ward)
				else:
					add_child(m02_ward)
				if mission_hud != null:
					mission_hud.m02_ward = m02_ward
			if m02_correction == null:
				m02_correction = M02Correction.new()
				m02_correction.name = "M02Correction"
				add_child(m02_correction)
		MissionState.M03_ID:
			if m03_dressing == null:
				m03_dressing = M03Dressing.new()
				m03_dressing.name = "M03Dressing"
				add_child(m03_dressing)
			if m03_yard == null:
				m03_yard = M03Yard.new()
				m03_yard.name = "M03Yard"
				add_child(m03_yard)
		MissionState.M04_ID:
			if m04_town == null:
				m04_town = M04Town.new()
				m04_town.name = "M04Town"
				add_child(m04_town)
			if m04_dressing == null:
				m04_dressing = M04Dressing.new()
				m04_dressing.name = "M04Dressing"
				add_child(m04_dressing)
		MissionState.M05_ID:
			if m05_town == null:
				m05_town = M05Town.new()
				m05_town.name = "M05Town"
				m05_town.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m05_town)
			if m05_dressing == null:
				m05_dressing = M05Dressing.new()
				m05_dressing.name = "M05Dressing"
				add_child(m05_dressing)
		MissionState.M06_ID:
			if m06_port == null:
				m06_port = M06Port.new()
				m06_port.name = "M06Port"
				add_child(m06_port)
		MissionState.M07_ID:
			if m07_town == null:
				m07_town = M07Town.new()
				m07_town.name = "M07Town"
				m07_town.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m07_town)
		MissionState.M08_ID:
			if m08_archive == null:
				m08_archive = M08Archive.new()
				m08_archive.name = "M08Archive"
				add_child(m08_archive)
		MissionState.M09_ID:
			if m09_berth == null:
				m09_berth = M09Berth.new()
				m09_berth.name = "M09Berth"
				add_child(m09_berth)
		MissionState.M10_ID:
			if m10_ship == null:
				m10_ship = M10Ship.new()
				m10_ship.name = "M10Ship"
				add_child(m10_ship)
		MissionState.M11_ID:
			if m11_tender == null:
				m11_tender = M11Tender.new()
				m11_tender.name = "M11Tender"
				add_child(m11_tender)
		MissionState.M12_ID:
			if m12_habitat == null:
				m12_habitat = M12Habitat.new()
				m12_habitat.name = "M12Habitat"
				add_child(m12_habitat)
			_ensure_latch_lines()
		MissionState.M13_ID:
			if m13_foundry == null:
				m13_foundry = M13Foundry.new()
				m13_foundry.name = "M13Foundry"
				add_child(m13_foundry)
			_ensure_latch_lines()
		MissionState.M14_ID:
			if m14_launch == null:
				m14_launch = M14Launch.new()
				m14_launch.name = "M14Launch"
				m14_launch.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m14_launch)
			_ensure_latch_lines()
		MissionState.M15_ID:
			if m15_stadium == null:
				m15_stadium = M15Stadium.new()
				m15_stadium.name = "M15Stadium"
				m15_stadium.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m15_stadium)
		MissionState.M16_ID:
			if m16_avenue == null:
				m16_avenue = M16Avenue.new()
				m16_avenue.name = "M16Avenue"
				m16_avenue.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m16_avenue)
			_ensure_latch_lines()
		MissionState.M17_ID:
			if m17_office == null:
				m17_office = M17Office.new()
				m17_office.name = "M17Office"
				m17_office.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m17_office)
		MissionState.M18_ID:
			if m18_transit == null:
				m18_transit = M18Transit.new()
				m18_transit.name = "M18Transit"
				m18_transit.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				m18_transit.story_cue.connect(func(slot: String) -> void:
					if campaign_score != null:
						campaign_score.play_cue(slot))
				m18_transit.hush.connect(_hush_for_story)
				m18_transit.latch_expression.connect(func(expression: String) -> void:
					for pawn: Variant in players.values():
						if pawn is Node and is_instance_valid(pawn) and pawn.get("latch_view") is LatchView:
							pawn.set("latch_hold", expression))
				add_child(m18_transit)
		MissionState.M19_ID:
			if m19_works == null:
				m19_works = M19Works.new()
				m19_works.name = "M19Works"
				m19_works.players = players
				m19_works.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				m19_works.story_cue.connect(func(slot: String) -> void:
					if campaign_score != null:
						campaign_score.play_cue(slot))
				add_child(m19_works)
		MissionState.M20_ID:
			if m20_waterworks == null:
				m20_waterworks = M20Waterworks.new()
				m20_waterworks.name = "M20Waterworks"
				m20_waterworks.notice_requested.connect(func(text: String) -> void:
					hud.combat_feed.push(text, MenuTheme.BONE))
				add_child(m20_waterworks)
		MissionState.STILL_HERE_ID:
			if still_here == null:
				still_here = StillHereRefuge.new()
				still_here.name = "StillHereRefuge"
				still_here.solids_hidden.connect(func(indices: Array[int]) -> void:
					if arena_cover != null:
						arena_cover.hide_solid_views(indices))
				add_child(still_here)

func _ensure_latch_lines() -> void:
	if latch_lines == null:
		latch_lines = LatchLines.new()
		latch_lines.name = "LatchLines"
		add_child(latch_lines)

## The opaque loading shell itself has cold GPU pipelines. Start consuming
## the host's handshake deadline only when the viewer can poll its socket.
func _connect_after_shell_draw(role: String, player_name: String, generation: int) -> void:
	var tree := get_tree()
	if DisplayServer.get_name() != "headless":
		var window := get_window()
		while true:
			await RenderingServer.frame_post_draw
			if not is_inside_tree() or is_queued_for_deletion() or _leaving or generation != _world_load_generation:
				return
			if window.visible and window.mode != Window.MODE_MINIMIZED:
				break
	await tree.process_frame
	if not is_inside_tree() or is_queued_for_deletion() or _leaving or generation != _world_load_generation:
		return
	net_client.connect_to_server(role, player_name)

## Replace whatever the arena scene shipped with the environment in
## arena_sky.gd, so both arenas get the same sky from one place.
##
## It edits the existing WorldEnvironment rather than adding one. A second
## WorldEnvironment in the same viewport is not an error in Godot, it is
## silently ignored, which is the worst kind: the node is there, the values
## look right, and the sky stays black.
func _apply_arena_sky(map_name: String = "") -> void:
	var world: WorldEnvironment = _find_world_environment(self)
	if world == null:
		push_warning("game_manager: no WorldEnvironment found; sky left as authored")
		return
	var previous: Environment = world.environment
	world.environment = ArenaSky.build_environment(map_name)
	# The Compatibility renderer queues newly created skies for its next draw.
	# Keep replaced skies alive until that queue has been consumed.
	if previous != null and DisplayServer.get_name() != "headless":
		_retired_environments.append(previous)
		if not RenderingServer.frame_post_draw.is_connected(_release_retired_environments):
			RenderingServer.frame_post_draw.connect(_release_retired_environments, CONNECT_ONE_SHOT)
	RenderQuality.apply_environment(world.environment, settings)
	ArenaSky.apply_scene_lights(get_node_or_null("Arena/Layout"), map_name)
	ArenaSky.apply_view_fill(get_node_or_null("SpectatorCamera/Camera3D") as Camera3D, map_name)
	FighterRim.set_venue(ArenaSky.preset_for(map_name).fighter_rim)
	RenderQuality.apply_practicals(self, settings)


static func _find_world_environment(node: Node) -> WorldEnvironment:
	if node is WorldEnvironment:
		return node as WorldEnvironment
	for child in node.get_children():
		var found: WorldEnvironment = _find_world_environment(child)
		if found != null:
			return found
	return null

func _release_retired_environments() -> void:
	_retired_environments.clear()


func _on_map_info(info: Dictionary) -> void:
	var next_mission: String = MissionState.id_for_map(info)
	var previous_mission: String = MissionState.id_for_map(current_map_info)
	var changed_venue: bool = current_map_info.is_empty() or next_mission != previous_mission \
		or (next_mission.is_empty() and info.get("map_id") != current_map_info.get("map_id"))
	if changed_venue:
		hud.reset_event_context()
		_event_mission_receipt = ""
		_joined_ui_team = ""
	# A host that keeps fun metrics says so in its Welcome; the feed tells
	# the player once, before the first fight, after the venue's reset.
	if net_client != null and net_client.take_fun_metrics_notice():
		hud.show_venue_notice(tr("HUD_FUN_METRICS"))
	if walker_view != null:
		walker_view.configure_map(info)
	_reset_local_fire()
	vehicle_prediction.reset_vehicle("map")
	vehicle_prediction.configure_map(info)
	pending_seat = ""
	if arena_vehicles != null:
		arena_vehicles.reset()
	if arena_conquest != null:
		arena_conquest.clear()
	if conquest_hud != null:
		conquest_hud.apply({})
	if not current_map_info.is_empty() and info.get("map_id") != current_map_info.get("map_id"):
		_begin_world_load()
	if grenade_effects != null:
		grenade_effects.reset()
	if auditor_channels != null:
		auditor_channels.reset()
	if surveyor_marks != null:
		surveyor_marks.clear()
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	_reset_reload_presentation()
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	_reset_crawler_cues()
	if jammer_audio != null:
		jammer_audio.reset()
	if notary_audio != null:
		notary_audio.reset()
	if marksman_audio != null:
		marksman_audio.reset()
	local_prediction.configure_map(info)
	FootstepSurface.configure(info)
	if mission_hud != null:
		mission_hud.geometry = net_client.mission_geometry
	_clear_predicted_pawn()
	view_clock.reset()
	for pawn: Node in players.values():
		if is_instance_valid(pawn) and pawn.has_method("reset_remote_presentation"):
			pawn.reset_remote_presentation()
	_adopt_local_spawn_snapshot = is_human_player
	var mission_id: String = MissionState.id_for_map(info)
	if local_match != null and mission_id != local_match.mission:
		_on_local_failure("LOCAL_SERVER_INVALID_READY")
		return
	if campaign_score != null:
		campaign_score.set_mission(mission_id)
	last_shot_tick = -1
	if shot_effects != null:
		shot_effects.clear()
		shot_effects.configure_map(info)
	current_map_info = info.duplicate(true)
	var view_light: ViewLight = ViewLight.attach(_view_camera())
	if view_light != null:
		view_light.set_solids(current_map_info.get("solids"))
	if incoming_feedback != null:
		incoming_feedback.configure_map(info)
	# The rule set arrives with the map; a campaign map has none.
	if hud and hud.has_method("set_match_rules"):
		hud.set_match_rules(MatchRules.parse(info.get("rules")), changed_venue)
	var layout: Variant = info.get("sabotage")
	sabotage_layout = layout.duplicate(true) if layout is Dictionary else {}
	if arena_sabotage != null:
		arena_sabotage.set_layout(sabotage_layout)
	if camera:
		camera.assist_solids = info.get("solids", []) if info.get("solids") is Array else []
	_awaiting_map = false
	if mission_id == MissionState.ID:
		if is_human_player and not _opening_finished and not is_instance_valid(opening):
			opening = CampaignOpening.new()
			opening.completed.connect(_on_opening_completed)
			add_child(opening)
	elif StoryScene.BEFORE_MISSION.has(mission_id):
		if is_human_player and not _opening_finished and not is_instance_valid(opening):
			var scene_id: String = mission_id
			opening = ScenePlayer.new(StoryScene.load_scene(StoryScene.BEFORE_MISSION[scene_id]))
			if campaign_score != null:
				campaign_score.note_scene(opening.scene)
			opening.completed.connect(_on_opening_completed)
			add_child(opening)
	elif not mission_id.is_empty():
		# The graybox has no story page yet. Readiness follows the first state.
		_opening_finished = true
	elif is_human_player:
		show_loading_card()
	if pause_menu != null:
		pause_menu.development_mission = not mission_id.is_empty() and mission_id != MissionState.ID and local_match != null and not local_match.has_durable_run()
		pause_menu.epilogue = mission_id == MissionState.STILL_HERE_ID
	if arena_cover != null:
		arena_cover.apply_map_info(info)
		arena_cover.apply_m05({})
	# The venue decides the sky, and the venue is only known once the server
	# has said which one this is.
	_apply_arena_sky(str(info.get("map_name", "")))
	_ensure_mission_controllers(mission_id)
	if m01_intake != null:
		m01_intake.configure_map(info)
		if _venue_quiets_radio() and hud != null and hud.has_method("hide_radio"):
			hud.hide_radio()
	if m02_ward != null:
		m02_ward.configure_map(info)
	if m02_correction != null:
		m02_correction.configure_map(info)
	if m03_dressing != null:
		m03_dressing.configure_map(info)
	if m03_yard != null:
		m03_yard.configure_map(info)
	if m04_town != null:
		m04_town.configure_map(info)
	if m04_dressing != null:
		m04_dressing.configure_map(info)
	if m05_town != null:
		m05_town.configure_map(info)
	if m05_dressing != null:
		m05_dressing.configure_map(info)
	if m06_port != null:
		m06_port.configure_map(info)
	if m08_archive != null:
		m08_archive.configure_map(info)
	if m07_town != null:
		m07_town.configure_map(info)
	if m09_berth != null:
		m09_berth.configure_map(info)
	if m10_ship != null:
		m10_ship.configure_map(info)
	if m11_tender != null:
		m11_tender.configure_map(info)
	if m13_foundry != null:
		m13_foundry.configure_map(info)
	if m14_launch != null:
		m14_launch.configure_map(info)
	if m15_stadium != null:
		m15_stadium.configure_map(info)
	if m16_avenue != null:
		m16_avenue.configure_map(info)
	if m17_office != null:
		m17_office.configure_map(info)
	if m18_transit != null:
		m18_transit.configure_map(info)
	if m19_works != null:
		m19_works.configure_map(info)
	if m20_waterworks != null:
		m20_waterworks.configure_map(info)
	# The refuge is a walk: no weapon, no vitals, no radio.
	if hud != null and hud.has_method("set_walk_only"):
		hud.set_walk_only(mission_id == MissionState.STILL_HERE_ID)
	if mission_id == MissionState.STILL_HERE_ID and hud != null and hud.has_method("hide_radio"):
		hud.hide_radio()
	if still_here != null:
		still_here.configure_map(info)
		if is_instance_valid(still_here_turn) and info.get("epilogue") is Dictionary and info["epilogue"].get("later") == true:
			still_here_turn.world_turned()
	if m12_habitat != null:
		m12_habitat.configure_map(info)
	# Town fixtures are created after the venue preferences were applied.
	if settings != null:
		RenderQuality.apply_practicals(self, settings)
	NotaryAnimation.configure_map(info)
	if notary_audio != null:
		notary_audio.configure_map(info)
	# The story's opaque cover takes over without exposing an unfinished world.
	if is_instance_valid(opening):
		var loading: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
		if loading != null and loading.waiting_for_world:
			loading.finish_loading(false)

## The console, the pause menu and the loading card. Built here rather than in
## the scene because they are the same three things whatever the match is.
func _setup_frontend() -> void:
	console = LocalExceptionConsole.new()
	console.preferences = settings
	console.name = "LocalExceptionConsole"
	add_child(console)
	if _benchmark:
		_prepare_benchmark_presentation()
	var frame_counter: PerformanceOverlay = PerformanceOverlay.new()
	frame_counter.name = "PerformanceOverlay"
	frame_counter.preferences = settings
	frame_counter.trace = stutter_trace
	add_child(frame_counter)
	hud.top_region_query = _top_band_reservations
	performance_overlay = frame_counter

	pause_menu = PauseMenu.new()
	pause_menu.preferences = settings
	pause_menu.name = "PauseMenu"
	pause_menu.watch_requested.connect(change_role.bind(false))
	pause_menu.leave_requested.connect(_on_leave_requested)
	var host: LocalHost = get_tree().root.get_node_or_null("LocalHost") as LocalHost
	pause_menu.hosting_server = host != null and host.state == LocalHost.State.RUNNING and host.url == net_client.server_url
	pause_menu.stop_server_requested.connect(_on_stop_server_requested)
	add_child(pause_menu)
	pause_menu.set_watch_available(is_human_player and local_match == null and not _benchmark)
	pause_menu.bind_radio(radio)
	pause_menu.bind_score(campaign_score)

## The play legend is a first-run hint: once a fighter has seen it, later
## joins keep the status bar clear. A harness on the default settings file
## keeps the fact in memory instead of writing a player's real settings.
func _on_controls_hint_shown() -> void:
	settings.set_value("gameplay", "controls_hint_seen", true)
	if get_tree().get_meta("fragr_automated", false) and settings.storage_path == LocalExceptionSettings.PATH:
		return
	settings.save_to_disk()

func _apply_preferences() -> void:
	settings.apply()
	camera.apply_preferences(settings)
	hud.apply_preferences(settings)
	if host_voice != null and (settings.announcer() == LocalExceptionSettings.ANNOUNCER_OFF or float(settings.get_value("audio", "announcer_volume")) == 0.0):
		host_voice.stop()
	if shot_effects != null:
		shot_effects.blood_level = settings.blood_level()
		shot_effects.oil_level = settings.oil_level()
	for pickup: Node in pickups.values():
		if is_instance_valid(pickup):
			pickup.set_reduced_motion(bool(settings.get_value("accessibility", "reduced_motion")))
	for story: ScenePlayer in [opening, interlude]:
		if is_instance_valid(story):
			story.apply_preferences(settings)
	if records != null:
		hud.set_weapon_finish("standard" if _benchmark else str(records.customization["finish"]))
	_apply_render_preferences()

func _apply_render_preferences() -> void:
	var world: WorldEnvironment = _find_world_environment(self)
	var active_settings: LocalExceptionSettings = settings
	var run: BenchmarkRun = get_node_or_null("BenchmarkRun") as BenchmarkRun
	if run != null and run.render_settings != null:
		active_settings = run.render_settings
	RenderQuality.apply(get_viewport(), active_settings, world.environment if world != null else null)
	RenderQuality.apply_practicals(self, active_settings)
	RenderQuality.apply_dither(self, get_viewport(), active_settings)

## Real play feeds auto settings' safety valve one drawn frame at a time.
## Menus, loading and story scenes are not play; their frames start a new
## window instead of counting against the target.
func _feed_governor() -> void:
	if _benchmark or settings == null or DisplayServer.get_name() == "headless":
		return
	if frame_governor == null:
		frame_governor = FrameGovernor.for_settings(settings, RenderingServer.get_current_rendering_method())
	frame_governor.enabled = FrameGovernor.allowed(settings)
	frame_governor.target = settings.target_fps()
	frame_governor.quality = int(settings.get_value("video", "quality"))
	var now: int = Time.get_ticks_usec()
	if not frame_governor.enabled or _event_full_cover() or not get_window().has_focus():
		_governor_usec = -1
		return
	if _governor_usec >= 0:
		frame_governor.push(float(now - _governor_usec) / 1000000.0)
	_governor_usec = now

## A death, respawn, checkpoint or round end: the only moments the safety
## valve may take a step, with one level line in the feed saying what.
func _governor_safe_point() -> void:
	if frame_governor == null:
		return
	var step: String = frame_governor.safe_point()
	if step.is_empty():
		return
	_apply_render_preferences()
	if hud != null:
		hud.show_venue_notice(FrameGovernor.notice(step, frame_governor.target))

## After long play that mostly fell short, the saved tune asks to be redone.
func _note_governor_advice() -> void:
	if frame_governor == null or settings == null or not frame_governor.advise_retune():
		return
	var record: Dictionary = (settings.get_value("video", "tune") as Dictionary).duplicate(true)
	if record.is_empty() or bool(record.get("retune_advised", false)):
		return
	record["retune_advised"] = true
	var draft: LocalExceptionSettings = settings.draft()
	draft.set_value("video", "tune", record)
	settings.commit(draft)

func controls_blocked() -> bool:
	if _benchmark:
		return true
	var loading: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	if loading != null and loading.visible:
		return true
	if is_instance_valid(departure_review):
		return true
	if is_instance_valid(still_here_turn) or is_instance_valid(still_here_page) or is_instance_valid(still_here_coda) \
		or is_instance_valid(wipe_failure_page) or is_instance_valid(wipe_failure_coda):
		return true
	return role_transition or _mission_controls_blocked() or (mission_hud != null and mission_hud.state.get("phase") == "departed") or (mouse_capture != null and not mouse_capture.gameplay_input_allowed()) or (console != null and console.is_open()) or (pause_menu != null and pause_menu.is_open())

## Visual covers are explicit owners, not the broader input-blocking predicate.
func _event_full_cover() -> bool:
	var loading: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	if loading != null and loading.visible:
		return true
	if pause_menu != null and pause_menu.is_open():
		return true
	for scene: CanvasLayer in [opening, interlude, campaign_results]:
		if is_instance_valid(scene) and scene.visible:
			return true
	return false

func _event_cover_regions() -> Array[Rect2]:
	var regions: Array[Rect2] = []
	if console != null and console.is_open():
		regions.append(console.occupied_region())
	if is_instance_valid(departure_review):
		regions.append(departure_review.occupied_region())
	if is_instance_valid(mission_hud):
		regions.append_array(mission_hud.event_cover_regions())
	return regions

## Text on other canvas layers that shares the top band: the frame counter.
## The match HUD lays its corner, center facts and frag feed out below whatever
## crosses each column; during a benchmark, the benchmark HUD does the same.
func _top_band_reservations() -> Array[Rect2]:
	var regions: Array[Rect2] = []
	var frame_counter: PerformanceOverlay = get_node_or_null("PerformanceOverlay") as PerformanceOverlay
	if frame_counter != null:
		regions.append(frame_counter.occupied_region())
	return regions

func _refresh_ui_context(roster: Array) -> void:
	if hud == null or net_client == null:
		return
	var local_id: String = str(net_client.player_id) if is_human_player and net_client.player_id != null else ""
	var viewed: String = local_id if not local_id.is_empty() else _followed_player_id()
	var side: String = _joined_ui_team if not local_id.is_empty() else ""
	for row: Variant in roster:
		if row is Dictionary and row.get("id") == viewed:
			side = MatchRules.valid_team(row.get("team"))
			if not local_id.is_empty():
				_joined_ui_team = side
			break
	hud.set_viewer_context(local_id, side)

func _mission_controls_blocked() -> bool:
	if not is_human_player:
		return false
	if _awaiting_map or _opening_release or _retry_snapshot_tick >= 0 or is_instance_valid(opening) or is_instance_valid(interlude) or is_instance_valid(campaign_results):
		return true
	if not _mission_map():
		return false
	if net_client.mission.is_empty():
		return true
	var state: Dictionary = net_client.mission["state"]
	if state.get("run") is Dictionary and state["run"]["status"] != "playing":
		return true
	if state["phase"] == "briefing":
		return true
	for member: Dictionary in state["party"]:
		if member["id"] == net_client.player_id:
			return not member["ready"]
	return true

## Mission maps carry M01 geometry or the M02 objective marker.
func _mission_map() -> bool:
	return not MissionState.id_for_map(current_map_info).is_empty()

func _on_opening_completed() -> void:
	_opening_finished = true
	_opening_release = true
	opening.queue_free()
	opening = null
	pending_jump = false
	pending_dodge = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	pending_interact = false
	interact_held = false
	pending_weapon_swap = null

func _opening_input_released() -> bool:
	for action: String in ["ui_accept", "ui_cancel", "fire", "jump", "interact", "throw_grenade", "place_mine", "place_remote_mine", "trigger_remote_mines", "move_forward", "move_back", "move_left", "move_right"]:
		if Input.is_action_pressed(action):
			return false
	return true

func _submit_mission_readiness() -> void:
	if not is_human_player or not _opening_finished or _opening_release or net_client.mission.is_empty():
		return
	var attempt: int = int(net_client.mission["state"]["attempt"])
	if attempt != _readiness_attempt_sent and net_client.send_mission_ready():
		_readiness_attempt_sent = attempt

## The controls card. Shown on every join, including pressing J mid-match,
## because a player who joined from the booth never saw the boot one.
func show_loading_card(wait_for_world: bool = false) -> void:
	if get_node_or_null("LoadingCard") != null:
		if wait_for_world:
			(get_node("LoadingCard") as LoadingCard).begin_loading()
		return
	var card: LoadingCard = LoadingCard.new()
	card.name = "LoadingCard"
	if wait_for_world:
		card.begin_loading()
	card.return_requested.connect(_on_leave_requested)
	card.dismissed.connect(_on_loading_dismissed)
	add_child(card)

func _on_loading_dismissed() -> void:
	# Released devices are ready immediately, including a press before the
	# next action tick. A key held through the curtain still needs release.
	throw_armed = not Input.is_action_pressed("throw_grenade")
	place_armed = not Input.is_action_pressed("place_mine")
	remote_place_armed = not Input.is_action_pressed("place_remote_mine")
	remote_trigger_armed = not Input.is_action_pressed("trigger_remote_mines")

func _begin_world_load() -> void:
	_world_load_generation += 1
	_world_reveal_pending = false
	_awaiting_map = true
	show_loading_card(true)

func _queue_world_reveal(snapshot: Dictionary) -> void:
	var card: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	var map_id: int = int(snapshot.get("map_id", -1))
	var curtain_waiting: bool = card != null and card.waiting_for_world
	# A story page can already own the screen, or a resumed socket can
	# already have a visible world. Those draws still settle initial loading.
	if (not curtain_waiting and net_client.presentation_map != map_id) or (card != null and card.failed) or _world_reveal_pending \
		or _awaiting_map or current_map_info.is_empty() \
		or snapshot.get("map_id") != current_map_info.get("map_id"):
		return
	_world_reveal_pending = true
	_reveal_world_after_draw.call_deferred(_world_load_generation, map_id, net_client.socket)

func _reveal_world_after_draw(generation: int, map_id: int, peer: Object) -> void:
	# A real first draw occurs beneath the opaque card. Headless checks have no
	# framebuffer and exercise lifecycle ordering on their next process frame.
	if DisplayServer.get_name() == "headless":
		await get_tree().process_frame
	else:
		await RenderingServer.frame_post_draw
	if generation != _world_load_generation:
		return
	_world_reveal_pending = false
	if _awaiting_map or peer != net_client.socket or current_map_info.get("map_id") != map_id:
		return
	var card: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	if card == null or not card.failed:
		net_client.world_presented(map_id)
	if card != null and not card.failed:
		card.finish_loading(is_human_player and not _mission_map())
	if _benchmark:
		_start_benchmark_run()

## The benchmark shows its own readout. Match chrome (center facts, feeds,
## vitals, crosshair, the followed fighter's viewmodel, radio cards) stays
## hidden for the whole run, so the measured scene and the text over it are
## the same for every preset.
func _prepare_benchmark_presentation() -> void:
	BenchmarkRun.present_uncapped()
	hud.set_weapon_finish("standard")
	hud.visible = false
	if console != null:
		console.set_open(false)
		console.set_process_unhandled_input(false)

func _start_benchmark_run() -> void:
	if _benchmark_started:
		return
	_benchmark_started = true
	if camera != null:
		camera.set_process(false)
		camera.set_process_input(false)
		camera.set_process_unhandled_input(false)
		# The orbit owns the pose: nobody is followed, hidden or highlighted.
		camera.hand_over_pose()
	var run: BenchmarkRun = BenchmarkRun.new()
	run.name = "BenchmarkRun"
	run.camera = camera
	run.manager = self
	run.preferences = settings
	run.compare_all = _benchmark_compare
	run.tune_requested = _benchmark_tune
	run.reserved_query = _top_band_reservations
	run.finished.connect(_on_benchmark_finished)
	run.dismissed.connect(_on_leave_requested)
	run.again_requested.connect(_on_benchmark_again)
	add_child(run)
	run.begin()

func _on_benchmark_finished(report: Dictionary) -> void:
	var run: BenchmarkRun = get_node_or_null("BenchmarkRun") as BenchmarkRun
	if run != null:
		run.show_results(report)

## Run again goes back through the menu, so the same owned loopback host,
## settings restore and world load run as on the first start.
func _on_benchmark_again(compare_all: bool) -> void:
	get_tree().set_meta(BenchmarkRun.AGAIN_META, "tune" if _benchmark_tune else compare_all)
	_on_leave_requested()

func _stop_benchmark_host() -> void:
	BenchmarkRun.restore_presentation(settings)
	var host: LocalHost = get_tree().root.get_node_or_null("LocalHost") as LocalHost
	if host != null and host.state in [LocalHost.State.RUNNING, LocalHost.State.STARTING]:
		host.stop()

func _on_stop_server_requested() -> void:
	var host: LocalHost = get_tree().root.get_node_or_null("LocalHost") as LocalHost
	if host != null and host.state == LocalHost.State.RUNNING and host.url == net_client.server_url:
		host.stop()
	_on_leave_requested()

func _on_leave_requested() -> void:
	if _leaving:
		return
	_leaving = true
	# Stop match voices before the scene exits. A playing WAV otherwise keeps
	# its playback after the player node is gone, and Windows reports that
	# resource at process exit.
	_release_match_audio()
	if _benchmark:
		_stop_benchmark_host()
	if local_match != null:
		net_client.disconnect_from_server()
	else:
		net_client.leave_match()
	if local_match != null:
		local_match.stop()
	if get_tree().has_meta("localexception_boot"):
		get_tree().remove_meta("localexception_boot")
	get_tree().change_scene_to_file("res://scenes/boot_menu.tscn")

func _on_local_failure(key: String) -> void:
	if _leaving:
		return
	if local_match != null:
		local_match.error_key = key
	# A finished run loads the next mission. Dropping the process here used to
	# leave the player with a closed session instead of Persons Unknown.
	if _run_can_continue():
		_request_onward.call_deferred()
		return
	_on_leave_requested.call_deferred()

func _exit_tree() -> void:
	_note_governor_advice()
	# Leaving the match must not lose a recording the player started.
	if stutter_trace.recording:
		var report: Dictionary = end_stutter_trace()
		print("stutter trace saved on leave: ", report.get("path", ""))
	_release_match_audio()
	if _benchmark:
		_stop_benchmark_host()
	# A scene may leave before its first draw. Its replacement skies must outlive
	# this node until the renderer has consumed their pending allocations.
	var retirement: ClientRetirement = ClientRetirement.for_tree(get_tree())
	for environment: Environment in _retired_environments:
		retirement.retain_environment(environment)
	if RenderingServer.frame_post_draw.is_connected(_release_retired_environments):
		RenderingServer.frame_post_draw.disconnect(_release_retired_environments)
	_retired_environments.clear()
	if records != null:
		_report_record_save(records.save())
	if is_instance_valid(local_match):
		local_match.stop()

func _on_record_received(data: Dictionary) -> void:
	var bests: Array[Dictionary] = records.arena_bests(data)
	if not bests.is_empty():
		podium_bests = bests
	var result: Error = records.accept(data, "local" if local_match != null else "external", local_match.server_sha256 if local_match != null else "")
	_report_record_save(result)
	if result == OK:
		for award: String in records.take_award_notices():
			hud.combat_feed.push(tr("REWARD_NOTICE").format({"award": tr("REWARD_" + award.to_upper())}), MenuTheme.EMBER)
	_try_campaign_results()

func _report_record_save(result: Error) -> void:
	if result != OK and not _record_save_warning:
		_record_save_warning = true
		push_warning("Service record could not be saved: " + error_string(result))

## Escape or Start opens and closes the match menu; Back on a gamepad (the
## same ui_cancel as Escape) steps out of it too.
func _unhandled_input(event: InputEvent) -> void:
	if console != null and console.is_open():
		return
	if _benchmark and event.is_action_pressed("ui_cancel") and not event.is_echo():
		var run: BenchmarkRun = get_node_or_null("BenchmarkRun") as BenchmarkRun
		if run == null or run.final_report.is_empty():
			get_tree().set_meta(BenchmarkRun.CANCELLED_META, true)
			if _benchmark_tune:
				get_tree().set_meta(BenchmarkRun.TUNE_CANCELLED_META, true)
		get_viewport().set_input_as_handled()
		_on_leave_requested()
		return
	if _benchmark or pause_menu == null:
		return
	if event.is_echo():
		return
	if event.is_action_pressed("pause") or (pause_menu.is_open() and event.is_action_pressed("ui_cancel")):
		pause_menu.toggle()
		get_viewport().set_input_as_handled()

## Drop every match voice before the scene is freed, including positional
## combat, footsteps and vehicles. A player freed while it is still mixing
## can keep one playback until process exit.
func _release_match_audio() -> void:
	# get_tree() on a node that was never added reports an error. Harnesses
	# release that way, and the checker treats the error as a failure.
	if is_inside_tree():
		ClientRetirement.for_tree(get_tree()).silence(self)
		return
	# A harness can release a manager that was never added to a tree.
	# Stopping here is safe: those voices are not leaving a process group.
	var retirement := ClientRetirement.new()
	retirement.silence(self)
	retirement.free()

## The background match radio lives under AudioPlayers and reads the audiogen manifest.
func _setup_radio() -> void:
	var radio_script = load("res://scripts/radio.gd")
	if radio_script == null:
		return
	radio = radio_script.new()
	radio.name = "Radio"
	# The score holds the air in a campaign: the radio starts off and the dial
	# still works. A station replaces the score; radio off gives it back.
	if local_match != null and CampaignScore.score_enabled(settings):
		radio.enabled = false
	var audio_parent = get_node_or_null("AudioPlayers")
	if audio_parent:
		audio_parent.add_child(radio)
	else:
		add_child(radio)
	radio.set_human_mode(is_human_player)
	# Recall Notice's building has no radio of its own; its card stays off screen.
	if hud and hud.has_method("show_now_playing"):
		radio.now_playing_changed.connect(func(info: Dictionary) -> void:
			if not _venue_quiets_radio():
				hud.show_now_playing(info))
	# Campaign text has its own score timing. In multiplayer only a playing
	# clip asks the station for space; captions and result cards are silent.
	if local_match != null and hud and hud.has_signal("host_spoke"):
		hud.host_spoke.connect(func(seconds): radio.duck(seconds))
	_setup_campaign_score()

## Campaign only, beside the radio under AudioPlayers. Multiplayer never has one.
## A story moment in play takes the air: the score cuts at once and a tuned
## station pauses where it is, both through their own seams.
var _story_hush: bool = false

## The radio pauses while a story page or a story moment in play owns the air.
## Recomputed every frame, so a moment in play must be part of it, not only
## a one-off hold that the next frame would release.
func radio_scene_hold() -> bool:
	return _story_hush or is_instance_valid(opening) or is_instance_valid(interlude) \
		or (still_here != null and not still_here.geometry.is_empty()) \
		or is_instance_valid(wipe_failure_page) or is_instance_valid(wipe_failure_coda)

func _hush_for_story(on: bool) -> void:
	_story_hush = on
	if campaign_score != null:
		campaign_score.hush(on)
	if radio != null:
		radio.set_scene_hold(on)


func _setup_campaign_score() -> void:
	if local_match == null:
		return
	campaign_score = CampaignScore.new()
	campaign_score.name = "CampaignScore"
	campaign_score.preferences = settings
	var audio_parent: Node = get_node_or_null("AudioPlayers")
	if audio_parent != null:
		audio_parent.add_child(campaign_score)
	else:
		add_child(campaign_score)
	if hud != null and hud.has_signal("host_spoke"):
		hud.host_spoke.connect(func(seconds: float) -> void: campaign_score.duck(seconds))

## Beside the radio, so leaving the match stops and clears it with the other
## match voices, and a voiced call lowers the station while it speaks.
func _setup_host_voice() -> void:
	host_voice = HostVoice.new()
	host_voice.name = "HostVoice"
	var audio_parent: Node = get_node_or_null("AudioPlayers")
	if audio_parent != null:
		audio_parent.add_child(host_voice)
	else:
		add_child(host_voice)
	if radio != null:
		host_voice.spoke.connect(func(seconds: float) -> void: radio.duck(seconds))
	if campaign_score != null:
		host_voice.spoke.connect(func(seconds: float) -> void: campaign_score.duck(seconds))

func _venue_quiets_radio() -> bool:
	return (m01_intake != null and m01_intake.active()) or (still_here != null and not still_here.geometry.is_empty())

func _resolve_boot() -> Dictionary:
	# Boot menu meta wins; then --rejoin; then --solo / LOCALEXCEPTION_SOLO; then --human; else spectator.
	if get_tree().has_meta("localexception_boot"):
		var meta = get_tree().get_meta("localexception_boot")
		if typeof(meta) == TYPE_DICTIONARY:
			var benchmark: Dictionary = BenchmarkRun.read_boot(meta)
			if not benchmark.is_empty():
				return {"role": "spectator", "name": "Spectator", "host": benchmark["host"], "hud_mode": "SPECTATING", "mode": "spectate", "benchmark": true, "benchmark_compare": benchmark["benchmark_compare"], "benchmark_tune": benchmark["benchmark_tune"]}
			var mode = str(meta.get("mode", "spectate"))
			var host = str(meta.get("host", "127.0.0.1:6767"))
			if mode == "campaign":
				var run_mode: String = str(meta.get("run_mode", "new"))
				var play_arrival: bool = typeof(meta.get("play_arrival")) == TYPE_BOOL and meta["play_arrival"]
				return {"role": "human", "name": settings.player_name(), "host": host, "hud_mode": "CAMPAIGN", "mode": mode, "run_mode": run_mode if run_mode in ["new", "resume"] else "new", "play_arrival":play_arrival}
			if mode == "solo":
				return {"role": "human", "name": settings.player_name(), "host": host, "hud_mode": "SOLO BROADCAST", "mode": mode}
			if mode == "join":
				return {"role": "human", "name": settings.player_name(), "host": host, "hud_mode": "PLAYING", "mode": mode}
			return {"role": "spectator", "name": "Spectator", "host": host, "hud_mode": "SPECTATING"}
	
	var args = OS.get_cmdline_args()
	var user_args = OS.get_cmdline_user_args()
	var rejoined: Dictionary = ReleaseInstall.rejoin_boot(user_args, settings.player_name())
	if not rejoined.is_empty():
		return rejoined
	var wants_solo = OS.get_environment("LOCALEXCEPTION_SOLO") == "1" or "--solo" in args or "--solo" in user_args
	if wants_solo:
		return {"role": "human", "name": settings.player_name(), "host": "127.0.0.1:6767", "hud_mode": "SOLO BROADCAST", "mode": "solo"}
	if "--human" in args or "--human" in user_args:
		return {"role": "human", "name": settings.player_name(), "host": "", "hud_mode": "PLAYING"}
	return {"role": "spectator", "name": "Spectator", "host": "", "hud_mode": "SPECTATING"}

func _load_audio_streams():
	var audio_dir = "res://assets/audio/"
	
	if frag_sound and ResourceLoader.exists(audio_dir + "frag.wav"):
		frag_sound.stream = load(audio_dir + "frag.wav")
	
	if round_start_sound and ResourceLoader.exists(audio_dir + "round_start.wav"):
		round_start_sound.stream = load(audio_dir + "round_start.wav")
	
	if round_end_sound and ResourceLoader.exists(audio_dir + "round_end.wav"):
		round_end_sound.stream = load(audio_dir + "round_end.wav")
	if ResourceLoader.exists(CRAWLER_SOUND_PATH):
		crawler_sound_stream = load(CRAWLER_SOUND_PATH)
	for key: String in PICKUP_SOUND_PATHS:
		if ResourceLoader.exists(PICKUP_SOUND_PATHS[key]):
			pickup_streams[key] = load(PICKUP_SOUND_PATHS[key])
	var audio_parent: Node = get_node_or_null("AudioPlayers")
	if audio_parent == null:
		audio_parent = self
	if pickup_sound == null:
		pickup_sound = AudioStreamPlayer.new()
		pickup_sound.name = "PickupSound"
		pickup_sound.bus = &"Effects"
		pickup_sound.volume_db = -6.0
		audio_parent.add_child(pickup_sound)
	if scope_sound == null:
		scope_sound = AudioStreamPlayer.new()
		scope_sound.name = "ScopeSound"
		scope_sound.bus = &"Effects"
		scope_sound.volume_db = -6.0
		audio_parent.add_child(scope_sound)
	if handling_audio == null:
		handling_audio = WeaponHandlingAudio.new()
		handling_audio.name = "WeaponHandling"
		add_child(handling_audio)
	if reload_sound == null:
		reload_sound = AudioStreamPlayer.new()
		reload_sound.name = "ReloadSound"
		reload_sound.bus = &"Effects"
		reload_sound.volume_db = RELOAD_COMPLETE_DB
		audio_parent.add_child(reload_sound)
		if ResourceLoader.exists(RELOAD_COMPLETE_SOUND_PATH):
			reload_complete_stream = load(RELOAD_COMPLETE_SOUND_PATH)

## Pickup feedback for the watched fighter. The event carries no ammunition
## pool, so the pad it came from says whether it was Cells.
func _play_pickup_cue(kind: String, pickup_id: String) -> void:
	var key: String = kind
	match kind:
		"golden_rail":
			key = "weapon"
		"grenade":
			key = "ammo"
		"ammo":
			var pad: Variant = pickups.get(pickup_id)
			if is_instance_valid(pad) and str(pad.get("ammo_pool")) == "cells":
				key = "cells"
	if pickup_sound == null or not pickup_streams.has(key):
		return
	pickup_sound.stream = pickup_streams[key]
	pickup_sound.play()
	pickup_cue_count += 1

func _scope_engaged() -> bool:
	return hud != null and hud.get("sniper_scope") != null and hud.sniper_scope.scoped()

## Raising and lowering the Sniper Rifle scope, heard only by its holder.
func _play_scope_cue(was_scoped: bool, now_scoped: bool) -> void:
	if was_scoped == now_scoped or scope_sound == null:
		return
	var path: String = L07Assets.SCOPE_IN_SOUND if now_scoped else L07Assets.SCOPE_OUT_SOUND
	if not ResourceLoader.exists(path):
		return
	scope_sound.stream = load(path)
	scope_sound.play()
	scope_cue_count += 1

## The HUD's reload cue, or null for a presenter without one.
func _reload_cue() -> ReloadCue:
	if hud == null:
		return null
	var equipment: Variant = hud.get("equipment_hud")
	if not equipment is Object or not is_instance_valid(equipment):
		return null
	var cue: Variant = (equipment as Object).get("reload")
	return cue if cue is ReloadCue else null

## Present what one validated loadout says about the local reload. Only the
## live first-person fighter hears or sees it; the cue deduplicates deadlines.
func _present_reload_cues(loadout: Dictionary) -> void:
	_refresh_reload_context()
	var cue: ReloadCue = _reload_cue()
	if cue == null or not _reload_context_live:
		return
	for event: String in cue.observe(loadout, Time.get_ticks_usec()):
		match event:
			"start":
				# The loadout starts the essential HUD bar. Only the public
				# accepted-action event plays its sound, including for us.
				cue.presented(Time.get_ticks_usec())
			"complete":
				_play_reload_sound(reload_complete_stream, RELOAD_COMPLETE_DB, RELOAD_COMPLETE_PITCH)
				reload_complete_cue_count += 1

func _play_reload_sound(stream: AudioStream, volume_db: float, pitch: float) -> void:
	if reload_sound == null or stream == null:
		return
	reload_sound.stream = stream
	reload_sound.volume_db = volume_db
	reload_sound.pitch_scale = pitch
	reload_sound.play()

## A live context is the joined fighter alive in first person on foot with a
## private loadout. Leaving it clears the reload cue and stops its sound, so
## swap, death, respawn, disconnect, map change and vehicles never leave a late
## cue. Re-entering adopts whatever the last loadout shows, silently.
func _refresh_reload_context() -> void:
	var cue: ReloadCue = _reload_cue()
	if cue == null or net_client == null:
		return
	var pawn: Variant = players.get(net_client.player_id)
	var live: bool = is_human_player and not net_client.equipment.is_empty() \
		and is_instance_valid(pawn) and int(pawn.hp) > 0 and hud.get("fp_juice_enabled") == true \
		and _vehicle_seat().is_empty()
	if live == _reload_context_live:
		return
	_reload_context_live = live
	cue.reset()
	if reload_sound != null and reload_sound.playing:
		reload_sound.stop()
	if live:
		cue.observe(net_client.equipment, Time.get_ticks_usec())

## Map change and disconnect: drop every reload cue, pose and sound at once.
## The next live refresh adopts the new venue's loadout silently.
func _reset_reload_presentation() -> void:
	if handling_audio != null:
		handling_audio.clear()
	_reload_context_live = false
	_reload_sent_down = false
	if reload_sound != null and reload_sound.playing:
		reload_sound.stop()
	var cue: ReloadCue = _reload_cue()
	if cue != null:
		cue.reset()
	var motion: Variant = hud.get("fp_reload_motion") if hud != null else null
	if motion is WeaponArt.ReloadMotion:
		(motion as WeaponArt.ReloadMotion).clear()

## A reload request left this client: the rising edge reached the socket, or R
## was pressed where guns have no magazines. A refusal the last loadout already
## predicts shows one short silent line; otherwise the request is pending.
func _note_reload_request() -> void:
	_refresh_reload_context()
	var cue: ReloadCue = _reload_cue()
	if cue != null and _reload_context_live:
		cue.request(net_client.equipment, Time.get_ticks_usec())

func _on_weapon_handling(data: Dictionary) -> void:
	if handling_audio == null:
		return
	var listener: Vector3 = camera.global_position if is_instance_valid(camera) and camera.is_inside_tree() else Vector3.INF
	if not handling_audio.present(data, listener):
		return
	if net_client != null and data.get("player_id") == net_client.player_id:
		if data.get("kind") == "reload_start":
			reload_start_cue_count += 1
		else:
			dry_fire_cue_count += 1

func _crawler_position(value: Variant) -> Vector3:
	if not value is Array or value.size() != 3:
		return Vector3.INF
	var coords: Array[float] = []
	for component: Variant in value:
		if typeof(component) != TYPE_FLOAT and typeof(component) != TYPE_INT:
			return Vector3.INF
		var number: float = float(component)
		if not is_finite(number) or absf(number) > 10000.0:
			return Vector3.INF
		coords.append(number)
	return Vector3(coords[0], coords[1], coords[2])

func _reset_crawler_cues() -> void:
	crawler_scrabble_count = 0
	crawler_last_position = Vector3.INF
	crawler_last_ms = -1000
	for voice: AudioStreamPlayer3D in crawler_sound_players:
		if is_instance_valid(voice):
			voice.stop()
	if hud != null and hud.crawler_caption != null:
		hud.crawler_caption.clear()
	if hud != null and hud.get("bark_caption") is BarkCaption:
		(hud.get("bark_caption") as BarkCaption).clear()
	if bark_voice != null and is_instance_valid(bark_voice):
		bark_voice.stop_all()

## Campaign chatter: caption always, voice when its slot is recorded.
func _on_bark(data: Dictionary) -> void:
	var caption: String = CampaignBarks.caption_key(data)
	if caption.is_empty():
		return
	if hud != null and hud.has_method("show_bark_caption"):
		hud.show_bark_caption(CampaignBarks.speaker_key(data), caption, CampaignBarks.is_union(data))
	if bark_voice == null or not is_instance_valid(bark_voice):
		bark_voice = BarkVoice.new()
		add_child(bark_voice)
	bark_voice.speak(data)
	if campaign_score != null:
		campaign_score.duck()

func _accept_crawler_scrabble(position: Vector3, now_ms: int) -> bool:
	if now_ms - crawler_last_ms < 300 and position.distance_squared_to(crawler_last_position) < 1.0:
		return false
	crawler_last_ms = now_ms
	crawler_last_position = position
	crawler_scrabble_count += 1
	return true

func _crawler_listener_near(position: Vector3) -> bool:
	var lens: Camera3D = get_node_or_null("SpectatorCamera/Camera3D") as Camera3D
	return lens != null and lens.global_position.distance_squared_to(position) <= CRAWLER_CUE_DISTANCE * CRAWLER_CUE_DISTANCE

func _play_crawler_scrabble(position: Vector3) -> void:
	var arena_root: Node3D = get_node_or_null("Arena") as Node3D
	if crawler_sound_stream == null or arena_root == null:
		return
	for index: int in range(crawler_sound_players.size() - 1, -1, -1):
		var existing: AudioStreamPlayer3D = crawler_sound_players[index]
		if not is_instance_valid(existing) or existing.get_parent() != arena_root:
			crawler_sound_players.remove_at(index)
	if crawler_sound_next >= crawler_sound_players.size():
		crawler_sound_next = 0
	if crawler_sound_players.size() < CRAWLER_SOUND_VOICES:
		var voice := AudioStreamPlayer3D.new()
		voice.name = "CrawlerScrabble%d" % crawler_sound_players.size()
		voice.stream = crawler_sound_stream
		voice.bus = &"Effects"
		voice.unit_size = 4.0
		voice.max_distance = 24.0
		voice.volume_db = -4.0
		arena_root.add_child(voice)
		crawler_sound_players.append(voice)
		crawler_sound_next = crawler_sound_players.size() - 1
	var player: AudioStreamPlayer3D = crawler_sound_players[crawler_sound_next]
	crawler_sound_next = (crawler_sound_next + 1) % CRAWLER_SOUND_VOICES
	player.global_position = position
	player.play()

func _try_continue(event: InputEvent) -> bool:
	if _continue_armed and is_human_player and event.is_action_pressed("ui_accept") \
		and (pause_menu == null or not pause_menu.is_open()) \
		and (console == null or not console.is_open()):
		var attempt: int = int(net_client.mission.get("state", {}).get("attempt", 0))
		if attempt != _continue_attempt_sent and net_client.send_mission_continue():
			_continue_attempt_sent = attempt
			_continue_armed = false
			_opening_release = true
			pending_jump = false
			pending_dodge = false
			pending_interact = false
			pending_throw = false
			throw_armed = false
			pending_place = false
			place_armed = false
			pending_reload = false
			reload_armed = false
			pending_remote_place = false
			remote_place_armed = false
			pending_remote_trigger = false
			remote_trigger_armed = false
			pending_weapon_swap = null
			interact_held = false
			return true
	return false

func _arm_continue() -> void:
	if not _continue_armed and _opening_input_released() and not net_client.mission.is_empty():
		var run: Variant = net_client.mission["state"].get("run")
		_continue_armed = run is Dictionary and run.get("status") == "continue"

## A departed mission in this process's own saved run. Development children,
## joined servers and arena matches never offer it.
func _run_can_continue() -> bool:
	if not is_human_player or local_match == null or not local_match.has_durable_run() or _leaving or net_client == null:
		return false
	var state: Dictionary = net_client.mission.get("state", {})
	var run: Variant = state.get("run")
	return state.get("phase") == "departed" and run is Dictionary and run.get("status") == "complete"

func _onward_available() -> bool:
	if not _run_can_continue():
		return false
	if is_instance_valid(interlude) or is_instance_valid(departure_review) or is_instance_valid(opening) or is_instance_valid(campaign_results):
		return false
	var state: Dictionary = net_client.mission.get("state", {})
	var result: Dictionary = CampaignResult.select(net_client.record, state, net_client.player_id)
	return not result.is_empty() and _results_played.has(result["key"])

## The prompt appears only after every held control is released, so the key
## that dismissed the departure scene cannot also leave the mission.
func _arm_onward() -> void:
	var available: bool = _onward_available()
	if not available:
		_onward_released = false
	elif not _onward_released and _opening_input_released():
		_onward_released = true
	var armed: bool = available and _onward_released
	if armed != _onward_armed:
		_onward_armed = armed
		if mission_hud != null:
			mission_hud.set_run_onward(armed)

func _onward_pressed(event: InputEvent) -> bool:
	return _onward_armed and event.is_action_pressed("ui_accept") and not event.is_echo() \
		and (pause_menu == null or not pause_menu.is_open()) and (console == null or not console.is_open())

## The tally's continue, or the older prompt, both ask Single Player to open
## the saved next mission. The tally defers this call so that button is done
## before the scene changes.
func _request_onward() -> void:
	if not _run_can_continue():
		return
	_onward_armed = false
	_onward_released = false
	onward_requested = true
	if not is_inside_tree():
		return
	var tree: SceneTree = get_tree()
	tree.set_meta(LocalMatch.ONWARD_META, true)
	# A headless harness records the handoff and keeps its own scene.
	if tree.has_meta("fragr_automated"):
		return
	_on_leave_requested()

func _input(_event):
	if _try_continue(_event):
		get_viewport().set_input_as_handled()
		return
	if _onward_pressed(_event):
		get_viewport().set_input_as_handled()
		_request_onward()
		return
	if _event.is_action_released("interact"):
		interact_held = false
	if _event.is_action_released("fire"):
		fire_armed = true
	if _event.is_action_released("jump"):
		jump_armed = true
	if _event.is_action_released("throw_grenade"):
		throw_armed = true
	if _event.is_action_released("place_mine"):
		place_armed = true
	if _event.is_action_released("reload"):
		reload_armed = true
	if _event.is_action_released("place_remote_mine"):
		remote_place_armed = true
	if _event.is_action_released("trigger_remote_mines"):
		remote_trigger_armed = true
	if controls_blocked():
		pending_fire = false
		pending_seat = ""
		pending_throw = false
		throw_armed = false
		pending_place = false
		place_armed = false
		pending_reload = false
		reload_armed = false
		pending_remote_place = false
		remote_place_armed = false
		pending_remote_trigger = false
		remote_trigger_armed = false
		return
	if Input.is_action_pressed("scoreboard") and hud != null and hud.handle_leaderboard_input(_event):
		get_viewport().set_input_as_handled()
		return
	if is_human_player and _podium_waits_on_me() and _event.is_action_pressed("fire") and not _event.is_echo():
		pending_again = true
	if is_human_player and _podium_waits_on_me() and not _event.is_echo():
		var pick: int = _podium_vote_press(_event)
		if pick > 0:
			pending_vote = pick
			get_viewport().set_input_as_handled()
			return
	if is_human_player and not local_life.alive():
		# Down: gameplay presses are not queued into the next life. Leaving
		# and speaking still work.
		_drop_life_presses()
		if Input.is_action_just_pressed("leave_match"):
			change_role(false)
		elif Input.is_action_just_pressed("speak"):
			_send_speak_taunt()
		return
	if is_human_player and throw_armed and _event.is_action_pressed("throw_grenade") and not _event.is_echo():
		pending_throw = true
	if is_human_player and place_armed and _event.is_action_pressed("place_mine") and not _event.is_echo():
		pending_place = true
	if is_human_player and reload_armed and _magazines_live() and _event.is_action_pressed("reload") and not _event.is_echo():
		pending_reload = true
		reload_armed = false
	elif is_human_player and not _magazines_live() and _event.is_action_pressed("reload") and not _event.is_echo():
		# Nothing goes on the wire where guns have no magazines; say so once.
		_note_reload_request()
	if is_human_player and remote_place_armed and _event.is_action_pressed("place_remote_mine") and not _event.is_echo():
		pending_remote_place = true
	if is_human_player and remote_trigger_armed and _event.is_action_pressed("trigger_remote_mines") and not _event.is_echo():
		pending_remote_trigger = true
	if is_human_player and _event.is_action_pressed("jump"):
		pending_jump = true
	if is_human_player and InputMap.has_action("dodge") and _event.is_action_pressed("dodge") and not _event.is_echo():
		pending_dodge = true
	if is_human_player and _event.is_action_pressed("fire") and not _event.is_echo():
		pending_fire = true
	if is_human_player and _event.is_action_pressed("interact"):
		if _offer_m05_departure():
			get_viewport().set_input_as_handled()
			return
		pending_interact = true
		interact_held = true
	if is_human_player and not _vehicle_seat().is_empty() and (_event.is_action_pressed("weapon_next") or _event.is_action_pressed("weapon_prev")):
		if _vehicle_kind() != "light_aircraft":
			pending_seat = "gunner" if _vehicle_seat() == "driver" else "driver"
		get_viewport().set_input_as_handled()
		return
	# InputMap actions (keyboard + joypad). Same join/leave path.
	if Input.is_action_just_pressed("join_as_human") and not is_human_player and _duel_room():
		# A Duel seats by the line: join it, or step out of it. The server
		# calls the head of the line to the next open seat.
		net_client.send_queue(not _in_duel_queue())
	elif Input.is_action_just_pressed("join_as_human") and not is_human_player:
		change_role(true)
	elif Input.is_action_just_pressed("leave_match") and is_human_player:
		change_role(false)
	elif is_human_player and Input.is_action_just_pressed("speak"):
		_send_speak_taunt()
	elif is_human_player and _event.is_action_pressed("weapon_next"):
		_choose_weapon(_next_weapon_swap(1))
	elif is_human_player and _event.is_action_pressed("weapon_prev"):
		_choose_weapon(_next_weapon_swap(-1))
	elif is_human_player:
		_choose_weapon(_slot_from_event(_event))

## A watched Duel on a shared server, where seats go to the queue.
func _duel_room() -> bool:
	return local_match == null and str(hud.match_rules.get("mode", "")) == "duel"

func _in_duel_queue() -> bool:
	return net_client.queue_place > 0

## The server opened a seat for the head of the line: rejoin as a fighter
## carrying its one-time token.
func _on_seat_called(token: String) -> void:
	if is_human_player or role_transition:
		return
	net_client.seat_token = token
	change_role(true)

## Winner stays: this fighter lost and passed the seat on. Watch again, at
## the back of the line.
func _on_seat_passed() -> void:
	is_human_player = true
	_queue_after_connect = true
	change_role(false)

## One transition for input, the menu, and the real-wire visual tour.
func change_role(play: bool) -> void:
	if local_match != null or role_transition or play == is_human_player:
		return
	role_transition = true
	hud.reset_event_context(true)
	_event_mission_receipt = ""
	_frag_identity.clear()
	_joined_ui_team = ""
	pending_jump = false
	pending_dodge = false
	pending_interact = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	interact_held = false
	net_client.leave_match()
	is_human_player = play
	if pause_menu != null:
		pause_menu.set_watch_available(play and not _benchmark)
	_clear_fp_state()
	_reset_local_life()
	pending_weapon_swap = null
	await get_tree().create_timer(0.1).timeout
	# The previous connection may have failed while its loading card was still
	# visible. A new role needs a fresh world gate, including clearing that error.
	_begin_world_load()
	net_client.requested_body = settings.player_body()
	net_client.requested_dress = settings.player_dress()
	net_client.connect_to_server("human" if play else "spectator", settings.player_name())
	hud.set_mode(("CAMPAIGN" if local_match != null else "PLAYING") if play else "SPECTATING")
	hud.set_ghost_rival("")
	if radio:
		radio.set_human_mode(play)
	role_transition = false

## Input sequence. The server echoes the newest accepted one in an Ack.
var input_seq: int = 0
## Newest Ack from the server: {seq, tick, x, z, yaw}. Live prediction needs
## a replayable movement step and a full authoritative body state first.
var last_ack: Dictionary = {}
var ack_probe: InputAckProbe = InputAckProbe.new()
## Opt-in stutter diagnosis (`stutter` console command, qa_stutter harness).
var stutter_trace: StutterTrace = StutterTrace.new()
var performance_overlay: PerformanceOverlay = null
## Where the last stopped trace was written, for the console and harnesses.
var stutter_trace_path: String = ""


func _on_ack_received(data: Dictionary) -> void:
	last_ack = data
	local_fire.acknowledge(int(data.get("seq", -1)), int(data.get("tick", -1)))
	ack_probe.record_ack(data, Time.get_ticks_usec())
	if is_human_player:
		var now_usec: int = Time.get_ticks_usec()
		local_life.observe_ack(data, now_usec)
		if _vehicle_seat() == "driver":
			vehicle_prediction.accept_driver_ack(data, now_usec)
		elif _vehicle_seat().is_empty():
			local_prediction.accept_ack(data, now_usec)
		_apply_local_prediction(now_usec)
	if stutter_trace.recording:
		var traced_usec: int = Time.get_ticks_usec()
		stutter_trace.record_ack(data, traced_usec)
		stutter_trace.observe_prediction(local_prediction, traced_usec)


## Snapshots reach the match through here so a recording trace can time the
## whole handler. Off, it is one boolean test before the ordinary handler.
func _on_snapshot_traced(data: Dictionary) -> void:
	if not stutter_trace.recording:
		_on_snapshot_received(data)
		return
	var started: int = Time.get_ticks_usec()
	_on_snapshot_received(data)
	var finished: int = Time.get_ticks_usec()
	stutter_trace.record_snapshot(data.get("tick"), started, finished - started)
	stutter_trace.observe_prediction(local_prediction, finished)


## Starts a stutter trace for this match. False when one is already running.
func begin_stutter_trace() -> bool:
	if stutter_trace.recording:
		return false
	stutter_trace.begin(Time.get_ticks_usec(), int(Time.get_unix_time_from_system() * 1000000.0), _stutter_context())
	if performance_overlay != null:
		performance_overlay.set_tracing(true)
	return true


## Stops the trace, writes it, and returns the report summary. An empty path
## writes under user://diagnostics with a timestamped name.
func end_stutter_trace(path: String = "") -> Dictionary:
	if not stutter_trace.recording:
		return {"error": "no stutter trace is recording"}
	if performance_overlay != null:
		performance_overlay.set_tracing(false)
	var saved: Dictionary = stutter_trace.stop(Time.get_ticks_usec())
	var target: String = path if not path.is_empty() else "user://diagnostics/stutter-%s.json" % \
		Time.get_datetime_string_from_system(true, false).replace(":", "").replace("-", "")
	var result: Error = StutterTrace.save(saved, target)
	stutter_trace_path = ProjectSettings.globalize_path(target) if result == OK else ""
	var report: Dictionary = StutterReport.analyze(saved)
	report["path"] = stutter_trace_path
	report["save_error"] = result
	return report


func _stutter_context() -> Dictionary:
	var role: String = "human" if is_human_player else "spectator"
	var window: Vector2i = get_window().size if get_window() != null else Vector2i.ZERO
	return {
		"engine": Engine.get_version_info().get("string", ""),
		"gameplay_version": LocalHost.GAMEPLAY_VERSION,
		"os": OS.get_name(),
		"adapter": RenderingServer.get_video_adapter_name(),
		"adapter_vendor": RenderingServer.get_video_adapter_vendor(),
		"rendering_method": RenderingServer.get_current_rendering_method(),
		"window": [window.x, window.y],
		"screen_refresh_hz": DisplayServer.screen_get_refresh_rate(),
		"vsync_mode": DisplayServer.window_get_vsync_mode(),
		"max_fps": Engine.max_fps,
		"video": _stutter_video_settings(),
		"server_url": str(net_client.server_url),
		"role": role,
		"map_id": current_map_id,
		"local_host": get_tree().root.get_node_or_null("LocalHost") != null,
	}


func _stutter_video_settings() -> Dictionary:
	var values: Dictionary = {}
	if settings == null:
		return values
	for key: String in ["display_mode", "fps_cap", "vsync", "show_fps", "resolution_height", "quality", "render_scale", "upscaling", "pixel_scale", "dither", "vertical_fov", "auto", "target_fps"]:
		values[key] = settings.get_value("video", key)
	return values


## Camera mode, followed body and pose for the trace, then the remote pawns
## whose interpolation had nothing newer to show this frame.
func _note_stutter_view(now_usec: int) -> void:
	var key: String = "none"
	var pose: Vector4 = Vector4(NAN, NAN, NAN, NAN)
	if is_instance_valid(camera):
		var target: Variant = camera.get("fp_target")
		var followed: String = str(target.get("player_id")) if target is Node and is_instance_valid(target) else ""
		key = "%s:%s:%s:%s" % ["first_person" if bool(camera.get("fp_mode")) else "third_person",
			followed, _vehicle_seat(), "human" if is_human_player else "spectator"]
		var forward: Vector3 = -camera.global_transform.basis.z
		pose = Vector4(camera.global_position.x, camera.global_position.y, camera.global_position.z, atan2(forward.z, forward.x))
	var starved: int = 0
	for id: Variant in players:
		var pawn: Variant = players[id]
		if not is_instance_valid(pawn) or bool(pawn.get("prediction_active")) \
				or bool(pawn.get("is_campaign_enemy")) or bool(pawn.get("is_campaign_companion")):
			continue
		var presentation: Variant = pawn.get("remote_presentation")
		if presentation is RemotePresentation and (presentation as RemotePresentation).starved:
			starved += 1
	stutter_trace.note_view(now_usec, key, pose, starved)
	stutter_trace.observe_prediction(local_prediction, now_usec)


## The console's `stutter` verb: start, stop [path], mark <label>, or status.
func stutter_command(args: Array[String]) -> PackedStringArray:
	var verb: String = args[0].to_lower() if not args.is_empty() else "status"
	match verb:
		"start":
			if not begin_stutter_trace():
				return PackedStringArray(["stutter trace already recording"])
			return PackedStringArray(["stutter trace recording; play the moment, then: stutter stop"])
		"mark":
			if not stutter_trace.recording:
				return PackedStringArray(["no stutter trace is recording"])
			var label: String = " ".join(args.slice(1))
			stutter_trace.mark(label, Time.get_ticks_usec())
			return PackedStringArray(["marked " + (label if not label.is_empty() else "mark")])
		"stop":
			var report: Dictionary = end_stutter_trace(args[1] if args.size() > 1 else "")
			if not str(report.get("error", "")).is_empty():
				return PackedStringArray([str(report["error"])])
			if int(report.get("save_error", OK)) != OK:
				return PackedStringArray(["stutter trace could not be saved (%d)" % int(report["save_error"])])
			var session: Dictionary = report["session"]
			var frames: Dictionary = session["frames"]
			var snaps: Dictionary = session["snapshots"]
			return PackedStringArray([
				"stutter trace saved: " + str(report["path"]),
				"frames %d, p50 %s ms, p99 %s ms, max %s ms, %d spikes, %d hitches" % [frames["count"],
					str(frames["p50_ms"]), str(frames["p99_ms"]), str(frames["max_ms"]), frames["spikes"], frames["hitches"]],
				"snapshots %d, gap p99 %s ms, max %s ms, %d gaps over 75 ms" % [snaps["count"],
					str(snaps["gap_p99_ms"]), str(snaps["gap_max_ms"]), snaps["gaps"]],
			])
		"status":
			return PackedStringArray(["stutter trace " + ("recording" if stutter_trace.recording else "off")])
	return PackedStringArray(["usage: stutter start | mark <label> | stop [path] | status"])


func begin_ack_probe() -> bool:
	if not is_human_player or net_client.connection_state != WebSocketPeer.STATE_OPEN:
		return false
	ack_probe.begin(Time.get_ticks_usec())
	net_client.tx_text_bytes = 0
	net_client.rx_text_bytes = 0
	net_client.track_text_bytes = true
	return true


func end_ack_probe() -> Dictionary:
	var report: Dictionary = ack_probe.finish(Time.get_ticks_usec())
	report["tx_text_payload_bytes"] = net_client.tx_text_bytes
	report["rx_text_payload_bytes"] = net_client.rx_text_bytes
	net_client.track_text_bytes = false
	return report


func _process(_delta):
	_feed_governor()
	if still_here != null:
		still_here.hearing = is_human_player and camera != null and bool(camera.get("fp_mode")) and not controls_blocked()
	if radio != null:
		# A story scene owns the music; the station resumes where it paused.
		radio.set_scene_hold(radio_scene_hold())
	if campaign_score != null:
		# Story pages own the music. The Still Here walk keeps its own bed.
		campaign_score.scene_hold = is_instance_valid(opening) or is_instance_valid(interlude) or is_instance_valid(still_here_page) \
			or is_instance_valid(wipe_failure_page) or is_instance_valid(wipe_failure_coda)
		campaign_score.radio_playing = radio != null and str((radio.now_playing() as Dictionary).get("state", "")) in ["playing", "idle"]
	_arm_continue()
	_arm_onward()
	if _opening_release and _opening_input_released():
		_opening_release = false
		_submit_mission_readiness()
	if mouse_capture != null:
		mouse_capture.set_gameplay(not controls_blocked())
	if radio != null and m01_intake != null:
		radio.venue_db = m01_intake.radio_level_db(camera.global_position if camera is Node3D else Vector3.INF)
	if is_human_player and net_client.connection_state != WebSocketPeer.STATE_OPEN and local_prediction.active():
		_reset_prediction_for_connection("connection_lost")
	if not is_human_player:
		_update_followed_weapon()
	_refresh_ui_context(ActorState.participants(latest_snapshot.get("players", [])))
	_update_nameplates()
	if camera and is_human_player:
		camera.assist_targets = assist_targets()
	if hud and camera:
		var watched: Node = players.get(local_fp_pawn_id) if is_human_player else camera.get_followed_target()
		hud.set_fp_walk_speed(float(watched.get("presentation_speed")) if is_instance_valid(watched) else 0.0)
		_update_scope(_delta)
	if is_human_player and not role_transition and net_client.connection_state == WebSocketPeer.STATE_OPEN and _has_local_input_target():
		_send_local_action(Time.get_ticks_usec())
	elif is_human_player and (pending_again or pending_vote > 0) and not role_transition and net_client.connection_state == WebSocketPeer.STATE_OPEN:
		_send_podium_again()
	var fire_allowed: bool = _local_fire_allowed()
	if _local_fire_allowed_last_frame and not fire_allowed:
		_cancel_local_fire_effect()
	_local_fire_allowed_last_frame = fire_allowed
	if is_human_player:
		var now_usec: int = Time.get_ticks_usec()
		_update_death_presentation(now_usec)
		local_prediction.advance(now_usec)
		local_prediction.decay_visual(_delta)
		vehicle_prediction.advance(now_usec)
		vehicle_prediction.decay_visual(_delta)
		_apply_local_prediction(now_usec)
	_update_vehicle_view()
	if stutter_trace.recording:
		_note_stutter_view(Time.get_ticks_usec())


## The Sniper Rifle's scope is presentation: held input narrows the local view
## and look rate only. The selected weapon and life come from server facts.
func _update_scope(delta: float) -> void:
	var pawn: Node = players.get(local_fp_pawn_id)
	var alive: bool = is_instance_valid(pawn) and int(pawn.get("hp")) > 0
	var held: bool = is_human_player and InputMap.has_action("scope") and Input.is_action_pressed("scope")
	var enabled: bool = is_human_player and alive and not controls_blocked() and bool(camera.get("fp_mode")) and _vehicle_seat().is_empty()
	var was_scoped: bool = _scope_engaged()
	camera.zoom_factor = hud.update_scope(delta, _current_weapon_wire(), held, enabled)
	_play_scope_cue(was_scoped, _scope_engaged())
	if camera.has_method("apply_zoom"):
		camera.apply_zoom()

func _clear_predicted_pawn() -> void:
	var pawn: Node = players.get(local_fp_pawn_id)
	if is_instance_valid(pawn) and pawn.has_method("clear_predicted_position"):
		pawn.clear_predicted_position()


func _reset_prediction_for_connection(reason: String) -> void:
	_reset_local_fire()
	vehicle_prediction.reset_vehicle(reason)
	if incoming_feedback != null:
		incoming_feedback.reset()
	local_prediction.reset(reason, true)
	_clear_predicted_pawn()
	_adopt_local_spawn_snapshot = is_human_player
	pending_jump = false
	pending_dodge = false
	pending_interact = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false


## The clock the local body was last drawn for, read by the feel probe.
var presented_usec: int = 0

func _apply_local_prediction(now_usec: int = -1) -> void:
	presented_usec = now_usec
	var pawn: Node = players.get(local_fp_pawn_id)
	if not is_instance_valid(pawn):
		return
	if not _vehicle_seat().is_empty():
		var vehicle_pose: Dictionary = vehicle_prediction.presented_motion(now_usec) if _vehicle_seat() == "driver" else {}
		if not vehicle_pose.is_empty() and pawn.has_method("set_predicted_position"):
			var feet: Vector3 = VehicleStep.seat_feet(vehicle_pose["position"], float(vehicle_pose["yaw"]), "driver", _vehicle_kind())
			pawn.set_predicted_position(feet + Vector3(0, LocalPrediction.FLOOR_OFFSET, 0), 0.0)
			if arena_vehicles != null:
				arena_vehicles.predicted_pose = vehicle_pose
		elif pawn.has_method("clear_predicted_position"):
			pawn.clear_predicted_position()
		return
	if local_prediction.active() and pawn.hp > 0 and _has_local_input_target() and pawn.has_method("set_predicted_position"):
		var velocity: Vector2 = Vector2(float(local_prediction.state["vx"]), float(local_prediction.state["vz"]))
		var shown: Vector3 = local_prediction.presented_position(now_usec)
		pawn.set_predicted_position(shown, velocity.length())
		if pawn.has_method("set_ducking"):
			pawn.set_ducking(local_prediction.presented_ducking(now_usec))
		if pawn.has_method("set_predicted_airborne"):
			pawn.set_predicted_airborne(local_prediction.presented_airborne(now_usec))
	elif pawn.has_method("clear_predicted_position"):
		pawn.clear_predicted_position()

## One action message per displayed frame flooded the server at high frame
## rates: a 500 fps client sent twice the 256 per second inbound budget, so
## about half its messages were dropped, and a one-frame Use or jump tap rode
## exactly one of them. Sends are paced below the budget instead, and discrete
## presses stay latched until a message actually carries them.
const ACTION_SEND_INTERVAL_USEC: int = 1000000 / 120
const MAX_ACTION_SEQ: int = 4294967295
var _last_action_usec: int = -ACTION_SEND_INTERVAL_USEC

## A magazine loadout is the only permission to put reload on the wire.
## An older server has never heard the key, and deny_unknown_fields drops it.
func _magazines_live() -> bool:
	if net_client == null:
		return false
	var equipment: Variant = net_client.get("equipment")
	return equipment is Dictionary and (equipment as Dictionary).has("loaded")

func _send_local_action(now_usec: int) -> bool:
	if now_usec - _last_action_usec < ACTION_SEND_INTERVAL_USEC:
		return false
	_last_action_usec = now_usec
	# Keys, the strafe modifier and the left stick all reduce to the same four
	# direction bits the server has always read.
	var strafing: bool = Input.is_action_pressed("strafe")
	var pad: Dictionary = camera.pad_move_bits() if camera and camera.has_method("pad_move_bits") else {}
	action_state.forward = Input.is_action_pressed("move_forward") or bool(pad.get("forward", false))
	action_state.back = Input.is_action_pressed("move_back") or bool(pad.get("back", false))
	action_state.left = Input.is_action_pressed("move_left") or (strafing and Input.is_action_pressed("turn_left")) or bool(pad.get("left", false))
	action_state.right = Input.is_action_pressed("move_right") or (strafing and Input.is_action_pressed("turn_right")) or bool(pad.get("right", false))
	if not Input.is_action_pressed("fire") and not pending_fire:
		fire_armed = true
	action_state.fire = fire_armed and (pending_fire or Input.is_action_pressed("fire"))
	if not Input.is_action_pressed("jump") and not pending_jump:
		jump_armed = true
	action_state.jump = jump_armed and (pending_jump or Input.is_action_pressed("jump"))
	# A held key latches once; the input event path above catches a tap
	# shorter than one send.
	var dodge_down: bool = InputMap.has_action("dodge") and Input.is_action_pressed("dodge")
	if dodge_down and not _dodge_was_down:
		pending_dodge = true
	_dodge_was_down = dodge_down
	if pending_dodge and _vehicle_seat().is_empty():
		action_state["dodge"] = true
	else:
		action_state.erase("dodge")
	action_state.interact = pending_interact or interact_held
	if not Input.is_action_pressed("throw_grenade") and not pending_throw:
		throw_armed = true
	action_state.throw_grenade = throw_armed and (pending_throw or Input.is_action_pressed("throw_grenade"))
	if not Input.is_action_pressed("place_mine") and not pending_place:
		place_armed = true
	action_state.place_mine = place_armed and (pending_place or Input.is_action_pressed("place_mine"))
	if not InputMap.has_action("reload") or (not Input.is_action_pressed("reload") and not pending_reload):
		reload_armed = true
	var reload_down: bool = false
	if not controls_blocked() and _magazines_live():
		reload_down = pending_reload or (InputMap.has_action("reload") and Input.is_action_pressed("reload"))
	if reload_down:
		action_state["reload"] = true
	else:
		action_state.erase("reload")
	if not Input.is_action_pressed("place_remote_mine") and not pending_remote_place:
		remote_place_armed = true
	action_state.place_remote_mine = remote_place_armed and (pending_remote_place or Input.is_action_pressed("place_remote_mine"))
	if not Input.is_action_pressed("trigger_remote_mines") and not pending_remote_trigger:
		remote_trigger_armed = true
	action_state.trigger_remote_mines = remote_trigger_armed and (pending_remote_trigger or Input.is_action_pressed("trigger_remote_mines"))
	# Client-owned yaw: the server takes the absolute facing and never turns
	# us at a fixed rate, so the look axis does not round-trip. Turn bits stay
	# zero for humans and remain the path for agents and older clients.
	if camera and camera.has_method("consume_yaw"):
		action_state.yaw = camera.consume_yaw()
		action_state.pitch = camera.consume_pitch()
	if controls_blocked():
		interact_held = false
		pending_fire = false
		pending_seat = ""
		pending_jump = false
		pending_dodge = false
		pending_interact = false
		pending_throw = false
		throw_armed = false
		pending_place = false
		place_armed = false
		pending_reload = false
		reload_armed = false
		pending_remote_place = false
		remote_place_armed = false
		pending_remote_trigger = false
		remote_trigger_armed = false
		for key in ["forward", "back", "left", "right", "fire", "jump", "interact", "throw_grenade", "place_mine", "place_remote_mine", "trigger_remote_mines"]:
			action_state[key] = false
		action_state.erase("duck")
		action_state.erase("dodge")
		pending_weapon_swap = null
	var duck_down: bool = (
		not controls_blocked()
		and net_client != null
		and net_client.get("duck_supported") == true
		and InputMap.has_action("duck")
		and Input.is_action_pressed("duck")
	)
	if duck_down:
		action_state["duck"] = true
	else:
		action_state.erase("duck")
	action_state.turn_left = false
	action_state.turn_right = false
	if pending_again and not controls_blocked():
		action_state["again"] = true
	else:
		action_state.erase("again")
	if pending_vote > 0 and not controls_blocked():
		action_state["vote"] = pending_vote
	else:
		action_state.erase("vote")
	if _mission_controls_blocked():
		action_state.erase("yaw")
		action_state.erase("pitch")
	input_seq = 1 if input_seq >= MAX_ACTION_SEQ else input_seq + 1
	action_state.seq = input_seq
	# The server tick other fighters are being drawn at, a fact this client
	# knows. The server checks it and decides any rewind; absent, it rewinds
	# nothing.
	var view: float = view_clock.view_tick(now_usec)
	if view >= 0.0:
		action_state["view_tick"] = view
	else:
		action_state.erase("view_tick")
	action_state.weapon_swap = pending_weapon_swap
	var seat: String = _vehicle_seat()
	if not seat.is_empty():
		action_state.weapon_swap = null
		action_state.throw_grenade = false
		action_state.place_mine = false
		action_state.erase("reload")
		if _vehicle_kind() != "light_aircraft" or seat != "driver":
			action_state.erase("duck")
		if seat == "driver":
			action_state.fire = false
	if not seat.is_empty() and not pending_seat.is_empty() and not controls_blocked():
		action_state["seat"] = pending_seat
	else:
		action_state.erase("seat")
	var send_usec: int = 0
	if ack_probe.active:
		send_usec = Time.get_ticks_usec()
	var predicting: bool = local_prediction.active()
	net_client.last_send_ok = false
	net_client.send_action(action_state)
	if seat == "driver":
		vehicle_prediction.record_driver_action(action_state, now_usec, net_client.last_send_ok)
	if predicting:
		local_prediction.record_action(action_state, now_usec, net_client.last_send_ok)
	if ack_probe.active:
		if net_client.last_send_ok:
			ack_probe.record_send(input_seq, send_usec)
		else:
			ack_probe.failed_sends += 1
	if net_client.last_send_ok:
		var reload_sent: bool = bool(action_state.get("reload", false))
		if reload_sent and not _reload_sent_down:
			_note_reload_request()
		_reload_sent_down = reload_sent
		_present_local_fire(action_state, now_usec)
		pending_seat = ""
		pending_again = false
		pending_vote = 0
		pending_fire = false
		pending_jump = false
		pending_dodge = false
		pending_interact = false
		pending_throw = false
		pending_place = false
		pending_reload = false
		pending_remote_place = false
		pending_remote_trigger = false
		pending_weapon_swap = null
	return true

## Local trigger response uses the same successfully sent action as movement.
## Inventory is read-only and every world impact stays in the resolved path.
func _present_local_fire(action: Dictionary, now_usec: int) -> void:
	if not _local_fire_allowed():
		local_fire.sent(action, {}, "", int(latest_snapshot.get("tick", -1)), now_usec, false)
		return
	var weapon: String = _current_weapon_wire()
	if not local_fire.sent(action, net_client.equipment, weapon,
		int(latest_snapshot.get("tick", -1)), now_usec, _local_fire_allowed()):
		return
	var pawn: Node = players.get(local_fp_pawn_id)
	pawn.show_muzzle_flash(weapon.capitalize())
	_show_fire_juice(weapon.capitalize())


## The shooter's own fire presentation: the viewmodel kick and flash, and the
## camera punch when this view is the shooter's first person.
func _show_fire_juice(weapon_name: String) -> void:
	if hud and hud.has_method("show_fire_juice"):
		hud.show_fire_juice(weapon_name)
	ViewLight.flash(_view_camera(), weapon_name, settings.screen_flashes() if settings != null else 0)
	if camera != null and camera.has_method("punch_for_weapon") and _vehicle_seat().is_empty():
		camera.punch_for_weapon(weapon_name)

## A fighter with no body to steer (fragged at the whistle, or out of lives)
## still answers the podium: one numbered Action carrying only `again`.
func _send_podium_again() -> void:
	input_seq = 1 if input_seq >= MAX_ACTION_SEQ else input_seq + 1
	net_client.last_send_ok = false
	var press: Dictionary = {"seq": input_seq}
	if pending_again:
		press["again"] = true
	if pending_vote > 0:
		press["vote"] = pending_vote
	net_client.send_action(press)
	if net_client.last_send_ok:
		pending_again = false
		pending_vote = 0

## A vote key on the podium: 1 to 3 pick a map, the weapon cycle steps
## from your ballot on a pad. The map id the press asks for, or 0.
func _podium_vote_press(event: InputEvent) -> int:
	var podium: Variant = latest_snapshot.get("podium")
	if not podium is Dictionary or not (podium as Dictionary).get("vote") is Dictionary:
		return 0
	var vote: Dictionary = podium["vote"]
	var me: String = str(net_client.player_id)
	for slot: int in PodiumBoard.VOTE_KEYS.size():
		if event.is_action_pressed(PodiumBoard.VOTE_KEYS[slot]):
			return PodiumBoard.choice(vote, me, slot)
	if event.is_action_pressed("weapon_next"):
		return PodiumBoard.choice(vote, me, 0, 1)
	if event.is_action_pressed("weapon_prev"):
		return PodiumBoard.choice(vote, me, 0, -1)
	return 0

## The podium is up and counts this fighter: a fire press asks for one more.
func _podium_waits_on_me() -> bool:
	if latest_snapshot.get("round_state") != "Ended" or net_client == null or net_client.player_id == null:
		return false
	var podium: Variant = latest_snapshot.get("podium")
	return podium is Dictionary and (podium.get("voters") is int or podium.get("voters") is float) \
		and int(podium["voters"]) > 0

func _local_fire_allowed() -> bool:
	if not is_human_player or net_client == null or net_client.connection_state != WebSocketPeer.STATE_OPEN \
		or controls_blocked() or not _has_local_input_target() or not _vehicle_seat().is_empty():
		return false
	var pawn: Node = players.get(local_fp_pawn_id)
	if not is_instance_valid(pawn) or int(pawn.get("hp")) <= 0:
		return false
	if latest_snapshot.get("round_state") != "Active":
		return false
	var sabotage: Variant = latest_snapshot.get("sabotage")
	if sabotage is Dictionary and sabotage.get("phase") not in ["live", "planted"]:
		return false
	return pawn.get_weapon_name().to_lower() == _current_weapon_wire()

func _cancel_local_fire_effect() -> void:
	if hud and hud.has_method("cancel_fire_juice"):
		hud.cancel_fire_juice()
	ViewLight.cancel(_view_camera())
	var pawn: Node = players.get(local_fp_pawn_id)
	if is_instance_valid(pawn) and pawn.has_method("cancel_fire_feedback"):
		pawn.cancel_fire_feedback()

## The view camera the first-person muzzle light and gun measurement ride.
func _view_camera() -> Camera3D:
	return get_node_or_null("SpectatorCamera/Camera3D") as Camera3D

func _reset_local_fire() -> void:
	pending_fire = false
	_cancel_local_fire_effect()
	# A death snapshot can also confirm the last shot in a trade. Consume that
	# receipt before forgetting the old life, even if the pawn was removed.
	if _receiving_snapshot:
		_reset_fire_after_snapshot = true
		return
	local_fire.reset()
	_local_fire_allowed_last_frame = false

func _on_mission_received(state: Dictionary) -> void:
	var receipt: String = "%s:%d" % [str(state.get("id", "")), int(state.get("attempt", 0))] if not state.is_empty() else ""
	var run: Variant = state.get("run")
	var continuation: String = "%s:%s" % [receipt, str(run.get("id", ""))] if run is Dictionary and run.get("status") == "continue" else ""
	# A refresh of the same pending retry must not disarm a fresh accept
	# press between network polling and input delivery. New runs, attempts
	# and non-continue states still require input release before arming.
	if receipt != _event_mission_receipt or continuation.is_empty() or continuation != _continue_context:
		_continue_armed = false
	_continue_context = continuation
	if not _event_mission_receipt.is_empty() and receipt != _event_mission_receipt:
		hud.reset_event_context()
	_event_mission_receipt = receipt
	if is_instance_valid(departure_review):
		if not _m05_departure_available():
			_close_departure_review()
		else:
			departure_review.apply(state, net_client.mission_geometry["m05"]["boarding"])
	local_prediction.apply_m13(state)
	local_prediction.apply_m05(state)
	if arena_cover != null:
		arena_cover.apply_m05(state)
		arena_cover.apply_m13(state)
	if camera != null and not local_prediction.arena.is_empty():
		camera.assist_solids = local_prediction.arena["solids"]
	if is_human_player and state.get("run") is Dictionary and state["run"]["status"] == "playing":
		var attempt: int = int(state["attempt"])
		if attempt > 1 and attempt != _presented_attempt:
			local_prediction.reset("continue", true)
			_clear_predicted_pawn()
			_retry_snapshot_tick = int(net_client.mission["tick"])
			_reset_crawler_cues()
			_adopt_local_spawn_snapshot = true
		_presented_attempt = attempt
	if mission_hud != null:
		mission_hud.boarding_region = net_client.mission_geometry.get("m05", {}).get("boarding", {})
		mission_hud.geometry = net_client.mission_geometry
		mission_hud.apply(state, str(net_client.player_id) if is_human_player else "")
	_ensure_mission_controllers(str(state.get("id", "")))
	if m01_intake != null:
		m01_intake.apply_state(state)
	if m20_hold != null:
		m20_hold.apply(state, net_client.mission_geometry)
	if m02_ward != null:
		m02_ward.apply_state(state)
	if m03_yard != null:
		m03_yard.apply_state(state)
	if m04_town != null:
		m04_town.apply_state(state)
		m04_town.apply_vote(arena_cover)
	if m05_town != null:
		m05_town.apply_state(state)
	if m05_dressing != null:
		m05_dressing.apply_state(state)
	if m06_port != null:
		m06_port.apply_state(state)
	if m08_archive != null:
		m08_archive.apply_state(state)
	if m07_town != null:
		m07_town.apply_state(state)
	if m09_berth != null:
		m09_berth.apply_state(state)
	if m10_ship != null:
		m10_ship.apply_state(state)
	if m11_tender != null:
		m11_tender.apply_state(state)
	if m13_foundry != null:
		m13_foundry.apply_state(state)
	if m14_launch != null:
		m14_launch.apply_state(state)
	if m15_stadium != null:
		m15_stadium.apply_state(state)
	if m16_avenue != null:
		m16_avenue.apply_state(state)
	if m17_office != null:
		m17_office.apply_state(state)
	if m18_transit != null:
		m18_transit.apply_state(state)
	if m19_works != null:
		m19_works.apply_state(state)
	if m20_waterworks != null:
		m20_waterworks.apply_state(state)
	if still_here != null:
		still_here.apply_state(state)
		_present_still_here(state)
	_present_wipe_failure(state)
	if m12_habitat != null:
		m12_habitat.apply_state(state)
	if latch_lines != null:
		latch_lines.apply_state(state)
	hud.set_campaign(not state.is_empty())
	_submit_mission_readiness()
	play_departure_scene(state)
	_try_campaign_results()

## The card while the world turns, and the ending once Latch is asked the
## score. Presentation for the human at this client; the server has already
## turned the world or ended the epilogue.
func _present_still_here(state: Dictionary) -> void:
	if not is_human_player or state.get("id") != MissionState.STILL_HERE_ID or not state.get("epilogue") is Dictionary:
		return
	var facts: Dictionary = state["epilogue"]
	if facts.get("turning_at") != null and not facts["later"] and not is_instance_valid(still_here_turn):
		still_here_turn = StillHereTurn.new()
		still_here_turn.name = "StillHereTurn"
		still_here_turn.finished.connect(func() -> void: still_here_turn = null)
		still_here_turn.covered.connect(_open_years_later)
		add_child(still_here_turn)
		_clear_story_input()
	if state.get("phase") == "departed" and not is_instance_valid(still_here_coda):
		still_here_coda = StillHereCoda.new()
		still_here_coda.name = "StillHereCoda"
		still_here_coda.refuge = still_here
		still_here_coda.camera = camera
		still_here_coda.finished.connect(_on_still_here_finished)
		add_child(still_here_coda)
		_clear_story_input()

## Once the court has gone dark, the page that says time has passed opens
## over the cover. The cover lifts after the reader is done and the server's
## later world is in place; without a page the cover says it alone.
func _open_years_later() -> void:
	if not is_instance_valid(still_here_turn) or is_instance_valid(still_here_page):
		return
	var manifest: Dictionary = StoryScene.load_scene(StoryScene.STILL_HERE_LATER)
	if manifest.is_empty():
		return
	still_here_page = ScenePlayer.new(manifest)
	still_here_page.name = "StillHereLater"
	still_here_page.completed.connect(_on_years_later_read)
	add_child(still_here_page)
	still_here_turn.page_opened()

func _on_years_later_read() -> void:
	if is_instance_valid(still_here_page):
		still_here_page.queue_free()
	still_here_page = null
	if is_instance_valid(still_here_turn):
		still_here_turn.page_closed()
	_clear_story_input()

## The wipe's other ending. A durable run that runs out of continues in
## levels 18 to 20 ends here: once the server has failed the run and the fall
## has had a moment on screen, the pages say what became of everyone else,
## then the same fragment, anomaly and credits close it. It never opens Still
## Here and never claims the player reached that future.
func _present_wipe_failure(state: Dictionary) -> void:
	if _wipe_failure_started or not is_human_player or local_match == null or not local_match.has_durable_run():
		return
	if str(state.get("id", "")) not in StoryScene.WIPE_LEVELS:
		return
	var run: Variant = state.get("run")
	if not run is Dictionary or run.get("status") != "failed":
		return
	_wipe_failure_started = true
	# The fall holds on its own: no run-over card offers the menu first.
	if mission_hud != null:
		mission_hud.set_wipe_ending(true)
	if is_inside_tree():
		get_tree().create_timer(WIPE_FAILURE_DELAY).timeout.connect(_open_wipe_failure)

func _open_wipe_failure() -> void:
	if not is_inside_tree() or _leaving or is_instance_valid(wipe_failure_page) or is_instance_valid(wipe_failure_coda):
		return
	var manifest: Dictionary = StoryScene.load_scene(StoryScene.WIPE_FAILURE)
	if manifest.is_empty():
		_close_wipe_failure_pages()
		return
	wipe_failure_page = ScenePlayer.new(manifest)
	if campaign_score != null:
		campaign_score.note_scene(manifest)
	wipe_failure_page.name = "WipeFailure"
	wipe_failure_page.completed.connect(_close_wipe_failure_pages)
	add_child(wipe_failure_page)

func _close_wipe_failure_pages() -> void:
	if is_instance_valid(wipe_failure_page):
		wipe_failure_page.queue_free()
	wipe_failure_page = null
	_clear_story_input()
	if is_instance_valid(wipe_failure_coda):
		return
	wipe_failure_coda = StillHereCoda.new()
	wipe_failure_coda.name = "WipeFailureCoda"
	wipe_failure_coda.ending = StillHereCoda.EXHAUSTION
	wipe_failure_coda.finished.connect(_on_still_here_finished)
	add_child(wipe_failure_coda)

## The credits are done: back to the menu, where the run's saved result
## stays, whichever ending this was.
func _on_still_here_finished() -> void:
	if get_tree().has_meta("fragr_automated"):
		return
	_on_leave_requested()

func _m05_departure_available() -> bool:
	var value: Dictionary = net_client.mission.get("state", {})
	if value.get("id") != MissionState.M05_ID or value.get("phase") != "in_progress":
		return false
	for prompt: Dictionary in value["prompts"]:
		if prompt["player_id"] == net_client.player_id and prompt["kind"] == "objective_use":
			return true
	return false

func _offer_m05_departure() -> bool:
	if not _m05_departure_available():
		return false
	departure_review = DepartureReview.new()
	departure_review.name = "DepartureReview"
	departure_review.apply(net_client.mission["state"], net_client.mission_geometry["m05"]["boarding"])
	departure_review.confirmed.connect(_confirm_m05_departure)
	departure_review.cancelled.connect(_close_departure_review)
	add_child(departure_review)
	pending_interact = false
	interact_held = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	return true

func _close_departure_review() -> void:
	if is_instance_valid(departure_review):
		departure_review.queue_free()
	departure_review = null

func _confirm_m05_departure() -> void:
	var available: bool = _m05_departure_available()
	_close_departure_review()
	# The fresh physical Use press goes through the existing Action channel.
	# Server readiness, position and current mission still decide departure.
	if available:
		pending_interact = true
		interact_held = false

## Presentation after the server has already moved the party on. Once per
## mission per session; skipping or finishing sends nothing to the server.
func play_departure_scene(state: Dictionary) -> void:
	if not is_human_player or local_match == null or state.get("phase") != "departed" or is_instance_valid(interlude):
		return
	var mission_id: String = str(state.get("id", ""))
	var scene_id: String = StoryScene.AFTER_MISSION.get(mission_id, "")
	if scene_id.is_empty() or _interludes_played.has(mission_id) or not StoryScene.exists(scene_id):
		return
	_interludes_played[mission_id] = true
	var manifest: Dictionary = StoryScene.load_scene(scene_id)
	if manifest.is_empty():
		return
	interlude = ScenePlayer.new(manifest)
	if campaign_score != null:
		campaign_score.note_scene(manifest)
	interlude.completed.connect(_on_interlude_completed)
	add_child(interlude)

func _on_interlude_completed() -> void:
	if is_instance_valid(interlude):
		interlude.queue_free()
	interlude = null
	_clear_story_input()
	_try_campaign_results()

func _try_campaign_results() -> void:
	if not is_human_player or local_match == null or net_client == null or _leaving or is_instance_valid(opening) or is_instance_valid(interlude) or is_instance_valid(campaign_results):
		return
	# The epilogue ends in its own coda, never a tally.
	if net_client.mission.get("state", {}).get("id") == MissionState.STILL_HERE_ID:
		return
	var result: Dictionary = CampaignResult.select(net_client.record, net_client.mission.get("state", {}), net_client.player_id)
	if result.is_empty() or _results_played.has(result["key"]):
		return
	# A record may arrive before mission state. Give the existing story hook its
	# first opportunity regardless of which wire update completed the pair.
	play_departure_scene(net_client.mission["state"])
	if is_instance_valid(interlude):
		return
	_results_played[result["key"]] = true
	_onward_armed = false
	_onward_released = false
	_clear_story_input()
	if records != null:
		result["comparison"] = records.mission_comparison(net_client.record, local_match.server_sha256)
	campaign_results = CampaignResults.new(result)
	campaign_results.completed.connect(_on_campaign_results_completed)
	add_child(campaign_results)

func _on_campaign_results_completed() -> void:
	_close_campaign_results()
	_onward_armed = false
	_onward_released = false
	_clear_story_input()
	if not _onward_available():
		return
	if is_inside_tree():
		_request_onward.call_deferred()
	else:
		_request_onward()

func _close_campaign_results() -> void:
	if is_instance_valid(campaign_results):
		campaign_results.queue_free()
	campaign_results = null

func _clear_story_input() -> void:
	pending_jump = false
	pending_dodge = false
	pending_interact = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	interact_held = false
	pending_weapon_swap = null

## Body centres of the hostiles aim assist may help with: live Union
## enemies on a mission map, every other live fighter in an arena. The camera
## still checks range, the cone and line of sight against the map solids.
func assist_targets() -> Array:
	var out: Array = []
	var mission: bool = _mission_map()
	var own_team: String = ""
	var local_pawn: Node = players.get(local_fp_pawn_id)
	if is_instance_valid(local_pawn):
		own_team = MatchRules.valid_team(local_pawn.get("team"))
	for id: Variant in players:
		var pawn: Node = players[id]
		if not is_instance_valid(pawn) or str(id) == local_fp_pawn_id or int(pawn.get("hp")) <= 0:
			continue
		if bool(pawn.get("is_campaign_companion")):
			continue
		var enemy: bool = bool(pawn.get("is_campaign_enemy"))
		if enemy != mission:
			continue
		if not mission and own_team != "" and MatchRules.valid_team(pawn.get("team")) == own_team:
			continue
		if mission and str((pawn.get("campaign_actor") as Dictionary).get("phase", "")) == "dead":
			continue
		out.append(AimAssist.body_centre(pawn.get("target_position"),
			pawn.get("campaign_actor") if mission else {}))
	return out

func _has_local_input_target() -> bool:
	# An open socket precedes the first snapshot. Sending the default camera aim
	# in that interval overwrites the authored spawn facing before we adopt it.
	if _adopt_local_spawn_snapshot or net_client.player_id == null or local_fp_pawn_id != str(net_client.player_id) \
		or not local_life.alive():
		return false
	var pawn: Node = players.get(local_fp_pawn_id)
	return is_instance_valid(pawn) and is_instance_valid(camera) and camera.fp_mode and camera.fp_target == pawn

func _carried_weapons() -> Array[String]:
	var carried: Array[String] = []
	if net_client != null and not net_client.equipment.is_empty():
		for weapon: Variant in net_client.equipment["weapons"]:
			carried.append(str(weapon).to_lower())
		return carried
	for weapon in EquipmentState.ARCADE:
		carried.append(weapon)
	return carried

func _current_weapon_wire() -> String:
	if net_client != null and not net_client.equipment.is_empty():
		return str(net_client.equipment["selected"]).to_lower()
	var name: String = _local_weapon_name().to_lower()
	if name in EquipmentState.WEAPONS:
		return name
	return "flechette"

func _next_weapon_swap(step: int) -> String:
	var current: String = str(pending_weapon_swap) if pending_weapon_swap != null else _current_weapon_wire()
	return EquipmentState.cycle_owned(_carried_weapons(), current, step)

func _slot_from_event(event: InputEvent) -> String:
	for slot in range(1, EquipmentState.SLOTS.size() + 1):
		if event.is_action_pressed("weapon_%d" % slot):
			var current: String = str(pending_weapon_swap) if pending_weapon_swap != null else _current_weapon_wire()
			return EquipmentState.slot_if_owned(_carried_weapons(), slot, current)
	return ""

func _choose_weapon(weapon: String) -> void:
	if weapon == "":
		return
	var current: String = str(pending_weapon_swap) if pending_weapon_swap != null else _current_weapon_wire()
	if weapon == current:
		return
	pending_weapon_swap = weapon

func _send_speak_taunt() -> void:
	if not net_client or not net_client.has_method("send_speak"):
		return
	var line = SPEAK_LINES[speak_line_index % SPEAK_LINES.size()]
	speak_line_index += 1
	net_client.send_speak(line)


func _apply_map_from_snapshot(snapshot: Dictionary) -> void:
	var map_id = int(snapshot.get("map_id", 1))
	if map_id < 1:
		map_id = 1
	# Always prefer Snapshot map_name for HUD / playlist face (Solo Broadcast
	# publishes "Central Parking" on map 1). Do not keep a stale Hangar Candy chip
	# when layout geometry is unchanged across snapshots.
	var map_name = str(snapshot.get("map_name", "")).strip_edges()
	if map_name != "" and hud and hud.has_method("set_map_name"):
		hud.set_map_name(map_name)
	if map_id == current_map_id and arena.get_node_or_null("Layout") != null:
		return
	current_map_id = map_id
	var packed = compliance_yard_scene if map_id == 2 else arena_duel_scene
	if packed == null:
		push_warning("game_manager: map packed scene null for map_id " + str(map_id))
		return
	var old_layout = arena.get_node_or_null("Layout")
	if old_layout:
		arena.remove_child(old_layout)
		old_layout.queue_free()
	var layout = packed.instantiate()
	if layout == null:
		push_warning("game_manager: map layout instantiate returned null for map_id " + str(map_id))
		return
	layout.name = "Layout"
	arena.add_child(layout)
	arena.move_child(layout, 0)
	if arena_cover != null and int(current_map_info.get("map_id", -1)) == map_id:
		arena_cover.apply_map_info(current_map_info)
	_apply_arena_sky(map_name)
	if map_name == "":
		map_name = str(snapshot.get("map_name", "Central Parking"))
	if hud and hud.has_method("set_map_name"):
		hud.set_map_name(map_name)

func _on_connected():
	if _queue_after_connect and not is_human_player:
		net_client.send_queue(true)
	_queue_after_connect = false
	_reset_prediction_for_connection("connected")
	if ack_probe.active:
		ack_probe.interrupted = true
		ack_probe.active = false
	net_client.track_text_bytes = false
	hud.set_status("Connected to server")

func _on_session_resumed() -> void:
	hud.set_status("Reconnected.")

func _on_disconnected():
	if ack_probe.active:
		ack_probe.interrupted = true
		ack_probe.active = false
	net_client.track_text_bytes = false
	hud.set_status("Disconnected")
	hud.reset_host_chrome()
	ended_podium_shown = false
	_clear_world()
	if local_match != null and not role_transition and not _leaving:
		_on_local_failure("LOCAL_SERVER_STOPPED")
	elif local_match == null and not role_transition and not _leaving and is_inside_tree() and not is_queued_for_deletion():
		show_loading_card(true)
		var card: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
		if card != null:
			card.show_error(tr("LOADING_DISCONNECTED"))

func _on_server_error(message: String) -> void:
	hud.set_status(message)
	var card: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	if card != null:
		_world_load_generation += 1
		_world_reveal_pending = false
		card.show_error(message)

func _clear_world() -> void:
	_event_mission_receipt = ""
	_frag_identity.clear()
	_joined_ui_team = ""
	if hud != null:
		hud.reset_event_context(true)
		if hud.has_method("hide_clutch"):
			hud.hide_clutch()
		if hud.has_method("set_followed_weapon"):
			hud.set_followed_weapon("", "")
		if hud.get("spectator_panel") != null:
			hud.spectator_panel.clear()
	if walker_view != null:
		walker_view.clear_map()
	_reset_local_fire()
	vehicle_prediction.reset_vehicle("disconnect")
	pending_seat = ""
	if arena_vehicles != null:
		arena_vehicles.reset()
	if vehicle_hud != null:
		vehicle_hud.apply({}, "", false)
	if arena_conquest != null:
		arena_conquest.clear()
	if conquest_hud != null:
		conquest_hud.apply({})
	_world_load_generation += 1
	_world_reveal_pending = false
	var loading: LoadingCard = get_node_or_null("LoadingCard") as LoadingCard
	if loading != null:
		loading.show_error(tr("LOADING_DISCONNECTED"))
	_close_departure_review()
	_close_campaign_results()
	if grenade_effects != null:
		grenade_effects.reset()
	if auditor_channels != null:
		auditor_channels.reset()
	if surveyor_marks != null:
		surveyor_marks.clear()
	local_prediction.reset("disconnect", true)
	if jammer_audio != null:
		jammer_audio.reset()
	if notary_audio != null:
		notary_audio.reset()
	if marksman_audio != null:
		marksman_audio.reset()
	podium_bests.clear()
	pending_again = false
	pending_vote = 0
	if hud != null and hud.has_method("show_podium"):
		hud.show_podium(null, "")
	NotaryAnimation.configure_map({})
	_adopt_local_spawn_snapshot = false
	if is_instance_valid(opening):
		opening.queue_free()
	opening = null
	if is_instance_valid(interlude):
		interlude.queue_free()
	interlude = null
	_opening_finished = false
	_opening_release = false
	_readiness_attempt_sent = 0
	_awaiting_map = true
	current_map_info.clear()
	if hud and hud.has_method("set_match_rules"):
		hud.set_match_rules({})
	if arena_flags != null:
		arena_flags.clear_flags()
	if arena_sabotage != null:
		arena_sabotage.clear_layout()
	sabotage_layout = {}
	_sabotage_team = ""
	_sabotage_watching_mates = false
	_leave_team_seat()
	_seat_team = ""
	_sabotage_clutch_key = ""
	_sabotage_resupply_round = -1
	if camera != null:
		camera.seat_locked = false
	if traveling_shots != null:
		traveling_shots.clear_shots()
	pending_jump = false
	pending_dodge = false
	pending_interact = false
	pending_throw = false
	throw_armed = false
	pending_place = false
	place_armed = false
	pending_reload = false
	reload_armed = false
	pending_remote_place = false
	remote_place_armed = false
	pending_remote_trigger = false
	remote_trigger_armed = false
	interact_held = false
	if mission_hud != null:
		mission_hud.apply({}, "")
		mission_hud.reset_notices()
	if m01_intake != null:
		m01_intake.clear_map()
	if m20_hold != null:
		m20_hold.apply({}, {})
	if m02_ward != null:
		m02_ward.clear_map()
	if m02_correction != null:
		m02_correction.clear_map()
	if m03_dressing != null:
		m03_dressing.clear_map()
	if m03_yard != null:
		m03_yard.clear_map()
	if m04_town != null:
		m04_town.clear_map()
	if m04_dressing != null:
		m04_dressing.clear_map()
	if m05_town != null:
		m05_town.clear_map()
	if m05_dressing != null:
		m05_dressing.clear_map()
	if m06_port != null:
		m06_port.clear_map()
	if m08_archive != null:
		m08_archive.clear_map()
	if m07_town != null:
		m07_town.clear_map()
	if m09_berth != null:
		m09_berth.clear_map()
	if m10_ship != null:
		m10_ship.clear_map()
	if m11_tender != null:
		m11_tender.clear_map()
	if m13_foundry != null:
		m13_foundry.clear_map()
	if m14_launch != null:
		m14_launch.clear_map()
	if m15_stadium != null:
		m15_stadium.clear_map()
	if m16_avenue != null:
		m16_avenue.clear_map()
	if m17_office != null:
		m17_office.clear_map()
	if m18_transit != null:
		m18_transit.clear_map()
	if m19_works != null:
		m19_works.clear_map()
	if m20_waterworks != null:
		m20_waterworks.clear_map()
	if still_here != null:
		still_here.clear_map()
		hud.set_walk_only(false)
	for card: CanvasLayer in [still_here_turn, still_here_page, still_here_coda, wipe_failure_page, wipe_failure_coda]:
		if is_instance_valid(card):
			card.queue_free()
	still_here_turn = null
	still_here_page = null
	still_here_coda = null
	wipe_failure_page = null
	wipe_failure_coda = null
	if m12_habitat != null:
		m12_habitat.clear_map()
	if latch_lines != null:
		latch_lines.clear()
	hud.set_campaign(false)
	pending_weapon_swap = null
	latest_snapshot.clear()
	hud.equipment_hud.apply({})
	_reset_reload_presentation()
	last_shot_tick = -1
	if shot_effects != null:
		shot_effects.clear()
	_clear_fp_state()
	_reset_local_life()
	# Drop presentation nodes so rejoin does not keep stale pawns/pads.
	for id in players.keys():
		if is_instance_valid(players[id]):
			players[id].queue_free()
	players.clear()
	for pid in pickups.keys():
		if is_instance_valid(pickups[pid]):
			pickups[pid].queue_free()
	pickups.clear()
	if jammer_dish_node != null and is_instance_valid(jammer_dish_node):
		jammer_dish_node.queue_free()
	jammer_dish_node = null
	if camera:
		camera.set_available_targets([])

func _on_aim_received(data: Dictionary) -> void:
	local_fire.observe_aim(data)
	_refresh_equipment_visibility()


func _on_loadout_received(data: Dictionary) -> void:
	local_fire.observe_equipment(data)
	hud.equipment_hud.apply(data)
	_present_reload_cues(data)
	_sync_pickups(latest_snapshot.get("pickups", []))
	_refresh_equipment_visibility()

func _refresh_equipment_visibility() -> void:
	var pawn: Node = players.get(net_client.player_id)
	var own_live_view: bool = is_human_player and is_instance_valid(pawn) and pawn.hp > 0 and hud.fp_juice_enabled
	hud.set_aim_state(net_client.aim if own_live_view else {})
	hud.equipment_hud.visible = is_human_player and not net_client.equipment.is_empty() \
		and is_instance_valid(pawn) and pawn.hp > 0 and hud.fp_juice_enabled and _vehicle_seat().is_empty()
	_refresh_reload_context()

func _on_snapshot_received(data):
	_receiving_snapshot = true
	local_prediction.apply_walker(data)
	if camera != null and not local_prediction.arena.is_empty():
		camera.assist_solids = local_prediction.arena["solids"]
	if walker_view != null:
		walker_view.apply(data)
	if grenade_effects != null:
		grenade_effects.apply(data, camera.global_position if camera != null else Vector3(NAN, NAN, NAN))
	if hud != null and hud.has_method("update_grenade_warning"):
		var gcam: Node3D = camera if is_instance_valid(camera) else (get_viewport().get_camera_3d() if get_viewport() != null else null)
		var g_in_tree: bool = is_instance_valid(gcam) and gcam.is_inside_tree()
		var g_active: bool = g_in_tree and hud.fp_juice_enabled
		hud.update_grenade_warning(
			data,
			gcam.global_position if g_in_tree else Vector3(NAN, NAN, NAN),
			gcam.global_basis if g_in_tree else Basis.IDENTITY,
			g_active,
		)
	if auditor_channels != null:
		auditor_channels.apply(data)
	if surveyor_marks != null:
		surveyor_marks.apply_snapshot(data)
	if m20_hold != null and data.get("tick") is float:
		m20_hold.set_tick(int(data["tick"]))
	if m20_waterworks != null:
		m20_waterworks.apply_snapshot(data)
	ack_probe.record_snapshot(data.get("tick"), Time.get_ticks_usec())
	view_clock.observe(data.get("tick"), Time.get_ticks_usec())
	var previous_seat: String = _vehicle_seat()
	latest_snapshot = data
	hud.spectator_panel.watching = not is_human_player and not _benchmark
	hud.spectator_panel.observe_snapshot(data)
	var pre_my_id: String = str(net_client.player_id) if net_client != null and net_client.player_id != null else ""
	var pre_pawn: Node = players.get(pre_my_id)
	var active_cam: Node3D = camera if is_instance_valid(camera) else (get_viewport().get_camera_3d() if get_viewport() != null else null)
	var active_cam_in_tree: bool = is_instance_valid(active_cam) and active_cam.is_inside_tree()
	var pre_fp: bool = is_human_player and not role_transition \
		and net_client.connection_state == WebSocketPeer.STATE_OPEN and local_fp_pawn_id == pre_my_id \
		and is_instance_valid(pre_pawn) and active_cam_in_tree and bool(active_cam.get("fp_mode"))
	var pre_cam_xform: Transform3D = active_cam.global_transform if active_cam_in_tree else Transform3D.IDENTITY
	var pre_alive: bool = local_hp_seen > 0
	var entered_vehicle: bool = previous_seat.is_empty() and not _vehicle_seat().is_empty()
	_apply_map_from_snapshot(data)
	vehicle_prediction.accept_vehicles(data, str(net_client.player_id) if is_human_player and net_client.player_id != null else "")
	if arena_vehicles != null:
		arena_vehicles.apply(data, str(net_client.player_id) if is_human_player and net_client.player_id != null else "", Time.get_ticks_usec())
	if arena_conquest != null:
		arena_conquest.apply(data)
	if m17_office != null and m17_office.active():
		m17_office.apply_snapshot(data)
	if m18_transit != null and m18_transit.active():
		m18_transit.apply_snapshot(data)
	if m19_works != null and m19_works.active():
		m19_works.local_id = str(net_client.player_id) if is_human_player and net_client.player_id != null else ""
		m19_works.apply_snapshot(data)
	if latch_lines != null:
		latch_lines.apply_snapshot(data)
	if conquest_hud != null:
		conquest_hud.apply(data)
		hud.observe_conquest(data)
	_update_prediction_contacts(data)
	var tick = data.get("tick", 0)
	var player_list = data.get("players", [])
	var companion_phase: String = ""
	var companion_started: int = -1
	for player_data: Dictionary in player_list:
		if ActorState.is_companion(player_data):
			companion_phase = str(player_data["campaign"]["phase"])
			companion_started = int(player_data["campaign"]["phase_started"])
			break
	if companion_phase.is_empty() and net_client.mission.get("state", {}).get("phase") == "departed":
		companion_phase = "departed"
	if m02_ward != null:
		m02_ward.set_companion_phase(companion_phase, companion_started, int(data.get("tick", 0)))
	var participant_list: Array[Dictionary] = ActorState.participants(player_list)
	_frag_identity.observe(participant_list)
	var round_state = data.get("round_state", "")
	var round_time_left = data.get("round_time_left")
	var frag_limit = data.get("frag_limit", 0)
	var mode_name = str(data.get("mode_name", "Scrap League"))
	var playlist = str(data.get("playlist", "Central Parking"))
	var pressure = data.get("pressure", null)
	var host_line = str(data.get("host_line", ""))
	
	hud.set_league_identity(mode_name, playlist)
	if pressure == null:
		hud.set_pressure("")
	else:
		hud.set_pressure(str(pressure))
	# Sticky Host chrome always. Flash once on Warmup / Active / Ended join so
	# pre-round Scrap League drama is readable (RoundStart still fights).
	var roster = _warmup_roster_callsigns(participant_list)
	if host_line != "":
		var flash = round_state == "Warmup" or round_state == "Active" or round_state == "Ended"
		var did_flash = hud.set_host_line(host_line, false)
		if flash and not hud.host_line_seen:
			hud.host_line_seen = true
			if round_state == "Warmup" and hud.has_method("show_warmup_bumper"):
				hud.show_warmup_bumper(host_line, int(round_time_left) if round_time_left != null else 0, roster)
			else:
				hud.show_host_join(host_line)
			did_flash = true
		elif round_state == "Warmup" and hud.has_method("refresh_warmup_tv"):
			# Live giant countdown + roster chips while Warmup TV is up.
			hud.refresh_warmup_tv(host_line, int(round_time_left) if round_time_left != null else 0, roster)
		if did_flash:
			if round_start_sound and round_start_sound.stream:
				round_start_sound.play()
	elif round_state == "Warmup" and hud.has_method("refresh_warmup_tv"):
		hud.refresh_warmup_tv("", int(round_time_left) if round_time_left != null else 0, roster)
	var ep_id = str(data.get("episode_id", "")) if data.get("episode_id", null) != null else ""
	var ep_title = str(data.get("episode_title", "")) if data.get("episode_title", null) != null else ""
	var ep_obj = str(data.get("episode_objective", "")) if data.get("episode_objective", null) != null else ""
	var ep_prog = str(data.get("episode_progress", "")) if data.get("episode_progress", null) != null else ""
	var ep_phase = str(data.get("episode_phase", "")) if data.get("episode_phase", null) != null else ""
	if hud.has_method("set_episode_chrome"):
		hud.set_episode_chrome(ep_id, ep_title, ep_obj, ep_prog, ep_phase)
	hud.set_tick(tick)
	hud.set_player_count(participant_list.size())
	var level_clock: Variant = data.get("sudden_death")
	hud.set_round_info(round_state, round_time_left, frag_limit, level_clock is bool and level_clock)
	hud.sync_scores_from_players(participant_list)
	_refresh_ui_context(participant_list)
	hud.set_score_subject(str(net_client.player_id) if is_human_player and net_client.player_id != null else _followed_player_id())
	if hud.has_method("set_team_scores"):
		hud.set_team_scores(data.get("conquest", {}).get("tickets") if data.get("conquest") is Dictionary else data.get("team_scores"))
	if hud.has_method("set_ctf_state"):
		var ctf_viewer_id: String = str(net_client.player_id) if is_human_player and net_client.player_id != null else _followed_player_id()
		hud.set_ctf_state(data.get("flags"), data.get("capture_scores"), data.get("capture_limit", 0), player_list, ctf_viewer_id)
	if is_human_player and net_client.player_id != null and hud.has_method("set_own_lives"):
		for player_data in player_list:
			if str(player_data.get("id", "")) == str(net_client.player_id):
				var lives: Variant = player_data.get("lives")
				hud.set_own_lives(int(lives) if lives is float or lives is int else -1)
	hud.set_campaign(_mission_map())
	if hud.has_method("observe_board_story"):
		hud.observe_board_story(data.get("podium"), str(net_client.player_id) if is_human_player and net_client.player_id != null else "")
	if hud.has_method("show_podium"):
		hud.show_podium(data.get("podium"), str(net_client.player_id) if is_human_player and net_client.player_id != null else "", data.get("duel_queue", []), net_client.queue_place, _duel_room(), podium_bests if is_human_player else ([] as Array[Dictionary]))
	_maybe_rehydrate_ended_mvp(data, round_state)
	_maybe_assign_ghost_rival(participant_list)
	
	var current_ids = {}
	
	for player_data in player_list:
		var id = player_data.id
		# A fighter this reader cannot perceive has no body here (gameplay
		# 66); one it only hears has feet and no body. Its row still feeds
		# the board above.
		var sense: String = ActorState.sense(player_data)
		if sense == "hidden":
			continue
		current_ids[id] = true
		if players.has(id) and is_instance_valid(players[id]) and bool(players[id].get("heard")) != (sense == "heard"):
			# A sound is not a body: the body that comes into sight starts
			# fresh where it stands rather than sliding from where it sounded.
			players[id].queue_free()
			players.erase(id)

		if not players.has(id):
			if player_scene == null or not is_instance_valid(arena):
				continue
			var pawn = player_scene.instantiate()
			if pawn == null:
				push_warning("game_manager: player instantiate returned null for " + str(id))
				continue
			arena.add_child(pawn)
			pawn.position = Vector3(player_data.x, player_data.y, player_data.z)
			pawn.rotation.y = ServerYaw.pawn_rotation_y(float(player_data.yaw))
			pawn.set_player_data(id, player_data.name)
			pawn.set("heard", sense == "heard")
			# One render time for every fighter: the one Actions report.
			var timeline: Variant = pawn.get("remote_presentation")
			if timeline is RemotePresentation:
				(timeline as RemotePresentation).clock = view_clock
			players[id] = pawn
		
		if players.has(id):
			players[id].update_state(player_data, int(tick))
			players[id].vehicle_seated = not VehicleState.occupied(data, str(id)).is_empty()
			if mission_hud != null and is_human_player and net_client.player_id != null and str(id) == str(net_client.player_id):
				mission_hud.feet = Vector3(float(player_data.x), float(player_data.y), float(player_data.z))
				var facing: Variant = player_data.get("yaw")
				if facing is float or facing is int:
					mission_hud.yaw = float(facing)
					mission_hud.yaw_known = true
				else:
					mission_hud.yaw_known = false
			if players[id].is_campaign_companion:
				# Every real companion snapshot owns the visible body, including
				# the stationary release phase and its authoritative shot stop.
				players[id].visible = true
	
	for id in players.keys():
		if not current_ids.has(id):
			if is_instance_valid(players[id]):
				players[id].queue_free()
			players.erase(id)
	
	var targets = []
	for pawn in players.values():
		if is_instance_valid(pawn) and not pawn.is_campaign_enemy and not pawn.is_campaign_companion and not bool(pawn.get("heard")):
			targets.append(pawn)
	if camera:
		camera.set_available_targets(_watch_targets(targets, player_list, str(data.get("round_state", ""))))
		if not is_human_player and not _benchmark and not _mission_map() and data.get("round_state") == "Active":
			camera.director_check_view(float(current_map_info.get("half_extent", 0.0)), Time.get_ticks_msec())
		if is_instance_valid(_seat_pick):
			var picked: int = camera.available_targets.find(_seat_pick)
			if picked >= 0:
				camera.follow_target_index = picked
		_seat_pick = null
		_present_seat_hud()
		
		var followed = camera.get_followed_target()
		for pawn in players.values():
			if is_instance_valid(pawn):
				pawn.set_highlighted(pawn == followed)
				# The benchmark draws fighters at their true size, as in play.
				pawn.broadcast_scale_enabled = not is_human_player and not camera.is_observing_first_person() and not _benchmark
	
	_update_followed_weapon()
	_sync_pickups(data.get("pickups", []))
	var flag_rows: Variant = data.get("flags")
	if arena_flags != null:
		# Hide this view's own grip before the marker is seated.
		arena_flags.set_first_person_carrier(_first_person_carrier_id())
		var carriers: Dictionary = {}
		if flag_rows is Array:
			for flag_row: Variant in flag_rows:
				if flag_row is Dictionary and str(flag_row.get("status", "")) == "carried" and players.has(str(flag_row.get("carrier", ""))):
					var carrier_pawn: Node = players[str(flag_row.get("carrier", ""))]
					if is_instance_valid(carrier_pawn):
						carriers[str(flag_row.get("carrier", ""))] = carrier_pawn
		arena_flags.apply(flag_rows, carriers)
	_apply_sabotage(data)
	if traveling_shots != null:
		traveling_shots.apply(data.get("projectiles"))
	_sync_jammer_dish(data.get("jammer_dish", null))
	if is_human_player:
		_refresh_fp_target()
		_update_local_fp_hud(data.get("players", []))
		_apply_local_prediction(Time.get_ticks_usec())
	if hud and hud.has_method("set_fp_carried_flag"):
		hud.set_fp_carried_flag(_carried_flag_team(_first_person_carrier_id(), flag_rows))
	_present_rocket_launches()
	_process_shot_results(data.get("shot_results", []), int(data.get("tick", -1)), pre_fp, pre_cam_xform, pre_alive)
	_duck_music_for_combat(data)
	if entered_vehicle:
		# The entry snapshot can still carry a resolved handheld shot. Consume
		# that receipt first, then drop reservations without cutting mount audio.
		local_fire.reset()
	_receiving_snapshot = false
	if _reset_fire_after_snapshot:
		_reset_fire_after_snapshot = false
		_reset_local_fire()
	_present_jammer_launches(data)
	if notary_audio != null:
		var listener: Camera3D = get_viewport().get_camera_3d()
		notary_audio.apply(data, listener.global_position if listener != null else Vector3.INF)
	if marksman_audio != null:
		var marksman_listener: Camera3D = get_viewport().get_camera_3d()
		marksman_audio.apply(data, marksman_listener.global_position if marksman_listener != null else Vector3.INF)
	hud.equipment_hud.tick = int(data.get("tick", 0))
	_refresh_equipment_visibility()
	_update_nameplates()
	_queue_world_reveal(data)


func _update_prediction_contacts(snapshot: Dictionary) -> void:
	if is_human_player and net_client != null and net_client.player_id != null:
		if not _vehicle_seat().is_empty():
			local_prediction.reset("vehicle", true)
			return
		local_prediction.accept_snapshot(snapshot, str(net_client.player_id), net_client.mission.get("state", {}), Time.get_ticks_usec())

func _vehicle_seat() -> String:
	if not is_human_player or net_client == null or net_client.player_id == null:
		return ""
	return str(VehicleState.occupied(latest_snapshot, str(net_client.player_id)).get("seat", ""))

func _vehicle_kind() -> String:
	if not is_human_player or net_client == null or net_client.player_id == null:
		return ""
	return str(VehicleState.occupied(latest_snapshot, str(net_client.player_id)).get("vehicle", {}).get("kind", ""))

func _update_vehicle_view() -> void:
	if vehicle_hud != null:
		vehicle_hud.apply(latest_snapshot, str(net_client.player_id) if net_client.player_id != null else "", is_human_player and not controls_blocked())
	if hud == null:
		return
	var seat: String = _vehicle_seat()
	if not is_human_player:
		seat = str(VehicleState.occupied(latest_snapshot, _followed_player_id()).get("seat", "")) if camera != null and camera.is_observing_first_person() else ""
	if hud.has_method("set_vehicle_seat"):
		hud.set_vehicle_seat(seat)
	if not seat.is_empty() and hud.get("equipment_hud") != null:
		hud.equipment_hud.visible = false


func _present_jammer_launches(snapshot: Dictionary) -> void:
	if jammer_audio == null:
		return
	var listener: Camera3D = get_viewport().get_camera_3d()
	jammer_audio.apply(snapshot, listener.global_position if listener != null else Vector3.INF)

func _update_nameplates() -> void:
	if camera == null:
		return
	var viewport: Viewport = get_viewport()
	if viewport == null:
		return
	var viewer_team: String = ""
	if is_human_player:
		var local_pawn: Node = players.get(local_fp_pawn_id)
		if is_instance_valid(local_pawn):
			viewer_team = MatchRules.valid_team(local_pawn.get("team"))
	for id: Variant in players:
		var marked: Node = players[id]
		if not is_instance_valid(marked) or not marked.has_method("set_team_relation"):
			continue
		var relation: String = ""
		if viewer_team != "" and str(id) != local_fp_pawn_id and int(marked.get("hp")) > 0:
			relation = MatchRules.team_relation(viewer_team, str(marked.get("team")))
		marked.set_team_relation(relation)
	# A benchmark orbit is not a broadcast: callsigns and health would be text
	# over the measured scene that only some presets happen to draw.
	var watching: bool = not is_human_player and not camera.is_observing_first_person() and not _benchmark
	var marking: bool = viewer_team != ""
	var view: Camera3D = viewport.get_camera_3d()
	if (not watching and not marking) or view == null:
		for pawn: Node in players.values():
			if is_instance_valid(pawn):
				pawn.set_nameplate_enabled(false)
		return
	var carrier_ids: Array[String] = []
	var flags: Variant = latest_snapshot.get("flags")
	if flags is Array:
		for flag: Variant in flags:
			if flag is Dictionary and flag.get("status") == "carried" and flag.get("carrier") is String:
				carrier_ids.append(str(flag["carrier"]))
	var followed: Node = camera.get_followed_target()
	var viewport_rect: Rect2 = viewport.get_visible_rect()
	var entries: Array[Dictionary] = []
	for id: Variant in players:
		var pawn: Node3D = players[id]
		if not is_instance_valid(pawn):
			continue
		var label: Label3D = pawn.get_node_or_null("Label3D") as Label3D
		# A campaign machine or Union body is named by the server's authored
		# id, an implementation detail that never reaches a player's screen.
		if label == null or bool(pawn.get("is_campaign_enemy")) or view.is_position_behind(label.global_position):
			pawn.set_nameplate_enabled(false)
			continue
		# A fighter the map's solids hide carries no plate.
		if NameplateLayoutScript.hidden_by(view.global_position, label.global_position, camera.assist_solids):
			pawn.set_nameplate_enabled(false)
			continue
		var area: Rect2 = NameplateLayoutScript.project_label(view, label)
		if area.position.x < viewport_rect.position.x or area.position.y < viewport_rect.position.y \
			or area.end.x > viewport_rect.end.x or area.end.y > viewport_rect.end.y:
			pawn.set_nameplate_enabled(false)
			continue
		var relation: String = str(pawn.get("team_relation")) if marking and not watching else ""
		if marking and not watching and relation == "":
			pawn.set_nameplate_enabled(false)
			continue
		var priority: int = 2
		if relation == "mate" or (relation == "" and carrier_ids.has(str(id))):
			priority = 0
		elif relation == "foe" or pawn == followed:
			priority = 1
		entries.append({"id": str(id), "rect": area, "priority": priority,
			"distance": view.global_position.distance_to(label.global_position)})
	var reserved: Array[Rect2] = arena_flags.blocker_rects(view) if arena_flags != null else []
	# HUD panels own their pixels: a nameplate that would draw under the
	# FOLLOWING plate, the feed or a card hides instead.
	if hud != null and hud.regions != null:
		reserved.append_array(hud.regions.world_label_blockers())
	var visible_ids: Array[String] = NameplateLayoutScript.choose(entries, reserved)
	for id: Variant in players:
		var pawn: Node = players[id]
		if is_instance_valid(pawn):
			pawn.set_nameplate_enabled(visible_ids.has(str(id)))

## The booth's facts reach a watcher only: the panel and the director.
func _on_spectator_facts(facts: Dictionary) -> void:
	hud.spectator_panel.observe_facts(facts)
	if camera != null and not is_human_player:
		camera.director_observe_facts(facts, latest_snapshot.get("pickups", []))

func _on_event_received(data):
	var event_type = data.get("event", "")
	if event_type == "weapon_handling":
		_on_weapon_handling(data)
	elif event_type == "sabotage":
		_on_sabotage_event(data)
	elif event_type == "flag":
		hud.show_flag_event(data)
	elif event_type == "frag":
		_frag_identity.observe_event(data)
		_refresh_ui_context(ActorState.participants(latest_snapshot.get("players", [])))
		var killer_name: String = FragFeed._name(data.get("killer"))
		var victim_name: String = FragFeed._name(data.get("victim"))
		var killer_id: String = _frag_identity.resolve(data, "killer_id", killer_name)
		var victim_id: String = _frag_identity.resolve(data, "victim_id", victim_name)
		# Lives stay on the snapshot. That snapshot is sent before this frag
		# and already counts the death, so spending one here shows a life too few.
		hud.show_frag_event(data, killer_id, victim_id)
		if not killer_id.is_empty() and players.has(killer_id) and is_instance_valid(players[killer_id]):
			players[killer_id].show_winner_glow()
		
		if frag_sound and frag_sound.stream:
			frag_sound.play()
		
		if is_human_player and _is_local_victim(victim_id):
			_on_local_frag(victim_id, killer_id, killer_name, data.get("weapon"))
		elif not is_human_player and killer_id != "" and camera:
			camera.director_observe_frag(data, killer_id)
			camera.lock_on_frag(killer_id, 2.0)
	elif event_type == "round_start":
		ended_podium_shown = false
		podium_bests.clear()
		var mode_name = str(data.get("mode_name", "Scrap League"))
		var playlist = str(data.get("playlist", "Central Parking"))
		hud.set_league_identity(mode_name, playlist)
		var shown_round: int = int(data.get("round_number", 0))
		var sabotage_round: Variant = latest_snapshot.get("sabotage")
		if hud.sabotage() and sabotage_round is Dictionary:
			# The match's own round, not the server's count of rounds since boot.
			shown_round = int(sabotage_round.get("round", shown_round))
		hud.show_round_start(shown_round, str(data.get("host_line", "")))
		if _sabotage_swap_notice != "":
			# The swap arrives just before its round opens; it outranks the
			# round number on the card.
			hud.show_sabotage_notice(_sabotage_swap_notice, 3.0)
			_sabotage_swap_notice = ""
		if round_start_sound and round_start_sound.stream:
			round_start_sound.play()
	elif event_type == "compliance_ping":
		hud.set_pressure("compliance")
		var duration_ticks = int(data.get("duration_ticks", 120))
		var duration_sec = float(duration_ticks) / 20.0
		hud.show_compliance_ping(str(data.get("message", "")), duration_sec)
	elif event_type == CampaignBarks.ENEMY_EVENT or event_type == CampaignBarks.COMPANION_EVENT:
		_on_bark(data)
	elif event_type == "crawler_scrabble":
		var crawler_position: Vector3 = _crawler_position(data.get("position"))
		if crawler_position.is_finite() and _crawler_listener_near(crawler_position) \
				and _accept_crawler_scrabble(crawler_position, Time.get_ticks_msec()):
			hud.show_crawler_scrabble_caption()
			_play_crawler_scrabble(crawler_position)
	elif event_type == "boss_spawn":
		hud.set_pressure("compliance_drone")
		hud.show_boss_spawn(str(data.get("message", "")), str(data.get("name", "COMPLIANCE-DRONE")))
	elif event_type == "episode_start":
		var title = str(data.get("title", "Solo Broadcast: Calibration"))
		var objective = str(data.get("objective", ""))
		var map_name = str(data.get("map_name", "Central Parking"))
		if hud.has_method("set_map_name"):
			hud.set_map_name(map_name)
		if hud.has_method("set_episode_chrome"):
			hud.set_episode_chrome(str(data.get("id", "ep0")), title, objective, "", "nods")
		if hud.has_method("show_episode_title_card"):
			hud.show_episode_title_card(title, objective)
		hud.set_host_line(str(data.get("host_line", "")), true)
		if round_start_sound and round_start_sound.stream:
			round_start_sound.play()
	elif event_type == "episode_complete":
		if hud.has_method("show_episode_complete"):
			hud.show_episode_complete(str(data.get("host_line", "")), str(data.get("unlock_teaser", "")))
		if round_end_sound and round_end_sound.stream:
			round_end_sound.play()
	elif event_type == "episode_fail":
		if hud.has_method("show_episode_fail"):
			hud.show_episode_fail(str(data.get("host_line", "")))
	elif event_type == "boss_down":
		hud.set_pressure("")
		var killer_raw = data.get("killer", null)
		var killer_name = "" if killer_raw == null else str(killer_raw)
		hud.show_boss_down(str(data.get("message", "")), killer_name)
	elif event_type == "hit":
		# Victim damage cue only (red, or bone with Blood off). Shooter hit markers come from Snapshot shot_results.
		var target_id = str(data.get("target_id", ""))
		var my_id = str(net_client.player_id) if net_client.player_id != null else ""
		var dmg: Variant = data.get("damage")
		var valid_dmg: bool = (dmg is int or dmg is float) and int(dmg) > 0
		var hit_tick: int = int(data.get("tick", -1))
		if is_human_player and my_id != "" and target_id == my_id and valid_dmg:
			local_life.record_hit(data.get("shooter_id"), data.get("shooter"), dmg, data.get("target_hp_after"))
			if hit_tick < 0 or hit_tick != _last_damage_flash_tick:
				_last_damage_flash_tick = hit_tick
				if hud and hud.has_method("show_damage_flash"):
					hud.show_damage_flash()
				if camera:
					camera.camera_punch()
	elif event_type == "respawn":
		var who = str(data.get("player", ""))
		var my_name = str(net_client.player_name) if net_client else ""
		var my_id: String = str(net_client.player_id) if net_client and net_client.player_id != null else ""
		if players.has(my_id) and is_instance_valid(players[my_id]):
			my_name = players[my_id].player_name
		if is_human_player and who != "" and who == my_name:
			if hud and hud.has_method("show_spawn_flash"):
				hud.show_spawn_flash()
			fp_spawn_flashed = true
			_governor_safe_point()
	elif event_type == "pickup":
		# The venue reacts to its power item for everyone watching, whoever
		# took it (Central Parking's light bar flares once on the Plate).
		if str(data.get("pickup_id", "")) == LarakLot.PLATE_ID:
			for lot: Node in get_tree().get_nodes_in_group(LarakLot.GROUP):
				(lot as LarakLot).plate_claimed()
		if not _shows_participant_notice(str(data.get("player_id", ""))):
			return
		var who = str(data.get("player", "?"))
		var kind = str(data.get("kind", "weapon"))
		var weapon = str(data.get("weapon", ""))
		var amount = int(data.get("amount", 0))
		hud.show_pickup_toast(who, weapon, kind, amount)
		_play_pickup_cue(kind, str(data.get("pickup_id", "")))
		if data.get("secret") == true:
			hud.show_secret_found()
	elif event_type == "host_reaction":
		# Multikills and sprees arrive here too: the caption, then the
		# name-free voice when a recording fills that slot.
		if hud.has_method("show_host_reaction"):
			hud.show_host_reaction(data)
		if host_voice != null and settings != null:
			host_voice.speak(data, settings.announcer())
	elif event_type == "speak":
		var speaker = str(data.get("player", "?"))
		var line = str(data.get("text", ""))
		var to_id: Variant = data.get("to_id")
		var viewers: Array[String] = [_followed_player_id()]
		if is_human_player and net_client.player_id != null:
			viewers.append(str(net_client.player_id))
		var side: String = MatchRules.valid_team(data.get("team"))
		hud.show_speak(speaker, line, to_id if to_id is String else "", viewers, side, _viewer_side())
	elif event_type == "checkpoint":
		if mission_hud != null:
			mission_hud.has_checkpoint = true
		if hud:
			hud.show_checkpoint(data.get("resumed") == true)
		_governor_safe_point()
	elif event_type == "venue_notice":
		var notice := str(data.get("text", ""))
		if hud and not notice.is_empty():
			hud.show_venue_notice(notice)
	elif event_type == "round_end":
		ended_podium_shown = true
		_governor_safe_point()
		# A level Duel names nobody: mvp and its frags arrive null.
		var raw_mvp: Variant = data.get("mvp", data.get("winner"))
		var mvp_name: String = str(raw_mvp) if raw_mvp is String else ""
		var raw_frags: Variant = data.get("mvp_frags", data.get("winner_score"))
		var mvp_frags: int = int(raw_frags) if raw_frags is int or raw_frags is float else 0
		var host_line = str(data.get("host_line", ""))
		var podium = data.get("final_scores", [])
		if hud and hud.sabotage():
			hud.show_sabotage_result(SabotageState.result_text(data, _sabotage_viewer_team()), host_line)
			hud.show_host_join(host_line, false)
		elif hud and hud.has_method("show_round_end"):
			hud.show_round_end(mvp_name, str(data.get("reason", "")), mvp_frags, host_line, podium, data.get("winning_team"), data.get("capture_scores"))
			hud.note_round_winner(data.get("winning_team"))
		if round_end_sound and round_end_sound.stream:
			round_end_sound.play()

func _shows_participant_notice(subject_id: String) -> bool:
	if subject_id.is_empty():
		return false
	var watched_id: String = str(net_client.player_id) if is_human_player else _followed_player_id()
	return subject_id == watched_id



func _maybe_rehydrate_ended_mvp(data, round_state) -> void:
	# Mid-join during Ended: structured Snapshot mvp/mvp_frags/host_line sell podium.
	# A Sabotage round is between rounds for five seconds; its card needs the
	# round_end event, and the Host line already says who won.
	if round_state != "Ended" or ended_podium_shown or hud.sabotage():
		return
	var mvp_raw = data.get("mvp", null)
	var frags_raw = data.get("mvp_frags", null)
	var host_line = str(data.get("host_line", ""))
	# Need at least one structured Ended field (or sticky Host bumper).
	if mvp_raw == null and frags_raw == null and host_line == "":
		return
	var mvp_name = str(mvp_raw) if mvp_raw != null else ""
	var mvp_frags = int(frags_raw) if frags_raw != null else 0
	# Light podium from live player scores when final_scores absent on Snapshot.
	var podium = []
	var player_list = data.get("players", [])
	if typeof(player_list) == TYPE_ARRAY:
		var rows = []
		for p in player_list:
			rows.append({"name": str(p.get("name", "?")), "score": int(p.get("score", 0))})
		rows.sort_custom(func(a, b): return a.score > b.score)
		podium = rows
	ended_podium_shown = true
	if hud and hud.has_method("show_round_end"):
		var captures: Variant = data.get("capture_scores")
		var winner_side: Variant = null
		if captures is Dictionary:
			var union_count: int = int(captures.get("union", 0))
			var coalition_count: int = int(captures.get("coalition", 0))
			if union_count != coalition_count:
				winner_side = "union" if union_count > coalition_count else "coalition"
		hud.show_round_end(mvp_name, "MID-JOIN // ROUND ENDED", mvp_frags, host_line, podium, winner_side, captures)

## A pad's own positional cue is for everyone except the fighter standing on
## it: that one already hears the pickup in their own ears.
func _pad_cue_audible(pad_position: Vector3) -> bool:
	if camera == null or not is_instance_valid(camera):
		return true
	var ear: Vector3 = camera.global_position
	return Vector2(ear.x - pad_position.x, ear.z - pad_position.z).length() > 4.0

func _sync_pickups(pickup_list):
	var seen = {}
	for pad in pickup_list:
		var pid = str(pad.get("id", ""))
		if pid == "":
			continue
		seen[pid] = true
		var kind = str(pad.get("kind", "weapon"))
		var weapon = str(pad.get("weapon", ""))
		var amount = int(pad.get("amount", 0))
		var pos = Vector3(float(pad.get("x", 0.0)), float(pad.get("y", 0.4)), float(pad.get("z", 0.0)))
		var is_up = bool(pad.get("available", true))
		if pad.get("claim") == "personal" and pid in net_client.equipment.get("personal_claims", []):
			is_up = false
		if not pickups.has(pid):
			if pickup_scene == null or not is_instance_valid(arena):
				continue
			var node = pickup_scene.instantiate()
			if node == null:
				push_warning("game_manager: pickup instantiate returned null for " + pid)
				continue
			arena.add_child(node)
			node.setup(pid, weapon, pos, kind, amount, str(pad.get("pool", "")), pad.get("dropped", false) == true)
			node.set_reduced_motion(bool(settings.get_value("accessibility", "reduced_motion")))
			pickups[pid] = node
		if pickups.has(pid):
			pickups[pid].position = pos
			var dirty = false
			if pickups[pid].weapon_name != weapon:
				pickups[pid].weapon_name = weapon
				dirty = true
			if pickups[pid].pickup_kind != kind:
				pickups[pid].pickup_kind = kind
				dirty = true
			if pickups[pid].amount != amount:
				pickups[pid].amount = amount
				dirty = true
			if dirty:
				pickups[pid]._apply_look()
			pickups[pid].note_server_available(bool(pad.get("available", true)), _pad_cue_audible(pos))
			pickups[pid].set_available(is_up)
	for pid in pickups.keys():
		if not seen.has(pid):
			if is_instance_valid(pickups[pid]):
				pickups[pid].queue_free()
			pickups.erase(pid)


func _sync_jammer_dish(dish):
	# Solo Broadcast jammer dish: chunky in-world silhouette while phase is jammer (and after seize).
	# tip_capture latches tip_force_jammer_dish so live hangar stills keep the ember bowl
	# through NODS-phase nulls AND post-seize Snapshots (green JAMMER OK would kill orange).
	if tip_force_jammer_dish:
		dish = {
			"live": true,
			"seized": false,
			"x": 0.0,
			"y": 0.35,
			"z": 0.0,
		}
	if dish == null:
		if jammer_dish_node != null and is_instance_valid(jammer_dish_node):
			jammer_dish_node.visible = false
		return
	if jammer_dish_node == null or not is_instance_valid(jammer_dish_node):
		jammer_dish_node = JammerDishBuilderScript.build()
		if arena != null and is_instance_valid(arena):
			arena.add_child(jammer_dish_node)
		else:
			add_child(jammer_dish_node)
	var live = bool(dish.get("live", false)) if typeof(dish) == TYPE_DICTIONARY else false
	var seized = bool(dish.get("seized", false)) if typeof(dish) == TYPE_DICTIONARY else false
	var x = float(dish.get("x", 0.0)) if typeof(dish) == TYPE_DICTIONARY else 0.0
	var y = float(dish.get("y", 0.35)) if typeof(dish) == TYPE_DICTIONARY else 0.35
	var z = float(dish.get("z", 0.0)) if typeof(dish) == TYPE_DICTIONARY else 0.0
	jammer_dish_node.position = Vector3(x, y, z)
	jammer_dish_node.visible = true
	JammerDishBuilderScript.apply_tint(jammer_dish_node, live, seized)


func _update_followed_weapon():
	if not camera or not hud:
		return
	
	if is_human_player:
		# FP path owns weapon chrome via _update_local_fp_hud.
		return
	
	if not camera.follow_mode or len(camera.available_targets) == 0:
		hud.set_score_subject("")
		hud.set_followed_weapon("", "")
		hud.set_fp_juice(false)
		return
	
	var target_index = camera.follow_target_index % len(camera.available_targets)
	var target = camera.available_targets[target_index]
	
	if not is_instance_valid(target):
		hud.set_score_subject("")
		hud.set_followed_weapon("", "")
		hud.set_fp_juice(false)
		return
	
	var weapon_name = ""
	var player_name = ""
	var behavior = ""
	var team: String = ""
	if players.has(target.player_id):
		var pawn = players[target.player_id]
		if pawn.has_method("get_weapon_name"):
			weapon_name = pawn.get_weapon_name()
		player_name = pawn.player_name
		if "behavior" in pawn:
			behavior = pawn.behavior
		team = pawn.team
	
	hud.set_fp_juice(camera.is_observing_first_person())
	hud.set_score_subject(str(target.player_id))
	if camera.is_observing_first_person():
		hud.set_vitals(int(target.hp), int(target.armor))
	hud.set_fp_weapon(weapon_name)
	hud.set_followed_weapon(weapon_name, player_name, behavior, team)

func _pick_ghost_rival_from_alive():
	var names = []
	for pawn in players.values():
		if is_instance_valid(pawn) and not pawn.is_campaign_enemy and not pawn.is_campaign_companion \
			and pawn.player_name != "" and pawn.player_name != "Human Player":
			names.append(pawn.player_name)
	if names.is_empty():
		hud.set_ghost_rival("")
		return
	names.shuffle()
	hud.set_ghost_rival(names[0])

func _warmup_roster_callsigns(player_list: Array) -> Array:
	# Warmup TV chips: callsign + stance so spectators never need Tab.
	var names = []
	for p in player_list:
		var n = str(p.get("name", ""))
		if n == "" or n == "Spectator":
			continue
		var beh = ""
		var raw = p.get("behavior", null)
		if raw != null:
			beh = str(raw)
		names.append(StanceChipScript.roster_entry(n, beh))
	return names

func _maybe_assign_ghost_rival(player_list: Array):
	if is_human_player:
		return
	# Spectators: keep a live rival chip so the fight has a face.
	if hud.ghost_rival != "":
		for p in player_list:
			if str(p.get("name", "")) == hud.ghost_rival:
				return
	var names = []
	for p in player_list:
		var n = str(p.get("name", ""))
		if n != "" and n != "Spectator" and n != "Human Player":
			names.append(n)
	if names.is_empty():
		hud.set_ghost_rival("")
		return
	names.shuffle()
	hud.set_ghost_rival(names[0])

func _set_human_fp(enabled: bool) -> void:
	if not enabled:
		_clear_fp_state()
		return
	_refresh_fp_target()

func _clear_fp_state(preserve_incoming: bool = false) -> void:
	_reset_local_fire()
	vehicle_prediction.reset_vehicle("role")
	pending_seat = ""
	_last_damage_flash_tick = -1
	if incoming_feedback != null:
		incoming_feedback.reset(preserve_incoming)
	local_prediction.reset("role", true)
	_adopt_local_spawn_snapshot = false
	_clear_predicted_pawn()
	if local_fp_pawn_id != "" and players.has(local_fp_pawn_id):
		var old = players[local_fp_pawn_id]
		if is_instance_valid(old) and old.has_method("set_local_fp"):
			old.set_local_fp(false)
	local_fp_pawn_id = ""
	local_hp_seen = -1
	fp_spawn_flashed = false
	if camera and camera.has_method("set_fp_mode"):
		camera.set_fp_mode(false)
	if hud and hud.has_method("set_fp_juice"):
		hud.set_fp_juice(false)
	if hud and hud.has_method("set_fp_carried_flag"):
		hud.set_fp_carried_flag("")
	if arena_flags != null:
		arena_flags.set_first_person_carrier("")

func _refresh_fp_target() -> void:
	if not is_human_player:
		return
	var pid = str(net_client.player_id) if net_client.player_id != null else ""
	if pid == "" or not players.has(pid):
		return
	var pawn = players[pid]
	if not is_instance_valid(pawn):
		return
	if not local_life.alive():
		_begin_new_life()
	if local_fp_pawn_id != "" and local_fp_pawn_id != pid and players.has(local_fp_pawn_id):
		var prev = players[local_fp_pawn_id]
		if is_instance_valid(prev) and prev.has_method("set_local_fp"):
			prev.set_local_fp(false)
	local_fp_pawn_id = pid
	if pawn.has_method("set_local_fp"):
		pawn.set_local_fp(true)
	if camera and camera.has_method("set_fp_mode"):
		camera.set_fp_mode(true, pawn)
	if hud and hud.has_method("set_fp_juice"):
		hud.set_fp_juice(true)
		if pawn.has_method("get_weapon_name"):
			hud.set_fp_weapon(pawn.get_weapon_name())
	if not fp_spawn_flashed and hud and hud.has_method("show_spawn_flash"):
		hud.show_spawn_flash()
		fp_spawn_flashed = true

func _update_local_fp_hud(player_list: Array) -> void:
	var pid = str(net_client.player_id) if net_client.player_id != null else ""
	if pid == "":
		return
	for pdata in player_list:
		if str(pdata.get("id", "")) != pid:
			continue
		local_life.observe_body(pdata)
		if _adopt_local_spawn_snapshot and (_retry_snapshot_tick < 0 or int(latest_snapshot.get("tick", -1)) >= _retry_snapshot_tick):
			var pawn: Node = players.get(pid)
			if is_instance_valid(pawn) and pawn.has_method("snap_authoritative_position"):
				pawn.snap_authoritative_position()
			if camera:
				camera.fp_yaw = float(pdata["yaw"])
				camera.fp_pitch = float(pdata["pitch"])
				camera.turn_accum = 0.0
				if is_instance_valid(pawn):
					camera.position = pawn.global_position + Vector3(0.0, MoveStep.EYE_HEIGHT - LocalPrediction.FLOOR_OFFSET, 0.0)
			_adopt_local_spawn_snapshot = false
		var hp = int(pdata.get("hp", 100))
		if hp <= 0:
			_reset_local_fire()
			local_prediction.reset("death", true)
			_clear_predicted_pawn()
		elif local_hp_seen <= 0 and local_hp_seen >= 0:
			_reset_local_fire()
			local_prediction.reset("respawn", true)
			_clear_predicted_pawn()
			var pawn: Node = players.get(pid)
			if is_instance_valid(pawn) and pawn.has_method("snap_authoritative_position"):
				pawn.snap_authoritative_position()
			if camera:
				camera.fp_yaw = float(pdata["yaw"])
				camera.fp_pitch = float(pdata["pitch"])
				camera.turn_accum = 0.0
				if is_instance_valid(pawn):
					camera.position = pawn.global_position + Vector3(0.0, MoveStep.EYE_HEIGHT - LocalPrediction.FLOOR_OFFSET, 0.0)
		if local_hp_seen >= 0 and hp < local_hp_seen and hp > 0:
			hud.show_critical_crossing(local_hp_seen, hp)
			_last_damage_flash_tick = int(latest_snapshot.get("tick", -1))
			if hud and hud.has_method("show_damage_flash"):
				hud.show_damage_flash()
			if camera:
				camera.camera_punch()
		# Respawn: hp jumped back up while we were playing.
		if local_hp_seen >= 0 and local_hp_seen <= 0 and hp > 0:
			if hud and hud.has_method("show_spawn_flash"):
				hud.show_spawn_flash()
		if camera and hp > 0 and _retry_snapshot_tick >= 0 and int(latest_snapshot.get("tick", -1)) >= _retry_snapshot_tick:
			# Mission state precedes the restored body. Adopt that body's facing
			# before another local action can overwrite it with the death view.
			camera.fp_yaw = float(pdata["yaw"])
			camera.fp_pitch = float(pdata["pitch"])
			camera.turn_accum = 0.0
			_retry_snapshot_tick = -1
		local_hp_seen = hp
		# The number a player actually needs. It was never on screen.
		if hud and hud.has_method("set_vitals"):
			hud.set_vitals(hp, int(pdata.get("armor", 0)))
		var weapon = str(pdata.get("weapon", ""))
		if hud and hud.has_method("set_fp_weapon"):
			hud.set_fp_weapon(weapon)
		if hud and hud.has_method("set_followed_weapon"):
			hud.set_followed_weapon(weapon, str(pdata.get("name", "YOU")), "")
		return
	# Arcade deaths leave the snapshot for the respawn delay. Staying in first
	# person would freeze the camera on a body that is already gone. A campaign
	# body stays in the snapshot at zero health and keeps its eyes.
	if local_fp_pawn_id == pid and not _mission_map():
		_clear_fp_state(true)
		local_life.body_gone(int(latest_snapshot.get("tick", -1)))
		_end_life_input()
		_begin_death_view()

## The joined callsign, from the live pawn while it exists and from the
## connection after an arcade death has removed it.
func _is_local_victim(victim_id: String) -> bool:
	return not victim_id.is_empty() and is_human_player and net_client != null \
		and net_client.player_id != null and victim_id == str(net_client.player_id)

## The frag fact for this player's own death. It may land before or after the
## snapshot that removes the body; either order ends this life's input now.
func _on_local_frag(victim_id: String, killer_id: String, killer_name: String, weapon: Variant = null) -> void:
	if _mission_map():
		return
	local_life.record_frag(victim_id, killer_id, killer_name, int(latest_snapshot.get("tick", -1)))
	# The recap reads the killer where this tick's snapshot put them.
	local_life.record_kill_facts(weapon, _snapshot_row(killer_id))
	_end_life_input()
	if local_fp_pawn_id.is_empty():
		_begin_death_view()

## The latest snapshot's row for one fighter, or null when it is not in it.
func _snapshot_row(id: String) -> Variant:
	if id.is_empty():
		return null
	var rows: Variant = latest_snapshot.get("players")
	if not rows is Array:
		return null
	for row: Variant in rows:
		if row is Dictionary and str((row as Dictionary).get("id", "")) == id:
			return row
	return null

## Stop the dead life's prediction, local fire and every queued press.
func _end_life_input() -> void:
	_reset_local_fire()
	local_prediction.reset("death", true)
	_clear_predicted_pawn()
	_drop_life_presses()

func _drop_life_presses() -> void:
	pending_fire = false
	pending_jump = false
	pending_dodge = false
	pending_interact = false
	interact_held = false
	pending_throw = false
	pending_place = false
	pending_reload = false
	pending_remote_place = false
	pending_remote_trigger = false
	pending_weapon_swap = null
	pending_seat = ""
	fire_armed = false
	jump_armed = false
	throw_armed = false
	place_armed = false
	reload_armed = false
	remote_place_armed = false
	remote_trigger_armed = false

## Hold the dead eye, or chase the killer, until the server returns the body.
## Sabotage keeps its own teammate watch for a fallen fighter.
func _begin_death_view() -> void:
	_governor_safe_point()
	if camera == null or not camera.has_method("begin_death_view") or hud.sabotage() or _sabotage_watching_mates \
		or _team_seat or local_life.alive():
		return
	if not local_fp_pawn_id.is_empty():
		return
	if bool(camera.get("death_view")):
		camera.death_chase_id = local_life.chase_id()
	elif local_life.phase != LocalLife.Phase.OUT:
		camera.begin_death_view(local_life.chase_id())

## The body is back: a new life starts with no carried presses, and a trigger
## or device still held from the last life must be released first.
func _begin_new_life() -> void:
	local_life.respawned()
	if camera != null and camera.has_method("end_death_view"):
		camera.end_death_view()
	hud.hide_death_card()
	_drop_life_presses()
	fire_armed = not Input.is_action_pressed("fire")
	jump_armed = not Input.is_action_pressed("jump")
	_dodge_was_down = InputMap.has_action("dodge") and Input.is_action_pressed("dodge")
	throw_armed = not Input.is_action_pressed("throw_grenade")
	place_armed = not Input.is_action_pressed("place_mine")
	reload_armed = not InputMap.has_action("reload") or not Input.is_action_pressed("reload")
	remote_place_armed = not Input.is_action_pressed("place_remote_mine")
	remote_trigger_armed = not Input.is_action_pressed("trigger_remote_mines")

func _reset_local_life() -> void:
	local_life.reset()
	if camera != null and camera.has_method("end_death_view"):
		camera.end_death_view()
	if hud != null and hud.has_method("hide_death_card"):
		hud.hide_death_card()

## The death card follows the server countdown and the camera's real view.
func _update_death_presentation(now_usec: int) -> void:
	if not is_human_player or local_life.alive() or camera == null:
		return
	if local_life.phase == LocalLife.Phase.OUT and bool(camera.get("death_view")):
		camera.end_death_view()
	# The podium owns the screen between rounds; the countdown resumes with
	# the next round.
	if hud.sabotage() or latest_snapshot.get("round_state") == "Ended":
		hud.hide_death_card()
		return
	var watching: String = ""
	var target: Variant = camera.get_followed_target()
	if is_instance_valid(target):
		watching = str(target.get("player_name"))
	# The server keeps this life's private loadout until the respawn, so what
	# it lists beyond the rules' start kit is exactly what death costs.
	var carried: Array[String] = []
	if not net_client.equipment.is_empty():
		carried = _carried_weapons()
	var lines: PackedStringArray = local_life.card_lines(now_usec, watching, MatchRules.lost_at_death(hud.match_rules, carried), _team_seat)
	hud.show_death_card(lines, _team_seat, local_life.recap_lines())

## Rockets launch as accepted projectile facts, not ray ShotResults. Reuse the
## same local prediction receipt so a confirmed launch never doubles its cue.
func _present_rocket_launches() -> void:
	if grenade_effects == null:
		return
	var followed_id: String = _followed_player_id() if not is_human_player and camera != null else ""
	for launch: Dictionary in grenade_effects.take_rocket_launches():
		var owner: String = str(launch["owner_id"])
		var is_local: bool = is_human_player and net_client != null and owner == str(net_client.player_id)
		var predicted: bool = is_local and local_fire.confirm("rocket", int(launch["tick"]), Time.get_ticks_usec())
		var pawn: Node = players.get(owner)
		if not predicted and is_instance_valid(pawn):
			pawn.show_muzzle_flash("Rocket")
		var followed_first_person: bool = owner == followed_id and not followed_id.is_empty() and camera != null and camera.is_observing_first_person()
		if not predicted and (is_local or followed_first_person) and hud != null and hud.has_method("show_fire_juice"):
			_show_fire_juice("Rocket")

## Combat near the listener ducks the radio and the campaign score through
## one CombatDuck rule, once per snapshot tick.
var _combat_duck_tick: int = -1

func _duck_music_for_combat(data: Dictionary) -> void:
	var tick: int = int(data.get("tick", -1))
	if tick <= _combat_duck_tick or (radio == null and campaign_score == null):
		return
	_combat_duck_tick = tick
	var listener_camera: Camera3D = get_viewport().get_camera_3d()
	var listener: Vector3 = listener_camera.global_position if listener_camera != null and listener_camera.is_inside_tree() else Vector3.INF
	var listener_id: String = str(net_client.player_id) if is_human_player and net_client.player_id != null else _followed_player_id()
	var positions: Dictionary = {}
	for id: Variant in players:
		var pawn: Node = players[id]
		if is_instance_valid(pawn) and pawn is Node3D and pawn.is_inside_tree():
			positions[str(id)] = (pawn as Node3D).global_position
	var shots: int = CombatDuck.shots_near(data.get("shot_results", []), listener_id, listener, positions)
	var blasts: int = CombatDuck.blasts_near(data.get("explosions", []), listener)
	if shots == 0 and blasts == 0:
		return
	if radio != null and radio.has_method("combat"):
		radio.combat(shots, blasts)
	if campaign_score != null:
		campaign_score.combat(shots, blasts)

func _process_shot_results(results, tick: int, captured_fp: bool = false, captured_xform: Transform3D = Transform3D.IDENTITY, captured_alive: bool = false) -> void:
	if results == null or typeof(results) != TYPE_ARRAY:
		return
	if results.size() > ShotEffects.MAX_RESULTS or tick <= last_shot_tick:
		return
	last_shot_tick = tick
	if shot_effects != null:
		shot_effects.ingest(tick, results)
	if m01_intake != null:
		m01_intake.observe_shots(results)
	var my_id = str(net_client.player_id) if net_client.player_id != null else ""
	var followed_id = "" if is_human_player else _followed_player_id()
	# The recap names the zone of the shot that ended this life.
	if is_human_player and not my_id.is_empty():
		for result: Variant in results:
			if result is Dictionary and str(result.get("target_id", "")) == my_id and result.get("killed") == true:
				local_life.record_killing_zone(result.get("zone"))
	var feedback_viewport: Viewport = get_viewport()
	var feedback_camera: Camera3D = feedback_viewport.get_camera_3d() if feedback_viewport != null else null
	var active_cam: Node3D = feedback_camera if is_instance_valid(feedback_camera) else (camera if is_instance_valid(camera) else null)
	var active_cam_in_tree: bool = is_instance_valid(active_cam) and active_cam.is_inside_tree()
	var feedback_pawn: Node = players.get(my_id)
	var current_fp: bool = is_human_player and not role_transition \
		and net_client.connection_state == WebSocketPeer.STATE_OPEN and local_fp_pawn_id == my_id \
		and is_instance_valid(feedback_pawn) and camera != null and bool(camera.get("fp_mode"))
	var feedback_fp: bool = (current_fp or captured_fp) \
		and active_cam_in_tree and not _awaiting_map and not _opening_release \
		and _retry_snapshot_tick < 0 and not is_instance_valid(opening) \
		and not is_instance_valid(interlude) and not is_instance_valid(campaign_results) \
		and get_node_or_null("LoadingCard") == null \
		and (local_hp_seen <= 0 or not _mission_controls_blocked())
	var xform: Transform3D = captured_xform if (captured_fp and captured_xform.is_finite()) else (active_cam.global_transform if active_cam_in_tree else Transform3D.IDENTITY)
	var is_alive: bool = local_hp_seen > 0
	if incoming_feedback != null:
		incoming_feedback.ingest(tick, results, my_id, xform, feedback_fp, is_alive)
		if captured_fp and not is_alive and incoming_feedback.has_method("seal_terminal"):
			incoming_feedback.seal_terminal()
	_play_shot_impacts(results)
	# A scatter blast arrives as one result per struck fighter plus one for its
	# missed pellets. A fighter fires at most once a tick, so fold each
	# shooter's results into one shot: one flash, one kick, one summed marker.
	var shots: Array[Dictionary] = []
	var by_shooter: Dictionary = {}
	for result in results:
		if typeof(result) != TYPE_DICTIONARY:
			continue
		var key: String = str(result.get("shooter_id", ""))
		if not by_shooter.has(key):
			by_shooter[key] = shots.size()
			shots.append(result.duplicate())
			continue
		var folded: Dictionary = shots[by_shooter[key]]
		if bool(result.get("hit", false)):
			folded["damage"] = int(folded.get("damage", 0)) * int(bool(folded.get("hit", false))) + int(result.get("damage", 0))
			folded["hit"] = true
			# A blast confirms its most telling zone once, and one life once.
			var zone: String = ShotZone.most_telling(ShotZone.of(folded), ShotZone.of(result))
			if not zone.is_empty():
				folded["zone"] = zone
			if result.get("killed") == true:
				folded["killed"] = true
	for shot: Dictionary in shots:
		var shooter_id = str(shot.get("shooter_id", ""))
		var hit = bool(shot.get("hit", false))
		var dmg = int(shot.get("damage", 0))
		var is_local = is_human_player and my_id != "" and shooter_id == my_id
		var is_followed = (not is_human_player) and followed_id != "" and shooter_id == followed_id
		var shooter: Node = players.get(shooter_id)
		var wpn: String = _shot_weapon(shot)
		var mounted_id: int = VehicleState.shot_vehicle(shot)
		var mounted: bool = mounted_id > 0
		if mounted and arena_vehicles != null:
			arena_vehicles.shot(mounted_id)
		var predicted: bool = is_local and not mounted and local_fire.confirm(wpn.to_lower(), tick, Time.get_ticks_usec())
		# A pickup can change held equipment after the shot resolves in this tick.
		if is_instance_valid(shooter) and not predicted:
			if mounted and shooter.has_method("play_mounted_fire"):
				shooter.play_mounted_fire()
			else:
				shooter.show_muzzle_flash(wpn)
		if not is_local and not is_followed:
			continue
		var fp_observing: bool = is_local or (is_followed and camera != null and camera.is_observing_first_person())
		# The local cue has already played; spectators still use server evidence.
		if not predicted and not mounted and fp_observing and hud and hud.has_method("show_fire_juice"):
			_show_fire_juice(wpn)
		var killed: bool = fp_observing and shot.get("killed") == true
		var hit_zone: String = ShotZone.of(shot)
		if hit and hud and hud.has_method("show_hit_marker"):
			# Damage above zero is a hit. Zero is a body that stopped the shot
			# and took nothing: a spawn shield, or a teammate. A miss stays dark.
			hud.show_hit_marker(dmg, wpn, hit_zone)
			# One confirm per shot, tiered by the server's facts. A followed
			# fighter's stopped shots stay quiet; only the shooter hears those.
			if hud.has_method("confirm_hit") and (dmg > 0 or is_local):
				hud.confirm_hit(dmg, hit_zone, killed)
		# The shot that put a fighter down says so, louder than a hit.
		if killed and hud and hud.has_method("show_kill_marker"):
			hud.show_kill_marker(hit_zone)
	if local_fire.reconcile(tick):
		_cancel_local_fire_effect()

## The gun a resolved shot was fired with: the trace's weapon when present,
## otherwise what the shooter holds now.
func _shot_weapon(shot: Dictionary) -> String:
	var shooter: Node = players.get(str(shot.get("shooter_id", "")))
	var wpn: String = shooter.get_weapon_name() if is_instance_valid(shooter) else ""
	var trace: Variant = shot.get("trace")
	if trace is Dictionary and trace.get("weapon") is String and trace["weapon"] in EquipmentState.WEAPONS:
		wpn = str(trace["weapon"]).capitalize()
	return wpn

## Each struck fighter answers once per tick with the impact of the gun that
## hit it. A Shotgun's pellets on one body are one impact, not seven.
func _play_shot_impacts(results: Array) -> void:
	var struck: Dictionary[String, bool] = {}
	for result: Variant in results:
		if typeof(result) != TYPE_DICTIONARY or not bool(result.get("hit", false)) \
				or int(result.get("damage", 0)) <= 0:
			continue
		var target_id: String = str(result.get("target_id", ""))
		if target_id.is_empty() or struck.has(target_id):
			continue
		var target: Node = players.get(target_id)
		if not is_instance_valid(target) or not target.has_method("play_impact"):
			continue
		struck[target_id] = true
		target.play_impact(_shot_weapon(result))

func _local_weapon_name() -> String:
	var pid = str(net_client.player_id) if net_client.player_id != null else ""
	if pid != "" and players.has(pid) and is_instance_valid(players[pid]):
		if players[pid].has_method("get_weapon_name"):
			return players[pid].get_weapon_name()
	return ""

## The fighter whose eyes this client is using. Empty in a chase view.
func _first_person_carrier_id() -> String:
	if is_human_player:
		var pid: String = local_fp_pawn_id
		if pid == "":
			pid = str(net_client.player_id) if net_client != null and net_client.player_id != null else ""
		if pid != "" and players.has(pid) and is_instance_valid(players[pid]):
			return pid
		return ""
	if camera != null and camera.has_method("is_observing_first_person") and camera.is_observing_first_person():
		return _followed_player_id()
	return ""

## The side whose view this is: the joined fighter's own, kept through death,
## or empty for a spectator.
func _sabotage_viewer_team() -> String:
	return _sabotage_team if is_human_player else ""


## Whose eyes this view looks through: the living joined fighter, or the
## fighter a camera follows in first person.
func _sabotage_eyes_id() -> String:
	if is_human_player:
		if _sabotage_watching_mates and camera != null and camera.is_observing_first_person():
			return _followed_player_id()
		return _first_person_carrier_id()
	if camera != null and camera.is_observing_first_person():
		return _followed_player_id()
	return ""


## Who a joined fighter's camera may follow: everyone while alive; living
## teammates only once fallen in a team mode.
func _watch_targets(targets: Array, player_list: Array, round_state: String) -> Array:
	if hud.sabotage():
		_leave_team_seat()
		return _sabotage_watch_targets(targets, player_list, round_state)
	if _sabotage_watching_mates:
		_sabotage_watching_mates = false
		if camera != null:
			camera.seat_locked = false
	return _team_seat_targets(targets, player_list, round_state)


## A fallen fighter in a respawning team mode keeps the killer for a beat
## (none without a killer), then takes the seat: the eyes of the living
## teammate nearest where they fell. F moves along the living teammates and
## V trades their eyes for the chase view behind them. The view never leaves
## the side, so a death shows only what a teammate can already see.
func _team_seat_targets(targets: Array, player_list: Array, round_state: String) -> Array:
	if not is_human_player or net_client == null or not MatchRules.teams(hud.match_rules) or _mission_map():
		_leave_team_seat()
		return targets
	var my_id: String = str(net_client.player_id) if net_client.player_id != null else ""
	var alive: bool = false
	for player_data: Variant in player_list:
		if player_data is Dictionary and my_id != "" and str(player_data.get("id", "")) == my_id:
			alive = true
			_seat_team = MatchRules.valid_team(player_data.get("team"))
			_seat_spot = Vector3(float(player_data.get("x", 0.0)), float(player_data.get("y", 0.0)), float(player_data.get("z", 0.0)))
	if alive or local_life.alive() or round_state != "Active" or _seat_team == "":
		_leave_team_seat()
		return targets
	var mates: Array = []
	var nearest: Node3D = null
	var best: float = INF
	for pawn: Variant in targets:
		if not is_instance_valid(pawn) or str(pawn.get("team")) != _seat_team or str(pawn.get("player_id")) == my_id:
			continue
		mates.append(pawn)
		var away: float = (pawn as Node3D).global_position.distance_squared_to(_seat_spot)
		if away < best:
			best = away
			nearest = pawn as Node3D
	if not _team_seat and mates.is_empty():
		# Nobody to watch: the death view keeps the killer or holds.
		return targets
	var now: int = Time.get_ticks_usec()
	if _seat_down_usec < 0:
		_seat_down_usec = now
	if not _team_seat:
		var chasing: bool = camera != null and bool(camera.get("death_view")) and not local_life.chase_id().is_empty()
		if chasing and now - _seat_down_usec < TEAM_SEAT_KILLER_BEAT_USEC:
			return targets
		_enter_team_seat(nearest)
	return mates


func _enter_team_seat(pick: Node3D) -> void:
	_team_seat = true
	_seat_pick = pick
	if camera == null:
		return
	camera.end_death_view()
	camera.set_fp_mode(false)
	camera.follow_mode = true
	camera.spectator_first_person = true
	camera.seat_locked = true


func _leave_team_seat() -> void:
	if _team_seat and camera != null:
		camera.seat_locked = false
	_team_seat = false
	_seat_pick = null
	_seat_down_usec = -1


## A seat reads the watched teammate's fight: their health and armour in the
## vitals corner and their gun in hand, as a spectator sees them.
func _present_seat_hud() -> void:
	if not is_human_player or hud == null or camera == null or not (_team_seat or _sabotage_watching_mates):
		return
	var target: Variant = camera.get_followed_target()
	if not is_instance_valid(target):
		hud.set_fp_juice(false)
		return
	var eyes: bool = camera.is_observing_first_person()
	hud.set_fp_juice(eyes)
	if eyes and target.has_method("get_weapon_name"):
		hud.set_fp_weapon(target.get_weapon_name())
	hud.set_vitals(int(target.get("hp")), int(target.get("armor")))


## A fallen Sabotage fighter watches living teammates only, in first person or
## the follow camera, until the next round puts them back in their own eyes.
func _sabotage_watch_targets(targets: Array, player_list: Array, round_state: String) -> Array:
	if not hud.sabotage() or not is_human_player:
		_sabotage_watching_mates = false
		return targets
	var my_id: String = str(net_client.player_id) if net_client.player_id != null else ""
	var alive: bool = false
	for player_data: Variant in player_list:
		if player_data is Dictionary and str(player_data.get("id", "")) == my_id:
			alive = true
			_sabotage_team = MatchRules.valid_team(player_data.get("team"))
	var watching: bool = not alive and round_state == "Active" and _sabotage_team != ""
	if watching != _sabotage_watching_mates:
		_sabotage_watching_mates = watching
		if camera != null:
			camera.seat_locked = watching
			if watching:
				camera.set_fp_mode(false)
				camera.follow_mode = true
				camera.spectator_first_person = true
				# Their own gun must not sit over a teammate's eyes.
				if hud.has_method("set_fp_juice"):
					hud.set_fp_juice(false)
			else:
				_refresh_fp_target()
	if not watching:
		return targets
	var mates: Array = []
	for pawn: Variant in targets:
		if is_instance_valid(pawn) and str(pawn.get("team")) == _sabotage_team:
			mates.append(pawn)
	return mates


func _apply_sabotage(data: Dictionary) -> void:
	if arena_sabotage == null or sabotage_layout.is_empty():
		return
	var state: Dictionary = data.get("sabotage") if data.get("sabotage") is Dictionary else {}
	var carriers: Dictionary = {}
	var charge: Variant = state.get("charge")
	var carrier_id: String = str(charge.get("carrier", "")) if charge is Dictionary else ""
	if carrier_id != "" and players.has(carrier_id) and is_instance_valid(players[carrier_id]):
		carriers[carrier_id] = players[carrier_id]
	if state.get("phase") == "planted":
		_sabotage_charge_ticks = maxi(_sabotage_charge_ticks if _sabotage_charge_ticks > 0 else 1, int(state.get("clock_ticks", 0)))
	elif state.get("phase") == "live" or state.get("phase") == "muster":
		_sabotage_charge_ticks = 1
	var eyes: String = _sabotage_eyes_id()
	arena_sabotage.set_charge_ticks(_sabotage_charge_ticks)
	arena_sabotage.set_first_person(eyes)
	arena_sabotage.apply(state, carriers, _sabotage_viewer_team())
	var progress: Variant = state.get("progress")
	var owner: bool = progress is Dictionary and eyes != "" and str(progress.get("player_id", "")) == eyes
	var prompt: String = ""
	var my_id: String = str(net_client.player_id) if is_human_player and net_client.player_id != null else ""
	if my_id != "" and not owner:
		for player_data: Variant in data.get("players", []):
			if player_data is Dictionary and str(player_data.get("id", "")) == my_id and int(player_data.get("hp", 0)) > 0:
				# The prompt reads horizontal distance only.
				var feet: Vector3 = Vector3(float(player_data.get("x", 0.0)), 0.0, float(player_data.get("z", 0.0)))
				prompt = SabotageState.use_prompt(state, sabotage_layout, my_id, _sabotage_team, feet)
	hud.set_sabotage_state(state, _sabotage_viewer_team(), _sabotage_charge_ticks, owner, carrier_id != "" and carrier_id == eyes, prompt)
	_present_sabotage_moments(state, my_id)


## Once a round each: the muster call for a resupplied side, and the clutch
## stamp when the server names a last fighter standing.
func _present_sabotage_moments(state: Dictionary, my_id: String) -> void:
	var round_number: int = int(state.get("round", 0)) if state.get("round") is int or state.get("round") is float else 0
	# A round start clears the call lane, and its event can land after the
	# first muster snapshots: the call stays queued until it has been read.
	if round_number != _sabotage_resupply_round and str(state.get("phase", "")) == "muster":
		var lines: PackedStringArray = SabotageState.resupply_lines(state, _sabotage_viewer_team())
		var queued: Array[String] = []
		var shown: bool = lines.is_empty()
		for entry: Dictionary in hud.objective_call.notices.active:
			queued.append(str(entry.payload.get("text", "")))
			# Read for a second, so a clear that lands just after it shows
			# does not swallow it.
			shown = shown or (lines.has(queued.back()) and float(entry.remaining) <= ObjectiveCall.LIFETIME - 1.0)
		for entry: Dictionary in hud.objective_call.notices.pending:
			queued.append(str(entry.get("text", "")))
		if shown:
			_sabotage_resupply_round = round_number
		else:
			for line: String in lines:
				if not queued.has(line):
					hud.objective_call.push(line)
	var clutch: String = SabotageState.clutch_id(state)
	if clutch.is_empty():
		return
	var key: String = "%d:%s" % [round_number, clutch]
	if key == _sabotage_clutch_key:
		return
	_sabotage_clutch_key = key
	var pawn: Variant = players.get(clutch)
	var fighter: String = ""
	var team: String = ""
	if pawn is Node and is_instance_valid(pawn):
		fighter = str(pawn.get("player_name"))
		team = MatchRules.valid_team(pawn.get("team"))
	hud.show_clutch(SabotageState.clutch_lines(state, my_id, _sabotage_viewer_team(), fighter, team), team)


func _on_sabotage_event(data: Dictionary) -> void:
	var kind: String = str(data.get("kind", ""))
	var line: String = SabotageState.event_line(data, _sabotage_viewer_team(), sabotage_layout)
	if not line.is_empty():
		hud.objective_call.push(line)
	if kind in ["plant_started", "defuse_started"] and arena_sabotage != null:
		arena_sabotage.play_arm_cue()
	if kind == "sides_swapped":
		var job: String = ""
		if is_human_player and _sabotage_team != "":
			# The swap lands before this client's next snapshot names the new side.
			job = tr("SABOTAGE_JOB_DEFEND") if _sabotage_team == "coalition" else tr("SABOTAGE_JOB_ATTACK")
		var notice: String = tr("SABOTAGE_SWAPPED")
		if job != "":
			notice += "\n" + tr("SABOTAGE_SWAPPED_JOB").format({"job": job})
		_sabotage_swap_notice = notice


func _carried_flag_team(subject: String, flags: Variant) -> String:
	if subject == "" or not flags is Array:
		return ""
	for flag: Variant in flags:
		if not flag is Dictionary:
			continue
		if str(flag.get("status", "")) != "carried" or str(flag.get("carrier", "")) != subject:
			continue
		return MatchRules.valid_team(flag.get("team"))
	return ""

## The side whose calls this view shows. The server sends a fighter's session
## only its own side's calls, alive, dead or eliminated, so a fighter shows
## every call it receives and needs no pawn to know its side. A spectator
## receives both sides: it shows the followed fighter's side, and a free
## camera shows both.
func _viewer_side() -> String:
	if is_human_player:
		return ""
	var pawn: Variant = players.get(_followed_player_id())
	if pawn is Node and is_instance_valid(pawn):
		return MatchRules.valid_team(pawn.get("team"))
	return ""

func _followed_player_id() -> String:
	if not camera or not camera.has_method("get_followed_target"):
		return ""
	var followed = camera.get_followed_target()
	if followed != null and is_instance_valid(followed) and "player_id" in followed:
		return str(followed.player_id)
	return ""

func _followed_weapon_name() -> String:
	if not camera or not camera.has_method("get_followed_target"):
		return ""
	var followed = camera.get_followed_target()
	if followed != null and is_instance_valid(followed) and followed.has_method("get_weapon_name"):
		return followed.get_weapon_name()
	return ""
