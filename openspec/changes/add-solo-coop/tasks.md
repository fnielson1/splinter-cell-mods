# Tasks

## 1. Go or no-go: a second Sam

- [x] 1.1 With logging hooks on the loader, load a co-op map and Lighthouse (redirected, one copy pair) and record the two player lookups and table entries; verify the notes say which entry is missing and why, or that the theory is wrong
- [x] 1.2 Provide a second Sam in memory during loading; verify two copies both reach Lighthouse without crashing
- [x] 1.3 Verify each player moves their own Sam with its own camera and gear, sees the other, and the session stays connected for 5 minutes
- [x] 1.4 Record go or no-go in NOTES.md and tell the user; on no-go stop here and revise this change

## 2. Choosing the map

- [x] 2.0 Have SplinterAPI seed the shared generator just before the check's draw, only where both copies are known to do it; verify with two copies that Lighthouse stays connected with resync never starting, and that Panama with an unmodded player is as before
- [x] 2.1 Add the map redirect to SplinterAPI and the SDK (next interface minor); verify unit tests cover the file names, and that co-op and single player load as before when nothing is named
- [x] 2.2 Add the agreement between copies; verify with two copies that same choices load Lighthouse and differing or missing ones load Panama with a message, and that an unmodded copy is not disturbed
- [x] 2.3 Document both in README.md and `examples/`; verify the example builds and does what its comment says

## 3. The mod and the mission

- [x] 3.1 Create the `solo-coop` crate with its setting, README.txt and packaging in build.ps1, release.ps1 and the release workflow; verify the built zip installs and Lighthouse starts from Panama's menu entry
- [x] 3.2 Walk through Lighthouse in single player and list in design.md every objective, door and event that depends on the one Sam; verify the list covers every objective the mission shows
- [ ] 3.3 Correct each listed item so either player triggers it once; verify each with two copies, the player other than the original triggering it
- [ ] 3.4 Check guards, cameras and alarms notice the second Sam; verify with each player walking into a guard's view
- [x] 3.5 Check a save made and loaded in the co-op mission; verify it loads, or document in README.txt that it does not

## 4. Whole mission

- [ ] 4.1 A person plays Lighthouse to the end with two players; verify every objective completes, both see success and there is no disconnect
- [ ] 4.2 Verify Panama and Seoul in co-op, and single player Lighthouse, behave as before with the mod installed and its setting off

## Workflow follow-up

- Release and install when the user asks.
