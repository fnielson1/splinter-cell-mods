## Why

Mods are SplinterAPI's users. Reading the menus, waiting for a control and clicking it are only offered over the remote
pipe and `tools/GameDriver.psm1`, so a mod cannot do them. Every capability belongs in the mod interface; access from
outside the game, such as PowerShell, is an extra on top of it.

## What Changes

- Interface 1.5 and `splinter-api-sdk`: read the screens and controls, read the game's state, wait for a control, screen
  or mission, click a control, tap a key, send input while the window has no focus, take a screenshot, and force a
  co-op difference to test with.
- The finding, waiting and clicking move from PowerShell into SplinterAPI. Remote control and `GameDriver.psm1` call it.
- An example mod that runs a menu test from inside the game.

## Capabilities

### New Capabilities
- `mod-automation`: what a mod can see and do to drive the game, without any program outside it.

## Impact

`splinter-api-sdk`, `splinter-api` (new `automation` module; `screen`, `input`, `remote`), `tools/GameDriver.psm1`,
SplinterAPI 1.10.0.
