//! Puts the slider of `page` into the game and keeps it in step with the mod
//! that asked for it.

use crate::page::{self, crc32};
use crate::{hooks, log, signature};
use splinter_api_sdk::{is_versus, SliderGetFn, SliderSetFn};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// The mod's slider. There is room on the page for one.
struct Slider {
    label: String,
    get: SliderGetFn,
    set: SliderSetFn,
}

static SLIDER: OnceLock<Slider> = OnceLock::new();

/// Takes the one place, or reports that it is taken.
fn claim<T>(place: &OnceLock<T>, value: T) -> bool {
    place.set(value).is_ok()
}

/// # Safety
/// `label` must point to `len` UTF-16 units.
pub unsafe extern "system" fn add_slider(
    label: *const u16,
    len: usize,
    get: SliderGetFn,
    set: SliderSetFn,
) -> bool {
    if is_versus() {
        log("a settings slider is unavailable: Versus has other menus");
        return false;
    }
    let label = String::from_utf16_lossy(std::slice::from_raw_parts(label, len));
    if !claim(&SLIDER, Slider { label, get, set }) {
        log("refused a second settings slider: there is room for one");
        return false;
    }
    match hook() {
        Ok(()) => {
            log("menu hooks: the settings slider");
            true
        }
        Err(message) => {
            log(&format!("no slider in the settings: {message}"));
            false
        }
    }
}

// First bytes of the game's functions, with addresses and call offsets as `??`.
const OPEN_FILE: &str = "56 8b f1 83 7e 1c 10 72 11 8b 46 08 8b 4e 20 8b 11";
const FIND_WIDGET: &str = "8b 41 08 8b 49 0c 3b c1 56 74 13 8b 54 24 08 90 8b 30 39 56 04 74 0d 83 c0 04";
const SET_SLIDER: &str = "51 d9 44 24 08 56 8b f1 d9 86 8c 00 00 00 da e9";
const SET_TEXT: &str = "53 8b d9 8b 4b 18 83 f9 08 56 57 72 05 8b 43 04 eb 03 8d 43 04 8b 74 24 10 3b f0 72 37 \
    83 f9 08 8d 43 04 72 04 8b 10 eb 02 8b d0 8b 7b 14 8d 14 7a 3b d6 76 1f 83 f9 08 72 02 8b 00 8b 4c 24 14 \
    51 2b f0 d1 fe 56 53 8b cb e8 ?? ?? ?? ?? 5f 5e 5b c2 08 00 55 8b 6c 24 18";
const BIND_PAGE: &str = "a1 ?? ?? ?? ?? 56 8b f1 8b 4e 34 50 e8 ?? ?? ?? ?? 85 c0 89 46 38 75 04 32 c0 5e c3 \
    8b 15 ?? ?? ?? ?? 8b 4e 34 52 e8 ?? ?? ?? ?? 85 c0 89 46 78";
const PAGE_EVENT: &str = "53 56 8b f1 8b 46 78 8b 4e 14 50 32 db e8 ?? ?? ?? ?? 84 c0 74 07 5e 32 c0";

static OPEN: AtomicUsize = AtomicUsize::new(0);
static FIND: AtomicUsize = AtomicUsize::new(0);
static SET_VALUE: AtomicUsize = AtomicUsize::new(0);
static ASSIGN: AtomicUsize = AtomicUsize::new(0);
static BIND: AtomicUsize = AtomicUsize::new(0);
static EVENT: AtomicUsize = AtomicUsize::new(0);

type Method = unsafe extern "thiscall" fn(*mut u8) -> u32;
type Method1 = unsafe extern "thiscall" fn(*mut u8, usize) -> u32;

unsafe fn read<T: Copy>(object: *const u8, offset: usize) -> T {
    (object.add(offset) as *const T).read_unaligned()
}

unsafe fn original<F: Copy>(address: &AtomicUsize) -> F {
    std::mem::transmute_copy(&address.load(Relaxed))
}

// ---- the page file ---------------------------------------------------------

/// Stands in for the game's file object, to hand it the edited page.
#[repr(C)]
struct MemoryFile {
    methods: *const [usize; 5],
    stream: *mut u8,
    real: *mut u8,
    data: Vec<u8>,
    position: usize,
}

unsafe fn method(object: *mut u8, slot: usize) -> usize {
    *read::<*const usize>(object, 0).add(slot)
}

unsafe extern "thiscall" fn close(file: *mut MemoryFile) {
    let file = Box::from_raw(file);
    *(file.stream.add(0x20) as *mut *mut u8) = file.real;
    let close: Method = std::mem::transmute(method(file.real, 2));
    close(file.real);
}

unsafe extern "thiscall" fn read_file(file: *mut MemoryFile, buffer: *mut u8, length: usize) -> u32 {
    let file = &mut *file;
    let length = length.min(file.data.len() - file.position);
    std::ptr::copy_nonoverlapping(file.data.as_ptr().add(file.position), buffer, length);
    file.position += length;
    length as u32
}

unsafe extern "thiscall" fn size(file: *mut MemoryFile) -> u32 {
    (*file).data.len() as u32
}

/// The name in the game's string at offset 4 of a file stream.
unsafe fn name<'a>(stream: *const u8) -> &'a [u8] {
    let text = if read::<usize>(stream, 0x1C) < 16 { stream.add(8) } else { read(stream, 8) };
    std::slice::from_raw_parts(text, read(stream, 0x18))
}

