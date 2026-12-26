# remote-control Specification

## Purpose
Lets a program on the same PC play a running copy of the game: send it input and see its screen, for reproducing
problems without a person at the keyboard.

## Requirements

### Requirement: Local programs only
Remote control SHALL accept commands only from programs on the same PC running as the same user.

#### Scenario: Another computer
- **WHEN** another computer on the network tries to connect
- **THEN** the connection is refused

### Requirement: Each game copy is addressed separately
A program SHALL be able to list the running copies and send a command to exactly one of them.

#### Scenario: Two copies from one folder
- **WHEN** two copies are running and a key is sent to the second
- **THEN** only the second reacts

### Requirement: Keyboard and mouse input
A program SHALL be able to press, hold and release keys and mouse buttons and move the mouse, in menus and in missions,
including while the copy's window does not have focus.

#### Scenario: Unfocused copy
- **WHEN** a movement key is held for one second on the copy that does not have focus
- **THEN** its character walks for about one second

#### Scenario: Looking around
- **WHEN** a mouse movement is sent during a mission
- **THEN** the camera turns

### Requirement: Nothing stays held
Keys and buttons held by a program SHALL be released when it disconnects.

#### Scenario: Program stops mid-press
- **WHEN** the program ends while holding a key
- **THEN** the game sees the key released

### Requirement: Screenshots
A program SHALL be able to save what a copy is currently drawing to an image file, including while its window is covered.

#### Scenario: Covered window
- **WHEN** a screenshot is requested of a copy whose window is behind another
- **THEN** the image shows that copy's current picture

### Requirement: Failures are reported
A command that cannot be carried out SHALL be answered with the reason, and the game SHALL keep running.

#### Scenario: Unknown key
- **WHEN** a program sends a key name that does not exist
- **THEN** it receives an error naming the key

### Requirement: On unless turned off
Remote control SHALL be available in co-op and single player unless the user has turned it off in SplinterAPI's settings
file.

#### Scenario: Default install
- **WHEN** the game runs without the setting
- **THEN** a program on the same PC can send it input and take its screenshots

#### Scenario: Turned off
- **WHEN** the game runs with the setting turned off
- **THEN** no program can send it input or take its screenshots through SplinterAPI
