//! The two sprite file layouts. Each is a strategy, a [`SpriteFileFormat`]
//! reader, that turns a file into one [`SpriteIndex`]: where each sprite's
//! data is, how it is encoded and which palette it uses.

use std::ops::Range;

use mugen_geometry::{IVec2, Size};

use crate::bytes::read_u8;
use crate::encoding::SpriteEncoding;
use crate::palette_table::PaletteTable;
use crate::sprite::NO_COLOR_DEPTH;
use crate::{SpriteError, SpriteId, SpriteInfo};

mod version1;
mod version2;
mod version2_writer;

pub(crate) use version1::{
    pixels_data, OwnPalette, PcxPalette, SffVersion1Reader, SubHeaderContent, SubHeaderWalk, SUBHEADER_LENGTH,
    VERSION1_HEADER_LENGTH,
};
pub(crate) use version2::{
    ListedPaletteHeaders, PaletteHeader, SffVersion2Reader, SpriteFileHeader, SpriteHeader, PALETTE_HEADER_LENGTH,
    SPRITE_HEADER_LENGTH, VERSION2_HEADER_LENGTH,
};
pub use version2_writer::{SpriteFileWriter, WriterCheckpoint};

/// Every sprite file starts with this.
pub(crate) const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
/// The version follows the signature as four bytes, lowest part first, so
/// the major version is the last of them.
pub(crate) const MAJOR_VERSION_OFFSET: usize = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpriteFileVersion {
    Version1,
    Version2,
}

impl SpriteFileVersion {
    /// Checks the signature and reads the major version.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, SpriteError> {
        if !bytes.starts_with(SIGNATURE) {
            return Err(SpriteError::NotASpriteFile);
        }
        Self::from_major(read_u8(bytes, MAJOR_VERSION_OFFSET)?)
    }

    fn from_major(major: u8) -> Result<Self, SpriteError> {
        match major {
            1 => Ok(Self::Version1),
            2 => Ok(Self::Version2),
            other => Err(SpriteError::UnsupportedVersion(other)),
        }
    }

    /// Reads the index with this version's reader.
    pub(crate) fn read_index(self, bytes: &[u8]) -> Result<SpriteIndex, SpriteError> {
        match self {
            Self::Version1 => SffVersion1Reader::read_index(bytes),
            Self::Version2 => SffVersion2Reader::read_index(bytes),
        }
    }
}

/// Reads the index of one sprite file layout.
pub(crate) trait SpriteFileFormat {
    /// Reads where every sprite and palette is, without decoding pixels.
    fn read_index(bytes: &[u8]) -> Result<SpriteIndex, SpriteError>;
}

/// The sprites and palettes of a sprite file, in file order.
pub(crate) struct SpriteIndex {
    pub entries: Vec<SpriteEntry>,
    pub palettes: PaletteTable,
}

/// One sprite of the index.
#[derive(Clone, Debug)]
pub(crate) struct SpriteEntry {
    pub id: SpriteId,
    pub info: SpriteInfo,
    /// The encoded pixels in the file's bytes, without container headers.
    pub data: Range<usize>,
    pub encoding: SpriteEncoding,
    /// The slot of the sprite's palette in the [`PaletteTable`]. Without
    /// one, the sprite uses the headers's fallback.
    pub palette: Option<usize>,
}

impl SpriteEntry {
    /// A sprite with no pixels.
    pub(crate) fn empty(id: SpriteId, axis: IVec2) -> Self {
        Self {
            id,
            info: SpriteInfo {
                size: Size::new(0, 0),
                axis,
                color_depth: NO_COLOR_DEPTH,
            },
            data: 0..0,
            encoding: SpriteEncoding::Raw,
            palette: None,
        }
    }

    /// A sprite that shows the image of the sprite at `linked_index`, with
    /// its own id and axis. Links point back to an earlier sprite; a link
    /// to the sprite itself or a later one gives an empty sprite rather
    /// than failing the file (Ikemen-GO behaviour).
    pub(crate) fn linked(entries: &[SpriteEntry], linked_index: usize, id: SpriteId, axis: IVec2) -> Self {
        match entries.get(linked_index) {
            Some(linked) => Self {
                id,
                info: SpriteInfo { axis, ..linked.info },
                ..linked.clone()
            },
            None => Self::empty(id, axis),
        }
    }
}
