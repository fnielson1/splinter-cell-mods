//! Which menu screens the game has open and what is on them, so that a script
//! driving it with remote control can wait for a control and click it instead of
//! guessing how long things take.

use crate::input;
use crate::page::Kind;
use crate::{hooks, lock, log, menu, page};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use splinter_api_sdk::signature;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Puts a screen on top of a window's stack of screens.
const OPEN_SCREEN: &str = "83 ec 08 53 56 8b f1 8b 4e 04 85 c9 57 75 04 33 ff eb 20 8b 7e 08 2b f9 c1 ff 03";

/// Where a window keeps the start and end of its stack, and the size of one entry,
/// which begins with the screen.
const STACK: (usize, usize, usize) = (0x04, 0x08, 8);
/// A screen's number: the CRC-32 of its name.
const ID: usize = 0x14;
/// Stacks deeper than this are not stacks.
const DEEPEST: usize = 16;

/// The screens the game's program names.
const NAMES: &[&str] = &[
    "P_Briefing", "P_CDKeyEntry", "P_ChatIngame", "P_Computer", "P_ContextMenu", "P_Controls_Popup_Joy_Selection",
    "P_Controls_Popup_Selection", "P_Controls_joystick", "P_Controls_keyboard", "P_CreateAccount", "P_CreateProfile",
    "P_Datas", "P_Difficulty", "P_DisplayAdvanced", "P_DisplaySettings", "P_EEV", "P_Email", "P_EnterServerPassword",
    "P_Equipment", "P_Extras", "P_FriendsManagement", "P_GameOverOnline", "P_Goals", "P_Goals_details", "P_Image",
    "P_KeyPad", "P_LoadOut", "P_LoadOut_Infos", "P_LoadOut_Selection", "P_LoadingScreen", "P_LobbyLan",
    "P_LobbyOnline", "P_Login", "P_ManageAccount", "P_ManageGame", "P_Map", "P_MenuCoop", "P_MenuGameOver",
    "P_MenuGameType", "P_MenuLoadGame", "P_MenuLoadLevel", "P_MenuLobbyList", "P_MenuOnline", "P_MenuRoomCreateLan",
    "P_MenuRoomListLan", "P_MenuSaveGame", "P_MenuSolo", "P_MissionStatistics", "P_Movies", "P_MsgBox",
    "P_MsgBox_Training", "P_MusicsBio", "P_MusicsList", "P_Notes", "P_ObjectiveReview", "P_OfflineOnline",
    "P_OnlineCreate", "P_OnlineESRB", "P_OnlineQuickMatchFilter", "P_OnlineTermsOfUse", "P_Opsat", "P_OptionPopup",
    "P_OverallAchievement", "P_Panel", "P_Pause", "P_PauseOnline", "P_PrivateMessage", "P_Profiles", "P_Progress",
    "P_QuickInventory_pc", "P_RoomOnline", "P_SavingScreen", "P_ShaderAdvanced", "P_Sniper", "P_Sound",
    "P_SoundSettings", "P_TrainingVideo", "P_TrainingVideoMain", "P_WorkInProgress",
];

type OpenFn = unsafe extern "thiscall" fn(usize, usize, usize, usize) -> u32;

static OPEN: AtomicUsize = AtomicUsize::new(0);
/// The windows that have opened a screen, the one that did so last at the end.
static WINDOWS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The window the mouse last moved the cursor of. In a co-op mission there are
/// two with the pause menu, one for each player, and only this player's is drawn.
static MOUSE_WINDOW: AtomicUsize = AtomicUsize::new(0);

/// Each window with a screen open and where its cursor is.
pub fn cursors() -> Vec<(usize, Option<u32>)> {
    let read = |at: usize| unsafe { menu::probe(at) };
    let windows = lock(&WINDOWS).clone();
    let open = windows.into_iter().filter(|&window| !pages(window, &read).is_empty());
    open.map(|window| (window, read(window + CURSOR))).collect()
}

