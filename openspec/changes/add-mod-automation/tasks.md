## 1. The engine

- [x] 1.1 Write `automation.rs` (match, wait, steer the cursor, click) with unit tests on a made-up game
- [x] 1.2 Make `screen.rs` give the controls as data, with the JSON built from it

## 2. The mod interface

- [x] 2.1 Add interface 1.5 to the table and safe wrappers to `splinter-api-sdk`, with tests for older versions
- [x] 2.2 Implement it, including unfocused input; document it in the README

## 3. Outside programs

- [x] 3.1 Add `click` and `waitfor` to remote control and reduce `GameDriver.psm1` to calling them; update its tests

## 4. Use it

- [x] 4.1 Write an example mod that takes a copy into the co-op lobby by text, and run it in game with remote control off
- [x] 4.2 Verify `tools/start-coop.ps1` still joins, run the tests and `build.ps1`, version 1.10.0
