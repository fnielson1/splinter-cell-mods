# Tasks

## 1. Capture

- [x] 1.1 Add the loaded-texture callback to SplinterAPI and the SDK (interface 1.12, SplinterAPI 1.17.0); verify in
      SplinterAPI's log that it reports textures with their sizes and formats and counts unreadable ones
- [x] 1.2 Add capture to HDTextures (ID, `.dds`, per-map folder, packs off); verify unit tests for the ID and file name,
      and that with capture off nothing is hooked or written
- [x] 1.3 Capture the start of Lighthouse; verify many IDs match the Gigachad mission 1 pack. Stop and revisit the
      design if they do not
- [x] 1.4 Document capture in `hd-textures/README.txt` and SplinterAPI's README

## 2. Pack building

- [x] 2.1 Write `upscale-pack.py` (pinned upscaler, alpha, normal maps, mip chain, size limit, skip list); verify with
      tests on made-up textures, one per scenario in the texture-upscaling spec
- [ ] 2.2 Build a pack from the Lighthouse capture and run it; verify textures are replaced, see-through parts are
      intact and distant surfaces do not shimmer
- [x] 2.3 Add the tool to the build and document it, with the upscaler's licence and download, in the README

## 3. Displace

- [x] 3.1 Start Displace with capture on; verify the log's count, look over the saved textures and note which are
      lighting or interface images to leave out
- [x] 3.2 Build the pack, review a before-and-after sheet, list textures to leave out, rebuild
- [x] 3.3 Install in `packs\05_displace01`; compare the same views with packs off and on, and record memory at the start
- [ ] 3.4 The user plays the mission with the pack; verify no crash and fix what they point out
- [x] 3.5 Check that no captured or enlarged texture is in the repository or in a release zip

## Workflow follow-up

- Release SplinterAPI 1.17.0 and HDTextures 1.1.0 (tools only, no pack) when the user asks.
