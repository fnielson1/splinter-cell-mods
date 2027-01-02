//! Remote control: a program on the same PC sends keyboard and mouse input to
//! this copy of the game and takes screenshots of it, over the named pipe
//! `\\.\pipe\SplinterAPI-<pid>`. On unless `[remote] enabled=0` is set.
//!
//! The input is given to the game from inside (see `input`), so it also reaches a
//! copy whose window does not have focus.

use crate::automation::{self, Goal, Query};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, Once};
use crate::world::actors;
use crate::input::{self, Key, REMOTE};
use crate::{draw, hooks, log};
use splinter_api_sdk::{self as sdk, wide};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetWindowThreadProcessId, SetWindowsHookExW, HCBT_ACTIVATE, WH_CBT, SWP_NOACTIVATE, SW_RESTORE, SW_SHOW, SW_SHOWDEFAULT, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PeekNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
};

#[derive(Debug, PartialEq)]
enum Command {
    Status,
    Tree,
    World,
    Props(String),
    Nudge(u32, [f32; 3]),
    Flag(String, String, bool),
    Area(Wanted),
    Light([f32; 3]),
    Down(Key),
    Up(Key),
    Tap(Key, u64),
    Move(i32, i32, u64),
    Wait(u64),
    Shot(String),
    Desync(String),
    Teleport(u32, [f32; 3]),
    Job(Goal, u64),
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
const LONGEST_JOB: u64 = 600_000;

/// `click` or `waitfor`, a time limit, then fields such as `text=CREATE GAME`.
fn parse_job(verb: &str, fields: &str) -> Result<Command, String> {
    let (command, time) = verb.split_once(' ').unwrap_or((verb, ""));
    let ms = time.trim().parse::<u64>().ok().filter(|&ms| ms <= LONGEST_JOB);
    let ms = ms.ok_or_else(|| format!("'{time}' is not a time up to {LONGEST_JOB} ms"))?;
    let mut query = Query::default();
    let mut state = None;
    for field in fields.split('\t').filter(|field| !field.is_empty()) {
        let (key, value) = field.split_once('=').ok_or_else(|| format!("'{field}' is not key=value"))?;
        let value = value.to_string();
        match key {
            "text" => query.text = Some(value),
            "name" => query.name = Some(value),
            "type" => query.kind = Some(value),
            "screen" => query.screen = Some(value),
            "value" => query.value = Some(value),
            "open" => state = Some(Goal::Screen(value)),
            "closed" => state = Some(Goal::NoScreen(value)),
            "mission" => state = Some(if value == "1" { Goal::Mission } else { Goal::NoMission }),
            _ => return Err(format!("unknown field '{key}'")),
        }
    }
    let described = query != Query::default();
    match (command, state) {
        ("click", None) if described => Ok(Command::Job(Goal::Click(query), ms)),
        ("scrollto", None) if described => Ok(Command::Job(Goal::ScrollTo(query), ms)),
        ("waitfor", None) if described => Ok(Command::Job(Goal::Control(query), ms)),
        ("waitfor", Some(state)) if !described => Ok(Command::Job(state, ms)),
        _ => Err("say one thing to click or wait for".into()),
    }
}

fn parse(line: &str) -> Result<Command, String> {
    let line = line.trim();
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    // words may hold spaces, so these are split at tabs
    if let Some((verb, fields)) = line.split_once('\t') {
        return parse_job(verb.trim(), fields);
    }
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
        ("tree", []) => Command::Tree,
        ("world", []) => Command::World,
        ("props", [name]) => Command::Props((*name).into()),
        ("light", [x, y, z]) => {
            let number = |word: &str| word.parse::<f32>().map_err(|_| format!("'{word}' is not a number"));
            Command::Light([number(x)?, number(y)?, number(z)?])
        }
        ("area", [id, rest @ ..]) if rest.len() <= 4 => {
            let number = |word: &&str| word.parse::<f32>().map_err(|_| format!("'{word}' is not a number"));
            let rest = rest.iter().map(number).collect::<Result<Vec<f32>, String>>()?;
            let id = id.parse().map_err(|_| format!("'{id}' is not an id"))?;
            let at = |i: usize| rest.get(i).copied();
            let [degrees, step, light] = [1, 2, 3].map(|i| at(i).unwrap_or(0.0));
            Command::Area(Wanted { id, height: at(0), degrees, step, light })
        }
        ("down", [k]) => Command::Down(named(k)?),
        ("up", [k]) => Command::Up(named(k)?),
        ("tap", [k]) => Command::Tap(named(k)?, 100),
        ("tap", [k, ms]) => Command::Tap(named(k)?, time(ms)?),
        ("move", [x, y]) => Command::Move(distance(x)?, distance(y)?, 0),
        ("move", [x, y, ms]) => Command::Move(distance(x)?, distance(y)?, time(ms)?),
        ("wait", [ms]) => Command::Wait(time(ms)?),
        ("teleport", [id, x, y, z]) => {
            let number = |word: &str| word.parse::<f32>().map_err(|_| format!("'{word}' is not a number"));
            let id = id.parse().map_err(|_| format!("'{id}' is not an id"))?;
            Command::Teleport(id, [number(x)?, number(y)?, number(z)?])
        }
        // in this copy only, to test keeping guards in place
        ("nudge", [id, x, y, z]) => {
            let number = |word: &str| word.parse::<f32>().map_err(|_| format!("'{word}' is not a number"));
            let id = id.parse().map_err(|_| format!("'{id}' is not an id"))?;
            Command::Nudge(id, [number(x)?, number(y)?, number(z)?])
        }
        ("flag", [name, variable, on @ ("0" | "1")]) => {
            Command::Flag((*name).into(), (*variable).into(), *on == "1")
        }
        ("desync", [what]) => Command::Desync((*what).into()),
        _ => return Err(format!("unknown command '{line}'")),
    })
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
    if CONNECTED.load(Relaxed) || input::unfocused_wanted() {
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

// A game that is told it has the focus also takes the mouse pointer: it clips,
// moves and captures it, and with a copy behind other windows that is the
// pointer of whoever is working in them. These go through only while the game
// really is in front.
static CLIP: AtomicUsize = AtomicUsize::new(0);
static PLACE: AtomicUsize = AtomicUsize::new(0);
static CAPTURE: AtomicUsize = AtomicUsize::new(0);
static RAISE: AtomicUsize = AtomicUsize::new(0);
static SHOW: AtomicUsize = AtomicUsize::new(0);
static POSITION: AtomicUsize = AtomicUsize::new(0);

/// Whether the game is the program in front, whatever it has been told. What the
/// person at the PC does with mouse and keyboard is meant for it only then.
pub fn really_in_front() -> bool {
    let original = FOREGROUND.load(Relaxed);
    if original == 0 {
        return true;
    }
    let mut owner = 0;
    unsafe {
        let f: WindowQuery = std::mem::transmute(original);
        GetWindowThreadProcessId(f() as _, &mut owner);
        owner == std::process::id()
    }
}

unsafe extern "system" fn clip_cursor(area: *const c_void) -> i32 {
    // letting the pointer go (no area) is always allowed
    if !area.is_null() && !really_in_front() {
        return 1;
    }
    let f: unsafe extern "system" fn(*const c_void) -> i32 = std::mem::transmute(CLIP.load(Relaxed));
    f(area)
}

unsafe extern "system" fn set_cursor_pos(x: i32, y: i32) -> i32 {
    if !really_in_front() {
        return 1;
    }
    let f: unsafe extern "system" fn(i32, i32) -> i32 = std::mem::transmute(PLACE.load(Relaxed));
    f(x, y)
}

unsafe extern "system" fn set_capture(window: usize) -> usize {
    if !really_in_front() {
        return 0;
    }
    let f: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(CAPTURE.load(Relaxed));
    f(window)
}

// The rest is only for a copy started to stay in the background.

unsafe extern "system" fn set_foreground_window(_window: usize) -> i32 {
    1
}

unsafe extern "system" fn show_window(window: usize, how: i32) -> i32 {
    let how = match how {
        SW_SHOWNORMAL | SW_SHOW | SW_RESTORE | SW_SHOWDEFAULT => SW_SHOWNOACTIVATE,
        other => other,
    };
    let f: unsafe extern "system" fn(usize, i32) -> i32 = std::mem::transmute(SHOW.load(Relaxed));
    f(window, how)
}

unsafe extern "system" fn set_window_pos(
    window: usize,
    after: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: u32,
) -> i32 {
    type Position = unsafe extern "system" fn(usize, usize, i32, i32, i32, i32, u32) -> i32;
    let f: Position = std::mem::transmute(POSITION.load(Relaxed));
    f(window, after, x, y, width, height, flags | SWP_NOACTIVATE)
}

/// Windows asks before it activates one of this thread's windows, whoever asked
/// for that: a background copy says no.
unsafe extern "system" fn refuse_activation(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == HCBT_ACTIVATE as i32 {
        return 1;
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Whether this copy was started to stay in the background.
pub fn background() -> bool {
    std::env::var_os("SPLINTERAPI_BACKGROUND").is_some_and(|v| v == "1")
}

/// Has this thread's windows refuse to be activated.
unsafe fn stay_behind() -> bool {
    !SetWindowsHookExW(WH_CBT, Some(refuse_activation), std::ptr::null_mut(), GetCurrentThreadId()).is_null()
}

// The splash screen is a dialog that the game makes on a thread of its own, so
// whichever thread is about to make one is told the same.

static DIALOG_W: AtomicUsize = AtomicUsize::new(0);
static DIALOG_A: AtomicUsize = AtomicUsize::new(0);
static MODELESS_W: AtomicUsize = AtomicUsize::new(0);
static MODELESS_A: AtomicUsize = AtomicUsize::new(0);

/// `DialogBoxParam` and `CreateDialogParam` take and return the same sizes.
unsafe fn dialog_behind(original: &AtomicUsize, module: usize, template: usize, parent: usize, procedure: usize, value: isize) -> isize {
    type Dialog = unsafe extern "system" fn(usize, usize, usize, usize, isize) -> isize;
    stay_behind();
    let f: Dialog = std::mem::transmute(original.load(Relaxed));
    f(module, template, parent, procedure, value)
}

unsafe extern "system" fn dialog_box_w(m: usize, t: usize, p: usize, f: usize, v: isize) -> isize {
    dialog_behind(&DIALOG_W, m, t, p, f, v)
}

unsafe extern "system" fn dialog_box_a(m: usize, t: usize, p: usize, f: usize, v: isize) -> isize {
    dialog_behind(&DIALOG_A, m, t, p, f, v)
}

unsafe extern "system" fn create_dialog_w(m: usize, t: usize, p: usize, f: usize, v: isize) -> isize {
    dialog_behind(&MODELESS_W, m, t, p, f, v)
}

unsafe extern "system" fn create_dialog_a(m: usize, t: usize, p: usize, f: usize, v: isize) -> isize {
    dialog_behind(&MODELESS_A, m, t, p, f, v)
}

/// Lets the game be told its window has the focus, once.
pub fn hook_focus() {
    static HOOKED: Once = Once::new();
    HOOKED.call_once(|| unsafe {
        let d = hooks::create_api("user32.dll", "GetForegroundWindow", foreground_window as *const (), &FOREGROUND);
        let e = hooks::create_api("user32.dll", "GetFocus", focus_window as *const (), &FOCUS);
        let f = hooks::create_api("user32.dll", "GetActiveWindow", active_window as *const (), &ACTIVE);
        if !(d && e && f && hooks::enable()) {
            log("the mouse will not work without focus");
            return;
        }
        let mut held = hooks::create_api("user32.dll", "ClipCursor", clip_cursor as *const (), &CLIP);
        held &= hooks::create_api("user32.dll", "SetCursorPos", set_cursor_pos as *const (), &PLACE);
        held &= hooks::create_api("user32.dll", "SetCapture", set_capture as *const (), &CAPTURE);
        if background() {
            held &= hooks::create_api("user32.dll", "SetForegroundWindow", set_foreground_window as *const (), &RAISE);
            held &= hooks::create_api("user32.dll", "ShowWindow", show_window as *const (), &SHOW);
            held &= hooks::create_api("user32.dll", "SetWindowPos", set_window_pos as *const (), &POSITION);
            // the game makes its window on this thread, after this
            held &= stay_behind();
            held &= hooks::create_api("user32.dll", "DialogBoxParamW", dialog_box_w as *const (), &DIALOG_W);
            held &= hooks::create_api("user32.dll", "DialogBoxParamA", dialog_box_a as *const (), &DIALOG_A);
            held &= hooks::create_api("user32.dll", "CreateDialogParamW", create_dialog_w as *const (), &MODELESS_W);
            held &= hooks::create_api("user32.dll", "CreateDialogParamA", create_dialog_a as *const (), &MODELESS_A);
            log("started to stay in the background");
        }
        if !(held && hooks::enable()) {
            log("this copy may take the mouse or the focus while behind other windows");
        }
    });
}

/// Turns remote control on unless the settings file says not to.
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
    input::install();
    hook_focus();
    draw::on_frame(tell_world);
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
        input::release(REMOTE);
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
        Command::Tree => {
            crate::screen::find_mouse();
            return Ok(crate::screen::tree());
        }
        Command::World => return world(),
        Command::Props(name) => return props(name),
        Command::Teleport(id, place) => return teleport(id, place),
        Command::Nudge(id, place) => {
            let (tell, told) = sync_channel(1);
            crate::lock(&NUDGE_WANTED).push((id, place, tell));
            return told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())?;
        }
        Command::Flag(name, variable, on) => {
            let (tell, told) = sync_channel(1);
            crate::lock(&FLAG_WANTED).push((name, variable, on, tell));
            return told.recv_timeout(Duration::from_secs(10)).map_err(|_| "no frame was drawn".to_string())?;
        }
        Command::Light(point) => return light(point),
        Command::Area(wanted) => return area(wanted),
        Command::Job(goal, ms) => {
            let (done, wait) = sync_channel(1);
            automation::submit(REMOTE, goal, ms, move |outcome| {
                let _ = done.send(outcome);
            });
            let outcome = wait.recv().map_err(|_| "the job was dropped".to_string())?;
            // a reply is one line
            return match outcome {
                Ok(control) => Ok(control.as_ref().map(crate::screen::json).unwrap_or_default()),
                Err(message) => Err(message.replace('\n', "\u{1f}")),
            };
        }
        Command::Down(key) => input::set(REMOTE, key, true),
        Command::Up(key) => input::set(REMOTE, key, false),
        Command::Tap(key, ms) => {
            input::set(REMOTE, key, true);
            let waited = pause(ms, file);
            input::set(REMOTE, key, false);
            // so that a following press of the same key is a new one
            waited.and_then(|()| pause(50, file))?;
        }
        Command::Move(x, y, ms) => {
            // spread over the time, as a hand would
            let steps = (ms / 10).max(1) as i64;
            let at = |total: i32, step: i64| (total as i64 * step / steps) as i32;
            for step in 1..=steps {
                input::move_mouse(at(x, step) - at(x, step - 1), at(y, step) - at(y, step - 1));
                pause(ms / steps as u64, file)?;
            }
        }
        Command::Wait(ms) => pause(ms, file)?,
        Command::Desync(what) => crate::resync::desync(&what)?,
        Command::Shot(path) => draw::screenshot(path.into())?,
    }
    Ok(String::new())
}

