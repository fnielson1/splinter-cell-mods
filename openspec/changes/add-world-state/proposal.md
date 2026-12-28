## Why

A mod cannot tell where anyone is. To react to the game it needs to know where the players, guards and cameras are,
which way they look and what they can see, in single player and in co-op.

## What Changes

- Interface 1.8 and `splinter-api-sdk`: list the players, guards, cameras and turrets with their position, facing, eye,
  view angles, state and target, and ask how one of them sees another.
- Remote control gets `world`, which gives the same as JSON, with whom each one sees.
- An example mod that writes who sees the player.

## Capabilities

### New Capabilities
- `world-state`: what a mod can know about who and what is in the level.

## Impact

`splinter-api-sdk`, `splinter-api` (new `world::actors` module; `exports`, `remote`, `draw`), SplinterAPI 1.13.0.
