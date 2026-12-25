# map-events Specification

## Purpose
Lets mods behave differently in the menus and in a mission.

## Requirements

### Requirement: Mods are told when a map opens
The API SHALL tell subscribed mods the name of each map the game opens and whether it is a mission or a menu map.

#### Scenario: Mission starts
- **WHEN** the game opens a mission map in co-op, single player or Versus
- **THEN** subscribed mods are told a mission is running

#### Scenario: Back to the menu
- **WHEN** the game opens a menu or lobby map
- **THEN** subscribed mods are told the game is in a menu
