//! Lets mods say which of this PC's addresses the game is told about, and where
//! its UDP sockets are bound. Where they are bound is kept from the game:
//! `getsockname` still reports what it asked for. A host that sees another
//! port than it asked for never answers the search for games.

use crate::{hooks, lock, log, Callbacks};
use splinter_api_sdk::{AddressFn, BindFn, Endpoint};
use std::ffi::c_void;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use windows_sys::Win32::Networking::WinSock::{
    getsockopt, WSAGetLastError, WSASetLastError, AF_INET, SOCKADDR, SOCKADDR_IN, SOCK_DGRAM, SOL_SOCKET, SO_TYPE,
};

static MODS: Callbacks<BindFn> = Callbacks::new();

static ADDRESSES: Callbacks<AddressFn> = Callbacks::new();

pub extern "system" fn on_address(callback: AddressFn) -> bool {
    ADDRESSES.add(callback);
    hooks::requested();
    true
}

/// A `hostent`, as `gethostbyname` returns it.
#[repr(C)]
struct Host {
    name: *const u8,
    aliases: *const *const u8,
    family: i16,
    length: i16,
    /// The addresses, ended by a null.
    addresses: *mut *const [u8; 4],
}

type ByName = unsafe extern "system" fn(*const u8) -> *mut Host;
static BY_NAME: AtomicUsize = AtomicUsize::new(0);

/// Takes the addresses no mod wants out of what the game is told of a name. A
/// name with none of this PC's addresses keeps them all, as none is wanted then.
unsafe extern "system" fn get_host_by_name(name: *const u8) -> *mut Host {
    let f: ByName = std::mem::transmute(BY_NAME.load(Relaxed));
    let host = f(name);
    if !host.is_null() && (*host).family as u16 == AF_INET && (*host).length == 4 && !(*host).addresses.is_null() {
        let error = WSAGetLastError();
        let mut count = 0;
        while !(*(*host).addresses.add(count)).is_null() {
            count += 1;
        }
        let entries = std::slice::from_raw_parts_mut((*host).addresses, count);
        let count = keep(entries, |&a| keeps(*a));
        *(*host).addresses.add(count) = std::ptr::null();
        static LOGGED: Once = Once::new();
        LOGGED.call_once(|| log("the game looks this PC's addresses up by name"));
        WSASetLastError(error);
    }
    host
}

/// Windows' two ways of listing this PC's addresses through a socket.
const ADDRESS_LIST_QUERY: u32 = 0x4800_0016;
const GET_INTERFACE_LIST: u32 = 0x4004_747F;
/// The size of an entry of the second, and where its IPv4 address is.
const INTERFACE: usize = 76;
const INTERFACE_IP: usize = 8;

fn keeps(ip: [u8; 4]) -> bool {
    ADDRESSES.all().iter().all(|callback| unsafe { callback(ip.as_ptr()) } != 0)
}

/// Moves the entries to keep to the front, in order, and says how many there are.
/// All are kept when none would be: a PC with no address cannot play at all.
fn keep<T: Copy>(entries: &mut [T], wanted: impl Fn(&T) -> bool) -> usize {
    let kept: Vec<T> = entries.iter().filter(|e| wanted(e)).copied().collect();
    if kept.is_empty() {
        return entries.len();
    }
    entries[..kept.len()].copy_from_slice(&kept);
    kept.len()
}

/// A `SOCKET_ADDRESS`, as `SIO_ADDRESS_LIST_QUERY` lists them.
#[repr(C)]
#[derive(Clone, Copy)]
struct Listed {
    address: *const SOCKADDR_IN,
    len: i32,
}

