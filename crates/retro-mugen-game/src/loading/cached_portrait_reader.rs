//! [`CachedPortraitReader`]: a character's portraits decoded from the select cache, in place of
//! reading its sprite file.

use std::sync::Arc;

use mugen_screens::{CachedCharacter, SelectCache};
use mugen_sprites::{PaletteSource, ReadSprite, SpriteId};

/// Decodes the portraits wanted of one character the select cache holds, within a frame's
/// budget of pixels. It answers as a [`SpriteFileReader`](mugen_sprites::SpriteFileReader) would
/// once it has read the file, so the portraits come out the same.
pub(super) struct CachedPortraitReader {
    cache: Arc<SelectCache>,
    character: CachedCharacter,
    /// In the order wanted; each at most once.
    wanted: Vec<SpriteId>,
    /// Decoded, in the order wanted, until taken.
    finished: Vec<ReadSprite>,
    /// Whether a portrait the cache holds didn't decode: the character's own file is read
    /// instead, as it may still be whole.
    damaged: bool,
}

impl CachedPortraitReader {
    pub(super) fn new(cache: Arc<SelectCache>, character: CachedCharacter) -> Self {
        // At most every portrait sprite at once, so wanting and finishing never allocate.
        let most = cache.portraits.len();
        Self {
            cache,
            character,
            wanted: Vec::with_capacity(most),
            finished: Vec::with_capacity(most),
            damaged: false,
        }
    }

    pub(super) fn want(&mut self, id: SpriteId) {
        if !self.wanted.contains(&id) {
            self.wanted.push(id);
        }
    }

    pub(super) fn want_no_sprite_but(&mut self, kept: Option<SpriteId>) {
        self.wanted.retain(|&id| Some(id) == kept);
    }

    /// Whether any sprite wanted isn't decoded yet.
    pub(super) fn is_busy(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Whether a portrait the cache holds failed to decode, so the cache can't be read for this
    /// character any more.
    pub(super) fn is_damaged(&self) -> bool {
        self.damaged
    }

    /// Decodes what is wanted, one sprite after another until `budget` pixels are decoded. A
    /// sprite larger than the budget still takes one frame. A portrait the cache holds that
    /// doesn't decode stops it: see [`Self::is_damaged`].
    pub(super) fn decode_wanted(&mut self, budget: u32) {
        let mut decoded_pixels = 0u32;
        while decoded_pixels < budget && !self.wanted.is_empty() && !self.damaged {
            let id = self.wanted.remove(0);
            let result = self.cache.decode(&self.character, id);
            if result.is_err() && self.character.has(id) {
                self.damaged = true;
                return;
            }
            if let Ok(sprite) = &result {
                decoded_pixels = decoded_pixels.saturating_add(sprite.size.width.saturating_mul(sprite.size.height));
            }
            self.finished.push(ReadSprite {
                id,
                result,
                // Only a fight's reads go by where a palette is; portraits draw in their own.
                palette_source: PaletteSource::Unknown,
            });
        }
    }

    pub(super) fn take_finished(&mut self) -> Option<ReadSprite> {
        (!self.finished.is_empty()).then(|| self.finished.remove(0))
    }
}
