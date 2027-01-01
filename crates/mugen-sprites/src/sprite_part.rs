//! [`SpritePart`]: the part of a picture whose pixels are kept, and [`trim_indices`] and
//! [`trim_true_color`], which find it. [`drawn_part`] finds it within a part of the picture, whose
//! pixels [`copy_true_color_part`] and [`keep_true_color_part`] give.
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
    trimmed(size, rgba, TRUE_COLOR_BYTES, draws_true_color)
}

/// What the part `within` of a true-colour picture of `size` draws, and one pixel around it where
/// `within` has that: all of `within` when the picture is known to be `opaque`. `None` when it
/// draws nothing.
pub fn drawn_part(size: Size, rgba: &[u8], opaque: bool, within: SpritePart) -> Option<SpritePart> {
    if within.size.width == 0 || within.size.height == 0 {
        return None;
    }
    if opaque {
        return Some(within);
    }
    drawn_bounds(size, rgba, TRUE_COLOR_BYTES, within, KEPT_AROUND, draws_true_color)
}

/// A copy of the pixels of `part` of a true-colour picture of `size`.
pub fn copy_true_color_part(size: Size, rgba: &[u8], part: SpritePart) -> Vec<u8> {
    let row = part.size.width as usize * TRUE_COLOR_BYTES;
    let mut copied = Vec::with_capacity(row * part.size.height as usize);
    for y in 0..part.size.height {
        let first = first_byte(size, TRUE_COLOR_BYTES, part, y);
        copied.extend_from_slice(&rgba[first..first + row]);
    }
    copied
}

/// The pixels of `part` of a true-colour picture of `size`, in the memory the picture was in.
pub fn keep_true_color_part(size: Size, rgba: Vec<u8>, part: SpritePart) -> Vec<u8> {
    kept_in_place(size, rgba, TRUE_COLOR_BYTES, part)
}

fn draws_true_color(pixel: &[u8]) -> bool {
    pixel[ALPHA_BYTE] != TRANSPARENT
}

/// The smallest rectangle of a picture of palette indices that holds every pixel that draws, which
/// those but index 0 do: of no size when none does.
pub fn drawn_indices_part(size: Size, indices: &[u8]) -> SpritePart {
    let whole = SpritePart::whole(size);
    drawn_bounds(size, indices, INDEXED_BYTES, whole, 0, |pixel| pixel[0] != TRANSPARENT)
        .unwrap_or(SpritePart::whole(Size::new(0, 0)))
}

/// The rectangle of `bytes`, `pixel_bytes` a pixel, that holds every pixel that `draws`, and
/// [`KEPT_AROUND`] it.
fn trimmed(size: Size, bytes: Vec<u8>, pixel_bytes: usize, draws: impl Fn(&[u8]) -> bool) -> (SpritePart, Vec<u8>) {
    match drawn_bounds(size, &bytes, pixel_bytes, SpritePart::whole(size), KEPT_AROUND, draws) {
        Some(part) => (part, kept_in_place(size, bytes, pixel_bytes, part)),
        None => (SpritePart::whole(Size::new(0, 0)), Vec::new()),
    }
}

/// The rectangle that holds every pixel of `within` that `draws`, and `around` more each way where
/// `within` has them. `None` when none does. `within` is a part of the picture of `size` in
/// `bytes`, `pixel_bytes` a pixel.
fn drawn_bounds(
    size: Size,
    bytes: &[u8],
    pixel_bytes: usize,
    within: SpritePart,
    around: usize,
    draws: impl Fn(&[u8]) -> bool,
) -> Option<SpritePart> {
    let (width, height) = (within.size.width as usize, within.size.height as usize);
    let (mut left, mut right) = (width, 0);
    let (mut top, mut bottom) = (height, 0);
    for y in 0..height {
        let first_byte = first_byte(size, pixel_bytes, within, y as u32);
        let mut pixels = bytes[first_byte..first_byte + width * pixel_bytes].chunks_exact(pixel_bytes);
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
        return None;
    }
    let columns = left.saturating_sub(around)..(right + around).min(width);
    let rows = top.saturating_sub(around)..(bottom + around).min(height);
    Some(SpritePart {
        corner: within.corner + IVec2::new(columns.start as i32, rows.start as i32),
        size: Size::new(columns.len() as u32, rows.len() as u32),
    })
}

