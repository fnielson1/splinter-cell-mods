//! Cheats for Splinter Cell Chaos Theory, co-op and single player. Each one is a
//! checkbox SplinterAPI adds to the game's settings.
//!
//! Invisibility sets the engine's own `Pawn.bInvisible` on the players, which the
//! game's AI checks before it looks for them. The security cameras, turrets and
//! laser beams do not, so SplinterAPI is asked to hide those players from them,
//! and the wall mines and motion sensors have their own settings changed.
//!
//! Invulnerability sets the engine's own `EPlayerController.bInvincible` on the
//! players, which their damage and their deadly falls check.

mod devices;
mod game;

use devices::Devices;
use game::{Game, Players, Shield};
use splinter_api_sdk::{load, Files, SplinterApi};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F11};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

static FILES: OnceLock<Files> = OnceLock::new();
static API: OnceLock<SplinterApi> = OnceLock::new();
/// Whether the players are being kept invisible. In co-op it is the host's box,
/// and it lags the box by the frames it takes to reach the other player.
static HIDING: AtomicBool = AtomicBool::new(false);
static INVISIBLE: AtomicBool = AtomicBool::new(false);
static PLAYERS: Mutex<Option<Players>> = Mutex::new(None);
static DEVICES: Mutex<Option<(Game, Devices)>> = Mutex::new(None);
static INVULNERABLE: AtomicBool = AtomicBool::new(false);
/// As `HIDING`, for invulnerability.
static SHIELDING: AtomicBool = AtomicBool::new(false);
static SHIELD: Mutex<Option<Shield>> = Mutex::new(None);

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

extern "system" fn invulnerability() -> u8 {
    INVULNERABLE.load(Relaxed) as u8
}

extern "system" fn invulnerability_changed(checked: u8) {
    let on = checked != 0;
    INVULNERABLE.store(on, Relaxed);
    if let Some(files) = FILES.get() {
        files.ini_write("cheats", "Invulnerability", if on { "1" } else { "0" });
    }
    log(if on { "invulnerability on" } else { "invulnerability off" });
}

/// Whether F11 was down in the last frame.
static TOGGLE_DOWN: AtomicBool = AtomicBool::new(false);

/// Whether the game is the program being typed into.
fn focused() -> bool {
    let mut owner = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
        owner == GetCurrentProcessId()
    }
}

/// F11 ticks and unticks the INVULNERABILITY box, once for each press.
fn shortcut() {
    let down = unsafe { GetAsyncKeyState(VK_F11 as i32) } < 0;
    if down && !TOGGLE_DOWN.swap(down, Relaxed) && focused() {
        invulnerability_changed(!INVULNERABLE.load(Relaxed) as u8);
    }
    TOGGLE_DOWN.store(down, Relaxed);
}

/// Runs once per frame on the game's own thread, so the objects hold still.
extern "system" fn frame() {
    shortcut();
    // co-op is left to `shared_frame`: each copy draws frames at its own times
    if !API.get().is_some_and(|api| api.in_coop()) {
        apply(INVISIBLE.load(Relaxed), None);
        protect(INVULNERABLE.load(Relaxed), None);
    }
}

/// As `shared_frame`, for invulnerability.
extern "system" fn shared_shield(on: u8, frame: u32) {
    if (on != 0) != SHIELDING.load(Relaxed) {
        log(&format!("co-op: invulnerability {} from frame {frame}", if on != 0 { "on" } else { "off" }));
    }
    protect(on != 0, Some(frame));
}

fn protect(on: bool, shared_frame: Option<u32>) {
    SHIELDING.store(on, Relaxed);
    if let Some(shield) = SHIELD.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if let Some(frame) = shared_frame {
            shield.follow(frame);
        }
        if let Some(count) = unsafe { shield.apply(on) } {
            log(&format!("players made invulnerable: {count}"));
        }
    }
}

/// Runs at the same point of the simulation on both copies of a co-op game.
extern "system" fn shared_frame(on: u8, frame: u32) {
    if (on != 0) != HIDING.load(Relaxed) {
        log(&format!("co-op: invisibility {} from frame {frame}", if on != 0 { "on" } else { "off" }));
    }
    apply(on != 0, Some(frame));
}

fn apply(on: bool, shared_frame: Option<u32>) {
    HIDING.store(on, Relaxed);
    if let Some(players) = PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if let Some(frame) = shared_frame {
            players.follow(frame);
        }
        if let Some(count) = unsafe { players.apply(on) } {
            log(&format!("players made invisible: {count}"));
        }
    }
    if let Some((game, devices)) = DEVICES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if let Some(frame) = shared_frame {
            devices.follow(frame);
        }
        if let Some(count) = unsafe { devices.apply(game, on) } {
            log(&format!("mine and motion sensor settings changed: {count}"));
        }
    }
}

/// Whether a camera, turret or laser is to ignore this actor.
extern "system" fn unseen(actor: *const c_void) -> u8 {
    let players = PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    let hidden = players.as_ref().is_some_and(|players| players.hides(actor as usize));
    (hidden && HIDING.load(Relaxed)) as u8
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
        INVULNERABLE.store(files.ini_int("cheats", "Invulnerability", 0) != 0, Relaxed);
        *SHIELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Shield::new(game));
        let _ = API.set(api);
        // without this, co-op copies with different boxes drift apart
        if !api.add_shared_flag(invisibility, shared_frame) {
            log("in co-op both players must tick the box alike: needs SplinterAPI 1.8.0 or newer, see SplinterAPI.log");
        }
        // SplinterAPI before 1.21.0 takes one shared setting only
        if !api.add_shared_flag(invulnerability, shared_shield) {
            log("no invulnerability in co-op: needs SplinterAPI 1.21.0 or newer, see SplinterAPI.log");
        }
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
        if !api.add_checkbox("INVULNERABILITY", invulnerability, invulnerability_changed) {
            log("no checkbox in the settings: see SplinterAPI.log");
        }
        let state = |on: u8| if on != 0 { "on" } else { "off" };
        log(&format!("loaded, invisibility {}, invulnerability {}", state(invisibility()), state(invulnerability())));
    });
}
