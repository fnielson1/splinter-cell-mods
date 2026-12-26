# Proposal

## Why

Players want cheats in co-op and single player. The first is invisibility: guards cannot detect the player.

## What Changes

- A new mod, Cheats 1.0.0, with an INVISIBILITY box under Settings > Controls, off by default and remembered.
- It is its own part with its own download and `cheats-v*` release tag.
- The signature finder moves from `splinter-api` to `splinter-api-sdk`, so a mod can use it. SplinterAPI behaves the same.
- Not included: silencing the player's noises, and Versus.

## Capabilities

### New Capabilities
- `invisibility`: the player can be made unseen by the guards.


## Impact

`cheats` (new), `splinter-api-sdk`, `splinter-api`, build and release scripts, README. Needs interface 1.1.
