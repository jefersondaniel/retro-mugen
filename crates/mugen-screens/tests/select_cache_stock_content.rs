//! A select cache made from a M.U.G.E.N content folder holds what the game reads from the
//! characters' own files. Runs only when `RETRO_MUGEN_CONTENT` names that folder; the content is
//! never part of this repository.

use std::path::PathBuf;

use mugen_screens::{SelectCache, SelectCharacter};
use mugen_sprites::SpriteFile;
use mugen_text::TextFile;

#[path = "../examples/write_select_cache.rs"]
#[allow(dead_code)]
mod write_select_cache;

#[test]
fn a_select_cache_holds_what_each_characters_files_say() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let made = write_select_cache::select_cache_from_folder(&content).unwrap();
    let cache = SelectCache::from_bytes(made.bytes.into()).unwrap();
    assert_eq!(cache.characters().len(), made.characters);
    assert_eq!(cache.portraits, made.motif.portrait_sprites.read_before_a_fight());
    assert!(made.characters > 0, "no character in {}", content.display());
    for cached in cache.characters() {
        let path = &cached.character.definition_path;
        let definition = TextFile::from_bytes(&std::fs::read(content.join(path)).unwrap());
        let sprite_path = cached
            .character
            .sprite_candidates()
            .into_iter()
            .find(|candidate| content.join(candidate).is_file())
            .unwrap();
        let file = SpriteFile::parse(std::fs::read(content.join(sprite_path)).unwrap().into()).unwrap();
        // What its `.def` says, with the palettes its sprite file lists.
        let mut read = SelectCharacter::from_text(path, &definition, &cache.language).unwrap();
        read.add_listed_palettes(file.palettes().iter().map(|palette| palette.id));
        assert_eq!(read, cached.character);
        for &portrait in &cache.portraits {
            assert_eq!(cached.has(portrait), file.contains(portrait), "{path} {portrait:?}");
            if file.contains(portrait) {
                assert_eq!(
                    cache.decode(cached, portrait),
                    file.decode(portrait),
                    "{path} {portrait:?}"
                );
            }
        }
        eprintln!("{path}: {} portraits", cached.portraits.len());
    }
}
