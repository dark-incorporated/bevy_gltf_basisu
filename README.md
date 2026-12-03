# bevy_gltf_basisu

`KHR_texture_basisu` for Bevy: a glTF that carries its textures' mip chains as KTX2 beside the PNGs loads with the chains, not with the PNG's one level.

> ⚠️ **Vibe Coded.** Written by AI agents working from a human's direction, covered by tests rather than a line-by-line human review. Read the code before you rely on it for something you care about.

[![CI](https://github.com/dark-incorporated/bevy_gltf_basisu/actions/workflows/ci.yml/badge.svg)](https://github.com/dark-incorporated/bevy_gltf_basisu/actions/workflows/ci.yml)
[![licence](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg)](#licence)

**Status:** new (0.1, not yet published) · MSRV 1.97.1

**Why:** Bevy's glTF loader reads a texture's PNG and gives it one mip level, so a garment seen at a distance
shimmers. `Ladvien/golem_mcp`'s `dress_character` writes a finished GLB that carries each texture's whole mip
chain as KTX2 (UASTC) beside the PNG, under the optional `KHR_texture_basisu`. Any viewer works through the PNG;
this crate is what lets Bevy use the chains.

## Quick start

```sh
cargo add bevy_gltf_basisu
```

```rust,no_run
use bevy::prelude::*;
use bevy_gltf_basisu::BasisuPlugin;

App::new()
    .add_plugins(DefaultPlugins) // `BasisuPlugin` goes after it: it reads what the renderer can sample
    .add_plugins(BasisuPlugin)
    .run();
```

Every texture the extension names is transcoded to the device's format (BC7, ASTC 4×4 or ETC2) with its whole
chain, sRGB or linear as its KTX2 file says, and replaces the PNG-decoded image **under the same handle**. A
glTF without the extension loads as it always did.

## Faults

A glTF loader's extension handler cannot fail a load. A texture whose KTX2 file breaks a rule **stays as its
PNG**, is logged with `error!` naming the file, the texture and the rule, and is recorded in the `BasisuFaults`
resource, one `BasisuFault { file, texture, rule, detail }` each. The rules (`BasisuRule`):

| Rule | The texture is refused when |
|---|---|
| `NoTranscodeTarget` | the device supports none of BC, ASTC or ETC2 |
| `SourceNotAnIndex`, `NoSuchImage` | the extension's `source` is not an index, or names no image |
| `ImageNotInBinaryChunk`, `ViewOutsideChunk` | the image is a file, a data URI or in another buffer; or its view runs past the GLB's binary chunk |
| `NotKtx2Mime`, `NotAKtx2File` | the media type is not `image/ktx2`; the bytes are not a KTX2 file |
| `NotUastc` | the file is ETC1S or raw, has a Vulkan format, or is BasisLZ supercompressed |
| `NotTwoDimensional` | it is an array, a cube map or a volume |
| `SideNotMultipleOfFour` | a side is not a multiple of the 4 x 4 UASTC block |
| `ChainNotFull` | it has fewer levels than `floor(log2(longest side)) + 1` (or 0, "build them at run time") |
| `LevelSizeWrong` | a level's size is not what that side needs (16 bytes a block) |
| `TransferDisagreesWithSlot` | the file is sRGB in a data slot, or linear in a base colour or emissive slot |
| `TranscodeRefused` | Bevy's transcoder returned an error, or panicked, on a file that passed every rule |

`ChainNotFull` is stricter than the extension, which says a full pyramid "SHOULD" be present when a sampler
minifies: the crate replaces a PNG for its chain, so a file without one is the PNG's problem again.

## Licence

MIT OR Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`.
