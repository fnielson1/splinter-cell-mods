//! Changes the level as `scripts\LevelTest.txt` says, each time that file
//! changes, and writes what happened to LevelTest.log. It needs interface 1.13.
//! The lines it takes:
//!
//!   list                 every guard, and how many static objects
//!   aim                  what the local player is looking at
//!   aimat x y z          what is first on the way to that point
//!   move <name> x y z    moves a guard
//!   remove <name>        removes a guard or static object
//!   near x y z distance  the objects that close
//!   view, cam x y z pitch yaw, uncam, pause on|off, mouse on|off, moved,
//!   mark, unmark         what it says of the camera, pause, mouse and marks
//!
//! It also takes `scripts\LevelTestStart.txt`: the lines to run whenever a
//! mission's level is ready, which in co-op is only when both copies have the
//! same file.
//!
//!   cargo build --release -p level-test
//!   copy the built level_test.dll to System\scripts\LevelTest.asi

use splinter_api_sdk::{load, Files, LevelObject, SplinterApi, View, ACTOR_LOCAL, OBJECT_GUARD};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

static FILES: OnceLock<Files> = OnceLock::new();
static API: OnceLock<SplinterApi> = OnceLock::new();
static FRAME: AtomicU32 = AtomicU32::new(0);
static DONE: Mutex<String> = Mutex::new(String::new());

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

fn described(o: &LevelObject) -> String {
    format!("{} ({}) at {:.0?}, radius {:.0}, height {:.0}", o.name, o.class, o.position, o.radius, o.height)
}

/// What the local player looks at, up to 100 metres away.
fn aimed(api: SplinterApi) -> Option<LevelObject> {
    let me = api.actors()?.into_iter().find(|a| a.has(ACTOR_LOCAL))?;
    let (pitch, yaw) = (me.look[0].to_radians(), me.look[1].to_radians());
    let ahead = [pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin()];
    api.aim(me.eye, std::array::from_fn(|i| me.eye[i] + ahead[i] * 10_000.0))
}

fn run(api: SplinterApi, line: &str) {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words[..] {
        ["list"] => {
            let objects = api.objects().unwrap_or_default();
            let guards = objects.iter().filter(|o| o.has(OBJECT_GUARD));
            for guard in guards.clone() {
                log(&format!("  {}", described(guard)));
            }
            log(&format!("{} guards, {} static objects", guards.count(), objects.len() - objects.iter().filter(|o| o.has(OBJECT_GUARD)).count()));
        }
        ["near", x, y, z, within] => {
            let [x, y, z, within] = [x, y, z, within].map(|w| w.parse().unwrap_or(f32::NAN));
            for o in api.objects().unwrap_or_default() {
                let away = (o.position[0] - x).hypot(o.position[1] - y);
                if away < within && (o.position[2] - z).abs() < 200.0 {
                    log(&format!("near {away:.0}: {}", described(&o)));
                }
            }
        }
        ["aim"] => match aimed(api) {
            Some(object) => log(&format!("aim: {}", described(&object))),
            None => log("aim: nothing"),
        },
        ["aimat", x, y, z] => {
            let at = [x, y, z].map(|w| w.parse().unwrap_or(f32::NAN));
            let eye = api.actors().unwrap_or_default().into_iter().find(|a| a.has(ACTOR_LOCAL)).map(|a| a.eye);
            match eye.and_then(|eye| api.aim(eye, at)) {
                Some(object) => log(&format!("aimat: {}", described(&object))),
                None => log("aimat: nothing"),
            }
        }
        ["view"] => log(&format!("view: {:.0?}", api.camera())),
        ["cam", x, y, z, pitch, yaw] => {
            let [x, y, z, pitch, yaw] = [x, y, z, pitch, yaw].map(|w| w.parse().unwrap_or(f32::NAN));
            let fov = api.camera().map_or(90.0, |v| v.fov);
            log(&format!("cam: {}", api.set_camera(View { position: [x, y, z], rotation: [pitch, yaw, 0.0], fov })));
        }
        ["uncam"] => api.release_camera(),
        ["pause", on] => log(&format!("pause {on}: {}", api.pause(on == "on"))),
        ["mouse", on] => log(&format!("mouse {on}: {}", api.capture_mouse(on == "on"))),
        ["moved"] => log(&format!("moved: {:?}", api.mouse_moved())),
        ["mark"] => api.marks(&[[100, 100, 140, 140], [200, 100, 600, 104]]),
        ["unmark"] => api.marks(&[]),
        ["move", name, x, y, z] => {
            let place = [x, y, z].map(|w| w.parse().unwrap_or(f32::NAN));
            log(&format!("move {name}: {}", api.move_object(name, place)));
        }
        ["remove", name] => log(&format!("remove {name}: {}", api.remove_object(name))),
        _ => log(&format!("unknown line: {line}")),
    }
}

fn start_lines() -> String {
    let Some(files) = FILES.get() else { return String::new() };
    // one for this copy alone, to try two copies that differ
    let own = files.folder().join(format!("LevelTestStart.{}.txt", std::process::id()));
    std::fs::read_to_string(own)
        .or_else(|_| std::fs::read_to_string(files.folder().join("LevelTestStart.txt")))
        .unwrap_or_default()
}

extern "system" fn want() -> u32 {
    start_lines().bytes().fold(0, |all: u32, b| all.wrapping_mul(31).wrapping_add(b.into()))
}

extern "system" fn ready(apply: u8) {
    log(&format!("level ready, apply {apply}"));
    let Some(&api) = API.get() else { return };
    if apply != 0 {
        for line in start_lines().lines().filter(|l| !l.trim().is_empty()) {
            run(api, line);
        }
    }
}

/// Runs once per frame on the game's thread, which is where the level is changed.
extern "system" fn frame() {
    if FRAME.fetch_add(1, Relaxed) % 20 != 0 {
        return;
    }
    let (Some(files), Some(&api)) = (FILES.get(), API.get()) else { return };
    let text = std::fs::read_to_string(files.folder().join("LevelTest.txt")).unwrap_or_default();
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if *done == text {
        return;
    }
    done.clone_from(&text);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        run(api, line);
    }
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log("--- LevelTest");
        match unsafe { load(files, 13) } {
            Ok(api) => {
                let _ = API.set(api);
                if !api.on_level(want, ready) {
                    log("FAILED: no level");
                }
                if !api.on_frame(frame) {
                    log("FAILED: no frames");
                }
            }
            Err(message) => log(&message),
        }
    });
}