/// The view area asked for over remote control.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wanted {
    id: u32,
    /// The local player's when not said.
    height: Option<f32>,
    degrees: f32,
    step: f32,
    light: f32,
}

type Answer = Result<String, String>;

/// Who waits for a view area.
static AREA_WANTED: Mutex<Vec<(Wanted, SyncSender<Answer>)>> = Mutex::new(Vec::new());

fn answer_area(wanted: Wanted) -> Answer {
    let found = unsafe { actors::actors() };
    let local = found.iter().find(|a| a.flags & sdk::ACTOR_LOCAL != 0);
    let height = wanted.height.or_else(|| local.map(|a| a.position[2])).ok_or("there is no player")?;
    let viewer = found.iter().find(|a| a.id == wanted.id).ok_or("no one has that id")?;
    let Wanted { degrees, step, light, .. } = wanted;
    let query = sdk::AreaQuery { height, degrees, step, range: 0.0, light };
    let started = std::time::Instant::now();
    let spans = unsafe { actors::view_area(wanted.id, query) }.ok_or("the level cannot be asked")?;
    let took = started.elapsed().as_secs_f64() * 1000.0;
    let spans: Vec<String> =
        spans.iter().map(|s| format!("[{:.1},{:.0},{:.0}]", s.yaw, s.from, s.to)).collect();
    let [x, y, z] = viewer.eye;
    Ok(format!(
        r#"{{"eye":[{x:.1},{y:.1},{z:.1}],"height":{height:.1},"ms":{took:.2},"spans":[{}]}}"#,
        spans.join(",")
    ))
}

