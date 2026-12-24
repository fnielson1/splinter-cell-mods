//! Hooks on Windows functions: who the game sends data to, and which map it loads.

use crate::settings::log;
use crate::{lock, IN_MISSION, OVERRIDE};
use minhook::MinHook;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::ptr::null;
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Networking::WinSock::{
    WSAGetLastError, WSASetLastError, AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

/// Destinations the game has sent to, with the time of the last send.
pub static PEERS: Mutex<BTreeMap<(Ipv4Addr, u16), Instant>> = Mutex::new(BTreeMap::new());

/// Senders the game has received from, with the time of the last packet and
/// whether it has been logged as silent.
pub static HEARD: Mutex<BTreeMap<(Ipv4Addr, u16), (Instant, bool)>> = Mutex::new(BTreeMap::new());

pub static CALLS: [AtomicU32; 4] =
    [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
const VIA: [&str; 4] = ["sendto", "WSASendTo", "connect", "WSAConnect"];

unsafe fn note_peer(to: *const SOCKADDR, via: usize) {
    CALLS[via].fetch_add(1, Relaxed);
    if to.is_null() {
        return;
    }
    let (ip, port) = match (*to).sa_family {
        AF_INET => {
            let a = &*(to as *const SOCKADDR_IN);
            let ip = Ipv4Addr::from(a.sin_addr.S_un.S_addr.to_ne_bytes());
            (ip, u16::from_be(a.sin_port))
        }
        AF_INET6 => {
            let a = &*(to as *const SOCKADDR_IN6);
            match std::net::Ipv6Addr::from(a.sin6_addr.u.Byte).to_ipv4_mapped() {
                Some(ip) => (ip, u16::from_be(a.sin6_port)),
                None => return,
            }
        }
        _ => return,
    };
    // skip broadcast, multicast, loopback and empty destinations
    if ip.is_unspecified() || ip.is_loopback() || ip.octets()[0] >= 224 || ip.octets()[3] == 255 {
        return;
    }
    let is_new = lock(&PEERS).insert((ip, port), Instant::now()).is_none();
    if is_new {
        let error = WSAGetLastError();
        log(&format!("peer {ip} port {port} ({})", VIA[via]));
        WSASetLastError(error);
    }
}

/// The host's address to use, as typed in game or set in ipoverlay.ini. 0 = none.
static JOIN_IP: AtomicU32 = AtomicU32::new(0);

pub fn join_ip() -> Option<Ipv4Addr> {
    Some(JOIN_IP.load(Relaxed)).filter(|&ip| ip != 0).map(Ipv4Addr::from)
}

pub fn set_join_ip(ip: Option<Ipv4Addr>) {
    JOIN_IP.store(ip.map_or(0, u32::from), Relaxed);
    ANSWERED.store(false, Relaxed);
    ADVERTISED.store(0, Relaxed);
    crate::settings::save_join_ip(ip);
}

/// Set once a host has replied from the typed address. Until then nothing is
/// redirected, so a saved address that is out of date does no harm.
static ANSWERED: AtomicBool = AtomicBool::new(false);
/// The host address the game asked for, which sends are being redirected from.
static ADVERTISED: AtomicU32 = AtomicU32::new(0);

/// A host also tells the game which of its addresses to join on, and that one may
/// not be reachable. Sends to a host port go to the typed address instead.
unsafe fn swap_host(to: *const SOCKADDR) -> Option<SOCKADDR_IN> {
    let target = join_ip()?;
    if !ANSWERED.load(Relaxed) || to.is_null() || (*to).sa_family != AF_INET {
        return None;
    }
    let mut a = *(to as *const SOCKADDR_IN);
    let ip = Ipv4Addr::from(a.sin_addr.S_un.S_addr.to_ne_bytes());
    let port = u16::from_be(a.sin_port);
    if !(9100..9200).contains(&port) || ip == target || ip.octets()[3] == 255 || ip.is_loopback() {
        return None;
    }
    static LOGGED: Mutex<std::collections::BTreeSet<(Ipv4Addr, u16)>> = Mutex::new(std::collections::BTreeSet::new());
    if lock(&LOGGED).insert((ip, port)) {
        let error = WSAGetLastError();
        log(&format!("sending to {target} port {port} in place of {ip}"));
        WSASetLastError(error);
    }
    ADVERTISED.store(u32::from(ip), Relaxed);
    a.sin_addr.S_un.S_addr = u32::from_ne_bytes(target.octets());
    Some(a)
}

/// The game looks for LAN games by broadcasting. For such a destination, returns
/// the address to use for the typed-in host.
unsafe fn join_target(to: *const SOCKADDR) -> Option<SOCKADDR_IN> {
    if to.is_null() || (*to).sa_family != AF_INET {
        return None;
    }
    let mut a = *(to as *const SOCKADDR_IN);
    let ip = Ipv4Addr::from(a.sin_addr.S_un.S_addr.to_ne_bytes());
    if ip.octets()[3] != 255 {
        return None;
    }
    static LOGGED: Mutex<std::collections::BTreeSet<(Ipv4Addr, u16)>> = Mutex::new(std::collections::BTreeSet::new());
    let port = u16::from_be(a.sin_port);
    let target = join_ip();
    if lock(&LOGGED).insert((ip, port)) {
        let error = WSAGetLastError();
        log(&format!("broadcast to {ip} port {port}; also asking {target:?}"));
        WSASetLastError(error);
    }
    a.sin_addr.S_un.S_addr = u32::from_ne_bytes(target?.octets());
    Some(a)
}

type SendTo = unsafe extern "system" fn(usize, Ptr, i32, i32, *const SOCKADDR, i32) -> i32;
type WsaSendTo = unsafe extern "system" fn(usize, Ptr, u32, *mut u32, u32, *const SOCKADDR, i32, Ptr, Ptr) -> i32;
static SEND_TO: AtomicUsize = AtomicUsize::new(0);
static WSA_SEND_TO: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn send_to(s: usize, buf: Ptr, len: i32, flags: i32, to: *const SOCKADDR, to_len: i32) -> i32 {
    let f: SendTo = std::mem::transmute(SEND_TO.load(Relaxed));
    if let Some(target) = join_target(to) {
        let target = &target as *const SOCKADDR_IN as *const SOCKADDR;
        note_peer(target, 0);
        f(s, buf, len, flags, target, std::mem::size_of::<SOCKADDR_IN>() as i32);
    }
    if let Some(host) = swap_host(to) {
        let host = &host as *const SOCKADDR_IN as *const SOCKADDR;
        note_peer(host, 0);
        return f(s, buf, len, flags, host, std::mem::size_of::<SOCKADDR_IN>() as i32);
    }
    note_peer(to, 0);
    f(s, buf, len, flags, to, to_len)
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn wsa_send_to(s: usize, bufs: Ptr, n: u32, sent: *mut u32, flags: u32, to: *const SOCKADDR, to_len: i32, ov: Ptr, done: Ptr) -> i32 {
    let f: WsaSendTo = std::mem::transmute(WSA_SEND_TO.load(Relaxed));
    if let Some(target) = join_target(to) {
        let target = &target as *const SOCKADDR_IN as *const SOCKADDR;
        let size = std::mem::size_of::<SOCKADDR_IN>() as i32;
        note_peer(target, 1);
        // an extra copy, sent without the game's overlapped state
        let mut ignored = 0;
        f(s, bufs, n, &mut ignored, flags, target, size, null(), null());
    }
    if let Some(host) = swap_host(to) {
        let host = &host as *const SOCKADDR_IN as *const SOCKADDR;
        note_peer(host, 1);
        return f(s, bufs, n, sent, flags, host, std::mem::size_of::<SOCKADDR_IN>() as i32, ov, done);
    }
    note_peer(to, 1);
    f(s, bufs, n, sent, flags, to, to_len, ov, done)
}

/// Records that a packet arrived. Logs the first one from each sender, and the
/// first one after a silence.
unsafe fn note_sender(ip: Ipv4Addr, port: u16) {
    if ip.is_unspecified() || ip.is_loopback() {
        return;
    }
    let before = lock(&HEARD).insert((ip, port), (Instant::now(), false));
    let message = match before {
        None => format!("first packet from {ip} port {port}"),
        Some((last, true)) => format!("heard from {ip} port {port} again after {} s", last.elapsed().as_secs()),
        Some(_) => return,
    };
    let error = WSAGetLastError();
    log(&message);
    WSASetLastError(error);
}

/// The other half of the swap: the game ignores replies from an address it did
/// not send to, so replies from the typed address get the expected one back.
unsafe fn restore_host(from: *mut SOCKADDR, via: &str) {
    if from.is_null() || (*from).sa_family != AF_INET {
        return;
    }
    let a = &mut *(from as *mut SOCKADDR_IN);
    let ip = Ipv4Addr::from(a.sin_addr.S_un.S_addr.to_ne_bytes());
    note_sender(ip, u16::from_be(a.sin_port));
    if Some(ip) != join_ip() || !(9100..9200).contains(&u16::from_be(a.sin_port)) {
        return;
    }
    ANSWERED.store(true, Relaxed);
    let advertised = ADVERTISED.load(Relaxed);
    if advertised == 0 {
        return;
    }
    a.sin_addr.S_un.S_addr = u32::from_ne_bytes(Ipv4Addr::from(advertised).octets());
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    if LOGGED.swap(advertised, Relaxed) != advertised {
        let error = WSAGetLastError();
        log(&format!("replies from {ip} shown to the game as {} ({via})", Ipv4Addr::from(advertised)));
        WSASetLastError(error);
    }
}

/// Receives still in progress: OVERLAPPED address -> where the sender will be written.
static PENDING: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

type RecvFrom = unsafe extern "system" fn(usize, *mut c_void, i32, i32, *mut SOCKADDR, *mut i32) -> i32;
type WsaRecvFrom = unsafe extern "system" fn(usize, Ptr, u32, *mut u32, *mut u32, *mut SOCKADDR, *mut i32, Ptr, Ptr) -> i32;
type OverlappedResult = unsafe extern "system" fn(usize, Ptr, *mut u32, i32, *mut u32) -> i32;
static RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static WSA_RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static OVERLAPPED_RESULT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn recv_from(s: usize, buf: *mut c_void, len: i32, flags: i32, from: *mut SOCKADDR, from_len: *mut i32) -> i32 {
    let f: RecvFrom = std::mem::transmute(RECV_FROM.load(Relaxed));
    let result = f(s, buf, len, flags, from, from_len);
    if result >= 0 {
        restore_host(from, "recvfrom");
    }
    result
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn wsa_recv_from(s: usize, bufs: Ptr, n: u32, got: *mut u32, flags: *mut u32, from: *mut SOCKADDR, from_len: *mut i32, ov: Ptr, done: Ptr) -> i32 {
    let f: WsaRecvFrom = std::mem::transmute(WSA_RECV_FROM.load(Relaxed));
    // noted before the call: another thread may collect the result at once
    if !ov.is_null() && !from.is_null() {
        lock(&PENDING).insert(ov as usize, from as usize);
    }
    let result = f(s, bufs, n, got, flags, from, from_len, ov, done);
    if result == 0 {
        restore_host(from, "WSARecvFrom");
    }
    result
}

unsafe extern "system" fn overlapped_result(s: usize, ov: Ptr, transferred: *mut u32, wait: i32, flags: *mut u32) -> i32 {
    let f: OverlappedResult = std::mem::transmute(OVERLAPPED_RESULT.load(Relaxed));
    let result = f(s, ov, transferred, wait, flags);
    if result != 0 {
        let from = lock(&PENDING).remove(&(ov as usize));
        if let Some(from) = from {
            restore_host(from as *mut SOCKADDR, "WSAGetOverlappedResult");
        }
    }
    result
}

/// The game opens a map file when it loads a level: .scl in co-op, .sdc in
/// Versus. Anything but the menu maps means a mission is running.
fn note_file(path: &[u16]) {
    let name = path.rsplit(|&c| c == '\\' as u16 || c == '/' as u16).next().unwrap_or(path);
    if name.len() < 4 || name[name.len() - 4] != '.' as u16 {
        return;
    }
    let name = String::from_utf16_lossy(name).to_lowercase();
    if !name.ends_with(".scl") && !name.ends_with(".sdc") {
        return;
    }
    let mission = !["menu.scl", "entry.sdc", "lobby.sdc"].contains(&name.as_str());
    static LAST: AtomicI32 = AtomicI32::new(-1);
    let changed = LAST.swap(mission as i32, Relaxed) != mission as i32;
    if mission != IN_MISSION.swap(mission, Relaxed) {
        OVERRIDE.store(-1, Relaxed);
    }
    if changed {
        log(&format!("map {name} opened ({})", if mission { "mission" } else { "menu" }));
    }
}

/// Prepares a hook on an exported function, so every caller goes through it
/// however it got the address. `original` receives an address that still runs the
/// unhooked function. The hook is off until all of them are enabled together.
pub unsafe fn create_hook(dll: &str, name: &str, hook: *const (), original: &AtomicUsize) -> bool {
    match MinHook::create_hook_api(dll, name, hook as *mut c_void) {
        Ok(f) => {
            original.store(f as usize, Relaxed);
            true
        }
        Err(status) => {
            log(&format!("cannot hook {name}: {status}"));
            false
        }
    }
}

/// The same for a function found by address.
pub unsafe fn create_hook_at(target: *mut c_void, hook: *const (), original: &AtomicUsize) {
    match MinHook::create_hook(target, hook as *mut c_void) {
        Ok(f) => original.store(f as usize, Relaxed),
        Err(status) => log(&format!("cannot hook {target:?}: {status}")),
    }
}

/// Declares a hook: `before` runs, then the original function.
macro_rules! hook {
    ($hook:ident, $orig:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $before:expr) => {
        static $orig: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "system" fn $hook($($arg: $ty),*) -> $ret {
            $before;
            let f: unsafe extern "system" fn($($ty),*) -> $ret = std::mem::transmute($orig.load(Relaxed));
            f($($arg),*)
        }
    };
}

type Ptr = *const c_void;

// send() on a connected socket has no address, so the address is taken at connect time.
hook!(connect, CONNECT, (s: usize, to: *const SOCKADDR, to_len: i32) -> i32, note_peer(to, 2));
hook!(wsa_connect, WSA_CONNECT,
    (s: usize, to: *const SOCKADDR, to_len: i32, data_in: Ptr, data_out: Ptr, sqos: Ptr, gqos: Ptr) -> i32,
    note_peer(to, 3));

type Handle = *mut c_void;
type CreateFileW = unsafe extern "system" fn(*const u16, u32, u32, Ptr, u32, u32, Handle) -> Handle;
type CreateFileA = unsafe extern "system" fn(*const u8, u32, u32, Ptr, u32, u32, Handle) -> Handle;
static CREATE_FILE_W: AtomicUsize = AtomicUsize::new(0);
static CREATE_FILE_A: AtomicUsize = AtomicUsize::new(0);

/// Runs `note_file` on a successful open, leaving the thread's last error as it was.
unsafe fn after_open<C: Copy + PartialEq + Default>(handle: Handle, path: *const C, widen: fn(C) -> u16) {
    if handle == INVALID_HANDLE_VALUE || path.is_null() {
        return;
    }
    let error = GetLastError();
    let mut len = 0;
    while *path.add(len) != C::default() {
        len += 1;
    }
    // only paths that look like a map are worth converting
    let path = std::slice::from_raw_parts(path, len);
    if len > 4 && widen(path[len - 4]) == '.' as u16 {
        let wide: Vec<u16> = path.iter().map(|&c| widen(c)).collect();
        note_file(&wide);
    }
    SetLastError(error);
}

unsafe extern "system" fn create_file_w(path: *const u16, access: u32, share: u32, sa: Ptr, disposition: u32, flags: u32, template: Handle) -> Handle {
    let f: CreateFileW = std::mem::transmute(CREATE_FILE_W.load(Relaxed));
    let handle = f(path, access, share, sa, disposition, flags, template);
    after_open(handle, path, |c| c);
    handle
}

unsafe extern "system" fn create_file_a(path: *const u8, access: u32, share: u32, sa: Ptr, disposition: u32, flags: u32, template: Handle) -> Handle {
    let f: CreateFileA = std::mem::transmute(CREATE_FILE_A.load(Relaxed));
    let handle = f(path, access, share, sa, disposition, flags, template);
    after_open(handle, path, u16::from);
    handle
}

pub fn install() {
    JOIN_IP.store(crate::settings::get().join_ip.map_or(0, u32::from), Relaxed);
    unsafe {
        crate::input::install();
        let net = |name, hook: *const (), orig| create_hook("ws2_32.dll", name, hook, orig);
        let a = net("sendto", send_to as *const (), &SEND_TO);
        let b = net("WSASendTo", wsa_send_to as *const (), &WSA_SEND_TO);
        let c = net("connect", connect as *const (), &CONNECT);
        let d = net("WSAConnect", wsa_connect as *const (), &WSA_CONNECT);
        let g = net("recvfrom", recv_from as *const (), &RECV_FROM);
        let h = net("WSARecvFrom", wsa_recv_from as *const (), &WSA_RECV_FROM);
        let i = net("WSAGetOverlappedResult", overlapped_result as *const (), &OVERLAPPED_RESULT);
        // kernel32 only forwards to kernelbase
        let e = create_hook("kernelbase.dll", "CreateFileW", create_file_w as *const (), &CREATE_FILE_W);
        let f = create_hook("kernelbase.dll", "CreateFileA", create_file_a as *const (), &CREATE_FILE_A);
        let enabled = MinHook::enable_all_hooks();
        log(&format!("network hooks: sendto {a}, WSASendTo {b}, connect {c}, WSAConnect {d}"));
        log(&format!("receive hooks: recvfrom {g}, WSARecvFrom {h}, WSAGetOverlappedResult {i}"));
        log(&format!("file hooks: CreateFileW {e}, CreateFileA {f}"));
        if let Err(status) = enabled {
            log(&format!("cannot enable the hooks: {status}"));
        }
    }
}
