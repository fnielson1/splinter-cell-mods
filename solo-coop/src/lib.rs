//! Lets two players play Splinter Cell Chaos Theory's solo mission Lighthouse
//! together: while its setting is on, co-op loads Lighthouse when the menu
//! says Panama. SplinterAPI does the rest, and only when both players have it on.

use splinter_api_sdk::{load, Files, SplinterApi};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Once, OnceLock};

/// The co-op menu's mission, and the solo one played in its place.
const MENU: &str = "01_Panama";
const SOLO: &str = "01_Lighthouse";

static FILES: OnceLock<Files> = OnceLock::new();
static API: OnceLock<SplinterApi> = OnceLock::new();
static ON: AtomicBool = AtomicBool::new(false);

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

/// What to load instead of the menu's mission.
fn instead(on: bool) -> Option<&'static str> {
    on.then_some(SOLO)
}

/// Tells SplinterAPI, which is done when it is off as well: the partner is then
/// told that this player has the mod and not the setting.
fn choose(on: bool) {
    let Some(&api) = API.get() else { return };
    if !api.coop_map(MENU, instead(on)) {
        log("SplinterAPI cannot change the co-op mission");
    }
}

extern "system" fn value() -> u8 {
    ON.load(Relaxed) as u8
}

extern "system" fn changed(on: u8) {
    let on = on != 0;
    ON.store(on, Relaxed);
    if let Some(files) = FILES.get() {
        files.ini_write("solo-coop", "Lighthouse", if on { "1" } else { "0" });
    }
    log(&format!("Lighthouse {}", if on { "on" } else { "off" }));
    choose(on);
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // also pins the DLL, because SplinterAPI calls into it
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log(concat!("--- SoloCoop ", env!("CARGO_PKG_VERSION")));
        let api = match unsafe { load(files, 14) } {
            Ok(api) => api,
            Err(message) => return log(&message),
        };
        let _ = API.set(api);
        let on = files.ini_int("solo-coop", "Lighthouse", 0) != 0;
        ON.store(on, Relaxed);
        choose(on);
        if !api.add_checkbox("SOLO CO-OP LIGHTHOUSE", value, changed) {
            log("no box in the settings: see SplinterAPI.log");
        }
        log(&format!("loaded, Lighthouse {}", if on { "on" } else { "off" }));
    });
}

#[cfg(test)]
mod tests {
    use super::{instead, SOLO};

    #[test]
    fn nothing_is_swapped_while_off() {
        assert_eq!(instead(false), None);
        assert_eq!(instead(true), Some(SOLO));
    }
}
