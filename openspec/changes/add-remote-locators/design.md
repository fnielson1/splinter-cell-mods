## Context

Remote control is a line protocol on a named pipe, one reply line per command (`remote.rs`). The game's menus are
Ubisoft's Magma UI in 640x480 pages. What is known:

- A window holds a stack of pages; a page's id at +0x14 is the CRC-32 of its name (`screen.rs`, not yet run in game).
- A page holds its controls in a list of entries: id at +4, widget at +8 (the game's find-widget function, `menu.rs`).
  Ids are CRC-32 of names, many of which are strings in the program.
- A label keeps its UTF-16 text as a string object at +0x38. A control with the focus has bit 8 of +0x4C set in its
  focus node.
- Not known: how to tell a widget's type, where a button or list item keeps its text, and whether clicks by mouse work
  in the small windowed copies (they did not before remote control reported focus).

## Goals / Non-Goals

**Goals:** see `specs/remote-control/spec.md`.

**Non-Goals:** the HUD and in-mission objects; Versus; a test runner or assertion library; other languages.

## Decisions

- **The mod reports, PowerShell decides.** One new command, `tree`, answers with the screens and controls as JSON on
  one line. Finding, matching, waiting and retries are in `tools/GameDriver.psm1`. Alternative: `wait-for` commands in
  the mod, rejected as more code inside the game and a pipe blocked while waiting.
- **Commands shaped like locators**, with PowerShell verbs:

  ```powershell
  $game = Connect-Game -Id $id
  $game | Wait-GameControl -Text COOP -Type button | Invoke-GameClick
  $game | Send-GameKey enter
  $game | Wait-GameState -InMission
  Get-GameTree $game
  ```

- **A control is waited for before it is clicked**, as browser locators do: `Invoke-GameClick` accepts a description
  and waits until exactly one usable control matches.
- **Click with the mouse if it works unfocused**, by moving the game's cursor onto the control (its position is
  already seen by the cursor hook) and pressing `mouse1`. Otherwise press arrow keys until `tree` shows the control
  focused, then `enter`. Both use real input, so the game behaves as for a player; calling the control's handler
  directly would skip that. Task 1 settles which.
- **Type from the widget's class** (its table of methods), learned once from controls whose names are known: button,
  label, checkbox, slider, list, other.
- **Text first, name as the fallback.** A control whose text cannot be read is still listed and found by name.
- **Read the menus guardedly**, as `screen.rs` does: the pipe's thread reads memory the game may free, so every read
  is checked and a bad one drops that control. Alternative: build the list on the game's thread, to be taken up if
  reads prove unreliable.

## Risks / Trade-offs

- [Text of buttons or list items cannot be found] → task 1 finds out before anything is built; names still work.
- [List rows are not widgets] → report the list's rows as its items; if not possible, keys inside lists.
- [A screen is listed before it accepts input, during its slide-in] → usable means enabled and in the same place in two
  readings.
- [Game update or other version] → signature not found: `tree` answers an error, other commands keep working.

## Findings (2026-12-27)

- Clicking by mouse works on an unfocused windowed copy. A movement does not move the cursor by as much, so the
  cursor's place (window + 0x16) is read back and the movement repeated. The keyboard fallback was not needed.
- A control's type is learned from the class of controls whose names say it (`B_`, `L_`, `S_`), and the names are read
  from the loaded program. The main menus' list has no name there and is known by its number.
- Button text is at widget + 0x28, label text at + 0x38. A list's rows are 0x3C apart from + 0x6C, the selected one at
  + 0xA8; a two-column row keeps label and value in cells at row + 0x24.
- A screen on its way in has its controls at 0,0, which is not usable.
- A closed drop-down's list entry has 0 at + 0x18; its rows are left out. Sliders and checkboxes are placed by their
  last keyframe; a label's top is at widget + 0x18, after its right edge.
- Not handled: a control scrolled out of a list or page is still listed, where it would be drawn. Clicking one below the
  screen fails; a row below a short list box can be clicked past. Choose it with the arrow keys instead.
