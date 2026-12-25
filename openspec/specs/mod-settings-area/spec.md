# mod-settings-area Specification

## Purpose
Fits any number of mod settings into the game's Controls settings by scrolling through them.

## Requirements

### Requirement: One area holds every setting row
With mod settings registered, Settings > Controls SHALL show Mouse Sensitivity, the mod settings in the order
registered, and Invert Mouse in one area at most two and a half rows high. It SHALL have a scrollbar only when the rows
do not all fit. The key bindings list SHALL keep its own scrollbar and give up only the room the area needs.

#### Scenario: One mod setting
- **WHEN** one mod setting is registered
- **THEN** all three rows show, with no scrollbar

#### Scenario: Several mod settings
- **WHEN** two or more mod settings are registered
- **THEN** two rows show with a scrollbar, and below them the next row's name, or the whole row if it is a checkbox or
  button

#### Scenario: End of the list
- **WHEN** the player scrolls to the bottom
- **THEN** Invert Mouse shows complete in the half row, with nothing empty below it

#### Scenario: No mod settings
- **WHEN** no mod setting is registered
- **THEN** the Controls page is the game's own

### Requirement: Every setting can be reached
Dragging or clicking the scrollbar, and moving past the last visible row with the arrow keys, SHALL scroll by whole
rows.

#### Scenario: Scrolled with the mouse
- **WHEN** the player moves the scrollbar to the bottom
- **THEN** the last rows show with their own names and current values

#### Scenario: Wheel over the area
- **WHEN** the player turns the mouse wheel with the cursor over the settings rows or their scrollbar
- **THEN** the settings rows scroll

#### Scenario: Wheel over the key bindings
- **WHEN** the player turns the mouse wheel with the cursor over the key bindings list
- **THEN** the list scrolls and the settings rows stay

#### Scenario: Scrollbar clear of the values
- **WHEN** a value has three digits and the scrollbar shows
- **THEN** the whole value is readable at every scrollbar position

#### Scenario: Scrolled with the keyboard
- **WHEN** the player presses Down on the lowest control and more rows follow
- **THEN** the next row scrolls into view and is selected

#### Scenario: Value kept while out of view
- **WHEN** the player changes a setting, scrolls away and scrolls back
- **THEN** it shows the changed value

### Requirement: The game's own settings still work
Mouse Sensitivity and Invert Mouse SHALL behave as without the area, including after being scrolled out of view.

#### Scenario: Changed after scrolling
- **WHEN** the player scrolls away, scrolls back and changes Invert Mouse or Mouse Sensitivity
- **THEN** the game uses the new value as it would without the area

### Requirement: The area leaves the game stable
With the area present, loading a mission, quitting to a menu and exiting SHALL work as without it. If the game's menu
file is not as expected, the menus SHALL be left unchanged and the reason logged.

#### Scenario: Mission and exit
- **WHEN** the player scrolls the area, starts a mission, quits to the menu and exits
- **THEN** nothing crashes

#### Scenario: Unexpected menu file
- **WHEN** the menu file does not have the expected layout
- **THEN** the game runs with its own menus and the log says why
