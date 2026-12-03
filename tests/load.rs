//! The crate on a headless app: a finished GLB from `Ladvien/golem_mcp`'s `dress_character` is loaded with and
//! without the plugin. No GPU is involved: the test sets the formats the renderer would, and the images are
//! transcoded on the CPU.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp, AssetPlugin, AssetServer, Assets, Handle, LoadState};
use bevy::gltf::{Gltf, GltfAssetLabel, GltfMaterial, GltfPlugin};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats, Image, ImagePlugin};
use bevy_gltf_basisu::{BasisuPlugin, EXTENSION};
use sha2::{Digest, Sha256};

const FIXTURE: &str = "outfit.glb";
/// The file `golem_mcp`'s `dress_character` wrote; `tests/assets/outfit.provenance.txt` says how.
const FIXTURE_SHA256: &str = "4692ae052f218dab64864763bce8de034bec92933a802dad147762bc55efbe14";
const FIXTURE_BYTES: usize = 1_893_972;
/// What the fixture's five textures are, in glTF order: (side in pixels, mip levels, sRGB). Two of them are
/// the colour atlases (916² is not a power of two); the rest are the normal, metallic-roughness and
/// occlusion textures, which are linear.
const TEXTURES: [(u32, u32, bool); 5] =
    [(256, 9, false), (916, 10, true), (916, 10, false), (1336, 11, true), (256, 9, false)];
const WAIT: Duration = Duration::from_secs(60);

fn fixture_path() -> String {
    format!("{}/tests/assets/{FIXTURE}", env!("CARGO_MANIFEST_DIR"))
}

fn fixture_bytes() -> Vec<u8> {
    std::fs::read(fixture_path()).unwrap_or_else(|why| panic!("{}: {why}", fixture_path()))
}

/// The KTX2 header of each texture's extension image: (width, height, levels, sRGB), read from the file
/// itself, not from the loader.
fn ktx2_headers() -> Vec<(u32, u32, u32, bool)> {
    let bytes = fixture_bytes();
    let gltf = bevy::gltf::gltf::Gltf::from_slice_without_validation(&bytes).expect("the fixture is a GLB");
    let blob = gltf.blob.as_deref().expect("the fixture has a binary chunk");
    gltf.document
        .textures()
        .map(|texture| {
            let source =
                texture.extension_value(EXTENSION).expect("every texture has the extension")["source"]
                    .as_u64()
                    .expect("source is an index") as usize;
            let image = gltf.document.images().nth(source).expect("source names an image");
            let bevy::gltf::gltf::image::Source::View { view, mime_type } = image.source() else {
                panic!("image {source} is not a view")
            };
            assert_eq!(mime_type, "image/ktx2");
            let reader =
                ktx2::Reader::new(&blob[view.offset()..view.offset() + view.length()]).expect("a KTX2 file");
            let header = reader.header();
            (
                header.pixel_width,
                header.pixel_height,
                header.level_count,
                reader.transfer_function() == Some(ktx2::TransferFunction::SRGB),
            )
        })
        .collect()
}

/// A headless app with `GltfPlugin`, loaded with the fixture: `formats` is what the renderer would report, and
/// the crate's plugin is added after it when `with_plugin` is set.
struct Loaded {
    app: App,
    gltf: Handle<Gltf>,
    /// The handles taken by label *before* the glTF loaded.
    textures: Vec<Handle<Image>>,
}

