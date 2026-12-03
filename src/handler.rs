//! The glTF extension handler: reads each texture's KTX2 file and swaps it in for the PNG's image.

use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex, PoisonError};

use bevy::asset::{Handle, LoadContext};
use bevy::gltf::extensions::{ErasedGltfExtensionHandler, GltfExtensionHandler};
use bevy::gltf::{GltfAssetLabel, GltfLoaderSettings, GltfMaterial, gltf};
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy::log::error;

use crate::EXTENSION;
use crate::fault::{BasisuFault, BasisuFaults, BasisuRule};
use crate::rules::{self, Refusal, refuse};
use crate::sampler::texture_sampler;

/// Reads the `KHR_texture_basisu` textures of every glTF the loader reads.
///
/// [`BasisuPlugin`](crate::BasisuPlugin) registers it. The loader clones it for each load, so what it holds
/// between the two hooks belongs to one glTF.
///
/// 1. [`on_root`](GltfExtensionHandler::on_root): every texture with the extension has its KTX2 file checked
///    against the rules of [`BasisuRule`], read from the GLB's binary chunk and transcoded to the device's
///    format. The sampler is the one Bevy builds for the PNG; whether the image is sRGB is what the KTX2
///    file itself says, which the rules have already held to the material slot that uses it.
/// 2. The first [`on_material`](GltfExtensionHandler::on_material): each image is added under its texture's
///    label (`Texture{n}`). Bevy added the PNG-decoded image under that label just before, and a second
///    asset under a label replaces the first and **keeps its handle**.
///
/// A texture that breaks a rule stays as its PNG: the handler cannot fail a load, so the refusal is recorded in
/// [`BasisuFaults`] and logged with `error!`, naming the file, the texture and the rule.
#[derive(Clone)]
pub struct BasisuGltfHandler {
    formats: CompressedImageFormats,
    default_sampler: Arc<Mutex<ImageSamplerDescriptor>>,
    faults: BasisuFaults,
    /// The images read by `on_root`, by texture index, until `on_material` hands them to the loader.
    decoded: BTreeMap<usize, Image>,
    replaced: bool,
}

impl BasisuGltfHandler {
    pub(crate) fn new(
        formats: CompressedImageFormats,
        default_sampler: Arc<Mutex<ImageSamplerDescriptor>>,
        faults: BasisuFaults,
    ) -> Self {
        Self { formats, default_sampler, faults, decoded: BTreeMap::new(), replaced: false }
    }

    /// The image of one texture, or the first rule it breaks.
    fn decode(
        &self,
        gltf: &gltf::Gltf,
        texture: &gltf::Texture<'_>,
        extension: &gltf::json::Value,
        settings: &GltfLoaderSettings,
        default_sampler: &ImageSamplerDescriptor,
    ) -> Result<Image, Refusal> {
        rules::check_transcode_target(self.formats)?;
        let source = rules::check_source_is_an_index(extension)?;
        let image = rules::check_image_exists(gltf, source)?;
        let (view, mime_type) = rules::check_image_in_binary_chunk(&image, source)?;
        rules::check_mime_type(mime_type, source)?;
        let bytes = rules::check_view_inside_chunk(gltf, &view, source)?;
        let reader = rules::check_is_a_ktx2_file(bytes)?;
        let header = reader.header();
        rules::check_is_uastc(&reader)?;
        rules::check_is_two_dimensional(&header)?;
        rules::check_side_is_a_multiple_of_four(&header)?;
        rules::check_chain_is_full(&header)?;
        rules::check_level_sizes(&reader, &header)?;
        let is_srgb = rules::check_transfer_against_slots(&reader, &rules::slots_of(gltf, texture.index()))?;
        let sampler = texture_sampler(texture, default_sampler, settings.override_sampler);
        // Bevy's transcoder can panic on a payload that passes every rule (its slices are sized by the header, not by
        // what a Zstandard frame decodes to), and Bevy ends a loader that panics with `Failed(AssetLoaderPanic)`: the
        // whole glTF, not just this texture, would not load. A refusal that is recorded keeps the PNG.
        let transcoded = panic::catch_unwind(AssertUnwindSafe(|| {
            Image::from_buffer(
                bytes,
                ImageType::MimeType(mime_type),
                self.formats,
                is_srgb,
                ImageSampler::Descriptor(sampler),
                settings.load_materials,
            )
        }));
        match transcoded {
            Ok(Ok(image)) => Ok(image),
            Ok(Err(why)) => Err(refuse(BasisuRule::TranscodeRefused, why.to_string())),
            Err(payload) => Err(refuse(
                BasisuRule::TranscodeRefused,
                format!("the transcoder panicked: {}", panic_message(payload.as_ref())),
            )),
        }
    }
}

impl GltfExtensionHandler for BasisuGltfHandler {
    fn dyn_clone(&self) -> Box<dyn ErasedGltfExtensionHandler> {
        Box::new(self.clone())
    }

    fn on_root(
        &mut self,
        load_context: &mut LoadContext<'_>,
        gltf: &gltf::Gltf,
        settings: &GltfLoaderSettings,
    ) {
        self.decoded.clear();
        self.replaced = false;
        let default_sampler = match settings.default_sampler.as_ref() {
            Some(sampler) => sampler.clone(),
            None => self.default_sampler.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        };
        let file = load_context.path().to_string();
        let mut refused = Vec::new();
        for texture in gltf.document.textures() {
            let Some(extension) = texture.extension_value(EXTENSION) else { continue };
            match self.decode(gltf, &texture, extension, settings, &default_sampler) {
                Ok(image) => {
                    self.decoded.insert(texture.index(), image);
                }
                Err(Refusal { rule, detail }) => {
                    let fault = BasisuFault { file: file.clone(), texture: texture.index(), rule, detail };
                    error!("{fault}");
                    refused.push(fault);
                }
            }
        }
        self.faults.replace(&file, refused);
    }

    fn on_material(
        &mut self,
        load_context: &mut LoadContext<'_>,
        _gltf_material: &gltf::Material,
        _material_handle: Handle<GltfMaterial>,
        _material: &GltfMaterial,
        _material_label: &str,
    ) {
        // The loader added every PNG-decoded texture before it reaches the first material.
        if self.replaced {
            return;
        }
        self.replaced = true;
        for (index, image) in std::mem::take(&mut self.decoded) {
            load_context.add_labeled_asset(GltfAssetLabel::Texture(index).to_string(), image);
        }
    }
}

/// The text of a panic payload: Rust's own panics carry a `&str` or a `String`.
fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}
