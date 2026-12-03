//! What the handler refused, and the resource that remembers it.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::ecs::resource::Resource;

use crate::EXTENSION;

/// The rule a texture broke, so that it was left as its PNG.
///
/// The rules are the extension's own (`KHR_texture_basisu`'s "MUST"s that decide whether a file can be read
/// at all), plus the two this crate adds: that a texture it replaces keeps its **whole** mip chain, which is
/// what the crate is for, and that a device has a format to transcode to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BasisuRule {
    /// The device can sample none of BC, ASTC or ETC2, the formats a UASTC file transcodes to.
    NoTranscodeTarget,
    /// The extension's `source` is missing, or is not an unsigned integer.
    SourceNotAnIndex,
    /// `source` names an image the glTF does not have.
    NoSuchImage,
    /// The image is a file or a data URI, or lives in a buffer that is not the GLB's binary chunk. The crate
    /// reads images from the chunk.
    ImageNotInBinaryChunk,
    /// The image's buffer view runs past the end of the binary chunk.
    ViewOutsideChunk,
    /// The image's media type is not `image/ktx2`.
    NotKtx2Mime,
    /// The bytes are not a KTX2 file.
    NotAKtx2File,
    /// The file is not Basis Universal UASTC: it has a Vulkan format, or another colour model (ETC1S, or
    /// raw data), or a supercompression that UASTC does not allow (only none and Zstandard).
    NotUastc,
    /// The file is a cube map, an array or a volume; the extension requires a plain 2D image.
    NotTwoDimensional,
    /// A side of the base level is not a multiple of 4, the UASTC block size.
    SideNotMultipleOfFour,
    /// The file has fewer levels than a full chain down to 1 x 1 (`floor(log2(longest side)) + 1`), or says
    /// the application should generate them (`levelCount` 0). The crate replaces a PNG for its chain.
    ChainNotFull,
    /// A level's size is not what a 4 x 4 UASTC chain of that side needs: 16 bytes a block, for the bytes the
    /// file holds (no supercompression) or the bytes the level says it decompresses to (Zstandard).
    LevelSizeWrong,
    /// The file's transfer function is not the one the material slot that uses the texture needs: sRGB for
    /// base colour and emissive, linear for everything else.
    TransferDisagreesWithSlot,
    /// Every rule above held, and Bevy's transcoder refused the file, or panicked on it (a Zstandard payload that
    /// decodes to fewer bytes than its level says does that).
    TranscodeRefused,
}

impl BasisuRule {
    /// Every rule, in the order the handler checks them.
    pub const ALL: [Self; 14] = [
        Self::NoTranscodeTarget,
        Self::SourceNotAnIndex,
        Self::NoSuchImage,
        Self::ImageNotInBinaryChunk,
        Self::NotKtx2Mime,
        Self::ViewOutsideChunk,
        Self::NotAKtx2File,
        Self::NotUastc,
        Self::NotTwoDimensional,
        Self::SideNotMultipleOfFour,
        Self::ChainNotFull,
        Self::LevelSizeWrong,
        Self::TransferDisagreesWithSlot,
        Self::TranscodeRefused,
    ];

    /// The rule's name, as the logs and the faults show it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoTranscodeTarget => "NoTranscodeTarget",
            Self::SourceNotAnIndex => "SourceNotAnIndex",
            Self::NoSuchImage => "NoSuchImage",
            Self::ImageNotInBinaryChunk => "ImageNotInBinaryChunk",
            Self::ViewOutsideChunk => "ViewOutsideChunk",
            Self::NotKtx2Mime => "NotKtx2Mime",
            Self::NotAKtx2File => "NotAKtx2File",
            Self::NotUastc => "NotUastc",
            Self::NotTwoDimensional => "NotTwoDimensional",
            Self::SideNotMultipleOfFour => "SideNotMultipleOfFour",
            Self::ChainNotFull => "ChainNotFull",
            Self::LevelSizeWrong => "LevelSizeWrong",
            Self::TransferDisagreesWithSlot => "TransferDisagreesWithSlot",
            Self::TranscodeRefused => "TranscodeRefused",
        }
    }
}

impl fmt::Display for BasisuRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One texture the handler left as its PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasisuFault {
    /// The glTF's asset path, as the loader names it.
    pub file: String,
    /// The texture's index in the glTF's `textures`.
    pub texture: usize,
    /// The first rule the texture broke.
    pub rule: BasisuRule,
    /// What was found, in words: the value the file has and the value the rule needs.
    pub detail: String,
}

impl fmt::Display for BasisuFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: texture {} keeps its PNG: {EXTENSION} rule {}: {}",
            self.file, self.texture, self.rule, self.detail
        )
    }
}

/// The textures the handler has refused, one [`BasisuFault`] each: for every file, those of its latest load.
///
/// [`BasisuPlugin`](crate::BasisuPlugin) inserts it. The loader reads on its own threads and cannot touch the
/// world, so the resource shares one list with the handler: it is a handle, and a clone sees the same faults.
/// A glTF loaded again replaces its faults, so a file read twice (Bevy does that when a glTF and one of its
/// labels are asked for in the same frame) has one fault per texture, and a file that was fixed has none.
#[derive(Resource, Clone, Default, Debug)]
pub struct BasisuFaults(Arc<Mutex<Vec<BasisuFault>>>);

impl BasisuFaults {
    /// The faults so far.
    pub fn all(&self) -> Vec<BasisuFault> {
        self.lock().clone()
    }

    /// How many textures have been refused.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether no texture has been refused.
    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Forgets every fault.
    pub fn clear(&self) {
        self.lock().clear();
    }

    /// Makes `faults` the faults of `file`: what an earlier load of the same file recorded is dropped. The
    /// loader can read one file twice at once (see the README), and a file that is loaded again after it was
    /// fixed must not keep its old faults. One lock covers the swap, so two loads of a file cannot interleave.
    pub(crate) fn replace(&self, file: &str, faults: Vec<BasisuFault>) {
        let mut all = self.lock();
        all.retain(|fault| fault.file != file);
        all.extend(faults);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<BasisuFault>> {
        // A panic while the list was held cannot leave it half-written: the only writes are `push` and `clear`.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(file: &str, texture: usize) -> BasisuFault {
        BasisuFault { file: file.into(), texture, rule: BasisuRule::ChainNotFull, detail: String::new() }
    }

    #[test]
    fn a_files_faults_are_those_of_its_latest_load() {
        let faults = BasisuFaults::default();
        faults.replace("a.glb", vec![fault("a.glb", 0), fault("a.glb", 1)]);
        faults.replace("b.glb", vec![fault("b.glb", 0)]);
        // the same file read again: the same faults, not twice
        faults.replace("a.glb", vec![fault("a.glb", 0), fault("a.glb", 1)]);
        assert_eq!(faults.len(), 3);
        // the file fixed: its faults go, the other file's stay
        faults.replace("a.glb", vec![]);
        assert_eq!(faults.all(), [fault("b.glb", 0)]);
    }
}
