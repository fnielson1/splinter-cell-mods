//! Replaces the game's textures with the packs the player puts in
//! `scripts\HDTextures\packs`, single player and co-op. The replacing is done by
//! gMod, which is handed each Direct3D device SplinterAPI tells of.
//!
//! Packs directly in that folder are loaded in every map. Those in a folder named
//! after a map, such as `01_lighthouse`, only while that map is the last one
//! opened, so that one mission's textures do not take memory from another's.

mod capture;

use splinter_api_sdk::{load, wide, Files};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};

static FILES: OnceLock<Files> = OnceLock::new();
/// The settings box. What is loaded is decided when the game starts.
static ENABLED: AtomicBool = AtomicBool::new(true);
static GMOD: OnceLock<Option<Gmod>> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State { map: String::new(), loaded: Vec::new() });

struct State {
    /// The last map opened, without its extension, or empty before the first.
    map: String,
    /// The packs gMod has been given.
    loaded: Vec<PathBuf>,
}

/// gMod's exports.
struct Gmod {
    set_device: unsafe extern "C" fn(*mut c_void) -> i32,
    add_file: unsafe extern "C" fn(*const u16) -> i32,
    remove_file: unsafe extern "C" fn(*const u16) -> i32,
}

// gMod's answers
const OK: i32 = 0;
const EXISTS: i32 = -70;

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

/// The texture packs in a folder, in name order, which is also their priority.
fn packs(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
            extension.eq_ignore_ascii_case("zip") || extension.eq_ignore_ascii_case("tpf")
        })
        .collect();
    found.sort();
    found
}

/// The packs for a map: those for every map, then its own.
fn wanted(folder: &Path, map: &str) -> Vec<PathBuf> {
    let mut all = packs(folder);
    if !map.is_empty() {
        all.extend(packs(&folder.join(map)));
    }
    all
}

/// Whether there is a pack for any map.
fn any_packs(folder: &Path) -> bool {
    let inside = std::fs::read_dir(folder).into_iter().flatten().filter_map(|entry| entry.ok());
    !packs(folder).is_empty() || inside.map(|entry| entry.path()).any(|path| !packs(&path).is_empty())
}

/// What to take away from the loaded packs and what to add, to have the wanted ones.
fn changes(loaded: &[PathBuf], wanted: &[PathBuf]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let missing = |from: &[PathBuf], path: &PathBuf| !from.contains(path);
    (
        loaded.iter().filter(|path| missing(wanted, path)).cloned().collect(),
        wanted.iter().filter(|path| missing(loaded, path)).cloned().collect(),
    )
}

/// Gives gMod the current map's packs in place of the last one's.
fn load_packs(gmod: &Gmod, state: &mut State) {
    let Some(folder) = FILES.get().map(|files| files.folder().join("HDTextures").join("packs")) else { return };
    let (remove, add) = changes(&state.loaded, &wanted(&folder, &state.map));
    let name = |pack: &Path| pack.strip_prefix(&folder).unwrap_or(pack).display().to_string();
    // removed first: a texture in both would otherwise be taken away again
    for pack in remove {
        let answer = unsafe { (gmod.remove_file)(wide(&pack).as_ptr()) };
        if answer != OK {
            log(&format!("cannot remove pack {}: {answer}", name(&pack)));
        } else {
            log(&format!("pack removed: {}", name(&pack)));
        }
        state.loaded.retain(|loaded| *loaded != pack);
    }
    for pack in add {
        let answer = unsafe { (gmod.add_file)(wide(&pack).as_ptr()) };
        if answer == OK {
            log(&format!("pack loaded: {}", name(&pack)));
            state.loaded.push(pack);
        } else {
            log(&format!("cannot load pack {}: {answer}", name(&pack)));
        }
    }
}

/// Runs on the game's thread as it opens a map, before it loads the textures.
unsafe extern "system" fn map_opened(name: *const u16, len: usize, _mission: u8) {
    let name = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
    // Versus has another kind, which this mod does not work in
    let Some(map) = name.strip_suffix(".scl") else { return };
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.map = map.to_string();
    // before the first device there is nothing to give them to
    if let Some(Some(gmod)) = GMOD.get() {
        load_packs(gmod, &mut state);
    }
}

/// Whether a program's headers, as loaded, allow it more than 2 GB of memory.
///
/// # Safety
/// `module` must be the start of a loaded program.
unsafe fn large_address_aware(module: *const u8) -> bool {
    let header = module.add(*(module.add(0x3c) as *const u32) as usize);
    *(header.add(22) as *const u16) & 0x20 != 0
}

fn load_gmod(folder: &Path) -> Option<Gmod> {
    unsafe {
        let library = LoadLibraryW(wide(folder.join("gMod.dll")).as_ptr());
        if library.is_null() {
            log("cannot load gMod.dll: it must be in the HDTextures folder next to this mod");
            return None;
        }
        type Export = unsafe extern "system" fn() -> isize;
        let set_device = GetProcAddress(library, c"SetDevice".as_ptr().cast());
        let add_file = GetProcAddress(library, c"AddFile".as_ptr().cast());
        let remove_file = GetProcAddress(library, c"RemoveFile".as_ptr().cast());
        let (Some(set_device), Some(add_file), Some(remove_file)) = (set_device, add_file, remove_file) else {
            log("gMod.dll is not the gMod this mod works with: reinstall the mod");
            return None;
        };
        Some(Gmod {
            set_device: std::mem::transmute::<Export, unsafe extern "C" fn(*mut c_void) -> i32>(set_device),
            add_file: std::mem::transmute::<Export, unsafe extern "C" fn(*const u16) -> i32>(add_file),
            remove_file: std::mem::transmute::<Export, unsafe extern "C" fn(*const u16) -> i32>(remove_file),
        })
    }
}

