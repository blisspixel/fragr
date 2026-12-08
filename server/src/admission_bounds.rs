//! Connection admission that runs before a socket can wait or take a game slot.
//! Loopback keeps room for the desktop client, playtests, and soak.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use uuid::Uuid;

const PRECLASS_NORMAL: usize = 4;
const PRECLASS_LOOPBACK: usize = 32;
const ACCEPTS_PER_SEC_NORMAL: f32 = 8.0;
const ACCEPT_BURST_NORMAL: f32 = 16.0;
const ACCEPTS_PER_SEC_LOOPBACK: f32 = 64.0;
const ACCEPT_BURST_LOOPBACK: f32 = 64.0;
const STATUS_NORMAL: usize = 2;
const STATUS_LOOPBACK: usize = 8;
const SPECTATOR_GLOBAL: usize = 16;
const SPECTATOR_NORMAL: usize = 4;
const SPECTATOR_LOOPBACK: usize = 8;
const PAWN_GLOBAL: usize = 96;
const PAWN_NORMAL: usize = 40;
const PAWN_LOOPBACK: usize = 64;
const JOINS_PER_WINDOW_NORMAL: usize = 4;
const JOINS_PER_WINDOW_LOOPBACK: usize = 30;
const JOIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
const BOARD_SESSION_PER_SEC: usize = 8 * 1024;
const BOARD_ADDRESS_PER_SEC: usize = 16 * 1024;
/// Upper bound on distinct address buckets tracked in memory by admission gates.
const MAX_TRACKED_KEYS: usize = 4096;
/// Minimum interval between full-map idle sweeps unless the table hits its cap.
const PRUNE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

pub fn is_loopback(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(address) => address.is_loopback(),
        IpAddr::V6(address) => address.is_loopback(),
    }
}

/// Normalize an address for per-client rate limiting and caps.
/// IPv4-mapped IPv6 addresses canonicalize to IPv4, loopback keeps its address,
/// and non-loopback IPv6 addresses collapse to their `/64` network prefix so a
/// single IPv6 allocation cannot bypass per-IP caps across distinct `/128`s.
pub fn rate_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) if v6.is_loopback() => IpAddr::V6(v6),
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            IpAddr::V6(std::net::Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
    }
}

#[derive(Debug)]
struct Bucket {
    level: f32,
    updated: Instant,
}

impl Bucket {
    fn allow(&mut self, now: Instant, per_sec: f32, burst: f32) -> bool {
        let elapsed = now.saturating_duration_since(self.updated).as_secs_f32();
        self.level = (self.level + elapsed * per_sec).min(burst);
        self.updated = now;
        if self.level >= 1.0 {
            self.level -= 1.0;
            true
        } else {
            false
        }
    }

    /// True when this record is the same as an address that was never seen.
    /// The wait is a full refill from empty. A shorter wait would throw away
    /// a drained bucket and hand that address a new burst.
    fn idle(&self, now: Instant, ip: IpAddr) -> bool {
        let (per_sec, burst) = accept_rate(ip);
        now.saturating_duration_since(self.updated)
            >= std::time::Duration::from_secs_f32(burst / per_sec)
    }
}

fn accept_rate(ip: IpAddr) -> (f32, f32) {
    if is_loopback(ip) {
        (ACCEPTS_PER_SEC_LOOPBACK, ACCEPT_BURST_LOOPBACK)
    } else {
        (ACCEPTS_PER_SEC_NORMAL, ACCEPT_BURST_NORMAL)
    }
}

#[derive(Debug)]
struct PreclassInner {
    held: HashMap<IpAddr, usize>,
    status: HashMap<IpAddr, usize>,
    accepts: HashMap<IpAddr, Bucket>,
    last_prune: Option<Instant>,
}

#[derive(Clone)]
pub struct PreclassGate {
    inner: Arc<Mutex<PreclassInner>>,
}

pub struct PreclassPermit {
    ip: IpAddr,
    gate: PreclassGate,
}

