# Spec Delta

## ADDED Requirements

### Requirement: A mod asks only for the interface it needs
A mod SHALL work with any SplinterAPI that provides the interface version the mod needs, even one older than the mod was
built with. A feature newer than the installed interface SHALL be reported to the mod as unavailable.

#### Scenario: Mod rebuilt after the interface grew
- **WHEN** a mod that uses nothing new is rebuilt against a newer interface and the installed SplinterAPI is older
- **THEN** the mod works unchanged

#### Scenario: Optional newer feature
- **WHEN** a mod asks for a setting the installed SplinterAPI is too old to offer
- **THEN** it is told the setting is unavailable and the game does not crash
