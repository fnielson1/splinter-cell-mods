# Tasks

## 1. Prove it works (stop and revisit the plan if it does not)

- [x] 1.1 Open a map used in co-op in single player and record in NOTES.md which maps open and how
- [x] 1.2 Throwaway build: move a guard and a static object and remove a guard at co-op frame 16 on both copies
      (`tools/start-two.ps1`); verify 5 minutes connected on two maps, and record the results in NOTES.md
- [x] 1.3 Record in NOTES.md which kinds of objects move and remove cleanly, and whether destroy or hide is used

## 2. SplinterAPI: change the level

- [x] 2.1 Add listing, moving and removing objects to the interface and SDK, refused in co-op; verify unit tests for
      older versions pass, and in game that a guard moves, that a guard and a static object are removed, that a removed
      object no longer blocks walking, and that a removed guard's gun goes too
- [x] 2.2 Add the level-ready callback with its fingerprint, sent in slot 1; verify unit tests for the agreement rule
      (match, mismatch, one side missing, shared flag unchanged) and a two-copy run of each case
- [x] 2.3 Document both in the SplinterAPI README and add an example under `examples`; verify the example builds and runs

## 3. SplinterAPI: take over the view

- [x] 3.1 Add pause, camera and mission mouse capture, released when the mission ends; verify in game that each takes
      over and gives back, and that Versus and co-op are refused
- [x] 3.2 Document them in the SplinterAPI README, and raise the interface and SplinterAPI versions; verify
      `cargo test` passes

## 4. Level editor mod

- [x] 4.1 Create the `level-editor` crate: read, write and merge level files; verify tests for bad lines, unknown
      actors and merging
- [x] 4.2 Apply a map's file through the level-ready callback; verify restart and saved game in single player, and
      same, different and missing files in two copies
- [x] 4.3 Add open and close, free camera, crosshair, select, move, delete and save; verify each scenario of the
      `level-editor` spec in game
- [x] 4.4 Add the mod's README, settings file and the remaster's MIT notice, and add the part to `build.ps1`,
      `release.ps1`, the release workflow and the root README; verify `.\build.ps1 -Part leveleditor` makes a zip with
      them

## 5. Integration

- [x] 5.1 Edit a map, copy the file to the second copy and play it in co-op for 10 minutes with Cheats installed;
      verify it stays connected

## Workflow follow-up

- Release and install the released parts on this PC after merge.
