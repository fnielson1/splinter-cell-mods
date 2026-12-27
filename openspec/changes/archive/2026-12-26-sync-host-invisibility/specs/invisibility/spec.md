## ADDED Requirements

### Requirement: The host decides in co-op
In co-op the host's INVISIBILITY box SHALL apply to both players and the other player's box SHALL do nothing, from both
copies changing at the same point so that the session goes on. Unless both players have a mod that shares it,
invisibility SHALL be off in co-op.

#### Scenario: Ticked by the host
- **WHEN** only the host's box is ticked and a player walks in front of a guard
- **THEN** the guard does not react and the session goes on

#### Scenario: Ticked by the player who joined
- **WHEN** only the other player's box is ticked
- **THEN** guards see both players and the session goes on

#### Scenario: Ticked during a mission
- **WHEN** the host ticks the box during a mission
- **THEN** both players become invisible and the session goes on

#### Scenario: One player not updated
- **WHEN** one player's SplinterAPI cannot share the box
- **THEN** the updated copy leaves invisibility off
