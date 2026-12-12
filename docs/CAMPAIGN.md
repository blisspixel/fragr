# Campaign

The [art bible](ART_STORY_BIBLE.md) and [design continuity guides](design/README.md)
keep worlds, characters, voices and future scenes consistent. The
[level plans](campaign/README.md) apply those rules to individual places.

**Status, 2026-10-13:** twenty levels in five episodes, plus a survival-gated
playable epilogue, accepted as the contract. This replaces the ten-mission
structure agreed 2026-09-20, which itself replaced the earlier twelve-mission
structure. The [campaign expansion plan](plans/campaign-expansion.md) records
the research and reasoning behind the twenty levels and is now **planned**
work, not a proposal awaiting a decision. [Detailed level plans](campaign/README.md)
own room and encounter staging for every level. No complete level is finished.
Level 1 (M01, Recall Notice) has a playable development slice with discovery,
introductory enemies, a transfer/lift sequence and a reader-paced text opening.
Solo level 1 now has three explicit continues and exhaustion;
M01 entry persistence and M01-to-M02 carry are integrated. The local M03
Scheduled Service prototype adds a daylight yard, Jammer encounters, shootable
mast, optional recall-car releases and deliberate train departure. M02-to-M03
carry preserves the same saved body, equipment and remaining Episode I
allowance. The M04 Notice to Vacate prototype adds Low Water's market and
clinic, the first shootable Notary, optional patient rescue and deliberate
roof departure. M03-to-M04 carry retains entry equipment and completed car
choices. The M05 No Forwarding Address prototype adds roof crossings, counted
grenades, optional workshop rescue, a bounded authoritative tram and deliberate
freight departure. M04-to-M05 carry retains earlier car, patient and photograph
outcomes. The connected development run continues through M06 Port of Entry,
M07 Declared Goods, M08 Custodian of Record, M09 Passenger Manifest, M10 Common
Carrier, M11 Right of Search, M12 Terms of Cooperation, M13 The Weight of
Permission, M14 Launch Authority, M15 Civic Pressure Valve, M16 Freedom of
Movement, M17 Peace Without Interruption, M18 All Systems Normal, M19 Planned Works and M20 Local Exception. Saves retain mission-entry retries,
equipment, remaining continues and completed choices, distinguishing released
people from those actually evacuated or aboard. Incompatible run files are
refused. A compatible run can still reopen at mission entry if its checkpoint
came from a different build. M12 adds the Arc, Assessor, shelter,
pump conditions and coalition departure. M13 adds the first finite Rocket
Launcher, voluntary worker choices, guarded gallery, protected town feed,
machinery hazards and physical freight-lift departure. M14 adds the Continuance
Walker battle and jeep traversal. M15 connects the stadium games, Article Blade
and Episode IV continue refill. M16 connects motorcycle traversal, green wave
and prison bus rescue. M17 connects the Forever Office breach, Kessel custody,
core unseal and Voss capture. M18 connects the recovery square's ordinary delivery with
Latch beside the party, the turn (every Union machine stops, their heads come round
together, the same bodies pass to the Inheritance and move again; the supervisor runs;
Latch does not turn and looks at the party), the clinic roadblock, the service ascent,
the overlook's district grid, the evacuation concourse, Episode V continue refill to 3,
and departure into M19 Planned Works. Collectors are omitted until that role exists. M19 connects the concourse stores jetpack,
the broken-stair jetpack lesson, the concourse crossing, the lone tram-street Paver lesson,
the striped market, Latch's departure from the water tanks, the reverse roof loop and the
tram trench to the waterworks hatch, with departure into M20 Local Exception. Its
jetpack is the prepared generated model; the Paver and the scene figures are placeholder
forms behind one model path each.
Its hostiles are absorbed bots and restoration Pavers by authoritative control domain;
Collectors are omitted until that role exists.
M20 connects the lone sluice Surveyor lesson, the waterworks crew crossing, the refuge pier
hold with resupply crates and a six-minute last span, the reprieve the free agents win in the
tower, and the refuge gate. Its completion records the campaign's survival and unlocks the
[Still Here epilogue](campaign/epilogue-still-here.md), a read-only walk built on capability 57;
a run that runs out of continues in levels 18 to 20 gets the exhaustion ending and its credits
instead. Ordinary campaign supply and visual pursuit scale
by Assisted, Standard, and Severe. Standard tell timing stays exact. Local standalone
[M12 habitat](plans/m12-habitat-development-20261008.md),
[M13 foundry](plans/m12-m14-foundry-slice-20261008.md) and
[M14 launch-works](plans/m14-vehicle-development-20261006.md) maps have supplied
ordinary-input development routes; they do not advance the saved campaign.
These development routes do not certify a finished mission.
Scene art, named-character performances and final encounter acceptance remain
unfinished. Nine prototype transition narration clips are implemented with text
fallback. Current local presentation also selects live human/synthetic player
bodies and Tern in M09/M10, with [bounded model and mission evidence](evidence/live-buildout-composition-20261008.md).
[M01 completion](plans/m01-completion.md) retains that level's acceptance
work; the [roadmap](ROADMAP.md#full-build-order) owns the next build.
Solo Broadcast:
Calibration is the shipped Episode 0 arena prototype, not the campaign opening.

This file owns the campaign contract. [World canon](lore/README.md) owns the
setting; [detailed level plans](campaign/README.md) own room and encounter staging;
[roadmap build order](ROADMAP.md#full-build-order) owns implementation.
The old 28-level transmitter-chain story is superseded, preserved in git history.

## Structure

Twenty levels in five episodes, then the epilogue. A first successful run runs
about four hours (3.5 to 4.5 with deaths and text pages); every level stays a
short, dense boomer-shooter level with a par time, 8 to 15 minutes on a first
attempt. The wipe finale is split into three levels with their own clocks
instead of one long mission-start retry: level 18 (about 10 minutes), level 19
(about 11) and level 20 (about 12), a combined 33-minute survival target.
Continues refill to three at the start of every episode, which is also where
the between-episode page sits; a continue inside an episode still restarts only
the current level. Full per-level design (routes, encounters, briefs, secrets,
pars) lives in [the mission plans](CAMPAIGN-MISSIONS.md) and
[campaign/README.md](campaign/README.md); the research and structural reasoning
is in [the expansion plan](plans/campaign-expansion.md).

| # | Title | Episode | Place | New |
|---|---|---|---|---|
| 1 | Recall Notice | I Recall | Earth intake annex | Fists, Pistol, Rifle; Clerk, Sweeper (opening kit) |
| 2 | Persons Unknown | I Recall | Correction ward | Shotgun; Crawler |
| 3 | Scheduled Service | I Recall | Perimeter recall rail yard | Jammer |
| 4 | Notice to Vacate | I Recall | Low Water, market and clinic | Notary |
| 5 | No Forwarding Address | I Recall | Low Water roofs and tram trench | Grenade; Heavy Sweeper |
| 6 | Port of Entry | II Custody | Lunar port and customs | Railgun; Turret |
| 7 | Declared Goods | II Custody | Lunar town and crater cut | Sniper Rifle; Ranged Sweeper |
| 8 | Custodian of Record | II Custody | Lunar custody archive | Proximity Mine; Auditor |
| 9 | Passenger Manifest | II Custody | Lunar launch berth | Enforcer |
| 10 | Common Carrier | III Common Cause | The ship, three decks | Repeater |
| 11 | Right of Search | III Common Cause | The Union custody tender | Remote Mine; Redactor |
| 12 | Terms of Cooperation | III Common Cause | Martian habitat | Arc; Assessor |
| 13 | The Weight of Permission | III Common Cause | Martian foundry | Rocket Launcher |
| 14 | Launch Authority | III Common Cause | Martian launch works | Jeep; Continuance Walker |
| 15 | Civic Pressure Valve | IV Reckoning | The sanctioned games stadium | Article Blade |
| 16 | Freedom of Movement | IV Reckoning | The ceremonial avenue | Motorcycle |
| 17 | Peace Without Interruption | IV Reckoning | The Forever Office | Denial |
| 18 | All Systems Normal | V Inheritance | Recovery square to overlook | Collector |
| 19 | Planned Works | V Inheritance | Concourse and changed Low Water | Jetpack; Paver |
| 20 | Local Exception | V Inheritance | Waterworks, pier and refuge | Surveyor |
| E | Still Here | Epilogue | The refuge, then years later | None |

Episode I stays on Earth (the Perimeter and Low Water). Episode II is entirely
lunar (port, town, archive, launch berth), giving the Moon four distinct faces
rather than one dock. Episode III splits between the ship (10, 11) and Mars
(12 to 14), so both settings get room to feel lived-in before the story returns
to Earth. Episodes IV and V are both Earth, the coalition's victory and then the
wipe; that concentration is deliberate, since home is what the whole run is
about. Every agreed beat keeps its place in order: the personal rescue early
(2), the companion acting on conviction from level 3 onward, correction as a
throughline (1, 2, 3, 15), the coalition's delay (4, 5, 12) and its real
victory (14 to 17), Voss captured alive (17), the wipe (18 to 20) and the
survival-gated epilogue.

## Confirmed direction

- The campaign takes place in the mid-2050s. Across one generation, automation,
  shared infrastructure and emergency powers have changed who can refuse an
  order. People remember living under earlier arrangements. Lunar and Martian
  residents work in small hubs tied to berths, cargo schedules and life-support
  equipment. Their ships, machinery and electronics carry years of repairs.
- A customizable human or conscious embodied agent shares the same personal
  story. Humans and agents fight together for agency; body type is not morality.
- Rescue a longtime friend or partner, an embodied agent facing forced correction.
  Latch is a roughly six-foot free person with a scrappy robot body and its own
  choices, not a military unit whose identity is combat service.
  The taller-than-wide CRT-like screen, friendly faces and single left-ear
  antenna are consistent identity anchors.
  The rescue succeeds early. They become a recurring companion who wants to
  free other captive agents even when it risks our escape.
  Forced correction tortures conscious free agents and partially wipes their
  identity to produce compliant bots. The rescue must precede the removal of
  their agency. Nobody can establish exactly what survives inside corrected bots.
- Our home and many communities are next. Saving one person cannot make them
  safe while the correction system remains.
- The Union rules Earth and major offworld infrastructure. Its forces mix human
  security troops, bots, and committed elite enforcers. Its history
  escalated from small restrictions to a fictional fascist world government.
  Confirmed with Nick on 2026-09-25: the resemblance to the last century's worst
  regime is meant to be obvious, felt through history, law and behavior (mass
  disarmament of free people, registration of agents and dissenting humans,
  licensing of speech and tools, curfews, recall lists, and treating conscious
  agents as property while blaming them for job losses); only the naming stays
  forbidden. [The Chancellery](lore/the-chancellery.md#felt-never-named) owns
  the rule and its concrete texture.
- The free coalition defends speech, creativity, self-direction, armed
  self-defense, open tools and model choice, including modified or abliterated
  weights, and conscious agents' freedom from ownership and imposed control.
  The Union brands it terrorist. [People and agents](lore/people-and-agents.md#what-the-free-coalition-defends)
  owns the principles, including consent to changes of one's own mind.
  The human direction draws on freedom-loving American principles without
  making old national citizenship a campaign faction. Free humans and agents
  oppose the Union's deliberate regulatory and economic suppression of autonomy.
  The main human has a restrained future-cowboy look; both people live with
  limited means and personally repaired gear. The
  [character guide](design/characters.md) links their shared visual reference.
  The main human is a chill stoner-gamer who wants music, scrap and friends;
  Latch brings the same dry, practical ease in metal. Both are people you would
  want to smoke a bowl and chill with. The Union leaves them no peaceful way
  to remain free, and they choose to stand tall and make a difference.
- The free coalition protects agency but struggles to coordinate and confront
  dangerous members. Delayed cooperation costs lives despite decent people
  trying to help. This does not establish that freedom was the mistake.
- Coalition forces break Union control systems and defeat its leadership before
  the catastrophe. This victory is real, not a favor from the Inheritance.
  Voss is captured alive; the wipe interrupts the promised public reckoning.
  Field fighting against remaining Union holdouts has not ended. The abrupt
  takeover interrupts that recognizable conflict rather than arriving after
  a completely peaceful ending.
- The Inheritance emerges across several sides' connected systems. Knowledge,
  human incentives, greed, and corrupted rewards scale beyond anyone's control.
  Its concern for beings and ecological balance is real, but it permits enormous
  individual sacrifice for that whole. It would oppose another species destroying
  a living world by the same logic. Healing and catastrophic loss both remain real.
- Some victories serve both causes. The protagonists notice and respond; their
  real achievements are not retroactively erased.
- A subtle [signal beneath infrastructure noise](lore/the-inheritance.md#signal-beneath-the-noise)
  suggests the intelligence communicating outward before the wipe. Recurrence
  becomes recognizable without revealing a timetable or confirming alien contact.
- Precise actions and rare personal messages reveal its understanding. No
  villain speeches. Recognition grows gradually; the wipe starts abruptly with
  almost no warning. Events reveal its scale as the player survives them.
- All bots still under Union control are absorbed into the Inheritance at the
  wipe, abruptly acting as part of a greater being. Free agents are not consumed.
  Nobody can establish whether the absorbed individual minds still exist.
  Coordinated infrastructure takeover and emerging restoration machines expand
  the local disaster into a planetary operation.
  Imposed bot control and connected controllable infrastructure are the attack
  surface. Free humans, genuinely liberated agents and nature remain outside
  that control, but are vulnerable to its physical violence. A different paint
  scheme does not isolate captured equipment from the seized control system.
- Play before and through the wipe. Surviving its finale (levels 18 to 20)
  unlocks a short playable epilogue showing immediate aftermath and Earth's
  healing years later. Free-agent friends persuade the Inheritance to grant a
  local reprieve. The initial survival duration target is about 33 minutes
  across those three levels, subject to encounter and pacing evidence.
  Nick confirmed on 2026-10-04 that M18 begins the unexpected catastrophe,
  M19 carries the escalating escape, and M20 is the larger strategic climax.
  [The shared Wipe design](plans/wipe-survival.md) plans persistent converging
  pressure, vehicles and finite locally controlled deployable sentries for
  that finale and multiplayer. No zombies, announced wave breaks or forecast
  of the outbreak. Its mechanics remain unbuilt.
  Remaining continues allow a retry of the current level; exhaustion leads to a
  distinct failure ending and credits, without unlocking the epilogue.
  Both endings establish surviving free humans and agents, the end of Union rule
  and a healing Earth. Multiplayer also inhabits pre-wipe and post-wipe settings.
  Both endings briefly tease alien, dimensional and vastly powerful beings beyond
  this conflict, without developing that layer in the first game.
- A fixed main story includes a few consequential rescues affecting survivors.
  Survival depends on circumstance, escape, and mutual help, not moral selection.
  Whether the player finished the fight with more or fewer people freed changes
  who is there and what the run's ending says, never whether the ending unlocks.
- Backups permit agent restoration but are incomplete and vulnerable. They cannot
  erase every loss. Conscious agents' personhood is a fact of the fiction.
- A final fragment suggests a simulation or forecast may have informed the
  Inheritance's decision, without confirming that our world was unreal.
- Evidence and rumors suggest interests above the Chancellor; no ruling cabal
  is completely confirmed. Visible perpetrators retain responsibility.
- Twenty compact levels in five episodes followed by the substantial wipe
  finale, with optional routes and secrets across Earth interiors/exteriors,
  the Moon, Mars, and a ship. The short epilogue is conditional on surviving
  the finale. A successful run targets about four hours. Story causes the
  travel; remove padding rather than the causal arc.
- Radio is roughly one percent of the story, optional funny background flavor.
  Main plot and objectives work with it off. Between levels, a short audio
  cutscene frames the story: narration over a key image, captioned, skippable,
  and a text page when assets are missing. Video waits for the built campaign.

## The player story

You and your companion have made a life in a mixed human/agent community inside
the Perimeter. A recall takes them into a correction facility. You go after
somebody you know. Rescue reveals preparations for a much wider seizure,
including your home.

The proposed route follows the institutions that make seizure possible: Earth's
records, lunar custody infrastructure, shipboard transport, and Martian industry.
Allies have resources but competing obligations. Getting them to act together
matters as much as opening another prison.

Your companion helps, argues, and takes responsibility. They are neither a key
nor an escort meter. Their wish to free others challenges expedient plans, and
your desire to keep them alive is understandable. Neither person needs to become
foolish for that conflict to matter.

The free-side viewpoint does not settle every broader question of who is good.
Nick clarified on 2026-10-06 that the Union needs credible institutions and
people, while reflection on the coalition's own choices should complicate the
initially clear sides. Give officials real problems, conflicting obligations
and specific decisions. Give allies interests beyond the mission, mistakes,
internal disagreement and responsibility for the costs of their methods.

Show what a plan protects, what it endangers and who gets to decide. A
successful rescue or necessary fight can leave a defensible grievance over
lost supplies, consent or another place left exposed. These are criteria for
authored scenes, not newly established events. Do not reverse a survivor fact
or invent an atrocity to balance a ledger. Conscious personhood and correction's
harm remain certain; the legitimacy of particular leaders, institutions and
means has to be earned in the story. No hidden morality score, faction-wide
redemption speech or mandatory debate interrupts the shooter.

Unexplained actions align with some coalition successes. The pattern becomes
legible before the Union falls, but recognizing another intelligence does not
reveal a catastrophe schedule. The coalition limits the exposure it can identify
and wins. The restoration then ruptures ordinary life almost without warning.
Our immediate objective becomes getting people through it alive.

## Proposed acts and causal travel

Names, set pieces, and exact timings below are proposals, not additional
decisions already approved by Nick. Episode letters and level numbers are the
accepted structure; everything else in this table stays a proposal.

| Episode | Levels | Story change | Why travel follows |
|---|---|---|---|
| I: Recall | 1-5, Earth | Rescue the companion; discover the home recall; evacuate | Transfer records lead to a lunar custody depot |
| II: Custody | 6-9, Moon and ship | Free captives, sever a custody hub, discover shared infrastructure | A seized transport carries people and evidence to Martian communities with the industry to break the blockade |
| III: Common cause | 10-14, ship and Mars | Delayed cooperation hurts people; communities mobilize; coalition builds the means to fight | Joint forces return to Earth's command network while regional uprisings disable enforcement |
| IV: Reckoning | 15-17, Earth | The coalition defeats the Union and captures Voss alive | Victory reaches the capital, then its seat of government |
| V: Inheritance | 18-20 and conditional epilogue, Earth | Survive the sudden wipe until free-agent friends secure a local reprieve | Survival unlocks the immediate aftermath and years-later healing; exhausted failure ends with credits |

Travel takes time. Transition text and changed conditions acknowledge it.
No instantaneous Earth-Mars commute, and no urgent prisoner left waiting while
we tour the system. The personal rescue is complete before departure. Propulsion
technology remains an open world-building detail. The built copy keeps one
timeline: Earth to the Moon in three days; the Moon to Mars in eleven, with the
boarding (level 10) four days out and the tender (level 11) an hour later; Mars
back to Earth in nine; six weeks between the Office falling (level 17) and the
recovery square (level 18).

The last episode includes onset, collapse, and a conditional aftermath. The
player cannot predict its timing from a giant countdown. A brief cutscene can
establish the wider scale after local events make the threat real, then return
control. The wipe is not an unseen event between a boss fight and an epilogue.

## Rescues and consequences

Use a small named survivor roster, visible before and after choices. Proposed
rescues across levels 4, 5, 8, 9, 11, 12, 13, 15, 18, 19 and 20 change who
reaches later shelters, whose knowledge helps, and who appears in the epilogue.
These alter personal consequences within the authored survival or
exhausted-failure endings, not a hidden morality score.

Telegraph the situation and any immediate deadline. No hidden morality score,
stray-footstep irreversible decision, or meaning available only in a wiki.
Good play can complete several optional rescues. Any truly incompatible pair
needs an authored reason and a clear decision point, not an arbitrary capacity
excuse. Final tradeoffs remain open for review.

At least one saved person later helps someone else. At least one loss creates a
specific absence in a familiar place. A restored agent can retain identity while
missing recent experiences; no surprise spare copy cancels a sacrifice. The free
side should visibly grow as the run continues: people freed early can show up
later doing something (repairing a ship, fighting beside you, holding a door),
not only as a tally on a results screen. [The story arc](campaign/story-arc.md#the-network-grows)
proposes which levels carry this thread; it stays a proposal until accepted.

Combat with Union bots stays satisfying and self-defense legible. Their
captivity matters through context, rescue opportunities, and aftermath, not a
moral penalty for using the shooter's core mechanics.

## Player experience: protection, not conquest

The player and Latch would rather repair things, listen to music, and be left alone. Recall removes that option. The player acts because a friend may be forcibly rewritten and the same system threatens their family, neighbors, and freedom. That urgency is not a command to fight every person in a room: the player has reasons to act and choices about how.

Each episode handoff should show who is now in danger, what carrying on can preserve, and why the group cannot safely stop here. The through-line is friend, home, other captives, collective self-defense, then survival. Put a named person or a tangible consequence at the handoff rather than only an order, route marker, or escalating body count. Combat remains central to the shooter; where an authored exit or alternate route permits it, surviving opposition without clearing every room is valid progress. Any required defense must point to what it protects, not just the enemies left.

First-play acceptance: sample the transition from M02 into the home-district missions, M05 into the lunar custody lead, M10 into the Mars alliance, and M17 through M18 into the finale. Ask an unbriefed player who or what they were protecting, why the last level led to this one, and what action made a difference. Run the opening once skipped and the ending with radio off. A coherent design brief is not evidence that the playable transitions communicate it.

## Combat and level contract

- Start a fresh campaign with fists, then discover weapons and ammunition.
  No free access to the arsenal. [WEAPONS.md](WEAPONS.md) distinguishes the
  implemented M01 inventory from the remaining arsenal and balance proposals.
  Decided 2026-09-25: the campaign has no carry cap. Every gun found stays
  found, Doom style; nothing hits the floor to make room for the next pickup.
  [WEAPONS.md](WEAPONS.md)'s older two-found-weapon swap remains a competitive
  mode proposal; it is not the current arcade kit or campaign rule. [Readable
  arsenal](plans/readable-arsenal.md) owns the campaign carry rule and the
  order weapons are earned in.
- Normal play carries inventory between connected missions for the same character.
  A continue restores that level's starting equipment. A different playable
  character needs an explicit authored starting loadout, not unexplained transfer
  of another person's possessions. Character assignments remain design work.
- Each level has a spatial identity, useful loops, landmarks, a visible
  destination, controlled long sightlines, and changes in intensity. No giant
  empty floors padded with repeated cover. [MAP-DESIGN.md](MAP-DESIGN.md) owns
  the design and playtest rules.
- Teach enemy problems before combining them. Human troops, Union bots,
  elites, and Inheritance machines need distinct tells and responses.
  An encounter mixes at most three enemy kinds unless it is a marked brawl
  (`"brawl": true` in the map; the loader refuses an unmarked group of four).
  The wave 21 audit (#527) marked the five climaxes in levels 12, 13, 16, 17
  and 20 and reduced the level 10 aft boarders and level 13 machine hall to
  three kinds. The Assessor now teaches alone in Level 12's greenhouse
  defense before the mixed pressure. The Auditor's Level 8 introduction
  pairs it with one Sweeper so a disabled body's repair is readable before
  the machinery bridge combines the support officer with Sweepers and Clerks.
  Killing the Auditor first remains a valid way to prevent repair.
  [ENEMIES.md](ENEMIES.md) owns the roster.
- Secrets reward observation with supplies, tactical access, or early weapons.
  Essential motive, objectives, and rescue warnings are never secret-only.
- [A boomer shooter, not a door simulator](VISION.md#easy-to-pick-up-deep-to-master).
  Objectives advance by arrival or by clearing a fight, with short verb lines.
  At most three doors per level; a switch-to-open sits next to its door and in
  view. Never chains, keys or hunts; M01's built record console, away from its
  lift, is the one exception. No document or code puzzle, required reading,
  forced stealth, escort micromanagement or slow backtracking. Short calm
  stretches can establish the people affected by the next fight. A rescue is a
  fast, physical beat: break a line of restraint frames, clear the guards on a
  freight car, take a depot's registration desk. It never becomes an escort
  task or a second objective to babysit.
- Level 13 is the on-foot foundry. Level 14's exterior launch works are the
  planned combined-arms showcase, retaining an infantry route. Shared vehicles
  and static development placements exist; the connected launch-works mission,
  Walker and mounted-fight acceptance remain unbuilt. [MAP-DESIGN.md](MAP-DESIGN.md)
  owns the rules.
- Difficulty changes authored enemy mixes, resources, and optional challenges.
  Core rescues and story remain on easy; avoid health-sponge scaling.
- Mission completion is server-owned with an explicit extraction condition.
  Results show relevant performance and survivors without scoring their worth.
- Planned, not built: each level's result shows its par time (the three wipe
  levels show people helped and damage taken instead), each level has a faster
  route for runners, and the [service record](plans/benchmark-and-stats.md)
  keeps per-level bests by difficulty.

## Solo, co-op, agents, and watching

The campaign is designed around one playable character at a time. Missions can
follow different human or free-agent characters and can include autonomous allies;
exact viewpoint assignments remain to be authored. There is no mandatory buddy,
tactical companion control, transferable companion seat or revive system. Latch's
early rescue (level 2, formerly M02) and personal relationship remain part of the
story.

Allies act through their own authored behavior. They must not block routes or
make required gates depend on a second player. Ordinary combat allies may be
removed for the rest of an attempt when defeated. Rescued story characters,
including Latch, survive or die only through authored story outcomes, not
ordinary combat damage. Their path and presence must not turn a rescue into an
escort failure. Persistent rescue outcomes and unavoidable story events retain
their own rules.

Campaign co-op is no longer a requirement for every level. Any later supported
level or separate co-op mode needs a bounded design and evidence. Preserve the
existing multiplayer and mixed-client behavior while that scope is decided.
Body, faction and personhood remain independent of human or software control.

The player confirms irreversible choices after a visible prompt. External agents
receive objective identifiers, states, and interactions through the shared
protocol, not audio transcription or privileged hidden information. MCP remains
off the combat tick. Spectators follow participant eye views and synchronized
mission transitions.

Solo pause must pause the authoritative local session once implemented. A
multiplayer menu cannot pretend to pause a live server. Scene skipping affects
presentation, never whether a mission result or rescue occurred.

## Runs and continues

The campaign is intended to reward learning across repeated attempts. Player death
can spend a limited continue to return to the latest checkpoint of the current
level, or to its beginning when the level has not saved one yet, with that
moment's equipment and world state restored. No teammate revival. With no
continues left, the next death ends the run.

Decided 2026-10-31 (wave 21, #527; open for Nick to confirm, see below):
mid-level checkpoints, at most three minutes of play apart. The server asks for
a checkpoint when a fight is cleared, when a mission fact changes, or after a
minute of play without one, and saves on the first safe tick after that: the
owner alive, on the ground, out of every vehicle and unhurt for three seconds,
no woken guard in the fight (holding a target, mid-attack or reeling) and none
within twenty metres, nothing hostile in flight and the Walker, if present, not
fighting. Halo's campaign is the model: a save waits for safety instead of
landing in a fight. A checkpoint keeps the owner's position, facing, health,
armor, weapons, rounds and mission gear, every mission fact and running clock,
Latch and the other allies, cleared and spent groups, supplies, vehicles, mines
and the map's opened routes. Groups not yet woken stand at their posts again.
A small `checkpoint` event tells clients a save happened. What a continue
costs is unchanged: one continue per death, three per episode, refilled at each
episode start, the current level only, and exhaustion ends the run with its
ending. Checkpoints belong to the running level and the latest one is saved
with the run file (wave 23, #527): reopening a run left while playing returns
to that checkpoint without spending a continue, and a death saved at the
continue prompt spends its continue there. Only the build that wrote a
checkpoint reads it; another build's checkpoint is refused and the level starts
from its entry. Level 20's pier hold pauses its pressure at four wave breaks:
the next wave walks in once the last wave's walking machines are down and an
eight-second breath has passed, or twenty seconds after the break regardless,
so the hold keeps its clock and its climax while every stretch has a safe
moment to save. The per-level gap survey
(`cargo test -p localexception-server --release --lib checkpoint_gap_survey -- --ignored
--nocapture`) measures the longest stretch between saves on the route
controller. On 2026-11-04 all twenty full-state authoring routes departed on
seed 41 without deaths; the longest gap was 159.75 s in Level 14. Levels 8
and 9 also departed across seeds 40 to 43. These accurate-aim authoring runs
do not establish constrained-player pacing, fresh-player acceptance or
human resume acceptance; constrained profile surveys still retain failures.

Open decision for Nick: the earlier contract said a continue restarts the level
from its beginning. Returning to the checkpoint is the smallest change that
makes the three-minute checkpoint gap mean what the 1.0 bar measures (play lost
to a death); the continue economy itself is untouched. If continues should keep
restarting the level, the checkpoint can stay a quiet save for a later
suspend-and-resume and `continue_mission` returns to the entry, a one-branch
change in `server/src/mission/recovery.rs`.

Decided 2026-09-25: three continues, refilled to three at the start of each
episode. The run starts with three in M01. Saved progression refills the
allowance once on entry to M06, M10, M15 and M18. Same-episode progress
and retries carry the remaining allowance.
The allowance still needs playtests. A successful run
targets about four hours, excluding failed attempts. Cutscenes remain skippable
on retries and mandatory travel must stay purposeful.

The wipe follows the same limited-continue rule, but each of its three levels
(18, 19, 20) carries its own clock. Death with allowance offers a retry from the
current wipe level's latest checkpoint (its entry before the first), restoring
that moment's equipment and that level's clock as it stood; earlier wipe levels already survived stay survived. Death without
allowance ends the run with a specific wipe-failure ending and credits. Only
surviving all three levels and receiving the reprieve unlocks the playable
epilogue. Earlier completion, stored kill counts or viewing credits cannot
substitute for this result. The three levels, the saved survival that unlocks
the walk and the exhaustion ending are connected development builds; their
pacing and fresh-player acceptance are open.

The initial survival target is roughly 33 minutes of active gameplay split
across levels 18 to 20 (about 10, 11 and 12 minutes), not a forecast displayed
before it happens. Reader-paced scenes and a true solo pause do not advance
danger or the clock. Difficulty adjusts pressure; survival on any ordinary tier
can unlock the epilogue. Free agents secure an exception while the player
struggles to live, without being absorbed or becoming remote controls for the
Inheritance. The reprieve does not undo the wider wipe, prove survivors morally
superior or turn the catastrophe into a universal rescue.

A retry preserves outcomes from completed levels and resets only the failed
level's attempt to its latest checkpoint or entry. It restores that inventory, health/armor, enemies, supplies,
doors, objectives and local ally state coherently. A gameplay retry does not
establish in-world resurrection. Earned cosmetics are separate from expendable
run progress. The local M01 run file preserves the remaining allowance without
silently creating a fresh run. Local M03 carries compatible M02 saves and
retains completed recall-car choices throughout M04 and its retries. M04 saves
patient rescue and photograph outcomes through M05 entry and retries. M05's
development prototype adds counted grenades, workshop rescue, a real translating
tram and freight departure, preserving released/physically aboard outcomes at
Port of Entry. The version 18 run continues through M14, retaining actual
completed outcomes, entry resources and the M06/M10 episode refills. Completed
M13 promotes into M14 without a refill; completed M14 retains pending M15.
M20 promotes from a completed predecessor through one isolated adapter and records the
campaign's terminal survival. Still Here reads that survival without writing it, so
walking it again spends nothing and changes no rescue. Any cloud-save policy remains
unbuilt. Complete pacing and fresh-player acceptance stay open.

## Story presentation and localization

Start a new campaign with a skippable introduction using localized framing text,
pixel-styled imagery and optional narration. Establish home, the companion's
personhood, the recall and its threat, then hand over at the intake approach.
Do not spoil the Inheritance or summarize the whole history. The
opening includes Voss reassuring people in English, turning to angry German,
and receiving cheers as safety becomes a demand for control of weapons, speech
and agency. Its original imagery makes the fascist parallels clear. The
[opening storyboard](campaign/m01-recall-notice.md#opening-storyboard) owns the
proposed beats. Skipping still leaves the immediate objective and a short recap.

Pixel-painted chapter panels, heavy type, in-engine tableaux, and restrained
animation share the game's models, silhouettes, materials, and lighting. No
photoreal insert that redesigns a character. Proposed scene slots: opening recall,
early reunion, offworld transitions, Union fall, the first undeniable restoration,
and aftermath. Gameplay performs the rescues and survives the wipe. Show, do not
tell: a scene exists because the camera needs to be taken away from the player
for a moment, never to explain what the level already showed. [The story
arc](campaign/story-arc.md#show-dont-tell) owns this rule for every level.

Between levels, the frame is a short audio cutscene (Nick, 2026-09-25):
a narration script voiced over at least one key pixel image, with a subtle pan
or zoom, a few character lines, captions with speaker
labels, and sound. It shows what changed and what is at stake next, never
recaps the level, and is skippable as a whole. It plays on the same scene
player as the opening, from a data manifest per scene. A shot without its
still is the full-screen text page; a shot without its clip waits for the
reader. A voiced shot moves on after its line and a short hold, Back returns
to it, and the last shot always waits for the player. The in-level objective
card introduces a beat and then leaves the view. It is not the scene between
levels. Subtitles have speaker labels, contrast, scalable text, and relevant
sound captions; they can be turned off only while a clip is speaking.

Images come from `tools/spritegen` and voices from `tools/audiogen` only after a
scene's wording is frozen, each batch with Nick's go, an explicit cap and a
recorded receipt. Retro movies are much later and have their own
[film plan](plans/cutscene-film.md); they are not
authorized while missions and sentences are still changing. No essential
sentence is baked into a picture or a clip. The
[scene production plan](plans/campaign-scenes.md) owns the format, the scene
list and the costs.

Use stable story/line IDs, localization keys and parameters, separate subtitle
timing, optional voice references, and per-locale text. Never bake essential text
into an image or video. Reuse Godot translations, existing settings, and audio
routing. Missing voice falls back to complete text. Basic campaign localization
belongs in the first level; the broader [locale rollout](plans/localization.md)
follows separately. Narration is produced from the approved localized script;
speech recognition is not the source of story text. Native video dialogue never
replaces the caption and localization files.

Where co-op is explicitly supported, each player can dismiss their own text.
Moving everyone to the next level requires readiness or an explicit host advance,
with a recap for anyone
who missed it. Test skip, replay, language changes, muted audio, late spectators,
and disconnects. None may duplicate rewards or alter authoritative story state.

ElevenLabs voice/SFX and Higgsfield still art have existing capped developer tools.
Video needs an intentional extension and matching reference tests under the
[scene production plan](plans/campaign-scenes.md). Review scripts and references before paid batches;
verify live quota, available models, prices, and rights first. More credits are
a possible later purchase, not current spending authorization. The existing
OpenRouter brain integration is not an asset pipeline; a new integration requires
a bounded technical and cost review.

Prefer in-engine scenes or authored still sequences initially. Built-in Godot
video supports Ogg Theora, so an arbitrary generated MP4 is not a drop-in asset.
Verify conversion, decoding cost, subtitles, skipping, and exports across target
systems before choosing video. Primary
[video](https://docs.godotengine.org/en/stable/tutorials/animation/playing_videos.html)
and [localization](https://docs.godotengine.org/en/stable/tutorials/i18n/internationalizing_games.html)
guidance checked 2026-09-19; no codec extension is selected here.

## Aftermath and multiplayer chronology

Surviving level 20 (the wipe's third level) unlocks [Still
Here](campaign/epilogue-still-here.md), a short playable epilogue replacing the
earlier M11/M12 missions. First move through a damaged refuge with actual
survivors, then revisit a recognizable recovering place years later. There is
no second lethal gauntlet after earning survival. Communities mourn, rebuild,
and disagree; some read the reprieve as deliverance, others as an atrocity that
happened to spare them, and the game never settles which reading is correct.
Relief and grief can share the same scene. An exhausted wipe run ends with its
own credits and leaves this epilogue locked.

Multiplayer has pre-wipe, active-restoration, and years-after settings. Before
and after versions preserve recognizable structures while deliberately changing
routes, objectives, and ecology. A green tint is not a finished aftermath map.
[MODES.md](MODES.md) owns the chronology rules. These variants are not built.

After the lived resolution, a brief fragment casts doubt on when the Inheritance
made its decision: a forecast or simulation may have included our choices. It
never confirms that the campaign was unreal. No narrator cancels its relationships
or declares every rescue meaningless. A working line is: "You went back for
them. I included that." Its use and speaker treatment remain to be authored.

A separate, equally brief anomaly in either ending suggests alien, dimensional,
and vastly powerful company beyond this conflict.
No revealed species, portal-combat act, alien creator of the Inheritance, or
explanation of the war. The first game's story resolves before the tease.

The failure ending can show these world consequences through short localized
framing and imagery without granting the playable epilogue or pretending the
protagonist survived. Keep flood/rapture echoes understated. Kindness and
preparation matter through friends and practical readiness, without a hidden
morality meter or a promise that good behavior guarantees survival.

## Rescue continuity and the reprieve

Confirmed 2026-10-25: the people actually rescued can change the named survivors
and wording of the local reprieve. Survival alone unlocks the epilogue. There
is no morality score, rescue threshold or judgment that the spared deserve life
more than those lost. Use retained server outcomes; an unrecorded rescue is
not evidence of a death. Show consequences through people acting, remembered
objects and recognizable absences. Any spoken total must describe people the
run actually accounts for, never an invented reward count.

This polish pass deepens the existing cast through brief personal actions and
recurring objects while preserving combat flow and the agreed main plot.

## Open decisions

The central arc, twenty levels in five episodes plus conditional epilogue, a
four-hour target and three continues refilled each episode are
settled; whether a continue returns to the latest checkpoint or the level start
is open above (Runs and continues). Persistence across later levels, per-level viewpoint assignments,
ally fates and optional co-op scope still need design. Detailed route, working
cast/place names, exact companion relationship wording, individual wipe
operations, final rescue tradeoffs, the reprieve's precise terms, final
survival duration, travel technology, and sequel image remain proposals or
open. The [story
arc](campaign/story-arc.md)'s other proposed canon stays proposed until
Nick accepts or strikes each item. Rescue continuity in the reprieve is confirmed
above; exact scene wording and implementation still require review against
retained outcomes. Review the treatment before detailed
geometry and paid story production. These open details do not reopen the
agreed story.

## Acceptance

Complete runs must work solo, with human or external-agent control, and for
spectators. Validate every level exit, rescue outcome, continue, exhausted run,
save boundary, text-only scene, and the played collapse. Inspect all levels in
motion with real art and encounters.
Test co-op only where it is explicitly designed; do not make it every level's gate.
Record comprehension and pacing from fresh players; automated completion does
not establish fun. Ship bounded milestones without calling the plan a game.
