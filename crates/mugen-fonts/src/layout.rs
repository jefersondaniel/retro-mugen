//! Placing the lines of a text: alignment, line breaks, spaces and tabs. The
//! glyphs within a line are a renderer's to draw.

use mugen_geometry::Vec2;

use crate::{FontFile, Glyph, TextAlignment, TrueTypeFont};

/// How far a tab moves the pen, in blank cells (a cell is a space plus the
/// glyph spacing). A tab advances the pen by four blank cells from where it
/// is, not to the next multiple of four cells.
const TAB_WIDTH_IN_CELLS: f32 = 4.0;
/// A tab, as the [`TAB_WIDTH_IN_CELLS`] spaces it moves past.
const TAB_SPACES: &str = "    ";
/// How many bytes a tab of a bitmap font's line is written as: the most any byte of a line
/// becomes once written, so a line written takes no more than this many times its bytes.
pub const TAB_SPACE_COUNT: usize = TAB_SPACES.len();
/// How far right of where its width puts it a right-aligned line is placed, in output pixels, so
/// that it ends on its anchor's column rather than just left of it. Its caller says how far: Ikemen-GO
/// moves a motif screen's texts one of the motif's pixels, whatever the text's own scale, and the
/// fight screen's not at all. A left-aligned or centred line never moves.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RightAlignedShift {
    /// In output pixels.
    pub pixels: f32,
}

impl RightAlignedShift {
    /// A right-aligned line placed where its width puts it.
    pub const NONE: Self = Self { pixels: 0.0 };

    /// A right-aligned line moved `pixels` output pixels right.
    pub const fn new(pixels: f32) -> Self {
        Self { pixels }
    }
}
/// The rows of a line's glyphs below its position: the position is the line's bottom row, so the
/// glyphs' top is their height less this above it. Follows Ikemen-GO.
const ROWS_BELOW_POSITION: f32 = 1.0;

/// Where one line of a text goes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LinePlacement<'a> {
    /// The line, without its `\n`.
    pub text: &'a str,
    /// For a bitmap font, the top-left corner of its first glyph. For a TrueType
    /// font, the top of the line's box, the font's ascent above its baseline.
    /// In output pixels.
    pub position: Vec2,
}

/// The width of one line of text, before scaling, measured with sprite group 0's glyphs. Follows
/// Ikemen-GO: each character's width ([`character_width`]) and the font's spacing after every
/// character but the last. A character whose width and spacing add up to nothing or less takes no
/// room, its spacing either. A carriage return, as a file with Windows line ends leaves at a
/// line's end, is a character as any other: its glyph's width, or a space's.
pub fn measure_line(font: &FontFile, line: &str) -> f32 {
    let spacing = font.spacing.x as f32;
    let mut width = 0.0;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        let character_width = character_width(font, character);
        if character_width + spacing <= 0.0 {
            continue;
        }
        width += character_width;
        if characters.peek().is_some() {
            width += spacing;
        }
    }
    width
}

/// The width of one character of a line, before scaling and without the spacing between
/// characters, as [`measure_line`] counts it: with sprite group 0's glyph.
pub fn character_width(font: &FontFile, character: char) -> f32 {
    width_with_glyph(font, character, |character| font.glyph(character))
}

/// The width of one character of a line written in colour bank `bank`, as [`character_width`]
/// counts it but with the glyph that bank draws it with (`FontFile::drawn_glyph`): a sprite-bank
/// font's bank's own group's, any other font's group 0's. A character the bank has no glyph for
/// takes a space's width, as drawing moves a cell past it.
pub fn drawn_character_width(font: &FontFile, bank: i32, character: char) -> f32 {
    width_with_glyph(font, character, |character| font.drawn_glyph(bank, character))
}

/// The width of `character` as [`character_width`] counts it, a letter's from the glyph `glyph`
/// gives for it.
fn width_with_glyph<'a>(font: &'a FontFile, character: char, glyph: impl FnOnce(char) -> Option<&'a Glyph>) -> f32 {
    match character {
        ' ' => font.size.width as f32,
        // What drawing moves past, less the spacing every character adds, so text with a tab
        // lines up.
        '\t' => TAB_WIDTH_IN_CELLS * (font.size.width as f32 + font.spacing.x as f32) - font.spacing.x as f32,
        character => match glyph(character) {
            Some(glyph) => glyph.size.width as f32,
            // A space's, as drawing moves a cell past it. Follows Ikemen-GO, which measures a
            // line once each character it has no glyph for is a space.
            None => font.size.width as f32,
        },
    }
}

