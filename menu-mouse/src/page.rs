//! Adds a "mouse menu sensitivity" slider to the game's keyboard and mouse settings.
//!
//! The menu pages are binary files in the game's data. The one with the settings
//! is edited in memory as the game loads it: the three widgets of the mouse
//! sensitivity slider are copied, the originals move up, and the list of key
//! bindings above shows fewer rows to make room. Widgets are identified by a
//! type number and the CRC-32 of their name, and positions are 16-bit
//! coordinates on a 640x480 page.

pub const SLIDER: &str = "S_MenuSensitivity";
pub const VALUE: &str = "L_MenuSensitivityValue";
const LABEL: &str = "L_MenuSensitivity";
const LINE: &str = "L_MenuSensitivityLine";

/// Before its first page a file says how many objects of each kind to set aside
/// memory for: this many numbers, then two more. The game reserves exactly that,
/// and corrupts its memory when a page has more.
const POOLS: usize = 35;
/// Added to each count, comfortably more than the four widgets need. A count of
/// zero stays zero: giving such a pool memory makes the game crash when it frees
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
const SHORT_TRACK: &str = "P_MenuSensitivityTrack";

/// The "invert mouse" checkbox below the sliders, also nameless.
const CHECKBOX: u32 = 0xa641_4017;

/// How far the original slider moves up.
const SHIFT: u16 = 55;
/// Rows of key bindings shown, down from 14.
const ROWS: u8 = 10;
const LISTS: [&str; 5] =
    ["Lst_ControlTitles", "Lst_ControlNames", "Lst_ControlItemA", "Lst_ControlItemB", "Lst_ControlItemC"];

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

/// Moves a widget up, given its coordinates and which of them are vertical.
fn move_up(record: &[u8], coordinates: &[u16], vertical: &[usize]) -> Option<Vec<u8>> {
    let mut moved = coordinates.to_vec();
    for &i in vertical {
        moved[i] -= SHIFT;
    }
    let mut record = record.to_vec();
    replace(&mut record, &words(coordinates), &words(&moved))?;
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
fn enlarge_pools(file: &mut [u8]) -> Option<()> {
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
            count.copy_from_slice(&(value + SPARE).to_le_bytes());
        }
    }
    // the first of the two other numbers is how many pages there are
    let pages = table + POOLS * 4;
    let count = u32::from_le_bytes(file[pages..pages + 4].try_into().ok()?).checked_add(1)?;
    file[pages..pages + 4].copy_from_slice(&count.to_le_bytes());
    Some(())
}

/// A copy of the track page, as much shorter as the list. A page is a number,
/// its name hash, its type (10), four empty bytes and its widgets.
fn short_track(file: &[u8]) -> Option<(usize, Vec<u8>)> {
    let header = |id: u32| [id, 10, 0].map(u32::to_le_bytes).concat();
    let start = find(file, &header(TRACK))?.checked_sub(4)?;
    let next = start + 16 + find(file.get(start + 16..)?, &[10, 0, 0, 0, 0, 0, 0, 0])?;
    let end = next.checked_sub(8)?;
    let mut page = file.get(start..end)?.to_vec();
    page[4..8].copy_from_slice(&crc32(SHORT_TRACK).to_le_bytes());
    // left, right, top, bottom
    replace(&mut page, &words(&[0xFFFF, 14, 0, 188]), &words(&[0xFFFF, 14, 0, 188 - SHIFT]))?;
    Some((end, page))
}

