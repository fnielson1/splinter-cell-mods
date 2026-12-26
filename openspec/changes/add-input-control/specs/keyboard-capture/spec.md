# Spec Delta

## MODIFIED Requirements

### Requirement: Captured keys are hidden from the game
While any mod holds keyboard capture, the game SHALL receive no key input from the player, however it reads the
keyboard. Input sent through the API SHALL still reach it.

#### Scenario: Typing an address
- **WHEN** a mod holds capture and the player presses digits, Enter or Escape
- **THEN** the game's menu does not react

#### Scenario: Mod driving while capturing
- **WHEN** a mod holds capture and sends a key press
- **THEN** the game reacts to it
