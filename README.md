# splinter-cell-mods

Mods for Tom Clancy's Splinter Cell Chaos Theory (Steam).

| Mod | Releases | What it does |
|---|---|---|
| SplinterAPI | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modsplinterapi) | Does the hooking into the game for the other mods, which need it |
| [ip-overlay](ip-overlay/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modipoverlay) | Shows your IP addresses and who the game is connected to while hosting or joining; joins a host by a typed IP |
| [menu-mouse](menu-mouse/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modmenumouse) | Adds a setting for the mouse sensitivity of the menus and the quick inventory (co-op and single player) |
| [cheats](cheats/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modcheats) | Cheats switched in the settings; invisibility to the guards and invulnerability (co-op and single player) |
| [hd-textures](hd-textures/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modhdtextures) | Replaces the game's textures with texture packs you add or make from its own (co-op and single player) |
| [audio-follow](audio-follow/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modaudiofollow) | Moves the sound to the new output when you change it in Windows while playing; needs DSOAL (co-op and single player) |
| [level-editor](level-editor/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modleveleditor) | Move guards and delete guards or objects from inside a mission, and keep it, also in co-op |
| [solo-coop](solo-coop/README.txt) | [all](https://github.com/fnielson1/splinter-cell-mods/releases?q=modsolocoop) | The solo missions in the co-op MISSION list, for two players. Not played through |

## Install

Each part is its own download on the
[releases page](https://github.com/fnielson1/splinter-cell-mods/releases), with
its own version:

| Download | Release tags | Contains |
|---|---|---|
| [SplinterAPI](splinter-api/README.txt) | `splinterapi-v*` | SplinterAPI and the ASI loader. Interface 1.17 |
| [IP overlay](ip-overlay/README.txt) | `ipoverlay-v*` | the overlay. Needs interface 1.0 |
| [Menu mouse](menu-mouse/README.txt) | `menumouse-v*` | the mouse mod. Needs interface 1.0 |
| [Cheats](cheats/README.txt) | `cheats-v*` | the cheats. Needs interface 1.1 |
| [HD textures](hd-textures/README.txt) | `hdtextures-v*` | the texture replacer, gMod and pack tools. Needs interface 1.11; saving textures needs 1.12 |
| [Audio follow](audio-follow/README.txt) | `audiofollow-v*` | the sound mod. Needs DSOAL, not SplinterAPI |
| [Level editor](level-editor/README.txt) | `leveleditor-v*` | the level editor. Needs interface 1.13 |
| [Solo co-op](solo-coop/README.txt) | `solocoop-v*` | the solo missions in co-op. Needs interface 1.16 |

Close the game, then extract SplinterAPI and then each mod you want into the game
folder (`...\steamapps\common\Splintercell Chaos Theory`).

Releases up to v1.1.0 were one zip with everything in it.

## Build

    .\build.ps1

Needs Rust (`rustup target add i686-pc-windows-msvc`) and Visual Studio with the
C++ tools, for the linker. Output goes to `dist\` (not tracked): a zip for each
part. `.\build.ps1 -Part menumouse` builds one.

## Release

A part's version is the `version` in its `Cargo.toml`. Change it, merge, then tag
that commit with the part and the same version:

    git tag menumouse-v1.2.0
    git push origin menumouse-v1.2.0

The [release workflow](.github/workflows/release.yml) builds that part alone and
publishes it. A tag that differs from the version publishes nothing.

SplinterAPI's version is not its interface version (`MAJOR.MINOR` in
`splinter-api-sdk/src/abi.rs`), which changes only when the interface does.

## Layout

    splinter-api      SplinterAPI (an .asi plugin)
    splinter-api-sdk  what mods share with it: the interface, ini and log files
    ip-overlay        the IP overlay (an .asi plugin)
    menu-mouse        the menu mouse mod (an .asi plugin)
    cheats            the cheats (an .asi plugin)
    hd-textures       the texture replacer (an .asi plugin)
    audio-follow      the sound that follows the default output (an .asi plugin)
    level-editor      the in-mission level editor (an .asi plugin)
    solo-coop         the solo missions in co-op (an .asi plugin)
    examples          mods that only show how, and are not released
    asi-loader        packages Ultimate ASI Loader, which loads the mods

Every mod is an `.asi` plugin in the game's `scripts` folder. A new mod needs its
own folder with a `build.ps1` and a README, and an entry in `.\build.ps1` and in
the release workflow's tags.

## Writing a mod

A mod does not hook the game itself. It depends on `splinter-api-sdk`, calls
`load` in `InitializeASI` with the oldest interface minor version that serves it,
and registers what it wants: text panels, frames,
keyboard capture, network traffic, map changes, what cameras, turrets and lasers see,
menu mouse movement, settings, or the menus themselves: what is on them, and
waiting and clicking, and the game creating its graphics device.
See `menu-mouse/src/lib.rs` for a small example. `add_checkbox` and `add_button`
were added in 1.1 and return false on an older SplinterAPI. The interface may
still change.

**Mods get everything SplinterAPI can do.** A capability goes into the mod
interface first, with its logic in SplinterAPI. Access from outside the game, such
as remote control and the PowerShell tools, is an extra on top of it.

Since 1.5 a mod can drive the menus, for example to test itself in the game:

```rust
let input = api.input()?;
input.unfocused(true); // the game may be behind other windows
input.click(&Find::text("COOP"), Duration::from_secs(30), |outcome| { /* next */ });
```

`examples/menu-test` takes a copy into the co-op lobby this way. `api.menu()`
reads what is on screen, `api.wait_for` waits for a control, screen or mission,
and `api.screenshot` saves what is drawn.

From 1.6 a slider also tells its `value` and `range`, and a checkbox whether it
is `on` or `off`. A mod's slider or checkbox has its label as its `text`, as the
label beside it does, so give a kind to tell them apart.

From 1.7 a control scrolled out of its list is told so (`in_view`), and
`input.scroll_to` turns the wheel until it shows. A click does not scroll by
itself.

From 1.8 a mod can read the level: `api.actors()` lists the players, guards,
cameras and turrets with their position, facing, eye and view angles, and
`api.sight(viewer, target)` says whether one is within another's view with
nothing in the way. Call both on the game's thread, as from `on_frame`. In co-op
both copies list both players, and `ACTOR_LOCAL` marks this copy's own.

From 1.9 `api.view_area(viewer, query)` says where one sees on the flat at the
height you name, such as a player's: stretches `from`..`to` along bearings from
its eye. Walls, smoke and whoever stands in the way cut them short or split them.
It asks the level about many places (15 ms for a long view at the finer
settings), so ask when you need it rather than every frame.

Sight, both ways, is the game's line check for vision, so smoke blocks it. From
1.10 `SIGHT_SMOKE` in a sight's flags says that smoke alone is in the way, to
tell it from a wall, which leaves both it and `SIGHT_CLEAR` unset.

Darkness counts as the game's guards have it: one without night or thermal vision
misses what is under `LIGHT_BARELY` (under 32 on mission difficulty 1) unless it
is within 125 to 200 units, by difficulty, and 25 degrees of where the guard
faces. `seen()` and a guard's area follow that; cameras, turrets and players are
not limited. `AreaQuery::light` asks otherwise: a least level of light for any
viewer, or below 0 to leave light out. `api.light_at(point)` and
`api.actor_light(id)` give the light itself, from the game's own reckoning with
shadows. How long a guard takes to notice is not considered.
`examples/world-test` writes who sees you and how much ground a neighbour
watches.

From 1.13 a mod can change the level. `api.objects()` lists the guards and static
objects by the map's names for them, `api.aim(from, to)` gives the first one on a
line, `api.move_object(name, place)` moves a guard and `api.remove_object(name)`
removes a guard, with their gun, or a static object. Static objects cannot be
moved: the game goes on drawing them where they were. Call all four on the game's
thread.

In co-op both copies have to make the same change on the same frame, so moving
and removing work there only inside `api.on_level(want, ready)`: `ready` is
called once a mission (and again after a saved game is loaded), and in co-op only tells the mod to make its changes when
`want` gave the same fingerprint of them on both copies (0 for nothing to change).
While only one player has changes, settings shared with `add_shared_flag` stay off. `examples/level-test`
makes changes from a text file.

Also from 1.13, to look around a mission outside co-op and Versus:
`api.pause(on)`, `api.set_camera(view)` and `api.release_camera()` (with
`api.camera()` for where it is), and `api.capture_mouse(on)` with
`api.mouse_moved()`. Opening another map gives all of it back, and a menu that is
up has the mouse meanwhile. `api.marks(rects)` draws rectangles over the game,
such as a crosshair.

From 1.14 a mod can have co-op load another map than the one chosen in the menu:
`api.coop_map("01_Panama", Some("01_Lighthouse"))`, with `None` to take it back.
The other map is loaded only when both players' mods name the same one, and
otherwise both get the menu's map and are told. A map made for one player gets a
second Sam. Nothing on disk changes. Call it when the mod loads, also with
`None`, and again when the choice changes. The copies agree over UDP ports of
their own, 10000 above the game's (below, for a game port from 32768 up), so
playing straight over the internet needs those let through too; a VPN needs
nothing. `examples/coop-map-test` takes the maps from a text file.

From 1.16 a mod can add a mission to the co-op menu's MISSION list, after the
game's own: `api.coop_mission("01_Lighthouse", true)`. The lobby shows the
partner what the host picked, and both load that map under its own name. A map
made for one player gets a second Sam. Both players need the mod.

A solo mission is not finished by that alone: what its scripts expect of one
player still has to be put right.

Settings appear under Settings > Controls in the order they are added:

| Call | Control | The mod gives |
|---|---|---|
| `add_slider` | a slider from 0 to 200 | the value, and takes a new one |
| `add_checkbox` | an ON/OFF box | the state, and takes a new one |
| `add_button` | a button | what to do on each press |

Add them in `InitializeASI`: the game builds the page once, early on, and a
setting added later is refused.