/// When two windows have a screen open, moves the mouse there and back to learn
/// which of them it goes to. Takes some frames, so not for the render thread.
pub fn find_mouse() {
    if cursors().len() > 1 {
        for way in [10, -10] {
            input::move_mouse(way, way);
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
}

/// Notes the window whose cursor is no longer where `before` has it.
pub fn mouse_moved(before: &[(usize, Option<u32>)]) {
    if let Some(&(window, _)) = before.iter().find(|&&(window, at)| unsafe { menu::probe(window + CURSOR) } != at) {
        MOUSE_WINDOW.store(window, Relaxed);
    }
}

/// The windows that have opened a screen, the mouse's at the end.
fn windows() -> Vec<usize> {
    let mut windows = lock(&WINDOWS).clone();
    let mouse = MOUSE_WINDOW.load(Relaxed);
    if let Some(at) = windows.iter().position(|&w| w == mouse) {
        windows[at..].rotate_left(1);
    }
    windows
}

/// Starts noting the windows. Screens opened before this are not seen.
pub fn hook() {
    let hooked = signature::locate(OPEN_SCREEN).is_ok_and(|target: *mut c_void| unsafe {
        hooks::create_at(target, open_screen as *const (), &OPEN) && hooks::enable()
    });
    if !hooked {
        log("remote control: the menu screens cannot be told apart in this version of the game");
    }
    crate::mouse::install();
}

unsafe extern "thiscall" fn open_screen(window: usize, screen: usize, a: usize, b: usize) -> u32 {
    let game: OpenFn = std::mem::transmute(OPEN.load(Relaxed));
    let result = game(window, screen, a, b);
    let mut windows = lock(&WINDOWS);
    windows.retain(|&w| w != window);
    windows.push(window);
    result
}

fn name(id: u32) -> Option<&'static str> {
    NAMES.iter().copied().find(|name| page::crc32(name) == id)
}

/// The screens in a window's stack and where they are, the top one last. `read`
/// gives None for an address that cannot be read, as a window the game has thrown
/// away has.
fn pages(window: usize, read: Read) -> Vec<(&'static str, usize)> {
    let (begin, end, entry) = STACK;
    let (Some(begin), Some(end)) = (read(window + begin), read(window + end)) else { return Vec::new() };
    let count = (end.wrapping_sub(begin) as usize) / entry;
    if begin == 0 || count > DEEPEST {
        return Vec::new();
    }
    let page = |i: usize| {
        let page = read(begin as usize + i * entry)? as usize;
        Some((name(read(page + ID)?)?, page))
    };
    (0..count).filter_map(page).collect()
}

/// The open screens, the top one of each window last, or "none".
pub fn open() -> String {
    let windows = lock(&WINDOWS).clone();
    let read = |at: usize| unsafe { menu::probe(at) };
    let names: Vec<&str> = windows.iter().flat_map(|&window| pages(window, &read)).map(|(name, _)| name).collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(",")
    }
}

// A screen keeps its controls in a list of entries, each holding a name's
// number and the widget drawn for it.
const ENTRIES: (usize, usize) = (0x08, 0x0C);
const ENTRY_ID: usize = 0x04;
const ENTRY_WIDGET: usize = 0x08;
/// The keyframes of one that slides in, and, in a list's, whether it is shown: the
/// rows of a closed drop-down are not.
const ENTRY_TRACK: usize = 0x0C;
const ENTRY_SHOWN: usize = 0x18;
const KEYFRAMES: (usize, usize) = (0x04, 0x08);
/// In a control that can take the focus: whether it has it and can be used.
const ENTRY_FLAGS: usize = 0x4C;
const FOCUSED: u32 = 8;
const USABLE: u32 = 2;
/// Where a button or label keeps its text, and a list its rows.
const BUTTON_TEXT: usize = 0x28;
const LABEL_TEXT: usize = 0x38;
const ROWS: (usize, usize, usize) = (0x6C, 0x70, 0x3C);
const SELECTED_ROW: usize = 0xA8;
/// How many rows a list shows, two bytes, then the first of those it shows.
const SHOWN_ROWS: usize = 0xA0;
/// A row of two columns keeps them apart from the row: its label and its value.
const CELLS: usize = 0x24;
const CELL_VALUE: usize = 0x20;
/// Left and top, two bytes each. A label's are left, right, top and bottom.
const BUTTON_PLACE: usize = 0x10;
const PLACE: usize = 0x14;
/// A slider's ends, whole numbers, and where it is between them.
const RANGE: (usize, usize) = (0x84, 0x88);
const SLIDER_VALUE: usize = 0x8C;
/// Whether a checkbox is ticked, which its entry keeps.
const TICKED: usize = 0x50;
const ROW_HEIGHT: u32 = 19;
/// Where a window keeps the menu cursor, left and top.
const CURSOR: usize = 0x16;
/// A point among the mods' settings, for the wheel to scroll them from.
const SETTINGS_AREA: (u32, u32) = (300, 330);
/// The main list of most menus, whose name is not in the game's program.
const MAIN_LIST: u32 = 0xB021_303F;

