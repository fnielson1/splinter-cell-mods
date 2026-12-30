HD textures for Splinter Cell Chaos Theory
==========================================
Replaces the game's textures with texture packs made for TexMod or uMod, single
player and co-op, without those programs: start the game as usual. The packs are
other people's work and are not included.

Needs SplinterAPI 1.16.0 or newer (interface 1.11), which is a separate download
and also has the ASI loader. Install it first. The replacing is done by gMod
(https://github.com/gwdevhub/gMod), which is included.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files).

Adding a pack
-------------
The game is a 32-bit program, so large packs run it out of memory. Do both:

1. In PowerShell, in the game folder:
       powershell -ExecutionPolicy Bypass -File .\hdtextures-large-address.ps1
   It lets splintercell3.exe use up to 4 GB, keeping the old file as
   splintercell3.exe.before-laa. Undo it with -Undo. Verifying the game's files
   in Steam also undoes it.
2. Shrink the pack with Python (python.org), in the game folder:
       python hdtextures-prepare-pack.py -o System\scripts\HDTextures\packs\<map> <the .tpf or .zip files>
   Textures end up 2048 pixels on a side at most. --skip takes a file of textures
   to leave as the game has them.

The mod loads .zip and .tpf files in name order, from two places:

  packs\          in every map
  packs\<map>\    only in that map: the file name of the map without .scl, as in
                  Data\Maps in the game folder. Menus unload them.

The first missions are 01_lighthouse, 02_cargoship, 03_bank and 04_penthouse.
Keep a mission's pack in its own folder: packs loaded together take memory
together.

For the "Gigachad HD Textures" pack on ModDB, put each mission's files in that
mission's folder and add
       --skip hdtextures-gigachad-skip.txt
which leaves out mission 1's sky, which is far darker than the game's, and the
poster, magazines and newspapers it swaps for modern photos. At full size mission
1's pack crashes the game on the Lighthouse mission.

Saving the game's textures
--------------------------
To make a pack of your own, set Enabled=1 under [capture] in
System\scripts\HDTextures.ini and start the game on a mission:
    splintercell3.exe 05_Displace01
A few seconds after the level has loaded, its textures are in
System\scripts\HDTextures\captured\<map>, named by the IDs texture packs use.
HDTextures.log says how many. No pack is loaded while capture is on; set it back
to 0 afterwards. Needs SplinterAPI 1.17.0. With SplinterAPI 1.22.0 each file
also records how many sizes the game has that texture in, which the pack builder
goes by. Capturing a map again adds this to the files of an earlier capture.

Making a pack from them
-----------------------
With Python (python.org) and Pillow (pip install pillow), in the game folder:
    python hdtextures-upscale-pack.py System\scripts\HDTextures\captured\05_displace01
        -o System\scripts\HDTextures\packs\05_displace01\upscaled.zip
        --skip hdtextures-displace-skip.txt
        --sheet before-after.png
(on one line). It enlarges the textures 4 times, up to 2048, with Real-ESRGAN
(https://github.com/xinntao/Real-ESRGAN, BSD 3-Clause), which needs a graphics
card with Vulkan. The first run downloads it, 43 MB, into a realesrgan folder
next to the script. It takes several minutes.

Only the game's artwork (its DXT1 and DXT3 textures) is enlarged: the rest
holds lighting tables, fonts, effects and the interface. Maps of surface shape,
plain colours and tiny images are left out too. Look through the before-after pictures and put the names of any that look
wrong in a file, one a line, then run again with --skip <that file>. --limit
sets the most memory the pack's textures may take, 400 MB by default.

A texture gets smaller copies for distance down to the smallest the game has of
it, and no further: the game would draw a tiny copy where it has none that small
itself, and signs turn to mush. From a capture without that record the copies go
down to one pixel.

A pack made this way is made of the game's art: keep it to yourself.

Switching
---------
HD TEXTURES under Settings > Controls switches the packs on and off from the next
start of the game. It is kept in System\scripts\HDTextures.ini.

If the game crashes, switch the packs off first. Only the starts of single player
missions have been tried, not co-op. In co-op each player's textures are their own; the other
player does not need this mod. Does not work in Versus.

Uninstall by deleting these from the game folder:
  System\scripts\HDTextures.asi, HDTextures.ini, HDTextures.log and the
  HDTextures folder
  hdtextures-*.* and the realesrgan folder

Troubleshooting: HDTextures.log records the packs found and loaded, and warns
when the game is still limited to 2 GB. SplinterAPI.log records the game creating
its graphics devices. No log at all means the ASI loader did not load the mod.
Source and build instructions: the splinter-cell-mods project.
