# Design

## Context

Observed on 2026-12-29, two copies on one PC, with Lighthouse's three map files put under Panama's names:

- Both copies crash while loading (access violation, RVA `0x142876`).
- Co-op map Seoul under Panama's names loads with `ESam0` and `ESam1`, so the file name is not the cause.

Found by the spike (2026-12-29; details in NOTES.md): the loader keeps its two players only for a level marked as
co-op with two player starts. A solo map has neither. Forcing the mark and spawning a second start gives two Sams; the
audio then needs a guard for a missing listener. The two copies then drifted apart within a minute, because the
effects and lights each player sees draw different amounts from the shared generator before the check draws from it.
Seeding it just before that draw, as well as after, held for six minutes: the gate passed.

The game is lockstep: both copies must hold the same actors and change them on the same frame. SplinterAPI already hooks
the game's file opens (`maps.rs`) and receives (`net.rs`), and can find and move actors (`world`). Solo maps open with
their scripts written for one player.

## Goals / Non-Goals

**Goals:** Lighthouse playable start to finish by two; the loader work reusable for the other missions.

**Non-Goals:** other missions working, a menu entry, balancing, two-player moves, new voice lines.

## Decisions

**Gate on the second Sam.** Before any mod or interface is built, confirm with logging hooks which lookup fails on a
solo map, then try to provide the second character. Go: both copies reach a mission with two controllable Sams and stay
connected for five minutes. No-go: record why and stop.

**Provide the second Sam in memory, during loading.** Create a second player character in the loaded level before the
loader looks for it, from the one the map has and placed beside it, identically on both copies. The remaster's level
files add actors by copying one (`Begin Actor Copy=`), though only at mission start, which may be later than needed.
Alternatives: editing and shipping `.scl` files (ships Ubisoft's content, and the format is not understood); patching
the loader to accept one player (the partner would have no character).

**Seed the shared generator just before the check draws.** `resync` seeds it after that draw, which is not enough
here. SplinterAPI seeds before it too, from the frame number, only where both copies are known to do it: the map
agreement tells that from the first frame, earlier than the resync mark does (the mismatch showed at frame 7).

**Redirect file opens, never copy files.** When the game opens Panama's map and its two sound files, give it
Lighthouse's. Alternative: swapping the files on disk, as the experiment did, leaves a broken install if anything fails.

**Agree before loading, on a socket of our own.** The copies tell each other the maps they intend to load, from a UDP
socket 10000 above the game's port (below, from 32768 up), to the partner's matching port. Each message also says what
was heard, so a copy swaps only when both have heard each other. The choice is read when the map's first file opens;
no answer means the menu's map. Nothing is sent until a mod names a map, and then also with nothing chosen. This
replaces the first plan, datagrams on the game's own connection: the game would have received them in an unmodded copy,
and hiding them from it means taking them out of its overlapped receives. The cost: straight over the internet the
extra ports must be let through; a VPN needs nothing. The co-op frame values used by `shared` come too late.

**Fix mission scripts case by case.** Play Lighthouse through, list what waits for the one Sam it knows, and correct
each in the mod, applied on the same frame on both copies as `on_level` changes are. A general answer for all missions
is not attempted until one has shown what goes wrong.

**The mod interface carries the capability.** The mod only says which map stands in for which and what to correct;
SplinterAPI does the redirect, the agreement and the second Sam.

## What Lighthouse depends on

Read from the compiled mission scripts (`System/EchelonPattern.u`, the 108 `P_01_Lighthouse_*` functions and states) and
the actors of `01_Lighthouse.scl`. The packages hold bytecode, no script source.

### Objectives

`P_01_Lighthouse_Objectives` makes every objective. Its flags are level variables, not per player.

| Objective | Appears | Completed or removed by | Needs |
|---|---|---|---|
| P_20 Rescue Morgenholt | start (seen in co-op, both players) | `NoMorgenholtObjective`, sent by Communications | conversation in Morgenholt's room |
| P_10 Recover or destroy the information | start (seen in co-op, both players) | `DataDestroyed`, sent by Communications | using a computer |
| P_30 Find where the arms came from | `AddEquipmentObjective` | `EquipmentSourceFound` | interrogations and the radio |
| P_40 Extraction | when P_10, P_20 and P_30 are done | `ExtractionReached` | using an extraction point |
| S_10 (secondary) | start | `ScratchLacerda`, or removed at the end | interrogations, deaths |
| O_10 Scan the crates | `AddScanObjective` | the fifth of five crates | using each crate |
| B_10 (bonus) | when the radio is destroyed | at once | breaking the radio |

The mission ends in `P_01_Lighthouse_Master`: extraction opens when the three main objectives are done, the lighthouse
lamp is off or shot, and the guard it checks is out. Using one of 12 `ECustomObjectiveInteraction` points then calls
`EndMission(true, 0)`.

### Triggers and doors

| What | Count | Takes which player | Two-player risk |
|---|---|---|---|
| `EAIVolume` with a jump label | 30 | any player pawn, once if so marked (script) | low |
| `EAIZone` enter and exit labels | 9 | unknown, native code | **test**: one of them starts Morgenholt's torture loop |
| Crate and extraction interactions | 18 | the player who uses it, native code | **test** with the second player |
| NPC grab, interrogation, death | NPC events | names the NPC, not the player | **test** an interrogation by the second player |
| Computers and switches (`PatternEvents`) | a few | native code | **test** |
| Player start `God/Start` | 1 | the original start | runs, and objectives are not doubled |
| Doors (`ESwingingDoor`, `Mover`) | 6 | no script names a player | test once |

No mission script looks for "the" player: none reads a player controller or teleports Sam (the one `Teleport` moves a
technician). Nothing in the list is known to need correcting yet; the rows marked **test** decide task 3.3.

### Where co-op differs from single player

- A fallen player can be revived. The mission fails when nobody can revive them (`ECoopPlayerController.s_Dead`).
- A kill volume ends the mission for both (`EVolume.Touch`, `EndMissionCoop`).
- Which end-of-mission path the native `EPattern.EndMission` takes in co-op is not known: **test**.

The shared list also carries whether the mission is over. A player ending a failed mission returns early when their
list already says it failed, so with one list only the first player got the Game Over screen. Native 0x659, which each
player's controller calls as it ends, now gives both players their own list back first.

### Played with two copies

The second player was moved with the co-op teleport and played through their own copy.

| Checked | Result |
|---|---|
| Objectives at the start | both players have P_10 and P_20 |
| Teleport | both copies move on the same frame |
| Scanning a crate | the second player's scan is taken |
| Morgenholt's room | the radio call plays for both; the objective list was **not** seen to change |
| One player down | the mission goes on; with no revive in time it fails for both |
| Restart from the game over screen | the chosen map loads again with two Sams |

Found and corrected: the game looked up a mission's text under the menu map's name (`Localization\01_Panama`), so
interactions showed a missing-text marker. `coop_map` now gives that lookup the chosen map's name.

Later, with Cheats' invisibility on (the host's box covers both):

