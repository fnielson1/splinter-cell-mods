# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | What it does |
|---|---|
| [ip-overlay](ip-overlay/README.txt) | Shows your IP addresses and who the game is connected to while hosting or joining; joins a host by a typed IP |

## Build

    .\build.ps1

Needs Rust (`rustup target add i686-pc-windows-msvc`) and Visual Studio with the
C++ tools, for the linker. Output goes to `dist\` (not tracked):
one folder and one zip per mod, laid out like the game folder.

## Install

Close the game, then copy the contents of `dist\ip-overlay\` into the game
folder (`...\steamapps\common\Splintercell Chaos Theory`).

## Layout

    ip-overlay\core    the mod itself
    ip-overlay\d3d9    co-op DLL (entry point only)
    ip-overlay\d3d8    Versus DLL (entry point only)
