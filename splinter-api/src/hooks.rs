//! Creating hooks, and installing those that wait for the game to start.

use crate::{bind, draw, keyboard, log, maps, net};
use minhook::MinHook;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static GAME_STARTED: AtomicBool = AtomicBool::new(false);

/// Prepares a hook on an exported function, so every caller goes through it
/// however it got the address. `original` receives an address that still runs the
/// unhooked function. The hook is off until enabled.
pub unsafe fn create_api(dll: &str, name: &str, hook: *const (), original: &AtomicUsize) -> bool {
    match MinHook::create_hook_api(dll, name, hook as *mut c_void) {
        Ok(f) => {
            original.store(f as usize, Relaxed);
            true
        }
        Err(status) => {
            log(&format!("cannot hook {name}: {status}"));
            false
        }
    }
}

/// The same for a function found by address.
pub unsafe fn create_at(target: *mut c_void, hook: *const (), original: &AtomicUsize) -> bool {
    match MinHook::create_hook(target, hook as *mut c_void) {
        Ok(f) => {
            original.store(f as usize, Relaxed);
            true
        }
        Err(status) => {
            log(&format!("cannot hook {target:?}: {status}"));
            false
        }
    }
}

pub unsafe fn enable() -> bool {
    match MinHook::enable_all_hooks() {
        Ok(()) => true,
        Err(status) => {
            log(&format!("cannot enable the hooks: {status}"));
            false
        }
    }
}

/// Something was registered that waits for the game to start. Direct3D being
/// created is how that is noticed, so it is hooked first.
pub fn requested() {
    if GAME_STARTED.load(Relaxed) {
        install();
    } else {
        draw::hook_direct3d();
    }
}

pub fn game_started() {
    if !GAME_STARTED.swap(true, Relaxed) {
        install();
    }
}

/// Each part installs once, and only if a mod has asked for it.
fn install() {
    unsafe {
        keyboard::install();
        net::install();
        bind::install();
        maps::install();
    }
}