| Checked | Result |
|---|---|
| Grabbing a guard from behind (the second player) | works, both copies agree |
| Interrogating him | works; the note was in the second player's list only (since fixed, see below) |
| Quick Save, then Quick Load | both copies return to the saved places and stay in step |
| Quick Load after closing and reopening the game | greyed out, though the save files remain |

Not compared with an unmodded co-op mission: whether a co-op save ever survives closing the game.

A further run, again moving the second player with teleport:

| Checked | Result |
|---|---|
| Crates | all five offer SCAN CRATE to the second player |
| The server computer | the second player can use it: files open, Grimsdottir speaks |
| P_10 after using it | **shown complete to the first player only**; the second still lists it open |
| Radio guard, grabbed, interrogated, knocked out | works; its conversation starts |
| Morgenholt's room | P_20 stays listed for both, though the script removes it on entry; the call was not heard this time |
| Guards, invisibility off | shot the second player down, then the first; both copies showed MISSION FAILED |
| Cameras and alarms | the map has none |
| Staying in step | no difference between the copies in over 70,000 frames |

**Cause and fix of the P_10 row:** each player's controller has its own list of objectives and notes
(`EPlayerController.MISSION`, an `EMissionManager`), and a script (`EPattern`) writes to the list of the player it is
tied to at that moment, which changes with who set it off. So entries could go to either list, and a completion written
to the list without the objective did nothing. On a swapped map `second::one_list` points both controllers at the list
with entries, before each frame on both copies.

Checked after the fix, replaying the same steps: one list in each copy, both screens show P_10 complete, the note from
the second player's interrogation is on both players' note pages, and it all holds after Quick Save and Quick Load.

**Open:** why P_20 stays listed. Compare with single player Lighthouse at the same spot.

