## ADDED Requirements

### Requirement: Controls on screen can be listed
A program SHALL be able to get the controls of the menu screen a copy shows on top: each one's screen, type, visible text,
name where it has a known one, whether it has the focus, whether it can be used, and where it is.

#### Scenario: Main menu
- **WHEN** the controls are listed at the main menu
- **THEN** each menu item appears with the text the player sees and exactly one is marked as focused

#### Scenario: No menu
- **WHEN** the controls are listed while no menu is open
- **THEN** the list is empty and the reply is not an error

### Requirement: Game state can be read
A program SHALL be able to tell which menu screens are open and whether a co-op mission is running.

#### Scenario: In a mission
- **WHEN** the state is read during a co-op mission
- **THEN** it reports the mission as running, with its frame number

### Requirement: Controls are found by what the player sees
The PowerShell tools SHALL find a control by its visible text, ignoring case, optionally narrowed by type or screen, or
by its name. An action on a description that matches more than one control SHALL fail and list the matches.

#### Scenario: Text and type
- **WHEN** a script asks for the button with the text "LAUNCH"
- **THEN** a label with the same text is not matched

#### Scenario: Two matches
- **WHEN** a script clicks a description that two controls match
- **THEN** nothing is pressed and the error names both

### Requirement: Scripts wait instead of guessing
The PowerShell tools SHALL wait until a control, screen or game state is there, up to a time limit, and continue as
soon as it is. On reaching the limit they SHALL fail with what was wanted and what was on screen.

#### Scenario: Slow screen
- **WHEN** a script waits for a control on a screen that takes several seconds to appear
- **THEN** it continues once the control appears

#### Scenario: Wrong screen
- **WHEN** the wanted control never appears
- **THEN** the error lists the open screens and their controls

### Requirement: A found control can be activated
A script SHALL be able to click a control it found, with the effect a player's choosing it has, including on a copy
whose window does not have focus. A click that cannot be carried out SHALL fail.

#### Scenario: Item not highlighted
- **WHEN** a script clicks a menu item while another item is highlighted
- **THEN** the clicked item is the one the game acts on

#### Scenario: Unusable control
- **WHEN** a script clicks a control that cannot be used and stays so until the time limit
- **THEN** the click fails and says why
