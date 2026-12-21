//! [`PaletteListing`]: which palettes a sprite file lists, read from its first bytes and its
//! palette headers alone, without a sprite or a colour: what a select screen needs to know which
//! palettes a character can be picked in.

use mugen_file_system::ByteRange;

use crate::format::{
    PaletteHeader, SpriteFileHeader, SpriteFileVersion, PALETTE_HEADER_LENGTH, VERSION2_HEADER_LENGTH,
};
use crate::{PaletteId, SpriteError};

/// How many of a file's first bytes [`PaletteListing::read`] reads.
pub const PALETTE_LISTING_START_LENGTH: usize = VERSION2_HEADER_LENGTH;

/// Where a sprite file lists its palettes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteListing {
    /// An SFF v1 file lists none: its palettes go with its sprites.
    Unlisted,
    /// An SFF v2 file's palette headers, one after another.
    Headers(ByteRange),
}

impl PaletteListing {
    /// Reads where the palettes are listed from `file_start`, the file's first
    /// [`PALETTE_LISTING_START_LENGTH`] bytes, or fewer for an SFF v1 file.
    pub fn read(file_start: &[u8]) -> Result<Self, SpriteError> {
        match SpriteFileVersion::read(file_start)? {
            SpriteFileVersion::Version1 => Ok(Self::Unlisted),
            SpriteFileVersion::Version2 => {
                let header = SpriteFileHeader::read(file_start)?;
                let length = header.number_of_palettes.saturating_mul(PALETTE_HEADER_LENGTH);
                Ok(Self::Headers(ByteRange::new(
                    header.first_palette_header_offset as u64,
                    length as u64,
                )))
            }
        }
    }
}

/// The palettes `headers`, the bytes of a [`PaletteListing::Headers`] range, list, in file order.
/// A file cut short lists those whose headers are whole.
pub fn listed_palette_ids(headers: &[u8]) -> impl Iterator<Item = PaletteId> + '_ {
    headers
        .chunks_exact(PALETTE_HEADER_LENGTH)
        .filter_map(|header| PaletteHeader::read(header).ok())
        .map(|header| header.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{MAJOR_VERSION_OFFSET, SIGNATURE};

    /// Where an SFF v2 header says where its palette headers start and how many there are.
    const PALETTE_TABLE_AT: usize = 44;
    const PALETTE_COUNT_AT: usize = 48;
    /// Where a palette header holds its group and item.
    const GROUP_AT: usize = 0;
    const ITEM_AT: usize = 2;

    /// An SFF v2 file's first bytes, then palette headers listing `ids`: nothing else.
    fn file_listing(ids: &[PaletteId]) -> Vec<u8> {
        let mut bytes = vec![0u8; PALETTE_LISTING_START_LENGTH];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[MAJOR_VERSION_OFFSET] = 2;
        let table = PALETTE_LISTING_START_LENGTH as u32;
        bytes[PALETTE_TABLE_AT..PALETTE_TABLE_AT + 4].copy_from_slice(&table.to_le_bytes());
        bytes[PALETTE_COUNT_AT..PALETTE_COUNT_AT + 4].copy_from_slice(&(ids.len() as u32).to_le_bytes());
        for id in ids {
            let mut header = [0u8; PALETTE_HEADER_LENGTH];
            header[GROUP_AT..GROUP_AT + 2].copy_from_slice(&(id.group as u16).to_le_bytes());
            header[ITEM_AT..ITEM_AT + 2].copy_from_slice(&(id.item as u16).to_le_bytes());
            bytes.extend_from_slice(&header);
        }
        bytes
    }

    #[test]
    fn an_sff_v2_file_lists_its_palettes_by_their_ids() {
        let ids = [PaletteId::new(1, 1), PaletteId::new(1, 3), PaletteId::new(9000, 1)];
        let file = file_listing(&ids);
        let listing = PaletteListing::read(&file[..PALETTE_LISTING_START_LENGTH]).unwrap();
        let PaletteListing::Headers(range) = listing else {
            panic!("an SFF v2 file lists its palettes");
        };
        let table_start = PALETTE_LISTING_START_LENGTH as u64;
        assert_eq!(
            range,
            ByteRange::new(table_start, (ids.len() * PALETTE_HEADER_LENGTH) as u64)
        );
        let headers = &file[range.start as usize..range.end() as usize];
        assert_eq!(listed_palette_ids(headers).collect::<Vec<_>>(), ids);
        assert_eq!(
            listed_palette_ids(&headers[..headers.len() - 1]).count(),
            ids.len() - 1,
            "a header cut short isn't listed"
        );
    }

    #[test]
    fn an_sff_v1_file_lists_none_and_other_bytes_are_no_sprite_file() {
        let mut version1 = SIGNATURE.to_vec();
        version1.extend_from_slice(&[0, 1, 0, 1]);
        assert_eq!(PaletteListing::read(&version1), Ok(PaletteListing::Unlisted));
        assert_eq!(
            PaletteListing::read(b"not a sprite file"),
            Err(SpriteError::NotASpriteFile)
        );
    }
}
