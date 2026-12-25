# Tasks

## 1. Interface version

- [x] 1.1 Make `load` take the needed minor version, guard `add_checkbox` and `add_button` on the table's minor, pass 0
      from both mods; verify with SDK tests against a 1.0 table that loading succeeds and the two calls return false

## 2. Versions

- [x] 2.1 Set the three crates to 1.1.0 and log each version at start; verify `cargo test` and `cargo clippy` pass

## 3. Downloads

- [x] 3.1 Build one zip per part with `build.ps1 [-Part]`, the loader in SplinterAPI's, each mod's `.ini` in its own; verify by
      listing all three zips and that no path appears in two
- [x] 3.2 Replace `INSTALL.txt` with a README per part and update the root README (install order, versions, releasing);
      verify every file named in an uninstall list exists in that zip or is written by that mod

## 4. Release workflow

- [ ] 4.1 Trigger on the three tag patterns, fail on a version mismatch, publish only that part with its notes, mark
      only SplinterAPI Latest; verify with a manual run that builds the three artifacts, and by running the tag check
      locally with a matching and a wrong tag

## 5. Whole

- [ ] 5.1 Extract the three built zips over a copy of an installed v1.1.0 layout and into an empty one; verify the first
      ends with the shipped settings and the game starts with all three logging 1.1.0 and the slider and overlay present

## Workflow follow-up

- Archive the change.
- Push the three tags, then install the released zips locally.
