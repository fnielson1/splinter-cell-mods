//! Direct3D hooks and drawing.
//!
//! Drawing uses only Clear() with a list of rectangles, so it needs no textures,
//! fonts or render states on the game's device.

use crate::{hooks, list_bar, lock, log, Callbacks};
use splinter_api_sdk::{is_versus, wide, DeviceFn, FrameFn};
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Mutex, Once};
use std::time::Duration;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

mod screenshot;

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
/// Must not be called under the loader lock.
pub fn hook_direct3d() {
    static HOOKED: Once = Once::new();
    HOOKED.call_once(|| unsafe {
        let api = if is_versus() { &D3D8 } else { &D3D9 };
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
        if hooks::create_at(create as *mut c_void, hook_create as *const (), &ORIG_CREATE) && hooks::enable() {
            log(&format!("drawing hooks: {}", api.dll));
        }
    });
}

/// Creates the object and hooks its CreateDevice.
unsafe extern "system" fn hook_create(sdk: u32) -> *mut c_void {
    hooks::game_started();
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

/// A device that takes the whole screen also takes the focus and the pointer,
/// so a background copy asks for a window instead. Direct3D 9 only.
unsafe fn keep_windowed(params: *mut u32) {
    // D3DPRESENT_PARAMETERS
    const WINDOWED: usize = 8;
    const REFRESH_RATE: usize = 12;
    let direct3d9 = API.get().is_some_and(|api| api.dll == D3D9.dll);
    if direct3d9 && crate::remote::background() && !params.is_null() && *params.add(WINDOWED) == 0 {
        log(&format!("kept in a window: {}x{} was asked for in full screen", *params, *params.add(1)));
        *params.add(WINDOWED) = 1;
        *params.add(REFRESH_RATE) = 0;
    }
}

unsafe extern "system" fn hook_create_device(d3d: *mut c_void, adapter: u32, kind: u32, focus: Ptr, flags: u32, params: *mut u32, out: *mut *mut c_void) -> i32 {
    let original: CreateDevice = std::mem::transmute(ORIG_CREATE_DEVICE.load(Relaxed));
    keep_windowed(params);
    let result = original(d3d, adapter, kind, focus, flags, params, out);
    WINDOW.store(focus as usize, Relaxed);
    log(&format!("CreateDevice -> 0x{:08X}", result as u32));
    if let Some(api) = API.get() {
        if result >= 0 && !out.is_null() && !(*out).is_null() {
            note_size(params);
            hook_vtable(*out, api.present, hook_present as *const (), &ORIG_PRESENT);
            hook_vtable(*out, api.reset, hook_reset as *const (), &ORIG_RESET);
            crate::textures::device_created(*out);
            for callback in DEVICE_CALLBACKS.all() {
                callback(*out);
            }
        }
    }
    result
}

unsafe extern "system" fn hook_present(device: *mut c_void, src: Ptr, dst: Ptr, window: Ptr, dirty: Ptr) -> i32 {
    FRAMES.fetch_add(1, Relaxed);
    // mods update their panels here, so this comes before drawing them
    for callback in FRAME_CALLBACKS.all() {
        callback();
    }
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Relaxed) {
        log(&format!("drawing, back buffer {}x{}", SCREEN_W.load(Relaxed), SCREEN_H.load(Relaxed)));
    }
    if let Some(api) = API.get() {
        draw(api, device);
    }
    if !window.is_null() {
        WINDOW.store(window as usize, Relaxed);
    }
    crate::textures::frame();
    take_screenshot(device);
    let original: Present = std::mem::transmute(ORIG_PRESENT.load(Relaxed));
    original(device, src, dst, window, dirty)
}

unsafe extern "system" fn hook_reset(device: *mut c_void, params: *mut u32) -> i32 {
    let original: Reset = std::mem::transmute(ORIG_RESET.load(Relaxed));
    keep_windowed(params);
    let result = original(device, params);
    if result >= 0 {
        note_size(params);
    }
    result
}

static WINDOW: AtomicUsize = AtomicUsize::new(0);

