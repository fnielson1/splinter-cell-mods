# Design

## Context

- `draw.rs` already hooks Direct3D 9 `Present`.
- The game takes keys as window messages, and each frame releases any key that Windows' key state says is up.
- The Widescreen Fix reads the mouse in missions as raw input, and ignores it unless the window has focus.
- The game creates a DirectInput keyboard and controllers but was never seen reading the keyboard or a mouse there.
- A second copy is blocked by the `SplinterCell3UnrealIsRunning` mutex. Closing it in the first copy gets past that
  (`tools/start-two.ps1`).
- Both co-op copies run from one folder and share the ini and log files.

## Goals / Non-Goals

**Goals:** the behaviour in `specs/remote-control`.

**Non-Goals:** an interface for mods; Versus; controllers; recording and replaying; any logic that plays the game inside
the DLL.

## Decisions

- **Keys and buttons are posted as window messages**, and `GetAsyncKeyState`/`GetKeyState` report held ones as down.
- **Mouse movement is posted as `WM_INPUT`**, with `GetRawInputData` answering for it. Needs the Widescreen Fix's raw
  mouse input.
- **While a program is connected the game is told its window has focus** (`GetForegroundWindow`, `GetFocus`,
  `GetActiveWindow`).
- Rejected: Windows `SendInput` reaches only the focused window, so it cannot drive two copies. Injecting at
  DirectInput was tried first; the game does not read it.
- **One named pipe per process**, `\\.\pipe\SplinterAPI-<pid>`, refusing remote clients, with the default same-user
  access. A TCP port would be reachable from the network; a shared command file cannot address one of two copies.
- **Text commands, one per line, one reply each:** `status` (pid, size, mouse movements the
  game has read), `down`/`up`/`tap <key> [ms]` (mouse buttons
  are keys named `mouse1`...), `move <dx> <dy> [ms]`, `shot <path>`, `wait <ms>`. Several lines run in order, so a timed
  sequence does not depend on the client's round trips.
- **Screenshots from the back buffer at `Present`**, written as BMP with no new dependency. The script converts to a
  smaller PNG.
- **Setting:** `[remote] enabled=1` in `SplinterAPI.ini`, read at `InitializeASI`. Absent means off and nothing is hooked.
- **The `Table` is unchanged**, so the interface stays 1.1.

## Risks / Trade-offs

- The copy that is connected to behaves as focused, so it may also react to the real mouse or keyboard → it lasts only
  while a program is connected.
- Any program running as the user can drive the game while it is on → off by default, logged at startup, local only.
- Claude acts seconds apart while the game runs in real time, so guards may make the route to the closet impractical →
  the user can play to just before it and hand over.
- Reproducing the disconnect may still not explain it.

## Results (2026-12-25)

- Verified in game on unfocused copies: menus, walking, turning the camera, held keys released when the program dies,
  screenshots of a covered window, and no pipe with the setting off.
- Also verified on the host in Seoul 3: choosing a weapon in the quick inventory (hold lctrl, move, release), and, once
  it is drawn (e), firing with mouse1 and the pistol jammer with mouse2.
- Hosting from this PC, co-op Panama disconnected both copies about 2 s after the map opened, so the closet was not
  reached. Training and Seoul 3 stayed connected.
- Panama still disconnected without each of: the two mods; DSOAL; Xidi; the older ASI loaders (`msacm32.dll`,
  `msvfw32.dll`). One run each. Steam's file verification passed the maps and programs.
- The game saves the small window's resolution to its `SplinterCell3.ini`.
