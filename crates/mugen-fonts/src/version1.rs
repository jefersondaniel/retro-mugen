//! FNT v1: a 64-byte header, a PCX image with every glyph on one row, and
//! a text part with `[Def]` and `[Map]`.
//!
//! The header holds, in order: the signature (12 bytes), the version (4),
//! the image's offset and length, the text's offset and length (4 bytes
//! each, little-endian) and a comment (32).

use std::sync::Arc;

use mugen_geometry::{IVec2, Size};
use mugen_sprites::{drawn_indices_part, Palette, Sprite, SpritePart, SpritePixels, MAXIMUM_PIXEL_COUNT};
use mugen_text::{value::parse_integer, TextFile, TextSection, ValueSource};

use crate::font_file::HIGHEST_ASCII_CODE;
use crate::glyph_pixels::GlyphSource;
use crate::glyph_set::PaletteBank;
use crate::{BankType, FontError, FontFile, Glyph, GlyphCodes, GlyphPixels, GlyphSet};

const SIGNATURE: &[u8] = b"ElecbyteFnt\0";
/// Where the header gives the PCX image's offset, then its length.
const IMAGE_PART_FIELD: usize = 16;
/// Where the header gives the text part's offset, then its length.
const TEXT_PART_FIELD: usize = 24;
const PALETTE_SIZE: usize = 256;

pub(crate) fn has_signature(bytes: &[u8]) -> bool {
    bytes.starts_with(SIGNATURE)
}

pub(crate) fn read(bytes: &[u8]) -> Result<FontFile, FontError> {
    if !has_signature(bytes) {
        return Err(FontError::NotAFont);
    }
    let image_bytes = file_part(bytes, IMAGE_PART_FIELD)?;
    let text = TextFile::from_bytes(file_part(bytes, TEXT_PART_FIELD)?);
    let definition = Version1Definition::from_section(font_section(&text, "Def"))?;
    let map = font_section(&text, "Map");

    let image = Sprite::from_pcx(image_bytes)?;
    let SpritePixels::Indexed { indices, palette, .. } = image.pixels else {
        return Err(FontError::Unsupported("true-colour FNT v1 image"));
    };
    let ColorBanks { indices, banks } = color_banks(indices, &palette, definition.color_count);
    let mut pixels_left = MOST_GLYPH_PIXELS;
    let glyphs = map_glyphs(map, definition.size)
        .map(|MapGlyph { code, start, width }| Ok((code, crop(&indices, image.size, start, width, &mut pixels_left)?)))
        .collect::<Result<_, FontError>>()?;
    // Banks are numbered from 0; a bank the font lacks uses bank 0.
    let bank_zero = banks[0].clone();
    Ok(FontFile {
        size: definition.size,
        spacing: definition.spacing,
        offset: definition.offset,
        bank_type: BankType::Palette,
        glyphs: GlyphSet::new(glyphs, bank_zero),
        sprite_banks: Vec::new(),
        banks: banks
            .into_iter()
            .enumerate()
            .map(|(number, palette)| PaletteBank {
                number: number as i32,
                palette,
                // Its picture's glyphs have no palette of their own.
                own_palette_glyphs: GlyphCodes::NONE,
            })
            .collect(),
    })
}

/// The section `name` (`Def` or `Map`) of a font's text part: the first one, when it has several.
///
/// Follows Ikemen-GO, which needs neither section: one the text part lacks is read as an empty
/// one, so a font without `[Def]` has every value of it at its default and a font without
/// `[Map]` has no glyphs, every character then taking a space's room.
fn font_section<'a>(text: &'a TextFile, name: &'static str) -> &'a TextSection {
    text.section_or_empty(name)
}

/// The `[Def]` section of an FNT v1 file.
struct Version1Definition {
    size: Size,
    spacing: IVec2,
    /// In [`FontFile`]'s convention.
    offset: IVec2,
    /// `colors`.
    color_count: u32,
}

