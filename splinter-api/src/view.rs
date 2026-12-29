//! Lets a mod take over the view in a mission: pause it, put the camera
//! somewhere, and have the mouse to itself. All of it is given back when another
//! map is opened, and none of it works in co-op, where one copy may not stop or
//! differ from the other.
//!
//! The game asks its script where the camera is every frame, through the event
//! `PlayerCalcView`. Its answer is changed after it has given it.

use crate::world::objects;
use crate::{coop, hooks, input, log, maps};
use splinter_api_sdk::{self as sdk, signature};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

/// Start of the engine's `ProcessEvent`, which runs a script event.
const PROCESS_EVENT: &str = "55 8b ec 83 ec 1c a1 ?? ?? ?? ?? 85";

type ProcessEvent = unsafe extern "thiscall" fn(*const u8, *const u8, *mut u8, *mut u8);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

struct State {
    /// Where a mod has the camera: place, and pitch, yaw and roll in degrees.
    set: Option<([f32; 3], [f32; 3])>,
    /// Where the game last had it.
    game: Option<([f32; 3], [f32; 3])>,
    /// Where the event's two answers are among its parameters.
    parameters: Option<(usize, usize)>,
}
static STATE: Mutex<State> = Mutex::new(State { set: None, game: None, parameters: None });

fn degrees(turns: [i32; 3]) -> [f32; 3] {
    turns.map(|t| t as u16 as i16 as f32 * (360.0 / 65536.0))
}

fn turns(degrees: [f32; 3]) -> [i32; 3] {
    degrees.map(|d| (d * (65536.0 / 360.0)).round() as i32)
}

unsafe extern "thiscall" fn process_event(object: *const u8, function: *const u8, parameters: *mut u8, result: *mut u8) {
    let original: ProcessEvent = std::mem::transmute(ORIGINAL.load(Relaxed));
    original(object, function, parameters, result);
    if function.is_null() || parameters.is_null() || !objects::is_named(function, b"PlayerCalcView") {
        return;
    }
    let mut state = crate::lock(&STATE);
    if state.parameters.is_none() {
        let offset = |name| objects::parameter(function, name);
        state.parameters = offset(b"CameraLocation").zip(offset(b"CameraRotation"));
    }
    let Some((place, turn)) = state.parameters else { return };
    let place = parameters.add(place).cast::<[f32; 3]>();
    let turn = parameters.add(turn).cast::<[i32; 3]>();
    match state.set {
        Some((at, facing)) => {
            place.write_unaligned(at);
            turn.write_unaligned(turns(facing));
        }
        None => state.game = Some((place.read_unaligned(), degrees(turn.read_unaligned()))),
    }
}

/// A map was opened: whatever a mod held belonged to the level before.
extern "system" fn map(_: *const u16, _: usize, _: u8) {
    let mut state = crate::lock(&STATE);
    state.set = None;
    state.game = None;
    input::capture_mouse(false);
}

fn install() -> bool {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    static WATCHING: Once = Once::new();
    WATCHING.call_once(|| {
        maps::on_map(map);
    });
    *HOOKED.get_or_init(|| unsafe {
        let found = signature::locate(PROCESS_EVENT);
        let hooked = found.is_ok_and(|at| hooks::create_at(at, process_event as *const (), &ORIGINAL) && hooks::enable());
        if !hooked {
            log("view: the camera cannot be moved in this version of the game");
        }
        hooked
    })
}

fn allowed() -> bool {
    !sdk::is_versus() && coop::coop_running() == 0
}

/// Gives where the camera is and how wide it sees. False until the game has
/// drawn a frame since this was first asked.
pub unsafe extern "system" fn camera(view: *mut sdk::View) -> bool {
    if view.is_null() || !allowed() || !install() {
        return false;
    }
    let found = {
        let state = crate::lock(&STATE);
        state.set.or(state.game)
    };
    let Some((position, rotation)) = found else { return false };
    let Some(fov) = objects::field_of_view() else { return false };
    *view = sdk::View { position, rotation, fov };
    true
}

/// Puts the camera where `view` says, or gives it back to the game when null.
pub unsafe extern "system" fn set_camera(view: *const sdk::View) -> bool {
    if view.is_null() {
        crate::lock(&STATE).set = None;
        return true;
    }
    let view = *view;
    if !allowed() || !install() || !view.position.iter().chain(&view.rotation).all(|c| c.is_finite()) {
        return false;
    }
    crate::lock(&STATE).set = Some((view.position, view.rotation));
    true
}

pub extern "system" fn pause(on: u8) -> bool {
    (on == 0 || allowed()) && unsafe { objects::pause(on != 0) }
}

pub extern "system" fn capture_mouse(on: u8) -> bool {
    if on != 0 {
        if !allowed() {
            return false;
        }
        install();
        input::install();
    }
    input::capture_mouse(on != 0);
    true
}

/// The movement since the last call, while the mouse is captured.
pub unsafe extern "system" fn mouse_moved(x: *mut i32, y: *mut i32) {
    let (dx, dy) = input::take_captured();
    if !x.is_null() {
        *x = dx;
    }
    if !y.is_null() {
        *y = dy;
    }
}

#[cfg(test)]
mod tests {
    use super::{degrees, turns};

    #[test]
    fn degrees_and_turns_agree() {
        assert_eq!(turns([90.0, -90.0, 0.0]), [16384, -16384, 0]);
        assert_eq!(degrees(turns([45.0, -135.0, 0.0])), [45.0, -135.0, 0.0]);
    }
}
