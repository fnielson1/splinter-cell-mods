# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | What it does |
|---|---|
| [ip-overlay](ip-overlay/README.txt) | Shows your IP addresses and who the game is connected to while hosting or joining; joins a host by a typed IP |
| [menu-mouse](menu-mouse/README.txt) | Adds a setting for the mouse sensitivity of the menus and the quick inventory (co-op and single player) |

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

    ip-overlay    the IP overlay (an .asi plugin)
    menu-mouse    the menu mouse mod (an .asi plugin)
    asi-loader    packages Ultimate ASI Loader, which loads the mods

Every mod is an `.asi` plugin in the game's `scripts` folder. A new mod needs its
own folder with a `build.ps1`, which `.\build.ps1` picks up.
