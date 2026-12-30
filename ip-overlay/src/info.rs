//! Worker thread that collects the addresses and sockets once a second.

use crate::redirect::{CALLS, HEARD, PEERS};
use crate::screen::FRAMES;
use crate::settings::{self, log, wide};
use crate::{lock, DISPLAY, NETWORK_ACTIVE};
use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Networking::WinSock::{WSAStartup, AF_INET, SOCKADDR_IN, WSADATA};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

type Sockets = BTreeSet<(Ipv4Addr, u16)>; // (local ip, port)

fn ip(raw: u32) -> Ipv4Addr {
    Ipv4Addr::from(raw.to_ne_bytes())
}

/// Calls a "give me the size, then the data" Windows function. The buffer is u64
/// so that the structures in it are aligned.
fn query(mut call: impl FnMut(*mut u64, &mut u32) -> u32) -> Option<Vec<u64>> {
    let mut size = 32 * 1024u32;
    for _ in 0..3 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        size = (buf.len() * 8) as u32;
        if call(buf.as_mut_ptr(), &mut size) == 0 {
            return Some(buf);
        }
        size += 4096;
    }
    None
}

/// UDP sockets and listening TCP sockets that belong to this process.
fn own_sockets() -> (Sockets, Sockets) {
    let (mut udp, mut tcp) = (Sockets::new(), Sockets::new());
    let pid = unsafe { GetCurrentProcessId() };
    let port = |raw: u32| u16::from_be(raw as u16);
    if let Some(buf) = query(|p, size| unsafe {
        GetExtendedUdpTable(p.cast(), size, 0, AF_INET as u32, UDP_TABLE_OWNER_PID, 0)
    }) {
        unsafe {
            let t = buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID;
            let first = std::ptr::addr_of!((*t).table) as *const MIB_UDPROW_OWNER_PID;
            for row in std::slice::from_raw_parts(first, (*t).dwNumEntries as usize) {
                if row.dwOwningPid == pid {
                    udp.insert((ip(row.dwLocalAddr), port(row.dwLocalPort)));
                }
            }
        }
    }
    if let Some(buf) = query(|p, size| unsafe {
        GetExtendedTcpTable(p.cast(), size, 0, AF_INET as u32, TCP_TABLE_OWNER_PID_LISTENER, 0)
    }) {
        unsafe {
            let t = buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
            let first = std::ptr::addr_of!((*t).table) as *const MIB_TCPROW_OWNER_PID;
            for row in std::slice::from_raw_parts(first, (*t).dwNumEntries as usize) {
                if row.dwOwningPid == pid {
                    tcp.insert((ip(row.dwLocalAddr), port(row.dwLocalPort)));
                }
            }
        }
    }
    (udp, tcp)
}

/// Addresses of the adapters that are up, with their names.
pub fn adapters() -> Vec<(String, Ipv4Addr)> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut found = Vec::new();
    let Some(buf) = query(|p, size| unsafe {
        GetAdaptersAddresses(AF_INET as u32, flags, null(), p.cast(), size)
    }) else {
        return found;
    };
    unsafe {
        let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(adapter) = a.as_ref() {
            a = adapter.Next;
            if adapter.OperStatus != IfOperStatusUp || adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let mut len = 0;
            while *adapter.FriendlyName.add(len) != 0 {
                len += 1;
            }
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(adapter.FriendlyName, len));
            let name = name.split(" [").next().unwrap_or_default(); // drops ZeroTier's network id
            let name = match name.char_indices().nth(28) {
                Some(_) => name.chars().take(27).chain(Some('~')).collect(),
                None => name.to_string(),
            };
            let mut unicast = adapter.FirstUnicastAddress;
            while let Some(u) = unicast.as_ref() {
                unicast = u.Next;
                let address = ip((*(u.Address.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr);
                if !address.is_link_local() {
                    found.push((name.clone(), address));
                }
            }
        }
    }
    found
}

/// One line per socket, saying which network it is bound to.
fn socket_lines(out: &mut Vec<String>, protocol: &str, sockets: &Sockets, names: &BTreeMap<Ipv4Addr, String>) {
    for (n, (address, port)) in sockets.iter().enumerate() {
        if n == 6 {
            out.push("  ...".into());
            break;
        }
        let place = if address.is_unspecified() {
            "all networks".into()
        } else if address.is_loopback() {
            "this PC only".into()
        } else if let Some(name) = names.get(address) {
            format!("{name} only")
        } else {
            "unknown adapter".into()
        };
        out.push(format!("  {protocol}  {address}:{port}  ({place})"));
    }
}

