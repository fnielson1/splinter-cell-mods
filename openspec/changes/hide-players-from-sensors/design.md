# Design

## Context

Cameras and turrets are both `ESensor`s, and their detection is native code. The engine's vision events reach one
function that takes an actor as a target (`ValidTargets`); nothing else calls it.

## Decisions

- Hook that function in SplinterAPI, because mods do not hook. For a hidden actor, run the sensor's own function that
  forgets a target instead, so that a camera already tracking the player lets go.
- Find both functions by signature.
- Ask mods through a new callback at the end of the table (interface 1.3). Cheats asks for 1.1 still and treats
  `on_sight` as optional.
- The mod answers from the pawns it made invisible in the last frame, so it reads no memory of the actor it is given.

## Risks

- Untested: co-op, and mobile turrets, which use the same function.

## In-game test (2026-12-26, solo)

- Bank, camera in front of a lit player: box off, alert at once; box on, patrol for 14 s. Ticking the box during the
  alert returned it to patrol.
- NuclearPlant, turret: box off, alert and the player lost 300 of 450 health; box on, same spot, patrol for 15 s with
  full health.
