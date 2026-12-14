extends CanvasLayer

const StanceChipScript = preload("res://scripts/stance_chip.gd")
const ScreenFlashScript = preload("res://scripts/screen_flash.gd")
const HudStyle = preload("res://scripts/hud_style.gd")
const SealCutPlateScript = preload("res://scripts/seal_cut_plate.gd")
const StampCardScript = preload("res://scripts/stamp_card.gd")
var vitals_seal_plate = null
var stamp_card = null
## The Sabotage clutch: last one standing, stamped once (#510).
var clutch_card: ClutchCard = null
var death_card: DeathCard = null
## The booth panel a watcher sees: power pads, the Plate and runs.
var spectator_panel: SpectatorPanel = null

## Fired whenever the Host takes the air so the radio can duck underneath.
signal host_spoke(seconds: float)
## The first-run controls hint went up for a fighter; the owner records it.
signal controls_hint_shown

@onready var status_label = $Panel/VBoxContainer/StatusLabel
@onready var tick_label = $Panel/VBoxContainer/TickLabel
@onready var player_count_label = $Panel/VBoxContainer/PlayerCountLabel
@onready var mode_label = $Panel/VBoxContainer/ModeLabel
@onready var round_label = $Panel/VBoxContainer/RoundLabel
## Centered accepted match facts, for players and spectators.
@onready var mode_chip_label: Label = $Panel/VBoxContainer/ModeChipLabel
@onready var weapon_label = $Panel/VBoxContainer/WeaponLabel
@onready var combat_feed: CombatFeed = $CombatFeed
var frag_feed: FragFeed
var objective_call: ObjectiveCall
var event_cover_query: Callable
var event_region_query: Callable
## Top-band text owned by other canvas layers (the frame counter):
## returns Array[Rect2] in canvas units. HudRegions lays the match
## facts, corner and frag feed out below whatever crosses their columns.
var top_region_query: Callable
var viewer_team: String = ""
var board_id: String = ""
var _conquest_owners: Dictionary = {}
@onready var round_message = $RoundMessage
@onready var round_backdrop: Panel = get_node_or_null("RoundBackdrop")
@onready var scoreboard = $Panel/VBoxContainer/Scoreboard
@onready var weapon_icon = $WeaponIcon
@onready var weapon_icon_bg = $WeaponIconBg
@onready var crosshair = $Crosshair
@onready var damage_flash = $DamageFlash
@onready var spawn_flash = $SpawnFlash
@onready var streak_flash = $StreakFlash
var screen_flash = null
@onready var fp_weapon = $FpWeapon
@onready var fp_muzzle = $FpMuzzle
@onready var vitals = $Vitals
@onready var health_value = $Vitals/HealthValue
@onready var health_bar = $Vitals/HealthBar
@onready var armor_value = $Vitals/ArmorValue
@onready var armor_bar = $Vitals/ArmorBar
var map_chip_label: Label = null
## Validated `map_info.rules`; empty on campaign maps and old servers.
var match_rules: Dictionary = {}
var team_score_text: String = ""
var flag_status_text: String = ""
## Sabotage's one HUD line: round, job, round score and clock.
var sabotage_line: String = ""
## Round wins by current uniform, for the scoreboard overlay.
var sabotage_score: Dictionary = {}
## Each side's header on the hold-Tab board: `{total, unit, rounds}`.
var board_sides: Dictionary = {}
## Rounds each side won on this server this session, from round results.
var board_round_wins: Dictionary = {}
## The server's MVP once a round has ended; empty while one is live.
var board_mvp: String = ""
## The viewer's head-to-head book from the latest podium story.
var board_rivals: Dictionary = {}
var sabotage_hud: SabotageHud
var grenade_warning: GrenadeWarning
var last_kill_zone: String = ""
var _use_plate: PanelContainer
var _use_label: RichTextLabel
var _use_template: String = ""
var _use_revision: int = -1
## The podium's own words on the use plate, so clearing it never hides a
## Sabotage plant or defuse prompt.
var _podium_template: String = ""
## The podium's story and map vote, built when a podium first carries one.
var podium_board: PodiumBoard
## The narrowest the use plate's text may be, so a several-line podium wraps
## at its line breaks rather than between words. Zero for the plant prompt.
var _use_plate_floor: float = 0.0
## The local fighter's lives when lives are limited, otherwise -1.
var own_lives: int = -1
@onready var warmup_tv = $WarmupTv
var crosshair_hbar = null
var crosshair_vbar = null
var crosshair_dot = null
var aim_reticle: AimReticle
var own_aim: Dictionary = {}
## Dark rectangles sitting behind each crosshair part. A cream crosshair over a
## tan floor is invisible, which is how a one pixel plus disappeared exactly
## where a player was aiming.
var crosshair_edges: Dictionary = {}
const CROSSHAIR_EDGE_PAD: float = 2.0
var hit_marker = null
var damage_numbers = null
## The shooter's hit confirm (body, headshot and kill tiers, rate-limited).
var hit_chime: HitChime = null

var _standings: Array[Dictionary] = []
## Fighters the snapshot stopped listing (dead and waiting to respawn), kept
## on the board with their last counts for a while: id -> {row, since}.
var _board_absent: Dictionary = {}
## A fighter missing this long has left, not died. On the podium nobody
## respawns, so the round's last rows stay until the next round opens.
const BOARD_ABSENCE_MS: int = 10000
## The fewest deaths a fighter's row may show, from frags the snapshot has not
## counted yet: a body leaves the snapshot on the tick it dies, so the row the
## board keeps would otherwise miss that death. id -> deaths.
var _board_min_deaths: Dictionary = {}
## The ids the last snapshot listed: their rows already carry the server's count.
var _board_listed: Dictionary = {}
var _standings_revision: int = 0
## Local callsign, so the hold-Tab board can mark that row.
var board_name: String = ""
var _leaderboard: ScoreboardPlate = null
var _leaderboard_rows: VBoxContainer = null
var _leaderboard_key: Array = []
var _leaderboard_layout_generation: int = 0
var _leaderboard_layout_view: Vector2 = Vector2.ZERO
var _leaderboard_scroll: ScrollContainer = null
var _leaderboard_hint: RichTextLabel = null
var ghost_rival = ""
var leader_name = ""
var league_mode_name = "Scrap League"
var league_playlist = "Central Parking"
var map_label = "Central Parking"
var pressure_id = ""
var sticky_host_line = ""
var host_line_seen = false
var client_mode = "SPECTATING"
## Milliseconds the control legend stays up, then it gets out of the way. The
## last second fades. A fighter sees it on their first join only (the
## `gameplay/controls_hint_seen` setting); after that the controls live in
## Settings > Controls and the match menu, never over the status bar. A
## spectator gets the short watch legend (join, fighter, view) on each visit.
const CONTROLS_HINT_MS: int = 8000
const CONTROLS_HINT_FADE_MS: int = 1000
## True until this install has shown a fighter the play legend once.
var controls_hint_pending: bool = true
## The join (its `mode_entered_ms`) that carries the play legend, or -1.
var _play_hint_ms: int = -1

## Connection status, wall clock and head count. Debug furniture, off.
var debug_telemetry: bool = false
var mode_entered_ms: int = 0
var _controls_revision: int = -1
var episode_id = ""
var episode_title = ""
var episode_objective = ""
var episode_progress = ""
var episode_phase = ""
var episode_title_shown = false
var round_chrome_state = "Warmup"
var round_seconds: int = 0
var round_clock_known: bool = false
var round_target: int = 0
## The clock ran out level (or a level Sabotage match reached its decider).
var sudden_death: bool = false
var campaign_context: bool = false
var regions: HudRegions
var hud_style: HudStyle = HudStyle.new()
var score_subject := HudScoreSubject.new()
var result_subject: String = ""
var _controls_visible: bool = false

var weapon_textures = {}
var viewmodel_textures: Dictionary[String, Texture2D] = WeaponArt.IDLE.duplicate()
var rocket_viewmodel: RocketViewmodel
var fp_muzzle_pending_update: bool = false
## Seconds since the held gun last fired; selects its fire and cycle frames.
var fp_shot_age: float = INF
## A shot received before this HUD's update must not inherit the time spent
## rendering the previous frame, which can exceed the whole flash lifetime.
var fp_shot_pending_update: bool = false
## The off hand that throws a grenade, and how far into the throw it is.
var fp_throw_hand: TextureRect
var fp_throw_time: float = INF
## The off hand's two frames for the current toss: a grenade or a mine.
var fp_throw_frames: Array[Texture2D] = [WeaponArt.GRENADE_READY, WeaponArt.GRENADE_THROW]
var health_icon: TextureRect
var armor_icon: TextureRect
var followed_player_name = ""
var fp_juice_enabled = false
var vehicle_seat: String = ""
## Side cloth beside the viewmodel while this fighter carries a flag.
var fp_pennant: Control = null
var fp_pennant_pole: ColorRect = null
var fp_pennant_cloth: ColorRect = null
var fp_pennant_label: Label = null
var fp_carried_team: String = ""
const FP_PENNANT_SIZE := Vector2(176, 108)
var fp_bob_t = 0.0
var fp_walk_speed: float = 0.0
var fp_bob_weight: float = 0.0
# The bottom of each full-canvas sprite is cut off. It must stay below the
# viewport, including the largest upward bob (5.4 pixels) and pixel rounding.
const FP_BOTTOM_OVERLAP: float = 12.0
## Reference pixels per held-canvas texel on the 1080 line HUD.
const FP_TEXEL: float = 2.0
var head_bob_enabled: bool = true
var reduced_motion: bool = false
## The Blood setting. Off, the damage edge flashes bone instead of red.
var blood_enabled: bool = true
## Settings > Audio > Announcer: which Host calls reach the voice row.
var announcer: int = LocalExceptionSettings.ANNOUNCER_ON
var _round_pulse: Tween
var _warmup_pulse: Tween
var _critical_pulse: Tween
var fp_reload_motion := WeaponArt.ReloadMotion.new()
var fp_motion := WeaponArt.ViewMotion.new()
var reticle_colour: Color = MenuTheme.BONE
var damage_flash_timer = 0.0
var spawn_flash_timer = 0.0
var streak_flash_timer = 0.0
var hit_marker_timer = 0.0
## Seconds the marker's fade is measured against: a kill holds longer.
var hit_marker_fade: float = 0.18
var round_banner_remaining: float = 0.0
var fp_kick_timer = 0.0
## Seconds the first-person muzzle flash stays up. Short: it is a flash, and a
## player sees it for the frame or two that the shot leaves the barrel.
var fp_muzzle_timer: float = 0.0
var fp_muzzle_texture: Texture2D
var fp_kick_amount = Vector2.ZERO
var current_fp_weapon = ""
var _weapon_finish: String = "standard"
var _weapon_finish_material: ShaderMaterial

func set_weapon_finish(finish: String) -> void:
	if finish == _weapon_finish:
		return
	_weapon_finish = finish
	_weapon_finish_material = PlayerRewards.material(finish)
	if fp_weapon != null:
		fp_weapon.material = _weapon_finish_material if PlayerRewards.gun_can_finish(current_fp_weapon) else null
## Presentation-only scope for the Sniper Rifle. The server owns aim and hits.
var sniper_scope: SniperScope
var scope_mode: int = 0
var equipment_hud: EquipmentHud
var melee_view: MeleeView
var crawler_caption: CrawlerCaption
var bark_caption: BarkCaption
const FP_MUZZLE_SECONDS: float = 0.07
## One Shiv thrust: out toward the crosshair and back inside the 0.30 s cooldown.
const FP_STAB_SECONDS: float = 0.22
## Resting glove texels use the same display scale as the other held weapons.
const FP_SHIV_SCALE: float = 1.0
var fp_stab_timer: float = 0.0
## Full width of the vitals bars, so a fill can be scaled against it.
const HEALTH_BAR_WIDTH: float = 200.0
const ARMOR_BAR_WIDTH: float = 200.0
## What the server considers a full fighter.
const PLAYER_MAX_HP: int = 100
const PLAYER_MAX_ARMOR: int = 100
var floating_damage_nodes = []

# Full-frame Warmup TV bumper (unmissable scrap open).
var warmup_tv_veil = null
var warmup_tv_league = null
var warmup_tv_map = null
var warmup_tv_countdown = null
var warmup_tv_roster = null
var warmup_tv_host = null
var warmup_tv_active = false
var warmup_tv_roster_names = []
var warmup_tv_secs = 0
var warmup_tv_host_line = ""
var _chrome_theme: Theme

func _ready():
	_chrome_theme = MenuTheme.build(MenuTheme.Context.GAMEPLAY)
	child_entered_tree.connect(_theme_chrome_child)
	for child: Node in get_children():
		_theme_chrome_child(child)
	_apply_chrome_roles()
	rocket_viewmodel = RocketViewmodel.new()
	rocket_viewmodel.name = "RocketViewmodel"
	add_child(rocket_viewmodel)
	if not viewmodel_textures.has("Rocket") or viewmodel_textures["Rocket"] == null:
		viewmodel_textures["Rocket"] = rocket_viewmodel.get_texture()
	equipment_hud = EquipmentHud.new()
	equipment_hud.name = "Equipment"
	add_child(equipment_hud)
	sabotage_hud = SabotageHud.new()
	add_child(sabotage_hud)
	grenade_warning = GrenadeWarning.new()
	grenade_warning.name = "GrenadeWarning"
	add_child(grenade_warning)
	crawler_caption = CrawlerCaption.new()
	add_child(crawler_caption)
	bark_caption = BarkCaption.new()
	add_child(bark_caption)
	melee_view = MeleeView.new()
	melee_view.name = "MeleeView"
	add_child(melee_view)
	screen_flash = ScreenFlashScript.new()
	screen_flash.name = "ScreenFlash"
	add_child(screen_flash)
	if damage_flash != null:
		damage_flash.visible = false
	if spawn_flash != null:
		spawn_flash.visible = false
	if streak_flash != null:
		streak_flash.visible = false
	_load_display_settings()
	_ensure_map_chip_label()
	if vitals:
		vitals.visible = false
		vitals_seal_plate = SealCutPlateScript.new()
		vitals_seal_plate.name = "VitalsSealPlate"
		vitals.add_child(vitals_seal_plate)
		# The plate is the status bar: it follows the vitals' own rect, so the
		# armor readout added beside health sits on it, never past its edge.
		vitals_seal_plate.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		vitals.move_child(vitals_seal_plate, 0)
	stamp_card = StampCardScript.new()
	stamp_card.name = "StampCard"
	add_child(stamp_card)
	death_card = DeathCard.new()
	add_child(death_card)
	clutch_card = ClutchCard.new()
	add_child(clutch_card)
	spectator_panel = SpectatorPanel.new()
	add_child(spectator_panel)
	fp_muzzle_texture = load("res://assets/vfx/32/muzzle_flash.png")
	if fp_muzzle:
		fp_muzzle.texture = fp_muzzle_texture
		fp_muzzle.visible = false
	for weapon: String in WeaponArt.PROFILE:
		weapon_textures[weapon] = WeaponArt.PROFILE[weapon]
	_build_fp_extras()
	_ensure_map_chip_label()
	regions = HudRegions.new(self)
	sniper_scope = SniperScope.new()
	sniper_scope.name = "SniperScope"
	add_child(sniper_scope)
	sniper_scope.set_mode(scope_mode)
	frag_feed = FragFeed.new()
	frag_feed.name = "FragFeed"
	add_child(frag_feed)
	objective_call = ObjectiveCall.new()
	objective_call.name = "ObjectiveCall"
	add_child(objective_call)
	frag_feed.geometry_changed.connect(regions.layout)
	move_child(combat_feed, get_child_count() - 1)
	frag_feed.coverage_query = func() -> bool: return event_lane_covered(frag_feed.occupied_region())
	combat_feed.coverage_query = func() -> bool: return event_lane_covered(combat_feed.get_global_rect())
	objective_call.coverage_query = func() -> bool: return event_lane_covered(objective_call.occupied_region(), true)
	combat_feed.host_presented.connect(func(seconds: float) -> void: host_spoke.emit(seconds))
	# Tiers follow the scope but never draw over a warmup or result card.
	# The stamp's ink sits on the card backing and under the card's own text.
	for cover: Node in [round_backdrop, stamp_card, round_message, warmup_tv]:
		if cover != null:
			move_child(cover, get_child_count() - 1)
	crosshair_hbar = get_node_or_null("Crosshair/HBar")
	crosshair_vbar = get_node_or_null("Crosshair/VBar")
	crosshair_dot = get_node_or_null("Crosshair/Dot")
	aim_reticle = AimReticle.new()
	aim_reticle.name = "AimCone"
	aim_reticle.visible = false
	crosshair.add_child(aim_reticle)
	crosshair_edges = {
		crosshair_hbar: get_node_or_null("Crosshair/HBarEdge"),
		crosshair_vbar: get_node_or_null("Crosshair/VBarEdge"),
		crosshair_dot: get_node_or_null("Crosshair/DotEdge"),
	}
	hit_marker = get_node_or_null("HitMarker")
	damage_numbers = get_node_or_null("DamageNumbers")
	hit_chime = HitChime.new()
	hit_chime.name = "HitChime"
	add_child(hit_chime)

	if round_message:
		round_message.text = ""
		round_message.visible = false
	if round_backdrop:
		round_backdrop.visible = false
		# The shared weapon card is translucent. A capture ends on the stand,
		# and that pole was showing through the result.
		var card := StyleBoxFlat.new()
		card.bg_color = MenuTheme.INK
		card.set_border_width_all(2)
		card.border_color = MenuTheme.BORDER
		round_backdrop.add_theme_stylebox_override("panel", card)
	if weapon_label:
		weapon_label.text = ""
	if weapon_icon:
		weapon_icon.visible = false
		if weapon_icon_bg:
			weapon_icon_bg.visible = false
	set_mode("SPECTATING")
	update_scoreboard()
	if crosshair:
		crosshair.visible = false
	if damage_flash:
		damage_flash.visible = false
		damage_flash.modulate.a = 0.0
	if spawn_flash:
		spawn_flash.visible = false
		spawn_flash.modulate.a = 0.0
	if streak_flash:
		streak_flash.visible = false
		streak_flash.modulate.a = 0.0
	if fp_weapon:
		fp_weapon.visible = false
	_refresh_map_chip_badge()
	_bind_warmup_tv()

