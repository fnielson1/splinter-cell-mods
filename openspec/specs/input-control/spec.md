# input-control Specification

## Purpose
Lets a mod act in the game with the keyboard and mouse, in menus and in missions, as a player would.

## Requirements

### Requirement: A mod can press and release keys and mouse buttons
The API SHALL let a mod press and release any keyboard key and mouse button, and the game SHALL treat a held one as held
until the mod releases it.

#### Scenario: Walking
- **WHEN** a mod presses the forward key in a mission and releases it two seconds later
- **THEN** the character walks for those two seconds and then stops

#### Scenario: Switching and firing
- **WHEN** a mod picks a weapon in the quick inventory, draws it and presses the fire button
- **THEN** that weapon fires

#### Scenario: Navigating
- **WHEN** a mod presses the arrow keys and Enter in a menu
- **THEN** the menu responds as it does to the player

### Requirement: A mod can move the mouse
The API SHALL let a mod move the mouse by a distance, moving the camera or aim in a mission and the cursor in the quick
inventory.

#### Scenario: Aiming
- **WHEN** a mod moves the mouse right while a weapon is aimed
- **THEN** the aim turns right

#### Scenario: Player moving at the same time
- **WHEN** the player moves the mouse while a mod does
- **THEN** both movements take effect

### Requirement: A mod's input does not outlive its use
The API SHALL release what a mod holds when the mod asks and when the game's window loses focus, and SHALL refuse input
while the window is not focused.

#### Scenario: Alt+Tab while a mod holds a key
- **WHEN** the player switches to another program while a mod holds forward
- **THEN** the key is released and the character is not walking when the player returns

#### Scenario: Two mods hold one key
- **WHEN** two mods hold a key and one releases it
- **THEN** the game still sees it held

### Requirement: Unavailable input is reported
Where input cannot be sent, the API SHALL tell the mod and leave the game unchanged.

#### Scenario: Versus
- **WHEN** a mod asks to send input in Versus
- **THEN** it is told the feature is unavailable

#### Scenario: Older SplinterAPI
- **WHEN** a mod that treats input as optional runs with an interface 1.1 SplinterAPI
- **THEN** it is told the feature is unavailable and the game does not crash
