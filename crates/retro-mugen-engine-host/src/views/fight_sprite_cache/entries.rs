//! The sprites a fight's cache knows of: those with an image, those it let go of and can read
//! again, and those that show nothing.

use engine::prelude::*;
use engine::AtlasPageId;
use mugen_sprites::SpriteId;
use retro_mugen_game::IntegerKeyMap;

use super::sources::PaletteKey;
use crate::images::HeldPart;

/// Which sprite an entry is: the slot of its source and the source's generation there, so that a
/// sprite of a source that went never names the next one's, and whether it is a portrait, kept
/// in an atlas of its own and shown in the palette its player chose, or, as its character's
/// face, in the one its remaps draw it in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct EntryKey {
    pub(super) source: u32,
    pub(super) generation: u32,
    pub(super) sprite: SpriteId,
    pub(super) portrait: bool,
}

/// What became of a sprite.
pub(super) enum EntryState {
    /// Not read yet.
    Unread,
    /// Its image is in the cache's atlas.
    Resident(ResidentImage),
    /// Its image was let go of to make room; it is read again when it shows.
    Evicted,
    /// Its file lacks it, it can't be decoded or it is empty: it shows nothing and isn't read
    /// again.
    Missing,
}

/// The engine image of a resident sprite.
pub(super) struct ResidentImage {
    pub(super) image: CachedImage,
    /// The atlas page it lies on, which giving memory back empties; none for an image too large
    /// for a page.
    pub(super) page: Option<AtlasPageId>,
    /// Its palette variants: at most one for each palette of its file's table and one for its
    /// own, so at most thirteen, made the first time it shows in each.
    pub(super) variants: Vec<(PaletteKey, PaletteVariant)>,
}

#[derive(Clone, Copy)]
pub(super) enum CachedImage {
    Indexed(IndexedImage),
    TrueColor(Image),
}

/// A sprite the cache knows of.
pub(super) struct Entry {
    pub(super) key: EntryKey,
    pub(super) state: EntryState,
    /// Its size and axis, as its texture says them.
    pub(super) size: Vec2,
    pub(super) axis: Vec2,
    /// The part of it its image holds.
    pub(super) held: HeldPart,
    /// The frame it was last asked for in, from one; none yet. What a frame asks for isn't let
    /// go of during it, and the page drawn from longest ago goes first.
    pub(super) used_in_frame: u64,
    /// The frame that last kept it from being let go of to make room, drawn or not.
    pub(super) guarded_in_frame: u64,
}

/// Every entry, in slots reused as entries go, and the map that finds them, both reserved for
/// the sprites the fight's files name, so that finding a resident one allocates nothing. Keys are
/// a few integers the cache makes, so the map hashes them cheaply.
#[derive(Default)]
pub(super) struct Entries {
    slots: Vec<Option<Entry>>,
    free: Vec<u32>,
    by_key: IntegerKeyMap<EntryKey, u32>,
}

impl Entries {
    /// Makes room for `more` entries without growing while they come.
    pub(super) fn reserve(&mut self, more: usize) {
        self.slots.reserve(more);
        self.by_key.reserve(more);
    }

    pub(super) fn find(&self, key: &EntryKey) -> Option<u32> {
        self.by_key.get(key).copied()
    }

    /// The entry of `key`, made unread when there is none.
    pub(super) fn find_or_add(&mut self, key: EntryKey) -> (u32, bool) {
        if let Some(&index) = self.by_key.get(&key) {
            return (index, false);
        }
        let entry = Entry {
            key,
            state: EntryState::Unread,
            size: Vec2::ZERO,
            axis: Vec2::ZERO,
            held: HeldPart::whole(Vec2::ZERO),
            used_in_frame: 0,
            guarded_in_frame: 0,
        };
        let index = match self.free.pop() {
            Some(index) => {
                self.slots[index as usize] = Some(entry);
                index
            }
            None => {
                self.slots.push(Some(entry));
                (self.slots.len() - 1) as u32
            }
        };
        self.by_key.insert(key, index);
        (index, true)
    }

    pub(super) fn get(&self, index: u32) -> &Entry {
        self.slots[index as usize].as_ref().expect("a live entry")
    }

    pub(super) fn get_mut(&mut self, index: u32) -> &mut Entry {
        self.slots[index as usize].as_mut().expect("a live entry")
    }

    /// The entry in slot `index`, if one lives there.
    pub(super) fn slot(&self, index: usize) -> Option<&Entry> {
        self.slots.get(index)?.as_ref()
    }

    pub(super) fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Forgets the entry at `index`, giving its slot to the next.
    pub(super) fn remove(&mut self, index: u32) -> Entry {
        let entry = self.slots[index as usize].take().expect("a live entry");
        self.by_key.remove(&entry.key);
        self.free.push(index);
        entry
    }

    /// The indices of live entries, in slot order.
    pub(super) fn indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some())
            .map(|(index, _)| index as u32)
    }
}
