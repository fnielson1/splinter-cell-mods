> **Shelved 2026-12-26.** Not merged or released. It recovers from drift in the shared random numbers or the
> check total, but not from a guard out of place (NOTES.md "Co-op resync"). Disconnects are fixed at their cause
> instead. Task 3.2 is not met and 4.3 (two PCs) was never run.

# Proposal

## Why

Co-op runs the same simulation on both PCs, and the game ends the session the first time their per-frame check differs.
The known cause (guards skipped off screen) is fixed, but any other divergence still throws both players out of the
mission. The host's copy could instead be taken as the truth and the session kept going.

## What Changes

- On a failed check in co-op, SplinterAPI keeps the session open and resynchronises: the host's shared random sequence,
  and the positions, facing and health of players and guards, are applied to both copies at the same frame.
- This is a partial resync. Anything else that has drifted stays different, and may end the session later.
- If resyncing does not restore agreement, the game disconnects as it does today.
- A short on-screen notice and log lines tell when it happens.
- Needs the new SplinterAPI on both PCs; otherwise behaviour is unchanged. `[coop] resync=0` turns it off.
- Work starts with an in-game investigation that can stop the change.

## Capabilities

### New Capabilities
- `coop-resync`: keeping a co-op session alive after the two copies disagree, with the host's copy as the truth.

### Modified Capabilities

None.

## Impact

- `splinter-api`: a new module; the check hook now in `shared.rs` is needed without any mod; `coop.rs`, `lib.rs`.
- Uses three of the game's unused per-frame values (slots 2-4); invisibility keeps slot 1.
- SplinterAPI 1.9.0, its README and NOTES.md. No change to the mod interface.
- Out of scope: network drops and timeouts, Versus, and full game-state transfer.