/// How far the pen moves past `character` in a bitmap font's line written in colour bank
/// `bank`, before scaling: the width of the glyph it is drawn with (`FontFile::drawn_glyph`)
/// and the font's spacing; a space's cell, the font's width and the spacing, for
/// a space or a letter the font has no glyph for; four cells for a tab. A renderer that draws
/// each glyph itself, at its pen, moves it this far. A carriage return is a letter as any
/// other, a cell when the font has no glyph for it. Follows Ikemen-GO.
pub fn pen_advance(font: &FontFile, bank: i32, character: char) -> f32 {
    let cell = font.size.width as f32 + font.spacing.x as f32;
    match character {
        '\t' => TAB_WIDTH_IN_CELLS * cell,
        ' ' => cell,
        character => font
            .drawn_glyph(bank, character)
            .map_or(cell, |glyph| glyph.size.width as f32 + font.spacing.x as f32),
    }
}

/// Where a bitmap font's line `width` output pixels wide starts when its anchor is `x`. A
/// centred line starts exactly half its width left of the anchor.
///
/// Our own rule: the start isn't rounded, so a line can start between output pixels, as a line
/// of odd width centred on a whole pixel does. Where in an output pixel its paletted glyphs then
/// land is the renderer's to decide, as it is for any sprite.
pub fn bitmap_aligned_start(x: f32, width: f32, alignment: TextAlignment) -> f32 {
    match alignment {
        TextAlignment::Center => x - width / 2.0,
        TextAlignment::Left | TextAlignment::Right => aligned_start(x, width, alignment),
    }
}

/// Where a line `width` output pixels wide starts when its anchor is `x`: a TrueType font's
/// line, whose letters aren't sprites. Follows Ikemen-GO: a centred line starts half its width
/// left of the anchor, unrounded, and a right-aligned one its whole width left. Placing a line
/// then moves a right-aligned one by its caller's [`RightAlignedShift`] ([`place_bitmap_lines`],
/// [`place_truetype_line`]).
pub fn aligned_start(x: f32, width: f32, alignment: TextAlignment) -> f32 {
    match alignment {
        TextAlignment::Left => x,
        TextAlignment::Center => x - width / 2.0,
        TextAlignment::Right => x - width,
    }
}

/// How far right of [`aligned_start`] a line aligned so starts, in output pixels: `shift` for a
/// right-aligned line.
fn alignment_pixels(alignment: TextAlignment, shift: RightAlignedShift) -> f32 {
    match alignment {
        TextAlignment::Right => shift.pixels,
        TextAlignment::Left | TextAlignment::Center => 0.0,
    }
}

/// Places the lines of `text` drawn with a bitmap font at `position`. `scale` turns font
/// pixels into output pixels; `position` is already in output pixels, and is the first line's
/// bottom row.
///
/// Each line is aligned on its own, by its width as [`measure_line`] measures it, whatever bank
/// draws it. Each line's glyphs hang from its bottom row: their top is the font's height less a
/// row above it, moved by the font's offset, both scaled. Follows Ikemen-GO. A right-aligned line
/// then moves right by `shift`. Empty lines are left out,
/// and still take their room. Within a line, a glyph is followed by its width plus the
/// font's spacing, and a space, a tab's four cells or an unknown character by
/// a cell, a space's width plus the spacing: [`write_bitmap_line_text`] writes a
/// line so that a renderer advancing that way draws it where these rules place it.
pub fn place_bitmap_lines<'a>(
    font: &'a FontFile,
    text: &'a str,
    position: Vec2,
    alignment: TextAlignment,
    scale: Vec2,
    shift: RightAlignedShift,
) -> impl Iterator<Item = LinePlacement<'a>> + 'a {
    let line_height = (font.size.height as f32 + font.spacing.y as f32) * scale.y;
    text.split('\n')
        .enumerate()
        .filter(|(_, line)| !line.is_empty())
        .map(move |(index, line)| {
            let width = measure_line(font, line) * scale.x;
            let x = bitmap_aligned_start(position.x, width, alignment)
                + alignment_pixels(alignment, shift)
                + font.offset.x as f32 * scale.x;
            let rows_above = font.offset.y as f32 - font.size.height as f32 + ROWS_BELOW_POSITION;
            let y = position.y + index as f32 * line_height + rows_above * scale.y;
            LinePlacement {
                text: line,
                position: Vec2::new(x, y),
            }
        })
}

