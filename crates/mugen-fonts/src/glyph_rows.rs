//! [`GlyphRows`]: a glyph's pixels read a row at a time. A glyph can be a picture as large as the
//! screen, which takes too long to read at once while something else must go on.

use mugen_geometry::Size;
use mugen_sprites::{SpritePart, SpriteRows};

use crate::glyph_pixels::GlyphPixels;

/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;

/// A row read by [`GlyphRows::next_row`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlyphRow<'a> {
    /// One above the held part, which has to be read to come to those below it.
    Above,
    /// One of the held part, the first given being its first: its bytes, one a pixel for an indexed
    /// glyph and four for a true-colour one.
    Held(&'a [u8]),
}

/// The rows of a glyph's held part ([`Glyph::held`](crate::Glyph::held)), from the top down, as
/// [`Glyph::pixels`](crate::Glyph::pixels) has them.
pub struct GlyphRows {
    source: RowSource,
    /// The size of the glyph's whole picture.
    picture: Size,
    decoded: u64,
    /// The row read next: of the picture when its rows are decoded one by one, or else of the
    /// held part.
    next: usize,
}

/// Where a glyph's rows come from.
enum RowSource {
    /// Pixels in memory.
    Whole { pixels: GlyphPixels, row_bytes: usize },
    /// The rows of its sprite, decoded one by one.
    Sprite {
        rows: Box<SpriteRows>,
        held: SpritePart,
        /// What is given for a row the sprite's file doesn't have.
        blank: Vec<u8>,
    },
}

impl GlyphRows {
    /// The rows of `pixels`, those of the `held` part of a glyph as large as `picture`.
    pub(crate) fn whole(pixels: GlyphPixels, held: Size, picture: Size) -> Self {
        let pixel_bytes = match &pixels {
            GlyphPixels::Indexed { .. } => 1,
            GlyphPixels::TrueColor { .. } => TRUE_COLOR_BYTES,
        };
        let row_bytes = held.width as usize * pixel_bytes;
        Self {
            source: RowSource::Whole { pixels, row_bytes },
            picture,
            decoded: u64::from(picture.width) * u64::from(picture.height),
            next: 0,
        }
    }

    /// The `held` part of `rows`, those of a sprite as large as `picture`.
    pub(crate) fn of_sprite(rows: SpriteRows, held: SpritePart, picture: Size) -> Self {
        let blank = vec![0; held.size.width as usize * TRUE_COLOR_BYTES];
        Self {
            source: RowSource::Sprite {
                rows: Box::new(rows),
                held,
                blank,
            },
            picture,
            decoded: 0,
            next: 0,
        }
    }

    /// Reads one more row. `None` once the held part's last has been given.
    pub fn next_row(&mut self) -> Option<GlyphRow<'_>> {
        let number = self.next;
        match &mut self.source {
            RowSource::Whole { pixels, row_bytes } => {
                let bytes = match pixels {
                    GlyphPixels::Indexed { indices } => indices,
                    GlyphPixels::TrueColor { rgba } => rgba,
                };
                let row = bytes.chunks_exact((*row_bytes).max(1)).nth(number)?;
                self.next += 1;
                Some(GlyphRow::Held(row))
            }
            RowSource::Sprite { rows, held, blank } => {
                let above = held.corner.y as usize;
                if number >= above + held.size.height as usize {
                    return None;
                }
                self.next += 1;
                self.decoded += u64::from(self.picture.width);
                let row = rows.next_row();
                if number < above {
                    return Some(GlyphRow::Above);
                }
                let first = held.corner.x as usize * TRUE_COLOR_BYTES;
                let held_row = row.and_then(|row| row.get(first..first + blank.len()));
                Some(GlyphRow::Held(held_row.unwrap_or(blank)))
            }
        }
    }

    /// How many pixels of the glyph's picture have been decoded so far: all of them from the start
    /// for a picture that isn't decoded row by row.
    pub fn decoded_pixels(&self) -> u64 {
        self.decoded
    }
}
