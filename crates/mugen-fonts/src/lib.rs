//! M.U.G.E.N fonts.
//!
//! - FNT v1: one `.fnt` file holding a PCX image with every glyph side by
//!   side and a text part that maps characters to columns.
//! - FNT v2: a `.def` text file naming either an SFF file whose sprite
//!   `0, code` is the glyph of that character code, or a TrueType file. An
//!   SFF font's colour banks are its palettes `0, bank`, or, with
//!   `banktype = sprite`, its sprite groups: bank `n` draws sprites `n, code`.
//!
//! Bitmap fonts become a [`FontFile`]: glyph images of palette indices, and
//! colour banks (palettes) to draw them with. TrueType fonts become a
//! [`TrueTypeFont`]: the file, and what the definition adds around it. Both
//! are a [`Font`]. [`place_bitmap_lines`] and [`place_truetype_line`] place
//! the lines of a text.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod error;
mod font;
mod font_file;
mod glyph_codes;
mod glyph_pixels;
mod glyph_rows;
mod glyph_set;
mod layout;
mod selection;
#[cfg(test)]
mod test_font;
mod truetype;
mod version1;
mod version2;
mod wrap;
#[cfg(test)]
mod written_sprite_file;

/// How many fonts a file can name: `font0` to `font9`.
pub const FONT_COUNT: usize = 10;

pub use error::FontError;
pub use font::{Font, FontReference};
pub use font_file::{FontFile, Glyph, GlyphPicture, SpritePalette};
pub use glyph_codes::GlyphCodes;
pub use glyph_pixels::GlyphPixels;
pub use glyph_rows::{GlyphRow, GlyphRows};
pub use glyph_set::{BankType, GlyphSet};
pub use layout::{
    aligned_start, character_width, drawn_character_width, measure_line, pen_advance, place_bitmap_lines,
    place_truetype_line, write_bitmap_line_text, LinePlacement, RightAlignedShift, TAB_SPACE_COUNT,
};
pub use selection::{FontSelection, TextAlignment, Tint, FULL_INTENSITY};
pub use truetype::{TrueTypeFile, TrueTypeFont};
pub use version2::{FontVersion2Definition, FontVersion2Kind};
pub use wrap::{wrap_text_into, BitmapLineMeasure, LineMeasure, PrefixLineMeasure, TextWrap};