/// Takes the addresses no mod wants out of a list the game asked for.
unsafe fn filter(code: u32, out: *mut u8, size: u32, returned: *mut u32) {
    if out.is_null() || returned.is_null() {
        return;
    }
    let filled = (*returned).min(size) as usize;
    if code == GET_INTERFACE_LIST {
        let entries = std::slice::from_raw_parts_mut(out as *mut [u8; INTERFACE], filled / INTERFACE);
        let count = keep(entries, |e| keeps(e[INTERFACE_IP..INTERFACE_IP + 4].try_into().unwrap_or_default()));
        *returned = (count * INTERFACE) as u32;
    } else if code == ADDRESS_LIST_QUERY && filled >= 4 {
        let count = *(out as *const i32) as usize;
        let entries = std::slice::from_raw_parts_mut(out.add(std::mem::offset_of!(ListHead, first)) as *mut Listed, count);
        let count = keep(entries, |e| {
            let a = e.address;
            a.is_null() || (*a).sin_family != AF_INET || keeps(endpoint(&*a).ip)
        });
        *(out as *mut i32) = count as i32;
    }
}

#[repr(C)]
struct ListHead {
    count: i32,
    first: Listed,
}

type Ioctl = unsafe extern "system" fn(usize, u32, *const c_void, u32, *mut u8, u32, *mut u32, *mut c_void, *const c_void) -> i32;
static IOCTL: AtomicUsize = AtomicUsize::new(0);

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn ioctl(socket: usize, code: u32, input: *const c_void, input_len: u32, out: *mut u8, size: u32, returned: *mut u32, overlapped: *mut c_void, done: *const c_void) -> i32 {
    let f: Ioctl = std::mem::transmute(IOCTL.load(Relaxed));
    let result = f(socket, code, input, input_len, out, size, returned, overlapped, done);
    if result == 0 && (code == ADDRESS_LIST_QUERY || code == GET_INTERFACE_LIST) {
        let error = WSAGetLastError();
        static LOGGED: Once = Once::new();
        LOGGED.call_once(|| log(&format!("the game lists this PC's addresses ({code:#x})")));
        filter(code, out, size, returned);
        WSASetLastError(error);
    }
    result
}

/// Socket -> what the game asked for and what it got instead.
static MOVED: Mutex<BTreeMap<usize, (Endpoint, Endpoint)>> = Mutex::new(BTreeMap::new());

pub extern "system" fn on_bind(callback: BindFn) -> bool {
    MODS.add(callback);
    hooks::requested();
    true
}

type Bind = unsafe extern "system" fn(usize, *const SOCKADDR, i32) -> i32;
type GetSockName = unsafe extern "system" fn(usize, *mut SOCKADDR, *mut i32) -> i32;

static BIND: AtomicUsize = AtomicUsize::new(0);
static GET_SOCK_NAME: AtomicUsize = AtomicUsize::new(0);

fn endpoint(a: &SOCKADDR_IN) -> Endpoint {
    let ip = unsafe { a.sin_addr.S_un.S_addr }.to_ne_bytes();
    Endpoint { ip, port: u16::from_be(a.sin_port) }
}

fn write(a: &mut SOCKADDR_IN, e: Endpoint) {
    a.sin_addr.S_un.S_addr = u32::from_ne_bytes(e.ip);
    a.sin_port = e.port.to_be();
}

/// What to report for a socket that is really bound to `real`. The port a
/// socket got for asking for any is left as it is.
fn reported(real: Endpoint, asked: Endpoint, got: Endpoint) -> Endpoint {
    // another address or port means the socket's number has been used again
    if real.ip != got.ip || (got.port != 0 && real.port != got.port) {
        return real;
    }
    Endpoint { ip: asked.ip, port: if asked.port == 0 { real.port } else { asked.port } }
}

unsafe fn is_udp(socket: usize) -> bool {
    let (mut kind, mut len) = (0i32, 4);
    getsockopt(socket, SOL_SOCKET, SO_TYPE, &mut kind as *mut i32 as *mut u8, &mut len) == 0 && kind == SOCK_DGRAM
}

