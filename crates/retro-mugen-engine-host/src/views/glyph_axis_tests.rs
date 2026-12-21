//! Each glyph of a bitmap font drawn from its own axis, on the engine's real renderer without a
//! GPU: a motif element's text, read from its definition, written with a font read from its
//! `.def` and sprite files, and where the engine would draw each glyph.
//!
//! A glyph is drawn as a sprite with its axis at the pen, so the glyph's top-left is its axis,
//! scaled, left of and above the pen. The axis doesn't move the pen or change how wide the line
//! is measured, so alignment doesn't see it.

use std::sync::Arc;

use engine::prelude::*;
use engine::RenderQuad;
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::{sprite_file_written, WrittenSprite};
use crate::views::text::screen_pixel_shift;
use crate::views::text_tests::Page;

/// The font of the fixture: a space is 10 wide and a line 14 tall, 2 pixels after each
/// glyph, and every glyph moved 2 right and 3 up.
const DEFINITION: &[u8] =
    b"[FNT v2]\n[Def]\nType = bitmap\nSize = 10,14\nSpacing = 2,0\nOffset = 2,-3\nFile = glyphs.sff\n";
const LINE_HEIGHT: f32 = 14.0;
const SPACING: f32 = 2.0;
const FONT_OFFSET: Vec2 = Vec2::new(2.0, -3.0);

/// Glyph `A`: 15 by 14, its axis 3 right of its left edge and 2 above its top.
const A_WIDTH: u16 = 15;
const A_AXIS: IVec2 = IVec2::new(3, -2);
/// Glyph `B`: 9 by 14, its axis 4 left of its left edge and 1 below its top.
const B_WIDTH: u16 = 9;
const B_AXIS: IVec2 = IVec2::new(-4, 1);
/// How wide "AB" measures: its glyphs and the spacing between them, without the axes.
const AB_WIDTH: f32 = A_WIDTH as f32 + SPACING + B_WIDTH as f32;

/// Where the element is written, in the fixture.
const WRITTEN_AT: Vec2 = Vec2::new(100.0, 80.0);

/// A colour every glyph draws with; 0 is transparent.
const INK: u8 = 1;

const SCREEN: Size = Size::new(320, 240);

/// A glyph sprite drawing every pixel.
fn solid_glyph(character: char, width: u16, axis: IVec2) -> WrittenSprite {
    WrittenSprite {
        id: SpriteId::new(0, character as i32),
        width,
        height: LINE_HEIGHT as u16,
        axis,
        indices: vec![INK; width as usize * LINE_HEIGHT as usize],
    }
}

/// The sprite file of the fixture's glyphs, with `axes` for `A` and `B`.
fn glyph_sprites(a_axis: IVec2, b_axis: IVec2) -> Arc<SpriteFile> {
    sprite_file_written(&[solid_glyph('A', A_WIDTH, a_axis), solid_glyph('B', B_WIDTH, b_axis)])
}

fn version2_font(sprites: &SpriteFile) -> Font {
    let definition = FontVersion2Definition::from_bytes(DEFINITION).unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, sprites).unwrap())
}

/// What an element of `keys`, prefixed `glyphs.`, draws with `font` in slot 1 and `sprites` as
/// the screen's sprites, at 1 output pixel per game pixel.
fn drawn(font: Font, sprites: &Arc<SpriteFile>, keys: &str) -> Vec<RenderQuad> {
    let mut page = Page::new(font);
    let text = TextFile::parse(&format!("[Screen]\n{keys}"));
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "glyphs");
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let source = ElementSource {
        sprites,
        animations: &animations,
        fonts: &page.fonts,
        space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&space),
    };
    let mut view = ElementView::create_on_layer(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        source,
        &element,
        Vec2::ZERO,
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    page.quads()
}

/// The element writing `text` at the fixture's place with `alignment` (`1`, `0` or `-1`),
/// at `scale`.
fn text_keys(text: &str, alignment: i32, scale: f32) -> String {
    format!(
        "glyphs.font = 1,0,{alignment}\nglyphs.text = \"{text}\"\nglyphs.offset = {},{}\nglyphs.scale = {scale},{scale}\n",
        WRITTEN_AT.x, WRITTEN_AT.y
    )
}

/// The top-left corner of each quad, left to right.
fn corners(quads: &[RenderQuad]) -> Vec<Vec2> {
    quads.iter().map(|quad| quad.positions[0]).collect()
}

/// How big each quad is.
fn sizes(quads: &[RenderQuad]) -> Vec<Vec2> {
    quads.iter().map(|quad| quad.positions[3] - quad.positions[0]).collect()
}

