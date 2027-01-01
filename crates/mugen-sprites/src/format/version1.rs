//! SFF v1: a 512-byte header, then a walk of 32-byte subheaders, each
//! followed by a PCX image.
//!
//! A sprite either carries its own palette at the end of its PCX image or
//! shares the palette of the sprite before it. The block reading follows
//! Ikemen-GO, because stored lengths can't be trusted: sprites that share
//! the previous palette count 768 palette bytes they don't hold.

use std::ops::Range;

use mugen_geometry::IVec2;

use super::{SpriteEntry, SpriteFileFormat, SpriteIndex};
use crate::bytes::{read_i16, read_u16, read_u32, read_u8};
use crate::encoding::{pcx, SpriteEncoding};
use crate::palette_table::PaletteTable;
use crate::{Palette, SpriteError, SpriteId, SpriteInfo, PCX_COLOR_DEPTH};

/// File header field offsets.
mod header {
    pub const IMAGE_COUNT: usize = 20;
    pub const FIRST_SUBHEADER: usize = 24;
    /// The header's full length; the first subheader usually follows it.
    #[cfg(test)]
    pub const LENGTH: usize = 512;
}

/// SpriteFileSubHeader field offsets.
mod subheader {
    pub const NEXT: usize = 0;
    pub const DATA_LENGTH: usize = 4;
    pub const AXIS_X: usize = 8;
    pub const AXIS_Y: usize = 10;
    pub const GROUP: usize = 12;
    pub const IMAGE: usize = 14;
    pub const LINKED_INDEX: usize = 16;
    pub const SAME_PALETTE: usize = 18;
    /// The subheader's full length; the sprite's data follows it.
    pub const LENGTH: usize = 32;
}

pub(crate) struct SffVersion1Reader;

impl SpriteFileFormat for SffVersion1Reader {
    fn read_index(bytes: &[u8]) -> Result<SpriteIndex, SpriteError> {
        let mut walk = SubHeaderWalk::start(bytes)?;
        while let Some(offset) = walk.next_subheader() {
            let Some(subheader) = bytes.get(offset..offset.saturating_add(SUBHEADER_LENGTH)) else {
                break;
            };
            walk.add(subheader, offset, Some(bytes.len()))?;
        }
        walk.into_index(bytes)
    }
}

/// How much of a file holds what the walk starts from.
pub(crate) const VERSION1_HEADER_LENGTH: usize = header::FIRST_SUBHEADER + 4;
pub(crate) const SUBHEADER_LENGTH: usize = subheader::LENGTH;

/// Going through a file's walk of subheaders, one at a time. Only the
/// subheaders are needed, so the same walk serves a whole file in memory and a
/// file read in parts.
#[derive(Clone, Debug)]
pub(crate) struct SubHeaderWalk {
    remaining: usize,
    next: usize,
    sprites: Vec<WalkedSubHeader>,
    /// The last sprite that holds a palette.
    palette_owner: Option<usize>,
}

/// One sprite of the walk.
#[derive(Clone, Debug)]
pub(crate) struct WalkedSubHeader {
    pub id: SpriteId,
    pub axis: IVec2,
    pub content: SubHeaderContent,
}

/// What a sprite of the walk shows.
#[derive(Clone, Debug)]
pub(crate) enum SubHeaderContent {
    Image(PcxBlock),
    /// The image of an earlier sprite, by its place in the walk.
    Linked(usize),
    /// A link to itself or a later sprite: nothing (Ikemen-GO behaviour).
    Empty,
}

/// A sprite's own data block, and where its palette is.
#[derive(Clone, Debug)]
pub(crate) struct PcxBlock {
    pub block: Range<usize>,
    pub palette: PcxPalette,
}

/// Where a sprite's palette is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PcxPalette {
    /// At the end of its own block.
    Own,
    /// In the block of an earlier sprite, by its place in the walk.
    SharedFrom(usize),
    /// Its block is too short to hold one, so it uses the last palette, if
    /// any, and has no pixels.
    TooShort(Option<usize>),
}

impl SubHeaderWalk {
    /// Starts from the first bytes of the file ([`VERSION1_HEADER_LENGTH`]).
    pub(crate) fn start(file_start: &[u8]) -> Result<Self, SpriteError> {
        Ok(Self {
            remaining: read_u32(file_start, header::IMAGE_COUNT)? as usize,
            next: read_u32(file_start, header::FIRST_SUBHEADER)? as usize,
            sprites: Vec::new(),
            palette_owner: None,
        })
    }

