# Design

- **gMod does the replacing.** It reads the TexMod and uMod packs that exist. It is GPL 3.0 and downloaded unchanged at
  build time.
- **Handed the device, not injected.** gMod 1.10.4.0 exports no `Direct3DCreate9`, so it cannot stand in as
  `d3d9.dll`, and loading it early loops with the ASI loader. Its `SetDevice` export is called from `on_device`.
- **`on_device` in SplinterAPI**, which already hooks `CreateDevice`. A second hook on the same vtable slot looped with
  SplinterAPI's.
- **Packs are prepared beforehand** by a script, not by the mod.
- **The box takes effect on the next start**, so that switching off also gets the memory back.
