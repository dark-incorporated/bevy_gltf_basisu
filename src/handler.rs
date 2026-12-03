//! The glTF extension handler: reads each texture's KTX2 file and swaps it in for the PNG's image.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::asset::{Handle, LoadContext};
use bevy::gltf::extensions::{ErasedGltfExtensionHandler, GltfExtensionHandler};
use bevy::gltf::{GltfAssetLabel, GltfLoaderSettings, GltfMaterial, gltf};
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy::log::error;

use crate::EXTENSION;
use crate::sampler::texture_sampler;

/// The media type the extension requires of its images.
const KTX2_MIME_TYPE: &str = "image/ktx2";

/// The formats a UASTC KTX2 file can be transcoded to. A device with none of them has no target, and
/// Bevy's transcoder then sizes its slices by the wrong format and panics, so no file is handed to it.
const TRANSCODE_TARGETS: CompressedImageFormats =
    CompressedImageFormats::BC.union(CompressedImageFormats::ASTC_LDR).union(CompressedImageFormats::ETC2);

/// Reads the `KHR_texture_basisu` textures of every glTF the loader reads.
///
/// [`BasisuPlugin`](crate::BasisuPlugin) registers it. The loader clones it for each load, so what it holds
/// between the two hooks belongs to one glTF.
///
/// 1. [`on_root`](GltfExtensionHandler::on_root): every texture with the extension has its KTX2 file read
///    from the GLB's binary chunk and transcoded to the device's format. The sampler is the one Bevy builds
///    for the PNG; whether the image is sRGB is what the KTX2 file itself says.
/// 2. The first [`on_material`](GltfExtensionHandler::on_material): each image is added under its texture's
///    label (`Texture{n}`). Bevy added the PNG-decoded image under that label just before, and a second
///    asset under a label replaces the first and **keeps its handle**.
///
/// A texture it cannot read stays as its PNG, and the reason is logged with `error!`, naming the file, the
/// texture and the rule.
#[derive(Clone)]
pub struct BasisuGltfHandler {
    formats: CompressedImageFormats,
    default_sampler: Arc<Mutex<ImageSamplerDescriptor>>,
    /// The images read by `on_root`, by texture index, until `on_material` hands them to the loader.
    decoded: BTreeMap<usize, Image>,
    replaced: bool,
}

impl BasisuGltfHandler {
    pub(crate) fn new(
        formats: CompressedImageFormats,
        default_sampler: Arc<Mutex<ImageSamplerDescriptor>>,
    ) -> Self {
        Self { formats, default_sampler, decoded: BTreeMap::new(), replaced: false }
    }
}

/// Why a texture's KTX2 file was not read. The texture keeps its PNG.
#[derive(Debug)]
enum Problem {
    /// The device can sample none of BC, ASTC or ETC2.
    NoTranscodeTarget,
    /// The extension's `source` is missing or is not an index.
    SourceNotAnIndex,
    /// `source` names no image.
    NoSuchImage(usize),
    /// The image is a file or a data URI; the crate reads images from the GLB's binary chunk.
    ImageNotInBinaryChunk(usize),
    /// The image's media type is not `image/ktx2`.
    NotKtx2(String),
    /// The image's buffer is not the GLB's binary chunk, or the view runs past it.
    ViewOutsideChunk(usize),
    /// The file is not a KTX2 file.
    Header(String),
    /// Bevy's transcoder refused the file.
    Transcode(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTranscodeTarget => {
                write!(f, "the device supports none of BC, ASTC or ETC2, which a UASTC file transcodes to")
            }
            Self::SourceNotAnIndex => write!(f, "the {EXTENSION} extension has no `source` index"),
            Self::NoSuchImage(source) => write!(f, "`source` {source} names no image"),
            Self::ImageNotInBinaryChunk(source) => {
                write!(f, "image {source} is a file or a data URI, not a view into the GLB's binary chunk")
            }
            Self::NotKtx2(mime) => write!(f, "the image's media type is `{mime}`, not `{KTX2_MIME_TYPE}`"),
            Self::ViewOutsideChunk(source) => {
                write!(f, "image {source}'s buffer view is not inside the GLB's binary chunk")
            }
            Self::Header(why) => write!(f, "not a KTX2 file: {why}"),
            Self::Transcode(why) => write!(f, "the transcoder refused it: {why}"),
        }
    }
}

impl BasisuGltfHandler {
    fn decode(
        &self,
        gltf: &gltf::Gltf,
        texture: &gltf::Texture<'_>,
        extension: &gltf::json::Value,
        settings: &GltfLoaderSettings,
        default_sampler: &ImageSamplerDescriptor,
    ) -> Result<Image, Problem> {
        if !self.formats.intersects(TRANSCODE_TARGETS) {
            return Err(Problem::NoTranscodeTarget);
        }
        let source = extension
            .get("source")
            .and_then(gltf::json::Value::as_u64)
            .and_then(|source| usize::try_from(source).ok())
            .ok_or(Problem::SourceNotAnIndex)?;
        let image = gltf.document.images().nth(source).ok_or(Problem::NoSuchImage(source))?;
        let gltf::image::Source::View { view, mime_type } = image.source() else {
            return Err(Problem::ImageNotInBinaryChunk(source));
        };
        if mime_type != KTX2_MIME_TYPE {
            return Err(Problem::NotKtx2(mime_type.to_owned()));
        }
        let bytes = view_bytes(gltf, &view).ok_or(Problem::ViewOutsideChunk(source))?;
        // The extension makes the file's transfer function mandatory: sRGB for colour, linear for data.
        let is_srgb = transfer_is_srgb(bytes)?;
        let sampler = texture_sampler(texture, default_sampler, settings.override_sampler);
        Image::from_buffer(
            bytes,
            ImageType::MimeType(mime_type),
            self.formats,
            is_srgb,
            ImageSampler::Descriptor(sampler),
            settings.load_materials,
        )
        .map_err(|why| Problem::Transcode(why.to_string()))
    }
}

/// The bytes of a buffer view inside the GLB's binary chunk.
fn view_bytes<'a>(gltf: &'a gltf::Gltf, view: &gltf::buffer::View<'_>) -> Option<&'a [u8]> {
    if !matches!(view.buffer().source(), gltf::buffer::Source::Bin) {
        return None;
    }
    let blob = gltf.blob.as_deref()?;
    blob.get(view.offset()..view.offset().checked_add(view.length())?)
}

fn transfer_is_srgb(bytes: &[u8]) -> Result<bool, Problem> {
    let reader = ktx2::Reader::new(bytes).map_err(|why| Problem::Header(why.to_string()))?;
    Ok(reader.transfer_function() == Some(ktx2::TransferFunction::SRGB))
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
        for texture in gltf.document.textures() {
            let Some(extension) = texture.extension_value(EXTENSION) else { continue };
            match self.decode(gltf, &texture, extension, settings, &default_sampler) {
                Ok(image) => {
                    self.decoded.insert(texture.index(), image);
                }
                Err(problem) => {
                    error!("{}: texture {} keeps its PNG: {problem}", load_context.path(), texture.index())
                }
            }
        }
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
