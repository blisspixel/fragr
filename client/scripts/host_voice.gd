extends AudioStreamPlayer
class_name HostVoice

## The Host's voiced calls on the Announcer bus. Each big moment has a
## name-free slot per variant, `res://assets/audio/host/<kind>_<variant>.mp3`,
## so recorded lines drop in without code: the caption carries the names, the
## clip never does. A missing clip is silence and the caption still shows.
## Text-only reactions never play. Presentation spacing also covers late
## packets arriving together, even when the server emitted them far apart.

## A clip started; the radio ducks for this long.
signal spoke(seconds: float)

const SLOT_DIR: String = "res://assets/audio/host/"
const SLOT_EXTENSION: String = ".mp3"
const BUS_NAME: StringName = &"Announcer"
## Extra duck after the clip ends, so the radio does not swell under the tail.
const DUCK_TAIL: float = 0.2
const FULL_GAP_MS: int = 8000
const SPARSE_GAP_MS: int = 24000
## The sparse mix keeps objective turns, exceptional feats and the first frag.
const SPARSE_KINDS: Array[String] = [
	"first_blood", "triple_frag", "quad_frag", "frag_storm", "untouchable",
	"last_standing", "flag_captured", "charge_planted", "match_point", "sudden_death", "tickets_low",
]
var _last_call_ms: int = -SPARSE_GAP_MS

## Tests inject a source: Callable(path: String) -> AudioStream or null.
var clip_source: Callable = Callable()


func _ready() -> void:
	bus = BUS_NAME if AudioServer.get_bus_index(BUS_NAME) >= 0 else &"Master"
	volume_db = -4.0


## The name-free slot a recording fills for one kind and variant.
static func slot_path(kind: String, variant: int) -> String:
	return SLOT_DIR + kind + "_" + str(variant) + SLOT_EXTENSION


## Voice a `host_reaction` when the announcer setting allows it and the slot
## has a recording. Returns whether a clip started.
func speak(data: Dictionary, announcer: int, now_ms: int = -1) -> bool:
	if announcer == LocalExceptionSettings.ANNOUNCER_OFF or not MatchRules.reaction_big(data):
		return false
	var kind: String = MatchRules.reaction_kind(data)
	var variant: int = MatchRules.reaction_variant(data)
	if kind.is_empty() or variant < 0:
		return false
	var sparse: bool = announcer == LocalExceptionSettings.ANNOUNCER_BIG_MOMENTS
	if sparse and kind not in SPARSE_KINDS:
		return false
	var now: int = Time.get_ticks_msec() if now_ms < 0 else now_ms
	if now - _last_call_ms < (SPARSE_GAP_MS if sparse else FULL_GAP_MS) or playing:
		return false
	if AudioServer.is_bus_mute(AudioServer.get_bus_index(bus)):
		return false
	var clip: AudioStream = _clip(slot_path(kind, variant))
	if clip == null:
		return false
	_last_call_ms = now
	stream = clip
	play()
	spoke.emit(clip.get_length() + DUCK_TAIL)
	return true


func _clip(path: String) -> AudioStream:
	if clip_source.is_valid():
		var injected: Variant = clip_source.call(path)
		return injected as AudioStream if injected is AudioStream else null
	if not ResourceLoader.exists(path):
		return null
	return load(path) as AudioStream
