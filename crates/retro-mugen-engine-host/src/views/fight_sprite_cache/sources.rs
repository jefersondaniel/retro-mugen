//! The files a fight's sprites are read from, kept while anything shows from them, and the
//! palettes they are drawn in.

use std::sync::Arc;

use engine::prelude::*;
use mugen_characters::ChosenPalette;
use mugen_fight::PaletteRemaps;
use mugen_sprites::{Palette as SpritePalette, PaletteId, PaletteSource, SpriteFile, SpriteId};
use retro_mugen_game::{CharacterSpriteSource, DecodedSprite, SpriteFootprint};

use crate::images::engine_palette;

/// The palette a sprite is drawn in, which a resident sprite has a palette variant for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum PaletteKey {
    /// The palette it has in its file, read with it.
    Own,
    /// One of its file's palette table, by its place in [`CachedSource::palettes`].
    Table(u16),
}

/// A sprite file the fight's sprites are read from.
pub(super) enum SpriteFileSource {
    /// A character's, with the palettes that can be chosen for it. Its reader is large, and
    /// a fight has few.
    Character(Box<CharacterSpriteSource>),
    /// The fight's own effects, drawn in their own palettes.
    Effects(Arc<SpriteFile>),
}

/// A sprite file and what was made of its palettes.
pub(super) struct CachedSource {
    pub(super) file: SpriteFileSource,
    /// Counts the sources that took the slot, so a sprite of one that went never names the
    /// next.
    pub(super) generation: u32,
    /// The engine palettes made from the palette table's, each the first time a sprite is
    /// drawn in it. The table holds its palettes for the fight, so an address stays one
    /// palette: the twelve that can be chosen, and every other its file lists.
    palettes: Vec<TablePalette>,
    /// How many entries name it, which it lives at least as long as.
    pub(super) entries: u32,
    /// Whether no character shows it any more: its sprites go once nothing draws them.
    pub(super) retired: bool,
}

struct TablePalette {
    source: Arc<SpritePalette>,
    engine: Palette,
}

impl CachedSource {
    pub(super) fn new(file: SpriteFileSource, generation: u32) -> Self {
        Self {
            file,
            generation,
            palettes: Vec::new(),
            entries: 0,
            retired: false,
        }
    }

    /// Reads `id`, its palette indices written into `buffer`'s memory where it has room, which
    /// the sprite then takes; a sprite the file lacks leaves it there. `None` when the file lacks
    /// it or it can't be decoded.
    pub(super) fn decode(&mut self, id: SpriteId, buffer: &mut Vec<u8>) -> Option<DecodedSprite> {
        match &mut self.file {
            SpriteFileSource::Character(source) => source.decode_reusing(id, buffer),
            SpriteFileSource::Effects(file) => {
                if !file.contains(id) {
                    return None;
                }
                file.decode_reusing(id, std::mem::take(buffer))
                    .ok()
                    .map(|sprite| DecodedSprite {
                        sprite,
                        palette_source: PaletteSource::Unknown,
                    })
            }
        }
    }

    /// What `id` takes decoded, from its header alone. `None` for one its file lacks or that
    /// shows nothing.
    pub(super) fn footprint(&self, id: SpriteId) -> Option<SpriteFootprint> {
        match &self.file {
            SpriteFileSource::Character(source) => source.footprint_of(id),
            SpriteFileSource::Effects(file) => {
                let size = file.info(id)?.size;
                let pixels = u64::from(size.width).saturating_mul(u64::from(size.height));
                (pixels > 0).then(|| SpriteFootprint {
                    size,
                    bytes_per_pixel: file.most_decoded_bytes(id).unwrap_or(0) / pixels,
                })
            }
        }
    }

    /// The bytes of the file it keeps for the fight: none for the effects, whose file the fight's
    /// resources keep whatever shows.
    pub(super) fn file_bytes(&self) -> usize {
        match &self.file {
            SpriteFileSource::Character(source) => source.file_bytes(),
            SpriteFileSource::Effects(_) => 0,
        }
    }

