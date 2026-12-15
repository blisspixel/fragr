# Level 18: All Systems Normal

**Appearance anchor for level 18:** Preserve established Earth materials and landmarks; sudden local failures and coordinated infrastructure change begin the wipe.
Shared [world direction](../design/earth.md) and
[character, voice and scene continuity](../design/characters.md) govern assets
and staging. This anchor is a production target, not finished-appearance evidence.

**Status:** built and connected; the turn is server authority (wave 19). Earth
at the abrupt onset of the wipe, with a ten-minute target and its own retry.
Nick's 2026-10-04 direction places the larger strategic stand in M20; see the
[shared Wipe plan](../plans/wipe-survival.md). The Collector is not built, so
the clinic route is a roadblock of absorbed Union machines.
[Treatment](../CAMPAIGN-MISSIONS.md#level-18-all-systems-normal).

**Built turn (wave 19).** The square's machines are placed at work, authored
under Union control, with one human supervisor (a Clerk), under the recovery's
ceasefire: walking among them does not raise them and shots do not land on them
(Latch: "Leave the bots be. They're on the rubble contract till somebody frees
them."), so the turn is the first thing that happens to them. Latch stands at
the depot with the party (`companion_start`) and follows as in Episode I. Handing in the tram
part (`aid_checkin`) starts the turn at that tick (`m18.turn_started`):

| Ticks into the turn | Server | Client |
|---|---|---|
| 0 | Every body stops; any tell, burst or channel ends unresolved | The score cuts at once and a tuned station pauses |
| 10 | Every Union machine's head comes round to the overlook at once and its control passes to the Inheritance (`side: inheritance`, `control: absorbed`) | The absorbed working light carries the depot rhythm, three short and one long, on every bot together |
| 16 | | Supervisor: "Unit, respond. Unit." |
| 24 | Latch, who does not turn, looks at the nearest of the party | |
| 60 | The square wakes, aware, as one; the supervisor runs to an exit and leaves; every machine placed later is absorbed from the start | The score cue `cue-l18` plays, then the bed returns; Latch: "They're all gone at once." "I'm here. I'm still here." |

**Built square (wave 20).** The square is dressed as Low Water's people
rebuilding across town on a clear morning (`client/scripts/m18_square.gd`, the
`morning` mood of the Low Water dressing, the `all systems normal` sky): glazed
and plastered fronts open for business, four stalls under striped awnings
with goods and a string of bulbs, the tram stalled on its rails (the prepared
tram model on its own solid) with its overhead wire, the clinic's lit cross on
the route, the overlook's tower with its lamp and mast above the service
stairs, a far district past it, the stallholders, a shopper and Tern at the
tram, and the rubble work's machinery noise. Every new body is a server solid
(`stalled_tram`, `stall_0` to `stall_3`, `awning_0` to `awning_3`,
`overlook_tower`); the dressing adds no collision. On the turn's clock: at
tick 0 the work noise stops dead with one spin-down, and the stall bulbs and
the clinic's cross go out together while the people stand still; at tick 10 the tram's lamps, the tower's lamp and the far
district's windows come on in the Inheritance's working light and carry the
depot rhythm with the machines; after tick 60 the tram and tower hold it, the
far district keeps repeating it, and the square's people leave by the corners.
A late join sees only that after. Tests: `test_m18_mission_state.gd`
(`_check_square`), `test_campaign_props.gd`; frame strip from
`client/qa/m18_live_review.gd`.

The turn interrupts the arrival conversation. The supervisor speaks at tick 16. At tick 60 the world and score resume on schedule, but Latch waits for the supervisor’s recording and caption to finish.

A retry starts the morning over under the Union. A late join or a resume past
the turn restages none of it. Every hostile after the turn is a machine; the
level's rosters carry no Union people past the square. The scale montage is the
`l18_l19` page (the Moon's cargo lifts, a Martian habitat's lights, the district
grid still reading ALL SYSTEMS NORMAL), and the overlook console reads the same.
Seeded tests: `server/src/mission/m18/tests.rs`; presentation:
`client/scripts/m18_transit.gd` and `test_m18_mission_state.gd`.

## Confirmed premise and cast

Coordinated infrastructure takeover and emerging restoration machines turn local
incidents into a planetary operation. Recognition of the Inheritance was gradual;
warning of this action is almost absent. Voss's planned reckoning is interrupted
by the catastrophe, not resolved in a radio epilogue.

The player and Latch begin amid ordinary recovery. Mara is arranging practical
aid, Tern is managing transport, and Renn is contributing custody evidence.
Edda/Splice may be present according to rescue state. All bots still under Union
control switch together into the Inheritance's collective. Free agents remain
themselves. Latch visibly continues to help and disagree during the transition.
Nobody can establish whether the absorbed individuals still exist.

## Local-to-global sequence

1. Complete a short ordinary delivery/reunion in a populated square while
   unresolved fighting with Union holdouts continues nearby. The player can
   engage those forces before the takeover interrupts the conflict. Show
   recovery and the people it benefits; no countdown, ominous briefing or
   evacuation order predicts the rupture. M17's leadership victory remains real.
2. Union bots interrupt their routine together. A human supervisor's command gets
   no response; the same recognizable bodies move with one purpose. Free agents
   nearby do not join them. A stalled tram makes this immediately local.
3. Coordinated infrastructure failures and a restoration unit working through
   occupied space compound the danger. The player can act and save people
   immediately; do not hold the camera while everyone dies.
4. Escape to an overlook, seeing a second district affected by the same pattern.
5. A brief scene connects separated consequences and establishes global scale.
   It does not explain the intelligence's whole plan or introduce an alien cause.
6. Return control in an evacuation concourse with an achievable local rescue.

These are the opening beats of M18, not the entire three-level wipe.
Continue through changed streets and flood-control works toward a refuge while
free-agent friends try to obtain an exception from the Inheritance. They remain
independent and act without a companion-command interface. Their success does
not undo the wipe or establish that all survivors were selected for virtue.

At the transition, the earlier diagnostic rhythm becomes recognizable in nearby
machines acting together. Show the correspondence through physical timing and
brief display traces, not an explanatory speech or a warning before the rupture.
Players who missed it still understand the immediate danger. This is the payoff
to the [signal motif](../lore/the-inheritance.md#signal-beneath-the-noise), not proof
of the absorbed bots' inner fate or of an extraterrestrial sender.

## Geometry and changing state

| Zone | Before rupture | After rupture |
|---|---|---|
| Recovery square | Market, repair and aid route | Restoration machines tear up the square but leave readable escapes |
| Clinic approach | Short everyday destination | Blocked direct route, usable service flank |
| Maintenance passage | Mundane alternate circulation | First sheltered regroup |
| Upper overlook | Familiar infrastructure landmark | Player sees coordinated failures beyond the immediate fight |
| Evacuation concourse | Transit hall with two levels and side rooms | Final local operation to get civilians through a safe crossing |

Destruction is authored state, not random particles hiding unchanged collision.
No visual collapse seals every route or kills a player without actionable warning.
Map identity persists as it changes. No ordinary building becomes a forest here.

## Survival progression

The clock begins at the actual rupture. The first proposed 33-minute structure
below is a pacing hypothesis, not evidence of fun or final balance. Keep changes
in location, enemy problems, resources and urgency throughout it. Do not stretch
an eight-minute map into thirty-three minutes of waves or locked-room waiting.

| Active minutes | Place and changing problem | Player activity |
|---|---|---|
| 0-4 | Recovery square and the clinic route collapse | Escape familiar bots, recover supplies, help reachable people |
| 4-10 | Service passages and overlook reveal the scale | Fight up through service stairs, learn a restoration unit's tell |
| 10-17 | Evacuation concourse and adjoining buildings | Secure a crossing, alternate fighting and short sheltered regrouping |
| 17-25 | Changed Low Water streets and waterworks | Fight through interiors and flanks toward the refuge; an optional jetpack opens roof and waterworks lines over work strips; rescue opportunities have readable consequences |
| 25-33 | Freight pier and refuge approach | Survive converging pressure while independent friends complete their intervention |

The reprieve halts the immediate attack at the end of the survival interval.
It is not a last-second extra boss, hidden kill quota or surprise lethal cutscene.
Local machinery remains destructible throughout; there is no single AGI core to
shoot. A quiet repair room, movement choice or short rescue can vary the tempo
without stopping the active survival clock. Reader-paced presentation and a real
solo pause stop simulation and timing together. A menu on a live multiplayer
host cannot grant an individual pause.

Pressure should be severe but readable and achievable on the selected difficulty.
Assisted keeps an achievable survival path and unlocks the same epilogue; Severe
can offer its own declared challenge. Prove valid low-resource entry, recovery
supplies and alternative routes. No hidden adaptive targeting, untelegraphed
instant deaths or dependence on a secret weapon. Test shelter exploits through
actual play and encounter geometry, without inventing arbitrary anti-idle damage.

## Combat and resources

First show absorbed Union bots using familiar attacks with changed targeting and
coordination. Do not silently grant new powers or attack a player while a scene
holds them. Then teach Collector and Paver separately. Their tells remain readable amid emergency
effects; visual markings show where a work strip will become dangerous. A Surveyor
appears only after those roles are understood. Local machines can be destroyed
with ordinary weapons; defeating one helps people without stopping the planet.

Brief cooperation with former Union personnel can occur in the concourse. It
does not absolve their past or require trusting every uniform. Enemy allegiance
and current behavior remain legible through state, action and presentation.

Supplies come from existing aid stores, abandoned equipment and secured rooms.
No large detour secret during the first rupture. Optional alcoves offer supplies
and short rescues only where the player has time to understand the opportunity.

Mastery hooks, planned, not built: the survival clock is fixed, so the result
shows rescues made and damage taken rather than a par time, with bests kept in
the service record.

## Narrative and authoritative state

`recovery_task` -> `local_rupture` -> `first_escape` -> `scale_revealed` ->
`concourse_rescue` -> `refuge_approach` -> `reprieve_granted` -> `survived`.
Death offers `continue` while allowance remains, otherwise `failed` with credits.
These are proposed state names, not shipped protocol fields. Scene completion is presentation state;
authoritative survivors and routes are not determined by whether someone watched.

The server applies the collective takeover once and persists it across saves,
retries and late joins. Current Union control determines eligibility, not a bot
skin, body selection or player input method. Freed agents remain independent.
No internal diagnostic or objective text establishes what happened to the minds.

A rare personal message recognizes exactly whom the player is saving and states
a local closure with chilling precision. It implies comprehension without care.
No speech announces that humanity is a virus or proves the catastrophe justified.
Voss's custody tracking becomes uncertain amid disrupted institutions; do not
silently claim her trial, execution or escape has occurred.

A continue restarts the mission with entry equipment, prior mission outcomes,
local world state and survival timer restored. Keep the ordinary task brief and
allow already-seen framing to be skipped. No prolonged montage must replay after
every death. With no allowance left, the death leads to the wipe-failure ending
and credits. It does not unlock the [playable epilogue](epilogue-still-here.md).
Only the authoritative survival/reprieve result does so. Friends' intervention
is authored story, not a paid model call or a semantic persuasion score at runtime.
Caption essential sound cues and text all messages.

## Allies and acceptance

Rupture cannot begin while the player is loading into a lethal position.
Keep authority over phase transitions, autonomous allies and sealed set pieces.
Test every phase with skip, muted audio, solo human/agent control, ally loss and
mission retry. No teammate revival. Inspect destruction
and tell visibility in motion; players should experience surprise and then infer
the expanding scale without needing to hear the radio.

Prove the entire survival interval, every phase, pauses/skips, death near the
threshold, spent continues, exhaustion and idempotent epilogue unlock. A short
accelerated harness can verify timing, but cannot establish that thirty-three
minutes is enjoyable. Record real-duration human play, multiple valid loadouts,
all difficulty tiers and agent runs before settling the final duration.

## Level 18 design (twenty-level expansion)

**Status:** planned, accepted 2026-09-25. In the
[twenty-level expansion](../plans/campaign-expansion.md) this mission's 33
survival minutes become three levels with their own clocks: level 18 (0 to 10,
this section), [level 19](l19-planned-works.md) (10 to 21) and
[level 20](l20-local-exception.md) (21 to 33). A continue restarts the current
wipe level with its own clock, not the whole finale. [Story arc](story-arc.md).

| Episode | Place | New | First run | Clock | Doors |
|---|---|---|---|---|---|
| V Inheritance | Recovery square, clinic route, service passages, overlook | Collector | 12 min | 10:00 | 1 |

**Premise.** Six weeks after the Office fell. Voss is in custody awaiting a
trial everyone has an opinion about. Low Water's people are rebuilding in a
square across town, and Splice's tram part needs delivering. That is the whole
problem today. Union bots that were never freed still work the rubble under a
human supervisor from the old administration, because nobody has had time to
remove their control architecture. Then every one of them stops at once.

**Hook.** The enemies you spent seventeen levels learning turn their heads at
the same moment, and your friend does not. This level opens the wipe finale:
proposed direction, the three wipe levels together should be the most intense,
disturbing and desperate stretch of the campaign, carried entirely by pressure,
pacing and what the player sees, never by a line of dialogue announcing the
stakes ([show, don't tell](story-arc.md#show-dont-tell)).

**Teaches.** The Collector, the first Inheritance machine: a narrow body of
continuous matte off-white with no serials, no seams and no seal. It appears
alone on the clinic route. It does not hunt you. It routes toward local
obstructions, a barricade, a cart, the doorway you are standing in, and closes
on them deliberately. Its commit is visible and it opens an exposed phase as
it works; step sideways out of its path and hit it then.

**Shape.**
1. **Arrival.** The recovery square, bright morning. A crate on your shoulder,
   market stalls rebuilt from the old ones, a tram stalled for repairs, the
   supervisor calling the bots through their rubble work. Latch makes a joke
   about the tram part being cursed. No threat on the page, no music cue.
2. **Rupture.** Every Union bot in the square stops mid-task. Every head turns
   at once. Then they start again, together, with one purpose. The supervisor:
   "Unit, respond. Unit." Latch is still Latch. The clock starts here, not
   before.
3. **First fight.** Escaping the square: familiar Sweepers, a Heavy Sweeper,
   Notaries, all with the tells you know, now moving as one. They flank
   together. Human Union personnel run with everyone else.
4. **Escalation.** The clinic route: the Collector lesson, then the direct
   route blocked by two more Collectors working a barricade into the street.
   Take the service flank.
5. **Set piece.** The clinic queue: people waiting for a clinic that is no
   longer safe. Clear the passage entrance and they go on their own.
6. **Breath.** The service passage door, the level's one door, switch beside
   it. Inside, a sheltered regroup with aid stores. The clock keeps running,
   because the danger does.
7. **Climax.** Up the service stairs to the overlook: absorbed Sweepers on the
   stair, a Collector at the top working the railing.
8. **Exit.** The overlook. A second district, far away, moving in the same
   rhythm. The skippable scale montage, under thirty seconds: other cities,
   the Moon, a Martian habitat's lights changing. Then the concourse.

**Landmarks and sightlines.** The stalled tram in the square. The clinic's sign
on the route. The overlook's tower above the service stairs, visible from the
square before the rupture as an ordinary piece of skyline.

**Doors.** One: the service passage door, opened from beside it.

**Secrets.** No large detours during the rupture.
- Aid stores behind the delivery van in the square, the six chalked on its
  tailgate: armor and a medkit.
- The stalled tram's rear platform, the six under the step: Shells.
- The overlook's pump house, the six on its meter: Cells.

**Brief.** Assisted: get the clinic queue into the passage. Standard adds:
reach the overlook with full armor. Severe adds: disable the Collector during
its exposed phase.

**Par.** None. The clock is fixed; the result shows people helped and damage
taken.

**Story in play.** Page in: "Six weeks later. Voss is in custody, awaiting a
trial everyone has an opinion about. The Union's last people still hold a few
streets, and the bots nobody has had time to free still clear rubble for their
old supervisors." Then: "The recovery square, across town. Low Water's stalls,
rebuilt from the old ones. Splice's tagged tram part is waiting to be delivered to the recovery square.
That is today's whole problem." The `l17_l18` page before it gives the Office's
fall its breath: Voss's one quiet line at the rostrum and Latch taking the keys. The rhythm from the depot and the ship plays through every
absorbed bot at the rupture, a sound and a visible pulse in their optics, so
players who noticed it before understand, and players who did not still run.
Latch, watching the square: "They're all gone at once." Then: "I'm here. I'm
still here."

**Humor.** Only before the rupture: the part is a tram motor Splice has
rebuilt four times, and the delivery note reads *Handle as cursed.* After the
rupture, nothing. The silence is the point.

**The moment.** Every Union bot in the square turning its head at the same
instant, and Latch turning theirs to look at you.
