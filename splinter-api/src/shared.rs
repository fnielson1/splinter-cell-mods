//! A mod's on/off setting that both copies of a co-op game follow.
//!
//! The copies run the same simulation, so whatever changes it has to change on
//! both at the same point. The game sends a few values with every frame and waits
//! for them before it runs that frame. One is its check that the copies still
//! agree; some are named for checksums of the game's own and are never used. This
//! sends the setting in one of those. Each copy then follows the host's, which is
//! the player with the lowest station number.

use crate::{coop, hooks, log};
use splinter_api_sdk::{signature, CheckboxGetFn, SharedFn};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Compares one of the frame's values between the players, true when they match.
const COMPARE: &str = "83 ec 28 53 56 8b f1 57 8d 4c 24 10 e8 ?? ?? ?? ?? 8b 44 24 10 85 c0 75 18";
/// Reads one of a player's values for the current frame.
const READ: &str = "8b 44 24 08 83 f8 05 77 ?? ff 24 85 ?? ?? ?? ?? 8b 89 58 01 00 00";
/// Gets the values for a frame ready to send.
const SEND: &str = "83 ec 08 8b 44 24 0c 8b 00 56 57 8b f9 50 8d 4c 24 0c 8d b7 0c 0b 00 00 51";
/// Sets one of the local player's values for the frame being sent.
const WRITE: &str = "8b 44 24 04 83 f8 05 56 8b f1 0f 87 ?? ?? ?? ?? ff 24 85 ?? ?? ?? ?? e8";

/// The game's check that the copies agree.
const CHECK: u32 = 5;
/// The one used here.
const SLOT: u32 = 1;
/// The local player's part of the object `COMPARE` and `SEND` are called on.
const PLAYER: usize = 0x48;
/// In the object a player's values belong to, the station that owns it.
const OWNER: usize = 0x0C;
/// Marks a value as ours. The lowest bit is the setting.
const OURS: u32 = 0x5C5A_0000;
/// Off until this frame of a mission. The game starts one over after a few
/// frames, and in those the other player is not always listed yet.
const FIRST: u32 = 16;

type CompareFn = unsafe extern "thiscall" fn(*mut c_void, u32) -> u8;
type ReadFn = unsafe extern "thiscall" fn(*const c_void, *mut u32, u32) -> *mut u32;
type SendFn = unsafe extern "thiscall" fn(*mut c_void, *mut c_void);
type WriteFn = unsafe extern "thiscall" fn(*mut c_void, u32, *const u32);

static COMPARED: AtomicUsize = AtomicUsize::new(0);
static READ_VALUE: AtomicUsize = AtomicUsize::new(0);
static SENT: AtomicUsize = AtomicUsize::new(0);
static WRITE_VALUE: AtomicUsize = AtomicUsize::new(0);

struct Flag {
    want: CheckboxGetFn,
    apply: SharedFn,
}
static FLAG: OnceLock<Flag> = OnceLock::new();
/// The players' stations and values, while they are being collected.
static COLLECTED: Mutex<Option<Vec<(u32, u32)>>> = Mutex::new(None);
/// The last value sent, with the session and frame it was sent for.
static LAST_SENT: Mutex<(usize, u32, u32)> = Mutex::new((0, 0, 0));

/// False when the game cannot be hooked, or a flag is already registered.
pub extern "system" fn add_shared_flag(want: CheckboxGetFn, apply: SharedFn) -> bool {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    let hooked = *HOOKED.get_or_init(|| match unsafe { hook() } {
        Ok(()) => true,
        Err(message) => {
            log(&format!("co-op: cannot share settings: {message}"));
            false
        }
    });
    hooked && FLAG.set(Flag { want, apply }).is_ok()
}

unsafe fn hook() -> Result<(), String> {
    coop::find_session()?;
    let compare = signature::locate(COMPARE)?;
    let read = signature::locate(READ)?;
    let send = signature::locate(SEND)?;
    WRITE_VALUE.store(signature::locate(WRITE)? as usize, Relaxed);
    let ok = hooks::create_at(read, on_read as *const (), &READ_VALUE)
        && hooks::create_at(send, on_send as *const (), &SENT)
        && hooks::create_at(compare, on_compare as *const (), &COMPARED)
        && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// What the host wants in this frame, or off unless every player sent a value of
/// ours: a copy that sends none would not follow, so neither may the other.
/// `players` are stations and values, and may name a station more than once.
fn agreed(frame: u32, players: &[(u32, u32)]) -> bool {
    let all_ours = players.iter().all(|&(_, value)| value & !1 == OURS);
    let (Some(host), Some(last)) = (players.iter().min(), players.iter().max()) else { return false };
    frame >= FIRST && all_ours && host.0 != last.0 && host.1 & 1 != 0
}

unsafe extern "thiscall" fn on_read(player: *const c_void, out: *mut u32, slot: u32) -> *mut u32 {
    let game: ReadFn = std::mem::transmute(READ_VALUE.load(Relaxed));
    let result = game(player, out, slot);
    if slot == SLOT {
        if let Some(players) = COLLECTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let owned = *(player as *const *const u8);
            let station = *(owned.add(OWNER) as *const u32);
            players.push((station, *out));
        }
    }
    result
}

unsafe extern "thiscall" fn on_send(session: *mut c_void, argument: *mut c_void) {
    let game: SendFn = std::mem::transmute(SENT.load(Relaxed));
    game(session, argument);
    let Some(flag) = FLAG.get() else { return };
    if coop::in_coop() {
        // a frame sent again keeps its value: the other copy may have it already
        let frame = coop::frames().1;
        let mut last = LAST_SENT.lock().unwrap_or_else(|e| e.into_inner());
        if (last.0, last.1) != (session as usize, frame) {
            *last = (session as usize, frame, OURS | ((flag.want)() != 0) as u32);
        }
        let value = last.2;
        let write: WriteFn = std::mem::transmute(WRITE_VALUE.load(Relaxed));
        write(session.cast::<u8>().add(PLAYER).cast(), SLOT, &value);
    }
}

/// The game compares its check once for each frame it is about to run.
unsafe extern "thiscall" fn on_compare(session: *mut c_void, slot: u32) -> u8 {
    let game: CompareFn = std::mem::transmute(COMPARED.load(Relaxed));
    let same = game(session, slot);
    let Some(flag) = FLAG.get() else { return same };
    if slot == CHECK && same != 0 && coop::in_coop() {
        // comparing ours reads every player's value, which `on_read` collects
        *COLLECTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
        game(session, SLOT);
        let players = COLLECTED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let frame = coop::frames().0;
        (flag.apply)(agreed(frame, &players) as u8, frame);
    }
    same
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
    fn off_while_a_mission_starts() {
        assert!(!agreed(15, &[(HOST, OURS | 1), (JOINER, OURS)]));
    }
}
