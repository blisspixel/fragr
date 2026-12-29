# Fragr: Local Exception

Operating rules for coding agents and contributors. Start with `README.md`, `docs/VISION.md` and `docs/ROADMAP.md` (the "Full build order" is the only active sequence). **Fragr: Local Exception** is an agentic-first **3D** FPS with retro pixel surfaces: a twenty-level, five-episode authored campaign (`docs/CAMPAIGN.md`) and watch-or-join multiplayer where humans, agents and spectators share one match on Windows, Linux and macOS (vendor-neutral GPU paths; not branded as Doom or id). Product spine: watch by default, join anytime, leave anytime; fun and funny outside, serious engineering underneath.

## Layout and seams

- `server/` - Rust authoritative game server (tokio, WebSocket JSON, 20 Hz tick). Owns positions, damage, HP, frags, spawns, scoring, bots, rounds, maps and missions.
- `client/` - Godot (pinned in `.github/workflows/ci.yml` and `tools/godot/SHA512-SUMS.txt`), GDScript only. Thin presenter: render, audio, HUD, cameras, input. Never sim authority.
- `agent-adapter/` - MCP server over stdio (`observe`, `act`, `get_events`, `speak`, `join`, `leave`, `mission_ready`, `mission_continue`, `round_state`). Slow control plane, never the combat tick. No second campaign door.
- `agents/brain/` - example agent: a decision model picks intent a few times per second while a local controller plays every tick, behind a hard spend cap. Runs free on local rules or a loopback open-weights model.
- `tools/` - playtest harness (`playtest/`, runs in CI), Godot checks, QA tour and capture, asset tools (`audiogen/`, `spritegen/`), license notices.
- `docs/` - vision, roadmap, architecture, protocol, art bible, plans. `infra/` - home and VPS guides plus plan-only Terraform.
- **Canonical seams:** one logger (`tracing` + `EnvFilter`), serializer (`serde_json`), CLI parser (`clap` derive), HTTP client (`reqwest`, asset tools and brain only) and WebSocket stack (`tokio-tungstenite`). No Bevy, no lightyear. Adapter, playtest and brain share wire types from `localexception-server`. Before adding a second way to log, configure, serialize, retry or talk to the server, search the tree and reuse the existing seam.
- **Sources of truth (ranked):** (1) Source, tests, manifests, lockfiles, CI, `git` history; (2) `docs/protocol.md` for on-wire shapes; (3) `docs/ARCHITECTURE.md` and `docs/ROADMAP.md`; (4) this file. If prose and code disagree, code wins; fix the prose in the same change. Keep planned, implemented, shipped and proven distinct. `CLAUDE.md` is exactly `@AGENTS.md`.
- **Agent scratch directory:** `.agents/` (gitignored; disposable diagnostics and receipts, never credential storage).