/// The back buffer's size.
pub fn size() -> (u32, u32) {
    (SCREEN_W.load(Relaxed), SCREEN_H.load(Relaxed))
}

/// The game's window, or 0 before there is one.
pub fn window() -> usize {
    WINDOW.load(Relaxed)
}

/// A screenshot wanted from the render thread, and where to answer.
type Shot = (PathBuf, SyncSender<Result<(), String>>);
static SHOT: Mutex<Option<Shot>> = Mutex::new(None);

/// Saves the next frame drawn as a BMP file. Direct3D 9 only.
pub fn screenshot(path: PathBuf) -> Result<(), String> {
    let (done, wait) = sync_channel(1);
    *lock(&SHOT) = Some((path, done));
    wait.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| {
        lock(&SHOT).take();
        Err("the game drew no frame in 5 s".into())
    })
}

unsafe fn take_screenshot(device: *mut c_void) {
    let Some((path, done)) = lock(&SHOT).take() else { return };
    let saved = screenshot::read(device).and_then(|(w, h, pixels)| {
        std::fs::write(&path, screenshot::bmp(w, h, &pixels)).map_err(|e| format!("cannot write the file: {e}"))
    });
    let _ = done.send(saved);
}

static DEVICE_CALLBACKS: Callbacks<DeviceFn> = Callbacks::new();

pub extern "system" fn on_device(callback: DeviceFn) -> bool {
    if is_versus() {
        return false;
    }
    DEVICE_CALLBACKS.add(callback);
    hooks::requested();
    true
}

static FRAME_CALLBACKS: Callbacks<FrameFn> = Callbacks::new();
static FRAMES: AtomicU32 = AtomicU32::new(0);

/// How many frames have been drawn since the first mod asked to be told of them.
pub fn frames() -> u32 {
    FRAMES.load(Relaxed)
}

pub extern "system" fn on_frame(callback: FrameFn) -> bool {
    FRAME_CALLBACKS.add(callback);
    hooks::requested();
    true
}

/// What a panel shows.
#[derive(Default)]
struct Text {
    lines: Vec<String>,
    version: u32, // bumps when lines change
}

static PANELS: Mutex<Vec<Text>> = Mutex::new(Vec::new());

/// Returns a handle, counted from 1.
pub extern "system" fn panel_create() -> u32 {
    let id = {
        let mut panels = lock(&PANELS);
        panels.push(Text::default());
        panels.len() as u32
    };
    hooks::requested();
    id
}

/// # Safety
/// `text` must point to `len` UTF-16 units, or `len` be zero.
pub unsafe extern "system" fn panel_set(panel: u32, text: *const u16, len: usize) {
    let text = if len == 0 { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(text, len)) };
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let mut panels = lock(&PANELS);
    if let Some(shown) = (panel as usize).checked_sub(1).and_then(|i| panels.get_mut(i)) {
        if shown.lines != lines {
            shown.lines = lines;
            shown.version = shown.version.wrapping_add(1);
        }
    }
}

/// One panel's rectangles.
struct Box2d {
    background: Rect,
    text: Vec<Rect>,
}

struct Frame {
    built: Option<(Vec<u32>, u32, u32)>, // what the rectangles were made from
    boxes: Vec<Box2d>,
}

/// Rectangles a mod has drawn over the game.
static MARKS: Mutex<Vec<Rect>> = Mutex::new(Vec::new());
/// The most of them.
const MOST_MARKS: usize = 1024;

/// # Safety
/// `rects` must point to `count` rectangles as left, top, right and bottom, or
/// `count` be zero.
pub unsafe extern "system" fn marks(rects: *const [i32; 4], count: usize) {
    let given = if count == 0 || rects.is_null() { &[] } else { std::slice::from_raw_parts(rects, count.min(MOST_MARKS)) };
    let (w, h) = (SCREEN_W.load(Relaxed) as i32, SCREEN_H.load(Relaxed) as i32);
    *lock(&MARKS) = given
        .iter()
        .map(|&[x1, y1, x2, y2]| Rect { x1: x1.clamp(0, w), y1: y1.clamp(0, h), x2: x2.clamp(0, w), y2: y2.clamp(0, h) })
        .filter(|r| r.x2 > r.x1 && r.y2 > r.y1)
        .collect();
    hooks::requested();
}

