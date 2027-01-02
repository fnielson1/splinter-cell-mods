SplinterAPI for Splinter Cell Chaos Theory
==========================================
Does the hooking into the game for the other mods, which need it. This download
also has the ASI loader that loads the mods.

On its own it changes two things. First, the game's long videos, such as the one that
starts a new solo game, stay visible. Without it Windows covers them with a still
"(Not Responding)" picture after a few seconds, which looks like a freeze. The
catch: if the game ever really hangs, close it from Task Manager.

Second, it fixes a co-op disconnect. The game stops updating some guards that
are not on your screen, so the two players' games drift apart and the session
ends, on Panama as soon as the mission starts. In co-op those guards are now
updated too. Both players need SplinterAPI 1.7.0 or newer: with it on one PC
only, expect the same disconnect. To turn the fix off, add these two lines to
System\scripts\SplinterAPI.ini on both PCs:
  [coop]
  sync_fix=0

Third, from 1.8.0 a mod can have both co-op players follow the host's setting,
which Cheats uses for invisibility. From 1.21.0 there can
be several such settings, which Cheats 1.4.0 needs for invulnerability in co-op.
1.21.1 gives the scripts of a swapped co-op map its own name, without which
Lighthouse cannot be finished.
1.23.0 lets mods add missions to the co-op MISSION list, gives a menu's pop-up
list a scrollbar when it is too long, and starts the second player where Sam
fits on Hokkaido and Battery.
1.24.0 lets mods choose where the game's UDP sockets are bound, which IP overlay
1.2.0 uses for its port and adapter.
1.24.1 numbers the two Seoul missions in the co-op list: SEOUL 1 and SEOUL 2.

Fourth, while both players have 1.9.0 or newer, both copies restart their random
numbers at every check, so that things such as blinking no longer count as a
difference. To turn it off, from 1.24.8, add to System\scripts\SplinterAPI.ini on
both PCs (an older version on the other PC then does not do it either):
  [coop]
  reseed=0

From 1.24.10 how actors turn is no longer part of the check, while both players
have it. One PC could turn a player a whole circle more or less than the other,
which looks the same and ended the session. The game then no longer notices if
players or guards face differently on the two PCs. To have it checked again, add
to SplinterAPI.ini on both PCs:
  [coop]
  check_turns=1

From 1.24.11, while both players have it, players and guards are kept facing the
way they do on the host's PC: each frame carries two of them, so each is looked
at about twice a second. Only their facing is kept, not where they are. To turn
it off, add to SplinterAPI.ini on both PCs:
  [coop]
  rotation_sync=0

From 1.25.0, while both players have it and rotation_sync (so not with
check_turns=1), the host's PC also sends where every guard is, about ten times
a second, and the other PC moves its guards there, a little in each frame so
that it does not show, and at once only when they are far off. Their health
follows too while they are alive on both. Knocked out, held and carried guards
are left alone. From 1.26.0 a guard also raises or lowers their gun as on the
host. It does not copy what else a guard is doing, such as shooting;
SplinterAPI.log says when that differs. About once a minute SplinterAPI.log
says how long this takes and how often guards were moved. It uses UDP ports
10500 above the game's (below, for a game port from 32768 up). This is new: if
guards jump or slide about, turn it off in System\scripts\SplinterAPI.ini on both
PCs:
  [coop]
  guard_sync=0

From 1.24.9, when the check fails, each PC writes what went into it in the last
15 seconds or so to System\scripts\SplinterAPI-desync.log. The two players' files
together show what differed. To turn it off, add to SplinterAPI.ini:
  [coop]
  trace=0

In co-op each PC also writes where every character is, about once a second, to
System\scripts\SplinterAPI-state.log. If the players see different things
without the session ending, keep both files from that session. To turn it off,
add to SplinterAPI.ini:
  [coop]
  snapshot=0

In co-op the game keeps notes on its last 20 packets, to send again what the
other player has not received. A player further behind than that, in bad lag,
used before 1.24.12 to freeze a PC for ever, and the other was told it was disconnected.
SplinterAPI stops the game from looking past those notes, and logs it. To turn
this off, add to SplinterAPI.ini:
  [coop]
  history_fix=0

Resyncing, from 1.9.0, is off from 1.24.8 because it often failed. It tried to
keep the session going after the copies stopped agreeing, by having both take the
host's characters. To try it anyway, add to System\scripts\SplinterAPI.ini on
both PCs:
  [coop]
  resync=1

From 1.24.2 it also keeps the game from closing on a grab of a character that has no model
yet, which teleporting next to one can lead to. That grab is not offered.

