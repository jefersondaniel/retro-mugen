//! [`SelectCacheWriter`]: makes a select cache, for the tool that writes it
//! (`retro-mugen-packer select-cache <folder>`).

use std::fmt::Write;

use mugen_sprites::{Sprite, SpriteFileWriter, SpriteId};

use super::index_keys::{
    CHARACTER_SECTION, DEFAULT_PALETTES, DEFINITION, ENDING_STORYBOARD, END_OF_TEXT, HEADER_SECTION, INTRO_STORYBOARD,
    LANGUAGE, LOCAL_WIDTH, NAME, PALETTES, PALETTE_KEYMAP, PORTRAITS, SELECT_HASH, SPRITE_FILE, VERSION,
};
use super::{CachedCharacter, SelectCacheError, SelectFileHash, SELECT_CACHE_VERSION};
use crate::SelectCharacter;

/// What the file starts with, for whoever opens it.
const FILE_COMMENT: &str = "\
; retro-mugen select cache: a faster way to load the select and versus screens.
; The game works the same without it. `retro-mugen-packer select-cache <folder>` makes it from
; select.def and the files of the characters it names. It is ignored when select.def, the language
; or the sprites the motif's portraits show change, and a character it doesn't hold is read from
; its own files. Don't edit it: make it again.
";
/// The most characters a file holds: each one's portraits are a 16-bit sprite group.
const MOST_CHARACTERS: usize = u16::MAX as usize + 1;

/// A portrait of a character, decoded from its sprite file.
#[derive(Clone, Copy, Debug)]
pub struct CachedPortrait<'a> {
    /// One of those the cache is made for.
    pub id: SpriteId,
    /// As [`SpriteFile::decode`](mugen_sprites::SpriteFile::decode) or
    /// [`SpriteFileReader`](mugen_sprites::SpriteFileReader) decodes it from the character's
    /// sprite file.
    pub sprite: &'a Sprite,
}

/// Makes a select cache: the characters of a `select.def`, each with its portraits.
///
/// ```
/// # use mugen_screens::{CachedPortrait, PortraitSprites, SelectCache, SelectCacheWriter, SelectCharacter, SelectFileHash};
/// # fn make(select_file_bytes: &[u8], sprites: &PortraitSprites, characters: &[(SelectCharacter, Vec<CachedPortrait>)])
/// #     -> Result<Vec<u8>, mugen_screens::SelectCacheError> {
/// // `select.def`'s bytes as the game fetches them, `mugen.cfg`'s language, and the sprites the
/// // motif's portraits show.
/// let portraits = sprites.read_before_a_fight();
/// let mut writer = SelectCacheWriter::new(select_file_bytes, "en", &portraits);
/// for (character, portraits) in characters {
///     writer.add(character, portraits)?;
/// }
/// let bytes = writer.into_bytes()?;
/// let cache = SelectCache::from_bytes(bytes.clone().into())?;
/// cache.check(SelectFileHash::of(select_file_bytes), "en", &portraits)?;
/// # Ok(bytes)
/// # }
/// ```
///
/// - `select_file_bytes` are the bytes of the `select.def` the game will fetch, `language` is
///   `mugen.cfg`'s `[Config] Language`, and `portraits` are the sprites the motif's portraits show
///   ([`PortraitSprites::read_before_a_fight`](crate::PortraitSprites::read_before_a_fight)): the
///   cache is used only while all three still match.
/// - Each character is the [`SelectCharacter`] read from its `.def` with
///   [`SelectCharacter::from_text`], at the path `select.def` names it by once normalised
///   ([`SelectFileLine::definition_path`](crate::SelectFileLine)), in that same language.
/// - Its portraits are those of `portraits` its sprite file has, each decoded from it. One it hasn't
///   is left out, and the game then knows the character lacks it.
///
/// Characters are written in the order added, and their portraits in the order of `portraits`, so
/// the same input always makes the same bytes.
pub struct SelectCacheWriter {
    select_file_hash: SelectFileHash,
    language: String,
    portraits: Vec<SpriteId>,
    characters: Vec<CachedCharacter>,
    sprites: SpriteFileWriter,
}

impl SelectCacheWriter {
    pub fn new(select_file_bytes: &[u8], language: &str, portraits: &[SpriteId]) -> Self {
        Self {
            select_file_hash: SelectFileHash::of(select_file_bytes),
            language: language.to_string(),
            portraits: portraits.to_vec(),
            characters: Vec::new(),
            sprites: SpriteFileWriter::new(),
        }
    }