/// How far apart two positions can be and still be the same: what `f32` arithmetic rounds away.
const SAME_POSITION: f32 = 1e-4;

/// The row the pen draws a line's glyphs from at `scale`: they hang from the line's bottom row,
/// the font's offset less its height and one row above it, scaled as a whole (Ikemen-GO).
fn pen_row(scale: f32) -> f32 {
    WRITTEN_AT.y + (FONT_OFFSET.y - LINE_HEIGHT + 1.0) * scale
}

fn assert_near(actual: &[Vec2], expected: &[Vec2], case: &str) {
    assert_eq!(actual.len(), expected.len(), "{case}: {actual:?}");
    for (one, expected_one) in actual.iter().zip(expected) {
        assert!(
            (*one - *expected_one).abs().max_element() < SAME_POSITION,
            "{case}: {actual:?}, expected {expected:?}"
        );
    }
}

#[test]
fn each_glyph_is_drawn_at_the_pen_less_its_own_axis() {
    let sprites = glyph_sprites(A_AXIS, B_AXIS);
    let quads = drawn(version2_font(&sprites), &sprites, &text_keys("AB", 1, 1.0));
    // The pen starts at 100 + 2 and on the top row, 80 + (-3 - 14 + 1) = 64. "A" is drawn its
    // axis left and up of it, 3 left and 2 down; the pen then moves 15 + 2, and "B" is drawn
    // 4 right and 1 up of it.
    assert_near(
        &corners(&quads),
        &[Vec2::new(99.0, 66.0), Vec2::new(123.0, 63.0)],
        "the reported fixture",
    );
    assert_eq!(
        sizes(&quads),
        [Vec2::new(15.0, 14.0), Vec2::new(9.0, 14.0)],
        "the axis doesn't change a glyph's size"
    );
}

/// Where "AB" written with `alignment` at `scale` is expected: the line's start from its measured
/// width, without the axes, then each glyph its own scaled axis away from its pen.
fn expected_ab_corners(alignment: i32, scale: f32) -> [Vec2; 2] {
    let width = AB_WIDTH * scale;
    let start = match alignment {
        1 => WRITTEN_AT.x,
        // Exactly half the width.
        0 => WRITTEN_AT.x - width / 2.0,
        // The last column on the anchor.
        _ => WRITTEN_AT.x - width + 1.0,
    };
    let first_pen = Vec2::new(start + FONT_OFFSET.x * scale, pen_row(scale));
    let second_pen = first_pen + Vec2::new((A_WIDTH as f32 + SPACING) * scale, 0.0);
    [
        first_pen - A_AXIS.as_vec2() * scale,
        second_pen - B_AXIS.as_vec2() * scale,
    ]
}

#[test]
fn the_axis_moves_each_glyph_at_every_alignment_and_scale_but_not_the_line() {
    let sprites = glyph_sprites(A_AXIS, B_AXIS);
    for alignment in [1, 0, -1] {
        for scale in [0.75, 1.0, 2.0] {
            let quads = drawn(version2_font(&sprites), &sprites, &text_keys("AB", alignment, scale));
            let case = format!("alignment {alignment} at scale {scale}");
            assert_near(&corners(&quads), &expected_ab_corners(alignment, scale), &case);
            assert_near(
                &sizes(&quads),
                &[
                    Vec2::new(A_WIDTH as f32, LINE_HEIGHT) * scale,
                    Vec2::new(B_WIDTH as f32, LINE_HEIGHT) * scale,
                ],
                &case,
            );
        }
    }
    // Two literal cells, for a reader checking the rule above. Centred at 2: 52 wide, so the
    // pen starts at 100 - 26 + 4 = 78, on row 80 + (-3 - 14 + 1) × 2 = 48; "A" 6 left and 4
    // down of it, "B" 34 on, 8 right and 2 up.
    assert_near(
        &expected_ab_corners(0, 2.0),
        &[Vec2::new(72.0, 52.0), Vec2::new(120.0, 46.0)],
        "centred at 2",
    );
    // Right at 0.75: 19.5 wide, so 100 - 19.5 + 1 + 1.5 = 83, on row 80 + (-3 - 14 + 1) × 0.75
    // = 68.
    assert_near(
        &expected_ab_corners(-1, 0.75),
        &[Vec2::new(80.75, 69.5), Vec2::new(98.75, 67.25)],
        "right at 0.75",
    );
}

