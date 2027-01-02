//! Loads another map for a co-op mission than the one chosen in the menu, once
//! both copies want the same.
//!
//! Before a mission starts the copies tell each other what they mean to load.
//! They do it from a socket of their own, on a port `SHIFT` away from the one
//! the game uses, to the same place on the partner's side. The game never sees
//! these messages, and a copy without them leaves the port closed. Each message
//! also says what was last heard, so a copy acts only when it knows that both
//! have heard each other. Nothing is sent unless a mod has named a map.
//!
//! The game is then given the other map's files when it opens the chosen one's.
//! It still calls the mission by the chosen one's name. Its scripts ask for that
//! name, to make the mission's variables among other things, and get the other
//! one. Its text is also looked up under the name, so those lookups are given the
//! other one too. Nothing on disk changes.

use crate::{bind, draw, frame, hooks, lock, log, mission_list, net, world, world::natives};
use splinter_api_sdk::{is_versus, signature, wide};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinSock::{WSAGetLastError, WSASetLastError, SOCKADDR_IN};

/// How far the port of our socket is from the game's.
const SHIFT: u16 = 10_000;
const MAGIC: &str = "SCMAP1";
/// How long a partner, or what they last said, is taken to be there.
const FRESH: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_millis(200);
const NOTICE: Duration = Duration::from_secs(30);
/// The files of a map that are swapped, after its name.
const FILES: [&str; 3] = [".scl", "_sound.occ", "_sound.uns"];
/// The map of the menus, which ends a mission.
const MENU: &str = "menu.scl";

/// A mod has used this.
static WANTED: AtomicBool = AtomicBool::new(false);
/// The map to load for each map of the menu, both in lower case.
static CHOICES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
/// Where the game has sent to: its own port and the partner, with when.
static PEERS: Mutex<BTreeMap<(u16, SocketAddrV4), Instant>> = Mutex::new(BTreeMap::new());
/// What the partner last said: their choices, and the ones of ours they heard.
static HEARD: Mutex<Option<(Instant, String, String)>> = Mutex::new(None);
/// What was decided for each map of the menu since the menu was last loaded.
static DECIDED: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
/// A mission is being loaded, or played, on a map both copies chose.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static PANEL: AtomicU32 = AtomicU32::new(0);
static NOTICE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// The game's lookup of a text by section, key and file.
const LOCALIZE: &str = "81 ec 04 02 00 00 a1 ?? ?? ?? ?? 89 84 24 00 02 00 00 a1 ?? ?? ?? ?? 56 8b f0 81 e6 ff 00 00 00 c1 e6 0b";

type LocalizeFn = unsafe extern "C" fn(*const u16, *const u16, *const u16, *const u16, i32, i32) -> *const u16;
static LOCALIZED: AtomicUsize = AtomicUsize::new(0);
/// The game's function that scripts ask for the map's name.
static NAMED: AtomicUsize = AtomicUsize::new(0);

/// Whether the file and network hooks are needed.
pub fn wanted() -> bool {
    WANTED.load(Relaxed)
}

/// Whether the mission is on a map both copies chose, which also says that the
/// partner's SplinterAPI does this.
pub fn active() -> bool {
    ACTIVE.load(Relaxed)
}

/// A map name as a mod may give it: no folder and no extension.
pub(crate) fn name(text: &str) -> Option<String> {
    let plain = !text.is_empty() && text.len() <= 64 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    plain.then(|| text.to_ascii_lowercase())
}

/// Sets or, with no `to`, takes back what to load for the menu's `from`.
fn choose(choices: &mut BTreeMap<String, String>, from: &str, to: &str) -> bool {
    let Some(from) = name(from) else { return false };
    if to.is_empty() {
        choices.remove(&from);
        return true;
    }
    let Some(to) = name(to) else { return false };
    choices.insert(from, to);
    true
}

/// # Safety
/// The pointers must hold as many UTF-16 units as said, or the length be zero.
pub unsafe extern "system" fn coop_map(from: *const u16, from_len: usize, to: *const u16, to_len: usize) -> bool {
    let text = |at: *const u16, len: usize| {
        if len == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(at, len)) }
    };
    if is_versus() {
        return false;
    }
    if !choose(&mut lock(&CHOICES), &text(from, from_len), &text(to, to_len)) {
        return false;
    }
    start();
    true
}

pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        WANTED.store(true, Relaxed);
        // for the random numbers of the mission
        if let Err(message) = frame::hook() {
            log(&format!("co-op map: {message}"));
        }
        PANEL.store(draw::panel_create(), Relaxed);
        hooks::requested();
        if let Err(message) = unsafe { hook_text() } {
            log(&format!("co-op map: its text is left under the menu's map: {message}"));
        }
        std::thread::spawn(talk);
    });
}

unsafe fn hook_text() -> Result<(), String> {
    let lookup = signature::locate(LOCALIZE)?;
    let ok = hooks::create_at(lookup, on_localize as *const (), &LOCALIZED) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// The text file to look in instead of `file`, when it is the one of a map that
/// was swapped.
fn renamed(choices: &BTreeMap<String, String>, decided: &BTreeMap<String, bool>, file: &str) -> Option<String> {
    let at = file.rfind(['\\', '/']).map_or(0, |at| at + 1);
    let from = file[at..].to_ascii_lowercase();
    let to = decided.get(&from).filter(|&&swapped| swapped).and_then(|_| choices.get(&from))?;
    Some(format!("{}{to}", &file[..at]))
}

/// The game calls both of the solo Seoul missions "SEOUL", which cannot be told
/// apart in one list. The number to put after the name of the one `file` is of.
fn number(section: &str, key: &str, file: &str) -> Option<(&'static str, char)> {
    if !section.eq_ignore_ascii_case("GENERAL") || !key.eq_ignore_ascii_case("MapName") {
        return None;
    }
    let map = file[file.rfind(['\\', '/']).map_or(0, |at| at + 1)..].to_ascii_lowercase();
    [("08_seoulone", '1'), ("09_seoultwo", '2')].into_iter().find(|(seoul, _)| *seoul == map)
}

unsafe fn text(at: *const u16) -> String {
    if at.is_null() {
        return String::new();
    }
    let len = (0..).take_while(|&i| *at.add(i) != 0).count();
    String::from_utf16_lossy(std::slice::from_raw_parts(at, len))
}

/// `name` with a number, kept for good as the game may hold on to it.
fn numbered(name: String, number: char) -> *const u16 {
    static NAMES: Mutex<BTreeMap<String, &'static [u16]>> = Mutex::new(BTreeMap::new());
    let name = format!("{name} {number}");
    lock(&NAMES).entry(name.clone()).or_insert_with(|| wide(&name).leak()).as_ptr()
}

unsafe extern "C" fn on_localize(section: *const u16, key: *const u16, file: *const u16, language: *const u16, optional: i32, place: i32) -> *const u16 {
    let game: LocalizeFn = std::mem::transmute(LOCALIZED.load(Relaxed));
    let asked = text(file);
    let other = (active() && !file.is_null()).then(|| {
        let choices = lock(&CHOICES).clone();
        renamed(&choices, &lock(&DECIDED), &asked)
    });
    let other = other.flatten();
    // the game copies what it needs from the name before it returns
    let other_wide = other.as_deref().map(wide);
    let found = game(section, key, other_wide.as_ref().map_or(file, |w| w.as_ptr()), language, optional, place);
    // only the missions a mod put in the co-op list
    match number(&text(section), &text(key), other.as_deref().unwrap_or(&asked)) {
        Some((map, number)) if !found.is_null() && crate::mission_list::added(map) => numbered(text(found), number),
        _ => found,
    }
}

/// Not done with the other hooks: the game fills its table of functions later,
/// though before it opens a map.
fn hook_name() {
    static HOOKED: Once = Once::new();
    HOOKED.call_once(|| {
        let hooked = unsafe { natives::at(natives::MAP_NAME) }.and_then(|function| {
            let ok = unsafe { hooks::create_at(function, on_map_name as *const (), &NAMED) && hooks::enable() };
            ok.then_some(()).ok_or_else(|| "the hook failed".into())
        });
        if let Err(message) = hooked {
            log(&format!("co-op map: its scripts take it for the menu's map: {message}"));
        }
    });
}

/// The name scripts are given instead of `name`, when it is that of a map that was
/// swapped. What follows a dot is kept.
fn map_name(choices: &BTreeMap<String, String>, decided: &BTreeMap<String, bool>, name: &str) -> Option<String> {
    let (map, rest) = name.split_at(name.find('.').unwrap_or(name.len()));
    Some(renamed(choices, decided, map)? + rest)
}

/// The mission's variables are a script class named after the map, so a swapped
/// map left with the menu's name has none, and its objectives are never counted.
unsafe extern "thiscall" fn on_map_name(object: *const u8, frame: *mut c_void, result: *mut c_void) {
    let game: natives::Native = std::mem::transmute(NAMED.load(Relaxed));
    game(object, frame, result);
    let text = &*result.cast::<natives::Text>();
    if !active() || text.len <= 1 {
        return;
    }
    let name = String::from_utf16_lossy(std::slice::from_raw_parts(text.data, text.len as usize - 1));
    let choices = lock(&CHOICES).clone();
    let other = map_name(&choices, &lock(&DECIDED), &name);
    if let Some(other) = other.filter(|other| other.is_ascii()) {
        natives::assign(object, result, &other);
    }
}

/// The port for our messages that goes with a port of the game's.
pub(crate) fn side(port: u16) -> u16 {
    if port >= 32_768 { port - SHIFT } else { port + SHIFT }
}

/// Our choices as sent.
fn told(choices: &BTreeMap<String, String>) -> String {
    choices.iter().map(|(from, to)| format!("{from}={to}")).collect::<Vec<_>>().join(";")
}

fn message(mine: &str, theirs: &str) -> String {
    format!("{MAGIC}\n{mine}\n{theirs}")
}

/// The sender's choices and the ones of ours they heard.
fn parse(data: &[u8]) -> Option<(String, String)> {
    let mut lines = std::str::from_utf8(data).ok()?.split('\n');
    if lines.next()? != MAGIC {
        return None;
    }
    let (theirs, heard) = (lines.next()?.to_string(), lines.next()?.to_string());
    lines.next().is_none().then_some((theirs, heard))
}

/// Whether the partner chose as we did and knows it.
fn agreed(mine: &str, theirs: &str, heard: &str) -> bool {
    !mine.is_empty() && theirs == mine && heard == mine
}

/// The game sends from `socket` to `to`.
pub unsafe fn sent(socket: usize, to: &SOCKADDR_IN) {
    if !wanted() {
        return;
    }
    let ip = Ipv4Addr::from(to.sin_addr.S_un.S_addr.to_ne_bytes());
    if ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
        return;
    }
    let error = WSAGetLastError();
    // the real one, so that two hosts on one PC get sockets of their own
    let found = bind::real_port(socket);
    WSASetLastError(error);
    if let Some(own) = found {
        let peer = SocketAddrV4::new(ip, u16::from_be(to.sin_port));
        lock(&PEERS).insert((own, peer), Instant::now());
    }
}

