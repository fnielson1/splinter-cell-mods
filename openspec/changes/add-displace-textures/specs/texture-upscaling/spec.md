# Spec Delta

## Purpose

Turns saved textures into an enlarged texture pack that the mod loads, without exhausting the game's memory.

## ADDED Requirements

### Requirement: Saved textures become a pack
The tool SHALL write a pack of enlarged textures, with smaller versions of each for distance, that the mod loads from
the map's folder.

#### Scenario: Building a pack
- **WHEN** the tool is run on a map's capture folder
- **THEN** it writes a pack and reports how many textures went in and how many were left out, and why

### Requirement: Textures keep their meaning
The tool SHALL keep a texture's transparency, and SHALL NOT run the AI upscaler on textures that describe surface
shape rather than colour.

#### Scenario: A fence texture
- **WHEN** a texture with see-through parts is enlarged
- **THEN** the same parts are see-through

#### Scenario: A normal map
- **WHEN** a saved texture is a surface-shape map
- **THEN** it is left out, so the game's own is used

### Requirement: Only artwork is replaced
The tool SHALL leave out textures that are not the game's artwork, such as lighting tables, fonts, effects and
interface images.

#### Scenario: A lighting table
- **WHEN** a saved texture is not in a format the game uses for its artwork
- **THEN** it is left out, so lighting looks as it does without the pack

### Requirement: The pack has a size limit
The tool SHALL keep a pack's memory use within a limit, making the largest textures smaller to fit, and SHALL leave
out the textures the user lists.

#### Scenario: Too much for the limit
- **WHEN** the enlarged textures would exceed the limit
- **THEN** the pack written is within it and the tool says what it reduced
