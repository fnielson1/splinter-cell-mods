## 1. Area

- [x] 1.1 Sample the area in `world/actors.rs` with unit tests
- [x] 1.2 Add interface 1.9, the SDK wrapper, `area` in remote control and the example mod
- [x] 1.3 Check the object is an actor before reading its level

## 2. Try it

- [x] 2.1 Bank: camera and guard areas, and the example mod
- [x] 2.2 Battery: a smoke grenade shortens the player's area, which returns when the smoke has gone
- [x] 2.5 Bank: light on guards against the game's own lists, areas with and without light, a guard who no longer sees
  in the dark
- [ ] 2.3 Smoke in front of a camera and a turret, glass, and co-op
- [x] 2.4 Document it, version 1.14.0

## 3. Tell smoke apart

- [x] 3.1 `SIGHT_SMOKE`, interface 1.10, SplinterAPI 1.15.0, with unit tests
- [x] 3.2 Battery: nothing is hidden by smoke alone before a grenade or after its cloud has gone, and the player's view
  has hidden ground while it is there
