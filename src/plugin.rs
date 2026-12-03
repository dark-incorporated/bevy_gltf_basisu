//! The plugin that registers the handler.

use bevy::app::{App, Plugin};
use bevy::gltf::DefaultGltfImageSampler;
use bevy::gltf::extensions::GltfExtensionHandlers;
use bevy::image::CompressedImageFormatSupport;
use bevy::log::error;

use crate::fault::BasisuFaults;
use crate::handler::BasisuGltfHandler;

/// Teaches Bevy's glTF loader `KHR_texture_basisu`: registers a [`BasisuGltfHandler`].
///
/// Add it **after** `DefaultPlugins` (or after `GltfPlugin`): it reads, at [`Plugin::finish`], the formats
/// the renderer can sample ([`CompressedImageFormatSupport`], which the renderer sets in its own `finish`)
/// and the glTF loader's default sampler, as `GltfPlugin` does. If either is missing it logs an `error!`
/// and registers nothing, so every texture loads from its PNG.
///
/// It inserts [`BasisuFaults`], where the handler records each texture it leaves as its PNG.
#[derive(Debug, Default, Clone, Copy)]
pub struct BasisuPlugin;

impl Plugin for BasisuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BasisuFaults>();
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let Some(faults) = world.get_resource::<BasisuFaults>().cloned() else {
            error!(
                "BasisuPlugin: no `BasisuFaults`, which its own `build` inserts. KTX2 images are not read."
            );
            return;
        };
        let Some(formats) = world.get_resource::<CompressedImageFormatSupport>().map(|support| support.0)
        else {
            error!(
                "BasisuPlugin: no `CompressedImageFormatSupport`; add it after DefaultPlugins, or insert the resource. \
                 KTX2 images are not read."
            );
            return;
        };
        let Some(default_sampler) = world.get_resource::<DefaultGltfImageSampler>().map(|s| s.get_internal())
        else {
            error!(
                "BasisuPlugin: no `DefaultGltfImageSampler`; add it after GltfPlugin. KTX2 images are not read."
            );
            return;
        };
        let Some(handlers) = world.get_resource::<GltfExtensionHandlers>() else {
            error!(
                "BasisuPlugin: no `GltfExtensionHandlers`; add it after GltfPlugin. KTX2 images are not read."
            );
            return;
        };
        handlers.0.write_blocking().push(Box::new(BasisuGltfHandler::new(formats, default_sampler, faults)));
    }
}