| Concern | Home |
|---|---|
| Sim tick, pickups, bots, weapons, devices | `server/src/sim.rs`, `sim/` (grenade, mine, rocket, arc, blade, walker, vehicle, spawn, modes) |
| Shot geometry and evidence | `server/src/combat.rs`; `ShotResult`/`ShotTrace` in `protocol.rs`; `client/scripts/shot_effects.gd` |
| Movement and its mirror | `server/src/movement.rs`, `movement/`; `client/scripts/movement.gd`, goldens in `client/golden/` |
| Encounters and enemies | `server/src/encounters.rs`, `encounters/`; definitions in `maps/authored/encounters.rs` |
| Missions and epilogue | `server/src/mission/mNN.rs`, `maps/authored/mNN.rs`, `protocol/mNN.rs`, `mission/controller/mNN.rs`, `client/scripts/mNN_*.gd`; shared `mission.rs`; epilogue uses `epilogue` (`server/maps/epilogue-still-here.json`; `still_here_*.gd`, `epilogue_mission_state.gd`) |
| Run file, retries, continues, inventory | `server/src/mission/recovery.rs`, `mission/run_file.rs`, `run_file/store.rs`, `inventory.rs`, `protocol/loadout.rs`; `client/scripts/equipment_state.gd` |
| Maps, collision, spawns, navigation | `server/src/maps.rs`, `maps/`, `server/maps/`, `navigation.rs`, `sim/spawn.rs`; `client/scripts/arena_cover.gd`, `arena_materials.gd` |
| Match rules, modes, playlist | `server/src/rules.rs`, `rules/`, `sim/modes.rs`, `sim/playlist.rs`, `protocol/rules.rs`; `client/scripts/match_rules.gd` |
| Sessions, sockets, access, tickets, resume | `server/src/session.rs`, `net.rs`, `access.rs`, `join_ticket.rs`, `resume.rs` |
| Status, metrics, desk, board, LAN beacon | `server/src/metrics.rs`, `desk.rs`, `board.rs`, `sheet.rs`, `announce.rs`, `operator.rs` |
| Server CLI, tick loop, local campaign | `server/src/main.rs`, `run.rs`, `local.rs`; `client/scripts/local_match.gd`, `local_process.gd` |
| Wire types and MCP tools | `server/src/protocol.rs`, `protocol/`, `docs/protocol.md`; `agent-adapter/src/mcp.rs`, `main.rs` |
| Client match, HUD, menus, settings, story | `client/scripts/game_manager.gd`, `net_client.gd`, `hud.gd`, `combat_feed.gd`, `player_pawn.gd`, `spectator_cam.gd`, `boot_menu.gd`, `menu_theme.gd`, `menu_focus.gd`, `settings.gd`, `settings_panel.gd`, `render_quality.gd`, `arena_sky.gd`, `scene_player.gd`, `client/i18n/` |
| Records, benchmarks, assets, packages | `server/src/statistics.rs`, `bench.rs`, `trace.rs`; `client/scripts/player_records.gd`, `player_rewards.gd`, `benchmark_*.gd`, `frame_stats.gd`, `install_check.gd`; `client/assets/` (nearest, no mipmaps); `tools/audiogen`, `tools/spritegen`, `tools/licenses`; `.github/workflows/release.yml` |

Env vars: `LOCALEXCEPTION_SERVER`, `LOCALEXCEPTION_SOLO`, `LOCALEXCEPTION_MAP`, `LOCALEXCEPTION_AGENT_NAME`, `LOCALEXCEPTION_SERVER_BIN`, `LOCALEXCEPTION_JOIN_SECRET`, `LOCALEXCEPTION_JOIN_AUDIENCE`, `LOCALEXCEPTION_ORIGIN_ALLOW`, `LOCALEXCEPTION_SPECTATOR_TICKET`, `LOCALEXCEPTION_RUN_DIR`, `LOCALEXCEPTION_TIP_CAPTURE_DIR`, `RUST_LOG`, `ELEVENLABS_API_KEY`, plus `LOCALEXCEPTION_BIND`, `LOCALEXCEPTION_BOTS`, `LOCALEXCEPTION_MAP_ROTATE` and `GODOT_BIN` for `tools/solo_scrap.sh`.

<!-- agent-baseline v1. Shared across repositories. Edit the canonical copy, not this block. -->
## Working agreements

### Start tidy, stop tidy
Work here may come from several agent tools, and sessions can end partway through a task.
- **Check first.** Before new work, run `git fetch --prune`, then check `git worktree list`, local and remote branches, and open PRs. Finish, merge or park leftover work instead of starting a parallel attempt. Squash merges hide merged work from ancestry, so check PR state, not only `git branch --merged`.
- **Checkpoint and hand off.** Commit and push at meaningful checkpoints. Before stopping, leave a short handoff note in the PR or commit message saying what is done and what is next.
- **Keep the tree clean.** Fixtures, scratch scripts, logs and generated output go only in the designated test or temp locations or this repository's gitignored agent scratch directory. Remove scratch artifacts before finishing.
- **Leave no orphans.** Merge promptly, delete merged branches, and close finished PRs and issues. Remove a worktree or branch only once its work is merged or pushed, never with `--force`. Run `git worktree prune` for entries whose directories are gone.
- **Goal state.** One `main` with CI passing. Never leave `main` red or work stranded on a side branch.
- **Ask when unclear.** If it is unclear whether leftover work should be finished, kept or removed, stop and ask instead of guessing.

