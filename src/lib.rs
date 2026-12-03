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
//!
//! # Faults
//!
//! A handler cannot fail a load, so a texture whose KTX2 file breaks a rule of [`BasisuRule`] (not UASTC, not
//! a full mip chain, a side that is not a multiple of 4, a transfer function that disagrees with the material
//! slot, and the rest), or a device with no format to transcode to, **stays as its PNG**. Each one is an
//! `error!` naming the file, the texture and the rule, and one entry in the [`BasisuFaults`] resource:
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_gltf_basisu::BasisuFaults;
//!
//! fn report(faults: Res<BasisuFaults>) {
//!     for fault in faults.all() {
//!         warn!("{} keeps its PNG: {}", fault.file, fault.rule);
//!     }
//! }
//! ```

#![forbid(unsafe_code)]

mod fault;
mod handler;
mod plugin;
mod rules;
mod sampler;

pub use fault::{BasisuFault, BasisuFaults, BasisuRule};
pub use handler::BasisuGltfHandler;
pub use plugin::BasisuPlugin;

/// The extension's name in a glTF's `extensions` objects.
pub const EXTENSION: &str = "KHR_texture_basisu";