    /// Where the next subheader is, or `None` when the walk has ended.
    pub(crate) fn next_subheader(&self) -> Option<usize> {
        (self.remaining > 0 && self.next != 0).then_some(self.next)
    }

    /// Ends the walk: the file ended before it did.
    pub(crate) fn end(&mut self) {
        self.remaining = 0;
    }

    /// Adds the sprite of the subheader at `offset`. `file_length` limits its
    /// block when it is known.
    pub(crate) fn add(
        &mut self,
        bytes: &[u8],
        offset: usize,
        file_length: Option<usize>,
    ) -> Result<&WalkedSubHeader, SpriteError> {
        let subheader = SpriteFileSubHeader::read(bytes, offset)?;
        let content = if subheader.data_length == 0 {
            if subheader.linked_index < self.sprites.len() {
                SubHeaderContent::Linked(subheader.linked_index)
            } else {
                SubHeaderContent::Empty
            }
        } else {
            let block = subheader.data_block(file_length);
            let shared = self.palette_owner.filter(|_| subheader.same_palette);
            let palette = match shared {
                Some(owner) => PcxPalette::SharedFrom(owner),
                None if holds_a_palette(&block) => {
                    self.palette_owner = Some(self.sprites.len());
                    PcxPalette::Own
                }
                None => PcxPalette::TooShort(self.palette_owner),
            };
            SubHeaderContent::Image(PcxBlock { block, palette })
        };
        self.sprites.push(WalkedSubHeader {
            id: subheader.id,
            axis: subheader.axis,
            content,
        });
        self.remaining -= 1;
        if subheader.next <= offset {
            self.remaining = 0;
        }
        self.next = subheader.next;
        Ok(self.sprites.last().expect("just pushed"))
    }

    pub(crate) fn sprites(&self) -> &[WalkedSubHeader] {
        &self.sprites
    }

    /// The image a sprite shows, following a link.
    pub(crate) fn image(&self, index: usize) -> Option<&PcxBlock> {
        match &self.sprites.get(index)?.content {
            SubHeaderContent::Image(image) => Some(image),
            SubHeaderContent::Linked(target) if *target < index => self.image(*target),
            SubHeaderContent::Linked(_) | SubHeaderContent::Empty => None,
        }
    }

    /// Turns the walk into an index, reading sizes and palettes from the
    /// file's bytes.
    fn into_index(self, bytes: &[u8]) -> Result<SpriteIndex, SpriteError> {
        let mut entries: Vec<SpriteEntry> = Vec::with_capacity(self.sprites.len());
        let mut palettes = PaletteTable::default();
        // The palette table's slot of the palette each sprite holds.
        let mut slots: Vec<Option<usize>> = vec![None; self.sprites.len()];
        for (index, sprite) in self.sprites.iter().enumerate() {
            let entry = match &sprite.content {
                SubHeaderContent::Empty => SpriteEntry::empty(sprite.id, sprite.axis),
                SubHeaderContent::Linked(target) => SpriteEntry::linked(&entries, *target, sprite.id, sprite.axis),
                SubHeaderContent::Image(image) => {
                    let block = &image.block;
                    let size = pcx::image_size(&bytes[block.start.min(bytes.len())..])?;
                    let (pixels_end, palette) = match image.palette {
                        PcxPalette::SharedFrom(owner) => (block.end, slots[owner]),
                        PcxPalette::TooShort(owner) => (block.start, owner.and_then(|owner| slots[owner])),
                        PcxPalette::Own => {
                            let own = OwnPalette::find(bytes, block).expect("the block holds a palette");
                            let slot = palettes.add(own.palette);
                            slots[index] = Some(slot);
                            (own.marker, Some(slot))
                        }
                    };
                    SpriteEntry {
                        id: sprite.id,
                        info: SpriteInfo {
                            size,
                            axis: sprite.axis,
                            color_depth: PCX_COLOR_DEPTH,
                        },
                        data: pixels_data(block.start, pixels_end, bytes.len()),
                        encoding: SpriteEncoding::Pcx,
                        palette,
                    }
                }
            };
            entries.push(entry);
        }
        Ok(SpriteIndex { entries, palettes })
    }
}

