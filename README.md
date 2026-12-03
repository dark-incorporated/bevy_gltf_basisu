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

**Not yet:** the refusal rules for a KTX2 file that breaks the extension, and a record of them (a texture that
cannot be read stays as its PNG and is logged with `error!`).

## Licence

MIT OR Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`.
