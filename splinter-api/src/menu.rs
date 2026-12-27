//! Puts the settings of `page` into the game, keeps them in step with the mods
//! that asked for them and scrolls them.

use crate::page::{self, crc32, Kind, Part, Shape};
use crate::{hooks, lock, log};
use splinter_api_sdk::signature;
use splinter_api_sdk::{is_versus, ButtonFn, CheckboxGetFn, CheckboxSetFn, SliderGetFn, SliderSetFn};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> usize;
    fn ReadProcessMemory(process: usize, from: usize, to: *mut u8, length: usize, read: *mut usize) -> i32;
}

#[derive(Clone)]
struct Setting {
    label: String,
    control: Control,
}

#[derive(Clone, Copy)]
enum Control {
    Slider(SliderGetFn, SliderSetFn),
    Checkbox(CheckboxGetFn, CheckboxSetFn),
    Button(ButtonFn),
}

impl Control {
    fn kind(self) -> Kind {
        match self {
            Control::Slider(..) => Kind::Slider,
            Control::Checkbox(..) => Kind::Checkbox,
            Control::Button(..) => Kind::Button,
        }
    }
}

/// The mods' settings, in the order asked for. The page is built once, so none can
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

static SETTINGS: Mutex<Registry<Setting>> = Mutex::new(Registry::new());

/// The settings the page was built with.
static ON_PAGE: OnceLock<Vec<Setting>> = OnceLock::new();

fn on_page() -> &'static [Setting] {
    ON_PAGE.get().map_or(&[], Vec::as_slice)
}

/// The controls this put on the page, whose names the game's program does not
/// have: each one's name, what it is and, for a mod's setting, its label.
pub(crate) fn mod_controls() -> Vec<(String, Kind, String)> {
    let settings = on_page();
    let mine = settings.iter().enumerate().map(|(i, s)| {
        let kind = s.control.kind();
        (page::control_name(i, kind), kind, s.label.clone())
    });
    let scrollbar = (page::last_offset(settings.len()) > 0).then(|| (page::SCROLL.into(), Kind::Slider, String::new()));
    mine.chain(scrollbar).collect()
}

fn kinds() -> Vec<Kind> {
    on_page().iter().map(|s| s.control.kind()).collect()
}

/// # Safety
/// `label` must point to `len` UTF-16 units.
pub unsafe extern "system" fn add_slider(
    label: *const u16,
    len: usize,
    get: SliderGetFn,
    set: SliderSetFn,
) -> bool {
    add(label, len, Control::Slider(get, set))
}

/// # Safety
/// `label` must point to `len` UTF-16 units.
pub unsafe extern "system" fn add_checkbox(
    label: *const u16,
    len: usize,
    get: CheckboxGetFn,
    set: CheckboxSetFn,
) -> bool {
    add(label, len, Control::Checkbox(get, set))
}

/// # Safety
/// `label` must point to `len` UTF-16 units.
pub unsafe extern "system" fn add_button(label: *const u16, len: usize, press: ButtonFn) -> bool {
    add(label, len, Control::Button(press))
}

