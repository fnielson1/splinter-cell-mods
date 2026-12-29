# level-changes Specification

## Purpose

Keeps changes made to a map in a file and applies them each time the mission starts, alone or with a co-op partner.

## Requirements

### Requirement: Changes are kept per map in a readable file
Changes to a map SHALL be stored in one text file for that map, which a player can read, edit and send to someone else.

#### Scenario: Sharing
- **WHEN** a player copies another player's file for a map into the same folder
- **THEN** the same changes appear when they play that map

### Requirement: Changes are applied when the mission starts
The changes for a map SHALL be applied each time its mission starts or a saved game of it is loaded.

#### Scenario: Restart
- **WHEN** a mission with changes is restarted
- **THEN** the moved guards start at their new places and the removed guards and objects are gone

#### Scenario: Saved game
- **WHEN** a saved game made after the changes is loaded
- **THEN** the mission has each change once and no error is shown

### Requirement: A bad entry does not stop the rest
An entry that cannot be read or applied SHALL be skipped and written to the mod's log with the reason.

#### Scenario: Unknown object
- **WHEN** the file names an object the map does not have
- **THEN** the other changes are applied and the log names the missing one

### Requirement: Co-op applies changes only when both players match
In co-op the changes SHALL be applied only when both players have the same changes for the map. Otherwise neither copy
applies them and each player is told on screen.

#### Scenario: Same file
- **WHEN** both players have the same file and start a co-op mission
- **THEN** both see the same changes and the session stays connected

#### Scenario: Different or missing file
- **WHEN** one player's file differs or is missing
- **THEN** both play the unchanged map, stay connected and are told the files differ
