//! Keeps co-op from freezing when one player falls far behind.
//!
//! The game notes which frames each of its last 20 packets carried. To send
//! again what the other player has not received, it walks back from the newest
//! packet to one that starts no later than the last frame they have. The walk
//! has no end: once even the oldest of the 20 starts later, it goes round the
//! notes for ever, that PC freezes and the other is told it was disconnected.
//! Here it stops at the oldest.
//!
//! The oldest usually starts at the very frame the other player needs next, so
//! nothing is missing from what is then sent.

use crate::log;
use splinter_api_sdk::signature;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};

/// The test before the walk, the walk, and what follows it.
const SEARCH: &str = "3b 4c df 10 8b 74 24 44 73 16 4e 33 d2 8b c6 bb 14 00 00 00 f7 f3 3b 4c d7 10 72 ee 8b 5c 24 10";
/// Where the walk is in that, and how long it is.
const AT: usize = 10;
const LEN: usize = 18;
/// How many packets the game keeps notes on.
const KEPT: u32 = 20;

/// The last frame it was logged for: the game asks again until it is answered.
static LOGGED: AtomicU32 = AtomicU32::new(0);

pub fn install() {
    match unsafe { patch() } {
        Ok(()) => log("co-op does not freeze when a player falls far behind"),
        Err(message) => log(&format!("cannot keep co-op from freezing when a player falls behind: {message}")),
    }
}

unsafe fn patch() -> Result<(), String> {
    let at = (signature::locate(SEARCH)? as *mut u8).add(AT);
    let mut code = [0x90u8; LEN];
    code[0] = 0xE8; // call
    code[1..5].copy_from_slice(&(walk as *const () as usize).wrapping_sub(at as usize + 5).to_le_bytes());
    let mut old = 0;
    if VirtualProtect(at.cast(), LEN, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return Err("the game's code cannot be changed".into());
    }
    std::ptr::copy_nonoverlapping(code.as_ptr(), at, LEN);
    VirtualProtect(at.cast(), LEN, old, &mut old);
    Ok(())
}

/// Stands where the walk was: `edi` is the notes, `ecx` the frame the other
/// player has and `esi` the newest packet's number, which becomes the number of
/// the packet to send from. What else it changes the game sets again.
#[unsafe(naked)]
unsafe extern "C" fn walk() {
    core::arch::naked_asm!(
        "push esi",
        "push ecx",
        "push edi",
        "call {from}",
        "mov esi, eax",
        "ret",
        from = sym from,
    )
}

/// A packet's first frame. Its note is two words, after four of other things.
unsafe fn first(notes: *const u32, packet: u32) -> u32 {
    *notes.add(4 + 2 * (packet % KEPT) as usize)
}

/// The newest packet up to `newest` that starts no later than frame `has`, or
/// the oldest there is a note on.
unsafe extern "stdcall" fn from(notes: *const u32, has: u32, newest: u32) -> u32 {
    for back in 0..KEPT {
        let packet = newest.wrapping_sub(back);
        if first(notes, packet) <= has {
            return packet;
        }
    }
    let oldest = newest.wrapping_sub(KEPT - 1);
    if LOGGED.swap(has, Relaxed) != has {
        let start = first(notes, oldest);
        let missing = start.saturating_sub(has.saturating_add(1));
        log(&format!(
            "co-op: the other player has frame {has}, the oldest of the last {KEPT} packets starts at {start} \
             ({missing} frames missing); the game would have frozen here"
        ));
    }
    oldest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes on packets up to `newest`, each carrying one frame, `ahead` of
    /// the packet's number.
    fn notes(newest: u32, ahead: u32) -> [u32; 44] {
        let mut notes = [0; 44];
        for packet in newest - 19..=newest {
            let at = 4 + 2 * (packet % KEPT) as usize;
            notes[at] = packet + ahead;
            notes[at + 1] = packet + ahead;
        }
        notes
    }

    #[test]
    fn finds_the_packet_with_the_frame() {
        let notes = notes(50941, 18);
        assert_eq!(unsafe { from(notes.as_ptr(), 50950, 50941) }, 50932);
        assert_eq!(unsafe { from(notes.as_ptr(), 50959, 50941) }, 50941);
        assert_eq!(unsafe { from(notes.as_ptr(), 50940, 50941) }, 50922);
    }

    #[test]
    fn stops_at_the_oldest_packet() {
        // as it was when the game froze: packets from frame 50940, the other has 50939
        let notes = notes(50941, 18);
        assert_eq!(unsafe { from(notes.as_ptr(), 50939, 50941) }, 50922);
        assert_eq!(unsafe { from(notes.as_ptr(), 100, 50941) }, 50922);
    }
}
