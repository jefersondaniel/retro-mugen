//! [`FightSpriteCache`]: every sprite a fight shows, made when it is to show and let go of when
//! room is needed, within a memory allowance.
//!
//! A fight can show thousands of sprites, more than a low-end device has memory for at once:
//! one community character's take 92 million pixels. The cache keeps each character's sprite file
//! and the fight's effects file for the fight, and makes a sprite's image the first frame that
//! draws it, in one engine atlas for all of them. Images are added only while the atlas stays
//! within its allowance, [`FIGHT_SPRITE_BYTES`] by default; when one doesn't fit, the cache lets go of the images of the
//! atlas page no frame has drawn from for longest, so that the page goes, and a sprite let go of
//! is read again from its file when it next shows. Letting go of single images would free cells
//! a larger sprite can't use, and no memory until a page empties.
//!
//! What a frame draws is never left out: when nothing can be let go of, its sprite is made over
//! the allowance, which is said once a fight, and once it no longer draws it the cache gives the
//! memory back, a page at a time. Before the fight shows, the cache makes what fits of the first
//! frame of each action and the portraits; nothing it prepares ever makes it let go of another.
//!
//! A sprite is drawn in a palette variant of its image for each palette it shows in: the one its
//! player chose, those a remap draws it in, or its own. Survival's members each have their own
//! sprite file; a member's sprites go once another takes its seat and nothing draws them.

mod entries;
mod sources;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::VecDeque;
use std::sync::Arc;

use engine::prelude::*;
use engine::{AtlasAdmission, AtlasConfig, AtlasPageId, AtlasPageMemory, Renderer};
use mugen_fight::{PaletteRemaps, MOST_CHARACTERS};
use mugen_sprites::{Palette as SpritePalette, SpriteFile, SpriteId, SpritePixels};
#[cfg(doc)]
use retro_mugen_game::FIGHT_SPRITE_BYTES;
use retro_mugen_game::{CharacterSprites, FightSprites};

use crate::images::{
    drawn_true_color_image, engine_palette, indexed_image_view, DecodeBuffer, HeldPart, ItemSource, SpriteTexture,
};
use crate::views::background::copy_plan::ANIMATION_MASK;
use entries::{CachedImage, Entries, EntryKey, EntryState, ResidentImage};
use sources::{CachedSource, PaletteKey, SpriteFileSource};

/// How many times one frame may let go of a page, or of an image too large for one, to make
/// room. Each looks at every entry twice; past these, what the frame still lacks is made over
/// the allowance rather than holding the frame, and the memory comes back once it is drawn.
/// Sixteen pages of `SPRITE_PAGE_SIZE` hold 4 MiB of indexed images.
const MOST_EVICTIONS_PER_FRAME: usize = 16;
/// Texels on a side of the sprite atlas's pages. The GPU may still be drawing earlier frames
/// from a page, so new sprites go on pages no frame in flight reads, and a page the cache wants
/// back is freed whole; on a GLES 2 Mali-450, which can't tell when the GPU is done, 512-texel
/// pages left 5 late frames in a fight's first 30 s, where 2048-texel ones left 31.
const SPRITE_PAGE_SIZE: u32 = 512;
/// How many sprites preparing looks at in one frame while the fight waits. Reading and making
/// them took a low-end CPU 8.6 ms a frame on average, before a community fight whose first frames
/// filled the allowance in 109 frames.
const PREPARED_PER_FRAME: usize = 48;
/// How many pixels they may have, as copying them takes time too. A larger image still takes a
/// frame.
const PREPARED_PIXELS_PER_FRAME: u64 = 256 * 1024;
/// While a fight goes on, what is left to prepare, and survival's next member, is prepared this
/// much slower, once a frame, so that the frames of the fight around it keep their time on a
/// low-end CPU.
const PREPARED_WHILE_FIGHTING_SHARE: usize = 8;
/// What a frame's image allocation starts with: most sprites show in one palette.
const USUAL_VARIANTS: usize = 1;
const BYTES_PER_KILOBYTE: u64 = 1024;

/// Whose sprite a frame asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SpriteOwner {
    /// The fight's character at this index.
    Character(usize),
    /// The fight's own effects.
    Effects,
}

/// A sprite as a frame asks for it, found without reading it: which entry, in which palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SpriteKey {
    entry: EntryKey,
    palette: PaletteKey,
}

/// Where the cache keeps a sprite's entry, as [`FightSpriteCache::protect`] found it, so that
/// making its texture the same frame needn't look for it again. Checked against its key, so an
/// entry gone since is looked for by its key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EntrySlot(u32);

/// The source a fight's character shows its sprites from, and the palette its player chose.
struct Binding {
    source: u32,
    chosen_palette: usize,
}

/// The palettes one of a character's portraits shows in.
#[derive(Clone, Copy)]
struct PortraitPalette {
    sprite: SpriteId,
    /// The palette its player chose, which a teammate's portrait shows in.
    chosen: PaletteKey,
    /// The palette the character's remaps draw it in, as last followed, which its face shows
    /// in: the chosen one until they are.
    remapped: PaletteKey,
}

/// What the cache did over a fight, told when it ends.
#[derive(Default)]
struct CacheStats {
    /// The most both atlases took at the end of a frame.
    most_bytes: u64,
    decoded: u64,
    decoded_again: u64,
    let_go: u64,
    /// Frames that ended over the allowance, and by how much at most.
    frames_over: u64,
    most_over: u64,
    /// Whether going over has been said.
    told_over: bool,
}

/// What a fight's sprite cache holds.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct FightHeldBytes {
    /// Its sprites' images, which its allowance bounds: over it only while a frame draws more.
    pub(crate) sprites: u64,
    /// The rest of what the fight shows, held whole while it lasts: the fight screen's portraits,
    /// and, from the fight's view, its stage's and fight screen's images and fonts.
    pub(crate) shown: u64,
    /// The characters' sprite files it reads them from, read into memory.
    pub(crate) files: u64,
    /// Those of them that are mapped, which the system reads in as they are touched.
    pub(crate) mapped_files: u64,
}

