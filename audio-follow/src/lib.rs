//! Moves the game's sound to Windows' default output when that changes,
//! without a restart. It needs DSOAL, whose OpenAL Soft (`dsoal-aldrv.dll`,
//! 1.22 or later) can move an open device. It does not need SplinterAPI.
//!
//! OpenAL Soft keeps to the device it opened, so the devices DSOAL opens are
//! noted here, and each is reopened on the new default.
//!
//! `build.ps1` builds it.

use minhook::MinHook;
use splinter_api_sdk::{wide, Files};
use std::ffi::{c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, Once, OnceLock};
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

static FILES: OnceLock<Files> = OnceLock::new();

fn log(message: &str) {
    if let Some(files) = FILES.get() {
        files.log(message);
    }
}

type Open = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type Close = unsafe extern "C" fn(*mut c_void) -> u8;
type CreateContext = unsafe extern "C" fn(*mut c_void, *const i32) -> *mut c_void;
type GetProc = unsafe extern "C" fn(*mut c_void, *const u8) -> *const c_void;
type Reopen = unsafe extern "C" fn(*mut c_void, *const c_char, *const i32) -> u8;

static OPEN: AtomicUsize = AtomicUsize::new(0);
static CLOSE: AtomicUsize = AtomicUsize::new(0);
static CREATE_CONTEXT: AtomicUsize = AtomicUsize::new(0);
static GET_PROC: AtomicUsize = AtomicUsize::new(0);

/// An open device, and what its context was asked for, ending in 0.
struct Device {
    handle: usize,
    attributes: Vec<i32>,
}

static DEVICES: Mutex<Vec<Device>> = Mutex::new(Vec::new());

fn devices() -> MutexGuard<'static, Vec<Device>> {
    DEVICES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

unsafe extern "C" fn open(name: *const c_char) -> *mut c_void {
    let original: Open = std::mem::transmute(OPEN.load(Relaxed));
    let device = original(name);
    if !device.is_null() {
        devices().push(Device { handle: device as usize, attributes: Vec::new() });
        log(&format!("a device was opened: {device:p}"));
    }
    device
}

unsafe extern "C" fn close(device: *mut c_void) -> u8 {
    // forgotten first, and the lock waits for a move that is under way
    devices().retain(|d| d.handle != device as usize);
    let original: Close = std::mem::transmute(CLOSE.load(Relaxed));
    original(device)
}

/// The pairs of a context's attribute list, with the 0 that ends it.
unsafe fn copied(list: *const i32) -> Vec<i32> {
    if list.is_null() {
        return Vec::new();
    }
    let mut len = 0;
    while *list.add(len) != 0 {
        len += 2;
    }
    std::slice::from_raw_parts(list, len + 1).to_vec()
}

unsafe extern "C" fn create_context(device: *mut c_void, attributes: *const i32) -> *mut c_void {
    let original: CreateContext = std::mem::transmute(CREATE_CONTEXT.load(Relaxed));
    let context = original(device, attributes);
    if !context.is_null() {
        if let Some(known) = devices().iter_mut().find(|d| d.handle == device as usize) {
            known.attributes = copied(attributes);
        }
    }
    context
}

/// Hooks DSOAL's OpenAL Soft. It is loaded here, ahead of DSOAL, so that no
/// device is opened unseen.
unsafe fn hook() -> Result<(), String> {
    // DSOAL is next to the game
    let game = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = game.with_file_name("dsoal-aldrv.dll");
    let library = LoadLibraryW(wide(&*path.to_string_lossy()).as_ptr());
    if library.is_null() {
        return Err("no dsoal-aldrv.dll: this needs DSOAL".into());
    }
    let find = |name: &str| {
        GetProcAddress(library, name.as_ptr())
            .map(|f| f as *mut c_void)
            .ok_or_else(|| format!("no {} in dsoal-aldrv.dll", name.trim_end_matches('\0')))
    };
    let at = |target: *mut c_void, hook: *const (), original: &AtomicUsize| {
        MinHook::create_hook(target, hook as *mut c_void)
            .map(|f| original.store(f as usize, Relaxed))
            .map_err(|status| format!("cannot hook: {status}"))
    };
    GET_PROC.store(find("alcGetProcAddress\0")? as usize, Relaxed);
    at(find("alcOpenDevice\0")?, open as *const (), &OPEN)?;
    at(find("alcCloseDevice\0")?, close as *const (), &CLOSE)?;
    at(find("alcCreateContext\0")?, create_context as *const (), &CREATE_CONTEXT)?;
    MinHook::enable_all_hooks().map_err(|status| format!("cannot enable the hooks: {status}"))
}

/// Entry of a COM object's vtable.
unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    *(*(object as *const *const *const c_void)).add(index)
}

unsafe fn release(object: *mut c_void) {
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(object, 2));
    release(object);
}

/// The Windows list of sound devices.
unsafe fn enumerator() -> Option<*mut c_void> {
    let class = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
    let interface = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
    let mut found = null_mut();
    let made = CoCreateInstance(&class, null_mut(), CLSCTX_ALL, &interface, &mut found);
    (made >= 0).then_some(found)
}

/// Which output is the default, or None when there is none.
unsafe fn default_output(enumerator: *mut c_void) -> Option<String> {
    type Default = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
    type Id = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32;
    let get: Default = std::mem::transmute(method(enumerator, 4));
    let mut device = null_mut();
    // eRender, eConsole
    if get(enumerator, 0, 0, &mut device) < 0 {
        return None;
    }
    let id: Id = std::mem::transmute(method(device, 5));
    let mut text = null_mut();
    let found = (id(device, &mut text) >= 0).then(|| {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
    });
    CoTaskMemFree(text.cast());
    release(device);
    found
}

/// Reopens every device on the default output.
unsafe fn follow() {
    let get_proc: GetProc = std::mem::transmute(GET_PROC.load(Relaxed));
    for device in devices().iter() {
        let handle = device.handle as *mut c_void;
        let found = get_proc(handle, b"alcReopenDeviceSOFT\0".as_ptr());
        if found.is_null() {
            log("this OpenAL Soft cannot move a device");
            return;
        }
        let reopen: Reopen = std::mem::transmute(found);
        let attributes = if device.attributes.is_empty() { null() } else { device.attributes.as_ptr() };
        let moved = reopen(handle, null(), attributes) != 0;
        log(&format!("{handle:p}: {}", if moved { "moved" } else { "could not be moved" }));
    }
}

fn watch() {
    unsafe {
        CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
        let Some(enumerator) = enumerator() else { return log("Windows' sound devices cannot be asked") };
        let mut last = default_output(enumerator);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = default_output(enumerator);
            if now.is_some() && now != last {
                log("the default output changed");
                follow();
                last = now;
            }
        }
    }
}

/// Called by the ASI loader after it has loaded this file.
#[no_mangle]
pub extern "system" fn InitializeASI() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let files = FILES.get_or_init(|| Files::of(InitializeASI as *const ()));
        files.log("--- AudioFollow");
        match unsafe { hook() } {
            Ok(()) => {
                std::thread::spawn(watch);
            }
            Err(message) => files.log(&message),
        }
    });
}
