Level editor for Splinter Cell Chaos Theory
===========================================
Move guards, delete guards and objects, and save it. From then on that map starts
with your changes, in single player and in co-op.

Needs SplinterAPI 1.19.0 or newer (interface 1.13), which is a separate download
and also has the ASI loader. Install it first. Looking around with the mouse uses
the Widescreen Fix's raw mouse input.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). Updating is the same,
and puts this version's settings file in place of yours. Your level files stay.

Editing
-------
Start a mission in single player and press Tab. The mission pauses and the camera
comes loose from your character.

  Mouse              look
  W A S D            fly
  Space, Ctrl        up, down
  Shift              faster
  E or left click    select what the crosshair is on
  Arrows             move the selected guard
  Page Up, Page Down raise and lower them
  X or Delete        delete what is selected
  Enter              save
  Tab                close, and carry on playing

While the editor is open the game gets no keys, so close it to use the pause
menu. Changes you have not saved are gone when the mission starts again.

The editor works in single player only.

The level file
--------------
System\scripts\LevelEditor\<map>.txt, such as 01_panama.txt, one change a line:

  move <name> <x> <y> <z>
  delete <name>

A mission of that map starts with these, also after a restart or loading a saved
game. To have the map as it was again, delete the file.

Co-op
-----
Edit alone, then give the other player the file. Both need this mod, SplinterAPI
and the same file in System\scripts\LevelEditor. When the files differ, or one
player has none, nothing is changed and the mission plays as usual. While only
one player has a level file for the map, Cheats' invisibility also stays off.

Good to know
------------
- Guards and static objects can be deleted; only guards can be moved. A static
  object stays drawn where it was, so the editor does not try.
- A guard who patrols walks back to their route after being moved.
- Loading a saved game makes the changes again, which puts a moved guard back
  where the file says.
- A lamp's light is not part of the lamp: deleting the post leaves the light.
- Maps may keep something invisible around an object, which stays when the object
  goes.
- Deleting something a mission needs can leave the mission impossible to finish.
  Delete the level file and start again.
- Tried on Panama, on one PC with two copies of the game; not yet between two PCs.

Credit
------
Modelled on the level editor in Nik0OneShot's Splinter Cell Chaos Theory
Unofficial Remaster (MIT license, see leveleditor-THIRD-PARTY.txt), which does
far more, for single player.
