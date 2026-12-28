//! Lets co-op players whistle.
//!
//! The game binds the key in co-op too, but the script it runs gives up on a
//! multiplayer map: `Whistle` returns if the game is paused, input is stopped or
//! `Level.bMultiplayerMap`. The last test is changed to false in the loaded
//! script. Scripts are loaded with a mission, so this is done as each co-op
//! mission runs its first frames.
//!
//! A whistle is a noise the guards hear, so both copies must have this.

use crate::{frame, log, world::World};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

/// The length of the script of `Whistle`.
const LENGTH: usize = 0x69;
/// Where `Level.bMultiplayerMap` is in it, the last part of the condition.
const AT: usize = 0x23;
/// False, written as long as what it replaces so that the script's jumps still
/// land: false and (nine bytes that are skipped).
const FALSE: [u8; 15] = [0x82, 0x28, 0x18, 10, 0, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x16];

static ON: AtomicBool = AtomicBool::new(false);
/// The last frame seen, to tell when a mission starts.
static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
static WORLD: Mutex<Option<World>> = Mutex::new(None);

pub fn install() {
    match frame::hook() {
        Ok(()) => ON.store(true, Relaxed),
        Err(message) => log(&format!("co-op: cannot allow whistling: {message}")),
    }
}

/// Called as a co-op game is about to run `number`th frame of a mission.
pub unsafe fn running(number: u32) {
    if !ON.load(Relaxed) || number >= LAST.swap(number, Relaxed) {
        return;
    }
    let mut world = crate::lock(&WORLD);
    if world.is_none() {
        match World::find() {
            Ok(found) => *world = Some(found),
            Err(message) => {
                ON.store(false, Relaxed);
                return log(&format!("co-op: cannot allow whistling: {message}"));
            }
        }
    }
    let script = world.as_ref().and_then(|w| w.script("EPlayerController", "Whistle", LENGTH));
    match script.map(|s| patch(std::slice::from_raw_parts_mut(s, LENGTH))) {
        Some(Patch::Made) => log("co-op: players can whistle"),
        Some(Patch::Already) => {}
        Some(Patch::Unknown) => log("co-op: cannot allow whistling: the game's script is not the known one"),
        None => log("co-op: cannot allow whistling: the game's script was not found"),
    }
}

#[derive(Debug, PartialEq)]
enum Patch {
    Made,
    Already,
    Unknown,
}

fn patch(script: &mut [u8]) -> Patch {
    // jump unless the condition, then: skip 16, the test (context, object, its
    // variable), end of the condition, return
    let around = script.len() == LENGTH
        && script[..3] == [0x07, 0x35, 0x00]
        && script[AT - 3..AT] == [0x18, 0x10, 0x00]
        && script[AT + 15..AT + 18] == [0x16, 0x04, 0x0B];
    if !around {
        return Patch::Unknown;
    }
    let test = &mut script[AT..AT + FALSE.len()];
    if test == FALSE {
        Patch::Already
    } else if test[..2] == [0x19, 0x01] && test[6..11] == [0x06, 0x00, 0x04, 0x2D, 0x01] {
        test.copy_from_slice(&FALSE);
        Patch::Made
    } else {
        Patch::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::{patch, Patch, AT, LENGTH};

    /// The parts of the game's script that are looked at.
    fn script() -> [u8; LENGTH] {
        let mut script = [0; LENGTH];
        script[..3].copy_from_slice(&[0x07, 0x35, 0x00]);
        script[AT - 3..AT + 18].copy_from_slice(&[
            0x18, 0x10, 0x00, 0x19, 0x01, 1, 2, 3, 4, 0x06, 0x00, 0x04, 0x2D, 0x01, 5, 6, 7, 8, 0x16, 0x04, 0x0B,
        ]);
        script
    }

    #[test]
    fn the_multiplayer_test_is_removed_once() {
        let mut changed = script();
        assert_eq!(patch(&mut changed), Patch::Made);
        assert_eq!(patch(&mut changed), Patch::Already);
        assert_eq!(changed[..AT], script()[..AT]);
        assert_eq!(changed[AT + 15..], script()[AT + 15..]);
    }

    #[test]
    fn another_script_is_left_alone() {
        let mut other = script();
        other[AT] = 0x01;
        assert_eq!(patch(&mut other), Patch::Unknown);
        assert_eq!(other[AT + 1..], script()[AT + 1..]);
        assert_eq!(patch(&mut [0; 3]), Patch::Unknown);
    }
}
