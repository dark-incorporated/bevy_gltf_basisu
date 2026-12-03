//! The sampler Bevy's loader builds for a texture, rebuilt, because `bevy_gltf` keeps its own private.

use bevy::gltf::gltf;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor};
use gltf::texture::{MagFilter, MinFilter, WrappingMode};

/// The sampler `bevy_gltf` builds for `texture`: the wrap modes always come from the glTF; the filters do
/// too, unless the default sampler asks for anisotropic filtering (which needs trilinear, so Bevy leaves
/// the filters alone) or `override_sampler` is set (then the default is used whole).
pub(crate) fn texture_sampler(
    texture: &gltf::Texture<'_>,
    default_sampler: &ImageSamplerDescriptor,
    override_sampler: bool,
) -> ImageSamplerDescriptor {
    let mut sampler = default_sampler.clone();
    if override_sampler {
        return sampler;
    }
    let source = texture.sampler();
    sampler.address_mode_u = address_mode(source.wrap_s());
    sampler.address_mode_v = address_mode(source.wrap_t());
    if sampler.anisotropy_clamp == 1 {
        if let Some(mag) = source.mag_filter() {
            sampler.mag_filter = match mag {
                MagFilter::Nearest => ImageFilterMode::Nearest,
                MagFilter::Linear => ImageFilterMode::Linear,
            };
        }
        if let Some(min) = source.min_filter() {
            sampler.min_filter = match min {
                MinFilter::Nearest | MinFilter::NearestMipmapNearest | MinFilter::NearestMipmapLinear => {
                    ImageFilterMode::Nearest
                }
                MinFilter::Linear | MinFilter::LinearMipmapNearest | MinFilter::LinearMipmapLinear => {
                    ImageFilterMode::Linear
                }
            };
            sampler.mipmap_filter = match min {
                MinFilter::Nearest
                | MinFilter::Linear
                | MinFilter::NearestMipmapNearest
                | MinFilter::LinearMipmapNearest => ImageFilterMode::Nearest,
                MinFilter::NearestMipmapLinear | MinFilter::LinearMipmapLinear => ImageFilterMode::Linear,
            };
        }
    }
    sampler
}

fn address_mode(mode: WrappingMode) -> ImageAddressMode {
    match mode {
        WrappingMode::ClampToEdge => ImageAddressMode::ClampToEdge,
        WrappingMode::Repeat => ImageAddressMode::Repeat,
        WrappingMode::MirroredRepeat => ImageAddressMode::MirrorRepeat,
    }
}
