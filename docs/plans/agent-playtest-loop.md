# Plan: agent playtest loop

**Status:** multiplayer loop shipped; guided campaign evaluation extends it in #479.
**Owner:** `tools/playtest`, with the current sequence in `docs/ROADMAP.md`.
**Spend:** $0 for the scripted levels. An LLM-driven observer is optional and off by default.

## Goal

Local agents play the game and file structured feedback so most iteration does not need human testers. A `playtest` harness boots the server, connects N scripted agents through the adapter, runs a fixed number of rounds, and writes a report. The same harness runs in CI on a small configuration so regressions in feel show up as a diff, and locally at larger sizes to feed the scale ladder.

## Non-goals

- Treating synthetic metrics as human judgement about fun. Agents own repeatable
  evaluation, visual inspection and fixes without waiting for human testers;
  physical-device measurements and actual human feedback remain distinct evidence.
- Any model on the combat tick. The optional observer reads the event stream after the fact.

## Shape

- Crate: `tools/playtest` (`localexception-playtest`), Rust, workspace member, takes wire types straight from `localexception-server` and boots the server in-process through `run_server`.
- Command today: `localexception-playtest --agents 4 --rounds 1 --map 1 --frag-limit 3 --time-limit-seconds 45 --assert --report .agents/playtest/ci.json`. `--tiers reflex,planner` is implemented; the brain is a separate client.
- Agent policies (all the same agent on the wire): `reflex` (chase nearest, fire when facing; shipped), `planner` (observe every few ticks, pick a pickup or a target, path by waypoints), and `brain` (the decision-brain client under a cap, from `plans/decision-brain.md`).

## Guided campaign evaluation

`--campaign-survey` adds Recall Notice and bounded M19 teaching/market matrices using the real session,
shared navigation and inventory controller. Three declared perception/action
profiles play all three difficulties with finite supplies and actual continues.
The [harness README](../../tools/playtest/README.md) owns commands, assumptions
and report fields. Keep failed trials and evaluator regressions. Inspect the
reported scene before attributing a failure to game balance; known routes and
synthetic aim do not establish fresh-player acceptance. Extend this one seam
after its limits are understood, rather than adding another campaign controller.

`--survey-mission m02-carry` keeps the Recall Notice trial unchanged, writes
it through the server's durable run file and enters M02 only by resuming the
saved departure. A bounded 60-second M02 window uses the same policy and the
same public-objective guidance; every death is reopened from disk, a dropped
request must leave it unchanged, and stale and duplicate Continue requests must
be refused before exactly one is spent. This is earned carry and retry
evidence for one window, not an M02 clear or acceptance of carried difficulty.
Finding: the local child's fixed process seed makes a deterministic agent
replay the same death on every reopened Continue; the harness declares a
per-attempt seed to vary attempts, which does not change the game.

`--survey-mission m19-teaching` ends at the first tram-street Paver, before
the market. Its standalone earned kit, disclosed hop hints, sampled floor-strip
vision and bounded last-seen search are separate from inherited campaign proof.
Actual supported powered ascent, public objective progress and rendered
reconstructions remain separate evidence; a controller repair requires repeating
the declared baseline before judging content.

`--survey-mission m19-market` continues the same earned prefix through the
market objective, stopping before the tanks. Preserve complete ammunition and
magazine receipts at its boundaries and failed attempts before the market.
Objective-stage windows keep the street lesson separate from market work and
simultaneous strips. The shared inventory controller already seeks compatible
visible supply when out of usable ranged ammunition; diagnose actual supply
use before changing authored quantities. Per-action stage facts attribute
strip contacts, work-pulse loss, shot loss and the fatal step, so read them
before an attempt-wide flag. In the wave 11 matched cohort, 25 of 27 market
deaths were shots, 26 died with no ranged rounds left and the strip hits
that remained were strips absent from the delayed observation; the visible-supply
detour never took the gallery Scatter and took the pocket Repeater in 3 of
35 entries. Treat that as an evaluator supply and perception limit to
measure, not a reason to add ammunition.

`--survey-mission m19-tanks` carries the same run on to the next authored
objective, `water_tanks`, as a separate standalone endpoint. Keep its market
boundary byte-identical to the market survey and report deaths, exhaustion
and timeouts on the continuation separately.

`--survey-mission m19-roof` carries that tanks run on to `roof_loop` and
stops before `tram_trench`. Keep the tanks receipt byte-identical to the
tanks survey. The ground arrival is the endpoint. The authored hops are a
separate flight the carried-kit route uses. Seed 44 hesitant Assisted
reaches the tanks and follows recently observed enemy positions during the
roof watch. It clears the segment with all three continues. The idle control
still times out after earning the same tanks receipt.

