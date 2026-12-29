//! An in-game level editor for Splinter Cell Chaos Theory: fly the camera, aim
//! at a guard or an object, move or delete it, and save. A mission of that map
//! then starts with the changes, in co-op when both players have the same file.
//!
//! What it is modelled on is the level editor of the unofficial remaster, by
//! Nik0OneShot: see README.txt.

mod camera;
mod changes;

use changes::{Change, Changes};
use splinter_api_sdk::{load, Capture, Files, LevelObject, Panel, SplinterApi, View, ACTOR_LOCAL, OBJECT_MOVABLE};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_DELETE, VK_DOWN, VK_LBUTTON, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

struct Mod {
    api: SplinterApi,
    files: Files,
    panel: Option<Panel>,
    keyboard: Option<Capture>,
    key: i32,
    /// Units a second, and degrees for each count the mouse moves.
    speed: f32,
    turn: (f32, f32),
}
static MOD: OnceLock<Mod> = OnceLock::new();

#[derive(Default)]
struct State {
    /// The map of the mission, such as "01_panama", and empty in the menus.
    map: String,
    /// What the map's file holds, and what was changed and not yet saved.
    saved: Changes,
    session: Changes,
    /// A map was opened, so whatever the editor held is gone.
    reset: bool,
    editor: Option<Editor>,
    /// Asked to open, and waiting to learn where the camera is.
    opening: u32,
    message: Option<(String, Instant)>,
    /// The keys that were down last frame.
    held: Vec<i32>,
    last: Option<Instant>,
    shown: bool,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);

struct Editor {
    view: View,
    selected: Option<LevelObject>,
}

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn say(state: &mut State, text: impl Into<String>) {
    state.message = Some((text.into(), Instant::now() + Duration::from_secs(5)));
}

fn file_of(files: &Files, map: &str) -> PathBuf {
    files.folder().join("LevelEditor").join(format!("{map}.txt"))
}

extern "system" fn map_opened(name: *const u16, len: usize, mission: u8) {
    let Some(me) = MOD.get() else { return };
    // called from where the game opens the file, so only the file is read here
    let name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, len) });
    let name = if mission != 0 { name.rsplit_once('.').map_or(&name[..], |(stem, _)| stem).to_string() } else { String::new() };
    let (saved, bad) = match std::fs::read(file_of(&me.files, &name)) {
        Ok(bytes) if !name.is_empty() => changes::read(&String::from_utf8_lossy(&bytes)),
        _ => Default::default(),
    };
    if let Some(state) = state().as_mut() {
        // the game opens a map's file several times over
        if state.map != name && (!saved.is_empty() || !bad.is_empty()) {
            me.files.log(&format!("{name}: {} changes in its file, lines not understood: {bad:?}", saved.len()));
        }
        state.map = name;
        state.saved = saved;
        state.session.clear();
        state.reset = true;
    }
}

extern "system" fn want() -> u32 {
    state().as_ref().filter(|s| !s.saved.is_empty()).map_or(0, |s| changes::fingerprint(&s.saved))
}

/// The mission's level is ready for its file's changes.
extern "system" fn ready(apply: u8) {
    let Some(me) = MOD.get() else { return };
    let saved = state().as_ref().map(|s| s.saved.clone()).unwrap_or_default();
    // only in co-op, when what the copies would change differs: so one of them
    // has changes, though it may be the other one
    if apply == 0 {
        me.files.log("co-op: the players' level files differ, so nothing is changed");
        if let Some(state) = state().as_mut() {
            say(state, "Level files differ between the players: nothing is changed");
        }
        return;
    }
    if saved.is_empty() {
        return;
    }
    let failed = changes::apply(&saved, |name, change| match change {
        Change::Move(to) => me.api.move_object(name, to),
        Change::Delete => me.api.remove_object(name),
    });
    me.files.log(&format!("level changes made: {} of {}", saved.len() - failed.len(), saved.len()));
    if !failed.is_empty() {
        me.files.log(&format!("not found or not possible: {}", failed.join(", ")));
    }
}

fn focused() -> bool {
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
    owner == unsafe { GetCurrentProcessId() }
}

