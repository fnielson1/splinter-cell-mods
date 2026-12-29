//! Mods' on/off settings that both copies of a co-op game follow.
//!
//! The copies run the same simulation, so whatever changes it has to change on
//! both at the same point. This sends the setting in one of the values that go
//! with every frame (see `frame`). Each copy then follows the host's, which is the
//! player with the lowest station number.
//!
//! The settings go by the order they were registered in, so both players need
//! the same mods. With one setting the value is what it always was. With more it
//! is marked differently, and a copy that knows only one then follows none, as
//! the other copy does.

use crate::{frame, level, log};
use splinter_api_sdk::{CheckboxGetFn, SharedFn};
use std::ffi::c_void;
use std::sync::Mutex;

/// The frame value used here.
const SLOT: u32 = 1;
/// Marks a value as ours, with one setting or none. The lowest bit is the first
/// setting.
const OURS: u32 = 0x5C5A_0000;
/// Marks a value with several settings. Those after the first are the bits from
/// 16 up.
const SEVERAL: u32 = 0xA500_0000;
/// How many settings fit.
const MOST: usize = 9;
/// Off until this frame of a mission. The game starts one over after a few
/// frames, and in those the other player is not always listed yet.
const FIRST: u32 = 16;

#[derive(Clone, Copy)]
struct Flag {
    want: CheckboxGetFn,
    apply: SharedFn,
}
static FLAGS: Mutex<Vec<Flag>> = Mutex::new(Vec::new());

/// The mods' functions are called without the lock held.
fn flags() -> Vec<Flag> {
    FLAGS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// False when the game cannot be hooked, or there is no room for another flag.
pub extern "system" fn add_shared_flag(want: CheckboxGetFn, apply: SharedFn) -> bool {
    if let Err(message) = frame::hook() {
        log(&format!("co-op: cannot share settings: {message}"));
        return false;
    }
    let mut flags = FLAGS.lock().unwrap_or_else(|e| e.into_inner());
    let room = flags.len() < MOST;
    if room {
        flags.push(Flag { want, apply });
    }
    room
}

/// The value to send with the next frame, if a mod shares a setting or changes
/// the level: ours, the level's fingerprint if any, and the settings.
pub fn value() -> Option<u32> {
    let level = level::fingerprint();
    let wants: Vec<bool> = flags().iter().map(|flag| (flag.want)() != 0).collect();
    (level != 0 || !wants.is_empty()).then(|| level | packed(&wants))
}

/// The settings and the mark, without the level's fingerprint.
fn packed(wants: &[bool]) -> u32 {
    let first = wants.first().is_some_and(|&want| want) as u32;
    if wants.len() < 2 {
        return OURS | first;
    }
    let rest = wants.iter().skip(1).enumerate().fold(0, |bits, (i, &want)| bits | (want as u32) << (16 + i));
    SEVERAL | rest | first
}

/// Tells the mods about the frame about to run.
pub unsafe fn compared(session: *mut c_void, number: u32) {
    let players = frame::values(session, SLOT);
    level::coop_frame(number, &players);
    let flags = flags();
    for (index, flag) in flags.iter().enumerate() {
        (flag.apply)(agreed(number, &players, index, flags.len() > 1) as u8, number);
    }
}

/// What the host wants of the setting `index` in this frame, or off unless every
/// player sent a value marked like ours: a copy that sends none, or knows another
/// number of settings, would not follow, so neither may the other.
/// `players` are stations and values, and may name a station more than once.
///
/// A copy from before level changes, or one with no mod that makes them, sends
/// no fingerprint, and follows only values without one. So either every player
/// sends none or every player sends one, which need not be the same.
fn agreed(frame: u32, players: &[(u32, u32)], index: usize, several: bool) -> bool {
    let (mask, mark) = if several { (0xFF00_0000, SEVERAL) } else { (0xFFFF_0000, OURS) };
    let all_ours = players.iter().all(|&(_, value)| value & mask == mark);
    let bit = if index == 0 { 1 } else { 1 << (15 + index) };
    let none = players.iter().all(|&(_, value)| value & 0xFFFE == 0);
    let all = players.iter().all(|&(_, value)| value & level::PRESENT != 0);
    let (Some(host), Some(last)) = (players.iter().min(), players.iter().max()) else { return false };
    frame >= FIRST && all_ours && (none || all) && host.0 != last.0 && host.1 & bit != 0
}

#[cfg(test)]
mod tests {
    use super::{agreed, packed, OURS, SEVERAL};

    const HOST: u32 = 0xC00001;
    const JOINER: u32 = 0xC00002;

    #[test]
    fn the_host_is_followed() {
        assert!(agreed(16, &[(HOST, OURS | 1), (JOINER, OURS)], 0, false));
        assert!(agreed(16, &[(JOINER, OURS), (JOINER, OURS), (HOST, OURS | 1)], 0, false), "in any order, repeated");
        assert!(!agreed(16, &[(HOST, OURS), (JOINER, OURS | 1)], 0, false));
    }

    #[test]
    fn off_unless_every_player_sends_one() {
        assert!(!agreed(16, &[(HOST, OURS | 1), (JOINER, 0)], 0, false));
        assert!(!agreed(16, &[(HOST, OURS | 1), (HOST, OURS | 1)], 0, false));
        assert!(!agreed(16, &[], 0, false));
    }

    #[test]
    fn a_fingerprint_on_every_side_or_on_none() {
        let with = |hash: u32| OURS | 0x8000 | hash << 1;
        assert!(agreed(16, &[(HOST, with(1) | 1), (JOINER, with(1))], 0, false));
        assert!(agreed(16, &[(HOST, with(1) | 1), (JOINER, with(2))], 0, false), "different files");
        assert!(!agreed(16, &[(HOST, with(1) | 1), (JOINER, OURS)], 0, false));
        assert!(!agreed(16, &[(HOST, OURS | 1), (JOINER, with(1))], 0, false));
    }

    #[test]
    fn off_while_a_mission_starts() {
        assert!(!agreed(15, &[(HOST, OURS | 1), (JOINER, OURS)], 0, false));
    }

    #[test]
    fn one_setting_is_sent_as_it_always_was() {
        assert_eq!(packed(&[]), OURS);
        assert_eq!(packed(&[true]), OURS | 1);
    }

    #[test]
    fn several_settings_are_each_followed() {
        let host = packed(&[false, true]);
        assert_eq!(host, SEVERAL | 1 << 16);
        let players = [(HOST, host), (JOINER, packed(&[true, false]))];
        assert!(!agreed(16, &players, 0, true));
        assert!(agreed(16, &players, 1, true));
    }

    #[test]
    fn off_beside_a_copy_with_another_number_of_settings() {
        let players = [(HOST, packed(&[true, true])), (JOINER, packed(&[true]))];
        assert!(!agreed(16, &players, 0, true), "here");
        assert!(!agreed(16, &players, 0, false), "and there");
        assert!(!agreed(16, &players, 1, true));
    }
}
