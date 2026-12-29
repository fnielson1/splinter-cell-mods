Audio follow for Splinter Cell Chaos Theory
===========================================
Moves the game's sound to Windows' default output when you change it, such as
from speakers to headphones, without restarting the game.

Needs DSOAL (https://github.com/kcat/dsoal) already working in the game, with
OpenAL Soft 1.22 or later as its dsoal-aldrv.dll; tried with 1.25.2. Without
DSOAL the mod does nothing. Also needs an ASI loader, which the SplinterAPI
download has; SplinterAPI itself is not needed.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). It has no settings.

Change the output in Windows while the game runs; the sound follows within
about a second. An output picked for the game alone in Windows' Volume mixer is
not watched: it is the default output that the mod follows.

Co-op and single player only; it does not work in Versus. It changes nothing
but your own sound, so your co-op partner does not need it.

Uninstall by deleting these from the game folder:
  System\scripts\AudioFollow.asi and AudioFollow.log
  audiofollow-README.txt

Troubleshooting: AudioFollow.log records whether the mod loaded, the sound
device the game opened and each move. No log at all means the ASI loader did
not load it.
Source and build instructions: the splinter-cell-mods project.
