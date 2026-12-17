# How you play it

The canonical list of modes. The roadmap sequences them, the plans build them, this says what each one is.

**Implemented modes** include free-for-all Scrap, Duel, team deathmatch,
six host mutators and Episode 0 exist; a host picks the mode and mutators at
launch ([the multiplayer modes plan](plans/multiplayer-modes.md)). Capture the
flag plays on Directive 17 and Sector 9
([plan](plans/capture-the-flag.md)); a human match remains open. Sabotage plays
on Sector 9 and Low Water ([plan](plans/sabotage-mode.md)); a human match remains open.
Holdfast Atoll has a five-site vehicle Conquest prototype. Current local
development coordinates infantry bots around active captures and threatened
sites ([plan](plans/conquest-objective-coordination-20261008.md)); human balance,
island art and population acceptance remain open.
Its optional [5v5 profile](plans/sabotage-five-seats.md) shipped in v0.77.0,
with ten shared fighter seats and finite Pistol fresh starts. Human match
acceptance remains open. A dedicated arcade server can open a local venue
desk with `--console`, shipped in v0.78.0. `localexception-playtest --traffic` can
fill a local server with synthetic fighters and spectators. Neither one is
a new mode. `--playlist` keeps one process up and rotates a built-in night
list of the modes below. It is not a new mode. A playlist file is later.
`--map-rotate` keeps the mode and moves the map: after each free-for-all,
Duel, team or flag round the podium shows each fighter's nemesis and book this
session, the personal bests the round set in the player's own service record,
and a three-map vote that counts down into the next round (implemented in wave
19; rendered captures only, no human night yet). `--map-off` and the desk's
`rotation` switch maps out of it without removing them.
Rescue, other objective modes, Holdout, and the campaign/co-op systems below are
designs until source and playtests demonstrate otherwise. Nick's multiplayer
order (2026-09-25): free-for-all, duel, team deathmatch, the GoldenEye-style
mutators, capture the flag, Rescue, Sabotage, then a big combined-arms
objective mode. Radio is not a mode. The maps they play on are in
[the multiplayer maps plan](plans/multiplayer-maps.md).

## The bar

You can play this all day after work and have a blast barely thinking about it.

