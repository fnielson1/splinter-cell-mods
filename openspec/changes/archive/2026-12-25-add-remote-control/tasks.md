# Tasks

## 1. Spike

- [x] 1.1 Find how the game takes keys and the mouse, and verify by eye on an unfocused copy of two that the character
  walks, the camera turns and menus respond. Record it in design.md

## 2. Remote control

- [x] 2.1 Add the `[remote] enabled` setting and the per-process pipe with `status`; verify unit tests cover command
  parsing and errors, and that without the setting no pipe exists and nothing extra is hooked
- [x] 2.2 Add key, button, mouse and `wait` commands, releasing held input on disconnect; verify with unit tests on the
  recorded input changes, and in game that an unfocused copy walks and that killing the client stops it
- [x] 2.3 Add `shot`; verify the image of a covered window shows the current picture
- [x] 2.4 Add `tools/remote.ps1` (list copies, send commands, convert screenshots to PNG); verify it drives two copies
  separately
- [x] 2.5 Document the setting and commands in `splinter-api/README.txt` and set version 1.2.0; verify `cargo test` and
  `.\build.ps1 -Part splinterapi` succeed

## 3. Panama

- [x] 3.1 Start two copies, drive them into co-op Panama to the closet (the user may play the approach), and record what
  each shows and logs at the disconnect, or why it could not be reached