From 1.24.7 a character within about 2 m of a player has its model, also one the game had
unloaded, so it can be seen and grabbed. Farther off, the game loads and unloads
characters as it did before.

From 1.18.0 co-op players can whistle (V by default). The game binds the key in
co-op but ignores it on multiplayer maps. Guards hear a whistle, so both players
need SplinterAPI 1.18.0 or newer: with it on one PC only, a whistle there can end
the session. To turn it off, add to System\scripts\SplinterAPI.ini on both PCs:
  [coop]
  whistle=0

From 1.19.0 a mod can change a level: move guards, remove guards and static
objects, pause a mission and move the camera. SplinterAPI does none of it by
itself.

From 1.20.0 a mod can have co-op load another map than the one chosen in the
menu, when both players have the same choice. SplinterAPI does none of it by
itself. Until a mod asks, nothing is sent or changed. When one does, the two
copies agree over UDP ports 10000 above the game's (below, for a game port from
32768 up): a VPN needs nothing, straight over the internet let them through too.
Also from 1.20.0 the random number in the co-op check is restarted before it is
drawn, when both players have this version, so that sparks and flickering lights
count for less.
On such a map both players also have the same list of objectives and notes.
Also from 1.20.0 a mod, or remote control, can move players and guards in co-op.
Both copies move them at the same moment, so both players need this version.
To turn it off, from 1.24.8, add to System\scripts\SplinterAPI.ini on either PC:
  [coop]
  moves=0
Moves also need both PCs to have the same reseed setting.

For the Steam version of the game. Provides interface 1.15.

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

From 1.10.0 mods can also read what is on the menu screens, wait for it, click
it and take screenshots, also while the game is behind other windows if the mod
asks for that. None of this needs remote control.

From 1.13.0 mods can also read where the players, guards, cameras and turrets
are, which way they look and what they can see, in single player and co-op.

From 1.14.0 mods can ask for the area one of them sees, with walls and smoke in
the way, and smoke also blocks the answer to whether one sees another. Darkness
counts too, as the game's guards have it, and mods can ask how lit a place is. 1.14.0
also fixes a crash in some missions when a mod or remote control read the level.

From 1.15.0 mods can tell whether it is smoke, and nothing else, that keeps one
from seeing another.

From 1.16.0 mods can be told of the graphics devices the game creates.

From 1.17.0 mods can be given the textures the game loads: each still texture's
first level, a few seconds after the game has stopped creating them. Nothing is
hooked unless a mod asks. SplinterAPI.log counts what was given. From 1.22.0 a
mod is also told how many sizes the game has each texture in.

From 1.17.0 mods can also move a player or guard to another place. Nothing
checks that there is room or a floor there. In co-op both copies must make the
same move at the same moment.

Remote control, on unless you turn it off: lets a program on this PC send
keyboard and mouse input to the game and take screenshots. Co-op and single
player only. Turning the camera needs the Widescreen Fix. Any program running as
you can control the game while it is on. To turn it off, create
System\scripts\SplinterAPI.ini with these two lines and restart the game:
  [remote]
  enabled=0
From 1.24.3 a copy behind other windows no longer takes the mouse pointer while a
program is connected. A copy started with the environment variable
SPLINTERAPI_BACKGROUND=1 also leaves the focus where it is, and is kept in a window
when the game asks for the full screen. From 1.24.4 a copy
behind other windows also ignores the real mouse and keyboard.

From 1.24.5 solo missions in co-op stay in step while a script waits for a voice
line, which lost the session at the elevator in the first Seoul mission, and a
failed solo mission shows Mission Failed to both players, not only the host. Both
players need this version.

From 1.24.6 a finished solo mission in co-op shows Mission Complete to the host
too where the mission has an ending video (the second Seoul mission, Bathhouse
and Kokubo). The video is left out of co-op to do it; single player keeps it.
Each running copy listens on \\.\pipe\SplinterAPI-<process id>.
The commands are listed in tools\remote.ps1 in the source.

As an extra, a program outside the game can drive the menus the way mods can,
from PowerShell with tools\GameDriver.psm1 in the source. A step waits for its control, and says
what was on screen when it does not appear:
  Import-Module .\tools\GameDriver.psm1
  $game = Connect-Game -Id (Get-Process splintercell3)[0].Id
  $game | Invoke-GameClick -Text COOP
  $game | Invoke-GameClick -Text LAN
  Get-GameTree $game | Select-Object -ExpandProperty controls
tools\start-coop.ps1 takes two copies on one PC into a co-op mission.
A control scrolled out of sight is still listed, so scroll to it with the
arrow keys before clicking it.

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
