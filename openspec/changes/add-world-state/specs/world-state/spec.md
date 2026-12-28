## ADDED Requirements

### Requirement: A mod can list who and what is in the level
SplinterAPI SHALL give a mod every player, guard, camera and turret of the running mission with its id, name, kind,
position, facing, eye, view direction, view angles, view distance, state and target.

#### Scenario: In a mission
- **WHEN** a mod reads the level during a mission
- **THEN** it gets each of them, and nothing outside a mission

#### Scenario: In co-op
- **WHEN** a mod reads the level in either copy of a co-op game
- **THEN** it gets both players at the same places in both, and only its own player is marked local

### Requirement: A mod can ask what one of them sees
SplinterAPI SHALL say for any two of them the distance and angle, and whether the second is in range, within view and
with nothing in the way.

#### Scenario: A wall between
- **WHEN** a wall is between a guard and a player who is within its view angles and range
- **THEN** the answer is that the guard does not see the player
