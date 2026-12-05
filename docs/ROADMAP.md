# Fragr: Local Exception roadmap

The order of operations that takes Fragr: Local Exception from a playable development build to an exceptional game people play, watch and host. This file is the plan of record for sequencing. Feel and non-negotiables live in [`VISION.md`](./VISION.md). Bounded work lives in issues, PR descriptions and, for multi-PR efforts, [`plans/`](./plans/README.md). Implementation truth is source, tests and CI. The dated narrative and receipts through 2026-10-23 are in [the roadmap history](history/ROADMAP-2026-10.md).

Every item is **planned**, **in progress**, **shipped** (merged to `main`) or **proven** (shipped and demonstrated by a test, an inspected capture or a real session). Do not promote an item without the evidence.

## The shape of the plan

1. **Make it excellent locally.** Solo play, agents through the adapter, and small multiplayer on one machine or a LAN. Zero spend. Depth before breadth: one slice that looks, sounds and plays well sets the bar everything else is built to.
2. **Prove it with people early.** Nick and friends on a LAN, then small rounds of fresh players, before the content is finished, so people steer what gets built.
3. **Expose it.** A hardened server on a spare home machine or a small VM where strangers and their agents join and it does not fall over. Home is a complete host, not a lesser path.
4. **Finish it to the 1.0 bar.** Every shipped level, map, sound and piece of art at the golden-slice bar, release candidates, then 1.0 only when [every gate](#the-10-bar) is proven.
5. **Grow it after 1.0.** Deployed hosting once spend is approved ([server excellence plan](plans/server-excellence.md)), bigger nights and a bigger world, per [Beyond 1.0](#beyond-10).

Scale grows with evidence: small squads (four to twelve fighters) for 1.0, then full servers (thirty-two to sixty-four) and large agent-heavy arenas after it. No rung is claimed until measured.

<a id="now-in-development"></a>

## Where we are (2026-12-03)

- **Release.** v0.99.33 clarifies the Recall Notice entry and fixes the Practice mission dropdown on X11. v0.99.32 adds the Severe rescue objectives in Persons Unknown and Scheduled Service. v0.99.31 fixes a desktop crash when leaving graphics tuning, gives a cold arena time to draw, and ships the quieter multiplayer Host and the controller’s Return to watching action. v0.99.30 introduced the public title Fragr: Local Exception, a first-light illustration and recording for Still Here, and a faster Larak Lot map build. [Latest desktop downloads](https://github.com/blisspixel/fragr/releases/latest). [v0.99.29](https://github.com/blisspixel/fragr/releases/tag/v0.99.29) reloads an empty magazine from the roof crate before the next jetpack hop. [v0.99.28](https://github.com/blisspixel/fragr/releases/tag/v0.99.28) authors two jetpack hops on Planned Works, across the roof gap and onto the workshop roof. On the roof loop the shared controller flies that chain, keeps a fight from walking off a launch it can still reach, and walks down to a hostile that has left the roof. [v0.99.27](https://github.com/blisspixel/fragr/releases/tag/v0.99.27) lets a pellet or a blast from one active Continuance unit hurt another. The hurt unit targets that shooter until the shooter dies or four seconds pass, then returns to the player when the player is still in sight. A Turret or a Notary does not start that fight. Figures, companions, units at work, absorbed bots and restoration machines stay immune. [v0.99.26](https://github.com/blisspixel/fragr/releases/tag/v0.99.26) plays a reviewed recording for an occupied jeep, motorcycle, boat and light aircraft, for the jetpack, for a Paver's charge and strike, and for a Sabotage charge. A missing file keeps the synthesized cue. [v0.99.25](https://github.com/blisspixel/fragr/releases/tag/v0.99.25) stops a grenade, a mine and a remote charge on a live vehicle hull, so the sphere bounces or sticks instead of flying through the body. A wreck does not stop it. The blast still uses the map's solids. [v0.99.24](https://github.com/blisspixel/fragr/releases/tag/v0.99.24) keeps a crouch while a vehicle hull will not take the standing body, so the shot volume stays with the crouch the local view already held. [v0.99.23](https://github.com/blisspixel/fragr/releases/tag/v0.99.23) returns a dropped flag to the side that touches it before an attacker can take it on that same tick. The Coalition flag follows the same rule as the Union flag. A flag just returned stays home for the rest of the tick. An enemy already touching a home flag takes it before a capture on that tick. [v0.99.22](https://github.com/blisspixel/fragr/releases/tag/v0.99.22) ignores a repeated or older numbered action before it can change a map ballot or a ready-up. A fresh action still votes and readies, including while that fighter is eliminated or waiting to respawn. [v0.99.21](https://github.com/blisspixel/fragr/releases/tag/v0.99.21) shows a stance chip only as one plain line before its three-letter code. A line break becomes a space. A hidden or bidirectional mark is dropped. A known stance keeps its short code. [v0.99.20](https://github.com/blisspixel/fragr/releases/tag/v0.99.20) shows a podium callsign, a duel-queue name, a vote map name, a flag carrier and a Solo Broadcast line only as one plain line. A brace in that copy stays a letter, so the name is not drawn as a key. [v0.99.19](https://github.com/blisspixel/fragr/releases/tag/v0.99.19) shows a callsign, a Host line, a speak, a venue notice, an objective line, the map chip and a status sentence only as one plain line. A line break becomes a space. A hidden or bidirectional mark is dropped. A variation selector stays. [v0.99.18](https://github.com/blisspixel/fragr/releases/tag/v0.99.18) sends a cleartext join ticket only to a loopback, private IPv4, unique-local or link-local address, so a host whose text merely starts with those letters, such as fc::1 or fe8::1, no longer receives one. [v0.99.17](https://github.com/blisspixel/fragr/releases/tag/v0.99.17) shows a full Duel line and a version refusal as the server's sentence only when that sentence is one plain line, and uses the client's own wording when a line break or a hidden mark is present. It also reads the saved-run preview line after that short-lived child exits, so a fast exit no longer looks like a missing campaign. [v0.99.16](https://github.com/blisspixel/fragr/releases/tag/v0.99.16) presents a resume token and a one-time Duel seat token only to the server that issued them, so a different address receives an empty resume and is asked for its own token. [v0.99.15](https://github.com/blisspixel/fragr/releases/tag/v0.99.15) also drops deprecated format controls and tag characters from names, callouts, notices and logs, and leaves variation selectors in place. [v0.99.14](https://github.com/blisspixel/fragr/releases/tag/v0.99.14) keeps the lives chip on the snapshot, so a frag does not spend a second life and Two Lives does not flash out of lives while one remains. [v0.99.13](https://github.com/blisspixel/fragr/releases/tag/v0.99.13) keeps names, callouts, notices, agent chips and brain logs free of hidden, bidirectional and line-break characters, sends a cleartext join ticket only to a private or loopback host, and drops idle per-address admission records. [v0.99.12](https://github.com/blisspixel/fragr/releases/tag/v0.99.12) sends a free-for-all bot that is behind, on the Gulch and at Tripoint, to a gun the leader does not already own. Across seeds 1 to 24 the Gulch moves from 2.8 to 3.0 lead changes at 21.4 frags a minute, with Scatter at 32 percent of shots, and Tripoint moves from 2.9 to 3.5 with Tack at 32 percent. Larak Lot stays at 3.1 because the walk is not used there. The preceding release negotiates MCP 2025-11-25 and gives every adapter tool a title, marking observe, recent events and round state read-only. The release before that issues one grenade on each free-for-all, duel, team deathmatch, capture the flag and conquest life, and teaches that grenade on Level 5's lone Heavy. The release before that reopens a saved Continue on Local Exception in progress. The release before that refuses agent actions the latest snapshot already shows cannot apply, and reports a request the server drops later as a private input_ignored event. The Auditor release before that teaches the repair with one Sweeper before the mixed machinery-bridge fight in Level 8, and brings Holdfast TDM's opening fight to its screened airfield hangars. Level 8 saves from earlier builds stay refused; campaign save schema 27 is unchanged. Gameplay capability 70 requires a matching client and server. The [release page](https://github.com/blisspixel/fragr/releases/latest) records Windows, Linux and macOS packages, checksums and package-validation results. Human play on Windows, real controllers, fresh-player acceptance and listening remain separate unproven evidence.
- **Campaign.** Levels 1 to 20 are connected development missions with mission-entry saves (one current save schema, no migration), finite ammunition and three continues per episode; surviving Level 20 records the campaign's survival, which opens the Still Here epilogue (capability 57) from the menu, and a run exhausted in levels 18 to 20 gets its own ending and credits. Level 1, Recall Notice, is dressed as the golden slice (#461). Level 19, Planned Works (#465), adds the jetpack and the Paver; Level 20, Local Exception (#466), adds the Surveyor; both machines carry final Inheritance models from wave 11. Level 5 teaches the grenade on its lone Heavy: one cook and one lob after the participant steps out of sight (#556). Art, pacing and fresh-player review are open on every level.
- **Multiplayer.** Larak Lot, the hero free-for-all map, holds map 1 (#464). Every free-for-all life starts on the Pistol, Fists and one grenade, with guns on timed pads and a 4 s respawn (#467, #556); fighters move at 6 m/s with a ground dodge (#463) and rocket-jump (#431); the Custody Plate is the lot's power item and Duel runs on it, with a fire-to-rematch podium (#431, wave 3); bots see before they fight (#468); the Host speaks rarely (#462). Team deathmatch, capture the flag and vehicle Conquest start each life with that same one grenade. 5v5 Sabotage keeps its own starts. Those modes stay on Holdfast Atoll, hosted from the menu or a dedicated server, with bot fill and agents on the same wire.
- **Honest assessment.** Nick's first Windows session on v0.90.0 filed #433 to #442. Waves 1 (#457) and 2 (#471) of the [October 23 round](plans/playtest-round-20261023.md) answer them and add the slice above, and wave 3 deepens it, with Linux evidence only: headless and Rust suites, coverage, playtest smokes and a rendered tour inspected on one Linux host. Windows human play, real pads and a fresh-player pass remain open evidence for the finished game. v0.92.0 packages passed automated install checks. Nick requested a development release after waves 4 and 5 on 2026-10-25.
- **Is it fun yet? Not proven, and not yet the bar.** The goal is the loop that made Counter-Strike, Battlefield 1942 and GoldenEye: a match so good the player wants another one immediately. Most of the parts that the October 23 study of Doom, Quake, Unreal Tournament, Counter-Strike, Battlefield and Halo found missing now exist: equal starts with power on timed pads, dropped guns, dodge and rocket jumps, a voiced Host for rare moments, Duel rematches and sudden death instead of draws. Wave 19 added the between-match pull (nemesis and rivals on the podium, a map vote into the next match), watching a teammate after death, a Sabotage comeback ladder and rebuilt Compliance Yard and Low Water; wave 20 balances the guns and teaches bots to hunt. What still stops "one more game": Larak Lot remains the only map built to the full bar, and no one but Nick has played. Every fun number so far comes from bots.

<a id="full-build-order"></a>
<a id="full-build-order-2026-09-27"></a>
<a id="full-build-order-updated-2026-10-04"></a>

## Full build order

This is the only active sequence. When the current rung changes, edit this section. Do not add a second list.

1. **October 23 playtest round, shipped with Linux evidence.** The [round plan](plans/playtest-round-20261023.md) ran in waves, each returning to one reviewed, green `main`. Wave 1 (#457) fixed the death lifecycle (#441), HUD layout and upright results (#437), menu focus and structure (#435, #436), reload readability (#440) and operator console output (#438), and added stutter traces (#434), the music review tool and asset-tool ceilings. Wave 2 (#471) added benchmark UX (#439), the console pad layout, radio dial and announcer setting (#442), the Pistol and Fists FFA start with a 4 s respawn, the feel pass, bot senses, the rare Host spine, one save schema, the faction readability contract and the bot roster. Owed: Windows human play and real pads. v0.92.0 packages passed automated install checks.
2. **Golden slice and hero map, implemented, evaluation continuing.** [Larak Lot](plans/larak-lot.md), a five-level car park, replaced Arena Duel on map 1 (#464), and Recall Notice is dressed as the Level 1 golden slice (#461). Both were judged from inspected Linux stills and motion; continue rendered inspection and constrained play now, while keeping physical-device and fresh-player evidence open. This slice is the quality bar for everything after it.
3. **Episode V to that bar, acceptance continuing.** [Planned Works](campaign/l19-planned-works.md) and [Local Exception](campaign/l20-local-exception.md) are connected development levels. A standalone Level 19 trial now boards the tram and takes the waterworks exit on earned supplies. Start the next Standard playtest at the concourse crossing. Ten of 18 first attempts ended there in the v0.99.32 survey. If the player reaches tram street, follow their route past the service pocket into the market. [Survey and observer prompts](https://github.com/blisspixel/fragr/issues/472#issuecomment-7415234453). The conditional [epilogue](campaign/epilogue-still-here.md), Still Here, has its arrival picture and two refuge sound beds. Four illustrated pages, voice, human listening and fresh-player timing remain open.
4. **Raise the campaign to the bar, continuing.** Revisit levels 1 to 18 for layout, art, pacing, encounter readability and fresh-player review. Waves 13 to 17 dressed Levels 2 to 13; wave 18 rebuilt layouts where dressing could not help (Levels 9, 13 and 17) and gives the cast their own colours. Unfinished acceptance above stays explicit while local engineering progresses.
5. **One more game, implemented in waves 19 and 20.** Make the multiplayer match loop the thing people come back for, and make the story hold together. See [Wave 19](#wave-19-one-more-game) below. This continues [multiplayer excellence](plans/multiplayer-excellence-20261017.md) (#431) and [bot and enemy AI](plans/bot-and-enemy-ai-excellence-20261017.md) (#432).
6. **Campaign routes and combat craft, with human acceptance continuing.** Waves 21 to 28 are shipped. All twenty full-state authoring routes finish, including Level 8's hall approach and Level 9's berth crew (#527), with seeded failure-path regressions. These clears do not establish fresh-player pacing. Combat now presents the actual weapon cone (#554), deliberate arena weapon raises (#555) and nearby accepted reload and dry-trigger cues (#558). The Auditor's focused upper-gallery lesson demonstrates bounded repair and interruption before the mixed bridge encounter; killing the officer first remains valid. Continue engineering without waiting on human sessions. A kit-only team Pistol start (#561), measured on seeds 1 to 24, puts Larak Lot team deathmatch at 32 percent Rifle and 34 percent Pistol at 16.2 frags a minute, from 64 percent and 16.9. It was not kept. Sector 9 falls to 9.7 frags a minute and 20.2 seconds to the first landed shot. Holdfast's Pistol takes 60 percent of shots and pace falls from 60.4 to 18.8. The earlier bot-and-kit candidate stays unmerged for the same reasons. On Severe, freeing the side ward in Persons Unknown and the siding car in Scheduled Service is required for departure (#560). Both rescues remain optional on Assisted and Standard. Constrained campaign profiles remain actionable too. Preserve lore, the golden-slice bar and inspected stills and motion. The LAN night with a friend, bots and an agent, followed by fresh players trying the opening and multiplayer, remains an independent acceptance gate; its findings steer later waves. See [After wave 23](#after-wave-23) for the remaining craft and acceptance work.
7. **Network depth and the exposed server.** Validate the implemented prediction and bounded lag compensation in a two-machine LAN session with humans, rule bots and an agent. Measure WebSocket capacity before any UDP spike, per [TRANSPORT.md](TRANSPORT.md), then run a public week with strangers. #434's remaining field and transport evidence belongs here. The official server at `localexception.io` is planned inside this step ([#544](https://github.com/blisspixel/fragr/issues/544); see [Name, official server and store edition](#name-official-server-and-store-edition-planned)).
8. **Content complete to the bar.** Every campaign level, the epilogue and every multiplayer map that ships enabled by default meet the golden-slice bar; every weapon, fighter, surface and HUD element is final; the score, Host, barks and radio are picked by ear; nothing placeholder remains. Maps not yet at the bar may ship switched off.
9. **Release candidates.** Versions 1.0.0-rc.N (development releases before them continue as 0.99.N): a full audit against [the 1.0 bar](#the-10-bar), a larger fresh-player round, clean-machine installs by people on Windows, macOS and Linux, the twenty-four hour soak and the public week. Fix what they find; do not add features.
10. **1.0.** Tag 1.0 only when every gate in the 1.0 bar is proven with the evidence it names. Cloud apply stays plan-only until the public week is real and spend is approved.

<a id="next-steps"></a>

### Wave 18: layout, presentation and score, implemented

Too many spaces still read as rectangular rooms joined by straight connectors.
Wave 18 rebuilt three levels where dressing could not fix the layout, using the
[layout review](MAP-DESIGN.md#layout-variety-and-current-gaps). Every new route
is authored on the server, and tests show it skips no required story fact.
Evidence is native tests, scripted routes and inspected Linux captures; no
fresh player has tried these routes.

| Lane | Result | Still open |
|---|---|---|
| Level 9 | The office stands on piers so one aisle frames the ship from arrival; an outer gantry and a hull-side lane reach the first gantry; a bow crossing joins them | The ship is a glimpse at arrival, not a full reveal; the hatch capture route keeps the timing race it has on `main`; the hatch bridge and boarding floor share a 40 m² floor face |
| Level 13 | The foundry is composed around its maintenance loop: a closed roof, a service corridor flank, a walled stair onto the gallery, machines whose collision matches their shape, dark works lit by amber process light, a casting line and crane | Lathes still read as boxes from some angles; the hall is murky away from process light; the map is at its navigation build budget |
| Level 17 | Raised command galleries over a working floor, an exposed and a sheltered stair, the outer service stair and a shorter opened return, dressed as an occupied Union institution in grey stone, dark steel and red | The approach, hall, ring and chamber have the palette but no furniture; the gallery fight capture route passes 3 of 5 runs |
| Characters | Splice ochre, Tern gunmetal, Renn in a dark coat, Level 8's four held people distinct; no credits spent | Renn's own model waits for the Meshy refresh; Nick accepts Splice and Tern; Latch waits for #455 |
| Presentation | A Blood setting, On by default; the multiplayer death camera no longer flies into walls and ceilings; Screen Flashes now reaches the HUD | Live-play viewing of the death camera |
| Campaign score | An optional ambient bed for every campaign map and six story cues, A and B takes each, switchable per level in the pause menu; the radio replaces the score when tuned | Nick auditions all 27 slots in play; unpicked takes are then removed |
| Shared | A fire press is latched on the server like every other press, so a quick click between ticks fires exactly once; the capture tour's Rail route stays off the Toll stair edge (#506) | |

<a id="wave-19-one-more-game"></a>

### Wave 19: one more game, implemented

The test for every lane: after a match, does the player want another one right
away? Evidence is bots-only surveys, native tests and inspected Linux captures;
no human has played any of it.

| Lane | Result | Still open |
|---|---|---|
| Between-match hook (#509) | The podium names your nemesis and rivals this session; a three-map vote counts into the next match; hosts switch each map in or out of rotation, every map on by default | Human couch play; personal bests have no capture; the example brain abstains from the vote |
| Death as a seat (#510) | In team modes the dead follow a living teammate; a rare clutch stamp; a Sabotage resupply ladder took comebacks from 0 to 3 from 14% to 29% | 59% of short Sabotage matches now reach the extra pair |
| Map bug hunt (#511) | No body in a wall, out of bounds or wedged across 232 bot matches on all eight maps; a survey of every map in every mode; a walked route to every pad | Findings carried into wave 20: Rifle dominance, quiet Duels off Larak Lot, unused vehicles |
| Compliance Yard and Low Water (#512) | Compliance Yard rebuilt as nine rooms, crossing in 24.5 s with a 46 m longest line; Low Water's sites differentiated, the trench broken up, its own spawn table; both lit and dressed; Low Water joins the roster | Plain floors; Low Water Sabotage favours attackers (#520) |
| Story that lands (#513) | Level 18's turn happens in play and no longer announces the wipe; Latch, Sorrel, Kessel, Orrin and Mara set up before they matter; story pages and timeline fixed; the radio stays silent through a story moment | The Level 18 square's dressing and Voss's capture moved to wave 20 (#518) |

### Wave 20: balance, hunting bots and the campaign's middle, implemented

Bots-only surveys, native tests and inspected Linux captures; no human play.

| Lane | Result | Still open |
|---|---|---|
| Weapon balance (#516) | Pad supply rebalanced off Larak Lot: every free-for-all top gun at 42% or under across 24 seeds (the Rifle was 50 to 73% on five maps), no weapon stat changed, the Rocket 6 to 8% of frags where present | Team deathmatch stays 62 to 71% Rifle unless the fire rate changes (Nick's call). Tripoint free-for-all lead changes are 3.5 at seeds 1 to 24 (#557). Directive 17 was not in that pass |
| Bots hunt (#517) | Bots judge pads by when they can take them, hear gunfire, explosions, pads and footsteps without wallhacks, patrol and glance; Duel fights on every map but Holdfast (Sector 9 from 0 to 1.2 frags a minute); Conquest bots drive Holdfast's jeeps | Holdfast Duel (whether Duel should refuse large maps is Nick's call); bots do not use boats or aircraft |
| Level 18 and Voss (#518) | Level 18's square dressed as Low Water's people rebuilding on a clear morning, its light and noise stopping at the turn; Voss taken alive in play at her rostrum, escorted by free people; Latch with the party in Levels 12, 13, 14 and 16, with the Level 13 lift and Level 16 doors waiting for Latch | Voss wears the generic human body; Latch does not react at the capture |
| Open levels (#519) | Level 9's shared floor split; Level 17 furnished throughout; Level 13's lathes read as machines; the berth crew's own figures; a shared-mesh bug that hid rods and cylinders (shipped on Level 9) fixed at its root; the Level 17 fight capture runs from a carried kit, 6 of 6 | The Level 13 hall is still murky away from process light |

The coordinator also freed CI runner disk after a test job ran out of space,
and set the [1.0 bar](#the-10-bar) and the order of work toward it.

<a id="wave-21-craft-gaps"></a>

### Wave 21: close the largest craft gaps, implemented

Each lane shipped its change and the measurement behind it. Timings come from a
busy shared development machine and are diagnostic; gate evidence for latency,
frame time and loudness comes from quiet machines in the hardware matrix.

| Lane | Result | Still open |
|---|---|---|
| Hear the fight (#524) | Footsteps, jumps and landings by surface, audible to about 30 m and silent when walking; a limiter; combat ducks the radio and score; a Rust loudness meter; mix at -19 LUFS | Blind direction and range check by a person; front versus back; no occlusion through walls |
| Netcode and frame feel (#525) | Remote fighters drawn 60 ms behind on a steady link (was 100), widening to 100 ms only on late snapshots, on one clock shared with lag compensation; peeker's advantage 120 ms mean at 50 ms round trip (165 before); input to photon 19 to 33 ms median; movement identical at 30 to 240 fps; a ledge scan | Quiet-machine runs; peek p95 above 150 ms; misleading ledges (#538) |
| Bots with a ladder (#526) | Five tiers (Tourist, Walk-in, Regular, Headliner, No Crumbs), each beating the one below 68 to 80%; map timing, contact and kill-distance metrics; dithering 4.4%; Sector 9 Sabotage at eight bots from 61% to 50% attacker wins (#520) | Sector 9 at five a side 43.8%; Sabotage site and rotation times faster than the bands; CTF dithering |
| Campaign checkpoints (#527) | Safe mid-level checkpoints, longest gap 30 to 66 s on finished routes; a death returns to the last checkpoint and spends a continue (a contract change marked open for Nick in CAMPAIGN.md); fights over three enemy types must be marked brawls | Level 20's pier hold (367 s); checkpoints not saved to disk; two enemy introductions |
| Readable deaths (#528) | Death recap on the next frame; a red-green safe team colour preset; the Pit whiteout (#521) fixed; a fighter contrast scan and a subtle rim (Larak Lot 4% to 38% of samples at 3:1) | The 3:1 contrast gate on any map; campaign Union guards |
| Fighter roster (#530, first step) | 8 human and 5 free-agent looks, 8 accents, no repeated look until a body's looks are used, Union issue with rank marks, the look kept through a campaign run | The pale base agent; new models after the Meshy refresh; Nick's acceptance |
| Auto-tune jingle (#534) | Crackpot certifies your graphics card on the Schedule in six A/B takes after a benchmark, on the announcer bus | Nick listens and picks |

### Wave 22: fair play, locational damage and scale, implemented

| Lane | Result | Still open |
|---|---|---|
| Fair play | Each shared-room fighter receives only fighters it could see; rivals it can only hear arrive as coarse positions and the rest as nothing (gameplay 66). Peeks keep a margin, so pop-in at corners is 0.16 to 0.45% up to 100 ms round trip (target 1%); per-client bandwidth falls 13 to 17%; agents' `observe` reads the same filtered view; an inbound byte cap closes floods | Gunfire, pickups and projectiles still reach everyone as coarse positions; two late reveals on Holdfast Atoll; no two-machine run |
| Locational damage (#533) | Head, torso and legs with multipliers by gun class; all-head kills now take at least 0.4 s for every non-power gun (Flechette 0.20 s before), torso kill times unchanged; Union plating and red-optic weak points, a Heavy Sweeper vent and a Ranged Sweeper mast that cancels its shot when broken; a sound and marker per zone and the killing zone on the death recap | Railgun bare-head one-shot is Nick's call; headshots are 47 to 53% of bot kills because bots aim at the chest; dedicated plate sounds |
| Graphics tiers and auto settings | Potato, Low, Medium, High and Ultra; a first-launch auto-tune that replays a fight per candidate, scores the 1% low with headroom, searches tier and pixel scale separately, keeps manual choices and explains its pick; an in-match safety valve; Steam Deck profiles; [player guide](GRAPHICS.md) | Every hardware matrix row, the Deck included; Potato's value on weak chips |
| Opt-in fun metrics (#529) | Off by default, announced at join and in `/status`, match-level only (the record type cannot hold a name, id, address or text), files shredded after 67 days; one observer shared with the bot survey, now counting hits and kills by body zone; `localexception-playtest --fun-summary` | Closed in wave 23: hosts summarise with `localexception-server --fun-summary`, and a stopped server files its open match |
| Scoreboard and pad board (#536, #532) | Counter-Strike-style split board by side with totals, round wins, objective columns, an MVP and nemesis and rival marks, paged on keyboard and pad; the spectator pad clocks as a labelled broadcast strip under the score | Nemesis marks seen live; the CTF board live |
| Ledges and capture renderer (#538, #537) | No ambiguous ledge on any map outside a three-entry allow-list (Larak Lot 100 m and Level 19 163 m before), gated by a test; captures render on Forward+, the players' renderer, and record which renderer drew them | A Forward+ look pass (#540); Level 1 ammunition feels tighter with plated machines |

Integrating the lanes also fixed a shared navigator gridlock: bodies wedged
from several sides now let the later arrival back off, so an agent party can no
longer stall in a narrow corridor.

### Wave 23: the look players get, and the remaining gaps, implemented

| Lane | Result | Still open |
|---|---|---|
| Forward+ look (#540, #528) | Larak Lot's dark Pit came from scenery outside the arena casting shadow over the lot; it no longer does, the key light rose to 40 degrees, ceiling-strip hot spots are gone, each venue sets its own fighter fill. README stills recaptured on Forward+. Fighter contrast at 3:1: Larak Lot 49% to 60% of samples, other maps 1 to 26% | The 3:1 gate, met nowhere; fighters read clearly in captures where they fail the number, so the target likely needs recalibration (Nick's call); campaign levels beyond 1, 4, 11, 17 and 19 not checked |
| Zone aim (#520) | Bots aim at the torso and go for the head by tier (Tourist never, No Crumbs half the time), from what they see. Head kills at Regular and Headliner 34.7% and 32.3% (single-ray guns 28.8%), inside 15 to 35%; median kill 1.6 s; ladder steps 63 to 78% (lowest was 56%); team deathmatch Rifle kills 58% to 51%; Sector 9 at five a side 46.9% attacker wins | Top ladder step 63 to 65% (target 65); Rifle share over 45% because every team life starts with it (a rule call for Nick); Sector 9 site B layout |
| Checkpoints (#527) | Checkpoints saved in the run file (version 26), so quitting returns to the last one; a guard only patrolling no longer blocks a save; Level 20's hold breaks into waves; the Assessor teaches alone before Clerks join. Longest gap 86 s or less on every level (Level 7 was 780 s, Level 20 367 s) | Eight levels measured only partway (the route controller stalls); human play of resume; the continue rule stays open for Nick |
| Humour (#534) | Lore-built lines across 99 loading tips, graphics tier notes, settings, menus, the fun tally, the scoreboard's nemesis mark and the desk console; each line rests on a named lore fact | Nick's read against canon; campaign-level jokes |
| Follow-ups (#536) | Shots, throws and pickups now reach a fighter only as it perceives them (gameplay 67); Holdfast's late reveals came from a 0.3 m wall gap, now closed (corner pop-in 0.26% or less up to 150 ms); the CTF board and rival marks proven live with three board fixes; `localexception-server --fun-summary` for hosts, and a stopped server files its open match | Couch-distance readability by a person |

### After wave 23

The Local Exception rename (#543) shipped in v0.99.2, including crates,
binaries, environment variables and paired wire identifiers. Wave 24 fixes
Sabotage staging that mistook proximity through a wall for a foothold and adds
a freight stack to break Sector 9's exposed B approach, with both passages
verified by swept clearance and actual movement. B's 5v5 results improve
across the tuning and validation seeds; site A still favours attackers, and
the scarce comeback opportunities keep #520 open.

The campaign survey now tracks combat intent before navigation replaces aim.
Levels 13 and 19 finish with bounded checkpoint gaps. Wave 25's survey also
rejects supply detours that navigation proves unreachable, allowing Level 2
to finish without disabling useful supply collection on other levels. This
changes the authoring survey, not player movement or campaign rules.
The newly exercised resume path also preserves the deterministic identity
counter, so restored allies cannot share an ID with a newly placed guard.
Wave 26 shipped in v0.99.4 and adds a bounded full-state search after the survey stops making progress,
so Levels 7 and 14 finish without widening every encounter's initial targeting.
It also fixes a real Level 15 departure blocker: the temporary Article Blade
stays in its level instead of making the next mission's saved entry invalid.
Wave 26 completed 18 of 20 routes. Wave 27 completes all twenty on seed 41,
without deaths, with a longest checkpoint gap of 159.75 seconds in Level 14.
Levels 8 and 9 also depart across seeds 40 to 43. The survey rejects optional
supplies with no return route and commits to a pickup only after observing
repeated choice oscillation. Recovery follows the actual objective instead
of a timestamp that crew updates can refresh every tick. Shared navigation
re-routes around nearby observed bodies, dropping hidden, expired or
vertically separate contacts; Level 8 now supplies its actual neutral bodies
to that controller. No authored encounter or gate was removed.
This is full-state authoring evidence, not fresh-player acceptance; resume,
continues and pacing still need people (#527).
The Auditor now teaches machine repair with one Sweeper in Level 8's upper
gallery before the mixed bridge fight. Seeded tests cover completed repair,
damage and sight interruption, killing the officer first, and checkpoint
restoration. The inspected live route observes a channel, reactivation and
damaging interruption before departing through the unchanged mission gates.
The Assessor's solo teaching encounter is also implemented. Constrained
profile failures remain useful evidence for supply and encounter craft
rather than a reason to stop work.

Holdfast TDM now deploys inside the existing screened airfield hangars, with
mirrored walked exits and the current issued kit. A matched 24-seed six-bot
comparison supports earlier contact and higher pace; its FFA control is
unchanged. This does not establish weapon diversity or balanced openings:
Rifle dominance and the opening side advantage remain. The broader team
weapon-access and route-aim experiment is unmerged because Sector 9 remains
too quiet and Pistol dominance increases. A later kit-only measurement,
without that bot change, does the same: Larak Lot holds its pace with the
Rifle at 32 percent of shots, and the rest of the team deathmatch roster
slows, so the start stays the issued Rifle, Shotgun and Railgun. Terrain
polish and late-round pressure on Holdfast's hangar exits remain part of
the map's craft work.

Wave 27 also gives the default free agent olive-grey field plates and copper
wear, including the AUTO preview (#530). The broader roster, Renn's own model,
the contrast target decision (#528) and hardware matrix remain open. The
funded Meshy balance has been checked; this palette is baked from the existing
model texture and spends no credits. Call-ins and friendly fire (#535) remain later work. Engineering
continues while the LAN and fresh-player gates stay separately open.

Wave 28 keeps the aim pip fixed and draws the server's current angular cone,
including bloom, movement, Scatter pellets and campaign spread. Arena swaps
cannot fire until their weapon-specific raise completes; bloom clears at that
deadline. Accepted reload starts and dry triggers use spatial world cues with
bounded replay protection, while the owner's reload bar remains essential.
Protocol capability 69 carries these facts to the client and adapter.
Headless checks and inspected live captures cover the presentation; listening
and human weapon feel remain separate acceptance. Team Pistol starts and the
associated bot changes are an unmerged candidate, not part of this release.

Close the multiplayer work with a measured fun night of bots and agents across
every map, then a human LAN night:

| Signal | Target |
|---|---|
| Frags per minute, every map in rotation | 10 or more |
| Lead changes per free-for-all match | 3 or more |
| Most-used gun's share of shots | Under 45% |
| Human signals | "One more", naming a rival, timing an item unprompted, quoting the Host |

If the numbers move and the people do not, trust the people.

### After these waves

- **Continue campaign acceptance.** In the 27 matched Level 19 trials, one
  fighter departed, 24 exhausted their continues and two timed out. The two
  that reached the gate were both Assisted on seed 44. The reference fighter
  boarded and used the hatch. The hesitant fighter lost four attempts there.
  For the next playtest, watch a newcomer approach the market on Standard.
  In Single player, open Practice and development, select Planned Works and
  launch the prototype. This starts with Fists, 100 health and no ammunition
  and leaves the player's campaign save alone. Record whether the player
  reaches the market at all before asking what caught their attention.
  Do they notice the service pocket, the Sweeper and the strip in time to
  choose a route? Depleted ammo occurred on wins as well as losses. A human
  run can distinguish a difficult choice from one the player never saw.
  In Still Here, Tern keeps watch at first light and Splice's repaired tram
  motor sits on its stand. Years later, two repaired bicycles stand in the
  court. Each visit has its own harbour sound. Human timing, voice and the remaining
  [page stills](campaign/epilogue-still-here.md#owed-to-the-next-asset-round)
  remain open.
- **Network field evidence (#434).** Two-machine jitter/loss, the real Godot
  client on a shaped link and stage 6's transport comparison remain open.
  Loopback simulation does not close them. Profile before pursuing more byte
  savings in `shot_results`; no speculative transport rewrite.
- **Release acceptance.** Use the latest released Windows package for the
  [controller and campaign playtest](https://github.com/blisspixel/fragr/issues/472).
  Give a new player a controller and let them watch
  a match, take a seat, and find their way back to watching. Also try the first
  campaign mission with the intro skipped. Can they say who they came for and
  what the transfer record will do?

### Name, official server and store edition

- **Name, shipped in v0.99.30 (#543).** The game is Fragr: Local Exception.
  Local Exception is the title of Level 20. The technical slug is `localexception`, without a
  hyphen, matching Nick's `localexception.io` and `localexception.com` domains.
  Crates and binaries use `localexception-`, environment variables use
  `LOCALEXCEPTION_`, and gameplay 68 marks the paired identity change. The
  custom desktop user directory is `localexception`; old data is not migrated.
  Historical releases and asset provenance keep their original names. The
  GitHub repository has not moved, so its existing URLs remain valid. Name
  clearance and a trademark filing remain separate prerequisites to a store page.
- **Directory and official server, planned (#544).** `localexception.io` is
  the default discovery home for an official server and selected community
  servers; `localexception.com` can redirect to it. The client must compare
  directory metadata with live server status and require a matching released
  build and protocol before a public join. Development servers are clearly
  marked; direct addresses and LAN discovery remain available. The server
  enforces the handshake independently. A listed commit is a claim, not proof
  that a community host runs unmodified code.
- **Idle cost first.** Nick already has a paid Cloudflare plan, but its Workers
  entitlement has not been inspected. Prefer a static, cacheable directory on
  the existing account and an official match process that wakes only on an
  intentional join, then stops when no human, agent or spectator is connected.
  Directory browsing and health polling must not keep it awake. No permanent
  bot room. Cloudflare Containers is a candidate, pending an account and
  lifecycle spike; a new always-on VM is not the default. Containers require
  Workers Paid (a separate plan from domain/site plans), and sleeping removes
  container resource usage, not the plan minimum. See [Cloudflare pricing](https://developers.cloudflare.com/containers/platform/pricing/)
  and [Workers pricing](https://developers.cloudflare.com/workers/platform/pricing/).
  No resources are deployed and no new charges are authorized. Real-network
  capacity, US placement, wake-up behavior, durable state and abuse-resistant
  spending limits must be proven before public hosting. Today the server cap
  is 64 connections including agents and spectators, not 64 proven fighters.
- **Free and open source, with an optional paid edition.** The game stays free and open source: anyone can play, build, mod, host and share it. Only commercial selling is restricted, by a split licence ([#542](https://github.com/blisspixel/fragr/issues/542)): code stays Apache-2.0 and creative assets move to a non-commercial licence from a boundary release. An optional low-cost edition on Steam (about $5) is a convenience and a way to support the project. Free builds with audio included remain, and the raw generated audio leaves the public tree first.

### Nick's review round

[#472](https://github.com/blisspixel/fragr/issues/472) owns choices and human
play, not an engineering dependency. Present each choice with current context,
side-by-side stills or playable audio, a recommendation and room for a note.
Callum is already the selected Host; listening acceptance remains open.

| Review | Decision or evidence still needed |
|---|---|
| Narrator, Host, Union barks and edited radio | Choose the Narrator voice; listen to the selected Callum Host and barks in context; choose radio keepers through the existing review tool |
| Rocket balance | Decide whether to change weapon or map balance against the measured shortfall in the [bot plan](plans/bot-and-enemy-ai-excellence-20261017.md#6-progress) |
| Campaign difficulty | Review the easier hesitant Recall Notice profile and minimum health on M02 entry/retry |
| Character and model art | Latch's palette and voice, character treatment, enemy v1/v2 picks including Paver/Surveyor alternates, Edda's lamp and Union seal C |
| Existing prop exceptions | Larak kiosk proportions and palette P10; foundry lathe place-colour choice P4; integrate other candidates only at a matching, verified location |
| Human play | Windows and real pads, Larak FFA and Duel, menus, Recall Notice, Persons Unknown and Sniper scope modes; two-human Duel hand-over; dedicated terminal in Windows Terminal and stutter traces if reproduced |

The existing local audition/model pages and `localexception-audiogen review` hold
candidates. A proposed combined review page is not yet delivered. Keep the
current treatment until a choice is made; record defects as bounded work.

### Implemented baseline and remaining acceptance

| Work | Implemented evidence and remaining boundary |
|---|---|
| Recovery and evaluation (#479 to #482) | Constrained Recall Notice survey; earned M01 save to M02 and retry with exact entry kit; Continue enqueue failure handling; M20 survival/exhaustion and read-only epilogue replay checks. Controller assumptions live in the [harness guide](../tools/playtest/README.md). Known routes and synthetic profiles are not fresh-player acceptance. |
| M19 slices (#486, #487, wave 11) | Earned street-to-market-to-tanks evaluation and a retained strip escape regression. Broader inherited campaign pacing remains open. |
| Waves 11 and 12 (#490, #495) | Paver/Surveyor models, dropped guns, Duel queue, host presets, Conquest feedback, voiced Host, hit confirm, Scatter sound, guard perception/squads and bot improvements. Released in v0.93.0. |
| Wave 13 (#500) | Recall Notice attack-token regression (#493), retry streams and fixture trust, slow-reader closure, snapshot deltas and Level 2 dressing. |
| Wave 14 (#501) | Levels 3, 4 and 6 dressing, Level 2 lighting, radio naming and bounded hitscan rewind. |
| Wave 15 (#503) | Levels 5 and 7 dressing, Heavy readability, radio edits, roster deltas/text encoding and deterministic fixture repair (#502). Radio listening remains open. |
| Wave 16 (#504) | Levels 8 to 10 dressing, red Turret/Heavy tells and cyan absorbed Heavies, wire rounding and simulated link evidence. Merged at `166c14d8`; all CI jobs passed. Human play and two-machine evidence remain open. |
| Wave 17 (v0.94.0) | Level 10's Repeater from finite pickup through fire and reload, Levels 11 to 13 dressed, the Assessor in black and red, mine prompts on active bindings. Spin cues, human weapon feel and Level 13 geometry remain open. |
| Multiplayer (#431) | Implemented through wave 12. Listening and two-human Duel hand-over remain open. |
| AI (#432) | Wave 13 fixed the deliberate-profile regression. Rocket balance and Latch voice remain open. |
| Networking (#434) | Stages 1 and 2 measured; stage 3 deferred with evidence; stages 4 and 5 implemented with loopback measurements in [BENCHMARK.md](BENCHMARK.md). Field validation and stage 6 remain open. |

Later work, after 1.0, is sorted into horizons in [Beyond 1.0](#beyond-10).

### Fun-compound lens (not a second build order)

Read the numbered rungs above through this lens. It does not replace them, and
it does not add a list to execute. The Full build order owns the rungs. The
[multiplayer order](plans/multiplayer-modes.md) owns mode sequence.

| Lens | What it asks | Owner |
|---|---|---|
| S0 Door | A scripted bot survives the first server ping. MCP `observe` and `round_state` return `content`. `--version` matches `/status`. `mcp --local` can spawn the loopback server. | Adapter and server, not a new rung |
| S1 Stranger Scrap | A stranger plays free-for-all on a friend host. | Full build order, multiplayer order's first seat |
| S2 Same seat | Duel, team deathmatch, and the mutators on that same host. | Those rungs |
| S3 Carry | Sabotage carry tuning only. No shop, no scrip, no credits. | Sabotage rung, tune only |
| S4 Four roles | Rivals, teammates, spectator sport, and a bring-your-own skill path. Compact observe and local MCP. Not a new brain. The LLM stays off the tick. | Agent door on the existing adapter |
| S5 Campaign | Episode I and the campaign spine as [CAMPAIGN.md](CAMPAIGN.md) already states. Do not reopen the spine. | Campaign rungs |
| S6 Friend host | Prove a friend host before UDP or cloud. | Hosting rungs |
| S7 After evidence | Wipe and big combined-arms only after S1 through S3 have stranger evidence. | Those later rungs |

Do not expand public dream modes before S1 through S3 have stranger evidence on Scrap, team modes, and Sabotage carry.

<a id="the-10-bar"></a>

## The 1.0 bar

The aspiration is a shooter that is fun as hell: the kind people play for
"one more" without being asked. That is what every gate below serves, but it is
not itself a gate. The gates are craft: properties that made Counter-Strike,
Battlefield 1942, Quake, Unreal Tournament, Halo and GoldenEye exceptionally
well made, each with a target and a repeatable measurement, researched with
sources in [fun craft targets](plans/fun-craft-targets.md). Until every gate is
met on the release build, releases stay at 0.x. Human play validates the gates
and finds what the numbers miss; it never replaces a measurement.

| Area | Gate | How it is measured | Today |
|---|---|---|---|
| **Responsiveness** | Local shot and movement on screen within 60 ms at 60 fps; simulation identical at 30, 60, 144 and 240 fps | Frame-stamped input probe; movement goldens replayed at varied frame times | Fire to resolved shot 41 ms on one machine; frame-rate independence unproven |
| **Netcode** | Remote players drawn 50 to 75 ms behind (100 ms today), widening only on measured jitter; peeker's advantage under 150 ms at 50 ms round trip; lag compensation never hits through present cover | Render-time probe; two clients with injected delay; rewind tests and shot audit | 60 ms adaptive interpolation on one clock with lag compensation; peek 120 ms mean on loopback (diagnostic); no two-machine measurement |
| **Movement** | Stop in 100 to 150 ms and reach top speed in 100 to 200 ms; jump apex 1.0 to 1.2 m with no "maybe jumpable" ledges; one owned speed trick capped near 2.3x run speed | Tick-count golden tests; map ledge-height scan | Inside the bands; no ambiguous ledge outside a three-entry allow-list, gated by the ledge scan |
| **Fights** | Torso clean-hit time to kill 0.5 to 1.2 s; all-head kills take at least 0.4 s for every non-power gun (the Railgun's head one-shot is a deliberate signature); median kill time 0.8 to 1.5 s; no weapon above 45% of shots or kills in any mode; each weapon's median kill distance in its own band | Sticky TTK table; bot survey kill-time quantiles, shot and kill share, kill distances | Torso times in band; all-head kills at least 0.4 s except the Railgun; median kill 1.6 s; free-for-all top gun 41% or under; team deathmatch Rifle 51% of kills; head kills 32 to 35% at Regular and Headliner with zone aim; kill distance bands unmeasured |
| **Power and pacing** | Power items on 90 to 120 s clocks, the Plate on 35 s; pad contest index above 15%; respawn 3 to 4 s; under 2% of spawns die within 3 s; 6 to 15 s from respawn to first contact | Bot survey pad, spawn and contact metrics | Clocks and respawn in band; time to contact not yet measured |
| **Feedback** | Hit marker and sound on the first frame after the server hit event; body, head and kill told apart by sound; a death recap within 300 ms | Client harness timeline; blind listening check | A sound and marker per body zone; death recap on the frame after death; no blind listening check |
| **Readability** | Every fighter at least 3:1 luminance contrast against its background from 10 to 40 m; faction readable in silhouette at 40 m; a colour-blind preset | Contrast scan of tour captures; silhouette review | Tuned on Forward+; Larak Lot 60% of samples at 3:1, other maps 1 to 26%; a red-green safe preset; gate not met and likely needs recalibration |
| **Audio** | Running footsteps and landings audible 20 to 30 m away and silent when walking, direction within 45 degrees; mix at -23 to -18 LUFS with true peak at or below -1 dBTP; combat always ducks music and radio | Attenuation-curve test; loudness analysis of tour audio; ducking harness | Footsteps and landings by surface, a limiter and combat ducking; mix -19 LUFS (diagnostic); no blind listening check |
| **Maps** | Small maps crossed corner to corner in 25 s; Sabotage attackers reach a site in 15 to 25 s, defenders in 8 to 12 s, rotations 10 to 18 s; 10+ frags a minute and 3+ lead changes per free-for-all on every default map; Sabotage sides within 45 to 55% | Navmesh timing tool; bot survey | Frag pace met. Gulch free-for-all lead changes are 3.0 and Tripoint 3.5 at seeds 1 to 24, and Larak Lot stays 3.1 (#557). Sector 9 on the same seeds is 45/24 lead changes at 11.2 frags a minute, Scatter 43 percent of shots. Extending the Gulch walk there, and a Rail appointment while behind, reached 46/24 and 51/24 and were not kept. Directive 17 is 95/24. Holdfast was not in that pass. Sabotage attack bias on two (#520) |
| **Bots** | Four or five difficulty tiers, each beating the one below 65 to 80% of the time; no tier reacts under 150 ms; perception stays honest (sight and sound only); under 5% dithering | Bot survey win matrix; perception tests | Five tiers with zone aim; ladder steps 63 to 78% (top step just under 65%); dithering 4.4% |
| **Campaign craft** | 8 to 15 min per level; at most 3 min between checkpoints; at most 3 enemy types per encounter outside marked brawls; every new enemy and verb taught without text before it is tested | Campaign survey times and checkpoint gaps; encounter audit | Checkpoints saved to disk; all 20 full-state authoring routes complete on seed 41, longest gap 159.75 s; Levels 8 and 9 also pass seeds 40 to 43; human timing and acceptance open; brawl marking enforced |
| **Graphics scale and auto settings** | Floor: the lowest settings hold a 1% low of 60 fps at 720p on a defined low-end reference machine. Ceiling: on a strong machine Local Exception looks great. The benchmark and auto settings choose the highest resolution and quality that still hold a 1% low of 60 fps (or the player's higher target), explain the choice in plain words, keep manual overrides, and rerun when hardware, drivers or rendering cost change. Works on NVIDIA, AMD, Intel and Apple GPUs on Windows, Linux and macOS, with a renderer fallback for very weak GPUs. Runs great on the Steam Deck: a steady 40 fps in its 40 Hz mode (1% low at or above 36) at 1280x800 on its auto-chosen settings, with a 60 fps profile where it holds, legible HUD and menus at 800p and full controller play (a store release is undecided; the research may refine these numbers) | Benchmark runs across a hardware matrix (integrated Intel, AMD APU, an older and a modern NVIDIA and AMD card, Apple Silicon, a Steam Deck); auto-tune tests for search, variance and overrides; player and developer docs ([graphics auto-tune plan](plans/graphics-autotune.md)) | Five tiers, the auto-tune, a safety valve and Steam Deck profiles exist; no hardware matrix row measured (one busy Radeon 780M only) |
| **Performance and stability** | No frame over 50 ms after warmup on any tier; tick p99 under 25% of budget at 16 fighters and 8 spectators; a 24-hour soak with no crash; no known bug that loses a round or a save | Benchmark scenes and frame stats; bench; soak; issue triage | Tick headroom met; one GPU measured; 120 s soak only |
| **Fair play** | A client receives only what its fighter could perceive (no wall information to modify); rate and size caps; resume and join tickets | Interest-filter tests; hardening plan checks | Fighters, shots, throws and pickups reach a fighter only as it perceives them; corner pop-in 0.26% or less up to 150 ms; inbound byte cap; no two-machine run |
| **Privacy** | Nothing phones home; fun metrics are opt-in per host, announced at join, match-level only with no field that can identify a person, and shredded after 67 days ([policy](PRIVACY.md)) | Schema test that refuses identifying fields; retention test; join and status notice tests | Implemented per the policy: off by default, announced, schema and retention tests |
| **Completeness** | No placeholder art, model, sprite, sound or copy anywhere a player can reach; every level, the epilogue and every default map at the golden-slice bar; score, voices and character art chosen by Nick | Asset manifest audit; inspected captures of every surface; Nick's review round (#472) closed; story audit rerun clean | Many surfaces open, tracked per wave |
| **Platforms and docs** | Windows, macOS and Linux packages boot to a fight on a clean machine; controllers and accessibility work; guides, changelog and release notes current and honest | Package install checks plus clean-machine installs; docs review | Packages checked automatically; clean-machine and controller installs not done |

Cutscene film waits for this same bar: every level, gun and character finished
first, the narrated slideshow standing in until then, staged and capped per
[`plans/cutscene-film.md`](plans/cutscene-film.md).

## Beyond 1.0

Direction, not promises. Each horizon starts only after the one before it is
proven with people, and the fun bar applies to everything added.

| Horizon | Direction |
|---|---|
| **2.0: bigger nights** | Full servers of 32 to 64 fighters and large agent-heavy arenas, measured; Wipe and large combined-arms modes on Holdfast-style fronts with vehicles bots can use; a UDP transport if the measured spike earns it ([TRANSPORT.md](TRANSPORT.md)); deployed cloud hosting once spend is approved; the [agent discovery](plans/agent-door-2026.md) door for public agents |
| **3.0: a bigger world** | New campaign chapters or optional co-op where the story supports them; the [inheritance benchmark](plans/inheritance-benchmark.md); localization; community maps and mutators; an optional low-cost Steam edition ([#542](https://github.com/blisspixel/fragr/issues/542)) |

Ideas that do not fit a horizon stay in issues until evidence says they belong.

## The fun bar

Concrete, checkable, and required before any phase is called done. Evidence is a screenshot, a test, or a recorded session.

Nick's October 3 target is the care and replay appeal of a breakout competitive
shooter, with the immediate fun of a strong mainstream multiplayer game for
players who like this style. This is an ambition, not a claim about current
quality. Art production must serve readable fights, responsive movement,
distinct routes and a reason to play another round. Keep fresh-player and LAN
acceptance open until actual people demonstrate those qualities.

- **Ten seconds.** Boot to a live fight in under ten seconds. Something happens on screen in the first five.
- **Readable.** Any fighter is identifiable at thirty meters. Any weapon is identifiable by silhouette and by sound alone.
- **Feedback.** Every hit has three signals: visual, audio, and HUD. Every frag has a callout.
- **Drama.** At least one Host or killfeed beat every thirty seconds of play. Round end has a podium. Warmup has a countdown.
- **Agency.** Bots visibly change behavior and react to the player. Agent joins are announced. Behavior chips are never lies.
- **Watchable.** The spectator camera never stares at nothing. The killfeed is legible from a couch.
- **Sticky.** The next round starts without a menu. Leaving to spectate never ends the match.
- **No slop.** No overlapping HUD text, no placeholder sprites in a shipped screenshot, no mood art labeled as gameplay.

## How work moves

- An issue states the problem; the PR description records what changed and the verification actually run. A plan in `docs/plans/` is written only for multi-PR efforts.
- Every change ships through a branch and a PR with passing CI, then a squash merge to `main`, and a tag when it changes what a player sees.
- Shipping a rung updates this file in the same PR. Anything that touches the wire updates [`protocol.md`](./protocol.md). Anything that bills money stops for written approval first, per `AGENTS.md`.
