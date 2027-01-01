//! A parsed sprite file: its index and palettes, with pixels decoded one
//! sprite at a time.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mugen_file_system::FileBytes;
use mugen_geometry::Size;

use crate::encoding::{DecodedPixels, SpriteEncoding};
use crate::format::{SpriteEntry, SpriteFileVersion, SpriteIndex};
use crate::palette_table::PaletteTable;
use crate::sprite_rows::SpriteRows;
use crate::{IdentifiedPalette, Palette, PaletteId, Sprite, SpriteError, SpriteId, SpriteInfo, SpritePixels};

/// Which picture of its file a sprite shows ([`SpriteFile::picture`]). Two sprites of one file with
/// the same one decode to the same pixels and palette; only their ids and axes can differ.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PictureId {
    data: Range<usize>,
    encoding: SpriteEncoding,
    size: Size,
    palette: Option<usize>,
}

/// A parsed sprite file: its index, palettes and undecoded data.
#[derive(Clone, Debug)]
pub struct SpriteFile {
    version: SpriteFileVersion,
    bytes: FileBytes,
    entries: Vec<SpriteEntry>,
    by_id: HashMap<SpriteId, usize>,
    palettes: PaletteTable,
}

impl SpriteFile {
    pub fn parse(bytes: FileBytes) -> Result<Self, SpriteError> {
        let version = SpriteFileVersion::read(&bytes)?;
        let SpriteIndex { entries, palettes } = version.read_index(&bytes)?;
        let mut by_id = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            // The first sprite with an id wins.
            by_id.entry(entry.id).or_insert(index);
        }
        Ok(Self {
            version,
            bytes,
            entries,
            by_id,
            palettes,
        })
    }

    pub fn version(&self) -> SpriteFileVersion {
        self.version
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, id: SpriteId) -> bool {
        self.by_id.contains_key(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = SpriteId> + '_ {
        self.entries.iter().map(|entry| entry.id)
    }

    pub fn info(&self, id: SpriteId) -> Option<SpriteInfo> {
        self.entry(id).map(|entry| entry.info)
    }

    /// Which picture `id` shows, from the index alone: the same for sprites that link to one
    /// picture, which then needs decoding once. `None` for a sprite the file lacks.
    pub fn picture(&self, id: SpriteId) -> Option<PictureId> {
        self.entry(id).map(|entry| PictureId {
            data: entry.data.clone(),
            encoding: entry.encoding,
            size: entry.info.size,
            palette: entry.palette,
        })
    }

    /// The most bytes the pixels of `id` take once decoded, from the index alone, without
    /// decoding them: what making its image costs at most. `None` for a sprite the file lacks.
    /// Counted in 64 bits, and saturating, as a header can say any size.
    pub fn most_decoded_bytes(&self, id: SpriteId) -> Option<u64> {
        let entry = self.entry(id)?;
        let size = entry.info.size;
        Some(
            u64::from(size.width)
                .saturating_mul(u64::from(size.height))
                .saturating_mul(entry.encoding.most_bytes_per_pixel()),
        )
    }

    /// The palettes of an SFF v2 file, in file order. Empty for SFF v1.
    pub fn palettes(&self) -> &[IdentifiedPalette] {
        self.palettes.identified()
    }

    /// The first SFF v2 palette with this id.
    pub fn palette(&self, id: PaletteId) -> Option<&Arc<Palette>> {
        self.palettes.find(id)
    }

    /// Decodes one sprite.
    pub fn decode(&self, id: SpriteId) -> Result<Sprite, SpriteError> {
        self.decode_reusing(id, Vec::new())
    }

    /// Decodes one sprite as [`decode`](Self::decode) does, its palette indices written into
    /// `buffer`'s memory where it has room, which the sprite then holds: for a caller that makes
    /// images of many sprites in a row and gives each one's indices back for the next. What
    /// `buffer` holds doesn't matter; nothing is zeroed but what it grows by. A true-colour
    /// sprite, or one that fails, lets `buffer` go.
    pub fn decode_reusing(&self, id: SpriteId, buffer: Vec<u8>) -> Result<Sprite, SpriteError> {
        let entry = self.entry(id).ok_or(SpriteError::MissingSprite(id))?;
        let data = self.bytes.get(entry.data.clone()).ok_or(SpriteError::Truncated)?;
        let pixels = match entry.encoding.decode(data, entry.info.size, buffer)? {
            DecodedPixels::Indices(decoded) => SpritePixels::Indexed {
                indices: decoded.indices,
                palette: self.palettes.get_or_fallback(entry.palette).clone(),
                largest_index: decoded.largest_index,
            },
            DecodedPixels::Rgba { rgba, opaque } => SpritePixels::TrueColor { rgba, opaque },
        };
        Ok(Sprite {
            size: entry.info.size,
            axis: entry.info.axis,
            pixels,
        })
    }

    /// The pixels [`decode`](Self::decode) gives for the true-colour sprite `id`, decoded a row at a
    /// time. `None` for a sprite the file lacks, an indexed one, and one whose rows can only be
    /// decoded together: `decode` is then the way.
    pub fn rows(&self, id: SpriteId) -> Option<SpriteRows> {
        let entry = self.entry(id)?;
        match entry.encoding {
            SpriteEncoding::Png => SpriteRows::of_png(&self.bytes, entry.data.clone(), entry.info.size.width),
            _ => None,
        }
    }

    fn entry(&self, id: SpriteId) -> Option<&SpriteEntry> {
        self.by_id.get(&id).map(|&index| &self.entries[index])
    }
}
