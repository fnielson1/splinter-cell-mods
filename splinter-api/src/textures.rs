//! Gives mods the textures the game loads. Their creation is noted, and their
//! content read once the game has stopped creating them for a while, which is
//! when a level has finished loading and filled them.

use crate::{hooks, lock, log, Callbacks};
use splinter_api_sdk::{is_versus, TextureFn, TextureInfo};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

static MODS: Callbacks<TextureFn> = Callbacks::new();

/// How long after the last new texture the reading starts.
const QUIET: Duration = Duration::from_secs(3);
/// How long one frame spends giving textures, so the game keeps running.
const PER_FRAME: Duration = Duration::from_millis(8);

// vtable positions in IDirect3DDevice9 and IDirect3DTexture9
const CREATE_TEXTURE: usize = 23;
const ADD_REF: usize = 1;
const RELEASE: usize = 2;
const LEVEL_COUNT: usize = 13;
const LOCK_RECT: usize = 19;
const UNLOCK_RECT: usize = 20;

const RENDER_TARGET: u32 = 0x1;
const DEPTH_STENCIL: u32 = 0x2;
/// Rewritten as the game runs, such as video.
const DYNAMIC: u32 = 0x200;
const MANAGED: u32 = 1;
const READ_ONLY: u32 = 0x10;

struct Waiting {
    texture: usize,
    width: u32,
    height: u32,
    format: u32,
}

#[derive(Default)]
struct State {
    waiting: Vec<Waiting>,
    created: Option<Instant>,
    given: u32,
    unreadable: u32,
    formats: BTreeMap<String, u32>,
    largest: (u32, u32),
}

static STATE: Mutex<State> = Mutex::new(State {
    waiting: Vec::new(),
    created: None,
    given: 0,
    unreadable: 0,
    formats: BTreeMap::new(),
    largest: (0, 0),
});

pub extern "system" fn on_texture(callback: TextureFn) -> bool {
    if is_versus() {
        return false;
    }
    MODS.add(callback);
    hooks::requested();
    true
}

type CreateTexture = unsafe extern "system" fn(*mut c_void, u32, u32, u32, u32, u32, u32, *mut *mut c_void, *mut c_void) -> i32;
type Count = unsafe extern "system" fn(*mut c_void) -> u32;
type Lock = unsafe extern "system" fn(*mut c_void, u32, *mut Locked, *const c_void, u32) -> i32;
type Unlock = unsafe extern "system" fn(*mut c_void, u32) -> i32;

#[repr(C)]
struct Locked {
    pitch: i32,
    bits: *const u8,
}

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

unsafe fn method(object: *mut c_void, index: usize) -> usize {
    *(*(object as *const *const usize)).add(index)
}

/// Called with each device; hooks its CreateTexture if a mod wants textures.
pub unsafe fn device_created(device: *mut c_void) {
    static INSTALLED: Once = Once::new();
    if !MODS.any() {
        return;
    }
    // the function, not the vtable slot, so that another hook cannot loop with it
    INSTALLED.call_once(|| {
        let target = method(device, CREATE_TEXTURE) as *mut c_void;
        if hooks::create_at(target, create_texture as *const (), &ORIGINAL) && hooks::enable() {
            log("texture hook installed");
        }
    });
}

unsafe extern "system" fn create_texture(device: *mut c_void, width: u32, height: u32, levels: u32, usage: u32, format: u32, pool: u32, out: *mut *mut c_void, shared: *mut c_void) -> i32 {
    let original: CreateTexture = std::mem::transmute(ORIGINAL.load(Relaxed));
    let result = original(device, width, height, levels, usage, format, pool, out, shared);
    if result >= 0 && usage & (RENDER_TARGET | DEPTH_STENCIL | DYNAMIC) == 0 && !out.is_null() && !(*out).is_null() {
        let mut state = lock(&STATE);
        state.created = Some(Instant::now());
        if pool == MANAGED {
            let add_ref: Count = std::mem::transmute(method(*out, ADD_REF));
            add_ref(*out); // kept until it has been read
            state.waiting.push(Waiting { texture: *out as usize, width, height, format });
        } else {
            state.unreadable += 1;
        }
    }
    result
}

