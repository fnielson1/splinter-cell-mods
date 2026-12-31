//! A second player for a map made for one.
//!
//! The game keeps its two players only for a level marked as co-op with two
//! player starts, and a solo map has neither. While the map is loading the mark
//! is made where the game reads it, and a second start is placed beside the
//! only one. The audio then asks for a listener it does not have yet, and is
//! told there is nothing.
//!
//! The game also gives each player their own list of objectives and notes, and a
//! script writes to the list of whoever last set it off. A solo map's scripts
//! count on there being one Sam, so both players are given the same list.
//!
//! The list also says whether the mission is over, and a player whose list says
//! it has failed is not ended again, so gets no screen. Each player therefore
//! has their own list back while the mission ends.

use super::{natives, pointer, word, World, CLASS, NAME};
use crate::{hooks, log};
use splinter_api_sdk::signature;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use std::ffi::c_void;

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
/// How far from the only start the second one is tried, in this order.
const STEPS: [[f32; 2]; 4] = [[0.0, 80.0], [80.0, 0.0], [0.0, -80.0], [-80.0, 0.0]];
/// The maps where the first of those takes the start but not a Sam, who is
/// bigger. The game then crashes, so another is tried first.
const ASIDE: [&str; 2] = ["06_hokkaido", "07_battery"];

static FIRST: AtomicUsize = AtomicUsize::new(0);

/// Which step is tried first on a map, named in lower case.
fn first_step(map: &str) -> usize {
    ASIDE.contains(&map) as usize
}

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

