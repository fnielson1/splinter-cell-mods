//! Puts the sliders of `page` into the game, keeps them in step with the mods
//! that asked for them and scrolls them.

use crate::page::{self, crc32, Part, Shape};
use crate::{hooks, lock, log, signature};
use splinter_api_sdk::{is_versus, SliderGetFn, SliderSetFn};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> usize;
    fn ReadProcessMemory(process: usize, from: usize, to: *mut u8, length: usize, read: *mut usize) -> i32;
}

#[derive(Clone)]
struct Slider {
    label: String,
    get: SliderGetFn,
    set: SliderSetFn,
}

/// The mods' sliders, in the order asked for. The page is built once, so none can
/// be added after that.
struct Registry<T> {
    entries: Vec<T>,
    built: bool,
}

impl<T: Clone> Registry<T> {
    const fn new() -> Self {
        Registry { entries: Vec::new(), built: false }
    }

    fn add(&mut self, entry: T) -> bool {
        if !self.built {
            self.entries.push(entry);
        }
        !self.built
    }

    fn build(&mut self) -> Vec<T> {
        self.built = true;
        self.entries.clone()
    }
}

static SLIDERS: Mutex<Registry<Slider>> = Mutex::new(Registry::new());

/// The sliders the page was built with.
static ON_PAGE: OnceLock<Vec<Slider>> = OnceLock::new();

fn on_page() -> &'static [Slider] {
    ON_PAGE.get().map_or(&[], Vec::as_slice)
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
    static HOOKS: OnceLock<bool> = OnceLock::new();
    let hooked = *HOOKS.get_or_init(|| match hook() {
        Ok(()) => {
            log("menu hooks: settings sliders");
            true
        }
        Err(message) => {
            log(&format!("no sliders in the settings: {message}"));
            false
        }
    });
    let label = String::from_utf16_lossy(std::slice::from_raw_parts(label, len));
    let added = hooked && lock(&SLIDERS).add(Slider { label, get, set });
    if hooked && !added {
        log("refused a settings slider: the settings page has already been built");
    }
    added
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
const OFFER_KEY: &str = "53 56 57 8b f9 8b 77 34 3b 77 30 74 ?? 8b 5c 24 10 8b 4e fc 8a 41 08 84 c0 74 ?? 8b 01 53 57 ff 50 18";
const SLIDER_DRAW: &str = "83 ec 1c 56 8b f1 e8 ?? ?? ?? ?? f6 86 c8 00 00 00 10 74 ?? 8b ce e8";
const OFFER_MOVE: &str = "53 56 57 8b f9 8b 77 34 3b 77 30 74 ?? 8b 5c 24 10 8b 4e fc 8a 41 08 84 c0 74 ?? 8b 01 53 57 ff 50 2c";
const SLIDER_STATE: &str = "51 53 56 57 8b 7c 24 14 8a 47 4c 8b f1 8a 8e c8 00 00 00 c0 e8 03 32 c1 24 01";

static OPEN: AtomicUsize = AtomicUsize::new(0);
static FIND: AtomicUsize = AtomicUsize::new(0);
static SET_VALUE: AtomicUsize = AtomicUsize::new(0);
static ASSIGN: AtomicUsize = AtomicUsize::new(0);
static BIND: AtomicUsize = AtomicUsize::new(0);
static EVENT: AtomicUsize = AtomicUsize::new(0);
static STATE: AtomicUsize = AtomicUsize::new(0);
static KEY: AtomicUsize = AtomicUsize::new(0);
static MOVE: AtomicUsize = AtomicUsize::new(0);
static DRAW: AtomicUsize = AtomicUsize::new(0);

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
    let sliders = lock(&SLIDERS).build();
    let titles: Vec<String> = sliders.iter().map(|s| s.label.clone()).collect();
    match page::add_sliders(&data, &titles) {
        Some(edited) => {
            data = edited;
            log(&format!("added {} sliders to the settings page", sliders.len()));
            let _ = ON_PAGE.set(sliders);
        }
        None => log("the settings page is not as expected: no sliders added"),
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
    find_id(controls, crc32(name))
}