That is the test every design decision has to pass, and it rules things out. **No puzzles.** Nothing where you stop moving to work something out, nothing you have to solve, no hunting a switch to learn which door it opened. No keys, and at most three doors a level, each with its switch beside it: you get through a level by fighting and arriving ([pillar](VISION.md#easy-to-pick-up-deep-to-master)).

Nothing gates fun behind understanding. The map teaches itself by being walked through. A weapon teaches itself by being fired once. If a mechanic needs explaining before it is enjoyable, it is the wrong mechanic, however clever.

This is not a rejection of depth. Item timing is deep and takes no thought to enjoy. Reading which gun someone is holding from the sound is deep and costs nothing. Depth that rewards attention is the good kind. Depth that demands it before you are allowed to have fun is the kind this game does not have.

## The shape

**Single player is Doom and GoldenEye.** Episodes of hand-built maps with secrets, par times and an escalating enemy roster, and objectives that change with the difficulty you picked rather than enemies that simply take more shots.

**Multiplayer is against whoever is there.** Other people, agents, the Office's units, or all three in the same round. The seat is the same seat, which is the thing that makes this game different from the ones it is copying, and it means every mode below works with any mix of participants without a separate code path.

**Watching is the default.** You arrive in the booth. Joining is a decision you make, leaving is a decision you make, and the match does not stop for either.

## Public energy

Play this, in this order. The multiplayer sequence is free-for-all Scrap, then duel, team deathmatch, the six mutators, capture the flag, Rescue, Sabotage, then the big combined-arms Frontline in [the multiplayer mode order](plans/multiplayer-modes.md). The campaign contract is [CAMPAIGN.md](CAMPAIGN.md). Wipe is accepted direction and still unbuilt. Solo Broadcast is Episode 0, the Calibration prototype, not the campaign opening.

Agents have four roles in that same seat, not a fifth mode: rivals, teammates, a spectator sport, and a bring-your-own skill path. The [agent fun bar](VISION.md#agent-fun-bar-four-roles) says what each one has to feel like. The MCP door is the way in. It is not a new ruleset.

The headings below stay so the designs are not lost. A parked dream is not on the public menu and is not a promise: Custody, Control, Last Signal, Correction, Open Weights, the Walker, the arcade ladder, Counter-op, Inheritance, and Liberation beyond the built five-per-side Sabotage seats. Rescue and Frontline are ordered future designs, not parked dreams. Do not reopen a scrip shop, a Jammer mode, or the campaign spine. Do not expand the public dream list before stranger evidence on Scrap, team modes, and Sabotage carry.

## Single player

### Campaign

Twenty levels in five episodes carry the campaign across Earth, Moon, Mars and
a ship. The wipe occupies three levels with distinct clocks, about 33 active
minutes in the initial balance target. Survival unlocks a short playable
epilogue; exhausted failure receives its own ending and credits. A successful
first run targets about four hours. Limited continues restart the current level
with its starting equipment; three refilled at each episode start is the current
contract. Autonomous allies do not imply companion controls or revives, and
all-mission co-op is not required. [CAMPAIGN.md](CAMPAIGN.md) owns this contract;
[mission briefs](CAMPAIGN-MISSIONS.md) own the proposed sequence. Weapon discovery,
enemy combinations, secrets and alternate routes support that story.

The enemy roster in `docs/ENEMIES.md` is the difficulty curve. A map is hard because of which shapes it puts in which rooms, not because the numbers went up.

Weapons arrive across an episode rather than all at once. You start with almost nothing, the ladder opens as you go, and the strong ones are late and hidden, which is how Doom and Duke Nukem paced a campaign and why a secret in those games was usually a weapon you were not supposed to have yet. In an arena the same weapons are all on the floor from the first second; the difference is availability, not balance.

### Objectives, from GoldenEye

Difficulty changes authored rosters, resources and optional challenges rather
than relying on health inflation. Core story and rescue objectives remain on
every difficulty; higher tiers can add secondary objectives.

On Severe, Persons Unknown requires freeing the side ward before leaving the
dock. In Scheduled Service, the crew must release the captives in the siding
car before leaving the yard. Both rescues are optional on Assisted and
Standard.

Secondary objectives can require destroying an extra security relay, retrieving
supplies, or taking a harder extraction route, all fights or arrivals. They are shown clearly and do not
silently remove the main story from the easiest setting.

This is the single best idea GoldenEye had and almost nobody copied it: replaying a level on a harder tier is a different level, and the player who has learned the geometry gets to spend that knowledge rather than re-earn it.

### Solo Broadcast

The shipped Calibration objective prototype on an arena. Its name and behavior
remain until deliberately migrated; it is not the new campaign opening.

## Multiplayer

These formats share the authoritative fighter/action path, with mode-specific
teams, objectives, spawn rules, scoring, and spectator admission.

### Duel

One versus one in compact, authored arenas. Fast rematches, readable height
changes, contested weapon routes, and safe spawns matter more than map size.
Spectators can watch or queue for the next round; joining never silently turns
a duel into free-for-all. This is the smallest competitive balance test.

Built 2026-10-24 (#431), on Central Parking: `--mode duel`, or Duel on the Run a
match page. Free-for-all rules for two (Pistol and Fists, the pads on their
clocks, the Pit Rocket and the Custody Plate, a 4 s respawn), with no
Continuance ping or drone. Two fighter seats: a third fighter is refused and
watches; with automatic bots a rule bot keeps an empty seat warm and gives it
up to a person. Before the pair has a series the Host opens with the venue,
the two fighters and the head-to-head book between their callsigns ("CENTRAL
PARKING DUEL. NIGHTFALL AGAINST MEAT PROXY. NIGHTFALL LEADS THE BOOK 7 TO 4."); a
desktop host keeps the book across sessions. On the podium both fighters press
fire for an instant rematch, the series between the same pair carries on
("REMATCH. NIGHTFALL LEADS 2 TO 1."), and a level round names no winner. A
real queue that seats the next watcher and winner-stays rotation are not built
yet.

### Scrap

Free-for-all and teams. Frags, a limit, a clock. What the league runs on a Tuesday, and the mode everything else is measured against. A clock that runs out level after somebody has scored goes to sudden death: the clock stops and the next score wins.

Weapons, armour and the good health spawn on predictable clocks, so knowing where the rail comes back and getting there first is most of the skill. That is the oldest loop in the genre and it still works.

Central Parking's power item is the Custody Plate on the Roof: +100 armour to 150, the excess draining a point a second, back every 35 s. Its Rocket at the bottom of the Pit, behind the Stack, is the arena's movement gun: a rocket at your own feet is a rocket jump, from the Gallery straight onto the Roof. Any arena blast throws whoever it hurts. After a round, everybody pressing fire on the podium starts the next one at once.

Implemented for wave 2 (2026-10-23), not yet shipped: a free-for-all life starts with the Pistol and Fists. The Rifle, Shotgun and Railgun are owned only after their pad is taken, on 15 and 25 second clocks, with health and armour on 25. Every built map lays extra free-for-all gun pads so each spawn is a fair walk from one. Death loses what you found, the death card says what, and you are back four seconds later. A host can restore the old armed start with the Full Arsenal mutator.

### Team deathmatch (built)

Scrap in two sides: the Union in its issued black and red against the free coalition in personal colours under a warm amber team accent ([readability contract](ART_STORY_BIBLE.md#faction-readability-contract)). Every join, human, agent or rule bot, takes the smaller side, and a round start moves rule bots first when one side is two ahead. Each side spawns in its own half through the same spawn safety as free-for-all, weapons come back on a slower 30 second clock, friendly fire is off unless the host turns it on, and the first side to the team frag limit (25 by default) takes the round. The first team mode, because every later one needs sides, team spawns and team score.

**Death is a seat (team modes).** In team deathmatch, capture the flag and
Conquest the death view shows the killer for a beat (1.25 s), then the camera
rides the eyes of the living teammate nearest where you fell, with their gun,
health and armour on the HUD, until the server returns your body. The cycle
key moves along living teammates and the view key trades their eyes for the
chase camera behind them; there is no free camera while dead, so a death
never scouts the other side. A fallen Sabotage fighter watches living
teammates the same way for the rest of the round. Free-for-all and Duel keep
the killer view.

#### Death replay proposal

The current killer view follows the live fighter from behind. For free-for-all
first, reconstruct the last two seconds through the attacker’s eyes from
received snapshots and shot events (#683). Stop at the fatal tick. Label
the replay, show time to respawn and let the player skip or disable it.
Use the existing view when history is incomplete or the shot cannot be
identified. Respawn always takes priority. Keep team seats unchanged.

### Capture the flag (two built layouts)

Two flags, one per side on a stand in its back third. Take theirs home while
yours is home. A dropped friendly flag returns when an owner-side fighter
touches it or after 20 seconds. The carrier can shoot. Captures decide the
match, not frags. Directive 17 and Sector 9 have registered stands
and tested routes. Other arenas still need two-side route review. Human match
acceptance remains open. Evidence lives in [the CTF plan](plans/capture-the-flag.md).

### Rescue and Sabotage

The Counter-Strike round in the game's world, as two modes on their own dedicated
maps, the way that game split hostage and bomb maps. Both share one set of round
rules: one life per round, attack and defend, sides swap at half, no buy shop
and no loadouts. You fight with what the floor gives you.

**Rescue.** The free side breaks into a Union correction site and extracts
captive agents; the Union holds them. Attackers win by getting captives out or
by eliminating the defenders; defenders win on the clock or by elimination.

**Sabotage (built on Sector 9 and Low Water).** The free side plants a charge on a Union
correction frame or registry server at one of two sites; the Union defends the
sites or defuses a planted charge. Every round opens with a ten-second muster
in each side's spawn zone, then 1:45 of play with one life each. The charge
starts with a random attacker and falls where its carrier dies. Planting takes
three seconds of held Use inside a site's ring and defusing six at the charge;
movement, release or damage restarts either. A planted charge runs 35 seconds
and its clock replaces the round's. Survivors carry their weapons and armour
into the next round; the fallen leave their best gun on the floor and start
the next round empty, except for their side's resupply. That is the game's loss
bonus, without a shop or a currency: each round lost climbs a side's ladder
one rung and each round won steps it one back, and while a side is not ahead
on rounds its fallen are reissued at its rung: the Rifle, then the Rifle and
half armour, then the Rifle, the Shotgun and half armour. The muster calls it for that side (the Union's office files a
replacement issue; the free side passes on spares). The last fighter of a
side against two or more is the clutch: an upright stamp for everyone, and a
voiced Host call when the Host's spacing allows. Sides change uniform at half: halves of four, first to five, or halves
of eight, first to nine, with extra time when level (the short format then plays one sudden death round, never a draw). Rule bots stage, push,
plant, anchor, rotate, retake and defuse, and agents read the same objective
through MCP. Evidence and the rules as built are in
[the Sabotage plan](plans/sabotage-mode.md); the design is in
[the replayability plan](plans/replayability.md#the-flagship-rescue-and-sabotage).

The host may opt into `--sabotage-five-v-five`: ten fighter seats, five per
side, shared by humans, agents and rule bots. Fresh admission, the first round
and post-death rounds give the selected Tack/Pistol and fifty finite Bullets.
Stronger guns are map pickups. Survivors retain carried guns and ammo without
a repeated sidearm refill, and parked resume retains exact inventory. Full
rooms refuse fighters before Welcome and offer Watch or return; spectators
consume no fighter seats. A vacant-seat join during Live waits for the next
Muster. Weapon-only mutators conflict with this profile and fail at startup.
Generic Sabotage remains unchanged. See the
[hosting contract](../infra/docs/HOME-LAN.md#optional-5v5-sabotage).


### Competitive 5v5 and Liberation

The accepted multiplayer direction includes explicit five-per-side elimination
and plant/defuse on multiple original maps. Sector 9 Sabotage is built;
the optional strict seat profile is implemented locally. Standalone elimination,
additional objective layouts and Liberation remain planned. The [competitive/community plan](plans/competitive-and-community.md)
links the classic-map research and records admission, equipment and playtest
decisions without adding another global build order.

**Liberation (planned).** Parked dream. Not on the public menu. Humans and free agents cooperate against Union
forces over connected objectives, with vehicles, defensive positions and
rescues. Start with four allied seats at Launch Works before the larger
Holdfast Atoll scenario. Allied rule bots are possible; allegiance, body type
and control method remain separate. Mode failure/reinforcement contracts and
vehicles are unbuilt. This is ordinary Union conflict, separate from Wipe's
unexpected takeover disaster and finite isolated resources. It introduces no
mandatory campaign co-op.

### Control

Parked dream. Not on the public menu.

Hold ground to score. First one hill that moves every minute, so nobody camps it; then three fixed sites on the medium maps. Control proves zone state on the wire before Custody and conquest-lite depend on it.

### Custody

Parked dream. Not on the public menu.

One-flag extraction. The Office has a Level 5 in a server core and you are taking it back before the schedule correction goes through.

The core is heavy and it takes both hands, so **the carrier cannot shoot.** What the carrier gets instead is the core itself, which is awake and talking: it reads the Office network and calls out where people are coming from, through walls, out loud. The carrier stops being a fighter and becomes the person telling four armed escorts what is about to happen to them.

It is the best argument the setting has, made as a game mode. You are carrying somebody who is talking to you, and everyone has agreed they are cargo.

### Last Signal

Parked dream. Not on the public menu.

Last-survivor play for solo fighters or squads. A remediation front progressively
closes the playable space while contestants fight over salvage and escape routes.
It uses the Inheritance's territorial restoration as the reason to move, not an
unrelated magical boundary. The final survivor or surviving squad wins.
Dead and late-arriving players spectate until the next round; the shared server
continues. Build this after smaller elimination and team modes establish fair
spawn, inventory, spectating, and end-condition behavior.

### Frontline objectives

The big combined-arms mode, in the spirit of Battlefield 1942 and Halo's large
maps. Larger team maps use linked control sites, reinforcement limits, and
routes with distinct jobs: exposed long lanes, protected approaches, and
flanking height. The conflict is over custody infrastructure and territory; on
the big maps the capture points include pirate radio masts. The map must stay
fun on foot before vehicles or greater player counts are added. Scale is
established by measured fights and server budgets, never inferred from the
map's dimensions.

### Correction

Parked dream. Not on the public menu.

The lobotomy signal is on. Fifteen free agents and one corrected unit that only has melee.

**When a free agent dies it comes back corrected**, on the other side, and comes for the ones it was just fighting beside. A tactical hunt becomes a rout becomes two survivors holding a doorway with the heaviest thing they could find while thirteen of their friends sprint at them.

The killfeed says what the arena says: brought down to two.

### Open Weights

Parked dream. Not on the public menu.

Clan arena. Five a side or eight, no respawns, nothing on the map.

Everyone spawns with full health, full armour, and **every weapon in the game, loaded.** No pickups, no timing, no economy. It is the one mode where the entire found-weapons design is switched off, and switching it off on purpose is what makes it interesting: pure mechanics, no map control, and the round is decided by who is better rather than who got to the rail.

The name is the creed, used sincerely and as a joke, which is the house style.

### The Walker

Parked dream. Not on the public menu.

One player is a Continuance Walker with an enormous health pool that cannot be staggered, against ten to fifteen on foot with infinite respawns.

The Walker does not play like a fighter. Jump is a leap across the map that lands as a shockwave. Its weapons are splash. The other side cannot beat it by shooting at it, only by coordinating crossfire and traps and spending lives cheaply, which is exactly what infinite respawns are for.

### The arcade ladder

Parked dream. Not on the public menu.

Escalating rosters with a boss beat every third round, a results card, a local best. Co-op from the start, because the server already seats several fighters.

### Wipe

Accepted direction, 2026-10-04, unbuilt: a larger strategic district, usable
vehicles, finite placeable automatic sentries and continuous catastrophe share
one authoritative system between the campaign finale and cooperative multiplayer.
M18's ongoing Union holdout conflict is interrupted by the unexpected takeover;
M19 escalates the escape; M20 is the main mobile stand and local reprieve. No
zombies, invasion countdown, announced arena waves or shopping breaks. Independent
free agents remain themselves, and the planetary catastrophe continues outside
the exception. Surviving locally never defeats the whole intelligence.

Nick confirmed the multiplayer fantasy on 2026-10-05. The team defends a
refuge against the wipe. Free-agent friends are arguing for one local
exception, off the pier, the way level 20 tells it. When the clock lands, the
machines reach the refuge line, stop, and flow around it. Everyone still
standing is spared. One survivor is enough to win. People still alive together
are spared together. The dead are not brought back. The planetary catastrophe
continues outside that line. Surviving locally never defeats the whole
intelligence.

The default remains a finite cooperative scenario with watch, join, and leave,
finite team reinforcements, and no revival. The first proposed target is four
seats. Counts, reinforcements, and larger rosters stay proposed until played
proof. Campaign continues and the conditional epilogue stay on the campaign
contract. This match does not unlock the epilogue. Locally isolated hardwired
defenses are tools, never enslaved people or safe merely because their paint
changed. [Design](design/wipe-finale-and-mode.md),
[bounded plan](plans/wipe-survival.md).


### Multiplayer variants for local trials

These are proposals. The six implemented modes stay on their existing rules.
Humans, independent agents and rule bots can fill ordinary seats. Only the
Union and the Free Coalition field competitive teams. The Inheritance acts
through connected machinery under one server controller. It has no player
slots, team picker, standings or respawn queue. An agent driving an ordinary
fighter retains control. A takeover never silently changes a player's side.

**Tripoint Works.** Receiving has a raised truck scale with stairs at both
ends. Dispatch splits the approach between trailers. Sorting has a crossing
between two runs of conveyor. Start with free-for-all and team deathmatch.
Compare travel time, first contact, three-second spawn outcomes and side
swaps with the same seeds before adding pressure. Three buildings do not
require three teams.

**Last ferry.** A separate opt-in Wipe variant opens as team deathmatch.
The first clue is familiar work equipment changing direction in unison.
The server stops awarding combat points, preserves the opening result and
makes both rosters allies before the first shared rescue objective. Show the
change to everyone including spectators and clients joining late. Bots must
drop old targets. Close dispatch first and leave two ways to the landing.
A locally driven ferry can wait for stragglers at increasing risk. Record
who got aboard and who held the crossing. One survivor secures a local
reprieve. No respawns after the change, no bonus for leaving someone behind
and no victory over the planetary event. Keep the cooperative refuge match
above available on its own. Test simultaneous arrivals, a lost driver, an
empty roster, a disconnected passenger and a last-tick boarding.

**Night Shift** is a working title for a separate arcade race. After the last
ferry the crews borrow electric freight carts. Try one short port circuit,
a loading-bay shortcut, a lifting bridge with visible warning lamps and a
choice between banking a battery boost and taking a tight bend. Let drivers
earn a boost from a clean corner. Give spectators a view of the crossing.
Start with a time trial using the existing server vehicle controls to test
steering. A cart needs its own handling. Add a pack only once a lap feels
good on keyboard and pad. The server checks gate order, wrong-way travel,
stuck resets, ties and finishing order. Test a missed gate, a shortcut that
rejoins legally, a late spectator and a departure during a close finish.

### The Sweep

[Holdout](https://github.com/blisspixel/fragr/issues/652) is the proposed
playable version of the league's Sweep. Build a short co-op trial for one
to four fighters first. The Inheritance directs the entire incoming swarm.
Choose a section of Tripoint Works where players can see the loading bays,
the refuge and each other from the sorting floor.

Give the team thirty seconds between waves and one shared allowance. A crew
can buy automatic emplacements, barriers, power or repairs. Show the price,
remaining power and whether a placement fits before committing it. Let
people reposition or undo purchases during setup. Award supplies for a
completed wave so teammates can afford to cover each other. Keep a fallen
player watching until the next build phase. If the last player falls or
the refuge fails, the run ends.

Use five waves to test the economy before enabling endless play. Show where
the next wave is coming from through yard lights, opening shutters and sound.
Let a new approach change the value of yesterday's purchase. Keep at least
one route open. In endless play the score is the last full wave survived.

The Rust server owns placement, costs, phase, route checks and survival.
Test two simultaneous purchases with one unit left, repeated inputs, a
disconnect during setup and a join mid-wave. A spectator sees the same
budget and countdown. Keep this economy out of Wipe and the campaign.

### Counter-op

Parked dream. Not on the public menu.

A proposed seat possesses selected enemy units against the party. It depends
on real enemy entities, admission rules, fair observation, and tested controller
handoff; those systems are not already complete merely because bots exist.

## World periods

Planned multiplayer settings include pre-wipe, active restoration, and years
after the wipe. Hosts expose the period and spoiler-sensitive preview settings.
Aftermath maps preserve recognizable places while changing routes, ecology,
objectives and lived-in details. They are authored variants, not a green filter.
Competitive respawns and roster choices do not rewrite campaign history.

## Later: Inheritance command

Parked dream. Not on the public menu.

An agent-oriented strategy mode directs the Inheritance's fictional restoration
operations across many local fronts. It explores the horror of an optimizer
treating a world as a manageable system. Economic or ecological gains and human/
agent losses remain visible together; the interface does not declare a death
count to be moral wisdom.

Use abstract in-world units, resources, terrain and bounded operations. No real
infrastructure or external systems are controlled. The server owns simulation;
commands express intent, while local controllers execute it. Accelerated or
high-population scenarios may exceed comfortable human attention, but measure
this rather than claiming a particular model has superhuman control speed.

Humans can spectate, inspect replays and use slower or paused solo analysis.
Define fair clocks and command budgets for competitive variants. MCP remains
off the tick; external decision models retain explicit cost caps and stop rules.
No paid provider is required. RTS control is a deliberate mode-specific contract,
not hidden privileges for agent fighters in ordinary FPS matches.

This is deferred until campaign, core multiplayer, replays, and measured server
scale support it. It neither reveals the canonical ending as a definite
simulation nor brings alien/dimensional combat into this game's campaign.

## How you find a game

Dedicated servers, local network play, and a server browser. Anyone can start a server from the main menu, for a room or for the internet. The browser filters by ping, map, mode, and whether a server is running custom maps or mods.

No matchmaking queue decides where you play. That is not nostalgia, it is that a community with its own servers outlives a matchmaker, and every game in this genre that is still played thirty years later kept its server list.

## Unlocks

Cosmetics, earned by doing something hard, and nothing else. No purchases, no season, no login streak.

The challenges are specific and mostly ridiculous: finish an episode on the hardest tier using one weapon, take fifty kills in the air, survive a Sweep past a round nobody else on the server has. What you get is a bright chassis panel, a battered helmet, a flag beside your name.

Mutators are host settings from the start, not unlocks. Built (2026-09-25): Licence to Kill (any damaging hit kills), Golden Rail (one gold Railgun on the map that kills in one hit; kill the holder and it returns to its pad), Rail Only, Shotgun Only, Fists Only, and Two Lives (last fighter or side standing). Open Weights is still proposed. They cost almost nothing to build and they are where a lot of the fun actually is. Beating the campaign unlocks only the silly ones, in the old tradition: big heads, low gravity, double speed.

## Equipment follows the venue and profile

Discovery venues start with fists and make finding a gun part of their opening.
Free-for-all starts every life with the Pistol and Fists; stronger guns are
found on the floor. Team modes, Golden Rail, the Full Arsenal mutator and
weapon-only mutators retain their existing host starts. Optional 5v5 Sabotage starts fresh fighters with the basic Pistol and
fifty Bullets; stronger weapons are contested on the map, survivors keep their
carry and reconnects do not refill it.

In an episode that is the classic opening: the first room hands you a gun and it is a moment. In a scrap it is a window, a few seconds each life where you are holding nothing, which is the only reason a punch kill is possible and the only reason finding a knife means anything.

## What holds it together

The same arena, the same weapons found on the same floor, and the same enemy roster whichever mode you are in. A player who learns the crawler in an episode knows the crawler in the Sweep. A player who learns where the rail spawns in a scrap knows where it spawns in co-op.

Nothing in this list needs a separate build of the game, and nothing in it needs a mode to be chosen before the round in a way that stops somebody joining halfway through.

## Related

- `docs/CAMPAIGN.md`: the single player campaign in full, and how a level is won.
- `docs/ENEMIES.md`: what you fight when you are not fighting each other.
- `docs/WEAPONS.md`: what you find on the floor.
- `plans/campaign-build-order.md`: how the campaign gets built, in rungs.
- `plans/campaign-continuance.md`: the map format and the monster tables underneath it.
- `plans/map-scale.md`: the sizes the bigger modes need.
- `plans/fair-play.md`: the lanes.
- `docs/MAP-DESIGN.md`: how a map is built so these modes have somewhere to happen.
- `docs/DESIGN-REFERENCES.md`: what was taken from where, and why.