func _theme_chrome_child(child: Node) -> void:
	if child is Control:
		(child as Control).theme = _chrome_theme
		if not child is TextureRect:
			(child as Control).texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST

func _apply_chrome_roles() -> void:
	# Scene geometry is authored separately from the fixed gameplay palette.
	for path: String in ["WeaponIconBg", "RoundBackdrop"]:
		var card: Panel = get_node_or_null(path) as Panel
		if card != null:
			card.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BORDER))
	var colors: Dictionary = {
		"Vitals/HealthBar": MenuTheme.DANGER,
		"Vitals/ArmorBar": MenuTheme.CYAN,
		"Vitals/HealthBarBack": MenuTheme.INK,
		"Vitals/ArmorBarBack": MenuTheme.INK,
		# Preserve the existing effective opacity until the comfort-controls pass.
		"DamageFlash": MenuTheme.alpha(MenuTheme.DANGER, 0.0),
		"SpawnFlash": MenuTheme.alpha(MenuTheme.EMBER, 0.0),
		"StreakFlash": MenuTheme.alpha(MenuTheme.EMBER, 0.0),
		"WarmupTv/Veil": MenuTheme.alpha(MenuTheme.INK, 0.78),
		"WarmupTv/EmberBarTop": MenuTheme.EMBER,
		"WarmupTv/EmberBarBottom": MenuTheme.EMBER,
	}
	for path: String in colors:
		var rect: ColorRect = get_node_or_null(path) as ColorRect
		if rect != null:
			rect.color = colors[path]
	for part: Node in $Crosshair.get_children():
		if part is ColorRect:
			(part as ColorRect).color = MenuTheme.INK if str(part.name).ends_with("Edge") else MenuTheme.BONE
	# Numerals keep the display face; every word card is the pixel type.
	var numeral_sizes: Dictionary = {
		"Vitals/HealthValue": MenuTheme.DISPLAY_MEDIUM,
		"Vitals/ArmorValue": MenuTheme.DISPLAY_MEDIUM,
	}
	for path: String in numeral_sizes:
		var label: Label = get_node_or_null(path) as Label
		if label != null:
			MenuTheme.numeral(label, numeral_sizes[path])
	# Word cards: the warm-up title and countdown at the large pixel size; the
	# round and result card at 32, because it carries several wrapped lines.
	var card_sizes: Dictionary = {
		"RoundMessage": 32,
		"WarmupTv/Center/MapTitle": MenuTheme.LARGE,
		"WarmupTv/Center/Countdown": MenuTheme.LARGE,
	}
	for path: String in card_sizes:
		var label: Label = get_node_or_null(path) as Label
		if label != null:
			MenuTheme.pixel_text(label, card_sizes[path], label.get_theme_color("font_color"), 4)
	# Pixel type is drawn in capitals everywhere on the HUD, names included.
	for node: Node in find_children("*", "Label", true, false):
		(node as Label).uppercase = true
	$Vitals/ArmorValue.add_theme_color_override("font_color", MenuTheme.CYAN)
	round_label.add_theme_color_override("font_color", MenuTheme.EMBER)

func _bind_warmup_tv() -> void:
	if warmup_tv == null:
		warmup_tv = get_node_or_null("WarmupTv")
	if warmup_tv == null:
		return
	warmup_tv_veil = warmup_tv.get_node_or_null("Veil")
	var center = warmup_tv.get_node_or_null("Center")
	if center:
		warmup_tv_league = center.get_node_or_null("LeagueLabel")
		warmup_tv_map = center.get_node_or_null("MapTitle")
		warmup_tv_countdown = center.get_node_or_null("Countdown")
		warmup_tv_roster = center.get_node_or_null("RosterChips")
		warmup_tv_host = center.get_node_or_null("HostLine")
	warmup_tv.visible = false
	warmup_tv_active = false


func _ensure_map_chip_label() -> void:
	# Bottom-left map chip must show Snapshot map_name (Central Parking), never the
	# static Hangar Candy brand texture strangers read as the map name.
	if map_chip_label != null and is_instance_valid(map_chip_label):
		return
	map_chip_label = Label.new()
	map_chip_label.name = "MapChipLabel"
	map_chip_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	map_chip_label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	map_chip_label.add_theme_color_override("font_color", MenuTheme.BONE)
	map_chip_label.add_theme_color_override("font_outline_color", MenuTheme.INK)
	map_chip_label.add_theme_constant_override("outline_size", 4)
	map_chip_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_LEFT
	map_chip_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	map_chip_label.anchor_top = 1.0
	map_chip_label.anchor_bottom = 1.0
	map_chip_label.anchor_left = 0.0
	map_chip_label.anchor_right = 0.0
	map_chip_label.offset_left = 16.0
	map_chip_label.offset_top = -72.0
	map_chip_label.offset_right = 280.0
	map_chip_label.offset_bottom = -16.0
	map_chip_label.grow_vertical = Control.GROW_DIRECTION_BEGIN
	add_child(map_chip_label)
	_refresh_map_chip_badge()


## The rule set from `map_info`. Empty clears the chip and the sides.
func set_match_rules(rules: Dictionary, new_map: bool = true) -> void:
	match_rules = rules
	if not new_map:
		_refresh_mode_label()
		_refresh_mode_chip()
		return
	score_subject.clear()
	result_subject = ""
	# A MapInfo handoff cannot lend the new venue old objective or clock facts.
	round_clock_known = false
	round_seconds = 0
	round_target = 0
	episode_id = ""
	episode_title = ""
	episode_objective = ""
	episode_progress = ""
	episode_phase = ""
	episode_title_shown = false
	pressure_id = ""
	team_score_text = ""
	_clear_standings()
	board_id = ""
	board_name = ""
	viewer_team = ""
	flag_status_text = ""
	sabotage_line = ""
	sabotage_score = {}
	own_lives = -1
	board_sides = {}
	board_round_wins = {}
	board_mvp = ""
	_show_use_plate("")
	if sabotage_hud != null:
		sabotage_hud.hide_all()
	if grenade_warning != null:
		grenade_warning.reset()
	hide_clutch()
	set_followed_weapon("", "")
	if spectator_panel != null:
		spectator_panel.clear()
	_refresh_mode_label()
	_refresh_mode_chip()
	update_scoreboard()

func set_campaign(active: bool) -> void:
	if campaign_context == active:
		return
	campaign_context = active
	combat_feed.set_campaign(active)
	_refresh_mode_label()
	_refresh_mode_chip()

func set_score_subject(id: String) -> void:
	if score_subject.subject_id == id:
		return
	score_subject.select(id)
	_refresh_mode_chip()


func sabotage() -> bool:
	return match_rules.get("mode", "") == "sabotage"


## One snapshot of a Sabotage round. Only the single line is text; the rest
## is drawn by the Sabotage widgets.
func set_sabotage_state(state: Dictionary, viewer_team: String, charge_ticks: int, progress_owner: bool, carried: bool, prompt: String = "") -> void:
	if not sabotage():
		_show_use_plate("")
		return
	_show_use_plate(prompt)
	var line: String = SabotageState.hud_line(state, viewer_team, InputGlyphs.plain(prompt) if not prompt.is_empty() else "")
	if sabotage_hud != null:
		sabotage_hud.apply(state, charge_ticks, progress_owner, carried)
	var score: Variant = state.get("score")
	if score is Dictionary and score != sabotage_score:
		sabotage_score = (score as Dictionary).duplicate()
		_set_board_sides(sabotage_score, "HUD_BOARD_UNIT_ROUNDS")
		update_scoreboard()
	if line == sabotage_line:
		return
	sabotage_line = line
	_refresh_mode_chip()


## The podium between rounds, from the snapshot's `podium` block: a Duel's
## series for everyone, and for a seated fighter the ready-up for one more
## round (fire to press, then how many the room still waits on). `my_id` is
## empty for a spectator. Absent mid-round, which clears it.
func show_podium(podium: Variant, my_id: String, queue: Variant = [], my_place: int = 0, duel_room: bool = false, bests: Array[Dictionary] = []) -> void:
	var lines: PackedStringArray = []
	lines.append_array(duel_queue_lines(queue, my_place, duel_room and my_id.is_empty(), podium is Dictionary))
	# A story or a map vote: the board carries the whole podium, the Duel
	# line included, and the plate steps aside.
	if PodiumBoard.wants(podium):
		_ensure_podium_board()
		podium_board.present(PodiumBoard.lines(podium, my_id, bests, InputDevice.is_gamepad(), lines))
		lines.clear()
		podium = null
	elif podium_board != null:
		podium_board.present([] as Array[Dictionary])
	if podium is Dictionary:
		var data: Dictionary = podium
		var voters: int = int(data["voters"]) if data.get("voters") is int or data.get("voters") is float else 0
		var ready: Array = data["again"] if data.get("again") is Array else []
		var duel: Variant = data.get("duel")
		if duel is Array and (duel as Array).size() == 2 and duel[0] is Dictionary and duel[1] is Dictionary:
			lines.append(tr("HUD_DUEL_SERIES").format({
				"a": LocalExceptionSettings.prompt_label(duel[0].get("name", "?"), 64), "a_wins": int(duel[0].get("wins", 0)),
				"b": LocalExceptionSettings.prompt_label(duel[1].get("name", "?"), 64), "b_wins": int(duel[1].get("wins", 0)),
			}))
		if voters > 0 and not my_id.is_empty():
			if ready.has(my_id):
				var waiting: int = maxi(voters - ready.size(), 0)
				lines.append(tr("HUD_AGAIN_READY").format({"waiting": waiting}) if waiting > 0 else tr("HUD_AGAIN_GO"))
			else:
				lines.append(tr("HUD_AGAIN_PROMPT").format({"ready": ready.size(), "voters": voters}))
	var template: String = "\n".join(lines)
	if template.is_empty():
		if not _podium_template.is_empty() and _use_template == _podium_template:
			_show_use_plate("")
		_podium_template = ""
		return
	_podium_template = template
	var widest: float = 0.0
	for line: String in lines:
		widest = maxf(widest, MenuTheme.FONT.get_string_size(InputGlyphs.plain(line), HORIZONTAL_ALIGNMENT_LEFT, -1, MenuTheme.BODY).x)
	# A key glyph is drawn wider than its plain name.
	_show_use_plate(template, widest + 64.0)


func _ensure_podium_board() -> void:
	if podium_board != null:
		return
	podium_board = PodiumBoard.new()
	podium_board.name = "PodiumBoard"
	add_child(podium_board)


## The Duel queue (`duel_queue`, capability 59), seen by the room: who takes
## the next open seat. A watcher also sees their own place (`my_place`,
## from the server's private `queue_place`, since names can repeat) and the
## key that joins or leaves the line. A fighter sees the line only on the
## podium.
static func duel_queue_lines(queue: Variant, my_place: int, watching: bool, podium: bool) -> PackedStringArray:
	var lines: PackedStringArray = []
	var names: Array[String] = []
	if queue is Array:
		for entry: Variant in queue:
			if entry is String and not (entry as String).is_empty() and names.size() < 16:
				names.append(LocalExceptionSettings.prompt_label(entry, 64))
	if not watching and not podium:
		return lines
	if not names.is_empty():
		var shown: Array[String] = []
		for index: int in mini(names.size(), 3):
			shown.append(names[index])
		var more: int = names.size() - shown.size()
		lines.append(TranslationServer.translate("HUD_DUEL_NEXT_UP").format({"names": ", ".join(shown)}) + (TranslationServer.translate("HUD_DUEL_NEXT_MORE").format({"more": more}) if more > 0 else ""))
	if watching:
		if my_place > 0:
			lines.append(TranslationServer.translate("HUD_DUEL_IN_LINE").format({"place": my_place, "count": maxi(names.size(), my_place)}))
		else:
			lines.append(TranslationServer.translate("HUD_DUEL_QUEUE_PROMPT"))
	return lines


## Plant and defuse name the held Use key under the crosshair. The score line
## keeps the same words.
func _show_use_plate(template: String, min_width: float = 0.0) -> void:
	_use_plate_floor = min_width
	if template.is_empty():
		_use_template = ""
		if _use_plate != null:
			_use_label.clear()
			_use_plate.visible = false
		return
	if template == _use_template and _use_revision == InputDevice.revision and _use_plate != null:
		return
	_use_template = template
	_use_revision = InputDevice.revision
	_ensure_use_plate()
	InputGlyphs.render(_use_label, template, 48, true)
	_use_plate.visible = true
	_place_use_plate()


func _ensure_use_plate() -> void:
	if _use_plate != null:
		return
	_use_plate = PanelContainer.new()
	_use_plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_use_plate.visible = false
	_use_plate.add_theme_stylebox_override("panel", MenuTheme.panel(MenuTheme.INK, MenuTheme.BONE))
	add_child(_use_plate)
	_use_label = RichTextLabel.new()
	_use_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_use_label.fit_content = true
	_use_label.scroll_active = false
	_use_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_use_label.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_use_label.add_theme_font_override("normal_font", MenuTheme.FONT)
	_use_label.add_theme_font_size_override("normal_font_size", MenuTheme.BODY)
	_use_label.add_theme_color_override("default_color", MenuTheme.BONE)
	_use_label.add_theme_color_override("font_outline_color", MenuTheme.INK)
	_use_label.add_theme_constant_override("outline_size", 4)
	_use_plate.add_child(_use_label)


func _place_use_plate() -> void:
	if _use_plate == null or not _use_plate.visible:
		return
	var viewport_node: Viewport = get_viewport()
	if viewport_node == null:
		return
	var viewport: Vector2 = viewport_node.get_visible_rect().size
	if viewport.x < 1.0:
		return
	var text_size: Vector2 = _use_label.get_minimum_size()
	var inner: float = minf(maxf(maxf(text_size.x, 220.0), _use_plate_floor), viewport.x * 0.72)
	_use_label.custom_minimum_size = Vector2(inner, 0.0)
	_use_plate.reset_size()
	var plate: Vector2 = _use_plate.get_combined_minimum_size()
	if plate.x < 8.0:
		plate.x = inner + 32.0
	if plate.y < 8.0:
		plate.y = maxf(text_size.y, 36.0) + 16.0
	_use_plate.size = plate
	_use_plate.position = Vector2((viewport.x - plate.x) * 0.5, viewport.y * 0.5 + 40.0)


## The round card for a decided Sabotage round, on the opaque backing.
func show_sabotage_result(card: String, host_line: String) -> void:
	host_duck(4.0, true)
	if host_line != "":
		sticky_host_line = host_line
		host_line_seen = true
	if card.is_empty() or round_message == null:
		return
	_show_round_banner(card, 4.5, true)
	if stamp_card != null:
		var stamp_col: Color = MenuTheme.EMBER
		# The winning side's own colour, never bone, which no side wears.
		if card.find("UNION") != -1:
			stamp_col = MatchRules.team_label_color("union")
		elif card.find("FREE") != -1 or card.find("COALITION") != -1:
			stamp_col = MatchRules.team_label_color("coalition")
		stamp_card.trigger_stamp(round_message, stamp_col, reduced_motion)


## A short centred notice: the side swap, or that a round goes live.
func show_sabotage_notice(text: String, seconds: float) -> void:
	if text.is_empty() or round_message == null:
		return
	_show_round_banner(text, seconds, true)


## Side frags from a snapshot. Ignored outside a team mode.
func set_team_scores(scores: Variant) -> void:
	if match_rules.get("mode", "") == "ctf" or sabotage():
		return
	if MatchRules.teams(match_rules):
		_set_board_sides(scores, "HUD_BOARD_UNIT_TICKETS" if match_rules.get("mode", "") == "conquest" else "HUD_BOARD_UNIT_FRAGS")
	var line: String = MatchRules.team_score_line(scores) if MatchRules.teams(match_rules) else ""
	if line == team_score_text:
		return
	team_score_text = line
	_refresh_mode_chip()
	update_scoreboard()


