# settings-sliders Specification

## Purpose
Lets a mod offer a setting inside the game's own Controls settings.

## Requirements

### Requirement: A mod can add a slider
The API SHALL add one labelled slider with its value, from 0 to 200, to the keyboard and mouse settings wherever the
game shows that page, in co-op and single player.

#### Scenario: Slider shown
- **WHEN** a mod has registered a slider and the player opens Settings > Controls from a main or pause menu
- **THEN** the slider shows below Mouse Sensitivity with the mod's label and current value

#### Scenario: Slider changed
- **WHEN** the player changes it with the mouse or arrow keys
- **THEN** the mod is told the new value and the number beside it updates

### Requirement: The slider takes its place in keyboard navigation
The arrow keys SHALL move from Mouse Sensitivity down to the added slider and on to Invert Mouse, and back.

#### Scenario: Arrow keys
- **WHEN** the player presses Down on Mouse Sensitivity
- **THEN** the added slider is selected

### Requirement: Adding a slider leaves the game stable
With a slider added, loading a mission, quitting to a menu and exiting SHALL work as without it.

#### Scenario: Mission and exit
- **WHEN** the player starts a mission, quits to the menu and exits
- **THEN** nothing crashes

### Requirement: A second slider is refused
The API SHALL refuse further sliders and report the refusal to the mod.

#### Scenario: Two mods
- **WHEN** a second mod registers a slider
- **THEN** it is refused and the first slider works