/// The encoded pixels of a block. The PCX header always counts, even when no
/// pixels fit.
pub(crate) fn pixels_data(block_start: usize, pixels_end: usize, file_length: usize) -> Range<usize> {
    block_start..pixels_end.max(block_start + pcx::HEADER_LENGTH).min(file_length)
}

/// Whether a block ends late enough in the file to hold a palette.
fn holds_a_palette(block: &Range<usize>) -> bool {
    block.end > pcx::PALETTE_LENGTH
}

struct SpriteFileSubHeader {
    /// Where the subheader is.
    offset: usize,
    next: usize,
    data_length: usize,
    axis: IVec2,
    id: SpriteId,
    linked_index: usize,
    same_palette: bool,
}

impl SpriteFileSubHeader {
    /// Reads a subheader from its own bytes, found at `offset` in the file.
    fn read(bytes: &[u8], offset: usize) -> Result<Self, SpriteError> {
        Ok(Self {
            offset,
            next: read_u32(bytes, subheader::NEXT)? as usize,
            data_length: read_u32(bytes, subheader::DATA_LENGTH)? as usize,
            axis: IVec2::new(
                read_i16(bytes, subheader::AXIS_X)? as i32,
                read_i16(bytes, subheader::AXIS_Y)? as i32,
            ),
            id: SpriteId::new(
                read_u16(bytes, subheader::GROUP)? as i32,
                read_u16(bytes, subheader::IMAGE)? as i32,
            ),
            linked_index: read_u16(bytes, subheader::LINKED_INDEX)? as usize,
            same_palette: read_u8(bytes, subheader::SAME_PALETTE)? != 0,
        })
    }

    fn data_start(&self) -> usize {
        self.offset + subheader::LENGTH
    }

    /// The sprite's data: up to the next subheader when that lies after
    /// the data start, otherwise the stored length. Never past the file, when
    /// its length is known.
    fn data_block(&self, file_length: Option<usize>) -> Range<usize> {
        let start = self.data_start();
        let end = if self.next > start {
            self.next
        } else {
            start.saturating_add(self.data_length)
        };
        start..file_length.map_or(end, |length| end.min(length))
    }
}

/// A palette a sprite carries in its own data block.
pub(crate) struct OwnPalette {
    pub palette: Palette,
    /// Where the palette marker is; the pixel data ends here.
    pub marker: usize,
}

impl OwnPalette {
    /// Looks back from the last place a marker fits, a whole palette before
    /// the end of the block, for the marker, which also works when the
    /// block is padded. Without one, the palette is the last 768 bytes of
    /// the block. `None` when the file can't hold a palette there.
    pub(crate) fn find(bytes: &[u8], block: &Range<usize>) -> Option<Self> {
        let last_marker = block.end.checked_sub(pcx::PALETTE_LENGTH + 1)?;
        let first_pixel = block.start + pcx::HEADER_LENGTH;
        let marker = bytes
            .get(first_pixel..=last_marker)
            .and_then(|pixels| pixels.iter().rposition(|&byte| byte == pcx::PALETTE_MARKER))
            .map_or(last_marker, |position| first_pixel + position);
        let colors = &bytes[marker + 1..marker + 1 + pcx::PALETTE_LENGTH];
        Some(Self {
            palette: Palette::from_bytes(colors, pcx::COLOR_STRIDE),
            marker,
        })
    }

