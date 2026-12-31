//! SFF v2: a header with the offsets of a sprite headers, a palette headers and
//! two data blocks ("literal" data, loaded with the file, and "translated"
//! data). Sprite data is raw, RLE8, RLE5, LZ5 or PNG.

use std::collections::HashMap;
use std::sync::Arc;

use mugen_geometry::{IVec2, Size};

use super::{SpriteEntry, SpriteFileFormat, SpriteIndex};
use crate::bytes::{read_i16, read_u16, read_u32, read_u8};
use crate::encoding::SpriteEncoding;
use crate::palette_table::PaletteTable;
use crate::{Palette, PaletteId, SpriteError, SpriteId, SpriteInfo};

/// File header field offsets.
pub(super) mod header {
    /// The version, four bytes, lowest part first.
    pub const VERSION: usize = 12;
    /// The oldest version that reads the file, written as [`VERSION`] is.
    pub const COMPATIBLE_VERSION: usize = 24;
    pub const SPRITE_TABLE: usize = 36;
    pub const SPRITE_COUNT: usize = 40;
    pub const PALETTE_TABLE: usize = 44;
    pub const PALETTE_COUNT: usize = 48;
    pub const LITERAL_DATA: usize = 52;
    pub const LITERAL_DATA_LENGTH: usize = 56;
    pub const TRANSLATED_DATA: usize = 60;
    pub const TRANSLATED_DATA_LENGTH: usize = 64;
    /// The header's length in files written by the stock tools: the fields above, then unused
    /// bytes.
    pub const LENGTH: usize = 512;
}

/// Field offsets of a sprite sprite_header in the sprite headers.
pub(super) mod sprite_header {
    pub const GROUP: usize = 0;
    pub const IMAGE: usize = 2;
    pub const WIDTH: usize = 4;
    pub const HEIGHT: usize = 6;
    pub const AXIS_X: usize = 8;
    pub const AXIS_Y: usize = 10;
    pub const LINKED_INDEX: usize = 12;
    pub const FORMAT: usize = 14;
    /// Bits per pixel: an indexed sprite has `1 << depth` colours.
    pub const COLOR_DEPTH: usize = 15;
    pub const DATA_OFFSET: usize = 16;
    pub const DATA_LENGTH: usize = 20;
    pub const PALETTE_INDEX: usize = 24;
    pub const FLAGS: usize = 26;
    pub const LENGTH: usize = 28;
}

/// Field offsets of a palette sprite_header in the palette headers.
pub(super) mod palette_header {
    pub const GROUP: usize = 0;
    pub const ITEM: usize = 2;
    pub const COLOR_COUNT: usize = 4;
    pub const LINKED_INDEX: usize = 6;
    pub const DATA_OFFSET: usize = 8;
    pub const DATA_LENGTH: usize = 12;
    pub const LENGTH: usize = 16;
}

/// Set in a sprite's flags when its data is in the translated block.
const FLAG_TRANSLATED_DATA: u16 = 1;
/// Every format except raw starts with its decoded length as 4 bytes.
pub(super) const DECODED_LENGTH_PREFIX: usize = 4;
/// Red, green, blue and an unused byte per palette colour.
pub(super) const COLOR_STRIDE: usize = 4;

pub(crate) const SPRITE_HEADER_LENGTH: usize = sprite_header::LENGTH;
pub(crate) const PALETTE_HEADER_LENGTH: usize = palette_header::LENGTH;

pub(crate) struct SffVersion2Reader;

impl SpriteFileFormat for SffVersion2Reader {
    fn read_index(bytes: &[u8]) -> Result<SpriteIndex, SpriteError> {
        let header = SpriteFileHeader::read(bytes)?;
        let palettes = read_palettes(bytes, &header)?;
        let entries = read_sprites(bytes, &header)?;
        Ok(SpriteIndex { entries, palettes })
    }
}

/// How much of a file holds [`SpriteFileHeader`].
pub(crate) const VERSION2_HEADER_LENGTH: usize = header::TRANSLATED_DATA + 4;

/// Where a file's header and data blocks are. Offsets in nodes count from the
/// data blocks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpriteFileHeader {
    pub first_sprite_header_offset: usize,
    pub number_of_sprites: usize,
    pub first_palette_header_offset: usize,
    pub number_of_palettes: usize,
    literal_data: usize,
    translated_data: usize,
}

impl SpriteFileHeader {
    /// Reads the file's first bytes ([`VERSION2_HEADER_LENGTH`]).
    pub(crate) fn read(file_start: &[u8]) -> Result<Self, SpriteError> {
        let field = |offset: usize| read_u32(file_start, offset).map(|value| value as usize);
        Ok(Self {
            first_sprite_header_offset: field(header::SPRITE_TABLE)?,
            number_of_sprites: field(header::SPRITE_COUNT)?,
            first_palette_header_offset: field(header::PALETTE_TABLE)?,
            number_of_palettes: field(header::PALETTE_COUNT)?,
            literal_data: field(header::LITERAL_DATA)?,
            translated_data: field(header::TRANSLATED_DATA)?,
        })
    }

    /// Where a palette's colours are: as many whole colours as its data holds, up to a
    /// palette's [`Palette::COLOR_COUNT`]. The colour count its header gives limits nothing.
    /// Follows Ikemen-GO.
    pub(crate) fn palette_colors(&self, palette_header: &PaletteHeader) -> std::ops::Range<usize> {
        let start = self.literal_data.saturating_add(palette_header.offset);
        let colors = (palette_header.length / COLOR_STRIDE).min(Palette::COLOR_COUNT);
        start..start.saturating_add(colors * COLOR_STRIDE)
    }
}

/// A palette's header.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PaletteHeader {
    pub id: PaletteId,
    pub color_count: usize,
    pub linked_index: usize,
    offset: usize,
    length: usize,
}

