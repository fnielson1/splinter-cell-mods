Menu mouse sensitivity for Splinter Cell Chaos Theory
======================================================
Sets how fast the mouse cursor moves in the menus and in the quick inventory
(Ctrl). The game's own mouse sensitivity only changes aiming.

Change it with the MOUSE MENU SENSITIVITY slider, which the mod adds to the game under
Settings > Controls, below MOUSE SENSITIVITY. 100 is the game's own speed; 50 is
half. It takes effect and is saved as soon as you move it (the screen's SAVE
and DEFAULT buttons do not change it). The list of key bindings above shows
fewer rows to make room.

The value is kept in System\scripts\MenuMouse.ini (1.0 is the game's own speed).
An edit to the file takes effect while the game is running, but the slider shows
it only after a restart. The file also takes values above the slider's 2.0.

It is loaded by the ASI loader in the download, System\d3d9.dll, and needs
SplinterAPI.asi from the same download in System\scripts.

Co-op and single player only; it does not work in Versus.

Files added to the game (delete them to uninstall):
  System\scripts\MenuMouse.asi    System\scripts\MenuMouse.ini
  System\scripts\MenuMouse.log (written by the mod)

Troubleshooting: MenuMouse.log records whether the mod loaded and whether
it saw the cursor move; SplinterAPI.log records whether the slider was added.
No log at all means the ASI loader did not load it.
Source and build instructions: the splinter-cell-mods project.
