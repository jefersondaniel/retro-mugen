//! Writes a game's `data/online.manifest`, so the game needn't work it out when online play
//! opens, and prints its game data digest.
//!
//! ```text
//! cargo run -p retro-mugen-game --example game_manifest -- <game folder>
//! ```
//!
//! The manifest is worked out from the game's files, whatever manifest it already ships.

mod support;

use std::path::PathBuf;
use std::process::ExitCode;

use mugen_file_system::FileCache;
use retro_mugen_game::online::{EntryContents, GameManifestLoader, SHIPPED_MANIFEST_PATH};
use support::disk_files::DiskFolder;

fn main() -> ExitCode {
    let Some(game_folder) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: game_manifest <game folder>");
        return ExitCode::FAILURE;
    };
    let mut files = FileCache::new();
    let manifest = match support::disk_files::drive(
        &mut GameManifestLoader::working_out(),
        &mut files,
        &mut DiskFolder::new(&game_folder),
    ) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("the manifest could not be worked out: {error}");
            return ExitCode::FAILURE;
        }
    };
    for entry in manifest.entries() {
        if entry.contents == EntryContents::Missing {
            eprintln!("missing: {} {}", entry.kind.word(), entry.name);
        }
    }
    let path = game_folder.join(SHIPPED_MANIFEST_PATH);
    if let Err(error) = std::fs::write(&path, manifest.to_text()) {
        eprintln!("{} could not be written: {error}", path.display());
        return ExitCode::FAILURE;
    }
    eprintln!("wrote {} entries to {}", manifest.entries().len(), path.display());
    println!("{}", manifest.digest());
    ExitCode::SUCCESS
}