/// What to prepare of a fight's sprites, in the order to prepare them.
#[derive(Default)]
pub(crate) struct ToPrepare {
    /// What the fight waits for before it shows.
    pub(crate) waited_for: Vec<(SpriteOwner, SpriteId)>,
    /// What is prepared while it goes on.
    pub(crate) later: Vec<(SpriteOwner, SpriteId)>,
}

/// One sprite to prepare.
#[derive(Clone, Copy)]
struct Prepared {
    source: u32,
    generation: u32,
    sprite: SpriteId,
    palette: PaletteKey,
}

impl Prepared {
    fn entry_key(&self) -> EntryKey {
        EntryKey {
            source: self.source,
            generation: self.generation,
            sprite: self.sprite,
            portrait: false,
        }
    }
}

/// Every sprite a fight shows, in one atlas within its allowance, and the portraits of
/// its fight screen in one of their own, under the same allowance.
pub(crate) struct FightSpriteCache {
    atlas: Atlas,
    portraits: Atlas,
    allowance: u64,
    /// The sprite files, in slots reused as they go.
    sources: Vec<Option<CachedSource>>,
    /// How many sources each slot has had.
    generations: Vec<u32>,
    bindings: [Option<Binding>; MOST_CHARACTERS],
    /// The portraits each character shows, from its source.
    portrait_sprites: [Vec<SpriteId>; MOST_CHARACTERS],
    /// The palettes each character's portraits show in.
    portrait_palettes: [Vec<PortraitPalette>; MOST_CHARACTERS],
    /// The remaps each character's face last followed, `None` before it follows any.
    face_remaps: [Option<PaletteRemaps>; MOST_CHARACTERS],
    /// How many times the palette each character's face shows in has changed.
    face_revisions: [u32; MOST_CHARACTERS],
    /// How many times each character has taken another's sprites, which says what shows it has
    /// to be made again.
    revisions: [u32; MOST_CHARACTERS],
    effects: Option<u32>,
    entries: Entries,
    /// How many more times this frame may let go of a page to make room.
    evictions_left: usize,
    /// The last frame that drew from each of [`pages`](Self::pages), found when a page is to go.
    page_uses: Vec<u64>,
    frame: u64,
    /// Entries of sources that went, and portraits no longer shown, to free once nothing draws
    /// them, by key: freeing a page may forget one first, and its slot go to another.
    retiring: Vec<EntryKey>,
    /// The own palettes of the sprites read this frame, kept until it ends: another request for
    /// one in its own palette then needs no second reading.
    palettes_read: Vec<(EntryKey, Arc<SpritePalette>)>,
    /// What to prepare, and how many of the first the fight waits for.
    preparation: VecDeque<Prepared>,
    held: usize,
    /// The frame that last prepared while the fight went on: hosts ask again after the game
    /// runs, and a frame prepares one share.
    prepared_in_frame: Option<u64>,
    pages: Vec<AtlasPageMemory>,
    /// The pages that hold an image this frame draws, which giving memory back can't empty.
    drawn_pages: Vec<AtlasPageId>,
    /// What each atlas takes, kept between the images the cache adds and lets go of.
    known_bytes: KnownBytes,
    /// What the fight's sprites are decoded into, one after another.
    decode_buffer: DecodeBuffer,
    stats: CacheStats,
}

/// What each of the cache's atlases takes, as the renderer last said, until the cache adds an
/// image to it or unloads one of its images: nothing else changes what an atlas takes, and
/// asking adds up every page of it. Asked at the end of every frame, both atlases took a
/// low-end device 0.15 ms in a browser.
#[derive(Default)]
struct KnownBytes {
    sprites: Option<u64>,
    portraits: Option<u64>,
}

impl FightSpriteCache {
    /// The cache of a fight of `sprites`, whose effects are `effects`. The portraits are made now;
    /// what is `prepared`, from [`prepare`](Self::prepare).
    pub(crate) fn new(
        renderer: &mut Renderer,
        sprites: FightSprites,
        effects: Option<Arc<SpriteFile>>,
        prepared: ToPrepare,
        allowance: u64,
    ) -> anyhow::Result<Self> {
        let mut cache = Self {
            atlas: renderer.create_atlas_with(AtlasConfig {
                page_size: SPRITE_PAGE_SIZE,
            })?,
            portraits: renderer.create_atlas()?,
            allowance,
            sources: Vec::new(),
            generations: Vec::new(),
            bindings: Default::default(),
            portrait_sprites: Default::default(),
            portrait_palettes: Default::default(),
            face_remaps: [None; MOST_CHARACTERS],
            face_revisions: [0; MOST_CHARACTERS],
            revisions: [0; MOST_CHARACTERS],
            effects: None,
            entries: Entries::default(),
            evictions_left: MOST_EVICTIONS_PER_FRAME,
            page_uses: Vec::new(),
            frame: 0,
            retiring: Vec::new(),
            palettes_read: Vec::with_capacity(USUAL_SPRITES_READ_PER_FRAME),
            preparation: VecDeque::new(),
            held: 0,
            prepared_in_frame: None,
            pages: Vec::new(),
            drawn_pages: Vec::new(),
            known_bytes: KnownBytes::default(),
            decode_buffer: DecodeBuffer::default(),
            stats: CacheStats::default(),
        };
        if let Some(file) = effects {
            cache.entries.reserve(file.len());
            cache.effects = Some(cache.add_source(SpriteFileSource::Effects(file)));
        }
        for character in sprites.characters.into_iter().chain(sprites.seats) {
            cache.bind(renderer, character)?;
        }
        let waited_for = cache.queue(prepared.waited_for)?;
        cache.preparation.extend(waited_for);
        cache.held = cache.preparation.len();
        let later = cache.queue(prepared.later)?;
        cache.preparation.extend(later);
        Ok(cache)
    }

    /// The characters of a member of survival's computer team that took their seats: they show
    /// from now on, the sprites of the ones before go once nothing draws them, and what is
    /// `prepared` of the new member comes before what is left to prepare, while the fight goes on.
    pub(crate) fn arrive(
        &mut self,
        renderer: &mut Renderer,
        sprites: Vec<CharacterSprites>,
        prepared: ToPrepare,
    ) -> anyhow::Result<()> {
        for character in sprites {
            self.bind(renderer, character)?;
        }
        let mut first = self.queue(prepared.waited_for)?;
        first.extend(self.queue(prepared.later)?);
        for prepared in first.into_iter().rev() {
            self.preparation.push_front(prepared);
        }
        Ok(())
    }

