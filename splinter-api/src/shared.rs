//! A mod's on/off setting that both copies of a co-op game follow.
//!
//! The copies run the same simulation, so whatever changes it has to change on
//! both at the same point. This sends the setting in one of the values that go
//! with every frame (see `frame`). Each copy then follows the host's, which is the
//! player with the lowest station number.

use crate::{frame, level, log};
use splinter_api_sdk::{CheckboxGetFn, SharedFn};
use std::ffi::c_void;
use std::sync::OnceLock;

/// The frame value used here.
const SLOT: u32 = 1;
/// Marks a value as ours. The lowest bit is the setting.
const OURS: u32 = 0x5C5A_0000;
/// Off until this frame of a mission. The game starts one over after a few
/// frames, and in those the other player is not always listed yet.
const FIRST: u32 = 16;

struct Flag {
    want: CheckboxGetFn,
    apply: SharedFn,
}
static FLAG: OnceLock<Flag> = OnceLock::new();

/// False when the game cannot be hooked, or a flag is already registered.
pub extern "system" fn add_shared_flag(want: CheckboxGetFn, apply: SharedFn) -> bool {
    let hooked = match frame::hook() {
        Ok(()) => true,
        Err(message) => {
            log(&format!("co-op: cannot share settings: {message}"));
            false
        }
    };
    hooked && FLAG.set(Flag { want, apply }).is_ok()
}

/// The value to send with the next frame, if a mod shares a setting or changes
/// the level: ours, the level's fingerprint if any, and the setting.
pub fn value() -> Option<u32> {
    let level = level::fingerprint();
    let flag = FLAG.get().map(|flag| ((flag.want)() != 0) as u32);
    (level != 0 || flag.is_some()).then(|| OURS | level | flag.unwrap_or(0))
}

/// Tells the mods about the frame about to run.
pub unsafe fn compared(session: *mut c_void, number: u32) {
    let players = frame::values(session, SLOT);
    level::coop_frame(number, &players);
    if let Some(flag) = FLAG.get() {
        (flag.apply)(agreed(number, &players) as u8, number);
    }
}

/// What the host wants in this frame, or off unless every player sent a value of
/// ours: a copy that sends none would not follow, so neither may the other.
/// `players` are stations and values, and may name a station more than once.
///
/// A copy from before level changes, or one with no mod that makes them, sends
/// no fingerprint, and follows only values without one. So either every player
/// sends none or every player sends one, which need not be the same.
fn agreed(frame: u32, players: &[(u32, u32)]) -> bool {
    let all_ours = players.iter().all(|&(_, value)| value & 0xFFFF_0000 == OURS);
    let none = players.iter().all(|&(_, value)| value & 0xFFFE == 0);
    let all = players.iter().all(|&(_, value)| value & level::PRESENT != 0);
    let (Some(host), Some(last)) = (players.iter().min(), players.iter().max()) else { return false };
    frame >= FIRST && all_ours && (none || all) && host.0 != last.0 && host.1 & 1 != 0
}

#[cfg(test)]
mod tests {
    use super::{agreed, OURS};

    const HOST: u32 = 0xC00001;
    const JOINER: u32 = 0xC00002;

    #[test]
    fn the_host_is_followed() {
        assert!(agreed(16, &[(HOST, OURS | 1), (JOINER, OURS)]));
        assert!(agreed(16, &[(JOINER, OURS), (JOINER, OURS), (HOST, OURS | 1)]), "in any order, repeated");
        assert!(!agreed(16, &[(HOST, OURS), (JOINER, OURS | 1)]));
    }

    #[test]
    fn off_unless_every_player_sends_one() {
        assert!(!agreed(16, &[(HOST, OURS | 1), (JOINER, 0)]));
        assert!(!agreed(16, &[(HOST, OURS | 1), (HOST, OURS | 1)]));
        assert!(!agreed(16, &[]));
    }

    #[test]
    fn a_fingerprint_on_every_side_or_on_none() {
        let with = |hash: u32| OURS | 0x8000 | hash << 1;
        assert!(agreed(16, &[(HOST, with(1) | 1), (JOINER, with(1))]));
        assert!(agreed(16, &[(HOST, with(1) | 1), (JOINER, with(2))]), "different files");
        assert!(!agreed(16, &[(HOST, with(1) | 1), (JOINER, OURS)]));
        assert!(!agreed(16, &[(HOST, OURS | 1), (JOINER, with(1))]));
    }

    #[test]
    fn off_while_a_mission_starts() {
        assert!(!agreed(15, &[(HOST, OURS | 1), (JOINER, OURS)]));
    }
}
