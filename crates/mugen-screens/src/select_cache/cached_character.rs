//! [`CachedCharacter`]: one character a select cache holds.

use mugen_sprites::SpriteId;
use mugen_text::{TextSection, ValueList, ValueSource};

use super::index_keys::{
    DEFAULT_PALETTES, DEFINITION, ENDING_STORYBOARD, INTRO_STORYBOARD, LOCAL_WIDTH, NAME, PALETTES, PALETTE_KEYMAP,
    PORTRAITS, SPRITE_FILE,
};
use super::SelectCacheError;
use crate::select::PALETTE_BUTTON_COUNT;
use crate::SelectCharacter;

/// The first palette, from 0.
const FIRST_PALETTE: u8 = 0;
/// Values a sprite id is written with: its group and its image.
const SPRITE_ID_VALUES: usize = 2;

/// A character as a select cache holds it: what its `.def` says, and which portraits it has.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CachedCharacter {
    /// What it reads as from its `.def`, in the cache's language.
    pub character: SelectCharacter,
    /// The sprites of the cache's [`portraits`](super::SelectCache::portraits) its sprite file
    /// has, each once. One of them not listed isn't in its sprite file.
    pub portraits: Vec<SpriteId>,
    /// Its place among the cache's characters: the group its portraits are stored in.
    stored_group: i32,
}

impl CachedCharacter {
    /// Made for writing, as the `ordinal`-th character.
    pub(super) fn new(character: SelectCharacter, portraits: Vec<SpriteId>, ordinal: usize) -> Self {
        Self {
            character,
            portraits,
            stored_group: ordinal as i32,
        }
    }

    /// Reads a `[Character]` section, the `ordinal`-th of a file that holds the sprites `held`.
    pub(super) fn from_section(
        section: &TextSection,
        ordinal: usize,
        held: &[SpriteId],
    ) -> Result<Self, SelectCacheError> {
        let unreadable = |key: &str| {
            SelectCacheError::Unreadable(format!(
                "line {}: [{}] {key} is missing or invalid",
                section.location().line,
                section.name()
            ))
        };
        let required_text = |key: &str| section.raw(key).map(str::to_string).ok_or_else(|| unreadable(key));
        let optional_text = |key: &str| section.text(key).map(str::to_string);
        let character = SelectCharacter {
            definition_path: required_text(DEFINITION)?,
            sprite_file: section
                .text(SPRITE_FILE)
                .ok_or_else(|| unreadable(SPRITE_FILE))?
                .to_string(),
            name: section
                .unescaped_text(NAME)
                .map(|name| name.into_owned())
                .unwrap_or_default(),
            local_width: section
                .integer(LOCAL_WIDTH)
                .and_then(|width| u32::try_from(width).ok())
                .ok_or_else(|| unreadable(LOCAL_WIDTH))?,
            palette_keymap: section
                .list(PALETTE_KEYMAP)
                .and_then(read_keymap)
                .ok_or_else(|| unreadable(PALETTE_KEYMAP))?,
            palettes: section
                .integer(PALETTES)
                .and_then(|palettes| u32::try_from(palettes).ok())
                .filter(|&palettes| palettes < 1 << PALETTE_BUTTON_COUNT)
                .ok_or_else(|| unreadable(PALETTES))?,
            default_palettes: read_default_palettes(section.list(DEFAULT_PALETTES)),
            intro_storyboard: optional_text(INTRO_STORYBOARD),
            ending_storyboard: optional_text(ENDING_STORYBOARD),
        };
        let portraits = match section.list(PORTRAITS) {
            Some(list) => read_portraits(list)
                .filter(|portraits| portraits.iter().all(|portrait| held.contains(portrait)))
                .ok_or_else(|| unreadable(PORTRAITS))?,
            None => Vec::new(),
        };
        Ok(Self::new(character, portraits, ordinal))
    }

    /// Whether its sprite file has `portrait`, one of those the cache was made for.
    pub fn has(&self, portrait: SpriteId) -> bool {
        self.portraits.contains(&portrait)
    }

    /// Where `portrait` is in the cache's sprite file, when it has it.
    pub(super) fn stored_id(&self, portrait: SpriteId) -> Option<SpriteId> {
        let position = self.portraits.iter().position(|&listed| listed == portrait)?;
        Some(SpriteId::new(self.stored_group, position as i32))
    }

    /// Where each of its portraits is in the cache's sprite file, in the order listed.
    pub(super) fn stored_ids(&self) -> impl Iterator<Item = SpriteId> + '_ {
        (0..self.portraits.len()).map(|position| SpriteId::new(self.stored_group, position as i32))
    }
}

/// Twelve palette numbers, each from 0.
fn read_keymap(list: ValueList<'_>) -> Option<[u8; PALETTE_BUTTON_COUNT]> {
    if list.len() != PALETTE_BUTTON_COUNT {
        return None;
    }
    let mut keymap = [0; PALETTE_BUTTON_COUNT];
    for (index, slot) in keymap.iter_mut().enumerate() {
        let palette = list.integer(index)?;
        *slot = u8::try_from(palette)
            .ok()
            .filter(|&palette| usize::from(palette) < PALETTE_BUTTON_COUNT)?;
    }
    Some(keymap)
}

/// The palettes the computer takes first, each from 0. A cache without them, or with none that
/// is one of the twelve, gives the first palette, as a `.def` without `pal.defaults` does.
fn read_default_palettes(list: Option<ValueList<'_>>) -> Vec<u8> {
    let mut defaults: Vec<u8> = list
        .map(|list| {
            (0..list.len())
                .filter_map(|index| list.integer(index))
                .filter_map(|palette| u8::try_from(palette).ok())
                .filter(|&palette| usize::from(palette) < PALETTE_BUTTON_COUNT)
                .collect()
        })
        .unwrap_or_default();
    if defaults.is_empty() {
        defaults.push(FIRST_PALETTE);
    }
    defaults
}

/// `group, image` pairs, each listed once.
pub(super) fn read_portraits(list: ValueList<'_>) -> Option<Vec<SpriteId>> {
    if !list.len().is_multiple_of(SPRITE_ID_VALUES) {
        return None;
    }
    let mut portraits = Vec::with_capacity(list.len() / SPRITE_ID_VALUES);
    for pair in 0..list.len() / SPRITE_ID_VALUES {
        let first = pair * SPRITE_ID_VALUES;
        let portrait = SpriteId::new(list.integer(first)?, list.integer(first + 1)?);
        if portraits.contains(&portrait) {
            return None;
        }
        portraits.push(portrait);
    }
    Some(portraits)
}