/// The settings page with the slider added, or `None` if the file is not laid
/// out as expected.
pub fn add_slider(file: &[u8]) -> Option<Vec<u8>> {
    // The file holds several pages, which share some widgets: only look at this
    // one. Its name hash and type are followed by the number of widgets.
    let header = [&crc32("P_Controls_keyboard").to_le_bytes()[..], &[10, 0, 0, 0, 0, 0, 0, 0]].concat();
    let start = find(file, &header)?;
    let page = &file[start..];
    let count = u32::from_le_bytes(page.get(header.len()..header.len() + 4)?.try_into().ok()?) + 4;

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

    let (old_line, old_label, old_slider, old_value) =
        (&page[line..line_end], &page[label..slider], &page[slider..value], &page[value..end]);
    let mut new_label = renamed(old_label, LABEL);
    replace(&mut new_label, &text("_MOUSE SENSITIVITY_"), &text("MOUSE MENU SENSITIVITY"))?;

    // the arrow keys go from the original slider to the new one to the checkbox
    let list = crc32("Lst_ControlItemA");
    let (original, added) = (crc32("S_Sensitivity"), crc32(SLIDER));
    let mut moved_slider = move_up(old_slider, &[56, 345], &[1])?;
    relink(&mut moved_slider, CHECKBOX, added)?;
    let mut new_slider = renamed(old_slider, SLIDER);
    relink(&mut new_slider, list, original)?;
    let checkbox = end + widget(&page[end..], CHECKBOX_TYPE, CHECKBOX)?;
    let mut rest = page[end..checkbox].to_vec();
    // the checkbox's own link up is the first one after it starts
    let up = [&[1][..], &original.to_le_bytes()].concat();
    let at = checkbox + find(&page[checkbox..], &up)?;
    rest.extend(&page[checkbox..at]);
    rest.push(1);
    rest.extend(added.to_le_bytes());
    rest.extend(&page[at + up.len()..]);

    let mut out = [
        &page[..line],
        &move_up(old_line, &[53, 588, 315, 316], &[2, 3])?,
        &renamed(old_line, LINE),
        &middle,
        &move_up(old_label, &[56, 347, 319, 339], &[2, 3])?,
        &moved_slider,
        &move_up(old_value, &[564, 584, 342, 362], &[2, 3])?,
        &new_label,
        &new_slider,
        &renamed(old_value, VALUE),
        &rest,
    ]
    .concat();

    out[header.len()..header.len() + 4].copy_from_slice(&count.to_le_bytes());
    let (end, track) = short_track(&out)?;
    out.splice(end..end, track);
    let mut head = file[..start].to_vec();
    enlarge_pools(&mut head)?;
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
        page.extend(record(SLIDER_TYPE, SCROLLBAR, &TRACK.to_le_bytes()));
        for name in LISTS {
            page.extend(record(LIST_TYPE, crc32(name), &[&words(&[53, 104])[..], &[0; 6], &[14, 0, 0, 0]].concat()));
        }
        let title = [words(&[56, 347, 319, 339]), text("_MOUSE SENSITIVITY_")].concat();
        page.extend(record(LABEL_TYPE, crc32("L_SensitivityMouse"), &title));
        let around = links(&[crc32("Lst_ControlItemA"), CHECKBOX]);
        page.extend(record(SLIDER_TYPE, crc32("S_Sensitivity"), &[words(&[56, 345]), around].concat()));
        page.extend(record(LABEL_TYPE, crc32("L_SensitivityValue"), &words(&[564, 584, 342, 362])));
        page.extend(record(LABEL_TYPE, crc32("L_InvertMouse"), &[]));
        page.extend(record(CHECKBOX_TYPE, CHECKBOX, &links(&[crc32("S_Sensitivity"), 7])));
        page.extend([1, TRACK, 10, 0, 1].map(u32::to_le_bytes).concat());
        page.extend(words(&[0xFFFF, 14, 0, 188]));
        page.extend([4, 0, 10, 0].map(u32::to_le_bytes).concat());
        page
    }

    #[test]
    fn crc_matches_the_game() {
        assert_eq!(crc32("S_Sensitivity"), 0xe450_494c);
    }

    #[test]
    fn adds_the_slider_and_keeps_the_original_above_it() {
        let out = add_slider(&page()).unwrap();
        let number = |at: usize| u32::from_le_bytes(out[at..at + 4].try_into().unwrap());
        assert_eq!(number(0), 0);
        assert_eq!(number(19 * 4), 19 + SPARE);
        assert_eq!(number(POOLS * 4), POOLS as u32 + 1);
        assert!(find(&out, &words(&[0xFFFF, 14, 0, 133])).is_some());
        assert!(find(&out, &words(&[0xFFFF, 14, 0, 188])).is_some());
        let header = find(&out, &crc32("P_Controls_keyboard").to_le_bytes()).unwrap();
        assert_eq!(number(header + 12), 45);
        let old = widget(&out, SLIDER_TYPE, crc32("S_Sensitivity")).unwrap();
        let new = widget(&out, SLIDER_TYPE, crc32(SLIDER)).unwrap();
        assert_eq!(out[old + 8..old + 12], words(&[56, 290]));
        assert_eq!(out[new + 8..new + 12], words(&[56, 345]));
        assert!(find(&out, &text("MOUSE MENU SENSITIVITY")).is_some());
        for name in LISTS {
            let list = widget(&out, LIST_TYPE, crc32(name)).unwrap();
            assert_eq!(out[list + 8 + 10], ROWS);
        }
    }

    #[test]
    fn puts_the_slider_in_the_arrow_key_order() {
        let out = add_slider(&page()).unwrap();
        let after = |kind, id, skip: usize, count: usize| {
            let at = widget(&out, kind, id).unwrap() + 8 + skip;
            out[at..at + count * 5].to_vec()
        };
        let (original, added) = (crc32("S_Sensitivity"), crc32(SLIDER));
        assert_eq!(after(SLIDER_TYPE, original, 4, 2), links(&[crc32("Lst_ControlItemA"), added]));
        assert_eq!(after(SLIDER_TYPE, added, 4, 2), links(&[original, CHECKBOX]));
        assert_eq!(after(CHECKBOX_TYPE, CHECKBOX, 0, 2), links(&[added, 7]));
    }

    #[test]
    fn leaves_an_unexpected_page_alone() {
        assert_eq!(add_slider(&page()[..100]), None);
    }
}
