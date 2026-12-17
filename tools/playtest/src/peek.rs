//! Peeker's advantage over real sockets with an injected link (#525).
//!
//! A fighter strafes at a seeded tick phase. A watcher receives worlds over
//! the shaped loopback link. Replay those arrivals at 60 Hz through the
//! presentation model and time press to first displayed displacement.
//!
//! A watcher receives bodies that fighter interest management may withhold.
//! This measures modelled movement delay for resolved trials only. Fighter
//! visibility around a corner and rendered input latency need separate probes.

use crate::link::LinkProfile;
use crate::presentation::{Timeline, TICK_USEC};
use crate::{transport, Error, TICKS_PER_SECOND};
use futures_util::{SinkExt, StreamExt};
use localexception_server::protocol::{Action, ClientMessage, Role, ServerMessage};
use localexception_server::run::{run_server_with_metrics, RunMetrics, ServerOptions};
use localexception_server::sim::{MapKind, MatchConfig};
use serde::Serialize;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};
use tokio_tungstenite::{client_async, tungstenite::Message};
use uuid::Uuid;

/// Version 3 records why a timeline missed a press.
pub const PEEK_SCHEMA: u32 = 3;
/// The round trips the probe covers by default.
pub const RTTS_MS: [u32; 4] = [0, 50, 100, 150];
/// Default one-way jitter rows (ms): clean link and a small real-world jitter (#626).
pub const JITTERS_MS: [u32; 2] = [0, 5];
/// Maximum one-way jitter (ms) gated at the 50 ms round-trip target (#626).
pub const JITTER_GATE_MS: u32 = 5;
/// The gate: under 150 ms at a 50 ms round trip.
pub const TARGET_MS: f64 = 150.0;
const FRAME_USEC: i64 = 16_667;
/// Rest before each peek, so the peeker is still and the holder's buffer
/// has drawn it still.
const REST: Duration = Duration::from_millis(900);
const HOLD: Duration = Duration::from_millis(350);
const SEND_EVERY: Duration = Duration::from_micros(16_667);
/// Drawn displacement that counts as visibly moved: under a pixel at 20 m.
const MOVED_M: f64 = 0.01;

