//! [`CharacterSpriteSource`]: a character's sprite file, kept for the fight, to read each sprite
//! the times it shows.

use std::sync::Arc;

use mugen_characters::CharacterPalettes;
use mugen_file_system::FileBytes;
use mugen_geometry::Size;
use mugen_sprites::{PaletteSource, ReadStep, Sprite, SpriteFileReader, SpriteId, SpriteLookup};

use crate::IntegerKeyMap;

/// The whole of a character's sprite file and the reader that walked it, kept while its fight
/// lasts. Nothing is decoded before the fight: the reader remembers where each sprite its
/// actions show is, so reading one reads only its own bytes, as often as the fight needs it
/// again.
#[derive(Clone, Debug)]
pub struct CharacterSpriteSource {
    reader: SpriteFileReader,
    bytes: FileBytes,
    palettes: Arc<CharacterPalettes>,
    /// Which of the file's palettes each sprite its actions show uses, found when it was walked:
    /// an SFF v2 file says so in palette headers that would otherwise be read again each time a
    /// frame draws it.
    palette_sources: Arc<IntegerKeyMap<SpriteId, PaletteSource>>,
    /// The most bytes one sprite its actions show takes decoded.
    largest: Option<SpriteFootprint>,
}

/// What a sprite takes once decoded, from its header alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpriteFootprint {
    pub size: Size,
    /// One for a palette index, four for a true-colour pixel.
    pub bytes_per_pixel: u64,
}

impl SpriteFootprint {
    /// What its pixels take, saturating.
    pub fn bytes(&self) -> u64 {
        u64::from(self.size.width)
            .saturating_mul(u64::from(self.size.height))
            .saturating_mul(self.bytes_per_pixel)
    }
}

/// A sprite read from its file, with the palette of the file it uses.
#[derive(Clone, PartialEq, Debug)]
pub struct DecodedSprite {
    pub sprite: Sprite,
    pub palette_source: PaletteSource,
}

impl CharacterSpriteSource {
    /// The file `bytes`, which `reader` has walked past `shown`, the sprites its actions show,
    /// and the palettes read for it.
    pub(super) fn new(
        mut reader: SpriteFileReader,
        bytes: FileBytes,
        palettes: Arc<CharacterPalettes>,
        shown: &[SpriteId],
    ) -> Self {
        let largest = shown
            .iter()
            .filter_map(|&id| footprint(&reader, &bytes, id))
            .max_by_key(SpriteFootprint::bytes);
        let palette_sources = shown
            .iter()
            .map(|&id| (id, reader.palette_source_in(id, &bytes)))
            .collect();
        Self {
            reader,
            bytes,
            palettes,
            palette_sources: Arc::new(palette_sources),
            largest,
        }
    }

    /// A source that has read nothing of `bytes` yet: each of `shown` is found the first time it
    /// is asked for.
    pub fn unread(bytes: FileBytes, shown: &[SpriteId], palettes: Arc<CharacterPalettes>) -> Self {
        let mut reader = SpriteFileReader::new(shown);
        for &id in shown {
            reader.find(id);
        }
        drive(&mut reader, &bytes);
        Self::new(reader, bytes, palettes, shown)
    }

    /// Reads `id`. `None` when the file lacks it or it can't be decoded, as such a sprite shows
    /// nothing.
    pub fn decode(&mut self, id: SpriteId) -> Option<DecodedSprite> {
        if self.reader.lookup(id) == SpriteLookup::Absent {
            return None;
        }
        self.reader.want(id);
        drive(&mut self.reader, &self.bytes);
        let mut decoded = None;
        while let Some(finished) = self.reader.take_finished() {
            if let (true, Ok(sprite)) = (finished.id == id, finished.result) {
                decoded = Some(DecodedSprite {
                    sprite,
                    palette_source: finished.palette_source,
                });
            }
        }
        decoded
    }

    /// Reads `id` as [`decode`](Self::decode) does, its palette indices written into `buffer`'s
    /// memory where it has room (`SpriteFileReader::reuse_buffer`): such as the indices of the
    /// sprite read before, once its image is made. The sprite takes the memory when it is decoded
    /// into it; otherwise (a sprite the file lacks, an empty one) it is left in `buffer`.
    pub fn decode_reusing(&mut self, id: SpriteId, buffer: &mut Vec<u8>) -> Option<DecodedSprite> {
        self.reader.reuse_buffer(std::mem::take(buffer));
        let decoded = self.decode(id);
        *buffer = self.reader.unused_buffer();
        decoded
    }

    /// Whether the file holds `id`, as far as the walk knows without reading it.
    pub fn lacks(&self, id: SpriteId) -> bool {
        self.reader.lookup(id) == SpriteLookup::Absent
    }

    /// Which of the file's palettes `id` uses, known without reading it: what decoding it says.
    /// One its actions don't show is looked up in the file's palette headers each time, which
    /// the reader keeps once read.
    pub fn palette_source_of(&mut self, id: SpriteId) -> PaletteSource {
        match self.palette_sources.get(&id) {
            Some(&source) => source,
            None => self.reader.palette_source_in(id, &self.bytes),
        }
    }

    /// What `id` takes once decoded, from its header alone. `None` for one the walk hasn't
    /// passed or that shows nothing.
    pub fn footprint_of(&self, id: SpriteId) -> Option<SpriteFootprint> {
        footprint(&self.reader, &self.bytes, id)
    }

    /// The largest of the sprites its actions show, decoded.
    pub fn largest(&self) -> Option<SpriteFootprint> {
        self.largest
    }

    /// The twelve palettes that can be chosen, which a remap can draw its sprites in.
    pub fn palettes(&self) -> &Arc<CharacterPalettes> {
        &self.palettes
    }

    /// How many bytes the file it keeps takes.
    pub fn file_bytes(&self) -> usize {
        self.bytes.len()
    }

    /// Whether the file it keeps is a mapping the system reads in as it is touched.
    pub fn file_is_mapped(&self) -> bool {
        self.bytes.is_mapped()
    }

    /// Whether two sources keep the same file.
    pub fn same_file(&self, other: &Self) -> bool {
        self.bytes.same_bytes(&other.bytes)
    }
}

/// Two sources are the same when they read the same file with the same palettes.
impl PartialEq for CharacterSpriteSource {
    fn eq(&self, other: &Self) -> bool {
        self.same_file(other) && self.palettes == other.palettes
    }
}

fn footprint(reader: &SpriteFileReader, bytes: &[u8], id: SpriteId) -> Option<SpriteFootprint> {
    let size = reader.size_of(id, bytes)?;
    let pixels = u64::from(size.width).saturating_mul(u64::from(size.height));
    let decoded = reader.most_decoded_bytes_of(id, bytes)?;
    (pixels > 0).then(|| SpriteFootprint {
        size,
        bytes_per_pixel: decoded / pixels,
    })
}

/// Answers the reader from the whole file until it asks for nothing more.
fn drive(reader: &mut SpriteFileReader, bytes: &[u8]) {
    while let ReadStep::Walk(range) | ReadStep::Read(range) = reader.next_step() {
        match usize::try_from(range.start).ok().and_then(|start| bytes.get(start..)) {
            Some(rest) if !rest.is_empty() => {
                let length = usize::try_from(range.length).unwrap_or(usize::MAX).min(rest.len());
                reader.supply(&rest[..length]);
            }
            _ => reader.reached_end(),
        }
    }
}
