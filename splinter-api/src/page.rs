//! Adds mods' settings to the game's keyboard and mouse settings.
//!
//! The menu pages are binary files in the game's data. The one with the settings
//! is edited in memory as the game loads it: the widgets of the mouse sensitivity
//! slider, or of the "invert mouse" checkbox, are copied for each mod setting,
//! the slider moves up, and the list of key bindings above shows fewer rows to
//! make room. With more rows
//! than fit between that list and the buttons, a scrollbar is added, and the menu
//! hooks move the rows while the game runs. Widgets are identified by a type
//! number and the CRC-32 of their name, and positions are 16-bit coordinates on a
//! 640x480 page.

/// Before its first page a file says how many objects of each kind to set aside
/// memory for: this many numbers, then two more. The game reserves exactly that,
/// and corrupts its memory when a page has more.
const POOLS: usize = 35;
/// Added to each count for every mod setting, and once more for a scrollbar:
/// comfortably more than their widgets need. A count of zero stays zero: giving such a pool memory makes the game crash when it frees
/// its menus, on loading a mission or quitting.
const SPARE: u32 = 32;

const LABEL_TYPE: u32 = 8;
const SLIDER_TYPE: u32 = 12;
const LINE_TYPE: u32 = 5;
const CHECKBOX_TYPE: u32 = 3;
const LIST_TYPE: u32 = 10;
const BUTTON_TYPE: u32 = 2;
/// The button that is copied: it does nothing by itself, where the others have
/// what they open written in the file.
const TEMPLATE_BUTTON: u32 = crc32("B_Save");
/// The one after it in the file, which is also to its right.
const AFTER_TEMPLATE: u32 = crc32("B_Reset");
/// Where the down arrow goes from the template.
const UNDER_TEMPLATE: u32 = 0xc46b_4a04;
/// Where the template and a mod's button are, left and top. A mod's is under the
/// sensitivity slider's row, centred like the joystick button.
const TEMPLATE_AT: [u16; 2] = [143, 420];
const BUTTON_AT: [u16; 2] = [231, 321];
/// A widget that only marks an area of the screen.
const AREA_TYPE: u32 = 0;
/// The unnamed one the file keeps between "invert mouse" and its box.
const INVERT_AREA: u32 = 0x8efd_67a5;

/// The separator above the sensitivity slider, and the one after it. They have
/// no names in the game's code, only these hashes.
const LINE_ABOVE: u32 = 0xaee3_de8f;
const LINE_ABOVE_NEXT: u32 = 0xd9e4_ee19;

/// The scrollbar of the key list, and the small page its track is drawn from.
/// Both have no names in the game's code. The joystick settings use the same
/// track, so the shorter one is a copy.
const SCROLLBAR: u32 = 0x5e44_713f;
const TRACK: u32 = 0xd12d_56a5;
const SHORT_TRACK: &str = "P_ModSliderTrack";

/// The nameless page a slider's bar is drawn from, shared with other settings
/// pages. With a scrollbar beside them the rows' sliders use a shorter copy.
const BAR: u32 = 0x82cb_a390;
const SHORT_BAR: &str = "P_ModSliderShortBar";
/// How much shorter, and how far the values beside them move left, so that the
/// scrollbar does not cover them.
const NARROWER: u16 = 12;

/// The top and bottom of the area the settings rows are in.
const AREA: std::ops::RangeInclusive<u16> = 260..=401;

/// Whether a height on the page is beside the settings rows.
pub fn in_area(y: u16) -> bool {
    AREA.contains(&y)
}

/// The "invert mouse" checkbox below the sliders.
const CHECKBOX: u32 = crc32("B_InvertMouse");

/// The height of a slider's row, and how far the original slider moves up.
pub const ROW_HEIGHT: u16 = 55;
const SHIFT: u16 = ROW_HEIGHT;
/// How much lower the file has "invert mouse" than a setting's name.
const INVERT_DROP: i32 = 375 - 319;
/// Added to the height of a widget to put it out of sight.
pub const HIDDEN: u16 = 1000;
/// Rows of key bindings shown, down from 14.
const ROWS: u8 = 10;
const LISTS: [&str; 5] =
    ["Lst_ControlTitles", "Lst_ControlNames", "Lst_ControlItemA", "Lst_ControlItemB", "Lst_ControlItemC"];

/// The scrollbar of the settings rows.
pub const SCROLL: &str = "S_ModScroll";
const SCROLL_TRACK: &str = "P_ModScrollTrack";

/// The button below the settings, where the down arrow goes from the last one.
const BELOW: u32 = crc32("B_Joystick");

/// What sort of control a mod setting has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Slider,
    Checkbox,
    Button,
}

/// The name of the control of a mod setting.
pub fn control_name(setting: usize, kind: Kind) -> String {
    match kind {
        Kind::Slider => slider_name(setting),
        Kind::Checkbox => format!("B_ModCheckbox{setting}"),
        Kind::Button => format!("B_ModButton{setting}"),
    }
}

/// The names of the widgets of a mod setting, numbered from 0.
pub fn slider_name(setting: usize) -> String {
    format!("S_ModSlider{setting}")
}
pub fn value_name(setting: usize) -> String {
    format!("L_ModSliderValue{setting}")
}
fn label_name(setting: usize) -> String {
    format!("L_ModSliderLabel{setting}")
}
fn line_name(setting: usize) -> String {
    format!("L_ModSliderLine{setting}")
}

