//! Keyboard and mouse input given to the game from inside, for mods and for
//! remote control: keys and buttons as window messages, with the key state saying
//! they are down, and mouse movement as raw input, which is how the Widescreen
//! Fix reads the mouse in missions.
//!
//! Each source of input holds keys on its own, and the game sees a key as down
//! while any of them does. A mod's input is only taken while the game's window
//! has the focus, and is released when it loses it.

use crate::{draw, hooks, keyboard, lock, log, screen};
use splinter_api_sdk::is_versus;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use std::time::Duration;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, PostMessageW, WM_INPUT, WM_KEYDOWN, WM_KEYUP,
    WM_MOUSEWHEEL,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A DirectInput scan code.
    Board(u8),
    /// Counted from 0.
    Button(u8),
}

pub const BUTTONS: u8 = 5;
const KEYS: usize = 256 + BUTTONS as usize;

impl Key {
    fn index(self) -> usize {
        match self {
            Key::Board(code) => code as usize,
            Key::Button(button) => 256 + button as usize,
        }
    }

    fn at(index: usize) -> Key {
        match u8::try_from(index) {
            Ok(code) => Key::Board(code),
            Err(_) => Key::Button((index - 256) as u8),
        }
    }
}

/// The source that is remote control. Mods' sources follow, as their handles.
pub const REMOTE: usize = 0;

/// What each source holds.
struct Sources(Vec<[bool; KEYS]>);

impl Sources {
    const fn new() -> Sources {
        Sources(Vec::new())
    }

    fn holds(&self, key: Key) -> bool {
        self.0.iter().any(|held| held[key.index()])
    }

    /// Returns whether this changed what the game should see.
    fn set(&mut self, source: usize, key: Key, down: bool) -> bool {
        if self.0.len() <= source {
            self.0.resize(source + 1, [false; KEYS]);
        }
        let before = self.holds(key);
        self.0[source][key.index()] = down;
        before != self.holds(key)
    }

    /// Lets go of all a source holds, and returns what the game should now see up.
    fn release(&mut self, source: usize) -> Vec<Key> {
        (0..KEYS).map(Key::at).filter(|&key| self.set(source, key, false)).collect()
    }
}

static SOURCES: Mutex<Sources> = Mutex::new(Sources::new());

/// Presses or releases a key or button for a source.
pub fn set(source: usize, key: Key, down: bool) {
    // told under the lock, so that the game hears changes in the order made
    let mut sources = lock(&SOURCES);
    if sources.set(source, key, down) {
        tell(source, key, down);
    }
}

pub fn release(source: usize) {
    let mut sources = lock(&SOURCES);
    for key in sources.release(source) {
        tell(source, key, false);
    }
}

/// Marks a mod's key message, in a bit Windows leaves unused, so that keyboard
/// capture lets it through.
const MOD_KEY: u32 = 1 << 25;

/// Removes the mark and returns whether it was there.
pub fn take_mark(param: &mut isize) -> bool {
    let marked = *param & MOD_KEY as isize != 0;
    *param &= !(MOD_KEY as isize);
    marked
}

/// The lParam of a key message for a DirectInput scan code, and the scan code
/// as Windows writes it, extended keys being marked with 0xE000.
fn key_message(code: u8, down: bool) -> (u32, u32) {
    let extended = code >= 0x80;
    let scan = (code & 0x7F) as u32;
    let released = if down { 0 } else { 0xC000_0000 };
    let param = 1 | scan << 16 | (extended as u32) << 24 | released;
    (param, if extended { 0xE000 | scan } else { scan })
}

/// The message for a mouse button, its virtual key, and its wParam's high word.
fn button_message(button: u8, down: bool) -> (u32, u32, u32) {
    // left, right, middle and the two side buttons
    let (first, key, extra) = [(0x201, 1, 0), (0x204, 2, 0), (0x207, 4, 0), (0x20B, 5, 1), (0x20B, 6, 2)][button as usize];
    (first + !down as u32, key, extra)
}

