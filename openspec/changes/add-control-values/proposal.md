## Why

A slider was reported with neither its value nor its range, and a checkbox without its state, so a mod or script could
move them but not tell where they were. Mods' own settings had no name or label.

## What Changes

- Sliders report their value and range, checkboxes "on" or "off" (interface 1.6, SplinterAPI 1.11.0).
- Mod settings are reported with their name, and their sliders and checkboxes with their label as text.

## Impact

`screen.rs`, `menu.rs`, the interface and `splinter-api-sdk`. Mods built for 1.5 keep working.