/// Where row `y` of `part` starts among the bytes of the picture of `size` it is a part of.
fn first_byte(size: Size, pixel_bytes: usize, part: SpritePart, y: u32) -> usize {
    let row = part.corner.y as usize + y as usize;
    (row * size.width as usize + part.corner.x as usize) * pixel_bytes
}

/// The pixels of `part`, moved to the front of the memory the picture of `size` was in, which then
/// keeps no more than them.
fn kept_in_place(size: Size, mut bytes: Vec<u8>, pixel_bytes: usize, part: SpritePart) -> Vec<u8> {
    if part == SpritePart::whole(size) {
        return bytes;
    }
    let row = part.size.width as usize * pixel_bytes;
    for y in 0..part.size.height {
        let first = first_byte(size, pixel_bytes, part, y);
        bytes.copy_within(first..first + row, y as usize * row);
    }
    bytes.truncate(part.size.height as usize * row);
    bytes.shrink_to_fit();
    bytes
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
        // What draws alone is those two.
        let drawn = drawn_indices_part(SIZE, &picture(&[14, 15]));
        assert_eq!((drawn.corner, drawn.size), (IVec2::new(2, 2), Size::new(2, 1)));
        assert_eq!(drawn_indices_part(SIZE, &picture(&[])).size, Size::new(0, 0));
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
    /// The pixels of a true-colour picture of [`SIZE`] that draws at `drawn`, each its place
    /// counted by rows.
    fn true_colour_picture(drawn: &[usize]) -> Vec<u8> {
        let mut rgba = vec![TRANSPARENT; (SIZE.width * SIZE.height) as usize * TRUE_COLOR_BYTES];
        for &at in drawn {
            rgba[at * TRUE_COLOR_BYTES..][..TRUE_COLOR_BYTES].copy_from_slice(&[at as u8, 0, 0, u8::MAX]);
        }
        rgba
    }

    #[test]
    fn a_part_keeps_what_it_draws_and_nothing_past_itself() {
        // Drawn in the top left corner, and at 3 across and 2 down.
        let rgba = true_colour_picture(&[0, 15]);
        let right = SpritePart {
            corner: IVec2::new(3, 0),
            size: Size::new(3, 5),
        };
        let part = drawn_part(SIZE, &rgba, false, right).unwrap();
        assert_eq!(part.corner, IVec2::new(3, 1), "not the column left of the part");
        assert_eq!(part.size, Size::new(2, 3));
        let copied = copy_true_color_part(SIZE, &rgba, part);
        assert_eq!(copied.len(), 2 * 3 * TRUE_COLOR_BYTES);
        assert_eq!(copied[2 * TRUE_COLOR_BYTES], 15, "its second row's first pixel");
        assert_eq!(keep_true_color_part(SIZE, rgba.clone(), part), copied);
        assert_eq!(drawn_part(SIZE, &rgba, true, right), Some(right), "opaque");
    }

    #[test]
    fn a_part_that_draws_nothing_is_none() {
        let rgba = true_colour_picture(&[0]);
        let bottom = SpritePart {
            corner: IVec2::new(0, 3),
            size: Size::new(6, 2),
        };
        assert_eq!(drawn_part(SIZE, &rgba, false, bottom), None);
        let empty = SpritePart {
            size: Size::new(0, 2),
            ..bottom
        };
        assert_eq!(drawn_part(SIZE, &rgba, true, empty), None);
    }
}