    /// How many times the fight's character at `character` has taken another's sprites.
    pub(crate) fn revision(&self, character: usize) -> u32 {
        self.revisions[character]
    }

    /// How many times the palette the face of the fight's character at `character` shows in has
    /// changed: what shows its face takes [`face_texture`](Self::face_texture) again when it does.
    pub(crate) fn face_revision(&self, character: usize) -> u32 {
        self.face_revisions[character]
    }

    /// Has the face of the fight's character at `character`, its portraits as the fight screen
    /// shows them for the player it is, follow `remaps`, its player's `RemapPal`: each shows in
    /// the palette they draw the character's sprites in, its variant made the first time that
    /// palette appears, so that showing it makes nothing. Follows Ikemen-GO, which draws a
    /// fight-screen face through its character's remaps. Called before the fight screen shows,
    /// each frame; nothing is looked at again while the remaps stay the same.
    pub(crate) fn follow_face_remaps(
        &mut self,
        renderer: &mut Renderer,
        character: usize,
        remaps: &PaletteRemaps,
    ) -> anyhow::Result<()> {
        let Some((slot, chosen)) = self
            .bindings
            .get(character)
            .and_then(Option::as_ref)
            .map(|binding| (binding.source, binding.chosen_palette))
        else {
            return Ok(());
        };
        if self.face_remaps[character].as_ref() == Some(remaps) {
            return Ok(());
        }
        self.face_remaps[character] = Some(*remaps);
        let mut changed = false;
        for at in 0..self.portrait_palettes[character].len() {
            let shown = self.portrait_palettes[character][at];
            let source = self.sources[slot as usize].as_mut().expect("a bound source");
            let palette = source.palette_key(shown.sprite, chosen, Some(remaps))?;
            if palette == shown.remapped {
                continue;
            }
            let key = EntryKey {
                source: slot,
                generation: source.generation,
                sprite: shown.sprite,
                portrait: true,
            };
            let Some(index) = self.entries.find(&key) else {
                continue;
            };
            self.variant(renderer, index, palette, None)?;
            self.portrait_palettes[character][at].remapped = palette;
            changed = true;
        }
        if changed {
            self.face_revisions[character] = self.face_revisions[character].wrapping_add(1);
        }
        Ok(())
    }

    /// `sprite` as `owner` shows it, in the palette `remaps` draw it in, or the one a round starts
    /// it in when there are none, found without reading it. `None` for a character the fight
    /// hasn't.
    pub(crate) fn key(
        &mut self,
        owner: SpriteOwner,
        sprite: SpriteId,
        remaps: Option<&PaletteRemaps>,
    ) -> anyhow::Result<Option<SpriteKey>> {
        let (slot, chosen) = match owner {
            SpriteOwner::Character(character) => match self.bindings.get(character).and_then(Option::as_ref) {
                Some(binding) => (binding.source, binding.chosen_palette),
                None => return Ok(None),
            },
            SpriteOwner::Effects => match self.effects {
                Some(slot) => (slot, 0),
                None => return Ok(None),
            },
        };
        let source = self.sources[slot as usize].as_mut().expect("a bound source");
        let palette = source.palette_key(sprite, chosen, remaps)?;
        Ok(Some(SpriteKey {
            entry: EntryKey {
                source: slot,
                generation: source.generation,
                sprite,
                portrait: false,
            },
            palette,
        }))
    }

    /// Starts a frame: what it asks for from now on isn't let go of during it.
    pub(crate) fn begin_frame(&mut self) {
        self.frame += 1;
        self.evictions_left = MOST_EVICTIONS_PER_FRAME;
    }

    /// Keeps `key`'s image, if it has one, from being let go of to make room this frame, without
    /// counting it as drawn: a request `LayeredSpriteMax` leaves out doesn't keep its memory from
    /// coming back. Where its entry is, when the cache knows the sprite.
    pub(crate) fn protect(&mut self, key: SpriteKey) -> Option<EntrySlot> {
        let index = self.entries.find(&key.entry)?;
        let frame = self.frame;
        self.entries.get_mut(index).guarded_in_frame = frame;
        Some(EntrySlot(index))
    }

    /// `key`'s texture, which a frame draws: made now when it has none, over the allowance when
    /// nothing can be let go of. `None` for a sprite that shows nothing, which isn't read again.
    /// `found` is where [`protect`](Self::protect) found its entry this frame, if it did.
    pub(crate) fn texture(
        &mut self,
        renderer: &mut Renderer,
        key: SpriteKey,
        found: Option<EntrySlot>,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let still_there = found.filter(|slot| {
            self.entries
                .slot(slot.0 as usize)
                .is_some_and(|entry| entry.key == key.entry)
        });
        let index = match still_there {
            Some(slot) => slot.0,
            None => self.entries.find_or_add(key.entry).0,
        };
        let frame = self.frame;
        let entry = self.entries.get_mut(index);
        entry.guarded_in_frame = frame;
        entry.used_in_frame = frame;
        let mut own = None;
        if matches!(self.entries.get(index).state, EntryState::Unread | EntryState::Evicted) {
            let made = self.admit(renderer, index, true)?;
            if !made.resident {
                return Ok(None);
            }
            if let Some(palette) = &made.own_palette {
                self.palettes_read.push((key.entry, Arc::clone(palette)));
            }
            own = made.own_palette;
        }
        self.variant(renderer, index, key.palette, own.as_ref())
    }

    /// The texture of the portrait `sprite` of the fight's character at `character` as a
    /// teammate's portrait shows it. Made when the character took its seat, in the palette its
    /// player chose, as the character's own sprites on that palette show in, whatever its remaps:
    /// Ikemen-GO draws a teammate's portrait in the palette its player chose. Two characters of
    /// one file that chose different palettes show the one image in their own palettes.
    pub(crate) fn portrait_texture(&self, character: usize, sprite: SpriteId) -> Option<SpriteTexture> {
        self.portrait_in(character, sprite, |shown| shown.chosen)
    }

