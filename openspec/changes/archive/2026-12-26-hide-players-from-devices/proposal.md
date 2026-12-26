# Proposal

## Why

An invisible player still trips laser beams, motion sensors and wall mines.

## What Changes

- SplinterAPI 1.6.0 also asks `on_sight` mods about the actor a laser beam hits. The interface stays 1.3.
- Cheats 1.2.0 keeps the invisible players from setting off wall mines and motion sensors.
- Not included: noises, a shot mine, and Versus.

## Capabilities

### Modified Capabilities
- `invisibility`: lasers, motion sensors and wall mines do not notice an invisible player.

## Impact

`splinter-api`, `splinter-api-sdk` (comments), `cheats`, READMEs.
