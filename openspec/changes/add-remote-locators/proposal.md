## Why

Scripts that drive the game press keys blind and wait fixed times. A menu that is slow, or a different item being
highlighted, sends them somewhere else without their knowing, and they fail minutes later. The two-copy co-op test
often needs several attempts just to reach a mission. Vitest's browser locators solve this: wait for what you expect,
act on it, and say what was there when it is not.

## What Changes

- Remote control can list the controls on the open menu screens: type, visible text, name, focused, enabled, place.
- A PowerShell module in `tools/` finds controls by text and optionally type, waits for them, clicks them or sends
  keys, and lists what is on screen when a wait fails. It also waits for a co-op mission to start or end.
- `status` reports the open screens and the co-op frame (already written on `remote-status`, not yet tried in game).
- A script in `tools/` that brings two copies into a co-op mission with these, replacing fixed timings.
- The existing commands and `tools/remote.ps1` keep working.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `remote-control`: adds reading the menu controls and game state, and finding, waiting for and activating controls.

## Impact

`splinter-api` (remote control, a new reader of the menu screens), `tools/` (new module and script), README. Menus
only: nothing of the in-mission HUD. SplinterAPI gets a new minor version.
