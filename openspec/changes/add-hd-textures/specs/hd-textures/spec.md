## ADDED Requirements

### Requirement: Added packs replace the game's textures
The mod SHALL replace the game's textures with those of every `.zip` and `.tpf` pack in its `packs` folder, in single
player and co-op, without the game being started by another program.

#### Scenario: A pack is added
- **WHEN** a pack is in the folder and the game is started
- **THEN** the textures it lists are drawn from the pack

#### Scenario: No pack
- **WHEN** the folder holds no pack
- **THEN** gMod is not loaded and the mod's log says why

### Requirement: A map has its own packs
The mod SHALL load a pack in a folder named after a map only while that map is the last one opened.

#### Scenario: Another mission is started
- **WHEN** a mission is opened after another with packs of its own
- **THEN** the other's packs are removed and this one's loaded, and the log says so

### Requirement: The packs can be switched off
The game's settings SHALL have an HD TEXTURES box, kept across restarts, that takes effect on the next start.

#### Scenario: Switched off
- **WHEN** the box is unticked and the game restarted
- **THEN** the game has its own textures and gMod is not loaded
