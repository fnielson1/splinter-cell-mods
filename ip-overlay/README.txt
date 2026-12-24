IP overlay for Splinter Cell Chaos Theory
=========================================
Shows your IP addresses (top-right) while you host or join a game, plus the
address you are connecting / connected to. F10 shows or hides it.

Files added to the game (delete them to uninstall):
  System\d3d9.dll          System\ipoverlay.ini          (co-op / single player)
  Versus\System\d3d8.dll   Versus\System\ipoverlay.ini   (versus)

Which address to give a friend:
  Same home network ........ Ethernet / Wi-Fi
  Tailscale or ZeroTier .... that adapter's address
  Over the open internet ... set PublicIP=1 in ipoverlay.ini (port forwarding
                             is also needed; see section 6 of the game Readme)

Troubleshooting: ipoverlay.log next to the DLL records what the mod saw.
Rebuild after changing ipoverlay.cpp: run build.bat (needs Visual Studio C++).