type Read<'a> = &'a dyn Fn(usize) -> Option<u32>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Type {
    Button,
    Label,
    List,
    Checkbox,
    Slider,
}

/// The type a control's name says it is.
fn type_of(id: u32, name: &str) -> Option<Type> {
    if id == MAIN_LIST {
        return Some(Type::List);
    }
    if name == "B_InvertMouse" {
        return Some(Type::Checkbox);
    }
    match name.split_once('_')?.0 {
        "B" => Some(Type::Button),
        "L" => Some(Type::Label),
        "S" => Some(Type::Slider),
        _ => None,
    }
}

/// Where to turn the wheel to bring a control into view, and which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    pub at: (u32, u32),
    pub up: bool,
    /// The list's scrollbar. The wheel goes to the control used last, and would
    /// change a slider's value, so this is clicked first.
    pub bar: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Control {
    pub screen: &'static str,
    pub kind: &'static str,
    pub text: String,
    /// What a list row or a slider is set to, or "on" or "off" for a checkbox.
    pub value: String,
    /// A slider's lowest and highest value.
    pub range: Option<(i32, i32)>,
    pub name: String,
    pub focused: bool,
    pub enabled: bool,
    pub x: u32,
    pub y: u32,
    /// Set when it is scrolled out of view, and then x and y are 0.
    pub scroll: Option<Scroll>,
}

/// What the menus show: the screens, and the controls of the screen on top of
/// each window.
#[derive(Debug, Default)]
pub struct Tree {
    pub screens: Vec<&'static str>,
    pub controls: Vec<Control>,
    pub coop_frame: u32,
}

/// A string object of the game's: its characters, or their address, at +4, how
/// many at +0x14 and room for how many at +0x18.
fn string(at: usize, read: Read) -> String {
    let text = || {
        let (length, room) = (read(at + 0x14)? as usize, read(at + 0x18)? as usize);
        if length == 0 || length > room || length > 200 {
            return None;
        }
        let from = if room >= 8 { read(at + 4)? as usize } else { at + 4 };
        let units: Option<Vec<u16>> = (0..length).map(|i| read(from + i * 2).map(|w| w as u16)).collect();
        Some(String::from_utf16_lossy(&units?))
    };
    text().unwrap_or_default()
}

/// Where a widget that slides in comes to rest: the point of its last keyframe.
fn rest(entry: usize, read: Read) -> Option<(u32, u32)> {
    let track = read(entry + ENTRY_TRACK).filter(|&track| track != 0)? as usize;
    let (begin, end) = (read(track + KEYFRAMES.0)? as usize, read(track + KEYFRAMES.1)? as usize);
    let count = end.checked_sub(begin)? / 4;
    if !(1..=8).contains(&count) {
        return None;
    }
    let frame = read(begin + (count - 1) * 4)? as usize;
    let point = read(read(frame + 4)? as usize + 8)?;
    Some((point & 0xFFFF, point >> 16))
}

/// A control SplinterAPI added: its name, what it is and its label.
struct Added {
    name: String,
    kind: Type,
    label: String,
}

fn added() -> HashMap<u32, Added> {
    let added = |(name, kind, label): (String, Kind, String)| {
        let kind = match kind {
            Kind::Slider => Type::Slider,
            Kind::Checkbox => Type::Checkbox,
            Kind::Button => Type::Button,
        };
        (page::crc32(&name), Added { name, kind, label })
    };
    menu::mod_controls().into_iter().map(added).collect()
}

