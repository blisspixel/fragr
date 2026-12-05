# Level 19: Planned Works

**Appearance anchor for level 19:** Changed Low Water: matched landmarks from levels 4-5, interrupted light and altered use reveal loss without instant regrowth.
Shared [world direction](../design/earth.md) and
[character, voice and scene continuity](../design/characters.md) govern assets
and staging. This anchor is a production target, not finished-appearance evidence.

**Status:** connected, built 2026-10-23 (issue #429). Map 1019,
`server/maps/m19-planned-works.json`, gameplay capability 55. Promoted from a
completed level 18 save without a refill; completion leaves pending level 20.
The free local agent completes it on all three difficulties: the seeded
`free_local_controller_completes_planned_works_on_every_tier` route, and live
`localexception-brain --provider local` runs on the standalone map's discovery kit
(seeds 1 and 2 on each tier, 2026-10-23: all six departed; Severe seed 1 after
one retry). The worn and racked jetpack is the generated candidate prepared by
`tools/prepare_jetpack_source.gd` (`JetpackRig.MODEL_PATH`, receipt beside
the model). The scene figures are placeholder forms. The Paver is a prepared
generated model drawn upright at the authored proportions of its ordinary
1.8 m fighter volume (wave 11, 2026-10-27; `PaverRig.MODEL_PATH`, receipt
`client/assets/models/paver.glb.json`, brief
[`c-paver.md`](../plans/meshy-assets/c-paver.md)): its projector head and both
shoulder plates move on local pivots for the preparation tell. Nick's model
pick is pending; the low sledge candidates stay retained. The night dressing
(`low_water_dressing.gd`: homes, lit and interrupted windows, survey marks, tanks, tram, rails, lamps, trench,
concourse and workshop) only follows exact authored solids;
`client/qa/m19_static_review.gd` and `m19_live_review.gd` photograph it.
Every hostile here is the Inheritance on the wire and on screen: Sweepers,
Heavy Sweepers and Notaries are `absorbed` (their Union chassis and paint kept,
red optics dead and lit in muted cyan, gait and working light on one shared
beat), and Pavers are `restoration` machines with muted cyan indicators. The
Collectors this brief places at the turnstiles and Splice's workshop door are
omitted until the role exists; no stronger renamed Sweeper stands in for them
([wipe design](../design/wipe-finale-and-mode.md)). The concourse crowd and the
pier are households, pairs and free agents in their own colours, and the Clerk
at the stretcher keeps his red armband and seal.
Those earlier route clears and rendered reviews are authoring evidence, not
fresh-player acceptance. Design accepted 2026-09-25.
The bounded #485 teaching survey now covers the stores, powered gallery ascent,
concourse crossing and first tram-street Paver with earned finite ammunition and
declared perception limits. Its [guide](../../tools/playtest/README.md) separates
standalone discovery trials, remembered-position search and inspected recorded
windows from full inherited runs and human route discovery. A completed arrival
while airborne does not qualify the landing. Paver preparation, working damage,
interruption and clean avoidance remain distinct outcomes; no successful trial
is substituted for the retained deaths, retries or stalls.
The market survey (#487) attributes its failures per action. The unresolved
overlapping-strip death involved a controller defect sufficient to hold the
body inside the first strip: beside a stall corner the shared escape reversed
its chosen edge every tick. The single-strip replay does not exclude a
contribution from the second strip. Keeping one exit per stay removes that
reversal without changing content. In the matched cohort, market deaths are
mostly shots at a fighter with no ranged rounds left; the remaining strip
hits are strips that were not in the delayed observation at that step. Eight
earned market clears also reach the water tanks with no further loss; that
`m19-tanks` endpoint is standalone evaluation, not an inherited clear or
fresh-player acceptance. The `m19-roof` endpoint continues that prefix and
stops at `roof_loop`. Two authored hops cross the gap and the workshop.
Seed 44 hesitant Assisted clears the roof watch when its evaluator can
revisit recently seen enemy positions. It reaches the workshop arrival with
all three continues. The `m19-trench` survey carries that same fighter to
the trench mouth in another 7.2 seconds. It opens the gate with 100 HP,
13 armor and 32 Flechette rounds. The reference Assisted fighter on that
seed takes 15.35 seconds from roof to gate and spends 38 of its 46 bullets.
The matched `m19-departure` trials follow those fighters further. Reference
boards at tick 3791, uses the hatch at 3808 and departs at 3809 with all
three continues. Withholding Use leaves the fighter aboard. Hesitant dies
four times under Heavy fire and working strips, returning to the roof
checkpoint between attempts. In a separate seed 49 deliberate Assisted trial,
the fighter departs on its fourth attempt at 391.6 seconds on the development
machine. Running the same binary with Ubuntu 24.04's math library reaches the
400-second limit on that attempt. The checkpoint regression isolates the
gallery flight, real restores and hatch interaction from the intervening fight.

Start a fresh-player observation at the concourse crossing. In the v0.99.32
Standard survey, nine of 18 first attempts ended there with ammunition
remaining and one timed out. [Six-seed results and observation prompts](https://github.com/blisspixel/fragr/issues/472#issuecomment-7415234453).

Across the earlier 27
matched trials, all 13 that ended in the market had no usable ranged rounds
at death. Eight had entered it dry. Twelve of 20 successful market attempts
also entered dry. On Standard, observe the approach from the optional
Repeater pocket through the second row of stalls. Ask what caught the
player's attention and what made them move. Keep the ammunition and damage
values until a playthrough shows which choice the player could see.
The middle third of
[the wipe (levels 18 to 20)](l18-all-systems-normal.md) in the
[twenty-level expansion](../plans/campaign-expansion.md): survival minutes 10
to 21, the concourse and changed Low Water, the dark night.
[Story arc](story-arc.md).

| Episode | Place | New | First run | Clock | Doors |
|---|---|---|---|---|---|
| V Inheritance | Evacuation concourse, then changed Low Water | Jetpack; Paver | 12 min | 11:00 | 0 |

**Premise.** The only crossing to the waterfront refuge runs through the
evacuation concourse and then through Low Water. Home, again. The roofs you
escaped across in level 5 are marked out in white work strips; the machines
are going to take the district apart and give the ground back to the river.
Former Union personnel help carry people for a few minutes and are not
absolved for it. And on the water tank where you and Latch used to argue about
tram motors, Latch decides to leave.

**Hook.** Fly over the roofs of your own home with a jetpack while the
machines draw demolition lines on the streets below. The dark night of the
wipe: proposed direction, keep this level's despair earned by the place and
the departure, never stated in a line ([show, don't tell](story-arc.md#show-dont-tell)).

**Teaches.** The jetpack, then the Paver. The jetpack is coalition gear in the
concourse stores. The first use is the concourse's broken stair to the
mezzanine: hold Jump in the air, feel the thrust, land on the gallery. Three
seconds of fuel, a visible flame, a gauge. The Paver comes alone on Low
Water's tram street: a broad matte body that projects a bounded white strip
onto the ground, prepares for a readable span, then works everything inside
the strip. Step outside it, or hit the Paver during preparation and the strip
goes out.

**Shape.**
1. **Arrival.** The evacuation concourse, two levels, full of people moving.
   A Clerk in a black coat helping carry a stretcher asks, from habit, to see a
   form. Latch: "Nobody's filing anymore."
2. **First fight.** The concourse crossing: absorbed Sweepers and Notaries at
   the far end, a Collector working the turnstiles. The jetpack lesson on the
   broken stair.
3. **Escalation.** Low Water's edge: the Paver lesson on the tram street, then
   the market from level 4 with two Pavers striping it, an absorbed Heavy
   Sweeper and an absorbed Sweeper walking the lines.
4. **Breath.** The court's shared meal table from level 4, still set, under a
   white strip. Then the water tanks. Latch sits on the tank and says the only
   despairing line they have in the game: "Every one I didn't reach." Tern, on
   the channel: the free agents are going to talk to it. Latch stands up: "I'm
   going. Hold them for me. Then we're even." There is no button to stop
   them. They go.
5. **Set piece.** The roof loop from level 5 run in reverse with the jetpack,
   over the strips, absorbed Notaries at roof height, a Paver on the workshop
   roof. The ground route through the streets always works too.
6. **Turn.** From the roofs you see the waterworks and the pier beyond: level
   5's freight platform, now the refuge crossing, lit.
7. **Climax.** The tram trench, marked end to end, a Paver at each end and a
   Collector working Splice's workshop door. Get through before the strips
   close.
8. **Exit.** The trench mouth to the waterworks, into level 20.

**Landmarks and sightlines.** The same water tanks from level 5, now
surrounded by white strips. Edda's clinic sign, dark. The pier's lights, which
are where you are going.

**Doors.** None.

**Secrets.**
- Splice's workshop stash, found only if you remember where the six was on the
  tram service bay in level 5: Rockets and armor.
- The Floating 67 mark of Episode V: the tram paint vote poster in the market,
  *Green: 67*, with the mark tucked behind it.
- The market board, the six on its frame: medkits.

**Brief.** Assisted: get the concourse crossing clear. Standard adds: disable a
Paver during its preparation. Severe adds: take no work-strip damage.

**Par.** None. The clock is fixed; the result shows people helped and damage
taken.

**Story in play.** Page in, two lines, the clock paused while it shows: "The
evacuation concourse, minutes later. The only way to the pier runs through Low
Water." The rest of the story is in the place: the meal table, the dark clinic
sign, the tanks. Latch's departure is not a cutscene; it happens beside you on
the tank, in control, in three lines, and then Latch drops off the tank and runs
for the waterworks alone.

**Humor.** Almost none. The Clerk asking for a form is the only joke, and it is
not really one.

**The moment.** Latch on the water tank, choosing to go, and the white work
strips across every street you grew up on.

## Absorbed Heavy readability (wave 16)

`client/qa/m19_live_review.gd` now also photographs every absorbed Heavy
Sweeper the agent comes within 30 metres of, at rest and past 80 percent of its
windup, from 7 metres on the agent's side, with a pixel-scale crop. Two free
local agent runs (seed 1, Standard) departed through the waterworks; the crossing,
market and trench Heavies were captured.

All three read as captured Union hardware: the wave 15 `body_value` keeps the
chassis issued black under the warm market pools and the cold trench light, the
plates stay one step lighter, and nothing washes toward tan or toward the
off-white of the Pavers working beside them. At rest the working glow is the
art bible's muted cyan (about `#4A878D` on screen). At the top of a windup the
swell multiplied that swatch by 2.6 and the light read pale mint (about
`#BFF3E8`), close to white. `union_sprite.gdshader` now holds the swatch at its
resting energy and adds a deeper, almost red-free cyan above it, as the Union
optic does with red; the same moment reads `#62C6CD`, brighter than rest and
still cyan. Resting light, timing and the shared beat are unchanged. The
review's fixed offset can place the camera inside a trench wall; those frames
are discarded, not evidence.
