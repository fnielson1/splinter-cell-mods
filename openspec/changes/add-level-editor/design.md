# Design

## Context

- `splinter-api/src/world.rs` already walks the engine's objects and names and reads script variables by name;
  `world/actors.rs` moves players and guards with the engine's SetLocation. It does not give mods other objects.
- `frame.rs` sends values with every co-op frame: slot 1 is the shared flag (`shared.rs`), slots 2-4 are resync.
- Co-op is lockstep and checks every frame (NOTES.md). A change on one copy only disconnects. A mission also runs
  7 frames and starts over, and in those a copy may not list the other player.
- Panels and `Clear`-rectangle drawing exist. There is no camera hook and no mouse capture in missions.
- Reference: `src/editor.cpp`, `src/script.cpp` and `src/scripting.cpp` of the remaster at commit `4616549`. It
  targets the same `splintercell3.exe`, so its signatures and engine offsets are a starting point, not yet checked here.

## Goals / Non-Goals

**Goals:** move guards, delete guards and static objects, saved and applied identically in co-op; engine access in SplinterAPI, editor in a mod.

**Non-Goals:** moving static meshes, copying or adding actors, property editing, geometry, live co-op editing, Lua, ImGui.

## Decisions

**Prove the risky parts first.** Before any interface or UI work, a throwaway build moves and removes hard-coded
actors on two co-op copies, and checks that the maps used in co-op can be opened in single player. If either fails,
stop and revisit this plan.

**Aim with a crosshair, no windows.** The editor shows a crosshair and a text panel and is driven by keys and mouse
look. Alternative: the reference's ImGui windows and mouse cursor. That needs a UI library on the game's device,
which this version's few actions do not justify.

**Camera by hooking the game's `PlayerCalcView` event** through ProcessEvent, replacing its location and rotation,
as the reference does. Mouse movement is taken from the game's raw input, and is left alone while a menu is up. A
mission is paused by setting the level's `Pauser`.

**The level file is SplinterAPI-independent and owned by the mod.** `scripts\LevelEditor\<map>.txt`, one change per
line: `move <actor name> <x> <y> <z>` or `delete <actor name>`. Alternative: the reference's UnrealEd-style
blocks, which only pay off with property editing. Entries are idempotent, so applying them to a saved game needs no
way to tell it apart from a fresh start.

**SplinterAPI decides when to apply.** A mod registers a fingerprint of its changes and a callback. SplinterAPI calls
it once per mission: at once in single player; in co-op on the same fixed frame on both copies (16 or later, as
`shared.rs` does), and only if both fingerprints match. Only inside that callback are move and remove allowed in
co-op. Alternative: the mod watches frames itself, which would repeat the co-op protocol in every such mod.

**A loaded game gets the changes again.** The game restores a save into the running level, so neither the map nor the
player changes; the level's clock (`LevelInfo.TimeSeconds`), which a save keeps, going back or leaping forward shows it.

**The fingerprint travels in slot 1**, beside the shared flag, as a 15-bit hash in the unused bits, and nothing when
no mod has changes, so that only a player with a level file differs from one without the mod. Slots 2-4 belong
to resync. An older SplinterAPI on one side reads as "files differ", and the flag stays off as it does today for
unmatched copies.

**A guard is removed with the engine's own destroy** (native 279), along with what the guard owns and what their
controller owns, where the guns are, following the reference's `remove_actor`.

**A static mesh is hidden, not destroyed,** with its collision switched off (native 262). Destroying one, as the
reference does, stayed solid to walk into unless collision went first, and then a quicksave crashed the game.

**Static meshes cannot be moved.** Tried in the spike: the position changes but the mesh is drawn where it was
(NOTES.md).

**Objects are identified by name,** which the map gives them, so a level file means the same on both copies.

## Risks / Trade-offs

- [Identical changes still desync co-op, for example through patrol state or random draws] → the spike, before anything
  else; long two-copy runs before release.
- [A moved patrolling guard walks back to their route] → documented; moving patrol points is left for later.
- [Invisible blocking that the map puts around a mesh stays when the mesh goes] → not seen yet; documented if found.
- [Removing something a mission script needs can block the mission] → documented; deleting the file restores the map.
- [A 15-bit hash can collide] → it only guards against honest mistakes.
- [Testing is on one PC] → say so in the README; two PCs are untried.