func set_ctf_state(flags: Variant, scores: Variant, limit: Variant, players: Array, viewer_id: String = "") -> void:
	if match_rules.get("mode", "") != "ctf" or not flags is Array or not scores is Dictionary:
		if flag_status_text != "":
			flag_status_text = ""
			_refresh_mode_chip()
			update_scoreboard()
		return
	var names: Dictionary = {}
	var viewer_position: Array = []
	var viewer_team: String = ""
	for player: Variant in players:
		if player is Dictionary:
			var shown: String = LocalExceptionSettings.one_line(player.get("name", ""), 64)
			names[str(player.get("id", ""))] = "?" if shown.is_empty() else shown
			if str(player.get("id", "")) == viewer_id:
				viewer_position = [player.get("x", 0.0), player.get("y", 0.0), player.get("z", 0.0)]
				viewer_team = MatchRules.valid_team(player.get("team"))
	var carrying: bool = false
	if viewer_id != "":
		for flag: Variant in flags:
			if flag is Dictionary and str(flag.get("status", "")) == "carried" and str(flag.get("carrier", "")) == viewer_id:
				carrying = true
				break
	_set_board_sides(scores, "HUD_BOARD_UNIT_CAPTURES")
	var line: String = tr("FLAG_CAPTURE_SCORE_LINE").format({
		"union": int(scores["union"]), "coalition": int(scores["coalition"]), "limit": int(limit),
	})
	var states: Array[String] = []
	for flag: Variant in flags:
		states.append(FlagState.status_text(flag, viewer_id, viewer_team, viewer_position, names, carrying))
	var status: String = tr("FLAG_STATUS_ROWS").format({"union": states[0], "coalition": states[1]})
	if line == team_score_text and status == flag_status_text:
		return
	team_score_text = line
	flag_status_text = status
	_refresh_mode_chip()
	update_scoreboard()


## The local fighter's lives, or -1 when unlimited or not playing.
func set_own_lives(lives: int) -> void:
	var shown: int = lives if int(match_rules.get("lives", 0)) > 0 else -1
	if shown == own_lives:
		return
	own_lives = shown
	_refresh_mode_chip()


func _refresh_mode_chip() -> void:
	if mode_chip_label == null:
		return
	var lines: PackedStringArray = []
	if campaign_context or (match_rules.is_empty() and episode_title.is_empty()):
		mode_chip_label.text = ""
		mode_chip_label.hide()
		return
	if not episode_title.is_empty():
		lines.append(episode_title.to_upper())
		for line: String in [episode_objective, episode_progress]:
			if not line.is_empty():
				lines.append(line)
	if sabotage():
		# One line of HUD text in Sabotage; everything else is a picture.
		if sabotage_line != "":
			lines.append(sabotage_line)
	else:
		var clock: String = "%d:%02d" % [maxi(0, round_seconds) / 60, maxi(0, round_seconds) % 60]
		var score_line: String = ""
		if round_chrome_state == "Ended":
			if match_rules.get("mode", "") in ["ctf", "tdm"] and not team_score_text.is_empty():
				lines.append(team_score_text)
			score_line = result_subject
		elif match_rules.get("mode", "") == "ffa":
			score_line = score_subject.text()
			if round_target > 0:
				score_line += (" // " if not score_line.is_empty() else "") + tr("HUD_FIRST_TO").format({"target": round_target})
		elif match_rules.get("mode", "") == "tdm":
			score_line = team_score_text
			if round_target > 0:
				score_line += " // " + tr("HUD_FIRST_TO").format({"target": round_target})
		elif match_rules.get("mode", "") == "ctf":
			score_line = team_score_text
		if round_clock_known:
			score_line += (" // " if not score_line.is_empty() else "") + clock
		if not score_line.is_empty():
			lines.append(score_line)
	# The clock stopped level: the rule change is a fact, shown whatever the
	# announcer setting says.
	if sudden_death and round_chrome_state == "Active":
		lines.append(tr("HUD_SUDDEN_DEATH_ROUND" if sabotage() else "HUD_SUDDEN_DEATH"))
	if pressure_id == "compliance_drone":
		lines.append(tr("HUD_PRESSURE_DRONE"))
	elif pressure_id == "compliance":
		lines.append(tr("HUD_PRESSURE_LANES"))
	var chip: String = MatchRules.modifier_text(match_rules)
	if chip != "":
		lines.append(chip)
	if flag_status_text != "":
		lines.append(flag_status_text)
	if own_lives > 0:
		lines.append(tr("HUD_LIVES").format({"count": own_lives}))
	elif own_lives == 0:
		lines.append(tr("HUD_OUT_OF_LIVES"))
	mode_chip_label.text = "\n".join(lines)
	mode_chip_label.visible = not lines.is_empty()
	if regions != null:
		regions.layout()


## A Host beat from a `host_reaction` event, in the Host's corner voice.
## Captions keep the names. A big moment lowers the radio; a text-only
## caption does not, and Big moments only drops it.
func show_host_reaction(data: Dictionary) -> void:
	var line: String = MatchRules.reaction_line(data)
	var big: bool = MatchRules.reaction_big(data)
	if line.is_empty() or not announcer_allows(big):
		return
	combat_feed.push(line, MenuTheme.EMBER, 2.0 if big else 0.0)


func show_flag_event(data: Dictionary) -> void:
	var kind: Variant = data.get("kind")
	var flag: String = MatchRules.valid_team(data.get("flag"))
	if not kind is String or not ["taken", "dropped", "returned", "captured"].has(kind) or flag == "":
		return
	var key: String = "FLAG_EVENT_" + kind.to_upper()
	var line: String = tr(key).format({
		"player": str(data.get("player", "")).to_upper(),
		"flag": MatchRules.team_short(flag),
	})
	objective_call.push(line)


func _refresh_map_chip_badge() -> void:
	_ensure_map_chip_label()
	if map_chip_label:
		map_chip_label.text = map_label.to_upper()
		# The venue, in the corner the vitals now own. A player behind a gun
		# knows which map they are on; a spectator tuning in does not, so the
		# chip belongs to the spectator view and to the round bumper.
		map_chip_label.visible = map_label != "" and client_mode == "SPECTATING"


func set_status(text: String):
	if status_label:
		status_label.text = "Status: " + LocalExceptionSettings.one_line(text, 400)

func set_league_identity(mode_name: String, playlist: String):
	if (mode_name.is_empty() or mode_name == league_mode_name) and (playlist.is_empty() or playlist == league_playlist):
		return
	if mode_name != "":
		league_mode_name = mode_name
	if playlist != "":
		league_playlist = playlist
	_refresh_mode_label()
	update_scoreboard()

func set_map_name(name: String):
	var shown: String = LocalExceptionSettings.one_line(name, 80)
	if shown.is_empty() or shown == map_label:
		return
	map_label = shown
	_refresh_map_chip_badge()
	_refresh_mode_label()

func set_pressure(pressure: String):
	if pressure == pressure_id:
		return
	pressure_id = pressure
	_refresh_mode_label()

## Show the legend again from now, as on a first join: the play legend for a
## fighter, the watch legend for a spectator. Tour captures use it after an
## ordinary join has kept the status bar clear.
func replay_controls_hint() -> void:
	mode_entered_ms = Time.get_ticks_msec()
	if client_mode == "PLAYING":
		_play_hint_ms = mode_entered_ms
	_refresh_mode_label()

func set_mode(mode: String):
	var entered: bool = mode != client_mode
	if entered:
		mode_entered_ms = Time.get_ticks_msec()
	client_mode = mode
	if entered and mode == "PLAYING" and controls_hint_pending:
		# Shown once per install; later joins and respawns stay clean.
		_play_hint_ms = mode_entered_ms
		controls_hint_pending = false
		controls_hint_shown.emit()
	_refresh_mode_label()
	_refresh_telemetry_lines()
	_refresh_map_chip_badge()

## Connection status, wall clock, and head count are for whoever is debugging
## the client, not for anybody looking at the game. The round line already
## carries the clock and the scoreboard already carries the head count, so
## these three lines are three copies of nothing wherever they appear.
##
## They used to be hidden only while playing, which meant a spectator opened on
## "Status: Connected to server / Time: 16s / Fighters: 3" stacked above five
## more chips. Watching a match is not debugging one.
func _refresh_telemetry_lines() -> void:
	for node in [status_label, tick_label, player_count_label]:
		if node:
			node.visible = debug_telemetry

func _client_mode_label() -> String:
	match client_mode:
		"PLAYING":
			return tr("HUD_CLIENT_PLAYING")
		"SPECTATING":
			return tr("HUD_CLIENT_SPECTATING")
		"CAMPAIGN":
			return tr("HUD_MODE_CAMPAIGN")
		_:
			return client_mode

func _round_state_label() -> String:
	match round_chrome_state.to_upper():
		"WARMUP":
			return tr("HUD_STATE_WARMUP")
		"ACTIVE":
			return tr("HUD_STATE_ACTIVE")
		"ENDED", "ROUNDEND", "ROUND_END":
			return tr("HUD_STATE_ROUND_END")
		_:
			return round_chrome_state.to_upper()

func _refresh_mode_label():
	if not mode_label:
		return
	mode_label.text = MatchRules.mode_text(match_rules)
	if campaign_context:
		mode_label.text = tr("HUD_MODE_CAMPAIGN")
	elif mode_label.text.is_empty():
		mode_label.text = tr("HUD_MODE_SOLO_BROADCAST") if not episode_title.is_empty() else _client_mode_label()
	round_label.text = _client_mode_label() + " // " + _round_state_label()
	_controls_revision = InputDevice.revision
	var watching: bool = client_mode == "SPECTATING"
	_controls_visible = Time.get_ticks_msec() - mode_entered_ms < CONTROLS_HINT_MS \
		and (watching or (client_mode == "PLAYING" and _play_hint_ms == mode_entered_ms))
	if regions != null:
		var legend: String = "HUD_CONTROLS_WATCH" if watching else ("HUD_CONTROLS_WALK" if walk_only else "HUD_CONTROLS_PLAY")
		regions.hints.text = legend_line(InputGlyphs.plain(tr(legend))) if _controls_visible else ""
	_refresh_mode_chip()

## The legend is key and word pairs separated by wide gaps. The corner panel
## is narrow, so let it wrap only between pairs: a lone "]" at the end of one
## line with "weapon" on the next reads as two broken hints.
static func legend_line(plain: String) -> String:
	var pairs: PackedStringArray = plain.split("   ", false)
	for index: int in range(pairs.size()):
		var pair: String = pairs[index].strip_edges()
		# A pad's Menu button opening the menu reads "MENU", not "MENU MENU".
		var words: PackedStringArray = pair.split(" ", false)
		if words.size() == 2 and words[0].to_lower() == words[1].to_lower():
			pair = words[0]
		pairs[index] = pair.replace(" ", " ").replace("-", "‑")
	return "   ".join(pairs)

func set_tick(tick: int):
	if tick_label:
		var seconds = tick / 20
		tick_label.text = "Time: " + str(seconds) + "s"

func set_round_info(state: String, time_left: Variant, frag_limit: int, level_clock: bool = false):
	sudden_death = level_clock and state == "Active"
	# Retained state also clears the card after a late join or recorded replay,
	# where the separate RoundStart notice may not have been observed.
	if state != "Warmup" and warmup_tv_active:
		hide_warmup_tv()
	# The podium keeps the round's final rows; a new round starts its own.
	if round_chrome_state == "Ended" and state != "Ended":
		_clear_standings()
	if state == "Warmup" and round_chrome_state != "Warmup":
		score_subject.clear()
		result_subject = ""
		objective_call.clear()
		_conquest_owners.clear()
	round_chrome_state = state
	if state != "Ended":
		board_mvp = ""
	round_clock_known = (time_left is int or time_left is float) and is_finite(float(time_left)) and float(time_left) >= 0.0
	round_seconds = int(time_left) if round_clock_known else 0
	round_target = frag_limit
	_refresh_map_chip_badge()
	_refresh_mode_label()

func set_player_count(count: int):
	if player_count_label:
		player_count_label.text = "Fighters: " + str(count)

const HUD_SCOREBOARD_ROWS: int = 4

func set_board_name(value: String) -> void:
	# Explicit compatibility input only. Live callers supply participant IDs.
	board_id = ""
	board_name = value

func set_viewer_context(local_id: String, side: String) -> void:
	board_id = local_id
	board_name = ""
	viewer_team = MatchRules.valid_team(side)

func _board_own(row: Dictionary) -> bool:
	if not board_id.is_empty():
		return row.get("id", "") == board_id
	if board_name.is_empty() or row.get("name") != board_name:
		return false
	var matches: int = 0
	for candidate: Dictionary in _standings:
		if candidate.get("name") == board_name:
			matches += 1
	return matches == 1

func _score_rows() -> Array:
	return _standings

func _board_line() -> String:
	var board_score: String = tr("FLAG_FRAGS_BOARD_LABEL") if match_rules.get("mode", "") == "ctf" else team_score_text
	if sabotage():
		# Shown only while the scoreboard key is held: rounds first, then frags.
		board_score = tr("SABOTAGE_ROUND_SCORE").format({
			"union": int(sabotage_score.get("union", 0)),
			"coalition": int(sabotage_score.get("coalition", 0)),
		})
	return board_score

## Every fighter, for the board held on Tab, as text. The corner list stays
## four rows.
func leaderboard_text() -> String:
	return ScoreboardPlate.board_text(_score_rows(), _board_line(), _board_own, board_context())

## What the board needs beyond the rows: the mode, the sides' header facts,
## the round's MVP and the viewer's head-to-head book.
func board_context() -> Dictionary:
	var sides: Dictionary = {}
	for side: String in MatchRules.TEAMS:
		var facts: Dictionary = (board_sides.get(side, {}) as Dictionary).duplicate()
		if not sabotage() and int(board_round_wins.get(side, 0)) > 0:
			facts["rounds"] = int(board_round_wins[side])
		sides[side] = facts
	# A watcher's followed side colours rows as mates and foes, but only a
	# seated fighter owns a side: it leads the board and is marked theirs.
	return {"line": _board_line(), "mode": str(match_rules.get("mode", "")), "teams": MatchRules.teams(match_rules),
		"viewer_team": viewer_team, "own_team": viewer_team if not board_id.is_empty() else "", "sides": sides, "mvp": board_mvp, "rivals": board_rivals}

## A side's header total from validated side counts: frags, tickets,
## captures or (Sabotage) rounds won.
func _set_board_sides(scores: Variant, unit: String) -> void:
	var next: Dictionary = {}
	if scores is Dictionary:
		for side: String in MatchRules.TEAMS:
			var count: int = MatchRules._count((scores as Dictionary).get(side))
			if count >= 0:
				next[side] = {"total": count, "unit": unit}
	board_sides = next

## A round result named a winning side: one more round won this session.
func note_round_winner(team: Variant) -> void:
	var side: String = MatchRules.valid_team(team)
	if not side.is_empty():
		board_round_wins[side] = int(board_round_wins.get(side, 0)) + 1

## The podium's story names the viewer's book this session; it is kept for
## the board until the next podium replaces it.
func observe_board_story(podium: Variant, my_id: String) -> void:
	if podium is Dictionary and (podium as Dictionary).get("story") is Array:
		board_rivals = ScoreboardPlate.rivals_from_story(podium["story"], my_id)

func _ensure_leaderboard() -> void:
	if _leaderboard != null:
		return
	_leaderboard = ScoreboardPlate.new()
	_leaderboard_scroll = _leaderboard.scroll
	_leaderboard_rows = _leaderboard.rows
	_leaderboard_hint = _leaderboard.hint
	add_child(_leaderboard)

func set_leaderboard_open(open: bool) -> void:
	_ensure_leaderboard()
	if not open:
		_leaderboard.visible = false
		return
	var opening: bool = not _leaderboard.visible
	if opening:
		_leaderboard_scroll.scroll_vertical = 0
	var old_key: Array = _leaderboard_key
	_refresh_leaderboard_rows()
	_leaderboard.visible = true
	_place_leaderboard()
	var view: Vector2 = get_viewport().get_visible_rect().size
	if opening or old_key != _leaderboard_key or view != _leaderboard_layout_view:
		_leaderboard_layout_view = view
		_leaderboard_layout_generation += 1
		_settle_leaderboard.call_deferred(_leaderboard_layout_generation)

func _settle_leaderboard(generation: int, turns: int = 2) -> void:
	# Wrapped rows and the scrollbar settle after container layout. Bound this
	# follow-up rather than rebuilding rows or restarting scroll every frame.
	if generation != _leaderboard_layout_generation or not is_inside_tree() or not _leaderboard.visible:
		return
	_place_leaderboard()
	if turns > 1:
		# Bound Node callbacks disconnect on retirement. A coroutine could
		# resume on a freed HUD during a scene change.
		get_tree().process_frame.connect(_settle_leaderboard.bind(generation, turns - 1), CONNECT_ONE_SHOT)

func _refresh_leaderboard_rows() -> void:
	if _leaderboard.refresh(_standings, _standings_revision, _board_own, board_context(), [board_id, board_name]):
		_leaderboard_key = _leaderboard._key

