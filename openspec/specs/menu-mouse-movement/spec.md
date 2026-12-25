# menu-mouse-movement Specification

## Purpose
Lets a mod adjust the mouse cursor in the game's menus and quick inventory without affecting aiming.

## Requirements

### Requirement: Mods can change menu cursor movement
The API SHALL let a mod change each horizontal and vertical mouse movement before the game moves its menu or quick
inventory cursor, in co-op and single player.

#### Scenario: Scaled movement
- **WHEN** a mod halves the movement
- **THEN** the menu cursor travels half as far for the same mouse motion and aiming is unchanged
