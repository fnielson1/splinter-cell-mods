//! What went into the co-op check in the last frames, written to a file when it
//! fails. Lines of the two players' files that differ show what differed first.

use crate::{coop, log, lock, world, FILES};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

/// The frames kept, about 15 seconds.
const KEPT: usize = 450;
/// A file longer than this is started again.
const LONGEST: u64 = 16 << 20;
const FILE: &str = "SplinterAPI-desync.log";

static ON: AtomicBool = AtomicBool::new(false);
/// How many shared random numbers had been drawn since they were last seeded,
/// when the check was about to draw its own.
static DRAWS: AtomicU32 = AtomicU32::new(0);

struct Trace {
    session: usize,
    frames: Ring,
    world: Option<world::World>,
    /// One of the players, to find the others from.
    player: Option<usize>,
}

/// The last frames, oldest first.
#[derive(Default)]
struct Ring {
    lines: VecDeque<(u32, String)>,
    written: bool,
}

impl Ring {
    /// Keeps the text of frame `number`. A frame sent again replaces itself, and
    /// an earlier one means the game started over.
    fn add(&mut self, number: u32, text: String) {
        match self.lines.back().map(|l| l.0) {
            Some(last) if number == last => drop(self.lines.pop_back()),
            Some(last) if number < last => *self = Ring::default(),
            _ => {}
        }
        if self.lines.len() == KEPT {
            self.lines.pop_front();
        }
        self.lines.push_back((number, text));
    }

    /// Everything kept, the first time it is asked for.
    fn take(&mut self) -> Option<String> {
        if self.written {
            return None;
        }
        self.written = true;
        Some(self.lines.iter().map(|l| l.1.as_str()).collect())
    }
}

static TRACE: Mutex<Option<Trace>> = Mutex::new(None);

pub fn start() {
    ON.store(true, Relaxed);
}

/// The game is about to draw the random number for its check.
pub unsafe fn drawing() {
    if !ON.load(Relaxed) {
        return;
    }
    if let Some(trace) = lock(&TRACE).as_ref() {
        if let Some(world) = &trace.world {
            DRAWS.store(world.draws(), Relaxed);
        }
    }
}

/// Frame `number` has been sent.
pub unsafe fn sent(session: *mut c_void, number: u32) {
    if !ON.load(Relaxed) {
        return;
    }
    let mut guard = lock(&TRACE);
    let trace = guard.get_or_insert_with(|| Trace { session: 0, frames: Ring::default(), world: world::World::find().ok(), player: None });
    if trace.session != session as usize {
        trace.session = session as usize;
        trace.frames = Ring::default();
        trace.player = None;
    }
    let Some(world) = trace.world.as_mut() else { return };
    // the game starts a mission over with new characters
    if trace.frames.lines.back().is_some_and(|l| number < l.0) {
        trace.player = None;
    }
    // looking through every object is too slow to do in each frame
    if trace.player.is_none() && (number < 16 || number % 64 == 0) {
        trace.player = world.a_player().map(|p| p as usize);
    }
    let mut text = String::new();
    let [a, b, c, d] = world.session_words(session.cast());
    let _ = writeln!(
        text,
        "frame {number} running {} turns {:08x} draws {} session {a:02x} {b:02x} {c:08x} {d:02x}",
        coop::frames().0,
        world.turns(),
        DRAWS.load(Relaxed),
    );
    if let Some(player) = trace.player {
        world.describe(player as *const u8, &mut text);
    }
    trace.frames.add(number, text);
}

/// The check of frame `number` failed.
pub fn failed(number: u32) {
    let text = lock(&TRACE).as_mut().and_then(|trace| trace.frames.take());
    let (Some(text), Some(files)) = (text, FILES.get()) else { return };
    let path = files.folder().join(FILE);
    let long = std::fs::metadata(&path).is_ok_and(|m| m.len() > LONGEST);
    let file = std::fs::OpenOptions::new().create(true).append(!long).write(true).truncate(long).open(&path);
    let head = format!("=== SplinterAPI {} check failed at frame {number}, process {}\n", env!("CARGO_PKG_VERSION"), std::process::id());
    match file.and_then(|mut file| file.write_all(head.as_bytes()).and_then(|()| file.write_all(text.as_bytes()))) {
        Ok(()) => log(&format!("co-op: the check failed at frame {number}; what led to it is in {FILE}")),
        Err(error) => log(&format!("co-op: the check failed at frame {number}; cannot write {FILE}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(frames: impl IntoIterator<Item = u32>) -> Ring {
        let mut ring = Ring::default();
        for number in frames {
            ring.add(number, format!("{number} "));
        }
        ring
    }

    #[test]
    fn a_frame_sent_again_is_kept_once() {
        assert_eq!(ring([1, 2, 2, 3]).take().unwrap(), "1 2 3 ");
    }

    #[test]
    fn a_mission_started_over_starts_over() {
        let mut ring = ring([5, 6]);
        assert!(ring.take().is_some());
        assert_eq!(ring.take(), None, "written once");
        ring.add(1, "1 ".into());
        assert_eq!(ring.take().unwrap(), "1 ");
    }

    #[test]
    fn only_the_last_frames_are_kept() {
        let mut ring = ring(0..KEPT as u32 + 10);
        assert_eq!(ring.lines.len(), KEPT);
        assert!(ring.take().unwrap().starts_with("10 "));
    }
}