fn area(wanted: Wanted) -> Answer {
    let (tell, told) = sync_channel(1);
    crate::lock(&AREA_WANTED).push((wanted, tell));
    told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())?
}

/// Who waits for the light at a point.
static LIGHT_WANTED: Mutex<Vec<([f32; 3], SyncSender<Answer>)>> = Mutex::new(Vec::new());

fn light(point: [f32; 3]) -> Answer {
    let (tell, told) = sync_channel(1);
    crate::lock(&LIGHT_WANTED).push((point, tell));
    told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())?
}

/// Who waits for someone to be moved.
static TELEPORT_WANTED: Mutex<Vec<(u32, [f32; 3], SyncSender<Answer>)>> = Mutex::new(Vec::new());

fn teleport(id: u32, place: [f32; 3]) -> Answer {
    let (tell, told) = sync_channel(1);
    crate::lock(&TELEPORT_WANTED).push((id, place, tell));
    told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())?
}

/// Who waits for the variables of an object.
static PROPS_WANTED: Mutex<Vec<(String, SyncSender<Answer>)>> = Mutex::new(Vec::new());

fn props(name: String) -> Answer {
    let (tell, told) = sync_channel(1);
    crate::lock(&PROPS_WANTED).push((name, tell));
    told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())?
}

/// Who waits for someone to be moved in this copy only.
static NUDGE_WANTED: Mutex<Vec<(u32, [f32; 3], SyncSender<Answer>)>> = Mutex::new(Vec::new());