impl PaletteHeader {
    /// Reads the header `bytes` starts with.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, SpriteError> {
        Ok(Self {
            id: PaletteId::new(
                read_u16(bytes, palette_header::GROUP)? as i32,
                read_u16(bytes, palette_header::ITEM)? as i32,
            ),
            color_count: read_u16(bytes, palette_header::COLOR_COUNT)? as usize,
            linked_index: read_u16(bytes, palette_header::LINKED_INDEX)? as usize,
            offset: read_u32(bytes, palette_header::DATA_OFFSET)? as usize,
            length: read_u32(bytes, palette_header::DATA_LENGTH)? as usize,
        })
    }

    /// A linked palette shares an earlier one.
    pub(crate) fn is_linked(&self) -> bool {
        self.length == 0
    }

    pub(crate) fn palette(colors: &[u8]) -> Palette {
        Palette::from_bytes(colors, COLOR_STRIDE)
    }
}

/// Where the colours of each listed palette come from, slot by slot, as Ikemen-GO decides it.
///
/// A palette whose id an earlier one has takes the colours of the slot that id's first palette
/// names; otherwise a linked palette, one without data, takes those of the slot it links to;
/// otherwise it has its own. A slot named that isn't read yet, the palette itself or a later
/// one, gives the first slot's colours, and the first slot has none to give.
#[derive(Clone, Debug, Default)]
pub(crate) struct ListedPaletteSources {
    slots: Vec<ListedSlot>,
    /// The slot each id's first palette names: its own, or the one it links to as written.
    named_by_id: HashMap<PaletteId, usize>,
}

/// A listed palette, as far as choosing a sprite's palette goes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListedSlot {
    pub id: PaletteId,
    /// The slot whose own data holds its colours: itself or an earlier one. `None` when it
    /// has no colours.
    pub colors_from: Option<usize>,
}

impl ListedPaletteSources {
    /// Adds the next listed palette.
    pub(crate) fn push(&mut self, palette_header: &PaletteHeader) {
        let slot = self.slots.len();
        let id = palette_header.id;
        let (named, colors_from) = match self.named_by_id.get(&id) {
            Some(&named) => (named, self.colors_named(named)),
            None if palette_header.is_linked() => {
                let named = palette_header.linked_index;
                (named, self.colors_named(named))
            }
            None => (slot, Some(slot)),
        };
        self.named_by_id.entry(id).or_insert(named);
        self.slots.push(ListedSlot { id, colors_from });
    }

    /// Where the colours slot `named` gives come from, among the slots added so far: one not
    /// added yet gives the first slot's.
    fn colors_named(&self, named: usize) -> Option<usize> {
        self.slots.get(named).or_else(|| self.slots.first())?.colors_from
    }

    pub(crate) fn get(&self, slot: usize) -> Option<&ListedSlot> {
        self.slots.get(slot)
    }
}

/// The palette headers of an SFF v2 file read so far, from its first slot on, and what they
/// decide, for a reader that reads a file in parts. It reads them once, only as far as the
/// sprites it reads need, rather than again for each sprite.
///
/// Counting more headers than a sprite needs changes nothing for it: a slot's entry depends on
/// that slot and those before it only, and a sprite only asks of the slots it names that the
/// file lists, which are those up to the last it needs.
#[derive(Clone, Debug, Default)]
pub(crate) struct ListedPaletteHeaders {
    headers: Vec<PaletteHeader>,
    sources: ListedPaletteSources,
}

impl ListedPaletteHeaders {
    /// How many headers are read: those of the slots below it.
    pub(crate) fn len(&self) -> usize {
        self.headers.len()
    }

    /// Reads the headers after those read, up to slot `last`, from `bytes`, which start at slot
    /// `first`, no later than the first not read. Those `bytes` hold stay read when the rest are
    /// cut short.
    pub(crate) fn read_up_to(&mut self, first: usize, last: usize, bytes: &[u8]) -> Result<(), SpriteError> {
        for slot in self.headers.len()..=last {
            let start = (slot - first) * palette_header::LENGTH;
            let palette_header = PaletteHeader::read(bytes.get(start..).ok_or(SpriteError::Truncated)?)?;
            self.sources.push(&palette_header);
            self.headers.push(palette_header);
        }
        Ok(())
    }

    pub(crate) fn get(&self, slot: usize) -> Option<&PaletteHeader> {
        self.headers.get(slot)
    }

    pub(crate) fn sources(&self) -> &ListedPaletteSources {
        &self.sources
    }
}

/// Every listed palette, each slot with the colours [`ListedPaletteSources`] gives it: a slot
/// taking another's shares its palette, and one with no colours has the table's fallback.
fn read_palettes(bytes: &[u8], header: &SpriteFileHeader) -> Result<PaletteTable, SpriteError> {
    let mut palettes = PaletteTable::with_capacity(header.number_of_palettes.min(bytes.len() / palette_header::LENGTH));
    let mut sources = ListedPaletteSources::default();
    for index in 0..header.number_of_palettes {
        let start = header
            .first_palette_header_offset
            .saturating_add(index.saturating_mul(palette_header::LENGTH));
        let palette_header = PaletteHeader::read(bytes.get(start..).ok_or(SpriteError::Truncated)?)?;
        sources.push(&palette_header);
        let palette = match sources.get(index).and_then(|listed| listed.colors_from) {
            Some(own) if own == index => {
                let colors = bytes
                    .get(header.palette_colors(&palette_header))
                    .ok_or(SpriteError::Truncated)?;
                Arc::new(PaletteHeader::palette(colors))
            }
            // An earlier slot's colours, shared.
            Some(earlier) => palettes.get(earlier).unwrap_or(palettes.fallback()).clone(),
            None => palettes.fallback().clone(),
        };
        palettes.add_identified(palette_header.id, palette, palette_header.color_count);
    }
    Ok(palettes)
}

/// A sprite's header.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpriteHeader {
    pub id: SpriteId,
    axis: IVec2,
    size: Size,
    pub linked_index: usize,
    format: u8,
    color_depth: u8,
    offset: usize,
    length: usize,
    palette: usize,
    flags: u16,
}