    /// Adds a character and its portraits. Refused when its path is added already, when a
    /// portrait isn't one of those the cache is made for or comes twice, when a text holds what
    /// the file can't (a NUL byte or a semicolon, or a line break outside the name), or when a
    /// portrait can't be stored.
    pub fn add(
        &mut self,
        character: &SelectCharacter,
        portraits: &[CachedPortrait<'_>],
    ) -> Result<(), SelectCacheError> {
        let path = &character.definition_path;
        if self
            .characters
            .iter()
            .any(|cached| &cached.character.definition_path == path)
        {
            return Err(SelectCacheError::Unwritable(format!("{path} is added twice")));
        }
        if self.characters.len() >= MOST_CHARACTERS {
            return Err(SelectCacheError::Unwritable(format!(
                "more than {MOST_CHARACTERS} characters"
            )));
        }
        for portrait in portraits {
            let id = portrait.id;
            if !self.portraits.contains(&id) {
                return Err(SelectCacheError::Unwritable(format!(
                    "{path}: sprite {},{} isn't a portrait the cache is made for",
                    id.group, id.image
                )));
            }
            if portraits.iter().filter(|other| other.id == id).count() > 1 {
                return Err(SelectCacheError::Unwritable(format!(
                    "{path}: sprite {},{} is given twice",
                    id.group, id.image
                )));
            }
        }
        for text in [Some(path), Some(&character.sprite_file)]
            .into_iter()
            .chain([&character.intro_storyboard, &character.ending_storyboard].map(Option::as_ref))
            .flatten()
            .chain([&self.language])
        {
            check_plain_text(text)?;
        }
        check_quoted_text(&character.name)?;

        let held: Vec<&CachedPortrait<'_>> = self
            .portraits
            .iter()
            .filter_map(|&id| portraits.iter().find(|portrait| portrait.id == id))
            .collect();
        let cached = CachedCharacter::new(
            character.clone(),
            held.iter().map(|portrait| portrait.id).collect(),
            self.characters.len(),
        );
        // A character's portraits go in whole or not at all, so the next one can take its place.
        let checkpoint = self.sprites.checkpoint();
        for (stored, portrait) in cached.stored_ids().zip(&held) {
            if let Err(error) = self.sprites.add(stored, portrait.sprite) {
                self.sprites.rewind(checkpoint);
                return Err(SelectCacheError::Unwritable(format!("{path}: {error}")));
            }
        }
        self.characters.push(cached);
        Ok(())
    }

    /// The file's bytes: the text, a NUL byte, then the sprite file.
    pub fn into_bytes(self) -> Result<Vec<u8>, SelectCacheError> {
        let mut text = String::from(FILE_COMMENT);
        // Writing to a `String` can't fail.
        let _ = writeln!(text, "[{HEADER_SECTION}]");
        let _ = writeln!(text, "{VERSION} = {SELECT_CACHE_VERSION}");
        let _ = writeln!(text, "{SELECT_HASH} = {}", self.select_file_hash);
        let _ = writeln!(text, "{LANGUAGE} = \"{}\"", self.language);
        write_portraits(&mut text, &self.portraits);
        for cached in &self.characters {
            write_character(&mut text, cached);
        }
        let sprites = self
            .sprites
            .into_bytes()
            .map_err(|error| SelectCacheError::Unwritable(error.to_string()))?;
        let mut bytes = text.into_bytes();
        bytes.push(END_OF_TEXT);
        bytes.extend_from_slice(&sprites);
        Ok(bytes)
    }
}

/// A `[Character]` section, each text as it reads back exactly.
fn write_character(text: &mut String, cached: &CachedCharacter) {
    let character = &cached.character;
    let _ = writeln!(text, "\n[{CHARACTER_SECTION}]");
    let _ = writeln!(text, "{DEFINITION} = \"{}\"", character.definition_path);
    let _ = writeln!(text, "{SPRITE_FILE} = \"{}\"", character.sprite_file);
    let _ = writeln!(text, "{NAME} = \"{}\"", escaped(&character.name));
    let _ = writeln!(text, "{LOCAL_WIDTH} = {}", character.local_width);
    let keymap: Vec<String> = character.palette_keymap.iter().map(u8::to_string).collect();
    let _ = writeln!(text, "{PALETTE_KEYMAP} = {}", keymap.join(", "));
    let _ = writeln!(text, "{PALETTES} = {}", character.palettes);
    let defaults: Vec<String> = character.default_palettes.iter().map(u8::to_string).collect();
    let _ = writeln!(text, "{DEFAULT_PALETTES} = {}", defaults.join(", "));
    if let Some(storyboard) = &character.intro_storyboard {
        let _ = writeln!(text, "{INTRO_STORYBOARD} = \"{storyboard}\"");
    }
    if let Some(storyboard) = &character.ending_storyboard {
        let _ = writeln!(text, "{ENDING_STORYBOARD} = \"{storyboard}\"");
    }
    write_portraits(text, &cached.portraits);
}

/// The sprites of `portraits`, when there are any.
fn write_portraits(text: &mut String, portraits: &[SpriteId]) {
    if portraits.is_empty() {
        return;
    }
    let written: Vec<String> = portraits
        .iter()
        .map(|id| format!("{},{}", id.group, id.image))
        .collect();
    let _ = writeln!(text, "{PORTRAITS} = {}", written.join(", "));
}

/// A text written between quotes and read as written, without escapes: a path or the language.
/// The quotes keep its spaces and any quotes of its own.
fn check_plain_text(text: &str) -> Result<(), SelectCacheError> {
    if text.contains(['\n', '\r']) {
        return Err(SelectCacheError::Unwritable(format!("{text:?} holds a line break")));
    }
    check_quoted_text(text)
}

/// What no text of the file can hold: a NUL byte ends the text, and a semicolon starts a comment
/// even between quotes. Neither can come from a `.def`, which is read the same way.
fn check_quoted_text(text: &str) -> Result<(), SelectCacheError> {
    if text.contains(['\0', ';']) {
        return Err(SelectCacheError::Unwritable(format!(
            "{text:?} holds a NUL byte or a semicolon"
        )));
    }
    Ok(())
}

/// `name` with the escapes read between quotes, so it reads back as it is.
fn escaped(name: &str) -> String {
    let mut written = String::with_capacity(name.len());
    for character in name.chars() {
        match character {
            '\\' => written.push_str("\\\\"),
            '"' => written.push_str("\\\""),
            '\n' => written.push_str("\\n"),
            '\t' => written.push_str("\\t"),
            '\r' => written.push_str("\\r"),
            '\u{7}' => written.push_str("\\a"),
            '\u{8}' => written.push_str("\\b"),
            '\u{c}' => written.push_str("\\f"),
            '\u{b}' => written.push_str("\\v"),
            other => written.push(other),
        }
    }
    written
}
