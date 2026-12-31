//! [`SpritePart`]: the part of a picture whose pixels are kept, and [`trim_indices`] and
//! [`trim_true_color`], which find it.
//!
//! A game can draw its screens with pictures as large as the screen, each a few words or a small
//! figure on nothing: one community motif's took over 200 MiB whole.

use mugen_geometry::{IVec2, Size};

/// A palette index.
const INDEXED_BYTES: usize = 1;
/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;
/// Where a true-colour pixel's alpha is among its bytes.
const ALPHA_BYTE: usize = 3;
/// The palette index, and the alpha, that draw nothing.
const TRANSPARENT: u8 = 0;
/// How many pixels are kept around those that draw, where the picture has them: one sampled
/// linearly blends its edge with the pixel beside it.
const KEPT_AROUND: usize = 1;

/// A rectangle of a picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpritePart {
    /// Its top-left corner, from the picture's.
    pub corner: IVec2,
    /// Zero for a picture that draws nothing.
    pub size: Size,
}

impl SpritePart {
    /// All of a picture of `size`.
    pub fn whole(size: Size) -> Self {
        Self {
            corner: IVec2::ZERO,
            size,
        }
    }
}

/// The palette indices of a picture of `size`, without the rows and columns around it that draw
/// nothing, and the part of it they are.
pub fn trim_indices(size: Size, indices: Vec<u8>) -> (SpritePart, Vec<u8>) {
    trimmed(size, indices, INDEXED_BYTES, |pixel| pixel[0] != TRANSPARENT)
}

/// As [`trim_indices`], for true-colour pixels, which are all kept when they are known to be
/// `opaque`.
pub fn trim_true_color(size: Size, rgba: Vec<u8>, opaque: bool) -> (SpritePart, Vec<u8>) {
    if opaque {
        return (SpritePart::whole(size), rgba);
    }
    trimmed(size, rgba, TRUE_COLOR_BYTES, |pixel| pixel[ALPHA_BYTE] != TRANSPARENT)
}

/// The rectangle of `bytes`, `pixel_bytes` a pixel, that holds every pixel that `draws`, and
/// [`KEPT_AROUND`] it.
fn trimmed(size: Size, mut bytes: Vec<u8>, pixel_bytes: usize, draws: impl Fn(&[u8]) -> bool) -> (SpritePart, Vec<u8>) {
    let nothing = (SpritePart::whole(Size::new(0, 0)), Vec::new());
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
        return (SpritePart::whole(size), bytes);
    }
    // Moved to the front of the memory they are in, which then keeps no more than them.
    let kept_row = columns.len() * pixel_bytes;
    for (to, from) in rows.clone().enumerate() {
        let first = from * row_bytes + columns.start * pixel_bytes;
        bytes.copy_within(first..first + kept_row, to * kept_row);
    }
    bytes.truncate(rows.len() * kept_row);
    bytes.shrink_to_fit();
    let part = SpritePart {
        corner: IVec2::new(columns.start as i32, rows.start as i32),
        size: Size::new(columns.len() as u32, rows.len() as u32),
    };
    (part, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { width: 6, height: 5 };

    /// The indices of a picture of [`SIZE`] that draws at `drawn`, each its place counted by rows.
    fn picture(drawn: &[usize]) -> Vec<u8> {
        let mut indices = vec![TRANSPARENT; (SIZE.width * SIZE.height) as usize];
        for &at in drawn {
            indices[at] = at as u8;
        }
        indices
    }

    #[test]
    fn a_picture_keeps_what_it_draws_and_a_pixel_around_it() {
        // Two pixels side by side, 2 and 3 across and 2 down.
        let (part, kept) = trim_indices(SIZE, picture(&[14, 15]));
        assert_eq!(part.corner, IVec2::new(1, 1));
        assert_eq!(part.size, Size::new(4, 3));
        assert_eq!(kept, [0, 0, 0, 0, 0, 14, 15, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn nothing_is_kept_past_the_pictures_edge() {
        // Its last pixel, in its bottom right corner.
        let (part, kept) = trim_indices(SIZE, picture(&[29]));
        assert_eq!(part.corner, IVec2::new(4, 3));
        assert_eq!(kept, [0, 0, 0, 29]);
    }

    #[test]
    fn a_picture_that_draws_to_its_edges_is_kept_whole_and_one_that_draws_nothing_isnt_kept() {
        let (whole, _) = trim_indices(SIZE, picture(&[1, 6, 11, 28]));
        assert_eq!(whole, SpritePart::whole(SIZE));
        let (nothing, kept) = trim_indices(SIZE, picture(&[]));
        assert_eq!(nothing.size, Size::new(0, 0));
        assert!(kept.is_empty());
        assert_eq!(trim_indices(Size::new(0, 4), Vec::new()).0.size, Size::new(0, 0));
    }

    #[test]
    fn a_true_colour_pixel_of_alpha_0_draws_nothing_whatever_its_colour() {
        let mut rgba = [9, 9, 9, TRANSPARENT].repeat((SIZE.width * SIZE.height) as usize);
        rgba[ALPHA_BYTE] = u8::MAX;
        let (part, kept) = trim_true_color(SIZE, rgba, false);
        assert_eq!(part.size, Size::new(2, 2), "its first pixel, and those beside it");
        assert_eq!(kept[..8], [9, 9, 9, u8::MAX, 9, 9, 9, TRANSPARENT]);
    }
}
