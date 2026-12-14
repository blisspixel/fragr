# Multiplayer correctness and measurement

Acceptance details for [waves B through D](../ROADMAP.md#full-build-order).
Keep the authoritative 20 Hz simulation and the existing socket path as the
control. Carry build, host load, seed, roster, role, mode, map, tick rate and
sample counts with each comparison. Use the same seeds across alternatives
and independent seeds for confirmation. Keep raw identifiers local.
These checks run locally at zero cost. The changes affect internal commands
and diagnostic reports only. Preserve the gameplay protocol. Public hosting
and any paid infrastructure require separate authorization.

## B. Input ownership and time (#434)

- **Reconnect under load.** In `server/src/net.rs` fill the 256 command queue,
  overflow an action, disconnect, then resume the same pawn. Drain lifecycle
  commands before pending actions as in both branches of `run.rs`. Resolve
  the originating connection in `session.rs` at application. An old action
  must leave the pawn and sequence unchanged. The new socket must still work.
  Repeat with a failed resume and with teardown without a replacement.
- **Two input samples within a tick.** Extend `server/src/tests/fire_tap.rs`
  with a press at view A and a release at B before the step. Check the
  event against the validated press sample as well as its count. The final
  movement and view must follow B. Exercise an already held input, duplicate
  sequence, death, respawn and the overflow path separately. The latest
  action mailbox can lose short taps. Define one bounded pending edge per
  connection and life before changing its semantics. Keep tick cadence and
  server validation identical for bots, humans and agents.
- **One remote pose.** In `player_pawn.gd`, buffer remote stance alongside
  position. A crouch at 102 arriving while tick 100 is on screen must not
  change the displayed stance yet. Compare standing at 101.49 and crouched
  at 101.50 to `server/src/sim/rewind.rs`. Exercise teleport, respawn and
  local prediction independently. Inspect moving silhouettes at two frame
  rates. [Snapshot interpolation](https://gafferongames.com/post/snapshot_interpolation/)
  explains the delay paid to absorb uneven arrival times.

## B. Count playable lives before tuning (#624)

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
retains deaths and starts for every seed. At 2% or higher it reports an
observed miss. Otherwise support requires both the pooled Wilson upper
bound and a one-sided 95% bound for independent seeds strictly below 2%.
Condition on the observed spawn weights. Each seed contributes one bounded
fraction. Invert the Bernoulli lower-tail Chernoff bound by solving
`KL(observed || upper) = largest_weight * ln(20)`. With equally weighted
seeds and no deaths the result is `1 - 0.05^(1/B)` for the weighted mean
fraction. Missing blocks, duplicated seeds and empty totals cannot establish
support. Independence is a sampling assumption. Distinct seed labels alone
cannot establish it. The report does not resolve censored lives, establish
safety for other rosters or replace a held-out comparison.

Also distinguish first contact among hits from time to first contact for
all lives. If 10 of 100 connect at eight seconds and 90 remain active
without contact through 20 seconds, the population median has not been
reached. Report the at-risk count, [right censoring](https://www.itl.nist.gov/div898/handbook/apr/section1/apr131.htm)
and deaths before contact as separate outcomes.

## C. Balance comparisons (#520, #561)

Pair side swaps on Low Water and Sector 9. Split results by site, first
arrival, plant and retake, with denominators and uncertainty by match.
Hold team starts constant during geometry comparisons. Then freeze the
map and compare starting kits across team modes using the same bot tiers,
side swaps and mixed clients. Confirm any improvement on held-out seeds
and check the other side's early deaths and contact times for regressions.

## D. Delivery and capacity (#434, #544)

- In `tools/playtest/src/peek.rs` retain trial IDs and classify stationary,
  missing, timed out and observed. Compare both timelines on their matched
  trials and show losses from each. A 120 ms mean on 20 of 40 trials can
  pass today's smoke check. It cannot establish the full cohort's latency.
  Add a fighter pair with a known visibility transition and record both
  perspectives, server interest inclusion, arrival and rendered frames.
  [Riot's latency breakdown](https://www.riotgames.com/en/news/peeking-valorants-netcode)
  separates the components. Keep input-to-photon captures independent.
- Report achieved round trips alongside requested profiles. Independent
  uniform delays from zero to J each way add J to mean round trip before
  stream ordering and scheduling. Include asymmetry and stalled readers.
- Compare offline CPU, then live 16 fighters plus 8 watchers at steady
  load, burst input and slow readers. Track scheduled start, actual start,
  oldest queued input age, simulation, distinct interest encodes, enqueue,
  write, delivered bytes per socket, acknowledgements and healthy-reader
  gaps. Publish count, p50, p95, p99, max, skipped deadlines and replacements.
  [Tokio Skip](https://docs.rs/tokio/latest/tokio/time/enum.MissedTickBehavior.html)
  can mask missed periods in step-duration timing alone.
- The default offline p99 allowance is 25 ms. Check the stricter 12.5 ms
  live target separately at 20 Hz. Repeat on separate machines before
  raising capacity. Use [the transport experiment](../TRANSPORT.md) only
  after isolating the bottleneck. Admission, privacy, recovery and soak
  tests precede any public hosting decision.