impl Version1Definition {
    /// Reads `[Def]`. Follows Ikemen-GO: no value in it refuses the font. A missing `size`, or a missing
    /// part of it, is 0, and so is a negative part; `colors` is held between 1 and 255, a
    /// missing one being 1.
    fn from_section(definition: &TextSection) -> Result<Self, FontError> {
        let size: IVec2 = definition.get_or_default("size");
        let color_count = definition
            .integer("colors")
            .unwrap_or(0)
            .clamp(FEWEST_COLORS, LARGEST_BANK as i32);
        Ok(Self {
            size: Size::new(size.x.max(0) as u32, size.y.max(0) as u32),
            spacing: definition.get_or_default("spacing"),
            // Follows Ikemen-GO, which reads it as an FNT v2 one: a `y` above 0 moves down.
            offset: definition.get_or_default("offset"),
            color_count: color_count as u32,
        })
    }
}

/// The fewest colours `colors` gives a font.
const FEWEST_COLORS: i32 = 1;

/// The bytes of the part whose offset and length the header gives at
/// `field`.
fn file_part(bytes: &[u8], field: usize) -> Result<&[u8], FontError> {
    let read = |offset: usize| -> Result<usize, FontError> {
        let slice = bytes.get(offset..offset + 4).ok_or(FontError::Truncated)?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize)
    };
    let start = read(field)?;
    let length = read(field + 4)?;
    bytes.get(start..start + length).ok_or(FontError::Truncated)
}

/// Where one character's glyph is in the image row.
struct MapGlyph {
    code: u8,
    start: i32,
    width: u32,
}

/// The glyphs `[Map]` places. A line is a character (or `0x` and its hex
/// code), then optionally its first column and its width. Without a
/// column the glyph follows the previous one; without a width it is
/// `size.width` wide. A line starting with `[` ends the map, as Ikemen-GO reads it.
///
/// Every line with a code takes its room, but only codes 1 to 127 other than a space get a
/// glyph: the fonts cover 7-bit ASCII, a space is drawn as the font's width of nothing whatever
/// its map says, and code 0 is no character a text can hold. Follows Ikemen-GO, which keeps a
/// glyph for any code but never draws a space's.
///
/// A negative width follows Ikemen-GO too: the glyph is as wide as the width without its sign,
/// taken from its first column, and the glyph after it, when it writes no column, starts twice
/// as far along as this one's first column and its width together.
///
/// A width is held to [`LARGEST_GLYPH_WIDTH`], as Ikemen-GO holds it.
fn map_glyphs(map: &TextSection, size: Size) -> impl Iterator<Item = MapGlyph> + '_ {
    let mut next_column = 0i32;
    map.lines()
        .iter()
        .take_while(|line| !line.text.starts_with(SECTION_START))
        .filter_map(move |line| {
            let MapLine { code, rest } = map_line(&line.text)?;
            let mut numbers = rest.split_whitespace().filter_map(parse_integer);
            let start = numbers.next().unwrap_or(next_column);
            let written_width = numbers.next().unwrap_or(size.width as i32);
            let width = written_width.unsigned_abs().min(LARGEST_GLYPH_WIDTH);
            next_column = if written_width < 0 {
                start
                    .saturating_mul(2)
                    .saturating_add_unsigned(width)
                    .saturating_add_unsigned(width)
            } else {
                start.saturating_add_unsigned(width)
            };
            let code = u8::try_from(code)
                .ok()
                .filter(|&code| code != NO_CHARACTER && code != b' ' && code <= HIGHEST_ASCII_CODE)?;
            Some(MapGlyph { code, start, width })
        })
}

/// The widest a glyph is. Ikemen-GO keeps a glyph's width in 16 bits and holds a wider one to
/// the largest, so a glyph is never much wider than a PCX image can be.
const LARGEST_GLYPH_WIDTH: u32 = u16::MAX as u32;

/// What starts a section's name: a `[Map]` line starting with it ends the map.
const SECTION_START: char = '[';
/// The code no character of a text has: the one that ends a C string.
const NO_CHARACTER: u8 = 0;
/// What starts a character code written in hexadecimal, in either case.
const HEXADECIMAL_PREFIXES: [&str; 2] = ["0x", "0X"];
const HEXADECIMAL_BASE: u32 = 16;
/// How far a hexadecimal code's value moves up for each digit after the first: one digit's bits.
const BITS_PER_HEXADECIMAL_DIGIT: u32 = 4;

