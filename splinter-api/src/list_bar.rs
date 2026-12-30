//! A scrollbar for the pop-up lists of the menus. The game's has none, as its
//! own lists all fit, and one with added missions does not. It is drawn over the
//! game beside the list, follows it, and scrolls it when dragged.

use crate::{lock, screen};
use std::sync::Mutex;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

/// The menus are laid out on a page this big.
const PAGE: (i32, i32) = (640, 480);
const ROW_HEIGHT: i32 = 19;
/// How far right of the list's left edge the bar is, and its width. The pop-up's
/// frame ends 213 from it.
const ASIDE: i32 = 219;
const WIDTH: i32 = 9;
/// How much further either side of the bar a click counts.
const REACH: i32 = 5;
/// The shortest the thumb gets.
const SHORTEST: i32 = 16;

/// The button was down at the last frame, and it went down on the bar.
static HELD: Mutex<(bool, bool)> = Mutex::new((false, false));

/// Left, top, right and bottom.
pub type Area = [i32; 4];

/// The track and the thumb on the page, for a list at `x`, `y` showing `shown`
/// of `count` rows from `first`.
fn bar(x: i32, y: i32, first: i32, shown: i32, count: i32) -> (Area, Area) {
    let left = x + ASIDE;
    let (top, height) = (y, shown * ROW_HEIGHT - 5);
    let thumb = (height * shown / count).max(SHORTEST);
    let at = top + (height - thumb) * first.min(count - shown) / (count - shown);
    ([left, top, left + WIDTH, top + height], [left + 1, at + 1, left + WIDTH - 1, at + thumb - 1])
}

/// The first row to show for the cursor at `at` down a track, which puts the
/// middle of the thumb there.
fn row_at(at: i32, track: Area, shown: i32, count: i32) -> i32 {
    let height = track[3] - track[1];
    let thumb = (height * shown / count).max(SHORTEST);
    let free = (height - thumb).max(1);
    let down = (at - track[1] - thumb / 2).clamp(0, free);
    (down * (count - shown) + free / 2) / free
}

/// Where a place on the page is on a screen of this size. The menus keep their
/// shape, in the middle.
fn on_screen(area: Area, width: i32, height: i32) -> Area {
    let scale = (width as f32 / PAGE.0 as f32).min(height as f32 / PAGE.1 as f32);
    let left = (width as f32 - PAGE.0 as f32 * scale) / 2.0;
    let top = (height as f32 - PAGE.1 as f32 * scale) / 2.0;
    let x = |v: i32| (left + v as f32 * scale).round() as i32;
    let y = |v: i32| (top + v as f32 * scale).round() as i32;
    [x(area[0]), y(area[1]), x(area[2]), y(area[3])]
}

/// Once a frame: takes the mouse, and says where to draw the track and the thumb,
/// if a list needs them.
pub fn frame(width: i32, height: i32) -> Option<(Area, Area)> {
    let list = screen::popup_list();
    let down = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0;
    let mut held = lock(&HELD);
    let pressed = down && !held.0;
    held.0 = down;
    let Some(mut list) = list.filter(|l| l.shown > 0 && l.count > l.shown) else {
        held.1 = false;
        return None;
    };
    let (track, _) = bar(list.x, list.y, list.first, list.shown, list.count);
    let (x, y) = screen::cursor();
    let (x, y) = (x as i32, y as i32);
    if pressed {
        held.1 = (track[0] - REACH..=track[2] + REACH).contains(&x) && (track[1]..=track[3]).contains(&y);
    }
    held.1 &= down;
    if held.1 {
        list.first = row_at(y, track, list.shown, list.count);
        list.scroll_to(list.first);
    }
    let (track, thumb) = bar(list.x, list.y, list.first, list.shown, list.count);
    Some((on_screen(track, width, height), on_screen(thumb, width, height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_goes_from_the_top_to_the_bottom() {
        let (track, thumb) = bar(214, 240, 0, 7, 18);
        assert_eq!(thumb[1], track[1] + 1);
        let (_, last) = bar(214, 240, 11, 7, 18);
        assert_eq!(last[3], track[3] - 1);
    }

    #[test]
    fn dragging_reaches_every_row() {
        let (track, _) = bar(214, 240, 0, 7, 18);
        assert_eq!(row_at(0, track, 7, 18), 0);
        assert_eq!(row_at(1000, track, 7, 18), 11);
        let mut seen: Vec<i32> = (track[1]..=track[3]).map(|y| row_at(y, track, 7, 18)).collect();
        seen.dedup();
        assert_eq!(seen, (0..=11).collect::<Vec<_>>());
    }

    #[test]
    fn the_menus_stay_four_to_three_in_the_middle() {
        assert_eq!(on_screen([0, 0, 640, 480], 1280, 720), [160, 0, 1120, 720]);
        assert_eq!(on_screen([320, 240, 330, 250], 640, 480), [320, 240, 330, 250]);
    }
}
