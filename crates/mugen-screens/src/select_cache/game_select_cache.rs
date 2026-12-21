//! [`make_game_select_cache`]: the select cache of a whole game, made from its files as the game
//! finds them, for the tools that write one. It opens no file itself: it asks for each by its
//! path from the content folder.

use mugen_config::{Config, CONFIG_PATH};
use mugen_sprites::{Sprite, SpriteFile, SpriteId};
use mugen_text::TextFile;

use super::{CachedPortrait, SelectCacheWriter};
use crate::{MotifFile, SelectCharacter, SelectFile};

/// The name a select cache is given beside its motif when the motif names none:
/// `[Files] select.cache = select.cache`.
pub const SELECT_CACHE_FILE_NAME: &str = "select.cache";

/// A game's select cache, made, with the motif it was made for.
pub struct GameSelectCache {
    pub bytes: Vec<u8>,
    /// How many characters it holds.
    pub characters: usize,
    /// What wasn't put in it, and why: those characters are read from their own files.
    pub left_out: Vec<String>,
    /// The motif the game reads, where it is, and its bytes.
    pub motif: MotifFile,
    pub motif_path: String,
    pub motif_bytes: Vec<u8>,
}

/// One portrait read from a character's sprite file.
struct ReadPortrait {
    id: SpriteId,
    sprite: Sprite,
}

/// Makes the select cache of the game whose files `read` gives, by their path from the content
/// folder, `None` for a file that isn't there. It reads `data/mugen.cfg` for the motif and the
/// language, the motif's `select.def`, every character's `.def`, and the portraits of each one's
/// sprite file, each found where the game looks for it. A character whose `.def` or sprite file
/// is missing, whose portrait doesn't decode, or that the cache can't hold is left out: the game
/// reads it from its own files.
pub fn make_game_select_cache(read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<GameSelectCache, String> {
    let config_bytes = read(CONFIG_PATH).ok_or_else(|| format!("{CONFIG_PATH} is missing"))?;
    let config = Config::from_text(&TextFile::from_bytes(&config_bytes));
    let language = &config.language;
    let (motif_path, motif_bytes) = [config.motif.as_str(), Config::FALLBACK_MOTIF]
        .into_iter()
        .find_map(|path| read(path).map(|bytes| (path.to_string(), bytes)))
        .ok_or_else(|| format!("the motif {} is missing", config.motif))?;
    let motif = MotifFile::from_text(&motif_path, &TextFile::from_bytes(&motif_bytes), language);
    let written = motif.files.select.as_ref().ok_or("the motif names no select.def")?;
    let select_bytes = motif
        .file_candidates(written)
        .into_iter()
        .find_map(|path| read(&path))
        .ok_or_else(|| format!("{written} is nowhere the game looks"))?;
    let select_file = SelectFile::from_text(&TextFile::from_bytes(&select_bytes), language);

    let shown = motif.portrait_sprites.read_before_a_fight();
    let mut writer = SelectCacheWriter::new(&select_bytes, language, &shown);
    let mut characters = 0;
    let mut added: Vec<&str> = Vec::new();
    let mut left_out = Vec::new();
    for line in select_file.character_lines() {
        let path = line.definition_path.as_str();
        if line.written_as_folder || added.contains(&path) {
            continue;
        }
        added.push(path);
        let Some(definition) = read(path) else {
            left_out.push(format!("{path}: no such file"));
            continue;
        };
        let Some(mut character) = SelectCharacter::from_text(path, &TextFile::from_bytes(&definition), language) else {
            left_out.push(format!("{path}: it names no sprite file"));
            continue;
        };
        let Some(portraits) = read_portraits(read, &mut character, &shown, &mut left_out) else {
            continue;
        };
        let cached: Vec<CachedPortrait<'_>> = portraits
            .iter()
            .map(|portrait| CachedPortrait {
                id: portrait.id,
                sprite: &portrait.sprite,
            })
            .collect();
        match writer.add(&character, &cached) {
            Ok(()) => characters += 1,
            Err(error) => left_out.push(error.to_string()),
        }
    }
    Ok(GameSelectCache {
        bytes: writer.into_bytes().map_err(|error| error.to_string())?,
        characters,
        left_out,
        motif,
        motif_path,
        motif_bytes,
    })
}

/// Those of the sprites `shown` in `character`'s sprite file, found where the game looks for it,
/// adding the palettes the file lists to those `character` has. `None` when the file can't be found or
/// read, or a portrait in it doesn't decode: the screens reading the character's own file may
/// still draw the others, as they look for each portrait by its id.
fn read_portraits(
    read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    character: &mut SelectCharacter,
    shown: &[SpriteId],
    left_out: &mut Vec<String>,
) -> Option<Vec<ReadPortrait>> {
    let path = character.definition_path.clone();
    let Some((sprite_path, bytes)) = character
        .sprite_candidates()
        .into_iter()
        .find_map(|candidate| read(&candidate).map(|bytes| (candidate, bytes)))
    else {
        left_out.push(format!("{path}: its sprite file {} is missing", character.sprite_file));
        return None;
    };
    let file = match SpriteFile::parse(bytes.into()) {
        Ok(file) => file,
        Err(error) => {
            left_out.push(format!("{path}: {sprite_path}: {error}"));
            return None;
        }
    };
    character.add_listed_palettes(file.palettes().iter().map(|palette| palette.id));
    let mut portraits = Vec::new();
    for id in shown.iter().copied().filter(|&id| file.contains(id)) {
        match file.decode(id) {
            Ok(sprite) => portraits.push(ReadPortrait { id, sprite }),
            Err(error) => {
                left_out.push(format!("{path}: sprite {},{}: {error}", id.group, id.image));
                return None;
            }
        }
    }
    Some(portraits)
}
