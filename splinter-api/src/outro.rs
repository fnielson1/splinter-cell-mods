//! Leaves out a mission's ending video when a solo map is played in co-op.
//!
//! With the video the host is left in the level, without the Mission Complete
//! screen. Why is not known: playing it once, and telling both players' HUDs to
//! show the screen again afterwards, did not help. Co-op maps have no such video.

use crate::{coop, coop_map, hooks, log};
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Where the video player asks for the ending video's file name.
const ASKED: &str = "6a 01 8d 44 24 10 50 8b cf e8 ?? ?? ?? ?? 8b 48 04 85 c9";
/// Where in that the call is.
const CALL: usize = 9;

static NAMED: AtomicUsize = AtomicUsize::new(0);

/// A string as the game keeps it: its letters, their number and the room.
type Text = [usize; 3];
type NameFn = unsafe extern "thiscall" fn(*mut c_void, *mut Text, u32) -> *mut Text;

unsafe extern "thiscall" fn on_name(player: *mut c_void, out: *mut Text, flag: u32) -> *mut Text {
    let game: NameFn = std::mem::transmute(NAMED.load(Relaxed));
    let name = game(player, out, flag);
    if coop::in_coop() && coop_map::active() {
        // an empty name, which cannot be opened; the game still frees it
        (*name)[1] = 0;
        log("co-op map: the ending video is left out");
    }
    name
}

fn hook() -> Result<(), String> {
    let at = signature::locate(ASKED)? as usize + CALL;
    unsafe {
        let name = (at + 5).wrapping_add(((at + 1) as *const usize).read_unaligned());
        let ok = hooks::create_at(name as *mut c_void, on_name as *const (), &NAMED) && hooks::enable();
        ok.then_some(()).ok_or_else(|| "the hook failed".into())
    }
}

pub fn install() {
    if let Err(message) = hook() {
        log(&format!("co-op map: an ending video can leave the host without the end screen: {message}"));
    }
}