impl Drop for PreclassPermit {
    fn drop(&mut self) {
        let mut inner = self.gate.lock();
        if let Some(count) = inner.held.get_mut(&self.ip) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                inner.held.remove(&self.ip);
            }
        }
    }
}

pub struct StatusPermit {
    ip: IpAddr,
    gate: PreclassGate,
}

impl Drop for StatusPermit {
    fn drop(&mut self) {
        let mut inner = self.gate.lock();
        if let Some(count) = inner.status.get_mut(&self.ip) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                inner.status.remove(&self.ip);
            }
        }
    }
}

impl PreclassGate {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(PreclassInner {
                held: HashMap::new(),
                status: HashMap::new(),
                accepts: HashMap::new(),
                last_prune: None,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PreclassInner> {
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Fail immediately. This does not wait for the status classification budget.
    pub fn try_acquire(&self, ip: IpAddr, now: Instant) -> Result<PreclassPermit, &'static str> {
        let ip = rate_key(ip);
        let mut inner = self.lock();
        let should_prune = inner.accepts.len() >= MAX_TRACKED_KEYS
            || inner
                .last_prune
                .is_none_or(|prev| now.saturating_duration_since(prev) >= PRUNE_INTERVAL);
        if should_prune {
            inner
                .accepts
                .retain(|seen, bucket| !bucket.idle(now, *seen));
            inner.last_prune = Some(now);
        }
        if !inner.accepts.contains_key(&ip) && inner.accepts.len() >= MAX_TRACKED_KEYS {
            return Err("accept_rate");
        }
        let (per_sec, burst) = accept_rate(ip);
        let bucket = inner.accepts.entry(ip).or_insert(Bucket {
            level: burst,
            updated: now,
        });
        if !bucket.allow(now, per_sec, burst) {
            return Err("accept_rate");
        }
        let cap = if is_loopback(ip) {
            PRECLASS_LOOPBACK
        } else {
            PRECLASS_NORMAL
        };
        let held = inner.held.entry(ip).or_insert(0);
        if *held >= cap {
            return Err("preclass_limit");
        }
        *held += 1;
        drop(inner);
        Ok(PreclassPermit {
            ip,
            gate: self.clone(),
        })
    }

    #[cfg(test)]
    fn tracked_accepts(&self) -> usize {
        self.lock().accepts.len()
    }

    pub fn try_status(&self, ip: IpAddr) -> Result<StatusPermit, &'static str> {
        let ip = rate_key(ip);
        let mut inner = self.lock();
        let cap = if is_loopback(ip) {
            STATUS_LOOPBACK
        } else {
            STATUS_NORMAL
        };
        let held = inner.status.entry(ip).or_insert(0);
        if *held >= cap {
            return Err("status_limit");
        }
        *held += 1;
        drop(inner);
        Ok(StatusPermit {
            ip,
            gate: self.clone(),
        })
    }
}

impl Default for PreclassGate {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
struct Seat {
    ip: IpAddr,
}

#[derive(Debug, Default)]
struct PopulationInner {
    pawns: HashMap<Uuid, Seat>,
    spectators: HashMap<Uuid, Seat>,
    joins: HashMap<IpAddr, VecDeque<Instant>>,
    last_prune: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct Population {
    inner: Arc<Mutex<PopulationInner>>,
}

impl Population {
    fn lock(&self) -> std::sync::MutexGuard<'_, PopulationInner> {
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn reserve_pawn(&self, player: Uuid, ip: IpAddr, now: Instant) -> Result<(), &'static str> {
        let ip = rate_key(ip);
        let mut inner = self.lock();
        if inner.pawns.contains_key(&player) {
            return Ok(());
        }
        if inner.pawns.len() >= PAWN_GLOBAL {
            return Err("pawn_limit");
        }
        let cap = if is_loopback(ip) {
            PAWN_LOOPBACK
        } else {
            PAWN_NORMAL
        };
        let mine = inner.pawns.values().filter(|seat| seat.ip == ip).count();
        if mine >= cap {
            return Err("pawn_address_limit");
        }
        let window = if is_loopback(ip) {
            JOINS_PER_WINDOW_LOOPBACK
        } else {
            JOINS_PER_WINDOW_NORMAL
        };
        let should_prune = inner.joins.len() >= MAX_TRACKED_KEYS
            || inner
                .last_prune
                .is_none_or(|prev| now.saturating_duration_since(prev) >= PRUNE_INTERVAL);
        if should_prune {
            inner.joins.retain(|_, recent| {
                while recent
                    .front()
                    .is_some_and(|at| now.saturating_duration_since(*at) > JOIN_WINDOW)
                {
                    recent.pop_front();
                }
                !recent.is_empty()
            });
            inner.last_prune = Some(now);
        }
        if !inner.joins.contains_key(&ip) && inner.joins.len() >= MAX_TRACKED_KEYS {
            return Err("join_rate");
        }
        let recent = inner.joins.entry(ip).or_default();
        while recent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) > JOIN_WINDOW)
        {
            recent.pop_front();
        }
        if recent.len() >= window {
            return Err("join_rate");
        }
        recent.push_back(now);
        inner.pawns.insert(player, Seat { ip });
        Ok(())
    }

