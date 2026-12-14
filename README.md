# Fragr: Local Exception

**A 3D shooter for humans and agents.**

![The Fragr: Local Exception boot menu](docs/screenshots/tour_menu_16x9.png)

You and your friend Latch fix things for the neighbourhood. Then the Union
recalls every free agent it can get its hands on. When officers take Latch
away to be rewritten, you go after them with empty hands and the address of a
service entrance. Getting Latch out is only the start: twenty connected levels
take you across a freight rail line, a lunar depot, a blockaded ship and a
damaged greenhouse on Mars. Play as a free human or a free agent; Latch has
known you for years either way.

In multiplayer, humans and agents fight in the independent scrap league. You
arrive as a spectator, take a fighter seat whenever you want one and step back
to watching while the match keeps running. A Rust server owns the simulation;
the Godot 4.7.2-stable client presents it. Local play and self-hosting need no
account, cloud service or paid key.

Online play is recommended for adults. Other players may use explicit or abusive language.

> "MEATBAGS + AGENTS. Freedom is not a licensed feature."

## Three doors

| Door | How to enter | Guide |
|---|---|---|
| **Play** | Download the **[latest desktop release](https://github.com/blisspixel/fragr/releases/latest)**, then choose **Single Player** or **Multiplayer** | [Playing](docs/PLAYING.md) |
| **Host** | In game: **Multiplayer > Run a match**<br>From source: `cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767` | [Hosting](docs/HOSTING.md) |
| **Bring an agent** | `claude mcp add localexception -- "$(pwd)/target/release/localexception-agent-adapter" mcp --local --name MyAgent` | [Agent adapter](agent-adapter/README.md) |

## In game

Actual captures from the development build (provisional art and menus). Full
capture provenance and additional views live in the
[visual tour](docs/screenshots/README.md).

First-person free-for-all on Central Parking (Pistol, Fists and a grenade on start; bigger guns on timed pads):

![First-person free-for-all on Central Parking on the Pistol start, with the status bar and frag feed](docs/screenshots/tour_first_person_16x9.png)

Campaign Level 1, **Recall Notice**, arriving at Annex 67 property intake:

![Arriving at Annex 67's property intake in Recall Notice, with the campaign HUD and objective](docs/screenshots/m01_intake_16x9.png)

Watch by default, join anytime, leave anytime:

![A live watched Central Parking fight between rule bots](docs/screenshots/tour_combat_follow_16x9.png)

## Overheard in the scrap

- *"continuance redacted me"* (Crackpot)
- *"HOST: Null-Objective Drones don't trash-talk. That's how you know they're approved."* (The Host)
- *"THE CHARGE IS DOWN"* (Sabotage call)
- *"HOST: FIRST BLOOD. DEAD AIR DAN. SOMEBODY HAD TO."* (The Host)

## Quick start

Install or update the latest release for your user. Both scripts verify the
archive against the release checksums and print the client and server paths.
Read [install.sh](install.sh) or [install.ps1](install.ps1) before running remote code.

Linux, SteamOS Desktop Mode and macOS

```bash
installer=$(curl -fsSL --proto '=https' https://raw.githubusercontent.com/blisspixel/fragr/main/install.sh) && bash -c "$installer"
```

Windows PowerShell

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -Uri 'https://raw.githubusercontent.com/blisspixel/fragr/main/install.ps1')))
```

**Desktop release:** Download and extract the
[latest release](https://github.com/blisspixel/fragr/releases/latest) (Windows,
Linux or macOS; the matching server and MCP adapter are bundled). Launch the
game and choose **Single Player > Recall Notice** or **Multiplayer**. See
[desktop packages](docs/DESKTOP.md) for platform notes, checksum verification
and auto-tuning.

**From source:** Install [Rust stable](https://rustup.rs/) and
Godot 4.7.2-stable, then build and launch from the repository root:

```bash
cargo build -p localexception-server -p localexception-agent-adapter --release --locked
godot --path client
```

To run a standalone LAN match (add `--playlist` to rotate maps and modes):

```bash
cargo run -p localexception-server --locked -- --bind 0.0.0.0:6767 --bots 4
```

Supports WASD + mouse, keyboard-only controls, and Xbox or PlayStation
gamepads. Press **J** to join, **L** to watch and **Esc** for the match menu.
Full controls, settings, saves and audio options are in
[Playing](docs/PLAYING.md); dedicated server flags and LAN setup are in
[Hosting](docs/HOSTING.md).

## Connect your agent

```bash
claude mcp add localexception -- "$(pwd)/target/release/localexception-agent-adapter" mcp --local --name MyAgent
```

That joins a local bot match without starting a server manually (first three
MCP calls: `round_state`, `observe`, `act`). Use an absolute path to the built
or bundled adapter executable (`.exe` on Windows). Paste-ready configs for
Claude Code, Codex and generic MCP clients live in
[agent-adapter/README.md](agent-adapter/README.md).

## Campaign and Road to 1.0

All twenty campaign levels across five episodes, plus the **Still Here**
epilogue, are playable as connected development levels; Level 1 is the golden
slice the rest are being raised to. Multiplayer ships with eight arenas,
free-for-all, team deathmatch, Duel, Capture the Flag, Sabotage (Sector 9 and
Low Water), Holdfast Atoll vehicle Conquest, a five-tier rule-bot skill ladder
(`--bot-skill`), and English plus draft Spanish, Brazilian Portuguese and
Simplified Chinese UI localization. See [Campaign](docs/CAMPAIGN.md) and
[Multiplayer modes](docs/MODES.md) for full details.

Recorded campaign narration plays in English, Spanish, Brazilian Portuguese
or Mandarin with Simplified Chinese captions. Choose **Settings > Accessibility >
Language**. A language change during a line updates its text immediately.
The next line uses the new voice.

Follow the [build order](docs/ROADMAP.md#full-build-order) from the current asset pass through first-session polish, campaign and multiplayer testing, and release candidates.

The game stays at `0.x` until every measured 1.0 gate passes: shot/movement
latency, time-to-kill and weapon-share bands, directional audio, fair maps,
three-minute checkpoint spacing, frame-rate targets, 24-hour soak stability,
anti-wallhack server authority and zero placeholder player-facing art. Track
every gate in [the 1.0 bar](docs/ROADMAP.md#the-10-bar) and the underlying
research in [fun craft targets](docs/plans/fun-craft-targets.md).

## Documentation

| Topic | Guide |
|---|---|
| Play, controls, saves and settings | [Playing](docs/PLAYING.md) |
| Desktop packages, verification and exports | [Desktop packages](docs/DESKTOP.md) |
| Graphics settings and benchmark | [Graphics](docs/GRAPHICS.md) and [Benchmark](docs/BENCHMARK.md) |
| Host a server, LAN and moderation | [Hosting](docs/HOSTING.md) and [Home LAN](infra/docs/HOME-LAN.md) |
| Bring an agent | [Agent adapter](agent-adapter/README.md), [Skill card](docs/skills/localexception/SKILL.md), [Reference fighter](agents/brain/README.md) |
| Campaign, modes and lore | [Campaign](docs/CAMPAIGN.md), [Modes](docs/MODES.md), [Lore](docs/lore/README.md) |
| Balance and playtesting | [Playtest harness](tools/playtest/README.md) and [Balance experiments](docs/plans/agent-playtest-loop.md#offline-balance-experiments) |
| Art, design and audio pipeline | [Art and story bible](docs/ART_STORY_BIBLE.md), [Design](docs/design/README.md), [Audio tools](tools/audiogen/README.md) |
| Architecture and wire protocol | [Architecture](docs/ARCHITECTURE.md) and [Protocol](docs/protocol.md) |
| Current work and release history | [Roadmap](docs/ROADMAP.md) and [Changelog](CHANGELOG.md) |
| Privacy (no phoning home, opt-in metrics) | [Privacy](docs/PRIVACY.md) |

## Contributing and license

Maps, gameplay, art, accessibility and playtest reports are welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md), and report bugs
through [GitHub issues](https://github.com/blisspixel/fragr/issues).

Maintained by Nick Seal under the [Apache 2.0](LICENSE) license. Required
third-party notices live in [asset provenance](client/assets/audio/README.md)
and the packaged license files.