    /// The palette of a block's last bytes, when a marker starts them: no more
    /// of the block is needed then.
    pub(crate) fn from_tail(tail: &[u8]) -> Option<Palette> {
        let (&marker, colors) = tail.split_first()?;
        (marker == pcx::PALETTE_MARKER && colors.len() == pcx::PALETTE_LENGTH)
            .then(|| Palette::from_bytes(colors, pcx::COLOR_STRIDE))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mugen_geometry::Size;

    use super::*;
    use crate::encoding::pcx::tests::{pcx_bytes, pcx_bytes_without_palette};
    use crate::{Color, SpriteFile, SpritePixels};

    /// One sprite of a synthetic SFF v1 file.
    struct TestSprite {
        id: SpriteId,
        axis: IVec2,
        /// The PCX bytes; empty for a linked sprite.
        data: Vec<u8>,
        /// The length written in the subheader; `None` writes the real one.
        stored_length: Option<usize>,
        linked_index: u16,
        same_palette: bool,
    }

    impl TestSprite {
        fn new(group: i32, image: i32, data: Vec<u8>) -> Self {
            Self {
                id: SpriteId::new(group, image),
                axis: IVec2::ZERO,
                data,
                stored_length: None,
                linked_index: 0,
                same_palette: false,
            }
        }

        fn linked(group: i32, image: i32, linked_index: u16) -> Self {
            Self {
                linked_index,
                ..Self::new(group, image, Vec::new())
            }
        }

        /// Shares the previous palette, with a stored length that still
        /// counts the dropped palette, as stock files do.
        fn sharing_palette(mut self) -> Self {
            self.same_palette = true;
            self.stored_length = Some(self.data.len() + pcx::PALETTE_LENGTH);
            self
        }
    }

    fn sprite_file_bytes(sprites: &[TestSprite]) -> Vec<u8> {
        let mut bytes = vec![0u8; header::LENGTH];
        bytes[..super::super::SIGNATURE.len()].copy_from_slice(super::super::SIGNATURE);
        bytes[super::super::MAJOR_VERSION_OFFSET] = 1;
        let put_u32 = |bytes: &mut [u8], offset: usize, value: usize| {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes())
        };
        put_u32(&mut bytes, header::IMAGE_COUNT, sprites.len());
        put_u32(&mut bytes, header::FIRST_SUBHEADER, header::LENGTH);
        for (index, sprite) in sprites.iter().enumerate() {
            let next = if index + 1 == sprites.len() {
                0
            } else {
                bytes.len() + subheader::LENGTH + sprite.data.len()
            };
            let mut fields = vec![0u8; subheader::LENGTH];
            put_u32(&mut fields, subheader::NEXT, next);
            put_u32(
                &mut fields,
                subheader::DATA_LENGTH,
                sprite.stored_length.unwrap_or(sprite.data.len()),
            );
            fields[subheader::AXIS_X..][..2].copy_from_slice(&(sprite.axis.x as i16).to_le_bytes());
            fields[subheader::AXIS_Y..][..2].copy_from_slice(&(sprite.axis.y as i16).to_le_bytes());
            fields[subheader::GROUP..][..2].copy_from_slice(&(sprite.id.group as u16).to_le_bytes());
            fields[subheader::IMAGE..][..2].copy_from_slice(&(sprite.id.image as u16).to_le_bytes());
            fields[subheader::LINKED_INDEX..][..2].copy_from_slice(&sprite.linked_index.to_le_bytes());
            fields[subheader::SAME_PALETTE] = sprite.same_palette as u8;
            bytes.extend_from_slice(&fields);
            bytes.extend_from_slice(&sprite.data);
        }
        bytes
    }

    fn parse(sprites: &[TestSprite]) -> SpriteFile {
        SpriteFile::parse(sprite_file_bytes(sprites).into()).unwrap()
    }

    fn indexed(file: &SpriteFile, group: i32, image: i32) -> (Vec<u8>, Arc<Palette>) {
        match file.decode(SpriteId::new(group, image)).unwrap().pixels {
            SpritePixels::Indexed { indices, palette, .. } => (indices, palette),
            SpritePixels::TrueColor { .. } => panic!("indexed"),
        }
    }

    #[test]
    fn reads_index_links_and_decodes_on_demand() {
        let mut first = TestSprite::new(0, 0, pcx_bytes(2, 2, &[1, 2, 3, 4]));
        first.axis = IVec2::new(1, 2);
        let mut linked = TestSprite::linked(5, 1, 0);
        linked.axis = IVec2::new(3, 4);
        let file = parse(&[first, linked]);
        assert_eq!(file.len(), 2);
        let info = file.info(SpriteId::new(5, 1)).unwrap();
        assert_eq!(info.size, Size::new(2, 2));
        assert_eq!(info.axis, IVec2::new(3, 4));
        let (indices, palette) = indexed(&file, 5, 1);
        assert_eq!(indices, [1, 2, 3, 4]);
        assert_eq!(palette.color(4), Color::new(4, 0, 0));
    }