/// The widget's table of methods tells its type. `types` holds those seen on
/// controls whose names say what they are.
fn controls(
    page: usize,
    screen: &'static str,
    names: &HashMap<u32, String>,
    mine: &HashMap<u32, Added>,
    types: &mut HashMap<u32, Type>,
    // whether a widget of the settings rows is out of sight, above or below
    hidden: &dyn Fn(usize) -> Option<bool>,
    read: Read,
) -> Vec<Control> {
    let (Some(first), Some(last)) = (read(page + ENTRIES.0), read(page + ENTRIES.1)) else { return Vec::new() };
    let count = (last.wrapping_sub(first) as usize / 4).min(300);
    let entries: Vec<(usize, u32, usize, u32)> = (0..count)
        .filter_map(|i| {
            let entry = read(first as usize + i * 4)? as usize;
            let widget = read(entry + ENTRY_WIDGET)? as usize;
            Some((entry, read(entry + ENTRY_ID)?, widget, read(widget)?))
        })
        .collect();
    for &(_, id, _, class) in &entries {
        // a mod's checkbox is named like a button, so what was added says itself
        let named = || type_of(id, names.get(&id).map_or("", String::as_str));
        if let Some(kind) = mine.get(&id).map(|added| added.kind).or_else(named) {
            types.insert(class, kind);
        }
    }
    let mut out = Vec::new();
    for (entry, id, widget, class) in entries {
        let Some(&kind) = types.get(&class) else { continue };
        let added = mine.get(&id);
        let name = added.map(|a| &a.name).or_else(|| names.get(&id)).cloned().unwrap_or_default();
        let place = |at: usize| read(widget + at).map_or((0, 0), |v| (v & 0xFFFF, v >> 16));
        let flags = read(entry + ENTRY_FLAGS).unwrap_or(0);
        let (focused, enabled) =
            if kind == Type::Label { (false, true) } else { (flags & FOCUSED != 0, flags & USABLE != 0) };
        let add = |out: &mut Vec<Control>, kind, text, focused, (x, y)| {
            out.push(Control { screen, kind, text, name: name.clone(), focused, enabled, x, y, ..Control::default() });
        };
        let before = out.len();
        match kind {
            Type::Button => add(&mut out, "button", string(widget + BUTTON_TEXT, read), focused, place(BUTTON_PLACE)),
            Type::Label => {
                let at = (place(PLACE).0, place(PLACE + 4).0);
                add(&mut out, "label", string(widget + LABEL_TEXT, read), false, at);
            }
            Type::Checkbox | Type::Slider => {
                let at = rest(entry, read).unwrap_or_else(|| place(PLACE));
                let (told, value, range) = if kind == Type::Slider {
                    let value = read(widget + SLIDER_VALUE).map(|bits| f32::from_bits(bits).to_string());
                    let range = read(widget + RANGE.0).zip(read(widget + RANGE.1));
                    ("slider", value, range.map(|(low, high)| (low as i32, high as i32)))
                } else {
                    let ticked = read(entry + TICKED).map(|v| if v & 0xFF != 0 { "on" } else { "off" });
                    ("checkbox", ticked.map(String::from), None)
                };
                let label = added.map_or_else(String::new, |a| a.label.clone());
                add(&mut out, told, label, focused, at);
                if let Some(control) = out.last_mut() {
                    control.value = value.unwrap_or_default();
                    control.range = range;
                }
            }
            Type::List if read(entry + ENTRY_SHOWN) == Some(0) => {}
            Type::List => {
                let (x, y) = place(PLACE);
                let (begin, end, size) = ROWS;
                let (Some(begin), Some(end)) = (read(widget + begin), read(widget + end)) else { continue };
                let selected = read(widget + SELECTED_ROW).map_or(0xFFFF, |v| v & 0xFFFF);
                let (shown, first) = read(widget + SHOWN_ROWS).map_or((0, 0), |v| (v & 0xFFFF, v >> 16));
                for row in 0..(end.wrapping_sub(begin) as usize / size).min(64) {
                    let at = begin as usize + row * size;
                    let mut text = string(at, read);
                    let mut value = String::new();
                    if text.is_empty() {
                        if let Some(cells) = read(at + CELLS) {
                            text = string(cells as usize, read);
                            value = string(cells as usize + CELL_VALUE, read);
                        }
                    }
                    let row = row as u32;
                    let above = row < first;
                    let off = above || (shown != 0 && row - first >= shown);
                    let at = if off { (0, 0) } else { (x, y + (row - first) * ROW_HEIGHT) };
                    add(&mut out, "item", text, focused && row == selected, at);
                    if let Some(item) = out.last_mut() {
                        item.value = value;
                        // half way down the rows the list shows
                        let at = (x + 20, y + shown * ROW_HEIGHT / 2);
                        item.scroll = off.then_some(Scroll { at, up: above, bar: None });
                    }
                }
            }
        }
        if let Some(up) = hidden(widget) {
            for control in &mut out[before..] {
                (control.x, control.y) = (0, 0);
                // the wheel is taken for these wherever it would have gone
                control.scroll = Some(Scroll { at: SETTINGS_AREA, up, bar: None });
            }
        }
    }
    give_bars(&mut out);
    out
}

