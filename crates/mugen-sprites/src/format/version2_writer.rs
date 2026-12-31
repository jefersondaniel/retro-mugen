//! [`SpriteFileWriter`]: decoded sprites written into a new SFF v2 file.
//!
//! Each sprite is stored as a PNG: indices with an 8-bit depth (format 10) on a palette of its
//! own, or red, green, blue and alpha (format 12). Sprites that are drawn in equal palettes share
//! one. Everything goes in the literal data block, and every offset counts from the file's
//! start, so the file reads the same wherever its bytes are kept.

use std::sync::Arc;

use mugen_geometry::{IVec2, Size};

use super::version2::{header, palette_header, sprite_header, COLOR_STRIDE, DECODED_LENGTH_PREFIX};
use super::{MAJOR_VERSION_OFFSET, SIGNATURE};
use crate::encoding::png;
use crate::{Palette, Sprite, SpriteError, SpriteId, SpritePixels};

/// The version written: 2.01, as the stock tools write it, lowest part first.
const WRITTEN_VERSION: [u8; 4] = [0, 1, 0, 2];
/// SFF v2 format bytes.
const FORMAT_PNG8: u8 = 10;
const FORMAT_PNG32: u8 = 12;
/// Bits per pixel of each stored image.
const INDEXED_DEPTH: u8 = 8;
const TRUE_COLOR_DEPTH: u8 = 32;
/// Red, green, blue and alpha, once decoded.
const RGBA_BYTES: u64 = 4;
/// The bytes of one palette in the data block.
const PALETTE_BYTES: usize = Palette::COLOR_COUNT * COLOR_STRIDE;

/// One sprite, ready to be written.
struct StoredSprite {
    id: SpriteId,
    size: Size,
    axis: IVec2,
    format: u8,
    color_depth: u8,
    /// Its palette's slot; 0 for a true colour sprite, which draws in none.
    palette_slot: usize,
    /// The decoded length, then the PNG.
    data: Vec<u8>,
}

/// What a [`SpriteFileWriter`] held at one moment, to go back to: see
/// [`SpriteFileWriter::checkpoint`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WriterCheckpoint {
    sprites: usize,
    palettes: usize,
}

/// Collects decoded sprites, then writes them as one SFF v2 file:
///
/// ```
/// # use mugen_sprites::{SpriteFile, SpriteFileWriter, SpriteId, Sprite};
/// # fn copy(sprite: &Sprite) -> Result<(), mugen_sprites::SpriteError> {
/// let mut writer = SpriteFileWriter::new();
/// writer.add(SpriteId::new(9000, 0), sprite)?;
/// let bytes = writer.into_bytes()?;
/// let file = SpriteFile::parse(bytes.into())?;
/// assert_eq!(&file.decode(SpriteId::new(9000, 0))?, sprite);
/// # Ok(())
/// # }
/// ```
///
/// Each sprite decodes, through [`SpriteFile`](crate::SpriteFile) or
/// [`SpriteFileReader`](crate::SpriteFileReader), to a sprite equal to the one added: the same
/// size, axis and pixels, an indexed one in the same 256 colours. The same sprites added in the
/// same order always give the same bytes.
#[derive(Default)]
pub struct SpriteFileWriter {
    sprites: Vec<StoredSprite>,
    /// Each palette once, in the order sprites first used it.
    palettes: Vec<Arc<Palette>>,
}

