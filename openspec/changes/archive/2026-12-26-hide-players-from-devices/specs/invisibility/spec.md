## ADDED Requirements

### Requirement: Lasers, motion sensors and mines do not notice an invisible player
While invisibility is on, the player SHALL NOT trip a laser beam, set off a motion sensor or set off a wall mine by
moving. Guards SHALL set them off as before, and switching invisibility off SHALL restore them for the player. With
SplinterAPI 1.5.0 or older, lasers are not affected.

#### Scenario: Past a wall mine
- **WHEN** invisibility is on and the player runs past a wall mine
- **THEN** the mine does not explode

#### Scenario: Through a laser
- **WHEN** invisibility is on and the player stands in a laser beam
- **THEN** no alarm is raised

#### Scenario: Past a motion sensor
- **WHEN** invisibility is on and the player moves in front of a motion sensor
- **THEN** the sensor does not detect the player
