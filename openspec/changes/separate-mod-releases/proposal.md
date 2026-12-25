# Proposal

## Why

SplinterAPI and the mods do different jobs and change at different speeds, but they ship as one zip under one version
number. A fix to one mod means releasing everything, and nobody can tell which parts changed.

## What Changes

- **BREAKING** (for downloading): the single `splinter-cell-mods.zip` is replaced by three downloads, each with its own
  version and release: SplinterAPI, IP overlay and menu mouse.
- SplinterAPI's download carries the ASI loader. A mod's download carries only the mod, so a player installs SplinterAPI
  first and a mod can never put an older API over a newer one.
- All three start at version 1.1.0 and move independently afterwards. Releases are tagged `splinterapi-v1.1.0`,
  `ipoverlay-v1.1.0` and `menumouse-v1.1.0`.
- A mod asks SplinterAPI for the oldest interface version that serves it, not the newest one it was built against, so
  rebuilding a mod does not force players to update the API.
- Downloads keep their settings files, as now: installing a part puts its shipped settings in place of the player's.
- Each part logs its own version.

Out of scope: an installer or update checker, automatic download of SplinterAPI, separate repositories, and changing the
releases already published.

## Capabilities

### New Capabilities

- `mod-releases`: what is downloaded, how each part is versioned, and what installing or updating one does to the others.

### Modified Capabilities

- `api-loading`: a mod states the interface version it needs, apart from the one it was built with.

## Impact

`build.ps1` in the root and in each folder, `.github/workflows/release.yml`, `INSTALL.txt` and the READMEs,
`splinter-api-sdk/src/api.rs` (how a mod loads the API), and the three crates' versions. The
binary interface of SplinterAPI does not change.