unsafe fn find_id(controls: *mut u8, id: u32) -> Option<*mut u8> {
    let page: *mut u8 = read(controls, 0x38);
    if page.is_null() {
        return None;
    }
    let entry = original::<Method1>(&FIND)(page, id as usize) as *mut u8;
    (!entry.is_null()).then(|| read::<*mut u8>(entry, 8)).filter(|w| !w.is_null())
}

unsafe fn set_value(slider: *mut u8, value: f32) {
    original::<Method1>(&SET_VALUE)(slider, value.to_bits() as usize);
}

unsafe fn show_number(controls: *mut u8, setting: usize, number: u32) {
    let Some(label) = find_widget(controls, &page::value_name(setting)) else { return };
    let text: Vec<u16> = number.to_string().encode_utf16().chain(Some(0)).collect();
    let assign: unsafe extern "thiscall" fn(*mut u8, *const u16, usize) -> u32 = original(&ASSIGN);
    assign(label.add(0x38), text.as_ptr(), text.len() - 1);
    redraw(label);
}

/// Asks a label to lay itself out again, after a new text or place.
unsafe fn redraw(label: *mut u8) {
    if read::<usize>(label, 0x34) != 0 {
        let refresh: Method = std::mem::transmute(method(label.add(8), 5));
        refresh(label.add(8));
    }
}

/// Sets each slider and its number to its mod's current value.
unsafe fn show_settings(controls: *mut u8) {
    for (i, mine) in on_page().iter().enumerate() {
        let Some(slider) = find_widget(controls, &page::slider_name(i)) else { continue };
        let percent = (mine.get)().round().clamp(0.0, 200.0);
        set_value(slider, percent);
        show_number(controls, i, percent as u32);
    }
}

// ---- scrolling -------------------------------------------------------------

/// A widget that moves when the rows scroll.
struct Moving {
    /// The widget, if it is a label.
    label: Option<usize>,
    row: usize,
    part: Part,
    /// One of the places the page draws it from, on its animation track.
    point: usize,
    shape: Shape,
    /// The heights the file gave it, one for each the shape has.
    file: [u16; 2],
}

struct View {
    controls: usize,
    offset: usize,
    moving: Vec<Moving>,
    /// The slider widget of each row that has one, with its row.
    sliders: Vec<(usize, usize)>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);

/// A value read from an address that may be nonsense.
unsafe fn probe(at: usize) -> Option<u32> {
    let mut value = 0u32;
    let mut got = 0;
    let to = std::ptr::addr_of_mut!(value).cast();
    (ReadProcessMemory(GetCurrentProcess(), at, to, 4, &mut got) != 0).then_some(value)
}

/// Where a widget is drawn from: a place for each keyframe of its animation,
/// through the page's entry for it. Each has to start about at the left edge the
/// widget is known to have.
unsafe fn points_of(controls: *mut u8, id: u32, shape: Shape) -> Option<Vec<usize>> {
    let page: *mut u8 = read(controls, 0x38);
    let entry = original::<Method1>(&FIND)(page, id as usize) as usize;
    if page.is_null() || entry == 0 {
        return None;
    }
    let track = probe(entry + 0xC)? as usize;
    let (begin, end) = (probe(track + 4)? as usize, probe(track + 8)? as usize);
    // the settings page's widgets have one keyframe, or two to slide in
    let count = end.checked_sub(begin)? / 4;
    if !(1..=4).contains(&count) {
        return None;
    }
    (0..count)
        .map(|i| {
            let frame = probe(begin + i * 4)? as usize;
            let point = probe(frame + 4)? as usize + 8;
            // a slide-in may start a little to the side
            ((probe(point)? as u16).abs_diff(shape.left()) <= 4).then_some(point)
        })
        .collect()
}