fn down(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// 1, -1 or 0 by which of two keys is down.
fn axis(forward: i32, back: i32) -> f32 {
    f32::from(down(forward)) - f32::from(down(back))
}

fn letter(c: char) -> i32 {
    c as i32
}

/// Runs once per frame on the game's thread.
extern "system" fn frame() {
    let Some(me) = MOD.get() else { return };
    let mut guard = state();
    let Some(state) = guard.as_mut() else { return };
    let now = Instant::now();
    let passed = state.last.replace(now).map_or(0.0, |then| now.duration_since(then).as_secs_f32().min(0.1));

    let keys = [me.key, i32::from(VK_LBUTTON), letter('E'), letter('X'), i32::from(VK_DELETE), i32::from(VK_RETURN)];
    let held: Vec<i32> = if focused() { keys.into_iter().filter(|&k| down(k)).collect() } else { Vec::new() };
    let pressed: Vec<i32> = held.iter().copied().filter(|k| !state.held.contains(k)).collect();
    state.held = held;

    if std::mem::take(&mut state.reset) {
        close(me, state);
        state.opening = 0;
    }
    // not Alt+Tab
    if pressed.contains(&me.key) && !down(i32::from(VK_MENU)) {
        if state.editor.is_some() {
            close(me, state);
        } else if me.api.in_coop() {
            say(state, "The level editor works in single player only");
        } else if !state.map.is_empty() {
            state.opening = 30;
        }
    }
    if state.opening > 0 {
        state.opening -= 1;
        if let Some(view) = me.api.camera() {
            state.opening = 0;
            open(me, state, view);
        }
    }
    if state.editor.is_some() {
        edit(me, state, &pressed, passed);
    }
    show(me, state);
}

fn open(me: &Mod, state: &mut State, view: View) {
    // again every frame, as a menu that is closed lets the mission run
    if !me.api.pause(true) {
        return say(state, "The level editor could not pause the mission");
    }
    me.api.set_camera(view);
    me.api.capture_mouse(true);
    if let Some(keyboard) = &me.keyboard {
        keyboard.set(true);
    }
    state.editor = Some(Editor { view, selected: None });
    state.message = None;
}

fn close(me: &Mod, state: &mut State) {
    if state.editor.take().is_none() {
        return;
    }
    me.api.release_camera();
    me.api.capture_mouse(false);
    me.api.pause(false);
    me.api.marks(&[]);
    if let Some(keyboard) = &me.keyboard {
        keyboard.set(false);
    }
}

fn edit(me: &Mod, state: &mut State, pressed: &[i32], passed: f32) {
    let Some(editor) = state.editor.as_mut() else { return };
    me.api.pause(true);
    let (dx, dy) = me.api.mouse_moved();
    let [pitch, yaw, _] = &mut editor.view.rotation;
    *yaw = (*yaw + dx as f32 * me.turn.0) % 360.0;
    *pitch = (*pitch - dy as f32 * me.turn.1).clamp(-89.0, 89.0);
    let (pitch, yaw) = (*pitch, *yaw);

    let fast = if down(i32::from(VK_SHIFT)) { 3.0 } else { 1.0 };
    let step = me.speed * fast * passed;
    let playing = focused();
    let key = |k: u16| i32::from(k);
    if playing {
        // flying: along the view, but up and down are the level's
        let by = [axis(letter('W'), letter('S')) * step, axis(letter('D'), letter('A')) * step, 0.0];
        editor.view.position = camera::moved(editor.view.position, camera::axes(pitch, yaw), by);
        editor.view.position[2] += axis(key(VK_SPACE), key(VK_CONTROL)) * step;
    }
    me.api.set_camera(editor.view);

    let aim = [i32::from(VK_LBUTTON), letter('E')].iter().any(|k| pressed.contains(k));
    let delete = [i32::from(VK_DELETE), letter('X')].iter().any(|k| pressed.contains(k));
    let save = pressed.contains(&i32::from(VK_RETURN));
    let mut message = None;

    if aim {
        let eye = editor.view.position;
        let along = camera::axes(pitch, yaw)[0];
        editor.selected = me.api.aim(eye, std::array::from_fn(|i| eye[i] + along[i] * 20_000.0));
        if editor.selected.is_none() {
            let me_too = me.api.actors().unwrap_or_default().into_iter()
                .any(|a| a.has(ACTOR_LOCAL) && camera::passes(eye, along, a.position, 60.0));
            message = Some(if me_too {
                "That is you: your own character cannot be changed"
            } else {
                "Nothing there that can be changed"
            }.to_string());
        }
    }

    if let Some(selected) = editor.selected.as_mut() {
        let across = [
            if playing { axis(key(VK_UP), key(VK_DOWN)) * step / 2.0 } else { 0.0 },
            if playing { axis(key(VK_RIGHT), key(VK_LEFT)) * step / 2.0 } else { 0.0 },
        ];
        let rise = if playing { axis(key(VK_PRIOR), key(VK_NEXT)) * step / 2.0 } else { 0.0 };
        if across != [0.0; 2] || rise != 0.0 {
            if !selected.has(OBJECT_MOVABLE) {
                message = Some("Static objects cannot be moved, only deleted".to_string());
            } else {
                // by the way the camera faces, not by how far it looks up or down
                let mut to = camera::moved(selected.position, camera::axes(0.0, yaw), [across[0], across[1], 0.0]);
                to[2] += rise;
                if me.api.move_object(&selected.name, to) {
                    selected.position = to;
                    state.session.insert(selected.name.clone(), Change::Move(to));
                } else {
                    message = Some(format!("{} could not be moved", selected.name));
                }
            }
        }
    }

    if delete {
        match editor.selected.take() {
            None => message = Some("Select something first".to_string()),
            Some(object) if me.api.remove_object(&object.name) => {
                message = Some(format!("Deleted {}", object.name));
                state.session.insert(object.name, Change::Delete);
            }
            Some(object) => message = Some(format!("{} could not be deleted", object.name)),
        }
    }

    if save {
        message = Some(write(me, state));
    }
    if let Some(message) = message {
        say(state, message);
    }
}

/// Writes the map's file and says how it went.
fn write(me: &Mod, state: &mut State) -> String {
    let all = changes::merged(&state.saved, &state.session);
    let path = file_of(&me.files, &state.map);
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, changes::write(&all)));
    match written {
        Ok(()) => {
            me.files.log(&format!("saved {} changes to {}", all.len(), path.display()));
            let count = all.len();
            state.saved = all;
            state.session.clear();
            format!("Saved: {count} changes in this map")
        }
        Err(error) => {
            me.files.log(&format!("cannot write {}: {error}", path.display()));
            format!("Could not save: {error}")
        }
    }
}