/// A `[Map]` line: the character code, and the text after it.
struct MapLine<'a> {
    code: u32,
    rest: &'a str,
}

/// Reads a `[Map]` line, its comment already left out: `None` for a line with nothing on it.
///
/// Follows Ikemen-GO. The line's first word names the character. One starting with `0x` or `0X`
/// is the code its hexadecimal digits give, read up to the first letter that isn't one, so
/// `0x41` and `0x41a!` differ but `0x41!` is `0x41`, and `0x` alone is code 0; the code keeps its
/// lowest 32 bits. Any other word is the code of its first byte, so a letter written in several
/// bytes gives the first of them, outside ASCII.
fn map_line(line: &str) -> Option<MapLine<'_>> {
    let line = line.trim_start();
    let word_end = line.find(char::is_whitespace).unwrap_or(line.len());
    let (word, rest) = line.split_at(word_end);
    let first_byte = *word.as_bytes().first()?;
    let code = match HEXADECIMAL_PREFIXES.iter().find_map(|prefix| word.strip_prefix(prefix)) {
        Some(digits) => digits
            .chars()
            .map_while(|digit| digit.to_digit(HEXADECIMAL_BASE))
            .fold(0u32, |code, digit| (code << BITS_PER_HEXADECIMAL_DIGIT) | digit),
        None => u32::from(first_byte),
    };
    Some(MapLine { code, rest })
}

/// Glyph pixels remapped to bank colours, and the bank palettes.
struct ColorBanks {
    indices: Vec<u8>,
    banks: Vec<Arc<Palette>>,
}

/// Banks are sized in steps of this many colours.
const BANK_SIZE_STEP: u32 = 16;
/// The most colours a bank can have: every entry of the palette but the transparent one.
const LARGEST_BANK: u32 = PALETTE_SIZE as u32 - 1;

/// Splits the palette into colour banks by `colors`. A bank has `colors` rounded up to a multiple
/// of 16 entries, at most 255, and there are as many banks as fit in 255 entries. Every bank keeps
/// the image's palette below its last `size` entries, and takes those from the image's palette
/// counting down from the top: bank 0 the top `size` entries, bank 1 the `size` below them, and
/// so on. Pixels keep their indices, so a bank changes the colours of the glyphs' top entries;
/// index 0 is transparent. Follows Ikemen-GO.
fn color_banks(indices: Vec<u8>, palette: &Palette, color_count: u32) -> ColorBanks {
    // Held to the largest bank before it is rounded up, so a huge count can't overflow; and a
    // bank has an entry at least.
    let rounded = color_count.clamp(1, LARGEST_BANK).div_ceil(BANK_SIZE_STEP) * BANK_SIZE_STEP;
    let size = rounded.min(LARGEST_BANK) as usize;
    let bank_count = LARGEST_BANK as usize / size;
    let source = palette.colors();
    let banks = (0..bank_count)
        .map(|bank| {
            let mut colors = *source;
            let top = PALETTE_SIZE - size * bank;
            colors[PALETTE_SIZE - size..].copy_from_slice(&source[top - size..top]);
            Arc::new(Palette::new(colors))
        })
        .collect();
    ColorBanks { indices, banks }
}

/// The most pixels the glyphs of one FNT v1 font hold together: as many as the largest picture
/// a sprite may decode to. A glyph is as tall as the font's image and as wide as its map says,
/// columns past the image being transparent, so a malformed map could otherwise ask for more
/// memory than a device has, or than a 32-bit target can address. A real font's glyphs share out
/// its image's columns, which the sprite decoder already holds to that many pixels. Our own
/// limit, as the sprite decoder's is.
const MOST_GLYPH_PIXELS: usize = MAXIMUM_PIXEL_COUNT;