unsafe fn prepare_view(controls: *mut u8) -> Option<View> {
    let settings = on_page().len();
    // the file puts every widget in the same place each time the menus are built
    let known: Vec<[u16; 2]> = lock(&VIEW).as_ref().map_or_else(Vec::new, |v| v.moving.iter().map(|m| m.file).collect());
    let mut moving = Vec::new();
    let mut sliders = Vec::new();
    for w in page::widgets(settings) {
        let Some(points) = points_of(controls, w.id, w.shape) else {
            log(&format!("cannot scroll the settings: widget {:08x} of row {} is not as expected", w.id, w.row));
            return None;
        };
        // lines are the other widgets with a box, and have nothing to redraw
        let mut label = match (w.shape, w.part) {
            (Shape::Box(_), Part::Name | Part::Control) => find_id(controls, w.id).map(|label| label as usize),
            _ => None,
        };
        for point in points {
            let file = known.get(moving.len()).copied().unwrap_or_else(|| {
                let mut file = [0; 2];
                for (place, &n) in file.iter_mut().zip(w.shape.heights()) {
                    *place = ((point + n * 2) as *const u16).read_unaligned();
                }
                file
            });
            moving.push(Moving { label: label.take(), row: w.row, part: w.part, point, shape: w.shape, file });
        }
    }
    let names = std::iter::once("S_Sensitivity".to_string()).chain((0..settings).map(page::slider_name));
    for (row, name) in names.enumerate() {
        sliders.push((find_widget(controls, &name)? as usize, row));
    }
    Some(View { controls: controls as usize, offset: 0, moving, sliders })
}

/// Moves every widget to where it belongs at the view's scroll position, and
/// returns the labels, which have to be redrawn once the view is unlocked.
unsafe fn arrange(view: &View) -> Vec<usize> {
    let settings = on_page().len();
    for m in &view.moving {
        for (&file, &n) in m.file.iter().zip(m.shape.heights()) {
            let y = page::height(file, m.row, m.part, view.offset, settings);
            ((m.point + n * 2) as *mut u16).write_unaligned(y);
        }
    }
    view.moving.iter().filter_map(|m| m.label).collect()
}

unsafe fn redraw_all(labels: Vec<usize>) {
    for label in labels {
        redraw(label as *mut u8);
    }
}

unsafe fn scroll_to(offset: usize) {
    let labels = lock(&VIEW).as_mut().map(|view| {
        view.offset = offset.min(page::last_offset(on_page().len()));
        arrange(view)
    });
    redraw_all(labels.unwrap_or_default());
}

/// Runs when the game updates a slider's state. A slider that becomes selected
/// out of sight, by the arrow keys, is scrolled to.
unsafe extern "thiscall" fn slider_state(slider: *mut u8, state: usize) -> u32 {
    let selected = read::<u8>(slider, 0xC8) & 1;
    let result = original::<Method1>(&STATE)(slider, state);
    if selected == 0 && read::<u8>(slider, 0xC8) & 1 != 0 {
        // nothing of the game's is called with the view locked
        let scroll = lock(&VIEW).as_ref().and_then(|view| {
            let &(_, row) = view.sliders.iter().find(|s| s.0 == slider as usize)?;
            let offset = page::reveal(row, view.offset, on_page().len());
            (offset != view.offset).then_some((view.controls as *mut u8, offset))
        });
        if let Some((controls, offset)) = scroll {
            scroll_to(offset);
            if let Some(bar) = find_widget(controls, page::SCROLL) {
                set_value(bar, offset as f32);
            }
        }
    }
    result
}

/// How far down the page the cursor was last seen.
static CURSOR_Y: AtomicUsize = AtomicUsize::new(0);

/// The area's scrollbar, and when it was last drawn: only then is the area on
/// screen.
static BAR: AtomicUsize = AtomicUsize::new(0);
static DRAWN: Mutex<Option<Instant>> = Mutex::new(None);
/// Longer than a frame takes, even when the game stutters.
const JUST_DRAWN: Duration = Duration::from_millis(250);

type Offer<T> = unsafe extern "thiscall" fn(usize, *mut T) -> u32;

const WHEEL_UP: u32 = 0xEC;
const WHEEL_DOWN: u32 = 0xED;

/// Runs when a slider is drawn.
unsafe extern "thiscall" fn draw_slider(slider: *mut u8) -> u32 {
    if slider as usize == BAR.load(Relaxed) {
        *lock(&DRAWN) = Some(Instant::now());
    }
    original::<Method>(&DRAW)(slider)
}