/// Has the next maps loaded take two players, `map` being the one made for one
/// that is about to load, or with none puts the game's code back.
pub unsafe fn allow(map: Option<&str>) -> Result<(), String> {
    let on = map.is_some();
    FIRST.store(map.map_or(0, first_step), Relaxed);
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
    let first = FIRST.load(Relaxed);
    let made = std::iter::once(&STEPS[first])
        .chain(&STEPS)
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

/// In an object, its place in the game's array of objects.
const INDEX: usize = 0x04;
/// In a player's list, how many objectives it has.
const ENTRIES: usize = 0xAC;
/// How many frames pass before the players are looked for again.
const LOOK_AGAIN: u32 = 30;

/// The two players' controllers, each with its place in the array of objects.
static PLAYERS: Mutex<Option<[(u32, usize); 2]>> = Mutex::new(None);
static WAIT: AtomicU32 = AtomicU32::new(0);
/// What the sharing replaced.
static OWN: Mutex<Option<Shared>> = Mutex::new(None);
static ENDING: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
struct Shared {
    players: [usize; 2],
    /// Where a player keeps their list.
    at: [usize; 2],
    own: [usize; 2],
    list: usize,
}

/// Gives the players their own lists back, if `player` is one of two who still
/// share the one they were given.
unsafe fn unshare(shared: &Shared, player: *const u8) -> bool {
    let field = |i: usize| (shared.players[i] as *mut u8).add(shared.at[i]).cast::<usize>();
    if !shared.players.contains(&(player as usize)) || (0..2).any(|i| field(i).read_unaligned() != shared.list) {
        return false;
    }
    (0..2).for_each(|i| field(i).write_unaligned(shared.own[i]));
    true
}

/// A player's mission is ending.
unsafe extern "thiscall" fn on_end(object: *const u8, frame: *mut c_void, result: *mut c_void) {
    if let Some(shared) = *crate::lock(&OWN) {
        if unshare(&shared, object) {
            log("co-op map: each player has their own list again to end the mission");
        }
    }
    let game: natives::Native = std::mem::transmute(ENDING.load(Relaxed));
    game(object, frame, result);
}

fn hook_end() {
    static HOOKED: Once = Once::new();
    HOOKED.call_once(|| {
        let hooked = unsafe { natives::at(natives::END_SCREEN) }.and_then(|function| {
            let ok = unsafe { hooks::create_at(function, on_end as *const (), &ENDING) && hooks::enable() };
            ok.then_some(()).ok_or_else(|| "the hook failed".into())
        });
        if let Err(message) = hooked {
            log(&format!("co-op map: a failed mission shows its screen to one player only: {message}"));
        }
    });
}

/// The two players' controllers, in the order of their names.
unsafe fn players(world: &World) -> Option<[*const u8; 2]> {
    let objects = World::items(world.objects);
    let mut known = crate::lock(&PLAYERS);
    // the array is asked first: a controller of a mission that ended is gone
    if let Some(both) = *known {
        if both.iter().all(|&(at, player)| objects.get(at as usize) == Some(&(player as *const u8))) {
            return Some(both.map(|(_, player)| player as *const u8));
        }
        *known = None;
    }
    if WAIT.load(Relaxed) > 0 {
        WAIT.fetch_sub(1, Relaxed);
        return None;
    }
    WAIT.store(LOOK_AGAIN, Relaxed);
    let class = world.number("ECoopPlayerController")?;
    let mut found: Vec<*const u8> =
        objects.iter().copied().filter(|&o| !o.is_null() && World::is_a(o, class)).collect();
    // the class's defaults are one more object of the class, with no list
    found.retain(|&o| list_of(world, o).is_some_and(|(_, list)| !list.is_null()));
    found.sort_by_key(|&o| world.text(word(o, NAME)).to_vec());
    let &[first, second] = found.as_slice() else { return None };
    *known = Some([first, second].map(|p| (word(p, INDEX), p as usize)));
    Some([first, second])
}

/// Where a player keeps their list, and the list.
unsafe fn list_of(world: &World, player: *const u8) -> Option<(usize, *const u8)> {
    let at = world.variable(player, "MISSION")?;
    Some((at, pointer(player, at)))
}

/// Which of two lists both players are to use, the first being 0: the one with
/// more in it, which is the one the mission began to write. None while neither
/// has anything.
fn chosen(entries: [u32; 2]) -> Option<usize> {
    (entries != [0, 0]).then_some((entries[1] > entries[0]) as usize)
}

/// Gives both players one list of objectives and notes. Called before each
/// co-op frame on a map made for one, on both copies alike.
pub unsafe fn one_list(world: &World) {
    let Some(both) = players(world) else { return };
    let [Some(first), Some(second)] = both.map(|p| list_of(world, p)) else { return };
    let lists = [first.1, second.1];
    if lists[0] == lists[1] || lists.iter().any(|l| l.is_null()) {
        return;
    }
    let Some(keep) = chosen(lists.map(|l| word(l, ENTRIES))) else { return };
    let (other, at) = (1 - keep, [first.0, second.0]);
    hook_end();
    *crate::lock(&OWN) = Some(Shared {
        players: both.map(|p| p as usize),
        at,
        own: lists.map(|l| l as usize),
        list: lists[keep] as usize,
    });
    both[other].add(at[other]).cast_mut().cast::<*const u8>().write_unaligned(lists[keep]);
    log("co-op map: both players share one list of objectives");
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
    fn some_maps_start_the_second_player_elsewhere() {
        assert_eq!(STEPS[first_step("01_lighthouse")], [0.0, 80.0]);
        assert_eq!(STEPS[first_step("07_battery")], [80.0, 0.0]);
        assert_eq!(STEPS[first_step("06_hokkaido")], [80.0, 0.0]);
    }

    #[test]
    fn players_have_their_own_lists_back_to_end() {
        let mut fields = [[7usize], [7usize]];
        let players = [fields[0].as_mut_ptr() as usize, fields[1].as_mut_ptr() as usize];
        let shared = Shared { players, at: [0, 0], own: [7, 8], list: 7 };
        assert!(!unsafe { unshare(&shared, std::ptr::null()) });
        assert!(unsafe { unshare(&shared, players[1] as *const u8) });
        assert_eq!([fields[0][0], fields[1][0]], [7, 8]);
        // no longer shared, so nothing is put back
        assert!(!unsafe { unshare(&shared, players[0] as *const u8) });
    }

    #[test]
    fn the_list_the_mission_wrote_is_shared() {
        assert_eq!(chosen([0, 0]), None);
        assert_eq!(chosen([3, 0]), Some(0));
        assert_eq!(chosen([0, 3]), Some(1));
        assert_eq!(chosen([3, 3]), Some(0));
    }

    #[test]
    fn a_branch_is_counted_from_its_end() {
        assert_eq!(branch(0xE9, 0x1000, 0x1005, 6), [0xE9, 0, 0, 0, 0, 0x90]);
        assert_eq!(branch(0xE8, 0x1000, 0x1000, 5), [0xE8, 0xFB, 0xFF, 0xFF, 0xFF]);
    }
}
