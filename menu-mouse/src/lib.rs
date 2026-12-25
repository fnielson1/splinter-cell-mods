//! Mouse sensitivity for the menu cursor of Splinter Cell Chaos Theory.
//!
//! The menus and the quick inventory (Ctrl) add the mouse movement to their
//! cursor one to one. The in-game mouse sensitivity only applies to aiming. This
//! scales that movement and adds a slider for it to the game's settings, both
//! through SplinterAPI.

mod scale;
mod settings;

use splinter_api_sdk::{load, AXIS_X};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once};

/// Fractions of a pixel not yet passed on, for x and y.
static REMAINDER: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);

extern "system" fn move_cursor(axis: u32, delta: f32) -> f32 {
    static SEEN: AtomicBool = AtomicBool::new(false);
    if !SEEN.swap(true, Relaxed) {
        settings::log("the menu cursor moved: the mod is working");
    }
    let sensitivity = settings::sensitivity();
    let mut remainder = REMAINDER.lock().unwrap_or_else(|e| e.into_inner());
    let axis = if axis == AXIS_X { 0 } else { 1 };
    scale::scale(&mut remainder[axis], delta, sensitivity)
}

/// The slider shows a percentage: 100 is the game's own speed.
extern "system" fn slider_value() -> f32 {
    settings::sensitivity() * 100.0
}

extern "system" fn slider_moved(percent: f32) {
    settings::set_sensitivity(percent / 100.0);
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = settings::load();
        settings::log(concat!("--- MenuMouse ", env!("CARGO_PKG_VERSION")));
        // 1.0 has everything this mod uses
        let api = match unsafe { load(files, 0) } {
            Ok(api) => api,
            Err(message) => return settings::log(&message),
        };
        if !api.on_mouse(move_cursor) {
            return settings::log("SplinterAPI cannot change the menu cursor: see SplinterAPI.log");
        }
        // the cursor speed works without the slider, so this failing is not fatal
        if !api.add_slider("MOUSE MENU SENSITIVITY", slider_value, slider_moved) {
            settings::log("no slider in the settings: see SplinterAPI.log");
        }
        settings::log(&format!("loaded, sensitivity {}", settings::sensitivity()));
    });
}
