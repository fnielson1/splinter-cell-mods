//! Lets mods hide an actor from the security cameras, turrets and laser beams.
//! They do not ask the guards' AI, so what hides an actor from a guard does not
//! hide it from them.
//!
//! The engine tells a camera or turret of each actor in view, and its only way of
//! taking one as a target is one function hooked here. For a hidden actor its own
//! function that forgets a target runs instead.
//!
//! A laser traces its beam and raises the alarm on a pawn it hits, unless the
//! other function hooked here says the laser does not affect that actor. The game
//! only ever says so of guards.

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

/// Start of a laser's test of whether an actor does not affect it.
const EXEMPT: &str = "56 8b 74 24 08 f6 46 2c 40 75 06 33 c0 5e c2 04 00 f6 81 0c 04 00 00 01";

static MODS: Callbacks<SightFn> = Callbacks::new();
type TargetFn = unsafe extern "thiscall" fn(*mut c_void, *const c_void);
static TAKE: AtomicUsize = AtomicUsize::new(0);
static FORGET: AtomicUsize = AtomicUsize::new(0);
type ExemptFn = unsafe extern "thiscall" fn(*mut c_void, *const c_void) -> u32;
static EXEMPTS: AtomicUsize = AtomicUsize::new(0);

pub extern "system" fn on_sight(callback: SightFn) -> bool {
    static HOOKED: OnceLock<bool> = OnceLock::new();
    // either can work without the other
    let hooked = *HOOKED.get_or_init(|| {
        let report = |what: &str, result: Result<(), String>| match result {
            Ok(()) => {
                log(&format!("sight hook: {what}"));
                true
            }
            Err(message) => {
                log(&format!("hiding from {what} is unavailable: {message}"));
                false
            }
        };
        let sensors = report("cameras and turrets", unsafe { hook_sensors() });
        let lasers = report("laser beams", unsafe { hook_lasers() });
        sensors || lasers
    });
    if hooked {
        MODS.add(callback);
    }
    hooked
}

unsafe fn hook_sensors() -> Result<(), String> {
    if is_versus() {
        return Err("Versus has other cameras".into());
    }
    let forget = signature::locate(FORGET_TARGET)?;
    let take = signature::locate(TAKE_TARGET)?;
    FORGET.store(forget as usize, Relaxed);
    let ok = hooks::create_at(take, take_target as *const (), &TAKE) && hooks::enable();
    ok.then_some(()).ok_or_else(|| "the hook failed".into())
}

unsafe fn hook_lasers() -> Result<(), String> {
    if is_versus() {
        return Err("Versus has other lasers".into());
    }
    let target = signature::locate(EXEMPT)?;
    let ok = hooks::create_at(target, exempt as *const (), &EXEMPTS) && hooks::enable();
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

unsafe extern "thiscall" fn exempt(laser: *mut c_void, actor: *const c_void) -> u32 {
    if hidden(actor) {
        return 1;
    }
    let function: ExemptFn = std::mem::transmute(EXEMPTS.load(Relaxed));
    function(laser, actor)
}
