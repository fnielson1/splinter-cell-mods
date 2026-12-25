# Proposal

## Why

SplinterAPI lets mods add one slider to Settings > Controls and nothing else. Mods need more settings and other kinds of
control, and the page has no room to show them all at once.

## What Changes

- Mods can add several sliders, checkboxes and buttons, from one mod or many.
- They share one scrolling area on Settings > Controls with the game's own Mouse Sensitivity and Invert Mouse. It shows
  at most two and a half rows. A scrollbar appears only when the rows do not fit.
- The key bindings list keeps its own scrollbar and gives up only about 2 of its 14 lines.
- A second slider is no longer refused.
- Existing mods built for the current API keep working without a rebuild.

A separate Mods page was tried first and dropped: the page opened but the game gave it no input (see `design.md`).

Out of scope: choosing where a control sits, text entry, Versus, and dropdowns. The game has one, Display
Resolution on the Display settings, but the functions that fill and read a list have not been located. A wrong guess at
them crashes inside the game, where the mod cannot catch it.

## Capabilities

### New Capabilities

- `mod-settings-area`: the scrolling area, its size, order, scrolling and stability.
- `settings-controls`: the checkboxes and buttons a mod can add.

### Modified Capabilities

- `settings-sliders`: several sliders are allowed, and they sit in the scrolling area.

## Impact

- `splinter-api`: `page.rs` and `menu.rs` (menu file editing and menu hooks).
- `splinter-api-sdk`: new table entries at the end, minor version 1.
- `README.md` "Writing a mod", `INSTALL.txt`.
