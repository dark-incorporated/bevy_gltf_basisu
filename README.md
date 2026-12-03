# bevy_gltf_basisu

`KHR_texture_basisu` for Bevy: a glTF that carries its textures' mip chains as KTX2 beside the PNGs loads with the chains, not with the PNG's one level.

> ⚠️ **Vibe Coded.** Written by AI agents working from a human's direction, covered by tests rather than a line-by-line human review. Read the code before you rely on it for something you care about.

[![CI](https://github.com/dark-incorporated/bevy_gltf_basisu/actions/workflows/ci.yml/badge.svg)](https://github.com/dark-incorporated/bevy_gltf_basisu/actions/workflows/ci.yml)
[![Bevy](https://img.shields.io/badge/bevy-0.20-blue.svg)](https://bevyengine.org)
[![licence](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg)](#licence)

**Status:** new (0.1, not yet published) · Bevy 0.20 · MSRV 1.97.1

## Why

Bevy's glTF loader reads a texture's PNG and gives it **one** mip level, so a garment seen at a distance
shimmers. A glTF can carry the texture's whole mip chain as a KTX2 file under the `KHR_texture_basisu`
extension; Bevy 0.20 does not read that extension from a glTF, so the chain is dead weight in the file.
This crate reads it, through Bevy's glTF extension hook, and gives the texture its chain.

## What `golem_mcp` ships

The crate is written for the files [`Ladvien/golem_mcp`](https://github.com/Ladvien/golem_mcp)'s
`dress_character` finishes (the garment textures of a dressed, rigged character). Each texture in such a file has:

| Part | What |
|---|---|
| the PNG | the texture's own `source`: the fallback that every viewer, Blender and stock Bevy read, with one mip level |
| the KTX2 | under `extensions.KHR_texture_basisu.source`: UASTC (4×4, Zstandard-compressed), a **full** mip chain down to 1×1 |
| colour space | **sRGB only for colour** (the base-colour atlases); normal, metallic-roughness and occlusion textures are linear |
| the extension | listed in `extensionsUsed`, never in `extensionsRequired`, so a viewer that does not know it still opens the file |

The pairing is the reason for the crate's rules (below): a file `dress_character` finishes passes all of them.
The crate reads any glTF that follows the extension and these rules, not only golem's.

## Quick start

```sh
cargo add bevy_gltf_basisu
```

```rust,no_run
use bevy::prelude::*;
use bevy_gltf_basisu::BasisuPlugin;

App::new()
    // `BasisuPlugin` goes AFTER `DefaultPlugins`. It reads, when the app is finished, the compressed formats the
    // renderer says it can sample and the glTF loader's default sampler, and `DefaultPlugins` sets both.
    .add_plugins(DefaultPlugins)
    .add_plugins(BasisuPlugin)
    .run();
```

Added before the renderer (or without `GltfPlugin`), the plugin logs an `error!` saying what is missing and
registers nothing, so every texture loads from its PNG, as without the crate.

For every texture that names the extension the crate:

1. reads the KTX2 file from the GLB's binary chunk;
2. checks it against the rules below;
3. transcodes it with Bevy's own UASTC transcoder to what the device samples, keeping every mip level. The order is
   Bevy's: **ASTC 4×4 first, then BC7, then ETC2**, the first the device supports (see "Which format a device gets");
4. replaces the PNG-decoded image **under the same handle**: a `Handle<Image>` taken from the glTF, from a
   `GltfMaterial` or by `GltfAssetLabel::Texture(n)` resolves to the KTX2 image once the glTF has loaded.

The sampler is the one Bevy builds for the PNG, and whether the image is sRGB is what the KTX2 file says. A texture
without the extension loads as it always did.

The crate turns on Bevy's `ktx2`, `zstd_rust` and `basis-universal` features for your Bevy; `basis-universal` builds
a C++ library, so a C++ compiler must be on the build host.

## Faults

A glTF loader's extension handler cannot fail a load. A texture whose KTX2 file breaks a rule **stays as its
PNG**, is logged with `error!` naming the file, the texture and the rule, and is recorded in the `BasisuFaults`
resource, one `BasisuFault { file, texture, rule, detail }` each. The first rule a texture breaks is its fault.

```rust,no_run
use bevy::prelude::*;
use bevy_gltf_basisu::BasisuFaults;

fn report(faults: Res<BasisuFaults>) {
    for fault in faults.all() {
        warn!("{} keeps its PNG: {} ({})", fault.file, fault.rule, fault.detail);
    }
}
```

The rules (`BasisuRule`), in the order they are checked:

| Rule | The texture is refused when |
|---|---|
| `NoTranscodeTarget` | the device supports none of BC, ASTC or ETC2 |
| `SourceNotAnIndex`, `NoSuchImage` | the extension's `source` is not an index, or names no image |
| `ImageNotInBinaryChunk` | the image is a file, a data URI, or in a buffer other than the GLB's binary chunk |
| `NotKtx2Mime` | the media type is not `image/ktx2` |
| `ViewOutsideChunk` | the image's view runs past the binary chunk |
| `NotAKtx2File` | the bytes are not a KTX2 file |
| `NotUastc` | the file is ETC1S or raw, has a Vulkan format, or is BasisLZ supercompressed |
| `NotTwoDimensional` | it is an array, a cube map or a volume |
| `SideNotMultipleOfFour` | a side is not a multiple of the 4 × 4 UASTC block |
| `ChainNotFull` | it has fewer levels than `floor(log2(longest side)) + 1` (or 0, "build them at run time") |
| `LevelSizeWrong` | a level's size is not what that side needs (16 bytes a block) |
| `TransferDisagreesWithSlot` | the file is sRGB in a data slot, or linear in a base-colour or emissive slot |
| `TranscodeRefused` | Bevy's transcoder returned an error, or panicked, on a file that passed every rule |

`ChainNotFull` is stricter than the extension, which says a full pyramid "SHOULD" be present when a sampler
minifies: the crate replaces a PNG for its chain, so a file without one is the PNG's problem again.
Slots are read from the glTF's materials (base colour and emissive are colour; normal, metallic-roughness and
occlusion are data); a texture no material uses has no slot to disagree with. Slots named by other extensions
are not read, and colour primaries are not checked (Bevy ignores them).

### A glTF the loader reads twice

`BasisuFaults` holds, for each file, the faults of its **latest load**: a load replaces what an earlier load of
the same file recorded. This is because Bevy's loader runs once for each *full path* asked for. Measured on a
headless app, with a fixture that has one refused texture and a second extension handler counting the loader's
reads (`tests/duplicate_loads.rs`, Bevy 0.20.1):

| What the game asks for | Reads of the file | Faults held |
|---|---|---|
| `x.glb#Scene0` alone | 1 | 1 |
| `x.glb` alone | 1 | 1 |
| `x.glb#Scene0` twice in one frame | 1 | 1 |
| `x.glb#Scene0` again in the next frame | 1 | 1 |
| two systems that each ask for `x.glb#Scene0` | 1 | 1 |
| `x.glb` and `x.glb#Scene0` in one frame | **2** | 1 |
| `x.glb#Scene0` and `x.glb#Texture0` in one frame | **2** | 1 |

When the loader reads the file twice, the handler runs twice, so the `error!` line appears twice; the resource
holds one fault. A file loaded again after it was fixed has no faults.

## Which format a device gets

Bevy 0.20.1 picks the target in `bevy_image::ktx2::get_transcoded_formats`: for RGB and RGBA data, ASTC 4×4 if the device
supports `ASTC_LDR`, otherwise BC7 if it supports `BC`, otherwise ETC2. Its source says why: UASTC transcodes losslessly to
ASTC 4×4, and ASTC takes the same 128 bits per block as BC7. So a device that has both ASTC and BC gets ASTC, and one
that has BC and ETC2 gets BC7.

Observed, in the golem render acceptance (`golem_mcp` PR for A1, `tools/bevy_look`): an Apple M4 Pro on Metal reports
`ASTC_LDR | ASTC_HDR | BC | ETC2`, and every texture of three finished outfits loaded as ASTC 4×4 (sRGB on the colour atlas
only, 9 to 11 mip levels, no fault). The BC7 and ETC2 paths were not drawn on a GPU. `BasisuFaults` and the `BasisuRule::NoTranscodeTarget`
rule are unchanged: a device with none of the three is still refused by name.

## Limits

- **Headless-tested only.** The tests run on a headless app (macOS arm64, Bevy 0.20.1) with the compressed formats
  set by the test and the transcode done on the CPU. No test draws a frame or uploads to a GPU, and CI has not run
  on Linux.
- **`panic = "abort"`.** Bevy's transcoder can panic on a payload that passes every rule, and Bevy ends a loader that panics with
  `Failed(AssetLoaderPanic)`, so the whole glTF is lost, not one texture. The handler runs the transcode under `catch_unwind` and records a panic as
  `TranscodeRefused`. Under `panic = "abort"` there is no unwinding to catch, and the process ends.
- **Only UASTC LDR 4×4, and only GLB.** ETC1S and raw KTX2 are refused (`NotUastc`); images that are files or data
  URIs are refused (`ImageNotInBinaryChunk`). Bevy 0.20.1 transcodes UASTC only.
- **Single-channel (red) textures fail in Bevy 0.20** ([bevyengine/bevy#26295](https://github.com/bevyengine/bevy/issues/26295)),
  so golem stores occlusion as three equal channels, not as a red texture.
- **Web:** untested. Bevy's own `basis-universal` support does not work on the wasm target
  ([bevyengine/bevy#17657](https://github.com/bevyengine/bevy/issues/17657)).
- **A bridge with a known end.** [bevyengine/bevy#24397](https://github.com/bevyengine/bevy/pull/24397) (and
  [gltf-rs/gltf#467](https://github.com/gltf-rs/gltf/issues/467)) would put `KHR_texture_basisu` in Bevy's own loader;
  this crate goes when that lands in a release. The swap rests on a behaviour Bevy's `bevy_asset` calls accidental
  (a second asset added under a label reuses its handle); `the_replacement_keeps_the_handle` fails if a Bevy update
  changes it.
- **Bevy 0.20 only.**

## Licence

MIT OR Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`.
