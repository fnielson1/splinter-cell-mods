//! Hooks on Windows' network functions: tells mods who the game talks to and
//! lets them redirect it.

use crate::{coop_map, guard_sync, hooks, lock, log, ping, Callbacks};
use splinter_api_sdk::*;
use std::collections::BTreeMap;
use std::ffi::c_void;
#[cfg(test)]
use std::net::Ipv4Addr;
use std::net::{SocketAddrV4, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::ptr::null;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use windows_sys::Win32::System::Threading::SetEvent;
use windows_sys::Win32::Networking::WinSock::{
    WSAGetLastError, WSASetLastError, AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

#[derive(Clone, Copy)]
struct Mod {
    send: Option<SendFn>,
    receive: Option<ReceiveFn>,
    connect: Option<ConnectFn>,
}

static MODS: Callbacks<Mod> = Callbacks::new();

pub extern "system" fn on_network(
    send: Option<SendFn>,
    receive: Option<ReceiveFn>,
    connect: Option<ConnectFn>,
) -> bool {
    MODS.add(Mod { send, receive, connect });
    hooks::requested();
    true
}

/// The IPv4 address of `to`, and whether it is a plain IPv4 one that can be
/// replaced.
unsafe fn endpoint(to: *const SOCKADDR) -> Option<(Endpoint, bool)> {
    if to.is_null() {
        return None;
    }
    match (*to).sa_family {
        AF_INET => {
            let a = &*(to as *const SOCKADDR_IN);
            let ip = a.sin_addr.S_un.S_addr.to_ne_bytes();
            Some((Endpoint { ip, port: u16::from_be(a.sin_port) }, true))
        }
        AF_INET6 => {
            let a = &*(to as *const SOCKADDR_IN6);
            let ip = std::net::Ipv6Addr::from(a.sin6_addr.u.Byte).to_ipv4_mapped()?;
            Some((Endpoint { ip: ip.octets(), port: u16::from_be(a.sin6_port) }, false))
        }
        _ => None,
    }
}

/// `to`, which is IPv4, with another address and port.
unsafe fn readdressed(to: *const SOCKADDR, target: Endpoint) -> SOCKADDR_IN {
    let mut a = *(to as *const SOCKADDR_IN);
    a.sin_addr.S_un.S_addr = u32::from_ne_bytes(target.ip);
    a.sin_port = target.port.to_be();
    a
}

/// What all the mods' decisions come to: the first replacement, in the order the
/// mods registered, and every copy.
fn combine(decisions: &[SendDecision]) -> (Option<Endpoint>, Vec<Endpoint>) {
    let replace = decisions.iter().find(|d| d.flags & REPLACE != 0).map(|d| d.replace);
    let copies = decisions.iter().filter(|d| d.flags & COPY != 0).map(|d| d.copy).collect();
    (replace, copies)
}

/// Asks every mod about a packet. Leaves the thread's last error as it was.
unsafe fn ask(via: u32, to: *const SOCKADDR) -> (Option<SOCKADDR_IN>, Vec<SOCKADDR_IN>) {
    let error = WSAGetLastError();
    let address = endpoint(to);
    let (pointer, redirectable) = match &address {
        Some((e, plain)) => (e as *const Endpoint, *plain),
        None => (null(), false),
    };
    let decisions: Vec<SendDecision> = MODS
        .all()
        .into_iter()
        .filter_map(|m| m.send)
        .map(|send| {
            let mut decision = SendDecision::default();
            send(via, pointer, redirectable as u8, &mut decision);
            decision
        })
        .collect();
    let (replace, copies) = combine(&decisions);
    WSASetLastError(error);
    if !redirectable {
        return (None, Vec::new());
    }
    (replace.map(|e| readdressed(to, e)), copies.into_iter().map(|e| readdressed(to, e)).collect())
}

/// Tells `coop_map` where the game is really sending.
unsafe fn partner(s: usize, to: *const SOCKADDR, replace: &Option<SOCKADDR_IN>) {
    if !coop_map::wanted() && !guard_sync::wanted() {
        return;
    }
    let target = match replace {
        Some(target) => target,
        None if !to.is_null() && (*to).sa_family == AF_INET => &*(to as *const SOCKADDR_IN),
        None => return,
    };
    // each takes it only if it is in use
    coop_map::sent(s, target);
    guard_sync::sent(s, target);
}

/// Sends from a socket of ours without the hooks, so that neither mods nor
/// `coop_map` take it for the game's traffic.
pub fn send_unseen(socket: &UdpSocket, data: &[u8], to: SocketAddrV4) {
    let original = SEND_TO.load(Relaxed);
    if original == 0 {
        return;
    }
    let mut address: SOCKADDR_IN = unsafe { std::mem::zeroed() };
    address.sin_family = AF_INET;
    address.sin_port = to.port().to_be();
    address.sin_addr.S_un.S_addr = u32::from_ne_bytes(to.ip().octets());
    unsafe {
        let send: SendTo = std::mem::transmute(original);
        send(socket.as_raw_socket() as usize, data.as_ptr().cast(), data.len() as i32, 0, pointer(&address), ADDRESS_SIZE);
    }
}

/// The next datagram of a socket of ours that does not wait, and who sent it.
pub fn receive_unseen(socket: &UdpSocket, data: &mut [u8]) -> Option<(usize, std::net::Ipv4Addr)> {
    let original = RECV_FROM.load(Relaxed);
    if original == 0 {
        return None;
    }
    let mut from: SOCKADDR_IN = unsafe { std::mem::zeroed() };
    let mut len = ADDRESS_SIZE;
    let got = unsafe {
        let receive: RecvFrom = std::mem::transmute(original);
        let from = &mut from as *mut SOCKADDR_IN as *mut SOCKADDR;
        receive(socket.as_raw_socket() as usize, data.as_mut_ptr().cast(), data.len() as i32, 0, from, &mut len)
    };
    let ip = unsafe { from.sin_addr.S_un.S_addr }.to_ne_bytes();
    (got >= 0).then_some((got as usize, ip.into()))
}

unsafe fn connecting(via: u32, to: *const SOCKADDR) {
    let error = WSAGetLastError();
    let address = endpoint(to);
    let pointer = address.as_ref().map_or(null(), |(e, _)| e as *const Endpoint);
    for m in MODS.all() {
        if let Some(connect) = m.connect {
            connect(via, pointer);
        }
    }
    WSASetLastError(error);
}

/// Shows mods the sender of a packet and writes back what they make of it.
unsafe fn received(via: u32, from: *mut SOCKADDR) {
    if from.is_null() || (*from).sa_family != AF_INET {
        return;
    }
    let error = WSAGetLastError();
    let Some((original, _)) = endpoint(from) else { return };
    let mut sender = original;
    for m in MODS.all() {
        if let Some(receive) = m.receive {
            receive(via, &mut sender);
        }
    }
    if sender != original {
        *(from as *mut SOCKADDR_IN) = readdressed(from, sender);
    }
    WSASetLastError(error);
}

type Ptr = *const c_void;
type SendTo = unsafe extern "system" fn(usize, Ptr, i32, i32, *const SOCKADDR, i32) -> i32;
type WsaSendTo = unsafe extern "system" fn(usize, Ptr, u32, *mut u32, u32, *const SOCKADDR, i32, Ptr, Ptr) -> i32;
type Connect = unsafe extern "system" fn(usize, *const SOCKADDR, i32) -> i32;
type WsaConnect = unsafe extern "system" fn(usize, *const SOCKADDR, i32, Ptr, Ptr, Ptr, Ptr) -> i32;
type RecvFrom = unsafe extern "system" fn(usize, *mut c_void, i32, i32, *mut SOCKADDR, *mut i32) -> i32;
type WsaRecvFrom =
    unsafe extern "system" fn(usize, Ptr, u32, *mut u32, *mut u32, *mut SOCKADDR, *mut i32, Ptr, Ptr) -> i32;
type OverlappedResult = unsafe extern "system" fn(usize, Ptr, *mut u32, i32, *mut u32) -> i32;

static SEND_TO: AtomicUsize = AtomicUsize::new(0);
static WSA_SEND_TO: AtomicUsize = AtomicUsize::new(0);
static CONNECT: AtomicUsize = AtomicUsize::new(0);
static WSA_CONNECT: AtomicUsize = AtomicUsize::new(0);
static RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static WSA_RECV_FROM: AtomicUsize = AtomicUsize::new(0);
static OVERLAPPED_RESULT: AtomicUsize = AtomicUsize::new(0);

const ADDRESS_SIZE: i32 = std::mem::size_of::<SOCKADDR_IN>() as i32;

fn pointer(address: &SOCKADDR_IN) -> *const SOCKADDR {
    address as *const SOCKADDR_IN as *const SOCKADDR
}

unsafe extern "system" fn send_to(s: usize, buf: Ptr, len: i32, flags: i32, to: *const SOCKADDR, to_len: i32) -> i32 {
    let f: SendTo = std::mem::transmute(SEND_TO.load(Relaxed));
    let (replace, copies) = ask(VIA_SENDTO, to);
    partner(s, to, &replace);
    for copy in &copies {
        f(s, buf, len, flags, pointer(copy), ADDRESS_SIZE);
    }
    let (to, to_len) = replace.as_ref().map_or((to, to_len), |target| (pointer(target), ADDRESS_SIZE));
    if ping::wanted() && len >= 0 && !buf.is_null() {
        let data = std::slice::from_raw_parts(buf.cast::<u8>(), len as usize).to_vec();
        let address = copied(to, to_len);
        ping::later(move || unsafe {
            let (to, to_len) = as_address(&address);
            f(s, data.as_ptr().cast(), data.len() as i32, flags, to, to_len);
        });
        return len;
    }
    f(s, buf, len, flags, to, to_len)
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn wsa_send_to(s: usize, bufs: Ptr, n: u32, sent: *mut u32, flags: u32, to: *const SOCKADDR, to_len: i32, ov: Ptr, done: Ptr) -> i32 {
    let f: WsaSendTo = std::mem::transmute(WSA_SEND_TO.load(Relaxed));
    let (replace, copies) = ask(VIA_WSASENDTO, to);
    partner(s, to, &replace);
    for copy in &copies {
        // an extra copy, sent without the game's overlapped state
        let mut ignored = 0;
        f(s, bufs, n, &mut ignored, flags, pointer(copy), ADDRESS_SIZE, null(), null());
    }
    let (to, to_len) = replace.as_ref().map_or((to, to_len), |target| (pointer(target), ADDRESS_SIZE));
    // a completion routine cannot be called for the game from another thread
    if ping::wanted() && done.is_null() && !bufs.is_null() {
        return held(f, s, bufs, n, sent, flags, to, to_len, ov);
    }
    f(s, bufs, n, sent, flags, to, to_len, ov, done)
}

#[repr(C)]
struct Buffer {
    len: u32,
    data: *const u8,
}

#[repr(C)]
struct Overlapped {
    status: usize,
    transferred: usize,
    offset: u64,
    event: usize,
}

/// The bytes of a socket address, to keep after the caller has gone on.
unsafe fn copied(to: *const SOCKADDR, len: i32) -> Vec<u8> {
    if to.is_null() || len <= 0 {
        return Vec::new();
    }
    std::slice::from_raw_parts(to.cast::<u8>(), len as usize).to_vec()
}

fn as_address(bytes: &[u8]) -> (*const SOCKADDR, i32) {
    if bytes.is_empty() {
        (null(), 0)
    } else {
        (bytes.as_ptr().cast(), bytes.len() as i32)
    }
}

/// `WSASendTo` for a test ping: the packet is copied and sent later, and the
/// game is told now that it has gone.
#[allow(clippy::too_many_arguments)]
unsafe fn held(f: WsaSendTo, s: usize, bufs: Ptr, n: u32, sent: *mut u32, flags: u32, to: *const SOCKADDR, to_len: i32, ov: Ptr) -> i32 {
    let mut data = Vec::new();
    for b in std::slice::from_raw_parts(bufs.cast::<Buffer>(), n as usize) {
        data.extend_from_slice(std::slice::from_raw_parts(b.data, b.len as usize));
    }
    let len = data.len();
    let address = copied(to, to_len);
    static TOLD: Once = Once::new();
    TOLD.call_once(|| log(&format!("ping: the game sends {} overlapped", if ov.is_null() { "without" } else { "with" })));
    ping::later(move || unsafe {
        let buffer = Buffer { len: data.len() as u32, data: data.as_ptr() };
        let (to, to_len) = as_address(&address);
        let mut gone = 0;
        let whole = &buffer as *const Buffer as Ptr;
        f(s, whole, 1, &mut gone, flags, to, to_len, null(), null());
    });
    if !sent.is_null() {
        *sent = len as u32;
    }
    if !ov.is_null() {
        let ov = &mut *(ov as *mut Overlapped);
        ov.status = 0;
        ov.transferred = len;
        // the lowest bit asks for no completion packet, and is not the handle
        if ov.event & !1 != 0 {
            SetEvent((ov.event & !1) as _);
        }
    }
    WSASetLastError(0);
    0
}

unsafe extern "system" fn connect(s: usize, to: *const SOCKADDR, to_len: i32) -> i32 {
    connecting(VIA_CONNECT, to);
    let f: Connect = std::mem::transmute(CONNECT.load(Relaxed));
    f(s, to, to_len)
}

unsafe extern "system" fn wsa_connect(s: usize, to: *const SOCKADDR, to_len: i32, data_in: Ptr, data_out: Ptr, sqos: Ptr, gqos: Ptr) -> i32 {
    connecting(VIA_WSACONNECT, to);
    let f: WsaConnect = std::mem::transmute(WSA_CONNECT.load(Relaxed));
    f(s, to, to_len, data_in, data_out, sqos, gqos)
}

/// Receives still in progress: OVERLAPPED address -> where the sender will be written.
static PENDING: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

unsafe extern "system" fn recv_from(s: usize, buf: *mut c_void, len: i32, flags: i32, from: *mut SOCKADDR, from_len: *mut i32) -> i32 {
    let f: RecvFrom = std::mem::transmute(RECV_FROM.load(Relaxed));
    let result = f(s, buf, len, flags, from, from_len);
    if result >= 0 {
        received(VIA_RECVFROM, from);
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
        received(VIA_WSARECVFROM, from);
    }
    result
}

unsafe extern "system" fn overlapped_result(s: usize, ov: Ptr, transferred: *mut u32, wait: i32, flags: *mut u32) -> i32 {
    let f: OverlappedResult = std::mem::transmute(OVERLAPPED_RESULT.load(Relaxed));
    let result = f(s, ov, transferred, wait, flags);
    if result != 0 {
        let from = lock(&PENDING).remove(&(ov as usize));
        if let Some(from) = from {
            received(VIA_OVERLAPPED, from as *mut SOCKADDR);
        }
    }
    result
}

pub unsafe fn install() {
    static INSTALLED: Once = Once::new();
    if !MODS.any() && !coop_map::wanted() && !ping::wanted() {
        return;
    }
    INSTALLED.call_once(|| {
        let net = |name, hook: *const (), original| hooks::create_api("ws2_32.dll", name, hook, original);
        let a = net("sendto", send_to as *const (), &SEND_TO);
        let b = net("WSASendTo", wsa_send_to as *const (), &WSA_SEND_TO);
        let c = net("connect", connect as *const (), &CONNECT);
        let d = net("WSAConnect", wsa_connect as *const (), &WSA_CONNECT);
        let e = net("recvfrom", recv_from as *const (), &RECV_FROM);
        let f = net("WSARecvFrom", wsa_recv_from as *const (), &WSA_RECV_FROM);
        let g = net("WSAGetOverlappedResult", overlapped_result as *const (), &OVERLAPPED_RESULT);
        hooks::enable();
        log(&format!("network hooks: sendto {a}, WSASendTo {b}, connect {c}, WSAConnect {d}"));
        log(&format!("receive hooks: recvfrom {e}, WSARecvFrom {f}, WSAGetOverlappedResult {g}"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(last: u8, port: u16) -> Endpoint {
        Endpoint { ip: [10, 0, 0, last], port }
    }

    fn address(ip: Ipv4Addr, port: u16) -> SOCKADDR_IN {
        let mut a: SOCKADDR_IN = unsafe { std::mem::zeroed() };
        a.sin_family = AF_INET;
        a.sin_port = port.to_be();
        a.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());
        a
    }

    #[test]
    fn the_first_replacement_wins_and_all_copies_go() {
        let replace = |e| SendDecision { replace: e, flags: REPLACE, ..Default::default() };
        let copy = |e| SendDecision { copy: e, flags: COPY, ..Default::default() };
        let decisions = [SendDecision::default(), copy(at(1, 1)), replace(at(2, 2)), replace(at(3, 3)), copy(at(4, 4))];
        assert_eq!(combine(&decisions), (Some(at(2, 2)), vec![at(1, 1), at(4, 4)]));
        assert_eq!(combine(&[SendDecision::default()]), (None, vec![]));
    }

    #[test]
    fn redirects_and_rewrites_keep_the_rest_of_the_address() {
        let original = address(Ipv4Addr::new(10, 0, 0, 255), 9100);
        let changed = unsafe { readdressed(pointer(&original), at(7, 9101)) };
        let (seen, plain) = unsafe { endpoint(pointer(&changed)) }.unwrap();
        assert_eq!((seen, plain), (at(7, 9101), true));
        assert_eq!(changed.sin_family, AF_INET);
    }

    unsafe extern "system" fn rewrite(_via: u32, from: *mut Endpoint) {
        (*from).ip = [10, 0, 0, 9];
    }

    #[test]
    fn a_mod_can_change_the_reported_sender() {
        MODS.add(Mod { send: None, receive: Some(rewrite), connect: None });
        let mut from = address(Ipv4Addr::new(10, 0, 0, 1), 9100);
        unsafe { received(VIA_RECVFROM, &mut from as *mut SOCKADDR_IN as *mut SOCKADDR) };
        let (seen, _) = unsafe { endpoint(pointer(&from)) }.unwrap();
        assert_eq!(seen, at(9, 9100));
    }
}