    #[test]
    fn shared_palette_sprites_end_at_the_next_subheader() {
        // The shared sprite's stored length reaches 768 bytes into the next
        // sprite. Its pixel data is short, so reading past its block would
        // turn the next subheader, which starts with a non-zero offset,
        // into pixels.
        let file = parse(&[
            TestSprite::new(0, 0, pcx_bytes(1, 1, &[1])),
            TestSprite::new(1, 0, pcx_bytes_without_palette(2, 2, &[7, 8])).sharing_palette(),
            TestSprite::new(2, 0, pcx_bytes(1, 1, &[9])),
            TestSprite::new(3, 0, pcx_bytes(1, 1, &[10])),
        ]);
        let (first_indices, first_palette) = indexed(&file, 0, 0);
        let (shared_indices, shared_palette) = indexed(&file, 1, 0);
        assert_eq!(first_indices, [1]);
        // The stream stops early, so its last byte repeats.
        assert_eq!(shared_indices, [7, 8, 8, 8]);
        assert!(Arc::ptr_eq(&first_palette, &shared_palette));
        assert_eq!(indexed(&file, 2, 0).0, [9]);
    }

    #[test]
    fn own_palette_without_a_marker_is_the_end_of_the_block() {
        let mut data = pcx_bytes(1, 1, &[3]);
        let marker = data.len() - pcx::PALETTE_LENGTH - 1;
        data[marker] = 0;
        let mut sprite = TestSprite::new(0, 0, data);
        // A wrong stored length: the block still ends at the next sprite.
        sprite.stored_length = Some(1);
        let file = parse(&[sprite, TestSprite::new(1, 0, pcx_bytes(1, 1, &[4]))]);
        let (indices, palette) = indexed(&file, 0, 0);
        assert_eq!(indices, [3]);
        assert_eq!(palette.color(200), Color::new(200, 0, 0));
    }

    #[test]
    fn own_palette_is_found_through_padding_at_the_end_of_the_block() {
        let mut data = pcx_bytes(1, 1, &[3]);
        data.extend_from_slice(&[0; 5]);
        let file = parse(&[
            TestSprite::new(0, 0, data),
            TestSprite::new(1, 0, pcx_bytes(1, 1, &[4])),
        ]);
        let (indices, palette) = indexed(&file, 0, 0);
        assert_eq!(indices, [3]);
        assert_eq!(palette.color(200), Color::new(200, 0, 0));
    }

    #[test]
    fn a_block_too_short_for_its_palette_shows_nothing() {
        let file = parse(&[
            TestSprite::new(0, 0, pcx_bytes_without_palette(2, 1, &[7, 8])),
            TestSprite::new(1, 0, pcx_bytes(1, 1, &[4])),
        ]);
        assert_eq!(indexed(&file, 0, 0).0, [0, 0]);
    }

    #[test]
    fn links_to_itself_or_later_sprites_are_empty() {
        let file = parse(&[
            TestSprite::new(0, 0, pcx_bytes(1, 1, &[1])),
            TestSprite::linked(1, 0, 1),
            TestSprite::linked(2, 0, 5),
        ]);
        for group in [1, 2] {
            let image = file.decode(SpriteId::new(group, 0)).unwrap();
            assert_eq!(image.size, Size::new(0, 0));
            assert_eq!(image.to_rgba(true), Vec::<u8>::new());
        }
    }