/// How a D3DFORMAT is called: the four letters of a compressed one, or its number.
fn format_name(format: u32) -> String {
    let letters = format.to_le_bytes();
    if letters.iter().all(u8::is_ascii_alphanumeric) {
        String::from_utf8_lossy(&letters).into_owned()
    } else {
        format.to_string()
    }
}

/// Rows of the locked memory: compressed formats have one for every four lines.
fn rows(format: u32, height: u32) -> u32 {
    if format.to_le_bytes().starts_with(b"DXT") {
        height.div_ceil(4).max(1)
    } else {
        height
    }
}

/// Gives the mods some of the waiting textures, then tells them when none are
/// left. Runs on the game's thread, once a frame.
pub fn frame() {
    if !MODS.any() {
        return;
    }
    let started = Instant::now();
    while started.elapsed() < PER_FRAME {
        let next = {
            let mut state = lock(&STATE);
            if state.created.is_none_or(|at| at.elapsed() < QUIET) {
                return;
            }
            state.waiting.pop()
        };
        let Some(next) = next else { return finished() };
        let read = unsafe { give(&next) };
        let mut state = lock(&STATE);
        if read {
            state.given += 1;
            if next.width * next.height > state.largest.0 * state.largest.1 {
                state.largest = (next.width, next.height);
            }
            *state.formats.entry(format_name(next.format)).or_default() += 1;
        } else {
            state.unreadable += 1;
        }
    }
}

/// Whether the texture could be read. It is let go of either way.
unsafe fn give(waiting: &Waiting) -> bool {
    let texture = waiting.texture as *mut c_void;
    let lock_rect: Lock = std::mem::transmute(method(texture, LOCK_RECT));
    let unlock_rect: Unlock = std::mem::transmute(method(texture, UNLOCK_RECT));
    let release: Count = std::mem::transmute(method(texture, RELEASE));
    let mut locked = Locked { pitch: 0, bits: std::ptr::null() };
    let read = lock_rect(texture, 0, &mut locked, std::ptr::null(), READ_ONLY) >= 0;
    if read {
        let info = TextureInfo {
            width: waiting.width,
            height: waiting.height,
            format: waiting.format,
            levels: std::mem::transmute::<usize, Count>(method(texture, LEVEL_COUNT))(texture),
            pitch: locked.pitch as u32,
            rows: rows(waiting.format, waiting.height),
            data: locked.bits,
        };
        for callback in MODS.all() {
            callback(&info);
        }
        unlock_rect(texture, 0);
    }
    release(texture);
    read
}

/// Every waiting texture has been given: says so to the log and, once, to mods.
fn finished() {
    let summary = {
        let mut state = lock(&STATE);
        state.created = None;
        let formats: Vec<String> = state.formats.iter().map(|(name, n)| format!("{name} {n}")).collect();
        let (width, height) = std::mem::take(&mut state.largest);
        let summary = format!(
            "textures: {} given to mods ({}; largest {width}x{height}), {} unreadable",
            state.given,
            formats.join(", "),
            state.unreadable
        );
        (state.given, state.unreadable) = (0, 0);
        state.formats.clear();
        summary
    };
    log(&summary);
    for callback in MODS.all() {
        unsafe { callback(std::ptr::null()) };
    }
}

#[cfg(test)]
mod tests {
    use super::{format_name, rows};

    #[test]
    fn names_formats_and_counts_their_rows() {
        let dxt5 = u32::from_le_bytes(*b"DXT5");
        assert_eq!((format_name(dxt5), format_name(21)), ("DXT5".into(), "21".into()));
        assert_eq!((rows(dxt5, 256), rows(dxt5, 2), rows(21, 256)), (64, 1, 256));
    }
}