    pub fn reserve_spectator(&self, client: Uuid, ip: IpAddr) -> Result<(), &'static str> {
        let ip = rate_key(ip);
        let mut inner = self.lock();
        if inner.spectators.contains_key(&client) {
            return Ok(());
        }
        if inner.spectators.len() >= SPECTATOR_GLOBAL {
            return Err("spectator_limit");
        }
        let cap = if is_loopback(ip) {
            SPECTATOR_LOOPBACK
        } else {
            SPECTATOR_NORMAL
        };
        let mine = inner
            .spectators
            .values()
            .filter(|seat| seat.ip == ip)
            .count();
        if mine >= cap {
            return Err("spectator_address_limit");
        }
        inner.spectators.insert(client, Seat { ip });
        Ok(())
    }

    pub fn release_pawn(&self, player: Uuid) {
        self.lock().pawns.remove(&player);
    }

    pub fn release_spectator(&self, client: Uuid) {
        self.lock().spectators.remove(&client);
    }

    pub fn contains_pawn(&self, player: Uuid) -> bool {
        self.lock().pawns.contains_key(&player)
    }

    pub fn contains_spectator(&self, client: Uuid) -> bool {
        self.lock().spectators.contains_key(&client)
    }

    pub fn pawn_count(&self) -> usize {
        self.lock().pawns.len()
    }

    #[cfg(test)]
    fn tracked_joins(&self) -> usize {
        self.lock().joins.len()
    }

    pub fn spectator_count(&self) -> usize {
        self.lock().spectators.len()
    }
}

/// Audience, browser origins, and the spectator-ticket switch.
/// The dedicated and local processes read this. The match loop does not.
pub struct ProcessPolicy {
    pub audience: Option<String>,
    pub origins: Vec<String>,
    pub spectator_tickets: bool,
}

pub fn process_policy(join_secret_set: bool) -> ProcessPolicy {
    let audience = std::env::var("LOCALEXCEPTION_JOIN_AUDIENCE")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let origins = std::env::var("LOCALEXCEPTION_ORIGIN_ALLOW")
        .ok()
        .map(|value| origin_allow_list(&value))
        .unwrap_or_default();
    let spectator_tickets = join_secret_set
        && matches!(
            std::env::var("LOCALEXCEPTION_SPECTATOR_TICKET")
                .ok()
                .as_deref(),
            Some("1")
        );
    ProcessPolicy {
        audience,
        origins,
        spectator_tickets,
    }
}

#[derive(Debug)]
pub struct ByteWindow {
    stamp: Instant,
    used: usize,
}

impl ByteWindow {
    fn take(&mut self, now: Instant, bytes: usize, cap: usize) -> bool {
        if now.saturating_duration_since(self.stamp) >= std::time::Duration::from_secs(1) {
            self.stamp = now;
            self.used = 0;
        }
        if self.used.saturating_add(bytes) > cap {
            return false;
        }
        self.used += bytes;
        true
    }
}