/// Who waits for a variable to be set.
static FLAG_WANTED: Mutex<Vec<(String, String, bool, SyncSender<Answer>)>> = Mutex::new(Vec::new());

/// Who waits to be told of the level.
static WORLD_WANTED: Mutex<Vec<SyncSender<String>>> = Mutex::new(Vec::new());

/// The level is read on the game's thread.
extern "system" fn tell_world() {
    for (id, place, told) in std::mem::take(&mut *crate::lock(&TELEPORT_WANTED)) {
        let moved = unsafe { crate::moves::teleport(id, place) };
        let _ = told.send(moved.then(String::new).ok_or_else(|| "no player or guard with that id could be moved".into()));
    }
    for (id, place, told) in std::mem::take(&mut *crate::lock(&NUDGE_WANTED)) {
        let made = unsafe { actors::teleport(id, place) };
        let _ = told.send(Ok(format!("{made}")));
    }
    for (name, variable, on, told) in std::mem::take(&mut *crate::lock(&FLAG_WANTED)) {
        let set = crate::world::World::find().and_then(|world| unsafe { world.set_named(&name, &variable, on) });
        let _ = told.send(set.map(|()| String::new()));
    }
    for (name, told) in std::mem::take(&mut *crate::lock(&PROPS_WANTED)) {
        let found = crate::world::World::find().and_then(|world| unsafe { world.properties(&name) });
        // a reply is one line
        let _ = told.send(found.map(|text| text.replace('\n', "\u{1f}")));
    }
    for (point, told) in std::mem::take(&mut *crate::lock(&LIGHT_WANTED)) {
        let light = unsafe { actors::light_at(point) };
        let _ = told.send(light.map(|l| format!("{l:.1}")).ok_or_else(|| "the level cannot be asked".into()));
    }
    for (wanted, told) in std::mem::take(&mut *crate::lock(&AREA_WANTED)) {
        let _ = told.send(answer_area(wanted));
    }
    let wanted = std::mem::take(&mut *crate::lock(&WORLD_WANTED));
    if wanted.is_empty() {
        return;
    }
    let json = world_json(&unsafe { actors::everything() });
    for told in wanted {
        let _ = told.send(json.clone());
    }
}

