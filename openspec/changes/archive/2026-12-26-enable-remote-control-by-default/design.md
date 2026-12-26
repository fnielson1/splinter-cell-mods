# Design

## Context

`InitializeASI` reads `[remote] enabled` with a default of 0 (`splinter-api/src/lib.rs`).

## Decisions

- **Default 1, `0` turns it off.** Versus stays excluded. A value that is not a number reads as 0, so it turns it off.
- **No new protection** is added: the pipe stays local and open to the same user only.

## Risks / Trade-offs

- Every player has the pipe open without choosing to → accepted by the user; the README says how to turn it off.
- The hooks now reach players with no mods → checked in game by task 1.2.
