//! IP overlay for Splinter Cell Chaos Theory.
//!
//! An ASI plugin that hooks Direct3D (9 in co-op and single player, 8 in Versus)
//! and draws the IP addresses on top of each frame.

mod draw;
mod hook;
mod info;
mod input;
mod settings;

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_PIN,
};

/// What the worker thread has found, for the render thread to draw.
struct Display {
    lines: Vec<String>,
    version: u32, // bumps when lines change
}

static DISPLAY: Mutex<Display> = Mutex::new(Display { lines: Vec::new(), version: 0 });
static NETWORK_ACTIVE: AtomicBool = AtomicBool::new(false);
static IN_MISSION: AtomicBool = AtomicBool::new(false);
/// Set by the hotkey: -1 = none, 0 = hidden, 1 = shown.
static OVERRIDE: AtomicI32 = AtomicI32::new(-1);

/// A panic elsewhere must not leave the overlay stuck, so poisoning is ignored.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn visible() -> bool {
    let s = settings::get();
    if input::typing() {
        return true;
    }
    match OVERRIDE.load(Relaxed) {
        0 => false,
        1 => true,
        _ => match s.show {
            settings::Show::Always => true,
            settings::Show::Hidden => false,
            settings::Show::Auto => {
                NETWORK_ACTIVE.load(Relaxed) && !(s.hide_in_mission && IN_MISSION.load(Relaxed))
            }
        },
    }
}

/// Folder this DLL was loaded from. Also pins the DLL, because the hooks and the
/// worker thread need it to stay loaded.
fn own_dir() -> std::path::PathBuf {
    let mut module = std::ptr::null_mut();
    let mut path = [0u16; 1024];
    let len = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            own_dir as *const () as *const u16,
            &mut module,
        );
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32)
    };
    let mut dir = std::path::PathBuf::from(String::from_utf16_lossy(&path[..len as usize]));
    dir.pop();
    dir
}

fn versus() -> bool {
    static VERSUS: OnceLock<bool> = OnceLock::new();
    *VERSUS.get_or_init(|| {
        std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().to_lowercase().contains("scct_versus"))
    })
}

/// Called by the ASI loader after it has loaded this file. Only Direct3D is
/// hooked here; the rest waits until the game asks for it.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| {
        settings::load(own_dir());
        settings::log("--- overlay loaded");
        let api = if versus() { &draw::D3D8 } else { &draw::D3D9 };
        unsafe { draw::hook_direct3d(api) };
    });
}

/// Run when the game creates Direct3D.
fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        hook::install();
        std::thread::spawn(info::run);
    });
}
