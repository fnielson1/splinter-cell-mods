## Why

A control scrolled out of its list could not be brought into view, and list rows were reported as though no list ever
scrolled, so a click on a row of a scrolled list landed on another row.

## What Changes

- Controls say whether they are in view, and rows in view are where they are drawn.
- A new command scrolls until a control is in view, for mods, remote control and PowerShell (interface 1.7,
  SplinterAPI 1.12.0).
- The wheel over the mod settings now scrolls them also after the cursor crossed blank space.

## Impact

`screen.rs`, `menu.rs`, `automation.rs`, input, the interface and `splinter-api-sdk`. Mods built for 1.6 keep working.
