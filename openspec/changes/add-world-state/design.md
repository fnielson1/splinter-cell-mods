## Decisions

- Read the game's script variables by name, as resyncing does, so only the object layout is assumed.
- A player sees from the camera: the player controller's own location and rotation. A guard sees from
  `m_EyeLocation` along `m_EyeDirection`, a camera from its lens along `CurrentRotation`.
- View angles are the full width: a sensor's `ConeAngleRadian` is the cosine of half its `VisibilityConeAngle`.
- What is in the way is asked of the level's line check, the one behind the scripts' `FastTrace`, with pawns included.
- A guard is given its enemy at the start of the mission, so "alerted" and "searching" come from its squad's script.
- In co-op both copies hold both players. The window a player controller names is the partner's, so this copy's
  player is the other one. Seen on Panama and Seoul 3 with two copies on one PC.

## Limits

- `seen` is geometry: light, smoke and how long a guard takes to notice are not considered. `target` and the
  alerted flag say what the game itself has noticed.
- Not seen in game: a turret, an alerted or searching guard, a guard who is down, two PCs.

## Seen in game (co-op Seoul 3, 2026-12-29, the joining player)

- A guard: alerted flag, target and shooting. Another knocked out: down and dead, sees no one, empty area.
- A turret: alerted, with the player as its target, in both copies.
- A wall: the same guard's answer for the player just short of it and just past it differed only in SIGHT_CLEAR.
