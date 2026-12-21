//! The last step: `data/online.manifest` worked out again from the output's files, since the
//! import changed them, by the loader `cargo run -p retro-mugen-game --example game_manifest` runs. It is
//! always written: the game takes a shipped manifest as it is, without reading its files again,
//! so one left stale would be trusted, and a game made to play offline can still be put online.

use std::fmt;
use std::path::Path;

use mugen_file_system::FileCache;
use retro_mugen_game::online::{EntryContents, GameManifestLoader, SHIPPED_MANIFEST_PATH};

use crate::disk_files::{drive, DiskFolder};
use crate::file_replacement::replace_inside;

/// What the manifest step did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ManifestOutcome {
    Written { entries: usize, missing: usize },
    Failed(String),
}

impl fmt::Display for ManifestOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Written { entries, missing } => write!(
                formatter,
                "{SHIPPED_MANIFEST_PATH} written, {entries} entries, {missing} of them for missing files"
            ),
            Self::Failed(reason) => write!(formatter, "{SHIPPED_MANIFEST_PATH} could not be written: {reason}"),
        }
    }
}

/// Writes the manifest of the game in `output`.
pub fn write_online_manifest(output: &Path) -> ManifestOutcome {
    let mut files = FileCache::new();
    let manifest = match drive(
        &mut GameManifestLoader::working_out(),
        &mut files,
        &mut DiskFolder::new(output),
    ) {
        Ok(manifest) => manifest,
        Err(error) => return ManifestOutcome::Failed(error.to_string()),
    };
    let missing = manifest
        .entries()
        .iter()
        .filter(|entry| entry.contents == EntryContents::Missing)
        .count();
    let written = replace_inside(output, SHIPPED_MANIFEST_PATH, manifest.to_text().as_bytes());
    match written {
        Ok(()) => ManifestOutcome::Written {
            entries: manifest.entries().len(),
            missing,
        },
        Err(error) => ManifestOutcome::Failed(error.to_string()),
    }
}
