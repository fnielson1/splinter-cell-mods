# invisibility Specification

## Purpose
Lets a player go unseen by the guards, as a cheat switched on and off in the game.

## Requirements

### Requirement: Guards cannot see an invisible player
While invisibility is on, guards SHALL NOT see the player, in co-op and single player. The player SHALL still see
their own character. Noises the player makes are not affected.

#### Scenario: In front of a guard
- **WHEN** invisibility is on and the player stands lit in front of a guard
- **THEN** the guard does not react to the player

#### Scenario: Switched off
- **WHEN** the player switches invisibility off
- **THEN** guards can see the player again

### Requirement: Invisibility is switched in the settings
The mod SHALL add an INVISIBILITY box to Settings > Controls, off until ticked, that takes effect at once and is kept
across restarts.

#### Scenario: Kept
- **WHEN** the player ticks the box and restarts the game
- **THEN** the box is ticked and the player is invisible in a mission

### Requirement: Cameras and turrets cannot see an invisible player
While invisibility is on, security cameras and turrets SHALL NOT take the player as a target, including one that was
already tracking the player. With a SplinterAPI older than interface 1.3 they are not affected, and the mod SHALL log
that.

#### Scenario: In front of a camera
- **WHEN** invisibility is on and the player stands lit in front of a camera
- **THEN** the camera keeps patrolling

#### Scenario: In front of a turret
- **WHEN** invisibility is on and the player stands in front of an active turret
- **THEN** the turret does not fire

#### Scenario: Switched on while seen
- **WHEN** a camera is in alert on the player and the player switches invisibility on
- **THEN** the camera returns to patrolling

#### Scenario: Older SplinterAPI
- **WHEN** the installed SplinterAPI has interface 1.1 or 1.2
- **THEN** guards cannot see the player and the mod logs that cameras and turrets can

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

### Requirement: The host decides in co-op
In co-op the host's INVISIBILITY box SHALL apply to both players and the other player's box SHALL do nothing, from both
copies changing at the same point so that the session goes on. Unless both players have a mod that shares it,
invisibility SHALL be off in co-op.

#### Scenario: Ticked by the host
- **WHEN** only the host's box is ticked and a player walks in front of a guard
- **THEN** the guard does not react and the session goes on

#### Scenario: Ticked by the player who joined
- **WHEN** only the other player's box is ticked
- **THEN** guards see both players and the session goes on

#### Scenario: Ticked during a mission
- **WHEN** the host ticks the box during a mission
- **THEN** both players become invisible and the session goes on

#### Scenario: One player not updated
- **WHEN** one player's SplinterAPI cannot share the box
- **THEN** the updated copy leaves invisibility off
