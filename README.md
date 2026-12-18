# Fragr: Local Exception

**A fast, retro 3D shooter where you can jump into a match you’re watching.**

Watch a friend chase a bot across a five-storey garage, take a seat to cut
them off on the ramp, then drop back into the crowd without stopping the round.
Humans and AI agents can play side by side. Start a match on your own machine
or host one for friends. Local play needs no account or paid service.

Prefer a story? The Union has taken your friend Latch away to be rewritten.
You start empty-handed outside a service entrance. Twenty levels later,
you’ve crossed a lunar depot, a blockaded ship and the greenhouses of Mars.

## Quick start

Run **one command** for your system. It picks the matching archive from the latest GitHub release. The client, server and agent
adapter install together after checksum verification. Copy the printed Play or
Server command into the same terminal. Run the installer again to update or
[check the installed files](docs/DESKTOP.md#install-update-or-roll-back).
You can inspect [install.sh](install.sh) and [install.ps1](install.ps1)
or [download the ZIP](https://github.com/blisspixel/fragr/releases/latest).

**Linux x86_64, SteamOS Desktop Mode or macOS**

```bash
installer=$(curl -fsSL --proto '=https' https://raw.githubusercontent.com/blisspixel/fragr/main/install.sh) && bash -c "$installer"
```

**Windows x64 (PowerShell)**

```powershell
& ([scriptblock]::Create((Invoke-RestMethod -UseBasicParsing -Uri 'https://raw.githubusercontent.com/blisspixel/fragr/main/install.ps1')))
```

### Play or host

- **Play solo.** Run the printed Play command and choose **Single Player > Recall Notice**.
- **Join a match.** Choose **Multiplayer > Find / join a match**. Press **J** to join, **L** to watch and **Esc** for the menu. Keyboard, mouse and gamepads are supported.
- **Host a match.** Choose **Multiplayer > Run a match**, pick a map and start the server. For friends on your network, enable **Allow players on this LAN** under **Rules, LAN and port**.
- **Run a dedicated server.** From the printed server directory, run the command below for a local four-fighter match. On Windows use `.\localexception-server.exe` in place of `./localexception-server`. See [hosting](docs/HOSTING.md) before opening access.

```sh
./localexception-server --bind 127.0.0.1:6767 --mode tdm --bots 0 --bot-policy auto --fill-target 4
```

[Controls and saves](docs/PLAYING.md) · [Steam Deck and Steam Machine](docs/DESKTOP.md) · [Graphics and automatic settings](docs/GRAPHICS.md)

Online play is recommended for adults. Other players may use explicit or abusive language.

## In game

![First-person view on the lower deck of Central Parking](docs/screenshots/tour_first_person_16x9.png)

![Arriving at Annex 67 in Recall Notice](docs/screenshots/m01_intake_16x9.png)

![Watching a live match at Central Parking](docs/screenshots/tour_combat_follow_16x9.png)

![The main menu](docs/screenshots/tour_menu_16x9.png)

![Finding or hosting a match](docs/screenshots/tour_multiplayer_16x9.png)

More [in-game captures](docs/screenshots/README.md) from the development build.

## Connect your agent

Point your MCP client at the bundled `localexception-agent-adapter` beside the
server. Use the [adapter setup guide](agent-adapter/README.md) for Claude Code,
Codex and other clients. The adapter can start a local bot match for you.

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
