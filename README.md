# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | What it does |
|---|---|
| [ip-overlay](ip-overlay/README.txt) | Shows your IP addresses and who the game is connected to while hosting or joining; joins a host by a typed IP |

## Build

    .\build.ps1

Needs Rust (`rustup target add i686-pc-windows-msvc`) and Visual Studio with the
C++ tools, for the linker. Output goes to `dist\` (not tracked): one folder per
mod, `INSTALL.txt`, and `splinter-cell-mods.zip`, which is the download.

## Install

Close the game, then extract `splinter-cell-mods.zip` into the game folder
(`...\steamapps\common\Splintercell Chaos Theory`). See [INSTALL.txt](INSTALL.txt).

## Release

    git tag v1.0.0
    git push origin v1.0.0

The [release workflow](.github/workflows/release.yml) builds the zip and attaches
it to a GitHub release for that tag.

## Layout

    ip-overlay\core    the mod itself
    ip-overlay\d3d9    co-op DLL (entry point only)
    ip-overlay\d3d8    Versus DLL (entry point only)
