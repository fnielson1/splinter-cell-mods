# Spec Delta

## MODIFIED Requirements

### Requirement: A mod can add a slider
The API SHALL add each labelled slider a mod registers, with its value from 0 to 200, to the settings area wherever the
game shows the Controls settings, in co-op and single player.

#### Scenario: Slider shown
- **WHEN** a mod has registered a slider and the player opens Settings > Controls from a main or pause menu
- **THEN** the slider shows with the mod's label and current value

#### Scenario: Slider changed
- **WHEN** the player changes it with the mouse or arrow keys
- **THEN** the mod is told the new value and the number beside it updates

#### Scenario: Several sliders
- **WHEN** mods register more than one slider
- **THEN** each shows and changes only its own mod's value

#### Scenario: Mod built for the earlier API
- **WHEN** a mod built before this change registers its slider
- **THEN** the slider shows in the settings area without rebuilding the mod

## REMOVED Requirements

### Requirement: The slider takes its place in keyboard navigation
**Reason**: Sliders now scroll inside the settings area.
**Migration**: Keyboard order is covered by `mod-settings-area`, "Every setting can be reached".

### Requirement: Adding a slider leaves the game stable
**Reason**: Stability now concerns the whole settings area.
**Migration**: Covered by `mod-settings-area`, "The area leaves the game stable".

### Requirement: A second slider is refused
**Reason**: Several controls are now allowed.
**Migration**: None for mods.
