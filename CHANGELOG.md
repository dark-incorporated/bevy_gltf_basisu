# Changelog

All notable changes to this crate are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Documentation

- **Which format a device gets.** The README says the order is Bevy's, ASTC 4×4 first, then BC7, then ETC2 (it had said BC7 wins when BC and ETC2 are both there, and was silent on ASTC), with the observation that decided it: an Apple M4 Pro on Metal reports `ASTC_LDR | ASTC_HDR | BC | ETC2` and every texture of three finished outfits loaded as ASTC 4×4.

## [0.1.0] - not yet published

The first release: a glTF's KTX2 mip chains reach Bevy 0.20.


### Added

- **`KHR_texture_basisu` for Bevy 0.20.** `BasisuPlugin` registers a glTF extension handler (`BasisuGltfHandler`) that reads each texture's KTX2 file from the GLB's binary chunk, transcodes it to BC7, ASTC or ETC2 with its whole mip chain, and replaces the PNG-decoded image under the same handle. Whether an image is sRGB is what the KTX2 file says; the sampler is the one Bevy builds for the PNG.
- **`tests/load.rs`:** a finished GLB written by `Ladvien/golem_mcp`'s `dress_character` (five textures, 9 to 11 levels, pinned by its sha256) loaded on a headless app with and without the plugin.
- **Faults.** A texture whose KTX2 file breaks a rule of `BasisuRule` (14 rules, from "not UASTC" and "not a full chain" to "transfer function against the material slot"), or a device with no format to transcode to, stays as its PNG; each refusal is logged with `error!` and recorded in the `BasisuFaults` resource as a `BasisuFault` (file, texture index, rule, detail). Bevy's transcoder panics on a Zstandard payload that decodes shorter than its level says; the handler catches that and records it as `TranscodeRefused`, because Bevy ends a loader that panics with `Failed(AssetLoaderPanic)`, so one lying texture would fail the whole glTF instead of falling back to its PNG.
- **`tests/faults.rs`:** one fixture of under 50 KB per rule, written by `tests/assets/faults/generate.py` from pinned inputs (`PINS.txt`) and pinned again by sha256, and a test for each that asserts the rule by name.
- **Loading a glTF more than once.** `BasisuFaults` holds, for each file, the faults of its latest load, so a glTF that Bevy's loader reads twice (the file and one of its labels asked for in the same frame) has one fault per refused texture, and a file loaded again after it was fixed has none. `tests/duplicate_loads.rs` measures the loader's reads for seven ways a game loads a glTF.
- **The README is the crate's documentation** (`#![doc = include_str!("../README.md")]`), so every Rust block in it is a doctest.
