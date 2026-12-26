# Proposal

## Why

A mod can watch the game and draw on it but cannot act in it. Mods that act for or with the player, such as an audio aim
helper for players with impaired vision, need to navigate, aim, fire and switch weapons.

## What Changes

- SplinterAPI's interface gains functions for a mod to press and release keys and mouse buttons, move the mouse, and
  let go of everything it holds (interface 1.2, SplinterAPI 1.3.0). Existing mods work unchanged.
- Keyboard capture keeps hiding the player's keys but no longer hides input sent by mods.
- Not included: reading game state (where enemies are, what the crosshair is on, which weapon is out), telling mods
  what the game does with input, and any aim helper itself.

## Capabilities

### New Capabilities
- `input-control`: mods send keyboard and mouse input to the game through the API.

### Modified Capabilities
- `keyboard-capture`: capture applies to the player's keys, not to input sent by mods.

## Impact

`splinter-api` (the input delivery now in `remote.rs` is shared), `splinter-api-sdk` (table and wrapper), README.
Depends on `add-remote-control`, which is not merged or archived yet. Turning the camera and aiming need the Widescreen
Fix.