fn tell(source: usize, key: Key, down: bool) {
    let window = draw::window() as HWND;
    match key {
        Key::Board(code) => {
            let (mut param, scan) = key_message(code, down);
            const SCAN_TO_KEY_EX: u32 = 3;
            let key = match unsafe { MapVirtualKeyW(scan, SCAN_TO_KEY_EX) } {
                // messages name shift, control and alt without saying which side
                0xA0 | 0xA1 => 0x10,
                0xA2 | 0xA3 => 0x11,
                0xA4 | 0xA5 => 0x12,
                key => key,
            };
            hold(code, key, down);
            // without the hook that removes it, the game would see the mark
            if source != REMOTE && keyboard::hooked() {
                param |= MOD_KEY;
            }
            let message = if down { WM_KEYDOWN } else { WM_KEYUP };
            unsafe { PostMessageW(window, message, key as usize, param as isize) };
        }
        Key::Button(button) => {
            let (message, key, extra) = button_message(button, down);
            hold(0, key, down);
            let (width, height) = draw::size();
            let middle = (height / 2) << 16 | (width / 2);
            unsafe { PostMessageW(window, message, (extra << 16) as usize, middle as isize) };
        }
    }
}

/// The virtual keys held, for the two functions that tell the game about them.
static HELD: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];

/// Marks a key in HELD. `key` is what messages call it; shift, control and alt
/// are marked under their own side as well.
fn hold(code: u8, key: u32, down: bool) {
    let side = match (key, code) {
        (0x10, 0x36) => 0xA1,
        (0x10, _) => 0xA0,
        (0x11, 0x9D) => 0xA3,
        (0x11, _) => 0xA2,
        (0x12, 0xB8) => 0xA5,
        (0x12, _) => 0xA4,
        _ => key,
    };
    for key in [key, side] {
        if let Some(held) = HELD.get(key as usize) {
            held.store(down, Relaxed);
        }
    }
}

type KeyState = unsafe extern "system" fn(i32) -> i16;
static ASYNC_KEY_STATE: AtomicUsize = AtomicUsize::new(0);
static KEY_STATE: AtomicUsize = AtomicUsize::new(0);

fn is_held(key: i32) -> bool {
    usize::try_from(key).ok().and_then(|key| HELD.get(key)).is_some_and(|held| held.load(Relaxed))
}

/// The game releases any key that Windows says is up, so a held key has to be
/// down here too.
unsafe extern "system" fn async_key_state(key: i32) -> i16 {
    let f: KeyState = std::mem::transmute(ASYNC_KEY_STATE.load(Relaxed));
    // the keys down in whatever is in front are not the game's
    let real = if crate::remote::really_in_front() { f(key) } else { 0 };
    if is_held(key) { real | i16::MIN } else { real }
}

unsafe extern "system" fn key_state(key: i32) -> i16 {
    let f: KeyState = std::mem::transmute(KEY_STATE.load(Relaxed));
    let real = f(key);
    if is_held(key) { real | i16::MIN } else { real }
}

/// Mouse movements waiting to be read, under the handles their messages carry.
static RAW: Mutex<(usize, VecDeque<(usize, (i32, i32))>)> = Mutex::new((0, VecDeque::new()));
/// Not a handle Windows gives out.
const FIRST_HANDLE: usize = 0x5A1D_0000;
const QUEUE_LIMIT: usize = 256;
static RAW_READS: AtomicU32 = AtomicU32::new(0);

/// How many mouse movements the game has read.
pub fn movements_read() -> u32 {
    RAW_READS.load(Relaxed)
}

/// Turns the mouse wheel one notch.
pub fn turn_wheel(up: bool) {
    let notch: i16 = if up { 120 } else { -120 };
    unsafe { PostMessageW(draw::window() as HWND, WM_MOUSEWHEEL, (notch as u16 as usize) << 16, 0) };
}

pub fn move_mouse(x: i32, y: i32) {
    if (x, y) == (0, 0) {
        return;
    }
    let handle = {
        let mut raw = lock(&RAW);
        // the oldest go if the game is not reading them
        if raw.1.len() >= QUEUE_LIMIT {
            raw.1.pop_front();
        }
        raw.0 = raw.0.wrapping_add(1) % 0x1_0000;
        let handle = FIRST_HANDLE + raw.0;
        raw.1.push_back((handle, (x, y)));
        handle
    };
    unsafe { PostMessageW(draw::window() as HWND, WM_INPUT, 0, handle as isize) };
}

/// RAWINPUT of a mouse in a 32-bit process: the header, then RAWMOUSE.
fn raw_mouse((x, y): (i32, i32)) -> [u32; 10] {
    let size = 40;
    // type 0 is a mouse; no device; then flags, buttons, raw buttons, x, y, extra
    [0, size, 0, 0, 0, 0, 0, x as u32, y as u32, 0]
}

