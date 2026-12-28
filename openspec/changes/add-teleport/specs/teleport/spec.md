## ADDED Requirements

### Requirement: A mod can move a player or guard

The mod interface SHALL let a mod move a player or guard, named by the id the world reading gives, so that its middle is
at a given place. It SHALL answer false, and move nothing, when no player or guard has the id, the place is not numbers
or the game refuses.

#### Scenario: The player is moved

- **WHEN** a mod moves the local player to the position a guard was read at, during a single player mission
- **THEN** it answers true and the next reading has the player there

#### Scenario: A camera cannot be moved

- **WHEN** a mod gives a camera's id
- **THEN** it answers false

### Requirement: Remote control does not move anyone in co-op

The remote `teleport` command SHALL be refused during a co-op mission, because only one copy would move.

#### Scenario: Asked in co-op

- **WHEN** `teleport` is sent to a copy in a co-op mission
- **THEN** the reply is an error and no one moves
