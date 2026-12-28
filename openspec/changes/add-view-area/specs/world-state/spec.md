## ADDED Requirements

### Requirement: A mod can ask where one of them sees
SplinterAPI SHALL give, for a player, guard, camera or turret and a height, the stretches it sees along bearings from
its eye, within its view angles and range and with nothing in the way.

#### Scenario: A wall
- **WHEN** a wall stands within a camera's view
- **THEN** its area ends at the wall

#### Scenario: Switched off or down
- **WHEN** the viewer is switched off or down
- **THEN** the area is empty

### Requirement: Darkness hides from a guard
SplinterAPI SHALL leave out of what a guard without night or thermal vision sees whatever is too dark for the game's
guards, unless it is close in front of the guard.

#### Scenario: A player in the dark, far off
- **WHEN** a guard faces a player who is out of its close range with no light on them
- **THEN** the answer is that the guard does not see the player

#### Scenario: A camera
- **WHEN** a camera faces a dark place in its view
- **THEN** the place is in its area

### Requirement: A mod can ask how lit a place is
SplinterAPI SHALL give the light at a point and on a player or guard, on the scale of the game's visibility thresholds.

#### Scenario: In a shadow
- **WHEN** nothing lights a point
- **THEN** its light is below the lowest threshold

### Requirement: Smoke can be told from other things
SplinterAPI SHALL say, of one actor that does not see another, when smoke alone is in the way.

#### Scenario: Smoke
- **WHEN** only a smoke grenade's cloud lies between the two
- **THEN** the answer says smoke is in the way

#### Scenario: A wall
- **WHEN** a wall lies between the two, with or without smoke
- **THEN** the answer does not say smoke is in the way

### Requirement: Smoke is in the way
SplinterAPI SHALL treat a smoke grenade's cloud as blocking sight, both for an area and for whether one sees another.

#### Scenario: Smoke in front of a viewer
- **WHEN** a cloud lies across a viewer's view
- **THEN** the area ends at the cloud, and returns when it has gone