#[derive(Clone, Default)]
pub struct BoardBudget {
    addresses: Arc<Mutex<HashMap<IpAddr, ByteWindow>>>,
}

impl BoardBudget {
    pub fn allow(&self, ip: IpAddr, session: &mut ByteWindow, now: Instant, bytes: usize) -> bool {
        let ip = rate_key(ip);
        if bytes == 0 || bytes > BOARD_SESSION_PER_SEC {
            return false;
        }
        if !session.take(now, bytes, BOARD_SESSION_PER_SEC) {
            return false;
        }
        let mut addresses = self
            .addresses
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        addresses.retain(|_, window| {
            now.saturating_duration_since(window.stamp) < std::time::Duration::from_secs(1)
        });
        if !addresses.contains_key(&ip) && addresses.len() >= MAX_TRACKED_KEYS {
            session.used = session.used.saturating_sub(bytes);
            return false;
        }
        let window = addresses.entry(ip).or_insert(ByteWindow {
            stamp: now,
            used: 0,
        });
        if window.take(now, bytes, BOARD_ADDRESS_PER_SEC) {
            true
        } else {
            session.used = session.used.saturating_sub(bytes);
            false
        }
    }

    #[cfg(test)]
    fn tracked_addresses(&self) -> usize {
        self.addresses
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }
}

pub fn fresh_board_window(now: Instant) -> ByteWindow {
    ByteWindow {
        stamp: now,
        used: 0,
    }
}

