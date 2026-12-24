IP overlay for Splinter Cell Chaos Theory
=========================================
Shows your IP addresses (top-right) while you host or join a game, plus the
address you are connecting / connected to. F10 shows or hides it.

Joining by IP address (co-op):
  1. In a menu, press F9, type the host's address and press Enter.
  2. Choose Join Game. The host appears in the normal Games List.
  The address is remembered. To clear it, press F9 and then Enter.
  Only the person joining needs the mod for this.

Files added to the game (delete them to uninstall):
  System\d3d9.dll          System\ipoverlay.ini          (co-op / single player)
  Versus\System\d3d8.dll   Versus\System\ipoverlay.ini   (versus)

Which address to give a friend:
  Same home network ........ Ethernet / Wi-Fi
  Tailscale or ZeroTier .... that adapter's address
  Over the open internet ... set PublicIP=1 in ipoverlay.ini (port forwarding
                             is also needed; see section 6 of the game Readme)

Troubleshooting: ipoverlay.log next to the DLL records what the mod saw.
Source and build instructions: the splinter-cell-mods project.
