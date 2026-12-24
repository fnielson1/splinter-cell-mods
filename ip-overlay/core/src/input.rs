//! The hotkey (F10): shows or hides the box, and in co-op menus opens the field
//! for the host's address.
//!
//! Keys are read with GetAsyncKeyState, and hidden from the game while typing by
//! hooking both ways it can receive them: window messages and DirectInput.

use crate::hook::{create_hook_at, join_ip, set_join_ip};
use crate::settings::{self, log};
use crate::{lock, visible, IN_MISSION, OVERRIDE};
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYFIRST, WM_KEYLAST};

const BACKSPACE: i32 = 0x08;
const ENTER: i32 = 0x0D;
const ESCAPE: i32 = 0x1B;

struct Entry {
    typing: Option<String>,
    /// The field still holds the saved address, which typing replaces.
    prefilled: bool,
    in_mission: bool,
    was_down: [bool; 256],
    released: Option<Instant>,
}

static ENTRY: Mutex<Entry> = Mutex::new(Entry { typing: None, prefilled: false, in_mission: false, was_down: [false; 256], released: None });
/// True from opening the field until shortly after the keys that ended the entry are released,
/// so the game never sees the Enter or Escape. Versus acts on the release, which
/// can reach it after the key is already up.
static BLOCK: AtomicBool = AtomicBool::new(false);
/// Bumps whenever the prompt changes.
pub static REVISION: AtomicU32 = AtomicU32::new(0);

pub fn typing() -> bool {
    lock(&ENTRY).typing.is_some()
}

/// Joining by address only works in co-op, from the menus.
fn can_join() -> bool {
    static VERSUS: OnceLock<bool> = OnceLock::new();
    let versus = *VERSUS.get_or_init(|| {
        std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().to_lowercase().contains("scct_versus"))
    });
    !versus && !IN_MISSION.load(Relaxed)
}

fn key_name() -> String {
    match settings::get().hotkey {
        key @ 0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => "Hotkey".into(),
    }
}

/// Lines to add under the overlay.
pub fn prompt() -> Vec<String> {
    let key = key_name();
    match &lock(&ENTRY).typing {
        Some(text) => vec![format!("TYPE HOST IP: {text}_"), format!("  Enter = OK   Esc = cancel   {key} = hide")],
        None if !can_join() => Vec::new(),
        None => match join_ip() {
            Some(ip) => vec![format!("JOINING VIA {ip}  ({key} to change)")],
            None => vec![format!("{key} = type a host's IP")],
        },
    }
}

fn character(key: i32) -> Option<char> {
    match key {
        0x30..=0x39 => char::from_digit((key - 0x30) as u32, 10), // top row
        0x60..=0x69 => char::from_digit((key - 0x60) as u32, 10), // number pad
        0xBE | 0x6E => Some('.'),
        _ => None,
    }
}

/// Called once per frame. `focused` says whether the game has the keyboard.
pub fn poll(focused: bool) {
    let hotkey = settings::get().hotkey & 0xFF;
    let shown = visible(); // before locking: it asks whether the field is open
    let mut guard = lock(&ENTRY);
    let entry = &mut *guard; // so that its fields can be borrowed separately
    let mut pressed = Vec::new();
    let mut any_down = false;
    for key in [hotkey, BACKSPACE, ENTER, ESCAPE, 0xBE, 0x6E].into_iter().chain(0x30..=0x39).chain(0x60..=0x69) {
        let down = unsafe { GetAsyncKeyState(key) } < 0;
        any_down |= down;
        if down && !entry.was_down[key as usize] && focused {
            pressed.push(key);
        }
        entry.was_down[key as usize] = down;
    }
    // a starting mission closes the field and hides the box again by itself
    let in_mission = IN_MISSION.load(Relaxed);
    if in_mission && !entry.in_mission {
        entry.typing = None;
        OVERRIDE.store(-1, Relaxed);
        REVISION.fetch_add(1, Relaxed);
    }
    entry.in_mission = in_mission;
    for key in pressed {
        let prefilled = entry.prefilled;
        match entry.typing.as_mut() {
            None if key != hotkey => continue,
            None if can_join() => {
                let saved = join_ip().map(|ip| ip.to_string()).unwrap_or_default();
                entry.prefilled = !saved.is_empty();
                entry.typing = Some(saved);
                OVERRIDE.store(1, Relaxed);
                BLOCK.store(true, Relaxed);
            }
            // nothing to type here, so one press flips what is on screen
            None => OVERRIDE.store(if shown { 0 } else { 1 }, Relaxed),
            Some(_) if key == hotkey => {
                entry.typing = None;
                OVERRIDE.store(0, Relaxed);
            }
            Some(text) => match key {
                ESCAPE => entry.typing = None,
                BACKSPACE => {
                    if prefilled {
                        text.clear();
                        entry.prefilled = false;
                    } else {
                        text.pop();
                    }
                }
                ENTER => {
                    // an empty entry clears the address; an incomplete one stays open
                    if text.is_empty() {
                        set_join_ip(None);
                        entry.typing = None;
                    } else if let Ok(ip) = text.parse::<Ipv4Addr>() {
                        set_join_ip(Some(ip));
                        log(&format!("typed host address {ip}"));
                        entry.typing = None;
                    }
                }
                _ => {
                    if let Some(c) = character(key) {
                        if prefilled {
                            text.clear();
                            entry.prefilled = false;
                        }
                        if text.len() < 15 {
                            text.push(c);
                        }
                    }
                }
            },
        }
        REVISION.fetch_add(1, Relaxed);
    }
    if entry.typing.is_some() || any_down {
        entry.released = None;
    } else if BLOCK.load(Relaxed) && entry.released.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(300) {
        BLOCK.store(false, Relaxed);
    }
}

