//! One tiny fixture per refusal rule of the crate, and two that load. `tests/assets/faults/generate.py` writes
//! them (its pins are in `PINS.txt`); this file pins each one's sha256 again, so a regenerated or edited fixture
//! fails here before it is used. A test asserts the rule **by name**: take a rule out of the handler and its
//! fixture loads, or is refused by another rule, and the assertion names the rule that did not hold.

mod common;

use bevy::image::CompressedImageFormats;
use bevy_gltf_basisu::BasisuRule;
use common::{family, load};
use sha2::{Digest, Sha256};

/// (name, bytes, sha256) of every fixture, from `tests/assets/faults/PINS.txt`.
const PINNED: [(&str, usize, &str); 21] = [
    ("chain_not_full", 5016, "2b19d6b0e9109ddbb3427772326fdf567ed5109492386dfdd9166ba01fde2406"),
    ("image_is_a_data_uri", 6500, "71ec47da19c0f83ce3368af059a61b58bd0fb9bcb5dbfe7f9fef352c98b14e57"),
    ("image_is_png_typed", 5160, "2b4030c19002a5f269da131862b17049ab34bd8f4c33f78d2f6e3852f98a16db"),
    ("level_size_wrong", 5164, "f0c8dc4149b540b225100f39ee0203c527481b546c121e1aee3176d91c467541"),
    (
        "linear_file_in_a_colour_slot",
        5164,
        "1d6ee39e4b7bed0535454ef1a4abf512d055946b1912dd7a8e92a013f623d421",
    ),
    ("no_such_image", 5164, "9e39e0c96469509bc1f72ef268522d96b742c3b171d5ec392f22302028bf10d9"),
    ("not_a_ktx2_file", 4364, "3544155ba456fa7c2696e92292bd2713b3a57dd7e74bb6b3cc19b8a5906103af"),
    ("not_two_dimensional", 5164, "02e1fbd650207bae5d6ebab1baf43372ae9432963cc21b36b3f82544c35f04d0"),
    ("not_uastc_basislz", 5164, "3af5ca50c30d1d0dbc954f32a8677e3972e75fb663fcb0600ce6d1257d877c23"),
    ("not_uastc_etc1s", 4912, "edc34228f1d8fbc9931d20df3ce096465733eacd4754f84f7dcde20aa0bdca8e"),
    ("not_uastc_raw_rgb", 8660, "683c33d7cd392cc3c53e0d4749617c68b71f3c12a50d7664ffc04032570e19c1"),
    ("one_of_two_refused", 6184, "b8bccfd005a8e458d58f249eacb17a75501096ec36e0b3466f2088a6e8596b9e"),
    ("payload_decodes_short", 5164, "efe3f1def57e9998e5c5e10d558fc28f4dbb41474028194fb00d02ccccc21e1d"),
    ("payload_is_not_zstd", 5164, "3951dbeab176d4eb4e6021dd36afae01a0b5d56b70363416e4bfc9e6926845eb"),
    ("side_not_a_multiple_of_four", 5832, "b6956a7560a44c0e411e119aa669a3ff4cba7a6c36469b98dd883665a9c717bf"),
    ("source_not_an_index", 5168, "28126cd89902f908d16038b82b578379a7e2ab721bbd021dd5b18ad8256b478b"),
    ("srgb_file_in_a_data_slot", 5136, "23ac67be99c8111d8308fdbb44fee5c775ae7d2990f780a7220c5fb8551da104"),
    ("valid_colour", 5164, "fc073f4da11b963fe18a430e55c21ce0fa980c3c639cf317d59ede5809efcaaa"),
    ("valid_data", 5136, "f2298839c0591e505a7253402b02a01f53866f48d6526d3d6ccf831305391304"),
    ("view_in_another_buffer", 5552, "43150b16bfc5f1713e42b8f7b56cc3bb2978926e667ce86be84e5ee9a125f2bb"),
    ("view_past_the_chunk", 5164, "ecd8641ec33f2f0ef648a781c4667a233fd69ddb38479b5ae73f3aa22ac9859c"),
];

/// Each fixture that must be refused, and the rule that refuses it. The two files that load are refused only on a
/// device with no format (`formats_for`).
const REFUSED: [(&str, BasisuRule); 20] = [
    ("source_not_an_index", BasisuRule::SourceNotAnIndex),
    ("no_such_image", BasisuRule::NoSuchImage),
    ("image_is_a_data_uri", BasisuRule::ImageNotInBinaryChunk),
    ("view_in_another_buffer", BasisuRule::ImageNotInBinaryChunk),
    ("image_is_png_typed", BasisuRule::NotKtx2Mime),
    ("view_past_the_chunk", BasisuRule::ViewOutsideChunk),
    ("not_a_ktx2_file", BasisuRule::NotAKtx2File),
    ("not_uastc_etc1s", BasisuRule::NotUastc),
    ("not_uastc_raw_rgb", BasisuRule::NotUastc),
    ("not_uastc_basislz", BasisuRule::NotUastc),
    ("not_two_dimensional", BasisuRule::NotTwoDimensional),
    ("side_not_a_multiple_of_four", BasisuRule::SideNotMultipleOfFour),
    ("chain_not_full", BasisuRule::ChainNotFull),
    ("srgb_file_in_a_data_slot", BasisuRule::TransferDisagreesWithSlot),
    ("linear_file_in_a_colour_slot", BasisuRule::TransferDisagreesWithSlot),
    ("level_size_wrong", BasisuRule::LevelSizeWrong),
    ("payload_is_not_zstd", BasisuRule::TranscodeRefused),
    ("payload_decodes_short", BasisuRule::TranscodeRefused),
    ("valid_colour", BasisuRule::NoTranscodeTarget),
    ("valid_data", BasisuRule::NoTranscodeTarget),
];

