//! A second player for a map made for one.
//!
//! The game keeps its two players only for a level marked as co-op with two
//! player starts, and a solo map has neither. While the map is loading the mark
//! is made where the game reads it, and a second start is placed beside the
//! only one. The audio then asks for a listener it does not have yet, and is
//! told there is nothing.

use super::{natives, pointer, word, World, CLASS, NAME};
use crate::log;
use splinter_api_sdk::signature;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// Code found by what surrounds it, with how far in the bytes to change are.
struct Site {
    pattern: &'static str,
    at: usize,
    was: &'static [u8],
}

/// Reads the level's co-op mark: `mov edx, [eax+5cc]; and edx, 1`.
const READ: Site = Site {
    pattern: "83 7c 01 00 00 8b 48 28 8b 01 8b 90 cc 05 00 00 83 e2 01 89 93 a8 00 00 00",
    at: 10,
    was: &[0x8B, 0x90, 0xCC, 0x05, 0x00, 0x00, 0x83, 0xE2, 0x01],
};
/// Tests it again: `test byte [edx+5cc], 1`.
const TEST: Site = Site {
    pattern: "83 7c 01 00 00 8b 48 28 8b 11 f6 82 cc 05 00 00 01 74 13 83 7c 24 18 02",
    at: 10,
    was: &[0xF6, 0x82, 0xCC, 0x05, 0x00, 0x00, 0x01],
};
/// Comes before the player starts are counted: `mov ecx, [ebx+17c]`.
const COUNT: Site = Site {
    pattern: "dd 98 c4 00 00 00 8b 03 6a 01 8b cb ff 90 f8 00 00 00 8b 8b 7c 01 00 00 8b 41 2c 33 ff",
    at: 18,
    was: &[0x8B, 0x8B, 0x7C, 0x01, 0x00, 0x00],
};
/// The audio takes its listener: `mov ecx, [esi+c8]`.
const LISTENER: Site = Site {
    pattern: "89 38 89 78 04 8b 44 24 2c 89 38 8b 8e c8 00 00 00 8b 11 8b 3e 51 ff 92 ac",
    at: 11,
    was: &[0x8B, 0x8E, 0xC8, 0x00, 0x00, 0x00],
};

/// `Actor.Spawn`'s number.
const SPAWN: usize = 278;
/// How far from the only start the second one is tried.
const STEPS: [[f32; 2]; 4] = [[0.0, 80.0], [80.0, 0.0], [0.0, -80.0], [-80.0, 0.0]];

static ALLOWED: AtomicBool = AtomicBool::new(false);
static BACK: AtomicUsize = AtomicUsize::new(0);
/// Where the four are, found once, before anything is changed.
static FOUND: OnceLock<Result<[usize; 4], String>> = OnceLock::new();

fn find() -> Result<[usize; 4], String> {
    FOUND
        .get_or_init(|| {
            let mut found = [0; 4];
            for (to, site) in found.iter_mut().zip([READ, TEST, COUNT, LISTENER]) {
                *to = signature::locate(site.pattern)? as usize + site.at;
            }
            Ok(found)
        })
        .clone()
}

/// Writes `new` over code that holds it or `was`.
unsafe fn write(at: usize, was: &[u8], new: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};
    let at = at as *mut u8;
    let now = std::slice::from_raw_parts(at, new.len());
    if now != was && now != new {
        return Err("the game's code is not as expected".into());
    }
    let mut old = 0;
    if VirtualProtect(at.cast(), new.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return Err("the game's code cannot be changed".into());
    }
    std::ptr::copy_nonoverlapping(new.as_ptr(), at, new.len());
    VirtualProtect(at.cast(), new.len(), old, &mut old);
    Ok(())
}

/// A jump or call from `at` to `to`, filled up to `len` bytes.
fn branch(opcode: u8, at: usize, to: usize, len: usize) -> Vec<u8> {
    let mut code = vec![0x90; len];
    code[0] = opcode;
    code[1..5].copy_from_slice(&(to.wrapping_sub(at + 5) as u32).to_le_bytes());
    code
}

/// Has the next maps loaded take two players, or puts the game's code back.
pub unsafe fn allow(on: bool) -> Result<(), String> {
    if !on && FOUND.get().is_none() {
        return Ok(());
    }
    let [read, test, count, listener] = find()?;
    let new_read = [0x6A, 0x01, 0x5A, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]; // push 1; pop edx
    let new_test = [0x80, 0x8A, 0xCC, 0x05, 0x00, 0x00, 0x01]; // or byte [edx+5cc], 1
    let new_count = branch(0xE8, count, before_count as *const () as usize, COUNT.was.len());
    // harmless for any map, so it stays
    if on {
        BACK.store(listener + LISTENER.was.len(), Relaxed);
        let jump = branch(0xE9, listener, no_listener as *const () as usize, LISTENER.was.len());
        write(listener, LISTENER.was, &jump)?;
    }
    ALLOWED.store(on, Relaxed);
    if on {
        write(read, READ.was, &new_read)?;
        write(test, TEST.was, &new_test)?;
        write(count, COUNT.was, &new_count)
    } else {
        write(read, &new_read, READ.was)?;
        write(test, &new_test, TEST.was)?;
        write(count, &new_count, COUNT.was)
    }
}

