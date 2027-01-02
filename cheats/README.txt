Cheats for Splinter Cell Chaos Theory
=====================================
Cheats you can switch on and off in the game:

  INVISIBILITY      guards, security cameras, turrets, laser beams, motion
                    sensors and wall mines do not notice you
  INVULNERABILITY   nothing takes your health

Both start off.

Needs SplinterAPI (interface 1.1 or newer), which is a separate download and also
has the ASI loader. Install it first. Use SplinterAPI 1.6.0 or newer: with 1.5.0
laser beams still see you, and with an older one cameras and turrets do too.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). Updating is the same,
and puts this version's settings file in place of yours.

Switch them with the boxes the mod adds to the game under Settings > Controls.
They take effect at once, also from the pause menu, and stay as you left them
when you restart the game. The values are kept in System\scripts\Cheats.ini.

INVISIBILITY is the game's own invisibility flag, which the AI checks before it
looks for you. Security cameras, turrets and laser beams do not check it, so
SplinterAPI also hides you from them. A camera or turret that already has you
lets go when you tick the box. A laser beam may switch off while you stand in it,
as it does for a guard.

Wall mines and motion sensors do not check it either. While the box is ticked
the mod changes their settings so that you cannot set them off and guards still
can, and unticking puts the settings back.

It is not silence: guards still hear you and come to look, though they cannot see
you when they get there. A mine still goes off if it is shot. You still see
yourself as usual.

INVULNERABILITY is the game's own invincibility flag. Bullets, explosions,
electricity, long falls and drops out of the level leave your health as it is.
It does not bring back health you have lost or get a fallen player up, and a
mission can still fail for other reasons, such as alarms or a death you were to
prevent. From 1.5.0, F11 ticks and unticks the box without opening the settings. In co-op both players need Cheats 1.4.0 and SplinterAPI 1.21.0 or
newer. With them on one PC only, both cheats stay off in co-op.

In co-op the host's box counts and covers both players. The box of the player
who joined does nothing. It can be ticked during a mission, and it takes hold a
moment after. Both players need Cheats 1.3.0 and SplinterAPI 1.8.0 or newer:
with them on one PC only, invisibility stays off in co-op. An older Cheats on
either PC can still end the session, so update both together.

Does not work in Versus.

A game saved while invisible may stay so when loaded with the box off: tick the
box and untick it again. A motion sensor saved that way may go on ignoring you.

Uninstall by deleting these from the game folder:
  System\scripts\Cheats.asi, Cheats.ini and Cheats.log
  cheats-README.txt

Troubleshooting: Cheats.log records whether the mod loaded and when it made a
player invisible and changed mines or sensors; SplinterAPI.log records whether the
box was added and whether cameras, turrets and lasers could be covered ("sight
hook"). No log at all means the ASI loader did not load it.
Source and build instructions: the splinter-cell-mods project.
