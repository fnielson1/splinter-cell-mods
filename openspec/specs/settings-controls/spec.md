# settings-controls Specification

## Purpose
Lets a mod offer on/off settings and actions on the Controls settings.

## Requirements

### Requirement: A mod can add a checkbox
The API SHALL add a labelled on/off checkbox showing the mod's current value and tell the mod when it changes.

#### Scenario: Toggled
- **WHEN** the player toggles it with the mouse or keyboard
- **THEN** it shows the new state and the mod is told

### Requirement: A mod can add a button
The API SHALL add a labelled button and tell the mod each time the player presses it.

#### Scenario: Pressed
- **WHEN** the player presses it with the mouse or keyboard
- **THEN** the mod is told once and the page stays open