### Evidence over assertion
- Done means the repository's own checks pass on the exact revision and the evidence matches the claim: a test, a smoke run, a measurement. Say which commands ran and what they showed.
- The author of a change never certifies its own work. Tests you wrote or changed are judged by CI or an independent reviewer, not by your summary.
- Never weaken, skip or delete a check, test or lint rule to get green. Fix the root cause, or stop and report.

### Stay current
- Use the latest stable release of dependencies, toolchains, actions and base images. Pins and lockfiles exist for reproducibility and are bumped by automation; they are never a reason to stay on an old version.
- Never downgrade or pin back to make CI pass. A hold needs a reason, a linked upstream issue and an expiry date, and is tracked as debt.
- Fix security advisories by updating.

### Privacy, spend and CI
- Privacy first: no telemetry, analytics or phone-home code. Network calls only for the product's stated purpose.
- No paid service calls, cloud resources or new spend without the owner's explicit approval. Add a dependency only with a stated need.
- Private repositories run CI only on the self-hosted runners, with no hosted fallback. Public repositories never use self-hosted runners.
- Never cancel CI runs, and never set `cancel-in-progress: true`.

### Writing and attribution
- No AI or tool attribution anywhere: no `Co-authored-by` trailer naming a tool, model or bot, no "Generated with" lines, and no tool names as credit in commits, PRs, issues, release notes, comments or docs.
- No em dashes, en dashes or emoji in anything written to the repository or forge.
- Instruction files name no individuals. Say "the owner" or "the maintainer".
<!-- end agent-baseline v1 -->

## Verify

