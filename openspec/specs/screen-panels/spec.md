# screen-panels Specification

## Purpose
Lets mods show text over the game in every game mode without doing their own Direct3D work.

## Requirements

### Requirement: Mods can show a text panel
The API SHALL draw a mod's lines of text in a box at the top right of the screen, in co-op, single player and Versus,
and SHALL reflect new or hidden text by the next frames.

#### Scenario: Show and update
- **WHEN** a mod sets lines of text and later changes them
- **THEN** the box shows the latest lines, sized to fit them

#### Scenario: Hide
- **WHEN** a mod clears its panel
- **THEN** nothing is drawn for it

#### Scenario: Resolution change
- **WHEN** the game resets its display at another resolution
- **THEN** the box stays at the top right with text scaled to the new height

### Requirement: Panels do not overlap
Panels from different mods SHALL be drawn one below another.

#### Scenario: Two panels
- **WHEN** two mods show panels
- **THEN** both are readable

### Requirement: Mods are told about frames
The API SHALL notify a subscribed mod once for every frame the game presents.

#### Scenario: Game stops drawing
- **WHEN** the game presents no frames for a while, as during a long load
- **THEN** the mod receives no notifications until drawing resumes