    /// Whether the file it keeps for the fight is mapped rather than read into memory.
    pub(super) fn file_is_mapped(&self) -> bool {
        match &self.file {
            SpriteFileSource::Character(source) => source.file_is_mapped(),
            SpriteFileSource::Effects(_) => false,
        }
    }

    /// The palette `id` is drawn in for a character that chose `chosen`, under `remaps`, its
    /// player's `RemapPal`s: what
    /// [`CharacterPalettes::drawn_in`](mugen_characters::CharacterPalettes::drawn_in) says, else
    /// its own. Without them, as when sprites are made ahead of the frames that show them, under
    /// the remap a round starts with (see [`as_a_round_starts`]). Known without reading the
    /// sprite. An effect is drawn in its own.
    pub(super) fn palette_key(
        &mut self,
        id: SpriteId,
        chosen: usize,
        remaps: Option<&PaletteRemaps>,
    ) -> anyhow::Result<PaletteKey> {
        let SpriteFileSource::Character(source) = &mut self.file else {
            return Ok(PaletteKey::Own);
        };
        let palette_source = source.palette_source_of(id);
        let palettes = source.palettes();
        let shown = match remaps {
            Some(remaps) => palettes.drawn_in(chosen, palette_source, |palette| remaps.remapped_to(palette)),
            None => palettes.drawn_in(chosen, palette_source, as_a_round_starts(chosen)),
        };
        match shown {
            Some(palette) => table_key(&mut self.palettes, palette),
            None => Ok(PaletteKey::Own),
        }
    }

    /// The palette the portrait `id` shows in for a character that chose `chosen`: the chosen
    /// one for a portrait on the selectable palette, whatever `RemapPal` does (see
    /// [`CharacterPalettes::chosen_for_portrait`](mugen_characters::CharacterPalettes::chosen_for_portrait)),
    /// else its own. An effect shows in its own.
    pub(super) fn portrait_palette_key(&mut self, id: SpriteId, chosen: usize) -> anyhow::Result<PaletteKey> {
        let SpriteFileSource::Character(source) = &mut self.file else {
            return Ok(PaletteKey::Own);
        };
        let palette_source = source.palette_source_of(id);
        match source.palettes().chosen_for_portrait(chosen, palette_source) {
            Some(palette) => table_key(&mut self.palettes, palette),
            None => Ok(PaletteKey::Own),
        }
    }

    /// The engine palette of `key`'s table palette.
    pub(super) fn table_palette(&self, place: u16) -> Palette {
        self.palettes[usize::from(place)].engine.clone()
    }
}

/// The palette each palette is drawn in for a character that chose the palette at `chosen`, from
/// 0, before its player's remaps are known: its first, 1,1, in the one chosen, as the `RemapPal`
/// of the stock common state 5900 remaps it as every round starts, and the others in themselves.
/// What sprites are made in ahead of the frames that show them: a rule of our own, a guess that a
/// character whose states remap otherwise only makes again where the fight draws.
fn as_a_round_starts(chosen: usize) -> impl Fn(PaletteId) -> Option<PaletteId> {
    let first = ChosenPalette::id(0);
    let shown = ChosenPalette::id(chosen);
    move |palette| (palette == first).then_some(shown)
}

/// Where `palette` is in `palettes`, the engine palettes made of a file's table, made now the
/// first time.
fn table_key(palettes: &mut Vec<TablePalette>, palette: &Arc<SpritePalette>) -> anyhow::Result<PaletteKey> {
    let place = match palettes.iter().position(|known| Arc::ptr_eq(&known.source, palette)) {
        Some(place) => place,
        None => {
            palettes.push(TablePalette {
                source: Arc::clone(palette),
                engine: engine_palette(palette)?,
            });
            palettes.len() - 1
        }
    };
    let place = u16::try_from(place).map_err(|_| anyhow::anyhow!("a sprite file lists too many palettes to draw"))?;
    Ok(PaletteKey::Table(place))
}
