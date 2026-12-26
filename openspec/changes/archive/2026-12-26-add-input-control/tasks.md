# Tasks

## 1. Shared delivery

- [x] 1.1 Move input delivery from `remote.rs` to `input.rs` with a held record per source; verify with unit tests that
  a key stays held until every source releases it, and that the existing remote tests pass

## 2. Interface

- [x] 2.1 Add the five functions to the table and SDK wrapper as 1.2, install hooks on first use, refuse in Versus;
  verify with SDK tests that a 1.1 table reports input unavailable
- [x] 2.2 Mark injected key messages and let them through capture; verify with a unit test of the marking, and in game
  that a capturing mod's key press works while the player's does not
- [x] 2.3 Release mods' holds on focus loss and refuse input without focus; verify in game by switching away while a
  test mod holds forward
- [x] 2.4 Document the functions, key codes and the Widescreen Fix requirement in the README and SDK, and set the
  version to 1.3.0; verify `cargo doc` builds and `build.ps1 -Part splinterapi` produces the 1.3.0 archive

## 3. In-game check

- [x] 3.1 With a temporary test mod (not shipped), verify in a mission that it walks, aims, switches weapon and fires,
  and navigates a menu; record the results in design.md
- [x] 3.2 Run the existing mods and the remote control against the new build; verify the IP overlay's address entry,
  menu mouse sensitivity and `tools/remote.ps1` behave as before