/// A list's scrollbar is the slider that starts beside its first row.
fn give_bars(controls: &mut [Control]) {
    let bars: Vec<(u32, u32)> = controls.iter().filter(|c| c.kind == "slider" && c.name.is_empty()).map(|c| (c.x, c.y)).collect();
    for scroll in controls.iter_mut().filter(|c| c.kind == "item").filter_map(|c| c.scroll.as_mut()) {
        // `at` is half way down the list, and so half way down the bar
        let beside = |&&(x, y): &&(u32, u32)| x > scroll.at.0 && y <= scroll.at.1 && scroll.at.1 - y <= 120;
        scroll.bar = bars.iter().filter(beside).min_by_key(|b| b.0).map(|&(x, _)| (x + 7, scroll.at.1));
    }
}

pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The names the game's program spells out, by their numbers.
fn program_names() -> &'static HashMap<u32, String> {
    static NAMED: OnceLock<HashMap<u32, String>> = OnceLock::new();
    NAMED.get_or_init(|| {
        let base = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) } as usize;
        let read = |at: usize| unsafe { menu::probe(at) };
        // the size of the loaded program is in its header
        let size = read(base + 0x3C).and_then(|h| read(base + h as usize + 0x50)).unwrap_or(0) as usize;
        let bytes: Vec<u8> = (0..size / 4).flat_map(|i| read(base + i * 4).unwrap_or(0).to_le_bytes()).collect();
        names_in(&bytes)
    })
}

