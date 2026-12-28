//! Lets mods change the mouse movement the menu cursor gets. The menus and the
//! quick inventory (Ctrl) are drawn by the game's Magma UI, which adds the
//! movement to its cursor one to one; aiming does not go through here.

use crate::{hooks, log, Callbacks};
use splinter_api_sdk::signature;
use splinter_api_sdk::{is_versus, MouseFn, AXIS_X, AXIS_Y};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// The game's key codes for mouse movement.
const MOUSE_X: u32 = 0xE4;
const MOUSE_Y: u32 = 0xE5;

/// Start of SCMagmaInteraction's handler for axis input. Addresses and call
/// offsets, which differ when the code moves, are `??`.
const CURSOR_FUNCTION: &str = "83 ec 2c 55 57 8b f9 8b 6f 40 85 ed 0f 84 ?? ?? ?? ?? \
    56 8b cd e8 ?? ?? ?? ?? 8b f0 85 f6 89 74 24 18 0f 84 ?? ?? ?? ?? 6a 00 8b ce e8";

static MODS: Callbacks<MouseFn> = Callbacks::new();
type MoveCursor = unsafe extern "thiscall" fn(*mut c_void, u32, f32) -> u32;
static MOVE_CURSOR: AtomicUsize = AtomicUsize::new(0);

/// Hooks the handler, once.
pub fn install() -> bool {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    *HOOKED.get_or_init(|| match unsafe { hook() } {
        Ok(()) => {
            log("mouse hook: the menu cursor");
            true
        }
        Err(message) => {
            log(&format!("menu mouse movement is unavailable: {message}"));
            false
        }
    })
}

pub extern "system" fn on_mouse(callback: MouseFn) -> bool {
    let hooked = install();
    if hooked {
        MODS.add(callback);
    }
    hooked
}

unsafe fn hook() -> Result<(), String> {
    if is_versus() {
        return Err("Versus has other menus".into());
    }
    let target = signature::locate(CURSOR_FUNCTION)?;
    let ok = hooks::create_at(target, move_cursor as *const (), &MOVE_CURSOR) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

unsafe extern "thiscall" fn move_cursor(this: *mut c_void, key: u32, mut delta: f32) -> u32 {
    if key == MOUSE_X || key == MOUSE_Y {
        let axis = if key == MOUSE_X { AXIS_X } else { AXIS_Y };
        for callback in MODS.all() {
            delta = callback(axis, delta);
        }
    }
    let original: MoveCursor = std::mem::transmute(MOVE_CURSOR.load(Relaxed));
    let before = crate::screen::cursors();
    let result = original(this, key, delta);
    crate::screen::mouse_moved(&before);
    result
}
