//! Cheats for Splinter Cell Chaos Theory, co-op and single player. Each one is a
//! checkbox SplinterAPI adds to the game's settings.
//!
//! Invisibility sets the engine's own `Pawn.bInvisible` on the players, which the
//! game's AI checks before it looks for them. The security cameras, turrets and
//! laser beams do not, so SplinterAPI is asked to hide those players from them,
//! and the wall mines and motion sensors have their own settings changed.

mod devices;
mod game;

use devices::Devices;
use game::{Game, Players};
use splinter_api_sdk::{load, Files};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

static FILES: OnceLock<Files> = OnceLock::new();
static INVISIBLE: AtomicBool = AtomicBool::new(false);
static PLAYERS: Mutex<Option<Players>> = Mutex::new(None);
static DEVICES: Mutex<Option<(Game, Devices)>> = Mutex::new(None);

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

extern "system" fn invisibility() -> u8 {
    INVISIBLE.load(Relaxed) as u8
}

extern "system" fn invisibility_changed(checked: u8) {
    let on = checked != 0;
    INVISIBLE.store(on, Relaxed);
    if let Some(files) = FILES.get() {
        files.ini_write("cheats", "Invisibility", if on { "1" } else { "0" });
    }
    log(if on { "invisibility on" } else { "invisibility off" });
}

/// Runs once per frame on the game's own thread, so the objects hold still.
extern "system" fn frame() {
    let on = INVISIBLE.load(Relaxed);
    if let Some(players) = PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if let Some(count) = unsafe { players.apply(on) } {
            log(&format!("players made invisible: {count}"));
        }
    }
    if let Some((game, devices)) = DEVICES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if let Some(count) = unsafe { devices.apply(game, on) } {
            log(&format!("mine and motion sensor settings changed: {count}"));
        }
    }
}

/// Whether a camera, turret or laser is to ignore this actor.
extern "system" fn unseen(actor: *const c_void) -> u8 {
    let players = PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    let hidden = players.as_ref().is_some_and(|players| players.hides(actor as usize));
    (hidden && INVISIBLE.load(Relaxed)) as u8
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // also pins the DLL, because SplinterAPI calls into it
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log(concat!("--- Cheats ", env!("CARGO_PKG_VERSION")));
        // 1.1 added the checkbox
        let api = match unsafe { load(files, 1) } {
            Ok(api) => api,
            Err(message) => return log(&message),
        };
        let game = match Game::find() {
            Ok(game) => game,
            Err(message) => return log(&message),
        };
        INVISIBLE.store(files.ini_int("cheats", "Invisibility", 0) != 0, Relaxed);
        *PLAYERS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Players::new(game));
        *DEVICES.lock().unwrap_or_else(|e| e.into_inner()) = Some((game, Devices::default()));
        if !api.on_frame(frame) {
            return log("SplinterAPI cannot call this mod every frame: see SplinterAPI.log");
        }
        // guards are fooled without this, so this failing is not fatal
        if !api.on_sight(unseen) {
            log("cameras, turrets and lasers still see you: needs SplinterAPI 1.6.0 or newer, see SplinterAPI.log");
        }
        // the ini still works without the box, so this failing is not fatal
        if !api.add_checkbox("INVISIBILITY", invisibility, invisibility_changed) {
            log("no checkbox in the settings: see SplinterAPI.log");
        }
        log(&format!("loaded, invisibility {}", if invisibility() != 0 { "on" } else { "off" }));
    });
}