/// Writes a bitmap font's line into `written`, which it clears first, as a
/// renderer that knows no tabs draws it: each tab becomes the four spaces it
/// moves past. Every other character is written as it is, a carriage return too, which a
/// renderer draws with the font's glyph for it or passes as a letter without one. Follows
/// Ikemen-GO, which turns tabs into spaces and leaves the rest. Into a
/// kept string, so a text written again allocates nothing once it has the room.
pub fn write_bitmap_line_text(line: &str, written: &mut String) {
    written.clear();
    // At least its own length, which a string with the room already has.
    written.reserve(line.len());
    for character in line.chars() {
        match character {
            '\t' => written.push_str(TAB_SPACES),
            character => written.push(character),
        }
    }
}

/// Where line `index` of a text drawn with a TrueType font goes, when the text
/// is at `position` (`y` the baseline of the first line, before the font's
/// offset). `width` is the line's width and `ascent` the font's, both in
/// output pixels, as the renderer measures them. A right-aligned line moves right by `shift`.
#[allow(clippy::too_many_arguments)]
pub fn place_truetype_line(
    font: &TrueTypeFont,
    index: usize,
    width: f32,
    ascent: f32,
    position: Vec2,
    alignment: TextAlignment,
    scale: Vec2,
    shift: RightAlignedShift,
) -> Vec2 {
    let line_height = (font.size.height as f32 + font.spacing.y as f32) * scale.y;
    let x = aligned_start(position.x, width, alignment)
        + alignment_pixels(alignment, shift)
        + font.offset.x as f32 * scale.x;
    let y = position.y + index as f32 * line_height + font.offset.y as f32 * scale.y - ascent;
    Vec2::new(x, y)
}

#[cfg(test)]
mod tests {

    use mugen_geometry::{IVec2, Size};

    use super::*;
    use crate::test_font::font_of_widths;
    use crate::version1::tests::font_bytes;
    use crate::TrueTypeFile;

    /// A right-aligned line moved one output pixel, as a motif's unscaled text is.
    const ONE_PIXEL: RightAlignedShift = RightAlignedShift::new(1.0);

    fn place(font: &FontFile, text: &str, position: Vec2, alignment: TextAlignment, scale: Vec2) -> Vec<Vec2> {
        place_shifted(font, text, position, alignment, scale, ONE_PIXEL)
    }

    fn place_shifted(
        font: &FontFile,
        text: &str,
        position: Vec2,
        alignment: TextAlignment,
        scale: Vec2,
        shift: RightAlignedShift,
    ) -> Vec<Vec2> {
        place_bitmap_lines(font, text, position, alignment, scale, shift)
            .map(|line| line.position)
            .collect()
    }

    fn font() -> FontFile {
        // "A" is 3 pixels wide, "B" 1 pixel; size 2×4, spacing 1.
        let text = "[Def]\nSize = 2,4\nSpacing = 1,2\nColors = 1\n[Map]\nA 0 3\nB 3 1\n";
        FontFile::from_version1(&font_bytes(text, 4, 4, &[1; 16])).unwrap()
    }

    #[test]
    fn the_pen_moves_past_each_glyph_and_a_cell_for_the_rest() {
        // "A" is 3 wide and "B" 1, a space 2, with 1 of spacing after each.
        let font = font();
        assert_eq!(pen_advance(&font, 0, 'A'), 4.0);
        assert_eq!(pen_advance(&font, 0, 'B'), 2.0);
        assert_eq!(pen_advance(&font, 0, ' '), 3.0);
        assert_eq!(pen_advance(&font, 0, 'Z'), 3.0, "a letter it has no glyph for");
        assert_eq!(pen_advance(&font, 0, '\t'), 12.0);
        assert_eq!(
            pen_advance(&font, 0, '\r'),
            3.0,
            "a carriage return it has no glyph for"
        );
        // With a glyph for code 13, 1 wide, a carriage return moves past it and the spacing.
        let text = "[Def]\nSize = 2,4\nSpacing = 1,2\nColors = 1\n[Map]\nA 0 3\n0x0D 3 1\n";
        let with_return = FontFile::from_version1(&font_bytes(text, 4, 4, &[1; 16])).unwrap();
        assert_eq!(pen_advance(&with_return, 0, '\r'), 2.0);
        assert_eq!(measure_line(&with_return, "A\r"), 3.0 + 1.0 + 1.0);
    }