type GetRawInput = unsafe extern "system" fn(usize, u32, *mut c_void, *mut u32, u32) -> u32;
static GET_RAW_INPUT: AtomicUsize = AtomicUsize::new(0);

/// The mouse is a mod's: what it moves is collected here instead of reaching
/// the game.
static CAPTURED: AtomicBool = AtomicBool::new(false);
static MOVED: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];

pub fn capture_mouse(on: bool) {
    CAPTURED.store(on, Relaxed);
    take_captured();
}

/// The movement collected since the last call.
pub fn take_captured() -> (i32, i32) {
    (MOVED[0].swap(0, Relaxed), MOVED[1].swap(0, Relaxed))
}

/// Takes the movement out of the RAWINPUT at `data`, when it is a mouse's.
unsafe fn collect(data: *mut u32) {
    // the header's type, then the mouse's flags, buttons, raw buttons, x and y
    let [kind, flags] = [data.read_unaligned(), data.add(4).read_unaligned()];
    // a menu that is up has the mouse, or it could not be used
    if !CAPTURED.load(Relaxed) || kind != 0 || flags & 1 != 0 || screen::open() != "none" {
        return;
    }
    for (axis, moved) in MOVED.iter().enumerate() {
        let at = data.add(7 + axis).cast::<i32>();
        moved.fetch_add(at.read_unaligned(), Relaxed);
        at.write_unaligned(0);
    }
}

/// Takes the movement and buttons out of a real mouse's RAWINPUT.
unsafe fn ignore(data: *mut u32) {
    if data.read_unaligned() == 0 {
        // the buttons, raw buttons, x and y
        for field in 5..=8 {
            data.add(field).write_unaligned(0);
        }
    }
}

/// Answers for the movements posted here, and passes on real input.
unsafe extern "system" fn get_raw_input(handle: usize, command: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32 {
    let movement = lock(&RAW).1.iter().find(|(h, _)| *h == handle).map(|&(_, m)| m);
    let Some(movement) = movement else {
        let f: GetRawInput = std::mem::transmute(GET_RAW_INPUT.load(Relaxed));
        let read = f(handle, command, data, size, header);
        const WHOLE: u32 = 0x1000_0003;
        if command == WHOLE && !data.is_null() && read != u32::MAX && read >= 40 {
            if crate::remote::really_in_front() {
                collect(data.cast());
            } else {
                ignore(data.cast());
            }
        }
        return read;
    };
    const HEADER_ONLY: u32 = 0x1000_0005;
    let wanted = if command == HEADER_ONLY { 16 } else { 40 };
    if size.is_null() {
        return u32::MAX;
    }
    if data.is_null() {
        *size = wanted;
        return 0;
    }
    if *size < wanted {
        return u32::MAX;
    }
    std::ptr::copy_nonoverlapping(raw_mouse(movement).as_ptr() as *const u8, data as *mut u8, wanted as usize);
    RAW_READS.fetch_add(1, Relaxed);
    if command != HEADER_ONLY {
        collect(data.cast());
    }
    wanted
}

/// Hooks what input needs, once.
pub fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| unsafe {
        let a = hooks::create_api("user32.dll", "GetAsyncKeyState", async_key_state as *const (), &ASYNC_KEY_STATE);
        let b = hooks::create_api("user32.dll", "GetKeyState", key_state as *const (), &KEY_STATE);
        let c = hooks::create_api("user32.dll", "GetRawInputData", get_raw_input as *const (), &GET_RAW_INPUT);
        if !(a && b && c && hooks::enable()) {
            log("held keys or mouse movement sent to the game will not work");
        }
        // the window is learnt from Direct3D
        hooks::requested();
    });
}

fn focused() -> bool {
    let window = draw::window();
    window != 0 && unsafe { GetForegroundWindow() } as usize == window
}

/// How many mods have asked to send input.
static MODS: Mutex<usize> = Mutex::new(0);
/// The mods' handles whose input is taken without the focus.
static UNFOCUSED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Whether a mod's input is to reach the game while its window has no focus, so
/// that the game has to be told it has it.
pub fn unfocused_wanted() -> bool {
    !lock(&UNFOCUSED).is_empty()
}

/// Whether a source's input can be taken now.
pub fn takes(source: usize) -> bool {
    source == REMOTE || lock(&UNFOCUSED).contains(&source) || focused()
}

fn known(source: usize) -> bool {
    (1..=*lock(&MODS)).contains(&source)
}

