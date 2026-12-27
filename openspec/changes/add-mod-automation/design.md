## Context

`screen.rs` reads the screens and controls; `input.rs` sends input; `GameDriver.psm1` holds the waiting, matching and
cursor steering.

## Decisions

- **The logic lives in `automation.rs`.** Matching, waiting and steering are written against a small trait (read the
  tree, move, tap, clock), so unit tests run them on a made-up game.
- **One worker thread, one job at a time, in order.** Callers never block, so it can be asked from the game's thread.
  The outcome is handed to the callback from the frame callback.
- **C ABI:** a query is a `repr(C)` struct of UTF-16 slices; controls are given to a visitor, one call each. Text
  passed to a callback is only valid during it. The table only grows.
- **Focus:** an input handle can be marked to work unfocused; while such a handle exists the game is told its window has
  the focus, as for a connected program.
- **Remote control** gains `click` and `waitfor` commands that run the same jobs. `GameDriver.psm1` sends them.

## Risks

- The tree is read while the game changes it. Reads are guarded, and a control has to be seen twice in the same place
  before it is clicked.