extern "system" fn device_created(device: *mut c_void) {
    let Some(folder) = FILES.get().map(|files| files.folder().join("HDTextures")) else { return };
    let mut first = false;
    let gmod = GMOD.get_or_init(|| {
        first = true;
        load_gmod(&folder)
    });
    let Some(gmod) = gmod else { return };
    // it takes one device at a time, and says so about any other
    let answer = unsafe { (gmod.set_device)(device) };
    if answer != OK && answer != EXISTS {
        log(&format!("gMod refused a device: {answer}"));
    }
    // loaded once: gMod loads them again by itself for later devices
    if first {
        load_packs(gmod, &mut STATE.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

extern "system" fn enabled() -> u8 {
    ENABLED.load(Relaxed) as u8
}

extern "system" fn enabled_changed(checked: u8) {
    let on = checked != 0;
    ENABLED.store(on, Relaxed);
    if let Some(files) = FILES.get() {
        files.ini_write("textures", "Enabled", if on { "1" } else { "0" });
    }
    log(if on { "on from the next start" } else { "off from the next start" });
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // also pins the DLL, because SplinterAPI calls into it
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        log(concat!("--- HD textures ", env!("CARGO_PKG_VERSION")));
        // 1.11 added the device callback
        let api = match unsafe { load(files, 11) } {
            Ok(api) => api,
            Err(message) => return log(&message),
        };
        ENABLED.store(files.ini_int("textures", "Enabled", 1) != 0, Relaxed);
        if !api.add_checkbox("HD TEXTURES (NEXT START)", enabled, enabled_changed) {
            log("no checkbox in the settings: see SplinterAPI.log");
        }
        // the game's own textures are wanted, so no pack is loaded
        if files.ini_int("capture", "Enabled", 0) != 0 {
            capture::KNOWS_LEVELS.store(api.texture_levels(), Relaxed);
            let capturing = api.on_map(capture::map_opened) && api.on_texture(capture::texture);
            return log(if capturing {
                "capturing textures: packs are off"
            } else {
                "cannot capture textures: update SplinterAPI to 1.17.0"
            });
        }
        if enabled() == 0 {
            return log("off");
        }
        if !any_packs(&files.folder().join("HDTextures").join("packs")) {
            return log("no texture packs in HDTextures\\packs, so nothing is replaced");
        }
        if !unsafe { large_address_aware(GetModuleHandleW(std::ptr::null()) as *const u8) } {
            log("the game is limited to 2 GB and may crash with these packs: run large-address.ps1");
        }
        if !api.on_device(device_created) {
            return log("SplinterAPI cannot tell of graphics devices here: see SplinterAPI.log");
        }
        if !api.on_map(map_opened) {
            log("only the packs for every map are loaded: see SplinterAPI.log");
        }
        log("waiting for the game's graphics");
    });
}

#[cfg(test)]
mod tests {
    use super::{any_packs, changes, large_address_aware, packs, wanted};
    use std::path::PathBuf;

    #[test]
    fn takes_zip_and_tpf_files_in_name_order() {
        let folder = std::env::temp_dir().join(format!("hd-textures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["b.tpf", "a.ZIP", "readme.txt"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let names: Vec<_> = packs(&folder).iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(names, ["a.ZIP", "b.tpf"]);
    }

    #[test]
    fn a_map_has_the_common_packs_and_its_own() {
        let folder = std::env::temp_dir().join(format!("hd-textures-maps-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("01_lighthouse")).unwrap();
        std::fs::create_dir_all(folder.join("02_cargoship")).unwrap();
        assert!(!any_packs(&folder));
        std::fs::write(folder.join("01_lighthouse").join("a.zip"), "").unwrap();
        assert!(any_packs(&folder), "a pack for one map is enough");
        std::fs::write(folder.join("all.zip"), "").unwrap();
        let (all, own) = (folder.join("all.zip"), folder.join("01_lighthouse").join("a.zip"));
        assert_eq!(wanted(&folder, "01_lighthouse"), [all.clone(), own]);
        assert_eq!(wanted(&folder, "02_cargoship"), [all.clone()]);
        assert_eq!(wanted(&folder, ""), [all]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn swaps_only_what_differs() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        let (remove, add) = changes(&paths(&["all", "one"]), &paths(&["all", "two"]));
        assert_eq!((remove, add), (paths(&["one"]), paths(&["two"])));
    }

    #[test]
    fn reads_the_large_address_flag() {
        let mut image = [0u32; 32];
        image[0x3c / 4] = 0x40;
        assert!(!unsafe { large_address_aware(image.as_ptr().cast()) });
        image[(0x40 + 20) / 4] = 0x20 << 16;
        assert!(unsafe { large_address_aware(image.as_ptr().cast()) });
    }
}