/// `Actor.Spawn` of `class` at `place`, asked of `on`.
unsafe fn spawn(on: *const u8, class: *const u8, place: [f32; 3], turn: [i32; 3]) -> Option<*const u8> {
    let mut script = vec![0x20u8]; // an object
    script.extend((class as u32).to_le_bytes());
    script.extend([0x0B, 0x0B]); // no owner, no tag
    script.push(0x23); // a vector
    script.extend(place.iter().flat_map(|v| v.to_le_bytes()));
    script.push(0x22); // a rotator
    script.extend(turn.iter().flat_map(|v| v.to_le_bytes()));
    script.extend([0x16, 0, 0]);
    let made = natives::call(SPAWN, on, &script)?;
    (made != 0).then_some(made as usize as *const u8)
}

/// Gives the level a second player start if it has just one.
unsafe fn second_start(engine: *const u8) -> Result<(), String> {
    let world = World::find()?;
    let layout = world.layout().ok_or("the actors cannot be read")?;
    let level = pointer(engine, 0x17C);
    let actors = std::slice::from_raw_parts(pointer(level, 0x28).cast::<*const u8>(), word(level, 0x2C) as usize);
    let starts: Vec<*const u8> = actors
        .iter()
        .copied()
        .filter(|&a| !a.is_null() && world.text(word(pointer(a, CLASS), NAME)) == b"EchelonPlayerStart")
        .collect();
    let &[start] = starts.as_slice() else { return Ok(()) };
    let place = start.add(layout.location).cast::<[f32; 3]>().read_unaligned();
    let turn = start.add(layout.rotation).cast::<[i32; 3]>().read_unaligned();
    let class = pointer(start, CLASS);
    let made = STEPS
        .iter()
        .find_map(|step| spawn(actors[0], class, [place[0] + step[0], place[1] + step[1], place[2]], turn))
        .ok_or("there is no room for a second player")?;
    let at = world.variable(made, "spotID").ok_or("a player start has no number")?;
    for (start, number) in [(start, 1u32), (made, 2)] {
        start.add(at).cast_mut().cast::<u32>().write_unaligned(number);
    }
    log("co-op map: placed a second player");
    Ok(())
}

unsafe extern "C" fn counting(engine: *const u8) {
    if ALLOWED.load(Relaxed) {
        if let Err(message) = second_start(engine) {
            log(&format!("co-op map: {message}"));
        }
    }
}

/// Stands where `mov ecx, [ebx+17c]` was, which it does after its own work.
#[unsafe(naked)]
unsafe extern "C" fn before_count() {
    core::arch::naked_asm!(
        "pushad",
        "push ebx",
        "call {counting}",
        "add esp, 4",
        "popad",
        "mov ecx, dword ptr [ebx + 0x17c]",
        "ret",
        counting = sym counting,
    )
}

/// Goes on if there is a listener, and otherwise leaves the function the way
/// it does with nothing to give.
#[unsafe(naked)]
unsafe extern "C" fn no_listener() {
    core::arch::naked_asm!(
        "mov ecx, dword ptr [esi + 0xc8]",
        "test ecx, ecx",
        "jz 2f",
        "jmp dword ptr [{back}]",
        "2:",
        "mov ecx, dword ptr [esp + 0x30]",
        "pop edi",
        "mov dword ptr [ecx], 0",
        "pop esi",
        "pop ebx",
        "add esp, 0x18",
        "ret 0xc",
        back = sym BACK,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_site_holds_the_bytes_it_replaces() {
        for site in [READ, TEST, COUNT, LISTENER] {
            let pattern = signature::parse(site.pattern);
            for (i, &byte) in site.was.iter().enumerate() {
                assert_eq!(pattern[site.at + i], Some(byte), "{}", site.pattern);
            }
        }
    }

    #[test]
    fn a_branch_is_counted_from_its_end() {
        assert_eq!(branch(0xE9, 0x1000, 0x1005, 6), [0xE9, 0, 0, 0, 0, 0x90]);
        assert_eq!(branch(0xE8, 0x1000, 0x1000, 5), [0xE8, 0xFB, 0xFF, 0xFF, 0xFF]);
    }
}
