# Proposal

## Why

Players want new challenges from the maps they know, including in co-op. The game's editor only makes Versus maps,
and the unofficial remaster's in-game editor replaces the ASI loader these mods use and does not handle co-op.

## What Changes

- A new mod, Level editor: in single player, freeze the mission, fly a free camera, aim at a guard or object, delete it
  (or move it, for a guard), and save.
- Saved changes are a text file per map, applied each time that mission starts, in single player and co-op.
- In co-op the changes are applied only when both players have the same file, at the same point on both copies.
- SplinterAPI gains what the editor needs, usable by any mod: the guards and static objects of the level, moving guards, removing either,
  pausing, the camera, the mouse during a mission, and a call when a mission's level is ready to be changed.
- Not in this version: moving static objects (the game draws them where they were), copying or adding objects, a property inspector, new walls or rooms, and editing together in
  co-op.

The design follows the in-game editor of
[splinter-cell-chaos-theory-unofficial-remaster](https://github.com/Nik0OneShot/splinter-cell-chaos-theory-unofficial-remaster)
(MIT, Copyright (c) 2026 Nik0OneShot), at commit `4616549`. It is rewritten in Rust, and its notice ships with the mod.

## Capabilities

### New Capabilities

- `world-editing`: what a mod can do to a running level: list, move and remove objects, pause, move the camera and
  take the mouse.
- `level-changes`: saved changes to a map and how they are applied, alone and in co-op.
- `level-editor`: the editor a player uses to make those changes.

### Modified Capabilities

None.

## Impact

`splinter-api` and `splinter-api-sdk` (new interface functions, new hooks), a new `level-editor` crate, `build.ps1`,
`release.ps1`, the release workflow's tags and the READMEs. Both co-op players need the new SplinterAPI and the mod.
Cheats' shared setting travels in the same frame value as the co-op check, so both players need matching versions.
