## ADDED Requirements

### Requirement: A mod can see what the player sees
A mod SHALL be able to get the open screens, the controls of the screen on top, and the game's state: size, menu cursor
and co-op frame.

#### Scenario: Main menu
- **WHEN** a mod reads the controls at the main menu
- **THEN** it gets each menu item with its text, one of them marked as focused

### Requirement: A mod can wait and click
A mod SHALL be able to describe a control by text, name, type, screen or value and have SplinterAPI wait for it and
click it, or wait for a screen or a co-op mission, up to a time limit. The call SHALL return at once and the mod SHALL
be told the outcome once, on the render thread.

#### Scenario: Click by text
- **WHEN** a mod asks to click "COOP" at the main menu
- **THEN** the co-op menu opens and the mod is told it was done

#### Scenario: Not there
- **WHEN** the time limit passes
- **THEN** the mod is told it failed, with what was wanted and what was on screen

#### Scenario: Two matches
- **WHEN** two controls match
- **THEN** nothing is pressed and the failure names both

### Requirement: A mod can send input to an unfocused copy
A mod SHALL be able to ask for its input to be taken while the game's window has no focus. Input it has not asked this
for SHALL stay limited to a focused window, as before.

#### Scenario: Unfocused copy
- **WHEN** a mod that asked for it clicks in a copy behind another window
- **THEN** the click happens

### Requirement: Outside programs add nothing
Everything remote control can do SHALL be available to a mod, and remote control SHALL work with no `[remote]` setting
affecting what mods can do.

#### Scenario: Remote control off
- **WHEN** `[remote] enabled=0` is set
- **THEN** a mod can still read controls and click them
