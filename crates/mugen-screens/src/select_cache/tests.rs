use std::sync::Arc;

use mugen_file_system::FileBytes;
use mugen_geometry::{IVec2, Size};
use mugen_sprites::{Color, Palette, Sprite, SpriteError, SpriteId, SpritePixels};

use super::*;
use crate::{SelectCharacter, LARGE_PORTRAIT, SMALL_PORTRAIT};

const SELECT_FILE: &[u8] = b"[Characters]\nbrawler/brawler.def\nkfm\n";
const LANGUAGE: &str = "en";
/// What a motif that names no sprites shows.
const PORTRAITS: [SpriteId; 2] = [SMALL_PORTRAIT, LARGE_PORTRAIT];
const THIRD_PORTRAIT: SpriteId = SpriteId::new(9000, 2);

fn sprite(width: u32, shade: u8) -> Sprite {
    let mut palette = Palette::grayscale();
    palette.colors_mut()[1] = Color::new(shade, 0, 0);
    Sprite {
        size: Size::new(width, 2),
        axis: IVec2::new(-1, 3),
        pixels: SpritePixels::Indexed {
            indices: (0..width * 2).map(|index| (index % 2) as u8).collect(),
            palette: Arc::new(palette),
            largest_index: None,
        },
    }
}

fn brawler() -> SelectCharacter {
    SelectCharacter {
        definition_path: "chars/brawler/brawler.def".to_string(),
        sprite_file: "brawler \"alt\".sff".to_string(),
        name: " Brawler \"Tall\" \\ one\ntwo\t".to_string(),
        local_width: 640,
        palette_keymap: [2, 1, 0, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        palettes: 0b1010_0101_0111,
        default_palettes: vec![2, 0],
        intro_storyboard: None,
        ending_storyboard: None,
    }
}

fn kfm() -> SelectCharacter {
    SelectCharacter {
        definition_path: "chars/kfm/kfm.def".to_string(),
        sprite_file: "kfm.sff".to_string(),
        name: String::new(),
        local_width: 320,
        palette_keymap: [0; 12],
        palettes: 1,
        default_palettes: vec![0],
        intro_storyboard: Some("intro.def".to_string()),
        ending_storyboard: Some("ending.def".to_string()),
    }
}

/// Brawler with its small and large portraits, given out of order; Kung Fu Man with none.
fn written() -> Vec<u8> {
    let (large, small) = (sprite(3, 10), sprite(4, 20));
    let mut writer = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &PORTRAITS);
    writer
        .add(
            &brawler(),
            &[
                CachedPortrait {
                    id: LARGE_PORTRAIT,
                    sprite: &large,
                },
                CachedPortrait {
                    id: SMALL_PORTRAIT,
                    sprite: &small,
                },
            ],
        )
        .unwrap();
    writer.add(&kfm(), &[]).unwrap();
    writer.into_bytes().unwrap()
}

#[test]
fn what_is_written_reads_back_the_same() {
    let cache = SelectCache::from_bytes(written().into()).unwrap();
    assert_eq!(
        cache.check(SelectFileHash::of(SELECT_FILE), LANGUAGE, &PORTRAITS),
        Ok(())
    );
    let characters: Vec<&SelectCharacter> = cache.characters().iter().map(|cached| &cached.character).collect();
    assert_eq!(characters, [&brawler(), &kfm()]);

    let brawler = cache.character("chars/brawler/brawler.def").unwrap();
    assert_eq!(
        brawler.portraits,
        [SMALL_PORTRAIT, LARGE_PORTRAIT],
        "in the order the screens read them"
    );
    assert!(brawler.has(LARGE_PORTRAIT) && !brawler.has(THIRD_PORTRAIT));
    assert_eq!(cache.decode(brawler, LARGE_PORTRAIT), Ok(sprite(3, 10)));
    assert_eq!(cache.decode(brawler, SMALL_PORTRAIT), Ok(sprite(4, 20)));
    assert_eq!(
        cache.decode(brawler, THIRD_PORTRAIT),
        Err(SpriteError::MissingSprite(THIRD_PORTRAIT))
    );
    let kfm = cache.character("chars/kfm/kfm.def").unwrap();
    assert!(kfm.portraits.is_empty());
    assert!(
        cache.character("chars/KFM/kfm.def").is_none(),
        "a path is matched case and all"
    );
}

#[test]
fn the_same_characters_make_the_same_bytes() {
    assert_eq!(written(), written());
}

#[test]
fn a_cache_made_from_another_select_file_or_language_is_stale() {
    let cache = SelectCache::from_bytes(written().into()).unwrap();
    assert_eq!(
        cache.check(SelectFileHash::of(b"[Characters]\nkfm\n"), LANGUAGE, &PORTRAITS),
        Err(SelectCacheError::SelectFileChanged)
    );
    assert_eq!(
        cache.check(SelectFileHash::of(SELECT_FILE), "ja", &PORTRAITS),
        Err(SelectCacheError::OtherLanguage {
            cache: LANGUAGE.to_string(),
            game: "ja".to_string(),
        })
    );
}

