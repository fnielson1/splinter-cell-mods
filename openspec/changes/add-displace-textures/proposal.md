# Proposal

## Why

The texture packs found for the game cover missions 1 to 4 only. Mission 5 (Displace) still has the game's own
textures, so we make our own pack for it.

## What Changes

- HDTextures can save the textures the game loads for a map, under the IDs packs use.
- A mod can be given each texture the game loads (SplinterAPI interface 1.12).
- A tool that ships with HDTextures enlarges saved textures with an AI upscaler and writes a pack for the map's folder.
- A pack for Displace is made with them and installed on this PC.

Assumptions, to correct before implementing:

- The pack is made from the game's own art, so it stays on this PC: not committed, not released, not shared.
- Only single player Displace. The tools work for any map, but other missions are not part of this change.
- Faithful enlargement only: no new art swapped in.
- Higher-resolution models are not included.

## Capabilities

### New Capabilities
- `texture-capture`: saving the textures the game loads, identified as texture packs identify them.
- `texture-upscaling`: turning saved textures into a pack the mod loads.

### Modified Capabilities

None. The packs are loaded as `add-hd-textures` already specifies.

## Impact

`splinter-api-sdk`, `splinter-api` (1.17.0), `hd-textures` (1.1.0), the READMEs. New download for whoever builds a
pack: Real-ESRGAN (`realesrgan-ncnn-vulkan`), and a graphics card that runs it (this PC has an RTX 4070 SUPER).
