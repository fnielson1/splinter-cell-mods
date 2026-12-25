# Proposal

## Why

The two mods each hook the game themselves, so every new mod would repeat that reverse-engineering and risk two mods
hooking the same function. A separate mod, SplinterAPI, does the game-specific work once and lets other mods ask for it.

## What Changes

- A new mod, SplinterAPI, installed as `SplinterAPI.asi` in the co-op/single player and Versus `scripts` folders, owns every hook into
  the game and offers only what the two existing mods need: a text panel on screen, a per-frame notification, keyboard
  capture, network traffic interception, mission/menu notifications, menu mouse movement and one settings slider.
- A versioned interface, so a mod built for a different API version declines cleanly instead of crashing the game.
- IP overlay and menu mouse are moved onto the API. What players see and do stays the same, including ini files.
- A small shared Rust library for the mods: the API's types and wrappers, plus the ini and log code both mods have
  their own copy of today.
- **BREAKING**: both mods require `SplinterAPI.asi`. The download includes it, but copying only one mod's `.asi` no longer
  works.

Out of scope: new player-facing features, more than one added slider, C headers or documentation for other languages,
and releasing the API on its own.

## Capabilities

### New Capabilities

- `api-loading`: how a mod finds the API, agrees on a version and behaves when it cannot.
- `screen-panels`: text panels drawn over the game, and the notification for each frame.
- `keyboard-capture`: hiding the keyboard from the game while a mod takes typed input.
- `network-interception`: observing and redirecting the game's network traffic.
- `map-events`: telling mods whether the game is in a menu or a mission.
- `menu-mouse-movement`: letting a mod change mouse movement in the game's menus.
- `settings-sliders`: adding a slider to the game's Controls settings.

### Modified Capabilities

None. The project has no specs yet.

## Impact

- New crates in the workspace for SplinterAPI and the shared library, with a `build.ps1` for SplinterAPI.
- `ip-overlay`: its hooking and drawing code moves to the API; join-by-IP logic, address collection and the typing
  field stay in the mod.
- `menu-mouse`: its page editing, signatures and hooks move to the API; sensitivity and scaling stay in the mod.
- `README.md`, `INSTALL.txt` and both mods' README files (the new file to install and uninstall).
- No new third-party dependencies. `minhook` is then used only by SplinterAPI.