/// Copies columns `start..start + width` of the image. Columns outside the
/// image are transparent. The glyph's pixels are taken from `pixels_left`, the font's glyphs'
/// [`MOST_GLYPH_PIXELS`]: a glyph that needs more than are left refuses the font, before any
/// memory is asked for.
fn crop(indices: &[u8], image_size: Size, start: i32, width: u32, pixels_left: &mut usize) -> Result<Glyph, FontError> {
    let height = image_size.height;
    let glyph_width = width as usize;
    let image_width = image_size.width as usize;
    let pixel_count = glyph_width
        .checked_mul(height as usize)
        .filter(|&count| count <= *pixels_left)
        .ok_or(FontError::Unsupported(
            "FNT v1 glyphs larger together than the supported maximum",
        ))?;
    *pixels_left -= pixel_count;
    let mut glyph = vec![Palette::TRANSPARENT_INDEX; pixel_count];
    // The glyph's columns inside the image, from the first at or past its left edge to the first
    // at or past its right one. Worked out in 64 bits: a column and a width together can pass
    // 32 bits.
    let start = i64::from(start);
    let glyph_column = |image_column: i64| (image_column - start).clamp(0, i64::from(width)) as usize;
    let first = glyph_column(0);
    let end = glyph_column(image_width as i64);
    if first < end {
        let image_first = (start + first as i64) as usize;
        let image_columns = image_first..image_first + (end - first);
        for (glyph_row, image_row) in glyph
            .chunks_exact_mut(glyph_width)
            .zip(indices.chunks_exact(image_width))
        {
            glyph_row[first..end].copy_from_slice(&image_row[image_columns.clone()]);
        }
    }
    let size = Size::new(width, height);
    Ok(Glyph {
        size,
        // A column of one picture, drawn from its top-left corner.
        axis: IVec2::ZERO,
        held: SpritePart::whole(size),
        drawn: drawn_indices_part(size, &glyph),
        source: GlyphSource::Held(GlyphPixels::Indexed { indices: glyph.into() }),
        // An FNT v1 font's picture lists no palettes: its banks draw every glyph.
        sprite_palette: None,
        drawn_in_own_palette: false,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use mugen_sprites::Color;

    use super::*;

    /// The palette indices of `font`'s glyph for `character`: every FNT v1 glyph has them.
    fn indices(font: &FontFile, character: char) -> Vec<u8> {
        match font.glyph(character).unwrap().pixels() {
            GlyphPixels::Indexed { indices } => indices.to_vec(),
            GlyphPixels::TrueColor { .. } => panic!("an FNT v1 glyph is palette indices"),
        }
    }

    /// An uncompressed 8-bit PCX image whose palette colour `i` is `(i, i, 0)`.
    fn pcx_bytes(width: u16, height: u16, indices: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[0] = 10;
        bytes[2] = 1;
        bytes[3] = 8;
        bytes[8..10].copy_from_slice(&(width - 1).to_le_bytes());
        bytes[10..12].copy_from_slice(&(height - 1).to_le_bytes());
        bytes[65] = 1;
        bytes[66..68].copy_from_slice(&width.to_le_bytes());
        for &index in indices {
            if index >= 0xC0 {
                bytes.push(0xC1);
            }
            bytes.push(index);
        }
        bytes.push(0x0C);
        for index in 0..256 {
            bytes.extend_from_slice(&[index as u8, index as u8, 0]);
        }
        bytes
    }

    pub fn font_bytes(text: &str, width: u16, height: u16, indices: &[u8]) -> Vec<u8> {
        let image = pcx_bytes(width, height, indices);
        let mut bytes = vec![0u8; 64];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[12..16].copy_from_slice(&[0, 1, 0, 0]);
        let mut write = |field: usize, value: usize| {
            bytes[field..field + 4].copy_from_slice(&(value as u32).to_le_bytes());
        };
        write(IMAGE_PART_FIELD, 64);
        write(IMAGE_PART_FIELD + 4, image.len());
        write(TEXT_PART_FIELD, 64 + image.len());
        write(TEXT_PART_FIELD + 4, text.len());
        bytes.extend_from_slice(&image);
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    #[test]
    fn reads_map_and_banks() {
        // Two 2-pixel glyphs, one row: "A" uses colour 255, "B" colour 254.
        let text = "[Def]\nSize = 2,1\nSpacing = 1,0\nColors = 2\nOffset = 0,-1\n[Map]\nA\nB\n0x5B 0 1\n";
        let font = FontFile::from_version1(&font_bytes(text, 4, 1, &[255, 255, 254, 3])).unwrap();
        assert_eq!(
            font.offset,
            IVec2::new(0, -1),
            "a negative y moves text up, as in FNT v2"
        );
        assert_eq!(indices(&font, 'A'), [255, 255], "pixels keep their indices");
        assert_eq!(indices(&font, 'B'), [254, 3]);
        // Two colours make banks of 16, and 255 entries hold 15 of them.
        assert_eq!(font.banks.len(), 15);
        let bank = |number: usize| &font.banks[number].palette;
        assert_eq!(bank(0).color(255), Color::new(255, 255, 0), "bank 0 is the top 16");
        assert_eq!(bank(1).color(255), Color::new(239, 239, 0), "bank 1 the 16 below them");
        assert_eq!(bank(1).color(240), Color::new(224, 224, 0));
        assert_eq!(
            bank(1).color(239),
            Color::new(239, 239, 0),
            "below the bank, the image's own"
        );
        assert_eq!(bank(14).color(255), Color::new(31, 31, 0));
        assert_eq!(font.bank(99), font.bank(0), "a bank the font lacks uses bank 0");
        assert_eq!(font.glyph('[').unwrap().size, Size::new(1, 1));
    }

    #[test]
    fn a_missing_size_or_colors_never_refuses_the_font() {
        let read = |definition: &str| {
            let text = format!("[Def]\n{definition}[Map]\nA 0 1\n");
            FontFile::from_version1(&font_bytes(&text, 2, 1, &[1, 2])).unwrap()
        };
        let font = read("");
        assert_eq!(font.size, Size::new(0, 0), "no size");
        assert_eq!(font.banks.len(), 15, "no colors: one colour, a bank of 16");
        assert_eq!(read("Size = 3\n").size, Size::new(3, 0));
        assert_eq!(read("Size = -2, 5\n").size, Size::new(0, 5), "a negative part is 0");
        assert_eq!(read("Colors = 0\n").banks.len(), 15, "held to 1");
        assert_eq!(read("Colors = -9\n").banks.len(), 15);
        assert_eq!(read("Colors = 999\n").banks.len(), 1, "held to 255");
    }

    #[test]
    fn a_truncated_file_or_another_signature_is_refused() {
        assert_eq!(
            FontFile::from_version1(b"ElecbyteFnt\0short"),
            Err(FontError::Truncated)
        );
        assert_eq!(FontFile::from_version1(b"not a font"), Err(FontError::NotAFont));
    }

    #[test]
    fn map_lines_continue_from_the_previous_glyph() {
        // "A" starts at 0 with the default width 1; "B" follows at 1, 2 wide.
        let text = "[Def]\nSize = 1,1\nColors = 1\n[Map]\nA\nB 1 2\nC\n";
        let font = FontFile::from_version1(&font_bytes(text, 4, 1, &[5, 6, 7, 8])).unwrap();
        assert_eq!(indices(&font, 'A'), [5]);
        assert_eq!(indices(&font, 'B'), [6, 7]);
        assert_eq!(indices(&font, 'C'), [8]);
        assert_eq!(font.glyph('A').unwrap().size, Size::new(1, 1));
        assert_eq!(font.glyph('B').unwrap().size, Size::new(2, 1));
        assert_eq!(font.glyph('C').unwrap().size, Size::new(1, 1));
        assert!(
            font.glyphs().all(|(_, glyph)| glyph.axis == IVec2::ZERO),
            "drawn from their top-left"
        );
    }

    /// The characters `font` has a glyph for.
    fn characters(font: &FontFile) -> String {
        font.glyphs().map(|(character, _)| character).collect()
    }

    #[test]
    fn a_missing_def_or_map_reads_as_an_empty_one() {
        let pixels = [1, 2, 3, 4];
        let read = |text: &str| FontFile::from_version1(&font_bytes(text, 4, 1, &pixels)).unwrap();
        // Without [Map], no glyphs: every letter takes a space's room.
        let no_map = read("[Def]\nSize = 2,1\nSpacing = 1,0\n");
        assert_eq!(characters(&no_map), "");
        assert_eq!(no_map.size, Size::new(2, 1));
        assert_eq!(crate::measure_line(&no_map, "AB"), 2.0 + 1.0 + 2.0);
        // Without [Def], every value of it at its default: no size or spacing, one colour.
        let no_def = read("[Map]\nA 0 3\n");
        assert_eq!(characters(&no_def), "A");
        assert_eq!(
            (no_def.size, no_def.spacing, no_def.offset),
            (Size::new(0, 0), IVec2::ZERO, IVec2::ZERO)
        );
        assert_eq!(no_def.banks.len(), 15, "one colour, banks of 16");
        assert_eq!(indices(&no_def, 'A'), [1, 2, 3]);
        assert_eq!(
            crate::measure_line(&no_def, "AB"),
            3.0,
            "B takes no room without a size"
        );
        // Neither: a font that writes nothing.
        let neither = read("");
        assert_eq!(characters(&neither), "");
        assert_eq!(crate::measure_line(&neither, "AB"), 0.0);
    }

    #[test]
    fn a_negative_width_is_taken_whole_and_moves_the_next_glyph_twice_as_far() {
        // "A" from column 1, 2 wide: columns 1 and 2. "B" then starts at twice the 1 and the 2,
        // column 6, 1 wide as the font's size says; "C" follows it.
        let text = "[Def]\nSize = 1,1\n[Map]\nA 1 -2\nB\nC\n";
        let font = FontFile::from_version1(&font_bytes(text, 8, 1, &[10, 11, 12, 13, 14, 15, 16, 17])).unwrap();
        assert_eq!(font.glyph('A').unwrap().size, Size::new(2, 1));
        assert_eq!(indices(&font, 'A'), [11, 12]);
        assert_eq!(indices(&font, 'B'), [16]);
        assert_eq!(indices(&font, 'C'), [17]);
        // From column 0, the next glyph starts twice its width on.
        let text = "[Def]\nSize = 1,1\n[Map]\nD 0 -2\nE\n";
        let font = FontFile::from_version1(&font_bytes(text, 8, 1, &[10, 11, 12, 13, 14, 15, 16, 17])).unwrap();
        assert_eq!(indices(&font, 'D'), [10, 11]);
        assert_eq!(indices(&font, 'E'), [14]);
    }

    #[test]
    fn a_huge_width_or_column_is_held_and_reads_without_overflowing() {
        let text = "[Def]\nSize = 1,1\n[Map]\nA 0 -2147483648\nB 2147483647 2147483647\nC -2147483648 3\n\
                    D -1 3\nE 1 99999999999\n";
        let font = FontFile::from_version1(&font_bytes(text, 4, 1, &[10, 11, 12, 13])).unwrap();
        let widest = Size::new(LARGEST_GLYPH_WIDTH, 1);
        assert_eq!(font.glyph('A').unwrap().size, widest, "a negative width held too");
        assert_eq!(
            indices(&font, 'A')[..5],
            [10, 11, 12, 13, 0],
            "the image, then transparent"
        );
        assert_eq!(font.glyph('B').unwrap().size, widest);
        assert!(
            indices(&font, 'B')
                .iter()
                .all(|&index| index == Palette::TRANSPARENT_INDEX),
            "all past the image"
        );
        assert_eq!(indices(&font, 'C'), [0, 0, 0], "all before the image");
        assert_eq!(indices(&font, 'D'), [0, 10, 11], "partly before it");
        assert_eq!(font.glyph('E').unwrap().size, widest);
        assert_eq!(indices(&font, 'E')[..4], [11, 12, 13, 0]);
    }

    #[test]
    fn glyphs_past_the_supported_size_refuse_the_font_before_asking_for_their_memory() {
        // A picture of 2 by 32769 pixels passes the sprite decoder's limit, but a glyph 65535
        // wide would hold more than 2 billion of them: more than a 32-bit target can address.
        let text = "[Def]\nSize = 1,1\n[Map]\nA 0 65535\n";
        let tall = 32769;
        let image = vec![1; 2 * tall as usize];
        assert_eq!(
            FontFile::from_version1(&font_bytes(text, 2, tall, &image)),
            Err(FontError::Unsupported(
                "FNT v1 glyphs larger together than the supported maximum"
            ))
        );
        // Glyphs share the limit out: each takes its pixels from what the ones before it left.
        let mut pixels_left = 5;
        let glyph = crop(&[7, 8], Size::new(2, 1), 0, 3, &mut pixels_left).unwrap();
        assert_eq!(glyph.size, Size::new(3, 1));
        assert_eq!(pixels_left, 2);
        assert_eq!(
            crop(&[7, 8], Size::new(2, 1), 0, 3, &mut pixels_left).map(|glyph| glyph.size),
            Err(FontError::Unsupported(
                "FNT v1 glyphs larger together than the supported maximum"
            )),
            "3 more than the 2 left"
        );
        assert_eq!(pixels_left, 2, "a refused glyph takes none");
    }

    #[test]
    fn a_map_line_names_its_character_by_hex_code_or_first_byte() {
        let text = "[Def]\nSize = 1,1\n[Map]\n0x41 0 1\n0X42 1 1\n0x43zz 2 1\n\u{e9} 3 1\n; only a comment\n\
                    0x0 4 1\n0x20 5 1\n0x 6 1\nZ\n";
        let font = FontFile::from_version1(&font_bytes(text, 8, 1, &[10, 11, 12, 13, 14, 15, 16, 17])).unwrap();
        assert_eq!(characters(&font), "ABCZ", "no glyph past ASCII, for 0 or for a space");
        assert_eq!(indices(&font, 'A'), [10]);
        assert_eq!(indices(&font, 'B'), [11], "a capital X too");
        assert_eq!(indices(&font, 'C'), [12], "the digits up to the first that isn't one");
        // The lines without a glyph still take their room: Z follows the last of them.
        assert_eq!(indices(&font, 'Z'), [17]);
        let line = |text: &str| map_line(text).map(|line| line.code);
        assert_eq!(line("\u{e9} 3 1"), Some(0xC3), "the first byte of a letter of two");
        assert_eq!(line("0x1F600"), Some(0x1F600));
        assert_eq!(line("0x100000041"), Some(0x41), "its lowest 32 bits");
        assert_eq!(line("A"), Some(u32::from(b'A')));
        assert_eq!(line("0"), Some(u32::from(b'0')), "a lone 0 is the character 0");
        assert_eq!(line(""), None, "nothing on it");
        assert_eq!(map_line("A 3 1").unwrap().rest, " 3 1");
    }

    #[test]
    fn a_map_line_starting_with_a_bracket_ends_the_map() {
        let text = "[Def]\nSize = 1,1\n[Map]\nA 0 1\n[ 1 1\nB 2 1\n";
        let font = FontFile::from_version1(&font_bytes(text, 4, 1, &[10, 11, 12, 13])).unwrap();
        assert_eq!(characters(&font), "A");
    }
}

#[cfg(test)]
mod bank_tests {
    use super::*;

    #[test]
    fn a_large_colors_value_makes_one_bank_of_the_whole_palette() {
        let palette = Palette::grayscale();
        let banks = color_banks(vec![1], &palette, 250);
        assert_eq!(banks.banks.len(), 1);
        assert_eq!(*banks.banks[0], palette);
        assert_eq!(
            color_banks(vec![1], &palette, 128).banks.len(),
            1,
            "two of 128 don't fit in 255"
        );
        assert_eq!(color_banks(vec![1], &palette, 100).banks.len(), 2);
    }

    #[test]
    fn any_colors_value_makes_banks_without_overflowing() {
        let palette = Palette::grayscale();
        for count in [u32::MAX, u32::MAX - 1, u32::MAX - 15, 256, 255] {
            let banks = color_banks(vec![1], &palette, count);
            assert_eq!(banks.banks.len(), 1, "{count}");
            assert_eq!(*banks.banks[0], palette, "{count}");
        }
        assert_eq!(
            color_banks(vec![1], &palette, 1).banks.len(),
            LARGEST_BANK as usize / BANK_SIZE_STEP as usize
        );
    }
}