func _place_leaderboard() -> void:
	var view: Vector2 = get_viewport().get_visible_rect().size
	# A watcher's booth strip expands over the board's top; the board opens below it.
	var top: float = 16.0
	if spectator_panel != null and spectator_panel.visible:
		top = spectator_panel.position.y + spectator_panel.size.y + 12.0
	# The result card stays readable: a board held on the podium opens under
	# it while there is room for most of a page, and over it otherwise.
	if round_message != null and round_message.visible and round_backdrop != null and round_backdrop.visible:
		var below: float = round_backdrop.get_global_rect().end.y + 12.0
		if view.y - below >= view.y * 0.4:
			top = maxf(top, below)
	var page: Vector2i = _leaderboard.page()
	var template: String = tr("HUD_BOARD_HOLD")
	if page.y > 1:
		template += "     " + tr("HUD_BOARD_PAGE").format({"at": page.x, "pages": page.y})
	_leaderboard.set_hint(template)
	_leaderboard.place(view, top, not ScoreboardPlate.objective_columns(str(match_rules.get("mode", ""))).is_empty())

## The existing weapon-cycle bindings browse a held board on keys, wheel or pad.
## Route this before equipment/seat input so browsing cannot change either.
func handle_leaderboard_input(event: InputEvent) -> bool:
	if not Input.is_action_pressed("scoreboard"):
		return false
	var direction: int = 0
	if event.is_action_pressed("weapon_next"):
		direction = 1
	elif event.is_action_pressed("weapon_prev"):
		direction = -1
	if direction == 0:
		return false
	if event is InputEventMouseButton:
		if event.button_index == MOUSE_BUTTON_WHEEL_UP:
			direction = -1
		elif event.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			direction = 1
	set_leaderboard_open(true)
	# Keys and bumpers turn a page of whole rows; a wheel notch moves three rows.
	var step: int = _leaderboard.page_step()
	if event is InputEventMouseButton:
		step = int(MenuTheme.FONT.get_height(MenuTheme.BODY) + 8.0 + ScoreboardPlate.ROW_GAP) * 3
	_leaderboard_scroll.scroll_vertical += direction * step
	_place_leaderboard()
	return true

func update_scoreboard():
	if not scoreboard:
		return
	var sorted_scores: Array = _score_rows()
	# No headers. The league and the playlist are already the first line of
	# the panel, so repeating them above the names was two more lines saying
	# what the player had just read. A team mode leads with the side score,
	# and each row carries its side's chip.
	# Four names, not the whole roster. Eight ran the panel off the bottom of
	# the window, which the first visual QA tour caught, and a standing HUD is
	# for who is winning. Hold Tab for every fighter.
	var text: String = MatchRules.scoreboard_text(sorted_scores, {}, _board_line(), HUD_SCOREBOARD_ROWS)
	scoreboard.text = text if len(sorted_scores) > 0 or team_score_text != "" else tr("HUD_BOARD_EMPTY")

func _short_behavior(behavior: String) -> String:
	return StanceChipScript.short(behavior)

func _clear_standings() -> void:
	_standings.clear()
	_board_absent.clear()
	_board_min_deaths.clear()
	_board_listed.clear()
	_standings_revision += 1

func sync_scores_from_players(player_list: Array):
	score_subject.observe(player_list)
	var next: Array[Dictionary] = []
	for player_data: Variant in player_list.slice(0, ActorState.MAX_PLAYERS):
		if not player_data is Dictionary:
			continue
		var identity: Variant = player_data.get("id")
		var behavior: Variant = player_data.get("behavior")
		next.append({
			"id": identity if identity is String and identity.length() <= 64 else "",
			"name": FragFeed._name(player_data.get("name")), "team": MatchRules.valid_team(player_data.get("team")),
			"kills": int(player_data.get("score", 0)),
			"chip": " [" + _short_behavior(behavior) + "]" if behavior is String else "",
			"deaths": int(player_data.get("deaths", 0)),
			"attacks": int(player_data.get("attacks", 0)),
			"connects": int(player_data.get("connects", 0)),
			"heads": int(player_data.get("heads", 0)),
			"damage": int(player_data.get("damage", 0)),
			"ping": _board_ping(player_data.get("ping")),
		}.merged(_board_objective(player_data.get("objective"))))
	# The snapshot omits a body between death and respawn; the board does not.
	var now: int = Time.get_ticks_msec()
	var listed: Dictionary = {}
	for row: Dictionary in next:
		listed[row.id] = true
	_board_listed = listed
	for row: Dictionary in _standings:
		if not str(row.id).is_empty() and not listed.has(row.id) and not _board_absent.has(row.id):
			_board_absent[row.id] = {"row": row, "since": now}
	for id: Variant in _board_absent.keys():
		var absent: Dictionary = _board_absent[id]
		if listed.has(id) or (round_chrome_state != "Ended" and now - int(absent.since) > BOARD_ABSENCE_MS):
			_board_absent.erase(id)
		else:
			next.append(absent.row)
	for row: Dictionary in next:
		var floor_deaths: int = int(_board_min_deaths.get(row.id, -1))
		if floor_deaths < 0:
			continue
		if int(row.deaths) >= floor_deaths and listed.has(row.id):
			_board_min_deaths.erase(row.id)
		row.deaths = maxi(int(row.deaths), floor_deaths)
	next.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		if a.kills != b.kills: return int(a.kills) > int(b.kills)
		if a.name != b.name: return str(a.name) < str(b.name)
		return str(a.id) < str(b.id))
	if next != _standings:
		_standings = next
		_standings_revision += 1
	leader_name = ""
	if not next.is_empty() and int(next[0].kills) > 0:
		leader_name = str(next[0].name) + " (" + str(next[0].kills) + ")"
	update_scoreboard()
	_refresh_mode_chip()

## The server's objective credits for a standings row: plants, defuses,
## captures and returns, each zero when absent or malformed.
static func _board_objective(value: Variant) -> Dictionary:
	var out: Dictionary = {"plants": 0, "defuses": 0, "captures": 0, "returns": 0}
	if not value is Dictionary:
		return out
	for key: String in out.keys():
		if EquipmentState.integer((value as Dictionary).get(key), 1000000):
			out[key] = int(value[key])
	return out

## The measured round trip for the board, or -1 when the server has none.
static func _board_ping(value: Variant) -> int:
	return int(value) if EquipmentState.integer(value, 999) else -1

func set_ghost_rival(rival: String):
	ghost_rival = rival


func set_episode_chrome(ep_id: String, title: String, objective: String, progress: String, phase: String):
	# Solo Broadcast face: title + objective chip. Silly booth, not wiki.
	var prev_progress = episode_progress
	episode_id = ep_id
	episode_title = LocalExceptionSettings.one_line(title, 80)
	episode_objective = LocalExceptionSettings.one_line(objective, 400)
	episode_progress = LocalExceptionSettings.one_line(progress, 400)
	episode_phase = phase
	_refresh_mode_label()
	if episode_title != "" and not episode_title_shown and round_message:
		episode_title_shown = true
		show_episode_title_card(episode_title, episode_objective)
	# Host-per-NODS-tick: flash when progress advances under nods phase.
	# Skip empty first paint (join / cold open) and jammer+ handoff.
	if phase == "nods" and episode_progress != "" and prev_progress != "" and episode_progress != prev_progress:
		show_nods_tick(episode_progress, sticky_host_line)

func show_episode_title_card(title: String, objective: String = ""):
	if not round_message:
		return
	var line = title.to_upper()
	if objective != "":
		line += "\n" + objective
	line += "\nCENTRAL PARKING // YOU'RE IN THE LEAGUE"
	_show_round_banner(line, 3.2)

func show_nods_tick(progress: String, host_line: String = ""):
	# Short Host beat per NODS clear. Not speak. Not killstreak length.
	if not round_message:
		return
	var line = host_line
	if line == "":
		line = "HOST: " + progress
	_show_round_banner(line + "\n" + progress, 1.35)
	if not reduced_motion:
		_round_pulse = create_tween()
		_round_pulse.tween_property(round_message, "scale", Vector2(1.18, 1.18), 0.08)
		_round_pulse.tween_property(round_message, "scale", Vector2.ONE, 0.14)
	else:
		_round_pulse = create_tween()
		round_message.modulate.a = 0.4
		_round_pulse.tween_property(round_message, "modulate:a", 1.0, 0.14)

func show_episode_complete(host_line: String, unlock_teaser: String = ""):
	_cancel_round_pulse()
	round_banner_remaining = 0.0
	if not round_message:
		return
	var line = host_line if host_line != "" else "HOST: Amen, fistbump. The league stays open."
	if unlock_teaser != "":
		line += "\n" + unlock_teaser
	# Held until the next card: zero seconds never expires.
	_show_round_banner(line, 0.0)
	if stamp_card != null:
		stamp_card.trigger_stamp(round_message, MenuTheme.EMBER, reduced_motion)

func show_episode_fail(host_line: String):
	_cancel_round_pulse()
	round_banner_remaining = 0.0
	# Comedy fail splash, not a lecture.
	if not round_message:
		return
	var line = host_line if host_line != "" else "HOST: Citizen Handle assigned. Reload."
	_show_round_banner(line + "\n( Continuance paperwork is the real final boss )", 0.0)
	if stamp_card != null:
		stamp_card.trigger_stamp(round_message, MenuTheme.DANGER, reduced_motion)

func show_frag(killer: String, victim: String, _killer_color: Color = MenuTheme.UNTINTED, _victim_color: Color = MenuTheme.UNTINTED) -> void:
	frag_feed.push({"killer": killer, "victim": victim})

func show_frag_event(data: Dictionary, killer_id: String, victim_id: String) -> void:
	frag_feed.push(data, killer_id, victim_id, board_id, viewer_team)
	note_board_death(victim_id)

## A frag the board has not seen in a snapshot row yet: the victim's row shows
## at least one more death than it last did, until the server's count agrees.
func note_board_death(victim_id: String) -> void:
	if victim_id.is_empty() or _board_listed.has(victim_id):
		return
	var known: int = -1
	for row: Dictionary in _standings:
		if str(row.id) == victim_id:
			known = int(row.deaths)
	if known < 0:
		return
	_board_min_deaths[victim_id] = maxi(int(_board_min_deaths.get(victim_id, 0)), known) + 1
	for row: Dictionary in _standings:
		if str(row.id) == victim_id:
			row.deaths = maxi(int(row.deaths), int(_board_min_deaths[victim_id]))
	if _board_absent.has(victim_id):
		var absent: Dictionary = _board_absent[victim_id]
		absent.row.deaths = maxi(int(absent.row.deaths), int(_board_min_deaths[victim_id]))
	_standings_revision += 1

func reset_event_context(session: bool = false) -> void:
	combat_feed.clear()
	objective_call.clear()
	_conquest_owners.clear()
	if session:
		frag_feed.clear()

func observe_conquest(snapshot: Dictionary) -> void:
	if not snapshot.get("conquest") is Dictionary or not ConquestState.validation_error(snapshot).is_empty():
		return
	var next: Dictionary = {}
	for point: Dictionary in snapshot.conquest.points:
		next[point.id] = point.owner
	if not _conquest_owners.is_empty():
		for id: String in ConquestState.SITES:
			if _conquest_owners.get(id) != next.get(id):
				var owner: String = MatchRules.valid_team(next.get(id))
				objective_call.push(ConquestState.label(id) + ": " + (MatchRules.team_short(owner) if not owner.is_empty() else tr("CONQUEST_NEUTRAL")))
	_conquest_owners = next

func event_lane_covered(rect: Rect2, objective: bool = false) -> bool:
	if warmup_tv_active or (event_cover_query.is_valid() and bool(event_cover_query.call())):
		return true
	if objective and round_message.visible:
		return true
	for owner: Control in [_leaderboard, round_backdrop, round_message]:
		if is_instance_valid(owner) and owner.is_visible_in_tree() and owner.get_global_rect().intersects(rect):
			return true
	if event_region_query.is_valid():
		for region: Rect2 in event_region_query.call():
			if region.intersects(rect):
				return true
	return false

func reset_host_chrome():
	reset_event_context(true)
	score_subject.clear()
	result_subject = ""
	# Clear sticky Host + flash latch so a reconnect mid-round can flash once again.
	sticky_host_line = ""
	host_line_seen = false
	episode_progress = ""
	hide_warmup_tv()
	_refresh_mode_label()


## Standalone previews load their own store. Live changes use the same reader.
func _load_display_settings() -> void:
	var settings: LocalExceptionSettings = LocalExceptionSettings.for_tree(get_tree())
	settings.load_from_disk()
	apply_preferences(settings)

func _cancel_round_pulse() -> void:
	if _round_pulse != null:
		_round_pulse.kill()
		_round_pulse = null
	if round_message != null:
		round_message.scale = Vector2.ONE

func _cancel_warmup_pulse() -> void:
	if _warmup_pulse != null:
		_warmup_pulse.kill()
		_warmup_pulse = null
	if warmup_tv != null:
		warmup_tv.scale = Vector2.ONE

func _cancel_critical_pulse() -> void:
	if _critical_pulse != null:
		_critical_pulse.kill()
		_critical_pulse = null
	if health_value != null:
		health_value.scale = Vector2.ONE

## Only the local damage transition calls this; hydration and following do not.
func show_critical_crossing(before: int, after: int) -> void:
	if reduced_motion or not fp_juice_enabled or before <= 25 or after <= 0 or after > 25:
		return
	_cancel_critical_pulse()
	_critical_pulse = create_tween()
	_critical_pulse.tween_property(health_value, "scale", Vector2(1.12, 1.12), 0.08)
	_critical_pulse.tween_property(health_value, "scale", Vector2.ONE, 0.18)

func _notification(what: int) -> void:
	if what == NOTIFICATION_TRANSLATION_CHANGED:
		_refresh_mode_label()
		update_scoreboard()
		if warmup_tv_active and warmup_tv_countdown != null:
			warmup_tv_countdown.text = tr("HUD_GOES_LIVE_IN").format({"seconds": warmup_tv_secs}) if warmup_tv_secs > 0 else tr("HUD_GOES_LIVE")
			if warmup_tv_roster != null and warmup_tv_roster_names.is_empty():
				warmup_tv_roster.text = tr("HUD_ROSTER_FILLING")

func apply_preferences(settings: LocalExceptionSettings) -> void:
	scope_mode = int(settings.get_value("controls", "scope_mode"))
	if sniper_scope != null:
		sniper_scope.set_mode(scope_mode)
	debug_telemetry = bool(settings.get_value("gameplay", "debug_telemetry"))
	reduced_motion = bool(settings.get_value("accessibility", "reduced_motion"))
	if sabotage_hud != null:
		sabotage_hud.reduced_motion = reduced_motion
	if grenade_warning != null:
		grenade_warning.reduced_motion = reduced_motion
	blood_enabled = settings.blood()
	if screen_flash != null:
		screen_flash.set_flash_mode(settings.screen_flashes())
	announcer = settings.announcer()
	head_bob_enabled = bool(settings.get_value("gameplay", "head_bob")) and not reduced_motion
	if reduced_motion:
		_cancel_round_pulse()
		_cancel_warmup_pulse()
		_cancel_critical_pulse()
		fp_kick_timer = 0.0
		fp_bob_weight = 0.0
		fp_reload_motion.update(current_fp_weapon, equipment_hud.state, equipment_hud.tick, 0.0, false)
		for entry: Dictionary in floating_damage_nodes:
			entry["motion_cancelled"] = true
		_update_floating_damage(0.0)
	reticle_colour = settings.reticle_colour()
	controls_hint_pending = not bool(settings.get_value("gameplay", "controls_hint_seen"))
	hud_style = HudStyle.from_settings(settings, hud_style.revision + 1)
	_apply_hud_style()
	_refresh_map_chip_badge()
	_refresh_telemetry_lines()
	_refresh_mode_label()

func _apply_hud_style() -> void:
	if hud_style == null:
		return
	var body_sz: int = hud_style.body_font_size()
	for lbl: Label in [status_label, tick_label, player_count_label, mode_label, round_label, weapon_label, mode_chip_label]:
		if is_instance_valid(lbl):
			lbl.add_theme_font_size_override("font_size", body_sz)
	if is_instance_valid(map_chip_label):
		map_chip_label.add_theme_font_size_override("font_size", body_sz)
	for line: Label in [radio_card_name, radio_card_title]:
		if is_instance_valid(line):
			line.add_theme_font_size_override("font_size", body_sz)
	if regions != null and is_instance_valid(regions.hints):
		regions.hints.add_theme_font_size_override("font_size", body_sz)
	if is_instance_valid(combat_feed):
		combat_feed.set_text_size(body_sz)
	if is_instance_valid(frag_feed):
		# Feed rows follow the HUD scale; large text would leave two names
		# no room beside the weapon, so it reads at the scaled body size.
		frag_feed.set_text_size(maxi(MenuTheme.BODY, int(round(float(MenuTheme.BODY) * hud_style.scale))))
	if is_instance_valid(equipment_hud) and equipment_hud.has_method("apply_style"):
		equipment_hud.call("apply_style", hud_style)
	if vitals != null:
		# The status bar grows from its bottom-left corner with the HUD scale,
		# so health keeps the ammunition's numeral size (#412).
		vitals.pivot_offset = Vector2(0.0, vitals.size.y)
		vitals.scale = Vector2.ONE * hud_style.scale
	if regions != null:
		regions.layout()