fn world() -> Result<String, String> {
    let (tell, told) = sync_channel(1);
    crate::lock(&WORLD_WANTED).push(tell);
    told.recv_timeout(Duration::from_secs(5)).map_err(|_| "no frame was drawn".to_string())
}

fn world_json(actors: &[(actors::Actor, Vec<u32>)]) -> String {
    const KINDS: [&str; 5] = ["player", "guard", "camera", "turret", "sensor"];
    let numbers = |v: [f32; 3]| format!("[{:.1},{:.1},{:.1}]", v[0], v[1], v[2]);
    let each: Vec<String> = actors
        .iter()
        .map(|(a, sees)| {
            let light = unsafe { actors::actor_light(a.id) };
            let light = light.map_or("null".into(), |l| format!("{l:.1}"));
            let sees: Vec<String> = sees.iter().map(u32::to_string).collect();
            format!(
                concat!(
                    r#"{{"name":{},"class":{},"id":{},"kind":"{}","flags":{},"health":{},"position":{},"#,
                    r#""rotation":{},"eye":{},"look":{},"viewAngle":{:.1},"viewAngleVertical":{:.1},"#,
                    r#""viewDistance":{:.0},"light":{},"target":{},"sees":[{}]}}"#
                ),
                crate::screen::quoted(&a.name),
                crate::screen::quoted(&a.class),
                a.id,
                KINDS.get(a.kind as usize).unwrap_or(&"sensor"),
                a.flags,
                a.health,
                numbers(a.position),
                numbers(a.rotation),
                numbers(a.eye),
                numbers(a.look),
                a.view_angle,
                a.view_angle_vertical,
                a.view_distance,
                light,
                a.target,
                sees.join(",")
            )
        })
        .collect();
    format!("[{}]", each.join(","))
}