unsafe fn add(label: *const u16, len: usize, control: Control) -> bool {
    if is_versus() {
        log("a setting is unavailable: Versus has other menus");
        return false;
    }
    static HOOKS: OnceLock<bool> = OnceLock::new();
    let hooked = *HOOKS.get_or_init(|| match hook() {
        Ok(()) => {
            log("menu hooks: settings");
            true
        }
        Err(message) => {
            log(&format!("no mod settings in the menus: {message}"));
            false
        }
    });
    let label = String::from_utf16_lossy(std::slice::from_raw_parts(label, len));
    let added = hooked && lock(&SETTINGS).add(Setting { label, control });
    if hooked && !added {
        log("refused a setting: the settings page has already been built");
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
const LOCALIZE: &str = "81 ec 04 02 00 00 a1 ?? ?? ?? ?? 89 84 24 00 02 00 00 a1 ?? ?? ?? ?? 56 8b f0 81 e6 ff 00 00 00 c1 e6 0b";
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
static TEXT: AtomicUsize = AtomicUsize::new(0);
static TICK_STATE: AtomicUsize = AtomicUsize::new(0);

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
    let settings = lock(&SETTINGS).build();
    let added: Vec<(String, Kind)> = settings.iter().map(|s| (s.label.clone(), s.control.kind())).collect();
    match page::add_settings(&data, &added) {
        Some(edited) => {
            data = edited;
            log(&format!("added {} settings to the settings page", settings.len()));
            let _ = ON_PAGE.set(settings);
        }
        None => log("the settings page is not as expected: no mod settings added"),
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

/// The page's entry for a widget. A checkbox keeps whether it is ticked there,
/// not in the widget.
unsafe fn find_entry(controls: *mut u8, name: &str) -> Option<*mut u8> {
    let page: *mut u8 = read(controls, 0x38);
    if page.is_null() {
        return None;
    }
    let entry = original::<Method1>(&FIND)(page, crc32(name) as usize) as *mut u8;
    (!entry.is_null()).then_some(entry)
}

unsafe fn set_value(slider: *mut u8, value: f32) {
    original::<Method1>(&SET_VALUE)(slider, value.to_bits() as usize);
}

unsafe fn show_text(controls: *mut u8, setting: usize, text: &[u16]) {
    let Some(label) = find_widget(controls, &page::value_name(setting)) else { return };
    let ended: Vec<u16> = text.iter().copied().chain(Some(0)).collect();
    let assign: unsafe extern "thiscall" fn(*mut u8, *const u16, usize) -> u32 = original(&ASSIGN);
    assign(label.add(0x38), ended.as_ptr(), text.len());
    redraw(label);
}

unsafe fn show_number(controls: *mut u8, setting: usize, number: u32) {
    let text: Vec<u16> = number.to_string().encode_utf16().collect();
    show_text(controls, setting, &text);
}

/// Writes the game's word for on or off beside a checkbox.
unsafe fn show_state(controls: *mut u8, setting: usize, checked: bool) {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    type Localize = unsafe extern "C" fn(*const u16, *const u16, *const u16, usize, usize, usize) -> *const u16;
    let localize: Localize = original(&TEXT);
    let (section, key, file) =
        (wide("MenuSettings"), wide(if checked { "ON" } else { "OFF" }), wide("Localization\\PreGame_PC"));
    let word = localize(section.as_ptr(), key.as_ptr(), file.as_ptr(), 0, 0, 1);
    if !word.is_null() {
        let length = (0..64).take_while(|&i| *word.add(i) != 0).count();
        show_text(controls, setting, std::slice::from_raw_parts(word, length));
    }
}

/// Asks a label to lay itself out again, after a new text or place.
unsafe fn redraw(label: *mut u8) {
    if read::<usize>(label, 0x34) != 0 {
        let refresh: Method = std::mem::transmute(method(label.add(8), 5));
        refresh(label.add(8));
    }
}

/// Sets each control and what is written beside it to its mod's current value.
unsafe fn show_settings(controls: *mut u8) {
    for (i, mine) in on_page().iter().enumerate() {
        let name = page::control_name(i, mine.control.kind());
        let Some(widget) = find_widget(controls, &name) else { continue };
        match mine.control {
            Control::Slider(get, _) => {
                let percent = get().round().clamp(0.0, 200.0);
                set_value(widget, percent);
                show_number(controls, i, percent as u32);
            }
            Control::Checkbox(get, _) => {
                let checked = get() != 0;
                // the game's own way of ticking a box
                if let Some(entry) = find_entry(controls, &name) {
                    let tick: unsafe extern "thiscall" fn(*mut u8, usize) -> u32 = std::mem::transmute(method(entry, 7));
                    tick(entry, usize::from(checked));
                }
                show_state(controls, i, checked);
            }
            Control::Button(_) => {}
        }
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

/// One built copy of the settings page. The game can have more than one at once,
/// such as after loading a co-op mission, and each scrolls by itself. A copy is
/// told apart by its scrollbar.
struct View {
    bar: usize,
    offset: usize,
    moving: Vec<Moving>,
    /// The control of each row, with its row.
    controls_by_row: Vec<(usize, usize)>,
}

static VIEWS: Mutex<Vec<View>> = Mutex::new(Vec::new());
/// Copies remembered. Those the game has thrown away are never used again, as
/// nothing on screen leads to them.
const KEPT: usize = 4;

/// Whether two views have a widget in common, which means the older one's page
/// is gone and its memory has been used again.
fn overlaps(a: &View, b: &View) -> bool {
    a.bar == b.bar || a.controls_by_row.iter().any(|x| b.controls_by_row.iter().any(|y| x.0 == y.0))
}

/// A value read from an address that may be nonsense.
pub(crate) unsafe fn probe(at: usize) -> Option<u32> {
    let mut value = 0u32;
    let mut got = 0;
    let to = std::ptr::addr_of_mut!(value).cast();
    (ReadProcessMemory(GetCurrentProcess(), at, to, 4, &mut got) != 0).then_some(value)
}

/// Where a widget is drawn from: a place for each keyframe of its animation,
/// through the page's entry for it, or the one in a widget without any. Each has to start about at the left edge the
/// widget is known to have.
unsafe fn points_of(controls: *mut u8, id: u32, shape: Shape) -> Option<Vec<usize>> {
    let page: *mut u8 = read(controls, 0x38);
    let entry = original::<Method1>(&FIND)(page, id as usize) as usize;
    if page.is_null() || entry == 0 {
        return None;
    }
    let track = probe(entry + 0xC)? as usize;
    if track == 0 {
        // a button does not slide in: it holds its place itself
        let point = probe(entry + 8)? as usize + 0x10;
        return ((probe(point)? as u16) == shape.left()).then(|| vec![point]);
    }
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
    // the file puts every widget in the same place each time the menus are built
    let known: Vec<[u16; 2]> = lock(&VIEWS).first().map_or_else(Vec::new, |v| v.moving.iter().map(|m| m.file).collect());
    let mut moving = Vec::new();
    let mut controls_by_row = Vec::new();
    for w in page::widgets(&kinds()) {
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
    let mine = on_page().iter().enumerate().map(|(i, s)| page::control_name(i, s.control.kind()));
    let names = std::iter::once("S_Sensitivity".to_string()).chain(mine).chain(Some("B_InvertMouse".to_string()));
    for (row, name) in names.enumerate() {
        controls_by_row.push((find_widget(controls, &name)? as usize, row));
    }
    let bar = find_widget(controls, page::SCROLL)? as usize;
    Some(View { bar, offset: 0, moving, controls_by_row })
}

/// Moves every widget to where it belongs at the view's scroll position, and
/// returns the labels, which have to be redrawn once the view is unlocked.
unsafe fn arrange(view: &View) -> Vec<usize> {
    let kinds = kinds();
    for m in &view.moving {
        for (&file, &n) in m.file.iter().zip(m.shape.heights()) {
            let y = page::height(file, m.row, m.part, view.offset, &kinds);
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

/// Scrolls the copy of the page with this scrollbar, which is on screen.
unsafe fn scroll_to(bar: usize, offset: usize) {
    let labels = lock(&VIEWS).iter_mut().find(|view| view.bar == bar).map(|view| {
        view.offset = offset.min(page::last_offset(on_page().len()));
        arrange(view)
    });
    redraw_all(labels.unwrap_or_default());
}

/// The control the arrow keys or the mouse selected last.
static SELECTED: AtomicUsize = AtomicUsize::new(0);

/// Runs after a control has taken its new state from its focus node. One that
/// has just been selected out of sight, by the arrow keys, is scrolled to.
unsafe fn selected(widget: *mut u8, node: usize) {
    if read::<u8>(node as *const u8, 0x4C) & 8 == 0 {
        let _ = SELECTED.compare_exchange(widget as usize, 0, Relaxed, Relaxed);
        return;
    }
    if SELECTED.swap(widget as usize, Relaxed) == widget as usize {
        return;
    }
    // nothing of the game's is called with the view locked
    let scroll = lock(&VIEWS).iter().find_map(|view| {
        let &(_, row) = view.controls_by_row.iter().find(|c| c.0 == widget as usize)?;
        let offset = page::reveal(row, view.offset, &kinds());
        (offset != view.offset).then_some((view.bar, offset))
    });
    if let Some((bar, offset)) = scroll {
        scroll_to(bar, offset);
        set_value(bar as *mut u8, offset as f32);
    }
}

unsafe extern "thiscall" fn slider_state(slider: *mut u8, node: usize) -> u32 {
    let result = original::<Method1>(&STATE)(slider, node);
    selected(slider, node);
    result
}

unsafe extern "thiscall" fn tick_state(checkbox: *mut u8, node: usize) -> u32 {
    let result = original::<Method1>(&TICK_STATE)(checkbox, node);
    selected(checkbox, node);
    result
}

/// Checkboxes and buttons take their state in a function of their own, found
/// through the game's checkbox.
unsafe fn hook_checkboxes(controls: *mut u8) {
    static DONE: OnceLock<bool> = OnceLock::new();
    DONE.get_or_init(|| {
        find_widget(controls, "B_InvertMouse").is_some_and(|checkbox| {
            let target = method(checkbox, 16) as *mut _;
            hooks::create_at(target, tick_state as *const (), &TICK_STATE) && hooks::enable()
        })
    });
}

/// How far down the page the cursor was last seen.
static CURSOR_Y: AtomicUsize = AtomicUsize::new(0);

/// The area's scrollbar that was drawn last, and when: only then is the area on
/// screen.
static DRAWN: Mutex<Option<(usize, Instant)>> = Mutex::new(None);
/// Longer than a frame takes, even when the game stutters.
const JUST_DRAWN: Duration = Duration::from_millis(250);

type Offer<T> = unsafe extern "thiscall" fn(usize, *mut T) -> u32;

const WHEEL_UP: u32 = 0xEC;
const WHEEL_DOWN: u32 = 0xED;

/// Runs when a slider is drawn.
unsafe extern "thiscall" fn draw_slider(slider: *mut u8) -> u32 {
    let bar = slider as usize;
    if lock(&VIEWS).iter().any(|view| view.bar == bar) {
        *lock(&DRAWN) = Some((bar, Instant::now()));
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
    let shown = lock(&DRAWN).filter(|(_, at)| at.elapsed() < JUST_DRAWN).map(|(bar, _)| bar);
    let wheel = matches!(code, WHEEL_UP | WHEEL_DOWN);
    if wheel && page::in_area(CURSOR_Y.load(Relaxed) as u16) {
        let view = shown.and_then(|bar| lock(&VIEWS).iter().find(|v| v.bar == bar).map(|v| (v.bar, v.offset)));
        if let Some((bar, offset)) = view {
            let offset = if code == WHEEL_UP {
                offset.saturating_sub(1)
            } else {
                (offset + 1).min(page::last_offset(on_page().len()))
            };
            scroll_to(bar, offset);
            set_value(bar as *mut u8, offset as f32);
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
        if let Some(view) = view {
            hook_checkboxes(controls);
            let bar = view.bar as *mut u8;
            {
                let mut views = lock(&VIEWS);
                views.retain(|old| !overlaps(old, &view));
                views.push(view);
                if views.len() > KEPT {
                    views.remove(0);
                }
            }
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
            scroll_to(bar as usize, read::<f32>(bar, 0x8C).round().max(0.0) as usize);
            return 1;
        }
    }
    for (i, mine) in on_page().iter().enumerate() {
        let name = page::control_name(i, mine.control.kind());
        if id != crc32(&name) {
            continue;
        }
        let Some(widget) = find_widget(controls, &name) else { continue };
        match mine.control {
            Control::Slider(_, set) => {
                let percent = read::<f32>(widget, 0x8C).round();
                set(percent);
                show_number(controls, i, percent as u32);
            }
            Control::Checkbox(_, set) => {
                // the game has already ticked or cleared the box
                let Some(entry) = find_entry(controls, &name) else { continue };
                let checked = read::<u8>(entry, 0x50) != 0;
                set(u8::from(checked));
                show_state(controls, i, checked);
            }
            Control::Button(press) => press(),
        }
        return 1;
    }
    original::<Method1>(&EVENT)(controls, event)
}

unsafe fn hook() -> Result<(), String> {
    // functions that are only called
    for (pattern, address) in [(FIND_WIDGET, &FIND), (SET_SLIDER, &SET_VALUE), (SET_TEXT, &ASSIGN), (LOCALIZE, &TEXT)] {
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