/// What a widget is to its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The separator on top of the row.
    Line,
    Name,
    /// The slider, checkbox or button, and any value beside it.
    Control,
}

/// How the game holds where a widget is drawn, as 16-bit numbers. Each starts
/// with the left edge, which tells whether the right thing was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// x, y: sliders, checkboxes and buttons.
    Point(u16),
    /// left, right, top, bottom: labels and lines.
    Box(u16),
}

impl Shape {
    pub const fn left(self) -> u16 {
        match self {
            Shape::Point(left) | Shape::Box(left) => left,
        }
    }

    /// Which of the numbers are heights.
    pub const fn heights(self) -> &'static [usize] {
        match self {
            Shape::Point(_) => &[1],
            Shape::Box(_) => &[2, 3],
        }
    }
}

/// The rows are numbered down the area: the game's mouse sensitivity, the mod
/// settings, and the game's "invert mouse".
pub struct Widget {
    pub row: usize,
    pub part: Part,
    pub id: u32,
    pub shape: Shape,
}

/// Every widget that moves when the area scrolls, with these mod settings.
pub fn widgets(kinds: &[Kind]) -> Vec<Widget> {
    use Part::*;
    use Shape::{Box, Point};
    let settings = kinds.len();
    let values = Box(if last_offset(settings) > 0 { 564 - NARROWER } else { 564 });
    let mut all = Vec::new();
    let mut row = |row, parts: &[(Part, u32, Shape)]| {
        all.extend(parts.iter().map(|&(part, id, shape)| Widget { row, part, id, shape }))
    };
    row(0, &[
        (Line, LINE_ABOVE, Box(53)),
        (Name, crc32("L_SensitivityMouse"), Box(56)),
        (Control, crc32("S_Sensitivity"), Point(56)),
        (Control, crc32("L_SensitivityValue"), values),
    ]);
    for (i, &kind) in kinds.iter().enumerate() {
        if kind == Kind::Button {
            // its text is its name
            row(i + 1, &[
                (Line, crc32(&line_name(i)), Box(53)),
                (Control, crc32(&control_name(i, kind)), Point(BUTTON_AT[0])),
            ]);
            continue;
        }
        // where the slider is, or the box of a checkbox, and the value beside it
        let (control, value) = match kind {
            Kind::Slider => (Point(56), values),
            Kind::Checkbox => (Point(530), Box(552)),
            Kind::Button => unreachable!(),
        };
        row(i + 1, &[
            (Line, crc32(&line_name(i)), Box(53)),
            (Name, crc32(&label_name(i)), Box(56)),
            (Control, crc32(&control_name(i, kind)), control),
            (Control, crc32(&value_name(i)), value),
        ]);
    }
    // its separator stays: there is always one in that place
    row(settings + 1, &[
        (Name, crc32("L_InvertMouse"), Box(56)),
        (Control, CHECKBOX, Point(530)),
        (Control, crc32("L_InvertMouseValue"), Box(552)),
    ]);
    all
}

/// How far the area scrolls, in rows. One mod setting fits without scrolling.
pub const fn last_offset(settings: usize) -> usize {
    if settings < 2 {
        0
    } else {
        settings - 1
    }
}

/// The place in the area where the file puts the widgets of a row: the top one,
/// the second, or the half row at the bottom.
const fn home(row: usize, settings: usize) -> usize {
    if row == 0 {
        0
    } else if row == settings + 1 {
        2
    } else {
        1
    }
}

/// Whether a row is only as tall as the half row: a checkbox or a button.
fn short(row: usize, kinds: &[Kind]) -> bool {
    row == kinds.len() + 1
        || row.checked_sub(1).and_then(|i| kinds.get(i)).is_some_and(|&kind| kind != Kind::Slider)
}

/// The place a widget has when the area is scrolled down `offset` rows, or `None`
/// when it is out of sight. The half row has room for the whole of a checkbox or
/// button, and only for the name of a slider.
fn place(row: usize, part: Part, offset: usize, kinds: &[Kind]) -> Option<usize> {
    let place = row.checked_sub(offset)?;
    let shown = match place {
        0 | 1 => true,
        2 => short(row, kinds) || part != Part::Control,
        _ => false,
    };
    shown.then_some(place)
}

/// Whether a widget is out of sight at this scroll position, and if so whether
/// it is above what shows.
pub fn out_of_sight(row: usize, part: Part, offset: usize, kinds: &[Kind]) -> Option<bool> {
    place(row, part, offset, kinds).is_none().then_some(row < offset)
}

/// The height to give a widget when the area is scrolled down `offset` rows, from
/// the height the file gave it.
pub fn height(file: u16, row: usize, part: Part, offset: usize, kinds: &[Kind]) -> u16 {
    // the file puts some widgets out of sight to begin with
    let base = i32::from(file % HIDDEN);
    let at_home = home(row, kinds.len()) as i32;
    match place(row, part, offset, kinds) {
        Some(place) => (base + (place as i32 - at_home) * i32::from(ROW_HEIGHT)) as u16,
        None => file % HIDDEN + HIDDEN,
    }
}

