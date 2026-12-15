# Audio assets

Two pipelines feed this directory. Every file is an ordinary asset the client loads by name; nothing here calls a network at runtime.

## Generated with `localexception-audiogen` (ElevenLabs, developer-only)

Sound effects and music produced by `tools/audiogen` (see `tools/audiogen/README.md`). Provenance for each generated file lives in `audiogen-manifest.json` next to it: prompt, model, format, duration, channel count, byte size, generation time. Regenerate with the batch specs under `tools/audiogen/specs/`.

The `lines/` folders use lowercase locale names and caption keys. `SpeakerCaption` pairs a recording with its translated line when queued and falls back to text alone. Each language has five Latch cues from Levels 12 through 16, ten lines across Levels 17, 18 and 20 and 30 Still Here lines.

Generated files are owned by the project under the ElevenLabs terms for the account that produced them and are distributed with the repository under its Apache 2.0 license. Sound effects are stereo 24 kHz 16-bit WAV by default (the API returns stereo PCM). Music and the spoken news station are 44.1 kHz MP3.

## Campaign callouts and Perimeter Talk

The 18 Union lines and 12 Latch lines use the keys in `client/i18n/story.*.po`.
English lives directly under `barks/`. The other folders are `es/`, `pt_br/`
and `zh_cn/`. The recording prompts include delivery cues before the spoken
caption. The new takes target -19 LUFS with peak limiting before MP3 encoding.
Only Union voices pass through the in-game radio filter.

The two entries in [the theme manifest](radio/perimeter-themes-manifest.json)
describe source recordings mixed into the spoken tracks. Morning opens Garden
Exchange and Evening opens Night Service. Each bed plays 19 dB below its source
level, with the host entering after 850 ms. The main manifest tracks the
finished files. The themes never enter the song rotation.

## Campaign score