/// Exchanges messages with the partner, on its own thread.
fn talk() {
    let mut sockets: BTreeMap<u16, Option<UdpSocket>> = BTreeMap::new();
    loop {
        std::thread::sleep(EVERY);
        if lock(&NOTICE_UNTIL).is_some_and(|until| Instant::now() >= until) {
            *lock(&NOTICE_UNTIL) = None;
            notice("");
        }
        let peers: Vec<(u16, SocketAddrV4)> = {
            let mut peers = lock(&PEERS);
            peers.retain(|_, seen| seen.elapsed() < FRESH);
            peers.keys().copied().collect()
        };
        let mine = told(&lock(&CHOICES));
        for (own, peer) in &peers {
            let socket = sockets.entry(side(*own)).or_insert_with(|| {
                let made = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, side(*own))).and_then(|s| s.set_nonblocking(true).map(|()| s));
                made.map_err(|e| log(&format!("co-op map: cannot use port {}: {e}", side(*own)))).ok()
            });
            let Some(socket) = socket else { continue };
            let theirs = lock(&HEARD).as_ref().map_or(String::new(), |h| h.1.clone());
            net::send_unseen(socket, message(&mine, &theirs).as_bytes(), SocketAddrV4::new(*peer.ip(), side(peer.port())));
        }
        for socket in sockets.values().flatten() {
            let mut data = [0; 1024];
            // an error here is a port the partner does not listen on
            for _ in 0..32 {
                let Some((len, from)) = net::receive_unseen(socket, &mut data) else { break };
                if !peers.iter().any(|(_, peer)| *peer.ip() == from) {
                    continue;
                }
                if let Some((theirs, heard)) = parse(&data[..len]) {
                    *lock(&HEARD) = Some((Instant::now(), theirs, heard));
                }
            }
        }
    }
}