impl SpriteHeader {
    /// Reads the header `bytes` starts with.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, SpriteError> {
        Ok(Self {
            id: SpriteId::new(
                read_u16(bytes, sprite_header::GROUP)? as i32,
                read_u16(bytes, sprite_header::IMAGE)? as i32,
            ),
            axis: IVec2::new(
                read_i16(bytes, sprite_header::AXIS_X)? as i32,
                read_i16(bytes, sprite_header::AXIS_Y)? as i32,
            ),
            size: Size::new(
                read_u16(bytes, sprite_header::WIDTH)? as u32,
                read_u16(bytes, sprite_header::HEIGHT)? as u32,
            ),
            linked_index: read_u16(bytes, sprite_header::LINKED_INDEX)? as usize,
            format: read_u8(bytes, sprite_header::FORMAT)?,
            color_depth: read_u8(bytes, sprite_header::COLOR_DEPTH)?,
            offset: read_u32(bytes, sprite_header::DATA_OFFSET)? as usize,
            length: read_u32(bytes, sprite_header::DATA_LENGTH)? as usize,
            palette: read_u16(bytes, sprite_header::PALETTE_INDEX)? as usize,
            flags: read_u16(bytes, sprite_header::FLAGS)?,
        })
    }

    /// A linked sprite shows the image of an earlier one.
    pub(crate) fn is_linked(&self) -> bool {
        self.length == 0
    }

    /// The palette slot its header names.
    pub(crate) fn palette_slot(&self) -> usize {
        self.palette
    }

    pub(crate) fn axis(&self) -> IVec2 {
        self.axis
    }

    /// The sprite's entry. Not for a linked sprite.
    pub(crate) fn entry(&self, header: &SpriteFileHeader) -> SpriteEntry {
        let encoding = SpriteEncoding::from_version2_format(self.format);
        let block = if self.flags & FLAG_TRANSLATED_DATA == 0 {
            header.literal_data
        } else {
            header.translated_data
        };
        let start = block.saturating_add(self.offset);
        let payload_start = if encoding == SpriteEncoding::Raw {
            start
        } else {
            start.saturating_add(DECODED_LENGTH_PREFIX)
        };
        SpriteEntry {
            id: self.id,
            info: SpriteInfo {
                size: self.size,
                axis: self.axis,
                color_depth: self.color_depth,
            },
            // A length shorter than the prefix makes an empty range
            // that decoding reports as truncated.
            data: payload_start..start.saturating_add(self.length),
            encoding,
            palette: Some(self.palette),
        }
    }
}

