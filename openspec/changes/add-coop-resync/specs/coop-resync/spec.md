# Spec Delta

## Purpose

Keeps a co-op session going when the two copies of the game stop agreeing, by bringing both to the host's values
instead of letting the game disconnect.

## ADDED Requirements

### Requirement: A disagreement does not end the session
In co-op, when the game's check of the two copies fails and both players can resync, the session SHALL stay connected
and a resync SHALL start.

#### Scenario: Copies drift apart
- **WHEN** one copy's simulation differs from the other's during a mission
- **THEN** neither player is returned to the menu and a resync starts

### Requirement: The host's values win
A resync SHALL give both copies the host's shared random sequence and the host's position, facing and health of every
player and guard. Both copies SHALL take them at the same point of the simulation, within 5 seconds of the failed check.
Values may therefore step back on the host's screen too.

#### Scenario: Guard in two places
- **WHEN** a guard stands in different places on the two PCs and the resync completes
- **THEN** on both PCs the guard is where the host's copy had it

#### Scenario: Agreement restored
- **WHEN** the resync has repaired everything that differed
- **THEN** the game's check passes again and play continues

### Requirement: Failed resyncs end as before
If the copies still disagree after 3 resyncs within one minute, the session SHALL end as it does without this feature,
and the log SHALL say that resyncing gave up.

#### Scenario: Difference that is not copied
- **WHEN** the copies differ in something a resync does not copy and the check keeps failing
- **THEN** after the third resync the game disconnects

### Requirement: Both players must support it
Unless both players run a version that can resync and have it turned on, co-op SHALL behave as without the feature.

#### Scenario: One player not updated
- **WHEN** only one player can resync and the check fails
- **THEN** the session ends as it does today

#### Scenario: Turned off
- **WHEN** a player sets `resync=0` under `[coop]` in SplinterAPI.ini
- **THEN** the check ends the session as it does today

### Requirement: Players are told
While a resync runs, each copy SHALL show a short notice, and SHALL log the frame of the failed check and the outcome.

#### Scenario: Notice
- **WHEN** a resync starts
- **THEN** both players see the notice, and it goes away once the resync is over