    /// Reads `wanted` a part at a time, as a host that has `bytes` would answer,
    /// and returns the sprite with how many bytes it was asked for.
    fn read_in_parts(reader: &mut crate::SpriteFileReader, bytes: &[u8], wanted: SpriteId) -> (crate::Sprite, usize) {
        reader.want(wanted);
        let mut asked = 0;
        loop {
            let range = match reader.next_step() {
                crate::ReadStep::Idle => break,
                crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) => range,
            };
            asked += range.length as usize;
            if range.start > bytes.len() as u64 {
                reader.reached_end();
            } else {
                let end = range.end().min(bytes.len() as u64) as usize;
                reader.supply(&bytes[range.start as usize..end]);
            }
        }
        let finished = reader.take_finished().expect("the sprite was wanted");
        assert_eq!(finished.id, wanted);
        (finished.result.expect("the sprite is in the file"), asked)
    }

    #[test]
    fn a_reader_reads_the_same_sprites_as_the_whole_file() {
        let first = TestSprite::new(9000, 0, pcx_bytes(2, 2, &[1, 2, 3, 4]));
        let same = TestSprite::new(1, 0, pcx_bytes_without_palette(2, 1, &[5, 6])).sharing_palette();
        let linked = TestSprite::linked(9000, 1, 0);
        let bytes = sprite_file_bytes(&[first, same, linked]);
        let whole = SpriteFile::parse(bytes.as_slice().into()).unwrap();
        let mut reader =
            crate::SpriteFileReader::new(&[SpriteId::new(9000, 0), SpriteId::new(9000, 1), SpriteId::new(1, 0)]);
        for id in [SpriteId::new(9000, 0), SpriteId::new(9000, 1), SpriteId::new(1, 0)] {
            let (sprite, _) = read_in_parts(&mut reader, &bytes, id);
            assert_eq!(sprite, whole.decode(id).unwrap(), "{id:?}");
        }
    }

    #[test]
    fn wanting_a_sprite_passed_already_needs_no_second_walk() {
        let bytes = sprite_file_bytes(&[
            TestSprite::new(1, 0, pcx_bytes(2, 2, &[1, 2, 3, 4])),
            TestSprite::new(9000, 0, pcx_bytes(2, 2, &[4, 3, 2, 1])),
        ]);
        let small = SpriteId::new(1, 0);
        let large = SpriteId::new(9000, 0);
        let mut reader = crate::SpriteFileReader::new(&[small, large]);
        let (_, first) = read_in_parts(&mut reader, &bytes, large);
        let (_, passed) = read_in_parts(&mut reader, &bytes, small);
        assert!(passed < first, "only its image is read: {passed} and {first}");
    }

    #[test]
    fn a_sprite_no_longer_wanted_keeps_nothing_and_reads_the_same_when_wanted_again() {
        let bytes = sprite_file_bytes(&[
            TestSprite::new(9000, 0, pcx_bytes(2, 2, &[1, 2, 3, 4])),
            TestSprite::new(1, 0, pcx_bytes_without_palette(2, 1, &[5, 6])).sharing_palette(),
        ]);
        let id = SpriteId::new(1, 0);
        let whole = SpriteFile::parse(bytes.as_slice().into()).unwrap().decode(id).unwrap();
        // Left at each step of the read, one of them with its pixels waiting for their palette.
        for steps in 0.. {
            let mut reader = crate::SpriteFileReader::new(&[id]);
            reader.want(id);
            for _ in 0..steps {
                if let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
                    let end = range.end().min(bytes.len() as u64) as usize;
                    reader.supply(&bytes[range.start as usize..end]);
                }
            }
            if !reader.is_busy() {
                assert!(steps > 3, "it takes the walk, the pixels and the palette");
                break;
            }
            reader.want_no_sprite_but(None);
            assert!(!reader.is_busy(), "{steps} steps in");
            assert_eq!(read_in_parts(&mut reader, &bytes, id).0, whole, "{steps} steps in");
        }
    }

    #[test]
    fn a_sprite_the_file_lacks_is_reported_once_the_walk_ends() {
        let bytes = sprite_file_bytes(&[TestSprite::new(1, 0, pcx_bytes(1, 1, &[1]))]);
        let missing = SpriteId::new(9000, 1);
        let mut reader = crate::SpriteFileReader::new(&[missing]);
        reader.want(missing);
        while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
            let end = range.end().min(bytes.len() as u64) as usize;
            reader.supply(&bytes[(range.start as usize).min(end)..end]);
        }
        let finished = reader.take_finished().unwrap();
        assert_eq!(finished.result, Err(SpriteError::MissingSprite(missing)));
    }

    #[test]
    fn a_reader_says_whether_the_file_holds_a_sprite_without_reading_it() {
        let bytes = sprite_file_bytes(&[
            TestSprite::new(9000, 0, pcx_bytes(2, 2, &[1, 2, 3, 4])),
            TestSprite::new(9000, 1, pcx_bytes(1, 1, &[1])),
        ]);
        let (small, large, third) = (SpriteId::new(9000, 0), SpriteId::new(9000, 1), SpriteId::new(9000, 2));
        let mut reader = crate::SpriteFileReader::new(&[small, large, third]);
        assert_eq!(
            reader.lookup(large),
            crate::SpriteLookup::NotKnownYet,
            "nothing is read yet"
        );
        reader.find(large);
        reader.find(third);
        while let crate::ReadStep::Walk(range) | crate::ReadStep::Read(range) = reader.next_step() {
            let end = range.end().min(bytes.len() as u64) as usize;
            reader.supply(&bytes[(range.start as usize).min(end)..end]);
        }
        use crate::SpriteLookup::{Absent, Held};
        assert_eq!(
            (reader.lookup(small), reader.lookup(large), reader.lookup(third)),
            (Held, Held, Absent)
        );
        assert!(reader.take_finished().is_none(), "nothing was read");
    }
}
