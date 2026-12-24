//! Direct3D hooks and drawing.
//!
//! Drawing uses only Clear() with a list of rectangles, so it needs no textures,
//! fonts or render states on the game's device.

use crate::hook::create_hook_at;
use crate::settings::{log, wide};
use crate::{input, lock, visible, DISPLAY};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Where the two Direct3D versions differ: names and vtable positions.
pub struct D3d {
    dll: &'static str,
    create: &'static [u8],
    create_device: usize,
    reset: usize,
    present: usize,
    clear: usize,
    set_viewport: usize,
    get_viewport: usize,
}

pub static D3D8: D3d = D3d {
    dll: "d3d8.dll", create: b"Direct3DCreate8\0",
    create_device: 15, reset: 14, present: 15, clear: 36, set_viewport: 40, get_viewport: 41,
};

pub static D3D9: D3d = D3d {
    dll: "d3d9.dll", create: b"Direct3DCreate9\0",
    create_device: 16, reset: 16, present: 17, clear: 43, set_viewport: 47, get_viewport: 48,
};

static API: std::sync::OnceLock<&'static D3d> = std::sync::OnceLock::new();
static ORIG_CREATE_DEVICE: AtomicUsize = AtomicUsize::new(0);
static ORIG_PRESENT: AtomicUsize = AtomicUsize::new(0);
static ORIG_RESET: AtomicUsize = AtomicUsize::new(0);
static SCREEN_W: AtomicU32 = AtomicU32::new(0);
static SCREEN_H: AtomicU32 = AtomicU32::new(0);

type Ptr = *const c_void;
type CreateDevice = unsafe extern "system" fn(*mut c_void, u32, u32, Ptr, u32, *mut u32, *mut *mut c_void) -> i32;
type Present = unsafe extern "system" fn(*mut c_void, Ptr, Ptr, Ptr, Ptr) -> i32;
type Reset = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type Clear = unsafe extern "system" fn(*mut c_void, u32, *const Rect, u32, u32, f32, u32) -> i32;
type ViewportFn = unsafe extern "system" fn(*mut c_void, *mut Viewport) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Viewport { x: u32, y: u32, w: u32, h: u32, min_z: f32, max_z: f32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect { x1: i32, y1: i32, x2: i32, y2: i32 }

/// Frames the game has presented, so the worker thread can tell when it stops.
pub static FRAMES: AtomicU32 = AtomicU32::new(0);

/// Entry of a COM object's vtable.
unsafe fn method(object: *mut c_void, index: usize) -> *mut usize {
    (*(object as *const *mut usize)).add(index)
}

unsafe fn hook_vtable(object: *mut c_void, index: usize, hook: *const (), original: &AtomicUsize) {
    let slot = method(object, index);
    if *slot == hook as usize {
        return;
    }
    original.store(*slot, Relaxed);
    let mut old = 0;
    if VirtualProtect(slot as Ptr, 4, PAGE_EXECUTE_READWRITE, &mut old) != 0 {
        *slot = hook as usize;
        VirtualProtect(slot as Ptr, 4, old, &mut old);
    }
}

type Create = unsafe extern "system" fn(u32) -> *mut c_void;
static ORIG_CREATE: AtomicUsize = AtomicUsize::new(0);

/// Hooks Direct3DCreate in the system's Direct3D. It is loaded and looked up by
/// full path, because the ASI loader in the game folder has the same file name.
///
/// # Safety
/// Must not be called under the loader lock.
pub unsafe fn hook_direct3d(api: &'static D3d) {
    let mut path = [0u16; 260];
    let len = GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) as usize;
    let path = format!("{}\\{}", String::from_utf16_lossy(&path[..len]), api.dll);
    let real = LoadLibraryW(wide(path).as_ptr());
    let create = (!real.is_null()).then(|| GetProcAddress(real, api.create.as_ptr())).flatten();
    let Some(create) = create else {
        log(&format!("cannot find Direct3D in {}", api.dll));
        return;
    };
    let _ = API.set(api);
    create_hook_at(create as *mut c_void, hook_create as *const (), &ORIG_CREATE);
    if let Err(status) = minhook::MinHook::enable_all_hooks() {
        log(&format!("cannot enable the Direct3D hook: {status}"));
    }
}

/// Creates the object and hooks its CreateDevice.
unsafe extern "system" fn hook_create(sdk: u32) -> *mut c_void {
    crate::start();
    let create: Create = std::mem::transmute(ORIG_CREATE.load(Relaxed));
    let d3d = create(sdk);
    if let Some(api) = API.get() {
        if !d3d.is_null() {
            hook_vtable(d3d, api.create_device, hook_create_device as *const (), &ORIG_CREATE_DEVICE);
        }
    }
    d3d
}

/// The first two fields of D3DPRESENT_PARAMETERS are the back buffer size,
/// which the runtime fills in when the game passes zero.
unsafe fn note_size(params: *const u32) {
    if !params.is_null() && *params != 0 && *params.add(1) != 0 {
        SCREEN_W.store(*params, Relaxed);
        SCREEN_H.store(*params.add(1), Relaxed);
    }
}

unsafe extern "system" fn hook_create_device(d3d: *mut c_void, adapter: u32, kind: u32, focus: Ptr, flags: u32, params: *mut u32, out: *mut *mut c_void) -> i32 {
    let original: CreateDevice = std::mem::transmute(ORIG_CREATE_DEVICE.load(Relaxed));
    let result = original(d3d, adapter, kind, focus, flags, params, out);
    log(&format!("CreateDevice -> 0x{:08X}", result as u32));
    if let Some(api) = API.get() {
        if result >= 0 && !out.is_null() && !(*out).is_null() {
            note_size(params);
            hook_vtable(*out, api.present, hook_present as *const (), &ORIG_PRESENT);
            hook_vtable(*out, api.reset, hook_reset as *const (), &ORIG_RESET);
        }
    }
    result
}