// ---- hiding keys from the game ---------------------------------------------

type PeekMessage = unsafe extern "system" fn(*mut MSG, *mut c_void, u32, u32, u32) -> i32;
type GetState = unsafe extern "system" fn(*mut c_void, u32, *mut u8) -> i32;
type GetData = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> i32;

/// The ANSI and wide versions of each function are hooked separately, so each
/// needs its own place for the original.
macro_rules! blockers {
    ($peek:ident, $state:ident, $data:ident, $peek_orig:ident, $state_orig:ident, $data_orig:ident) => {
        static $peek_orig: AtomicUsize = AtomicUsize::new(0);
        static $state_orig: AtomicUsize = AtomicUsize::new(0);
        static $data_orig: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn $peek(msg: *mut MSG, window: *mut c_void, min: u32, max: u32, remove: u32) -> i32 {
            let f: PeekMessage = std::mem::transmute($peek_orig.load(Relaxed));
            let result = f(msg, window, min, max, remove);
            if result != 0 && BLOCK.load(Relaxed) && (WM_KEYFIRST..=WM_KEYLAST).contains(&(*msg).message) {
                (*msg).message = 0;
            }
            result
        }

        unsafe extern "system" fn $state(device: *mut c_void, size: u32, out: *mut u8) -> i32 {
            let f: GetState = std::mem::transmute($state_orig.load(Relaxed));
            let result = f(device, size, out);
            // 256 bytes is the keyboard's state
            if result >= 0 && size == 256 && BLOCK.load(Relaxed) {
                std::ptr::write_bytes(out, 0, 256);
            }
            result
        }

        unsafe extern "system" fn $data(device: *mut c_void, size: u32, out: *mut c_void, count: *mut u32, flags: u32) -> i32 {
            let f: GetData = std::mem::transmute($data_orig.load(Relaxed));
            let result = f(device, size, out, count, flags);
            // still read, so the keys do not pile up in the buffer
            if result >= 0 && !count.is_null() && BLOCK.load(Relaxed) {
                *count = 0;
            }
            result
        }
    };
}

blockers!(peek_a, state_a, data_a, PEEK_A, STATE_A, DATA_A);
blockers!(peek_w, state_w, data_w, PEEK_W, STATE_W, DATA_W);

/// Addresses of GetDeviceState and GetDeviceData, found by making a keyboard
/// device of our own.
unsafe fn device_functions(wide: bool) -> Option<(*mut c_void, *mut c_void)> {
    type Create = unsafe extern "system" fn(*mut c_void, u32, *const [u8; 16], *mut *mut c_void, *mut c_void) -> i32;
    type CreateDevice = unsafe extern "system" fn(*mut c_void, *const [u8; 16], *mut *mut c_void, *mut c_void) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    let method = |object: *mut c_void, index: usize| *(*(object as *const *const *mut c_void)).add(index);

    let mut iid = [0x30, 0x80, 0x79, 0xBF, 0x3A, 0x48, 0xA2, 0x4D, 0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00];
    iid[0] += wide as u8; // IDirectInput8A, or ...8W
    let keyboard = [0x61, 0x2B, 0x1D, 0x6F, 0xA0, 0xD5, 0xCF, 0x11, 0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00];

    let dll = LoadLibraryW(crate::settings::wide("dinput8.dll").as_ptr());
    let create: Create = std::mem::transmute(GetProcAddress(dll, b"DirectInput8Create\0".as_ptr())?);
    let (mut input, mut device) = (std::ptr::null_mut(), std::ptr::null_mut());
    if create(GetModuleHandleW(std::ptr::null()), 0x0800, &iid, &mut input, std::ptr::null_mut()) < 0 {
        return None;
    }
    let create_device: CreateDevice = std::mem::transmute(method(input, 3));
    let found = (create_device(input, &keyboard, &mut device, std::ptr::null_mut()) >= 0).then(|| {
        let found = (method(device, 9), method(device, 10));
        let release: Release = std::mem::transmute(method(device, 2));
        release(device);
        found
    });
    let release: Release = std::mem::transmute(method(input, 2));
    release(input);
    found
}

/// Creates the hooks; the caller enables them.
pub unsafe fn install() {
    let user32 = |name, hook: *const (), orig| crate::hook::create_hook("user32.dll", name, hook, orig);
    let a = user32("PeekMessageA", peek_a as *const (), &PEEK_A);
    let w = user32("PeekMessageW", peek_w as *const (), &PEEK_W);
    let mut devices = Vec::new();
    for (wide, state, data, state_orig, data_orig) in [
        (false, state_a as *const (), data_a as *const (), &STATE_A, &DATA_A),
        (true, state_w as *const (), data_w as *const (), &STATE_W, &DATA_W),
    ] {
        if let Some((get_state, get_data)) = device_functions(wide) {
            // both versions may share one function, which is then hooked once
            if !devices.contains(&get_state) {
                create_hook_at(get_state, state, state_orig);
                create_hook_at(get_data, data, data_orig);
                devices.push(get_state);
            }
        }
    }
    log(&format!("keyboard hooks: PeekMessage {a}/{w}, DirectInput devices {}", devices.len()));
}
