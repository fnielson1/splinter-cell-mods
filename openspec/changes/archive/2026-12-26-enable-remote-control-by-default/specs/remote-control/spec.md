# Spec Delta

## REMOVED Requirements

### Requirement: Off unless turned on
**Reason**: Remote control is now on by default.
**Migration**: A player who does not want it sets `[remote] enabled=0` in `SplinterAPI.ini`.

## ADDED Requirements

### Requirement: On unless turned off
Remote control SHALL be available in co-op and single player unless the user has turned it off in SplinterAPI's settings
file.

#### Scenario: Default install
- **WHEN** the game runs without the setting
- **THEN** a program on the same PC can send it input and take its screenshots

#### Scenario: Turned off
- **WHEN** the game runs with the setting turned off
- **THEN** no program can send it input or take its screenshots through SplinterAPI
