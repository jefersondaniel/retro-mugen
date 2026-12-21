//! Works out the manifest of a M.U.G.E.N content folder from disk, and one match's entries.
//! Runs only when `RETRO_MUGEN_CONTENT` names that folder; the content is never part of this
//! repository.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

#[path = "../examples/support/disk_files.rs"]
mod disk_files;

use disk_files::DiskFolder;

use std::path::PathBuf;

use mugen_config::{Config, CONFIG_PATH};
use mugen_file_system::{FileAnswer, FileCache};
use mugen_screens::MotifFile;
use mugen_text::TextFile;
use retro_mugen_game::online::{EntryContents, EntryKind, GameLayout, GameManifestLoader, MatchEntriesLoader};

fn content() -> Option<PathBuf> {
    test_content::given()
}

#[test]
fn the_stock_game_s_manifest_holds_what_a_match_loads() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut files = FileCache::new();
    let mut disk = DiskFolder::new(&content);
    let manifest = disk_files::drive(&mut GameManifestLoader::working_out(), &mut files, &mut disk).unwrap();
    let present = |kind: EntryKind| {
        manifest
            .entries()
            .iter()
            .find(|entry| entry.kind == kind && entry.contents != EntryContents::Missing)
            .unwrap_or_else(|| panic!("no {kind:?} is there"))
    };
    let character = present(EntryKind::Character);
    let stage = present(EntryKind::Stage);
    present(EntryKind::Roster);
    present(EntryKind::FightScreen);
    eprintln!(
        "{} entries, digest {}; {} and {}",
        manifest.entries().len(),
        manifest.digest(),
        character.name,
        stage.name
    );

    let config = Config::from_text(&TextFile::from_bytes(
        &std::fs::read(content.join(CONFIG_PATH)).unwrap(),
    ));
    let motif_path = [config.motif.as_str(), Config::FALLBACK_MOTIF]
        .into_iter()
        .find(|path| content.join(path).exists())
        .expect("the game has a motif");
    let motif_bytes = std::fs::read(content.join(motif_path)).unwrap();
    let motif = MotifFile::from_text(motif_path, &TextFile::from_bytes(&motif_bytes), &config.language);
    let layout = GameLayout::new(&config, &motif);
    let mut loader = MatchEntriesLoader::new(&layout, &[&character.name, &character.name], &stage.name);
    let match_entries = disk_files::drive(&mut loader, &mut files, &mut disk).unwrap();
    assert_eq!(match_entries.entries().len(), 4);
    for entry in match_entries.entries() {
        assert_eq!(manifest.entry(entry.kind, &entry.name), Some(entry));
    }
}

#[test]
fn a_path_is_found_only_in_its_exact_case() {
    let root = std::env::temp_dir().join(format!("retro-mugen-game-case-{}", std::process::id()));
    std::fs::create_dir_all(root.join("data/Mixed")).unwrap();
    std::fs::write(root.join("data/Mixed/Common1.cns"), b"[Statedef 0]\n").unwrap();
    let mut disk = DiskFolder::new(&root);
    let found = |answer: FileAnswer| matches!(answer, FileAnswer::Found(_));
    assert!(found(disk.read("data/Mixed/Common1.cns")));
    for wrong in [
        "data/mixed/Common1.cns",
        "data/Mixed/common1.cns",
        "Data/Mixed/Common1.cns",
    ] {
        assert!(matches!(disk.read(wrong), FileAnswer::NotFound), "{wrong}");
    }
    assert!(
        matches!(disk.read("data/Mixed"), FileAnswer::NotFound),
        "a folder is no file"
    );
    assert!(matches!(disk.read("data/Mixed/Common1.cns/x"), FileAnswer::NotFound));
    std::fs::remove_dir_all(&root).unwrap();
}
