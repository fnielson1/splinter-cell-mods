## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Guards cannot see an invisible player
While invisibility is on, guards SHALL NOT see the player, in co-op and single player. The player SHALL still see
their own character. Noises the player makes are not affected.

#### Scenario: In front of a guard
- **WHEN** invisibility is on and the player stands lit in front of a guard
- **THEN** the guard does not react to the player

#### Scenario: Switched off
- **WHEN** the player switches invisibility off
- **THEN** guards can see the player again
