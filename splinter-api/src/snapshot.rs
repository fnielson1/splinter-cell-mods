//! About once a second in co-op, where every character is, written to a file on
//! each PC. The two players' files, put side by side by frame number, show when
//! the copies began to differ, also when the game's check never notices.
//! `tools/compare-state.ps1` compares them.

use crate::{log, lock, world, FILES};
use std::ffi::c_void;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// Frames between snapshots. Both copies write the same frame numbers.
const EVERY: u32 = 32;
/// A file longer than this, two hours of play or so, is put aside for a new one.
const LONGEST: u64 = 16 << 20;
const FILE: &str = "SplinterAPI-state.log";

static ON: AtomicBool = AtomicBool::new(false);

struct State {
    session: usize,
    /// The last frame written.
    written: Option<u32>,
    world: Option<world::World>,
    /// One of the players, to find the others from, and where among the game's
    /// objects.
    player: Option<(usize, usize)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn start() {
    ON.store(true, Relaxed);
}

#[derive(Debug, PartialEq)]
enum Due {
    No,
    Yes,
    /// The first of a session, or of a mission started over.
    First,
}

/// Whether frame `number` is to be written, after `written`.
fn due(written: Option<u32>, number: u32) -> Due {
    match written {
        _ if number % EVERY != 0 => Due::No,
        None => Due::First,
        Some(last) if number == last => Due::No,
        Some(last) if number < last => Due::First,
        Some(_) => Due::Yes,
    }
}

/// Frame `number` has been sent.
pub unsafe fn sent(session: *mut c_void, number: u32) {
    if !ON.load(Relaxed) || number % EVERY != 0 {
        return;
    }
    let mut guard = lock(&STATE);
    let state = guard.get_or_insert_with(|| State { session: 0, written: None, world: world::World::find().ok(), player: None });
    if state.session != session as usize {
        state.session = session as usize;
        state.written = None;
    }
    let due = due(state.written, number);
    if due == Due::No {
        return;
    }
    let Some(world) = state.world.as_mut() else { return };
    // looking through every object is slow enough to be felt, so it is done only
    // while the player found earlier is not there
    if due == Due::First || !state.player.is_some_and(|(at, player)| world.still_there(at, player)) {
        state.player = world.a_player_at();
    }
    let Some((_, player)) = state.player else { return };
    let mut time = std::mem::zeroed();
    GetLocalTime(&mut time);
    let mut text = String::new();
    if due == Due::First {
        let _ = writeln!(
            text,
            "=== SplinterAPI {} process {} on {:04}-{:02}-{:02}",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            time.wYear,
            time.wMonth,
            time.wDay
        );
    }
    let _ = writeln!(
        text,
        "frame {number} process {} at {:02}:{:02}:{:02}.{:03}",
        std::process::id(),
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    );
    world.describe(player as *const u8, &mut text);
    state.written = Some(number);
    write(&text);
}

fn write(text: &str) {
    static FAILED: AtomicBool = AtomicBool::new(false);
    let Some(files) = FILES.get() else { return };
    let path = files.folder().join(FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LONGEST) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    // one write, so that two copies on one PC do not mix their lines
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    if let Err(error) = file.and_then(|mut file| file.write_all(text.as_bytes())) {
        if !FAILED.swap(true, Relaxed) {
            log(&format!("co-op: cannot write {FILE}: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_in_so_many_is_written_once() {
        assert_eq!(due(None, 31), Due::No);
        assert_eq!(due(None, 64), Due::First);
        assert_eq!(due(Some(64), 64), Due::No, "sent again");
        assert_eq!(due(Some(64), 96), Due::Yes);
        assert_eq!(due(Some(640), 32), Due::First, "a mission started over");
    }
}
