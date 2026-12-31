//! [`GlyphPart`]: the part of a glyph whose pixels a font keeps, and [`trimmed`], which finds it.
//!
//! A game can write its menus with a font whose glyphs are pictures as large as the screen, each a
//! few words on nothing: one community motif's took over 200 MiB whole.

use mugen_geometry::{IVec2, Size};

use crate::GlyphPixels;

/// A palette index.
const INDEXED_BYTES: usize = 1;
/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;
/// Where a true-colour pixel's alpha is among its bytes.
const ALPHA_BYTE: usize = 3;
/// The palette index, and the alpha, that draw nothing.
const TRANSPARENT: u8 = 0;
/// How many pixels are kept around those that draw, where the glyph has them: a glyph sampled
/// linearly blends its edge with the pixel beside it.
const KEPT_AROUND: usize = 1;

/// A rectangle of a glyph.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GlyphPart {
    /// Its top-left corner, from the glyph's.
    pub corner: IVec2,
    /// Zero for a glyph that draws nothing.
    pub size: Size,
}

impl GlyphPart {
    /// All of a glyph of `size`.
    pub(crate) fn whole(size: Size) -> Self {
        Self {
            corner: IVec2::ZERO,
            size,
        }
    }
}

/// The part of a glyph's pixels a font keeps.
pub(crate) struct TrimmedGlyph {
    pub(crate) part: GlyphPart,
    pub(crate) pixels: GlyphPixels,
}

/// The palette indices of a glyph of `size`, without the rows and columns around it that draw
/// nothing.
pub(crate) fn trimmed_indices(size: Size, indices: Vec<u8>) -> TrimmedGlyph {
    let trimmed = trimmed(size, indices, INDEXED_BYTES, |pixel| pixel[0] != TRANSPARENT);
    TrimmedGlyph {
        part: trimmed.part,
        pixels: GlyphPixels::Indexed {
            indices: trimmed.bytes.into(),
        },
    }
}

/// As [`trimmed_indices`], for true-colour pixels.
pub(crate) fn trimmed_true_color(size: Size, rgba: Vec<u8>) -> TrimmedGlyph {
    let trimmed = trimmed(size, rgba, TRUE_COLOR_BYTES, |pixel| pixel[ALPHA_BYTE] != TRANSPARENT);
    TrimmedGlyph {
        part: trimmed.part,
        pixels: GlyphPixels::TrueColor {
            rgba: trimmed.bytes.into(),
        },
    }
}

struct TrimmedBytes {
    part: GlyphPart,
    bytes: Vec<u8>,
}

/// The rectangle of `bytes`, `pixel_bytes` a pixel, that holds every pixel that `draws`, and
/// [`KEPT_AROUND`] it.
fn trimmed(size: Size, bytes: Vec<u8>, pixel_bytes: usize, draws: impl Fn(&[u8]) -> bool) -> TrimmedBytes {
    let nothing = TrimmedBytes {
        part: GlyphPart::whole(Size::new(0, 0)),
        bytes: Vec::new(),
    };
    let (width, height) = (size.width as usize, size.height as usize);
    if width == 0 || height == 0 {
        return nothing;
    }
    let row_bytes = width * pixel_bytes;
    let (mut left, mut right) = (width, 0);
    let (mut top, mut bottom) = (height, 0);
    for (y, row) in bytes.chunks_exact(row_bytes).enumerate() {
        let mut pixels = row.chunks_exact(pixel_bytes);
        let Some(first) = pixels.position(&draws) else {
            continue;
        };
        let last = pixels.rposition(&draws).map_or(first, |after| first + 1 + after);
        left = left.min(first);
        right = right.max(last + 1);
        top = top.min(y);
        bottom = y + 1;
    }
    if left >= right {
        return nothing;
    }
    let columns = left.saturating_sub(KEPT_AROUND)..(right + KEPT_AROUND).min(width);
    let rows = top.saturating_sub(KEPT_AROUND)..(bottom + KEPT_AROUND).min(height);
    if columns.len() == width && rows.len() == height {
        return TrimmedBytes {
            part: GlyphPart::whole(size),
            bytes,
        };
    }
    let mut kept = Vec::with_capacity(columns.len() * rows.len() * pixel_bytes);
    for row in bytes.chunks_exact(row_bytes).take(rows.end).skip(rows.start) {
        kept.extend_from_slice(&row[columns.start * pixel_bytes..columns.end * pixel_bytes]);
    }
    TrimmedBytes {
        part: GlyphPart {
            corner: IVec2::new(columns.start as i32, rows.start as i32),
            size: Size::new(columns.len() as u32, rows.len() as u32),
        },
        bytes: kept,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { width: 6, height: 5 };

    /// The indices of a glyph of [`SIZE`] that draws at `drawn`, each its place counted by rows.
    fn glyph(drawn: &[usize]) -> Vec<u8> {
        let mut indices = vec![TRANSPARENT; (SIZE.width * SIZE.height) as usize];
        for &at in drawn {
            indices[at] = at as u8;
        }
        indices
    }

    fn indices(pixels: &GlyphPixels) -> &[u8] {
        match pixels {
            GlyphPixels::Indexed { indices } => indices,
            GlyphPixels::TrueColor { .. } => panic!("indices"),
        }
    }

    #[test]
    fn a_glyph_keeps_what_it_draws_and_a_pixel_around_it() {
        // Two pixels side by side, 2 and 3 across and 2 down.
        let trimmed = trimmed_indices(SIZE, glyph(&[14, 15]));
        assert_eq!(trimmed.part.corner, IVec2::new(1, 1));
        assert_eq!(trimmed.part.size, Size::new(4, 3));
        assert_eq!(indices(&trimmed.pixels), [0, 0, 0, 0, 0, 14, 15, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn nothing_is_kept_past_the_glyphs_edge() {
        // Its last pixel, in its bottom right corner.
        let trimmed = trimmed_indices(SIZE, glyph(&[29]));
        assert_eq!(trimmed.part.corner, IVec2::new(4, 3));
        assert_eq!(indices(&trimmed.pixels), [0, 0, 0, 29]);
    }

    #[test]
    fn a_glyph_that_draws_to_its_edges_is_kept_whole_and_one_that_draws_nothing_isnt_kept() {
        let whole = trimmed_indices(SIZE, glyph(&[1, 6, 11, 28]));
        assert_eq!(whole.part, GlyphPart::whole(SIZE));
        let nothing = trimmed_indices(SIZE, glyph(&[]));
        assert_eq!(nothing.part.size, Size::new(0, 0));
        assert!(indices(&nothing.pixels).is_empty());
        assert_eq!(trimmed_indices(Size::new(0, 4), Vec::new()).part.size, Size::new(0, 0));
    }

    #[test]
    fn a_true_colour_pixel_of_alpha_0_draws_nothing_whatever_its_colour() {
        let mut rgba = [9, 9, 9, TRANSPARENT].repeat((SIZE.width * SIZE.height) as usize);
        rgba[ALPHA_BYTE] = u8::MAX;
        let trimmed = trimmed_true_color(SIZE, rgba);
        assert_eq!(
            trimmed.part.size,
            Size::new(2, 2),
            "its first pixel, and those beside it"
        );
        let GlyphPixels::TrueColor { rgba } = &trimmed.pixels else {
            panic!("true colour");
        };
        assert_eq!(rgba[..8], [9, 9, 9, u8::MAX, 9, 9, 9, TRANSPARENT]);
    }
}
