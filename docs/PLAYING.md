# Playing Fragr: Local Exception

[Back to the README](../README.md) | [Campaign contract](CAMPAIGN.md) |
[Current build order](ROADMAP.md)

## Choose a game

On a fresh run, choose **Single Player > Recall Notice** and a difficulty.
The desktop package starts its bundled server on loopback. If playing from
source, follow the [source quick start](../README.md#quick-start) first.
Find Latch's transfer record in transfer control, recover weapons from the Annex, and
leave by the custody lift. The objective card leaves after a few seconds. A
corner line keeps the bearing until you are at the panel.
Assisted, Standard and Severe change enemy timing; health, damage and finite
supplies stay consistent. M01 has an optional Shiv secret. **Persons Unknown**
continues the run through the ward, where you free Latch. On Severe, you also
need to free the side ward before heading for the dock. That rescue is optional
on Assisted and Standard. Finishing Recall Notice and pressing CONTINUE starts
that next mission when the saved run names it. Its independent practice entry
remains available alongside the durable **Continue Run** path. These missions still need fresh-player acceptance.

**Scheduled Service** is the level 3 development prototype. Choose **Single
Player > Practice and Development > Scheduled Service: rail yard prototype**
to start an independent practice child. Clear the freight-yard crews, use
the car roofs or ground flanks, shoot the red transmitter pod after its guards,
then clear and deliberately board the locomotive. Latch releases recall cars after their guards fall and you approach.
On Severe you must free the siding car before boarding. The other cars are
optional, as are all car rescues on Assisted and Standard. Arrival and train departure currently use reader-paced story pages.

**Notice to Vacate** is the level 4 development prototype. Choose **Single
Player > Practice and Development > Notice to Vacate: Development** for an
independent practice child, or **Continue Run** after completing Scheduled
Service. Defend Low Water's notice board, tram street, market and habitation
court. Flying Notaries commit to an aimed burst: move behind cover or interrupt
the tell, then watch the harmless wreck fall to its actual support surface.
The HUD counts photographs confirmed by the server. Clear the clinic approach
and aim at its control to open the optional shutter with **Use**; approaching
after the clinic is clear releases the patients. Rescue and patient travel never
block the main route. Clear the court and gather the living party at the roof
stair, then aim at its control and **Use** to depart. Arrival and departure use
reader-paced pages; dismissing an arrival waits for held gameplay input to
release before combat starts. Fresh-player pacing and mission acceptance remain
open.

**No Forwarding Address** continues through level 5's workshop, finite grenades
and moving freight tram. **Port of Entry** starts Episode II at the lunar port,
with a found Railgun and Turret flanks. **Declared Goods** continues through
level 7's curfew town and Sniper lesson. **Custodian of Record** brings level 8's
archive, Proximity Mine, Auditor and optional custody rescues. **Passenger
Manifest** is level 9: release the Common Carrier crew and fight to the boarding
hatch. **Common Carrier** is level 10 aboard the ship, with ordered encounters,
bridge controls and a finite remote armory. All ten have independent practice entries and connected saved-run
progression. The current development build adds **Right of Search**, level 11
on the custody tender, with deliberate Remote Mines, optional transfers and
records, bridge controls and a separate stern exit. **Terms of Cooperation**,
level 12, continues into the Martian habitat. Find the Arc, fight the airborne
Assessor, secure the shelter route and reach the mutual-aid depot before
confirming commitment and departure. Shelter and worker rescues are optional;
resolved shots can damage the pumps. **The Weight of Permission**, level 13,
continues into the foundry with a finite Rocket Launcher, optional worker
releases, machinery hazards and a freight lift. Shoot the machine relay while
leaving the town feed intact, secure the upper gallery, then use the lift with
the whole ready party aboard. If somebody leaves during ascent, the lift returns
for another boarding attempt. **Launch Authority**, level 14, takes the fight
outside to the launch works. Secure the depot and road, use the captured jeep
if you choose, and learn the Walker's warned attacks before its support crews
arrive. Clear the gantry after the machine falls, then use its control with
the whole ready party aboard. The infantry route remains available after jeep
loss. **Civic Pressure Valve**, level 15, opens Episode IV at the stadium with
the finite Article Blade and broadcast booth takeover. **Freedom of Movement**,
level 16, crosses the avenue, green-wave checkpoints and prison bus rescue.
**Peace Without Interruption**, level 17, breaches the Forever Office and
captures Voss alive. **All Systems Normal**, level 18, starts Episode V through
the relief depot, rupture defense, clinic roadblock and evacuation concourse.
**Planned Works**, level 19, crosses the reversed home streets with the
jetpack, and **Local Exception**, level 20, holds the refuge pier until the
free agents win the reprieve. All twenty have practice entries and connected
saved progression. These remain development prototypes, with final art and
fresh-player acceptance open.

Surviving Local Exception opens **Still Here**, the epilogue. **Walk Still
Here** on Single Player takes you through the refuge the morning after and the
same court years later, with the people your run brought back. Walking it
spends nothing, changes nothing in the run and can be repeated. A run that runs
out of continues in levels 18 to 20 gets its own short ending and credits
instead, and the walk stays closed. **Practice and Development** lists a
development walk with nobody carried. The [campaign contract](CAMPAIGN.md) and
[roadmap](ROADMAP.md) own the current scope and build order.

## Standalone development maps

Standalone source maps explore campaign environments without changing
your campaign save. Build and start one server from the repository root:

```bash
cargo run -p localexception-server --release --locked -- --bind 127.0.0.1:6767 --bots 0 --map-file server/maps/test/m12_habitat_development.json
```

For The Weight of Permission, replace the final path with
`server/maps/test/m13_foundry_development.json`. For Launch Authority, use
`server/maps/test/launch_authority_development.json`. In another terminal, run
`godot --path client res://scenes/main.tscn -- --solo`.

Terms of Cooperation develops the habitat's market, greenhouse flanks,
maintenance bay and pumping court using the earlier weapons and enemies. It
remains the separate historical slice; the connected level 12 above adds the
Arc, Assessor, shelter controls and civilian outcomes. The Weight of
Permission develops the machine hall, supplied maintenance ring, two stairs,
upper ladle galleries and static freight landing. Its Rocket Launcher, authored Assessor encounter,
worker rescues and lift transfer remain unfinished. Launch
Authority develops the freight arrival, depot, captured jeep, broad driving
circuit and gantry defense. Supplies support independent infantry routes.
Its actual mounted-fight acceptance, Walker, coalition departure and campaign unlock remain
unfinished. These maps have no mission tally, save promotion or connected
departure. Their [M12](plans/m12-habitat-development-20261008.md),
[M13](plans/m12-m14-foundry-slice-20261008.md) and
[M14](plans/m14-vehicle-development-20261006.md) plans track acceptance.

For the isolated Continuance Walker encounter, use
`server/maps/test/walker_foundation_development.json`. Collect the Rifle and
Rocket at entry, then use either supplied flank. Clear the stomp ring and move
off the three artillery markers after they lock. Open joint vents mark the
recovery window. The machine's integrity readout follows server damage; shots
against its closed plating are less effective. This range has no campaign save
or level 14 departure. Its [foundation plan](plans/walker-foundation-20261015.md)
separates development checks from the combined battlefield still to come.

## Other games

**Calibration** is a separate Episode 0 arena challenge. Run
`./tools/solo_scrap.sh` from the repository root. It starts the Host-led
challenge with four named bots. Set `LOCALEXCEPTION_SOLO_BROADCAST=0` for plain Solo
Scrap practice. On Windows, run the shell wrapper from Git Bash. To launch
the two processes yourself:

```bash
cargo run -p localexception-server --locked -- --bind 127.0.0.1:6767 --bots 4 --solo-broadcast
godot --path client res://scenes/main.tscn -- --solo
```

**Multiplayer** asks one question first: **Find / join a match** or **Run a
match**. Run a match offers Team Deathmatch, Sabotage, Conquest, Free-for-all,
Capture the Flag and Duel with the bundled server; mutators, friendly fire, LAN and port
fold behind **Rules, LAN and port**. Find / join a match opens the join view:
a direct address with Check host, then the servers on this network and the
ones saved on this computer. Choosing a server moves its card under that row:
the match line, Watch, Join and Save this host belong to that server only.
Check host reads the address you typed and leaves it there. Editing the
address waits for a new check before Watch or Join. Choose Watch or Join
after the match line comes back. A host you check,
watch, join, or save stays on this computer. Scan this network asks which
machines answer the game port. It checks this computer first, then the rest of
each adapter's /24, and it does not search the internet. A server that does
not announce can still appear. The address field still reaches any host,
including one outside that scan. If this client is behind the host, the page
can install the latest published build, check `SHA256SUMS.txt`, and rejoin
that host. The latest published build may still be older than the server.
Watch and Join stay available. A server you
started in this app stays on the run page, with its own Watch, Join and Stop.
Host controls default to this computer only; enable LAN access to invite
peers using your LAN address and selected port. Leaving or returning to the
menu preserves the match; **Stop server** or closing the app ends your owned
host.

**Benchmark**, on the main menu, times the frames drawn on this computer. Run
the current preset (about a minute) or compare all three (about two). It
records 28 seconds of its own Central Parking match with ten bots on a port this
computer picks, then replays that same fight for each preset under an
automated orbit camera. A server you already left running for other people
stays up. Vertical sync and the frame cap turn off for the run, then your
settings return. The match HUD is hidden; the benchmark's own readout names the
step (recording, warming up, measuring), shows overall progress and a live
frame rate. Esc cancels and returns to the Benchmark page.

The result leads with average FPS, the 1% low, the 99th percentile frame time
and frames at 33 ms or more for each preset, then a frame-time timeline.
Details hold the other percentiles, the system and settings, and the last
compatible run from your results folder. Run again, Copy summary and Open
results folder sit beside Back to menu. A new run records a new fight, so
repeat runs before trusting a small difference. The recorded nine-scene
showcase is still ahead.

Choose no bots, a fixed count or automatic fill toward a total fighter count.
Automatic fill gives humans and agents equal priority over eligible filler
bots. If a full Sabotage room cannot safely replace a bot during the current
round, watch and try joining at the next round.
Older releases require a separately started server. The host chooses
the arena and rules. Spectators, humans, agents and rule bots share the same
authoritative match. The current release includes free-for-all, team deathmatch, Duel, eight arenas,
capture the flag on Directive 17 and Sector 9, Sabotage on Sector 9 and Low
Water (plant or defuse a charge, one life per round), and five-site vehicle
Conquest on Holdfast Atoll. The optional
5v5 Sabotage profile starts fighters with a Pistol and finite Bullets; stronger
weapons come from the map. See [5v5 host setup](../infra/docs/HOME-LAN.md#optional-5v5-sabotage).
Current mutators include Rail Only, Shotgun Only, Fists Only, Licence to
Kill, Golden Rail and Two Lives mutators. The Host runs the round and reacts
to first blood, streaks and close finishes. See the
[hosting guide](HOSTING.md) to run a server.

## Watch, join and control

The client starts as a spectator when joining a multiplayer match. Press **J**
to join, **L** to return to watching, **F** to change the watched fighter, and
**V** to cycle eyes, chase and free camera. The match continues when you leave
the fighter seat. On a controller, A / Cross joins from the spectator view.
To give up your seat and keep watching, open the match menu and choose
**Return to watching**. **Leave match** takes you back to the title screen.

While you watch, a panel down the left shows the power pads (the Custody
Plate, Railgun, Rocket, Shotgun and armour) as UP or with the time until they
return, who is wearing the Plate and how much of it is left, and who is on a
run. Only watchers get these clocks; a fighter learns them by timing pads. The
camera directs itself: it cuts to an open multikill, a Rocket frag, a fight
about to start over a returning power pad, and a spree. Press **F** or **V**
and it leaves the camera to you for fifteen seconds. Watched fighters carry
their callsign and behaviour chip over a pixel health bar, ember at half
health, with armour beneath it and the Plate's extra armour in gold.

**Esc** opens the match menu. All actions can be rebound in
**Settings > Controls**; prompts follow the last device used. Custom controls
saved for an older default layout are not carried over: the page says so,
shows the current defaults and keeps them once you save.

Xbox and PlayStation pads share one layout; prompts use the names printed on
the pad in hand (Xbox name first, PlayStation second below).

| Action | Keyboard only | Keyboard and mouse | Gamepad (Xbox / PlayStation) |
|---|---|---|---|
| Move | Up and Down | W and S | Left stick |
| Turn | Left and Right | Mouse, or Q and E | Right stick |
| Strafe | Alt with arrows, or Comma and Period | A and D | Left stick |
| Look vertically | Page Up and Page Down | Mouse | Right stick |
| Center view | End | End | not bound (rebindable) |
| Fire | Right Ctrl | Left mouse | RT / R2 |
| Scope | Z, hold | Right mouse or Z, hold | LT / L2, hold |
| Jump | Space | Space | A / Cross |
| Crouch | Left Ctrl, hold | Left Ctrl, hold | B / Circle, hold |
| Dodge (arena) | Left Shift | Left Shift | not bound (rebindable) |
| Reload | R | R | X / Square |
| Use | Enter | F | Y / Triangle |
| Weapons | [ and ], or 1 through 7 | Wheel, [ and ], or 1 through 7 | LB and RB / L1 and R1 |
| Vehicle seat swap | [ and ] | Wheel | LB and RB / L1 and R1 |
| Throw grenade | G | G or middle mouse | D-pad up |
| Place mine | B | B | D-pad down |
| Remote mine, detonate | V, H | V, H | Left stick click, right stick click (LS, RS / L3, R3) |
| Campaign continue | Enter | Enter | A / Cross after releasing held inputs |
| Speak | T | T | not bound (rebindable) |
| Join or leave | J or L | J or L | A / Cross to join, match menu > Return to watching to leave the seat |
| Spectator fighter and view | F and V | F and V | X and Y / Square and Triangle |
| Radio previous and next station | X and C | X and C | D-pad left and right |
| Radio skip track | N | N | Hold D-pad right |
| Radio on or off | M | M | Hold D-pad left |
| Match menu | Esc | Esc | Menu / Options |
| Leaderboard, the whole roster | Tab, hold | Tab, hold | View / Create, hold |
| Menus: choose, back | Enter, Esc | Enter, Esc | A, B / Cross, Circle; D-pad moves |

The radio is background music, like a car radio in a heist film: previous
and next station wrap through a RADIO OFF stop. A small card at the lower right
names the station and the song for a few seconds after every change, and
nothing else of the radio stays on screen during play. The match menu has a
**Music / Radio** area with the station, the full song title, buttons for every
radio control with their current bindings, and the music volume. Switching the
radio back on starts a fresh track; it does not resume inside a song.

Open **Audio** directly from the match menu to set Master, Effects,
Music / Radio, Announcer volume and Story voice. **Big moments only** is the
default. The Host can voice a highlight once every 24 seconds. **On** adds
more commentary, with at least eight seconds between spoken calls. **Off**
silences the Host. Frag, objective and result displays stay available in all
three modes. The quick music and announcer controls also work from the match menu.

The campaign has an optional ambient **score**: a quiet bed for each level and
the epilogue, and a few short cues on story pages and at Latch's choice in
Level 19. **Campaign score** in Settings > Audio is On by default; the match
menu has the same switch in its **Score** row. One rule joins it to the radio:
a radio tuned to a station replaces the score, and switching the radio off
gives the air back to it. With the score on, a campaign starts with the radio
off and the dial still works. The bed dips under the Host, barks and heavy
fighting, and rests while a story page plays. Multiplayer has no score.

Every level and cue ships two takes, A and B, until one is chosen. The
match menu's **Level take** button switches the current level's bed live,
and **Story cue take** switches the last cue heard (it applies the next time
that cue plays). Each choice is saved per level in the settings file; an
unchosen level plays A.

Hold Tab to list every fighter: rank, callsign and behaviour chip, frags,
deaths and ping in milliseconds (a dash for a rule bot or a connection the
server has not timed yet). A fighter waiting to respawn keeps their row.
While holding the board, use the weapon-cycle
keys, wheel or controller bumpers to scroll a large roster. The board shows
your current bindings. Release it to restore ordinary weapon selection.
Mode and round stay in the corner; accepted scores, clocks and objectives sit
above the view. Five frag rows have their own top-right queue and remain for
4.5 seconds each. Voice below them carries taunts, Host lines and your pickups.
Objective calls appear one at a time above aim. Loading, menus and other actual
covers pause obscured notice clocks. Feed and standings use the same relation
marks, with a bone plate for frags involving you. Following a fighter does not
make that fighter you, and duplicate callsigns keep distinct standings rows.
In a team match, world nameplates mark
someone on your side OURS and keep them bright. The other side is marked THEIRS
and warms toward red. A spectator still reads UNION and FREE on the full plate.

Hold Left Ctrl, or B or Circle on a pad, to crouch. The camera and body lower, movement slows, and a low ceiling keeps you crouched until there is room to stand. Rebind **Crouch (Hold)** in Settings > Controls if you prefer another key or a gamepad button. Right Ctrl still fires when one hand is on the arrows. The server decides the stance. An older server ignores the key.

Keyboard turning ramps over a quarter second. Mouse look uses raw counts,
without smoothing or aim assist. Gamepad and keyboard look can use Off, Light
or Standard aim assist, which moves the aim sent to the server; the server
still decides hits. Scope works on the Sniper Rifle only. Settings > Look
offers Hold 4x, Toggle 4x, or Cycle 2x/4x/open. It narrows the local view and
slows look, on mouse, keys and pad. It does not decide the hit. Changing weapons,
dying or opening a menu clears zoom.
The [input plan](plans/input-all-devices.md) records
the behavior and verification.

The numbered weapon order is melee, pistol, shotgun, rifle, railgun, sniper
and Rocket Launcher. Key 1 cycles owned melee weapons; key 4 cycles owned
Rifle and Repeater; key 5 cycles owned
Railgun and Arc. The Repeater is found in M10's cargo hold.
The wheel and bracket keys skip guns you do not own. Campaign ammo
is one count per type, and that count includes the rounds in each gun. The
corner shows rounds in the gun, then what is left to load. They add up with
the other guns on the same type. R, or X or Square on a pad, reloads the gun in hand.
Under the count, the corner says RELOAD REQUESTED while the press travels,
RELOADING with a filling bar once the server accepts it, then LOADED. A full
gun, an empty bag, a melee weapon or a mode without magazines says so instead.
A swap, death or vehicle seat cancels quietly. The held gun dips while
reloading. Nearby fighters can hear an accepted reload start and an empty
trigger click within 24 metres; the completion cue stays private.
The fixed centre pip marks your aim. Its detached ring shows the server's
current weapon cone, including movement and accumulated firing spread.
Small cones collapse to the pip, and the scope keeps its own sight.
Arena weapon changes take 0.20 to 0.35 seconds before the new gun can fire;
campaign changes remain immediate.
An empty gun does not fire while rounds remain in the bag. Pistol and Rifle share
Bullets; Shotgun uses Shells; Railgun and Sniper use Cells. A seven-pellet Shotgun blast
costs one shell. In free-for-all every life starts with the Pistol (12 in the
gun, 38 behind it) and Fists. The Rifle, Shotgun and Railgun sit on timed
pads: walk over one to own it, and it comes up loaded. Walking over a gun you
already carry adds to the bag without changing what is in your hands. Death
loses every gun you found; the death card names them, and the next life starts
on the Pistol four seconds later. In team modes, and in a free-for-all hosted
with Full Arsenal, an arcade human spawns with the rifle, shotgun and railgun
already loaded, and a finite bag behind them: 60 more rifle rounds, 18 more
shells and 12 more rail shots. The corner uses the same gun-then-bag pair.
Walking over that gun adds a pickup to the bag. Death puts the spawn kit back.
A weapon-only match still has one gun and no bag to run out of.
Agents and campaign enemies still spend the single count. Stand near a mission
panel and aim at it. The prompt under the crosshair names Use: F with a mouse,
Enter on a keyboard, Y or Triangle on a pad. Q and E turn. Before that aim is true, the
same spot says to aim at the panel. An open arena doorway is walked through.

Grenades have a separate count and do not replace the selected gun. A fresh
press throws one device; holding the control does not repeat. It bounces on
real world cover and explodes after two seconds with distance falloff and
solid occlusion. Your own blast can hurt you. A free-for-all, duel or team
arsenal life starts with one grenade, death takes it, and nothing in the
arena raises that carry above one. Sabotage and weapon-only matches keep
their own starts. Campaign supply still reaches six, from authored claims.

## Solo runs and local records

The campaign gives you three continues per episode. Watch for **CHECKPOINT**
in the feed when the game saves during a quiet moment. After death, Retry
spends one continue and restores the latest checkpoint. Before the first
checkpoint it restarts the mission from its entry. Running out of continues
ends the run when you next need a retry.

When you leave a mission alive, **Continue Run** resumes a compatible checkpoint
without spending a continue. If the checkpoint is missing or cannot be
restored, the game uses the saved mission entry if it is valid. The menu
explains when the run itself cannot be loaded. **Start New Run** asks for
confirmation before archiving the old run.

Finishing a mission saves the next destination and carries forward your
equipment and recorded choices. Continues refill when you first enter levels
6, 10, 15 and 18, the starts of Episodes II through V. Reopening or retrying
a mission keeps the remaining allowance.
Practice entries leave the durable campaign save untouched.

Rescuing people and seeing them actually depart are separate facts. The workshop
records release and boarding independently. The archive retains custody and
recovered-mind outcomes. Passenger Manifest keeps an immutable receipt of crew
released and feet actually aboard at departure confirmation. Missing historical
facts stay unknown. In source builds, entering level 10 completes boarding for
the actually released eligible crew without an escort wait, retaining transit
arrivals separately from the original berth receipt. The current pilot Tern is
present even when old transit facts are unknown; optional Edda and Splice require
recorded arrival. Orrin remains a secured backup, without an inferred restoration.
The ship has three inhabited development decks and four ordered fights. Its art,
Repeater discovery, story and fresh-player pacing remain in progress. Level 11
is Right of Search, a connected playable tender prototype with the Redactor
and Remote Mines. Its stern departure saves Terms of Cooperation, the connected
level 12 habitat prototype. Its shelter, pump, release and coalition facts
persist through retries and deliberate departure into level 13, The Weight of
Permission. The foundry retains worker choices and actual arrivals separately,
plus machinery harm, relay, surrender and gallery outcomes. Its departure opens
Launch Authority without refilling continues. Level 14 retains the original
jeep's survival and an on-foot Walker fight through its fleet departure, then
saves pending Civic Pressure Valve. Levels 15 to 20 continue the same save, and
completing level 20 records the campaign's survival, which Still Here reads
without changing. The standalone development maps above do not advance that
save. The
[tender receipt](evidence/m11-quality-composition-20261006.md) records the route
and remaining acceptance.

The local file is `run.json` under the platform user-data `runs` directory:
`%LOCALAPPDATA%/localexception/runs` on Windows,
`~/Library/Application Support/localexception/runs` on macOS, or
`$XDG_DATA_HOME/localexception/runs` (usually `~/.local/share/localexception/runs`) on Linux.
A build reads only its own save format. A save from a different build, or one
whose mission content has since changed, cannot be continued: the menu says so
and offers a new run, which replaces the old file. A damaged file is reported
the same way. Saves are never converted between builds. Keep client and server
from the same release. The format is described under
[Campaign run file](protocol.md#campaign-run-file).

The **Service Record** stores the latest 256 campaign, arena and practice
records on this device. It shows kills, deaths, effective damage, time alive,
per-weapon hit counts and mission effort across attempts. You can export
JSON. It is local history, not a public ranking or campaign save.

In current development, a completed local mission also shows a best-time
comparison, including ties and the exact improvement or gap. The successful
attempt runs from party readiness to departure, including time dead within
that attempt. Bests compare the same mission, difficulty and exact server
build, with campaign and practice kept separate. They cover retained human
completions on this device. Changing server builds starts a new comparison
group; older or external records remain readable without claiming a best.
No par or global ranking is inferred. Service Record JSON version 3 retains
version 1/2 history and adds independent local award proofs and appearance.

In current development, **Your callsign > Awards and Appearance** shows two
awards. Complete Recall Notice in your saved solo run for ON FILE and a transfer
stamp. Find an authored secret in a saved mission for MARGIN READER and margin
teal paint. All ordinary tiers, bodies and controls qualify. The secret award
survives later failure. Practice, remote play and story replay do not earn these
local solo awards; historical records are not retroactively awarded.

Standard steel and oxide finishes need no unlock. Locked choices can be previewed
before earning them. **Save and back** commits appearance; **Cancel** discards
the preview. Gun paint affects your first-person firearm only. World pickups,
other fighters, ammunition, damage, handling and muzzle effects retain their
normal behavior. The benchmark uses standard paint. Unlocks survive failed
runs and history eviction; they are editable local progress, not authenticated
platform achievements. Campaign-completion and gold awards remain planned.

## Settings and current limits

The boot menu and in-match menu share Controls, Look, Display, Graphics,
Audio and Accessibility settings. Choose resolution, quality, frame cap, VSync, field of view,
supported FSR upscaling, an optional frame counter, sensitivity, stick
response and separate master, effects, announcer, radio and story voice
levels, and switch the campaign score on or off. The tilde key opens a
console; `help` lists its commands, and `cl_showfps 0|1|2` switches the frame
counter. Normal radio startup chooses a random populated
station and a random track. Station and track controls remain available during
play and in the match menu. Save applies a draft; Cancel discards it. The
[display plan](plans/display-quality.md) records renderer behavior.

The default Host mix reserves recordings for first blood, triple frags and
higher, the highest spree, the last fighter standing, captures, plants,
low tickets, match point and sudden death. **On** also voices regular sprees,
ended sprees, comebacks and the garage call. Double frags, lead changes,
lifted flags and the golden Railgun have captions only. In multiplayer the
radio makes room for nearby fighting and audible Host clips. Silent captions
leave the station playing at its current level. Your saved levels and announcer
mode carry across restarts.

A clock that runs out level, after somebody has scored, goes to sudden death:
the clock stops and the next score wins. A room where nobody scores for two
more minutes ends level. A Sabotage match level after its extra pair plays one
deciding round instead of a draw.

Reduced Motion stops decorative camera kicks, HUD pulses, weapon and pickup
bob, and story pan/zoom. Enabling it restores resting poses immediately. Aim,
scope, accepted firing/reloading frames, actors and machinery keep their normal
behavior. The held gun's reload dip stops; the corner's reload line and bar stay. Your separate weapon-bob choice remains saved.

Settings > Accessibility > Language defaults to **System** (matching your OS
locale including region and script, such as `pt_BR` and `zh_CN`), and offers
English alongside draft Spanish, Brazilian Portuguese and Simplified Chinese
catalogs. Changing the language updates menus and HUD immediately without a
restart; unreviewed entries fall back to English. You can also override the
locale for a session with `--locale <code>`.

The opening, recorded campaign transitions and endings use the selected
language for speech as well as subtitles. Simplified Chinese selects Mandarin.
Changing languages during a line leaves its audio playing and shows the new
text. The next line switches voices. Missing speech leaves the text readable.
Character dialogue and radio have separate recordings.

Settings > Accessibility has independent Blood and Oil controls. Both start
at Medium. High adds droplets and larger impact sprites. With Blood Off,
human hits puff grey lint and your damage edge flashes bone. Screen Flashes
still controls whether that edge appears. Oil Off keeps the sparks on
synthetic hits. Neither control affects damage or scoring.

Benchmark > Auto settings (measure and save) tests this machine and saves
the recommended graphics settings. Your pinned video choices, Blood and Oil
stay as you set them. The current preset and comparison runs only measure.

Health is bone above 50, ember at 50 or below and red at 25 or below, with an
exact number and a filled bar. A fresh critical injury pulses once unless
Reduced Motion is enabled. Ammunition uses the same numeral size; EMPTY means
the selected weapon has no usable shot, including an empty magazine with rounds
still in reserve. The centered strip follows accepted scores and objectives;
the scoreboard binding opens standings.

The current campaign is a development slice. It still needs complete art,
encounter and fresh-player review. All twenty levels and the conditional
Still Here epilogue are connected; the [campaign](CAMPAIGN.md) records what is
still owed. Automated route clears and screenshots
do not stand in for a new player's understanding of the mission.