An optional ambient score for the campaign, generated with `localexception-audiogen` from `tools/audiogen/specs/campaign-score-20261030.json` (ElevenLabs `music_v2_5`, instrumental). `score/slots.json` lists every slot: one bed per level and the epilogue (`l01` to `l20`, `epilogue`, by mission id) and the story cues (`cue-last-page` from `tools/audiogen/specs/last-page.json` for the exhaustion ending, `cue-l02`, `cue-l05`, `cue-l17`, `cue-l20` in their scene's `music` field; `cue-l18` after the turn in Level 18's square and `cue-l19` at Latch's choice in Level 19). Each slot ships two takes, `score/<slot>/a.mp3` and `b.mp3`, with manifest entries `score/<slot>/a` and `b`, while the in-game take setting remains available.

The beds are 160 seconds and the cues 45 to 80 seconds, encoded by the service as `mp3_44100_64`: 64 kbps stereo is about 0.48 MB a minute, half the 128 kbps used for radio songs, and the beds are slow, quiet pads mixed well under a station, where the lower rate costs little. `campaign_score.gd` plays the bed on the Radio bus (the Music volume) 7 dB under a station, overlaps its own loop by six seconds so there is no seam, dips under the Host, barks and heavy fighting, and rests during story pages and while the radio is on a station. Settings: `[score] enabled` and `[score] takes` (slot to `a` or `b`). A missing take falls back to the other; a slot with neither is silent.

After playtesting, `localexception-audiogen score-picks` prints the picks from the game's settings file and `localexception-audiogen score-prune --apply` deletes every unpicked take with its `.import` file and manifest entry (see `tools/audiogen/README.md`).

## Benchmark jingle

Crackpot's certificate, played once when a benchmark run completes, generated from `tools/audiogen/specs/benchmark-jingle-20261031.json` (ElevenLabs `music_v2_5`, with vocals, `mp3_44100_128`). Three lyrics, two takes each: `jingle/benchmark/1a.mp3` to `3b.mp3`, manifest entries `jingle/benchmark/<take>`. `benchmark_jingle.gd` plays the picked take on the Announcer bus, levelled per take to -18 LUFS from its measured loudness, and never while the Announcer setting is Off. Setting: `[audio] benchmark_jingle` (default `1a`). `localexception-audiogen jingle-prune --apply` keeps only the pick.

## Earlier procedural set (retired)

The first effect set was synthesised procedurally and dedicated to the public domain under CC0 1.0 Universal. It has been replaced by generated effects with manifest entries; the old files remain in git history.

The arena pad return cue is also original offline procedural audio. `bake_pad_return.gd` writes `pickup/pad_return.wav` and `pickup/pad_return-manifest.json` (format, seed, SHA-256); regenerate with `godot --headless --audio-driver Dummy --path client --script res://assets/audio/bake_pad_return.gd`. No external request, no charge. The same pad plays its pickup sound where it stands when somebody else takes it.

The M02 Crawler scrabble is a new original offline procedural cue. `bake_crawler_scrabble.gd` writes the WAV and a deterministic `crawler_scrabble-manifest.json` with its format, fixed seed and SHA-256. Regenerate from the repository root with `godot --headless --path client --script res://assets/audio/bake_crawler_scrabble.gd` using Godot 4.7.2-stable. It makes no external request and has no generation charge. Its caption is localized and remains visible when audio is muted.

The M02 ward and processing-floor machinery set is also original and baked offline. `m02/bake_soundscape.gd` writes four mono 24 kHz PCM WAVs and `m02/soundscape-manifest.json` with a fixed seed, purpose, length, loop flag, level measurements and SHA-256 for each file. Regenerate from the repository root with `godot --headless --path client --script res://assets/audio/m02/bake_soundscape.gd` using Godot 4.7.2-stable. The beds loop forward at their full length; the stop and release play once. No third-party recording, asset service, external request or generation charge is involved. The ward bed is set quieter than the mechanical stop and release, and the floor bed is set below the Crawler warning. Final mix balance still needs listening in a rendered M02 route.

## Files the client loads

The Repeater's short shot report is original offline procedural audio.
`tools/bake_repeater_audio.gd` writes mono 48 kHz signed 16-bit PCM with a fixed
seed. It combines a dry report, a low mechanical body and a short bolt click;
successive actual shot cues form the sustained rattle. It does not announce
warmup completion or add inferred hits. No external request or charge.

The M04 Notary set is original and baked offline.
`notary/bake_soundscape.gd` writes a quiet two-second ducted fan loop, a short
mechanical shutter and a grounded casing impact, with source/output hashes,
PCM bounds and level measurements in `notary/soundscape-manifest.json`.
Regenerate with `godot --headless --path client --script
res://assets/audio/notary/bake_soundscape.gd`, then import on the pinned engine.
Committed presets preserve mono 24 kHz 16-bit PCM and the fan loop. Fixed
spatial Effects pools follow nearby typed actors, resolved shots and actual
registered support contact; late joins do not replay old crashes. Captions
remain available when muted or when a sample is missing. M02's passive Notary
has no combat cue. External spend is $0.

The Jammer launch is an original offline cue. `jammer/bake_launch.gd` writes
the short mono 24 kHz PCM WAV and a source/output hash receipt. Regenerate with
`godot --headless --path client --script res://assets/audio/jammer/bake_launch.gd`
on the pinned engine. Confirmed server launches play through a fixed spatial
Effects pool; the firing pose alone produces no sound. There is no external
request, asset charge or weapon-gunshot substitution.

Occupied vehicles, the jetpack, the Paver's charge and strike, and a Sabotage
charge play reviewed recordings. The batch spec is
`tools/audiogen/specs/heard-machines-20261130.json`. Shipped files are mono
24 kHz PCM made from the stereo download: channels mixed, DC removed, peaks
brought under full scale, trailing silence trimmed on one-shots, and a short
crossfade on the boat and aircraft loops. `vehicle_audio.gd` and
`works_audio.gd` load those files and keep the synthesized cue when a file is
missing. `sabotage_audio.gd` already preferred a file of the same name.
Provenance is in `audiogen-manifest.json`.

| File | Used for |
|---|---|
| `vehicles/jeep.wav`, `vehicles/motorcycle.wav`, `vehicles/boat.wav`, `vehicles/light_aircraft.wav` | Occupied vehicle engine loops |
| `vehicles/jetpack.wav` | Jetpack thrust loop |
| `works/projector_charge.wav`, `works/work_thud.wav` | Paver projector charge and strike |
| `sabotage/beep.wav`, `sabotage/hum.wav`, `sabotage/arm.wav`, `sabotage/planted.wav`, `sabotage/defused.wav`, `sabotage/detonation.wav` | Sabotage charge timer, hum, arm, plant, defuse and blast |
| `fire.wav`, `hit.wav` | Fallback weapon fire and the generic hit (health drops without a resolved shot) |
| `fire_tack.wav`, `fire_flechette.wav`, `fire_rail.wav`, `fire_scatter.wav` | Per-weapon fire |
| `fire_repeater.wav` | The Repeater's short report, through the same firing-feedback seam |
| `shotgun/cycle.wav` | Shotgun pump clack (rack back, slam forward), 0.22 s after each blast, inside the 0.60 s cooldown |
| `hit_chime/body.wav`, `head.wav`, `kill.wav` | The shooter's hit confirm (`hit_chime.gd`): a steel tick pitched by the reported damage, a brighter ping when `shot_results` says `head`, a heavy clang for the frag; a stopped shot replays the tick low and quiet |
| `host/<kind>_<variant>.mp3` | The Host's voiced calls, one name-free recording per voiced `HostReactionKind` and variant (`host_voice.gd`, Announcer bus) |
| `hit_tack.wav`, `hit_flechette.wav`, `hit_rail.wav`, `hit_scatter.wav` | Impact of the gun a resolved shot names, once per struck body |
| `melee/fists.wav`, `melee/shiv.wav` | Melee swings (never a Crawler's leap contact) |
| `clerk/tell.wav`, `sweeper/tell.wav`, `heavy_sweeper/tell.wav`, `turret/tell.wav` | Union windup tells, `<kind>/tell.wav`, cut off when the windup ends |
| `down/body.wav`, `down/robot.wav` | Authoritative fall to zero health; the Notary keeps its crash |
| `pickup/weapon.wav`, `ammo.wav`, `cells.wav`, `health.wav`, `armor.wav` | The watched fighter's pickups |
| `dry_fire.wav` | The owner's dry trigger |
| `sniper/scope_out.wav`, `sniper/scope_in.wav` | Also the owner's accepted reload start (-10 dB, pitch 0.94) and finish (-8 dB, pitch 1.08), through `game_manager.gd`, until dedicated reload clips exist |
| `grenade/throw.wav` | A grenade first seen in flight |
| `fire_sniper.wav`, `sniper/scope_in.wav`, `sniper/scope_out.wav` | Sniper Rifle fire and scope transitions, through `l07_assets.gd` |
| `ranged_sweeper/tell.wav`, `ranged_sweeper/fire.wav` | Ranged Sweeper tell (paced to its windup, cut when it ends) and shot |
| `l07/curfew_chime.wav` | Level 7 curfew chime, named in `l07_assets.gd`; the level does not play it yet |
| `frag.wav` | Elimination stinger |
| `round_start.wav`, `round_end.wav` | Round cues |
| `crawler_scrabble.wav` | Spatial M02 Crawler warning cue |
| `pickup/pad_return.wav` | Spatial arena pad return: a weapon, health or armour pad back on its clock |
| `jammer/launch.wav` | Server-confirmed Jammer interference launch |
| `notary/fan.wav`, `notary/shutter.wav`, `notary/crash.wav` | M04 spatial fan, resolved photograph and grounded wreck |
| `footsteps/<take>/<set>_step_1..3.wav`, `<set>_land.wav`, `jump.wav` | Every walking fighter's running steps, landings and jump push-offs (`footsteps.gd`), by floor set `concrete`, `metal` or `tile` from the map's surface kits; two takes, `a` and `b` |
| `m02/ward_machine_loop.wav`, `m02/ward_machine_stop.wav` | Correction ward machinery and its shutdown |
| `m02/restraint_release.wav` | Latch's first restraint, the second bay and the optional side ward |
| `m02/floor_machinery_loop.wav` | Processing-floor spatial machinery bed |
| `radio/<station>/` | Radio tracks, grouped by station id; `radio/stations.json` names the stations |

The 2026-10-27 pass (`specs/hit-chime-scatter-20261027.json`,
`specs/host-calls-callum-20261027.json`) added the hit chime tiers, the pump
clack and the Host's calls, and laid an original procedural sub kick (a sine
sweeping 120 to 48 Hz) under the Shotgun blast, which keeps its K50 of -7.3.
Each manifest title records the take, the chain and the measured level. The
chime sits at K50 -14 (body), -13 (head) and -12 (kill); Host calls sit at
K50 -12 through a -3 dBFS peak limiter, mono 44.1 kHz MP3. Listening
acceptance remains separate from these measurements.

Loading paths: `client/scripts/player_pawn.gd` (per-weapon fire and hit, pump, melee, tells and falls), `client/scripts/game_manager.gd` (frag, round, Crawler, pickup and dry-trigger cues, and resolved-shot impacts), `client/scripts/hit_chime.gd` (hit confirm tiers, through `hud.gd`), `client/scripts/host_voice.gd` (Host calls), `client/scripts/grenade_effects.gd` (throw, bounce and blast), `client/scripts/m02_ward.gd` (ward and processing-floor cues), `client/scripts/radio.gd` (radio tracks, discovered through the manifest, never by directory listing). Import presets: keep WAV as samples, MP3 as streams, loop flags off unless the manifest marks a file as looping.

Two active [music stations](../../../docs/lore/the-frequency.md#records-in-circulation) carry records. Only Perimeter Talk carries spoken programming, including campaign references. The source MP3s stay intact. Each radio entry in stations.json records integrated loudness measured with FFmpeg ebur128. Playback targets -15 LUFS before the venue and ducking mix, with at most 3 dB boost or 6 dB attenuation. Speech targets -18 LUFS with the same trim limits.


The 2026-10-02 [sound pass](../../../docs/plans/sound-pass-20261002.md)
rebuilt the Shotgun from five full-band 48 kHz layers and added the pump cycle,
the cues listed above and the Level 7 set. New cues are mono 48 kHz 16-bit PCM
one-shots at or below -1 dBTP. `sound-pass-20261002.json` records every layer
(request, spec, source hash, trim, gain, delay, filter), the mix and finish
chains, the target and measured levels and the output hash. The Railgun, Rifle,
Railgun impact and generic hit were only turned down; their previous hashes are
recorded there. The raw Shotgun layers are kept byte for byte, outside the
import, in `client/art/audio/shotgun/`. Listening and in-game mix acceptance
remain separate from these measurements.

Radio controls in the match: C next station, N skip track, M play or pause.
Use D-pad left or right to tune, hold left for power or hold right to skip. A joined human reloads with R or D-pad down; the start
and finish of an accepted reload each play once. The carried count includes
rounds in each gun. Agents keep one count and do not reload.
Every switch shows a station card above the track toast. Radio ducks under Host
lines and sits lower while playing; Westbound never ducks for combat.

Footsteps, landing, lifts, gates, objective and menu cues are not built yet;
the sound pass plan ranks them.

## Footsteps

The recordings below retain their v2 provenance. New sound-effect jobs use v3. A comparison run can select v2 until its March 1, 2027 removal. [Sound effects guide](https://elevenlabs.io/docs/overview/capabilities/sound-effects)

Running steps, landings and jump push-offs for every walking fighter, generated with `localexception-audiogen` from `tools/audiogen/specs/footsteps-20261031.json` (ElevenLabs `eleven_text_to_sound_v2`, 154 credits). Three floor sets follow the map's registered surface kits (`footstep_surface.gd`): `concrete`, `metal` (service steel, lift panel) and `tile` (enamel, records tile, inspection glass); a map without kits is concrete. Each set has three step variants and a landing; one jump serves every floor.

Both takes ship, `footsteps/a/` and `footsteps/b/`, until Nick picks one by ear: the match menu's Footsteps button switches every fighter's feet at once and saves `[footsteps] take` (`a` by default). Prune the unpicked folder and its manifest entries by hand afterwards; the score's prune command does not cover footsteps.

Every clip was levelled after generation with `localexception-audiogen loudness --level-to -18 --peak-ceiling -1`: summed to mono (the game places it at the fighter's feet, so a baked stereo image would fight the panning) and scaled so its loudest 400 ms block reads -18 LUFS unless that would take its true peak over -1 dBTP. The levelled clips read -18.0 to -25.5 LUFS; the manifest titles say so. Range, rolloff and direction are measured by `client/scripts/test_footsteps.gd`.

## Mix and loudness

The Master bus opens with a hard limiter (`default_bus_layout.tres`: +3 dB pre-gain, -1.5 dB ceiling, so true peak stays at or under -1 dBTP). The gameplay target is -23 to -18 LUFS integrated (`docs/plans/fun-craft-targets.md` row 19). Measure a QA tour capture with `cargo run -p localexception-audiogen -- loudness --check <capture>.wav`; `client/qa/mix-loudness.json` (joined human in a fight) and `client/qa/mix-watch.json` (watched match) record one each. Combat near the listener ducks the radio and the campaign score through one rule, `combat_duck.gd` (`client/scripts/test_combat_duck.gd`).
