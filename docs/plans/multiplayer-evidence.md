# Multiplayer correctness and measurement

Acceptance details for [waves B through D](../ROADMAP.md#full-build-order).
Keep the authoritative 20 Hz simulation and the existing socket path as the
control. Carry build, host load, seed, roster, role, mode, map, tick rate and
sample counts with each comparison. Use the same seeds across alternatives
and independent seeds for confirmation. Keep raw identifiers local.
Run the local checks at zero cost. Changes affect presentation, internal commands
and diagnostic reports only. Preserve the gameplay protocol. Public hosting
and any paid infrastructure require separate authorization.

## All eight arenas

Run these from the repository root with a display and the pinned Godot binary.

```sh
bash tools/playtest_roster.sh
bash tools/qa_tour.sh --arenas .agents/qa/arenas-forward
LOCALEXCEPTION_QA_RENDERER=compatibility bash tools/qa_tour.sh --arenas .agents/qa/arenas-gl
```

The CI roster plays mixed-client rounds at different sizes. The two rendered
passes each start a fresh free-for-all on Central Parking, Compliance Yard,
Directive 17 Substation, Sector 9 Transit Hall, Reclamation Gulch, Tripoint
Works, Holdfast Atoll and Low Water. Inspect each map folder’s four stills
and manifest for sightlines, readable fighters, HUD and spawn framing. The
captures must show a running match, a living joined player and a return to
watching, followed by a wide view of the layout. Verify map ID and admission name against the frozen snapshot. A
shared camera or renderer change needs all eight. Keep the extended garage
tour for the full first session. Test CTF separately on maps 3 and 4 and
Sabotage on 4 and 8. The free-for-all pass does not exercise objectives.

### Low Water weapon tour

After changing a start, pickup, stair or bridge, check the approaches on foot.

```sh
cargo test --locked -p localexception-server --lib tour_pad_routes
LOCALEXCEPTION_QA_MAP=8 LOCALEXCEPTION_QA_BOTS=9 LOCALEXCEPTION_QA_SEED=42 \
  LOCALEXCEPTION_QA_FRAG_LIMIT=50 bash tools/qa_tour.sh .agents/qa/low-water
```

Inspect the Rail viewmodel and impact strip. The trench runs directly below
the pickup. Confirm the fighter is on the bridge deck and has the Rail.
After death or a round change, select a route from the new spawn. A failed
walk without an interruption must still fail the capture. Keep the routes in
`client/qa/tour.json` aligned with the server movement tests for both maps.

### Choosing a rotation for room size

A small free-for-all can feel deserted on the large maps. Start with Compact
for four to six fighters. Try Large around ten, counting bots. These are
starting points. The host can edit either selection. Check team play separately.

These timings predate the Tripoint Works and Reclamation Gulch layout changes.
Repeat the five and ten fighter runs before changing the rotation defaults.

Local rule-bot survey at a1728547, 20 Hz, 150 seconds per round, no clients.
Using the playtest bot survey's default configuration, vary only the map and
bot count of `lot_scenario()` and run seeds 42 to 45, then 142 to 145.
Each cell gives the median seconds from spawn to the first hit dealt or
received, followed by lives with a hit / starts. Lives without hits are
absent from the median. These are simulated timings, independent of rendering
and wall-clock load. They do not measure how people feel about the wait.

| Arena | 5 bots | 5 confirmation | 10 bots | 10 confirmation |
| --- | --- | --- | --- | --- |
| Central Parking | 5.15 (179/186) | 4.80 (185/192) | 3.05 (500/512) | 3.05 (487/498) |
| Compliance Yard | 6.40 (166/175) | 5.70 (164/171) | 5.20 (412/425) | 5.10 (409/422) |
| Directive 17 | 9.20 (158/165) | 8.15 (164/173) | 6.40 (369/388) | 6.80 (371/388) |
| Low Water | 6.20 (154/163) | 5.80 (160/163) | 4.85 (386/403) | 4.85 (392/408) |
| Sector 9 | 18.25 (88/97) | 16.25 (81/92) | 9.10 (208/228) | 11.70 (212/229) |
| Reclamation Gulch | 20.30 (82/93) | 20.05 (85/97) | 11.65 (212/232) | 12.15 (207/225) |
| Tripoint Works | 18.30 (80/86) | 19.35 (74/85) | 12.40 (216/234) | 11.90 (211/231) |
| Holdfast Atoll | 33.00 (48/61) | 26.20 (54/65) | 14.20 (184/200) | 13.40 (183/198) |

Crowding has a cost. Central Parking recorded 42/512 and 31/498 early
deaths at ten bots, compared with 3/186 and 5/192 at five. Check the
opening views and routes before adding more bots across the board.

## B. Watch, join and return

The first-person director tests the presented eye and facing against map
cover and the perimeter. On entry it can skip a view blocked within 2.5 m.
During ordinary follow it allows 1.25 s to turn the corner. It checks up to
four alternatives per sample for 8 m of clear sight. If nobody qualifies it
continues around the roster on the next sample. The three-second hold after
a switch yields to combat cues. Check a long obstruction, a quick turn, a
manual pick and a pinned fighter. A single still can catch a brief turn or
a priority hold. Count the time spent facing cover in motion.

1. **Show the approach on Central Parking (#528, #434).** The director in
   `client/scripts/spectator_cam.gd` already anticipates a returning power pad.
   `nearest_fighter` uses straight-line distance, so someone directly above
   the pad can win the cut through a concrete deck. Test that case in
   `test_spectator_booth.gd` alongside a clear ramp approach and an empty
   pad. Compare the current cut to following the nearest living contender
   with a clear view of the pad, staying on the current subject if none
   qualifies. Use only the spectator's existing facts and geometry.
   [Research into FPS camera timing](https://www.jstage.jst.go.jp/article/digrajprocsummer/2023/0/2023_142/_article/-char/en)
   motivates testing the build-up. In paired replays count all returns,
   pads visible before pickup, contests shown through resolution, cuts per
   minute and longest empty view. Inspect misses in motion. Keep the change
   only if more contests are legible on held-out runs without extra cuts.
   Preserve pins, manual rest, free view, death view and player control.
2. **Give the next life a purpose (#528, #548).** Replay the same garage
   round through watch, join during a cut, first contact, death, respawn,
   leave during play, rejoin and automatic next round. Run keyboard and pad,
   800p and desktop, both renderers, normal and reduced motion. Require
   visible action within five seconds of watching, boot to live fight under
   ten seconds and the existing death card within 300 ms of the received
   death. Check the next frame after joining for stale spectator information.
   A full server must leave the watcher in control. Leaving must preserve
   the round. Compare the existing recap with one that keeps a single
   recognizable garage landmark in frame. Check direction, cause, rival
   identity, obscured HUD, respawn time and whether the next route is clear.
   Distinguish server contact in `fun_metrics/sight.rs` (either side can see)
   from the first opponent actually visible to the player. Log anonymous
   test aggregates locally only.

[Ryan, Rigby and Przybylski](https://selfdeterminationtheory.org/SDT/documents/2006_RyanRigbyPrzybylski_MandE.pdf)
associate enjoyment with autonomy, competence and connection. Use these
as questions when play is available. Can the player choose when to watch,
explain what they will try next and recognize a rival? Record spontaneous
rematches separately from automatic rotation. Keep automated trials moving.
Only people can establish whether the match was fun.


## B. Input ownership and time (#434)

- **Keep a short input through a busy tick (#434, B).** `server/src/net.rs` has a 256-command channel. When it fills, each socket retains up to one ingress burst (64 samples in arrival order). Any further sample replaces the oldest. Both drains in `run.rs` snapshot the FIFO boundary together with overflow, apply queued lifecycle changes before deferred input and pass the original samples to the simulation for sequence checks. Tests cover a tap and release across a partial drain, sequence wrap, duplicate and stale input, one jump and shot, final held state and view, and a separate unnumbered boarding tap. The [fanout report](../BENCHMARK.md) records input age, evictions and peak lifecycle backlog. A four-socket test forces a full channel, drains departures before deferred input and verifies a fresh join. The lifecycle backlog has no explicit capacity. Measure sustained churn at the admission ceiling before changing it. [Tokio on bounded work and backpressure](https://tokio.rs/tokio/tutorial/channels#backpressure-and-bounded-channels).

- **Reconnect under load.** In `server/src/net.rs` fill the 256 command queue,
  overflow an action, disconnect, then resume the same pawn. Drain lifecycle
  commands before pending actions as in both branches of `run.rs`. Resolve
  the originating connection in `session.rs` at application. An old action
  must leave the pawn and sequence unchanged. The new socket must still work.
  Repeat with a failed resume and with teardown without a replacement.
- For a press at view A and release at B, verify the event uses the
  validated press sample while final movement and view follow B. Test
  repeated sequence numbers and already-held input. Keep the same rules
  for humans, bots and agents.
- **One remote pose.** The client samples stance with the buffered transform.
  The nearest sample wins, including the later sample at an exact tie.
  Both `test_remote_presentation.gd` and `sim/rewind.rs` check 101.49 and
  101.50. With missing snapshots the client has fewer samples than Rust.
  Measure that disagreement separately under loss. Preserve immediate
  local prediction, respawn and teleport.
  [Snapshot interpolation](https://gafferongames.com/post/snapshot_interpolation/)
  explains the delay paid to absorb uneven arrival times.

## B. Count playable lives before tuning (follow-up to #624)

1. In `server/src/fun_metrics/observe.rs` start the opening Sabotage cohort
   once at Live. The 200 ticks of muster would exhaust a 60 tick window
   before anyone moves. Require deaths at offsets 59 and 60 to count and
   61 to fall outside. Exercise duplicate signals and roster changes.
2. Reconcile opening placements, successful late joins and successful
   respawns by life. A blocked placement retry contributes zero new lives.
   Reconcile starts with early deaths, completed windows and unresolved
   exits. Record disconnects and truncated rounds separately. Show both
   best and worst possible rates if unresolved lives could change the call.
   Keep the harness's two-second per-frag smoke alarm separate.
3. In `fun_metrics/summary.rs` show numerator, denominator, rate and
   [Wilson bounds](https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm)
   even below the target. Exercise the following arithmetic controls for
   a strict rate below 2% and a two-sided 95% interval.

| Deaths / completed outcomes | Interpretation under independent sampling |
|---|---|
| 0 / 0 | Unmeasured |
| 0 / 20 | Inconclusive, upper bound about 16.1% |
| 0 / 188 and 0 / 189 | Upper bound crosses below 2% only in the second case |
| 2 / 200 | Observed below target, upper bound still above |
| 4 / 200 | Observed rate misses the strict target |

Lives in a match share opponents and routes. [Cluster dependence](https://wwwn.cdc.gov/nchs/nhanes/tutorials/varianceestimation.aspx)
can make the independent interval too narrow. Replaying the same 0/20
seed ten times must never promote a row to proven. Separate map, mode and
roster. Predeclare independent match blocks and a fixed sample size.
Resample whole blocks for paired changes, retaining denominators. When
all blocks have zero events a naive bootstrap returns zero width. Keep
that result inconclusive. For B independent equal-size blocks with no
events, a one-sided 95% upper bound on the chance of **any** event per
block is 1 - 0.05^(1/B), from solving (1 - p)^B = 0.05. Label that distinct
quantity explicitly.

The three-second reporter in `server/src/fun_metrics/summary/spawn.rs`
retains early deaths, starts and unresolved windows for every seed. An exit
or a recording that ends before the full window leaves the outcome unknown.
The best case counts only observed deaths. The worst case counts every
unknown outcome as a death. A best case at 2% or higher gives an
observed miss. For support, use the worst case in both the pooled Wilson upper
bound and a one-sided 95% bound for independent seeds. Both must be strictly below 2%.
Condition on the observed spawn weights. Each seed contributes one bounded
fraction. Invert the Bernoulli lower-tail Chernoff bound by solving
`KL(worst_case || upper) = largest_weight * ln(20)`. With equally weighted
seeds, complete windows and no deaths the result is `1 - 0.05^(1/B)` for the weighted mean
fraction. Missing blocks, duplicated seeds and empty totals cannot establish
support. Independence is a sampling assumption. Distinct seed labels alone
cannot establish it. The bounds do not establish
safety for other rosters or replace a held-out comparison.

Also distinguish first contact among hits from time to first contact for
all lives. If 10 of 100 connect at eight seconds and 90 remain active
without contact through 20 seconds, the population median has not been
reached. Report the at-risk count, [right censoring](https://www.itl.nist.gov/div898/handbook/apr/section1/apr131.htm)
and deaths before contact as separate outcomes.

## C. Balance comparisons (#520, #561)

1. **Separate a close score from a good comeback (#520).** Start from
   [the revised Low Water hold](https://github.com/blisspixel/fragr/pull/630).
   Aggregate 5v5 results are already in band. Keep Short and Match separate.
   In `tools/playtest/src/sabotage.rs` split by site, plant, retake attempt,
   defuse and timeout. Report opening 0 to 3 separately from any three-round
   deficit. Zero eligible matches means unknown. Exercise a seeded 0 to 3
   fixture to check the recovery rules separately from natural frequencies.
   [Riot's Pearl and Abyss review](https://playvalorant.com/en-us/news/game-updates/valorant-patch-notes-11-08/)
   distinguishes the initial hold from a retake. Change one route or hold
   only if repeated failures concentrate in that phase. Confirm both sites
   stay active, with attacker share in the 45 to 55% band on fresh seeds,
   and report unfinished matches and long overtime separately.
2. **Test whether team starts offer real choices (#561).** Keep geography
   fixed. Compare the issued team start in `RuleSet::start_kit` with a
   pickup-based trial in team deathmatch only. Pair sides, then repeat
   with the most popular pad unavailable. Extend the
   [existing audit](https://github.com/blisspixel/fragr/pull/616) to report
   first acquisition before first contact, lives ending before acquisition,
   alternate route times and pad contests by side. Reject an apparent
   diversity gain caused by one side spending longer without a choice.
   Check the 45% ceiling separately for shots and kills, early deaths,
   contact times and mixed rosters. Preserve objective modes until this
   comparison earns a wider trial.


Pair side swaps on Low Water and Sector 9. Split results by site, first
arrival, plant and retake, with denominators and uncertainty by match.
Hold team starts constant during geometry comparisons. Then freeze the
map and compare starting kits across team modes using the same bot tiers,
side swaps and mixed clients. Confirm any improvement on held-out seeds
and check the other side's early deaths and contact times for regressions.

## D. Delivery and capacity

Report achieved round trips alongside requested profiles. Independent
uniform delays from zero to J each way add J to mean round trip before
stream ordering and scheduling. Include asymmetry and stalled readers.
Publish sample count, p50, p95, p99 and maximum. Use the
[local trace contract](../BENCHMARK.md) for host measurements. Investigate
the [transport experiment](../TRANSPORT.md) only after isolating a bottleneck.

1. **Measure when another fighter can actually see movement (#434, B to D).** `tools/playtest/src/peek.rs` already pairs fixed and adaptive observations. A watcher sees bodies a fighter may have withheld. Schema 3 requires every press to resolve on both timelines for `--assert` and reports the reason for each miss. Add a pair of fighters crossing a known visibility boundary in Central Parking, swap sides and repeat against a watcher control. Record each press, first server inclusion, socket arrival and first rendered Godot frame. Classify every missing observation as stationary, withheld, timed out or unresolved. Report achieved round trip, paired count, mean, p95 and worst by direction. A missing eligible reveal blocks a pass. Test the existing under-150 ms mean at 50 ms round trip with 0 and 5 ms jitter and publish the tails separately. Use a common clock or bound clock error on separate hosts. [Riot's breakdown of network and rendering delay](https://www.riotgames.com/en/news/peeking-valorants-netcode).

2. **Separate playable load from process health (#434, D).** Start with 16 fighters and 8 watchers on the release server. Repeat with burst input and stalled readers, then remove the load and verify recovery. Compare a quiet control and a busy host separately. Report scheduled versus actual start, skipped periods, full tick time, per-reader delivery gaps, queue age, replacements, CPU and resident memory. A quick tick can follow a missed deadline under [Tokio Skip](https://docs.rs/tokio/latest/tokio/time/enum.MissedTickBehavior.html#variant.Skip). Require complete trace windows and live p99 below 12.5 ms, with zero healthy disconnects or queue overflows in the control. The offline 25 ms default and the 50 ms lifetime p99 in `soak.rs` answer different questions. Run a continuous 24-hour 16+8 soak across rotations, with no crash, missing status or unintended disconnect. [Google SRE on realistic overload and recovery tests](https://sre.google/sre-book/addressing-cascading-failures/).

3. **Qualify the hosting path separately (#544, D).** The 64-connection 24-hour trial needs harness work. `soak.rs` permits 31 network clients. `traffic.rs` permits 64 for at most 3,600 seconds and refuses `wss://`. Extend the existing runner to coordinate multiple load sources with continuous samples and a TLS-capable path. Preserve admission limits. Rehearse on a private network, compare direct and proxied delivery, and keep the same clients connected for the full interval. Report role counts, healthy gaps, tick tails and memory drift. A rotating set of hourly clients cannot prove session longevity. Count spectators and agents toward the 64 connections.

   `run.rs` already handles SIGTERM and idle exit, with tests in `net/tests.rs`. In a separate packaged rehearsal, keep a human connected past the idle limit, then leave agents and watchers alone. Verify the idle drain. Repeat with SIGTERM during an active round and one stalled reader. Require closed admission, `server_shutdown` and [WebSocket close 1001](https://www.rfc-editor.org/rfc/rfc6455.html#section-7.4.1) for responsive peers, bounded exit and a clean restart. Confirm status and logs preserve privacy. [Tokio on graceful shutdown](https://tokio.rs/tokio/topics/shutdown). Public deployment remains a separate decision.
