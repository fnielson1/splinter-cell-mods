# Tasks

## 1. Investigation (gate)

- [x] 1.1 Find how frame value 5 is built and how to make both copies' totals equal again; record addresses in
  NOTES.md and show in a two-copy run that a forced mismatch followed by the re-base gives matching values
- [x] 1.2 Show that returning "same" for a failed compare keeps the session connected, with a two-copy run of 2 minutes
- [x] 1.3 Find how to list players and guards and read and write position, facing and health; record in NOTES.md and
  verify that the same write on both copies on the same frame keeps them connected and matching
- [x] 1.4 Find how to reseed the shared generator and verify both copies then draw the same numbers
- [x] 1.5 Report the results; if 1.1-1.4 cannot all be met, stop and update the proposal with the user

## 2. Detection and handshake

- [x] 2.1 Move the compare hook so it is installed in co-op without any mod; verify invisibility still works in two copies
- [x] 2.2 Add the handshake, `[coop] resync`, and the 3-per-minute limit as pure logic; verify with unit tests covering
  one player unable, turned off, failures during a resync, and the limit

## 3. Resync

- [x] 3.1 Encode and decode the snapshot over 12 bytes a frame; verify with round-trip unit tests including an empty
  list and a name present on one side only
- [ ] 3.2 Capture on the host and apply on both copies at the same frame, including reseed and re-base; verify in two
  copies that a perturbed guard ends at the host's position and the values match again
- [x] 3.3 Add the on-screen notice and log lines; verify both copies show and clear it
- [x] 3.4 Add the remote test command (perturb one copy) to `remote.rs` and `tools/remote.ps1`; verify it triggers a
  resync and is refused outside co-op

## 4. Release

- [ ] 4.1 Set version 1.9.0, update the SplinterAPI README and NOTES.md; verify `build.ps1` and `cargo test` pass
- [x] 4.2 In two copies, check each spec scenario, including one updated copy only and a difference that is not copied
- [ ] 4.3 Run the same forced mismatch between two PCs and record the result in NOTES.md