/// Exact entries from `LOCALEXCEPTION_ORIGIN_ALLOW`. Empty rejects every present Origin.
pub fn origin_allow_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn origin_allowed(allow: &[String], origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(origin) => allow.iter().any(|entry| entry == origin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_address_does_not_consume_another_address() {
        let gate = PreclassGate::new();
        let now = Instant::now();
        let held: Vec<_> = (0..PRECLASS_NORMAL)
            .map(|_| {
                gate.try_acquire("203.0.113.5".parse().unwrap(), now)
                    .unwrap()
            })
            .collect();
        assert!(gate
            .try_acquire("203.0.113.5".parse().unwrap(), now)
            .is_err());
        assert!(gate
            .try_acquire("203.0.113.9".parse().unwrap(), now)
            .is_ok());
        drop(held);
        assert!(gate
            .try_acquire("203.0.113.5".parse().unwrap(), now)
            .is_ok());
    }

    #[test]
    fn loopback_preclass_keeps_playtest_headroom() {
        let gate = PreclassGate::new();
        let now = Instant::now();
        let held: Vec<_> = (0..PRECLASS_LOOPBACK)
            .map(|_| gate.try_acquire(IpAddr::from([127, 0, 0, 1]), now).unwrap())
            .collect();
        assert_eq!(held.len(), 32);
        assert!(gate
            .try_acquire(IpAddr::from([127, 0, 0, 1]), Instant::now())
            .is_err());
    }

    #[test]
    fn spectator_cap_still_leaves_a_participant_slot() {
        let population = Population::default();
        let ip: IpAddr = "198.51.100.4".parse().unwrap();
        for index in 0..SPECTATOR_NORMAL {
            population
                .reserve_spectator(Uuid::from_u128(index as u128 + 1), ip)
                .unwrap();
        }
        assert!(population
            .reserve_spectator(Uuid::from_u128(99), ip)
            .is_err());
        assert!(population
            .reserve_pawn(Uuid::from_u128(100), ip, Instant::now())
            .is_ok());
    }

    #[test]
    fn missing_origin_is_allowed_and_an_unknown_origin_is_not() {
        let allow = origin_allow_list("https://play.example");
        assert!(origin_allowed(&allow, None));
        assert!(origin_allowed(&allow, Some("https://play.example")));
        assert!(!origin_allowed(&allow, Some("https://other.example")));
        assert!(!origin_allowed(&[], Some("https://play.example")));
    }

    #[test]
    fn idle_accept_records_are_forgotten_and_a_drained_bucket_is_not() {
        let gate = PreclassGate::new();
        let now = Instant::now();
        let drained: IpAddr = "203.0.113.8".parse().unwrap();
        let other: IpAddr = "203.0.113.9".parse().unwrap();
        for _ in 0..ACCEPT_BURST_NORMAL as usize {
            drop(gate.try_acquire(drained, now).unwrap());
        }
        assert!(gate.try_acquire(drained, now).is_err());
        assert_eq!(gate.tracked_accepts(), 1);
        let second = now + std::time::Duration::from_secs(1);
        assert!(gate.try_acquire(drained, second).is_ok());
        assert_eq!(gate.tracked_accepts(), 1);
        let idle = second + std::time::Duration::from_secs(2);
        let loopback = IpAddr::from([127, 0, 0, 1]);
        assert!(gate.try_acquire(loopback, idle).is_ok());
        assert!(gate.try_acquire(other, idle).is_ok());
        assert_eq!(gate.tracked_accepts(), 2);
        let later = idle + std::time::Duration::from_secs(1);
        assert!(gate.try_acquire(other, later).is_ok());
        assert_eq!(gate.tracked_accepts(), 1);
    }

    #[test]
    fn join_windows_forget_an_address_after_the_window() {
        let population = Population::default();
        let now = Instant::now();
        let first: IpAddr = "203.0.113.10".parse().unwrap();
        let second: IpAddr = "203.0.113.11".parse().unwrap();
        population
            .reserve_pawn(Uuid::from_u128(1), first, now)
            .unwrap();
        assert_eq!(population.tracked_joins(), 1);
        let later = now + std::time::Duration::from_secs(11);
        population
            .reserve_pawn(Uuid::from_u128(2), second, later)
            .unwrap();
        assert_eq!(population.tracked_joins(), 1);
        for index in 0..JOINS_PER_WINDOW_NORMAL {
            population
                .reserve_pawn(Uuid::from_u128(1000 + index as u128), first, later)
                .unwrap();
        }
        assert!(population
            .reserve_pawn(Uuid::from_u128(2000), first, later)
            .is_err());
    }

    #[test]
    fn board_address_windows_forget_an_idle_address() {
        let budget = BoardBudget::default();
        let now = Instant::now();
        let first: IpAddr = "203.0.113.20".parse().unwrap();
        let second: IpAddr = "203.0.113.21".parse().unwrap();
        let mut session = fresh_board_window(now);
        assert!(budget.allow(first, &mut session, now, 8));
        assert!(!budget.allow(first, &mut session, now, BOARD_SESSION_PER_SEC));
        assert_eq!(budget.tracked_addresses(), 1);
        let later = now + std::time::Duration::from_secs(2);
        let mut other = fresh_board_window(later);
        assert!(budget.allow(second, &mut other, later, 8));
        assert_eq!(budget.tracked_addresses(), 1);
    }

    #[test]
    fn ipv6_addresses_in_same_slash_64_share_rate_limit_key() {
        let a: IpAddr = "2001:db8:abcd:1234::1".parse().unwrap();
        let b: IpAddr = "2001:db8:abcd:1234:ffff:eeee:dddd:2".parse().unwrap();
        let c: IpAddr = "2001:db8:abcd:1235::1".parse().unwrap();
        assert_eq!(rate_key(a), rate_key(b));
        assert_ne!(rate_key(a), rate_key(c));

        let gate = PreclassGate::new();
        let now = Instant::now();
        let mut held = Vec::new();
        for host in 1..=PRECLASS_NORMAL {
            let ip: IpAddr = format!("2001:db8:abcd:1234::{host:x}").parse().unwrap();
            held.push(gate.try_acquire(ip, now).unwrap());
        }
        // Distinct /128 inside the same /64 must hit the same per-address cap.
        let extra: IpAddr = "2001:db8:abcd:1234::9999".parse().unwrap();
        assert!(matches!(
            gate.try_acquire(extra, now),
            Err("preclass_limit")
        ));
        drop(held);
    }
}
