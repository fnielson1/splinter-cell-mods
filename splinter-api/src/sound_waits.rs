//! Keeps the mission scripts in step while they wait for a sound.
//!
//! A script that waits for a sound or a spoken line to end asks this PC's audio
//! whether it is still playing. What a PC hears depends on where its own player
//! is, so one copy goes on sooner than the other, and its guards get their orders
//! in another frame. In Seoul the two copies end the mission this way as the
//! soldiers leave the elevator. In co-op the wait lasts as long as the sound
//! does, counted in the frames both copies share. Outside co-op the game is left
//! as it is.

use crate::{coop, hooks, lock, log};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};

/// The start of the functions the game asks, each frame, whether a script may go
/// on: after a sound, and after a spoken line.
const SOUND: &str = "56 8b f1 8b 46 7c 8b 40 38 85 c0 74 39 8b 48 48 85 c9 74 32 8b 86 44 03 00 00";
const SPEECH: &str = "56 8b f1 8b 46 7c 8b 48 38 8b 49 48 85 c9 0f 84 ?? ?? ?? ?? 8b 86 44 03 00 00 8b 94 86 c8 02 00 00";

/// In the pattern: where its script has got to, the speakers, which of them is
/// talking and the sound waited for.
const STATE_FRAME: usize = 0x0C;
const SPEAKERS: usize = 0x2C8;
const SPEAKER: usize = 0x344;
const WAITED: usize = 0x4DC;
/// In the state frame: what the script waits for, or 0.
const LATENT: usize = 0x28;
/// In the sound: the virtual function that says how many seconds it lasts.
const DURATION: usize = 0x60 / 4;
/// For a sound that has no length of its own.
const UNKNOWN: f32 = 1.0;

/// A script's wait: the sound, what is left of it and the last frame asked about.
#[derive(Clone, Copy)]
struct Wait {
    pattern: usize,
    sound: usize,
    left: f32,
    frame: u32,
}

#[derive(Default)]
struct Waits(Vec<Wait>);

impl Waits {
    /// Counts `step` seconds off the wait of `pattern` for `sound`, which lasts
    /// `length`. Whether some of it is left.
    fn step(&mut self, pattern: usize, sound: usize, frame: u32, step: f32, length: impl FnOnce() -> f32) -> bool {
        // a wait not asked about in the last frame was left, or has ended
        self.0.retain(|w| frame.wrapping_sub(w.frame) <= 1);
        let at = match self.0.iter().position(|w| w.pattern == pattern && w.sound == sound) {
            Some(at) => at,
            None => {
                let length = length();
                let left = if length.is_finite() && length >= 0.0 { length } else { UNKNOWN };
                self.0.retain(|w| w.pattern != pattern);
                self.0.push(Wait { pattern, sound, left, frame });
                self.0.len() - 1
            }
        };
        let wait = &mut self.0[at];
        wait.left -= step;
        wait.frame = frame;
        let more = wait.left > 0.0;
        if !more {
            self.0.swap_remove(at);
        }
        more
    }
}

type PollFn = unsafe extern "thiscall" fn(*mut u8, *mut c_void, *const f32);
static ORIGINAL: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static WAITS: Mutex<Waits> = Mutex::new(Waits(Vec::new()));

pub fn install() {
    match unsafe { hook() } {
        Ok(()) => log("co-op: scripts wait as long as a sound lasts, not as long as this PC plays it"),
        Err(message) => log(&format!("co-op: cannot keep sound waits in step: {message}")),
    }
}

unsafe fn hook() -> Result<(), String> {
    coop::find_session()?;
    let found = [signature::locate(SOUND)?, signature::locate(SPEECH)?];
    let ours: [PollFn; 2] = [sound, speech];
    let created = (0..2).all(|i| hooks::create_at(found[i] as *mut c_void, ours[i] as *const (), &ORIGINAL[i]));
    (created && hooks::enable()).then_some(()).ok_or_else(|| "the hook failed".into())
}

unsafe fn poll(kind: usize, pattern: *mut u8, stack: *mut c_void, step: *const f32) {
    let original: PollFn = std::mem::transmute(ORIGINAL[kind].load(Relaxed));
    if !coop::in_coop() {
        return original(pattern, stack, step);
    }
    let pointer = |at: *const u8, offset: usize| at.add(offset).cast::<*mut u8>().read_unaligned();
    let latent = pointer(pattern, STATE_FRAME).add(LATENT).cast::<u32>();
    let waiting = latent.read_unaligned();
    let sound = pointer(pattern, WAITED);
    // the game's own work for the frame, such as the speaker's mouth
    original(pattern, stack, step);
    let speaker = pattern.add(SPEAKER).cast::<u32>().read_unaligned() as usize;
    // a line with nobody left to say it ends the wait on both copies
    if sound.is_null() || (kind == 1 && (speaker >= 8 || pointer(pattern, SPEAKERS + speaker * 4).is_null())) {
        return;
    }
    let length = || {
        let table = sound.cast::<*const usize>().read_unaligned();
        let duration: unsafe extern "thiscall" fn(*const u8) -> f32 = std::mem::transmute(table.add(DURATION).read());
        duration(sound)
    };
    let more = lock(&WAITS).step(pattern as usize, sound as usize, coop::frames().0, step.read_unaligned(), length);
    latent.write_unaligned(if more { waiting } else { 0 });
}

unsafe extern "thiscall" fn sound(pattern: *mut u8, stack: *mut c_void, step: *const f32) {
    poll(0, pattern, stack, step)
}

unsafe extern "thiscall" fn speech(pattern: *mut u8, stack: *mut c_void, step: *const f32) {
    poll(1, pattern, stack, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many frames a wait lasts, a quarter of a second each.
    fn frames(waits: &mut Waits, from: u32, length: f32) -> u32 {
        (from..).take_while(|&frame| waits.step(1, 2, frame, 0.25, || length)).count() as u32 + 1
    }

    #[test]
    fn a_wait_lasts_as_long_as_the_sound() {
        let mut waits = Waits::default();
        assert_eq!(frames(&mut waits, 100, 1.0), 4);
        // the same sound again is waited for in full
        assert_eq!(frames(&mut waits, 104, 1.0), 4);
        assert_eq!(frames(&mut waits, 200, -1.0), 4);
    }

    #[test]
    fn a_wait_that_was_left_starts_over() {
        let mut waits = Waits::default();
        assert!(waits.step(1, 2, 100, 0.25, || 1.0));
        assert_eq!(frames(&mut waits, 150, 1.0), 4);
    }

    #[test]
    fn two_scripts_wait_apart() {
        let mut waits = Waits::default();
        assert!(waits.step(1, 2, 100, 0.25, || 0.5));
        assert!(waits.step(3, 2, 100, 0.25, || 1.0));
        assert!(!waits.step(1, 2, 101, 0.25, || 0.5));
        assert!(waits.step(3, 2, 101, 0.25, || 1.0));
    }
}
