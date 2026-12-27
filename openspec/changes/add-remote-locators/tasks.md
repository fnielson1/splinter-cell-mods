## 1. Settle what is unknown

- [ ] 1.1 Run the `remote-status` build and write down in NOTES.md the screens each step to a co-op mission shows;
  verify `status` changes with every step and shows the co-op frame in the mission
- [ ] 1.2 Find where a widget's type and a button's and list row's text are kept; verify by logging them for the main,
  co-op and lobby screens and comparing with screenshots
- [ ] 1.3 Try a mouse click from remote control on an unfocused windowed copy; record in NOTES.md and design.md whether
  clicking uses the mouse or focus and `enter`

## 2. The mod

- [ ] 2.1 Read a screen's controls (type, text, name, focused, enabled, place) with guarded reads; verify with unit
  tests over made-up memory, including unreadable addresses
- [ ] 2.2 Add the `tree` command and document it in `tools/remote.ps1`; verify its JSON parses in PowerShell at the main
  menu, with no menu, and with a message box open

## 3. The PowerShell tools

- [ ] 3.1 Write `tools/GameDriver.psm1` with connect, tree, find, wait, click and key commands and their time limits;
  verify matching, ambiguity and failure messages with a script that runs against saved `tree` replies
- [ ] 3.2 Document it in the splinter-api README with an example; verify the example runs as written

## 4. Use it

- [ ] 4.1 Write `tools/start-coop.ps1`, which brings two copies into a co-op mission with no fixed waits; verify it
  succeeds 5 times in a row
- [ ] 4.2 Run the unit tests and `build.ps1`, bump the version, and check `tools/remote.ps1` commands and the settings
  menu still work