`--survey-mission m19-trench` preserves the complete roof receipt and
records decisions in the tram trench until arrival opens the waterworks
gate. On seed 44 Assisted the reference fighter arrives at 187.2 seconds
and the hesitant fighter at 245.8 seconds. Both retain all three continues.
`--survey-mission m19-departure` continues from there. It records the boarded
party, the eligible Use input and the following server tick's departed phase.
All 98 earlier attempt prefixes match the trench survey. One of 27 trials
departed, 24 exhausted their continues and two timed out. A separate seed 49
run produced different fight outcomes across Linux math libraries. The
checkpoint regression checks that the earned gallery flight is carried
through every restore before the server accepts the hatch interaction.
The [level brief](../campaign/l19-planned-works.md) records the seed 49
results and the outstanding market playtest.

The historical measurements below describe their dated builds, not today's game.

## First combat numbers (2026-09-19)

Six reflex agents, one round, 76.5 seconds, Arena Duel. The combat report earns its place immediately, because three of these were invisible before it:

| Measure | Value |
|---|---|
| Shots, hits | 605, 203 |
| Accuracy | 33.6 percent (interval 29.9 to 37.4) |
| Shots per kill | 11.6 |
| Time to kill | p50 1.50 s, p90 6.00 s, max 15.15 s, n=52 |
| Kill distance | p50 3.0 units; buckets of five units: 30, 9, 11, 2, then nothing |

Three findings:

1. **Time to kill is far outside the target.** `plans/gunfeel.md` asks for 0.6 to 1.2 seconds bare; the median is 1.5 and the ninetieth percentile is six. That is the Quake-slow pacing the research flagged, now measured rather than argued.
2. **Everything happens at knife range.** Three quarters of kills land inside ten units, in an arena fifty across, with a weapon that reaches forty two. Either the reflex policy has no reason to hold range or the map funnels fighters together. The planner tier and the look pass both have a stake in this.
3. **The weapon triangle was untested, because only one weapon was used.** The reflex agents never swapped, so scatter and rail produced no data at all. Fixed the same day: the reflex policy now holds the shotgun inside ten units, the railgun beyond thirty, and the needle gun between. The follow-up runs are in `plans/gunfeel.md`, and they found that the rail is still never fired in any seed, because chasing agents close the distance before a fight starts.

- Report fields shipped: time to first frag, frags per minute per agent, deaths, longest gap without a frag, Host beats, spawn deaths within two seconds, stuck detection (no movement and no fire during an Active round), weapon usage, bytes per snapshot, and the combat block: time to kill as a distribution, shots and hits with a Wilson interval on accuracy, shots per kill, per-weapon accuracy, damage, kills, hit distance and kill distance, and a kill-distance histogram. Planned: pickup contention, idle ticks per agent, route metrics, tick time percentiles from the status line.
- Frustration signals become assertions with thresholds in CI: no agent stuck for more than five seconds, no spawn death rate above ten percent, at least one frag per minute at four agents. Sticky flechette/rail/scatter table TTK (0.5 to 1.2 s clean-hit) is asserted on the same `--assert` path; see [`ttk-feel-harness-proof.md`](./ttk-feel-harness-proof.md).
- Output lands under gitignored `.agents/playtest/`; the summary table for a change under test goes into that change's plan doc, except brain results, which stay in `.agents/` per TypeSafe's terms.

## The planner tier, measured (2026-09-19)

Six agents, one round, two seeds, with the weapon table from `plans/gunfeel.md`. Kill distance is the count of kills in each five unit bucket from zero.

| Tier | Accuracy | Shots per kill | Time to kill p50 / p90 | Rail shots | Kill distance buckets |
|---|---|---|---|---|---|
| reflex, seed 1 | 16.5% | 22.0 | 1.30 / 5.45 s | 17 | 16, 11, 8, 3, 0 |
| reflex, seed 42 | 15.3% | 22.6 | 0.90 / 7.60 s | 19 | 19, 7, 16, 3, 0 |
| planner, seed 1 | 16.8% | 23.1 | 2.05 / 6.25 s | 99 | 0, 5, 36, 5, 3 |
| planner, seed 42 | 14.9% | 24.7 | 1.60 / 7.65 s | 74 | 1, 3, 43, 6, 1 |
| mixed, seed 1 | 19.2% | 19.2 | 2.20 / 6.65 s | 44 | 4, 24, 15, 5, 0 |
| mixed, seed 42 | 15.3% | 25.7 | 1.20 / 6.40 s | 37 | 2, 15, 24, 2, 0 |