#[test]
fn an_axis_either_way_on_either_side_moves_only_its_glyph() {
    // Axes of each sign on each side, a glyph at a time: the other stays where it is without one.
    let cases = [
        IVec2::new(5, 6),
        IVec2::new(-5, -6),
        IVec2::new(5, -6),
        IVec2::new(-5, 6),
    ];
    let without = {
        let sprites = glyph_sprites(IVec2::ZERO, IVec2::ZERO);
        corners(&drawn(version2_font(&sprites), &sprites, &text_keys("AB", 1, 2.0)))
    };
    for axis in cases {
        let sprites = glyph_sprites(axis, IVec2::ZERO);
        let first = corners(&drawn(version2_font(&sprites), &sprites, &text_keys("AB", 1, 2.0)));
        assert_near(
            &first,
            &[without[0] - axis.as_vec2() * 2.0, without[1]],
            &format!("A at {axis}"),
        );
        let sprites = glyph_sprites(IVec2::ZERO, axis);
        let second = corners(&drawn(version2_font(&sprites), &sprites, &text_keys("AB", 1, 2.0)));
        assert_near(
            &second,
            &[without[0], without[1] - axis.as_vec2() * 2.0],
            &format!("B at {axis}"),
        );
    }
}

/// Glyph `P`: 8 by 14, its axis 2 right of its left edge and 3 below its top, drawing only
/// columns 1 to 5 of rows 4 to 7: the rest is transparent.
const PADDED_WIDTH: u16 = 8;
const PADDED_AXIS: IVec2 = IVec2::new(2, 3);
const PADDED_COLUMNS: std::ops::Range<usize> = 1..6;
const PADDED_ROWS: std::ops::Range<usize> = 4..8;

fn padded_glyph() -> WrittenSprite {
    let width = PADDED_WIDTH as usize;
    let indices = (0..LINE_HEIGHT as usize)
        .flat_map(|row| {
            (0..width).map(move |column| {
                if PADDED_ROWS.contains(&row) && PADDED_COLUMNS.contains(&column) {
                    INK
                } else {
                    0
                }
            })
        })
        .collect();
    WrittenSprite {
        id: SpriteId::new(0, 'P' as i32),
        width: PADDED_WIDTH,
        height: LINE_HEIGHT as u16,
        axis: PADDED_AXIS,
        indices,
    }
}

#[test]
fn a_glyph_trimmed_to_what_it_draws_keeps_its_axis_and_its_advance() {
    let sprites = sprite_file_written(&[padded_glyph(), solid_glyph('A', A_WIDTH, IVec2::ZERO)]);
    for scale in [0.75, 1.0, 2.0] {
        let quads = drawn(version2_font(&sprites), &sprites, &text_keys("PA", 1, scale));
        let pen = Vec2::new(WRITTEN_AT.x + FONT_OFFSET.x * scale, pen_row(scale));
        // Its drawn pixels start 1 right and 4 down of its top-left, which is its axis left of
        // and above the pen. "A" follows the whole glyph's width, 8, and the spacing.
        let drawn_corner = Vec2::new(PADDED_COLUMNS.start as f32, PADDED_ROWS.start as f32);
        let padded = pen + (drawn_corner - PADDED_AXIS.as_vec2()) * scale;
        let next = pen + Vec2::new((PADDED_WIDTH as f32 + SPACING) * scale, 0.0);
        let case = format!("scale {scale}");
        assert_near(&corners(&quads), &[padded, next], &case);
        let drawn_size = Vec2::new(PADDED_COLUMNS.len() as f32, PADDED_ROWS.len() as f32);
        assert_near(&sizes(&quads)[..1], &[drawn_size * scale], &case);
    }
}

#[test]
fn a_glyph_lands_where_its_sprite_drawn_as_an_element_does() {
    // The same sprite, drawn by an element at the pen: a sprite is drawn its axis away from
    // where it is placed, which is what a glyph does at the pen.
    let sprites = glyph_sprites(A_AXIS, B_AXIS);
    for scale in [1.0, 2.0] {
        let glyph = drawn(version2_font(&sprites), &sprites, &text_keys("A", 1, scale));
        let pen = Vec2::new(WRITTEN_AT.x + FONT_OFFSET.x * scale, pen_row(scale));
        let sprite_keys = format!(
            "glyphs.spr = 0,{}\nglyphs.offset = {},{}\nglyphs.scale = {scale},{scale}\n",
            'A' as i32, pen.x, pen.y
        );
        let sprite = drawn(version2_font(&sprites), &sprites, &sprite_keys);
        assert_eq!(sprite.len(), 1, "{sprite:?}");
        assert_eq!(glyph[0].positions, sprite[0].positions, "at scale {scale}");
    }
}