    #[test]
    fn measures_and_aligns_lines() {
        let font = font();
        assert_eq!(measure_line(&font, "AB"), 5.0);
        assert_eq!(measure_line(&font, "A B"), 8.0);
        let at = Vec2::new(10.0, 20.0);
        // 4 rows tall, hanging from row 20: its top is 3 rows above.
        assert_eq!(
            place(&font, "AB", at, TextAlignment::Left, Vec2::ONE)[0],
            Vec2::new(10.0, 17.0)
        );
        // 5 pixels wide: 2.5 to the left of the anchor.
        assert_eq!(place(&font, "AB", at, TextAlignment::Center, Vec2::ONE)[0].x, 7.5);
        // 5 pixels wide, moved a pixel right to end on the anchor's column: columns 6 to 10.
        assert_eq!(place(&font, "AB", at, TextAlignment::Right, Vec2::ONE)[0].x, 6.0);
        // Not moved: just left of the anchor, columns 5 to 9.
        let unmoved = place_shifted(
            &font,
            "AB",
            at,
            TextAlignment::Right,
            Vec2::ONE,
            RightAlignedShift::NONE,
        );
        assert_eq!(unmoved[0].x, 5.0);
        // A shift moves only a right-aligned line.
        for alignment in [TextAlignment::Left, TextAlignment::Center] {
            assert_eq!(
                place_shifted(&font, "AB", at, alignment, Vec2::ONE, ONE_PIXEL),
                place_shifted(&font, "AB", at, alignment, Vec2::ONE, RightAlignedShift::NONE),
                "{alignment:?}"
            );
        }
    }

    #[test]
    fn a_centred_bitmap_line_starts_half_its_width_left() {
        let font = font();
        let at = Vec2::new(640.0, 20.0);
        // Widths in output pixels, odd and even, at scales 0.75, 1 and 3 (A is 3 wide, B 1,
        // spacing 1): no rounding, so at 0.75 a line can start a quarter pixel in.
        for (text, scale, width) in [("AB", 1.0, 5.0), ("A", 1.0, 3.0), ("AA", 1.0, 7.0), ("B", 1.0, 1.0)]
            .into_iter()
            .chain([("AB", 3.0, 15.0), ("ABB", 3.0, 21.0), ("AA", 3.0, 21.0)])
            .chain([("AB", 0.75, 3.75), ("A", 0.75, 2.25)])
        {
            let start = place(&font, text, at, TextAlignment::Center, Vec2::splat(scale))[0].x;
            assert_eq!(start, 640.0 - width / 2.0, "{text} at scale {scale}");
        }
    }

    /// "A" 3 wide, "B" 1; size 2×4, spacing 1,2, offset 1,1.
    fn built_font() -> FontFile {
        font_of_widths(
            Size::new(2, 4),
            IVec2::new(1, 2),
            IVec2::new(1, 1),
            &[('A', 3), ('B', 1)],
        )
    }

    #[test]
    fn aligned_start_centres_a_line_without_rounding() {
        assert_eq!(aligned_start(100.0, 30.0, TextAlignment::Center), 85.0);
        assert_eq!(
            aligned_start(100.0, 31.0, TextAlignment::Center),
            84.5,
            "half a pixel in"
        );
        assert_eq!(aligned_start(100.0, 31.0, TextAlignment::Left), 100.0);
        assert_eq!(aligned_start(100.0, 31.0, TextAlignment::Right), 69.0);
    }

    #[test]
    fn lines_stack_and_align_on_their_own() {
        let font = built_font();
        let at = Vec2::new(100.0, 50.0);
        let scale = Vec2::splat(2.0);
        // Lines are 4 + 2 rows apart, 12 output pixels at scale 2; the empty one keeps its room.
        // Each line's top is 4 - 1 rows above its bottom row and 1 row lower for the offset: 2
        // rows, 4 output pixels, up. The offset moves it 2 output pixels right, and being
        // right-aligned 1 more, whatever the scale.
        let right = place(
            &font,
            "AB

A",
            at,
            TextAlignment::Right,
            scale,
        );
        assert_eq!(
            right,
            [
                // "AB", 5 wide: 10 left, a pixel back right, and the offset.
                Vec2::new(100.0 - 10.0 + 1.0 + 2.0, 46.0),
                // "A", 3 wide.
                Vec2::new(100.0 - 6.0 + 1.0 + 2.0, 50.0 + 24.0 - 4.0),
            ]
        );
        let centred = place(
            &font,
            "AB

A",
            at,
            TextAlignment::Center,
            scale,
        );
        assert_eq!(
            centred.iter().map(|line| line.x).collect::<Vec<_>>(),
            [100.0 - 5.0 + 2.0, 100.0 - 3.0 + 2.0]
        );
    }

