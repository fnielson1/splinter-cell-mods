//! IP overlay for Splinter Cell Chaos Theory.
//!
//! An ASI plugin that shows the IP addresses on top of the game and joins a host
//! by a typed address. SplinterAPI does the hooking for it.

mod form;
mod info;
mod input;
mod redirect;
mod screen;
mod settings;

use splinter_api_sdk::{is_versus, load, Files};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};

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

fn versus() -> bool {
    static VERSUS: OnceLock<bool> = OnceLock::new();
    *VERSUS.get_or_init(is_versus)
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| {
        // also pins this DLL, which SplinterAPI and the worker thread need
        let files = Files::of(InitializeASI as *const ());
        // 1.0 has everything this mod uses
        let api = unsafe { load(&files, 0) };
        settings::load(files);
        settings::log(concat!("--- IP overlay ", env!("CARGO_PKG_VERSION"), " loaded"));
        let api = match api {
            Ok(api) => api,
            Err(message) => return settings::log(&message),
        };
        redirect::load_join_ip();
        redirect::load_local();
        let (Some(panel), Some(capture)) = (api.panel(), api.capture()) else {
            return settings::log("SplinterAPI cannot draw or capture the keyboard: see SplinterAPI.log");
        };
        let _ = screen::PANEL.set(panel);
        input::use_capture(capture);
        let heard = api.on_network(Some(redirect::on_send), Some(redirect::on_receive), Some(redirect::on_connect));
        if !(heard && api.on_map(redirect::on_map) && api.on_frame(screen::frame)) {
            settings::log("SplinterAPI refused a registration: see SplinterAPI.log");
        }
        if !versus() && !(api.on_bind(redirect::on_bind) && api.on_address(redirect::on_address)) {
            input::no_local_choice();
            redirect::set_unavailable();
            settings::log("the port and the adapter need SplinterAPI 1.24.0 or newer");
        }
    });
}
