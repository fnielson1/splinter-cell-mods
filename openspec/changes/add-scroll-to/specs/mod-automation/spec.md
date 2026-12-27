## ADDED Requirements

### Requirement: A mod can scroll to a control
A control out of view SHALL be reported as such. A mod SHALL be able to have SplinterAPI scroll until a described
control is in view, and be told where it then is. Scrolling SHALL NOT change any setting.

#### Scenario: Below the list
- **WHEN** a mod scrolls to a key binding further down than the list shows
- **THEN** the list scrolls until the row shows, and a click on it reaches that row

#### Scenario: Mod setting
- **WHEN** a mod scrolls to a setting below the settings area
- **THEN** the area scrolls until the setting shows

#### Scenario: After a slider
- **WHEN** a slider was used last and a mod scrolls a list
- **THEN** the list scrolls and the slider keeps its value