/// The panel and the marks on the screen.
fn show(me: &Mod, state: &mut State) {
    if state.message.as_ref().is_some_and(|(_, until)| *until < Instant::now()) {
        state.message = None;
    }
    let mut lines = Vec::new();
    if let Some(editor) = &state.editor {
        lines.push("LEVEL EDITOR".to_string());
        lines.push("WASD Space Ctrl: fly (Shift fast)".to_string());
        lines.push("E or click: select   X: delete".to_string());
        lines.push("Arrows PgUp PgDn: move a guard".to_string());
        lines.push("Enter: save".to_string());
        lines.push(format!("unsaved changes: {}", state.session.len()));
        if let Some(selected) = &editor.selected {
            lines.push(format!("> {} ({})", selected.name, selected.class));
        }
        if let Some(screen) = me.api.game_state() {
            me.api.marks(&marks(editor, (screen.width, screen.height)));
        }
    }
    if let Some((message, _)) = &state.message {
        lines.push(message.clone());
    }
    if let Some(panel) = &me.panel {
        // an unchanged text is not drawn again
        if !lines.is_empty() || state.shown {
            panel.set(&lines);
        }
        state.shown = !lines.is_empty();
    }
}

/// The crosshair, and a frame around what is selected.
fn marks(editor: &Editor, size: (u32, u32)) -> Vec<[i32; 4]> {
    let (x, y) = (size.0 as i32 / 2, size.1 as i32 / 2);
    let mut marks = vec![[x - 8, y - 1, x - 3, y + 1], [x + 3, y - 1, x + 8, y + 1], [x - 1, y - 8, x + 1, y - 3], [x - 1, y + 3, x + 1, y + 8]];
    let [pitch, yaw, _] = editor.view.rotation;
    let found = editor.selected.as_ref().and_then(|selected| {
        camera::on_screen(editor.view.position, pitch, yaw, editor.view.fov, size, selected.position)
    });
    if let Some((x, y)) = found {
        let r = 14;
        marks.extend([[x - r, y - r, x + r, y - r + 2], [x - r, y + r - 2, x + r, y + r], [x - r, y - r, x - r + 2, y + r], [x + r - 2, y - r, x + r, y + r]]);
    }
    marks
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // also pins the DLL, because SplinterAPI calls into it
        let files = Files::of(InitializeASI as *const ());
        files.log(concat!("--- LevelEditor ", env!("CARGO_PKG_VERSION")));
        if splinter_api_sdk::is_versus() {
            return;
        }
        let api = match unsafe { load(&files, 13) } {
            Ok(api) => api,
            Err(message) => return files.log(&message),
        };
        let number = |key, default| files.ini_int("editor", key, default);
        let turn = number("sensitivity", 100).clamp(1, 1000) as f32 / 100.0 * 0.08;
        let me = Mod {
            api,
            panel: api.panel(),
            keyboard: api.capture(),
            key: number("key", i32::from(VK_TAB)),
            speed: number("speed", 400).clamp(10, 10_000) as f32,
            turn: (turn, if number("invert", 0) != 0 { -turn } else { turn }),
            files,
        };
        *state() = Some(State::default());
        if MOD.set(me).is_err() {
            return;
        }
        let Some(me) = MOD.get() else { return };
        if !(api.on_map(map_opened) && api.on_level(want, ready) && api.on_frame(frame)) {
            me.files.log("SplinterAPI cannot call this mod: see SplinterAPI.log");
        }
    });
}
