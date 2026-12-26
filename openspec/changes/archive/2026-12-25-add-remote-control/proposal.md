# Proposal

## Why

Co-op disconnects in Panama, after leaving the closet, with or without our mods. Reproducing it needs two game copies
played by hand. If a program can send input to each copy and see its screen, Claude can drive both and watch what happens.

## What Changes

- SplinterAPI gains a remote control, off unless turned on in `SplinterAPI.ini`.
- While on, a program on the same PC can send keyboard and mouse input to one chosen game copy and take screenshots of it.
- A script in the repo sends those commands.
- No change to the interface mods use. SplinterAPI's version goes to 1.2.0.

## Capabilities

### New Capabilities
- `remote-control`: a program on the same PC drives a running game copy and sees its screen.

### Modified Capabilities
- `api-loading`: turning remote control on hooks parts of the game although no mod asked.

## Impact

- `splinter-api`: new module; changes to the drawing hooks. Turning the camera needs the Widescreen Fix.
- New `tools/remote.ps1`; SplinterAPI's README.
- Co-op and single player only. Versus is left out.
- Ships in the released SplinterAPI, so the off-by-default setting matters.