pub extern "system" fn input_unfocused(input: u32, on: u8) -> bool {
    let source = input as usize;
    if !known(source) {
        return false;
    }
    crate::remote::hook_focus();
    let mut unfocused = lock(&UNFOCUSED);
    unfocused.retain(|&other| other != source);
    if on != 0 {
        unfocused.push(source);
    }
    true
}

/// Releases what mods hold once the window has lost the focus. On its own thread,
/// because the game may draw no frames meanwhile.
fn watch_focus() {
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if !focused() {
            for source in 1..=*lock(&MODS) {
                if !takes(source) {
                    release(source);
                }
            }
        }
    }
}

pub extern "system" fn input_create() -> u32 {
    if is_versus() {
        log("sending input is unavailable: Versus");
        return 0;
    }
    install();
    static WATCHING: Once = Once::new();
    WATCHING.call_once(|| {
        std::thread::spawn(watch_focus);
    });
    let mut mods = lock(&MODS);
    *mods += 1;
    *mods as u32
}

/// The source a mod's handle stands for, if its input can be taken now.
pub fn mods_source(input: u32) -> Option<usize> {
    let source = input as usize;
    (known(source) && takes(source)).then_some(source)
}

pub extern "system" fn input_key(input: u32, scan_code: u32, down: u8) -> bool {
    let (Some(source), Ok(code)) = (mods_source(input), u8::try_from(scan_code)) else {
        return false;
    };
    set(source, Key::Board(code), down != 0);
    true
}

pub extern "system" fn input_button(input: u32, button: u32, down: u8) -> bool {
    let Some(source) = mods_source(input).filter(|_| button < BUTTONS as u32) else {
        return false;
    };
    set(source, Key::Button(button as u8), down != 0);
    true
}

pub extern "system" fn input_move(input: u32, x: i32, y: i32) -> bool {
    if mods_source(input).is_none() {
        return false;
    }
    move_mouse(x, y);
    true
}

pub extern "system" fn input_release(input: u32) {
    if (1..=*lock(&MODS)).contains(&(input as usize)) {
        release(input as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_held_until_every_source_lets_go() {
        let w = Key::Board(0x11);
        let mut sources = Sources::new();
        assert!(sources.set(1, w, true));
        assert!(!sources.set(1, w, true), "already down");
        assert!(!sources.set(2, w, true));
        assert!(!sources.set(1, w, false), "the second still holds it");
        assert!(sources.set(2, w, false));
        assert!(!sources.set(REMOTE, w, false));
    }

    #[test]
    fn release_lets_go_of_one_sources_keys_and_buttons() {
        let (w, fire) = (Key::Board(0x11), Key::Button(0));
        let mut sources = Sources::new();
        sources.set(1, w, true);
        sources.set(1, fire, true);
        sources.set(2, w, true);
        assert_eq!(sources.release(1), [fire]);
        assert_eq!(sources.release(2), [w]);
        assert_eq!(sources.release(2), []);
    }

    #[test]
    fn only_a_marked_message_loses_the_mark() {
        let (param, _) = key_message(0x11, true);
        let mut marked = (param | MOD_KEY) as isize;
        assert!(take_mark(&mut marked));
        assert_eq!(marked, param as isize);
        // a release has the top bits set, which are negative in an isize
        let mut up = key_message(0x11, false).0 as i32 as isize;
        assert!(!take_mark(&mut up));
        assert_eq!(up, key_message(0x11, false).0 as i32 as isize);
    }

    #[test]
    fn an_ignored_mouse_keeps_its_header_and_loses_what_it_did() {
        let mut mouse = [0, 40, 7, 0, 1, 2, 3, 5, 6, 8];
        unsafe { ignore(mouse.as_mut_ptr()) };
        assert_eq!(mouse, [0, 40, 7, 0, 1, 0, 0, 0, 0, 8]);
        let mut keyboard = [1; 10];
        unsafe { ignore(keyboard.as_mut_ptr()) };
        assert_eq!(keyboard, [1; 10]);
    }

    #[test]
    fn mouse_messages_and_raw_data_are_laid_out_as_windows_does() {
        assert_eq!(button_message(0, true), (0x201, 1, 0));
        assert_eq!(button_message(4, false), (0x20C, 6, 2));
        let raw = raw_mouse((5, -3));
        assert_eq!((raw[1], raw[7] as i32, raw[8] as i32), (40, 5, -3));
    }
}