unsafe extern "system" fn bind(socket: usize, name: *const SOCKADDR, len: i32) -> i32 {
    let f: Bind = std::mem::transmute(BIND.load(Relaxed));
    lock(&MOVED).remove(&socket);
    let size = std::mem::size_of::<SOCKADDR_IN>() as i32;
    if name.is_null() || len < size || (*name).sa_family != AF_INET || !is_udp(socket) {
        return f(socket, name, len);
    }
    let mut changed = *(name as *const SOCKADDR_IN);
    let asked = endpoint(&changed);
    let mut wanted = asked;
    for callback in MODS.all() {
        callback(&mut wanted);
    }
    if wanted == asked {
        return f(socket, name, len);
    }
    write(&mut changed, wanted);
    let result = f(socket, &changed as *const SOCKADDR_IN as *const SOCKADDR, size);
    let error = WSAGetLastError();
    let show = |e: Endpoint| format!("{}:{}", std::net::Ipv4Addr::from(e.ip), e.port);
    if result == 0 {
        lock(&MOVED).insert(socket, (asked, wanted));
        log(&format!("bound {} in place of {}", show(wanted), show(asked)));
    } else {
        log(&format!("could not bind {} in place of {}: error {error}", show(wanted), show(asked)));
    }
    WSASetLastError(error);
    result
}

unsafe extern "system" fn get_sock_name(socket: usize, name: *mut SOCKADDR, len: *mut i32) -> i32 {
    let f: GetSockName = std::mem::transmute(GET_SOCK_NAME.load(Relaxed));
    let result = f(socket, name, len);
    if result == 0 && !name.is_null() && (*name).sa_family == AF_INET {
        if let Some(&(asked, got)) = lock(&MOVED).get(&socket) {
            let a = &mut *(name as *mut SOCKADDR_IN);
            let shown = reported(endpoint(a), asked, got);
            write(a, shown);
        }
    }
    result
}

/// The port `socket` is really bound to.
pub unsafe fn real_port(socket: usize) -> Option<u16> {
    let mut own: SOCKADDR_IN = std::mem::zeroed();
    let mut len = std::mem::size_of::<SOCKADDR_IN>() as i32;
    let name = &mut own as *mut SOCKADDR_IN as *mut SOCKADDR;
    let original = GET_SOCK_NAME.load(Relaxed);
    let result = if original == 0 {
        windows_sys::Win32::Networking::WinSock::getsockname(socket, name, &mut len)
    } else {
        std::mem::transmute::<usize, GetSockName>(original)(socket, name, &mut len)
    };
    (result == 0).then_some(u16::from_be(own.sin_port))
}

pub unsafe fn install() {
    static INSTALLED: Once = Once::new();
    if !MODS.any() && !ADDRESSES.any() {
        return;
    }
    INSTALLED.call_once(|| {
        let c = hooks::create_api("ws2_32.dll", "WSAIoctl", ioctl as *const (), &IOCTL);
        let d = hooks::create_api("ws2_32.dll", "gethostbyname", get_host_by_name as *const (), &BY_NAME);
        let a = hooks::create_api("ws2_32.dll", "bind", bind as *const (), &BIND);
        let b = hooks::create_api("ws2_32.dll", "getsockname", get_sock_name as *const (), &GET_SOCK_NAME);
        hooks::enable();
        log(&format!("socket hooks: bind {a}, getsockname {b}, WSAIoctl {c}, gethostbyname {d}"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(last: u8, port: u16) -> Endpoint {
        Endpoint { ip: [10, 0, 0, last], port }
    }

    const ANY: Endpoint = Endpoint { ip: [0; 4], port: 9100 };

    #[test]
    fn the_game_is_told_what_it_asked_for() {
        assert_eq!(reported(at(5, 9300), ANY, at(5, 9300)), ANY);
        let asked = Endpoint { ip: [0; 4], port: 0 };
        assert_eq!(reported(at(5, 50000), asked, at(5, 0)), Endpoint { ip: [0; 4], port: 50000 });
    }

    #[test]
    fn a_list_keeps_what_is_wanted_and_never_nothing() {
        let mut list = [1, 2, 3, 4];
        assert_eq!(keep(&mut list, |&n| n % 2 == 0), 2);
        assert_eq!(list[..2], [2, 4]);
        assert_eq!(keep(&mut list, |_| false), 4);
    }

    #[test]
    fn a_socket_number_used_again_is_left_alone() {
        assert_eq!(reported(at(7, 1234), ANY, at(5, 9300)), at(7, 1234));
    }
}