unsafe fn replace_page(stream: *mut u8) {
    let real: *mut u8 = read(stream, 0x20);
    let length: Method = std::mem::transmute(method(real, 4));
    let read_all: unsafe extern "thiscall" fn(*mut u8, *mut u8, usize) -> u32 = std::mem::transmute(method(real, 3));
    let mut data = vec![0; length(real) as usize];
    read_all(real, data.as_mut_ptr(), data.len());
    // the file has been read now, so the game gets these bytes either way
    match SLIDER.get().and_then(|s| page::add_slider(&data, &s.label)) {
        Some(edited) => {
            data = edited;
            log("added the slider to the settings page");
        }
        None => log("the settings page is not as expected: no slider added"),
    }
    // destructor, open, close, read, size: only the last three are used on a
    // file that is already open
    static TABLE: std::sync::OnceLock<[usize; 5]> = std::sync::OnceLock::new();
    let methods = TABLE.get_or_init(|| {
        [0, 0, close as *const () as usize, read_file as *const () as usize, size as *const () as usize]
    });
    let file = Box::new(MemoryFile { methods, stream, real, data, position: 0 });
    *(stream.add(0x20) as *mut *mut u8) = Box::into_raw(file) as *mut u8;
}

unsafe extern "thiscall" fn open_file(stream: *mut u8) -> u32 {
    let result = original::<Method>(&OPEN)(stream);
    // only the low byte is the result
    if result & 0xFF != 0 && name(stream).ends_with(b"\\options_PC.mgb") {
        replace_page(stream);
    }
    result
}

// ---- the widgets -----------------------------------------------------------

/// A widget of the settings page that `controls` belongs to.
unsafe fn find_widget(controls: *mut u8, name: &str) -> Option<*mut u8> {
    let page: *mut u8 = read(controls, 0x38);
    if page.is_null() {
        return None;
    }
    let entry = original::<Method1>(&FIND)(page, crc32(name) as usize) as *mut u8;
    (!entry.is_null()).then(|| read::<*mut u8>(entry, 8)).filter(|w| !w.is_null())
}

unsafe fn show_number(controls: *mut u8, number: u32) {
    let Some(label) = find_widget(controls, page::VALUE) else { return };
    let text: Vec<u16> = number.to_string().encode_utf16().chain(Some(0)).collect();
    let assign: unsafe extern "thiscall" fn(*mut u8, *const u16, usize) -> u32 = original(&ASSIGN);
    assign(label.add(0x38), text.as_ptr(), text.len() - 1);
    // ask the label to draw itself again
    if read::<usize>(label, 0x34) != 0 {
        let refresh: Method = std::mem::transmute(method(label.add(8), 5));
        refresh(label.add(8));
    }
}

/// Sets the slider and its number to the mod's current value.
unsafe fn show_setting(controls: *mut u8) {
    let (Some(slider), Some(mine)) = (find_widget(controls, page::SLIDER), SLIDER.get()) else { return };
    let percent = (mine.get)().round().clamp(0.0, 200.0);
    original::<Method1>(&SET_VALUE)(slider, percent.to_bits() as usize);
    show_number(controls, percent as u32);
}

/// Runs once, at startup, when the game looks up the page's widgets. The slider
/// keeps its position from then on.
unsafe extern "thiscall" fn bind_page(controls: *mut u8) -> u32 {
    let result = original::<Method>(&BIND)(controls);
    if result & 0xFF != 0 {
        show_setting(controls);
    }
    result
}

/// Runs when a widget of the page is used; `event` holds the widget's name hash.
unsafe extern "thiscall" fn page_event(controls: *mut u8, event: usize) -> u32 {
    if read::<u32>(event as *const u8, 4) == const { crc32(page::SLIDER) } {
        if let Some(slider) = find_widget(controls, page::SLIDER) {
            let percent = read::<f32>(slider, 0x8C).round();
            if let Some(mine) = SLIDER.get() {
                (mine.set)(percent);
            }
            show_number(controls, percent as u32);
            return 1;
        }
    }
    original::<Method1>(&EVENT)(controls, event)
}

unsafe fn hook() -> Result<(), String> {
    // functions that are only called
    for (pattern, address) in [(FIND_WIDGET, &FIND), (SET_SLIDER, &SET_VALUE), (SET_TEXT, &ASSIGN)] {
        address.store(signature::locate(pattern)? as usize, Relaxed);
    }
    for (pattern, detour, address) in [
        (BIND_PAGE, bind_page as *const (), &BIND),
        (PAGE_EVENT, page_event as *const (), &EVENT),
        // last: without the hooks above the slider would do nothing
        (OPEN_FILE, open_file as *const (), &OPEN),
    ] {
        if !hooks::create_at(signature::locate(pattern)?, detour, address) {
            return Err("a hook failed".into());
        }
    }
    hooks::enable().then_some(()).ok_or_else(|| "the hooks could not be enabled".into())
}

#[cfg(test)]
mod tests {
    use super::claim;
    use std::sync::OnceLock;

    #[test]
    fn a_second_slider_is_refused_and_the_first_stays() {
        let place = OnceLock::new();
        assert!(claim(&place, 1));
        assert!(!claim(&place, 2));
        assert_eq!(place.get(), Some(&1));
    }
}
