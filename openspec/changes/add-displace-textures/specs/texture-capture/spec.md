# Spec Delta

## Purpose

Saves the textures the game loads, identified as texture packs identify them, so that replacements can be made.

## ADDED Requirements

### Requirement: A map's textures can be saved
While capture is switched on, the mod SHALL save every still texture the game has loaded once a map is running to a
folder named after the map, once each, named by the ID a texture pack uses for it, without the player moving.

#### Scenario: A map is started with capture on
- **WHEN** a mission is started with capture on and has finished loading
- **THEN** its textures, seen or not, are in the map's capture folder and the log says how many were saved

#### Scenario: The IDs match
- **WHEN** a mission with an existing pack is captured
- **THEN** saved textures have the same IDs as textures that pack replaces

#### Scenario: A texture cannot be read
- **WHEN** a loaded texture cannot be read
- **THEN** it is skipped, the game goes on and the log counts it

### Requirement: Capture takes the game's own textures
The mod SHALL NOT load texture packs while capture is on.

#### Scenario: Packs are present
- **WHEN** capture is on and the map has a pack
- **THEN** the saved textures are the game's own

### Requirement: Capture is off unless asked for
Capture SHALL be off unless switched on in the mod's settings file, and then SHALL cost the game nothing.

#### Scenario: Default install
- **WHEN** the mod is installed and capture has not been switched on
- **THEN** nothing is saved
