# Tasks

## 1. Loading and interface

- [x] 1.1 Add the `splinter-api` and `splinter-api-sdk` crates, the versioned `SplinterAPI_Get` table and `splinter-api/build.ps1` for both
      `scripts` folders; verify `.\build.ps1` puts `SplinterAPI.asi` in the zip twice.
- [x] 1.2 Load the API from a mod's `InitializeASI` and log the outcome; verify in game that it loads in co-op and
      Versus without hanging, whether the loader reaches SplinterAPI before or after the mod.
- [x] 1.3 Refuse unsupported versions and handle a missing `SplinterAPI.asi` in the SDK; verify with unit tests, and in game
      with the file removed.
- [x] 1.4 Move the duplicated ini and log code into the SDK; verify `cargo test` passes, including the ini value tests.

## 2. Menu features, then menu mouse

- [x] 2.1 Move signature search, the cursor hook and the mouse callback into the API; verify its unit tests pass and the
      feature reports unavailable in Versus.
- [x] 2.2 Move the page edit and its hooks into the API behind slider registration, refusing a second slider; verify the
      page tests pass with a caller-given label and a registration test covers the refusal.
- [x] 2.3 Port `menu-mouse` to the SDK and remove its `minhook` dependency; verify its scaling and setting tests pass.
- [x] 2.4 Check in game: cursor speed in menus and the Ctrl inventory, slider by mouse and arrow keys from main and
      pause menus, saved value, mission load, quit to menu and exit without a crash.

## 3. Overlay features, then IP overlay

- [x] 3.1 Move the Direct3D hooks and panel drawing into the API with frame callbacks and panel stacking; verify a unit
      test covers placing two panels.
- [x] 3.2 Move keyboard blocking behind counted capture; verify a unit test covers two holders.
- [x] 3.3 Move the network hooks behind send, receive and connect callbacks; verify unit tests cover replace, copy,
      sender rewrite and first-replacement-wins.
- [x] 3.4 Move map detection behind a map callback; verify unit tests cover co-op, Versus and menu map names.
- [x] 3.5 Port `ip-overlay` to the SDK, keeping join-by-IP, address collection and the typing field, and remove its
      `minhook` dependency; verify unit tests cover its redirect decisions.
- [x] 3.6 Check in game: box in co-op and Versus, F10, typing an address, hidden in a mission, and a two-copy join by
      typed address through to a mission.

## 4. Documentation and integration

- [x] 4.1 Update `README.md`, `INSTALL.txt` and both mod READMEs for `SplinterAPI.asi`, including uninstall and logs, and
      include third-party notices for SplinterAPI; verify the zip's files match the uninstall list.
- [x] 4.2 Extract the built zip over a copy of the game folder with the old mods installed, then start co-op and Versus;
      verify both mods load once through the API and only the requested features are hooked (from `SplinterAPI.log`).
