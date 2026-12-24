//! Hooks on Windows functions: who the game sends data to, and which map it loads.

use crate::settings::log;
use crate::{lock, IN_MISSION, OVERRIDE};
use minhook::MinHook;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Networking::WinSock::{
    WSAGetLastError, WSASetLastError, AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

/// Destinations the game has sent to, with the time of the last send.
pub static PEERS: Mutex<BTreeMap<(Ipv4Addr, u16), Instant>> = Mutex::new(BTreeMap::new());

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
unsafe fn create_hook(dll: &str, name: &str, hook: *const (), original: &AtomicUsize) -> bool {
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

hook!(send_to, SEND_TO,
    (s: usize, buf: Ptr, len: i32, flags: i32, to: *const SOCKADDR, to_len: i32) -> i32,
    note_peer(to, 0));
hook!(wsa_send_to, WSA_SEND_TO,
    (s: usize, bufs: Ptr, n: u32, sent: Ptr, flags: u32, to: *const SOCKADDR, to_len: i32, ov: Ptr, done: Ptr) -> i32,
    note_peer(to, 1));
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
    unsafe {
        let net = |name, hook: *const (), orig| create_hook("ws2_32.dll", name, hook, orig);
        let a = net("sendto", send_to as *const (), &SEND_TO);
        let b = net("WSASendTo", wsa_send_to as *const (), &WSA_SEND_TO);
        let c = net("connect", connect as *const (), &CONNECT);
        let d = net("WSAConnect", wsa_connect as *const (), &WSA_CONNECT);
        // kernel32 only forwards to kernelbase
        let e = create_hook("kernelbase.dll", "CreateFileW", create_file_w as *const (), &CREATE_FILE_W);
        let f = create_hook("kernelbase.dll", "CreateFileA", create_file_a as *const (), &CREATE_FILE_A);
        let enabled = MinHook::enable_all_hooks();
        log(&format!("network hooks: sendto {a}, WSASendTo {b}, connect {c}, WSAConnect {d}"));
        log(&format!("file hooks: CreateFileW {e}, CreateFileA {f}"));
        if let Err(status) = enabled {
            log(&format!("cannot enable the hooks: {status}"));
        }
    }
}
