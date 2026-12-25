//! What happens once per frame: keys are read and the box is brought up to date.

use crate::{info, input, lock, visible, DISPLAY, IN_MISSION};
use splinter_api_sdk::Panel;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub static PANEL: OnceLock<Panel> = OnceLock::new();

/// Frames the game has presented, so the worker thread can tell when it stops.
pub static FRAMES: AtomicU32 = AtomicU32::new(0);

/// What the box shows was made from; `None` while it is hidden.
type Shown = Option<(u32, u32, bool)>;
static SHOWN: Mutex<Shown> = Mutex::new(None);

pub extern "system" fn frame() {
    FRAMES.fetch_add(1, Relaxed);
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(info::run);
    });
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
    input::poll(owner == unsafe { GetCurrentProcessId() });

    let Some(panel) = PANEL.get() else { return };
    let visible = visible(); // before locking: it asks whether the field is open
    let display = lock(&DISPLAY);
    let wanted = visible.then(|| (display.version, input::REVISION.load(Relaxed), IN_MISSION.load(Relaxed)));
    let mut shown = lock(&SHOWN);
    if *shown == wanted {
        return;
    }
    *shown = wanted;
    let mut lines = Vec::new();
    // nothing until the addresses have been collected
    if wanted.is_some() {
        lines.clone_from(&display.lines);
        lines.extend(input::prompt());
    }
    panel.set(&lines);
}