fn load(with_plugin: bool, formats: CompressedImageFormats) -> Loaded {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: format!("{}/tests/assets", env!("CARGO_MANIFEST_DIR")),
            ..Default::default()
        },
        ImagePlugin::default(),
        GltfPlugin::default(),
    ));
    // The scene types a GLB load names.
    app.init_asset::<bevy::mesh::Mesh>().init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
    app.add_plugins(bevy::world_serialization::WorldSerializationPlugin);
    app.insert_resource(CompressedImageFormatSupport(formats));
    if with_plugin {
        app.add_plugins(BasisuPlugin);
    }
    app.finish();
    app.cleanup();
    let server = app.world().resource::<AssetServer>().clone();
    let textures: Vec<Handle<Image>> =
        (0..TEXTURES.len()).map(|n| server.load(GltfAssetLabel::Texture(n).from_asset(FIXTURE))).collect();
    let gltf: Handle<Gltf> = server.load(FIXTURE);
    let started = Instant::now();
    loop {
        app.update();
        let loaded = matches!(server.load_state(&gltf), LoadState::Loaded)
            && textures.iter().all(|texture| matches!(server.load_state(texture), LoadState::Loaded));
        if loaded {
            break;
        }
        assert!(started.elapsed() < WAIT, "the fixture did not load in {WAIT:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
    Loaded { app, gltf, textures }
}

impl Loaded {
    fn image(&self, texture: &Handle<Image>) -> &Image {
        self.app.world().resource::<Assets<Image>>().get(texture).expect("the texture is loaded")
    }

    fn materials(&self) -> Vec<&GltfMaterial> {
        let gltf = self.app.world().resource::<Assets<Gltf>>().get(&self.gltf).expect("the glTF is loaded");
        let materials = self.app.world().resource::<Assets<GltfMaterial>>();
        gltf.materials
            .iter()
            .map(|material| materials.get(material).expect("the material is loaded"))
            .collect()
    }
}

/// `BC`, `ASTC` or `ETC2`, from a transcoded image's format.
fn family(image: &Image) -> String {
    let name = format!("{:?}", image.texture_descriptor.format);
    ["Bc7", "Astc", "Etc2"].into_iter().find(|family| name.starts_with(family)).unwrap_or(&name).to_owned()
}

#[test]
fn the_fixture_is_the_file_golem_wrote() {
    let bytes = fixture_bytes();
    assert_eq!(bytes.len(), FIXTURE_BYTES);
    let digest: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(digest, FIXTURE_SHA256);
    let headers = ktx2_headers();
    let table: Vec<_> = headers.iter().map(|&(w, h, levels, srgb)| (w, levels, srgb, w == h)).collect();
    let expected: Vec<_> = TEXTURES.iter().map(|&(side, levels, srgb)| (side, levels, srgb, true)).collect();
    assert_eq!(table, expected);
}

/// Why the crate exists: Bevy's loader gives the PNG one mip level.
#[test]
fn stock_loader_has_one_mip() {
    let loaded = load(false, CompressedImageFormats::BC);
    for (n, texture) in loaded.textures.iter().enumerate() {
        let image = loaded.image(texture);
        assert_eq!(image.texture_descriptor.mip_level_count, 1, "texture {n}");
        assert_eq!(image.width(), TEXTURES[n].0, "texture {n}");
    }
}

#[test]
fn mip_chain_matches_the_ktx2() {
    let headers = ktx2_headers();
    for (formats, family_name) in [
        (CompressedImageFormats::BC, "Bc7"),
        (CompressedImageFormats::ASTC_LDR, "Astc"),
        (CompressedImageFormats::ETC2, "Etc2"),
    ] {
        let loaded = load(true, formats);
        for (n, texture) in loaded.textures.iter().enumerate() {
            let image = loaded.image(texture);
            let (width, height, levels, _) = headers[n];
            let descriptor = &image.texture_descriptor;
            assert_eq!(descriptor.mip_level_count, levels, "{family_name}: texture {n}");
            assert_eq!(
                descriptor.mip_level_count,
                width.max(height).ilog2() + 1,
                "{family_name}: texture {n}"
            );
            assert_eq!(
                (descriptor.size.width, descriptor.size.height),
                (width, height),
                "{family_name}: texture {n}"
            );
            assert_eq!(family(image), family_name, "texture {n}");
        }
    }
}

#[test]
fn colour_is_srgb_and_data_is_linear() {
    for formats in
        [CompressedImageFormats::BC, CompressedImageFormats::ASTC_LDR, CompressedImageFormats::ETC2]
    {
        let loaded = load(true, formats);
        for (n, texture) in loaded.textures.iter().enumerate() {
            assert_eq!(
                loaded.image(texture).texture_descriptor.format.is_srgb(),
                TEXTURES[n].2,
                "texture {n}"
            );
        }
        // By the slot each texture is used in, not by its position.
        let mut colour_slots = 0;
        for material in loaded.materials() {
            if let Some(base) = &material.base_color_texture {
                assert!(loaded.image(base).texture_descriptor.format.is_srgb(), "base colour");
                colour_slots += 1;
            }
            for data in [
                &material.normal_map_texture,
                &material.metallic_roughness_texture,
                &material.occlusion_texture,
            ]
            .into_iter()
            .flatten()
            {
                assert!(!loaded.image(data).texture_descriptor.format.is_srgb(), "a data texture");
            }
        }
        assert!(colour_slots > 0, "the fixture's materials use a base colour texture");
    }
}

#[test]
fn formats_are_chosen_by_capability() {
    for (formats, family_name) in [
        (CompressedImageFormats::BC, "Bc7"),
        (CompressedImageFormats::ASTC_LDR, "Astc"),
        (CompressedImageFormats::ETC2, "Etc2"),
        // A device with several: BC is Bevy's first choice.
        (CompressedImageFormats::BC | CompressedImageFormats::ETC2, "Bc7"),
    ] {
        let loaded = load(true, formats);
        for (n, texture) in loaded.textures.iter().enumerate() {
            assert_eq!(family(loaded.image(texture)), family_name, "{formats:?}: texture {n}");
        }
    }
}

/// The replacement relies on Bevy's `add_labeled_asset` reusing the handle of the PNG-decoded asset, which
/// the `bevy_asset` source calls accidental. A Bevy bump that changes it fails here.
#[test]
fn the_replacement_keeps_the_handle() {
    let loaded = load(true, CompressedImageFormats::BC);
    // The handles were taken by label before the load finished and resolve to the KTX2 images.
    for (n, texture) in loaded.textures.iter().enumerate() {
        assert_eq!(loaded.image(texture).texture_descriptor.mip_level_count, TEXTURES[n].1, "texture {n}");
    }
    // The handles the materials hold are the same assets, not the PNG-decoded ones.
    let ids: Vec<_> = loaded.textures.iter().map(Handle::id).collect();
    let mut used = 0;
    for material in loaded.materials() {
        for handle in [
            &material.base_color_texture,
            &material.normal_map_texture,
            &material.metallic_roughness_texture,
            &material.occlusion_texture,
        ]
        .into_iter()
        .flatten()
        {
            assert!(ids.contains(&handle.id()), "a material's texture is one of the labelled handles");
            assert!(loaded.image(handle).texture_descriptor.mip_level_count > 1);
            used += 1;
        }
    }
    assert!(used > 0);
}
