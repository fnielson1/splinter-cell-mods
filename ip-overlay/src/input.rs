//! The hotkey (F10): shows or hides the box, and in co-op menus opens the field
//! for the host's address.
//!
//! Keys are read with GetAsyncKeyState, and hidden from the game while typing by
//! capturing the keyboard through SplinterAPI.

use crate::redirect::{join_ip, set_join_ip};
use crate::settings::{self, log};
use crate::{lock, visible, IN_MISSION, OVERRIDE};
use std::net::Ipv4Addr;
use splinter_api_sdk::Capture;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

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
static CAPTURE: OnceLock<Capture> = OnceLock::new();

pub fn use_capture(capture: Capture) {
    let _ = CAPTURE.set(capture);
}

/// Hides the keyboard from the game, or gives it back.
fn block(held: bool) {
    BLOCK.store(held, Relaxed);
    if let Some(capture) = CAPTURE.get() {
        capture.set(held);
    }
}
/// Bumps whenever the prompt changes.
pub static REVISION: AtomicU32 = AtomicU32::new(0);

pub fn typing() -> bool {
    lock(&ENTRY).typing.is_some()
}

/// Joining by address only works in co-op, from the menus.
fn can_join() -> bool {
    !crate::versus() && !IN_MISSION.load(Relaxed)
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
                block(true);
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
        block(false);
    }
}
