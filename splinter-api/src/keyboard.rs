//! Hides the keyboard from the game while a mod captures it, by hooking both ways
//! the game can receive keys: window messages and DirectInput. Reading keys with
//! GetAsyncKeyState still works, which is how a mod takes its input. Keys a mod
//! sends are let through.

use crate::{hooks, input, lock, log};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYFIRST, WM_KEYLAST};

/// Whether each capture holds the keyboard.
static HOLDERS: Mutex<Vec<bool>> = Mutex::new(Vec::new());
/// Whether any does.
static BLOCK: AtomicBool = AtomicBool::new(false);
/// The message hooks are in place.
static HOOKED: AtomicBool = AtomicBool::new(false);

pub fn hooked() -> bool {
    HOOKED.load(Relaxed)
}

/// Returns a handle, counted from 1.
fn add(holders: &mut Vec<bool>) -> u32 {
    holders.push(false);
    holders.len() as u32
}

/// Sets one capture and returns whether the keyboard is now captured.
fn set(holders: &mut [bool], capture: u32, held: bool) -> bool {
    if let Some(holder) = (capture as usize).checked_sub(1).and_then(|i| holders.get_mut(i)) {
        *holder = held;
    }
    holders.contains(&true)
}

pub extern "system" fn capture_create() -> u32 {
    let id = add(&mut lock(&HOLDERS));
    hooks::requested();
    id
}

pub extern "system" fn capture_set(capture: u32, held: u8) {
    let mut holders = lock(&HOLDERS);
    BLOCK.store(set(&mut holders, capture, held != 0), Relaxed);
}

type PeekMessage = unsafe extern "system" fn(*mut MSG, *mut c_void, u32, u32, u32) -> i32;
type GetState = unsafe extern "system" fn(*mut c_void, u32, *mut u8) -> i32;
type GetData = unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> i32;

/// The ANSI and wide versions of each function are hooked separately, so each
/// needs its own place for the original.
macro_rules! blockers {
    ($peek:ident, $state:ident, $data:ident, $peek_orig:ident, $state_orig:ident, $data_orig:ident) => {
        static $peek_orig: AtomicUsize = AtomicUsize::new(0);
        static $state_orig: AtomicUsize = AtomicUsize::new(0);
        static $data_orig: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn $peek(msg: *mut MSG, window: *mut c_void, min: u32, max: u32, remove: u32) -> i32 {
            let f: PeekMessage = std::mem::transmute($peek_orig.load(Relaxed));
            let result = f(msg, window, min, max, remove);
            if result != 0 && (WM_KEYFIRST..=WM_KEYLAST).contains(&(*msg).message) {
                let from_a_mod = input::take_mark(&mut (*msg).lParam);
                if !from_a_mod && BLOCK.load(Relaxed) {
                    (*msg).message = 0;
                }
            }
            result
        }

        unsafe extern "system" fn $state(device: *mut c_void, size: u32, out: *mut u8) -> i32 {
            let f: GetState = std::mem::transmute($state_orig.load(Relaxed));
            let result = f(device, size, out);
            // 256 bytes is the keyboard's state
            if result >= 0 && size == 256 && BLOCK.load(Relaxed) {
                std::ptr::write_bytes(out, 0, 256);
            }
            result
        }

        unsafe extern "system" fn $data(device: *mut c_void, size: u32, out: *mut c_void, count: *mut u32, flags: u32) -> i32 {
            let f: GetData = std::mem::transmute($data_orig.load(Relaxed));
            let result = f(device, size, out, count, flags);
            // still read, so the keys do not pile up in the buffer
            if result >= 0 && !count.is_null() && BLOCK.load(Relaxed) {
                *count = 0;
            }
            result
        }
    };
}

blockers!(peek_a, state_a, data_a, PEEK_A, STATE_A, DATA_A);
blockers!(peek_w, state_w, data_w, PEEK_W, STATE_W, DATA_W);

/// Addresses of GetDeviceState and GetDeviceData, found by making a keyboard
/// device of our own.
unsafe fn device_functions(wide: bool) -> Option<(*mut c_void, *mut c_void)> {
    type Create = unsafe extern "system" fn(*mut c_void, u32, *const [u8; 16], *mut *mut c_void, *mut c_void) -> i32;
    type CreateDevice = unsafe extern "system" fn(*mut c_void, *const [u8; 16], *mut *mut c_void, *mut c_void) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    let method = |object: *mut c_void, index: usize| *(*(object as *const *const *mut c_void)).add(index);

    let mut iid = [0x30, 0x80, 0x79, 0xBF, 0x3A, 0x48, 0xA2, 0x4D, 0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00];
    iid[0] += wide as u8; // IDirectInput8A, or ...8W
    let keyboard = [0x61, 0x2B, 0x1D, 0x6F, 0xA0, 0xD5, 0xCF, 0x11, 0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00];

    let dll = LoadLibraryW(splinter_api_sdk::wide("dinput8.dll").as_ptr());
    let create: Create = std::mem::transmute(GetProcAddress(dll, c"DirectInput8Create".as_ptr().cast())?);
    let (mut input, mut device) = (std::ptr::null_mut(), std::ptr::null_mut());
    if create(GetModuleHandleW(std::ptr::null()), 0x0800, &iid, &mut input, std::ptr::null_mut()) < 0 {
        return None;
    }
    let create_device: CreateDevice = std::mem::transmute(method(input, 3));
    let found = (create_device(input, &keyboard, &mut device, std::ptr::null_mut()) >= 0).then(|| {
        let found = (method(device, 9), method(device, 10));
        let release: Release = std::mem::transmute(method(device, 2));
        release(device);
        found
    });
    let release: Release = std::mem::transmute(method(input, 2));
    release(input);
    found
}

pub unsafe fn install() {
    static INSTALLED: Once = Once::new();
    if lock(&HOLDERS).is_empty() {
        return;
    }
    INSTALLED.call_once(|| {
        let user32 = |name, hook: *const (), original| hooks::create_api("user32.dll", name, hook, original);
        let a = user32("PeekMessageA", peek_a as *const (), &PEEK_A);
        let w = user32("PeekMessageW", peek_w as *const (), &PEEK_W);
        let mut devices = Vec::new();
        for (wide, state, data, state_orig, data_orig) in [
            (false, state_a as *const (), data_a as *const (), &STATE_A, &DATA_A),
            (true, state_w as *const (), data_w as *const (), &STATE_W, &DATA_W),
        ] {
            if let Some((get_state, get_data)) = device_functions(wide) {
                // both versions may share one function, which is then hooked once
                if !devices.contains(&get_state) {
                    hooks::create_at(get_state, state, state_orig);
                    hooks::create_at(get_data, data, data_orig);
                    devices.push(get_state);
                }
            }
        }
        HOOKED.store(hooks::enable() && a && w, Relaxed);
        log(&format!("keyboard hooks: PeekMessage {a}/{w}, DirectInput devices {}", devices.len()));
    });
}

#[cfg(test)]
mod tests {
    use super::{add, set};

    #[test]
    fn stays_captured_until_every_holder_lets_go() {
        let mut holders = Vec::new();
        let (one, two) = (add(&mut holders), add(&mut holders));
        assert!(set(&mut holders, one, true));
        assert!(set(&mut holders, two, true));
        assert!(set(&mut holders, one, false), "the second still holds it");
        assert!(!set(&mut holders, two, false));
        assert!(!set(&mut holders, 0, true), "not a handle");
        assert!(!set(&mut holders, 9, true));
    }
}