static FRAME: Mutex<Frame> = Mutex::new(Frame { built: None, boxes: Vec::new() });

/// Where the box around `w` by `h` of text goes: in the top-right corner, below
/// `above` if there is a box there already. Returns the text's position too.
fn place(screen_w: i32, pad: i32, w: i32, h: i32, above: Option<Rect>) -> (i32, i32, Rect) {
    let left = screen_w - w - 2 * pad;
    let top = above.map_or(pad, |r| r.y2 + pad / 2 + pad / 2);
    let background = Rect { x1: left - pad, y1: top - pad / 2, x2: left + w + pad, y2: top + h + pad / 2 };
    (left, top, background)
}

/// Renders the lines with GDI and converts the lit pixels into horizontal runs.
unsafe fn build_box(lines: &[String], screen_w: i32, screen_h: i32, above: Option<Rect>) -> Option<Box2d> {
    let mut built = None;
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
            let (left, top, background) = place(screen_w, pad, w, h, above);
            let mut text = Vec::new();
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
                        text.push(Rect { x1: left + start as i32, y1: y, x2: left + x as i32, y2: y + 1 });
                    } else {
                        x += 1;
                    }
                }
            }
            built = Some(Box2d { background, text });
            SelectObject(dc, old_bitmap);
            DeleteObject(bitmap as _);
        }
    }
    SelectObject(dc, old_font);
    DeleteObject(font as _);
    DeleteDC(dc);
    built
}

unsafe fn draw(api: &D3d, device: *mut c_void) {
    let (screen_w, screen_h) = (SCREEN_W.load(Relaxed), SCREEN_H.load(Relaxed));
    let mut frame = lock(&FRAME);
    {
        let panels = lock(&PANELS);
        let wanted = Some((panels.iter().map(|p| p.version).collect(), screen_w, screen_h));
        if frame.built != wanted {
            frame.built = wanted;
            frame.boxes.clear();
            for panel in panels.iter().filter(|p| !p.lines.is_empty()) {
                let above = frame.boxes.last().map(|b| b.background);
                frame.boxes.extend(build_box(&panel.lines, screen_w as i32, screen_h as i32, above));
            }
        }
    }
    let bar = list_bar::frame(screen_w as i32, screen_h as i32);
    if bar.is_none() && frame.boxes.iter().all(|b| b.text.is_empty()) && lock(&MARKS).is_empty() {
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
    for b in frame.boxes.iter().filter(|b| !b.text.is_empty()) {
        clear(device, 1, &b.background, TARGET, 0xFF10_1418, 1.0, 0);
        clear(device, b.text.len() as u32, b.text.as_ptr(), TARGET, 0xFF80_FF80, 1.0, 0);
    }
    if let Some((track, thumb)) = bar {
        // in the greens of the pop-up's frame
        for ([x1, y1, x2, y2], colour) in [(track, 0xFF2C_3C2C), (thumb, 0xFFB4_E0A0)] {
            clear(device, 1, &Rect { x1, y1, x2, y2 }, TARGET, colour, 1.0, 0);
        }
    }
    let marks = lock(&MARKS);
    if !marks.is_empty() {
        clear(device, marks.len() as u32, marks.as_ptr(), TARGET, 0xFFFF_D030, 1.0, 0);
    }
    if restore {
        set(device, &mut old);
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_second_panel_goes_below_the_first_at_the_right_edge() {
        let (left, top, first) = place(1000, 8, 100, 40, None);
        assert_eq!((left, top), (884, 8));
        assert_eq!((first.x2, first.y1, first.y2), (992, 4, 52));
        let (_, top, second) = place(1000, 8, 200, 20, Some(first));
        assert!(second.y1 > first.y2, "no overlap");
        assert_eq!((top, second.x2), (60, 992));
    }
}
