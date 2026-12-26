# Proposal

## Why

An invisible player is still seen by security cameras, which do not check the engine's invisibility flag, so the cheat
is incomplete.

## What Changes

- Security cameras and turrets no longer take an invisible player as a target (Cheats 1.1.0).
- SplinterAPI 1.5.0 (interface 1.3) adds `on_sight`, by which a mod hides actors from cameras and turrets.
- With an older SplinterAPI, Cheats still hides the player from guards.
- Not included: laser beams, wall mines, motion sensors, noises, and Versus.

## Capabilities

### Modified Capabilities
- `invisibility`: cameras and turrets cannot see an invisible player.

## Impact

`splinter-api-sdk`, `splinter-api`, `cheats`, READMEs.
