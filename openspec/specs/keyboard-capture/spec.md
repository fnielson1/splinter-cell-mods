# keyboard-capture Specification

## Purpose
Lets a mod accept typed input without the game acting on the same keys.

## Requirements

### Requirement: Captured keys are hidden from the game
While any mod holds keyboard capture, the game SHALL receive no key input, however it reads the keyboard.

#### Scenario: Typing an address
- **WHEN** a mod holds capture and the player presses digits, Enter or Escape
- **THEN** the game's menu does not react

### Requirement: Capture ends when its holder releases it
The game SHALL receive keys again once no mod holds capture.

#### Scenario: Two holders
- **WHEN** one of two holding mods releases
- **THEN** the keyboard stays hidden until the other releases too
