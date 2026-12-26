//! Lets mods hide an actor from the security cameras and turrets, which are the
//! game's sensors. They do not ask the guards' AI, so what hides an actor from a
//! guard does not hide it from them.
//!
//! The engine tells a sensor of each actor in view, and the sensor's only way of
//! taking one as a target is the function hooked here. For a hidden actor the
//! sensor's own function that forgets a target runs instead.

use crate::{hooks, log, Callbacks};
use splinter_api_sdk::{is_versus, signature, SightFn};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// Start of the sensor's function that takes an actor as a target.
const TAKE_TARGET: &str = "55 8b ec 83 e4 f8 83 ec 14 53 8b d9 8b 8b 90 04 00 00 56 8d b3 8c 04 00 00";

/// The whole of the one that forgets a target. The call offset is `??`.
const FORGET_TARGET: &str = "56 8b f1 8d 44 24 08 50 8d 8e 8c 04 00 00 e8 ?? ?? ?? ?? 8b 86 90 04 00 00 \
    85 c0 75 ?? 8b 16 8b ce ff 92 ec 02 00 00 89 86 88 04 00 00 5e c2 04 00";

static MODS: Callbacks<SightFn> = Callbacks::new();
type TargetFn = unsafe extern "thiscall" fn(*mut c_void, *const c_void);
static TAKE: AtomicUsize = AtomicUsize::new(0);
static FORGET: AtomicUsize = AtomicUsize::new(0);

pub extern "system" fn on_sight(callback: SightFn) -> bool {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    let hooked = *HOOKED.get_or_init(|| match unsafe { hook() } {
        Ok(()) => {
            log("sight hook: cameras and turrets");
            true
        }
        Err(message) => {
            log(&format!("hiding from cameras and turrets is unavailable: {message}"));
            false
        }
    });
    if hooked {
        MODS.add(callback);
    }
    hooked
}

unsafe fn hook() -> Result<(), String> {
    if is_versus() {
        return Err("Versus has other cameras".into());
    }
    let forget = signature::locate(FORGET_TARGET)?;
    let take = signature::locate(TAKE_TARGET)?;
    FORGET.store(forget as usize, Relaxed);
    let ok = hooks::create_at(take, take_target as *const (), &TAKE) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

fn hidden(actor: *const c_void) -> bool {
    MODS.all().iter().any(|callback| callback(actor) != 0)
}

unsafe extern "thiscall" fn take_target(sensor: *mut c_void, actor: *const c_void) {
    let address = if hidden(actor) { &FORGET } else { &TAKE };
    let function: TargetFn = std::mem::transmute(address.load(Relaxed));
    function(sensor, actor)
}
