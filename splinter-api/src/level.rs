//! Tells mods when the level of a mission is ready to be changed.
//!
//! Alone that is shortly after the mission starts, and again after a saved game is
//! loaded. In co-op both copies have to
//! make the same changes on the same frame, so it is one fixed frame, and only
//! when every player's mod has the same changes to make. To tell, each mod gives
//! a fingerprint of them, which travels with the shared setting (see `shared`).

use crate::world::objects;
use crate::{coop, draw, frame, lock, log, maps};
use splinter_api_sdk::{LevelFn, LevelWantFn};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};

#[derive(Clone, Copy)]
struct Mod {
    want: LevelWantFn,
    ready: LevelFn,
}
static MODS: Mutex<Vec<Mod>> = Mutex::new(Vec::new());

/// The co-op frame on which the level is changed: after the frames in which a
/// mission starts over.
const WHEN: u32 = 16;
/// How many frames of the game a lone player has been in a mission before the
/// level is changed, so that it has finished loading.
const SETTLE: u32 = 30;

/// The map last opened is a mission's; the menus have a player too.
static MISSION: AtomicBool = AtomicBool::new(false);
/// A map has been opened since the mods were last told.
static OPENED: AtomicBool = AtomicBool::new(false);
/// The player the mods were last told of, and the one there now.
static TOLD: AtomicUsize = AtomicUsize::new(0);
static SEEN: AtomicUsize = AtomicUsize::new(0);
static SINCE: AtomicU32 = AtomicU32::new(0);
/// The co-op frame last compared, to tell when a mission starts again.
static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
static DONE: AtomicBool = AtomicBool::new(false);
/// The level's clock at the last frame, as bits.
static CLOCK: AtomicU32 = AtomicU32::new(0);
/// More than the clock of a level moves in one frame.
const JUMP: f32 = 1.0;

/// Marks a fingerprint as sent, to tell it from no mod at all.
pub const PRESENT: u32 = 0x8000;

pub extern "system" fn on_level(want: LevelWantFn, ready: LevelFn) -> bool {
    static STARTED: Once = Once::new();
    lock(&MODS).push(Mod { want, ready });
    STARTED.call_once(|| {
        draw::on_frame(alone);
        maps::on_map(map);
        if let Err(message) = frame::hook() {
            log(&format!("level: co-op will not be changed: {message}"));
        }
    });
    true
}

/// A mod's fingerprint in the 14 bits there are for it.
fn folded(values: impl Iterator<Item = u32>) -> u32 {
    let all = values.fold(0x811C_9DC5_u32, |all, value| (all ^ value).wrapping_mul(0x0100_0193));
    (all ^ all >> 14 ^ all >> 28) & 0x3FFF
}

/// What to send with a co-op frame, in the bits above the shared setting. 0 when
/// no mod has anything to change, so that only a player who has is told apart.
pub fn fingerprint() -> u32 {
    let mods = lock(&MODS).clone();
    sent(&mods.iter().map(|m| (m.want)()).collect::<Vec<_>>())
}

/// What is sent for what the mods want.
fn sent(wanted: &[u32]) -> u32 {
    if wanted.iter().all(|&w| w == 0) {
        return 0;
    }
    PRESENT | folded(wanted.iter().copied()) << 1
}

fn tell(apply: bool) {
    let mods = lock(&MODS).clone();
    objects::APPLYING.store(apply, Relaxed);
    for found in mods {
        (found.ready)(apply as u8);
    }
    objects::APPLYING.store(false, Relaxed);
}

extern "system" fn map(_: *const u16, _: usize, mission: u8) {
    MISSION.store(mission != 0, Relaxed);
    OPENED.store(true, Relaxed);
}

/// Every frame, on the game's thread.
extern "system" fn alone() {
    if coop::coop_running() != 0 || !MISSION.load(Relaxed) {
        return;
    }
    let Some(player) = (unsafe { objects::player() }) else {
        TOLD.store(0, Relaxed);
        return;
    };
    // a saved game is loaded into the level as it is, and only its clock tells
    let loaded = unsafe { objects::level_time() }.is_some_and(|now| {
        let then = f32::from_bits(CLOCK.swap(now.to_bits(), Relaxed));
        jumped(then, now)
    });
    if SEEN.swap(player, Relaxed) != player || OPENED.swap(false, Relaxed) || loaded {
        TOLD.store(0, Relaxed);
        SINCE.store(0, Relaxed);
    }
    if TOLD.load(Relaxed) != player && SINCE.fetch_add(1, Relaxed) >= SETTLE {
        TOLD.store(player, Relaxed);
        tell(true);
    }
}

/// Whether a level's clock cannot have got from `then` to `now` by running.
fn jumped(then: f32, now: f32) -> bool {
    now < then || now - then > JUMP
}

/// Whether every player sent `mine`. None while fewer than two are listed.
/// `players` are stations and fingerprints, and may name a station more than once.
fn matching(mine: u32, players: &[(u32, u32)]) -> Option<bool> {
    let (first, last) = (players.iter().min()?, players.iter().max()?);
    (first.0 != last.0).then(|| players.iter().all(|&(_, theirs)| theirs == mine))
}

/// Every co-op frame, with what each player sent with it.
pub fn coop_frame(number: u32, players: &[(u32, u32)]) {
    if lock(&MODS).is_empty() {
        return;
    }
    if number < LAST.swap(number, Relaxed) {
        DONE.store(false, Relaxed);
    }
    if number < WHEN || DONE.load(Relaxed) {
        return;
    }
    let sent: Vec<(u32, u32)> = players.iter().map(|&(station, value)| (station, value & 0xFFFE)).collect();
    // what was sent with this frame, not what would be sent now
    let Some(&(_, first)) = sent.first() else { return };
    let Some(same) = matching(first, &sent) else { return };
    DONE.store(true, Relaxed);
    tell(same);
}

#[cfg(test)]
mod tests {
    use super::{folded, jumped, matching, sent as fingerprint_of, PRESENT};

    #[test]
    fn nothing_is_sent_for_nothing_to_change() {
        assert_eq!(fingerprint_of(&[]), 0);
        assert_eq!(fingerprint_of(&[0, 0]), 0);
        assert_ne!(fingerprint_of(&[0, 7]), 0);
    }

    #[test]
    fn a_clock_that_goes_back_or_leaps_was_loaded() {
        assert!(!jumped(10.0, 10.0), "paused");
        assert!(!jumped(10.0, 10.4), "a slow frame");
        assert!(jumped(10.0, 9.9));
        assert!(jumped(10.0, 60.0));
    }

    const HOST: u32 = 0xC00001;
    const JOINER: u32 = 0xC00002;

    #[test]
    fn both_players_must_send_the_same() {
        let a = PRESENT | 4;
        assert_eq!(matching(a, &[(HOST, a), (JOINER, a), (HOST, a)]), Some(true));
        assert_eq!(matching(a, &[(HOST, a), (JOINER, PRESENT | 6)]), Some(false), "different");
        assert_eq!(matching(a, &[(HOST, a), (JOINER, 0)]), Some(false), "one without the mod");
    }

    #[test]
    fn waits_for_the_other_player() {
        assert_eq!(matching(PRESENT, &[(HOST, PRESENT), (HOST, PRESENT)]), None);
        assert_eq!(matching(PRESENT, &[]), None);
    }

    #[test]
    fn a_fingerprint_fits_its_bits_and_follows_the_value() {
        assert!(folded([1].into_iter()) < 0x4000);
        assert_ne!(folded([1].into_iter()), folded([2].into_iter()));
    }
}
