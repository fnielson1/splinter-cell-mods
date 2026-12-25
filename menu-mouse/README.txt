Menu mouse sensitivity for Splinter Cell Chaos Theory
======================================================
Sets how fast the mouse cursor moves in the menus and in the quick inventory
(Ctrl). The game's own mouse sensitivity only changes aiming. It starts at half
the game's speed.

Needs SplinterAPI (interface 1.0 or newer, so any SplinterAPI download), which is
a separate download and also has the ASI loader. Install it first.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). Updating is the same,
and puts this version's settings file in place of yours.

Change it with the MOUSE MENU SENSITIVITY slider, which the mod adds to the game under
Settings > Controls, below MOUSE SENSITIVITY. 100 is the game's own speed; 50 is
half. It takes effect and is saved as soon as you move it (the screen's SAVE
and DEFAULT buttons do not change it). The list of key bindings above shows
fewer rows to make room.

The value is kept in System\scripts\MenuMouse.ini (1.0 is the game's own speed).
An edit to the file takes effect while the game is running, but the slider shows
it only after a restart. The file also takes values above the slider's 2.0.

Co-op and single player only; it does not work in Versus.

Uninstall by deleting these from the game folder:
  System\scripts\MenuMouse.asi, MenuMouse.ini and MenuMouse.log
  menumouse-README.txt

Troubleshooting: MenuMouse.log records whether the mod loaded and whether
it saw the cursor move; SplinterAPI.log records whether the slider was added.
No log at all means the ASI loader did not load it.
Source and build instructions: the splinter-cell-mods project.
