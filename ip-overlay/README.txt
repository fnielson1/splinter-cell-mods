IP overlay for Splinter Cell Chaos Theory
=========================================
Shows your IP addresses (top-right) while you host or join a game, plus the
address you are connecting / connected to. F10 shows or hides it.

Needs SplinterAPI (interface 1.0 or newer, so any SplinterAPI download), which is
a separate download and also has the ASI loader. Install it first.

Install: close the game, then extract this zip into the game folder (in Steam,
right-click the game, then Manage > Browse local files). Updating is the same,
and puts this version's settings file in place of yours.

Joining by IP address (co-op):
  1. In a menu, press F10, type the host's address and press Enter.
     (Esc cancels. F10 again hides the box.)
  2. Choose Join Game. The host appears in the normal Games List.
  The address is remembered. To clear it, press F10, Backspace, then Enter.
  Only the person joining needs the mod for this. It does not work in Versus.
  If Windows Firewall asks about the game, allow it so others can reach you.

Uninstall by deleting these from the game folder:
  System\scripts\ipoverlay.asi, ipoverlay.ini and ipoverlay.log
  Versus\System\scripts\ipoverlay.asi, ipoverlay.ini and ipoverlay.log
  ipoverlay-README.txt

Which address to give a friend:
  Same home network ........ Ethernet / Wi-Fi
  Tailscale or ZeroTier .... that adapter's address
  Over the open internet ... set PublicIP=1 in ipoverlay.ini (port forwarding
                             is also needed; see section 6 of the game Readme)

Troubleshooting: ipoverlay.log next to ipoverlay.asi records what the
mod saw, and SplinterAPI.log what was hooked for it.
Source and build instructions: the splinter-cell-mods project.
