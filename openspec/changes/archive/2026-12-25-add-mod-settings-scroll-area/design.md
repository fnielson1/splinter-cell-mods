# Design

## Context

- `page.rs` edits `options_PC.mgb` in memory: it copies the slider widgets on `P_Controls_keyboard`, shortens the key
  list and raises the file's pool counts. `menu.rs` hooks the game's lookup and event functions for that page, and can
  set a label's text and a slider's value while the game runs.
- The menu has no scrolling container for controls. The key list's scrollbar is a slider widget that scrolls text rows.
- One row is 55 units high on a 640x480 page. The key list's track is 188 units for 14 lines.
- Tried first: a separate page reached from a new button. It opened from data alone but got no cursor, mouse or key
  input, probably because the game only gives input to pages its code has a handler for.
- A wrong pool count corrupts memory, and memory given to an empty pool crashes on freeing the menus (see `NOTES.md`).

Proven in game (task 1.1, 2026-12-24):

- A copy of the key list's scrollbar reports to the page event hook. Its minimum and maximum are integers at +0x84 and
  +0x88 of the widget, its value a float at +0x8C.
- Arrow keys send the page no events. Bit 0 of +0xC8 marks the selected widget, and the game reads the arrows from
  window messages, so swallowing WM_KEYDOWN on the outermost row and scrolling keeps the selection there.
- The page's widget count and the file's page count must match what was added, or the game crashes loading the menus.
- A widget's x and y are at +0x10, but writing only that changes nothing on screen.

Proven in game (task 1.2, 2026-12-25):

- The page draws a widget from a point on its own animation track. From the page's lookup entry: `+0xC` (track),
  `+4`, `+0`, `+4`, then x and y as two 16-bit numbers at `+8`. Writing y there and at widget `+0x10` moves a slider or
  checkbox. Moved off screen it ignores clicks; moved back it works as before.
- A checkbox's ON/OFF text is a separate label and has to move with it. So do value labels and separator lines.

Found while building it (tasks 2.2 and 3.1, 2026-12-25):

- Sliders and checkboxes are drawn from a point (x, y); labels and lines from a box (left, right, top, bottom).
- A track lists one keyframe per pointer between `+4` and `+8`. Name labels have two, to slide in, and their left edges
  differ by a unit; all have to be moved.
- A moved label has to be asked to lay itself out again. Writing the track is enough for the rest.
- A widget's `+0x10` is not filled in when the page is bound, so a point is recognised by its left edge instead.
- Scroll position and values survive switching tabs. Loading a mission rebuilds the menus and the area works in the
  pause menu; quit and exit are clean.
- The mouse wheel (keys 0xEC up, 0xED down) goes to the control used last, by default the key list, not to what is under
  the cursor. Every control first offers a key to one shared function (RVA 0x433800), and a mouse move to another
  (RVA 0x433940). Both are hooked. The wheel scrolls the rows, and no control gets it, when the last noted cursor height
  is that of the rows and the area's scrollbar has just been drawn (slider draw, RVA 0x45ee80), so other pages keep it.
  Only the slider under the cursor hears moves, so hooking the slider's own move handler does not work.
- Its thumb covered the last digit of a three-digit value. With a scrollbar, the rows' sliders use a 12-unit shorter copy
  of the slider's bar art and the values move left by as much. Other pages keep the game's bar.

Found while adding checkboxes (task 3.2, 2026-12-25):

- "Invert mouse" is four widgets: an unnamed area widget sits between its name and its box. Declaring three crashed the
  menu loader.
- A checkbox's ticked flag is on the page's lookup entry, not the widget: virtual slot 7 sets it, +0x50 reads it.
- Its ON and OFF are `MenuSettings` in `Localization\PreGame_PC`.
- A checkbox takes its focus state in widget slot 16, hooked through the game's own checkbox once the page is bound.

Found while adding buttons (task 3.3):

- The button copied is Save: the Joystick button has the page it opens written in the menu file.
- A button has no animation track. It holds its place itself, at +0x10 of the widget.
- Buttons share the checkbox's focus function, so one hook serves both.
- A checkbox or button row shows whole in the half row.

Found in the full test (task 4.2):

- Loading a co-op mission builds the settings page twice. Each copy needs its own scroll view; a copy is told apart by
  its scrollbar.

## Goals / Non-Goals

**Goals:** any number of mod settings on the screen that already works; old mods keep working.

**Non-Goals:** a new menu page, mod-chosen positions, clipping a control part way, dropdowns (see the proposal).

## Decisions

1. **Every setting keeps its own widgets and scrolling moves them.** A visible row's widgets are put at that row's
   position, the others off screen. The game's Mouse Sensitivity and Invert Mouse stay the original widgets, so the
   game's code goes on handling them. Alternative: fixed rows whose contents are rewritten, which cannot show a
   checkbox and a slider in the same row and would need to copy the game's handling of its own two settings.
2. **The half row is the next row's name**, with no control, to show there is more below. Invert Mouse is only as tall
   as that half row, so there it shows complete, and scrolling ends with it in that place.
3. **The area is sized to its content.** One mod setting fits without scrolling, in the layout shipped today. Two or
   more get the scrollbar in the same space, so the key list has 10 lines either way. With no mod setting the page is
   untouched.
4. **The scrollbar is a copy of the key list's**, handled in the page event hook already in place.
5. **Arrow keys follow the file's own links** in setting order. When the game marks a slider selected that is out of
   view, SplinterAPI scrolls to it. This is read in the slider's state update, so no widget is touched outside the
   game's own calls.
6. **The table only grows:** `add_checkbox` and `add_button` are appended and the minor version becomes
   1. `add_slider` keeps its signature and may be called repeatedly.

## Risks / Trade-offs

- [The copied scrollbar does not report to the hook, or cannot be given a range] -> Proven first (1.1). If it fails,
  stop and revise with the user.
- [Widgets cannot be moved while the game runs, or hit testing does not follow them] -> Proven second (1.2). If it
  fails, stop and ask.
- [Arrow keys follow fixed links and may not scroll the area] -> Proven with 1.1.
- [With one mod setting, Invert Mouse needs scrolling to reach] -> Accepted by the user.
- [Pool or widget counts off by one crash later] -> Test mission load, quit and exit after each step.

## Migration Plan

Ship the new `SplinterAPI.asi`; installed mods need no change. Rolling back is restoring the previous file.