func set_host_line(line: String, flash_on_first: bool = false) -> bool:
	# Returns true when this call triggered the one-shot mid-join Host flash.
	if line == "":
		return false
	sticky_host_line = line
	_refresh_mode_label()
	if flash_on_first and not host_line_seen:
		host_line_seen = true
		show_host_join(line)
		return true
	return false

func show_host_join(host_line: String, duck: bool = true) -> void:
	if announcer_allows(false):
		combat_feed.push(host_line, MenuTheme.EMBER, 2.0 if duck else 0.0)

## Off silences every Host call; Big moments only keeps the rare ones. The
## facts themselves (frags, objectives, results, sudden death) never pass
## through here.
func announcer_allows(big_moment: bool) -> bool:
	match announcer:
		LocalExceptionSettings.ANNOUNCER_OFF:
			return false
		LocalExceptionSettings.ANNOUNCER_BIG_MOMENTS:
			return big_moment
	return true

## Lower the radio for a Host call only when the announcer will make one. The
## result or bumper card still shows; with the announcer off nobody speaks.
func host_duck(seconds: float, big_moment: bool) -> void:
	if announcer_allows(big_moment):
		host_spoke.emit(seconds)

## The plain arena intro when the server sent none: where, then go.
func _plain_intro() -> String:
	return "HOST: " + map_label.to_upper() + " IS LIVE."

func show_warmup_bumper(host_line: String, secs_left: int = 0, roster = []):
	round_banner_remaining = 0.0
	host_duck(3.0, false)
	# Warmup / pre-round Host drama: roster + map bumper readable before RoundStart.
	# Unmissable full-frame Warmup TV bumper.
	_apply_warmup_tv(host_line, secs_left, roster, false)
	# Fallback only when WarmupTv nodes are missing (headless / old scene).
	if warmup_tv == null and round_message:
		var line: String = LocalExceptionSettings.one_line(host_line, 400)
		if line.is_empty():
			line = _plain_intro()
		var sub = "WARMUP // " + map_label.to_upper()
		if secs_left > 0:
			sub += " // GOES LIVE IN " + str(secs_left)
		_show_round_banner(line + "\n" + sub, 0.0)

func refresh_warmup_tv(host_line: String, secs_left: int = 0, roster = []) -> void:
	# Live Warmup Snapshot refresh while the TV is up.
	if not warmup_tv_active:
		return
	_apply_warmup_tv(host_line, secs_left, roster, true)

func hide_warmup_tv() -> void:
	_cancel_warmup_pulse()
	warmup_tv_active = false
	warmup_tv_secs = 0
	warmup_tv_roster_names = []
	warmup_tv_host_line = ""
	if warmup_tv:
		warmup_tv.visible = false
	if round_message and round_message.visible and "WARMUP //" in round_message.text:
		round_message.visible = false

func _apply_warmup_tv(host_line: String, secs_left: int, roster, refresh_only: bool) -> void:
	if warmup_tv == null:
		_bind_warmup_tv()
	if warmup_tv == null:
		return
	var line: String = LocalExceptionSettings.one_line(host_line, 400)
	if line.is_empty():
		line = _plain_intro()
	warmup_tv_host_line = line
	warmup_tv_secs = max(secs_left, 0)
	if warmup_tv_league:
		# The rules being played; the broadcaster's name is not the league's.
		var rules_name: String = MatchRules.mode_text(match_rules)
		warmup_tv_league.text = rules_name if not rules_name.is_empty() else league_mode_name.to_upper()
	if warmup_tv_map:
		warmup_tv_map.text = map_label.to_upper()
	if warmup_tv_countdown:
		if warmup_tv_secs > 0:
			warmup_tv_countdown.text = tr("HUD_GOES_LIVE_IN").format({"seconds": warmup_tv_secs})
		else:
			warmup_tv_countdown.text = tr("HUD_GOES_LIVE")
		warmup_tv_countdown.add_theme_color_override("font_color", MenuTheme.EMBER)
	_set_warmup_roster(roster)
	if warmup_tv_host:
		warmup_tv_host.text = line
	warmup_tv_active = true
	warmup_tv.visible = true
	if not refresh_only:
		# Punch scale on first raise so tip capture / spectators feel the open.
		warmup_tv.scale = Vector2(1.0, 1.0)
		_cancel_warmup_pulse()
		if not reduced_motion:
			_warmup_pulse = create_tween()
			_warmup_pulse.tween_property(warmup_tv, "scale", Vector2(1.04, 1.04), 0.08)
			_warmup_pulse.tween_property(warmup_tv, "scale", Vector2.ONE, 0.14)

func _set_warmup_roster(roster) -> void:
	var names: Array[String] = []
	if typeof(roster) == TYPE_ARRAY:
		for entry: Variant in roster:
			var callsign: String = LocalExceptionSettings.one_line(entry, 64)
			if callsign.is_empty() or callsign == "Spectator":
				continue
			names.append(callsign)
	warmup_tv_roster_names = names
	if warmup_tv_roster == null:
		return
	if names.size() == 0:
		warmup_tv_roster.text = tr("HUD_ROSTER_FILLING")
		return
	var upper = []
	for n in names:
		upper.append(n.to_upper())
	var shown = upper
	if upper.size() > 6:
		shown = upper.slice(0, 5)
		shown.append("+" + str(upper.size() - 5))
	warmup_tv_roster.text = " // ".join(PackedStringArray(shown))

func show_round_start(round_number: int, host_line: String = "") -> void:
	objective_call.clear()
	_conquest_owners.clear()
	score_subject.clear()
	result_subject = ""
	# One source for the Host's words: the server's line, or the plain intro.
	var line: String = host_line
	if line.is_empty():
		line = _plain_intro() + " " + tr("HUD_FIGHT_CALL")
	sticky_host_line = line
	host_line_seen = true
	_refresh_mode_label()
	hide_warmup_tv()
	if announcer_allows(false):
		combat_feed.push(line, MenuTheme.EMBER, 2.0)
	_show_round_banner(tr("HUD_ROUND_START").format({"round": round_number}), 1.0)
	if vitals_seal_plate != null:
		vitals_seal_plate.play_seal_cut(viewer_team, reduced_motion)

func show_compliance_ping(message: String, _duration_sec: float = 6.0) -> void:
	var line: String = message if not message.is_empty() else tr("HUD_COMPLIANCE")
	sticky_host_line = line
	host_line_seen = true
	_refresh_mode_label()
	combat_feed.push(line, MenuTheme.EMBER, 2.0)


func show_boss_spawn(message: String, name: String = "COMPLIANCE-DRONE") -> void:
	sticky_host_line = message
	host_line_seen = true
	pressure_id = "compliance_drone"
	_refresh_mode_label()
	objective_call.push(tr("HUD_BOSS_ARRIVED").format({"name": name}))

func show_boss_down(message: String, killer: String = "") -> void:
	sticky_host_line = message
	host_line_seen = true
	pressure_id = ""
	_refresh_mode_label()
	var line: String = tr("HUD_BOSS_DOWN").format({"killer": killer}) if not killer.strip_edges().is_empty() else tr("HUD_BOSS_DOWN_UNCLAIMED")
	combat_feed.push(line, MenuTheme.EMBER)

## A callout in the corner voice. A line said to one fighter (`addressee`, the
## speak event's `to_id`, such as a frag taunt's "deleted you") shows only
## when that fighter is one of `viewers`: the local fighter or the fighter
## whose eyes the camera is behind. Anyone else would read "you" as themselves.
## A line said to one side (`side`, a rule bot's objective callout) shows
## only when the view hears that side (`viewer_side`: the local or followed
## fighter's), or to a free camera, which hears both. It carries the side's
## shape mark and label colour so it never reads as the other side's.
func show_speak(player: String, line: String, addressee: String = "", viewers: Array[String] = [], side: String = "", viewer_side: String = "") -> bool:
	if line.is_empty() or (not addressee.is_empty() and not viewers.has(addressee)):
		return false
	if side.is_empty():
		combat_feed.push(player + ": " + line)
		return true
	if not viewer_side.is_empty() and viewer_side != side:
		return false
	combat_feed.push(MatchRules.team_shape_mark(side) + " " + player + ": " + line, MatchRules.team_label_color(side))
	return true

func show_venue_notice(line: String) -> void:
	combat_feed.push(line)

## The solo run saved a checkpoint, or a reopened run has just returned to
## one: one quiet feed line, never a centre stamp.
func show_checkpoint(resumed: bool = false) -> void:
	combat_feed.push(tr("HUD_CHECKPOINT_RESUMED" if resumed else "HUD_CHECKPOINT"))

func show_round_end(mvp_name: String, reason: String, mvp_frags: int = 0, host_line: String = "", podium: Variant = [], winning_team: Variant = null, capture_scores: Variant = null) -> void:
	# The board stores callsigns through the same plain-line rule, so the
	# MVP mark still finds the row.
	board_mvp = "" if mvp_name.is_empty() else FragFeed._name(mvp_name)
	result_subject = tr("HUD_MVP_SUBJECT").format({"name": board_mvp, "frags": mvp_frags}) if not mvp_name.is_empty() else tr("HUD_ROUND_OVER")
	score_subject.clear()
	host_duck(4.0, true)
	# Round-end MVP / podium Host drama. The board keeps the round's final
	# rows, the fallen included, until the next round opens.
	_standings_revision += 1
	leader_name = mvp_name
	pressure_id = ""
	if host_line != "":
		sticky_host_line = host_line
		host_line_seen = true
	_refresh_mode_label()
	update_scoreboard()

	if weapon_label:
		weapon_label.text = ""
	if weapon_icon:
		weapon_icon.visible = false
		if weapon_icon_bg:
			weapon_icon_bg.visible = false

	followed_player_name = ""

	if round_message:
		var end_col: Color = MenuTheme.EMBER
		var win_str: String = str(winning_team).to_lower()
		if win_str == "union":
			end_col = MatchRules.team_label_color("union")
		elif win_str == "coalition" or win_str == "free":
			end_col = MatchRules.team_label_color("coalition")
		if match_rules.get("mode", "") == "ctf" and capture_scores is Dictionary:
			var winner_side: String = MatchRules.valid_team(winning_team)
			var result: String = tr("FLAG_ROUND_WINNER").format({"team": MatchRules.team_short(winner_side)}) if winner_side != "" else tr("FLAG_ROUND_DRAW")
			result += "\n" + tr("FLAG_ROUND_FINAL_SCORE").format({
				"union": int(capture_scores.get("union", 0)),
				"coalition": int(capture_scores.get("coalition", 0)),
			})
			if reason != "":
				result += "\n" + reason.to_upper()
			_show_round_banner(result, 5.5, true)
			if stamp_card != null:
				stamp_card.trigger_stamp(round_message, end_col, reduced_motion)
			return
		var message = host_line
		if message == "":
			if mvp_name != "":
				message = tr("HUD_ROUND_MVP_FALLBACK").format({"name": mvp_name, "frags": mvp_frags})
			else:
				message = tr("HUD_ROUND_CLOSED_FALLBACK")
		if reason != "":
			message += "\n" + reason.to_upper()
		# Podium: top three scrap scores. Each place is one unbreakable unit, so
		# a wrap falls between places and never inside a callsign.
		var lines = []
		if typeof(podium) == TYPE_ARRAY:
			var n = mini(3, podium.size())
			for i in range(n):
				var row = podium[i]
				var nm = str(row.get("name", "?")) if typeof(row) == TYPE_DICTIONARY else str(row)
				var sc = podium_score(row.get("score", "?")) if typeof(row) == TYPE_DICTIONARY else ""
				var rank = str(i + 1)
				var place: String = "#" + rank + " " + nm + (" " + sc if sc != "" else "")
				lines.append(place.replace(" ", NBSP))
		if lines.size() > 0:
			message += "\n" + tr("HUD_PODIUM_PREFIX") + "   " + "   ".join(PackedStringArray(lines))
		# The rules and the venue, not the broadcaster's name.
		var rules_name: String = MatchRules.mode_text(match_rules)
		message += "\n" + (rules_name + " // " if not rules_name.is_empty() else "") + map_label.to_upper()

		# Backed like every other result: the card reads over light walls.
		_show_round_banner(message, 5.5, true)
		if stamp_card != null:
			stamp_card.trigger_stamp(round_message, end_col, reduced_motion)

const NBSP: String = "\u00a0"

## A JSON score arrives as a float; a podium shows whole frags.
static func podium_score(value: Variant) -> String:
	if (value is float or value is int) and is_finite(float(value)) and float(value) == floorf(float(value)):
		return str(int(value))
	return str(value)

## One card, keeping the client's line breaks. Each line drops a hidden or
## bidirectional scalar. A non-breaking space stays, so a podium place remains
## one unit. A line that was only a hidden mark is left out.
func _plain_banner(text: String) -> String:
	var kept: PackedStringArray = PackedStringArray()
	for part: String in text.split("\n", true):
		if part.is_empty():
			kept.append("")
			continue
		var line: String = LocalExceptionSettings.one_line(part, 400, true)
		if line.is_empty():
			continue
		kept.append(line)
	return "\n".join(kept)

## Every card on the shared round label starts here: the previous card's
## stamp, pulse, transform and tint are retired before the new text shows, so
## nothing from an earlier round, result or episode card leaks into this one.
func _show_round_banner(text: String, seconds: float, backed: bool = false) -> void:
	_cancel_round_pulse()
	# A new banner is not the stamped result; callers that stamp do so after.
	if stamp_card != null:
		stamp_card.retire()
	round_banner_remaining = seconds
	round_message.text = _plain_banner(text)
	round_message.scale = Vector2.ONE
	round_message.rotation = 0.0
	round_message.modulate = MenuTheme.UNTINTED
	round_message.visible = true
	if round_backdrop:
		round_backdrop.visible = backed
	_fit_round_message(backed)
	# A pulse grows from the card's center, not its top-left corner.
	round_message.pivot_offset = round_message.size * 0.5


func _fit_round_message(backed: bool) -> void:
	if round_message == null:
		return
	# Fresh offsets below; HudRegions places the card again on its next layout.
	if regions != null:
		regions.reset_card_shift()
	if backed and round_backdrop != null:
		# The plate is as wide as its longest line needs, between the classic
		# 680 and the unbacked card's 1200, and as tall as the text wrapped at
		# that width measures. A wrapped label's own minimum size still holds
		# the previous width until the next layout, which let a long podium
		# spill over the top of its plate.
		var font: Font = round_message.get_theme_font("font")
		var font_size: int = round_message.get_theme_font_size("font_size")
		var shown: String = round_message.text.to_upper() if round_message.uppercase else round_message.text
		var widest: float = 0.0
		for line: String in shown.split("\n"):
			widest = maxf(widest, font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x)
		var half: float = roundf(clampf(widest * 0.5 + 40.0, 340.0, 600.0))
		round_backdrop.offset_left = -half
		round_backdrop.offset_right = half
		round_message.offset_left = round_backdrop.offset_left + 28.0
		round_message.offset_right = round_backdrop.offset_right - 28.0
		var wrap_width: float = round_message.offset_right - round_message.offset_left
		var lines: float = 0.0
		for line: String in shown.split("\n"):
			var drawn: Vector2 = font.get_multiline_string_size(line, HORIZONTAL_ALIGNMENT_CENTER, wrap_width, font_size)
			lines += maxf(1.0, roundf(drawn.y / font.get_height(font_size)))
		var text_height: float = lines * font.get_height(font_size) + maxf(0.0, lines - 1.0) * round_message.get_theme_constant("line_spacing")
		var height: float = maxf(165.0, maxf(text_height, round_message.get_minimum_size().y) + 36.0)
		round_backdrop.offset_top = -25.0 - height
		round_message.offset_top = round_backdrop.offset_top + 18.0
		round_message.offset_bottom = round_backdrop.offset_bottom - 18.0
		return
	round_message.offset_left = -600.0
	round_message.offset_top = -180.0
	round_message.offset_right = 600.0
	round_message.offset_bottom = -40.0

## A found secret is one quiet corner line, never a banner over the aim.
func show_secret_found() -> void:
	combat_feed.push(tr("HUD_SECRET_FOUND"), MenuTheme.EMBER)

func show_pickup_toast(player_name: String, weapon_name: String, kind: String = "weapon", amount: int = 0) -> void:
	var what: String
	match kind:
		"health": what = tr("HUD_PICKUP_HEALTH").format({"amount": amount})
		"armor": what = tr("HUD_PICKUP_ARMOR").format({"amount": amount})
		"plate": what = tr("HUD_PICKUP_PLATE").format({"amount": amount})
		"ammo": what = tr("HUD_PICKUP_AMMO").format({"amount": amount})
		"grenade": what = tr("HUD_PICKUP_GRENADES").format({"amount": amount})
		"proximity_mine": what = tr("HUD_PICKUP_MINES").format({"amount": amount})
		"remote_mine": what = tr("HUD_PICKUP_REMOTES").format({"amount": amount})
		_: what = EquipmentState.display_name(weapon_name).to_upper()
	if what.is_empty():
		return
	# Pickup notices are participant-only, so a player only ever reads their
	# own claims. Their callsign in front of every line is noise; a spectator
	# still needs to know whose pickup it was.
	if client_mode == "SPECTATING":
		combat_feed.push(tr("HUD_PICKUP").format({"player": player_name, "item": what}), MenuTheme.MUTED)
	else:
		combat_feed.push(what, MenuTheme.MUTED)

