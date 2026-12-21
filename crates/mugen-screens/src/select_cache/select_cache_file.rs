//! [`SelectCache`]: a select cache, read.

use std::collections::HashMap;

use mugen_file_system::FileBytes;
use mugen_sprites::{Sprite, SpriteError, SpriteFile, SpriteId};
use mugen_text::{TextFile, ValueSource};

use super::cached_character::read_portraits;
use super::index_keys::{CHARACTER_SECTION, END_OF_TEXT, HEADER_SECTION, LANGUAGE, PORTRAITS, SELECT_HASH, VERSION};
use super::{CachedCharacter, SelectCacheError, SelectFileHash};

/// The version of the file this game reads and writes. It goes up whenever what a file holds, or
/// what its keys mean, changes, so that a file an earlier build wrote is made again rather than
/// read otherwise than it was written: version 2 added `palette.defaults`, keeps a name's
/// quoted text as written, maps a key a keymap doesn't list to its own button, and takes the
/// palettes a character has from its `[Files]` alone; version 3 holds `9000,0` and `9000,1` alone,
/// no longer `9000,2`; version 4 adds the palettes an SFF v2 sprite file lists to those a
/// character has, and keeps `palette.defaults` as written, whether the character has them or not;
/// version 5 holds the sprites its motif's portraits name, and says which.
pub const SELECT_CACHE_VERSION: i32 = 5;

/// A select cache, read: the characters it holds, found by their `.def` path, and their
/// portraits, decoded one at a time.
#[derive(Clone, Debug)]
pub struct SelectCache {
    /// The `select.def` it was made from.
    pub select_file_hash: SelectFileHash,
    /// The `mugen.cfg` language it was made for.
    pub language: String,
    /// The sprites of each character it was made from: those its motif's portraits name.
    pub portraits: Vec<SpriteId>,
    characters: Vec<CachedCharacter>,
    /// Each character's place in `characters`, by its `.def` path.
    by_definition_path: HashMap<String, usize>,
    sprites: SpriteFile,
}

impl SelectCache {
    /// Reads a whole select cache. Its portraits are only decoded when asked for.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SelectCacheError> {
        let end_of_text = bytes
            .iter()
            .position(|&byte| byte == END_OF_TEXT)
            .ok_or(SelectCacheError::NotASelectCache)?;
        let text = TextFile::from_bytes(&bytes[..end_of_text]);
        let header = text
            .sections()
            .first()
            .filter(|section| section.is_named(HEADER_SECTION))
            .ok_or(SelectCacheError::NotASelectCache)?;
        let version = header
            .integer(VERSION)
            .ok_or_else(|| SelectCacheError::Unreadable(format!("[{HEADER_SECTION}] has no {VERSION}")))?;
        // Another version may store anything after its version, or mean it otherwise: nothing
        // else is read.
        if version != SELECT_CACHE_VERSION {
            return Err(SelectCacheError::UnknownVersion(version));
        }
        let select_file_hash = header
            .get(SELECT_HASH)
            .ok_or_else(|| SelectCacheError::Unreadable(format!("[{HEADER_SECTION}] {SELECT_HASH} is invalid")))?;
        let language = header
            .raw(LANGUAGE)
            .ok_or_else(|| SelectCacheError::Unreadable(format!("[{HEADER_SECTION}] has no {LANGUAGE}")))?
            .to_string();
        let portraits = match header.list(PORTRAITS) {
            Some(list) => read_portraits(list)
                .ok_or_else(|| SelectCacheError::Unreadable(format!("[{HEADER_SECTION}] {PORTRAITS} is invalid")))?,
            None => Vec::new(),
        };

        let mut characters = Vec::new();
        let mut by_definition_path = HashMap::new();
        for section in text
            .sections()
            .iter()
            .filter(|section| section.is_named(CHARACTER_SECTION))
        {
            let character = CachedCharacter::from_section(section, characters.len(), &portraits)?;
            let path = character.character.definition_path.clone();
            if by_definition_path.insert(path.clone(), characters.len()).is_some() {
                return Err(SelectCacheError::Unreadable(format!("{path} is listed twice")));
            }
            characters.push(character);
        }

        let sprites_start = end_of_text + 1;
        let sprites = SpriteFile::parse(FileBytes::from(&bytes[sprites_start..])).map_err(SelectCacheError::Sprites)?;
        for character in &characters {
            if !character.stored_ids().all(|id| sprites.contains(id)) {
                return Err(SelectCacheError::Unreadable(format!(
                    "the portraits of {} aren't all there",
                    character.character.definition_path
                )));
            }
        }
        Ok(Self {
            select_file_hash,
            language,
            portraits,
            characters,
            by_definition_path,
            sprites,
        })
    }

    /// Whether it was made for this game: from the `select.def` whose bytes, as fetched, hash to
    /// `select_file_hash`, for `language`, and from every sprite of `portraits`, those the motif's
    /// portraits name. Used only when it was; otherwise it is ignored as a whole.
    pub fn check(
        &self,
        select_file_hash: SelectFileHash,
        language: &str,
        portraits: &[SpriteId],
    ) -> Result<(), SelectCacheError> {
        if select_file_hash != self.select_file_hash {
            return Err(SelectCacheError::SelectFileChanged);
        }
        if self.language != language {
            return Err(SelectCacheError::OtherLanguage {
                cache: self.language.clone(),
                game: language.to_string(),
            });
        }
        if let Some(&missing) = portraits.iter().find(|portrait| !self.portraits.contains(portrait)) {
            return Err(SelectCacheError::OtherPortraits(missing));
        }
        Ok(())
    }

    /// Every character it holds, in the order written.
    pub fn characters(&self) -> &[CachedCharacter] {
        &self.characters
    }

    /// The character whose `.def` is at exactly `definition_path`, case included.
    pub fn character(&self, definition_path: &str) -> Option<&CachedCharacter> {
        self.by_definition_path
            .get(definition_path)
            .map(|&index| &self.characters[index])
    }

    /// Decodes `portrait` of `character`: as decoding it from the character's own sprite file
    /// gives it. [`SpriteError::MissingSprite`] when its sprite file hasn't it, `portrait` being
    /// one of [`Self::portraits`].
    pub fn decode(&self, character: &CachedCharacter, portrait: SpriteId) -> Result<Sprite, SpriteError> {
        let stored = character
            .stored_id(portrait)
            .ok_or(SpriteError::MissingSprite(portrait))?;
        self.sprites.decode(stored)
    }
}
