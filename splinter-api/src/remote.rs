//! Remote control: a program on the same PC sends keyboard and mouse input to
//! this copy of the game and takes screenshots of it, over the named pipe
//! `\\.\pipe\SplinterAPI-<pid>`. Off unless `[remote] enabled=1` is set.
//!
//! The input is given to the game from inside, so it also reaches a copy whose
//! window does not have focus: keys and buttons as window messages, with the key
//! state saying they are down, and mouse movement as raw input, which is how the
//! Widescreen Fix reads the mouse in missions.

use crate::{draw, hooks, lock, log};
use splinter_api_sdk::wide;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_INPUT, WM_KEYDOWN, WM_KEYUP};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PeekNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    /// A DirectInput scan code.
    Board(u8),
    /// Counted from 0.
    Button(u8),
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Status,
    Down(Key),
    Up(Key),
    Tap(Key, u64),
    Move(i32, i32, u64),
    Wait(u64),
    Shot(String),
}

fn key(name: &str) -> Option<Key> {
    // rows of the keyboard, whose scan codes are consecutive
    const ROWS: [(u8, &str); 4] = [(0x02, "1234567890"), (0x10, "qwertyuiop"), (0x1E, "asdfghjkl"), (0x2C, "zxcvbnm")];
    const NAMED: [(&str, u8); 25] = [
        ("esc", 0x01), ("backspace", 0x0E), ("tab", 0x0F), ("enter", 0x1C), ("lctrl", 0x1D),
        ("lshift", 0x2A), ("rshift", 0x36), ("lalt", 0x38), ("space", 0x39), ("capslock", 0x3A),
        ("rctrl", 0x9D), ("ralt", 0xB8), ("up", 0xC8), ("left", 0xCB), ("right", 0xCD), ("down", 0xD0),
        ("pageup", 0xC9), ("pagedown", 0xD1), ("home", 0xC7), ("end", 0xCF), ("insert", 0xD2),
        ("delete", 0xD3), ("minus", 0x0C), ("equals", 0x0D), ("grave", 0x29),
    ];
    let name = name.to_lowercase();
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        for (first, row) in ROWS {
            if let Some(i) = row.find(c) {
                return Some(Key::Board(first + i as u8));
            }
        }
    }
    if let Some(button) = name.strip_prefix("mouse").and_then(|n| n.parse::<u8>().ok()) {
        return (1..=5).contains(&button).then(|| Key::Button(button - 1));
    }
    if let Some(f) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return match f {
            1..=10 => Some(Key::Board(0x3B + f - 1)),
            11 | 12 => Some(Key::Board(0x57 + f - 11)),
            _ => None,
        };
    }
    NAMED.iter().find(|(n, _)| *n == name).map(|&(_, code)| Key::Board(code))
}

/// The longest one command may take.
const LONGEST: u64 = 30_000;