func set_followed_weapon(weapon_name: String, player_name: String = "", behavior: String = "", team: String = ""):
	if not weapon_label or not weapon_icon:
		return

	followed_player_name = player_name

	var weapon_desc = ""
	var has_weapon = weapon_name != "" and weapon_textures.has(weapon_name)
	if has_weapon:
		weapon_desc = EquipmentState.display_name(weapon_name).to_upper()

	# Stance stays loud even when the followed pawn has no known weapon yet.
	if player_name == "" and not has_weapon:
		weapon_label.text = ""
		weapon_label.remove_theme_color_override("font_color")
		weapon_icon.visible = false
		if weapon_icon_bg:
			weapon_icon_bg.visible = false
		return

	# "FOLLOWING: Human Player" is what a player was told about themselves.
	# The line is for a spectator watching someone else.
	if client_mode != "SPECTATING" or sabotage():
		# The gun is already in the player's hands, drawn large. Naming it in
		# the corner as well is the third copy of the same fact. Sabotage
		# watchers read names from the nameplates.
		weapon_label.text = ""
	else:
		weapon_label.text = StanceChipScript.follow_line(player_name, behavior, weapon_desc)
		# A spectator sees which side the followed fighter is on.
		if team != "":
			weapon_label.text = "[" + MatchRules.team_short(team) + "] " + weapon_label.text
	if team != "":
		weapon_label.add_theme_color_override("font_color", MenuTheme.readable_text(MenuTheme.team_color(team)))
	else:
		weapon_label.add_theme_color_override("font_color", MenuTheme.EMBER if behavior != "" else MenuTheme.BONE)
	# A player already has the gun in their hands, drawn large in the corner
	# this icon sits in. Two pictures of the same weapon, one of them in a
	# dark box, is one too many. The icon is how a spectator knows what the
	# fighter they are watching is holding.
	if has_weapon and client_mode == "SPECTATING" and not fp_juice_enabled:
		weapon_icon.texture = weapon_textures[weapon_name]
		weapon_icon.modulate = Color(1.15, 1.1, 1.05, 1)
		weapon_icon.visible = true
		if weapon_icon_bg:
			weapon_icon_bg.visible = true
	else:
		weapon_icon.visible = false
		if weapon_icon_bg:
			weapon_icon_bg.visible = false

func _process(delta):
	if _use_template != "" and _use_revision != InputDevice.revision:
		_show_use_plate(_use_template)
	_place_use_plate()
	tick_radio_toast(delta)
	if round_banner_remaining > 0.0:
		round_banner_remaining = maxf(0.0, round_banner_remaining - delta)
		if round_banner_remaining == 0.0:
			round_message.visible = false
			if stamp_card != null:
				stamp_card.retire()
			if round_backdrop:
				round_backdrop.visible = false
	if round_backdrop and round_backdrop.visible and not round_message.visible:
		round_backdrop.visible = false
	if scoreboard:
		# Standings have one visible home, the held scoreboard overlay.
		var showing_leaders: bool = InputMap.has_action("scoreboard") and Input.is_action_pressed("scoreboard")
		scoreboard.visible = false
		if spectator_panel != null:
			spectator_panel.set_expanded(showing_leaders)
		set_leaderboard_open(showing_leaders)
	var hint_age: int = Time.get_ticks_msec() - mode_entered_ms
	if (_controls_revision != InputDevice.revision and _controls_visible) or (_controls_visible and hint_age >= CONTROLS_HINT_MS):
		_refresh_mode_label()
	if regions != null:
		regions.hints.modulate.a = clampf(float(CONTROLS_HINT_MS - hint_age) / float(CONTROLS_HINT_FADE_MS), 0.0, 1.0) if _controls_visible else 1.0
		regions.layout()
		regions.fit_backings()
	if damage_flash_timer > 0:
		damage_flash_timer -= delta
		if damage_flash:
			damage_flash.visible = false
			damage_flash.modulate.a = 0.0
	if spawn_flash_timer > 0:
		spawn_flash_timer -= delta
		if spawn_flash:
			spawn_flash.visible = false
			spawn_flash.modulate.a = 0.0
	if streak_flash_timer > 0:
		streak_flash_timer -= delta
		if streak_flash:
			streak_flash.visible = false
			streak_flash.modulate.a = 0.0
	if hit_marker_timer > 0:
		hit_marker_timer -= delta
		if hit_marker:
			hit_marker.visible = true
			hit_marker.modulate.a = clampf(hit_marker_timer / hit_marker_fade, 0.0, 1.0)
		if hit_marker_timer <= 0 and hit_marker:
			hit_marker.visible = false
			hit_marker.modulate.a = 0.0
			hit_marker.scale = Vector2.ONE
	if fp_kick_timer > 0:
		fp_kick_timer -= delta
	fp_stab_timer = maxf(0.0, fp_stab_timer - delta)
	if fp_muzzle_timer > 0:
		if fp_muzzle_pending_update:
			fp_muzzle_pending_update = false
		else:
			fp_muzzle_timer -= delta
		if fp_muzzle:
			# Fades and shrinks over its short life rather than blinking off.
			var m: float = clampf(fp_muzzle_timer / FP_MUZZLE_SECONDS, 0.0, 1.0)
			fp_muzzle.modulate.a = m
			fp_muzzle.scale = Vector2.ONE * (0.75 + 0.35 * m) * (0.45 if current_fp_weapon == "Tack" else 1.0)
		if fp_muzzle_timer <= 0 and fp_muzzle:
			fp_muzzle.visible = false
	_update_floating_damage(delta)
	_update_aim_reticle()
	if grenade_warning != null and grenade_warning.visible:
		var gcam: Camera3D = get_viewport().get_camera_3d() if get_viewport() != null else null
		grenade_warning.advance(delta, gcam.global_basis if gcam != null else grenade_warning.view_basis, reduced_motion)
	if fp_shot_pending_update:
		fp_shot_pending_update = false
	else:
		fp_shot_age += delta
	fp_throw_time += delta
	if fp_juice_enabled and fp_weapon and (fp_weapon.visible or melee_view.visible):
		# Reload motion is an action pose like weapon kick, so only reduced
		# motion stills it. Head bob off keeps it; the HUD line always shows.
		fp_reload_motion.update(current_fp_weapon, equipment_hud.state, equipment_hud.tick, delta, not reduced_motion)
		var walking: float = clampf(fp_walk_speed / MoveStep.TOP_SPEED, 0.0, 1.0)
		fp_bob_weight = move_toward(fp_bob_weight, walking, delta * 8.0)
		fp_bob_t += delta * 9.0 * walking
		var camera: Camera3D = get_viewport().get_camera_3d()
		if camera != null:
			var look: Vector3 = camera.global_basis.get_euler()
			fp_motion.update(delta, Vector2(look.y, look.x), camera.global_position.y, not reduced_motion)
		else:
			fp_motion.update(delta, Vector2.ZERO, 0.0, false)
		_apply_view_tint(camera)
		_update_fp_frame()
		_layout_fp_weapon()
	elif fp_throw_hand != null:
		fp_throw_hand.visible = false

## The held gun takes the light where it is held (`ViewLight`, under
## the view camera): warmer under a lamp, darker in a covered bay, a beat
## brighter on a shot. With no camera or no ViewLight it stays as drawn.
func _apply_view_tint(camera: Camera3D) -> void:
	var tint: Color = ViewLight.sample(camera)
	fp_weapon.self_modulate = tint
	if fp_throw_hand != null:
		fp_throw_hand.self_modulate = tint
	if melee_view != null:
		melee_view.modulate = tint

func set_fp_walk_speed(speed: float) -> void:
	fp_walk_speed = maxf(speed, 0.0) if is_finite(speed) else 0.0

func _layout_fp_weapon() -> void:
	var weight: float = fp_bob_weight if head_bob_enabled else 0.0
	var bob: Vector2 = WeaponArt.bob(current_fp_weapon, fp_bob_t, weight)
	var kick: Vector2 = Vector2.ZERO if reduced_motion else fp_kick_amount * clampf(fp_kick_timer / 0.12, 0.0, 1.0)
	var viewport_size: Vector2 = get_viewport().get_visible_rect().size
	var base: Vector2 = (viewport_size - fp_weapon.size) * Vector2(0.5, 1.0)
	# A modelled gun draws its own raise; a drawn sprite slides up instead.
	var lowered: float = 0.0 if WeaponArt.BAKED.has(fp_motion.shown) or reduced_motion else fp_motion.lowered(fp_weapon.size.y)
	fp_weapon.position = (base + Vector2(0.0, FP_BOTTOM_OVERLAP + _throw_dip() + lowered + fp_weapon.size.y * WeaponArt.reload_dip(current_fp_weapon) * fp_reload_motion.depth) + bob + kick + fp_motion.offset).round()
	_layout_throw_hand(base + Vector2(0.0, FP_BOTTOM_OVERLAP) + bob)
	if current_fp_weapon == "Shiv":
		_pose_stab()
	if current_fp_weapon == "Fists":
		melee_view.pose((base + Vector2(0.0, FP_BOTTOM_OVERLAP) + bob).round(), fp_weapon.size)
	if fp_muzzle:
		var barrel_y: float = 25.0 if current_fp_weapon == "Flechette" else 14.0
		if current_fp_weapon == "Tack":
			barrel_y = 8.0
		var barrel_x: float = fp_weapon.size.x * 0.5 if current_fp_weapon == "Tack" else 224.0
		fp_muzzle.position = fp_weapon.position + Vector2(barrel_x, barrel_y * 2.0) - fp_muzzle.size * 0.5
		if current_fp_weapon == "Rocket" and rocket_viewmodel != null:
			fp_muzzle.position = fp_weapon.position + rocket_viewmodel.muzzle_pixel()*fp_weapon.size/Vector2(RocketViewmodel.SIZE) - fp_muzzle.size*0.5
	_layout_fp_pennant()

## The thrust grows the sprite from the gauntlet at the bottom edge and slides
## it toward the centre, so the blade reaches forward while the forearm stays
## below the frame. Moving it up instead would lift the cut-off wrist into view.
func _pose_stab() -> void:
	var t: float = 1.0 - fp_stab_timer / FP_STAB_SECONDS if fp_stab_timer > 0.0 else 1.0
	var reach: float = sin(clampf(t, 0.0, 1.0) * PI) if fp_stab_timer > 0.0 else 0.0
	fp_weapon.pivot_offset = Vector2(fp_weapon.size.x * 0.8, fp_weapon.size.y)
	fp_weapon.scale = Vector2.ONE * FP_SHIV_SCALE * (1.0 + 0.22 * reach)
	fp_weapon.position.x = roundf(fp_weapon.position.x - fp_weapon.size.x * 0.16 * reach)

func _scoped() -> bool:
	return sniper_scope != null and sniper_scope.scoped()

## Advance the presentation-only scope and return the camera's view factor.
## Scoped, the viewmodel and crosshair give way to the scope's own reticle.
func update_scope(delta: float, weapon_wire: String, held: bool, enabled: bool) -> float:
	if sniper_scope == null:
		return 1.0
	var was_scoped: bool = sniper_scope.scoped()
	var factor: float = sniper_scope.update_scope(delta, weapon_wire, held, enabled and fp_juice_enabled)
	var now_scoped: bool = sniper_scope.scoped()
	if was_scoped != now_scoped:
		if crosshair:
			crosshair.visible = fp_juice_enabled and not now_scoped
		if fp_weapon:
			fp_weapon.visible = fp_juice_enabled and not now_scoped and current_fp_weapon != "" and current_fp_weapon != "Fists"
		if fp_muzzle and now_scoped:
			fp_muzzle.visible = false
	return factor

## The throw hand and the vitals icons are built here so the scene file keeps
## its existing layout; both use the same nearest-sampled palette sprites.
func _build_fp_extras() -> void:
	if fp_weapon != null and fp_throw_hand == null:
		fp_throw_hand = TextureRect.new()
		fp_throw_hand.name = "FpThrowHand"
		fp_throw_hand.texture = WeaponArt.GRENADE_READY
		fp_throw_hand.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
		fp_throw_hand.mouse_filter = Control.MOUSE_FILTER_IGNORE
		fp_throw_hand.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		fp_throw_hand.stretch_mode = TextureRect.STRETCH_SCALE
		fp_throw_hand.visible = false
		add_child(fp_throw_hand)
		move_child(fp_throw_hand, fp_weapon.get_index() + 1)
	if vitals != null and health_icon == null:
		# A medkit beside health and a plate beside armour: the numbers keep
		# their size, the symbols say which is which without a word.
		health_icon = _vitals_icon("HealthIcon", WeaponArt.HUD_HEALTH, Vector2(0, 17))
		armor_icon = _vitals_icon("ArmorIcon", WeaponArt.HUD_ARMOR, Vector2(232, 17))
		# Wide enough for a three-digit armor readout and its bar, no wider:
		# the plate is the status bar, not an empty shelf.
		vitals.offset_right = 464.0
		if health_value:
			health_value.position = Vector2(62, 0)
			health_value.size = Vector2(160, 84)
		if armor_value:
			armor_value.position = Vector2(294, 0)
			armor_value.size = Vector2(140, 84)
		for bar_name: String in ["HealthBar", "HealthBarBack", "ArmorBar", "ArmorBarBack"]:
			var bar: ColorRect = vitals.get_node(bar_name)
			bar.position = Vector2(232 if bar_name.begins_with("Armor") else 0, 92)
			bar.size = Vector2(200, 8)

func _vitals_icon(icon_name: String, texture: Texture2D, at: Vector2) -> TextureRect:
	var icon: TextureRect = TextureRect.new()
	icon.name = icon_name
	icon.texture = texture
	icon.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	icon.mouse_filter = Control.MOUSE_FILTER_IGNORE
	icon.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	icon.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	icon.position = at
	icon.size = Vector2(texture.get_width(), texture.get_height()) * 2.0
	vitals.add_child(icon)
	return icon

## The held gun's frame: an accepted reload, else how long ago it fired (fire,
## recovery or cycle stroke), else its raise after a switch, else rest. During
## a switch the old gun is still the one shown while it lowers. Melee keeps its
## own posing. Every canvas shows at two reference pixels a texel.
func _update_fp_frame() -> void:
	if fp_weapon == null:
		return
	var weapon: String = fp_motion.shown if not fp_motion.shown.is_empty() else current_fp_weapon
	if not viewmodel_textures.has(weapon):
		return
	var frame: Texture2D = null
	if weapon == current_fp_weapon and WeaponArt.FIRE.has(weapon):
		frame = WeaponArt.reload_frame(weapon, equipment_hud.state, equipment_hud.tick, fp_reload_motion.progress)
		if frame == null:
			frame = WeaponArt.frame_after_shot(weapon, fp_shot_age)
	if frame == null or frame == WeaponArt.IDLE.get(weapon):
		var raised: Texture2D = WeaponArt.draw_frame(weapon, fp_motion.raise)
		if raised != null:
			frame = raised
	# At rest the presenter's own table decides, so an offline candidate placed
	# in `viewmodel_textures` is what shows.
	if frame == null or frame == WeaponArt.IDLE.get(weapon):
		frame = viewmodel_textures[weapon]
	if fp_weapon.texture != frame:
		fp_weapon.texture = frame
	var canvas: Vector2 = Vector2(frame.get_size()) * FP_TEXEL
	if fp_weapon.size != canvas:
		fp_weapon.size = canvas

## Start the off-hand throw. Called when the local fighter's own grenade
## appears in an authoritative snapshot, never on the key press alone.
func show_grenade_throw() -> void:
	if not fp_juice_enabled or fp_throw_hand == null:
		return
	fp_throw_frames = [WeaponArt.GRENADE_READY, WeaponArt.GRENADE_THROW]
	fp_throw_time = 0.0
	_layout_fp_weapon()

## The same off-hand toss with the Proximity Mine. Called when the local
## fighter's own mine appears in an authoritative snapshot.
func show_mine_place() -> void:
	if not fp_juice_enabled or fp_throw_hand == null:
		return
	fp_throw_frames = [WeaponArt.MINE_READY, WeaponArt.MINE_PLACE]
	fp_throw_time = 0.0
	_layout_fp_weapon()

## How far the gun dips while the off hand throws.
func _throw_dip() -> float:
	if fp_throw_time >= WeaponArt.THROW_SECONDS or fp_weapon == null:
		return 0.0
	return fp_weapon.size.y * 0.42 * sin(PI * fp_throw_time / WeaponArt.THROW_SECONDS)

func _layout_throw_hand(at: Vector2) -> void:
	if fp_throw_hand == null:
		return
	var t: float = fp_throw_time
	fp_throw_hand.visible = t < WeaponArt.THROW_SECONDS and fp_juice_enabled
	if not fp_throw_hand.visible:
		return
	fp_throw_hand.texture = fp_throw_frames[0] if t < WeaponArt.THROW_READY_SECONDS else fp_throw_frames[1]
	fp_throw_hand.size = fp_weapon.size
	# Rises in from below, holds through the release, drops back out.
	var rise: float = clampf(t / 0.08, 0.0, 1.0)
	var fall: float = clampf((t - (WeaponArt.THROW_SECONDS - 0.08)) / 0.08, 0.0, 1.0)
	var lower: float = fp_weapon.size.y * 0.4 * ((1.0 - rise) + fall)
	fp_throw_hand.position = (at + Vector2(0.0, lower)).round()