impl SpriteFileWriter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `sprite` as `id`. Refused when `id` is already in the file, or when a number doesn't
    /// fit the format: the group, image, width and height are 16-bit and unsigned, the axis
    /// 16-bit and signed, and a file holds at most 65,536 palettes.
    pub fn add(&mut self, id: SpriteId, sprite: &Sprite) -> Result<(), SpriteError> {
        if self.sprites.iter().any(|stored| stored.id == id) {
            return Err(SpriteError::Unwritable("two sprites with one id"));
        }
        let fits_unsigned = |value: i32| u16::try_from(value).is_ok();
        let fits_signed = |value: i32| i16::try_from(value).is_ok();
        let fits_size = |value: u32| u16::try_from(value).is_ok();
        if !fits_unsigned(id.group) || !fits_unsigned(id.image) {
            return Err(SpriteError::Unwritable("a sprite id outside 0 to 65535"));
        }
        if !fits_size(sprite.size.width) || !fits_size(sprite.size.height) {
            return Err(SpriteError::Unwritable("a sprite wider or taller than 65535 pixels"));
        }
        if !fits_signed(sprite.axis.x) || !fits_signed(sprite.axis.y) {
            return Err(SpriteError::Unwritable("an axis outside -32768 to 32767"));
        }
        let pixel_count = u64::from(sprite.size.width) * u64::from(sprite.size.height);
        let (format, color_depth, palette_slot, decoded_length) = match &sprite.pixels {
            SpritePixels::Indexed { palette, .. } => {
                (FORMAT_PNG8, INDEXED_DEPTH, self.palette_slot(palette)?, pixel_count)
            }
            SpritePixels::TrueColor { .. } => (FORMAT_PNG32, TRUE_COLOR_DEPTH, 0, pixel_count * RGBA_BYTES),
        };
        let encoded = png::encode(&sprite.pixels, sprite.size)?;
        let mut data = Vec::with_capacity(DECODED_LENGTH_PREFIX + encoded.len());
        data.extend_from_slice(&u32::try_from(decoded_length).unwrap_or(u32::MAX).to_le_bytes());
        data.extend_from_slice(&encoded);
        self.sprites.push(StoredSprite {
            id,
            size: sprite.size,
            axis: sprite.axis,
            format,
            color_depth,
            palette_slot,
            data,
        });
        Ok(())
    }

    /// What the file holds now, so that sprites added after can be taken back together.
    pub fn checkpoint(&self) -> WriterCheckpoint {
        WriterCheckpoint {
            sprites: self.sprites.len(),
            palettes: self.palettes.len(),
        }
    }

    /// Takes back every sprite added since `checkpoint`, and the palettes they brought: the file
    /// is what it was then.
    pub fn rewind(&mut self, checkpoint: WriterCheckpoint) {
        self.sprites.truncate(checkpoint.sprites);
        self.palettes.truncate(checkpoint.palettes);
    }

    /// How many sprites have been added.
    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    /// The file: the header, the sprite headers, the palette headers, then the data block, the
    /// palettes first.
    pub fn into_bytes(self) -> Result<Vec<u8>, SpriteError> {
        let sprite_table = header::LENGTH;
        let palette_table = sprite_table + self.sprites.len() * sprite_header::LENGTH;
        let literal_data = palette_table + self.palettes.len() * palette_header::LENGTH;
        let palettes_length = self.palettes.len() * PALETTE_BYTES;
        let sprites_length: usize = self.sprites.iter().map(|sprite| sprite.data.len()).sum();
        let file_length = literal_data + palettes_length + sprites_length;
        let offset = |value: usize| u32::try_from(value).map_err(|_| SpriteError::Unwritable("a file over 4 GiB"));

        let mut bytes = vec![0u8; header::LENGTH];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[header::VERSION..][..WRITTEN_VERSION.len()].copy_from_slice(&WRITTEN_VERSION);
        bytes[header::COMPATIBLE_VERSION..][..WRITTEN_VERSION.len()].copy_from_slice(&WRITTEN_VERSION);
        debug_assert_eq!(bytes[MAJOR_VERSION_OFFSET], 2, "read as SFF v2");
        for (field, value) in [
            (header::SPRITE_TABLE, sprite_table),
            (header::SPRITE_COUNT, self.sprites.len()),
            (header::PALETTE_TABLE, palette_table),
            (header::PALETTE_COUNT, self.palettes.len()),
            (header::LITERAL_DATA, literal_data),
            (header::LITERAL_DATA_LENGTH, palettes_length + sprites_length),
            // No translated data: its block starts where the file ends, and is empty.
            (header::TRANSLATED_DATA, file_length),
            (header::TRANSLATED_DATA_LENGTH, 0),
        ] {
            put_u32(&mut bytes, field, offset(value)?);
        }

        let mut sprite_data_offset = palettes_length;
        for sprite in &self.sprites {
            let mut node = [0u8; sprite_header::LENGTH];
            // Each number was checked to fit when the sprite was added.
            put_u16(&mut node, sprite_header::GROUP, sprite.id.group as u16);
            put_u16(&mut node, sprite_header::IMAGE, sprite.id.image as u16);
            put_u16(&mut node, sprite_header::WIDTH, sprite.size.width as u16);
            put_u16(&mut node, sprite_header::HEIGHT, sprite.size.height as u16);
            put_u16(&mut node, sprite_header::AXIS_X, sprite.axis.x as i16 as u16);
            put_u16(&mut node, sprite_header::AXIS_Y, sprite.axis.y as i16 as u16);
            node[sprite_header::FORMAT] = sprite.format;
            node[sprite_header::COLOR_DEPTH] = sprite.color_depth;
            put_u32(&mut node, sprite_header::DATA_OFFSET, offset(sprite_data_offset)?);
            put_u32(&mut node, sprite_header::DATA_LENGTH, offset(sprite.data.len())?);
            put_u16(&mut node, sprite_header::PALETTE_INDEX, sprite.palette_slot as u16);
            bytes.extend_from_slice(&node);
            sprite_data_offset += sprite.data.len();
        }
        for (slot, _) in self.palettes.iter().enumerate() {
            let mut node = [0u8; palette_header::LENGTH];
            // Each palette has an id of its own, so each sprite draws in its own palette: a
            // sprite draws in the first palette listed with its palette's id.
            put_u16(&mut node, palette_header::ITEM, slot as u16);
            put_u16(&mut node, palette_header::COLOR_COUNT, Palette::COLOR_COUNT as u16);
            put_u32(&mut node, palette_header::DATA_OFFSET, offset(slot * PALETTE_BYTES)?);
            put_u32(&mut node, palette_header::DATA_LENGTH, offset(PALETTE_BYTES)?);
            bytes.extend_from_slice(&node);
        }
        bytes.reserve(file_length - bytes.len());
        for palette in &self.palettes {
            for color in palette.colors() {
                bytes.extend_from_slice(&[color.red, color.green, color.blue, 0]);
            }
        }
        for sprite in &self.sprites {
            bytes.extend_from_slice(&sprite.data);
        }
        debug_assert_eq!(bytes.len(), file_length);
        Ok(bytes)
    }

    /// The slot of a palette with `palette`'s colours, added when there is none.
    fn palette_slot(&mut self, palette: &Arc<Palette>) -> Result<usize, SpriteError> {
        if let Some(slot) = self.palettes.iter().position(|kept| **kept == **palette) {
            return Ok(slot);
        }
        if self.palettes.len() > usize::from(u16::MAX) {
            return Err(SpriteError::Unwritable("more than 65536 palettes"));
        }
        self.palettes.push(palette.clone());
        Ok(self.palettes.len() - 1)
    }
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, ReadStep, SpriteFile, SpriteFileReader};

    fn palette(shade: u8) -> Arc<Palette> {
        let mut palette = Palette::grayscale();
        palette.colors_mut()[1] = Color::new(shade, 0, 0);
        Arc::new(palette)
    }

    fn indexed(width: u32, height: u32, axis: IVec2, palette: Arc<Palette>) -> Sprite {
        let indices = (0..width * height).map(|index| (index % 7) as u8).collect();
        Sprite {
            size: Size::new(width, height),
            axis,
            pixels: SpritePixels::Indexed {
                indices,
                palette,
                largest_index: None,
            },
        }
    }

    /// Sprites on two palettes, one twice, a true colour one and an empty one.
    fn sprites() -> Vec<(SpriteId, Sprite)> {
        let true_color = Sprite {
            size: Size::new(2, 1),
            axis: IVec2::new(-1, 1),
            pixels: SpritePixels::TrueColor {
                rgba: vec![1, 2, 3, 0, 250, 251, 252, 255],
                opaque: false,
            },
        };
        let empty = Sprite {
            size: Size::new(0, 0),
            axis: IVec2::new(5, 6),
            pixels: SpritePixels::Indexed {
                indices: Vec::new(),
                palette: palette(9),
                largest_index: None,
            },
        };
        vec![
            (SpriteId::new(9000, 0), indexed(5, 4, IVec2::new(-3, 2), palette(10))),
            (
                SpriteId::new(9000, 1),
                indexed(40, 30, IVec2::new(0, -32768), palette(20)),
            ),
            (
                SpriteId::new(0, 65535),
                indexed(1, 1, IVec2::new(32767, 0), palette(10)),
            ),
            (SpriteId::new(7, 7), true_color),
            (SpriteId::new(8, 0), empty),
        ]
    }

    fn written() -> Vec<u8> {
        let mut writer = SpriteFileWriter::new();
        for (id, sprite) in sprites() {
            writer.add(id, &sprite).unwrap();
        }
        writer.into_bytes().unwrap()
    }

    #[test]
    fn what_is_written_reads_back_the_same_whole_and_in_parts() {
        let bytes = written();
        let file = SpriteFile::parse(bytes.clone().into()).unwrap();
        assert_eq!(file.version(), crate::SpriteFileVersion::Version2);
        assert_eq!(file.len(), sprites().len());
        assert_eq!(file.palettes().len(), 3, "the shared palette is written once");
        for (id, sprite) in sprites() {
            assert_eq!(file.decode(id).unwrap(), sprite, "{id:?} read whole");
            let mut reader = SpriteFileReader::new(&[id]);
            reader.want(id);
            while let ReadStep::Walk(range) | ReadStep::Read(range) = reader.next_step() {
                let end = range.end().min(bytes.len() as u64) as usize;
                reader.supply(&bytes[(range.start as usize).min(end)..end]);
            }
            assert_eq!(
                reader.take_finished().unwrap().result.unwrap(),
                sprite,
                "{id:?} read in parts"
            );
        }
    }

    #[test]
    fn the_same_sprites_give_the_same_bytes() {
        assert_eq!(written(), written());
    }

    #[test]
    fn numbers_the_format_cant_hold_are_refused() {
        let sprite = indexed(1, 1, IVec2::ZERO, palette(1));
        let mut writer = SpriteFileWriter::new();
        assert!(writer.add(SpriteId::new(-1, 0), &sprite).is_err());
        assert!(writer.add(SpriteId::new(0, 65536), &sprite).is_err());
        let far = Sprite {
            axis: IVec2::new(32768, 0),
            ..sprite.clone()
        };
        assert!(writer.add(SpriteId::new(0, 0), &far).is_err());
        writer.add(SpriteId::new(0, 0), &sprite).unwrap();
        assert!(writer.add(SpriteId::new(0, 0), &sprite).is_err(), "one id twice");
        assert_eq!(writer.len(), 1);
    }
}
