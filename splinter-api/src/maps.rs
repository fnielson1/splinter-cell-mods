//! Notices which map the game loads: .scl in co-op and single player, .sdc in
//! Versus. Anything but the menu maps means a mission.

use crate::{coop_map, hooks, Callbacks};
use splinter_api_sdk::MapFn;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Once;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, INVALID_HANDLE_VALUE};

static MODS: Callbacks<MapFn> = Callbacks::new();

pub extern "system" fn on_map(callback: MapFn) -> bool {
    MODS.add(callback);
    hooks::requested();
    true
}

/// The file name in lower case and whether it is a mission, if `path` is a map.
fn classify(path: &[u16]) -> Option<(String, bool)> {
    let name = path.rsplit(|&c| c == '\\' as u16 || c == '/' as u16).next().unwrap_or(path);
    if name.len() < 4 || name[name.len() - 4] != '.' as u16 {
        return None;
    }
    let name = String::from_utf16_lossy(name).to_lowercase();
    if !name.ends_with(".scl") && !name.ends_with(".sdc") {
        return None;
    }
    let mission = !["menu.scl", "entry.sdc", "lobby.sdc"].contains(&name.as_str());
    Some((name, mission))
}

type Handle = *mut c_void;
type Ptr = *const c_void;
type CreateFileW = unsafe extern "system" fn(*const u16, u32, u32, Ptr, u32, u32, Handle) -> Handle;
type CreateFileA = unsafe extern "system" fn(*const u8, u32, u32, Ptr, u32, u32, Handle) -> Handle;
static CREATE_FILE_W: AtomicUsize = AtomicUsize::new(0);
static CREATE_FILE_A: AtomicUsize = AtomicUsize::new(0);

/// The path to open instead of `path`, ending in zero, when a co-op map is
/// swapped. Leaves the thread's last error as it was.
unsafe fn redirected<C: Copy + PartialEq + Default>(path: *const C, widen: fn(C) -> u16, narrow: fn(u16) -> C) -> Option<Vec<C>> {
    if path.is_null() || !coop_map::wanted() {
        return None;
    }
    let error = GetLastError();
    let mut len = 0;
    while *path.add(len) != C::default() {
        len += 1;
    }
    let path = std::slice::from_raw_parts(path, len);
    let other = (len > 4 && widen(path[len - 4]) == '.' as u16)
        .then(|| coop_map::redirect(&path.iter().map(|&c| widen(c)).collect::<Vec<_>>()))
        .flatten()
        // the part before the name is kept as it is, not converted back
        .map(|wide| {
            let folder = path.iter().rposition(|&c| widen(c) == '\\' as u16 || widen(c) == '/' as u16).map_or(0, |at| at + 1);
            path[..folder].iter().copied().chain(wide[folder..].iter().map(|&c| narrow(c))).chain([C::default()]).collect()
        });
    SetLastError(error);
    other
}

/// Tells mods about a successful open of a map, leaving the thread's last error
/// as it was.
unsafe fn after_open<C: Copy + PartialEq + Default>(handle: Handle, path: *const C, widen: fn(C) -> u16) {
    if handle == INVALID_HANDLE_VALUE || path.is_null() {
        return;
    }
    let error = GetLastError();
    let mut len = 0;
    while *path.add(len) != C::default() {
        len += 1;
    }
    // only paths that look like a map are worth converting
    let path = std::slice::from_raw_parts(path, len);
    if len > 4 && widen(path[len - 4]) == '.' as u16 {
        let wide: Vec<u16> = path.iter().map(|&c| widen(c)).collect();
        if let Some((name, mission)) = classify(&wide) {
            let name: Vec<u16> = name.encode_utf16().collect();
            for callback in MODS.all() {
                callback(name.as_ptr(), name.len(), mission as u8);
            }
        }
    }
    SetLastError(error);
}

unsafe extern "system" fn create_file_w(path: *const u16, access: u32, share: u32, sa: Ptr, disposition: u32, flags: u32, template: Handle) -> Handle {
    let f: CreateFileW = std::mem::transmute(CREATE_FILE_W.load(Relaxed));
    let other = redirected(path, |c| c, |c| c);
    let path = other.as_ref().map_or(path, |other| other.as_ptr());
    let handle = f(path, access, share, sa, disposition, flags, template);
    after_open(handle, path, |c| c);
    handle
}

unsafe extern "system" fn create_file_a(path: *const u8, access: u32, share: u32, sa: Ptr, disposition: u32, flags: u32, template: Handle) -> Handle {
    let f: CreateFileA = std::mem::transmute(CREATE_FILE_A.load(Relaxed));
    // only the file name changes, which is plain ASCII
    let other = redirected(path, u16::from, |c| c as u8);
    let path = other.as_ref().map_or(path, |other| other.as_ptr());
    let handle = f(path, access, share, sa, disposition, flags, template);
    after_open(handle, path, u16::from);
    handle
}

pub unsafe fn install() {
    static INSTALLED: Once = Once::new();
    if !MODS.any() && !coop_map::wanted() {
        return;
    }
    INSTALLED.call_once(|| {
        // kernel32 only forwards to kernelbase
        let a = hooks::create_api("kernelbase.dll", "CreateFileW", create_file_w as *const (), &CREATE_FILE_W);
        let b = hooks::create_api("kernelbase.dll", "CreateFileA", create_file_a as *const (), &CREATE_FILE_A);
        hooks::enable();
        crate::log(&format!("file hooks: CreateFileW {a}, CreateFileA {b}"));
    });
}

#[cfg(test)]
mod tests {
    use super::classify;

    fn map(path: &str) -> Option<(String, bool)> {
        classify(&path.encode_utf16().collect::<Vec<_>>())
    }

    #[test]
    fn tells_missions_from_menus_in_both_games() {
        assert_eq!(map(r"C:\g\Maps\00_Training_COOP.scl"), Some(("00_training_coop.scl".into(), true)));
        assert_eq!(map("../Maps/menu.scl"), Some(("menu.scl".into(), false)));
        assert_eq!(map(r"Maps\Aquarium.sdc"), Some(("aquarium.sdc".into(), true)));
        assert_eq!(map(r"Maps\Lobby.sdc"), Some(("lobby.sdc".into(), false)));
        assert_eq!(map(r"Maps\Entry.sdc"), Some(("entry.sdc".into(), false)));
        assert_eq!(map(r"Data\options_PC.mgb"), None);
        assert_eq!(map("scl"), None);
    }
}