These match `.github/workflows/ci.yml`. If CI and this list disagree, fix one in the same PR.
Toolchain: Rust is pinned in `.github/workflows/ci.yml` and `Dockerfile` (edition in `Cargo.toml`); Godot is pinned in `.github/workflows/ci.yml` and `tools/godot/SHA512-SUMS.txt`. Do not restate versions here.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run -p localexception-server --release --locked -- --bench 16 --bench-ticks 1200 --map 1 --bench-check --bench-assert --seed 42 --bench-trace .agents/trace-compare/ubuntu-24.04/trace.ndjson
cargo llvm-cov --workspace --locked --fail-under-lines 90 -- --test-threads=2
cargo build --workspace --release --locked
cargo deny check licenses bans sources   # advisories are reported, not blocking
bash tools/check_action_pins.sh && bash tools/test_action_pins.sh && bash tools/test_check_godot_archive.sh
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --frag-limit 3 --time-limit-seconds 45 --assert --report .agents/playtest/ci.json
cargo run -p localexception-playtest --release --locked -- --campaign-survey --survey-seeds 1 --seed 42 --max-seconds 600 --report .agents/playtest/ci-campaign.json
cargo run -p localexception-playtest --release --locked -- --campaign-survey --survey-mission m19-teaching --survey-seeds 1 --seed 42 --max-seconds 600 --report .agents/playtest/ci-m19-teaching.json
cargo run -p localexception-playtest --release --locked -- --campaign-survey --survey-mission m19-market --survey-seeds 1 --seed 42 --max-seconds 600 --report .agents/playtest/ci-m19-market.json
cargo run -p localexception-playtest --release --locked -- --campaign-survey --survey-mission m19-departure --survey-seeds 1 --seed 49 --max-seconds 400 --report .agents/trace-compare/ubuntu-24.04/m19-departure.json
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --mode tdm --frag-limit 6 --time-limit-seconds 60 --assert --report .agents/playtest/ci-tdm.json
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --mutator rail-only --frag-limit 3 --time-limit-seconds 45 --assert --report .agents/playtest/ci-rail-only.json
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --mode tdm --mutator licence-to-kill --frag-limit 6 --time-limit-seconds 60 --assert --report .agents/playtest/ci-tdm-licence.json
cargo run -p localexception-playtest --locked -- --ctf-route-smoke --report .agents/playtest/ci-ctf-route.json
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --mode ctf --map 4 --tiers reflex,planner --capture-limit 1 --time-limit-seconds 180 --max-seconds 240 --assert --ctf-contested --report .agents/playtest/ci-ctf.json
cargo run -p localexception-playtest --locked -- --sabotage-route-smoke --report .agents/playtest/ci-sabotage-route.json
cargo run -p localexception-playtest --locked -- --agents 4 --rounds 1 --mode sabotage --map 4 --tiers reflex,planner --time-limit-seconds 105 --max-seconds 160 --assert --sabotage-contested --report .agents/playtest/ci-sabotage.json
bash tools/playtest_roster.sh   # mixed clients across all eight maps
cargo build -p localexception-server -p localexception-playtest --release --locked
target/release/localexception-playtest --soak --soak-seconds 120 --soak-sample-seconds 15 --soak-bots 4 --agents 4 --soak-spectators 2 --soak-map-rotate --assert --soak-log .agents/soak/ci.ndjson
```

Godot (the `godot` CI job; on Windows use Git Bash and set `GODOT_BIN` to the pinned binary):

```bash
cargo build -p localexception-server --release --locked  # required by the real local-launch harness
bash tools/godot_check.sh        # import, parse and harness runs; logs under .agents/godot-check-*
bash tools/test_m02_carry.sh     # saved M01 departure and M02 retry
bash tools/test_godot_check.sh   # the checker still catches failures
```

Other CI jobs: `container` (`docker compose build server`, `docker compose up -d --no-build`, probe `GET /status` for `health.status: ok`, `docker compose down`), `terraform` (`fmt -check`, backend-free `init`, `validate`, `test` in `infra/terraform`, never apply), `portability` (Windows/macOS tests, seeded trace leg and Godot checks), and report-only `trace-newer-glibc` / `trace-compare` (`localexception-playtest --compare-traces`, #698). Playable smoke: `cargo run -p localexception-server -- --bind 127.0.0.1:6767 --bots 4`, Godot client (`J` join, `L` leave), `cd agent-adapter && cargo run -- scripted-bot --name Probe`, `cargo run -p localexception-brain -- play --name Brain --max-seconds 30`. Run focused checks while iterating and the full suite before claiming completion. A command that never ran did not pass; report it as not run.

## Repository gates

- **Quality bar:** Golden slice first (hero map Central Parking plus campaign Level 1 set the craft bar). Look at visuals by capturing stills and motion (`tools/qa_tour.sh`) and iterating until they look right; no tilted UI text. Stay consistent with canon (`docs/lore/`, `docs/design/`, `docs/ART_STORY_BIBLE.md`); radio is a small GTA-style feature, never the plot. Feel over feature count. No backward compatibility before 1.0 (one current save schema, wire shape and settings file; refuse old data clearly). Plans in `docs/plans/` are optional and only for multi-PR efforts; prefer fewer, bigger owners.
- **Spend and asset credits:** Local play and LAN cost $0; paid calls never run in CI or at player runtime by default. Any new cash charge, cloud apply or new paid service needs the owner's written approval first, within the $50 cap. The owner authorizes using the funded Higgsfield balance and included Meshy and ElevenLabs plan credits for integrated, visible assets through `tools/spritegen` and `tools/audiogen` only: run the free live balance check, price the exact operation, set an explicit batch ceiling within usable balance, write a durable reservation to the ledger, retain uncertain holds, and reconcile actual usage afterwards. No purchases, renewals, top-ups or overages. Native ceilings: `localexception-spritegen` `HARD_CAP_USD` $40 with `--max-spend-usd`; `meshy-gen --max-credits` 1 to 1,900; selected ElevenLabs SFX/music ship with `audiogen-manifest.json` provenance (owner authorization, 2026-10-23). Brain inference runs only through `agents/brain` with `--max-spend-usd` (code ceiling $5/run, ledger in `.agents/spend/`).
- **Authority and boundaries:** The Rust server decides every game outcome; Godot never decides combat. Movement in `server/src/movement.rs` has a GDScript mirror (`client/scripts/movement.gd`) and golden vectors; change and verify both together. Humans and agents share one discrete action channel; MCP is never on the 20 to 60 Hz combat tick. Transport is WebSocket JSON on `0.0.0.0:6767` (UDP is a planned, measured spike in `docs/TRANSPORT.md`; LAN presence is UDP 6768). Languages: Rust and GDScript plus existing shell wrappers only. Commit `Cargo.lock` and verify with `--locked`.
- **Ordering and security:** `MapInfo` precedes matching mission facts and initial broadcasts. Access lists refuse before any slot, seat or status answer. Never kill a listener by port or process name. Never rewind ticks, input sequence or inventory within a process. Treat network input, provider replies, files and model output as untrusted. Never commit or print credentials (use env vars or ignored `.env`), never log join tickets or resume tokens, and `/status` never exposes an address, callsign, id or token. Preserve required third-party license text; product names are allowed for actual integrations, never authorship.
- **Tests, lints and coverage:** Rust tests are inline `#[cfg(test)]` modules (bulk suite in `server/src/tests.rs`); fake transports for providers, ephemeral loopback for game tests, never paid/external calls. Lint policy is `[workspace.lints]` in `Cargo.toml` (`unsafe_code` forbidden, no `dbg!`, `todo!`, `unimplemented!`). Coverage floor is an unfiltered 90 percent of workspace lines. New GDScript uses explicit types, typed containers and boundary validation. Godot can exit 0 after errors: require clean exit, clean logs and PASS markers, and register new harnesses in `tools/godot_check.sh`.
- **Evidence and releases:** Sim/bot rules need deterministic tests in `server/src/tests.rs`; campaign routes need seeded rule and failure-path tests; wire/MCP changes need two-sided tests plus `docs/protocol.md` and `agent-adapter/README.md` updates; player-visible changes need Godot checks plus inspected `tools/qa_tour.sh` stills/motion (`tools/qa_tour.sh --publish` before release tags or README surface changes; keep `README.md` to at most two stills and put additional views in `docs/screenshots/README.md`); performance claims need a measurement table; generated assets need manifest provenance and in-game inspection. Keep headless checks, inspected visuals, performance measurements, fresh-player acceptance and hosting evidence distinct.
- **Branching, PRs and issues:** Lanes push to temporary branches; each wave ships as one PR from an integration branch. Branch, PR, pass CI (the required `test` check needs both `workspace` and `coverage`), squash merge. Use conventional commits (`feat:`, `fix:`, `docs:`, `ci:`, `chore:`, `test:`), subject under 72 chars. Tag `vMAJOR.MINOR.PATCH` with release notes when a merge changes what a player or host sees. Before closing any issue, leave a closeout note with what changed, locations/PR/commit, exact verification run (passed/failed/blocked/not run), acceptance reconciliation and remaining scope.
- **Out of scope unless the owner asks:** Cloud apply, new paid services, a browser client, a Bevy rewrite, renaming the product, matchmaking or accounts before the exposed server is proven.

## Deeper docs

- [README](README.md), [Vision](docs/VISION.md), [Roadmap](docs/ROADMAP.md), [Architecture](docs/ARCHITECTURE.md), [Protocol](docs/protocol.md)
- [Campaign](docs/CAMPAIGN.md), [Art and Story Bible](docs/ART_STORY_BIBLE.md), [Lore](docs/lore/README.md), [Benchmark](docs/BENCHMARK.md), [Transport](docs/TRANSPORT.md)
- [Hosting](docs/HOSTING.md), [Infra](infra/README.md), [Asset Pipelines](docs/plans/meshy-pipeline.md) and [Higgsfield](docs/plans/higgsfield-pipeline.md)
- Nested guidance: a package needing tighter rules may add a nested `AGENTS.md`; closest file wins for local detail while these gates still apply.