/// Every sprite's entry, in file order, on the palette slot its own header names. A linked
/// sprite shows the image of the earlier sprite it links to, and keeps its own slot, as
/// Ikemen-GO does; one linking to itself or a later sprite shows nothing.
fn read_sprites(bytes: &[u8], header: &SpriteFileHeader) -> Result<Vec<SpriteEntry>, SpriteError> {
    let mut entries: Vec<SpriteEntry> =
        Vec::with_capacity(header.number_of_sprites.min(bytes.len() / sprite_header::LENGTH));
    for index in 0..header.number_of_sprites {
        let start = header
            .first_sprite_header_offset
            .saturating_add(index.saturating_mul(sprite_header::LENGTH));
        let sprite_header = SpriteHeader::read(bytes.get(start..).ok_or(SpriteError::Truncated)?)?;
        let entry = if sprite_header.is_linked() {
            let mut entry = SpriteEntry::linked(
                &entries,
                sprite_header.linked_index,
                sprite_header.id,
                sprite_header.axis(),
            );
            // A sprite that shows nothing keeps having no palette.
            if entry.palette.is_some() {
                entry.palette = Some(sprite_header.palette_slot());
            }
            entry
        } else {
            sprite_header.entry(header)
        };
        entries.push(entry);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::png::tests::png_bytes;
    use crate::{Color, Sprite, SpriteFile, SpritePixels};

    const HEADER_LENGTH: usize = header::LENGTH;
    const FORMAT_RAW: u8 = 0;
    const FORMAT_RLE8: u8 = 2;
    const FORMAT_PNG8: u8 = 10;

    /// A palette written by [`palettes_file_bytes`]: colour 1 is `level` grey, the others black.
    /// A linked one names the slot whose colours it takes and has none of its own.
    struct WrittenPalette {
        id: PaletteId,
        color_count: usize,
        level: u8,
        linked_to: Option<usize>,
    }

    fn listed(group: i32, item: i32, color_count: usize, level: u8) -> WrittenPalette {
        WrittenPalette {
            id: PaletteId::new(group, item),
            color_count,
            level,
            linked_to: None,
        }
    }

    /// A 1×1 raw sprite of index 1, of `color_depth` bits, on palette `slot`; a linked one shows
    /// the image of the sprite it names.
    struct WrittenSprite {
        slot: usize,
        color_depth: u8,
        linked_to: Option<usize>,
    }

    /// An 8-bit sprite on `slot`.
    fn on(slot: usize) -> WrittenSprite {
        WrittenSprite {
            slot,
            color_depth: 8,
            linked_to: None,
        }
    }

    /// A 5-bit sprite on `slot`.
    fn five_bit(slot: usize) -> WrittenSprite {
        WrittenSprite {
            color_depth: 5,
            ..on(slot)
        }
    }

    /// A sprite on `slot` showing the image of sprite `linked_to`.
    fn linked_sprite(linked_to: usize, slot: usize) -> WrittenSprite {
        WrittenSprite {
            linked_to: Some(linked_to),
            ..on(slot)
        }
    }

    /// A palette with no colours of its own, naming the slot whose colours it takes.
    fn linked_palette(group: i32, item: i32, color_count: usize, slot: usize) -> WrittenPalette {
        WrittenPalette {
            linked_to: Some(slot),
            ..listed(group, item, color_count, 0)
        }
    }

    /// A file listing `palettes` and `sprites`, sprite `0, k` being the `k`-th.
    fn palettes_file_bytes(palettes: &[WrittenPalette], sprites: &[WrittenSprite]) -> Vec<u8> {
        let put_u16 = |bytes: &mut Vec<u8>, value: usize| bytes.extend_from_slice(&(value as u16).to_le_bytes());
        let put_u32 = |bytes: &mut Vec<u8>, value: usize| bytes.extend_from_slice(&(value as u32).to_le_bytes());
        let sprite_table = HEADER_LENGTH;
        let palette_table = sprite_table + sprites.len() * sprite_header::LENGTH;
        let literal_data = palette_table + palettes.len() * palette_header::LENGTH;
        let mut data = Vec::new();
        let mut palette_headers = Vec::new();
        for palette in palettes {
            put_u16(&mut palette_headers, palette.id.group as usize);
            put_u16(&mut palette_headers, palette.id.item as usize);
            put_u16(&mut palette_headers, palette.color_count);
            put_u16(&mut palette_headers, palette.linked_to.unwrap_or(0));
            put_u32(&mut palette_headers, data.len());
            if palette.linked_to.is_some() {
                put_u32(&mut palette_headers, 0);
                continue;
            }
            put_u32(&mut palette_headers, palette.color_count * COLOR_STRIDE);
            for index in 0..palette.color_count {
                let level = if index == 1 { palette.level } else { 0 };
                data.extend_from_slice(&[level, level, level, 0]);
            }
        }
        let mut sprite_headers = Vec::new();
        for (image, written) in sprites.iter().enumerate() {
            let mut sprite = vec![0u8; sprite_header::LENGTH];
            sprite[sprite_header::IMAGE..][..2].copy_from_slice(&(image as u16).to_le_bytes());
            sprite[sprite_header::WIDTH..][..2].copy_from_slice(&1u16.to_le_bytes());
            sprite[sprite_header::HEIGHT..][..2].copy_from_slice(&1u16.to_le_bytes());
            sprite[sprite_header::FORMAT] = FORMAT_RAW;
            sprite[sprite_header::COLOR_DEPTH] = written.color_depth;
            sprite[sprite_header::PALETTE_INDEX..][..2].copy_from_slice(&(written.slot as u16).to_le_bytes());
            if let Some(linked) = written.linked_to {
                sprite[sprite_header::LINKED_INDEX..][..2].copy_from_slice(&(linked as u16).to_le_bytes());
            } else {
                sprite[sprite_header::DATA_OFFSET..][..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
                sprite[sprite_header::DATA_LENGTH..][..4].copy_from_slice(&1u32.to_le_bytes());
                data.push(1);
            }
            sprite_headers.extend_from_slice(&sprite);
        }
        let mut bytes = vec![0u8; HEADER_LENGTH];
        bytes[..super::super::SIGNATURE.len()].copy_from_slice(super::super::SIGNATURE);
        bytes[super::super::MAJOR_VERSION_OFFSET] = 2;
        for (offset, value) in [
            (header::SPRITE_TABLE, sprite_table),
            (header::SPRITE_COUNT, sprites.len()),
            (header::PALETTE_TABLE, palette_table),
            (header::PALETTE_COUNT, palettes.len()),
            (header::LITERAL_DATA, literal_data),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        bytes.extend_from_slice(&sprite_headers);
        bytes.extend_from_slice(&palette_headers);
        bytes.extend_from_slice(&data);
        bytes
    }

    /// The grey level each sprite `0, k` draws its pixel in, read whole and read in parts.
    fn drawn_levels(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let file = SpriteFile::parse(bytes.into()).unwrap();
        let level = |sprite: Sprite| match sprite.pixels {
            SpritePixels::Indexed { indices, palette, .. } => palette.color(indices[0]).red,
            SpritePixels::TrueColor { .. } => panic!("an indexed sprite"),
        };
        let mut ids: Vec<SpriteId> = file.ids().collect();
        ids.sort_by_key(|id| id.image);
        let whole = ids.iter().map(|&id| level(file.decode(id).unwrap())).collect();
        let parts = ids
            .iter()
            .map(|&id| {
                let mut reader = crate::SpriteFileReader::new(&[id]);
                reader.want(id);
                while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
                    let end = range.end().min(bytes.len() as u64) as usize;
                    reader.supply(&bytes[range.start as usize..end]);
                }
                level(reader.take_finished().unwrap().result.unwrap())
            })
            .collect();
        (whole, parts)
    }

    /// The palette each sprite `0, k` counts as being on, read in parts.
    fn palette_sources(bytes: &[u8]) -> Vec<crate::PaletteSource> {
        let count = SpriteFile::parse(bytes.to_vec().into()).unwrap().len() as i32;
        read_by_fresh_readers(bytes, &(0..count).collect::<Vec<_>>())
            .into_iter()
            .map(|drawn| drawn.unwrap().unwrap().1)
            .collect()
    }

    fn on_listed(group: i32, item: i32, color_count: usize) -> crate::PaletteSource {
        crate::PaletteSource::Listed {
            id: PaletteId::new(group, item),
            color_count,
        }
    }

    #[test]
    fn a_sprite_draws_in_the_slot_it_names_and_a_repeated_id_takes_its_first_palettes_colours() {
        let bytes = palettes_file_bytes(
            &[
                listed(1, 1, Palette::COLOR_COUNT, 10),
                listed(1, 1, Palette::COLOR_COUNT, 20),
                listed(2, 2, 32, 30),
            ],
            &[on(0), on(1), on(2), five_bit(2)],
        );
        let (whole, parts) = drawn_levels(&bytes);
        assert_eq!(whole, [10, 10, 30, 30], "whatever their colour depths");
        assert_eq!(parts, whole);
        assert_eq!(
            palette_sources(&bytes),
            [
                on_listed(1, 1, Palette::COLOR_COUNT),
                on_listed(1, 1, Palette::COLOR_COUNT),
                on_listed(2, 2, 32),
                on_listed(2, 2, 32),
            ]
        );
    }

    #[test]
    fn sprites_linked_to_one_image_in_one_palette_show_the_same_picture() {
        let bytes = palettes_file_bytes(
            &[listed(0, 0, Palette::COLOR_COUNT, 10)],
            &[on(0), on(0), linked_sprite(1, 0)],
        );
        let file = SpriteFile::parse(bytes.as_slice().into()).unwrap();
        let picture = |image| file.picture(SpriteId::new(0, image));
        assert_eq!(picture(1), picture(2));
        assert_ne!(picture(0), picture(1), "alike, but not linked");
        assert_eq!(picture(9), None, "a sprite the file lacks");
    }

    #[test]
    fn a_sprites_colour_depth_and_a_palettes_colour_count_are_kept_as_written() {
        let bytes = palettes_file_bytes(
            &[listed(0, 0, Palette::COLOR_COUNT, 10), listed(0, 1, 32, 20)],
            &[on(0), five_bit(1), linked_sprite(1, 0)],
        );
        let file = SpriteFile::parse(bytes.as_slice().into()).unwrap();
        let depth = |image| file.info(SpriteId::new(0, image)).unwrap().color_depth;
        assert_eq!([depth(0), depth(1)], [8, 5]);
        assert_eq!(depth(2), 5, "a linked sprite's is the image's it shows");
        let picture = |image| file.picture(SpriteId::new(0, image)).unwrap();
        assert_ne!(picture(1), picture(2), "linked, but drawn in another palette");
        let counts: Vec<_> = file.palettes().iter().map(|listed| listed.color_count).collect();
        assert_eq!(counts, [Palette::COLOR_COUNT, 32]);
    }

    #[test]
    fn a_linked_palette_takes_the_slot_it_names_and_one_naming_itself_or_later_the_first_slot() {
        let bytes = palettes_file_bytes(
            &[
                listed(1, 1, Palette::COLOR_COUNT, 10),
                listed(2, 2, 32, 20),
                linked_palette(3, 3, Palette::COLOR_COUNT, 1),
                linked_palette(4, 4, 32, 3),
                linked_palette(5, 5, 32, 7),
                listed(6, 6, Palette::COLOR_COUNT, 60),
            ],
            &[on(0), on(1), on(2), on(3), on(4), on(5)],
        );
        let (whole, parts) = drawn_levels(&bytes);
        assert_eq!(whole, [10, 20, 20, 10, 10, 60]);
        assert_eq!(parts, whole);
        // A sprite counts as being on the slot it names, with the colour count of the palette
        // holding its colours.
        let sources = palette_sources(&bytes);
        assert_eq!(sources[2], on_listed(3, 3, 32));
        assert_eq!(sources[3], on_listed(4, 4, Palette::COLOR_COUNT));
        assert_eq!(sources[4], on_listed(5, 5, Palette::COLOR_COUNT));
    }

    #[test]
    fn a_repeated_id_takes_the_slot_its_first_palette_names_as_that_slot_is_when_it_comes() {
        // Slot 1 links ahead to slot 2, not read yet, so it takes slot 0's colours. Slot 3 repeats
        // slot 1's id: by then slot 2 is read, and gives its own.
        let bytes = palettes_file_bytes(
            &[
                listed(1, 1, Palette::COLOR_COUNT, 10),
                linked_palette(2, 2, Palette::COLOR_COUNT, 2),
                listed(3, 3, Palette::COLOR_COUNT, 30),
                listed(2, 2, Palette::COLOR_COUNT, 40),
            ],
            &[on(1), on(3)],
        );
        let (whole, parts) = drawn_levels(&bytes);
        assert_eq!(whole, [10, 30]);
        assert_eq!(parts, whole);
    }

    #[test]
    fn a_linked_sprite_draws_the_image_it_links_to_in_its_own_slot() {
        let bytes = palettes_file_bytes(
            &[listed(1, 1, Palette::COLOR_COUNT, 10), listed(2, 2, 32, 20)],
            &[
                on(0),
                linked_sprite(0, 1),
                linked_sprite(1, 0),
                five_bit(1),
                linked_sprite(3, 0),
            ],
        );
        let (whole, parts) = drawn_levels(&bytes);
        assert_eq!(whole, [10, 20, 10, 20, 10]);
        assert_eq!(parts, whole);
        assert_eq!(palette_sources(&bytes)[1], on_listed(2, 2, 32));
    }

    #[test]
    fn a_sprite_on_a_slot_the_file_does_not_list_draws_in_the_first() {
        let bytes = palettes_file_bytes(
            &[listed(1, 1, 32, 10), listed(2, 2, Palette::COLOR_COUNT, 20)],
            &[on(7), linked_sprite(0, 9), on(1)],
        );
        let (whole, parts) = drawn_levels(&bytes);
        assert_eq!(whole, [10, 10, 20]);
        assert_eq!(parts, whole);
        assert_eq!(palette_sources(&bytes)[..2], [on_listed(1, 1, 32), on_listed(1, 1, 32)]);
    }

    #[test]
    fn a_sprite_without_listed_colours_draws_in_a_grey_ramp() {
        // A grey ramp draws index 1 at level 1.
        let none_listed = palettes_file_bytes(&[], &[on(0), on(3)]);
        assert_eq!(drawn_levels(&none_listed), (vec![1, 1], vec![1, 1]));
        assert_eq!(palette_sources(&none_listed), [crate::PaletteSource::Unknown; 2]);
        // The first slot naming itself has no colours to give, nor do the slots taking its.
        let none_held = palettes_file_bytes(
            &[
                linked_palette(1, 1, Palette::COLOR_COUNT, 0),
                linked_palette(2, 2, Palette::COLOR_COUNT, 0),
                listed(3, 3, Palette::COLOR_COUNT, 30),
            ],
            &[on(0), on(1), on(5), on(2)],
        );
        assert_eq!(drawn_levels(&none_held), (vec![1, 1, 1, 30], vec![1, 1, 1, 30]));
        assert_eq!(palette_sources(&none_held)[..3], [crate::PaletteSource::Unknown; 3]);
    }

    #[test]
    fn a_palette_reads_the_colours_its_data_holds_whatever_its_header_counts() {
        // The first palette holds 256 colours and says 1; the second holds 1 and says 256.
        let mut bytes = palettes_file_bytes(
            &[listed(1, 1, Palette::COLOR_COUNT, 40), listed(2, 2, 1, 50)],
            &[on(0), on(1)],
        );
        let table = read_u32(&bytes, header::PALETTE_TABLE).unwrap() as usize;
        for (slot, said) in [(0, 1u16), (1, Palette::COLOR_COUNT as u16)] {
            let field = table + slot * palette_header::LENGTH + palette_header::COLOR_COUNT;
            bytes[field..field + 2].copy_from_slice(&said.to_le_bytes());
        }
        // Index 1 is past the second palette's data, so black.
        assert_eq!(drawn_levels(&bytes), (vec![40, 0], vec![40, 0]));
    }

    /// What reading sprite `0, k` gives: the grey level it draws its pixel in and the palette it
    /// is on, or the error; `None` when the reader never finishes it.
    type DrawnSprite = Option<Result<(u8, crate::PaletteSource), SpriteError>>;

    /// Answers `reader` from `bytes` until it is idle, as a host does: ranges cut at the end of
    /// the file, and nothing for one past it.
    fn answer_all(reader: &mut crate::SpriteFileReader, bytes: &[u8]) {
        while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
            if range.start > bytes.len() as u64 {
                reader.reached_end();
            } else {
                let end = range.end().min(bytes.len() as u64) as usize;
                reader.supply(&bytes[range.start as usize..end]);
            }
        }
    }

    fn drawn(read: crate::ReadSprite) -> Result<(u8, crate::PaletteSource), SpriteError> {
        let sprite = read.result?;
        match sprite.pixels {
            SpritePixels::Indexed { indices, palette, .. } => Ok((palette.color(indices[0]).red, read.palette_source)),
            SpritePixels::TrueColor { .. } => panic!("an indexed sprite"),
        }
    }

    #[test]
    fn sprites_decoded_into_used_memory_match_and_know_their_largest_index() {
        let bytes = many_palettes_file_bytes();
        let file = SpriteFile::parse(bytes.clone().into()).unwrap();
        let ids: Vec<SpriteId> = file.ids().collect();
        let mut reader = crate::SpriteFileReader::new(&ids);
        for &id in &ids {
            // Memory that held larger indices than any sprite here.
            let used = || vec![u8::MAX; 3];
            let whole = file.decode(id);
            let reused = file.decode_reusing(id, used());
            assert_eq!(reused, whole, "{id:?}");
            reader.reuse_buffer(used());
            reader.want(id);
            answer_all(&mut reader, &bytes);
            let read = reader.take_finished().expect("the reader finished");
            assert_eq!(read.result, whole, "{id:?} in parts");
            // Sprites compare by pixels and palette only, so the largest index is checked apart.
            for sprite in [&whole, &reused, &read.result] {
                if let Ok(Sprite {
                    pixels:
                        SpritePixels::Indexed {
                            indices, largest_index, ..
                        },
                    ..
                }) = sprite
                {
                    assert_eq!(*largest_index, indices.iter().copied().max().or(Some(0)), "{id:?}");
                }
            }
        }
    }

    /// Sprites `0, k` for each `k` of `order`, all read by one reader, one after the other.
    fn read_by_one_reader(bytes: &[u8], order: &[i32]) -> Vec<DrawnSprite> {
        let ids: Vec<SpriteId> = order.iter().map(|&image| SpriteId::new(0, image)).collect();
        let mut reader = crate::SpriteFileReader::new(&ids);
        ids.iter()
            .map(|&id| {
                reader.want(id);
                answer_all(&mut reader, bytes);
                let finished = reader.take_finished().map(drawn);
                assert!(reader.take_finished().is_none() && !reader.is_busy());
                finished
            })
            .collect()
    }

    /// Sprites `0, k` for each `k` of `order`, each read by a reader of its own.
    fn read_by_fresh_readers(bytes: &[u8], order: &[i32]) -> Vec<DrawnSprite> {
        order
            .iter()
            .flat_map(|&image| read_by_one_reader(bytes, &[image]))
            .collect()
    }

    /// Palettes sharing ids, with as many colours as an 8-bit sprite and fewer, linked to earlier
    /// slots and to a later one; and sprites on each slot, on a slot the file doesn't list, of 8
    /// and 5 bits, and linked through sprites on other slots.
    fn many_palettes_file_bytes() -> Vec<u8> {
        palettes_file_bytes(
            &[
                listed(1, 1, Palette::COLOR_COUNT, 10),
                listed(1, 1, 32, 20),
                listed(2, 2, Palette::COLOR_COUNT, 30),
                linked_palette(3, 3, Palette::COLOR_COUNT, 1),
                listed(2, 2, 32, 50),
                listed(4, 4, 32, 60),
                linked_palette(5, 5, Palette::COLOR_COUNT, 9),
                listed(1, 1, Palette::COLOR_COUNT, 80),
                linked_palette(4, 4, Palette::COLOR_COUNT, 2),
                listed(6, 6, Palette::COLOR_COUNT, 100),
            ],
            &[
                on(0),
                on(1),
                on(2),
                on(3),
                on(4),
                on(5),
                on(6),
                on(7),
                on(8),
                on(9),
                five_bit(1),
                five_bit(4),
                five_bit(5),
                on(12),
                linked_sprite(9, 1),
                linked_sprite(1, 7),
                linked_sprite(12, 5),
                linked_sprite(13, 0),
                linked_sprite(9, 12),
                five_bit(8),
            ],
        )
    }

    #[test]
    fn one_reader_reading_many_sprites_in_any_order_draws_each_as_a_fresh_one_does() {
        // However far the palette headers already read reach, every sprite is drawn in the
        // palette a reader of its own finds for it, and the whole file agrees.
        let bytes = many_palettes_file_bytes();
        let file = SpriteFile::parse(bytes.clone().into()).unwrap();
        let count = file.len() as i32;
        let ascending: Vec<i32> = (0..count).collect();
        let descending: Vec<i32> = (0..count).rev().collect();
        let mut numbers = crate::encoding::reference_writer::MadeUpNumbers::new(0x5EED_00FF);
        let mut shuffled = ascending.clone();
        for position in (1..shuffled.len()).rev() {
            shuffled.swap(position, numbers.below(position + 1));
        }
        for order in [&ascending, &descending, &shuffled] {
            let expected = read_by_fresh_readers(&bytes, order);
            assert_eq!(read_by_one_reader(&bytes, order), expected, "order {order:?}");
            for (&image, drawn) in order.iter().zip(&expected) {
                let whole = file.decode(SpriteId::new(0, image)).unwrap();
                let SpritePixels::Indexed { indices, palette, .. } = whole.pixels else {
                    panic!("indexed")
                };
                let (level, _) = drawn.as_ref().unwrap().as_ref().unwrap();
                assert_eq!(palette.color(indices[0]).red, *level, "sprite {image}, read whole");
            }
        }
        // Slots 1 and 7 repeat slot 0's id, slot 4 slot 2's and slot 8 slot 5's; slot 3 links to
        // slot 1 and slot 6 ahead, to slot 9; sprite 13 and the one linked on slot 12 name a slot
        // the file doesn't list.
        let levels: Vec<u8> = read_by_fresh_readers(&bytes, &ascending)
            .into_iter()
            .map(|drawn| drawn.unwrap().unwrap().0)
            .collect();
        assert_eq!(
            levels,
            [10, 10, 30, 10, 30, 60, 10, 10, 60, 100, 10, 30, 60, 10, 10, 10, 60, 10, 10, 60]
        );
    }

    #[test]
    fn the_palette_a_sprite_is_on_is_found_without_decoding_it_whatever_was_read_before() {
        let bytes = many_palettes_file_bytes();
        let file = SpriteFile::parse(bytes.clone().into()).unwrap();
        let ids: Vec<SpriteId> = (0..file.len() as i32).map(|image| SpriteId::new(0, image)).collect();
        let expected: Vec<crate::PaletteSource> =
            read_by_fresh_readers(&bytes, &(0..ids.len() as i32).collect::<Vec<_>>())
                .into_iter()
                .map(|drawn| drawn.unwrap().unwrap().1)
                .collect();
        // Asked before any sprite is read, after the last, and in between.
        for read_first in [0, ids.len() / 2, ids.len()] {
            let mut reader = crate::SpriteFileReader::new(&ids);
            for &id in &ids {
                reader.find(id);
            }
            for &id in ids.iter().rev().take(read_first) {
                reader.want(id);
            }
            answer_all(&mut reader, &bytes);
            for (&id, &source) in ids.iter().zip(&expected).rev() {
                assert_eq!(
                    reader.palette_source_in(id, &bytes),
                    source,
                    "{id:?} after {read_first} read"
                );
            }
        }
    }

    #[test]
    fn a_reader_reads_each_palette_header_once_and_only_as_far_as_its_sprites_need() {
        let bytes = many_palettes_file_bytes();
        let field = |offset: usize| read_u32(&bytes, offset).unwrap() as usize;
        let table = field(header::PALETTE_TABLE)
            ..field(header::PALETTE_TABLE) + field(header::PALETTE_COUNT) * palette_header::LENGTH;
        // Sprites on slots 2, 0, 5, 1, 9 and 3, in that order.
        let ids = [2, 0, 5, 1, 9, 3].map(|image| SpriteId::new(0, image));
        let mut reader = crate::SpriteFileReader::new(&ids);
        let mut header_reads = Vec::new();
        for id in ids {
            reader.want(id);
            while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
                let start = range.start as usize;
                if table.contains(&start) {
                    header_reads.push(
                        (start - table.start) / palette_header::LENGTH
                            ..(start - table.start + range.length as usize) / palette_header::LENGTH,
                    );
                }
                reader.supply(&bytes[start..range.end().min(bytes.len() as u64) as usize]);
            }
            assert!(matches!(reader.take_finished().map(drawn), Some(Ok(_))));
        }
        // Slots 0 to 2, then 3 to 5, then 6 to 9: each once, and none past the last needed.
        assert_eq!(header_reads, [0..3, 3..6, 6..10]);
    }

    #[test]
    fn palette_headers_read_while_a_read_of_them_is_on_its_way_change_nothing() {
        // A host may take frames to answer: in between, finding another sprite's palette reads
        // headers the answer also holds.
        let bytes = many_palettes_file_bytes();
        // Sprite 9 needs the headers up to slot 9; sprite 2, found meanwhile, those up to 2.
        let ids: Vec<SpriteId> = [9, 2, 5].map(|image| SpriteId::new(0, image)).to_vec();
        let expected = read_by_fresh_readers(&bytes, &[9, 2, 5]);
        let table = read_u32(&bytes, header::PALETTE_TABLE).unwrap() as u64;
        let mut reader = crate::SpriteFileReader::new(&ids);
        let mut drawn_sprites = Vec::new();
        for &id in &ids {
            reader.want(id);
            while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
                if range.start == table {
                    reader.palette_source_in(SpriteId::new(0, 2), &bytes);
                }
                let end = range.end().min(bytes.len() as u64) as usize;
                reader.supply(&bytes[range.start as usize..end]);
            }
            drawn_sprites.push(reader.take_finished().map(drawn));
        }
        assert_eq!(drawn_sprites, expected);
    }

    #[test]
    fn a_sprite_whose_palette_headers_the_file_cuts_short_fails_and_those_before_still_read() {
        // The palette headers moved to the end of the file, and the file cut in the last one.
        let mut bytes = many_palettes_file_bytes();
        let field = |bytes: &[u8], offset: usize| read_u32(bytes, offset).unwrap() as usize;
        let table = field(&bytes, header::PALETTE_TABLE);
        let headers = bytes[table..table + field(&bytes, header::PALETTE_COUNT) * palette_header::LENGTH].to_vec();
        let moved = bytes.len();
        bytes[header::PALETTE_TABLE..header::PALETTE_TABLE + 4].copy_from_slice(&(moved as u32).to_le_bytes());
        bytes.extend_from_slice(&headers);
        let whole = read_by_fresh_readers(&bytes, &[0, 9]);
        assert!(
            whole.iter().all(|drawn| matches!(drawn, Some(Ok(_)))),
            "moving the headers changes nothing"
        );
        bytes.truncate(bytes.len() - palette_header::LENGTH / 2);

        // Sprite 9 is on the last slot, sprite 0 on the first, sprite 7 on one before the last.
        // The reader gives up on sprite 9 without finishing it: its error is lost.
        let fresh = read_by_fresh_readers(&bytes, &[9, 0, 7]);
        assert_eq!(fresh[0], None);
        assert_eq!(fresh[1], whole[0]);
        assert!(matches!(fresh[2], Some(Ok(_))));
        // Wanted together, those still waiting when it gives up get the error.
        for (order, expected) in [
            (
                [0, 9, 7],
                vec![(0, fresh[1].clone().unwrap()), (7, Err(SpriteError::Truncated))],
            ),
            (
                [7, 0, 9],
                vec![(7, fresh[2].clone().unwrap()), (0, fresh[1].clone().unwrap())],
            ),
        ] {
            let ids = order.map(|image| SpriteId::new(0, image));
            let mut reader = crate::SpriteFileReader::new(&ids);
            ids.iter().for_each(|&id| reader.want(id));
            answer_all(&mut reader, &bytes);
            let mut finished = Vec::new();
            while let Some(read) = reader.take_finished() {
                finished.push((read.id.image, drawn(read)));
            }
            assert_eq!(finished, expected, "wanted together in order {order:?}");
        }
        for order in [[9, 0, 7], [0, 7, 9], [7, 9, 0]] {
            let expected = read_by_fresh_readers(&bytes, &order);
            assert_eq!(read_by_one_reader(&bytes, &order), expected, "order {order:?}");
        }
    }

    /// A file with one palette (colour `i` is `(0, i, 0)`), sprite 9000,0
    /// holding `data`, and sprite 9000,1 linked to sprite `linked_index`.
    fn sprite_file_bytes(width: u16, height: u16, format: u8, data: &[u8], linked_index: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; HEADER_LENGTH];
        bytes[..super::super::SIGNATURE.len()].copy_from_slice(super::super::SIGNATURE);
        bytes[super::super::MAJOR_VERSION_OFFSET] = 2;
        let first_sprite_header_offset = HEADER_LENGTH;
        let first_palette_header_offset = first_sprite_header_offset + 2 * sprite_header::LENGTH;
        let literal_data = first_palette_header_offset + palette_header::LENGTH;
        let palette_length = Palette::COLOR_COUNT * COLOR_STRIDE;
        let put_u16 = |bytes: &mut [u8], offset: usize, value: usize| {
            bytes[offset..offset + 2].copy_from_slice(&(value as u16).to_le_bytes())
        };
        let put_u32 = |bytes: &mut [u8], offset: usize, value: usize| {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes())
        };
        put_u32(&mut bytes, header::SPRITE_TABLE, first_sprite_header_offset);
        put_u32(&mut bytes, header::SPRITE_COUNT, 2);
        put_u32(&mut bytes, header::PALETTE_TABLE, first_palette_header_offset);
        put_u32(&mut bytes, header::PALETTE_COUNT, 1);
        put_u32(&mut bytes, header::LITERAL_DATA, literal_data);

        let mut sprite = vec![0u8; sprite_header::LENGTH];
        put_u16(&mut sprite, sprite_header::GROUP, 9000);
        put_u16(&mut sprite, sprite_header::WIDTH, width as usize);
        put_u16(&mut sprite, sprite_header::HEIGHT, height as usize);
        sprite[sprite_header::AXIS_X..][..2].copy_from_slice(&(-3i16).to_le_bytes());
        sprite[sprite_header::FORMAT] = format;
        put_u32(&mut sprite, sprite_header::DATA_OFFSET, palette_length);
        put_u32(&mut sprite, sprite_header::DATA_LENGTH, data.len());
        bytes.extend_from_slice(&sprite);
        let mut linked = vec![0u8; sprite_header::LENGTH];
        put_u16(&mut linked, sprite_header::GROUP, 9000);
        put_u16(&mut linked, sprite_header::IMAGE, 1);
        put_u16(&mut linked, sprite_header::LINKED_INDEX, linked_index as usize);
        bytes.extend_from_slice(&linked);

        let mut palette = vec![0u8; palette_header::LENGTH];
        put_u16(&mut palette, palette_header::COLOR_COUNT, Palette::COLOR_COUNT);
        put_u32(&mut palette, palette_header::DATA_LENGTH, palette_length);
        bytes.extend_from_slice(&palette);
        for index in 0..Palette::COLOR_COUNT {
            bytes.extend_from_slice(&[0, index as u8, 0, 0]);
        }
        bytes.extend_from_slice(data);
        bytes
    }

    fn with_length_prefix(payload: &[u8], decoded_length: u32) -> Vec<u8> {
        let mut data = decoded_length.to_le_bytes().to_vec();
        data.extend_from_slice(payload);
        data
    }

    #[test]
    fn decodes_rle8_sprites_with_their_palette() {
        let data = with_length_prefix(&[0x42, 7, 1, 2], 4);
        let file = SpriteFile::parse(sprite_file_bytes(2, 2, FORMAT_RLE8, &data, 0).into()).unwrap();
        let image = file.decode(SpriteId::new(9000, 1)).unwrap();
        assert_eq!(image.axis, IVec2::new(0, 0));
        assert_eq!(image.size, Size::new(2, 2));
        let SpritePixels::Indexed { indices, palette, .. } = image.pixels else {
            panic!("indexed")
        };
        assert_eq!(indices, [7, 7, 1, 2]);
        assert_eq!(palette.color(7), Color::new(0, 7, 0));
        assert_eq!(file.info(SpriteId::new(9000, 0)).unwrap().axis, IVec2::new(-3, 0));
        assert_eq!(file.palettes().len(), 1);
        assert!(file.palette(PaletteId::new(0, 0)).is_some());
    }

    #[test]
    fn raw_data_has_no_length_prefix() {
        let file = SpriteFile::parse(sprite_file_bytes(2, 1, FORMAT_RAW, &[5, 6], 0).into()).unwrap();
        let SpritePixels::Indexed { indices, .. } = file.decode(SpriteId::new(9000, 0)).unwrap().pixels else {
            panic!("indexed")
        };
        assert_eq!(indices, [5, 6]);
    }

    #[test]
    fn indexed_png_uses_the_file_palette() {
        let png = png_bytes(2, 1, png::ColorType::Indexed, png::BitDepth::Eight, &[3, 4]);
        let data = with_length_prefix(&png, 2);
        let file = SpriteFile::parse(sprite_file_bytes(2, 1, FORMAT_PNG8, &data, 0).into()).unwrap();
        let SpritePixels::Indexed { indices, palette, .. } = file.decode(SpriteId::new(9000, 0)).unwrap().pixels else {
            panic!("indexed")
        };
        assert_eq!(indices, [3, 4]);
        assert_eq!(palette.color(4), Color::new(0, 4, 0));
    }

    #[test]
    fn unknown_formats_fail_only_when_decoded() {
        let file = SpriteFile::parse(sprite_file_bytes(1, 1, 1, &[0; 5], 0).into()).unwrap();
        assert!(matches!(
            file.decode(SpriteId::new(9000, 0)),
            Err(SpriteError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn links_to_itself_are_empty() {
        let data = with_length_prefix(&[1], 1);
        let file = SpriteFile::parse(sprite_file_bytes(1, 1, FORMAT_RLE8, &data, 1).into()).unwrap();
        let image = file.decode(SpriteId::new(9000, 1)).unwrap();
        assert_eq!(image.size, Size::new(0, 0));
    }
}
