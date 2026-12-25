IP overlay for Splinter Cell Chaos Theory
=========================================
Shows your IP addresses (top-right) while you host or join a game, plus the
address you are connecting / connected to. F10 shows or hides it.

Joining by IP address (co-op):
  1. In a menu, press F10, type the host's address and press Enter.
     (Esc cancels. F10 again hides the box.)
  2. Choose Join Game. The host appears in the normal Games List.
  The address is remembered. To clear it, press F10, Backspace, then Enter.
  Only the person joining needs the mod for this.

Files added to the game (delete them to uninstall):
  System\scripts\ipoverlay.asi          and ipoverlay.ini   (co-op / single player)
  Versus\System\scripts\ipoverlay.asi   and ipoverlay.ini   (versus)
  They are loaded by the ASI loader, System\d3d9.dll and Versus\System\d3d8.dll.

It needs SplinterAPI.asi, from the same download, in the same scripts folders.
Delete that only when no other mod uses it.

Which address to give a friend:
  Same home network ........ Ethernet / Wi-Fi
  Tailscale or ZeroTier .... that adapter's address
  Over the open internet ... set PublicIP=1 in ipoverlay.ini (port forwarding
                             is also needed; see section 6 of the game Readme)

Troubleshooting: ipoverlay.log next to ipoverlay.asi records what the
mod saw, and SplinterAPI.log what was hooked for it.
Source and build instructions: the splinter-cell-mods project.