## Still Here is a walk: no viewmodel, no vitals, no crosshair, whatever
## the camera does. The rest of first person is unchanged.
var walk_only: bool = false

func set_walk_only(enabled: bool) -> void:
	walk_only = enabled
	if enabled:
		set_fp_juice(false)
	# The match panel has nothing to say on a walk: no mode, no round.
	var panel: Control = get_node_or_null("Panel") as Control
	if panel != null:
		panel.visible = not enabled
	_refresh_mode_label()

func set_fp_juice(enabled: bool) -> void:
	if walk_only:
		enabled = false
	if not enabled:
		_cancel_critical_pulse()
	if fp_juice_enabled == enabled:
		return
	fp_juice_enabled = enabled
	if vitals:
		vitals.visible = enabled
	if crosshair:
		crosshair.visible = enabled
	if enabled and vitals_seal_plate != null:
		vitals_seal_plate.play_seal_cut(viewer_team, reduced_motion)
	if not enabled:
		fp_reload_motion.clear()
		fp_motion.reset()
		melee_view.reset()
		equipment_hud.visible = false
		if fp_muzzle:
			fp_muzzle.visible = false
		fp_muzzle_timer = 0.0
		if fp_weapon:
			fp_weapon.visible = false
		if damage_flash:
			damage_flash.visible = false
			damage_flash.modulate.a = 0.0
		if spawn_flash:
			spawn_flash.visible = false
			spawn_flash.modulate.a = 0.0
		if hit_marker:
			hit_marker.visible = false
		if grenade_warning != null:
			grenade_warning.reset()
		damage_flash_timer = 0.0
		spawn_flash_timer = 0.0
		hit_marker_timer = 0.0
		fp_kick_timer = 0.0
		fp_stab_timer = 0.0
		fp_shot_age = INF
		fp_throw_time = INF
		if fp_throw_hand != null:
			fp_throw_hand.visible = false
		fp_bob_t = 0.0
		fp_walk_speed = 0.0
		fp_bob_weight = 0.0
		current_fp_weapon = ""
		_clear_floating_damage()
	_refresh_fp_pennant()

## The carried flag, beside the viewmodel. Empty, or any other side, hides it.
func set_fp_carried_flag(team: String) -> void:
	fp_carried_team = team if team == "union" or team == "coalition" else ""
	_refresh_fp_pennant()

func _ensure_fp_pennant() -> void:
	if fp_pennant != null:
		return
	var root := Control.new()
	root.name = "FpPennant"
	root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	root.visible = false
	root.size = FP_PENNANT_SIZE
	var pole := ColorRect.new()
	pole.name = "Pole"
	pole.mouse_filter = Control.MOUSE_FILTER_IGNORE
	pole.position = Vector2(0, 6)
	pole.size = Vector2(12, 96)
	var border := ColorRect.new()
	border.name = "Border"
	border.mouse_filter = Control.MOUSE_FILTER_IGNORE
	border.color = MenuTheme.INK
	border.position = Vector2(12, 0)
	border.size = Vector2(108, 68)
	var cloth := ColorRect.new()
	cloth.name = "Cloth"
	cloth.mouse_filter = Control.MOUSE_FILTER_IGNORE
	cloth.position = Vector2(14, 2)
	cloth.size = Vector2(104, 64)
	# The floor is pale. Bone words need the same ink they have in the chip.
	var plate := ColorRect.new()
	plate.name = "Plate"
	plate.mouse_filter = Control.MOUSE_FILTER_IGNORE
	plate.color = MenuTheme.INK
	plate.position = Vector2(0, 78)
	plate.size = Vector2(176, 28)
	var words := Label.new()
	words.name = "Words"
	words.mouse_filter = Control.MOUSE_FILTER_IGNORE
	words.position = Vector2(6, 78)
	words.size = Vector2(164, 28)
	words.add_theme_font_override("font", MenuTheme.FONT)
	words.add_theme_font_size_override("font_size", MenuTheme.BODY)
	words.add_theme_color_override("font_color", MenuTheme.BONE)
	words.add_theme_color_override("font_outline_color", MenuTheme.INK)
	words.add_theme_constant_override("outline_size", 4)
	words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	root.add_child(pole)
	root.add_child(border)
	root.add_child(cloth)
	root.add_child(plate)
	root.add_child(words)
	add_child(root)
	fp_pennant = root
	fp_pennant_pole = pole
	fp_pennant_cloth = cloth
	fp_pennant_label = words

func _refresh_fp_pennant() -> void:
	_ensure_fp_pennant()
	var show: bool = fp_juice_enabled and fp_carried_team != ""
	fp_pennant.visible = show
	if not show:
		return
	fp_pennant_pole.color = MatchRules.team_body_color(fp_carried_team)
	fp_pennant_cloth.color = MatchRules.team_label_color(fp_carried_team)
	var key: String = "FLAG_WORLD_UNION" if fp_carried_team == "union" else "FLAG_WORLD_COALITION"
	fp_pennant_label.text = tr(key)
	_layout_fp_pennant()

## Left of the viewmodel, above the health numerals, clear of the crosshair.
func _layout_fp_pennant() -> void:
	if fp_pennant == null or not fp_pennant.visible or fp_weapon == null:
		return
	var view_size: Vector2 = get_viewport().get_visible_rect().size
	var block: Vector2 = fp_pennant.size
	var weapon_pos: Vector2 = fp_weapon.position
	var weapon_size: Vector2 = fp_weapon.size
	if weapon_size.x < 8.0 or weapon_size.y < 8.0:
		weapon_pos = Vector2(view_size.x * 0.5 - 240.0, view_size.y - 360.0)
		weapon_size = Vector2(482.0, 360.0)
	var x: float = weapon_pos.x - 18.0 - block.x
	var y: float = weapon_pos.y + weapon_size.y * 0.42
	var vitals_top: float = view_size.y - 148.0
	if y + block.y > vitals_top and x < 336.0:
		y = vitals_top - block.y - 8.0
	var center_x: float = view_size.x * 0.5
	if x + block.x > center_x - 28.0:
		x = center_x - 28.0 - block.x
	x = clampf(x, 12.0, maxf(12.0, view_size.x - block.x - 12.0))
	y = clampf(y, 12.0, maxf(12.0, view_size.y - block.y - 12.0))
	fp_pennant.position = Vector2(x, y).round()

func set_fp_weapon(weapon_name: String) -> void:
	if not vehicle_seat.is_empty():
		current_fp_weapon = weapon_name
		_hide_handheld_for_vehicle()
		return
	if not fp_weapon:
		return
	if not fp_juice_enabled or not viewmodel_textures.has(weapon_name):
		fp_reload_motion.clear()
		fp_motion.reset()
		fp_weapon.visible = false
		fp_weapon.texture = null
		current_fp_weapon = ""
		fp_shot_age = INF
		fp_muzzle_timer = 0.0
		fp_kick_timer = 0.0
		fp_stab_timer = 0.0
		if fp_muzzle != null:
			fp_muzzle.visible = false
		melee_view.reset()
		return
	var changed = weapon_name != current_fp_weapon
	current_fp_weapon = weapon_name
	# The old gun lowers and the new one comes up; melee arms have their own.
	var animate: bool = not reduced_motion and weapon_name not in ["Fists", "Shiv"]
	fp_motion.select(weapon_name, animate, fp_motion.shown not in ["Fists", "Shiv"])
	fp_weapon.material = _weapon_finish_material if PlayerRewards.gun_can_finish(weapon_name) else null
	# Distinct viewmodel pose per role (bone/gunmetal, not neon).
	if changed:
		fp_reload_motion.clear()
		melee_view.reset()
		fp_shot_age = INF
		fp_muzzle_timer = 0.0
		fp_muzzle.visible = false
		fp_weapon.modulate = MenuTheme.UNTINTED
		fp_weapon.scale = Vector2.ONE
		fp_weapon.pivot_offset = Vector2.ZERO
		fp_stab_timer = 0.0
		_apply_crosshair_for_weapon(weapon_name)
	_update_fp_frame()
	_layout_fp_weapon()
	fp_weapon.visible = weapon_name != "Fists" and not _scoped()
	melee_view.visible = weapon_name == "Fists"

## Keep every crosshair edge matching the part it sits behind: same visibility,
## same rectangle grown by a couple of pixels on each side.
func _sync_crosshair_edges() -> void:
	for part in crosshair_edges:
		var edge = crosshair_edges[part]
		if part == null or edge == null:
			continue
		edge.visible = part.visible
		if not edge.visible:
			continue
		edge.offset_left = part.offset_left - CROSSHAIR_EDGE_PAD
		edge.offset_top = part.offset_top - CROSSHAIR_EDGE_PAD
		edge.offset_right = part.offset_right + CROSSHAIR_EDGE_PAD
		edge.offset_bottom = part.offset_bottom + CROSSHAIR_EDGE_PAD

func set_aim_state(data: Dictionary) -> void:
	if fp_juice_enabled and own_aim.has("raise_ready_at") and not data.has("raise_ready_at") \
		and own_aim.get("weapon") == data.get("weapon"):
		# The server has raised this gun. Do not leave a short raise playing
		# the old cosmetic holster after the weapon can actually fire.
		fp_motion.settle()
	own_aim = data
	_update_aim_reticle()


func _update_aim_reticle() -> void:
	if aim_reticle == null:
		return
	var camera: Camera3D = get_viewport().get_camera_3d()
	var weapon: String = str(own_aim.get("weapon", ""))
	var matching_weapon: bool = weapon == "flechette" if vehicle_seat == "gunner" \
		else weapon.replace("_", "").to_lower() == current_fp_weapon.to_lower()
	var active: bool = fp_juice_enabled and not _scoped() and not own_aim.is_empty() \
		and matching_weapon and camera != null
	var was_visible: bool = aim_reticle.visible
	aim_reticle.visible = active
	if not active:
		if was_visible:
			_apply_crosshair_for_weapon(current_fp_weapon)
		return
	for part: Control in [crosshair_hbar, crosshair_vbar, crosshair_dot]:
		if part != null:
			part.visible = false
	_sync_crosshair_edges()
	var viewport_size: Vector2 = get_viewport().get_visible_rect().size
	var axis: float = viewport_size.y if camera.keep_aspect == Camera3D.KEEP_HEIGHT else viewport_size.x
	aim_reticle.present(int(own_aim["cone_microradians"]), camera.fov, axis, reticle_colour)


func _apply_crosshair_for_weapon(weapon_name: String) -> void:
	if not crosshair or not fp_juice_enabled:
		return
	# Bone grit crosshair shapes per role.
	var bone: Color = reticle_colour
	var ember: Color = reticle_colour
	var gun: Color = reticle_colour
	if crosshair_hbar:
		crosshair_hbar.visible = true
		crosshair_hbar.color = bone
	if crosshair_vbar:
		crosshair_vbar.visible = true
		crosshair_vbar.color = bone
	if crosshair_dot:
		crosshair_dot.visible = false
	match weapon_name:
		"Rail", "Sniper":
			if crosshair_hbar:
				crosshair_hbar.visible = false
			if crosshair_vbar:
				crosshair_vbar.visible = false
			if crosshair_dot:
				# The unscoped Sniper keeps a single pixel; the scope owns its reticle.
				var half: float = 1.0 if weapon_name == "Sniper" else 2.0
				crosshair_dot.visible = true
				crosshair_dot.color = gun
				crosshair_dot.offset_left = -half
				crosshair_dot.offset_top = -half
				crosshair_dot.offset_right = half
				crosshair_dot.offset_bottom = half
		"Scatter":
			if crosshair_hbar:
				crosshair_hbar.offset_left = -18.0
				crosshair_hbar.offset_right = 18.0
				crosshair_hbar.offset_top = -1.0
				crosshair_hbar.offset_bottom = 1.0
				crosshair_hbar.color = ember
			if crosshair_vbar:
				crosshair_vbar.offset_top = -18.0
				crosshair_vbar.offset_bottom = 18.0
				crosshair_vbar.offset_left = -1.0
				crosshair_vbar.offset_right = 1.0
				crosshair_vbar.color = ember
		_:
			if crosshair_hbar:
				crosshair_hbar.offset_left = -11.0
				crosshair_hbar.offset_right = 11.0
				crosshair_hbar.offset_top = -1.5
				crosshair_hbar.offset_bottom = 1.5
			if crosshair_vbar:
				crosshair_vbar.offset_top = -11.0
				crosshair_vbar.offset_bottom = 11.0
				crosshair_vbar.offset_left = -1.5
				crosshair_vbar.offset_right = 1.5
	# Whatever shape this weapon chose, put a dark edge behind it. A cream
	# crosshair over a tan floor is a crosshair nobody can see.
	_sync_crosshair_edges()

## The four ticks' resting rectangles (left, top, right, bottom offsets), read
## once from the scene so every zone shape returns to the same marker.
var _hit_mark_rects: Array[Rect2] = []

## Marker scale per zone: a bigger mark for a head or a weak spot, a smaller
## one for the legs. Level always: zones change size and colour, never angle.
const ZONE_MARK_SCALE: Dictionary[String, float] = {
	ShotZone.HEAD: 1.4, ShotZone.WEAK: 1.4, ShotZone.LEGS: 0.72, ShotZone.PLATE: 1.0,
}
## A plate's ticks keep only their outer part: a broken mark, in grey.
const PLATE_TICK_SHARE: float = 0.45

## Shape the hit marker for one zone. A plate is the grey broken mark; a
## head or weak spot is larger and held a little longer.
func _shape_hit_marker(zone: String) -> void:
	if hit_marker == null:
		return
	if _hit_mark_rects.is_empty():
		for mark: Node in hit_marker.get_children():
			if mark is ColorRect:
				var rect: ColorRect = mark as ColorRect
				_hit_mark_rects.append(Rect2(rect.offset_left, rect.offset_top, rect.offset_right, rect.offset_bottom))
	var broken: bool = zone == ShotZone.PLATE
	var index: int = 0
	for mark: Node in hit_marker.get_children():
		if not mark is ColorRect or index >= _hit_mark_rects.size():
			continue
		var rect: ColorRect = mark as ColorRect
		var rest: Rect2 = _hit_mark_rects[index]
		index += 1
		var left: float = rest.position.x
		var top: float = rest.position.y
		var right: float = rest.size.x
		var bottom: float = rest.size.y
		if broken:
			# Keep the end of each tick farthest from the centre.
			var horizontal: bool = absf(right - left) > absf(bottom - top)
			if horizontal:
				var cut: float = (right - left) * (1.0 - PLATE_TICK_SHARE)
				if absf(left) > absf(right):
					right -= cut
				else:
					left += cut
			else:
				var cut_v: float = (bottom - top) * (1.0 - PLATE_TICK_SHARE)
				if absf(top) > absf(bottom):
					bottom -= cut_v
				else:
					top += cut_v
		rect.offset_left = left
		rect.offset_top = top
		rect.offset_right = right
		rect.offset_bottom = bottom
	hit_marker.scale = Vector2.ONE * float(ZONE_MARK_SCALE.get(zone, 1.0))

func show_hit_marker(damage: int = 0, weapon_name: String = "", zone: String = "") -> void:
	# Light grit confirm when local / followed player scores a hit.
	if not fp_juice_enabled and client_mode == "SPECTATING":
		# Spectator follow path still gets a brief marker.
		pass
	hit_marker_timer = 0.18
	hit_marker_fade = 0.18
	if hit_marker:
		hit_marker.scale = Vector2.ONE
		hit_marker.visible = true
		var col = MenuTheme.alpha(MenuTheme.BONE, 0.95)
		if damage <= 0:
			# Dim, and shorter: the shot found a body and did not hurt it.
			col = MenuTheme.alpha(MenuTheme.MUTED, 0.7)
			hit_marker_timer = 0.12
		else:
			match weapon_name:
				"Rail":
					col = MenuTheme.alpha(MenuTheme.CYAN, 0.95)
					hit_marker_timer = 0.28
				"Sniper":
					col = MenuTheme.alpha(MenuTheme.BONE, 0.95)
					hit_marker_timer = 0.32
				"Scatter":
					col = MenuTheme.alpha(MenuTheme.EMBER, 0.95)
					hit_marker_timer = 0.14
				_:
					col = MenuTheme.alpha(MenuTheme.BONE, 0.95)
		var shown_zone: String = ShotZone.parse(zone) if damage > 0 else ShotZone.NONE
		match shown_zone:
			ShotZone.PLATE:
				# Grey, lifted enough to read over a dark chassis and a pale wall.
				col = MenuTheme.alpha(MenuTheme.MUTED.lightened(0.3), 0.95)
			ShotZone.WEAK:
				col = MenuTheme.alpha(MenuTheme.EMBER, 0.95)
				hit_marker_timer += 0.08
			ShotZone.HEAD:
				hit_marker_timer += 0.08
		_shape_hit_marker(shown_zone)
		hit_marker.modulate = MenuTheme.alpha(MenuTheme.UNTINTED, col.a)
		for mark: Node in hit_marker.get_children():
			if mark is ColorRect:
				(mark as ColorRect).color = MenuTheme.alpha(col, 1.0)
	if damage > 0:
		_spawn_floating_damage(damage, weapon_name)
	# Fire presentation already owns recoil. A hit must not kick twice.

