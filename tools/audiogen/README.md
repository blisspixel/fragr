# Fragr: Local Exception audio generation

Developer-only tool that produces sound effects and music beds for the game through the ElevenLabs HTTP API and writes them as ordinary assets under `client/assets/audio/`. Players never run it. CI never runs it. The game never calls the API.

Crate: `tools/audiogen` (`localexception-audiogen`). Rust only, one HTTP dependency, tested without the network.

## Put in the key

Create an API key in the ElevenLabs dashboard, then pick one of these. Never commit the key.

PowerShell (current session only):

```powershell
$env:ELEVENLABS_API_KEY = "your-key"
```

Bash:

```bash
export ELEVENLABS_API_KEY="your-key"
```

Or put it in a `.env` file at the repository root. The tool reads `.env` automatically when the environment variable is unset and accepts `ELEVENLABS_API_KEY=...` or the shorter `elevenlabs=...`:

```text
elevenlabs=your-key
```

An existing key file outside the checkout can also be supplied explicitly:

```bash
cargo run -p localexception-audiogen -- --api-key-file /path/outside/checkout/elevenlabs.key quota
```

`.env` and `*.key` are gitignored. Keep credentials out of `.agents/`, which is disposable diagnostics and receipts. The tool never prints the key.

## Commands

Check remaining credits:

```bash
cargo run -p localexception-audiogen -- quota
```

The summary includes credit-extension eligibility, permission, maximum extension
and current overage when the API supplies them. Missing or null fields print
`unknown`, not `no` or zero. Inspect this alongside remaining quota before each
funded batch; the command does not change billing settings. The generator's
credit cap bounds estimates, not the provider's billing system.

