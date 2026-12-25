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

pub fn set_join_ip(ip: Option<Ipv4Addr>) {
    JOIN_IP.store(ip.map_or(0, u32::from), Relaxed);
    ANSWERED.store(false, Relaxed);
    ADVERTISED.store(0, Relaxed);
    settings::save_join_ip(ip);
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
    if wanted.flags & COPY != 0 {
        note_peer(Some(wanted.copy), via);
    }
    if wanted.flags & REPLACE != 0 {
        ADVERTISED.store(u32::from(ip_of(address)), Relaxed);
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
    fn only_replies_from_the_host_count() {
        assert!(from_host(at(HOST.octets(), 9100), Some(HOST)));
        assert!(!from_host(at(HOST.octets(), 80), Some(HOST)));
        assert!(!from_host(at([10, 9, 9, 9], 9100), Some(HOST)));
        assert!(!from_host(at(HOST.octets(), 9100), None));
    }
}
