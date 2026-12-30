# Proposal

## Why

The game has seven co-op missions. Its eleven solo missions can only be played alone, and two players who have finished
the co-op ones have nothing new to play together.

## What Changes

- A new mod, Solo co-op: two players play the solo mission Lighthouse together, from start to finish.
- SplinterAPI gains what that needs, usable by any mod: loading a different map for a co-op mission once both copies
  agree on it, and whatever a solo map lacks for a second player.
- The mod adds the solo missions to the co-op menu's MISSION list, after the co-op ones. This replaces the first
  version, where a setting made Panama's entry start Lighthouse.
- Both players need the same SplinterAPI and the mod. Nothing from the game is copied or shipped: each copy reads its
  own map files, and none is changed on disk.
- **Go or no-go first.** Today both copies crash while loading a solo map. The first tasks find out whether a second
  Sam can be provided. If not, the change stops there and is revised or dropped.
- All eleven are listed. Only Lighthouse is meant to be finishable; the others are only known to load.
- Not in this change: correcting the other ten missions, co-op-only moves placed in the solo maps (boosts and the
  like), new dialogue for the second player, and Versus.

## Capabilities

### New Capabilities

- `coop-map-choice`: which map a co-op mission loads, how the two copies agree on it, and what happens when they do not.
- `solo-coop`: what two players can rely on when playing a solo mission together.

### Modified Capabilities

None.

## Impact

`splinter-api` and `splinter-api-sdk` (new interface functions, hooks on the game's mission loading and file opening),
a new `solo-coop` crate, `build.ps1`, `release.ps1`, the release workflow's tags and the READMEs. Changes to the game's
loader are specific to the Steam build, like the existing co-op fixes.