unsafe extern "system" fn hook_present(device: *mut c_void, src: Ptr, dst: Ptr, window: Ptr, dirty: Ptr) -> i32 {
    FRAMES.fetch_add(1, Relaxed);
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Relaxed) {
        log(&format!("drawing, back buffer {}x{}", SCREEN_W.load(Relaxed), SCREEN_H.load(Relaxed)));
    }
    if let Some(api) = API.get() {
        draw(api, device);
    }
    let original: Present = std::mem::transmute(ORIG_PRESENT.load(Relaxed));
    original(device, src, dst, window, dirty)
}

unsafe extern "system" fn hook_reset(device: *mut c_void, params: *mut u32) -> i32 {
    let original: Reset = std::mem::transmute(ORIG_RESET.load(Relaxed));
    let result = original(device, params);
    if result >= 0 {
        note_size(params);
    }
    result
}

struct Frame {
    built: Option<(u32, u32, bool, u32, u32)>, // what the rectangles were made from
    background: Rect,
    text: Vec<Rect>,
}

static FRAME: Mutex<Frame> = Mutex::new(Frame {
    built: None,
    background: Rect { x1: 0, y1: 0, x2: 0, y2: 0 },
    text: Vec::new(),
});

/// Renders the lines with GDI and converts the lit pixels into horizontal runs.
unsafe fn build_rects(lines: &[String], screen_w: i32, screen_h: i32, frame: &mut Frame) {
    frame.text.clear();
    let font_h = (screen_h / 48).max(14);
    let dc = CreateCompatibleDC(null_mut());
    let font = CreateFontW(-font_h, 0, 0, 0, FW_BOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, NONANTIALIASED_QUALITY as u32, 0, wide("Consolas").as_ptr());
    let old_font = SelectObject(dc, font as _);
    let (line_h, pad) = (font_h + 3, font_h / 2);
    let lines: Vec<Vec<u16>> = lines.iter().map(|l| l.encode_utf16().collect()).collect();
    let widest = lines.iter().map(|l| {
        let mut size = std::mem::zeroed();
        GetTextExtentPoint32W(dc, l.as_ptr(), l.len() as i32, &mut size);
        size.cx
    });
    let w = widest.max().unwrap_or(0).min(screen_w - 4 * pad);
    let h = (line_h * lines.len() as i32).min(screen_h - 4 * pad);

    if w > 0 && h > 0 {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut c_void = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() {
            let old_bitmap = SelectObject(dc, bitmap as _);
            SetTextColor(dc, 0x00FF_FFFF);
            SetBkColor(dc, 0);
            for (i, l) in lines.iter().enumerate() {
                TextOutW(dc, 0, i as i32 * line_h, l.as_ptr(), l.len() as i32);
            }
            GdiFlush();
            let (left, top) = (screen_w - w - 2 * pad, pad); // top-right corner
            frame.background = Rect { x1: left - pad, y1: top - pad / 2, x2: left + w + pad, y2: top + h + pad / 2 };
            let pixels = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
            for (y, row) in pixels.chunks_exact(w as usize).enumerate() {
                let mut x = 0;
                while x < row.len() {
                    let start = x;
                    while x < row.len() && row[x] & 0xFF != 0 {
                        x += 1;
                    }
                    if x > start {
                        let y = top + y as i32;
                        frame.text.push(Rect { x1: left + start as i32, y1: y, x2: left + x as i32, y2: y + 1 });
                    } else {
                        x += 1;
                    }
                }
            }
            SelectObject(dc, old_bitmap);
            DeleteObject(bitmap as _);
        }
    }
    SelectObject(dc, old_font);
    DeleteObject(font as _);
    DeleteDC(dc);
}

unsafe fn draw(api: &D3d, device: *mut c_void) {
    let mut owner = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
    input::poll(owner == GetCurrentProcessId());
    if !visible() {
        return;
    }

    let (screen_w, screen_h) = (SCREEN_W.load(Relaxed), SCREEN_H.load(Relaxed));
    let mut frame = lock(&FRAME);
    {
        let display = lock(&DISPLAY);
        let revision = input::REVISION.load(Relaxed);
        let in_mission = crate::IN_MISSION.load(Relaxed);
        let wanted = Some((display.version, revision, in_mission, screen_w, screen_h));
        if frame.built != wanted {
            frame.built = wanted;
            let mut lines = display.lines.clone();
            lines.extend(input::prompt());
            build_rects(&lines, screen_w as i32, screen_h as i32, &mut frame);
        }
    }
    if frame.text.is_empty() {
        return;
    }

    let get: ViewportFn = std::mem::transmute(*method(device, api.get_viewport));
    let set: ViewportFn = std::mem::transmute(*method(device, api.set_viewport));
    let clear: Clear = std::mem::transmute(*method(device, api.clear));
    let mut old = Viewport::default();
    let mut full = Viewport { x: 0, y: 0, w: screen_w, h: screen_h, min_z: 0.0, max_z: 1.0 };
    // GetViewport fails on "pure" devices; then the current viewport is left alone.
    let restore = get(device, &mut old) >= 0;
    if restore {
        set(device, &mut full);
    }
    const TARGET: u32 = 1;
    clear(device, 1, &frame.background, TARGET, 0xFF10_1418, 1.0, 0);
    clear(device, frame.text.len() as u32, frame.text.as_ptr(), TARGET, 0xFF80_FF80, 1.0, 0);
    if restore {
        set(device, &mut old);
    }
}
