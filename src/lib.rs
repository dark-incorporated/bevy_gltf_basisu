//! `bevy_gltf_basisu`: `KHR_texture_basisu` for Bevy's glTF loader.
//!
//! Bevy's glTF loader reads a texture's PNG and gives it **one** mip level. A glTF that also carries the
//! texture as a KTX2 file, listed under the texture's `KHR_texture_basisu` extension, has its whole mip
//! chain in that file. [`BasisuPlugin`] registers a glTF extension handler ([`BasisuGltfHandler`]) that
//! reads those files and swaps them in for the PNG-decoded images, so a garment seen at a distance is
//! sampled from its mip chain instead of aliasing.
//!
//! The swap keeps every handle: a `Handle<Image>` taken from the glTF, from a `GltfMaterial` or by
//! `GltfAssetLabel::Texture(n)` resolves to the KTX2 image once the glTF has loaded.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_gltf_basisu::BasisuPlugin;
//!
//! App::new()
//!     .add_plugins(DefaultPlugins) // `BasisuPlugin` needs the renderer's format support and `GltfPlugin`
//!     .add_plugins(BasisuPlugin)
//!     .run();
//! ```
//!
//! A file whose texture has no `KHR_texture_basisu` extension loads as it always did.

#![forbid(unsafe_code)]

mod handler;
mod plugin;
mod sampler;

pub use handler::BasisuGltfHandler;
pub use plugin::BasisuPlugin;

/// The extension's name in a glTF's `extensions` objects.
pub const EXTENSION: &str = "KHR_texture_basisu";