What it says:

- **The knife-range problem is gone.** A reflex roster puts fifteen to nineteen kills in the closest bucket; a planner roster puts nought or one there and clusters at ten to fifteen units. Holding the range a weapon wants is the whole difference.
- **The rail finally matters.** Four to five times the shots and up to seven kills in a run, against one or none for reflex agents.
- **Accuracy and shots per kill are unchanged**, which is the result that makes the first two trustworthy: the planner is not winning by shooting more or better, it is fighting somewhere else.
- **Fighting at range takes longer**, median time to kill rising from about one second to about two. That is not obviously wrong. A rail duel across a room should take longer than a shotgun in a doorway; the question the gunfeel plan now has to answer is whether the long tail is pacing or frustration.
- **A mixed roster produces the most varied distances** and the best accuracy and shots per kill of the three. It is the better default for measuring anything, because it exercises the whole triangle rather than one corner of it.

## Agents can see the walls (2026-09-19)

The harness agents used to fire whenever an enemy was in range, because nothing on the wire told them where cover was. The server now sends `MapInfo` on join, the agents test the line before firing, and measured accuracy went from fifteen percent to sixty, with shots per kill falling from about twenty three to about five and a half. Time to kill did not move, which is the control. The table is in `plans/gunfeel.md`.

Two consequences for this harness. First, every accuracy figure recorded before this change was measuring the agents' blindness rather than the guns, and is marked as such where it appears. Second, the same information is available to any MCP agent through `observe`, so an outside agent is not at a disadvantage the reference agents do not share.

## Standing still, and what the number was really counting (2026-09-19)

The stuck threshold fired in CI and not on a developer machine, which usually means a flaky test and this time meant two real faults behind one ambiguous number.

The first was the number itself. The protocol has no corpse: a fighter waiting to respawn is simply absent from the snapshot. The observer kept the last position it saw across that gap, so a short stall before a death and the stall after the respawn were spliced into one long one, and a three second respawn could be billed to the agent. Stall time and time off the field are now separate figures. The report carries both, with the tick and the spot the longest stall began on, so a failure names a place on the map instead of only a duration. Time off the field has its own threshold at six seconds, double the respawn delay, which catches a fighter the server forgot: a failure the old number was accidentally hiding inside the stall count.

The second was the agents. Both policies stood perfectly still when nobody was in sight, which happens whenever every other fighter is briefly dead. A fighter alone now patrols, sweeping a slow circle offset per fighter so two of them do not walk the same ground in step. The longest stall in the smoke configuration fell from 2.5 s to 0.4 s, twelve times under the threshold rather than twice.

Keeping the threshold and fixing the behaviour was the right way round. Measured over three seeds of the six agent mixed roster afterwards: accuracy 62 to 64 percent, 5.7 to 5.9 shots per kill, longest time off the field exactly 3.0 seconds on every seed, which is the respawn delay reading true.

## Rungs

1. Harness boots a server on a free loopback port, connects N reflex agents, runs R rounds, writes the JSON report. CI runs it with four agents and one round.
2. **Shipped.** Planner tier: hold the range the held weapon wants in three zones (close in, strafe, back off), break off for health below 45, and collect a weapon not in hand when nobody is pressing. `--tiers reflex,planner` deals policies round robin and names agents after theirs. Waypoints from map data and the contention and route metrics remain.
3. Server exposes tick time percentiles and bytes per tick on a status line, and `--bench N M` runs N scripted bots for M ticks and prints the same JSON. This rung is rung 1 of `plans/benchmark-and-stats.md`, which specifies the histograms, the phase split, the budget headroom, and the determinism check; the hardening plan later serves the same JSON over HTTP, and the buttery-controls plan reads its correction metrics from this line. The deeper match statistics build on the same report.
4. Optional observer: an off-tick process that reads the event stream and writes free-text notes, gated behind a flag and a key.

## Verification

- Unit tests for metric computation on canned event streams.
- The CI run must finish in under two minutes and pass its thresholds.
- A recorded local run at sixteen agents committed as a table in this plan.

## Success criteria

- [x] Rung 1 in CI (#95).
- [x] Planner tier (route metrics still to come).
- [x] Status line metrics from the server (`--bench`, `--status-every-s`, the same JSON in both).
- [ ] Thresholds catch a deliberately introduced stuck bot in a test.