fn status() -> String {
    let (width, height) = draw::size();
    let cursor = crate::screen::cursor();
    format!(
        "pid {} size {width}x{height} mouse movements read {} cursor {},{} screens {} coop frame {}",
        std::process::id(),
        input::movements_read(),
        cursor.0,
        cursor.1,
        crate::screen::open(),
        crate::coop::frames().0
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
    fn jobs_are_read_with_their_spaces() {
        let query = Query { text: Some("CREATE GAME".into()), kind: Some("button".into()), ..Query::default() };
        assert_eq!(parse("click 5000\ttext=CREATE GAME\ttype=button\r\n"), Ok(Command::Job(Goal::Click(query), 5000)));
        assert_eq!(parse("waitfor 100\tmission=1"), Ok(Command::Job(Goal::Mission, 100)));
        assert!(parse("click 100\topen=P_MenuSolo").is_err());
        assert!(parse("waitfor 100\tcolour=red").unwrap_err().contains("colour"));
    }

    #[test]
    fn commands_are_read_and_mistakes_named() {
        assert_eq!(parse("tap w 500\r\n"), Ok(Command::Tap(Key::Board(0x11), 500)));
        assert_eq!(parse("teleport 7 1 -2.5 300"), Ok(Command::Teleport(7, [1.0, -2.5, 300.0])));
        assert!(parse("teleport 7 1 2").is_err());
        assert_eq!(parse("move -40 0"), Ok(Command::Move(-40, 0, 0)));
        assert_eq!(parse(r"shot C:\a b\x.bmp"), Ok(Command::Shot(r"C:\a b\x.bmp".into())));
        assert!(parse("down banana").unwrap_err().contains("banana"));
        assert!(parse("wait 999999").is_err());
        assert!(parse("jump").is_err());
    }

}
