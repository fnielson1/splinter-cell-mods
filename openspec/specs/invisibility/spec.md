# invisibility Specification

## Purpose
Lets a player go unseen by the guards, as a cheat switched on and off in the game.

## Requirements

### Requirement: Guards cannot see an invisible player
While invisibility is on, guards SHALL NOT see the player, in co-op and single player. The player SHALL still see
their own character. Noises the player makes and security cameras are not
affected.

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
