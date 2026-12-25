# Spec Delta

## Purpose

Lets a mod offer on/off settings, choices from a list and actions on the Mods page.

## ADDED Requirements

### Requirement: A mod can add a checkbox
The API SHALL add a labelled on/off checkbox showing the mod's current value and tell the mod when it changes.

#### Scenario: Toggled
- **WHEN** the player toggles it with the mouse or keyboard
- **THEN** it shows the new state and the mod is told

### Requirement: A mod can add a dropdown
The API SHALL add a labelled dropdown listing the mod's choices with its current one selected, and tell the mod which
choice the player picks.

#### Scenario: Choice picked
- **WHEN** the player picks another choice with the mouse or keyboard
- **THEN** it shows as selected and the mod is told its position in the list

### Requirement: A mod can add a button
The API SHALL add a labelled button and tell the mod each time the player presses it.

#### Scenario: Pressed
- **WHEN** the player presses it with the mouse or keyboard
- **THEN** the mod is told once and the page stays open