/// Runs when a control is about to act on the mouse having moved.
unsafe extern "thiscall" fn offer_move(context: usize, event: *mut u8) -> u32 {
    // the event holds x and y from its fourth byte
    CURSOR_Y.store(usize::from((event.add(6) as *const u16).read_unaligned()), Relaxed);
    original::<Offer<u8>>(&MOVE)(context, event)
}

/// Runs when the control that has the keyboard is about to act on a key, which
/// may be the mouse wheel. That is the list of key bindings unless another one
/// was used last, so the wheel is taken from it here when the cursor is beside
/// the settings rows.
unsafe extern "thiscall" fn offer_key(context: usize, key: *mut u32) -> u32 {
    let code = key.read_unaligned();
    let shown = lock(&DRAWN).is_some_and(|at| at.elapsed() < JUST_DRAWN);
    let wheel = matches!(code, WHEEL_UP | WHEEL_DOWN);
    if wheel && shown && page::in_area(CURSOR_Y.load(Relaxed) as u16) {
        let view = lock(&VIEW).as_ref().map(|v| (v.controls as *mut u8, v.offset));
        if let Some((controls, offset)) = view {
            let offset = if code == WHEEL_UP {
                offset.saturating_sub(1)
            } else {
                (offset + 1).min(page::last_offset(on_page().len()))
            };
            scroll_to(offset);
            if let Some(bar) = find_widget(controls, page::SCROLL) {
                set_value(bar, offset as f32);
            }
            // no control acts on it after this
            key.write_unaligned(0);
            return 0;
        }
    }
    original::<Offer<u32>>(&KEY)(context, key)
}

/// Runs once, at startup, when the game looks up the page's widgets. The sliders
/// keep their positions from then on.
unsafe extern "thiscall" fn bind_page(controls: *mut u8) -> u32 {
    let result = original::<Method>(&BIND)(controls);
    if result & 0xFF == 0 {
        return result;
    }
    show_settings(controls);
    let last = page::last_offset(on_page().len());
    if last > 0 {
        let view = prepare_view(controls);
        if let Some(view) = &view {
            redraw_all(arrange(view));
        }
        let ready = view.is_some();
        BAR.store(find_widget(controls, page::SCROLL).map_or(0, |bar| bar as usize), Relaxed);
        *lock(&VIEW) = view;
        if let Some(bar) = find_widget(controls, page::SCROLL).filter(|_| ready) {
            *(bar.add(0x84) as *mut i32) = 0;
            *(bar.add(0x88) as *mut i32) = last as i32;
            set_value(bar, 0.0);
        }
    }
    result
}

/// Runs when a widget of the page is used; `event` holds the widget's name hash.
unsafe extern "thiscall" fn page_event(controls: *mut u8, event: usize) -> u32 {
    let id = read::<u32>(event as *const u8, 4);
    if id == const { crc32(page::SCROLL) } {
        if let Some(bar) = find_widget(controls, page::SCROLL) {
            scroll_to(read::<f32>(bar, 0x8C).round().max(0.0) as usize);
            return 1;
        }
    }
    for (i, mine) in on_page().iter().enumerate() {
        let name = page::slider_name(i);
        if id == crc32(&name) {
            if let Some(slider) = find_widget(controls, &name) {
                let percent = read::<f32>(slider, 0x8C).round();
                (mine.set)(percent);
                show_number(controls, i, percent as u32);
                return 1;
            }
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
        (SLIDER_STATE, slider_state as *const (), &STATE),
        (OFFER_KEY, offer_key as *const (), &KEY),
        (OFFER_MOVE, offer_move as *const (), &MOVE),
        (SLIDER_DRAW, draw_slider as *const (), &DRAW),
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
    use super::Registry;

    #[test]
    fn takes_sliders_in_order_until_the_page_is_built() {
        let mut registry = Registry::new();
        assert!(registry.add(1));
        assert!(registry.add(2));
        assert_eq!(registry.build(), [1, 2]);
        assert!(!registry.add(3));
        assert_eq!(registry.build(), [1, 2]);
    }
}
