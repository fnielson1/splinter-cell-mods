## ADDED Requirements

### Requirement: Sliders and checkboxes tell what they are set to
A slider SHALL be reported with its current value and its lowest and highest value, and a checkbox with "on" or "off".

#### Scenario: Game's slider
- **WHEN** a mod reads the controls of the display settings
- **THEN** the brightness slider has the value shown beside it and a range of 0 to 100

#### Scenario: Ticked box
- **WHEN** a checkbox is clicked and the controls are read again
- **THEN** its value has changed between "off" and "on"

### Requirement: Mod settings can be told apart
A mod's setting SHALL be reported with its type and name, and a slider or checkbox with the mod's label as its text.

#### Scenario: Mod slider
- **WHEN** a mod reads the controls of the keyboard and mouse settings
- **THEN** it can find another mod's slider by its label and type
