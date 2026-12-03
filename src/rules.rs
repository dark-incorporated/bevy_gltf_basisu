//! The refusal rules, one function each. A function returns the rule and what it found, or lets the texture on.
//!
//! The order the handler calls them in is the order a file is looked at: where the image is, then what the
//! file is, then what it says about itself, then whether the material that uses it agrees.

use bevy::gltf::gltf::{self, buffer, image};
use bevy::image::CompressedImageFormats;
use ktx2::{ColorModel, Header, Reader, SupercompressionScheme, TransferFunction};

use crate::fault::BasisuRule;

/// A rule that held against the texture, and what was found.
pub(crate) struct Refusal {
    pub(crate) rule: BasisuRule,
    pub(crate) detail: String,
}

pub(crate) fn refuse(rule: BasisuRule, detail: impl Into<String>) -> Refusal {
    Refusal { rule, detail: detail.into() }
}

/// The media type the extension requires of its images.
pub(crate) const KTX2_MIME_TYPE: &str = "image/ktx2";

/// The side of a UASTC block, in texels.
const BLOCK_PX: u32 = 4;

/// The bytes of one UASTC block, which is also the bytes of the BC7, ASTC 4 x 4 and ETC2 RGBA block it becomes.
const BLOCK_BYTES: u64 = 16;

/// The formats a UASTC KTX2 file can be transcoded to. A device with none of them has no target, and
/// Bevy's transcoder then sizes its slices by the wrong format and panics, so no file is handed to it.
const TRANSCODE_TARGETS: CompressedImageFormats =
    CompressedImageFormats::BC.union(CompressedImageFormats::ASTC_LDR).union(CompressedImageFormats::ETC2);

/// How a material uses a texture, which decides the transfer function its file must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// Base colour and emissive: colour data, sRGB.
    Colour,
    /// Normal, metallic-roughness and occlusion: data, linear.
    Data,
}

impl Slot {
    const fn transfer(self) -> TransferFunction {
        match self {
            Self::Colour => TransferFunction::SRGB,
            Self::Data => TransferFunction::Linear,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Colour => "colour (base colour or emissive)",
            Self::Data => "data (normal, metallic-roughness or occlusion)",
        }
    }
}

pub(crate) fn check_transcode_target(formats: CompressedImageFormats) -> Result<(), Refusal> {
    if formats.intersects(TRANSCODE_TARGETS) {
        return Ok(());
    }
    Err(refuse(
        BasisuRule::NoTranscodeTarget,
        "the device supports none of BC, ASTC or ETC2, which a UASTC file transcodes to",
    ))
}

pub(crate) fn check_source_is_an_index(extension: &gltf::json::Value) -> Result<usize, Refusal> {
    extension
        .get("source")
        .and_then(gltf::json::Value::as_u64)
        .and_then(|source| usize::try_from(source).ok())
        .ok_or_else(|| {
            refuse(BasisuRule::SourceNotAnIndex, format!("`source` is {:?}", extension.get("source")))
        })
}

pub(crate) fn check_image_exists<'a>(
    gltf: &'a gltf::Gltf,
    source: usize,
) -> Result<image::Image<'a>, Refusal> {
    let count = gltf.document.images().count();
    gltf.document.images().nth(source).ok_or_else(|| {
        refuse(BasisuRule::NoSuchImage, format!("`source` is {source}; the glTF has {count} images"))
    })
}

/// The image's buffer view and media type, if it is a view into the GLB's binary chunk.
pub(crate) fn check_image_in_binary_chunk<'a>(
    image: &image::Image<'a>,
    source: usize,
) -> Result<(buffer::View<'a>, &'a str), Refusal> {
    let image::Source::View { view, mime_type } = image.source() else {
        return Err(refuse(
            BasisuRule::ImageNotInBinaryChunk,
            format!("image {source} is a file or a data URI, not a buffer view"),
        ));
    };
    if !matches!(view.buffer().source(), buffer::Source::Bin) {
        return Err(refuse(
            BasisuRule::ImageNotInBinaryChunk,
            format!("image {source}'s buffer {} is not the GLB's binary chunk", view.buffer().index()),
        ));
    }
    Ok((view, mime_type))
}

pub(crate) fn check_mime_type(mime_type: &str, source: usize) -> Result<(), Refusal> {
    if mime_type == KTX2_MIME_TYPE {
        return Ok(());
    }
    Err(refuse(BasisuRule::NotKtx2Mime, format!("image {source}'s media type is `{mime_type}`")))
}

pub(crate) fn check_view_inside_chunk<'a>(
    gltf: &'a gltf::Gltf,
    view: &buffer::View<'_>,
    source: usize,
) -> Result<&'a [u8], Refusal> {
    let blob_length = gltf.blob.as_deref().map_or(0, <[u8]>::len);
    view.offset()
        .checked_add(view.length())
        .and_then(|end| gltf.blob.as_deref()?.get(view.offset()..end))
        .ok_or_else(|| {
            refuse(
                BasisuRule::ViewOutsideChunk,
                format!(
                    "image {source}'s view is bytes {} for {}; the binary chunk has {blob_length}",
                    view.offset(),
                    view.length()
                ),
            )
        })
}

