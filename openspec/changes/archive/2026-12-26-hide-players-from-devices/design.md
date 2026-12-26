# Design

## Context

- A laser traces its beam in native code and asks whether the pawn it hits is exempt, which only guards ever are.
- A motion sensor is native and first filters by `eDetectionType`: 0 anyone, 1 guards, 2 players.
- A wall mine is script. For a player it copies the class default `MovementThreshold` over its own and compares the
  player's speed with it; for a guard it computes one from the guard's speed.

## Decisions

- Lasers: hook the exemption test in SplinterAPI and answer "exempt" for a hidden actor.
- Sensors: no hook. Cheats sets type 0 to 1. A type 2 sensor watches only players, so its speed threshold is raised
  instead, or guards would start setting it off. Type 1 is left alone.
- Mines: no hook. Cheats raises the class default, which guards never read and saves do not keep. It writes it only if
  the class's default radius and height are a mine's.

## Risks

- A motion sensor in a game saved while invisible stays changed when loaded with the box off.
- A sensor or laser wired by its map to react to entry alone, apart from its beam, was not looked for.
- Untested: co-op, type 2 sensors in the game, unticking mid-mission with mines and sensors (unit tested).

## In-game test (2026-12-26, solo)

- Bathhouse mine, walking past at full speed: box off, it went off and took health from 450 to 5; on, health 450 and
  the mine stayed armed.
- Bank laser: box off, the beam was cut at the player, the branch that raises the alarm; on, never cut.
- ChemBunker motion sensor: box off, it recorded the player as detected; on, nothing.

## Co-op check (2026-12-26, two copies on one PC, Nuclear Plant): incomplete

- With the box ticked, both copies showed both players invisible and the sensor and mine settings changed, and the
  untouched mission stayed connected for five minutes.
- Whether devices ignore the players in co-op was not shown. The test moves a player by writing its position, which
  disconnects a co-op session, with the box off too. The "nothing detected" readings taken after a drop do not count.
- The co-op map has no placed wall mines, only the ones the players carry.
