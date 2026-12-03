# Changelog

All notable changes to this crate are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **`KHR_texture_basisu` for Bevy 0.20.** `BasisuPlugin` registers a glTF extension handler (`BasisuGltfHandler`) that reads each texture's KTX2 file from the GLB's binary chunk, transcodes it to BC7, ASTC or ETC2 with its whole mip chain, and replaces the PNG-decoded image under the same handle. Whether an image is sRGB is what the KTX2 file says; the sampler is the one Bevy builds for the PNG.
- **`tests/load.rs`:** a finished GLB written by `Ladvien/golem_mcp`'s `dress_character` (five textures, 9 to 11 levels, pinned by its sha256) loaded on a headless app with and without the plugin.