## Update directional proximity warnings for live server-filtered grenades.
func update_grenade_warning(snapshot: Dictionary, viewer_pos: Vector3, basis: Basis, active: bool) -> void:
	if grenade_warning == null:
		return
	grenade_warning.reduced_motion = reduced_motion
	grenade_warning.apply_snapshot(snapshot, viewer_pos, basis, active)


## The shot that put a fighter down: the same four ticks, larger, in the
## danger colour, held a little longer than a hit. Critical head or weak-spot
## kills keep their wider burst shape so a fatal headshot reads at a glance.
func show_kill_marker(zone: String = "") -> void:
	if hit_marker == null:
		return
	var parsed: String = ShotZone.parse(zone)
	var critical: bool = parsed in [ShotZone.HEAD, ShotZone.WEAK]
	last_kill_zone = parsed if critical else ShotZone.NONE
	hit_marker_timer = 0.45
	hit_marker_fade = 0.3
	hit_marker.visible = true
	_shape_hit_marker(last_kill_zone)
	hit_marker.scale = Vector2.ONE * (1.85 if critical else 1.6)
	hit_marker.modulate = MenuTheme.alpha(MenuTheme.UNTINTED, 1.0)
	for mark: Node in hit_marker.get_children():
		if mark is ColorRect:
			(mark as ColorRect).color = MenuTheme.DANGER

## The hit confirm for one reported shot, from the server's facts: the damage
## sets a body hit's pitch, `zone` and `killed` pick their own tier.
func confirm_hit(damage: int, zone: String = "", killed: bool = false) -> int:
	if hit_chime == null:
		return -1
	return hit_chime.confirm(damage, zone, killed)

## How close a player is to dying, which is the one thing the HUD never said.
## A number for the exact figure and a bar for the glance, in the corner, read
## without looking away from the crosshair.
func set_vitals(hp: int, armor: int) -> void:
	if not vitals:
		return
	vitals.visible = fp_juice_enabled
	var hp_shown: int = maxi(hp, 0)
	if hp_shown > 25 or hp_shown == 0:
		_cancel_critical_pulse()
	var health_tint: Color = MenuTheme.DANGER if hp_shown <= 25 else (MenuTheme.EMBER if hp_shown <= 50 else MenuTheme.BONE)
	if health_value:
		health_value.text = str(hp_shown)
		# Low health is the one place the HUD is allowed to shout.
		health_value.add_theme_color_override("font_color", health_tint)
	if health_bar:
		var hp_fill: float = clampf(float(hp_shown) / float(PLAYER_MAX_HP), 0.0, 1.0)
		health_bar.size.x = HEALTH_BAR_WIDTH * hp_fill
		health_bar.color = health_tint
	var armor_shown: int = maxi(armor, 0)
	if armor_value:
		armor_value.text = str(armor_shown)
		# Armour at zero is not worth the ink.
		armor_value.modulate.a = 1.0 if armor_shown > 0 else 0.35
	if armor_bar:
		var armor_fill: float = clampf(float(armor_shown) / float(PLAYER_MAX_ARMOR), 0.0, 1.0)
		armor_bar.size.x = ARMOR_BAR_WIDTH * armor_fill

func show_fire_juice(weapon_name: String = "") -> void:
	if not vehicle_seat.is_empty():
		return
	_fp_fire_kick(weapon_name if weapon_name != "" else current_fp_weapon)

func set_vehicle_seat(seat: String) -> void:
	var changed: bool = vehicle_seat != seat
	vehicle_seat = seat
	if not seat.is_empty():
		_hide_handheld_for_vehicle()
		if changed and seat == "gunner":
			_apply_crosshair_for_weapon("Flechette")
	elif changed:
		set_fp_weapon(current_fp_weapon)
	if crosshair != null:
		crosshair.visible = fp_juice_enabled and seat != "driver" and not _scoped()

func _hide_handheld_for_vehicle() -> void:
	fp_reload_motion.clear()
	if fp_weapon != null:
		fp_weapon.visible = false
	if fp_muzzle != null:
		fp_muzzle.visible = false
	if melee_view != null:
		melee_view.visible = false
	if fp_throw_hand != null:
		fp_throw_hand.visible = false

## Retire a rejected local cue without touching authoritative hit feedback.
func cancel_fire_juice() -> void:
	fp_kick_timer = 0.0
	fp_stab_timer = 0.0
	fp_shot_age = INF
	fp_muzzle_timer = 0.0
	fp_muzzle_pending_update = false
	if fp_muzzle != null:
		fp_muzzle.visible = false
	if melee_view != null:
		melee_view.remaining = 0.0
	if fp_weapon != null:
		_update_fp_frame()
		_layout_fp_weapon()

## The flash a player sees for their own shot. The pawn has had one all along,
## but in first person the pawn is not what anyone is looking at, so until now
## the only feedback for pulling the trigger was the sound.
func _fp_muzzle_flash(weapon_name: String) -> void:
	if weapon_name == "Fists" or weapon_name == "Shiv" or _scoped():
		return
	if not fp_juice_enabled or not fp_muzzle or fp_muzzle_texture == null:
		return
	# Same colours the fighter's own flash uses, so the two read as one weapon.
	match weapon_name:
		"Rail":
			fp_muzzle.modulate = Color(0.72, 0.78, 0.82, 1.0)
		"Sniper":
			fp_muzzle.modulate = Color(1.0, 0.82, 0.6, 1.0)
		"Scatter":
			fp_muzzle.modulate = Color(0.95, 0.55, 0.28, 1.0)
		_:
			fp_muzzle.modulate = Color(0.92, 0.78, 0.55, 1.0)
	fp_muzzle.scale = Vector2.ONE * (0.5 if weapon_name == "Tack" else 1.1)
	fp_muzzle.visible = true
	fp_muzzle_timer = FP_MUZZLE_SECONDS
	fp_muzzle_pending_update = true

func _fp_fire_kick(weapon_name: String) -> void:
	if not fp_juice_enabled or not viewmodel_textures.has(weapon_name):
		return
	if weapon_name == "Fists":
		melee_view.punch()
		return
	if weapon_name == "Shiv":
		fp_stab_timer = FP_STAB_SECONDS
		_layout_fp_weapon()
		return
	# A gun with a drawn fire frame carries its own flash; the generic star
	# would sit over it.
	fp_motion.settle()
	if WeaponArt.FIRE.has(weapon_name):
		fp_shot_age = 0.0
		fp_shot_pending_update = true
		_update_fp_frame()
	else:
		_fp_muzzle_flash(weapon_name)
	if reduced_motion:
		fp_kick_timer = 0.0
		return
	fp_kick_timer = 0.12
	match weapon_name:
		"Tack":
			fp_kick_amount = Vector2(0, 18)
		"Rail":
			fp_kick_amount = Vector2(8, 22)
			fp_kick_timer = 0.18
		"Arc":
			fp_kick_amount = Vector2(1, 5)
			fp_kick_timer = 0.09
		"Sniper":
			# A heavier, slower shove than the Rail: the rifle settles back.
			fp_kick_amount = Vector2(4, 34)
			fp_kick_timer = 0.26
		"Scatter":
			fp_kick_amount = Vector2(14, 10)
			fp_kick_timer = 0.10
		"Rocket":
			fp_kick_amount = Vector2(6, 28)
			fp_kick_timer = 0.22
		"Article Blade", "ArticleBlade":
			fp_kick_amount = Vector2(-16, 8)
			fp_kick_timer = 0.18
		_:
			fp_kick_amount = Vector2(6, 8)

func _spawn_floating_damage(damage: int, weapon_name: String) -> void:
	if not damage_numbers:
		return
	var label = Label.new()
	label.text = str(damage)
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var col = MenuTheme.BONE
	match weapon_name:
		"Rail":
			col = MenuTheme.CYAN
		"Sniper":
			col = MenuTheme.BONE
		"Scatter":
			col = MenuTheme.EMBER
		_:
			col = MenuTheme.EMBER
	label.add_theme_color_override("font_color", col)
	label.add_theme_font_size_override("font_size", MenuTheme.BODY)
	var ox = randf_range(-28.0, 28.0)
	label.position = Vector2(ox, -20.0)
	damage_numbers.add_child(label)
	floating_damage_nodes.append({"node": label, "t": 0.0, "life": 0.55, "ox": ox, "motion_cancelled": reduced_motion})

func _update_floating_damage(delta: float) -> void:
	var keep = []
	for entry in floating_damage_nodes:
		var node = entry.get("node")
		if node == null or not is_instance_valid(node):
			continue
		entry["t"] += delta
		var t = float(entry["t"])
		var life = float(entry["life"])
		var progress = clampf(t / life, 0.0, 1.0)
		node.position = Vector2(float(entry["ox"]), -20.0 if bool(entry.get("motion_cancelled", false)) else -20.0 - progress * 48.0)
		node.modulate.a = 1.0 - progress
		if t < life:
			keep.append(entry)
		else:
			node.queue_free()
	floating_damage_nodes = keep

func _clear_floating_damage() -> void:
	for entry in floating_damage_nodes:
		var node = entry.get("node")
		if node != null and is_instance_valid(node):
			node.queue_free()
	floating_damage_nodes = []

func show_damage_flash() -> void:
	if not fp_juice_enabled:
		return
	if screen_flash != null:
		screen_flash.trigger("damage", damage_flash_colour(), 0.22)

## The edge colour of the joined player's damage cue: red with Blood on, a
## neutral bone with it off. Screen Flashes still decide whether it shows.
func damage_flash_colour() -> Color:
	return MenuTheme.DANGER if blood_enabled else MenuTheme.BONE

func show_crawler_scrabble_caption() -> void:
	if crawler_caption != null:
		crawler_caption.push_scrabble()

## One line of campaign chatter: the speaker label and the caption key.
func show_bark_caption(speaker_key: String, caption_key: String, union: bool = true) -> void:
	if bark_caption != null:
		bark_caption.push(speaker_key, caption_key, union)

## The joined player's death card: three lines, or empty to clear it.
## `seat` lowers it out of a watched teammate's line of fire.
func show_death_card(lines: PackedStringArray, seat: bool = false, recap: PackedStringArray = PackedStringArray()) -> void:
	if death_card != null:
		death_card.present(lines, seat, recap)

func hide_death_card() -> void:
	if death_card != null:
		death_card.clear()

## The clutch stamp, in the side's colour. Reduced motion lands the ink at rest.
func show_clutch(lines: PackedStringArray, team: String) -> void:
	if clutch_card == null:
		return
	clutch_card.reduced_motion = reduced_motion
	clutch_card.present(lines, MenuTheme.team_color(team) if MatchRules.TEAMS.has(team) else MenuTheme.EMBER)

func hide_clutch() -> void:
	if clutch_card != null:
		clutch_card.clear()

func show_spawn_flash() -> void:
	if not fp_juice_enabled:
		return
	if vitals_seal_plate != null:
		vitals_seal_plate.settle(viewer_team)


## --- Now playing ---------------------------------------------------------------
## Radio is small background flavour (VISION): one level two-line card at the
## lower right naming the station and the song or the radio state. It appears
## on a station, track or power change and leaves after a few seconds. No
## badge and no controls line in combat; the controls live in the match menu.

const RADIO_TOAST_HOLD: float = 4.0
const RADIO_TOAST_FADE: float = 0.6

var radio_card: PanelContainer = null
var radio_card_name: Label = null
var radio_card_title: Label = null
var radio_toast_info: Dictionary = {}
## Seconds since the toast was last shown; negative while hidden.
var radio_toast_age: float = -1.0

## Clear the radio card at once, for a place with no radio.
func hide_radio() -> void:
	radio_toast_age = -1.0
	if radio_card != null:
		_set_radio_toast_alpha(0.0)

## Lines shown for one radio state. Pure so tests can read every state.
static func radio_toast_lines(info: Dictionary) -> Dictionary:
	var station: String = str(info.get("station", "")).to_upper()
	var title: String = str(info.get("title", ""))
	match str(info.get("state", "")):
		"playing":
			return {"name": station, "detail": title, "muted": false}
		"held":
			return {"name": station, "detail": TranslationServer.translate("RADIO_STATE_HELD").format({"title": title}), "muted": true}
		"off":
			return {"name": TranslationServer.translate("RADIO_STATE_OFF"), "detail": station, "muted": true}
		"off_air":
			return {"name": station, "detail": TranslationServer.translate("RADIO_STATE_OFF_AIR"), "muted": true}
		"unavailable":
			return {"name": station, "detail": TranslationServer.translate("RADIO_STATE_UNAVAILABLE"), "muted": true}
		"idle":
			return {"name": station, "detail": TranslationServer.translate("RADIO_STATE_IDLE"), "muted": true}
	return {"name": TranslationServer.translate("RADIO_STATE_NONE"), "detail": "", "muted": true}

func show_now_playing(info: Dictionary) -> void:
	# The radio announces deferred; during scene exit the HUD may already be gone.
	if not is_inside_tree():
		return
	_build_radio_toast()
	radio_toast_info = info.duplicate()
	var lines: Dictionary = radio_toast_lines(info)
	radio_card_name.text = str(lines["name"])
	radio_card_title.text = str(lines["detail"])
	radio_card_title.add_theme_color_override("font_color", MenuTheme.MUTED if bool(lines["muted"]) else MenuTheme.BONE)
	radio_card_title.visible = not radio_card_title.text.is_empty()
	radio_toast_age = 0.0
	_set_radio_toast_alpha(1.0)
	# The card fits its text, so a short song does not carry an empty panel.
	if regions != null:
		regions.layout()

## Pixels the toast needs for its current text, frame included. The card is
## never wider than this, and never wider than its cap in `hud_regions.gd`.
func radio_toast_content_width() -> float:
	if radio_card == null:
		return 0.0
	var text_width: float = 0.0
	for line: Label in [radio_card_name, radio_card_title]:
		if not line.visible or line.text.is_empty():
			continue
		var font: Font = line.get_theme_font("font")
		var size: int = line.get_theme_font_size("font_size")
		# The pixel font draws capitals; measure them so nothing trims early.
		text_width = maxf(text_width, font.get_string_size(line.text.to_upper(), HORIZONTAL_ALIGNMENT_LEFT, -1, size).x)
	var frame: StyleBox = radio_card.get_theme_stylebox("panel")
	return ceilf(text_width + (frame.get_minimum_size().x if frame != null else 0.0) + 6.0)

## Advance the toast clock. Called from `_process`; tests call it directly.
func tick_radio_toast(delta: float) -> void:
	if radio_toast_age < 0.0 or radio_card == null:
		return
	radio_toast_age += maxf(delta, 0.0)
	var alpha: float = radio_toast_alpha(radio_toast_age)
	_set_radio_toast_alpha(alpha)
	if alpha <= 0.0:
		radio_toast_age = -1.0

static func radio_toast_alpha(age: float) -> float:
	if age < 0.0:
		return 0.0
	if age <= RADIO_TOAST_HOLD:
		return 1.0
	return clampf(1.0 - (age - RADIO_TOAST_HOLD) / RADIO_TOAST_FADE, 0.0, 1.0)

func radio_toast_visible() -> bool:
	return radio_card != null and radio_card.visible

func _set_radio_toast_alpha(alpha: float) -> void:
	radio_card.modulate.a = alpha
	radio_card.visible = alpha > 0.0

func _build_radio_toast() -> void:
	if radio_card != null:
		return
	radio_card = PanelContainer.new()
	radio_card.name = "RadioCard"
	radio_card.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var frame: StyleBoxFlat = MenuTheme.panel(MenuTheme.alpha(MenuTheme.INK, 0.72), MenuTheme.BORDER)
	frame.content_margin_left = 12
	frame.content_margin_right = 12
	frame.content_margin_top = 6
	frame.content_margin_bottom = 6
	radio_card.add_theme_stylebox_override("panel", frame)
	# Level: the toast is read mid-fight and never tilts or stamps.
	radio_card.rotation = 0.0
	var text: VBoxContainer = VBoxContainer.new()
	text.alignment = BoxContainer.ALIGNMENT_CENTER
	text.add_theme_constant_override("separation", 2)
	text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	radio_card.add_child(text)
	radio_card_name = _radio_line(MenuTheme.EMBER)
	radio_card_title = _radio_line(MenuTheme.BONE)
	text.add_child(radio_card_name)
	text.add_child(radio_card_title)
	add_child(radio_card)
	if regions != null:
		regions.layout()

func _radio_line(colour: Color) -> Label:
	var line: Label = Label.new()
	line.max_lines_visible = 1
	line.clip_text = true
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	line.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	# Same body size and uppercase pixel treatment as the rest of the HUD.
	var body_size: int = hud_style.body_font_size() if hud_style != null else MenuTheme.BODY
	MenuTheme.pixel_text(line, body_size, colour, 0)
	line.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return line