fn notice(text: &str) {
    let text = wide(text);
    let len = text.len() - 1; // without the terminator
    unsafe { draw::panel_set(PANEL.load(Relaxed), text.as_ptr(), len) };
}

/// The file name of a path, in lower case.
fn file_of(path: &[u16]) -> (usize, String) {
    let start = path.iter().rposition(|&c| c == '\\' as u16 || c == '/' as u16).map_or(0, |at| at + 1);
    (start, String::from_utf16_lossy(&path[start..]).to_ascii_lowercase())
}

/// Which of the menu's maps `file` belongs to, and what would be opened instead.
fn swapped(choices: &BTreeMap<String, String>, file: &str) -> Option<(String, String)> {
    choices.iter().find_map(|(from, to)| {
        let rest = file.strip_prefix(from.as_str())?;
        FILES.contains(&rest).then(|| (from.clone(), format!("{to}{rest}")))
    })
}

/// Whether to load the chosen map in place of `from`, decided once a mission.
fn decide(from: &str) -> bool {
    if let Some(&decided) = lock(&DECIDED).get(from) {
        return decided;
    }
    // with no partner this is single player, which is left alone
    if !lock(&PEERS).values().any(|seen| seen.elapsed() < FRESH) {
        return false;
    }
    let mine = told(&lock(&CHOICES));
    let both = lock(&HEARD)
        .as_ref()
        .is_some_and(|(at, theirs, heard)| at.elapsed() < FRESH && agreed(&mine, theirs, heard));
    lock(&DECIDED).insert(from.to_string(), both);
    ACTIVE.store(both, Relaxed);
    let map = lock(&CHOICES).get(from).cloned();
    if let Err(message) = unsafe { world::second::allow(map.as_deref().filter(|_| both)) } {
        log(&format!("co-op map: {message}"));
    }
    if both {
        hook_name();
        log(&format!("co-op map: loading the map chosen for {from}"));
    } else {
        log(&format!("co-op map: the partner has not chosen the same, loading {from}"));
        notice("Co-op: your partner has not chosen the same map.\nLoading the map from the menu.");
        *lock(&NOTICE_UNTIL) = Some(Instant::now() + NOTICE);
    }
    both
}

/// Has `map`, a mission added to the co-op list, take two players when there is
/// a partner to play it with. Alone it is the single player mission.
fn two_players(map: &str) {
    if active() || !lock(&PEERS).values().any(|seen| seen.elapsed() < FRESH) {
        return;
    }
    ACTIVE.store(true, Relaxed);
    log(&format!("co-op map: two players on {map}"));
    if let Err(message) = unsafe { world::second::allow(Some(map)) } {
        log(&format!("co-op map: {message}"));
    }
}

fn menu_loaded() {
    lock(&DECIDED).clear();
    // the partner of the mission that ended does not make the next one co-op
    lock(&PEERS).clear();
    if ACTIVE.swap(false, Relaxed) {
        if let Err(message) = unsafe { world::second::allow(None) } {
            log(&format!("co-op map: {message}"));
        }
    }
}

