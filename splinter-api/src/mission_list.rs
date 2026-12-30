//! Adds missions to the co-op menu's MISSION list.
//!
//! The game keeps one table of all its maps, each with a number, and the list is
//! a row of those numbers. The lobby hands the chosen number to the partner and
//! both copies load that map under its own name, so adding a number is all it
//! takes to offer a mission. `coop_map` then sees to it that a map made for one
//! takes two.

use crate::{coop_map, hooks, lock, log};
use splinter_api_sdk::{is_versus, signature};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// The missions mods added, in lower case and in the order added.
static ADDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The game's function that fills the list.
const FILL: &str = "83 ec 10 53 55 56 57 8b f1 8b 56 0c 8d 6e 0c 33 ff 68 ?? ?? ?? ?? 89 7d 04 89 7d 08";
/// Where in it the map table's address and the call that appends a number are.
const TABLE_AT: usize = 0x53;
const APPEND_AT: usize = 0x8B;

type Fill = unsafe extern "thiscall" fn(*const u8, usize) -> usize;
type Append = unsafe extern "thiscall" fn(*const u8, *const u32) -> usize;

static FILLED: AtomicUsize = AtomicUsize::new(0);
static TABLE: AtomicUsize = AtomicUsize::new(0);
static APPEND: AtomicUsize = AtomicUsize::new(0);

unsafe fn read<T: Copy>(object: *const u8, offset: usize) -> T {
    (object.add(offset) as *const T).read_unaligned()
}

/// A map of the game's table.
struct Map {
    number: u32,
    /// Its file name without extension, in lower case.
    file: String,
    two_players: bool,
}

unsafe fn maps() -> Vec<Map> {
    let table = TABLE.load(Relaxed) as *const u8;
    let records: *const *const u8 = read(table, 0x70);
    let count: usize = read(table, 0x74);
    (0..count)
        .map(|i| {
            let record = *records.add(i);
            let text: *const u16 = read(record, 0x10);
            let len: usize = read(record, 0x14);
            // the length counts the terminator
            let name = std::slice::from_raw_parts(text, len.saturating_sub(1));
            Map {
                number: read(record, 0x34),
                file: String::from_utf16_lossy(name).to_ascii_lowercase(),
                two_players: read::<u32>(record, 0x38) != 0,
            }
        })
        .collect()
}

/// The numbers to add to a list holding `listed`: those of the added missions, in
/// their order. None for a list that is not of co-op missions.
fn more(listed: &[u32], maps: &[Map], added: &[String]) -> Vec<u32> {
    let co_op = maps.iter().any(|m| m.two_players && listed.first() == Some(&m.number));
    if !co_op {
        return Vec::new();
    }
    added
        .iter()
        .filter_map(|name| maps.iter().find(|m| m.file == *name).map(|m| m.number))
        .filter(|number| !listed.contains(number))
        .collect()
}

unsafe extern "thiscall" fn on_fill(option: *const u8, argument: usize) -> usize {
    let fill: Fill = std::mem::transmute(FILLED.load(Relaxed));
    let result = fill(option, argument);
    let count: usize = read(option, 0x10);
    let listed: *const u32 = read(option, 0x0C);
    if count > 0 && !listed.is_null() {
        // copied, as appending moves the list
        let listed = std::slice::from_raw_parts(listed, count).to_vec();
        let append: Append = std::mem::transmute(APPEND.load(Relaxed));
        for number in more(&listed, &maps(), &lock(&ADDED)) {
            append(option.add(0x0C), &number);
        }
    }
    result
}

unsafe fn hook() -> Result<(), String> {
    let fill = signature::locate(FILL)? as *const u8;
    if read::<u8>(fill, TABLE_AT - 1) != 0xB9 || read::<u8>(fill, APPEND_AT) != 0xE8 {
        return Err("the game's code is not as expected".into());
    }
    TABLE.store(read::<usize>(fill, TABLE_AT), Relaxed);
    let target = (fill as usize + APPEND_AT + 5).wrapping_add(read::<usize>(fill, APPEND_AT + 1));
    APPEND.store(target, Relaxed);
    let ok = hooks::create_at(fill as *mut c_void, on_fill as *const (), &FILLED) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

/// Whether `map`, in lower case, is a mission a mod added.
pub fn added(map: &str) -> bool {
    lock(&ADDED).iter().any(|name| name == map)
}

/// # Safety
/// `map` must point to `len` UTF-16 units.
pub unsafe extern "system" fn coop_mission(map: *const u16, len: usize, on: bool) -> bool {
    if is_versus() || len == 0 {
        return false;
    }
    let Some(name) = coop_map::name(&String::from_utf16_lossy(std::slice::from_raw_parts(map, len))) else {
        return false;
    };
    static HOOKED: OnceLock<bool> = OnceLock::new();
    let hooked = *HOOKED.get_or_init(|| match hook() {
        Ok(()) => true,
        Err(message) => {
            log(&format!("co-op missions cannot be added: {message}"));
            false
        }
    });
    if !hooked {
        return false;
    }
    coop_map::start();
    // the list gets a scrollbar, which is drawn
    hooks::requested();
    let mut added = lock(&ADDED);
    added.retain(|n| *n != name);
    if on {
        added.push(name);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(number: u32, file: &str, two_players: bool) -> Map {
        Map { number, file: file.into(), two_players }
    }

    #[test]
    fn added_missions_follow_the_co_op_ones() {
        let maps = [map(101, "01_panama", true), map(1, "01_lighthouse", false), map(2, "02_cargoship", false)];
        let added = ["02_cargoship".to_string(), "01_lighthouse".to_string(), "no_such".to_string()];
        assert_eq!(more(&[101], &maps, &added), [2, 1]);
        assert_eq!(more(&[101, 2], &maps, &added), [1], "not twice");
        assert_eq!(more(&[1], &maps, &added), [0; 0], "not a co-op list");
        assert_eq!(more(&[], &maps, &added), [0; 0]);
    }
}
