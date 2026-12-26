Cheats for Splinter Cell Chaos Theory
=====================================
Cheats you can switch on and off in the game. So far there is one:

  INVISIBILITY   guards cannot see you

It starts off.

Needs SplinterAPI (interface 1.1 or newer), which is a separate download and also
has the ASI loader. Install it first.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). Updating is the same,
and puts this version's settings file in place of yours.

Switch it with the INVISIBILITY box, which the mod adds to the game under
Settings > Controls. It takes effect at once, also from the pause menu, and stays
as you left it when you restart the game. The value is kept in
System\scripts\Cheats.ini.

INVISIBILITY is the game's own invisibility flag, which the AI checks before it
looks for you. It is not silence: guards still hear you and come to look, though
they cannot see you when they get there. You still see yourself as usual. 

Security cameras still see you: they do not check the flag. Turrets have not
been tried.

In co-op the host's box counts, and it covers both players, because the host's
game runs the guards. A box ticked by the player who joined does nothing.

Does not work in Versus.

A game saved while invisible may stay so when loaded with the box off: tick the
box and untick it again.

Uninstall by deleting these from the game folder:
  System\scripts\Cheats.asi, Cheats.ini and Cheats.log
  cheats-README.txt

Troubleshooting: Cheats.log records whether the mod loaded and when it made a
player invisible; SplinterAPI.log records whether the box was added. No log at
all means the ASI loader did not load it.
Source and build instructions: the splinter-cell-mods project.