/// The path to open in place of `path`, when the game opens a file of a map that
/// is to be swapped.
pub fn redirect(path: &[u16]) -> Option<Vec<u16>> {
    if !wanted() {
        return None;
    }
    let (start, file) = file_of(path);
    if file == MENU {
        menu_loaded();
        return None;
    }
    if let Some(map) = FILES.iter().find_map(|end| file.strip_suffix(end)).filter(|map| mission_list::added(map)) {
        two_players(map);
        return None;
    }
    let choices = lock(&CHOICES).clone();
    let (from, instead) = swapped(&choices, &file)?;
    decide(&from).then(|| path[..start].iter().copied().chain(instead.encode_utf16()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices() -> BTreeMap<String, String> {
        let mut all = BTreeMap::new();
        assert!(choose(&mut all, "01_Panama", "01_Lighthouse"));
        all
    }

    #[test]
    fn the_two_seoul_missions_get_numbers() {
        assert_eq!(number("GENERAL", "MapName", r"Localization\08_SeoulOne"), Some(("08_seoulone", '1')));
        assert_eq!(number("general", "mapname", "09_seoultwo"), Some(("09_seoultwo", '2')));
        assert_eq!(number("GENERAL", "MapName", r"Localization\02_Seoulthree"), None);
        assert_eq!(number("GENERAL", "Briefing", r"Localization\08_SeoulOne"), None);
    }

    #[test]
    fn scripts_are_given_the_name_of_the_map_that_was_loaded() {
        let choices = BTreeMap::from([("01_panama".to_string(), "01_lighthouse".to_string())]);
        let swapped = BTreeMap::from([("01_panama".to_string(), true)]);
        let of = |name: &str| map_name(&choices, &swapped, name);
        assert_eq!(of("01_Panama").as_deref(), Some("01_lighthouse"));
        assert_eq!(of("01_Panama.unr").as_deref(), Some("01_lighthouse.unr"));
        assert_eq!(of("02_Seoul"), None);
        assert_eq!(map_name(&choices, &BTreeMap::new(), "01_Panama"), None, "not swapped");
    }

    #[test]
    fn the_three_files_of_a_map_are_swapped() {
        let of = |file: &str| swapped(&choices(), file).map(|(_, to)| to);
        assert_eq!(of("01_panama.scl").as_deref(), Some("01_lighthouse.scl"));
        assert_eq!(of("01_panama_sound.occ").as_deref(), Some("01_lighthouse_sound.occ"));
        assert_eq!(of("01_panama_sound.uns").as_deref(), Some("01_lighthouse_sound.uns"));
        assert_eq!(of("01_panama.utx"), None);
        assert_eq!(of("01_panama_coop.scl"), None);
        assert_eq!(of("02_seoul.scl"), None);
    }

    #[test]
    fn a_swapped_map_s_text_is_looked_up_under_its_own_name() {
        let swapped = BTreeMap::from([("01_panama".to_string(), true)]);
        let of = |file: &str| renamed(&choices(), &swapped, file);
        assert_eq!(of(r"Localization\01_Panama").as_deref(), Some(r"Localization\01_lighthouse"));
        assert_eq!(of(r"Localization\P_01_Panama"), None);
        assert_eq!(renamed(&choices(), &BTreeMap::new(), r"Localization\01_Panama"), None, "not swapped");
    }

    #[test]
    fn only_the_file_name_of_a_path_counts() {
        let path: Vec<u16> = r"C:\Game\Data\Maps\01_Panama.SCL".encode_utf16().collect();
        let (start, file) = file_of(&path);
        assert_eq!(String::from_utf16_lossy(&path[..start]), r"C:\Game\Data\Maps\");
        assert_eq!(file, "01_panama.scl");
    }

    #[test]
    fn a_choice_can_be_taken_back_and_folders_are_refused() {
        let mut all = choices();
        assert!(!choose(&mut all, r"..\01_Panama", "01_Lighthouse"));
        assert!(!choose(&mut all, "01_Panama", "01_Lighthouse.scl"));
        assert!(!choose(&mut all, "", "01_Lighthouse"));
        assert_eq!(told(&all), "01_panama=01_lighthouse");
        assert!(choose(&mut all, "01_PANAMA", ""));
        assert_eq!(told(&all), "");
    }

    #[test]
    fn both_must_choose_the_same_and_have_heard_it() {
        let mine = "a=b";
        assert!(agreed(mine, "a=b", "a=b"));
        assert!(!agreed(mine, "a=c", "a=b"), "another map");
        assert!(!agreed(mine, "a=b", ""), "not heard yet");
        assert!(!agreed("", "", ""), "nothing chosen");
    }

    #[test]
    fn a_message_is_read_back_and_others_are_not() {
        let sent = message("a=b", "");
        assert_eq!(parse(sent.as_bytes()), Some(("a=b".into(), String::new())));
        assert_eq!(parse(b"SCMAP2\na=b\n"), None);
        assert_eq!(parse(b"SCMAP1\na=b"), None);
        assert_eq!(parse(&[0xff, 0]), None);
    }

    #[test]
    fn our_port_is_beside_the_game_s() {
        assert_eq!(side(9103), 19103);
        assert_eq!(side(65294), 55294);
        assert_eq!(side(32767), 42767);
        assert_eq!(side(32768), 22768);
    }
}
