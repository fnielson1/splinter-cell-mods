# world-editing Specification

## Purpose

Lets mods change a running level and look around it, for level editors, practice tools and new challenges.

## Requirements

### Requirement: Mods can list the objects in the level
The API SHALL give a mod the guards and static objects of the running mission with their name, class, place and size,
and SHALL say which of them it can move.

#### Scenario: A crate
- **WHEN** a mod lists the objects in a mission
- **THEN** a crate placed in the map is listed with a name that is the same each time the mission is started

### Requirement: Mods can move and remove objects
The API SHALL move a listed guard, or remove a listed guard or static object, on request, and SHALL report when it
could not. It SHALL NOT remove a player.

#### Scenario: Removing a guard
- **WHEN** a mod removes a guard
- **THEN** the guard and what they carry are gone and the game keeps running

#### Scenario: Something that cannot move
- **WHEN** a mod moves a static object
- **THEN** nothing changes and the mod is told it failed

### Requirement: Mods can take over the view
The API SHALL let a mod pause the mission, place the camera, and receive mouse movement while the game does not act on
it, and SHALL give all three back when the mod releases them or the mission ends.

#### Scenario: Released
- **WHEN** a mod releases the camera, mouse and pause
- **THEN** the player sees and controls their character as before

### Requirement: Not in co-op
The API SHALL refuse to move, remove, pause or take the camera in a co-op game, other than through saved level changes.

#### Scenario: Co-op
- **WHEN** a mod moves an object during a co-op mission
- **THEN** nothing moves and the mod is told it failed
