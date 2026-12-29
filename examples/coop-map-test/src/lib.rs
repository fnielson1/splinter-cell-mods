//! Loads another map in co-op as `scripts\CoopMapTest.txt` says, and follows
//! the file when it changes. It needs interface 1.14. Each line names the map
//! chosen in the menu and the map to load for it:
//!
//!   01_Panama 01_Lighthouse
//!
//! Both players need the same line. A copy whose file is empty or missing has
//! nothing chosen. `CoopMapTest.<process id>.txt` is read in its place when
//! there is one, to try two copies on one PC that differ.
//!
//!   cargo build --release -p coop-map-test
//!   copy the built coop_map_test.dll to System\scripts\CoopMapTest.asi

use splinter_api_sdk::{load, Files, SplinterApi};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

static FILES: OnceLock<Files> = OnceLock::new();
static API: OnceLock<SplinterApi> = OnceLock::new();
static FRAME: AtomicU32 = AtomicU32::new(0);
/// The text last acted on.
static DONE: Mutex<String> = Mutex::new(String::new());

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

fn text() -> String {
    let Some(files) = FILES.get() else { return String::new() };
    let own = files.folder().join(format!("CoopMapTest.{}.txt", std::process::id()));
    std::fs::read_to_string(own)
        .or_else(|_| std::fs::read_to_string(files.folder().join("CoopMapTest.txt")))
        .unwrap_or_default()
}

/// Makes the choices of `new`, taking back those of `old` that it lacks.
fn choose(api: SplinterApi, old: &str, new: &str) {
    let pairs = |text: &str| -> Vec<(String, String)> {
        text.lines()
            .filter_map(|line| line.split_once(char::is_whitespace))
            .map(|(from, to)| (from.to_string(), to.trim().to_string()))
            .collect()
    };
    let new = pairs(new);
    for (from, _) in pairs(old) {
        if !new.iter().any(|(kept, _)| *kept == from) {
            api.coop_map(&from, None);
        }
    }
    for (from, to) in &new {
        log(&format!("{from} -> {to}: {}", api.coop_map(from, Some(to))));
    }
}

fn follow() {
    let Some(&api) = API.get() else { return };
    let now = text();
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if *done != now {
        choose(api, &done, &now);
        *done = now;
    }
}

extern "system" fn frame() {
    if FRAME.fetch_add(1, Relaxed) % 30 == 0 {
        follow();
    }
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log("--- CoopMapTest");
        match unsafe { load(files, 14) } {
            Ok(api) => {
                let _ = API.set(api);
                // says that this copy has the mod, with nothing chosen too
                api.coop_map("01_Panama", None);
                follow();
                if !api.on_frame(frame) {
                    log("FAILED: no frames");
                }
            }
            Err(message) => log(&message),
        }
    });
}
