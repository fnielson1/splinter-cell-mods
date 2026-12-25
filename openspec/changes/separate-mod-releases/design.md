# Design

## Context

- `build.ps1` runs every folder's `build.ps1` into one staging folder and zips it. `release.yml` runs it on `v*` tags.
- `splinter_api_sdk::load` asks for the SDK's own `MAJOR.MINOR` (now 1.1), so a mod requires the newest interface it was
  compiled with, whether it uses it or not. Both mods use only 1.0 functions.

## Goals / Non-Goals

**Goals:** see the specs. One repository and one Cargo workspace stay.

**Non-Goals:** publishing `splinter-api-sdk`, or versioning the ASI loader apart from SplinterAPI.

## Decisions

**A part's version is its crate's `version`.** It is what the binary logs (`CARGO_PKG_VERSION`) and names the zip. The
workflow fails when the tag differs. Taking the version from the tag alone was rejected: a local build would not know it.

**Tags are `<part>-v<version>`** with parts `splinterapi`, `ipoverlay` and `menumouse`. The workflow builds only the
tagged part. A manual run builds all three as artifacts.

**The release version and the interface version stay separate.** `abi::MAJOR.MINOR` changes only with the table. The
READMEs and release notes state which interface SplinterAPI provides and which each mod needs.

**`load` takes the minor version the mod needs.** Each mod passes 0. The wrappers for functions added later
(`add_checkbox`, `add_button`) check the table's `minor` and return false, because reading past an older table would
call garbage. Keeping one constant and bumping by hand was rejected: it is what forces needless API updates.

**Zips keep their `.ini` files** and overwrite the player's on extraction, as the combined zip does. Keeping settings
across updates is left for later.

**Layout.** `build.ps1 [-Part name]` writes `dist\<Name>-<version>.zip` for each part. SplinterAPI's build also runs
`asi-loader\build.ps1` into its own folder. Each zip has one `<part>-README.txt` with install and uninstall steps, so
zips never overwrite each other's files; `INSTALL.txt` goes away.

**Release notes** list the commits since the part's previous tag that touch its folder or the SDK. SplinterAPI releases
are marked Latest, since everyone needs them; mod releases are not.

## Risks / Trade-offs

- [A player installs a mod without SplinterAPI] → the mod already logs the missing file and leaves the game alone; its
  README and release notes say to install SplinterAPI first and link to it.
- [An SDK change alters a mod only when that mod is next released] → accepted; that is what independent versions mean.
- [`Versus` needs the loader for the IP overlay] → it is in SplinterAPI's download, which the overlay requires anyway.

## Migration Plan

Extract the new zips over a v1.1.0 install: same file names; settings go back to the shipped ones. `INSTALL.txt` stays behind and can be
deleted. To roll back, extract v1.1.0 again.
