# api-loading Specification

## Purpose
Lets a mod use SplinterAPI safely, whatever order the game loads mods in and whichever versions are installed.

## Requirements

### Requirement: Mods find the API in any load order
A mod SHALL be able to use the API whether the game loads SplinterAPI before or after it.

#### Scenario: Mod loaded first
- **WHEN** the loader loads a mod before SplinterAPI
- **THEN** the mod's features work as if SplinterAPI had been loaded first

### Requirement: Versions are checked
The API SHALL refuse a mod that needs an interface version it does not provide, and a refused mod SHALL do nothing to
the game.

#### Scenario: Older SplinterAPI
- **WHEN** a mod needs a newer interface than the installed SplinterAPI has
- **THEN** the mod logs both versions and the game runs without that mod's features

#### Scenario: Newer compatible SplinterAPI
- **WHEN** the installed SplinterAPI has a newer interface with the same major version
- **THEN** the mod works unchanged

### Requirement: A missing SplinterAPI is harmless
A mod SHALL log that SplinterAPI is missing and leave the game unchanged.

#### Scenario: SplinterAPI.asi not installed
- **WHEN** the game starts with a mod installed and no `SplinterAPI.asi`
- **THEN** the game starts and plays normally and the mod's log names the missing file

### Requirement: Only requested parts of the game are hooked
The API SHALL change a part of the game only when a loaded mod has asked for the feature that needs it, or the user has
turned on a feature of the API's own. Keeping videos visible is the one exception that needs neither.

#### Scenario: Only menu mouse installed
- **WHEN** the game runs with SplinterAPI and menu mouse alone, with remote control off
- **THEN** no network, file, keyboard or drawing functions are hooked

#### Scenario: Remote control turned on
- **WHEN** the game runs with remote control on and no mods
- **THEN** only the input and drawing functions remote control needs are hooked

### Requirement: Videos stay visible
The API SHALL stop Windows from covering the game's window with its "(Not Responding)" picture, with or without mods.

#### Scenario: New solo game
- **WHEN** the intro video of a new solo game is playing and the player has pressed a key
- **THEN** the video keeps being shown until the mission loads

### Requirement: An unsupported game degrades by feature
A feature the API cannot provide in the running game SHALL be reported as unavailable to the mod and logged, without
disabling the other features.

#### Scenario: Versus
- **WHEN** a mod asks for menu mouse movement or a settings slider in Versus
- **THEN** it is told the feature is unavailable, and screen panels and network interception still work

### Requirement: A mod asks only for the interface it needs
A mod SHALL work with any SplinterAPI that provides the interface version the mod needs, even one older than the mod was
built with. A feature newer than the installed interface SHALL be reported to the mod as unavailable.

#### Scenario: Mod rebuilt after the interface grew
- **WHEN** a mod that uses nothing new is rebuilt against a newer interface and the installed SplinterAPI is older
- **THEN** the mod works unchanged

#### Scenario: Optional newer feature
- **WHEN** a mod asks for a setting the installed SplinterAPI is too old to offer
- **THEN** it is told the setting is unavailable and the game does not crash
