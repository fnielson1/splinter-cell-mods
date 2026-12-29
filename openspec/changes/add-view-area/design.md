## Decisions

- The line check is given the flags `FastTrace` uses for the vision trace type (`0x80000`). Only with them does the
  engine ask each thing its `ColFlagNPCVision`, which a smoke grenade sets on the volume it sizes with its cloud.
- An area is sampled: places along bearings on a flat plane, each tested for the view angles, range and a clear line.
  A single ray per bearing would miss the ground beyond something low, and the blind spot under a camera.
- The mod names the height, since a camera on a wall has no floor of its own.
- A viewer that is down or switched off has an empty area, as it has no `SIGHT_AWAKE`.
- Places are a `step` apart, so something thinner than that along a bearing is still caught by the line beyond it, and
  an edge is within half a step.

- Smoke is said to be in the way when the first thing the vision check stops at is a volume owned by an
  `ESmokeGrenade`, and the check without the vision flag gets through. The two checks alone are not enough: a pipe in
  Battery stops only the vision one.
- Something that stops only the vision check, behind a cloud, is not seen: the answer is still smoke.

## Light

- The light at a point is asked of the level, with the function the game samples a pawn's bones with: the zone's
  light, then each light it is given, with a line check for the shadow. It is given the gameplay lights
  (`bIsEchelonLight`) whose radius reaches the point, twice the radius for a spot. The plain `Light` actors light the
  scenery only, and the game leaves them off a pawn's list.
- The guards' rule was read from their sight code: under `VisBarelyThreshold`, or 32 on difficulty 1, a target is not
  seen unless close in front; night or thermal vision lifts anything under 115.
- A player's light is the game's `LuminosityFactor`. A guard's is asked where they stand: the game's is left at 0 for
  those far from a player.
- No light check was found in the camera and turret code, so they have none.
- Checked against the game's own list for a guard, in Bank: two agreed within 0.2; one had 98 for 75, from a light in
  the same zone that the game left off its list for a reason not found.

## Limits

- The time a guard takes to notice is not considered, nor how moving or crouching change it.
- Not seen in game: a guard noticing or missing someone at either side of the limit, whether the game's own cameras and turrets are blinded by smoke as their area here is, glass,
  and co-op.

## Co-op (Seoul 3, 2026-12-29)

A turret's area was the same in both copies. Two guards' areas differed at the edges: their eyes were 2 to 4 units
apart between the copies. Smoke in front of a camera and a turret is still not tried.
