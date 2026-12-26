# Proposal

## Why

Remote control should be there without the player having to create a settings file first.

## What Changes

- Remote control is on unless `[remote] enabled=0` is set in `SplinterAPI.ini` (SplinterAPI 1.4.0).
- So the input and drawing hooks it needs are installed in every co-op and single player game, with or without mods.

## Capabilities

### New Capabilities

### Modified Capabilities
- `remote-control`: on by default, off by setting.
- `api-loading`: remote control's hooks are present unless it is turned off.

## Impact

`splinter-api` (the setting's default, README). Any program running as the player can send input to the game and take
its screenshots unless they turn it off. Versus is unaffected.
