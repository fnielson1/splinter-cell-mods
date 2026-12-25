# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | What it does |
|---|---|
| SplinterAPI | Does the hooking into the game for the other mods, which need it |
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

    splinter-api      SplinterAPI (an .asi plugin)
    splinter-api-sdk  what mods share with it: the interface, ini and log files
    ip-overlay        the IP overlay (an .asi plugin)
    menu-mouse        the menu mouse mod (an .asi plugin)
    asi-loader        packages Ultimate ASI Loader, which loads the mods

Every mod is an `.asi` plugin in the game's `scripts` folder. A new mod needs its
own folder with a `build.ps1`, which `.\build.ps1` picks up.

## Writing a mod

A mod does not hook the game itself. It depends on `splinter-api-sdk`, calls
`load` in `InitializeASI` and registers what it wants: text panels, frames,
keyboard capture, network traffic, map changes, menu mouse movement, or settings.
See `menu-mouse/src/lib.rs` for a small example. The interface may still change.

Settings appear under Settings > Controls in the order they are added:

| Call | Control | The mod gives |
|---|---|---|
| `add_slider` | a slider from 0 to 200 | the value, and takes a new one |
| `add_checkbox` | an ON/OFF box | the state, and takes a new one |
| `add_button` | a button | what to do on each press |

Add them in `InitializeASI`: the game builds the page once, early on, and a
setting added later is refused.
