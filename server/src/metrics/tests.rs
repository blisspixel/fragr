use super::*;

const BUDGET: Duration = Duration::from_millis(50);

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn build_identity_is_sanitized() {
    let clean = build_info_from(Some(" 0123456789ABCDEF0123 "), Some("v0.46.0"));
    assert_eq!(clean.commit, "0123456789abcdef0123");
    assert_eq!(clean.release.as_deref(), Some("v0.46.0"));
    assert_eq!(clean.crate_version, env!("CARGO_PKG_VERSION"));
    for bad in [
        None,
        Some(""),
        Some("abc"),
        Some("not-a-commit!"),
        Some(&"a".repeat(41)[..]),
    ] {
        assert_eq!(build_info_from(bad, None).commit, "unknown", "{bad:?}");
    }
    assert_eq!(build_info_from(None, Some("v1 <script>")).release, None);
    assert_eq!(build_info_from(None, Some(&"v".repeat(65))).release, None);
    assert_eq!(
        build_info_from(None, Some("dev-abc1234"))
            .release
            .as_deref(),
        Some("dev-abc1234")
    );
    // The compiled identity passes the same rules.
    let compiled = build_info();
    assert!(compiled.commit == "unknown" || compiled.commit.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn window_rotates_every_slot_and_forgets_after_a_minute() {
    let start = Instant::now();
    let mut window = TickWindow::new(start);
    for i in 0..200u64 {
        window.record_tick(start + ms(i * 50), ms(2), BUDGET);
    }
    window.record_tick(start + ms(10_000), ms(60), BUDGET);
    window.record_overflows(start + ms(10_050), 3);
    window.record_overflows(start + ms(10_060), 0);
    let (merged, over, overflows) = window.window(start + ms(10_100));
    assert_eq!(merged.count(), 201);
    assert_eq!((over, overflows), (1, 3));
    assert_eq!(window.lifetime.count(), 201);
    // Fifty seconds later the first slot has rotated out but the late one stays.
    let (merged, over, overflows) = window.window(start + ms(60_000));
    assert_eq!(merged.count(), 1);
    assert_eq!((over, overflows), (1, 3));
    // A long silence clears every slot at once; lifetime keeps everything.
    let (merged, over, overflows) = window.window(start + ms(600_000));
    assert_eq!((merged.count(), over, overflows), (0, 0, 0));
    assert_eq!(window.lifetime.count(), 201);
    assert_eq!(window.lifetime_over, 1);
    assert_eq!(window.overflows_total, 3);
    window.record_tick(start + ms(600_001), ms(1), BUDGET);
    assert_eq!(window.window(start + ms(600_002)).0.count(), 1);
}

#[test]
fn summaries_report_percentiles_in_milliseconds_with_exact_budget_counts() {
    let mut histogram = Histogram::new();
    for value in 1..=100u64 {
        histogram.record(value * 1_000_000);
    }
    let summary = summarize(&histogram, 7);
    assert_eq!(summary.count, 100);
    assert_eq!(summary.over_budget, 7);
    assert!(summary.p50_ms >= 50.0 && summary.p50_ms < 50.0 * 1.0625);
    assert!(summary.p95_ms >= 95.0 && summary.p95_ms < 95.0 * 1.0625);
    assert!(summary.p99_ms >= 99.0 && summary.p99_ms <= 100.0);
    assert_eq!(summary.max_ms, 100.0);
    let empty = summarize(&Histogram::new(), 0);
    assert_eq!((empty.count, empty.p99_ms, empty.max_ms), (0, 0.0, 0.0));
}

fn summary(count: u64, p99_ms: f64) -> TickSummary {
    TickSummary {
        count,
        p50_ms: 1.0,
        p95_ms: 1.0,
        p99_ms,
        max_ms: p99_ms,
        over_budget: 0,
    }
}

#[test]
fn degraded_thresholds_are_the_documented_ones() {
    assert!(evaluate(&summary(1200, 49.9), 50.0, 0, None).is_empty());
    assert_eq!(
        evaluate(&summary(1200, 50.0), 50.0, 0, None),
        vec![HealthReason::TickP99OverBudget]
    );
    // A cold start with a slow first map load is not a verdict yet.
    assert!(evaluate(&summary(MIN_WINDOW_TICKS - 1, 400.0), 50.0, 0, None).is_empty());
    assert_eq!(
        evaluate(&summary(MIN_WINDOW_TICKS, 400.0), 50.0, 0, None),
        vec![HealthReason::TickP99OverBudget]
    );
    assert_eq!(
        evaluate(&summary(10, 1.0), 50.0, 1, None),
        vec![HealthReason::OutboundDrops]
    );
    assert_eq!(
        evaluate(&summary(1200, 80.0), 50.0, 2, None),
        vec![HealthReason::TickP99OverBudget, HealthReason::OutboundDrops]
    );
    // Skipped ticks: 19 Hz is the floor at a 50 ms budget.
    assert!(evaluate(&summary(1200, 1.0), 50.0, 0, Some(19.0)).is_empty());
    assert_eq!(
        evaluate(&summary(1200, 1.0), 50.0, 0, Some(18.9)),
        vec![HealthReason::TickRateLow]
    );
    assert_eq!(
        evaluate(&summary(1200, 80.0), 50.0, 1, Some(10.0)),
        vec![
            HealthReason::TickP99OverBudget,
            HealthReason::TickRateLow,
            HealthReason::OutboundDrops
        ]
    );
    assert!(Health::from_reasons(Vec::new()).is_ok());
    assert!(!Health::from_reasons(vec![HealthReason::Stale]).is_ok());
}

#[test]
fn tick_rate_waits_for_thirty_seconds_then_follows_the_window() {
    let start = Instant::now();
    let mut history = VecDeque::from([(start, 0u64)]);
    push_sample(&mut history, start + Duration::from_secs(29), 580);
    assert_eq!(tick_rate(&history), None);
    push_sample(&mut history, start + Duration::from_secs(30), 600);
    assert_eq!(tick_rate(&history), Some(20.0));
    // Ninety seconds on, a slow final minute shows through.
    for second in 31..=120u64 {
        let ticks = if second <= 60 {
            second * 20
        } else {
            1200 + (second - 60) * 15
        };
        push_sample(&mut history, start + Duration::from_secs(second), ticks);
    }
    let rate = tick_rate(&history).unwrap();
    assert!((rate - 15.0).abs() < 0.2, "{rate}");
    assert_eq!(tick_rate(&VecDeque::new()), None);

    // The tracker reports it and degrades on it.
    let mut tracker = StatusTracker::new(Arc::default(), BUDGET);
    let now = Instant::now();
    for i in 0..400u64 {
        tracker.record_tick(now + Duration::from_millis(i * 100), ms(1));
    }
    tracker.refresh(now + Duration::from_secs(40), &[]);
    assert_eq!(
        tracker.health().unwrap().reasons,
        vec![HealthReason::TickRateLow]
    );
    let mut live = LiveStatus::default();
    tracker.apply(&mut live, now + Duration::from_secs(40));
    let rate = live.ops.unwrap().tick.rate_hz.unwrap();
    assert!(rate > 9.0 && rate < 10.1, "{rate}");
}

#[test]
fn traffic_counts_per_session_and_in_total() {
    let totals = Arc::new(TrafficCounters::default());
    let agent = ClientTraffic::new(Role::Agent, Arc::clone(&totals));
    let watcher = ClientTraffic::new(Role::Spectator, Arc::clone(&totals));
    agent.sent(100);
    agent.sent(50);
    agent.received(20);
    watcher.sent(300);
    watcher.received(8);
    assert_eq!(
        agent.snapshot(),
        Counters {
            out_bytes: 150,
            out_msgs: 2,
            in_bytes: 20,
            in_msgs: 1
        }
    );
    assert_eq!(watcher.role(), Role::Spectator);
    drop(watcher);
    // Totals survive a closed session.
    assert_eq!(
        totals.snapshot(),
        Counters {
            out_bytes: 450,
            out_msgs: 3,
            in_bytes: 28,
            in_msgs: 2
        }
    );
    let zero = Counters::default();
    assert_eq!(
        totals.snapshot().per_second_since(&zero, 0.0),
        Rates::default()
    );
    let rates = totals.snapshot().per_second_since(&zero, 2.0);
    assert_eq!((rates.out_bytes, rates.out_msgs), (225.0, 1.5));
    assert_eq!((rates.in_bytes, rates.in_msgs), (14.0, 1.0));
}

#[test]
fn rates_use_a_rolling_window_baseline() {
    let start = Instant::now();
    let mut history = VecDeque::from([(start, Counters::default())]);
    for second in 1..=120u64 {
        let counters = Counters {
            out_bytes: second * 1000,
            ..Counters::default()
        };
        push_sample(&mut history, start + Duration::from_secs(second), counters);
        assert!(history.len() <= 62, "{}", history.len());
    }
    let baseline = history.front().unwrap().0;
    let span = (start + Duration::from_secs(120)).duration_since(baseline);
    assert!(
        span >= WINDOW && span < WINDOW + Duration::from_secs(2),
        "{span:?}"
    );
    assert!((history_rate(&history).out_bytes - 1000.0).abs() < 1e-9);
    assert_eq!(history_rate(&VecDeque::new()), Rates::default());
}

#[test]
fn tracker_reports_roles_rates_and_health_transitions() {
    let totals = Arc::new(TrafficCounters::default());
    let mut tracker = StatusTracker::new(Arc::clone(&totals), BUDGET);
    let agent = ClientTraffic::new(Role::Agent, Arc::clone(&totals));
    let human = ClientTraffic::new(Role::Human, Arc::clone(&totals));
    let watcher = ClientTraffic::new(Role::Spectator, Arc::clone(&totals));
    let ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let now = Instant::now() + Duration::from_secs(2);
    assert!(tracker.due(now));
    assert!(tracker.health().is_none());
    for i in 0..200u64 {
        tracker.record_tick(now + ms(i), ms(3));
    }
    agent.sent(4000);
    watcher.sent(8000);
    human.received(100);
    let samples = [
        ClientSample {
            id: ids[2],
            traffic: &watcher,
            queue_depth: 4,
        },
        ClientSample {
            id: ids[0],
            traffic: &agent,
            queue_depth: 0,
        },
        ClientSample {
            id: ids[1],
            traffic: &human,
            queue_depth: 1,
        },
    ];
    let at = now + ms(300);
    tracker.refresh(at, &samples);
    assert!(!tracker.due(at + ms(999)));
    assert!(tracker.due(at + REFRESH_EVERY));
    let mut live = LiveStatus::default();
    tracker.apply(&mut live, at + ms(20));
    let health = live.health.clone().unwrap();
    assert!(health.is_ok(), "{health:?}");
    let ops = live.ops.clone().unwrap();
    assert_eq!(ops.version, OPS_VERSION);
    assert_eq!(ops.tick.scope, TICK_SCOPE);
    assert_eq!(ops.tick.window_s, 60);
    assert_eq!(ops.tick.budget_ms, 50.0);
    assert_eq!(ops.tick.window.count, 200);
    assert_eq!(ops.tick.lifetime.count, 200);
    assert!(ops.tick.window.p99_ms >= 3.0 && ops.tick.window.p99_ms < 3.2);
    assert_eq!(
        ops.connections,
        RoleCounts {
            total: 3,
            spectators: 1,
            humans: 1,
            agents: 1
        }
    );
    assert_eq!(ops.traffic.out_bytes, 12_000);
    assert_eq!(ops.traffic.in_bytes, 100);
    assert!(ops.traffic.out_bytes_per_s > 0.0);
    assert!(
        ops.traffic.per_client_out_bytes_per_s_max >= ops.traffic.per_client_out_bytes_per_s_mean
    );
    assert!(ops.process.uptime_s > 0.0);
    let clients = ops.clients.unwrap();
    let roles: Vec<Role> = clients.iter().map(|client| client.role).collect();
    assert_eq!(roles, vec![Role::Human, Role::Agent, Role::Spectator]);
    assert_eq!(clients[2].out_bytes, 8000);
    assert_eq!(clients[2].queue_depth, 4);
    assert!(clients[2].out_bytes_per_s > clients[1].out_bytes_per_s);

    // Slow ticks and a dropped reader degrade; the next clean window recovers.
    for i in 0..200u64 {
        tracker.record_tick(at + ms(1000 + i), ms(80));
    }
    tracker.record_overflows(at + ms(1300), 1);
    tracker.refresh(at + ms(1400), &samples[..1]);
    let degraded = tracker.health().unwrap().clone();
    assert_eq!(
        degraded.reasons,
        vec![HealthReason::TickP99OverBudget, HealthReason::OutboundDrops]
    );
    // A change of reasons while degraded is logged again, not a panic.
    let later = at + Duration::from_secs(62);
    for i in 0..200u64 {
        tracker.record_tick(later + ms(i), ms(90));
    }
    tracker.refresh(later + ms(300), &[]);
    assert_eq!(
        tracker.health().unwrap().reasons,
        vec![HealthReason::TickP99OverBudget, HealthReason::TickRateLow]
    );
    // A full minute at 20 Hz with fast ticks recovers every rule.
    for i in 0..1400u64 {
        let at = later + Duration::from_secs(10) + ms(i * 50);
        tracker.record_tick(at, ms(1));
        if i == 100 {
            tracker.refresh(at, &[]);
        }
    }
    let recovered = later + Duration::from_secs(80);
    tracker.refresh(recovered, &[]);
    assert!(tracker.health().unwrap().is_ok(), "{:?}", tracker.health());
    let mut live = LiveStatus::default();
    tracker.apply(&mut live, recovered + ms(1));
    let ops = live.ops.unwrap();
    let rate = ops.tick.rate_hz.unwrap();
    assert!((rate - 20.0).abs() < 0.2, "{rate}");
    assert_eq!(ops.tick.lifetime.count, 2000);
    assert_eq!(ops.tick.lifetime.over_budget, 400);
    assert_eq!(ops.traffic.queue_overflows_total, 1);
    assert_eq!(ops.traffic.queue_overflows_window, 0);
    assert_eq!(ops.connections.total, 0);
    assert_eq!(ops.clients.unwrap().len(), 0);
}

fn populated_status(clients: usize) -> LiveStatus {
    let totals = Arc::new(TrafficCounters::default());
    let mut tracker = StatusTracker::new(Arc::clone(&totals), BUDGET);
    let traffic: Vec<Arc<ClientTraffic>> = (0..clients)
        .map(|i| {
            let role = [Role::Agent, Role::Spectator, Role::Human][i % 3];
            let client = ClientTraffic::new(role, Arc::clone(&totals));
            client.sent(u32::MAX as usize);
            client.received(123_456);
            client
        })
        .collect();
    let samples: Vec<ClientSample<'_>> = traffic
        .iter()
        .map(|traffic| ClientSample {
            id: Uuid::new_v4(),
            traffic,
            queue_depth: 63,
        })
        .collect();
    let now = Instant::now();
    for i in 0..1200u64 {
        tracker.record_tick(now + ms(i), Duration::from_micros(1234 + i));
    }
    tracker.refresh(now + ms(1300), &samples);
    let mut live = LiveStatus {
        map: "Recall Notice".into(),
        kind: "campaign".into(),
        tick: u64::from(u32::MAX),
        round: 999,
        fighters: 64,
        humans: 16,
        agents: 16,
        bots: 32,
        connections: clients,
        ..LiveStatus::default()
    };
    tracker.apply(&mut live, now + ms(1301));
    live
}

#[test]
fn plain_status_stays_small_and_keeps_schema_two() {
    let live = populated_status(64);
    let served = served_status(&live, false, process_uptime());
    let body = serde_json::to_string(&served).unwrap();
    // The v0.37.0 client reads at most 4096 bytes.
    assert!(body.len() < 2048, "{} bytes: {body}", body.len());
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["schema_version"], 2);
    for key in [
        "kind",
        "map",
        "round",
        "tick",
        "fighters",
        "humans",
        "agents",
        "bots",
        "connections",
    ] {
        assert!(json.get(key).is_some(), "{key}");
    }
    assert_eq!(json["health"]["status"], "ok");
    assert!(json["health"]["reasons"].as_array().unwrap().is_empty());
    let ops = &json["ops"];
    assert_eq!(ops["version"], 1);
    assert!(ops.get("clients").is_none());
    for key in [
        "build",
        "process",
        "tick",
        "connections",
        "traffic",
        "night",
        "rewind",
    ] {
        assert!(ops.get(key).is_some(), "{key}");
    }
    assert_eq!(ops["rewind"]["accepted"], 0);
    assert_eq!(ops["rewind"]["clamped"], 0);
    assert_eq!(ops["night"]["rounds_finished"], 0);
    assert_eq!(ops["night"]["peak_humans"], 0);
    assert_eq!(ops["night"]["peak_fighters"], 0);
    for key in [
        "p50_ms",
        "p95_ms",
        "p99_ms",
        "max_ms",
        "over_budget",
        "count",
    ] {
        assert!(ops["tick"]["window"].get(key).is_some(), "{key}");
        assert!(ops["tick"]["lifetime"].get(key).is_some(), "{key}");
    }
    assert_eq!(ops["connections"]["total"], 64);
    assert!(ops["process"]["started_unix_s"].as_u64().unwrap() > 1_600_000_000);
    // The detailed view lists every session and still names nobody.
    let detailed = serde_json::to_string(&served_status(&live, true, process_uptime())).unwrap();
    let json: serde_json::Value = serde_json::from_str(&detailed).unwrap();
    let clients = json["ops"]["clients"].as_array().unwrap();
    assert_eq!(clients.len(), 64);
    assert_eq!(
        clients[0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>(),
        [
            "connected_s",
            "in_bytes",
            "in_bytes_per_s",
            "in_msgs_per_s",
            "out_bytes",
            "out_bytes_per_s",
            "out_msgs_per_s",
            "queue_depth",
            "role"
        ]
    );
    for forbidden in [
        "127.0.0.1",
        "peer",
        "addr",
        "name",
        "ticket",
        "token",
        "id\"",
    ] {
        assert!(!detailed.contains(forbidden), "{forbidden}");
    }
    // A reader that only knows schema 2 still parses it.
    let round_trip: LiveStatus = serde_json::from_str(&detailed).unwrap();
    assert_eq!(round_trip.fighters, 64);
    let old: LiveStatus = serde_json::from_str(
        r#"{"schema_version":2,"kind":"arena","map":"Arena Duel","round":1,"tick":5,"fighters":4,"humans":0,"agents":0,"bots":4,"connections":1}"#,
    )
    .unwrap();
    assert!(old.health.is_none() && old.ops.is_none());
    assert!(!serde_json::to_string(&old).unwrap().contains("ops"));
}

#[test]
fn an_older_ops_block_without_night_reads_as_zeros() {
    let ops: OpsStatus = serde_json::from_str(
        r#"{"version":1,"build":{"crate_version":"0","release":null,"commit":"unknown"},"process":{"started_unix_s":1,"uptime_s":0.0},"tick":{"budget_ms":50.0,"scope":"tick_handler","window_s":60,"rate_hz":null,"window":{"count":0,"p50_ms":0.0,"p95_ms":0.0,"p99_ms":0.0,"max_ms":0.0,"over_budget":0},"lifetime":{"count":0,"p50_ms":0.0,"p95_ms":0.0,"p99_ms":0.0,"max_ms":0.0,"over_budget":0}},"connections":{"total":0,"spectators":0,"humans":0,"agents":0},"traffic":{"window_s":60,"out_bytes_per_s":0.0,"in_bytes_per_s":0.0,"out_msgs_per_s":0.0,"in_msgs_per_s":0.0,"per_client_out_bytes_per_s_mean":0.0,"per_client_out_bytes_per_s_max":0.0,"out_bytes":0,"in_bytes":0,"out_msgs":0,"in_msgs":0,"queue_overflows_window":0,"queue_overflows_total":0}}"#,
    )
    .unwrap();
    assert_eq!(ops.version, 1);
    assert_eq!(ops.night, NightTotals::default());
}

#[test]
fn a_snapshot_the_tick_loop_stopped_refreshing_is_stale() {
    let live = populated_status(2);
    let taken = Duration::from_secs_f64(live.ops.as_ref().unwrap().process.uptime_s);
    let fresh = served_status(&live, false, taken + Duration::from_millis(1500));
    assert!(fresh.health.unwrap().is_ok());
    let stale = served_status(&live, true, taken + Duration::from_secs(5));
    let health = stale.health.unwrap();
    assert_eq!(health.status, HealthState::Degraded);
    assert_eq!(health.reasons, vec![HealthReason::Stale]);
    assert_eq!(stale.ops.unwrap().clients.unwrap().len(), 2);
    // Stale is added once, and a missing health block is created.
    let mut no_health = live.clone();
    no_health.health = None;
    let served = served_status(&no_health, false, taken + Duration::from_secs(9));
    let again = served_status(&served, false, taken + Duration::from_secs(9));
    assert_eq!(again.health.unwrap().reasons, vec![HealthReason::Stale]);
    // Without an operator block there is nothing to judge.
    let bare = LiveStatus::default();
    assert_eq!(served_status(&bare, true, Duration::from_secs(99)), bare);
}

#[test]
fn only_an_explicit_clients_query_adds_the_list() {
    assert!(wants_clients(
        b"GET /status?clients=1 HTTP/1.1\r\nHost: x\r\n\r\n"
    ));
    assert!(wants_clients(b"GET /status?x=2&clients HTTP/1.1\r\n"));
    assert!(wants_clients(b"GET /status?clients=true HTTP/1.1"));
    assert!(!wants_clients(b"GET /status HTTP/1.1\r\n"));
    assert!(!wants_clients(b"GET /status?clients=0 HTTP/1.1\r\n"));
    assert!(!wants_clients(b"GET /status?clientsx=1 HTTP/1.1\r\n"));
    assert!(!wants_clients(b"GET /other?clients=1 HTTP/1.1\r\n"));
    assert!(!wants_clients(b"GET"));
    assert!(!wants_clients(b""));
    let loopback: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let mapped: std::net::IpAddr = "::ffff:127.0.0.1".parse().unwrap();
    let v6_loop: std::net::IpAddr = "::1".parse().unwrap();
    let lan: std::net::IpAddr = "192.168.44.46".parse().unwrap();
    let mapped_lan: std::net::IpAddr = "::ffff:192.168.44.46".parse().unwrap();
    let ask = b"GET /status?clients=1 HTTP/1.1\r\n";
    assert!(status_client_list(loopback, ask));
    assert!(status_client_list(mapped, ask));
    assert!(status_client_list(v6_loop, ask));
    assert!(!status_client_list(lan, ask));
    assert!(!status_client_list(mapped_lan, ask));
    assert!(!status_client_list(loopback, b"GET /status HTTP/1.1\r\n"));
}

#[test]
fn process_clock_is_fixed_once() {
    mark_process_start();
    let first = process_info(Instant::now());
    mark_process_start();
    let second = process_info(Instant::now());
    assert_eq!(first.started_unix_s, second.started_unix_s);
    assert!(second.uptime_s >= first.uptime_s);
    assert!(process_uptime() > Duration::ZERO || first.uptime_s == 0.0);
}

async fn http_status(address: std::net::SocketAddr, path: &str) -> LiveStatus {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tcp = tokio::net::TcpStream::connect(address).await.unwrap();
    tcp.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), tcp.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let text = String::from_utf8(response).unwrap();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    serde_json::from_str(text.split("\r\n\r\n").nth(1).unwrap()).unwrap()
}

#[tokio::test]
async fn a_live_server_reports_ticks_traffic_and_roles_on_status() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(crate::run::run_server(
        crate::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 2,
            status_every_s: 0,
            ..crate::run::ServerOptions::default()
        },
        async move {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
    ));
    let address = tokio::time::timeout(Duration::from_secs(30), ready_rx)
        .await
        .unwrap()
        .unwrap();
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{address}"))
        .await
        .unwrap();
    let hello = format!(
        r#"{{"type":"hello","role":"spectator","name":"Probe","gameplay_version":{},"geometry_version":{}}}"#,
        crate::protocol::GAMEPLAY_VERSION,
        crate::protocol::GEOMETRY_VERSION
    );
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    let mut received = 0usize;
    let mut snapshots = 0;
    while snapshots < 30 {
        let frame = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(text) = frame {
            received += text.len();
            // A world arrives whole or as a delta.
            snapshots += usize::from(text.contains("\"type\":\"snapshot"));
        }
    }
    // Past one refresh, so the operator block has seen this session.
    tokio::time::sleep(REFRESH_EVERY + Duration::from_millis(200)).await;
    let plain = http_status(address, "/status").await;
    assert_eq!(plain.schema_version, 2);
    assert_eq!(plain.bots, 2);
    assert_eq!(plain.connections, 1);
    let ops = plain.ops.expect("operator block");
    assert!(ops.clients.is_none());
    assert!(plain.health.is_some());
    assert_eq!(ops.connections.spectators, 1);
    assert_eq!(ops.connections.total, 1);
    assert!(ops.tick.lifetime.count >= 30, "{:?}", ops.tick);
    assert!(ops.tick.window.p99_ms > 0.0);
    assert!(ops.tick.window.max_ms >= ops.tick.window.p99_ms);
    assert!(ops.tick.window.p99_ms >= ops.tick.window.p50_ms);
    // The hello, plus the 8-byte pong to each once-a-second ping the client
    // read past while it took its snapshots.
    assert!(ops.traffic.in_msgs >= 1, "{:?}", ops.traffic);
    assert_eq!(
        ops.traffic.in_bytes,
        hello.len() as u64 + 8 * (ops.traffic.in_msgs - 1)
    );
    assert!(
        ops.traffic.out_bytes >= received as u64 / 2,
        "{:?}",
        ops.traffic
    );
    assert!(ops.traffic.out_bytes_per_s > 0.0);
    assert!(ops.process.uptime_s > 0.0);
    let detailed = http_status(address, "/status?clients=1").await;
    let clients = detailed.ops.unwrap().clients.expect("client list");
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].role, Role::Spectator);
    // The hello and whole 8-byte pongs, nothing else.
    let pongs = clients[0].in_bytes.checked_sub(hello.len() as u64).unwrap();
    assert_eq!(pongs % 8, 0, "{:?}", clients[0]);
    assert!(clients[0].out_bytes > 0 && clients[0].out_bytes_per_s > 0.0);
    drop(socket);
    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn a_measured_live_server_sends_every_watcher_one_shared_payload() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    let metrics = Arc::new(std::sync::Mutex::new(crate::run::RunMetrics::default()));
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(crate::run::run_server_with_metrics(
        crate::run::ServerOptions {
            bind: "127.0.0.1:0".into(),
            bots: 2,
            status_every_s: 0,
            ..crate::run::ServerOptions::default()
        },
        async move {
            let _ = stop_rx.await;
        },
        Some(ready_tx),
        Arc::clone(&metrics),
    ));
    let address = tokio::time::timeout(Duration::from_secs(30), ready_rx)
        .await
        .unwrap()
        .unwrap();
    let hello = format!(
        r#"{{"type":"hello","role":"spectator","name":"Probe","gameplay_version":{},"geometry_version":{}}}"#,
        crate::protocol::GAMEPLAY_VERSION,
        crate::protocol::GEOMETRY_VERSION
    );
    let mut sockets = Vec::new();
    for _ in 0..2 {
        let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{address}"))
            .await
            .unwrap();
        socket
            .send(Message::Text(hello.clone().into()))
            .await
            .unwrap();
        sockets.push(socket);
    }
    // Snapshot text by tick, per watcher: what came on the wire and the world
    // it rebuilds.
    let mut seen = vec![std::collections::BTreeMap::<u64, (String, String)>::new(); 2];
    for (socket, seen) in sockets.iter_mut().zip(&mut seen) {
        let mut frames = crate::protocol::WorldReader::new();
        while seen.len() < 30 {
            let frame = tokio::time::timeout(Duration::from_secs(5), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let Message::Text(text) = frame else { continue };
            let message = frames.read(&text).unwrap();
            if let crate::protocol::ServerMessage::Snapshot(snapshot) = &message {
                let world = serde_json::to_string(&message).unwrap();
                seen.insert(snapshot.tick, (text.to_string(), world));
            }
        }
    }
    let common: Vec<u64> = seen[0]
        .keys()
        .filter(|tick| seen[1].contains_key(tick))
        .copied()
        .collect();
    assert!(common.len() >= 10, "{common:?}");
    for tick in &common {
        assert_eq!(seen[0][tick].1, seen[1][tick].1, "tick {tick} differs");
    }
    // A world either watcher took as a delta is the one shared delta: the
    // bytes match. (A first world, or one that replaced an unsent world while
    // the other watcher was being read, goes whole.)
    let delta = |text: &str| text.contains(r#""type":"snapshot_delta""#);
    let both: Vec<&u64> = common
        .iter()
        .filter(|tick| delta(&seen[0][*tick].0) && delta(&seen[1][*tick].0))
        .collect();
    assert!(both.len() >= 5, "{both:?}");
    for tick in both {
        assert_eq!(seen[0][tick].0, seen[1][tick].0, "tick {tick} bytes differ");
    }
    {
        let metrics = metrics.lock().unwrap();
        let report = metrics.report();
        assert!(report.writer.shared_frames >= 60, "{:?}", report.writer);
        // Worlds after the first go as deltas, and a delta is smaller.
        assert!(report.writer.delta_frames >= 20, "{:?}", report.writer);
        assert!(report.writer.delta_bytes < report.writer.shared_bytes);
        // Each writer encodes its own geometry; none re-encodes a broadcast.
        assert!(
            report.writer.encodes < report.writer.shared_frames / 4,
            "{:?}",
            report.writer
        );
        assert!(report.broadcast_encode_ms.count >= 30);
        // Every served tick is timed whole and against its deadline.
        assert_eq!(report.tick_ms.count, report.session_ms.count);
        assert_eq!(report.late_ms.count, report.session_ms.count);
        assert!(report.tick_ms.max >= report.session_ms.max);
        let starts: std::collections::BTreeMap<u64, Instant> = metrics.tick_starts().collect();
        assert!(common.iter().all(|tick| starts.contains_key(tick)));
    }
    metrics.lock().unwrap().reset();
    {
        let metrics = metrics.lock().unwrap();
        let report = metrics.report();
        assert!(report.writer.shared_frames <= 8, "{:?}", report.writer);
        assert!(report.broadcast_encode_ms.count <= 2);
        assert!(metrics.tick_starts().count() <= 2);
    }
    drop(sockets);
    let _ = stop_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[test]
fn a_pong_times_the_round_trip_and_junk_is_ignored() {
    let traffic = ClientTraffic::new(Role::Human, Arc::default());
    assert_eq!(traffic.ping_ms(), None, "no reading before a pong");
    traffic.pong(&[1, 2, 3]);
    assert_eq!(traffic.ping_ms(), None, "a payload that is not ours");
    traffic.pong(&u64::MAX.to_be_bytes());
    assert_eq!(traffic.ping_ms(), None, "a ping from the future");
    let payload = traffic.ping_payload();
    std::thread::sleep(Duration::from_millis(20));
    traffic.pong(&payload);
    let first = traffic.ping_ms().expect("a reading");
    assert!((20..500).contains(&first), "{first}");
    // Unsolicited or replayed pongs are ignored and cannot spoof ping_ms.
    traffic.pong(&0u64.to_be_bytes());
    traffic.pong(&payload);
    assert_eq!(traffic.ping_ms(), Some(first));
    // A second real ping updates the smoothed reading.
    let second = traffic.ping_payload();
    std::thread::sleep(Duration::from_millis(35));
    traffic.pong(&second);
    let smoothed = traffic.ping_ms().unwrap();
    assert!((20..500).contains(&smoothed), "{smoothed}");
    // Issuing more than MAX_PENDING_PINGS without answers stays bounded and drops old tokens.
    let oldest = traffic.ping_payload();
    for _ in 0..MAX_PENDING_PINGS {
        let _ = traffic.ping_payload();
    }
    let before = traffic.ping_ms();
    traffic.pong(&oldest);
    assert_eq!(traffic.ping_ms(), before);
    let stalled = ClientTraffic::new(Role::Agent, Arc::default());
    stalled
        .rtt_us
        .store(u32::MAX - 1, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(stalled.ping_ms(), Some(MAX_PING_MS));
}

#[test]
fn an_unanswered_ping_ages_until_that_ping_or_a_later_one_is_answered() {
    let traffic = ClientTraffic::new(Role::Spectator, Arc::default());
    assert_eq!(traffic.read_behind(), None, "no ping out yet");
    let first = traffic.ping_payload();
    std::thread::sleep(Duration::from_millis(20));
    let second = traffic.ping_payload();
    // The oldest ping out is the one that ages.
    let behind = traffic.read_behind().expect("a ping awaits its answer");
    assert!(behind >= Duration::from_millis(20), "{behind:?}");
    // Junk and a ping from the future answer nothing.
    traffic.pong(&[1, 2, 3]);
    traffic.pong(&u64::MAX.to_be_bytes());
    assert!(traffic.read_behind().is_some());
    // The later answer means everything before it was read.
    traffic.pong(&second);
    assert_eq!(traffic.read_behind(), None);
    // A late answer to the first ping does not start a new wait.
    traffic.pong(&first);
    assert_eq!(traffic.read_behind(), None);
    let third = traffic.ping_payload();
    assert!(traffic.read_behind().is_some());
    traffic.pong(&third);
    assert_eq!(traffic.read_behind(), None);
}
