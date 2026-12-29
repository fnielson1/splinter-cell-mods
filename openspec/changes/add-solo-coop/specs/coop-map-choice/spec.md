# Spec Delta

## Purpose

Lets mods have a co-op game load a map other than the one chosen in the menu, without the two copies ending up on
different maps.

## ADDED Requirements

### Requirement: A mod can choose the map of a co-op mission
The API SHALL let a mod name the map that a co-op mission loads in place of the one chosen in the menu. The game's
files on disk MUST NOT be changed.

#### Scenario: Another map
- **WHEN** both copies run a mod that names Lighthouse in place of Panama and the players launch Panama
- **THEN** both load Lighthouse

#### Scenario: Nothing named
- **WHEN** no mod names another map
- **THEN** co-op and single player load what they did before

### Requirement: Both copies agree before loading
The named map SHALL be loaded only when both copies name the same one. Otherwise both SHALL load the map chosen in the
menu, and each player who has a mod naming a map SHALL be told on screen.

#### Scenario: Only one player has it on
- **WHEN** one player has the mod's setting off, or not the mod at all, and the mission is launched
- **THEN** both load Panama, stay connected and nothing crashes
