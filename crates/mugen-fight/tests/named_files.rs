//! Where the example tools look for a file a character names, on a game folder written here.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fight_files::{motif_folder, read_named, FileSource};

/// Files held in memory, by their path.
#[derive(Default)]
struct MemoryFiles {
    files: HashMap<PathBuf, Vec<u8>>,
}

impl MemoryFiles {
    fn with(mut self, path: &str, text: &str) -> Self {
        self.files.insert(Path::new(GAME).join(path), text.as_bytes().to_vec());
        self
    }
}

impl FileSource for MemoryFiles {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
}

const GAME: &str = "game";
const CHARACTER_FOLDER: &str = "chars/named";
/// The settings name a motif in a folder of its own.
const SETTINGS: &str = "[Options]\nmotif = data/motif/system.def\n";

/// Which copy of `common1.cns` the character reads, by the one section each copy has.
fn copy_read(files: &MemoryFiles) -> Result<&'static str, String> {
    let game = Path::new(GAME);
    let folder = game.join(CHARACTER_FOLDER);
    let motif = motif_folder(files, game);
    let text = read_named(files, game, &folder, motif.as_deref(), "common1.cns")?;
    let copies = ["Beside", "Root", "Motif", "Data"];
    Ok(copies
        .into_iter()
        .find(|copy| text.section(copy).is_some())
        .expect("one of the copies"))
}

/// Follows Ikemen-GO: beside the character first, then the game's folder, then its motif's, then
/// `data/`.
#[test]
fn a_named_file_is_read_beside_the_character_first_then_in_the_game_then_its_motif_then_data() {
    let everywhere = || {
        MemoryFiles::default()
            .with("data/mugen.cfg", SETTINGS)
            .with("chars/named/common1.cns", "[Beside]\n")
            .with("common1.cns", "[Root]\n")
            .with("data/motif/common1.cns", "[Motif]\n")
            .with("data/common1.cns", "[Data]\n")
    };
    assert_eq!(copy_read(&everywhere()), Ok("Beside"));
    let mut files = everywhere();
    files.files.remove(&Path::new(GAME).join("chars/named/common1.cns"));
    assert_eq!(copy_read(&files), Ok("Root"));
    files.files.remove(&Path::new(GAME).join("common1.cns"));
    assert_eq!(copy_read(&files), Ok("Motif"));
    files.files.remove(&Path::new(GAME).join("data/motif/common1.cns"));
    assert_eq!(copy_read(&files), Ok("Data"), "found only in data/, it is still found");
    files.files.remove(&Path::new(GAME).join("data/common1.cns"));
    assert!(copy_read(&files).is_err(), "nowhere");
}

#[test]
fn a_named_file_is_looked_for_once_in_each_place() {
    let game = Path::new(GAME);
    let folder = game.join(CHARACTER_FOLDER);
    // A motif kept in `data/` itself is looked in once.
    let candidates = fight_files::named_file_candidates(game, &folder, Some(&game.join("data")), "a.cns");
    assert_eq!(
        candidates,
        [
            folder.join("a.cns"),
            game.join("a.cns"),
            game.join("data").join("a.cns")
        ]
    );
}
