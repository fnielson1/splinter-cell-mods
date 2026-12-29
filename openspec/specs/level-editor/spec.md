# level-editor Specification

## Purpose

Lets a player change where things are in a mission from inside the game and keep the result.

## Requirements

### Requirement: The editor opens and closes during a mission
A key SHALL open the editor in a single player mission and close it again. While it is open the mission SHALL be paused
and the keys and mouse SHALL drive the editor, not the character. The key SHALL be changeable in the mod's settings.

#### Scenario: Closing
- **WHEN** the editor is closed
- **THEN** the mission continues with the character where they were

#### Scenario: Co-op
- **WHEN** the key is pressed in a co-op mission
- **THEN** the editor stays closed and says it works in single player only

### Requirement: Free camera
While the editor is open the player SHALL be able to fly the camera anywhere in the level.

#### Scenario: Through a wall
- **WHEN** the camera is flown into a wall
- **THEN** it passes through

### Requirement: Selecting by aiming
The editor SHALL select the object at the centre of the screen on request, mark it and show its name and class.

#### Scenario: Aiming at a guard
- **WHEN** the player aims at a guard and selects
- **THEN** that guard is marked and named

### Requirement: Moving and deleting
The player SHALL be able to delete the selected guard or object, and move a selected guard in all three directions, and
see the result at once.

#### Scenario: Moving a static object
- **WHEN** the player tries to move a static object
- **THEN** it stays and the editor says static objects can only be deleted

#### Scenario: Delete a player
- **WHEN** the player tries to delete their own character
- **THEN** nothing happens and the editor says why

### Requirement: Saving
Saving SHALL write the session's changes, together with those already applied from the map's file, and say how many
there are. Unsaved changes SHALL be lost when the mission ends.

#### Scenario: Editing again
- **WHEN** a mission with saved changes is edited further and saved
- **THEN** the file holds the earlier changes and the new ones