    /// The texture of the portrait `sprite` of the fight's character at `character` as its face
    /// on the fight screen shows it: in the palette its remaps drew it in when they were last
    /// followed ([`follow_face_remaps`](Self::follow_face_remaps)), the one its player chose
    /// before.
    pub(crate) fn face_texture(&self, character: usize, sprite: SpriteId) -> Option<SpriteTexture> {
        self.portrait_in(character, sprite, |shown| shown.remapped)
    }

    /// The texture of the portrait `sprite` of the fight's character at `character`, in the
    /// palette `pick` chooses of those it shows in.
    fn portrait_in(
        &self,
        character: usize,
        sprite: SpriteId,
        pick: fn(&PortraitPalette) -> PaletteKey,
    ) -> Option<SpriteTexture> {
        let binding = self.bindings.get(character)?.as_ref()?;
        let source = self.sources[binding.source as usize].as_ref()?;
        let key = EntryKey {
            source: binding.source,
            generation: source.generation,
            sprite,
            portrait: true,
        };
        let entry = self.entries.get(self.entries.find(&key)?);
        let EntryState::Resident(resident) = &entry.state else {
            return None;
        };
        let source = match resident.image {
            CachedImage::TrueColor(image) => ItemSource::Image(image),
            CachedImage::Indexed(_) => {
                let shown = self.portrait_palettes.get(character)?;
                let palette = pick(shown.iter().find(|shown| shown.sprite == sprite)?);
                let &(_, variant) = resident.variants.iter().find(|(made, _)| *made == palette)?;
                ItemSource::PaletteVariant(variant)
            }
        };
        Some(SpriteTexture {
            source,
            size: entry.size,
            axis: entry.axis,
            held: entry.held,
        })
    }

    /// Prepares the next of what the fight may show, a share at a time: the sprites the fight
    /// waits for, then, while it goes on, the others, and those of a member that arrived first.
    /// One that wouldn't fit is passed over, read only when it shows: preparing never lets go of
    /// another sprite nor goes over the allowance. True while the fight waits.
    pub(crate) fn prepare(&mut self, renderer: &mut Renderer) -> anyhow::Result<bool> {
        let share = if self.held > 0 {
            1
        } else {
            if self.preparation.is_empty() || self.prepared_in_frame == Some(self.frame) {
                return Ok(false);
            }
            self.prepared_in_frame = Some(self.frame);
            PREPARED_WHILE_FIGHTING_SHARE
        };
        let (most_looks, most_pixels) = (PREPARED_PER_FRAME / share, PREPARED_PIXELS_PER_FRAME / share as u64);
        let mut pixels = 0;
        for _ in 0..most_looks {
            let Some(next) = self.preparation.pop_front() else {
                break;
            };
            self.held = self.held.saturating_sub(1);
            if self.prepare_one(renderer, next)? {
                let size = self
                    .entries
                    .get(self.entries.find(&next.entry_key()).expect("just made"))
                    .size;
                pixels += (size.x * size.y) as u64;
                if pixels >= most_pixels {
                    break;
                }
            }
        }
        Ok(self.held > 0)
    }

    /// Makes `next`'s image, or its variant in another palette, if it fits. Whether it read it.
    fn prepare_one(&mut self, renderer: &mut Renderer, next: Prepared) -> anyhow::Result<bool> {
        let Some(source) = self.sources[next.source as usize].as_ref() else {
            return Ok(false);
        };
        if source.generation != next.generation || source.retired {
            return Ok(false);
        }
        let key = next.entry_key();
        if let Some(index) = self.entries.find(&key) {
            // Made already, for this or a character that shares its file: its variant in this
            // palette needs no reading.
            if let (EntryState::Resident(_), PaletteKey::Table(_)) = (&self.entries.get(index).state, next.palette) {
                self.variant(renderer, index, next.palette, None)?;
            }
            return Ok(false);
        }
        // Its header says what it takes: one that can't fit isn't read. What the atlas's pages
        // have free counts as room too, which a sprite may not fit in whole: then it is read and
        // passed over. Only pages no frame on the GPU still reads take images, so only their
        // free bytes count, summed only for a sprite the allowance hasn't room for.
        let Some(needed) = source.footprint(next.sprite).map(|footprint| footprint.bytes()) else {
            return Ok(false);
        };
        let left = self.allowance.saturating_sub(self.total_bytes(renderer)?);
        if needed > left && needed > left.saturating_add(renderer.atlas_memory(self.atlas)?.idle_free_bytes) {
            return Ok(false);
        }
        let (index, _) = self.entries.find_or_add(key);
        let made = self.admit(renderer, index, false)?;
        if !made.resident {
            self.forget_if_unread(index);
            return Ok(false);
        }
        self.variant(renderer, index, next.palette, made.own_palette.as_ref())?;
        // While the fight goes on, a share is prepared a frame, and the frame may then ask for it
        // in its own palette: what was read stays until the frame ends.
        if let (0, Some(palette)) = (self.held, made.own_palette) {
            self.palettes_read.push((key, palette));
        }
        Ok(true)
    }

    /// Ends a frame, once every pool has shown what it shows and hidden the rest: lets go of what
    /// sources that went still had, and gives back what is over the allowance.
    pub(crate) fn end_frame(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.palettes_read.clear();
        let mut kept = 0;
        for at in 0..self.retiring.len() {
            let key = self.retiring[at];
            if !self.retire_entry(renderer, key)? {
                self.retiring[kept] = key;
                kept += 1;
            }
        }
        self.retiring.truncate(kept);
        let total = self.total_bytes(renderer)?;
        self.stats.most_bytes = self.stats.most_bytes.max(total);
        if total <= self.allowance {
            return Ok(());
        }
        let over = total - self.allowance;
        self.stats.frames_over += 1;
        self.stats.most_over = self.stats.most_over.max(over);
        if !self.stats.told_over {
            self.stats.told_over = true;
            engine::log::warn!(
                "a fight frame needed its sprites to take {} kB, {} kB over the {} kB they have; \
                 the memory goes back as they stop showing",
                total / BYTES_PER_KILOBYTE,
                over / BYTES_PER_KILOBYTE,
                self.allowance / BYTES_PER_KILOBYTE,
            );
        }
        self.reclaim(renderer)
    }