/// Every string such as "B_Join" or "L_Title".
fn names_in(bytes: &[u8]) -> HashMap<u32, String> {
    bytes
        .split(|&b| b == 0)
        .filter(|s| (3..=40).contains(&s.len()) && s[0].is_ascii_uppercase() && s.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_'))
        .filter(|s| s[1] == b'_' || (s[1].is_ascii_uppercase() && s[2] == b'_'))
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .map(|name| (page::crc32(&name), name))
        .collect()
}

pub fn read() -> Tree {
    static TYPES: Mutex<Option<HashMap<u32, Type>>> = Mutex::new(None);
    let read = |at: usize| unsafe { menu::probe(at) };
    let windows = windows();
    let mine = added();
    let mut types = lock(&TYPES);
    let types = types.get_or_insert_with(HashMap::new);
    let mut tree = Tree { coop_frame: crate::coop::frames().0, ..Tree::default() };
    let stacks: Vec<_> = windows.into_iter().map(|window| pages(window, &read)).collect();
    tree.screens = stacks.iter().flatten().map(|&(name, _)| name).collect();
    // the mouse's first, and then newest first: a screen that is in the stack of
    // one of those is not drawn from another
    let mut newer = HashSet::new();
    for open in stacks.iter().rev() {
        if let Some(&(name, page)) = open.last().filter(|(name, _)| !newer.contains(name)) {
            tree.controls.extend(controls(page, name, program_names(), &mine, types, &menu::out_of_sight, &read));
        }
        newer.extend(open.iter().map(|&(name, _)| name));
    }
    tree
}

pub fn json(c: &Control) -> String {
    // only a slider has ends
    let range = c.range.map_or_else(String::new, |(low, high)| format!(r#","min":{low},"max":{high}"#));
    let in_view = c.scroll.is_none();
    format!(
        r#"{{"screen":{},"type":"{}","text":{},"value":{},"name":{},"focused":{},"enabled":{},"inView":{in_view},"x":{},"y":{}{range}}}"#,
        quoted(c.screen), c.kind, quoted(&c.text), quoted(&c.value), quoted(&c.name), c.focused, c.enabled, c.x, c.y
    )
}

/// The screens, the co-op frame and the controls, as one line of JSON.
pub fn tree() -> String {
    let tree = read();
    let screens: Vec<String> = tree.screens.iter().map(|s| quoted(s)).collect();
    let controls: Vec<String> = tree.controls.iter().map(json).collect();
    format!(
        r#"{{"screens":[{}],"coopFrame":{},"controls":[{}]}}"#,
        screens.join(","),
        tree.coop_frame,
        controls.join(",")
    )
}

/// The name of the list in the menus' pop-up.
const POPUP_LIST: u32 = page::crc32("LST_Options");

/// The list of the pop-up that is up.
pub struct PopupList {
    widget: usize,
    pub x: i32,
    pub y: i32,
    /// The first row shown, how many are, and how many there are.
    pub first: i32,
    pub shown: i32,
    pub count: i32,
}

impl PopupList {
    /// Shows the rows from `first`, moving the highlight along if it would be
    /// out of sight, which the game would otherwise scroll back to.
    pub fn scroll_to(&self, first: i32) {
        let at = self.widget + SHOWN_ROWS + 2;
        let Some(selected) = (unsafe { menu::probe(self.widget + SELECTED_ROW) }) else { return };
        let row = (selected & 0xFFFF) as i32;
        let kept = row.clamp(first, first + self.shown - 1);
        unsafe {
            (at as *mut u16).write_unaligned(first as u16);
            if kept != row {
                ((self.widget + SELECTED_ROW) as *mut u16).write_unaligned(kept as u16);
            }
        }
    }
}

pub fn popup_list() -> Option<PopupList> {
    let read = |at: usize| unsafe { menu::probe(at) };
    let page = windows().into_iter().rev().find_map(|window| {
        pages(window, &read).last().filter(|(name, _)| *name == "P_OptionPopup").map(|&(_, page)| page)
    })?;
    let (first, last) = (read(page + ENTRIES.0)?, read(page + ENTRIES.1)?);
    let widget = (0..(last.wrapping_sub(first) / 4).min(300)).find_map(|i| {
        let entry = read((first + i * 4) as usize)? as usize;
        (read(entry + ENTRY_ID)? == POPUP_LIST).then_some(read(entry + ENTRY_WIDGET)? as usize)
    })?;
    let place = read(widget + PLACE)?;
    let rows = read(widget + SHOWN_ROWS)?;
    let (begin, end, size) = ROWS;
    Some(PopupList {
        widget,
        x: (place & 0xFFFF) as i32,
        y: (place >> 16) as i32,
        first: (rows >> 16) as i32,
        shown: (rows & 0xFFFF) as i32,
        count: (read(widget + end)?.wrapping_sub(read(widget + begin)?) as usize / size).min(64) as i32,
    })
}

/// Where the menu cursor is, for the window that opened a screen last.
pub fn cursor() -> (u32, u32) {
    windows()
        .last()
        .and_then(|&window| unsafe { menu::probe(window + CURSOR) })
        .map_or((0, 0), |v| (v & 0xFFFF, v >> 16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn a_stack_is_read_from_the_bottom_up() {
        let memory = HashMap::from([
            (0x104, 0x200),
            (0x108, 0x210),
            (0x200, 0x300),
            (0x208, 0x400),
            (0x314, page::crc32("P_MenuSolo")),
            (0x414, page::crc32("P_MsgBox")),
        ]);
        let found = pages(0x100, &|at| memory.get(&at).copied());
        assert_eq!(found, [("P_MenuSolo", 0x300), ("P_MsgBox", 0x400)]);
    }

    #[test]
    fn a_window_that_is_gone_has_no_screens() {
        assert!(pages(0x100, &|_| None).is_empty());
        assert!(pages(0x100, &|_| Some(0xFFFF_0000)).is_empty());
    }

    /// A string object at `at` holding `text` elsewhere.
    fn put(memory: &mut HashMap<usize, u32>, at: usize, buffer: usize, text: &str) {
        memory.insert(at + 4, buffer as u32);
        memory.insert(at + 0x14, text.len() as u32);
        memory.insert(at + 0x18, 15);
        for (i, unit) in text.encode_utf16().enumerate() {
            memory.insert(buffer + i * 2, u32::from(unit));
        }
    }

    #[test]
    fn controls_are_read_with_their_types_texts_and_focus() {
        let mut m = HashMap::from([(0x108, 0x200), (0x10C, 0x208), (0x200, 0x1000), (0x204, 0x2000)]);
        // a list with two rows, the second selected, and a button
        m.extend([(0x1004, MAIN_LIST), (0x1008, 0x3000), (0x1018, 1), (0x104C, 0xB), (0x3000, 0xAA)]);
        m.extend([(0x3014, 0x00E1_0123), (0x306C, 0x5000), (0x3070, 0x5078), (0x30A8, 1)]);
        m.extend([(0x2004, page::crc32("B_Join")), (0x2008, 0x4000), (0x204C, 0), (0x4000, 0xBB), (0x4010, 0x00F0_003C)]);
        put(&mut m, 0x5000, 0x6000, "SOLO");
        put(&mut m, 0x503C, 0x6100, "COOP");
        put(&mut m, 0x4028, 0x6200, "JOIN");
        let names = names_in(b"junk\0B_Join\0L_Title\0");
        let found = controls(0x100, "P_MenuCoop", &names, &HashMap::new(), &mut HashMap::new(), &|_| None, &|at| m.get(&at).copied());
        let told: Vec<_> = found.iter().map(|c| (c.kind, c.text.as_str(), c.focused, c.enabled, c.x, c.y)).collect();
        assert_eq!(
            told,
            [("item", "SOLO", false, true, 291, 225), ("item", "COOP", true, true, 291, 244), ("button", "JOIN", false, false, 60, 240)]
        );
    }

    #[test]
    fn a_closed_drop_down_has_no_rows_and_a_slider_is_where_it_slides_to() {
        let mut m = HashMap::from([(0x108, 0x200), (0x10C, 0x208), (0x200, 0x1000), (0x204, 0x2000)]);
        m.extend([(0x1004, MAIN_LIST), (0x1008, 0x3000), (0x1018, 0), (0x3000, 0xAA)]);
        m.extend([(0x306C, 0x5000), (0x3070, 0x503C)]);
        put(&mut m, 0x5000, 0x6000, "640 X 480");
        m.extend([(0x2004, page::crc32("S_contrast")), (0x2008, 0x4000), (0x200C, 0x7000), (0x204C, 2), (0x4000, 0xBB)]);
        // two keyframes, the second where it stays
        m.extend([(0x7004, 0x7100), (0x7008, 0x7108), (0x7104, 0x7200), (0x7204, 0x7300), (0x7308, 0x010E_0050)]);
        let names = names_in(b"S_contrast\0");
        let found = controls(0x100, "P_DisplaySettings", &names, &HashMap::new(), &mut HashMap::new(), &|_| None, &|at| m.get(&at).copied());
        let told: Vec<_> = found.iter().map(|c| (c.kind, c.x, c.y)).collect();
        assert_eq!(told, [("slider", 80, 270)]);
    }

    #[test]
    fn a_slider_tells_its_value_and_ends_and_a_checkbox_its_state() {
        let mut m = HashMap::from([(0x108, 0x200), (0x10C, 0x208), (0x200, 0x1000), (0x204, 0x2000)]);
        m.extend([(0x1004, page::crc32("S_ModSlider0")), (0x1008, 0x3000), (0x104C, 2), (0x3000, 0xAA)]);
        m.extend([(0x3014, 0x010E_0038), (0x3084, -5i32 as u32), (0x3088, 200), (0x308C, 62.5f32.to_bits())]);
        m.extend([(0x2004, page::crc32("B_ModCheckbox1")), (0x2008, 0x4000), (0x204C, 2), (0x2050, 1), (0x4000, 0xBB)]);
        m.insert(0x4014, 0x0140_0212);
        let mine = |name: &str, kind, label: &str| (page::crc32(name), Added { name: name.into(), kind, label: label.into() });
        let mine = HashMap::from([
            mine("S_ModSlider0", Type::Slider, "SPEED"),
            mine("B_ModCheckbox1", Type::Checkbox, "UNSEEN"),
        ]);
        let found = controls(0x100, "P_Controls_keyboard", &HashMap::new(), &mine, &mut HashMap::new(), &|_| None, &|at| m.get(&at).copied());
        let told: Vec<_> = found.iter().map(|c| (c.kind, c.text.as_str(), c.value.as_str(), c.range)).collect();
        assert_eq!(told, [("slider", "SPEED", "62.5", Some((-5, 200))), ("checkbox", "UNSEEN", "on", None)]);
        assert!(json(&found[0]).ends_with(r#""min":-5,"max":200}"#));
        assert!(!json(&found[1]).contains("min"));
    }

    #[test]
    fn rows_scrolled_out_of_a_list_say_which_way_they_are() {
        let mut m = HashMap::from([(0x108, 0x200), (0x10C, 0x204), (0x200, 0x1000)]);
        // four rows, of which two show, from the second on
        m.extend([(0x1004, MAIN_LIST), (0x1008, 0x3000), (0x1018, 1), (0x104C, 2), (0x3000, 0xAA)]);
        m.extend([(0x3014, 0x0064_0035), (0x306C, 0x5000), (0x3070, 0x50F0), (0x30A0, 0x0001_0002)]);
        let found = controls(0x100, "P_MenuCoop", &HashMap::new(), &HashMap::new(), &mut HashMap::new(), &|_| None, &|at| m.get(&at).copied());
        let told: Vec<_> = found.iter().map(|c| (c.y, c.scroll.map(|s| s.up))).collect();
        assert_eq!(told, [(0, Some(true)), (100, None), (119, None), (0, Some(false))]);
        assert!(json(&found[0]).contains(r#""inView":false"#));
    }

    #[test]
    fn a_list_is_given_the_scrollbar_beside_it() {
        let item = Control { kind: "item", scroll: Some(Scroll { at: (73, 199), up: false, bar: None }), ..Control::default() };
        let slider = |name: &str, x, y| Control { kind: "slider", name: name.into(), x, y, ..Control::default() };
        let mut controls = [item, slider("S_ModScroll", 574, 150), slider("", 572, 102), slider("", 572, 300)];
        give_bars(&mut controls);
        assert_eq!(controls[0].scroll.unwrap().bar, Some((579, 199)));
    }

    #[test]
    fn a_labels_top_comes_after_its_right_edge() {
        let mut m = HashMap::from([(0x108, 0x200), (0x10C, 0x204), (0x200, 0x1000)]);
        m.extend([(0x1004, page::crc32("L_Title")), (0x1008, 0x3000), (0x3000, 0xAA)]);
        m.extend([(0x3014, 0x0143_0037), (0x3018, 0x0038_0028)]);
        put(&mut m, 0x3038, 0x6000, "SETTINGS");
        let names = names_in(b"L_Title\0");
        let found = controls(0x100, "P_DisplaySettings", &names, &HashMap::new(), &mut HashMap::new(), &|_| None, &|at| m.get(&at).copied());
        assert_eq!((found[0].text.as_str(), found[0].x, found[0].y), ("SETTINGS", 55, 40));
    }

    #[test]
    fn text_is_quoted_for_json() {
        assert_eq!(quoted("a\"b\\c\n"), r#""a\"b\\c ""#);
    }
}
