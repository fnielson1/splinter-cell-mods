//! Writes to WorldTest.log, every few seconds of a mission, where the players,
//! guards and cameras are, which of them see the local player and how much ground
//! the nearest guard or camera watches at the player's height. It needs
//! SplinterAPI 1.15.0.
//!
//!   cargo build --release -p world-test
//!   copy the built world_test.dll to System\scripts\WorldTest.asi

use splinter_api_sdk::{load, AreaQuery, AreaSpan, Files, Kind, SplinterApi, ACTOR_LOCAL, SIGHT_SMOKE};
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

/// The ground in the stretches of a view area with bearings `degrees` apart, in
/// square metres.
fn ground(spans: &[AreaSpan], degrees: f32) -> f32 {
    spans.iter().map(|s| degrees.to_radians() / 2.0 * (s.to * s.to - s.from * s.from)).sum::<f32>() / 10_000.0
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
        } else if sight.flags & SIGHT_SMOKE != 0 {
            log(&format!("  only smoke between {} and you ({:.0} away)", other.name, sight.distance));
        }
    }
    let away = |p: [f32; 3]| (0..3).map(|i| (p[i] - me.position[i]).powi(2)).sum::<f32>();
    let watchers = actors.iter().filter(|a| matches!(a.kind, Kind::Guard | Kind::Camera));
    let Some(nearest) = watchers.min_by(|a, b| away(a.position).total_cmp(&away(b.position))) else { return };
    let query = AreaQuery { height: me.position[2], degrees: 3.0, ..AreaQuery::default() };
    if let Some(spans) = api.view_area(nearest.id, query) {
        log(&format!("  {} watches {:.0} square metres at this height", nearest.name, ground(&spans, 3.0)));
    }
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log("--- WorldTest");
        match unsafe { load(files, 10) } {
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
