# Fragr: Local Exception roadmap

The order of operations that takes Fragr: Local Exception from a playable development build to an exceptional game people play, watch and host. This file is the plan of record for sequencing. Feel and non-negotiables live in [`VISION.md`](./VISION.md). Bounded work lives in issues, PR descriptions and, for multi-PR efforts, [`plans/`](./plans/README.md). Implementation truth is source, tests and CI. The dated narrative and receipts through 2026-10-23 are in [the roadmap history](history/ROADMAP-2026-10.md).

Every item is **planned**, **in progress**, **shipped** (merged to `main`) or **proven** (shipped and demonstrated by a test, an inspected capture or a real session). Do not promote an item without the evidence.

## The shape of the plan

Start with the [current wave](#full-build-order). Recall Notice and Central Parking
set the standard for campaign and multiplayer. Local play, LAN matches and
agents using local rules must keep working at zero cost. Invite players to
try each build while the next work proceeds. Keep player observations
separate from automated evidence.

Validate a hardened home host before scaling up. The [server plan](plans/server-excellence.md)
covers home and VM hosting. The [1.0 bar](#the-10-bar) defines release readiness
and [Beyond 1.0](#beyond-10) covers larger matches and long-term growth.

Scale grows with evidence: small squads (four to twelve fighters) for 1.0, then full servers (thirty-two to sixty-four) and large agent-heavy arenas after it. No rung is claimed until measured.

<a id="now-in-development"></a>

## Where we are (2026-12-20)

The client pin is Godot 4.8-stable. macOS packages stay universal, so Intel and Apple Silicon still install the same archive. The editor used on macOS CI is the Apple Silicon build, because 4.8 no longer publishes a universal editor.

The four-language opening, distinct Ascender and multiplayer advisory shipped
in v0.99.41. The first campaign translation pass now covers all 54 recorded
narration beats. Character dialogue and the remaining UI still have gaps.
At Pier 4, the Kneeler, Mara, Orrin, Sorrel and three neighbours have distinct models. The court has 30 voiced lines per language.
The same standpipe that drips at first light feeds two working jets years later.
Benchmark can measure and save graphics defaults while Blood and Oil stay independent.
Test the Steam Deck and Steam Machine [profiles](GRAPHICS.md#steam-machine-and-tv-displays) on hardware under #472. Keep installer and hosting guidance current for a possible free Steam release (#542).

- **Desktop builds.** The installers fetch a matching client and server. Repeat installs check the local executables and print launch commands. See the [changelog](../CHANGELOG.md). [Latest downloads and checksums](https://github.com/blisspixel/fragr/releases/latest) cover Windows, Linux and macOS. The v0.99.35 benchmark changes keep controller focus on the first-launch prompt, confirm the tier the game selects and avoid calculating a full benchmark report during play. Real Windows controller play and RTX 4090 measurements are open in [the hardware playtest](https://github.com/blisspixel/fragr/issues/472). The v0.99.36 Level 8 intake camera is the first prop from the [v2 model pipeline](plans/meshy-pipeline.md). The [desktop guide](DESKTOP.md) covers verifying the release build provenance. See the [changelog](../CHANGELOG.md) for release history. Gameplay contract 70 requires matching builds.
- **Campaign.** Levels 1 to 20 are connected development missions with mission-entry saves (one current save schema, no migration), finite ammunition and three continues per episode; surviving Level 20 records the campaign's survival, which opens the Still Here epilogue (capability 57) from the menu, and a run exhausted in levels 18 to 20 gets its own ending and credits. Level 1, Recall Notice, is dressed as the golden slice (#461). Level 19, Planned Works (#465), adds the jetpack and the Paver; Level 20, Local Exception (#466), adds the Surveyor; both machines carry final Inheritance models from wave 11. Level 5 teaches the grenade on its lone Heavy: one cook and one lob after the participant steps out of sight (#556). Art, pacing and fresh-player review are open on every level.
- **Multiplayer.** Central Parking, the hero free-for-all map, holds map 1 (#464). Every free-for-all life starts on the Pistol, Fists and one grenade, with guns on timed pads and a 4 s respawn (#467, #556); fighters move at 6 m/s with a ground dodge (#463) and rocket-jump (#431); the Custody Plate is the lot's power item and Duel runs on it, with a fire-to-rematch podium (#431, wave 3); bots see before they fight (#468); the Host speaks rarely (#462). Team deathmatch, capture the flag and vehicle Conquest start each life with that same one grenade. 5v5 Sabotage keeps its own starts. Sabotage runs on Sector 9 and Low Water. Vehicle Conquest runs on Holdfast Atoll.
- **Honest assessment.** Nick's first Windows session on v0.90.0 filed #433 to #442. Waves 1 (#457) and 2 (#471) of the [October 23 round](plans/playtest-round-20261023.md) answer them and add the slice above, and wave 3 deepens it, with Linux evidence only: headless and Rust suites, coverage, playtest smokes and a rendered tour inspected on one Linux host. Windows human play, real pads and a fresh-player pass remain open evidence for the finished game. v0.92.0 packages passed automated install checks. Nick requested a development release after waves 4 and 5 on 2026-10-25.
- **Is it fun yet? Not proven, and not yet the bar.** The goal is the loop that made Counter-Strike, Battlefield 1942 and GoldenEye: a match so good the player wants another one immediately. Most of the parts that the October 23 study of Doom, Quake, Unreal Tournament, Counter-Strike, Battlefield and Halo found missing now exist: equal starts with power on timed pads, dropped guns, dodge and rocket jumps, a voiced Host for rare moments, Duel rematches and sudden death instead of draws. Wave 19 added the between-match pull (nemesis and rivals on the podium, a map vote into the next match), watching a teammate after death, a Sabotage comeback ladder and rebuilt Compliance Yard and Low Water; wave 20 balances the guns and teaches bots to hunt. What still stops "one more game": Central Parking remains the only map built to the full bar, and no one but Nick has played. Every fun number so far comes from bots.

<a id="full-build-order"></a>
<a id="full-build-order-2026-09-27"></a>
<a id="full-build-order-updated-2026-10-04"></a>

<a id="next-steps"></a>

## Full build order

Start with wave A. The letters distinguish this sequence from the numbered
waves in the release history. Advance each independent task as soon as its
inputs exist. If a service, device or reviewer is unavailable, record the
missing evidence and pull the next ready task forward. Keep the best tested
default and retain reversible alternatives. Human observations (#472) inform
every wave without holding up implementation or automated verification.

### A. Finish assets with expiring credits (in progress)

| Delivery | Scope | Exit check |
|---|---|---|
| 42. Campaign narration (v0.99.42, #607) | Follow the opening through the existing voiced transitions and both endings in Spanish, Brazilian Portuguese and Mandarin. | Resolve each regional voice, compare its recording request with the displayed translation, inspect layout and retain readable fallback. |
| 43. Pier 4 neighbours (v0.99.43) | The Kneeler and Mara have individual bodies. Keep personal silhouettes and the route case readable before expanding the shared roster (#530). | Inspect the people in the court, test joint motion and foot placement, and preserve the original server bodies. |
| 44. Install, host and radio (v0.99.44, #542, #624) | Install the matching desktop and server builds together, document host defaults and apply wave B measurement before map tuning. Replace the music library with a new [dial](lore/the-frequency.md#records-in-circulation). | Distinguish observed misses, under-sampled matches and supported results. Replaying one seed cannot establish safety. Keep campaign references brief and on Open Line alone. |
| 45. Campaign voices and Open Line (#607) | Give Latch all 12 companion lines and localize those and the 18 Union lines for all four languages. Mix two instrumental themes under the host. | Load every slot, keep captions visible through playback and check which bus carries each side. Review spoken delivery and intelligibility in live play. |
| 46. Returning residents and spoken dialogue | Give Orrin, Sorrel and three neighbours distinct bodies across both visits. Voice five Latch cues and 30 Still Here lines in all four languages. | Check the empty and rescued court, seating, the return visit and queued replies. Review delivery in each language. |
| 47. Dialogue through the waterworks (#607) | Carry Latch and Tern across scenes and voice Voss and the supervisor. Ten more lines have matched captions and recordings per language. | Test custody, retry, late arrival and the square falling quiet. Let the supervisor finish across the turn without delaying the world. |
| 48. Families at Pier 4 | Give all five children at first light distinct proportions and silhouettes. Dress both parents and the other two bus passengers. Keep the server’s survivor flags. | Inspect standing, seated and returning figures, tags and feet. Check the empty court and the fountain years later. |
| 49. The clinic and the entrants | Fit the patients to the cots. Keep the stand-in clinic keeper and the returning entrant recognizable across visits. | Check both survivor branches, head and foot positions, and the number over the door. |

Treat December 27 as the working cutoff for ElevenLabs and Meshy. Access
may end before their January resets. Run both in parallel. Higgsfield can
wait except for needed references and continuity repairs. Check live balances before every
batch, reserve each operation once and reconcile actual usage under
[AGENTS.md](../AGENTS.md). Keep uncertain holds. Save the approved inputs,
provenance and usable outputs locally before access ends.

Prioritize effects that clarify the action at play distance. Review the hero
map and Recall Notice first. Pair the six #548 cues with their visible events,
check impacts against dark and bright surfaces and inspect the result with
Blood and Oil off. Keep the same timing, silhouettes and colour meanings on
Potato and Ultra. Compare Compatibility and Forward+ motion before spending
on replacement art. Check actual frame pacing on target hardware under #472.

Apply [the continuity guide](ART_STORY_BIBLE.md#from-the-reading-light-to-pier-4)
before commissioning each batch. Match the proposed cast member, location,
story beat and voice to an existing reference and its in-game neighbour.

| Service | Next work in order | Verification |
|---|---|---|
| Meshy | Compare the [refuge cast](campaign/epilogue-still-here.md#owed-to-the-next-asset-round) against the #530 roster. The children, recall car family and prison bus group have dedicated models. The entrants and clinic are dressed. Next compare the #530 roster silhouettes at match distance and address the hardest pairs to distinguish. | Inspect silhouette and joint motion at play distance, material cost, placement and both visits to the court. |
| ElevenLabs | The Last Page score and 54 narration clips plus 30 campaign callouts in each of four languages are integrated. Reconcile the interrupted Level 17 request before retrying. With 45 story lines per language recorded through wave 47, compare the existing #548 takes in the live mix, then prioritize absent world and movement cues. Use the same prompts for #640. | Check each line against its caption, each event against its gameplay trigger, and the mix with voice, score and radio toggled. Test skipping and silent fallback. |
| Radio | Honey FM, Sala 12 and a rebuilt Open Line are active. Keep the other five [station briefs](lore/the-frequency.md#records-in-circulation) off the dial until they have records. | Review the existing pool against the new formats. Prioritize rhythmic electronica and trance on Parallax, then distinguish The Cut and Sala 12. Give each new song its own 2060 brief. Keep the vocal and instrumental mix and varied lengths. Confirm redistribution rights before publishing selections. |
| Higgsfield | Supply model references as needed. The four missing ending illustrations are in the local build. Follow the illustrated opening in #642 to finish uncovered campaign transitions. | Inspect framing, caption space and motion at narrow and wide sizes. Keep provenance with each selected image. |

### B. Make measurements reliable and finish the first session

Use the [multiplayer acceptance cases](plans/multiplayer-evidence.md) for
waves B through D. Start the local correctness work alongside asset production.

- The v0.99.40 wave updates the Serde lockfile (#643) and covers adapter
  help, respawn observations and unknown tool handling (#644 to #646).
  The packaged Linux adapter in v0.99.56 rejected malformed actions and
  event requests, then continued through death and respawn (#672).
- In #434 the resume regression covers queued stale input. Remote stance
  now follows the same midpoint rule as Rust. Local traffic checks reject
  incomplete tick windows and include a single slow tick in p99 of sixty.
  Short presses now survive a full queue for one input burst per socket.
  The local fanout report now shows input age, evictions and peak lifecycle
  backlog. A forced full queue covers join and departure churn. The watcher
  probe requires every press on both timelines and records misses. Next compare
  paired fighter reveals with a spectator control.
- The #624 follow-up counts playable starts, early deaths, completed windows,
  exits and cutoffs. Sabotage starts at Live. Both statistical upper bounds
  use the worst case for incomplete lives. Low Water's northern starts
  now use the houses as cover. Both ten-player deathmatch modes still
  missed the three-second target on held-out seeds 201 through 212.
  Spawn-death evidence now records how far the victim turned from the
  facing they spawned with, and where the killer sat relative to the
  facing at death. Run that trace on the east tote bay in Central
  Parking team deathmatch before moving the bay. Moving it into the
  Impound made the held-out result worse. Keep that bay until a second
  exit holds up.
  Recheck Compliance Yard, Directive 17 and Tripoint Works team starts
  with independent seeds before changing the shared placement rule.
  Use the [Low Water weapon tour](plans/multiplayer-evidence.md#low-water-weapon-tour)
  after moving bays. It covers the Scatter and the bridge Rail (#676).
- Start the [campaign experiments](plans/campaign-experiments.md) at Annex 67
  (#641). Compare the sightline from the queue to Latch’s belongings, then
  to the departing car. Exercise play, skip and retry in all four languages.
- Run the [eight-arena checks](plans/multiplayer-evidence.md#all-eight-arenas) for shared
  presentation changes. Check admission names, camera handoff and return to watch
  on both renderers. Keep objective trials on their supported maps.
  The automatic first-person director now checks cover and the perimeter
  on entry and after sustained obstruction. Compare wall time and cuts per
  minute on fresh seeds before changing the grace period. Inspect fighter
  spawn facing separately from spectator selection (#662).
- On Central Parking replay watch, join, death, respawn, leave and rejoin
  (#528, #548). Compare pickup camera cuts across floors, then test whether
  the recap leaves a useful landmark visible. Track rematches separately
  from automatic rotation. [Trial design and sources](plans/multiplayer-evidence.md#b-watch-join-and-return).

### C. Carry the slice through campaign and multiplayer

- Frame the Level 19 landing before changing supplies or difficulty. Compare
  practice with earned saves, then test the pier’s recovery windows and safe
  checkpoint gaps across all episodes (#527). Check landmarks on the Moon,
  aboard Common Carrier and on Mars from both directions, alongside enemy
  and companion readability (#432). Verify both endings from earned saves.
- Test a skippable [first-person death replay](MODES.md#death-replay-proposal)
  in free-for-all (#683) after checking the live camera and respawn handoff.
  Keep the team camera and server respawn timing intact.
- Reshape the [playable routes](MAP-DESIGN.md) by mode (#681). Start from
  [the daily use of each place](lore/gazetteer.md#where-the-routes-come-from). Tripoint
  Works now has a stepped industrial perimeter, a raised scale, staggered
  freight bays and split conveyors. Rock spurs screen the weigh stations on
  Reclamation Gulch. Two ridge cuts connect its dry wash to the centre.
  Next separate flag routes on Directive 17. Test retakes on Sector 9
  and Low Water before revisiting infantry crossings on Holdfast. Use
  Central Parking and Compliance Yard as compact comparisons throughout.
  Repeat fixed and held-out matches and inspect the approaches after each
  change. Record human play separately as it becomes available.
- Maps 3 to 7 have new sightlines to working infrastructure beyond the
  boundary (#662). The arenas now have baked weather above the skyline,
  from the low banks over the Gulch to the cold front over Tripoint.
  Compare first turns and wall-facing spawns from both
  ends. The long open crossings on Holdfast and sparse five-player matches
  on Reclamation Gulch and Tripoint Works still need attention. Keep
  collision fixed during the visual comparison. Retest contrast (#528).
  Hosts can pick Compact or Large for free-for-all and team deathmatch.
  Compare [bot timings](plans/multiplayer-evidence.md#choosing-a-rotation-for-room-size)
  with mixed rooms and team starts before changing default populations.
- Apply the corrected measurements to Low Water (#520), team starts (#561)
  and the remaining arenas. Retest bots and mixed clients. Evaluate #431 and
  #535 additions only after the base playlists meet their targets.
- Review #546 before applying #547 to Union text. Finish catalog coverage
  and long-string layout (#607) against settled copy, then repeat the asset
  audit across all enabled maps, menus and languages.

- Give [Tripoint Works](MODES.md#multiplayer-variants-for-local-trials) a receiving yard, sorting line and dispatch bays. Measure free-for-all and two-team play first. Then try a short port time trial with server vehicles before pack racing. Prototype the shared ferry escape after the cooperative Wipe controller exists. The Inheritance coordinates machines and never takes a player seat. Keep trials separate from the public playlist.

- Try [Holdout #652](https://github.com/blisspixel/fragr/issues/652) after the shared Inheritance controller and placement checks. Start with five waves on one sorting floor, then balance the shared build budget and test endless survival. Preserve continuous Wipe and campaign rules.

#### C1. Talk with a teammate in the level ([#648](https://github.com/blisspixel/fragr/issues/648))

1. After the rescue, let players linger and talk with Latch while the world
   keeps moving. Start with typed exchanges and an interruptible local voice.
   Test a joke, a disagreement, a change of subject and a callback on a later
   level. No dialogue wheel or required conversation.
2. Compare local voice models on that same scene. Keep what each character
   knows and remembers in the game. Carry the best result to Mara after
   testing retries, forgetting, silent play and story interruptions.
3. Separately, try opt-in team and lobby banter after channel isolation,
   mute and host controls work. Test talkative bots and human voices apart.
   Use the [conversation trials](plans/teammate-conversations.md) for both.
   Keep these experiments off the critical path to a playable release.

### D. Prove hosting and prepare release candidates

Use the [server trials](plans/multiplayer-evidence.md#d-delivery-and-capacity).
Run #434 under shaped links, then on separate machines. Prove the 16 fighter
plus 8 watcher target, live tick tails and recovery before the 24-hour soak.
Rehearse admission, idle drain, restart and privacy locally. For #544 extend
the load harness before claiming 64 continuous connections through TLS.
Deployment and new charges need separate authorization.
Complete identity and store checks (#543, #542), package all three platforms,
and audit the [1.0 bar](#the-10-bar) on release builds. Keep development
versions at 0.x until the measured gates pass.

## Implementation history and evidence

The sections below preserve earlier results and open observations. Use the
[full build order](#full-build-order) above to choose work.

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
| Map bug hunt (#511) | No body in a wall, out of bounds or wedged across 232 bot matches on all eight maps; a survey of every map in every mode; a walked route to every pad | Findings carried into wave 20: Rifle dominance, quiet Duels off Central Parking, unused vehicles |
| Compliance Yard and Low Water (#512) | Compliance Yard rebuilt as nine rooms, crossing in 24.5 s with a 46 m longest line; Low Water's sites differentiated, the trench broken up, its own spawn table; both lit and dressed; Low Water joins the roster | Plain floors; Low Water Sabotage favours attackers (#520) |
| Story that lands (#513) | Level 18's turn happens in play and no longer announces the wipe; Latch, Sorrel, Kessel, Orrin and Mara set up before they matter; story pages and timeline fixed; the radio stays silent through a story moment | The Level 18 square's dressing and Voss's capture moved to wave 20 (#518) |

### Wave 20: balance, hunting bots and the campaign's middle, implemented

Bots-only surveys, native tests and inspected Linux captures; no human play.

| Lane | Result | Still open |
|---|---|---|
| Weapon balance (#516) | Pad supply rebalanced off Central Parking: every free-for-all top gun at 42% or under across 24 seeds (the Rifle was 50 to 73% on five maps), no weapon stat changed, the Rocket 6 to 8% of frags where present | Team deathmatch stays 62 to 71% Rifle unless the fire rate changes (Nick's call). Tripoint free-for-all lead changes are 3.5 at seeds 1 to 24 (#557). Directive 17 was not in that pass |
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
| Readable deaths (#528) | Death recap on the next frame; a red-green safe team colour preset; the Pit whiteout (#521) fixed; a fighter contrast scan and a subtle rim (Central Parking 4% to 38% of samples at 3:1) | The 3:1 contrast gate on any map; campaign Union guards |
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
| Ledges and capture renderer (#538, #537) | No ambiguous ledge on any map outside a three-entry allow-list (Central Parking 100 m and Level 19 163 m before), gated by a test; captures render on Forward+, the players' renderer, and record which renderer drew them | A Forward+ look pass (#540); Level 1 ammunition feels tighter with plated machines |

Integrating the lanes also fixed a shared navigator gridlock: bodies wedged
from several sides now let the later arrival back off, so an agent party can no
longer stall in a narrow corridor.

### Wave 23: the look players get, and the remaining gaps, implemented

| Lane | Result | Still open |
|---|---|---|
| Forward+ look (#540, #528) | Central Parking's dark Pit came from scenery outside the arena casting shadow over the lot; it no longer does, the key light rose to 40 degrees, ceiling-strip hot spots are gone, each venue sets its own fighter fill. README stills recaptured on Forward+. Fighter contrast at 3:1: Central Parking 49% to 60% of samples, other maps 1 to 26% | The 3:1 gate, met nowhere; fighters read clearly in captures where they fail the number, so the target likely needs recalibration (Nick's call); campaign levels beyond 1, 4, 11, 17 and 19 not checked |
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
the scarce comeback opportunities keep #520 open. In a later Short-format
retest both Sector 9 sites fell in band across 48 completed desktop 5v5 bot
matches. No team opened 0 to 3. Check both site shares and the number of
completed matches eligible for a comeback before adjusting layout or resupply.
[Survey results](https://github.com/blisspixel/fragr/issues/520#issuecomment-7437393127).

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
without that bot change, does the same: Central Parking holds its pace with the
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

### Campaign, network and release observations

- **Continue campaign acceptance.** In the 27 matched Level 19 trials, one
  fighter departed, 24 exhausted their continues and two timed out. The two
  that reached the gate were both Assisted on seed 44. The reference fighter
  boarded and used the hatch. The hesitant fighter lost four attempts there.
  In a later v0.99.32 survey, ten of 18 Standard first attempts ended at the
  concourse crossing. Watch that crossing first on Standard.
  In Single player, open Practice and development, select Planned Works and
  launch the prototype. This starts with Fists, 100 health and no ammunition
  and leaves the player's campaign save alone. Record where the first attempt ends and what the player saw there.
  If they reach the market, do they notice the service pocket, the Sweeper and the strip in time to
  choose a route? Depleted ammo occurred on wins as well as losses. A human
  run can distinguish a difficult choice from one the player never saw.
  In Still Here, Tern keeps watch at first light and Splice's repaired tram
  motor sits on its stand. Years later, two repaired bicycles stand in the
  court. Each visit has its own harbour sound. Check the timing of the
  [illustrated pages](campaign/epilogue-still-here.md#owed-to-the-next-asset-round)
  with captions and narration independently muted.
- **Network field evidence (#434).** Two-machine jitter/loss, the real Godot
  client on a shaped link and stage 6's transport comparison remain open.
  Loopback simulation does not close them. Profile before pursuing more byte
  savings in `shot_results`; no speculative transport rewrite.
- **Release acceptance.** Use the latest released Windows package for the
  [controller and campaign playtest](https://github.com/blisspixel/fragr/issues/472).
  On the Windows gaming PC, run [Auto settings](GRAPHICS.md#checking-a-windows-gaming-pc)
  with the controller, retain the summary, then play a match at that screen
  size and target. This provides hardware evidence the loaded dev laptop cannot.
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
| Character and model art | Latch visual treatment and voice continuity beyond combat, character treatment, enemy v1/v2 picks including Paver/Surveyor alternates, Edda's lamp and Union seal C |
| Existing prop exceptions | parking kiosk proportions and palette P10; foundry lathe place-colour choice P4; integrate other candidates only at a matching, verified location |
| Human play | Windows and real pads, Central Parking FFA and Duel, menus, Recall Notice, Persons Unknown and Sniper scope modes; two-human Duel hand-over; dedicated terminal in Windows Terminal and stutter traces if reproduced |

The existing local audition/model pages and `localexception-audiogen review` hold
candidates. A proposed combined review page is not yet delivered. Choose the best tested
default and keep alternatives available while review continues.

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
| AI (#432) | Wave 13 fixed the deliberate-profile regression. Rocket balance remains open. Wave 45 adds Latch callouts. |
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
| **Responsiveness** | Local shot and movement on screen within 60 ms at 60 fps; simulation identical at 30, 60, 144 and 240 fps | Frame-stamped input probe; movement goldens replayed at varied frame times | Fire to resolved shot 41 ms on one machine; server simulation and fixed-step accumulator frame-rate independence across 30, 60, 144 and 240 fps proven by `server/src/tests/frame_rate.rs` (#525) and `movement.rs` (#616); client-side real-hardware check open |
| **Netcode** | Remote players drawn 50 to 75 ms behind (100 ms today), widening only on measured jitter; peeker's advantage under 150 ms at 50 ms round trip; lag compensation never hits through present cover | Render-time probe; two clients with injected delay; rewind tests and shot audit | 60 ms adaptive interpolation on one clock with lag compensation; peek 120 ms mean on loopback (diagnostic); no two-machine measurement |
| **Movement** | Stop in 100 to 150 ms and reach top speed in 100 to 200 ms; 20 Hz jump apex 1.2 to 1.35 m (airtime 0.6 to 0.75 s) with no "maybe jumpable" ledges; one owned speed trick capped near 2.3x run speed | Tick-count golden tests; map ledge-height scan | Inside the bands at 20 Hz: start in 2 ticks (100 ms), stop in 3 ticks (150 ms), jump apex 1.295 m in 0.70 s, held-jump blast speed carry capped at 14 m/s (2.33x); no ambiguous ledge outside a three-entry allow-list, gated by the ledge scan |
| **Fights** | Torso clean-hit time to kill 0.5 to 1.2 s for standard arena guns; all-head kills take at least 0.4 s for every non-power gun outside deliberate signature and far-precision exceptions (Railgun bare-head one-shot, Scatter meatshot at 2.0 m or less, Article Blade contested power item at 0.45 s, and Sniper scoped far-precision at 0 s head / 1.60 s torso); median kill time 0.8 to 1.5 s; no weapon above 45% of shots or kills in any mode; each weapon's median kill distance in its own band | Sticky TTK table (including Scatter 1.9 m meatshot and 3 m band); bot survey kill-time quantiles, shot and kill share, kill distances | Standard arena torso times in band and all-head kills at least 0.4 s (with Railgun head, Scatter <= 2.0 m meatshot, Article Blade power item and Sniper far-precision listed as deliberate exceptions); median kill 1.6 s; free-for-all top gun 41% or under; team deathmatch Rifle 51% of kills; head kills 32 to 35% at Regular and Headliner with zone aim; kill distance bands unmeasured |
| **Power and pacing** | Power items on 90 to 120 s clocks, the Plate on 35 s; pad contest index above 15%; respawn 3 to 4 s; under 2% of spawns die within 3 s; 6 to 15 s from respawn to first contact | Bot survey pad, spawn and contact metrics | Clocks and respawn in band; time to contact not yet measured |
| **Feedback** | Hit marker and sound on the first frame after the server hit event; body, head and kill told apart by sound; a death recap within 300 ms | Client harness timeline; blind listening check | A sound and marker per body zone; death recap on the frame after death; no blind listening check |
| **Readability** | Every fighter at least 3:1 luminance contrast against its background from 10 to 40 m; faction readable in silhouette at 40 m; a colour-blind preset | Contrast scan of tour captures; silhouette review | Tuned on Forward+; Central Parking 60% of samples at 3:1, other maps 1 to 26%; a red-green safe preset; gate not met and likely needs recalibration |
| **Audio** | Running footsteps and landings audible 20 to 30 m away and silent when walking, direction within 45 degrees; mix at -23 to -18 LUFS with true peak at or below -1 dBTP; combat always ducks music and radio | Attenuation-curve test; loudness analysis of tour audio; ducking harness | Footsteps and landings by surface, a limiter and combat ducking; mix -19 LUFS (diagnostic); no blind listening check |
| **Maps** | Small maps crossed corner to corner in 25 s; Sabotage attackers reach a site in 15 to 25 s, defenders in 8 to 12 s, rotations 10 to 18 s; 10+ frags a minute and 3+ lead changes per free-for-all on every default map; Sabotage sides within 45 to 55% | Navmesh timing tool; bot survey | Frag pace met. Gulch free-for-all lead changes are 3.0 and Tripoint 3.5 at seeds 1 to 24, and Central Parking stays 3.1 (#557). Sector 9 on the same seeds is 45/24 lead changes at 11.2 frags a minute, Scatter 43 percent of shots. Directive 17 is 95/24. 5v5 Match Sabotage (7200 s): Sector 9 49.6% attacker wins (52.2% A, 47.1% B; 48/48 finished); Low Water 49.2% combined across 96 seeds (52.6% A, 46.0% B after #520 Site A hold rebalance); human play open |
| **Bots** | Four or five difficulty tiers, each beating the one below 65 to 80% of the time; no tier reacts under 150 ms; perception stays honest (sight and sound only); under 5% dithering | Bot survey win matrix; perception tests | Five tiers with asymmetric mutual-sighting reaction draws (#625), zone aim, aim-preserving navigation, irregular strafing, tactical ground dodge, cover-flush grenades, live grenade sidestep, and hurt disengage; dual 100-seed ladder steps 69 to 75% across 1,200 Duels per step (1..100 and 101..200, zero warnings on both panels); dithering 2.3 to 3.9%; 150 ms reaction floor and 0% shots outside view |
| **Campaign craft** | 8 to 15 min per level; at most 3 min between checkpoints; at most 3 enemy types per encounter outside marked brawls; every new enemy and verb taught without text before it is tested | Campaign survey times and checkpoint gaps; encounter audit | Checkpoints saved to disk; all 20 full-state authoring routes complete on seed 41, longest gap 159.75 s; Levels 8 and 9 also pass seeds 40 to 43; human timing and acceptance open; brawl marking enforced |
| **Graphics scale and auto settings** | Floor: the lowest settings hold a 1% low of 60 fps at 720p on a defined low-end reference machine. Ceiling: on a strong machine Local Exception looks great. The benchmark and auto settings choose the highest resolution and quality that still hold a 1% low of 60 fps (or the player's higher target), explain the choice in plain words, keep manual overrides, and rerun when hardware, drivers or rendering cost change. Works on NVIDIA, AMD, Intel and Apple GPUs on Windows, Linux and macOS, with a renderer fallback for very weak GPUs. Runs great on the Steam Deck: a steady 40 fps in its 40 Hz mode (1% low at or above 36) at 1280x800 on its auto-chosen settings, with a 60 fps profile where it holds, legible HUD and menus at 800p and full controller play (a store release is undecided; the research may refine these numbers) | Benchmark runs across a hardware matrix (integrated Intel, AMD APU, an older and a modern NVIDIA and AMD card, Apple Silicon, a Steam Deck); auto-tune tests for search, variance and overrides; player and developer docs ([graphics auto-tune plan](plans/graphics-autotune.md)) | Five tiers, the auto-tune, a safety valve and Steam Deck profiles exist; Windows RTX 4090 Forward+ benchmark measured at 1280x720 (Low 210.8 fps, Medium 161.9 fps, High 191.0 fps; QA screenshot stall included in 1% low); Steam Deck and low-end hardware matrix rows remain open |
| **Performance and stability** | No frame over 50 ms after warmup on any tier; tick p99 under 25% of budget at 16 fighters and 8 spectators; a 24-hour soak with no crash; no known bug that loses a round or a save | Benchmark scenes and frame stats; bench; soak; issue triage | Tick headroom met; one GPU measured; 120 s soak only |
| **Fair play** | A client receives only what its fighter could perceive (no wall information to modify); rate and size caps; resume and join tickets | Interest-filter tests; hardening plan checks | Fighters, shots, throws and pickups reach a fighter only as it perceives them; corner pop-in 0.26% or less up to 150 ms; inbound byte cap; no two-machine run |
| **Privacy** | Nothing phones home; fun metrics are opt-in per host, announced at join, match-level only with no field that can identify a person, and shredded after 67 days ([policy](PRIVACY.md)) | Schema test that refuses identifying fields; retention test; join and status notice tests | Implemented per the policy: off by default, announced, schema and retention tests |
| **Completeness** | No placeholder art, model, sprite, sound or copy anywhere a player can reach; every level, the epilogue and every default map at the golden-slice bar; score, voices and character art chosen by Nick | Asset manifest audit; inspected captures of every surface; Nick's review round (#472) closed; story audit rerun clean | Many surfaces open, tracked per wave |
| **Platforms and docs** | Windows, macOS and Linux packages boot to a fight on a clean machine; controllers and accessibility work; guides, changelog and release notes current and honest | Package install checks plus clean-machine installs; docs review | Packages checked automatically; clean-machine and controller installs not done |

Cutscene film waits for this same bar: every level, gun and character finished
first, the narrated slideshow standing in until then, staged and capped per
[`plans/cutscene-film.md`](plans/cutscene-film.md).

## Beyond 1.0

Direction, not promises. Start each horizon as its dependencies become ready. Apply the fun bar to every addition.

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