/// An FNT v1 file's parts: its signature, where the header gives the picture's offset and
/// length, and where it gives the text's.
const VERSION1_SIGNATURE: &[u8] = b"ElecbyteFnt\0";
const VERSION1_HEADER_LENGTH: usize = 64;
const VERSION1_VERSION: usize = 12;
const VERSION1_PICTURE_FIELD: usize = 16;
const VERSION1_TEXT_FIELD: usize = 24;

/// An uncompressed-looking 8-bit PCX picture: every index written as itself, which a run-length
/// PCX allows for indices below 192, then the palette.
fn pcx_bytes(width: u16, height: u16, indices: &[u8]) -> Vec<u8> {
    const HEADER_LENGTH: usize = 128;
    const MANUFACTURER: u8 = 10;
    const VERSION: u8 = 5;
    const RUN_LENGTH: u8 = 1;
    const BITS_PER_PIXEL: u8 = 8;
    const PALETTE_MARKER: u8 = 12;
    const PALETTE_LENGTH: usize = 256 * 3;
    let mut bytes = vec![0u8; HEADER_LENGTH];
    bytes[..4].copy_from_slice(&[MANUFACTURER, VERSION, RUN_LENGTH, BITS_PER_PIXEL]);
    bytes[8..10].copy_from_slice(&(width - 1).to_le_bytes());
    bytes[10..12].copy_from_slice(&(height - 1).to_le_bytes());
    // One plane, `width` bytes a line.
    bytes[65] = 1;
    bytes[66..68].copy_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(indices);
    bytes.push(PALETTE_MARKER);
    bytes.extend(std::iter::repeat_n(u8::MAX, PALETTE_LENGTH));
    bytes
}

/// The fixture as an FNT v1 file: the same glyphs side by side in one picture, whose glyphs have
/// no axis. Its offset is 3 down: an FNT v1 offset is read as an FNT v2 one, positive down
/// (Ikemen-GO).
fn version1_font() -> Font {
    let text = "[Def]\nSize = 10,14\nSpacing = 2,0\nColors = 1\nOffset = 2,3\n[Map]\nA 0 15\nB 15 9\n";
    let width = A_WIDTH + B_WIDTH;
    let picture = pcx_bytes(
        width,
        LINE_HEIGHT as u16,
        &vec![INK; width as usize * LINE_HEIGHT as usize],
    );
    let mut bytes = vec![0u8; VERSION1_HEADER_LENGTH];
    bytes[..VERSION1_SIGNATURE.len()].copy_from_slice(VERSION1_SIGNATURE);
    bytes[VERSION1_VERSION..VERSION1_VERSION + 4].copy_from_slice(&[0, 1, 0, 0]);
    let mut write = |field: usize, value: usize| {
        bytes[field..field + 4].copy_from_slice(&(value as u32).to_le_bytes());
    };
    write(VERSION1_PICTURE_FIELD, VERSION1_HEADER_LENGTH);
    write(VERSION1_PICTURE_FIELD + 4, picture.len());
    write(VERSION1_TEXT_FIELD, VERSION1_HEADER_LENGTH + picture.len());
    write(VERSION1_TEXT_FIELD + 4, text.len());
    bytes.extend_from_slice(&picture);
    bytes.extend_from_slice(text.as_bytes());
    Font::Bitmap(FontFile::from_version1(&bytes).unwrap())
}

#[test]
fn glyphs_without_an_axis_are_drawn_from_the_pen_as_before() {
    // What text drew before glyphs kept their axes, and still draws without one: from the pen.
    let from_the_pen = [Vec2::new(102.0, 64.0), Vec2::new(119.0, 64.0)];
    let sprites = glyph_sprites(IVec2::ZERO, IVec2::ZERO);
    let version2 = drawn(version2_font(&sprites), &sprites, &text_keys("AB", 1, 1.0));
    assert_near(&corners(&version2), &from_the_pen, "FNT v2 without axes");
    let no_sprites = sprite_file_written(&[]);
    let version1 = drawn(version1_font(), &no_sprites, &text_keys("AB", 1, 1.0));
    // Its offset is 3 down where the FNT v2 font's is 3 up: its pen's row is
    // 80 + (3 - 14 + 1) = 70, 6 below.
    let version1_offset = Vec2::new(0.0, 6.0);
    assert_near(
        &corners(&version1),
        &from_the_pen.map(|corner| corner + version1_offset),
        "FNT v1",
    );
    assert_eq!(sizes(&version1), sizes(&version2), "the same glyphs");
    // Centred, the line starts exactly half its 26 pixels left, the axes or not.
    let centred = drawn(version2_font(&sprites), &sprites, &text_keys("AB", 0, 1.0));
    assert_near(
        &corners(&centred),
        &[Vec2::new(89.0, 64.0), Vec2::new(106.0, 64.0)],
        "centred without axes",
    );
}
