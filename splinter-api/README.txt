SplinterAPI for Splinter Cell Chaos Theory
==========================================
Does the hooking into the game for the other mods, which need it. This download
also has the ASI loader that loads the mods.

On its own it changes one thing: the game's long videos, such as the one that
starts a new solo game, stay visible. Without it Windows covers them with a still
"(Not Responding)" picture after a few seconds, which looks like a freeze. The
catch: if the game ever really hangs, close it from Task Manager.

For the Steam version of the game. Provides interface 1.2.

Install it first, then the mods you want:
  1. Close the game.
  2. Open the game folder: in Steam, right-click the game, then
     Manage > Browse local files.
  3. Extract everything in this zip into that folder. Choose to merge folders
     if Windows asks. You should end up with System\d3d9.dll next to the game's
     own files, and SplinterAPI.asi in System\scripts.
  4. Extract each mod's zip into the same folder, and start the game as usual.

d3d9.dll and d3d8.dll are Ultimate ASI Loader. If Windows asks to replace one,
you already have another mod that uses that file. Replacing it removes that mod,
so back it up first.

Updating: extract the newer zip over the old one. The mods are not touched.

When mods add more settings than fit under Settings > Controls, the rows between
the key list and the buttons get their own scrollbar. The mouse wheel and arrow
keys work too.

Mods can send keyboard and mouse input to the game through SplinterAPI, only
while its window has the focus and not in Versus. Install only mods you trust,
as with any mod. Turning the camera and aiming need the Widescreen Fix.

Remote control, off unless you turn it on: lets a program on this PC send
keyboard and mouse input to the game and take screenshots, for testing. Co-op
and single player only. Turning the camera needs the Widescreen Fix. To turn it on, create System\scripts\SplinterAPI.ini
with these two lines and restart the game:
  [remote]
  enabled=1
While it is on, any program running as you can control the game, so turn it off
again afterwards. Each running copy listens on \\.\pipe\SplinterAPI-<process id>.
The commands are listed in tools\remote.ps1 in the source.

Uninstall (only once no mod needs it) by deleting these from the game folder:
  System\d3d9.dll
  System\scripts\SplinterAPI.asi, SplinterAPI.log and SplinterAPI.ini
  Versus\System\d3d8.dll
  Versus\System\scripts\SplinterAPI.asi and SplinterAPI.log
  splinterapi-README.txt
  splinterapi-THIRD-PARTY.txt
  asiloader-LICENSE.txt

Troubleshooting: SplinterAPI.log next to SplinterAPI.asi records its version and
what it hooked. No log at all means the ASI loader did not load it.
Source and build instructions: the splinter-cell-mods project.
