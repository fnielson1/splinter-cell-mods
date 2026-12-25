# Design

## Context

Both mods are 32-bit `.asi` files loaded by Ultimate ASI Loader, each with its own MinHook instance, ini and log code.
The overlay hooks Direct3D at load and everything else when the game creates Direct3D. Menu mouse hooks at load, because
the settings page is read early. A wrong edit of that page only shows up as a crash on loading a mission or quitting.
See proposal.md for motivation.

## Goals / Non-Goals

**Goals:**
- Every hook, game signature and page edit lives in SplinterAPI.
- Behaviour of both mods is unchanged, so the move can be checked against today's.

**Non-Goals:**
- A general hooking or drawing framework: no raw hook, rectangle or widget functions.
- Unloading or reloading mods while the game runs.

## Decisions

**Three crates.** `splinter-api` (cdylib, `SplinterAPI.asi`), `splinter-api-sdk` (Rust library linked into mods: interface types, safe
wrappers, ini and log helpers) and the two mods. Sharing the types in one crate keeps both sides in step.

**The runtime API covers only what needs the game or shared state.** Reading keys with Windows, finding the foreground
window, listing adapters, sockets, ini files and logs stay ordinary code (in the mod, or the SDK when both use it).
Alternative: route settings and logging through SplinterAPI, which adds interface surface and leaves a mod unable to
log that the API is missing.

**C ABI, one exported function.** `SplinterAPI_Get(major, minor, &installed_major, &installed_minor)` returns a pointer to a
table of function pointers, or null; the installed version comes back either way, so a refused mod can log both.
The table starts with its version and size; new entries are only appended (minor), anything else is a new major.
Rust's own ABI is not stable between compiler versions, and a table needs only one `GetProcAddress`.

**Mods load the API themselves.** In `InitializeASI` a mod calls `LoadLibraryW` on `SplinterAPI.asi` in its own folder. The
same file loaded by the ASI loader gives the same module, so load order does not matter. SplinterAPI initialises on the
first `SplinterAPI_Get` and pins itself. Nothing happens in `DllMain`.

**Registration decides the hooks.** Mods register callbacks during `InitializeASI`; registering is what requests a hook.
Menu features hook at registration. Drawing hooks Direct3D at registration, and network, file and keyboard hooks are
installed when the game creates Direct3D, keeping today's timing.

**Callbacks, with the policy in the mod.**
- Panels: the mod passes lines of text; the API renders them with today's GDI-to-`Clear` method and stacks panels.
- Frames: a callback on the render thread. The overlay reads its hotkey there, as now.
- Capture: the mod takes and releases it; the API counts holders. The 300 ms delay after keys are up stays in the
  overlay.
- Network: `on_send(destination)` returns keep, replace and/or copy-to; `on_receive(sender)` may rewrite the sender;
  connects are observed. Overlapped receives, IPv4-mapped addresses and preserving `GetLastError`/`WSAGetLastError`
  are the API's job. With several redirecting mods, the first replacement in registration order wins.
- Mouse: a callback gets axis and delta and returns the delta. Keeping fractions of a pixel stays in menu mouse.
- Slider: label text plus get and set callbacks. The page edit stays limited to one slider, as it is today; laying out
  several needs its own change.

Alternative for network: expose join-by-IP as an API feature. Rejected, as it is the overlay's behaviour, not the game's.

**Panics do not cross the boundary.** The workspace already builds with `panic = "abort"`.

## Risks / Trade-offs

- [A bug in SplinterAPI breaks both mods] → Move one mod at a time and test each in game before the next.
- [Network redirection becomes indirect and could regress join-by-IP] → Unit-test the overlay's send and receive
  decisions with addresses only, then repeat the two-copy join test.
- [`LoadLibraryW` inside `InitializeASI` might deadlock if the loader calls it under the loader lock] → Prove this first
  with an empty SplinterAPI, in the game, with menu mouse's file both before and after it in load order.
- [Players keep an old mod `.asi` beside the new files] → Both keep their file names, so extracting the zip replaces
  them.
- [Other mods come to depend on the interface early] → It is documented as unstable until a release says otherwise.

## Migration Plan

Extracting the new zip over the game folder installs `SplinterAPI.asi` and replaces both mods. Rolling back is extracting the
previous release and deleting `SplinterAPI.asi`. Ini files keep their names and keys.
