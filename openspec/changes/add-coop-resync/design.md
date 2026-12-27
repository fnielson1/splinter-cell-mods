# Design

## Context

See NOTES.md "Co-op disconnects". Co-op is lockstep: both copies simulate from one shared Mersenne Twister and send six
values with every frame, running a frame only once they have both players'. Value 5 is the check (compare at RVA
0x4F40A0), a running total including actor rotations and a shared random number. Slot 0 is used while loading, slot 1
carries invisibility (`shared.rs`), slots 2-4 are unused. There is no existing host-to-client state transfer. Writing a
player's position on one copy ends the session.

## Goals / Non-Goals

**Goals:** survive a divergence limited to the shared random sequence and characters' position, facing and health.

**Non-Goals:** alert and AI state, deaths, doors, objects, inventory, scripts, projectiles; network loss; Versus.

## Decisions

- **Feasibility gate first.** Unknown: how the running total is built and whether it can be made equal again; how to
  list the characters and write their values safely; whether tolerating a failed compare has any other effect. If the
  total cannot be re-based, stop and revisit the proposal. Merely ignoring the check hides drift and is rejected.
- **Detect in the compare hook.** Both copies compare the same pair of values, so both learn of a failure on the same
  frame without a message. The hook returns "same" while a resync is allowed. It moves out of `shared.rs` so it is
  installed without a mod.
- **Carry the data in frame values 2-4** (12 bytes a frame; each copy sends its own and
  both take the lowest station's, the host's, so neither needs to know which it is). They arrive with their frame, so no sequence
  numbers, acknowledgements or timing of our own. Rejected: a channel over the network hooks (needs its own agreement
  on a frame); the game's save system (full-state option, not chosen).
- **Re-base two things.** The game also adds a running sum of actor rotations (RVA 0x8F5F14) to the total each frame.
  It is zeroed when the snapshot is applied; the total is zeroed 16 frames later.
- **Both copies apply, at the frame the last bytes arrive.** The host captures at a fixed frame after the failure and
  applies its own snapshot too, so the writes are identical on both. Applying only on the joiner would leave the host
  ahead by the transfer time. Cost: listed values step back a second or two.
- **Reseed rather than copy the generator.** The host picks a seed (4 bytes) and both reseed. The full state is about
  2.5 KB, over 200 frames. Same effect: identical sequences afterwards.
- **Handshake** by a marked value from each player, as for invisibility. It is sent only when resync is on.
- **Limit** 3 resyncs in any minute of frames, then return the real compare result. Failures during a running resync
  are ignored and not counted.
- **Test aid:** a remote-control command that perturbs one copy only (a guard's position, or one extra random draw).

## Risks / Trade-offs

- A snapshot of about 30 characters at ~20 bytes each is ~55 frames → acceptable; send only characters that exist, and
  measure on the largest level.
- Drift the check does not include stays unnoticed, for example a door open on one PC only → documented; it ends in
  disconnect once it affects the check.
- A write that the game does not expect could crash it → only fields confirmed in the investigation; tested per field.
- Characters that exist on one copy only, or are dead on one → match by name, skip mismatches, let the limit apply.
- One-PC testing does not prove two-PC behaviour → task for a two-PC run.

## Findings

Moving one guard on one copy is not reliably repaired: it gets the host's position but walks on differently, the
check fails again and the resync gives up. Copying 28 more variables did not help (NOTES.md "Co-op resync"). Open:
make both copies replan the guard's path, or accept that only shared-random and total drift is repaired.

## Migration Plan

Ships in SplinterAPI 1.9.0, inactive unless both players have it. Roll back with `resync=0` or the previous release.