/// Where to scroll to so that a row's control is in sight.
pub fn reveal(row: usize, offset: usize, kinds: &[Kind]) -> usize {
    if place(row, Part::Control, offset, kinds).is_some() {
        offset
    } else if row < offset {
        row
    } else {
        row.saturating_sub(1).min(last_offset(kinds.len()))
    }
}

pub const fn crc32(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut crc = u32::MAX;
    let mut i = 0;
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            bit += 1;
        }
        i += 1;
    }
    !crc
}

fn find(data: &[u8], wanted: &[u8]) -> Option<usize> {
    data.windows(wanted.len()).position(|w| w == wanted)
}

/// Where the widget of this type and name hash starts.
fn widget(data: &[u8], kind: u32, id: u32) -> Option<usize> {
    find(data, &[kind.to_le_bytes(), id.to_le_bytes()].concat())
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Replaces every occurrence of `old`, which is at least one, with `new`.
fn replace(data: &mut Vec<u8>, old: &[u8], new: &[u8]) -> Option<()> {
    let mut from = find(data, old)?;
    loop {
        data.splice(from..from + old.len(), new.iter().copied());
        from += new.len();
        match find(&data[from..], old) {
            Some(next) => from += next,
            None => return Some(()),
        }
    }
}

/// Where the arrow keys go from a widget: it ends with the widgets above and
/// below it, each a 1 followed by the name hash.
fn relink(record: &mut Vec<u8>, from: u32, to: u32) -> Option<()> {
    let link = |id: u32| [&[1][..], &id.to_le_bytes()].concat();
    replace(record, &link(from), &link(to))
}

/// Moves a widget down, or up, given its coordinates and which are vertical.
fn moved(record: &[u8], coordinates: &[u16], vertical: &[usize], by: i32) -> Option<Vec<u8>> {
    let mut new = coordinates.to_vec();
    for &i in vertical {
        new[i] = (i32::from(new[i]) + by) as u16;
    }
    let mut record = record.to_vec();
    replace(&mut record, &words(coordinates), &words(&new))?;
    Some(record)
}

fn renamed(record: &[u8], name: &str) -> Vec<u8> {
    let mut copy = record.to_vec();
    copy[4..8].copy_from_slice(&crc32(name).to_le_bytes());
    copy
}

/// A length followed by UTF-16.
fn text(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    [(units.len() as u32).to_le_bytes().to_vec(), words(&units)].concat()
}

/// Makes room for more objects in every pool the file declares.
fn enlarge_pools(file: &mut [u8], spare: u32, pages_added: u32) -> Option<()> {
    // a page is its name hash, its type (10) and four empty bytes
    let first_page = find(file, &[10, 0, 0, 0, 0, 0, 0, 0])?.checked_sub(4)?;
    let table = first_page.checked_sub((POOLS + 2) * 4)?;
    for count in file[table..table + POOLS * 4].chunks_exact_mut(4) {
        let value = u32::from_le_bytes([count[0], count[1], count[2], count[3]]);
        // anything this large is not a count, so this is not the table
        if value > 0x1_0000 {
            return None;
        }
        if value > 0 {
            count.copy_from_slice(&(value + spare).to_le_bytes());
        }
    }
    // the first of the two other numbers is how many pages there are
    let pages = table + POOLS * 4;
    let count = u32::from_le_bytes(file[pages..pages + 4].try_into().ok()?).checked_add(pages_added)?;
    file[pages..pages + 4].copy_from_slice(&count.to_le_bytes());
    Some(())
}

/// Where the page after the one starting before `from` starts. A page is a
/// number, its name hash, its type (10), four empty bytes, how many widgets it
/// has and then those.
fn next_page(file: &[u8], from: usize) -> Option<usize> {
    let number = |at: usize| file.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    (from..file.len()).find_map(|at| {
        let header = number(at)? == 10
            && number(at + 4)? == 0
            && (1..=64).contains(&number(at + 8)?)
            && number(at.checked_sub(8)?)? <= 1000;
        header.then(|| at - 8)
    })
}

/// A copy of a page under another name, and where to put it: after the original.
fn copy_page(file: &[u8], id: u32, name: &str) -> Option<(usize, Vec<u8>)> {
    let header = [id, 10, 0].map(u32::to_le_bytes).concat();
    let start = find(file, &header)?.checked_sub(4)?;
    let end = next_page(file, start + 16)?;
    let mut page = file.get(start..end)?.to_vec();
    page[4..8].copy_from_slice(&crc32(name).to_le_bytes());
    Some((end, page))
}

/// Replaces a shape of a page, given as left, right, top and bottom.
fn reshape(page: &mut Vec<u8>, old: [u16; 4], new: [u16; 4]) -> Option<()> {
    replace(page, &words(&old), &words(&new))
}

/// A copy of the key list's track with another length.
fn track(file: &[u8], name: &str, length: u16) -> Option<(usize, Vec<u8>)> {
    let (end, mut page) = copy_page(file, TRACK, name)?;
    reshape(&mut page, [0xFFFF, 14, 0, 188], [0xFFFF, 14, 0, length])?;
    Some((end, page))
}

/// A shorter copy of a slider's bar: its two edges, its filling and the mark at
/// its right end.
fn short_bar(file: &[u8]) -> Option<(usize, Vec<u8>)> {
    let (end, mut page) = copy_page(file, BAR, SHORT_BAR)?;
    for [left, right, top, bottom] in [[0, 475, 0, 1], [0, 475, 10, 11], [3, 472, 3, 8]] {
        reshape(&mut page, [left, right, top, bottom], [left, right - NARROWER, top, bottom])?;
    }
    reshape(&mut page, [474, 475, 1, 10], [474 - NARROWER, 475 - NARROWER, 1, 10])?;
    Some((end, page))
}

/// The settings page with each of `added` settings, a title and a sort of
/// control, or `None` if the file is not laid out as expected.
pub fn add_settings(file: &[u8], added: &[(String, Kind)]) -> Option<Vec<u8>> {
    let settings = added.len();
    if settings == 0 {
        return Some(file.to_vec());
    }
    let scrolls = last_offset(settings) > 0;
    // The file holds several pages, which share some widgets: only look at this
    // one. Its name hash and type are followed by the number of widgets.
    let header = [&crc32("P_Controls_keyboard").to_le_bytes()[..], &[10, 0, 0, 0, 0, 0, 0, 0]].concat();
    let start = find(file, &header)?;
    let page = &file[start..];
    // a slider is a line, a name, a control and a value, a checkbox has an area
    // too, and a button is just a line and itself
    let widgets: usize = added
        .iter()
        .map(|s| match s.1 {
            Kind::Slider => 4,
            Kind::Checkbox => 5,
            Kind::Button => 2,
        })
        .sum();
    let more = u32::try_from(widgets).ok()? + u32::from(scrolls);
    let count = u32::from_le_bytes(page.get(header.len()..header.len() + 4)?.try_into().ok()?) + more;

    let line = widget(page, LINE_TYPE, LINE_ABOVE)?;
    let line_end = widget(page, LINE_TYPE, LINE_ABOVE_NEXT)?;
    let label = widget(page, LABEL_TYPE, crc32("L_SensitivityMouse"))?;
    let slider = widget(page, SLIDER_TYPE, crc32("S_Sensitivity"))?;
    let value = widget(page, LABEL_TYPE, crc32("L_SensitivityValue"))?;
    let end = widget(page, LABEL_TYPE, crc32("L_InvertMouse"))?;
    if !(line < line_end && line_end < label && label < slider && slider < value && value < end) {
        return None;
    }

    // everything between the two parts that change, with shorter lists
    let mut middle = page[line_end..label].to_vec();
    for name in LISTS {
        let start = widget(&middle, LIST_TYPE, crc32(name))?;
        // top of the list, four empty bytes, then the number of rows
        let rows = [&words(&[104])[..], &[0; 6], &[14, 0, 0, 0]].concat();
        let window = &middle[start..middle.len().min(start + 100)];
        let at = start + find(window, &rows)? + 8;
        middle[at] = ROWS;
    }
    // the fourth part of the list's scrollbar is its track
    let bar = widget(&middle, SLIDER_TYPE, SCROLLBAR)?;
    let at = bar + find(&middle[bar..], &TRACK.to_le_bytes())?;
    middle[at..at + 4].copy_from_slice(&crc32(SHORT_TRACK).to_le_bytes());

    let (old_line, old_label) = (&page[line..line_end], &page[label..slider]);
    let (mut old_slider, mut old_value) = (page[slider..value].to_vec(), page[value..end].to_vec());
    // left, right, top, bottom of the number beside a slider
    let mut number = [564, 584, 342, 362];
    if scrolls {
        replace(&mut old_slider, &BAR.to_le_bytes(), &crc32(SHORT_BAR).to_le_bytes())?;
        let narrow = [number[0] - NARROWER, number[1] - NARROWER, number[2], number[3]];
        reshape(&mut old_value, number, narrow)?;
        number = narrow;
    }
    let (old_slider, old_value) = (&old_slider[..], &old_value[..]);

    // the "invert mouse" row: its name, box and ON or OFF
    let checkbox = end + widget(&page[end..], CHECKBOX_TYPE, CHECKBOX)?;
    let invert_value = end + widget(&page[end..], LABEL_TYPE, crc32("L_InvertMouseValue"))?;
    let below = end + widget(&page[end..], BUTTON_TYPE, BELOW)?;
    if !(end < checkbox && checkbox < invert_value && invert_value < below) {
        return None;
    }
    let (old_name, old_box, old_state) = (&page[end..checkbox], &page[checkbox..invert_value], &page[invert_value..below]);

    let save = widget(page, BUTTON_TYPE, TEMPLATE_BUTTON)?;
    let save_end = save + widget(&page[save..], BUTTON_TYPE, AFTER_TEMPLATE)?;
    let old_button = &page[save..save_end];

    // the arrow keys go down the rows in order, and from the last to the checkbox
    let list = crc32("Lst_ControlItemA");
    let original = crc32("S_Sensitivity");
    let controls: Vec<u32> = added.iter().enumerate().map(|(i, s)| crc32(&control_name(i, s.1))).collect();
    let mut moved_slider = moved(old_slider, &[56, 345], &[1], -i32::from(SHIFT))?;
    relink(&mut moved_slider, CHECKBOX, controls[0])?;

    let mut rows = Vec::new();
    for (i, (title, kind)) in added.iter().enumerate() {
        // the first takes the original's place; the others wait out of sight
        let by = if i == 0 { 0 } else { i32::from(HIDDEN) };
        let above = if i == 0 { original } else { controls[i - 1] };
        let next = controls.get(i + 1).copied().unwrap_or(CHECKBOX);
        rows.extend(moved(&renamed(old_line, &line_name(i)), &[53, 588, 315, 316], &[2, 3], by)?);
        match kind {
            Kind::Slider => {
                let mut label = renamed(old_label, &label_name(i));
                replace(&mut label, &text("_MOUSE SENSITIVITY_"), &text(title))?;
                let mut slider = renamed(old_slider, &slider_name(i));
                relink(&mut slider, CHECKBOX, next)?;
                relink(&mut slider, list, above)?;
                rows.extend(moved(&label, &[56, 347, 319, 339], &[2, 3], by)?);
                rows.extend(moved(&slider, &[56, 345], &[1], by)?);
                rows.extend(moved(&renamed(old_value, &value_name(i)), &number, &[2, 3], by)?);
            }
            Kind::Checkbox => {
                // the game's is lower down the page than the row it goes in
                let by = by - INVERT_DROP;
                let mut label = renamed(old_name, &label_name(i));
                let area = widget(&label, AREA_TYPE, INVERT_AREA)?;
                label[area + 4..area + 8].copy_from_slice(&crc32(&format!("A_ModCheckboxArea{i}")).to_le_bytes());
                replace(&mut label, &text("_INVERT MOUSE_"), &text(title))?;
                // it slides in from a unit to the right
                label = moved(&label, &[56, 347, 375, 395], &[2, 3], by)?;
                label = moved(&label, &[57, 347, 375, 395], &[2, 3], by)?;
                let mut tick = renamed(old_box, &control_name(i, *kind));
                relink(&mut tick, BELOW, next)?;
                relink(&mut tick, original, above)?;
                rows.extend(label);
                rows.extend(moved(&tick, &[530, 382], &[1], by)?);
                rows.extend(moved(&renamed(old_state, &value_name(i)), &[552, 584, 377, 398], &[2, 3], by)?);
            }
            Kind::Button => {
                let mut button = renamed(old_button, &control_name(i, *kind));
                replace(&mut button, &text("_SAVE_"), &text(title))?;
                // the down link first: what is below may be the joystick button,
                // which is also above the template
                relink(&mut button, UNDER_TEMPLATE, next)?;
                relink(&mut button, BELOW, above)?;
                // nothing to its right
                replace(&mut button, &[&[1][..], &AFTER_TEMPLATE.to_le_bytes()].concat(), &[0])?;
                let at = [BUTTON_AT[0], (i32::from(BUTTON_AT[1]) + if i == 0 { 0 } else { i32::from(HIDDEN) }) as u16];
                replace(&mut button, &words(&TEMPLATE_AT), &words(&at))?;
                rows.extend(button);
            }
        }
    }
    if scrolls {
        // the key list's scrollbar, copied and moved beside the rows; it ends
        // where the next widget's preamble names its area
        let bar = widget(&middle, SLIDER_TYPE, SCROLLBAR)?;
        let bar_end = bar + widget(&middle[bar..], 0, crc32("A_OverArea"))?;
        let mut scroll = renamed(&middle[bar..bar_end], SCROLL);
        replace(&mut scroll, &words(&[572, 104]), &words(&[574, 264]))?;
        replace(&mut scroll, &words(&[572, 102]), &words(&[574, 262]))?;
        replace(&mut scroll, &crc32(SHORT_TRACK).to_le_bytes(), &crc32(SCROLL_TRACK).to_le_bytes())?;
        rows.extend(scroll);
    }

    let mut rest = page[end..checkbox].to_vec();
    // the checkbox's own link up is the first one after it starts
    let up = [&[1][..], &original.to_le_bytes()].concat();
    let at = checkbox + find(&page[checkbox..], &up)?;
    rest.extend(&page[checkbox..at]);
    rest.push(1);
    rest.extend(controls[settings - 1].to_le_bytes());
    rest.extend(&page[at + up.len()..]);

    let up_by = -i32::from(SHIFT);
    let mut out = [
        &page[..line],
        &moved(old_line, &[53, 588, 315, 316], &[2, 3], up_by)?,
        &middle,
        &moved(old_label, &[56, 347, 319, 339], &[2, 3], up_by)?,
        &moved_slider,
        &moved(old_value, &number, &[2, 3], up_by)?,
        &rows,
        &rest,
    ]
    .concat();

    out[header.len()..header.len() + 4].copy_from_slice(&count.to_le_bytes());
    let mut pages_added = 0;
    let (end, copy) = track(&out, SHORT_TRACK, 188 - SHIFT)?;
    out.splice(end..end, copy);
    pages_added += 1;
    if scrolls {
        let (end, copy) = track(&out, SCROLL_TRACK, 116)?;
        out.splice(end..end, copy);
        let (end, copy) = short_bar(&out)?;
        out.splice(end..end, copy);
        pages_added += 2;
    }
    let mut head = file[..start].to_vec();
    let spare = SPARE.checked_mul(u32::try_from(settings).ok()? + u32::from(scrolls))?;
    enlarge_pools(&mut head, spare, pages_added)?;
    out.splice(..0, head);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u32, id: u32, body: &[u8]) -> Vec<u8> {
        [&kind.to_le_bytes()[..], &id.to_le_bytes(), body].concat()
    }

    fn links(ids: &[u32]) -> Vec<u8> {
        ids.iter().flat_map(|id| [&[1][..], &id.to_le_bytes()].concat()).collect()
    }

    /// A page with just the parts that are read, not the game's own data.
    fn page() -> Vec<u8> {
        // the pool sizes and the two numbers after them
        let mut page: Vec<u8> = (0..POOLS as u32 + 2).flat_map(u32::to_le_bytes).collect();
        // an earlier page with the same separator, which must be left alone
        page.extend([1, 10, 0].map(u32::to_le_bytes).concat());
        page.extend(record(LINE_TYPE, LINE_ABOVE, &words(&[1, 2, 3, 4])));
        page.extend([crc32("P_Controls_keyboard"), 10, 0, 41].map(u32::to_le_bytes).concat());
        page.extend(record(LINE_TYPE, LINE_ABOVE, &words(&[53, 588, 315, 316])));
        page.extend(record(LINE_TYPE, LINE_ABOVE_NEXT, &[]));
        let save = [
            words(&TEMPLATE_AT),
            text("_SAVE_"),
            links(&[crc32("Lst_ControlItemA"), BELOW, UNDER_TEMPLATE, AFTER_TEMPLATE]),
        ]
        .concat();
        page.extend(record(BUTTON_TYPE, TEMPLATE_BUTTON, &save));
        page.extend(record(BUTTON_TYPE, AFTER_TEMPLATE, &[]));
        let bar = [TRACK.to_le_bytes().to_vec(), words(&[572, 104, 572, 102])].concat();
        page.extend(record(SLIDER_TYPE, SCROLLBAR, &bar));
        page.extend(record(0, crc32("A_OverArea"), &[]));
        for name in LISTS {
            page.extend(record(LIST_TYPE, crc32(name), &[&words(&[53, 104])[..], &[0; 6], &[14, 0, 0, 0]].concat()));
        }
        let title = [words(&[56, 347, 319, 339]), text("_MOUSE SENSITIVITY_")].concat();
        page.extend(record(LABEL_TYPE, crc32("L_SensitivityMouse"), &title));
        let around = [BAR.to_le_bytes().to_vec(), links(&[crc32("Lst_ControlItemA"), CHECKBOX])].concat();
        page.extend(record(SLIDER_TYPE, crc32("S_Sensitivity"), &[words(&[56, 345]), around].concat()));
        page.extend(record(LABEL_TYPE, crc32("L_SensitivityValue"), &words(&[564, 584, 342, 362])));
        let slides = [words(&[56, 347, 375, 395]), words(&[57, 347, 375, 395]), text("_INVERT MOUSE_")].concat();
        page.extend(record(LABEL_TYPE, crc32("L_InvertMouse"), &slides));
        page.extend(record(AREA_TYPE, INVERT_AREA, &[]));
        let tick = [words(&[530, 382]), links(&[crc32("S_Sensitivity"), BELOW])].concat();
        page.extend(record(CHECKBOX_TYPE, CHECKBOX, &tick));
        page.extend(record(LABEL_TYPE, crc32("L_InvertMouseValue"), &words(&[552, 584, 377, 398])));
        page.extend(record(BUTTON_TYPE, BELOW, &[]));
        page.extend([1, TRACK, 10, 0, 1].map(u32::to_le_bytes).concat());
        page.extend(words(&[0xFFFF, 14, 0, 188]));
        // the slider's bar
        page.extend([1, BAR, 10, 0, 5].map(u32::to_le_bytes).concat());
        for shape in [[0, 475, 0, 1], [0, 475, 10, 11], [3, 472, 3, 8], [0, 1, 1, 10], [474, 475, 1, 10]] {
            page.extend(words(&shape));
        }
        page.extend([4, 0, 10, 0, 1].map(u32::to_le_bytes).concat());
        page
    }

    #[test]
    fn crc_matches_the_game() {
        assert_eq!(crc32("S_Sensitivity"), 0xe450_494c);
    }

    fn of(kinds: &[Kind]) -> Vec<(String, Kind)> {
        kinds.iter().enumerate().map(|(i, &kind)| (format!("SETTING {i}"), kind)).collect()
    }

    fn titles(count: usize) -> Vec<(String, Kind)> {
        of(&vec![Kind::Slider; count])
    }

    fn sliders(count: usize) -> Vec<Kind> {
        vec![Kind::Slider; count]
    }

    fn number(data: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
    }

    fn widgets_on_page(data: &[u8]) -> u32 {
        number(data, find(data, &crc32("P_Controls_keyboard").to_le_bytes()).unwrap() + 12)
    }

    /// The vertical position of the slider of this name.
    fn slider_y(data: &[u8], name: &str) -> u16 {
        let at = widget(data, SLIDER_TYPE, crc32(name)).unwrap() + 10;
        u16::from_le_bytes([data[at], data[at + 1]])
    }

    #[test]
    fn the_checkbox_is_the_one_the_game_has() {
        assert_eq!(CHECKBOX, 0xa641_4017);
    }

    #[test]
    fn no_settings_leave_the_page_as_it_was() {
        assert_eq!(add_settings(&page(), &[]), Some(page()));
    }

    #[test]
    fn one_setting_fits_without_a_scrollbar() {
        let out = add_settings(&page(), &titles(1)).unwrap();
        assert_eq!(number(&out, 0), 0);
        assert_eq!(number(&out, 19 * 4), 19 + SPARE);
        assert_eq!(number(&out, POOLS * 4), POOLS as u32 + 1);
        assert_eq!(widgets_on_page(&out), 41 + 4);
        assert!(widget(&out, SLIDER_TYPE, crc32(SCROLL)).is_none());
        assert!(find(&out, &words(&[0xFFFF, 14, 0, 133])).is_some());
        assert!(find(&out, &words(&[0xFFFF, 14, 0, 188])).is_some());
        // full length
        assert!(find(&out, &crc32(SHORT_BAR).to_le_bytes()).is_none());
        assert!(find(&out, &words(&[564, 584, 342, 362])).is_some());
        assert_eq!(slider_y(&out, "S_Sensitivity"), 290);
        assert_eq!(slider_y(&out, &slider_name(0)), 345);
        assert!(find(&out, &text("SETTING 0")).is_some());
        for name in LISTS {
            let list = widget(&out, LIST_TYPE, crc32(name)).unwrap();
            assert_eq!(out[list + 8 + 10], ROWS);
        }
    }

    #[test]
    fn several_settings_get_a_scrollbar() {
        for count in [2, 5] {
            let out = add_settings(&page(), &titles(count)).unwrap();
            let n = count as u32;
            assert_eq!(number(&out, 19 * 4), 19 + SPARE * (n + 1));
            assert_eq!(number(&out, POOLS * 4), POOLS as u32 + 3);
            assert_eq!(widgets_on_page(&out), 41 + 4 * n + 1);
            assert!(widget(&out, SLIDER_TYPE, crc32(SCROLL)).is_some());
            assert!(find(&out, &words(&[574, 264, 574, 262])).is_some());
            assert!(find(&out, &words(&[0xFFFF, 14, 0, 116])).is_some());
            // a shorter bar for the rows, the game's own left for other pages
            assert!(find(&out, &words(&[0, 463, 0, 1])).is_some());
            assert!(find(&out, &words(&[462, 463, 1, 10])).is_some());
            assert!(find(&out, &words(&[0, 475, 0, 1])).is_some());
            assert!(find(&out, &words(&[552, 572, 342, 362])).is_some());
            assert!(find(&out, &words(&[564, 584, 342, 362])).is_none());
            assert_eq!(slider_y(&out, &slider_name(0)), 345);
            for i in 1..count {
                assert_eq!(slider_y(&out, &slider_name(i)), 345 + HIDDEN);
                assert!(find(&out, &text(&format!("SETTING {i}"))).is_some());
            }
        }
    }

    #[test]
    fn puts_the_sliders_in_the_arrow_key_order() {
        let out = add_settings(&page(), &titles(3)).unwrap();
        let after = |kind, id, skip: usize| {
            let at = widget(&out, kind, id).unwrap() + 8 + skip;
            out[at..at + 10].to_vec()
        };
        let original = crc32("S_Sensitivity");
        let [a, b, c] = [0, 1, 2].map(|i| crc32(&slider_name(i)));
        assert_eq!(after(SLIDER_TYPE, original, 8), links(&[crc32("Lst_ControlItemA"), a]));
        assert_eq!(after(SLIDER_TYPE, a, 8), links(&[original, b]));
        assert_eq!(after(SLIDER_TYPE, b, 8), links(&[a, c]));
        assert_eq!(after(SLIDER_TYPE, c, 8), links(&[b, CHECKBOX]));
        assert_eq!(after(CHECKBOX_TYPE, CHECKBOX, 4), links(&[c, BELOW]));
    }

    #[test]
    fn a_checkbox_setting_is_built_from_the_games() {
        let kinds = [Kind::Slider, Kind::Checkbox, Kind::Checkbox];
        let out = add_settings(&page(), &of(&kinds)).unwrap();
        // a line, name, box, state and area each, four for the slider, one scrollbar
        assert_eq!(widgets_on_page(&out), 41 + 4 + 5 * 2 + 1);
        assert!(widget(&out, AREA_TYPE, crc32("A_ModCheckboxArea2")).is_some());
        for name in ["B_ModCheckbox1", "B_ModCheckbox2"] {
            assert!(widget(&out, CHECKBOX_TYPE, crc32(name)).is_some(), "{name}");
        }
        // waiting out of sight, both places it slides between
        assert!(find(&out, &words(&[56, 347, 319 + HIDDEN, 339 + HIDDEN])).is_some());
        assert!(find(&out, &words(&[57, 347, 319 + HIDDEN, 339 + HIDDEN])).is_some());
        assert!(find(&out, &words(&[530, 326 + HIDDEN])).is_some());
        assert!(find(&out, &words(&[552, 584, 321 + HIDDEN, 342 + HIDDEN])).is_some());
        // the game's own stays where it was
        assert!(find(&out, &words(&[530, 382])).is_some());
        let at = widget(&out, CHECKBOX_TYPE, crc32("B_ModCheckbox1")).unwrap() + 12;
        assert_eq!(out[at..at + 10], links(&[crc32(&slider_name(0)), crc32("B_ModCheckbox2")]));
    }

    #[test]
    fn a_button_setting_is_built_from_the_save_button() {
        let out = add_settings(&page(), &of(&[Kind::Button, Kind::Button])).unwrap();
        assert_eq!(widgets_on_page(&out), 41 + 2 * 2 + 1);
        assert!(find(&out, &words(&[231, 321])).is_some());
        assert!(find(&out, &words(&[231, 321 + HIDDEN])).is_some());
        // its text, then what the arrow keys reach: nothing to the right
        let at = widget(&out, BUTTON_TYPE, crc32("B_ModButton1")).unwrap() + 12;
        let above = crc32("B_ModButton0");
        let body = [text("SETTING 1"), links(&[crc32("Lst_ControlItemA"), above, CHECKBOX]), vec![0]].concat();
        assert_eq!(out[at..at + body.len()], body);
        // the game's own buttons are as they were
        assert!(find(&out, &words(&TEMPLATE_AT)).is_some());
        assert!(find(&out, &text("_SAVE_")).is_some());
    }

    #[test]
    fn a_first_checkbox_setting_takes_the_row_under_the_sensitivity() {
        let out = add_settings(&page(), &of(&[Kind::Checkbox])).unwrap();
        assert!(find(&out, &words(&[530, 326])).is_some());
        assert!(find(&out, &words(&[552, 584, 321, 342])).is_some());
    }

    /// The rows in sight at a scroll position, and whether each has its control.
    fn seen(offset: usize, settings: usize) -> Vec<(usize, usize, bool)> {
        let kinds = sliders(settings);
        (0..settings + 2)
            .filter_map(|row| {
                place(row, Part::Name, offset, &kinds)
                    .map(|at| (at, row, place(row, Part::Control, offset, &kinds).is_some()))
            })
            .collect()
    }

    #[test]
    fn every_scroll_position_fills_the_area() {
        assert_eq!(last_offset(1), 0);
        assert_eq!(seen(0, 1), [(0, 0, true), (1, 1, true), (2, 2, true)]);
        assert_eq!(last_offset(3), 2);
        assert_eq!(seen(0, 3), [(0, 0, true), (1, 1, true), (2, 2, false)]);
        assert_eq!(seen(1, 3), [(0, 1, true), (1, 2, true), (2, 3, false)]);
        // the end: "invert mouse", row 4, is whole
        assert_eq!(seen(2, 3), [(0, 2, true), (1, 3, true), (2, 4, true)]);
    }

    #[test]
    fn a_widget_is_in_sight_only_when_its_row_is() {
        for settings in [2, 4] {
            for (row, offset) in (0..settings + 2).flat_map(|row| (0..=last_offset(settings)).map(move |o| (row, o))) {
                let kinds = sliders(settings);
                let visible = place(row, Part::Control, offset, &kinds).is_some();
                assert_eq!(height(345, row, Part::Control, offset, &kinds) < HIDDEN, visible, "row {row} at {offset}");
            }
        }
    }

    #[test]
    fn the_area_is_between_the_key_list_and_the_buttons() {
        assert!(!in_area(230));
        assert!(in_area(260));
        assert!(in_area(401));
        assert!(!in_area(420));
    }

    #[test]
    fn a_widget_is_at_the_height_of_its_place() {
        let three = sliders(3);
        // the slider of row 2, which the file leaves out of sight below row 1's
        assert_eq!(height(345 + HIDDEN, 2, Part::Control, 1, &three), 345);
        assert_eq!(height(345 + HIDDEN, 2, Part::Control, 2, &three), 290);
        // the name in the half row
        assert_eq!(height(319 + HIDDEN, 2, Part::Name, 0, &three), 374);
        // the game's own slider, at the top
        assert_eq!(height(290, 0, Part::Control, 0, &three), 290);
    }

    #[test]
    fn scrolls_only_as_far_as_the_selected_row_needs() {
        let three = sliders(3);
        assert_eq!(reveal(1, 0, &three), 0);
        assert_eq!(reveal(2, 0, &three), 1);
        assert_eq!(reveal(3, 1, &three), 2);
        assert_eq!(reveal(0, 2, &three), 0);
        assert_eq!(reveal(1, 2, &three), 1);
        assert_eq!(reveal(4, 0, &three), 2);
        // a checkbox shows whole in the half row, so nothing has to move
        assert_eq!(reveal(2, 0, &[Kind::Slider, Kind::Checkbox, Kind::Slider]), 0);
        assert_eq!(reveal(2, 0, &[Kind::Slider, Kind::Button, Kind::Slider]), 0);
    }

    #[test]
    fn leaves_an_unexpected_page_alone() {
        assert_eq!(add_settings(&page()[..100], &titles(1)), None);
    }
}
