# Design

## Context

- `remote.rs` (from `add-remote-control`) already delivers input: key messages plus `GetAsyncKeyState`/`GetKeyState`
  for held keys, and `WM_INPUT` with `GetRawInputData` for movement. Verified in game: menus by key, walking, camera,
  quick inventory, firing with mouse1 and mouse2.
- `keyboard.rs` blanks key messages in `PeekMessage` while captured, which would also blank injected ones.
- `on_mouse` covers only the menu and quick inventory cursor.

## Goals / Non-Goals

**Goals:** the behaviour in `specs/input-control`, on the delivery code already verified.

**Non-Goals:** see proposal.md; also timed helpers (tap, smooth movement), which a mod does from `on_frame`; controllers.

## Decisions

- **Move delivery into `input.rs`**, used by both mods and remote control, so there is one path and one record of what
  is held. A key is held while any source holds it.
- **Table additions, interface 1.2:** `input_create() -> handle` (0 when unavailable),
  `input_key(handle, scan_code, down) -> bool`, `input_button(handle, button, down) -> bool`,
  `input_move(handle, dx, dy) -> bool`, `input_release(handle)`. Keys are DirectInput scan codes, as the game's
  bindings and `remote.rs` use. A handle per mod matches `capture_create`. Rejected: a text command function like the
  pipe's (parsing across the ABI, and blocking timed commands on the game's thread).
- **Calls are non-blocking and safe from any thread.**
- **Focus is checked, not faked, for mods.** Each frame, losing focus releases every mod's holds. Remote control keeps
  claiming focus while a program is connected.
- **Hooks are installed at the first `input_create`**, keeping "only requested parts are hooked".
- **Injected key messages are marked** in a reserved bit of `lParam`; the capture hook lets marked ones through and
  clears the bit. Rejected: lifting capture while sending, which would let the player's keys through.
- **No setting to disable it.** An installed mod already runs any code it likes in the game.
- **Not in Versus**, like remote control.

## Risks / Trade-offs

- Held keys read as down to every `GetAsyncKeyState` caller, so a mod watching the player's keys also sees injected
  ones, and one mod can trigger another's hotkey → documented in the SDK.
- The reserved `lParam` bit is undocumented use → the hook clears it before the game sees it; verified by task 2.2.
- Aiming depends on the Widescreen Fix, and the API cannot tell a mod it is missing → documented.
- Movement distance to angle depends on the player's sensitivity and zoom → a mod has to calibrate.
- Mods that play the game can give an advantage in co-op → accepted; Versus is excluded.
- An audio aim helper also needs to know where targets are, which this does not provide → separate change, with
  feasibility unknown.