fn path(name: &str) -> String {
    format!("faults/{name}.glb")
}

/// The device a fixture is loaded on: the one the rule needs it to be refused on.
fn formats_for(rule: BasisuRule) -> CompressedImageFormats {
    if rule == BasisuRule::NoTranscodeTarget {
        CompressedImageFormats::NONE
    } else {
        CompressedImageFormats::BC
    }
}

#[test]
fn the_fixtures_are_the_ones_the_generator_wrote() {
    for (name, bytes, sha256) in PINNED {
        let file = format!("{}/{}", common::assets_dir(), path(name));
        let data = std::fs::read(&file).unwrap_or_else(|why| panic!("{file}: {why}"));
        let digest: String = Sha256::digest(&data).iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!((data.len(), digest.as_str()), (bytes, sha256), "{name}");
        assert!(bytes < 50_000, "{name} is {bytes} bytes; a fixture stays under 50 KB");
    }
}

/// The generator's base files are the ones every other fixture breaks in one place, so they must load.
#[test]
fn the_valid_fixtures_load_with_their_chain() {
    for (name, srgb) in [("valid_colour", true), ("valid_data", false)] {
        let loaded = load(&path(name), 1, true, CompressedImageFormats::BC);
        assert!(loaded.faults().is_empty(), "{name}: {:?}", loaded.faults().all());
        let image = loaded.image(&loaded.textures[0]);
        let descriptor = &image.texture_descriptor;
        assert_eq!((descriptor.size.width, descriptor.size.height), (32, 32), "{name}");
        assert_eq!(descriptor.mip_level_count, 6, "{name}: 32, 16, 8, 4, 2, 1");
        assert_eq!((family(image), descriptor.format.is_srgb()), ("Bc7".to_owned(), srgb), "{name}");
    }
}

/// Every refused fixture: the PNG stays at one level, and exactly one fault names the rule.
#[test]
fn each_rule_refuses_its_fixture_by_name() {
    for (name, rule) in REFUSED {
        let loaded = load(&path(name), 1, true, formats_for(rule));
        let faults = loaded.faults().all();
        let got: Vec<_> = faults.iter().map(|fault| (fault.texture, fault.rule)).collect();
        assert_eq!(got, [(0, rule)], "{name} must be refused by {rule}, and only by it; faults: {faults:?}");
        assert_eq!(faults[0].file, path(name), "{name}: {rule}");
        assert!(!faults[0].detail.is_empty(), "{name}: {rule} says what it found");
        let descriptor = &loaded.image(&loaded.textures[0]).texture_descriptor;
        assert_eq!(descriptor.mip_level_count, 1, "{name}: {rule} leaves the PNG");
        assert_eq!((descriptor.size.width, descriptor.size.height), (32, 32), "{name}: the PNG is 32 x 32");
    }
}

/// A texture is refused on its own: its neighbour in the same glTF still gets its chain.
#[test]
fn a_refused_texture_does_not_take_its_neighbour_with_it() {
    let loaded = load(&path("one_of_two_refused"), 2, true, CompressedImageFormats::BC);
    let faults = loaded.faults().all();
    let got: Vec<_> = faults.iter().map(|fault| (fault.texture, fault.rule)).collect();
    assert_eq!(got, [(1, BasisuRule::ChainNotFull)], "{faults:?}");
    assert_eq!(loaded.image(&loaded.textures[0]).texture_descriptor.mip_level_count, 6, "the colour texture");
    assert_eq!(loaded.image(&loaded.textures[1]).texture_descriptor.mip_level_count, 1, "the refused one");
}

/// Bevy's transcoder panics on a Zstandard payload that decodes shorter than its level says, and Bevy
/// ends a loader that panics with `Failed(AssetLoaderPanic)`, so the whole glTF would be lost (the test would wait
/// for a load that failed). The handler turns the panic into a refusal and the texture keeps its PNG.
#[test]
fn a_transcoder_panic_is_a_refusal_not_a_failed_gltf() {
    let loaded = load(&path("payload_decodes_short"), 1, true, CompressedImageFormats::BC);
    let faults = loaded.faults().all();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].detail.contains("the transcoder panicked"), "{}", faults[0]);
    assert!(
        faults[0].detail.contains("out of range for slice"),
        "the panic's own message is kept: {}",
        faults[0]
    );
    // The other payload fault is an error Bevy returns, not a panic.
    let loaded = load(&path("payload_is_not_zstd"), 1, true, CompressedImageFormats::BC);
    let faults = loaded.faults().all();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(!faults[0].detail.contains("panicked"), "{}", faults[0]);
}

/// A rule without a fixture is a rule nobody can see removed.
#[test]
fn every_rule_has_a_fixture() {
    for rule in BasisuRule::ALL {
        assert!(REFUSED.iter().any(|&(_, covered)| covered == rule), "no fixture refuses {rule}");
    }
}
