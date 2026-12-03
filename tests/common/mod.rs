//! A headless app that loads glTF files through `GltfPlugin`, with or without this crate's plugin.
//! No GPU is involved: the test sets the formats the renderer would, and images are transcoded on the CPU.

#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

use std::time::{Duration, Instant};

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetApp, AssetPlugin, AssetServer, Assets, Handle, LoadState};
use bevy::gltf::{Gltf, GltfAssetLabel, GltfMaterial, GltfPlugin};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats, Image, ImagePlugin};
use bevy_gltf_basisu::{BasisuFaults, BasisuPlugin};

const WAIT: Duration = Duration::from_secs(60);

/// The folder the fixtures are loaded from.
pub fn assets_dir() -> String {
    format!("{}/tests/assets", env!("CARGO_MANIFEST_DIR"))
}

/// A loaded glTF: its app, the glTF, and the `Texture{n}` handles taken **before** the load finished.
pub struct Loaded {
    pub app: App,
    pub gltf: Handle<Gltf>,
    pub textures: Vec<Handle<Image>>,
}

/// A headless app with `GltfPlugin`, ready to load: `formats` is what the renderer would report; the crate's plugin
/// is added after `GltfPlugin` when `with_plugin` is set.
pub fn app(with_plugin: bool, formats: CompressedImageFormats) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin { file_path: assets_dir(), ..Default::default() },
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
    app
}

pub fn update_until(app: &mut App, what: &str, mut done: impl FnMut(&App) -> bool) {
    let started = Instant::now();
    while !done(app) {
        app.update();
        assert!(started.elapsed() < WAIT, "{what} did not load in {WAIT:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Loads `path` (under `tests/assets`) once, and then takes the handles of its `textures` textures by label.
/// The glTF is read by the loader exactly once.
pub fn load(path: &str, textures: usize, with_plugin: bool, formats: CompressedImageFormats) -> Loaded {
    let mut app = app(with_plugin, formats);
    let server = app.world().resource::<AssetServer>().clone();
    let gltf: Handle<Gltf> = server.load(path.to_owned());
    update_until(&mut app, path, |_| matches!(server.load_state(&gltf), LoadState::Loaded));
    let textures = labelled(&server, path, textures);
    update_until(&mut app, path, |_| {
        textures.iter().all(|t| matches!(server.load_state(t), LoadState::Loaded))
    });
    Loaded { app, gltf, textures }
}

/// Loads `path` with the handles of its textures taken by label **before** the load: they must resolve to the
/// replaced images when it finishes.
pub fn load_labelled_first(
    path: &str,
    textures: usize,
    with_plugin: bool,
    formats: CompressedImageFormats,
) -> Loaded {
    let mut app = app(with_plugin, formats);
    let server = app.world().resource::<AssetServer>().clone();
    let textures = labelled(&server, path, textures);
    let gltf: Handle<Gltf> = server.load(path.to_owned());
    update_until(&mut app, path, |_| {
        matches!(server.load_state(&gltf), LoadState::Loaded)
            && textures.iter().all(|t| matches!(server.load_state(t), LoadState::Loaded))
    });
    Loaded { app, gltf, textures }
}

fn labelled(server: &AssetServer, path: &str, textures: usize) -> Vec<Handle<Image>> {
    (0..textures).map(|n| server.load(GltfAssetLabel::Texture(n).from_asset(path.to_owned()))).collect()
}

impl Loaded {
    pub fn image(&self, texture: &Handle<Image>) -> &Image {
        self.app.world().resource::<Assets<Image>>().get(texture).expect("the texture is loaded")
    }

    pub fn materials(&self) -> Vec<&GltfMaterial> {
        let gltf = self.app.world().resource::<Assets<Gltf>>().get(&self.gltf).expect("the glTF is loaded");
        let materials = self.app.world().resource::<Assets<GltfMaterial>>();
        gltf.materials
            .iter()
            .map(|material| materials.get(material).expect("the material is loaded"))
            .collect()
    }

    pub fn faults(&self) -> BasisuFaults {
        self.app.world().resource::<BasisuFaults>().clone()
    }
}

/// `Bc7`, `Astc` or `Etc2`, from a transcoded image's format; the format's own name for anything else.
pub fn family(image: &Image) -> String {
    let name = format!("{:?}", image.texture_descriptor.format);
    ["Bc7", "Astc", "Etc2"].into_iter().find(|family| name.starts_with(family)).unwrap_or(&name).to_owned()
}
