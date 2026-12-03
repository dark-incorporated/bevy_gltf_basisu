//! What Bevy does when a game asks for the same glTF more than once, and what the handler records then.
//! The loader's own runs are counted by a second extension handler registered beside this crate's.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::app::{App, Update};
use bevy::asset::{AssetServer, LoadContext, LoadState, UntypedHandle};
use bevy::ecs::system::{Local, Res};
use bevy::gltf::extensions::{ErasedGltfExtensionHandler, GltfExtensionHandler, GltfExtensionHandlers};
use bevy::gltf::{Gltf, GltfLoaderSettings, gltf};
use bevy::image::{CompressedImageFormats, Image};
use bevy::world_serialization::WorldAsset;
use bevy_gltf_basisu::BasisuFaults;

/// A fixture with one refused texture, so that every read of the file would add one fault.
const FILE: &str = "faults/chain_not_full.glb";

/// Counts how many times the loader reads a glTF.
#[derive(Clone)]
struct Reads(Arc<AtomicUsize>);

impl GltfExtensionHandler for Reads {
    fn dyn_clone(&self) -> Box<dyn ErasedGltfExtensionHandler> {
        Box::new(self.clone())
    }

    fn on_root(&mut self, _: &mut LoadContext<'_>, _: &gltf::Gltf, _: &GltfLoaderSettings) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// One asset to ask for: the glTF, or a label of it (a scene).
fn ask(server: &AssetServer, path: &str) -> UntypedHandle {
    if path.contains("#Texture") {
        server.load::<Image>(path.to_owned()).untyped()
    } else if path.contains('#') {
        server.load::<WorldAsset>(path.to_owned()).untyped()
    } else {
        server.load::<Gltf>(path.to_owned()).untyped()
    }
}

/// A system that asks for `path` once, as a game's spawn system does.
fn asks_once(path: &'static str) -> impl FnMut(Res<AssetServer>, Local<Option<UntypedHandle>>) {
    move |server, mut kept| {
        if kept.is_none() {
            *kept = Some(ask(&server, path));
        }
    }
}

/// Runs `frames` (what to ask for in each frame; empty frames let a load finish) and returns how many times the
/// loader read the file, and how many faults the plugin holds at the end.
fn measure(frames: &[&[&str]], systems: bool) -> (usize, usize) {
    let mut app: App = common::app(true, CompressedImageFormats::BC);
    let reads = Arc::new(AtomicUsize::new(0));
    app.world().resource::<GltfExtensionHandlers>().0.write_blocking().push(Box::new(Reads(reads.clone())));
    let server = app.world().resource::<AssetServer>().clone();
    let scene = format!("{FILE}#Scene0");
    if systems {
        // two systems of a game, each asking for the scene in its own first run
        let scene: &'static str = Box::leak(scene.clone().into_boxed_str());
        app.add_systems(Update, (asks_once(scene), asks_once(scene)));
    }
    let mut handles = Vec::new();
    for frame in frames {
        for path in *frame {
            handles.push(ask(&server, path));
        }
        app.update();
    }
    if systems {
        app.update();
        handles.push(ask(&server, &scene)); // the handle that keeps the scene alive for the wait below
    }
    common::update_until(&mut app, "the glTF", |_| {
        !handles.is_empty()
            && handles.iter().all(|handle| matches!(server.load_state(handle.id()), LoadState::Loaded))
    });
    // let a second read, if there is one, finish
    for _ in 0..20 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    (reads.load(Ordering::SeqCst), app.world().resource::<BasisuFaults>().len())
}

/// The `reads` column is Bevy's behaviour, pinned: if a Bevy release deduplicates the two-path cases, this fails,
/// and the README's note on it goes.
#[test]
fn a_game_that_loads_a_gltf_in_the_ways_games_do_has_one_fault_per_refused_texture() {
    let scene = format!("{FILE}#Scene0");
    let scene = scene.as_str();
    let texture = format!("{FILE}#Texture0");
    // (what the game does, (reads of the file by the loader, faults held), reads Bevy is expected to make)
    let patterns: [(&str, (usize, usize), usize); 7] = [
        ("the scene alone", measure(&[&[scene]], false), 1),
        ("the glTF alone", measure(&[&[FILE]], false), 1),
        ("the scene twice in one frame", measure(&[&[scene, scene]], false), 1),
        ("the scene again in the next frame", measure(&[&[scene], &[scene]], false), 1),
        ("two systems asking for the scene", measure(&[&[]], true), 1),
        ("the glTF and its scene in one frame", measure(&[&[FILE, scene]], false), 2),
        ("a scene and a texture of it in one frame", measure(&[&[scene, &texture]], false), 2),
    ];
    for (what, (reads, faults), expected_reads) in patterns {
        eprintln!("{what}: the loader read the file {reads} time(s); {faults} fault(s)");
        assert_eq!(reads, expected_reads, "{what}: how often Bevy's loader reads the file");
        assert_eq!(faults, 1, "{what}: one refused texture is one fault, however often the file was read");
    }
}