pub(crate) fn check_is_a_ktx2_file(bytes: &[u8]) -> Result<Reader<&[u8]>, Refusal> {
    Reader::new(bytes).map_err(|why| refuse(BasisuRule::NotAKtx2File, why.to_string()))
}

pub(crate) fn check_is_uastc(reader: &Reader<&[u8]>) -> Result<(), Refusal> {
    let header = reader.header();
    if let Some(format) = header.format {
        return Err(refuse(
            BasisuRule::NotUastc,
            format!("it has the Vulkan format {format:?}, not undefined"),
        ));
    }
    let model = reader.color_model();
    if model != Some(ColorModel::UASTC) {
        return Err(refuse(BasisuRule::NotUastc, format!("its colour model is {model:?}, not UASTC")));
    }
    if !matches!(header.supercompression_scheme, None | Some(SupercompressionScheme::Zstandard)) {
        return Err(refuse(
            BasisuRule::NotUastc,
            format!(
                "its supercompression is {:?}; UASTC allows none or Zstandard",
                header.supercompression_scheme
            ),
        ));
    }
    Ok(())
}

pub(crate) fn check_is_two_dimensional(header: &Header) -> Result<(), Refusal> {
    if header.pixel_depth == 0 && header.layer_count == 0 && header.face_count == 1 {
        return Ok(());
    }
    Err(refuse(
        BasisuRule::NotTwoDimensional,
        format!(
            "it has depth {}, {} layers and {} faces; a plain 2D image has 0, 0 and 1",
            header.pixel_depth, header.layer_count, header.face_count
        ),
    ))
}

pub(crate) fn check_side_is_a_multiple_of_four(header: &Header) -> Result<(), Refusal> {
    if header.pixel_width.is_multiple_of(BLOCK_PX) && header.pixel_height.is_multiple_of(BLOCK_PX) {
        return Ok(());
    }
    Err(refuse(
        BasisuRule::SideNotMultipleOfFour,
        format!(
            "it is {} x {}; each side must be a multiple of {BLOCK_PX}",
            header.pixel_width, header.pixel_height
        ),
    ))
}

pub(crate) fn check_chain_is_full(header: &Header) -> Result<(), Refusal> {
    let full = header.pixel_width.max(header.pixel_height).max(1).ilog2() + 1;
    if header.level_count == full {
        return Ok(());
    }
    Err(refuse(
        BasisuRule::ChainNotFull,
        format!(
            "it has {} levels (0 means the application builds them); a full chain from {} x {} has {full}",
            header.level_count, header.pixel_width, header.pixel_height
        ),
    ))
}

/// Each level holds what a 4 x 4 UASTC image of its side needs. Bevy slices the decompressed level by that size,
/// and panics if the level is shorter.
pub(crate) fn check_level_sizes(reader: &Reader<&[u8]>, header: &Header) -> Result<(), Refusal> {
    let zstd = header.supercompression_scheme == Some(SupercompressionScheme::Zstandard);
    for (number, level) in reader.levels().enumerate() {
        let side = |pixels: u32| u64::from((pixels >> number).max(1).div_ceil(BLOCK_PX));
        let expected = side(header.pixel_width) * side(header.pixel_height) * BLOCK_BYTES;
        let (has, what) = if zstd {
            (level.uncompressed_byte_length, "decompresses to")
        } else {
            (level.data.len() as u64, "holds")
        };
        if has != expected {
            return Err(refuse(
                BasisuRule::LevelSizeWrong,
                format!("level {number} {what} {has} bytes; a UASTC level of that side needs {expected}"),
            ));
        }
    }
    Ok(())
}

/// How the glTF's materials use texture `index`.
pub(crate) fn slots_of(gltf: &gltf::Gltf, index: usize) -> Vec<Slot> {
    let mut slots = Vec::new();
    for material in gltf.document.materials() {
        let pbr = material.pbr_metallic_roughness();
        let uses = [
            (pbr.base_color_texture().map(|info| info.texture().index()), Slot::Colour),
            (material.emissive_texture().map(|info| info.texture().index()), Slot::Colour),
            (pbr.metallic_roughness_texture().map(|info| info.texture().index()), Slot::Data),
            (material.normal_texture().map(|info| info.texture().index()), Slot::Data),
            (material.occlusion_texture().map(|info| info.texture().index()), Slot::Data),
        ];
        slots.extend(uses.into_iter().filter(|(texture, _)| *texture == Some(index)).map(|(_, slot)| slot));
    }
    slots
}

/// Whether the file is sRGB, once it agrees with every slot that uses it. A texture no material uses has no
/// slot to disagree with, and is what its file says.
pub(crate) fn check_transfer_against_slots(reader: &Reader<&[u8]>, slots: &[Slot]) -> Result<bool, Refusal> {
    let transfer = reader.transfer_function();
    for slot in slots {
        if transfer != Some(slot.transfer()) {
            return Err(refuse(
                BasisuRule::TransferDisagreesWithSlot,
                format!(
                    "its transfer function is {transfer:?}; the {} slot needs {:?}",
                    slot.name(),
                    slot.transfer()
                ),
            ));
        }
    }
    Ok(transfer == Some(TransferFunction::SRGB))
}
