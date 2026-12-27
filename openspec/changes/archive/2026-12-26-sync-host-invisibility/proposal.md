# Proposal

## Why

Both copies of a co-op game run the whole simulation, and the INVISIBILITY box only changes the copy it is ticked on.
Ticked for one player, the session ends once a guard would see a player.

## What Changes

- In co-op the host's box covers both players (Cheats 1.3.0).
- SplinterAPI 1.8.0 (interface 1.4) adds `add_shared_flag` and `in_coop`.
- Not included: sharing other settings, and Versus.

## Capabilities

### Modified Capabilities
- `invisibility`: the host's box decides in co-op.

## Impact

`splinter-api-sdk`, `splinter-api`, `cheats`, READMEs.