fn fetch_public_ip() -> Option<String> {
    unsafe {
        let session = WinHttpOpen(wide("ipoverlay").as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0);
        let connection = WinHttpConnect(session, wide("api.ipify.org").as_ptr(), 443, 0);
        let request = WinHttpOpenRequest(connection, wide("GET").as_ptr(), wide("/").as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE);
        let mut body = [0u8; 64];
        let mut got = 0;
        let ok = !request.is_null()
            && WinHttpSendRequest(request, null(), 0, null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request, null_mut()) != 0
            && WinHttpReadData(request, body.as_mut_ptr().cast(), 63, &mut got) != 0;
        for handle in [request, connection, session] {
            if !handle.is_null() {
                WinHttpCloseHandle(handle);
            }
        }
        // parsing rejects anything that is not an address, such as an error page
        let text = std::str::from_utf8(&body[..got as usize]).ok()?;
        ok.then(|| text.trim().parse::<Ipv4Addr>().ok().map(|a| a.to_string()))?
    }
}

/// How long without a packet or a frame before it is worth a line in the log.
const QUIET: Duration = Duration::from_secs(3);

/// Logs senders that have gone quiet. `note_sender` logs their return.
fn log_silences() {
    let mut silent = Vec::new();
    for (&(ip, port), (last, logged)) in lock(&HEARD).iter_mut() {
        if !*logged && last.elapsed() >= QUIET {
            *logged = true;
            silent.push(format!("nothing from {ip} port {port} for {} s", last.elapsed().as_secs()));
        }
    }
    for message in silent {
        log(&message);
    }
}

pub fn run() {
    unsafe {
        let mut data: WSADATA = std::mem::zeroed();
        WSAStartup(0x0202, &mut data);
    }
    let (mut had_network, mut asked_public, mut public_ip) = (false, false, None);
    let mut ticks = 0u32;
    let (mut frames, mut drawn_at, mut stalled) = (0, Instant::now(), false);
    loop {
        log_silences();
        let now = FRAMES.load(Relaxed);
        if now != frames {
            if stalled {
                log(&format!("drawing again after {} s", drawn_at.elapsed().as_secs()));
            }
            (frames, drawn_at, stalled) = (now, Instant::now(), false);
        } else if frames != 0 && !stalled && drawn_at.elapsed() >= QUIET {
            stalled = true;
            log(&format!("no frame drawn for {} s", drawn_at.elapsed().as_secs()));
        }

        let (udp, tcp) = own_sockets();
        let peers: Vec<String> = {
            let mut peers = lock(&PEERS);
            peers.retain(|_, seen| seen.elapsed() < Duration::from_secs(30));
            peers.keys().take(6).map(|(ip, port)| format!("  {ip}  port {port}")).collect()
        };

        let active = !udp.is_empty() || !peers.is_empty();
        if active && settings::get().public_ip && !asked_public {
            asked_public = true;
            public_ip = fetch_public_ip();
        }

        let mut lines = vec!["YOUR IP ADDRESS".to_string()];
        let mut names = BTreeMap::new();
        for (name, address) in adapters() {
            lines.push(format!("{name}:  {address}"));
            names.insert(address, name);
        }
        if let Some(address) = &public_ip {
            lines.push(format!("Public (internet):  {address}"));
        }
        if !udp.is_empty() || !tcp.is_empty() {
            lines.push("GAME IS LISTENING ON".into());
            socket_lines(&mut lines, "UDP", &udp, &names);
            socket_lines(&mut lines, "TCP", &tcp, &names);
        }
        let shown_peers = peers.len();
        if !peers.is_empty() {
            lines.push("CONNECTING / CONNECTED TO".into());
            lines.extend(peers);
        }

        if active != had_network {
            had_network = active;
            log(&format!(
                "network {} (udp sockets {}, listening tcp {}, peers {shown_peers})",
                if active { "active" } else { "idle" },
                udp.len(),
                tcp.len()
            ));
        }
        if active {
            ticks += 1;
            if ticks % 15 == 0 {
                let c: Vec<u32> = CALLS.iter().map(|c| c.load(Relaxed)).collect();
                log(&format!(
                    "calls so far: sendto {}, WSASendTo {}, connect {}, WSAConnect {}; peers on screen {shown_peers}",
                    c[0], c[1], c[2], c[3]
                ));
            }
        }

        NETWORK_ACTIVE.store(active, Relaxed);
        {
            let mut display = lock(&DISPLAY);
            if display.lines != lines {
                display.lines = lines;
                display.version = display.version.wrapping_add(1);
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}