fn parse(line: &str) -> Result<Command, String> {
    let line = line.trim();
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    // a path may hold spaces
    if verb == "shot" {
        return (!rest.is_empty()).then(|| Command::Shot(rest.into())).ok_or_else(|| "shot needs a path".into());
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    let named = |word: &str| key(word).ok_or_else(|| format!("unknown key '{word}'"));
    let time = |word: &str| {
        let ms = word.parse::<u64>().ok().filter(|&ms| ms <= LONGEST);
        ms.ok_or_else(|| format!("'{word}' is not a time up to {LONGEST} ms"))
    };
    let distance = |word: &str| word.parse::<i32>().map_err(|_| format!("'{word}' is not a distance"));
    Ok(match (verb, words.as_slice()) {
        ("status", []) => Command::Status,
        ("down", [k]) => Command::Down(named(k)?),
        ("up", [k]) => Command::Up(named(k)?),
        ("tap", [k]) => Command::Tap(named(k)?, 100),
        ("tap", [k, ms]) => Command::Tap(named(k)?, time(ms)?),
        ("move", [x, y]) => Command::Move(distance(x)?, distance(y)?, 0),
        ("move", [x, y, ms]) => Command::Move(distance(x)?, distance(y)?, time(ms)?),
        ("wait", [ms]) => Command::Wait(time(ms)?),
        _ => return Err(format!("unknown command '{line}'")),
    })
}

/// What the program is doing with the keyboard and mouse, and what the game has
/// yet to be told about it.
struct Input {
    keys: [bool; 256],
    buttons: [bool; 5],
    /// Changes of keys and buttons: (which, down).
    changes: Vec<(Key, bool)>,
    /// Mouse movements.
    moves: Vec<(i32, i32)>,
}

impl Input {
    const fn new() -> Input {
        Input { keys: [false; 256], buttons: [false; 5], changes: Vec::new(), moves: Vec::new() }
    }

    fn set(&mut self, key: Key, down: bool) {
        let held = match key {
            Key::Board(code) => &mut self.keys[code as usize],
            Key::Button(n) => &mut self.buttons[n as usize],
        };
        if std::mem::replace(held, down) != down {
            self.changes.push((key, down));
        }
    }

    fn move_by(&mut self, x: i32, y: i32) {
        if (x, y) != (0, 0) {
            self.moves.push((x, y));
        }
    }

    fn release(&mut self) {
        for code in 0..=255 {
            self.set(Key::Board(code), false);
        }
        for n in 0..5 {
            self.set(Key::Button(n), false);
        }
    }
}

static INPUT: Mutex<Input> = Mutex::new(Input::new());

/// The lParam of a key message for a DirectInput scan code, and the scan code
/// as Windows writes it, extended keys being marked with 0xE000.
fn key_message(code: u8, down: bool) -> (u32, u32) {
    let extended = code >= 0x80;
    let scan = (code & 0x7F) as u32;
    let released = if down { 0 } else { 0xC000_0000 };
    let param = 1 | scan << 16 | (extended as u32) << 24 | released;
    (param, if extended { 0xE000 | scan } else { scan })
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
    let real = f(key);
    if is_held(key) { real | i16::MIN } else { real }
}

unsafe extern "system" fn key_state(key: i32) -> i16 {
    let f: KeyState = std::mem::transmute(KEY_STATE.load(Relaxed));
    let real = f(key);
    if is_held(key) { real | i16::MIN } else { real }
}

/// The message for a mouse button, its virtual key, and its wParam's high word.
fn button_message(button: u8, down: bool) -> (u32, u32, u32) {
    // left, right, middle and the two side buttons
    let (first, key, extra) = [(0x201, 1, 0), (0x204, 2, 0), (0x207, 4, 0), (0x20B, 5, 1), (0x20B, 6, 2)][button as usize];
    (first + !down as u32, key, extra)
}

/// A program is connected.
static CONNECTED: AtomicBool = AtomicBool::new(false);

type WindowQuery = unsafe extern "system" fn() -> usize;
static FOREGROUND: AtomicUsize = AtomicUsize::new(0);
static FOCUS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// While a program is connected the game is told its window has the focus,
/// because the mouse is ignored without it.
unsafe fn window_query(original: &AtomicUsize) -> usize {
    if CONNECTED.load(Relaxed) {
        return draw::window();
    }
    let f: WindowQuery = std::mem::transmute(original.load(Relaxed));
    f()
}

unsafe extern "system" fn foreground_window() -> usize {
    window_query(&FOREGROUND)
}

unsafe extern "system" fn focus_window() -> usize {
    window_query(&FOCUS)
}

unsafe extern "system" fn active_window() -> usize {
    window_query(&ACTIVE)
}

/// Changes what is held or moves the mouse, then tells the game.
fn change(edit: impl FnOnce(&mut Input)) {
    let (changes, moves) = {
        let mut input = lock(&INPUT);
        edit(&mut input);
        (std::mem::take(&mut input.changes), std::mem::take(&mut input.moves))
    };
    let window = draw::window() as _;
    for (key, down) in changes {
        match key {
            Key::Board(code) => {
                let (param, scan) = key_message(code, down);
                const SCAN_TO_KEY_EX: u32 = 3;
                let key = match unsafe { MapVirtualKeyW(scan, SCAN_TO_KEY_EX) } {
                    // messages name shift, control and alt without saying which side
                    0xA0 | 0xA1 => 0x10,
                    0xA2 | 0xA3 => 0x11,
                    0xA4 | 0xA5 => 0x12,
                    key => key,
                };
                hold(code, key, down);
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
    for movement in moves {
        let handle = {
            let mut raw = lock(&RAW);
            // the oldest go if the game is not reading them
            if raw.1.len() >= QUEUE_LIMIT {
                raw.1.pop_front();
            }
            raw.0 = raw.0.wrapping_add(1) % 0x1_0000;
            let handle = FIRST_HANDLE + raw.0;
            raw.1.push_back((handle, movement));
            handle
        };
        unsafe { PostMessageW(window, WM_INPUT, 0, handle as isize) };
    }
}

/// Movements waiting to be read, under the handles their messages carry.
static RAW: Mutex<(usize, VecDeque<(usize, (i32, i32))>)> = Mutex::new((0, VecDeque::new()));
/// Not a handle Windows gives out.
const FIRST_HANDLE: usize = 0x5A1D_0000;
const QUEUE_LIMIT: usize = 256;
static RAW_READS: AtomicU32 = AtomicU32::new(0);

/// RAWINPUT of a mouse in a 32-bit process: the header, then RAWMOUSE.
fn raw_mouse((x, y): (i32, i32)) -> [u32; 10] {
    let size = 40;
    // type 0 is a mouse; no device; then flags, buttons, raw buttons, x, y, extra
    [0, size, 0, 0, 0, 0, 0, x as u32, y as u32, 0]
}

type GetRawInput = unsafe extern "system" fn(usize, u32, *mut c_void, *mut u32, u32) -> u32;
static GET_RAW_INPUT: AtomicUsize = AtomicUsize::new(0);

/// Answers for the movements posted here, and passes on real input.
unsafe extern "system" fn get_raw_input(handle: usize, command: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32 {
    let movement = lock(&RAW).1.iter().find(|(h, _)| *h == handle).map(|&(_, m)| m);
    let Some(movement) = movement else {
        let f: GetRawInput = std::mem::transmute(GET_RAW_INPUT.load(Relaxed));
        return f(handle, command, data, size, header);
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
    wanted
}

/// Turns remote control on if the settings file asks for it.
pub fn start(enabled: bool) {
    if !enabled {
        return;
    }
    let name = format!(r"\\.\pipe\SplinterAPI-{}", std::process::id());
    let pipe = unsafe {
        CreateNamedPipeW(
            wide(&name).as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            std::ptr::null(),
        )
    };
    if pipe == INVALID_HANDLE_VALUE {
        log(&format!("remote control is unavailable: no pipe, error {}", unsafe { GetLastError() }));
        return;
    }
    unsafe {
        let a = hooks::create_api("user32.dll", "GetAsyncKeyState", async_key_state as *const (), &ASYNC_KEY_STATE);
        let b = hooks::create_api("user32.dll", "GetKeyState", key_state as *const (), &KEY_STATE);
        let c = hooks::create_api("user32.dll", "GetRawInputData", get_raw_input as *const (), &GET_RAW_INPUT);
        let d = hooks::create_api("user32.dll", "GetForegroundWindow", foreground_window as *const (), &FOREGROUND);
        let e = hooks::create_api("user32.dll", "GetFocus", focus_window as *const (), &FOCUS);
        let f = hooks::create_api("user32.dll", "GetActiveWindow", active_window as *const (), &ACTIVE);
        if !(a && b && c && d && e && f && hooks::enable()) {
            log("remote control: held keys or mouse movement will not work");
        }
    }
    hooks::requested();
    log(&format!("remote control is on: {name}"));
    let pipe = pipe as usize;
    std::thread::spawn(move || serve(pipe as *mut c_void));
}

/// Serves one program at a time, for as long as the game runs.
fn serve(pipe: *mut c_void) {
    loop {
        unsafe {
            if ConnectNamedPipe(pipe, std::ptr::null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
                DisconnectNamedPipe(pipe);
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        }
        CONNECTED.store(true, Relaxed);
        // the handle is reused for the next program, so it is not closed
        let file = ManuallyDrop::new(unsafe { std::fs::File::from_raw_handle(pipe) });
        converse(&file);
        change(Input::release);
        CONNECTED.store(false, Relaxed);
        unsafe { DisconnectNamedPipe(pipe) };
    }
}

fn converse(file: &std::fs::File) {
    let mut lines = BufReader::new(file);
    let mut line = String::new();
    loop {
        line.clear();
        if !matches!(lines.read_line(&mut line), Ok(n) if n > 0) {
            return;
        }
        let reply = match parse(&line).and_then(|command| run(command, file)) {
            Ok(text) => format!("ok {text}"),
            Err(message) => format!("error {message}"),
        };
        let mut out = file;
        if writeln!(out, "{}", reply.trim_end()).is_err() {
            return;
        }
    }
}

/// Waits, giving up if the program goes away meanwhile.
fn pause(ms: u64, file: &std::fs::File) -> Result<(), String> {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(Duration::from_millis(20)));
        let alive = unsafe {
            let null = std::ptr::null_mut;
            PeekNamedPipe(file.as_raw_handle(), std::ptr::null_mut(), 0, null(), null(), null())
        };
        if alive == 0 {
            return Err("disconnected".into());
        }
    }
}

fn run(command: Command, file: &std::fs::File) -> Result<String, String> {
    match command {
        Command::Status => return Ok(status()),
        Command::Down(key) => change(|input| input.set(key, true)),
        Command::Up(key) => change(|input| input.set(key, false)),
        Command::Tap(key, ms) => {
            change(|input| input.set(key, true));
            let waited = pause(ms, file);
            change(|input| input.set(key, false));
            // so that a following press of the same key is a new one
            waited.and_then(|()| pause(50, file))?;
        }
        Command::Move(x, y, ms) => {
            // spread over the time, as a hand would
            let steps = (ms / 10).max(1) as i64;
            let at = |total: i32, step: i64| (total as i64 * step / steps) as i32;
            for step in 1..=steps {
                change(|input| input.move_by(at(x, step) - at(x, step - 1), at(y, step) - at(y, step - 1)));
                pause(ms / steps as u64, file)?;
            }
        }
        Command::Wait(ms) => pause(ms, file)?,
        Command::Shot(path) => draw::screenshot(path.into())?,
    }
    Ok(String::new())
}

fn status() -> String {
    let (width, height) = draw::size();
    format!(
        "pid {} size {width}x{height} mouse movements read {}",
        std::process::id(),
        RAW_READS.load(Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_their_scan_codes() {
        for (name, code) in [("w", 0x11), ("A", 0x1E), ("1", 0x02), ("0", 0x0B), ("m", 0x32), ("f1", 0x3B),
            ("f12", 0x58), ("f", 0x21), ("space", 0x39), ("up", 0xC8)]
        {
            assert_eq!(key(name), Some(Key::Board(code)), "{name}");
        }
        assert_eq!(key("mouse1"), Some(Key::Button(0)));
        assert_eq!(key("mouse9"), None);
        assert_eq!(key("f13"), None);
    }

    #[test]
    fn commands_are_read_and_mistakes_named() {
        assert_eq!(parse("tap w 500\r\n"), Ok(Command::Tap(Key::Board(0x11), 500)));
        assert_eq!(parse("move -40 0"), Ok(Command::Move(-40, 0, 0)));
        assert_eq!(parse(r"shot C:\a b\x.bmp"), Ok(Command::Shot(r"C:\a b\x.bmp".into())));
        assert!(parse("down banana").unwrap_err().contains("banana"));
        assert!(parse("wait 999999").is_err());
        assert!(parse("jump").is_err());
    }

    #[test]
    fn a_change_is_reported_once_and_release_lets_go() {
        let mut input = Input::new();
        input.set(Key::Board(0x11), true);
        input.set(Key::Board(0x11), true); // already down
        input.set(Key::Button(0), true);
        assert_eq!(std::mem::take(&mut input.changes), [(Key::Board(0x11), true), (Key::Button(0), true)]);
        input.release();
        assert_eq!(input.changes, [(Key::Board(0x11), false), (Key::Button(0), false)]);
        input.move_by(0, 0);
        input.move_by(5, -3);
        assert_eq!(input.moves, [(5, -3)]);
    }

    #[test]
    fn mouse_messages_and_raw_data_are_laid_out_as_windows_does() {
        assert_eq!(button_message(0, true), (0x201, 1, 0));
        assert_eq!(button_message(4, false), (0x20C, 6, 2));
        let raw = raw_mouse((5, -3));
        assert_eq!((raw[1], raw[7] as i32, raw[8] as i32), (40, 5, -3));
    }
}
