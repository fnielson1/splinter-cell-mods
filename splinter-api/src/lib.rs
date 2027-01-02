//! SplinterAPI: the mod that does the hooking in Splinter Cell Chaos Theory for
//! other mods.
//!
//! A mod loads this file, asks `SplinterAPI_Get` for the table of functions and
//! registers what it wants from them. Registering is what gets a part of the game
//! hooked. Menu features are hooked at once, because the game reads its menus
//! early; network, file and keyboard hooks wait until the game creates Direct3D.
//!
//! Its own features that hook anything are the co-op fix (`coop`), co-op
//! resyncing (`resync`), whistling in co-op (`whistle`) and remote control, each
//! unless turned off, and the guards against a grab that crashes the game
//! (`grab`) and a co-op freeze (`history`).

mod automation;
mod bind;
mod coop;
mod coop_map;
mod moves;
mod exports;
mod facing;
mod draw;
mod frame;
mod grab;
mod guard_sync;
mod history;
mod hooks;
mod input;
mod level;
mod list_bar;
mod keyboard;
mod maps;
mod menu;
mod mission_list;
mod mouse;
mod net;
mod page;
mod ping;
mod remote;
mod resync;
mod screen;
mod shared;
mod sight;
mod snapshot;
mod sound_waits;
mod outro;
mod textures;
mod trace;
mod view;
mod whistle;
mod world;

use splinter_api_sdk::*;
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use windows_sys::Win32::UI::WindowsAndMessaging::DisableProcessWindowsGhosting;

static FILES: OnceLock<Files> = OnceLock::new();

/// Opens the log, once. The first mod to ask or the ASI loader gets here first.
fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // the address is in this module, which also keeps it loaded
        let _ = FILES.set(Files::of(start as *const ()));
        log(concat!("--- SplinterAPI ", env!("CARGO_PKG_VERSION"), " loaded"));
    });
}

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

/// A panic elsewhere must not leave anything stuck, so poisoning is ignored.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Registered callbacks. They are copied out before being called, so that a
/// callback may call back into the API.
struct Callbacks<T>(Mutex<Vec<T>>);

impl<T: Copy> Callbacks<T> {
    const fn new() -> Self {
        Callbacks(Mutex::new(Vec::new()))
    }

    fn add(&self, callback: T) {
        lock(&self.0).push(callback);
    }

    fn all(&self) -> Vec<T> {
        lock(&self.0).clone()
    }

    fn any(&self) -> bool {
        !lock(&self.0).is_empty()
    }
}

static TABLE: Table = Table {
    major: MAJOR,
    minor: MINOR,
    size: std::mem::size_of::<Table>() as u32,
    panel_create: draw::panel_create,
    panel_set: draw::panel_set,
    on_frame: draw::on_frame,
    capture_create: keyboard::capture_create,
    capture_set: keyboard::capture_set,
    on_network: net::on_network,
    on_map: maps::on_map,
    on_mouse: mouse::on_mouse,
    add_slider: menu::add_slider,
    add_checkbox: menu::add_checkbox,
    add_button: menu::add_button,
    input_create: input::input_create,
    input_key: input::input_key,
    input_button: input::input_button,
    input_move: input::input_move,
    input_release: input::input_release,
    on_sight: sight::on_sight,
    add_shared_flag: shared::add_shared_flag,
    in_coop: coop::coop_running,
    read_menu: exports::read_menu,
    game_state: exports::game_state,
    automate: exports::automate,
    input_tap: exports::input_tap,
    input_unfocused: input::input_unfocused,
    coop_desync: exports::coop_desync,
    read_world: exports::read_world,
    sight: exports::sight,
    view_area: exports::view_area,
    light_at: exports::light_at,
    actor_light: exports::actor_light,
    on_device: draw::on_device,
    on_texture: textures::on_texture,
    teleport: exports::teleport,
    read_objects: exports::read_objects,
    aim: exports::aim,
    move_object: exports::move_object,
    remove_object: exports::remove_object,
    on_level: level::on_level,
    camera: view::camera,
    set_camera: view::set_camera,
    pause: view::pause,
    capture_mouse: view::capture_mouse,
    mouse_moved: view::mouse_moved,
    marks: draw::marks,
    coop_map: coop_map::coop_map,
    coop_mission: mission_list::coop_mission,
    on_bind: bind::on_bind,
    on_address: bind::on_address,
};

/// # Safety
/// The two pointers must be null or writable. Must not be called under the
/// loader lock.
#[export_name = "SplinterAPI_Get"]
pub unsafe extern "system" fn get(
    major: u32,
    minor: u32,
    installed_major: *mut u32,
    installed_minor: *mut u32,
) -> *const Table {
    start();
    if !installed_major.is_null() && !installed_minor.is_null() {
        *installed_major = MAJOR;
        *installed_minor = MINOR;
    }
    if compatible((MAJOR, MINOR), (major, minor)) {
        &TABLE
    } else {
        log(&format!("refused a mod that needs version {major}.{minor}; this is {MAJOR}.{MINOR}"));
        std::ptr::null()
    }
}

/// Called by the ASI loader. Logs the version even when no mod asks for
/// anything, and keeps videos visible.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    start();
    // Versus has its own input and Direct3D, which remote control leaves alone
    if let Some(files) = FILES.get().filter(|_| !is_versus()) {
        if files.ini_int("coop", "sync_fix", 1) != 0 {
            coop::install();
            sound_waits::install();
            outro::install();
        }
        let coop = |key, default| files.ini_int("coop", key, default) != 0;
        resync::start(coop("resync", 0), coop("reseed", 1), coop("moves", 1), coop("check_turns", 0), coop("rotation_sync", 1));
        if coop("guard_sync", 1) {
            guard_sync::start();
        }
        if coop("history_fix", 1) {
            history::install();
        }
        if coop("trace", 1) {
            trace::start();
        }
        if coop("snapshot", 1) {
            snapshot::start();
        }
        if files.ini_int("coop", "whistle", 1) != 0 {
            whistle::install();
        }
        grab::install();
        // screens opened before this are not seen, and mods may want them
        screen::hook();
        // for mods and remote control to tell whether a mission is running
        let _ = unsafe { coop::find_session() };
        remote::start(files.ini_int("remote", "enabled", 1) != 0);
    }
    // The game reads no window messages while it plays a video, so after a few
    // seconds Windows would cover it with a still "(Not Responding)" window,
    // which looks like a freeze for the minutes the video lasts.
    unsafe { DisableProcessWindowsGhosting() };
}
