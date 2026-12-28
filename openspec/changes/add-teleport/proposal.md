## Why

Mods can read where players and guards are (`add-world-state`) but cannot move anyone. Touring a level to look at it,
practice mods and test tools all need that.

## What Changes

- A mod can move a player or guard to a place (interface 1.12, part of SplinterAPI 1.17.0).
- Remote control gets the same as an extra: `teleport <id> <x> <y> <z>`, refused in co-op.

## Capabilities

### New Capabilities

- `teleport`: moving players and guards.

## Impact

`splinter-api-sdk` (`teleport`), `splinter-api` (table entry, remote command), READMEs, `tools/remote.ps1` comments.