    /// What its sprites' and portraits' atlases take now, and the sprite files it keeps.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> FightHeldBytes {
        let atlas_bytes = |atlas| renderer.atlas_memory(atlas).map_or(0, |memory| memory.total_bytes());
        let (mut files, mut mapped_files) = (0, 0);
        for source in self.sources.iter().flatten() {
            match source.file_is_mapped() {
                true => mapped_files += source.file_bytes() as u64,
                false => files += source.file_bytes() as u64,
            }
        }
        FightHeldBytes {
            sprites: atlas_bytes(self.atlas),
            shown: atlas_bytes(self.portraits),
            files,
            mapped_files,
        }
    }

    /// Frees both atlases, with every item still showing them, and tells what the cache did.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let source_bytes: usize = self.sources.iter().flatten().map(CachedSource::file_bytes).sum();
        let stats = &self.stats;
        engine::log::info!(
            "the fight's sprites took {} kB at most of {} kB; {} were read, {} of them again after \
             being let go of, {} let go of; {} frames went over, by {} kB at most; their files \
             take {} kB, the palette pages {} kB; {} writes went into textures the GPU was reading",
            stats.most_bytes / BYTES_PER_KILOBYTE,
            self.allowance / BYTES_PER_KILOBYTE,
            stats.decoded,
            stats.decoded_again,
            stats.let_go,
            stats.frames_over,
            stats.most_over / BYTES_PER_KILOBYTE,
            source_bytes as u64 / BYTES_PER_KILOBYTE,
            renderer.palette_memory().page_bytes / BYTES_PER_KILOBYTE,
            renderer.busy_texture_writes(),
        );
        renderer.destroy_atlas(self.portraits)?;
        renderer.destroy_atlas(self.atlas)
    }

    /// Shows `sprites`' characters from their file from now on, with its portraits made now.
    fn bind(&mut self, renderer: &mut Renderer, sprites: CharacterSprites) -> anyhow::Result<()> {
        let shared = self.sources.iter().position(|source| {
            source.as_ref().is_some_and(|source| {
                !source.retired && matches!(&source.file, SpriteFileSource::Character(kept) if **kept == sprites.source)
            })
        });
        let slot = match shared {
            Some(slot) => slot as u32,
            None => self.add_source(SpriteFileSource::Character(Box::new(sprites.source))),
        };
        let mut replaced = Vec::new();
        for (&character, &chosen) in sprites.characters.iter().zip(&sprites.chosen_palettes) {
            if character >= MOST_CHARACTERS {
                continue;
            }
            let before = self.bindings[character]
                .replace(Binding {
                    source: slot,
                    chosen_palette: chosen,
                })
                .map(|before| before.source);
            let portraits = std::mem::replace(&mut self.portrait_sprites[character], sprites.portraits.clone());
            self.portrait_palettes[character].clear();
            self.face_remaps[character] = None;
            if let Some(before) = before {
                self.revisions[character] = self.revisions[character].wrapping_add(1);
                replaced.push(before);
                for portrait in portraits {
                    self.unpin(before, portrait);
                }
            }
            for &portrait in &sprites.portraits {
                self.pin(renderer, slot, character, portrait)?;
            }
        }
        for source in replaced {
            let still_shown = self.bindings.iter().flatten().any(|binding| binding.source == source);
            if source != slot && !still_shown {
                self.retire(source);
            }
        }
        Ok(())
    }

    fn add_source(&mut self, file: SpriteFileSource) -> u32 {
        let slot = match self.sources.iter().position(Option::is_none) {
            Some(slot) => slot,
            None => {
                self.sources.push(None);
                self.generations.push(0);
                self.sources.len() - 1
            }
        };
        self.generations[slot] = self.generations[slot].wrapping_add(1);
        if let SpriteFileSource::Character(_) = &file {
            // A character's actions name around a thousand sprites.
            self.entries.reserve(USUAL_CHARACTER_SPRITES);
        }
        self.sources[slot] = Some(CachedSource::new(file, self.generations[slot]));
        slot as u32
    }

    /// Makes the portrait `sprite` of the source in `slot`, kept while it is shown, in the palette
    /// the fight's character at `character`, bound to it, shows it in: the palette its player
    /// chose, which its face shows in too until it follows its remaps.
    fn pin(&mut self, renderer: &mut Renderer, slot: u32, character: usize, sprite: SpriteId) -> anyhow::Result<()> {
        let generation = self.sources[slot as usize].as_ref().expect("a bound source").generation;
        let key = EntryKey {
            source: slot,
            generation,
            sprite,
            portrait: true,
        };
        let (index, added) = self.entries.find_or_add(key);
        self.retiring.retain(|&retiring| retiring != key);
        let mut own = None;
        if added {
            let made = self.admit(renderer, index, true)?;
            if !made.resident {
                return Ok(());
            }
            own = made.own_palette;
        }
        // One its file lacks, or that shows nothing, has no palette to show in.
        if !matches!(self.entries.get(index).state, EntryState::Resident(_)) {
            return Ok(());
        }
        let chosen = self.bindings[character]
            .as_ref()
            .map_or(0, |binding| binding.chosen_palette);
        let source = self.sources[slot as usize].as_mut().expect("a bound source");
        let palette = source.portrait_palette_key(sprite, chosen)?;
        self.portrait_palettes[character].push(PortraitPalette {
            sprite,
            chosen: palette,
            remapped: palette,
        });
        // Made now, for this or another character of the file, so the portrait shows once a view
        // asks for its texture.
        self.variant(renderer, index, palette, own.as_ref())?;
        Ok(())
    }

    /// Lets the portrait `sprite` of the source in `slot` go once nothing draws it.
    fn unpin(&mut self, slot: u32, sprite: SpriteId) {
        let Some(source) = self.sources[slot as usize].as_ref() else {
            return;
        };
        let key = EntryKey {
            source: slot,
            generation: source.generation,
            sprite,
            portrait: true,
        };
        let still_shown = self
            .bindings
            .iter()
            .zip(&self.portrait_sprites)
            .any(|(binding, portraits)| {
                binding.as_ref().is_some_and(|binding| binding.source == slot) && portraits.contains(&sprite)
            });
        if self.entries.find(&key).is_some() && !still_shown && !self.retiring.contains(&key) {
            self.retiring.push(key);
        }
    }

    /// The source in `slot` shows no character any more: what it read and doesn't show goes now,
    /// the rest once nothing draws it.
    fn retire(&mut self, slot: u32) {
        let Some(source) = self.sources[slot as usize].as_mut() else {
            return;
        };
        source.retired = true;
        let generation = source.generation;
        let of_source: Vec<u32> = self
            .entries
            .indices()
            .filter(|&index| {
                let key = self.entries.get(index).key;
                key.source == slot && key.generation == generation
            })
            .collect();
        for index in of_source {
            if matches!(self.entries.get(index).state, EntryState::Resident(_)) {
                let key = self.entries.get(index).key;
                if !self.retiring.contains(&key) {
                    self.retiring.push(key);
                }
            } else {
                self.forget(index);
            }
        }
        self.preparation
            .retain(|prepared| !(prepared.source == slot && prepared.generation == generation));
        self.free_source_if_unused(slot);
    }

    /// Reads the sprite of the entry at `index` and makes its image. One prepared, not
    /// `required`, is made only where it fits without letting go of another; one a frame draws is
    /// made over the allowance when nothing can be let go of. Not resident when it shows nothing,
    /// or didn't fit.
    fn admit(&mut self, renderer: &mut Renderer, index: u32, required: bool) -> anyhow::Result<Made> {
        let entry = self.entries.get(index);
        let key = entry.key;
        let again = matches!(entry.state, EntryState::Evicted);
        let source = self.sources[key.source as usize]
            .as_mut()
            .expect("an entry's source lives");
        let decoded = match source.decode(key.sprite, self.decode_buffer.held()) {
            Some(decoded) if decoded.sprite.size.width > 0 && decoded.sprite.size.height > 0 => Some(decoded),
            Some(empty) => {
                self.decode_buffer.give_back_unmade(empty.sprite);
                None
            }
            None => None,
        };
        let Some(decoded) = decoded else {
            self.settle_new(index);
            self.entries.get_mut(index).state = EntryState::Missing;
            return Ok(Made::NOTHING);
        };
        let sprite = decoded.sprite;
        let size = Vec2::new(sprite.size.width as f32, sprite.size.height as f32);
        let axis = Vec2::new(sprite.axis.x as f32, sprite.axis.y as f32);
        let mut held = HeldPart::whole(size);
        let mut own_palette = None;
        // The indices the image is made from, lent to the engine and given back once it is made.
        let mut indices = Vec::new();
        let mut data = match sprite.pixels {
            SpritePixels::Indexed {
                indices: decoded,
                palette,
                largest_index,
            } => {
                own_palette = Some(palette);
                indices = decoded;
                AdmittedData::Indexed(indexed_image_view(sprite.size, &indices, largest_index)?)
            }
            SpritePixels::TrueColor { rgba, opaque } => {
                let (part, data) = drawn_true_color_image(sprite.size, rgba, opaque)?;
                held = part;
                AdmittedData::TrueColor(data)
            }
        };
        let atlas = if key.portrait { self.portraits } else { self.atlas };
        let image = loop {
            // What the other atlas takes: the portraits' for a sprite, the sprites' for a
            // portrait.
            let limit = self
                .allowance
                .saturating_sub(self.atlas_bytes(renderer, !key.portrait)?);
            // One that doesn't fit changes nothing.
            let full = match data {
                AdmittedData::Indexed(view) => {
                    match renderer.try_create_indexed_image_in_from_view(atlas, view, limit)? {
                        AtlasAdmission::Created(image) => break CachedImage::Indexed(image),
                        AtlasAdmission::Full(indexed) => AdmittedData::Indexed(indexed),
                    }
                }
                AdmittedData::TrueColor(rgba) => match renderer.try_create_image_in(atlas, rgba, limit)? {
                    AtlasAdmission::Created(image) => break CachedImage::TrueColor(image),
                    AtlasAdmission::Full(rgba) => AdmittedData::TrueColor(rgba),
                },
            };
            if !required {
                self.decode_buffer.give_back(indices);
                return Ok(Made::NOTHING);
            }
            if !key.portrait && self.evict_coldest(renderer)? {
                data = full;
                continue;
            }
            // Nothing can go: what a frame draws is made over the allowance.
            break match full {
                AdmittedData::Indexed(view) => {
                    CachedImage::Indexed(renderer.create_indexed_image_in_from_view(atlas, view)?)
                }
                AdmittedData::TrueColor(rgba) => CachedImage::TrueColor(renderer.create_image_in(atlas, rgba)?),
            };
        };
        self.decode_buffer.give_back(indices);
        self.atlas_changed(key.portrait);
        let page = match image {
            CachedImage::Indexed(image) => renderer.indexed_image_atlas_page(image),
            CachedImage::TrueColor(image) => renderer.image_atlas_page(image),
        };
        self.settle_new(index);
        self.stats.decoded += 1;
        if again {
            self.stats.decoded_again += 1;
        }
        let entry = self.entries.get_mut(index);
        entry.size = size;
        entry.axis = axis;
        entry.held = held;
        entry.state = EntryState::Resident(ResidentImage {
            image,
            page,
            variants: Vec::with_capacity(USUAL_VARIANTS),
        });
        Ok(Made {
            resident: true,
            own_palette,
        })
    }

    /// The texture of the resident entry at `index` in `palette`, its variant made the first
    /// time, from `own`, its own palette, when it was just read.
    fn variant(
        &mut self,
        renderer: &mut Renderer,
        index: u32,
        palette: PaletteKey,
        own: Option<&Arc<SpritePalette>>,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let entry = self.entries.get(index);
        let (size, axis, held, key) = (entry.size, entry.axis, entry.held, entry.key);
        let EntryState::Resident(resident) = &entry.state else {
            return Ok(None);
        };
        let image = match resident.image {
            CachedImage::TrueColor(image) => {
                return Ok(Some(SpriteTexture {
                    source: ItemSource::Image(image),
                    size,
                    axis,
                    held,
                }))
            }
            CachedImage::Indexed(image) => image,
        };
        if let Some(&(_, variant)) = resident.variants.iter().find(|(made, _)| *made == palette) {
            return Ok(Some(SpriteTexture {
                source: ItemSource::PaletteVariant(variant),
                size,
                axis,
                held,
            }));
        }
        let engine = match palette {
            PaletteKey::Table(place) => self.sources[key.source as usize]
                .as_ref()
                .expect("an entry's source lives")
                .table_palette(place),
            PaletteKey::Own => match own.cloned().or_else(|| self.palette_read(key)) {
                Some(own) => engine_palette(&own)?,
                None => {
                    // Its own palette isn't kept with each image: a sprite read in one palette
                    // shows in its own in a later frame rarely, so it is read again then.
                    self.stats.decoded += 1;
                    self.stats.decoded_again += 1;
                    let source = self.sources[key.source as usize]
                        .as_mut()
                        .expect("an entry's source lives");
                    match source
                        .decode(key.sprite, self.decode_buffer.held())
                        .map(|decoded| decoded.sprite.pixels)
                    {
                        Some(SpritePixels::Indexed { palette, indices, .. }) => {
                            self.decode_buffer.give_back(indices);
                            engine_palette(&palette)?
                        }
                        Some(SpritePixels::TrueColor { .. }) | None => return Ok(None),
                    }
                }
            },
        };
        let variant = renderer.palette_variant(image, engine, ANIMATION_MASK)?;
        if let EntryState::Resident(resident) = &mut self.entries.get_mut(index).state {
            resident.variants.push((palette, variant));
        }
        Ok(Some(SpriteTexture {
            source: ItemSource::PaletteVariant(variant),
            size,
            axis,
            held,
        }))
    }

    /// Lets go of the images of the atlas page no frame has drawn from for longest, or of the
    /// image too large for a page no frame drew for longest, whichever was drawn longer ago. One
    /// drawn this frame or the last isn't let go of: the pools may still show it. False when every
    /// one was, or this frame has let go of as many as it may.
    fn evict_coldest(&mut self, renderer: &mut Renderer) -> anyhow::Result<bool> {
        if self.evictions_left == 0 {
            return Ok(false);
        }
        self.evictions_left -= 1;
        renderer.atlas_pages(self.atlas, &mut self.pages)?;
        self.page_uses.clear();
        self.page_uses.resize(self.pages.len(), NEVER_DRAWN);
        let frame = self.frame;
        let mut coldest_alone: Option<(u32, u64)> = None;
        // Images made one after another mostly lie on the same page, so it is looked for only
        // where the last one's isn't it.
        let mut at = 0;
        for index in 0..self.entries.slot_count() {
            let Some(entry) = self.entries.slot(index) else {
                continue;
            };
            let EntryState::Resident(resident) = &entry.state else {
                continue;
            };
            if entry.key.portrait {
                continue;
            }
            // What this frame keeps counts as drawn now, which can't go.
            let used = if entry.guarded_in_frame == frame {
                frame
            } else {
                entry.used_in_frame
            };
            match resident.page {
                Some(page) => {
                    if self.pages.get(at).is_none_or(|known| known.page != page) {
                        let Some(found) = self.pages.iter().position(|known| known.page == page) else {
                            continue;
                        };
                        at = found;
                    }
                    self.page_uses[at] = self.page_uses[at].max(used);
                }
                None if !drawn_lately(used, frame) && coldest_alone.is_none_or(|(_, coldest)| used < coldest) => {
                    coldest_alone = Some((index as u32, used));
                }
                None => {}
            }
        }
        let coldest_page = self
            .pages
            .iter()
            .zip(&self.page_uses)
            .filter(|(page, &used)| page.images > 0 && !drawn_lately(used, frame))
            .min_by_key(|(_, &used)| used)
            .map(|(page, &used)| (page.page, used));
        match (coldest_page, coldest_alone) {
            (Some((_, page_used)), Some((alone, alone_used))) if alone_used <= page_used => {
                self.release(renderer, alone)
            }
            (None, Some((alone, _))) => self.release(renderer, alone),
            (Some((page, _)), _) => {
                let mut released = false;
                for index in 0..self.entries.slot_count() {
                    let on_page = self.entries.slot(index).is_some_and(|entry| {
                        matches!(&entry.state, EntryState::Resident(resident) if resident.page == Some(page))
                            && !entry.key.portrait
                    });
                    if on_page {
                        released |= self.release(renderer, index as u32)?;
                    }
                }
                Ok(released)
            }
            (None, None) => Ok(false),
        }
    }

    /// Frees images no frame drew lately so that the cache comes back within its allowance: those
    /// too large for a page, which give their bytes back at once, until it is within, and those
    /// of the page with the fewest images' bytes among those nothing drawn now lies on, so that
    /// the page goes. Two walks over the entries, only in a frame that ended over.
    fn reclaim(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        renderer.atlas_pages(self.atlas, &mut self.pages)?;
        let frame = self.frame;
        self.drawn_pages.clear();
        for index in 0..self.entries.slot_count() {
            let Some(entry) = self.entries.slot(index) else {
                continue;
            };
            if let EntryState::Resident(ResidentImage { page: Some(page), .. }) = &entry.state {
                if entry.used_in_frame == frame && !self.drawn_pages.contains(page) {
                    self.drawn_pages.push(*page);
                }
            }
        }
        let target = self
            .pages
            .iter()
            .filter(|page| page.images > 0 && !self.drawn_pages.contains(&page.page))
            .min_by_key(|page| page.cell_bytes)
            .map(|page| page.page);
        for index in 0..self.entries.slot_count() {
            let Some(entry) = self.entries.slot(index) else {
                continue;
            };
            let EntryState::Resident(resident) = &entry.state else {
                continue;
            };
            let standalone = resident.page.is_none();
            let reclaimed = standalone || (resident.page.is_some() && resident.page == target);
            if !reclaimed || entry.key.portrait || entry.used_in_frame == frame {
                continue;
            }
            let freed = self.release(renderer, index as u32)?;
            if freed && standalone && self.total_bytes(renderer)? <= self.allowance {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Frees the image of the entry at `index` unless something draws it, and says whether it
    /// did. An entry of a source that went is forgotten; another is read again when it shows.
    fn release(&mut self, renderer: &mut Renderer, index: u32) -> anyhow::Result<bool> {
        let entry = self.entries.get(index);
        let EntryState::Resident(resident) = &entry.state else {
            return Ok(true);
        };
        let freed = match resident.image {
            CachedImage::Indexed(image) => renderer.unload_indexed_image_if_unused(image)?,
            CachedImage::TrueColor(image) => renderer.unload_image_if_unused(image)?,
        };
        if !freed {
            return Ok(false);
        }
        let key = entry.key;
        self.atlas_changed(key.portrait);
        self.stats.let_go += 1;
        let gone = key.portrait
            || self.sources[key.source as usize]
                .as_ref()
                .is_none_or(|source| source.retired || source.generation != key.generation);
        if gone {
            self.forget(index);
        } else {
            self.entries.get_mut(index).state = EntryState::Evicted;
        }
        Ok(true)
    }

    /// Lets go of the retiring entry `key` unless something still draws it, and forgets it. True
    /// when it is gone, or was already.
    fn retire_entry(&mut self, renderer: &mut Renderer, key: EntryKey) -> anyhow::Result<bool> {
        let Some(index) = self.entries.find(&key) else {
            return Ok(true);
        };
        if !self.release(renderer, index)? {
            return Ok(false);
        }
        // An entry with no image, or one release kept to read again, goes too.
        if self.entries.find(&key).is_some() {
            self.forget(index);
        }
        Ok(true)
    }

    /// The own palette of `key`'s sprite, if this frame read it.
    fn palette_read(&self, key: EntryKey) -> Option<Arc<SpritePalette>> {
        self.palettes_read
            .iter()
            .find(|(read, _)| *read == key)
            .map(|(_, palette)| Arc::clone(palette))
    }

    /// Counts a just-read entry with its source the first time it is settled.
    fn settle_new(&mut self, index: u32) {
        if matches!(self.entries.get(index).state, EntryState::Unread) {
            let source = self.entries.get(index).key.source;
            self.count_entry(source, 1);
        }
    }

    fn count_entry(&mut self, slot: u32, entries: u32) {
        if let Some(source) = self.sources[slot as usize].as_mut() {
            source.entries += entries;
        }
    }

    /// Forgets an entry nothing will draw or read again, and its source once it has none.
    fn forget(&mut self, index: u32) {
        let entry = self.entries.remove(index);
        if matches!(entry.state, EntryState::Unread) {
            return;
        }
        let slot = entry.key.source;
        if let Some(source) = self.sources[slot as usize].as_mut() {
            source.entries = source.entries.saturating_sub(1);
        }
        self.free_source_if_unused(slot);
    }

    /// Forgets an entry made for preparing that never was.
    fn forget_if_unread(&mut self, index: u32) {
        if matches!(self.entries.get(index).state, EntryState::Unread) {
            self.entries.remove(index);
        }
    }

    fn free_source_if_unused(&mut self, slot: u32) {
        let unused = self.sources[slot as usize]
            .as_ref()
            .is_some_and(|source| source.retired && source.entries == 0);
        if unused {
            self.sources[slot as usize] = None;
        }
    }

    /// `sprites` as the cache prepares them, those of characters it hasn't left out.
    fn queue(&mut self, sprites: Vec<(SpriteOwner, SpriteId)>) -> anyhow::Result<Vec<Prepared>> {
        let mut queued = Vec::with_capacity(sprites.len());
        for (owner, sprite) in sprites {
            if let Some(key) = self.key(owner, sprite, None)? {
                queued.push(Prepared {
                    source: key.entry.source,
                    generation: key.entry.generation,
                    sprite: key.entry.sprite,
                    palette: key.palette,
                });
            }
        }
        Ok(queued)
    }

    /// What both atlases take.
    fn total_bytes(&mut self, renderer: &Renderer) -> anyhow::Result<u64> {
        Ok(self.atlas_bytes(renderer, false)? + self.atlas_bytes(renderer, true)?)
    }

    /// What the portraits' atlas takes, or the sprites' when `portrait` is false: asked of the
    /// renderer only when the cache has changed it since it last asked.
    fn atlas_bytes(&mut self, renderer: &Renderer, portrait: bool) -> anyhow::Result<u64> {
        let (atlas, known) = match portrait {
            true => (self.portraits, &mut self.known_bytes.portraits),
            false => (self.atlas, &mut self.known_bytes.sprites),
        };
        if let Some(bytes) = *known {
            debug_assert_eq!(
                bytes,
                renderer.atlas_memory(atlas)?.total_bytes(),
                "only the cache changes what its atlases take"
            );
            return Ok(bytes);
        }
        let bytes = renderer.atlas_memory(atlas)?.total_bytes();
        *known = Some(bytes);
        Ok(bytes)
    }

    /// The cache added an image to the portraits' atlas, or the sprites' when `portrait` is
    /// false, or unloaded one of its images: what it takes is asked again.
    fn atlas_changed(&mut self, portrait: bool) {
        match portrait {
            true => self.known_bytes.portraits = None,
            false => self.known_bytes.sprites = None,
        }
    }
}

/// What a page no image was ever drawn from counts as: prepared images that haven't shown yet.
const NEVER_DRAWN: u64 = 0;

/// Whether an image last drawn in frame `used` was drawn in frame `frame` or the one before, which
/// the pools may still show. Frames count from one, so one never drawn wasn't.
fn drawn_lately(used: u64, frame: u64) -> bool {
    used != NEVER_DRAWN && used + 1 >= frame
}

/// How many sprites a frame usually reads: the own palettes it keeps for the frame start with room
/// for these.
const USUAL_SPRITES_READ_PER_FRAME: usize = 16;

/// How many sprites a character's actions name, about: what the entries reserve for each.
const USUAL_CHARACTER_SPRITES: usize = 1024;

/// What reading a sprite for the cache made: whether it now has an image, and its own palette,
/// which its first variant can be made from without reading it again.
struct Made {
    resident: bool,
    own_palette: Option<Arc<SpritePalette>>,
}

impl Made {
    const NOTHING: Self = Self {
        resident: false,
        own_palette: None,
    };
}

/// A sprite's pixels, made into engine image data, while it waits for room.
enum AdmittedData<'a> {
    Indexed(IndexedImageView<'a>),
    TrueColor(ImageData),
}
