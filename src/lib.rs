#![doc = include_str!("../README.md")]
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
