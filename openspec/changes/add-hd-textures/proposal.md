# Proposal

## Why

The game's textures look blurry on current screens. Texture packs exist, but they are made for TexMod and uMod, which
start the game themselves, and at full size they run the 32-bit game out of memory.

## What Changes

- New mod HDTextures 1.0.0: replaces textures with the packs in `scripts\HDTextures\packs`, through gMod, for every
  map or for one.
- SplinterAPI 1.16.0 (interface 1.11) adds `on_device`.
- Tools shipped with the mod: shrink a pack and leave textures out, and let the game use up to 4 GB.
- Not included: texture packs, higher-resolution models, Versus.

## Capabilities

### New Capabilities
- `hd-textures`: replacing the game's textures with added packs.

## Impact

`splinter-api-sdk`, `splinter-api`, `hd-textures`, build and release scripts, READMEs. A new release tag,
`hdtextures-v*`.
