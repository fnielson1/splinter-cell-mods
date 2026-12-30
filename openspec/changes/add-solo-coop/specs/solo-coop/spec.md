# Spec Delta

## Purpose

Lets two players play a mission made for one, together and to the end.

## ADDED Requirements

### Requirement: Solo missions are in the co-op list
The mod SHALL list the solo missions in the co-op menu's MISSION list after the co-op ones, and the list SHALL be
scrollable to all of them.

#### Scenario: Choosing one
- **WHEN** a host with the mod scrolls down the MISSION list and picks a solo mission
- **THEN** the lobby shows the partner its name, and both load that mission with a Sam each

### Requirement: Both players are in the mission
A solo mission started in co-op SHALL give each player their own Sam, placed where they can move, which they control
and see the other one control.

#### Scenario: Start of Lighthouse
- **WHEN** two players launch Lighthouse
- **THEN** both reach the mission, each moves their own character, and each sees the other move

### Requirement: The session stays connected
The two copies SHALL stay in step for the length of the mission.

#### Scenario: A whole mission
- **WHEN** two players play Lighthouse from start to finish
- **THEN** the session does not disconnect

### Requirement: The mission can be finished
Every objective needed to complete the mission SHALL be completable with two players, by either of them, and
completing the mission SHALL end it for both.

#### Scenario: Either player
- **WHEN** one player does what an objective asks while the other is elsewhere
- **THEN** the objective is completed for both, and both players' objective and note screens show it

#### Scenario: A door or event made for one Sam
- **WHEN** either player reaches a place that opens a door or starts an event
- **THEN** it happens once and the mission carries on

#### Scenario: The end
- **WHEN** the last objective is completed
- **THEN** both players are shown that the mission succeeded

### Requirement: Guards react to both players
Guards, cameras and alarms SHALL notice either player as they would notice a lone one.

#### Scenario: The partner is seen
- **WHEN** the joining player walks into a guard's view
- **THEN** the guard reacts to them
