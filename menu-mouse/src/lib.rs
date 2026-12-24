//! Mouse sensitivity for the menu cursor of Splinter Cell Chaos Theory.
//!
//! The menus and the quick inventory (Ctrl) are drawn by the game's Magma UI,
//! which adds the mouse movement to its cursor one to one. The in-game mouse
//! sensitivity only applies to aiming. This hooks the function that moves the
//! cursor and scales the movement it is given, and adds a slider for it to the
//! game's settings.

mod menu;
mod page;
mod scale;
mod settings;
mod signature;

use minhook::MinHook;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// The game's key codes for mouse movement.
const MOUSE_X: u32 = 0xE4;
const MOUSE_Y: u32 = 0xE5;

/// Start of SCMagmaInteraction's handler for axis input. Addresses and call
/// offsets, which differ when the code moves, are `None`.
const CURSOR_FUNCTION: &str = "83 ec 2c 55 57 8b f9 8b 6f 40 85 ed 0f 84 ?? ?? ?? ?? \
    56 8b cd e8 ?? ?? ?? ?? 8b f0 85 f6 89 74 24 18 0f 84 ?? ?? ?? ?? 6a 00 8b ce e8";

type MoveCursor = unsafe extern "thiscall" fn(*mut c_void, u32, f32) -> u32;
static MOVE_CURSOR: AtomicUsize = AtomicUsize::new(0);

/// Fractions of a pixel not yet passed on, for x and y.
static REMAINDER: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);

unsafe extern "thiscall" fn move_cursor(this: *mut c_void, key: u32, mut delta: f32) -> u32 {
    if key == MOUSE_X || key == MOUSE_Y {
        static SEEN: AtomicBool = AtomicBool::new(false);
        if !SEEN.swap(true, Relaxed) {
            settings::log("the menu cursor moved: the mod is working");
        }
        let sensitivity = settings::sensitivity();
        let mut remainder = REMAINDER.lock().unwrap_or_else(|e| e.into_inner());
        delta = scale::scale(&mut remainder[(key - MOUSE_X) as usize], delta, sensitivity);
    }
    let original: MoveCursor = std::mem::transmute(MOVE_CURSOR.load(Relaxed));
    original(this, key, delta)
}

/// Where the game's function that starts like `pattern` is.
fn locate(code: &[u8], pattern: &str) -> Result<*mut c_void, String> {
    signature::find_only(code, &signature::parse(pattern))
        .map(|offset| code[offset..].as_ptr() as *mut c_void)
        .ok_or_else(|| "a game function was not found: unsupported game version".to_string())
}

unsafe fn hook_function(target: *mut c_void, detour: *const c_void, original: &AtomicUsize) -> Result<(), String> {
    let trampoline = MinHook::create_hook(target, detour as *mut c_void)
        .map_err(|status| format!("cannot hook {target:?}: {status}"))?;
    original.store(trampoline as usize, Relaxed);
    Ok(())
}

unsafe fn hook() -> Result<(), String> {
    let code = signature::code_section(GetModuleHandleW(std::ptr::null()) as *const u8)
        .ok_or("the game has no .text section")?;
    hook_function(locate(code, CURSOR_FUNCTION)?, move_cursor as *const c_void, &MOVE_CURSOR)?;
    // the cursor speed works without the slider, so this failing is not fatal
    if let Err(message) = menu::hook(code) {
        settings::log(&format!("no slider in the settings: {message}"));
    }
    MinHook::enable_all_hooks().map_err(|status| format!("cannot enable the hooks: {status}"))
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        settings::load();
        match unsafe { hook() } {
            Ok(()) => settings::log(&format!("loaded, sensitivity {}", settings::sensitivity())),
            Err(message) => settings::log(&message),
        }
    });
}
