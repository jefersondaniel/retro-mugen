//! [`SpriteRows`]: a true-colour sprite decoded a row at a time, for a picture so large that decoding
//! it whole takes too long at once.

use std::ops::Range;

use mugen_file_system::FileBytes;

use crate::encoding::PngRows;

/// The rows of a true-colour sprite, from the top down ([`SpriteFile::rows`](crate::SpriteFile::rows)).
/// It shares the file's bytes and holds one row's pixels.
pub struct SpriteRows {
    rows: PngRows<SpriteData>,
}

impl SpriteRows {
    /// The rows of the PNG at `data` in `file`, `width` pixels wide. `None` when they can only be
    /// decoded together.
    pub(crate) fn of_png(file: &FileBytes, data: Range<usize>, width: u32) -> Option<Self> {
        file.get(data.clone())?;
        let data = SpriteData {
            file: file.clone(),
            data,
        };
        Some(Self {
            rows: PngRows::new(data, width)?,
        })
    }

    /// The next row's red, green, blue and alpha bytes, as [`SpriteFile::decode`](crate::SpriteFile::decode)
    /// gives them. `None` once the sprite's file has no more: what is left of the sprite is
    /// transparent.
    pub fn next_row(&mut self) -> Option<&[u8]> {
        self.rows.next_row()
    }
}

/// A sprite's bytes in its file.
struct SpriteData {
    file: FileBytes,
    /// Inside the file.
    data: Range<usize>,
}

impl AsRef<[u8]> for SpriteData {
    fn as_ref(&self) -> &[u8] {
        &self.file[self.data.clone()]
    }
}
