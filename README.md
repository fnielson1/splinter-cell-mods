# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | What it does |
|---|---|
| [ip-overlay](ip-overlay/README.txt) | Shows your IP addresses and who the game is connected to while hosting or joining |

## Build

    .\build.ps1

Needs Visual Studio with the C++ tools. Output goes to `dist\` (not tracked):
one folder and one zip per mod, laid out like the game folder.

## Install

Close the game, then copy the contents of `dist\ip-overlay\` into the game
folder (`...\steamapps\common\Splintercell Chaos Theory`).
