//! Adds mods' sliders to the game's keyboard and mouse settings.
//!
//! The menu pages are binary files in the game's data. The one with the settings
//! is edited in memory as the game loads it: the three widgets of the mouse
//! sensitivity slider are copied for each mod setting, the original moves up, and
//! the list of key bindings above shows fewer rows to make room. With more rows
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
/// Added to the height of a widget to put it out of sight.
pub const HIDDEN: u16 = 1000;
/// Rows of key bindings shown, down from 14.
const ROWS: u8 = 10;
const LISTS: [&str; 5] =
    ["Lst_ControlTitles", "Lst_ControlNames", "Lst_ControlItemA", "Lst_ControlItemB", "Lst_ControlItemC"];

/// The scrollbar of the settings rows.
pub const SCROLL: &str = "S_ModScroll";
const SCROLL_TRACK: &str = "P_ModScrollTrack";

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
    /// The slider or checkbox, and the value beside it.
    Control,
}

/// How the game holds where a widget is drawn, as 16-bit numbers. Each starts
/// with the left edge, which tells whether the right thing was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// x, y: sliders and checkboxes.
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

/// Every widget that moves when the area scrolls, for `settings` mod settings.
pub fn widgets(settings: usize) -> Vec<Widget> {
    use Part::*;
    use Shape::{Box, Point};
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
    for i in 0..settings {
        row(i + 1, &[
            (Line, crc32(&line_name(i)), Box(53)),
            (Name, crc32(&label_name(i)), Box(56)),
            (Control, crc32(&slider_name(i)), Point(56)),
            (Control, crc32(&value_name(i)), values),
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

/// The place a widget has when the area is scrolled down `offset` rows, or `None`
/// when it is out of sight. The half row has room for the whole of "invert
/// mouse", and only for the name of anything else.
fn place(row: usize, part: Part, offset: usize, settings: usize) -> Option<usize> {
    let place = row.checked_sub(offset)?;
    let shown = match place {
        0 | 1 => true,
        2 => row == settings + 1 || part != Part::Control,
        _ => false,
    };
    shown.then_some(place)
}

/// The height to give a widget when the area is scrolled down `offset` rows, from
/// the height the file gave it.
pub fn height(file: u16, row: usize, part: Part, offset: usize, settings: usize) -> u16 {
    // the file puts some widgets out of sight to begin with
    let base = i32::from(file % HIDDEN);
    let at_home = home(row, settings) as i32;
    match place(row, part, offset, settings) {
        Some(place) => (base + (place as i32 - at_home) * i32::from(ROW_HEIGHT)) as u16,
        None => file % HIDDEN + HIDDEN,
    }
}

/// Where to scroll to so that a row's control is in sight.
pub fn reveal(row: usize, offset: usize, settings: usize) -> usize {
    if place(row, Part::Control, offset, settings).is_some() {
        offset
    } else if row < offset {
        row
    } else {
        row.saturating_sub(1).min(last_offset(settings))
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

/// The settings page with a slider for each of `titles` added, or `None` if the
/// file is not laid out as expected.
pub fn add_sliders(file: &[u8], titles: &[String]) -> Option<Vec<u8>> {
    let settings = titles.len();
    if settings == 0 {
        return Some(file.to_vec());
    }
    let scrolls = last_offset(settings) > 0;
    // The file holds several pages, which share some widgets: only look at this
    // one. Its name hash and type are followed by the number of widgets.
    let header = [&crc32("P_Controls_keyboard").to_le_bytes()[..], &[10, 0, 0, 0, 0, 0, 0, 0]].concat();
    let start = find(file, &header)?;
    let page = &file[start..];
    let added = u32::try_from(settings).ok()?.checked_mul(4)? + u32::from(scrolls);
    let count = u32::from_le_bytes(page.get(header.len()..header.len() + 4)?.try_into().ok()?) + added;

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

    // the arrow keys go down the rows in order, and from the last to the checkbox
    let list = crc32("Lst_ControlItemA");
    let original = crc32("S_Sensitivity");
    let sliders: Vec<u32> = (0..settings).map(|i| crc32(&slider_name(i))).collect();
    let mut moved_slider = moved(old_slider, &[56, 345], &[1], -i32::from(SHIFT))?;
    relink(&mut moved_slider, CHECKBOX, sliders[0])?;

    let mut rows = Vec::new();
    for (i, title) in titles.iter().enumerate() {
        // the first takes the original's place; the others wait out of sight
        let by = if i == 0 { 0 } else { i32::from(HIDDEN) };
        let mut label = renamed(old_label, &label_name(i));
        replace(&mut label, &text("_MOUSE SENSITIVITY_"), &text(title))?;
        let mut slider = renamed(old_slider, &slider_name(i));
        relink(&mut slider, CHECKBOX, sliders.get(i + 1).copied().unwrap_or(CHECKBOX))?;
        relink(&mut slider, list, if i == 0 { original } else { sliders[i - 1] })?;
        rows.extend(moved(&renamed(old_line, &line_name(i)), &[53, 588, 315, 316], &[2, 3], by)?);
        rows.extend(moved(&label, &[56, 347, 319, 339], &[2, 3], by)?);
        rows.extend(moved(&slider, &[56, 345], &[1], by)?);
        rows.extend(moved(&renamed(old_value, &value_name(i)), &number, &[2, 3], by)?);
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

    let checkbox = end + widget(&page[end..], CHECKBOX_TYPE, CHECKBOX)?;
    let mut rest = page[end..checkbox].to_vec();
    // the checkbox's own link up is the first one after it starts
    let up = [&[1][..], &original.to_le_bytes()].concat();
    let at = checkbox + find(&page[checkbox..], &up)?;
    rest.extend(&page[checkbox..at]);
    rest.push(1);
    rest.extend(sliders[settings - 1].to_le_bytes());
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
        page.extend(record(LABEL_TYPE, crc32("L_InvertMouse"), &[]));
        page.extend(record(CHECKBOX_TYPE, CHECKBOX, &links(&[crc32("S_Sensitivity"), 7])));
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

    fn titles(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("SETTING {i}")).collect()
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
        assert_eq!(add_sliders(&page(), &[]), Some(page()));
    }

    #[test]
    fn one_setting_fits_without_a_scrollbar() {
        let out = add_sliders(&page(), &titles(1)).unwrap();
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
            let out = add_sliders(&page(), &titles(count)).unwrap();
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
        let out = add_sliders(&page(), &titles(3)).unwrap();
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
        assert_eq!(after(CHECKBOX_TYPE, CHECKBOX, 0), links(&[c, 7]));
    }

    /// The rows in sight at a scroll position, and whether each has its control.
    fn seen(offset: usize, settings: usize) -> Vec<(usize, usize, bool)> {
        (0..settings + 2)
            .filter_map(|row| {
                place(row, Part::Name, offset, settings)
                    .map(|at| (at, row, place(row, Part::Control, offset, settings).is_some()))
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
                let visible = place(row, Part::Control, offset, settings).is_some();
                assert_eq!(height(345, row, Part::Control, offset, settings) < HIDDEN, visible, "row {row} at {offset}");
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
        // the slider of row 2, which the file leaves out of sight below row 1's
        assert_eq!(height(345 + HIDDEN, 2, Part::Control, 1, 3), 345);
        assert_eq!(height(345 + HIDDEN, 2, Part::Control, 2, 3), 290);
        // the name in the half row
        assert_eq!(height(319 + HIDDEN, 2, Part::Name, 0, 3), 374);
        // the game's own slider, at the top
        assert_eq!(height(290, 0, Part::Control, 0, 3), 290);
    }

    #[test]
    fn scrolls_only_as_far_as_the_selected_row_needs() {
        assert_eq!(reveal(1, 0, 3), 0);
        assert_eq!(reveal(2, 0, 3), 1);
        assert_eq!(reveal(3, 1, 3), 2);
        assert_eq!(reveal(0, 2, 3), 0);
        assert_eq!(reveal(1, 2, 3), 1);
        assert_eq!(reveal(4, 0, 3), 2);
    }

    #[test]
    fn leaves_an_unexpected_page_alone() {
        assert_eq!(add_sliders(&page()[..100], &titles(1)), None);
    }
}