/// A cache made for one motif serves another only when it was made from every sprite that one's
/// portraits name, whether the characters have them or not.
#[test]
fn a_cache_made_for_a_motif_naming_other_sprites_is_stale() {
    let check =
        |cache: &SelectCache, portraits: &[SpriteId]| cache.check(SelectFileHash::of(SELECT_FILE), LANGUAGE, portraits);
    let cache = SelectCache::from_bytes(written().into()).unwrap();
    assert_eq!(
        check(&cache, &[SMALL_PORTRAIT, THIRD_PORTRAIT]),
        Err(SelectCacheError::OtherPortraits(THIRD_PORTRAIT))
    );
    assert_eq!(
        check(&cache, &[LARGE_PORTRAIT]),
        Ok(()),
        "it was made from that one too"
    );

    let third = sprite(5, 30);
    let mut writer = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &[SMALL_PORTRAIT, THIRD_PORTRAIT]);
    let portrait = CachedPortrait {
        id: THIRD_PORTRAIT,
        sprite: &third,
    };
    writer.add(&brawler(), &[portrait]).unwrap();
    writer.add(&kfm(), &[]).unwrap();
    let cache = SelectCache::from_bytes(writer.into_bytes().unwrap().into()).unwrap();
    assert_eq!(cache.portraits, [SMALL_PORTRAIT, THIRD_PORTRAIT]);
    assert_eq!(check(&cache, &[SMALL_PORTRAIT, THIRD_PORTRAIT]), Ok(()));
    assert_eq!(
        check(&cache, &PORTRAITS),
        Err(SelectCacheError::OtherPortraits(LARGE_PORTRAIT))
    );
    let brawler = cache.character("chars/brawler/brawler.def").unwrap();
    assert_eq!(cache.decode(brawler, THIRD_PORTRAIT), Ok(sprite(5, 30)));
}

#[test]
fn the_portraits_are_read_from_the_files_own_bytes() {
    let bytes = FileBytes::from(written());
    let weak = bytes.downgrade();
    let cache = SelectCache::from_bytes(bytes).unwrap();
    assert!(!weak.is_gone(), "kept, not copied: a mapped file stays one");
    drop(cache);
    assert!(weak.is_gone());
}

#[test]
fn a_file_of_another_version_is_refused() {
    // Kung Fu Man alone, without portraits: only the version is in question.
    let mut writer = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &PORTRAITS);
    writer.add(&kfm(), &[]).unwrap();
    let bytes = writer.into_bytes().unwrap();
    assert!(
        SelectCache::from_bytes(bytes.clone().into()).is_ok(),
        "its own version is read"
    );
    let current = format!("version = {SELECT_CACHE_VERSION}");
    for other in [SELECT_CACHE_VERSION - 1, SELECT_CACHE_VERSION + 1] {
        let text = String::from_utf8_lossy(&bytes).replacen(&current, &format!("version = {other}"), 1);
        assert_eq!(
            SelectCache::from_bytes(text.as_bytes().into()).unwrap_err(),
            SelectCacheError::UnknownVersion(other),
            "an earlier build's file is made again, a newer tool's isn't read"
        );
    }
}

#[test]
fn a_file_that_isnt_a_whole_select_cache_is_refused() {
    assert_eq!(
        SelectCache::from_bytes(b"[Characters]\nkfm\n".as_slice().into()).unwrap_err(),
        SelectCacheError::NotASelectCache
    );
    let bytes = written();
    let end_of_text = bytes.iter().position(|&byte| byte == 0).unwrap();
    let cut = bytes[..end_of_text + 100].to_vec();
    assert!(matches!(
        SelectCache::from_bytes(cut.into()).unwrap_err(),
        SelectCacheError::Sprites(_)
    ));
}

#[test]
fn what_the_motif_doesnt_name_is_not_written() {
    let portrait = sprite(1, 1);
    let mut writer = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &PORTRAITS);
    for not_read in [THIRD_PORTRAIT, SpriteId::new(9000, 3)] {
        let other = CachedPortrait {
            id: not_read,
            sprite: &portrait,
        };
        assert!(writer.add(&brawler(), &[other]).is_err(), "{not_read:?}");
    }
    let twice = CachedPortrait {
        id: SMALL_PORTRAIT,
        sprite: &portrait,
    };
    assert!(writer.add(&brawler(), &[twice, twice]).is_err());
    let commented = SelectCharacter {
        sprite_file: "a;b.sff".to_string(),
        ..brawler()
    };
    assert!(writer.add(&commented, &[]).is_err());
    writer.add(&brawler(), &[]).unwrap();
    assert!(writer.add(&brawler(), &[]).is_err(), "one path twice");
}

#[test]
fn a_character_that_cant_be_written_leaves_nothing_behind() {
    let large = sprite(3, 10);
    // An axis the format can't hold, given after a portrait that fits.
    let small = Sprite {
        axis: IVec2::new(i32::from(i16::MAX) + 1, 0),
        ..sprite(4, 20)
    };
    let kfm_portrait = sprite(5, 30);
    let kfm_portraits = [CachedPortrait {
        id: LARGE_PORTRAIT,
        sprite: &kfm_portrait,
    }];
    let mut writer = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &PORTRAITS);
    let refused = writer.add(
        &brawler(),
        &[
            CachedPortrait {
                id: LARGE_PORTRAIT,
                sprite: &large,
            },
            CachedPortrait {
                id: SMALL_PORTRAIT,
                sprite: &small,
            },
        ],
    );
    assert!(refused.is_err());
    writer.add(&kfm(), &kfm_portraits).unwrap();
    let mut alone = SelectCacheWriter::new(SELECT_FILE, LANGUAGE, &PORTRAITS);
    alone.add(&kfm(), &kfm_portraits).unwrap();
    assert_eq!(writer.into_bytes().unwrap(), alone.into_bytes().unwrap());
}
