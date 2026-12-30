# Design

## Context

- HDTextures loads packs per map through gMod. Displace is `05_displace01` and has no pack.
- gMod 1.10.4.0 offers no way to save textures: its exports only add and remove packs.
- A pack's texture ID is gMod's CRC32 (polynomial 0xEDB88320, initial 0xFFFFFFFF, no final inversion) over
  `bits per pixel * width * height / 8` bytes of the first mip level.
- The game is 32-bit. Full-size packs have crashed it; mission packs capped at 2048 use up to about 1.5 GB at a
  level's start.
- The game creates its textures as a level loads and leaves them readable. Measured on Displace: 2910 managed
  textures existed at the start, 551 had been drawn, at least 2265 of the others already held data, and looking around
  and walking created none.

## Goals / Non-Goals

**Goals:** a repeatable path from a map to a pack; IDs proven against a known pack.

**Non-Goals:** reading textures out of the game's archive files; hand-painted or newly generated art; training a model;
upscaling normal maps.

## Decisions

- **Capture what the game loads.** SplinterAPI hooks `CreateTexture`, only if a mod asks, and once a map is running
  gives the mod each texture not given before, with its size, format and first-level bytes. HDTextures computes the ID
  and writes the `.dds`, so the logic stays in the mod and the capability in the API. Saving at first draw
  (`SetTexture`) would need the whole map played through. Reading `dynamic-pc.umd` is not needed, and its format is
  undocumented.
- **Capture switched on in `HDTextures.ini`** (`[capture] Enabled`), not in the game's menu: it is a tool for making
  packs.
- **Real-ESRGAN, the `ncnn-vulkan` program**, run by a Python script, `upscale-pack.py`. It needs no Python AI
  libraries. The version is pinned by SHA-256; it is not shipped with the mod. 4x, then reduced to at most 2048.
- **Only DXT1 and DXT3 are enlarged.** Enlarging everything turned lit surfaces black on Lighthouse: the uncompressed
  textures are mostly lookup tables, light patterns, fonts and icons, and DXT5 mostly effects and interface. The
  downloaded mission 1 pack replaces DXT1, DXT3 and one other. Some DXT5 artwork is given up for this.
- **Colour corrected back to the original.** The upscaler smooths grain away and darkens grainy textures (151 of 495
  on Lighthouse, by up to 29 levels of 255). The difference between the original and the enlarged image shrunk to its
  size is added back.
- **A skip list for each mission**, made by looking through the before-and-after sheets. DXT1 also holds room
  reflections, smoke, glows, fire, noise and fonts, and the upscaler draws a dotted weave on brushed surfaces;
  Displace's 151 are in `hd-textures/displace-skip.txt` (IDs only). One Lighthouse cloud that lights the scene is
  built into the script.
- **Alpha enlarged separately** with a plain resize, then recombined.
- **Normal maps detected** by their colour (mean near 127, 127, 255) and left out, with an override list.
- **Mip chain built by the script**, since shimmering at distance is the risk without one. DXT1 without alpha, DXT5
  with, to hold memory down.
- **Memory limit** defaults to 400 MB, about what mission 1's prepared pack takes (383 MB), a size known to run.

## Risks / Trade-offs

- [The load includes textures of the menu and HUD, and possibly baked lighting] -> save them all, and have the pack
  builder leave out what should not be enlarged.
- [Textures streamed in later in a mission are missed] -> none appeared in the measurement; capture appends.
- [Capture pauses the game] -> only while capturing, once per texture.
- [AI enlargement smears text or faces] -> review a before-and-after sheet; list the bad ones to be left out.
- [A sky or poster looks wrong] -> the same list.
- [More memory than the game has] -> the limit, then a run through the level.

## Where the smaller copies stop (2026-12-29)

A chain down to 1x1 garbled a Seoul 3 sign: the game has its texture in one size and always draws from it, while with
the pack it drew a tiny copy. Capture now records how many sizes the game has (in the first word the `.dds` header sets
aside; interface 1.15), and the builder makes no copy smaller than the game's smallest. Most of the game's chains stop
at 4 pixels; a few dozen textures a map have one size only.