    #[test]
    fn a_right_aligned_truetype_line_moves_right_by_its_shift() {
        let font = TrueTypeFont {
            size: Size::new(6, 11),
            spacing: IVec2::new(1, 3),
            offset: IVec2::new(2, 1),
            smooth: true,
            file: TrueTypeFile::Missing {
                name: "a.ttf".to_string(),
            },
        };
        let placed = |shift| {
            place_truetype_line(
                &font,
                0,
                30.0,
                20.0,
                Vec2::new(100.0, 50.0),
                TextAlignment::Right,
                Vec2::splat(2.0),
                shift,
            )
        };
        // 30 wide, the offset of 2 at scale 2, and the shift, whatever the scale.
        assert_eq!(placed(ONE_PIXEL).x, 100.0 - 30.0 + 1.0 + 4.0);
        assert_eq!(placed(RightAlignedShift::NONE).x, 100.0 - 30.0 + 4.0);
    }

    #[test]
    fn a_letter_without_a_glyph_measures_as_a_space() {
        let font = built_font();
        // "Z" has no glyph: a space of 2.
        assert_eq!(measure_line(&font, "AZ"), 3.0 + 1.0 + 2.0);
        assert_eq!(character_width(&font, 'Z'), 2.0);
        // A carriage return is a letter without a glyph too: a space of 2.
        assert_eq!(character_width(&font, '\r'), 2.0);
        assert_eq!(
            measure_line(&font, "A\r"),
            3.0 + 1.0 + 2.0,
            "at a line's end, as Windows leaves it"
        );
        assert_eq!(measure_line(&font, "A\rB"), 3.0 + 1.0 + 2.0 + 1.0 + 1.0);
        assert_eq!(measure_line(&font, ""), 0.0);
        assert_eq!(measure_line(&font, "A"), 3.0, "no spacing after the last");
    }

    #[test]
    fn a_letter_its_spacing_cancels_takes_no_room() {
        let font = font_of_widths(Size::new(2, 4), IVec2::new(-1, 0), IVec2::ZERO, &[('A', 3), ('B', 1)]);
        // "B" is 1 wide less 1 of spacing: nothing, so it is left out, its spacing too.
        assert_eq!(measure_line(&font, "AB"), 3.0 - 1.0);
        assert_eq!(measure_line(&font, "BA"), 3.0);
        assert_eq!(measure_line(&font, "AA"), 3.0 - 1.0 + 3.0);
    }

    #[test]
    fn a_tab_measures_what_drawing_moves_past() {
        let font = font();
        // Size 2 and spacing 1, so four cells of 3, and "A" of 3 after the spacing.
        assert_eq!(measure_line(&font, "\tA"), 4.0 * 3.0 + 3.0);
        // 15 wide, ending on the anchor's column: columns 86 to 100.
        let at = Vec2::new(100.0, 0.0);
        assert_eq!(place(&font, "\tA", at, TextAlignment::Right, Vec2::ONE)[0].x, 86.0);
    }

    #[test]
    fn a_tab_is_four_cells() {
        let written = |line: &str| {
            let mut written = String::from("left over");
            write_bitmap_line_text(line, &mut written);
            written
        };
        assert_eq!(written("A\tB"), "A    B");
        assert_eq!(written("A\rB\r"), "A\rB\r", "a carriage return is written as it is");
        assert_eq!(written("AB"), "AB");
    }

    #[test]
    fn a_truetype_line_hangs_from_its_baseline() {
        let font = TrueTypeFont {
            size: Size::new(6, 11),
            spacing: IVec2::new(1, 3),
            offset: IVec2::new(2, 1),
            smooth: true,
            file: TrueTypeFile::Missing {
                name: "a.ttf".to_string(),
            },
        };
        // Second line: 14 font pixels down, at scale 2; the offset moves it 4 right and 2 down;
        // the ascent of 20 output pixels lifts its top above the baseline.
        let position = place_truetype_line(
            &font,
            1,
            30.0,
            20.0,
            Vec2::new(100.0, 50.0),
            TextAlignment::Center,
            Vec2::splat(2.0),
            ONE_PIXEL,
        );
        assert_eq!(position, Vec2::new(100.0 - 15.0 + 4.0, 50.0 + 28.0 + 2.0 - 20.0));
    }
}
