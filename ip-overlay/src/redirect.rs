//! What the overlay does with the game's traffic and maps: notes who it talks
//! to, and joins a host at the typed-in address.

use crate::settings::{self, log};
use crate::{lock, IN_MISSION, OVERRIDE};
use splinter_api_sdk::*;
use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

/// Destinations the game has sent to, with the time of the last send.
pub static PEERS: Mutex<BTreeMap<(Ipv4Addr, u16), Instant>> = Mutex::new(BTreeMap::new());

/// Senders the game has received from, with the time of the last packet and
/// whether it has been logged as silent.
pub static HEARD: Mutex<BTreeMap<(Ipv4Addr, u16), (Instant, bool)>> = Mutex::new(BTreeMap::new());

pub static CALLS: [AtomicU32; 4] =
    [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
const SEND_NAMES: [&str; 4] = ["sendto", "WSASendTo", "connect", "WSAConnect"];
const RECEIVE_NAMES: [&str; 3] = ["recvfrom", "WSARecvFrom", "WSAGetOverlappedResult"];

/// Ports co-op hosts listen on.
const HOST_PORTS: std::ops::Range<u16> = 9100..9200;

fn ip_of(e: Endpoint) -> Ipv4Addr {
    Ipv4Addr::from(e.ip)
}

/// Counts a call and remembers where it went.
fn note_peer(to: Option<Endpoint>, via: u32) {
    CALLS[via as usize].fetch_add(1, Relaxed);
    let Some(to) = to else { return };
    let ip = ip_of(to);
    // skip broadcast, multicast, loopback and empty destinations
    if ip.is_unspecified() || ip.is_loopback() || ip.octets()[0] >= 224 || ip.octets()[3] == 255 {
        return;
    }
    if lock(&PEERS).insert((ip, to.port), Instant::now()).is_none() {
        log(&format!("peer {ip} port {} ({})", to.port, SEND_NAMES[via as usize]));
    }
}

/// The host's address to use, as typed in game or set in ipoverlay.ini. 0 = none.
static JOIN_IP: AtomicU32 = AtomicU32::new(0);

pub fn join_ip() -> Option<Ipv4Addr> {
    Some(JOIN_IP.load(Relaxed)).filter(|&ip| ip != 0).map(Ipv4Addr::from)
}

/// Takes the saved address at startup.
pub fn load_join_ip() {
    JOIN_IP.store(settings::get().join_ip.map_or(0, u32::from), Relaxed);
}

/// The first of the ports co-op uses, as chosen. 0 = the game's own.
static PORT: AtomicU32 = AtomicU32::new(0);
/// The address of this PC to use. 0 = all of them.
static ADAPTER: AtomicU32 = AtomicU32::new(0);

/// The ports that can be chosen. SplinterAPI adds 10000 to them for itself.
pub const PORTS: std::ops::RangeInclusive<u16> = 1024..=22_668;

pub fn port() -> Option<u16> {
    Some(PORT.load(Relaxed) as u16).filter(|&p| p != 0)
}

pub fn adapter() -> Option<Ipv4Addr> {
    Some(ADAPTER.load(Relaxed)).filter(|&ip| ip != 0).map(Ipv4Addr::from)
}

/// An older SplinterAPI cannot bind elsewhere, so sends must not move either.
pub fn set_unavailable() {
    PORT.store(0, Relaxed);
    ADAPTER.store(0, Relaxed);
}

/// Takes the saved port and adapter at startup.
pub fn load_local() {
    let port = Some(settings::get().port).filter(|p| PORTS.contains(p));
    PORT.store(port.map_or(0, u32::from), Relaxed);
    ADAPTER.store(settings::get().adapter.map_or(0, u32::from), Relaxed);
}

pub fn set_port(port: Option<u16>) {
    let port = port.filter(|&p| p != HOST_PORTS.start);
    PORT.store(port.map_or(0, u32::from), Relaxed);
    settings::save("Port", port.map(|p| p.to_string()));
}

pub fn set_adapter(ip: Option<Ipv4Addr>) {
    ADAPTER.store(ip.map_or(0, u32::from), Relaxed);
    settings::save("Adapter", ip.map(|ip| ip.to_string()));
}

/// One of the game's co-op ports as it is on the network.
fn moved(game: u16, port: Option<u16>) -> u16 {
    match port {
        Some(first) if HOST_PORTS.contains(&game) => first + (game - HOST_PORTS.start),
        _ => game,
    }
}

/// The other way. Ports outside the chosen ones are left alone.
fn unmoved(wire: u16, port: Option<u16>) -> u16 {
    match port {
        Some(first) if wire >= first && wire - first < HOST_PORTS.len() as u16 => HOST_PORTS.start + (wire - first),
        _ => wire,
    }
}

/// Moves where a packet and its copy go to the chosen port.
fn to_port(to: Endpoint, mut decision: SendDecision, port: Option<u16>) -> SendDecision {
    if decision.flags & COPY != 0 {
        decision.copy.port = moved(decision.copy.port, port);
    }
    let mut target = if decision.flags & REPLACE != 0 { decision.replace } else { to };
    let wire = moved(target.port, port);
    if wire != target.port {
        target.port = wire;
        decision.replace = target;
        decision.flags |= REPLACE;
    }
    decision
}

/// Where a socket the game asks for at `local` is bound. `ours` says whether the
/// chosen adapter's address is one of this PC's now: binding another would fail.
fn local_address(local: Endpoint, adapter: Option<Ipv4Addr>, port: Option<u16>, ours: bool) -> Endpoint {
    let mut bound = local;
    if let Some(ip) = adapter.filter(|_| ours && ip_of(local).is_unspecified()) {
        bound.ip = ip.octets();
    }
    bound.port = moved(local.port, port);
    bound
}

/// The game is told only of the chosen adapter, so that others are asked to
/// join on it.
pub unsafe extern "system" fn on_address(ip: *const u8) -> u8 {
    let ip = Ipv4Addr::from(*(ip as *const [u8; 4]));
    let chosen = adapter().filter(|_| !crate::versus());
    let present = |a: Ipv4Addr| crate::info::adapters().iter().any(|(_, have)| *have == a);
    chosen.map_or(true, |a| ip == a || ip.is_loopback() || !present(a)) as u8
}

pub unsafe extern "system" fn on_bind(local: *mut Endpoint) {
    if crate::versus() {
        return;
    }
    let chosen = adapter();
    let ours = chosen.is_some_and(|ip| crate::info::adapters().iter().any(|(_, a)| *a == ip));
    if let (Some(ip), false) = (chosen, ours) {
        log(&format!("{ip} is not an address of this PC now: using all adapters"));
    }
    let local = &mut *local;
    *local = local_address(*local, chosen, port(), ours);
}

pub fn set_join_ip(ip: Option<Ipv4Addr>) {
    if ip == join_ip() {
        return;
    }
    JOIN_IP.store(ip.map_or(0, u32::from), Relaxed);
    ANSWERED.store(false, Relaxed);
    ADVERTISED.store(0, Relaxed);
    settings::save("JoinIP", ip.map(|ip| ip.to_string()));
}

/// Set once a host has replied from the typed address. Until then nothing is
/// redirected, so a saved address that is out of date does no harm.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// The host address the game asked for, which sends are being redirected from.
static ADVERTISED: AtomicU32 = AtomicU32::new(0);

/// A host also tells the game which of its addresses to join on, and that one may
/// not be reachable. Returns where a send to a host port goes instead.
fn swap_host(to: Endpoint, join: Option<Ipv4Addr>, answered: bool) -> Option<Endpoint> {
    let target = join?;
    let ip = ip_of(to);
    if !answered || !HOST_PORTS.contains(&to.port) || ip == target || ip.octets()[3] == 255 || ip.is_loopback() {
        return None;
    }
    Some(Endpoint { ip: target.octets(), port: to.port })
}

/// The game looks for LAN games by broadcasting. For such a destination, returns
/// where the copy for the typed-in host goes.
fn join_target(to: Endpoint, join: Option<Ipv4Addr>) -> Option<Endpoint> {
    if to.ip[3] != 255 {
        return None;
    }
    join.map(|target| Endpoint { ip: target.octets(), port: to.port })
}

/// The decision for one outgoing packet.
fn decide(to: Endpoint, join: Option<Ipv4Addr>, answered: bool) -> SendDecision {
    let mut decision = SendDecision::default();
    if let Some(copy) = join_target(to, join) {
        decision.copy = copy;
        decision.flags |= COPY;
    }
    if let Some(host) = swap_host(to, join, answered) {
        decision.replace = host;
        decision.flags |= REPLACE;
    }
    decision
}

/// Logs each broadcast destination and each redirected one once.
fn log_redirection(to: Endpoint, join: Option<Ipv4Addr>, decision: &SendDecision) {
    static BROADCASTS: Mutex<BTreeSet<(Ipv4Addr, u16)>> = Mutex::new(BTreeSet::new());
    static SWAPPED: Mutex<BTreeSet<(Ipv4Addr, u16)>> = Mutex::new(BTreeSet::new());
    let key = (ip_of(to), to.port);
    if to.ip[3] == 255 && lock(&BROADCASTS).insert(key) {
        log(&format!("broadcast to {} port {}; also asking {join:?}", key.0, key.1));
    }
    if decision.flags & REPLACE != 0 && lock(&SWAPPED).insert(key) {
        log(&format!("sending to {} port {} in place of {}", ip_of(decision.replace), key.1, key.0));
    }
}

pub unsafe extern "system" fn on_send(via: u32, to: *const Endpoint, redirectable: u8, decision: *mut SendDecision) {
    let to = to.as_ref().copied();
    let (Some(address), true) = (to, redirectable != 0) else {
        return note_peer(to, via);
    };
    let join = join_ip();
    let wanted = decide(address, join, ANSWERED.load(Relaxed));
    log_redirection(address, join, &wanted);
    if wanted.flags & REPLACE != 0 {
        ADVERTISED.store(u32::from(ip_of(address)), Relaxed);
    }
    let wanted = if crate::versus() { wanted } else { to_port(address, wanted, port()) };
    if wanted.flags & COPY != 0 {
        note_peer(Some(wanted.copy), via);
    }
    if wanted.flags & REPLACE != 0 {
        note_peer(Some(wanted.replace), via);
    } else {
        note_peer(Some(address), via);
    }
    *decision = wanted;
}

pub unsafe extern "system" fn on_connect(via: u32, to: *const Endpoint) {
    note_peer(to.as_ref().copied(), via);
}

/// Records that a packet arrived. Logs the first one from each sender, and the
/// first one after a silence.
fn note_sender(ip: Ipv4Addr, port: u16) {
    if ip.is_unspecified() || ip.is_loopback() {
        return;
    }
    let before = lock(&HEARD).insert((ip, port), (Instant::now(), false));
    match before {
        None => log(&format!("first packet from {ip} port {port}")),
        Some((last, true)) => log(&format!("heard from {ip} port {port} again after {} s", last.elapsed().as_secs())),
        Some(_) => {}
    }
}

fn from_host(from: Endpoint, join: Option<Ipv4Addr>) -> bool {
    Some(ip_of(from)) == join && HOST_PORTS.contains(&from.port)
}

/// The other half of the swap: the game ignores replies from an address it did
/// not send to, so replies from the typed address get the expected one back.
pub unsafe extern "system" fn on_receive(via: u32, from: *mut Endpoint) {
    let from = &mut *from;
    let ip = ip_of(*from);
    note_sender(ip, from.port);
    if !crate::versus() {
        from.port = unmoved(from.port, port());
    }
    if !from_host(*from, join_ip()) {
        return;
    }
    ANSWERED.store(true, Relaxed);
    let advertised = ADVERTISED.load(Relaxed);
    if advertised == 0 {
        return;
    }
    from.ip = Ipv4Addr::from(advertised).octets();
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    if LOGGED.swap(advertised, Relaxed) != advertised {
        let via = RECEIVE_NAMES[via as usize];
        log(&format!("replies from {ip} shown to the game as {} ({via})", Ipv4Addr::from(advertised)));
    }
}

pub unsafe extern "system" fn on_map(name: *const u16, len: usize, mission: u8) {
    let mission = mission != 0;
    static LAST: AtomicI32 = AtomicI32::new(-1);
    let changed = LAST.swap(mission as i32, Relaxed) != mission as i32;
    if mission != IN_MISSION.swap(mission, Relaxed) {
        OVERRIDE.store(-1, Relaxed);
    }
    if changed {
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        log(&format!("map {name} opened ({})", if mission { "mission" } else { "menu" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: Ipv4Addr = Ipv4Addr::new(10, 1, 2, 3);

    fn at(ip: [u8; 4], port: u16) -> Endpoint {
        Endpoint { ip, port }
    }

    #[test]
    fn a_broadcast_is_also_sent_to_the_typed_host() {
        let decision = decide(at([192, 168, 1, 255], 9100), Some(HOST), false);
        assert_eq!(decision.flags, COPY);
        assert_eq!(decision.copy, at(HOST.octets(), 9100));
        assert_eq!(decide(at([192, 168, 1, 255], 9100), None, true).flags, 0);
    }

    #[test]
    fn sends_to_a_host_port_are_redirected_only_after_it_has_answered() {
        let advertised = at([192, 168, 1, 5], 9103);
        assert_eq!(decide(advertised, Some(HOST), false).flags, 0);
        let decision = decide(advertised, Some(HOST), true);
        assert_eq!(decision.flags, REPLACE);
        assert_eq!(decision.replace, at(HOST.octets(), 9103));
    }

    #[test]
    fn other_traffic_is_left_alone() {
        for to in [at([192, 168, 1, 5], 7776), at(HOST.octets(), 9100), at([127, 0, 0, 1], 9100)] {
            assert_eq!(decide(to, Some(HOST), true).flags, 0, "{to:?}");
        }
    }

    #[test]
    fn the_game_s_ports_move_to_the_chosen_ones_and_back() {
        assert_eq!(moved(9103, Some(9300)), 9303);
        assert_eq!(unmoved(9303, Some(9300)), 9103);
        assert_eq!(moved(50000, Some(9300)), 50000);
        assert_eq!(unmoved(9400, Some(9300)), 9400);
        assert_eq!(moved(9103, None), 9103);
    }

    #[test]
    fn a_broadcast_and_its_copy_go_to_the_chosen_port() {
        let to = at([255, 255, 255, 255], 9100);
        let decision = to_port(to, decide(to, Some(HOST), false), Some(9300));
        assert_eq!(decision.flags, COPY | REPLACE);
        assert_eq!(decision.replace, at([255, 255, 255, 255], 9300));
        assert_eq!(decision.copy, at(HOST.octets(), 9300));
        let other = at([10, 0, 0, 1], 7776);
        assert_eq!(to_port(other, SendDecision::default(), Some(9300)).flags, 0);
    }

    #[test]
    fn sockets_are_bound_to_the_chosen_adapter_and_port() {
        let any = at([0; 4], 9103);
        assert_eq!(local_address(any, Some(HOST), Some(9300), true), at(HOST.octets(), 9303));
        assert_eq!(local_address(any, Some(HOST), None, false), any);
        let loopback = at([127, 0, 0, 1], 0);
        assert_eq!(local_address(loopback, Some(HOST), Some(9300), true), loopback);
    }

    #[test]
    fn only_replies_from_the_host_count() {
        assert!(from_host(at(HOST.octets(), 9100), Some(HOST)));
        assert!(!from_host(at(HOST.octets(), 80), Some(HOST)));
        assert!(!from_host(at([10, 9, 9, 9], 9100), Some(HOST)));
        assert!(!from_host(at(HOST.octets(), 9100), None));
    }
}
