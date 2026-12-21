//! Decodes every sound of the sound banks in a M.U.G.E.N content folder.
//! Runs only when `RETRO_MUGEN_CONTENT` names that folder; the content is
//! never part of this repository.

use std::path::{Path, PathBuf};

use mugen_sounds::SoundFile;

#[test]
fn decodes_every_sound_of_the_content_folder() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut paths = Vec::new();
    find_sound_files(&content, &mut paths);
    assert!(!paths.is_empty(), "no .snd files under {}", content.display());
    for path in paths {
        let bytes = std::fs::read(&path).unwrap();
        let file = SoundFile::parse(bytes.into()).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for id in file.ids() {
            let sample = file.sample(id).unwrap();
            let sample = sample.unwrap_or_else(|error| panic!("{} {id:?}: {error}", path.display()));
            assert!(sample.channels > 0);
        }
        eprintln!("{}: {} sounds", path.display(), file.len());
    }
}

fn find_sound_files(folder: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_sound_files(&path, paths);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("snd"))
        {
            paths.push(path);
        }
    }
}
