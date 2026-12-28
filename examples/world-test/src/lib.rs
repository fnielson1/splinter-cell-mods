//! Writes to WorldTest.log, every few seconds of a mission, where the players,
//! guards and cameras are and which of them see the local player. It needs
//! SplinterAPI 1.13.0.
//!
//!   cargo build --release -p world-test
//!   copy the built world_test.dll to System\scripts\WorldTest.asi

use splinter_api_sdk::{load, Files, Kind, SplinterApi, ACTOR_LOCAL};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Once, OnceLock};

static FILES: OnceLock<Files> = OnceLock::new();
static API: OnceLock<SplinterApi> = OnceLock::new();
static FRAME: AtomicU32 = AtomicU32::new(0);

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

/// Runs once per frame on the game's thread, which is where the level is read.
extern "system" fn frame() {
    if FRAME.fetch_add(1, Relaxed) % 300 != 0 {
        return;
    }
    let Some(&api) = API.get() else { return };
    let actors = api.actors().unwrap_or_default();
    let Some(me) = actors.iter().find(|a| a.has(ACTOR_LOCAL)) else { return };
    let count = |kind| actors.iter().filter(|a| a.kind == kind).count();
    log(&format!(
        "{} players, {} guards, {} cameras, {} turrets; {} at {:.0?} looking {:.0?}",
        count(Kind::Player),
        count(Kind::Guard),
        count(Kind::Camera),
        count(Kind::Turret),
        me.name,
        me.position,
        me.look
    ));
    for other in actors.iter().filter(|a| a.id != me.id) {
        let Some(sight) = api.sight(other.id, me.id) else { continue };
        if sight.seen() {
            log(&format!("  seen by {} ({:.0} away, {:.0} degrees off)", other.name, sight.distance, sight.angle));
        }
    }
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log("--- WorldTest");
        match unsafe { load(files, 8) } {
            Ok(api) => {
                let _ = API.set(api);
                if !api.on_frame(frame) {
                    log("FAILED: no frames");
                }
            }
            Err(message) => log(&message),
        }
    });
}