#[derive(Debug, Clone, Serialize)]
pub struct PeekRow {
    pub rtt_ms: u32,
    pub jitter_ms: u32,
    pub trials: u32,
    /// Trials whose peek the holder saw move (a wall can stop a strafe).
    pub measured: u32,
    /// Peeker press to the holder's first frame drawing the move.
    pub p50_ms: f64,
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    /// The holder's interpolation buffer at those frames.
    pub mean_buffer_ms: f64,
    /// The same arrivals drawn by the client before #525, two ticks behind.
    pub before_mean_ms: f64,
    pub before_p95_ms: f64,
    /// One slot per press, including unresolved observations.
    pub observations: Vec<Observation>,
    /// Positive when the adaptive timeline displayed movement sooner.
    pub paired_gain_ms: Option<f64>,
    /// Holder frames that starved during the peeks.
    pub starved_frames: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Observation {
    pub adaptive_ms: Option<f64>,
    pub fixed_ms: Option<f64>,
    pub adaptive_miss: Option<Miss>,
    pub fixed_miss: Option<Miss>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Miss {
    NoBaseline,
    LostBody,
    IncompleteWindow,
    NoDisplacement,
}

impl Observation {
    fn new(adaptive: Trial, fixed: Trial) -> Self {
        Self {
            adaptive_ms: adaptive.ok().map(|d| d.0),
            fixed_ms: fixed.ok().map(|d| d.0),
            adaptive_miss: adaptive.err(),
            fixed_miss: fixed.err(),
        }
    }
}

fn paired_gain(observations: &[Observation]) -> Option<f64> {
    let mut total = 0.0;
    let mut count = 0;
    for trial in observations {
        if let (Some(adaptive), Some(fixed)) = (trial.adaptive_ms, trial.fixed_ms) {
            total += fixed - adaptive;
            count += 1;
        }
    }
    (count > 0).then(|| total / f64::from(count))
}

#[derive(Debug, Clone, Serialize)]
pub struct PeekReport {
    pub schema: u32,
    pub seed: u64,
    pub map: String,
    pub rows: Vec<PeekRow>,
}

/// One snapshot as the holder's socket delivered it.
#[derive(Debug, Clone, Copy)]
pub struct Arrival {
    pub usec: i64,
    pub tick: u64,
    /// The peeker's feet, absent while it is not in the world.
    pub peeker: Option<[f64; 3]>,
}

/// What the holder drew and when, from `arrivals` read at 60 Hz frames
/// starting at `phase_usec`. Returns the delay from each press to the first
/// frame drawing the peeker `MOVED_M` from the last pre-press frame,
/// the buffer then, and the count of starved frames inside the peeks.
pub fn holder_delays(
    arrivals: &[Arrival],
    presses: &[i64],
    phase_usec: i64,
) -> (Vec<(f64, f64)>, u32) {
    let (samples, starved) = holder_delays_on(Timeline::default(), arrivals, presses, phase_usec);
    (samples.into_iter().flatten().collect(), starved)
}

type Trial = Result<(f64, f64), Miss>;

fn holder_delays_on(
    mut timeline: Timeline,
    arrivals: &[Arrival],
    presses: &[i64],
    phase_usec: i64,
) -> (Vec<Trial>, u32) {
    let mut delays = vec![Err(Miss::NoBaseline); presses.len()];
    let Some(first) = arrivals.first() else {
        return (delays, 0);
    };
    let end = arrivals.last().map_or(0, |a| a.usec) + 500_000;
    let mut next = 0usize;
    let mut now = first.usec + phase_usec.rem_euclid(FRAME_USEC);
    let mut drawn: Vec<(i64, Option<[f64; 3]>, f64, bool)> = Vec::new();
    while now <= end {
        while next < arrivals.len() && arrivals[next].usec <= now {
            let arrival = arrivals[next];
            match arrival.peeker {
                Some(feet) => {
                    timeline.accept(arrival.tick, feet, now);
                }
                None => timeline.reset(),
            }
            next += 1;
        }
        let shown = timeline.sample(now);
        drawn.push((
            now,
            shown.map(|d| d.position),
            timeline.buffer_ticks,
            timeline.starved,
        ));
        now += FRAME_USEC;
    }
    let mut starved = 0u32;
    for (&press, result) in presses.iter().zip(&mut delays) {
        let start = drawn.partition_point(|frame| frame.0 < press);
        let Some(rest) = drawn[..start].last().and_then(|frame| frame.1) else {
            continue;
        };
        // A frozen final sample after the socket trace ends cannot establish
        // that the body stayed still for an entire observation window.
        let deadline = press + 1_000_000;
        *result = Err(if arrivals.last().is_some_and(|a| a.usec >= deadline) {
            Miss::NoDisplacement
        } else {
            Miss::IncompleteWindow
        });
        let window = drawn[start..].iter().take_while(|frame| frame.0 < deadline);
        for frame in window {
            starved += u32::from(frame.3);
            let Some(at) = frame.1 else {
                *result = Err(Miss::LostBody);
                break;
            };
            let moved = ((at[0] - rest[0]).powi(2) + (at[2] - rest[2]).powi(2)).sqrt();
            if moved > MOVED_M {
                *result = Ok(((frame.0 - press) as f64 / 1000.0, frame.2));
                break;
            }
        }
    }
    (delays, starved)
}

fn hello(name: &str, role: Role) -> Result<Message, Error> {
    Ok(Message::Text(
        serde_json::to_string(&ClientMessage::Hello {
            body: None,
            dress: None,
            seat: None,
            world_presentation: false,
            gameplay_version: localexception_server::protocol::GAMEPLAY_VERSION,
            geometry_version: localexception_server::protocol::GEOMETRY_VERSION,
            role,
            name: name.into(),
            ticket: localexception_server::join_ticket::ticket_for(role),
            resume: None,
        })
        .map_err(transport)?
        .into(),
    ))
}

type Socket = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

async fn connect(relay: SocketAddr, url: &str, name: &str, role: Role) -> Result<Socket, Error> {
    let stream = tokio::net::TcpStream::connect(relay)
        .await
        .map_err(transport)?;
    let (mut socket, _) = client_async(url, stream).await.map_err(transport)?;
    socket.send(hello(name, role)?).await.map_err(transport)?;
    Ok(socket)
}

/// The holder: stamp every snapshot until `stop`.
async fn holder_task(
    mut socket: Socket,
    epoch: Instant,
    peeker: watch::Receiver<Option<Uuid>>,
    mut stop: watch::Receiver<bool>,
    ready: oneshot::Sender<()>,
) -> Result<Vec<Arrival>, Error> {
    let mut world = localexception_server::protocol::WorldReader::new();
    let mut arrivals = Vec::new();
    let mut ready = Some(ready);
    loop {
        let message = tokio::select! {
            _ = stop.changed() => break,
            message = socket.next() => message,
        };
        let Some(Ok(Message::Text(text))) = message else {
            match message {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => {
                    return Err(Error::Server("holder socket closed".into()))
                }
                _ => continue,
            }
        };
        let usec = epoch.elapsed().as_micros() as i64;
        if let Ok(ServerMessage::Snapshot(snapshot)) = world.read(&text) {
            if let Some(ready) = ready.take() {
                let _ = ready.send(());
            }
            let id = *peeker.borrow();
            let feet = id.and_then(|id| {
                snapshot
                    .players
                    .iter()
                    .find(|p| p.id == id && p.hp > 0)
                    .map(|p| [f64::from(p.x), f64::from(p.y), f64::from(p.z)])
            });
            arrivals.push(Arrival {
                usec,
                tick: snapshot.tick,
                peeker: feet,
            });
        }
    }
    let _ = socket.close(None).await;
    Ok(arrivals)
}

fn strafe(seq: u32, direction: i8) -> Result<Message, Error> {
    Ok(Message::Text(
        serde_json::to_string(&ClientMessage::Action(Action {
            left: direction < 0,
            right: direction > 0,
            yaw: Some(0.0),
            seq: Some(seq),
            ..Action::default()
        }))
        .map_err(transport)?
        .into(),
    ))
}

/// The peeker: rest, press at a seeded phase, hold, repeat. Returns each
/// press time.
async fn peeker_task(
    socket: Socket,
    epoch: Instant,
    trials: u32,
    seed: u64,
    id_tx: watch::Sender<Option<Uuid>>,
) -> Result<Vec<i64>, Error> {
    let (mut sink, mut stream) = socket.split();
    let (id_once, id_rx) = oneshot::channel::<Uuid>();
    // Keep reading: pings, deltas and the Welcome that names this fighter.
    let reader = tokio::spawn(async move {
        let mut id_once = Some(id_once);
        while let Some(Ok(message)) = stream.next().await {
            if let Message::Text(text) = message {
                if let Ok(ServerMessage::Welcome {
                    player_id: Some(id),
                    ..
                }) = serde_json::from_str::<ServerMessage>(&text)
                {
                    if let Some(once) = id_once.take() {
                        let _ = once.send(id);
                    }
                }
            }
        }
    });
    let id = tokio::time::timeout(Duration::from_secs(20), id_rx)
        .await
        .map_err(|_| Error::Timeout("peeker welcome"))?
        .map_err(|_| Error::Server("peeker closed before welcome".into()))?;
    let _ = id_tx.send(Some(id));
    let mut seq = 0u32;
    let mut presses = Vec::new();
    let mut state = seed | 1;
    let send = |direction: i8, seq: &mut u32| {
        *seq += 1;
        strafe(*seq, direction)
    };
    // Settle: the holder's clock measures the link before the first peek.
    let settle = Instant::now() + Duration::from_secs(3);
    while Instant::now() < settle {
        sink.send(send(0, &mut seq)?).await.map_err(transport)?;
        tokio::time::sleep(SEND_EVERY).await;
    }
    for trial in 0..trials {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let phase = Duration::from_micros(state % TICK_USEC as u64);
        let rest_until = Instant::now() + REST + phase;
        while Instant::now() < rest_until {
            sink.send(send(0, &mut seq)?).await.map_err(transport)?;
            tokio::time::sleep(
                SEND_EVERY.min(rest_until.saturating_duration_since(Instant::now())),
            )
            .await;
        }
        // Alternate sides so the peeker stays near where it spawned.
        let direction = if trial % 2 == 0 { 1 } else { -1 };
        presses.push(epoch.elapsed().as_micros() as i64);
        let hold_until = Instant::now() + HOLD;
        while Instant::now() < hold_until {
            sink.send(send(direction, &mut seq)?)
                .await
                .map_err(transport)?;
            tokio::time::sleep(SEND_EVERY).await;
        }
    }
    let rest_until = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < rest_until {
        sink.send(send(0, &mut seq)?).await.map_err(transport)?;
        tokio::time::sleep(SEND_EVERY).await;
    }
    let _ = sink.close().await;
    reader.abort();
    Ok(presses)
}

/// One row: a fresh server, one link, `trials` peeks.
pub async fn run_row(
    map: MapKind,
    rtt_ms: u32,
    jitter_ms: u32,
    trials: u32,
    seed: u64,
) -> Result<PeekRow, Error> {
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let (bound_tx, bound_rx) = oneshot::channel();
    let metrics = Arc::new(Mutex::new(RunMetrics::default()));
    let seconds = 10 + u64::from(trials) * 2;
    let server = tokio::spawn(async move {
        run_server_with_metrics(
            ServerOptions {
                bind: "127.0.0.1:0".into(),
                bots: 0,
                map,
                map_rotate: false,
                match_config: Some(MatchConfig {
                    frag_limit: None,
                    time_limit_ticks: Some(((seconds + 90) * TICKS_PER_SECOND as u64) as u32),
                    boss_spawn_ticks: None,
                    compliance_ping_ticks: None,
                    ..MatchConfig::default()
                }),
                seed,
                status_every_s: 0,
                ..ServerOptions::default()
            },
            async move {
                let _ = shutdown_rx.await;
            },
            Some(bound_tx),
            metrics,
        )
        .await
        .map_err(|error| error.to_string())
    });
    let addr = tokio::time::timeout(Duration::from_secs(30), bound_rx)
        .await
        .map_err(|_| Error::Timeout("peek server bind"))?
        .map_err(|_| Error::Server("peek server exited before bind".into()))?;
    let profile = LinkProfile {
        jitter_ms: u64::from(jitter_ms),
        ..LinkProfile::clean("peek", 100_000, u64::from(rtt_ms / 2))
    };
    let relay = crate::link::start(addr, profile, seed)
        .await
        .map_err(Error::Server)?;
    let url = format!("ws://{addr}/");
    let epoch = Instant::now();
    let (stop_tx, stop_rx) = watch::channel(false);
    let (id_tx, id_rx) = watch::channel(None);
    let (ready_tx, ready_rx) = oneshot::channel();
    // The holder watches: a fighter's socket withholds a peeker it cannot see
    // yet (gameplay 66, measured by `--interest-survey`), and these spawns
    // need not see each other. This probe isolates delivery to a watcher.
    let holder_socket = connect(relay.addr, &url, "Holder", Role::Spectator).await?;
    let holder = tokio::spawn(holder_task(holder_socket, epoch, id_rx, stop_rx, ready_tx));
    tokio::time::timeout(Duration::from_secs(20), ready_rx)
        .await
        .map_err(|_| Error::Timeout("holder first snapshot"))?
        .map_err(|_| Error::Server("holder closed before a snapshot".into()))?;
    let peeker_socket = connect(relay.addr, &url, "Peeker", Role::Human).await?;
    let presses = peeker_task(peeker_socket, epoch, trials, seed, id_tx).await;
    let _ = stop_tx.send(true);
    let arrivals = holder.await.map_err(|e| Error::Server(e.to_string()))??;
    let _ = shutdown_tx.send(());
    let _ = server.await;
    let presses = presses?;
    let (delays, starved_frames) =
        holder_delays_on(Timeline::default(), &arrivals, &presses, seed as i64);
    let mut sorted: Vec<f64> = delays.iter().flatten().map(|d| d.0).collect();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len().max(1) as f64;
    let (before, _) = holder_delays_on(Timeline::pinned(2.0), &arrivals, &presses, seed as i64);
    let observations: Vec<_> = delays
        .iter()
        .zip(&before)
        .map(|(&a, &b)| Observation::new(a, b))
        .collect();
    let mut before: Vec<f64> = before.iter().flatten().map(|d| d.0).collect();
    before.sort_by(f64::total_cmp);
    Ok(PeekRow {
        rtt_ms,
        jitter_ms,
        trials,
        measured: sorted.len() as u32,
        paired_gain_ms: paired_gain(&observations),
        observations,
        p50_ms: crate::nearest_rank(&sorted, 50),
        mean_ms: sorted.iter().sum::<f64>() / n,
        p95_ms: crate::nearest_rank(&sorted, 95),
        max_ms: sorted.last().copied().unwrap_or(0.0),
        mean_buffer_ms: delays.iter().flatten().map(|d| d.1).sum::<f64>() / n * TICK_USEC as f64
            / 1000.0,
        before_mean_ms: before.iter().sum::<f64>() / before.len().max(1) as f64,
        before_p95_ms: crate::nearest_rank(&before, 95),
        starved_frames,
    })
}

pub async fn run(
    map: MapKind,
    rtts: &[u32],
    jitters: &[u32],
    trials: u32,
    seed: u64,
) -> Result<PeekReport, Error> {
    let mut rows = Vec::new();
    for &jitter_ms in jitters {
        for &rtt in rtts {
            rows.push(
                run_row(
                    map,
                    rtt,
                    jitter_ms,
                    trials,
                    seed.wrapping_add(u64::from(rtt))
                        .wrapping_add(u64::from(jitter_ms).wrapping_mul(1_009)),
                )
                .await?,
            );
        }
    }
    Ok(PeekReport {
        schema: PEEK_SCHEMA,
        seed,
        map: map.name().to_string(),
        rows,
    })
}

/// Problems for `--assert`: the 50 ms rows (at 0 and small jitter up to
/// `JITTER_GATE_MS`) whose mean misses the target, or any unpaired press.
pub fn check(report: &PeekReport) -> Vec<String> {
    let mut problems = Vec::new();
    if report.rows.is_empty() {
        problems.push("watcher probe has no timing rows".into());
    }
    for row in &report.rows {
        let paired = row
            .observations
            .iter()
            .filter(|o| o.adaptive_ms.is_some() && o.fixed_ms.is_some())
            .count();
        if row.trials == 0
            || row.measured != row.trials
            || paired != row.trials as usize
            || paired != row.observations.len()
        {
            problems.push(format!(
                "{} ms ({} ms jitter): paired {paired} of {} peeks ({} adaptive). Inspect observations for misses",
                row.rtt_ms, row.jitter_ms, row.trials, row.measured
            ));
        }
        if row.rtt_ms == 50 && row.jitter_ms <= JITTER_GATE_MS && row.mean_ms >= TARGET_MS {
            problems.push(format!(
                "watcher movement delay at 50 ms round trip ({} ms jitter) is {:.0} ms mean (p95 {:.0} ms), target under {TARGET_MS:.0}",
                row.jitter_ms, row.mean_ms, row.p95_ms
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A peeker that starts moving at tick 40 on a link whose snapshots
    /// arrive 25 ms after their tick.
    fn arrivals(one_way_usec: i64) -> Vec<Arrival> {
        (1..=80u64)
            .map(|tick| Arrival {
                usec: tick as i64 * TICK_USEC + one_way_usec,
                tick,
                peeker: Some([(tick.saturating_sub(40) as f64) * 0.3, 0.0, 0.0]),
            })
            .collect()
    }

    #[test]
    fn the_holder_sees_a_peek_one_trip_a_tick_and_its_buffer_late() {
        // The press at 1.97 s reaches the server 25 ms later and tick 40
        // (2.0 s) is still the last still one; tick 41 moves. Its snapshot
        // arrives at 2.075 s and the holder draws past tick 40 once its
        // render time, 1.2 ticks behind the arrival schedule, passes 40.
        let press = 39 * TICK_USEC + 20_000 - 25_000;
        let (delays, starved) = holder_delays(&arrivals(25_000), &[press], 0);
        assert_eq!(starved, 0);
        let (delay, buffer) = delays[0];
        assert!((buffer - 1.2).abs() < 0.01, "{buffer}");
        // Render time reaches tick 40 at 40 * 50 + 25 + 60 ms = 2.085 s; it is
        // then 1 cm along within a further 2 ms; frames add up to 16.7 ms.
        let floor = (40 * TICK_USEC + 25_000 + 60_000 - press) as f64 / 1000.0;
        assert!(
            delay >= floor && delay <= floor + 2.0 + 16.7,
            "{delay} against {floor}"
        );
        let (before, _) = holder_delays_on(Timeline::pinned(2.0), &arrivals(25_000), &[press], 0);
        assert!(
            (before[0].unwrap().0 - delay - 40.0).abs() <= 16.7,
            "{before:?} against {delay}"
        );
    }

    #[test]
    fn missing_trials_never_shift_a_timeline_comparison() {
        let (empty, _) = holder_delays_on(Timeline::default(), &[], &[1, 2], 0);
        assert_eq!(empty, [Err(Miss::NoBaseline); 2]);
        let trials = [
            Observation::new(Ok((5.0, 1.0)), Err(Miss::LostBody)),
            Observation::new(Err(Miss::IncompleteWindow), Ok((200.0, 2.0))),
            Observation::new(Ok((80.0, 1.0)), Ok((120.0, 2.0))),
            Observation::new(Ok((100.0, 1.0)), Ok((90.0, 2.0))),
        ];
        assert_eq!(paired_gain(&trials[..2]), None);
        assert_eq!(paired_gain(&trials), Some(15.0));
    }

    #[test]
    fn first_post_press_frame_can_already_have_moved() {
        let arrivals = arrivals(25_000);
        let (initial, _) = holder_delays(&arrivals, &[1_950_000], 0);
        let moved_at = 1_950_000 + (initial[0].0 * 1000.0).round() as i64;
        let (at_edge, _) = holder_delays(&arrivals, &[moved_at], 0);
        assert_eq!(at_edge[0].0, 0.0);
    }

    #[test]
    fn incomplete_and_interrupted_windows_are_distinct_from_still_bodies() {
        let mut trace = arrivals(0);
        trace.iter_mut().for_each(|a| a.peeker = Some([0.0; 3]));
        trace[39].peeker = None;
        let (outcomes, _) = holder_delays_on(
            Timeline::default(),
            &trace,
            &[1, 500_000, 1_900_000, 3_800_000],
            0,
        );
        assert_eq!(
            outcomes,
            [
                Err(Miss::NoBaseline),
                Err(Miss::NoDisplacement),
                Err(Miss::LostBody),
                Err(Miss::IncompleteWindow)
            ]
        );
    }

    #[test]
    fn a_wall_or_a_missing_peeker_is_not_measured() {
        let still: Vec<Arrival> = arrivals(25_000)
            .into_iter()
            .map(|a| Arrival {
                peeker: Some([0.0; 3]),
                ..a
            })
            .collect();
        assert!(holder_delays(&still, &[2_000_000], 0).0.is_empty());
        let gone: Vec<Arrival> = arrivals(25_000)
            .into_iter()
            .map(|a| Arrival { peeker: None, ..a })
            .collect();
        assert!(holder_delays(&gone, &[2_000_000], 0).0.is_empty());
        assert!(holder_delays(&[], &[1], 0).0.is_empty());
        let report = PeekReport {
            schema: PEEK_SCHEMA,
            seed: 1,
            map: "x".into(),
            rows: vec![
                PeekRow {
                    rtt_ms: 50,
                    jitter_ms: 0,
                    trials: 10,
                    measured: 2,
                    p50_ms: 160.0,
                    mean_ms: 160.0,
                    p95_ms: 170.0,
                    max_ms: 170.0,
                    mean_buffer_ms: 60.0,
                    before_mean_ms: 200.0,
                    before_p95_ms: 210.0,
                    observations: vec![],
                    paired_gain_ms: None,
                    starved_frames: 0,
                },
                PeekRow {
                    rtt_ms: 50,
                    jitter_ms: JITTER_GATE_MS,
                    trials: 10,
                    measured: 10,
                    p50_ms: 152.0,
                    mean_ms: 155.0,
                    p95_ms: 181.0,
                    max_ms: 185.0,
                    mean_buffer_ms: 67.0,
                    before_mean_ms: 184.0,
                    before_p95_ms: 205.0,
                    observations: vec![Observation::new(Ok((155.0, 1.0)), Ok((184.0, 2.0))); 10],
                    paired_gain_ms: None,
                    starved_frames: 0,
                },
            ],
        };
        let problems = check(&report);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems
            .iter()
            .any(|p| p.contains("5 ms jitter") && p.contains("p95 181 ms")));
        let mut complete = report;
        complete.rows.remove(0);
        let row = &mut complete.rows[0];
        row.mean_ms = 100.0;
        assert!(check(&complete).is_empty());
        complete.rows[0].observations[9] = Observation::new(Ok((90.0, 1.0)), Err(Miss::LostBody));
        assert!(check(&complete)[0].contains("paired 9 of 10"));
        complete.rows[0].measured = 5;
        complete.rows[0].observations[5..].fill(Observation::new(
            Err(Miss::NoDisplacement),
            Err(Miss::NoDisplacement),
        ));
        assert!(check(&complete)[0].contains("paired 5 of 10"));
        complete.rows.clear();
        assert_eq!(check(&complete).len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn two_clients_over_a_delayed_link_measure_a_peek() {
        let row = run_row(MapKind::ArenaDuel, 50, 0, 3, 7).await.unwrap();
        assert!(row.measured >= 2, "{row:?}");
        // One-way trips, a tick wait and the buffer: above the round trip
        // and short of a stall. A loaded suite, including coverage, has read
        // 154 to 156 ms here. `check` owns the 150 ms target, and it needs a
        // quiet `--assert` run.
        assert!(row.mean_ms > 50.0 && row.max_ms < 400.0, "{row:?}");
        // A quiet host draws the old two-tick client about 40 ms later. A
        // loaded host widens the adaptive buffer toward those two ticks, so
        // the gap falls onto the 60 Hz frame. The old draw must not come out
        // ahead of the adaptive one.
        let frame_ms = FRAME_USEC as f64 / 1000.0;
        assert_eq!(row.observations.len(), 3);
        assert!(row.paired_gain_ms.unwrap() > -frame_ms, "{row:?}");
    }
}
