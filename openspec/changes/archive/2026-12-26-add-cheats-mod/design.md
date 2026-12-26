# Design

## Context

The engine has `Pawn.bInvisible`, set by its stock `CheatManager.Invisible`, and the game's native code tests it in
several places before looking for a pawn.

## Decisions

- Set only `bInvisible`, not `bHidden`, so the player still sees themselves. No code is patched.
- Find the object and name arrays by signature, and the offsets and bit of `Controller.Pawn` and `Pawn.bInvisible`
  from the engine's own property objects, so no address or offset is fixed.
- Look for player controllers every 30 frames and set the bit every frame, from `on_frame`, on the game's thread.
- Clear the bit once when switched off, then leave it to the game, whose scripts may use it.
- All player controllers are covered, so a co-op host covers both players.

## Risks

- A save made while invisible may keep the flag; ticking and unticking the box clears it.
- Security cameras are not fooled. Untested: turrets, loud weapons, a guard's reaction in co-op.

## In-game test (2026-12-26, solo, lighthouse)

Beside a guard in a lit spot: without the flag the player was shot dead within about 7 s; with the mod's box ticked the
guard did nothing for 20 s. After a whistle the guard walked up with a flare and still did not see the player.

Later the same day:

- Unticked in a running mission, the same guard shot the player dead. Ticking it again took effect at once.
- Two shots from the suppressed pistol beside a guard: the guard moved off and never found the player.
- Bank, security camera: it went to alert both with and without the flag. The flag's native checks are called by the
  guards' AI (`EAIController`); the camera class calls none of them.
- Co-op, two copies on one PC, Training: the host's copy had the flag on both players. The map has no hostile guards.