New sound effects explicitly request `eleven_text_to_sound_v3`. A batch item can set `model` and the single-effect command accepts `--model`. An explicit v2 comparison is accepted through February 28, 2027 UTC. Historical manifests retain the model that made each file. [Sound effects guide](https://elevenlabs.io/docs/overview/capabilities/sound-effects)

New music jobs accept `music_v2` or `music_v2_5`. ElevenLabs removes `music_v1` on January 31, 2027. [Music guide](https://elevenlabs.io/docs/overview/capabilities/music)

One sound effect (24 kHz WAV by default, with the source channel count):

```bash
cargo run -p localexception-audiogen -- --max-credits 40 sfx --name fire_rail \
  --prompt "heavy railgun shot, electric charge crack then cold metallic ring, retro arcade, dry" \
  --seconds 0.9 --influence 0.6
```

One music bed (MP3 at 44.1 kHz and 128 kbps, which Godot streams):

```bash
cargo run -p localexception-audiogen -- music --name music/match_01 \
  --prompt "driving industrial synth-metal loop for a 90s arena shooter, 140 bpm, no vocals" \
  --length-ms 60000 --instrumental
```

Spoken lines for the news station and the Host (the default model is `eleven_v3`; `eleven_v4` is also accepted at the same one credit per character, and delivery tags such as `[sighs]` work on both):

```bash
cargo run -p localexception-audiogen -- voices
cargo run -p localexception-audiogen -- tts --name radio/news/generic-01-count --voice <voice_id> \
  --text "[sighs] Good evening. The Continuance lost count again." --stability 0.5
```

`voices` prints the account's default voices with ids. ElevenLabs states that every default voice expires on 2026-12-31, so a lasting role needs a voice the account keeps: a designed voice saved to the account, or a shared library voice with a long notice period (see Casting below). Spec items of kind `tts` take `text`, `voice`, optional `model`, `stability`, `format`, `title`. The scripts for the news station live in `specs/radio-news-scripts.json`. Cast the speakers and convert them into a batch spec (no credits spent), then generate:

```bash
cargo run -p localexception-audiogen -- batch --spec tools/audiogen/specs/perimeter-talk.json --dry-run
```

Caller clips (lines starting with `HOST:` and `CALLER:`) become multi-voice dialogues through the text-to-dialogue endpoint; spec items may also carry `lines` of `{voice_id, text}` directly. Match templates with `{placeholders}` are skipped until round-end data exists. Beds and the sung station ID are music items in `specs/radio-news-beds.json`.

Everything in a spec file (see `specs/sfx-core.json`):

```bash
cargo run -p localexception-audiogen -- batch --spec tools/audiogen/specs/sfx-core.json
cargo run -p localexception-audiogen -- batch --spec tools/audiogen/specs/sfx-core.json --only frag
```

## Casting

Search the shared voice library (a free GET; legacy custom-rate voices, which bill a credit multiplier, are excluded unless `--include-custom-rates` is passed):

```bash
cargo run -p localexception-audiogen -- library --search "narrator" --use-case narrative_story \
  --min-notice-days 365 --sort cloned_by_count --page-size 30
```

Each row prints the voice id, owner id, category, labels, notice period, rate, and preview URL. A library voice's owner can withdraw it; the notice period is how long the account keeps access afterwards.

Design a voice from a description, or remix one the account owns, into previews. Previews are candidates, so `--out-dir` is required and should sit outside `client/assets`. The request charges the preview text once for all previews, so it needs a finite `--max-credits` and leaves a pending receipt until the response is written:

```bash
cargo run -p localexception-audiogen -- --out-dir .agents/casting --max-credits 400 design \
  --name narrator/warm-a --description "..." --text "<100 to 1000 characters of a real line>" --seed 1
cargo run -p localexception-audiogen -- --out-dir .agents/casting --max-credits 400 design \
  --name narrator/warm-a-remix --remix <owned_voice_id> --description "slower, closer" --text "..."
```

This writes `<name>_<n>.mp3` previews and `<name>.design.json` with each `generated_voice_id`. The default design model is `eleven_ttv_v3`; `eleven_multilingual_ttv_v2` is also accepted. Keep one saved voice per role so every later line stays in the same voice:

```bash
cargo run -p localexception-audiogen -- save-voice --generated-voice-id <id> --voice-name "localexception narrator" \
  --description "..."
```

Saving charges no credits and uses one custom voice slot.

Useful flags on every command: `--dry-run` prints the exact request and the credit estimate and writes nothing, `--overwrite` replaces existing files (the default is to skip them), `--out-dir` changes the destination, `--max-credits N` refuses to start a run whose estimate exceeds N.

A live `batch` checks the account first. Before any paid request it reads the free subscription endpoint, prints the quota, and refuses unless `--max-credits` is set and is no more than the live remaining credits minus a 25,000-credit margin (`BATCH_QUOTA_MARGIN`). An unreadable quota refuses rather than assuming room. After the batch, including one that stopped on a failed job, it prints the quota again for reconciliation. `--dry-run` stays offline and free.

Music estimates reserve an additional 5 percent per track, rounded up, with a minimum of 15 extra credits. The local cap includes that reserve. Account usage can settle later and differ from the duration estimate. Keep holds until reconciliation.

Batch runs work in waves: `--prefix radio/rock/` selects a folder, `--limit 5` generates at most five new files, and files that already exist are skipped, so re-running the same spec continues where it stopped. Every batch prints `batch: K to generate, ~N credits estimated` before it calls the API.

Spec items may carry a `title` (recorded in the manifest and shown by the in-game radio) and, for music, `length_range_ms: [lo, hi]` instead of `length_ms`; the tool then picks a fixed length per track name inside the range, so a spec of 2 to 6 minute tracks stays varied and reproducible.

## Review radio music
Use the [station briefs](../../docs/lore/the-frequency.md#records-in-circulation)
to judge candidates. The tags describe the intended format. Older candidates
may miss it, especially on Parallax. Keep the original manifest as recorded.

For every new radio song, put the musical genre and **2060** in the actual
request prompt. Give it an audible consequence of this world, such as a
human group performing a synthetic soloist's simultaneous flows, a dance
reinvented on Mars from an incomplete Earth clip, or two lovers composing
halves of a duet months apart. Specify what changes in the rhythm, phrasing
or arrangement. Context is for the performer. Keep the date, station ID,
campaign references and exposition out of the lyrics.

For every station, write the dynamics into the brief. Name what carries the
groove, which part leads and what drops out when it comes in. Give a busy
chorus or drop a quieter answer. Keep the vocal or instrumental lead clear.
Avoid sustained shouting, piercing highs, pounding drums that bury the
melody and layers of distortion filling every beat.

Review at a consistent playback volume. Listen through the busiest section
and into the next one, then play another track without touching the volume.
Pass on a take if the mix wears you down or you need to turn it down to
hear the game. Matching loudness alone cannot fix an exhausting arrangement.

Check that a random entry point has momentum. Separate the long builds of
Parallax from the steady four-on-the-floor pulse of Sala 12. Choose house
or techno for each Sala 12 brief. For Blacktop FM, start with a
rock band, a catchy riff and a story someone in 2060 could tell a friend.
Keep the chorus tuneful and the guitars distinct from the singing.

Pick a form that suits the record. A club mix can develop around a single
vocal phrase. A rap record can run for one continuous verse. Give instrumentals a memorable lead.
Aim for roughly half vocal records per station and vary full song lengths
using `"length_range_ms": [135000, 360000]`. Inspect the actual spread
and check the monthly music allowance separately from credits before
reserving. The [early pop sessions](specs/port-aurora.json) preserve earlier
directions. Start fresh specs in an isolated folder to avoid collisions.


Our [compose request](https://elevenlabs.io/docs/api-reference/music/compose)
sends a text prompt, model, optional duration and instrumental flag.
Instrumental mode forces music without singing. Turning it off allows vocals.
Check each recording for actual singing, language, phrasing, stray speech,
a coherent ending and a distinct hook before counting it toward the split.
Generate a single pilot before committing to more of a new sound. A prompt
cannot guarantee word-for-word lyrics or who sings each line. Exact sections
need a [composition plan](https://elevenlabs.io/docs/eleven-api/guides/how-to/music/composition-plans),
which this tool does not send. Keep an independent running total of all music
minutes, including discarded takes, against the [plan limits](https://elevenlabs.io/music-terms).


The reviewer has seven music stations. The game lists two music stations and Open Line in `client/assets/audio/radio/stations.json`. New takes are generated into ignored candidate folders first. The `review` command opens a local page for listening to them next to the shipped tracks and marking each one keep or reject. It needs no key, spends no credits, and talks to nothing but loopback.

Generate candidates with an out dir whose `radio/<station>/` folders sit beside an `audiogen-manifest.json`, for example a batch spec with `"out_dir": "art/raw/radio-next"` and names such as `radio/rock/neon-rain`. Then run from the repository root:

```bash
cargo run -p localexception-audiogen -- review
```

It binds `127.0.0.1:6780` (`--port 0` picks a free port), prints the URL and opens the default browser (`--no-open` skips that). The seven music stations in [music-stations.json](specs/music-stations.json) include empty rotations and exclude Open Line. Each station shows its description, progress, pending songs and saved decisions. The selected station shows its total against the listening target of 30 (`--target`). The page opens on the first station with pending songs. Clear **Pending only** to see the full rotation with unreviewed tracks first. A song ending waits for your choice. Every track shows its source (shipped or candidate), title, duration, file, model and prompt from the nearest manifest.

| Key | Action |
|---|---|
| `K` / `D` | Keep / mark for deletion, then move to the next unreviewed track when auto-advance is on |
| `U` | Undo the last mark; with nothing to undo, unmark the current track |
| `Space` | Play or pause |
| `J` / `L` | Next / previous track |
| `Left` / `Right` | Seek 5 seconds, 30 with `Shift` |
| `1` to `9` | Jump to a station |

Click the waveform to seek. Decisions are written on every mark to `art/raw/radio-next/decisions.json` (`--decisions`), so closing the page or restarting the command loses nothing. Shipped tracks come from `client/assets/audio/radio/<station>/` (`--radio-dir`); candidates from `art/raw/radio-next/radio/<station>/` (`--candidates`). The server serves only audio files it listed from those two roots, answers only `Host: 127.0.0.1` or `localhost` on its own port, and accepts decisions only as same-origin JSON.

Delete saves a reversible decision. The source file stays intact during review. When listening is done, preview the promotion.

```bash
cargo run -p localexception-audiogen -- promote
cargo run -p localexception-audiogen -- promote --apply
```

Without `--apply` it only prints the plan. With it, each candidate keeper is copied to `client/assets/audio/radio/<station>/NN-slug.<ext>`, numbered after the station's highest existing track (on the news station a candidate named `ad-...`, `caller-...` and so on joins that series, so `ad-moon-soap` ships as `ad-09-moon-soap.mp3`), and gets an entry in `client/assets/audio/audiogen-manifest.json` copied from its candidate manifest entry (prompt, model, format, title, length), which is the record `radio.gd` reads. Rejected shipped tracks are deleted with their `.import` sidecar and manifest entry. A keeper without a candidate manifest entry has no provenance and blocks the run. A station that loses tracks may not end below 12 (`--min-tracks`, the radio's no-repeat window) unless `--force` is passed. Promoted candidates are recorded in the decisions file and hidden from the page, so a second run copies nothing twice. Afterwards run the Godot import (`tools/godot_check.sh`) to create `.import` files, check `git status client/assets/audio`, and stage with `git add -A client/assets/audio`. Promotion does not commit; the distribution basis in [Licensing of the output](#licensing-of-the-output) still applies.

## Campaign score takes

The campaign score (`client/assets/audio/README.md`, "Campaign score") ships two takes per slot, `client/assets/audio/score/<slot>/a.mp3` and `b.mp3`. Nick picks between them in game: the match menu's Score row switches the current level's take and the last story cue's take, and the game saves each pick in its settings file under `[score] takes`. None of these commands needs a key or spends credits.

Listen side by side outside the game, one tab per level or cue with its designed feeling, prompt and length:

```bash
cargo run -p localexception-audiogen -- review --score
```

`--score` switches the review page to `score/slots.json`, the shipped score folders and `.agents/score-review/decisions.json`. Marking a take Reject and running `cargo run -p localexception-audiogen -- promote --score --apply` removes it; a slot always keeps at least one take.

Collect the picks made in game:

```bash
cargo run -p localexception-audiogen -- score-picks
cargo run -p localexception-audiogen -- score-picks --save .agents/score-picks.json
```

The settings file defaults to Godot's user data folder for the project: `~/.local/share/localexception/settings.cfg` on Linux (or under ``), `~/Library/Application Support/localexception/settings.cfg` on macOS and `%APPDATA%\localexception\settings.cfg` on Windows; `--settings` names another. An unpicked slot plays take A.

Then delete every take that was not picked, with its `.import` file and manifest entry, in one step:

```bash
cargo run -p localexception-audiogen -- score-prune
cargo run -p localexception-audiogen -- score-prune --apply
```

Without `--apply` it only prints the plan. Slots without a pick keep both takes, and a slot whose pick no longer ships is reported and left alone. Afterwards run `tools/godot_check.sh` and stage with `git add -A client/assets/audio`.

## Measure loudness

A local, free BS.1770-4 / EBU R128 meter for WAV files (integer PCM or float, any channel count). It reports integrated loudness with the -70 LUFS absolute and -10 LU relative gates, loudness range (EBU Tech 3342), momentary and short-term maxima, sample peak and 4x oversampled true peak. Its tests pin it to the EBU Tech 3341 and 3342 reference signals, and it agrees with `ffmpeg -af ebur128=peak=true` to 0.1 LU on integrated loudness and 0.2 LU on range for the shipped score and radio files.

```bash
cargo run -p localexception-audiogen -- loudness capture.wav
cargo run -p localexception-audiogen -- loudness --check --json .agents/mix.json capture.wav
```

`--check` exits non-zero unless every file is inside the gameplay target from the 1.0 bar: -23 to -18 LUFS integrated and true peak at or below -1 dBTP. QA tour captures (`client/qa/mix-loudness.json`, `client/qa/mix-watch.json`) are the usual input; they are recorded after the Master limiter and before the Master volume, which defaults to 0.9 (about -0.9 dB).

`--level-to LUFS` rewrites each file in place as mono 16-bit PCM whose loudest 400 ms block reads that loudness, held under `--peak-ceiling` dBTP (default -1). It is for short placed clips such as footsteps; `--dry-run` only prints the gains.
## Benchmark jingle takes

Crackpot's certificate, the few seconds of hard-tuned pop that play when a benchmark run completes (`client/scripts/benchmark_jingle.gd`), ships six takes from `specs/benchmark-jingle-20261031.json`: three lyrics, two takes each, at `client/assets/audio/jingle/benchmark/<take>.mp3`. Nick picks one by ear with the Jingle buttons on the benchmark results screen; the game saves it as `[audio] benchmark_jingle` in the same settings file the score picks use, and an unpicked game plays 1A. Then delete the other five, with their `.import` files and manifest entries:

```bash
cargo run -p localexception-audiogen -- jingle-prune
cargo run -p localexception-audiogen -- jingle-prune --apply
```

Without `--apply` it only prints the plan, and with no pick saved it keeps every take. Once one take remains the results screen drops the picker by itself. Afterwards run `tools/godot_check.sh` and stage with `git add -A client/assets/audio`.

## What it writes

- The audio file at `<out-dir>/<name>.<ext>`. `pcm_*` formats become `.wav`, `mp3_*` become `.mp3`.
- `<out-dir>/audiogen-manifest.json`, one entry per generated name with the prompt, model, format, duration, channel count, byte size, and generation time. That is how anyone regenerates or audits an asset later.

Names are lowercase with `_`, `-`, and `/` for folders, no extension. They should match what the client loads, for example `fire_rail`, `hit_scatter`, `frag`, `round_start`, or `music/match_01`.

## Formats and tiers

- Sound effects default to `pcm_24000`, available on every paid tier. `pcm_44100` and `pcm_48000` need Pro or higher (checked 2026-10-02); 24 kHz cannot carry anything above 12 kHz, so full-band effects such as gunshots should request `pcm_48000`. MP3 is available everywhere.
- Music defaults to `mp3_44100_128`. Higher bitrates exist on higher tiers.
- The API does not document the channel count of PCM output. Measured on 2026-09-18 it is stereo, and the MP3 variant carries a stereo frame header. When you pass `--seconds`, the tool infers mono or stereo from the byte count and records it in the manifest. Without a duration, mono is assumed, so pass `--seconds` for effects.
- Sound effects run 0.5 to 30 seconds. Music runs 3 seconds to 10 minutes. `--loop` asks for a seamless loop on sound effects.

## Cost and limits

Sound effects and music cost credits per second of audio. Music is only enabled on paid plans. The API rate limits concurrent requests per tier; the tool retries on 429 and 5xx with backoff and stops on any other error. Run `quota` before a big batch.

## Licensing of the output

Output use depends on the service, model and plan terms. A paid subscription does
not by itself establish unrestricted distribution or an Apache-2.0 grant for music.
The [music model terms](https://elevenlabs.io/eleven-music-model-specific-terms)
restrict music-library distribution and define separate commercial game rights.
See [the refresh plan](../../docs/plans/radio-refresh.md) before publishing new
music. Keep request manifests and the applicable distribution basis. Existing
third-party notices and procedural CC0 assets are unaffected.
