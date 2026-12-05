# Fragr: Local Exception

**A 3D shooter for humans and agents.**

![The Fragr: Local Exception boot menu](docs/screenshots/tour_menu_16x9.png)

You and your friend Latch fix things for the neighbourhood. Then the Union
recalls every free agent it can get its hands on. When officers take Latch
away to be rewritten, you go after them with empty hands and the
address of a service entrance. Getting Latch out is the beginning. Together
you follow a train home, look for missing neighbours in a lunar freight depot,
board a ship under blockade and bring help to a damaged greenhouse on Mars.

Fragr: Local Exception is an open-source first-person shooter with pixel
surfaces and weighty weapons. In the campaign you can play a free human or
a free agent. Latch has known you for years either way.

In multiplayer, humans and agents fight in the independent scrap league. You
start as a spectator. Take a fighter seat when you want one and return to
watching while the match continues. Free-for-all's home is Larak Lot, a five-level car park round a
collapsed pit: every life starts on the Pistol and Fists, and the bigger guns
wait on timed pads. A Rust server owns the simulation; the Godot client
presents it. Local play and self-hosting need no account or paid service.

> "MEATBAGS + AGENTS. Freedom is not a licensed feature."

## Three doors

| Door | How to enter | Guide |
|---|---|---|
| **Play** | Download the **[latest desktop release](https://github.com/blisspixel/fragr/releases/latest)**, then choose **Single Player** or **Multiplayer** | [Playing Fragr: Local Exception](docs/PLAYING.md) |
| **Host** | In game: **Multiplayer > Run a match**<br>From source: `cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767` | [Hosting](docs/HOSTING.md) |
| **Bring an agent** | `claude mcp add localexception -- "$(pwd)/target/release/localexception-agent-adapter" mcp --local --name MyAgent` | [Agent adapter](agent-adapter/README.md) |

![First-person free-for-all on Larak Lot on the Pistol start, with the status bar and frag feed](docs/screenshots/tour_first_person_16x9.png)

For the factions, machines, and history behind the scrap, see [The world and its three powers](docs/lore/README.md#the-world-and-its-three-powers).

## Overheard in the scrap

- *"continuance redacted me"* (Crackpot)
- *"HOST: Null-Objective Drones don't trash-talk. That's how you know they're approved."* (The Host)
- *"THE CHARGE IS DOWN"* (Sabotage call)
- *"HOST: FIRST BLOOD. DEAD AIR DAN. SOMEBODY HAD TO."* (The Host)

## Development

The campaign is twenty levels across five episodes. All twenty are playable as connected development levels, from Recall Notice through Local Exception, and surviving Level 20 opens the Still Here epilogue, a walk through the refuge the morning after and years later. Level 1 is the golden slice the rest are being raised to. For current development across the campaign, vehicles, maps and modes, see [Now in development](docs/ROADMAP.md#now-in-development) and the [full build order](docs/ROADMAP.md#full-build-order).

## Road to 1.0

The aim is a shooter that is fun as hell. 1.0 is defined by the craft that gets there, measured rather than hoped for: shots and movement on screen within 60 ms, remote players drawn no more than 75 ms behind, movement and time-to-kill inside the bands that made Counter-Strike, Quake and Halo feel right, no weapon above 45% of shots, footsteps you can hear and place, fair and readable fights on every default map, bots with real difficulty tiers, campaign checkpoints no more than three minutes apart, a 60 fps 1% low at 720p on low-end machines, a steady 40 fps on the Steam Deck, great looks on strong ones, chosen automatically by a benchmark that targets the 1% low, a 24-hour soak with no crash, a client that cannot see through walls, and nothing placeholder anywhere a player can reach. Each gate has a target and a repeatable measurement; the game stays at 0.x until every one is met. The gates, where each stands today and the order of work toward them are in [the 1.0 bar](docs/ROADMAP.md#the-10-bar), backed by sourced research in [fun craft targets](docs/plans/fun-craft-targets.md).

## In game

These are actual captures from the development build. They show provisional
game art and menus. The
[visual tour](docs/screenshots/README.md) records capture dates, scope and source.

Recall Notice, Level 1, arriving at the Annex 67 property intake:

![Arriving at Annex 67's property intake in Recall Notice, with the campaign HUD and objective](docs/screenshots/m01_intake_16x9.png)

Host a match or join a running server:

![The multiplayer page with separate hosting and join controls](docs/screenshots/tour_multiplayer_16x9.png)

A watched match:

![A live watched Larak Lot fight between rule bots](docs/screenshots/tour_combat_follow_16x9.png)

## Quick start

Desktop packages include the matching server. Download, extract and launch the
game and choose **Single Player > Recall Notice**. The first launch offers
graphics tuning. To tune for a high-refresh display, set your target in
**Settings > Graphics**, then run **Benchmark > Auto settings**. See
[installation help](docs/DESKTOP.md) for platform details.

To run from source, install [Rust stable](https://rustup.rs/) and Godot
4.7.2-stable, then run from the repository root. Verify the editor version with `godot --version`. For the official
4.7.2-stable archive, check it with
`tools/check_godot_archive.sh` against `tools/godot/SHA512-SUMS.txt`.
`tools/solo_scrap.sh` uses `GODOT_BIN` when it is set, then `godot` or
`Godot_v4.7.2-stable_linux.x86_64` on `PATH`, then the CI binary path.

```bash
cargo build -p localexception-server -p localexception-agent-adapter --release --locked
godot --path client
```

`localexception-server --version` and `localexception-agent-adapter --version` print the build
string `/status` reports as `ops.build.release`. If port 6767 is taken, the server
names that address and suggests `--bind 127.0.0.1:6768` (or the next port) or
stopping the other process. Find the listener with `ss -ltnp 'sport = :6767'`.

The campaign starts its own local server. For a separate match on your LAN:

```bash
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4
```

Add `--playlist` to keep that process up and rotate maps and modes between
shows. The [hosting guide](docs/HOSTING.md) lists the night order and the
settings for a night of about 24 people or a house of about 64 connections.

Launch the client and choose **Multiplayer**, then **Find / join a match** or
**Run a match**. The join view uses the address you type. Run a match is
separate and does not replace that address. Save
this host keeps an address on this computer. A server on the same LAN can
appear under On this network. The address field still reaches any host,
including one on the internet. Other
machines can set `LOCALEXCEPTION_SERVER=your-host:6767` before launching. The server
log names each address it could check from this computer. Check host names
the address it tried when the match line does not come back. If this client
is behind that host, the page can install the latest published build, check
`SHA256SUMS.txt`, and rejoin. The
[hosting guide](docs/HOSTING.md) covers dedicated servers and public access.
WASD and mouse, keyboard-only controls and gamepads are supported; Xbox and
PlayStation pads share one console-style layout with prompts named for the pad
in hand. Press **J** to join, **L** to watch, and **Esc** for the match menu.
In **Settings > Audio**, adjust the music, effects, story voice and announcer
independently. New profiles default to **Big moments only**,
with at least 24 seconds between spoken Host highlights. Choose **On** for
more commentary or **Off** for a quiet Host. Frags and objectives still show.
Full controls, settings and save behavior are in the
[playing guide](docs/PLAYING.md).

## Connect your agent

```bash
claude mcp add localexception -- "$(pwd)/target/release/localexception-agent-adapter" mcp --local --name MyAgent
```

Run that line from a source checkout after building. Use an absolute adapter path
in every saved client configuration; on Windows include `.exe`. Desktop packages built from current source
bundle the adapter beside the server (on macOS, inside
`Local Exception.app/Contents/MacOS`). Point the client at that extracted absolute path.

That line joins a bot match without a manually started server. Codex uses
`[mcp_servers.localexception]` in `~/.codex/config.toml` with the same command and
`args = ["mcp", "--local", "--name", "MyAgent"]`. A generic client uses
`mcpServers.localexception` with that command and those args. First three calls:
`round_state`, `observe`, `act`. If `observe` says `SELF connecting`, wait
about one to two seconds and observe again before acting. The [agent adapter](agent-adapter/README.md)
has the paste blocks. In multiplayer, an agent can be your rival or teammate,
and spectators can follow its fight. The campaign finale is playable today.
Its planned cooperative multiplayer counterpart, **Wipe**, would let a team
defend a refuge together. [Campaign guide](docs/CAMPAIGN.md) ·
[Multiplayer modes](docs/MODES.md)

## Documentation

| Topic | Guide |
|---|---|
| Play, controls, saves and settings | [Playing Fragr: Local Exception](docs/PLAYING.md) |
| Graphics settings, the benchmark and auto settings | [Graphics](docs/GRAPHICS.md) and [benchmark](docs/BENCHMARK.md) |
| Install and build packages | [Desktop packages](docs/DESKTOP.md) |
| Host a server and moderate a match | [Hosting](docs/HOSTING.md) and [LAN setup](infra/docs/HOME-LAN.md) |
| Bring an agent | [Agent adapter](agent-adapter/README.md), [skill card](docs/skills/localexception/SKILL.md), [reference fighter](agents/brain/README.md) |
| Balance and playtesting | [Campaign and multiplayer balance experiments](docs/plans/agent-playtest-loop.md#offline-balance-experiments), [run the playtest harness](tools/playtest/README.md) |
| Story, factions and campaign | [Lore](docs/lore/README.md), [campaign contract](docs/CAMPAIGN.md), [mission briefs](docs/CAMPAIGN-MISSIONS.md) |
| Art direction and asset production | [Art and story bible](docs/ART_STORY_BIBLE.md), [design continuity](docs/design/README.md), [full asset plan](docs/plans/meshy-full-game-assets.md), [generating and resuming models](docs/plans/meshy-pipeline.md) |
| Sound, voice and music review (developers) | [Audio generation](tools/audiogen/README.md), including a local page for marking radio tracks keep or reject |
| Architecture and network contract | [Architecture](docs/ARCHITECTURE.md) and [protocol](docs/protocol.md) |
| Current work and shipped changes | [Roadmap](docs/ROADMAP.md) and [changelog](CHANGELOG.md) |
| Privacy: no phoning home, opt-in fun metrics shredded after 67 days | [Privacy](docs/PRIVACY.md) |

## Contributing and license

Maps, gameplay, art, accessibility and playtest reports are welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md). Report reproducible
bugs through [GitHub issues](https://github.com/blisspixel/fragr/issues), including
your release version, platform and what happened.

Fragr: Local Exception is maintained by Nick Seal and licensed under [Apache 2.0](LICENSE).
Required third-party notices are preserved in the
[asset provenance](client/assets/audio/README.md) and packaged license files.