Not reached: P_30 (the file cabinet in the upper keep could not be used, because a teleported player could not walk
there), the lighthouse lamp, extraction and the end of the mission, and doors.

## Moving players in co-op

A move made in one copy alone ends the session, so it travels in the frame values resync uses, over three frames, and
both copies make it before running the same frame (`moves.rs`). Each copy says in its idle values that it can; if the
partner's cannot, `teleport` returns false. A spot inside scenery leaves the player unable to walk.

**A list of its own entries, not a swap.** The game's map table numbers every map, and the MISSION list is a row of
those numbers, so `coop_mission` adds a solo map's number and the game loads it under its own name. The pop-up list
has no scrollbar of its own, so SplinterAPI draws one. A partner without the mod sees the same mission but cannot
load it with two players. `coop_map` stays in the interface for other mods.

## Risks / Trade-offs

- [The second Sam cannot be created early enough, or the loader needs more than it] → the gate; stop cheaply.
- [The table theory is wrong] → the first task tests it before anything depends on it.
- [A copied Sam shares things with the original: inventory, camera, controller] → check each in the gate's five minutes.
- [Solo-only scripts or random events drift the copies apart] → resync exists as a safety net but must not be relied
  on; a repeated disconnect at one spot is fixed there.
- [Our ports are taken or blocked] → no agreement, so both load the menu's map and are told.
- [Finishing cannot be automated: writing a player's position in co-op disconnects] → a person plays it through.
- [Saved games in co-op on a solo map may not load] → tested; if broken, said in the README.

## Migration Plan

New mod and a new SplinterAPI version; removing the mod's `.asi` returns co-op to how it was. Nothing on disk changes.

### Later checks

- Rescue Morgenholt is not a co-op difference. With an unhurt player in the room it stays open, in single player and in
  co-op. It was removed only in runs where a player was shot there, in both. The earlier note that the script removes it
  on entry was wrong. Not tried: walking there along the route.
- The second player grabbed, interrogated and knocked out the radio guard: both copies got the new information and the
  same change to S_10. P_30 was never listed, because the gunshot call that adds it did not play.
- Lamp: no prompt at the switch position from four sides after teleporting. Lamp, extraction, doors and P_30 are left
  for a playthrough (task 4.1).
- With the mod installed and its setting off: co-op Panama and Seoul loaded and ran, and single player Lighthouse had
  one Sam and its usual objectives.

### The mission's variables (found while doing 3.3)

With SplinterAPI 1.21.0 and older Lighthouse cannot be finished in co-op. The level's start-up script makes the
mission's variables from the map's name, which was still Panama's, so it made `V01_Panama`. Every
`V01_Lighthouse(Level.VarObject)` in the mission scripts was then empty: completed objectives were never counted and
extraction never opened. It did not show as an error or a difference between the copies.

SplinterAPI 1.21.1 hooks the native `GetCurrentMapName` (number 1419) and gives the chosen map's name while a swapped
mission is on. Its three script callers are the variables, the loadout by map and the interaction text. The table entry
is empty when mods start, so the hook is placed when the map is first opened.

With the fix, the joining player alone, moved by teleport and walking the last steps:

| Done | Result, in both copies |
|---|---|
| Server computer | P_10 complete |
| Walking into Morgenholt's room | P_20 removed |
| Radio operator grabbed, questioned, taken down (he died) | arms source found, extraction listed |
| Guard at the top taken down (he died), lamp switched off | extraction opens |
| A door at the foot of the lighthouse | opens |
| Call extraction | Mission Complete on both, no difference or disconnect |

### The area triggers

The labels not seen above had not been reached: the game works, in co-op, with either player.

| Trigger | What it takes | Seen with the joining player |
|---|---|---|
| Volume `MorgenholtTorture` | touching a thin box, x 6733 to 6773, y -4109 to -3853, z 641 to 897 | walked through: `gStartTorture` 1 |
| Zone `TortureChamber` | walking out of one of its two portal volumes into it (x about 6175 upper, 5830 lower) | walked through the upper one: `TortureTriggered` 1 |
| Zone `FrontCourtyard` | the same, with its own three portals | ran (`DataObjSet` 1), most likely on leaving the torture zone |

A zone's enter label is decided as a player leaves a portal volume, so a teleport into the zone never counts, and one
beside the torture volume does not touch it. Entering the courtyard also removes Rescue Morgenholt when his room was
not reached first; that is the mission's own script (`GrimDataObj`).
