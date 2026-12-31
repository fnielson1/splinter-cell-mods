//! Keeps the two copies of a co-op game in step.
//!
//! To save work the game stops updating some guards that this PC has not drawn
//! for a second. Each co-op player looks from their own place, so each copy would
//! update different guards. Both copies run the same simulation from the same
//! random numbers and compare the results, so one such guard is enough to make
//! them drift apart and end the session: on Panama it happens as the mission
//! starts. In co-op no guard is skipped.
//!
//! The game also unloads the model of a guard it skips, and some are skipped
//! until a script has need of them. One who is moved next to such a guard finds
//! nothing there, or cannot grab them. So a guard near a player is not skipped
//! outside co-op either, and the game loads the model.

use crate::{hooks, log};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Part of the game's test of whether a character may be skipped, `INSIDE` bytes
/// after its start. The two addresses of constants are `??`.
const SKIP_TEST: &str = "f6 86 24 04 00 00 04 75 39 d9 05 ?? ?? ?? ?? d9 46 50 da e9 df e0 f6 c4 44 7b 27 \
    8b 46 78 d9 80 30 04 00 00 d8 25 ?? ?? ?? ?? d8 5e 50 df e0 f6 c4 41 74 0e";
const INSIDE: usize = 0xCA;

/// The start of that test, up to the first address that follows.
const SKIP_TEST_START: [u8; 2] = [0xF6, 0x05];

/// Start of the game's random number function, which asks two globals whether to
/// use the numbers both co-op copies share. Their addresses are `??`.
const SHARED_RANDOM: &str = "51 a1 ?? ?? ?? ?? 85 c0 74 1c 8b 0d ?? ?? ?? ?? 85 c9 74 12 68 00 fe ff 46";

type SkipFn = unsafe extern "thiscall" fn(*mut c_void) -> u32;
static SKIP: AtomicUsize = AtomicUsize::new(0);
/// Where those two globals are.
static SESSION: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

pub fn install() {
    match unsafe { hook() } {
        Ok(()) => log("co-op: guards are updated whether or not they are on screen"),
        Err(message) => log(&format!("co-op: cannot keep guards in step: {message}")),
    }
}

/// Finds what `in_coop` reads. It must succeed before `in_coop` is called.
pub unsafe fn find_session() -> Result<(), String> {
    if SESSION[1].load(Relaxed) == 0 {
        let random = signature::locate(SHARED_RANDOM)? as *const u8;
        for (slot, offset) in SESSION.iter().zip([2, 12]) {
            slot.store((random.add(offset) as *const usize).read_unaligned(), Relaxed);
        }
    }
    Ok(())
}

unsafe fn hook() -> Result<(), String> {
    find_session()?;
    let inside = signature::locate(SKIP_TEST)? as *const u8;
    let start = inside.sub(INSIDE);
    if std::slice::from_raw_parts(start, 2) != SKIP_TEST_START {
        return Err("unsupported game version".into());
    }
    let ok = hooks::create_at(start as *mut c_void, may_skip as *const (), &SKIP) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// Whether the game is running a co-op simulation: the same test it makes itself
/// before using the shared random numbers.
pub fn in_coop() -> bool {
    SESSION.iter().all(|global| {
        let global = global.load(Relaxed) as *const usize;
        !global.is_null() && unsafe { *global } != 0
    })
}

/// The co-op session, or null outside co-op.
pub fn session() -> *mut c_void {
    if !in_coop() {
        return std::ptr::null_mut();
    }
    unsafe { *(SESSION[1].load(Relaxed) as *const *mut c_void) }
}

/// The numbers of the frame the co-op game is about to run and of the one it is
/// about to send, both counted from the start of a mission. Zeros outside co-op.
pub fn frames() -> (u32, u32) {
    if !in_coop() {
        return (0, 0);
    }
    unsafe {
        let session = *(SESSION[1].load(Relaxed) as *const *const u32);
        (*session.add(0x5C / 4), *session.add(0x60 / 4))
    }
}

pub extern "system" fn coop_running() -> u8 {
    in_coop() as u8
}

unsafe extern "thiscall" fn may_skip(character: *mut c_void) -> u32 {
    if in_coop() {
        return 0;
    }
    let game: SkipFn = std::mem::transmute(SKIP.load(Relaxed));
    let skip = game(character);
    // the answer is in the low byte
    if skip & 0xFF != 0 && crate::grab::player_near(character.cast()) {
        return 0;
    }
    skip
}
