## Why

A mod can ask whether one actor sees another, but not where it sees: the ground a camera or guard watches, with walls
and smoke in the way. The sight check also went through smoke.

## What Changes

- Interface 1.9: `view_area` gives, for a player, guard, camera or turret, the stretches it sees along bearings at a
  height.
- Sight checks use the engine's vision trace, so smoke blocks them.
- Interface 1.10: a sight says when smoke alone is in the way (SplinterAPI 1.15.0).
- A guard's sight and area leave out what is too dark for it, and mods can ask the light at a point or on an actor.
- Remote control gets `area <id> [height [degrees [step]]]`.
- Fixes a crash when the level was read: the level field was read from objects that are not actors.

## Capabilities

### Modified Capabilities
- `world-state`: view areas, and smoke in the way.

## Impact

`splinter-api-sdk`, `splinter-api` (`world::actors`, `exports`, `remote`), `examples/world-test`, SplinterAPI 1.14.0.
