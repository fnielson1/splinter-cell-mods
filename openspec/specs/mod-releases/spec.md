# mod-releases Specification

## Purpose
Lets a player get and update SplinterAPI and each mod on its own, without one update undoing another.

## Requirements

### Requirement: Each part is released on its own
SplinterAPI and each mod SHALL have its own version number, release and download, and releasing one SHALL NOT release
or renumber the others.

#### Scenario: One mod is fixed
- **WHEN** a new version of menu mouse is released
- **THEN** its release holds only menu mouse, and the latest SplinterAPI and IP overlay releases stay as they were

#### Scenario: Version does not match
- **WHEN** a release is started with a version that differs from the part's own
- **THEN** nothing is published

### Requirement: A download holds only its own part
SplinterAPI's download SHALL hold SplinterAPI and the ASI loader. A mod's download SHALL hold that mod and its
instructions, which say which SplinterAPI version it needs. Each is installed by extracting it into the game folder.

#### Scenario: New player
- **WHEN** a player extracts SplinterAPI and then a mod into a clean game folder
- **THEN** the mod works

#### Scenario: Mod installed after a newer API
- **WHEN** a player with a newer SplinterAPI installs a mod
- **THEN** SplinterAPI and the loader are not replaced

### Requirement: A download sets the shipped settings
A mod's download SHALL hold its settings file, and installing it SHALL put that file in place of the player's.

#### Scenario: Update
- **WHEN** a player who changed a mod's settings extracts a newer version of it
- **THEN** the settings are the ones that version ships with

### Requirement: Installed versions can be told apart
SplinterAPI and each mod SHALL write its own version to its log when the game starts.

#### Scenario: Reporting a problem
- **WHEN** the game has started
- **THEN** each log shows the version of the part that wrote it
