# Spec Delta

## MODIFIED Requirements

### Requirement: Only requested parts of the game are hooked
The API SHALL change a part of the game only when a loaded mod has asked for the feature that needs it, or the user has
turned on a feature of the API's own. Keeping videos visible is the one exception that needs neither.

#### Scenario: Only menu mouse installed
- **WHEN** the game runs with SplinterAPI and menu mouse alone, with remote control off
- **THEN** no network, file, keyboard or drawing functions are hooked

#### Scenario: Remote control turned on
- **WHEN** the game runs with remote control on and no mods
- **THEN** only the input and drawing functions remote control needs are hooked
