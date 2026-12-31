//! True-colour glyphs of a bitmap font, on the engine's real renderer without a GPU: a motif
//! element's text, read from its definition, written with a font read from its `.def` and an SFF
//! v2 file whose glyphs are PNG32 sprites, and what the engine would draw for each glyph.
//!
//! Each glyph is drawn as the sprite it is. A true-colour glyph keeps its colours and alpha,
//! multiplied together once, rounded down, and sampled linearly, goes through no
//! palette, so the text's bank doesn't change it; the text's tint still multiplies it. Glyphs of
//! either kind are drawn where they are placed. A font can mix both kinds, and each glyph is
//! drawn its own way.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderQuad, RenderTexture};
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::{sprite_file_with_true_color, WrittenSprite, WrittenTrueColorSprite};
use crate::views::text::{screen_pixel_shift, OUTPUT_PIXEL_SHIFT};
use crate::views::text_tests::Page;

/// An ordinary FNT v2 bitmap font: a space 8 wide, a line 12 tall, no spacing or offset, and
/// the default bank kind.
const DEFINITION: &[u8] = b"[FNT v2]\n[Def]\nType = bitmap\nSize = 8,12\nFile = rgba.sff\n";
const GLYPH_SIZE: Vec2 = Vec2::new(8.0, 12.0);

/// Where the element is written, in the fixture.
const WRITTEN_AT: Vec2 = Vec2::new(100.0, 80.0);
/// Where the pen starts on a left-aligned line: the font's top row is one below `y` less the
/// line's height.
const PEN: Vec2 = Vec2::new(WRITTEN_AT.x, WRITTEN_AT.y - GLYPH_SIZE.y + 1.0);

/// The opaque colour of glyph `A`.
pub(super) const RED: [u8; 4] = [200, 40, 90, u8::MAX];
/// Glyph `B`'s palette index. Every colour of the test file's palette is white.
const INK: u8 = 1;
pub(super) const WHITE: [u8; 4] = [u8::MAX; 4];

const SCREEN: Size = Size::new(320, 240);

/// Glyph `A`: 8 by 12 and opaque, as a PNG32 sprite.
pub(super) fn opaque_a() -> WrittenTrueColorSprite {
    true_color_glyph('A', 8, 12, |_, _| RED)
}

fn true_color_glyph(
    character: char,
    width: u16,
    height: u16,
    color: impl Fn(usize, usize) -> [u8; 4],
) -> WrittenTrueColorSprite {
    let rgba = (0..height as usize)
        .flat_map(|row| (0..width as usize).map(move |column| (row, column)))
        .flat_map(|(row, column)| color(column, row))
        .collect();
    WrittenTrueColorSprite {
        id: SpriteId::new(0, character as i32),
        width,
        height,
        axis: IVec2::ZERO,
        rgba,
    }
}

/// Glyph `B`: 8 by 12, every pixel palette index [`INK`].
pub(super) fn indexed_b() -> WrittenSprite {
    WrittenSprite {
        id: SpriteId::new(0, 'B' as i32),
        width: GLYPH_SIZE.x as u16,
        height: GLYPH_SIZE.y as u16,
        axis: IVec2::ZERO,
        indices: vec![INK; (GLYPH_SIZE.x * GLYPH_SIZE.y) as usize],
    }
}

pub(super) fn font_of(sprites: &SpriteFile) -> Font {
    font_defined_as(DEFINITION, sprites)
}

/// The font `definition` reads, its glyphs from `sprites`.
fn font_defined_as(definition: &[u8], sprites: &SpriteFile) -> Font {
    let definition = FontVersion2Definition::from_bytes(definition).unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, sprites).unwrap())
}

/// What an element writing `text` with the font selection `font` (after `font = `) draws, with
/// the font of `sprites` in slot 1, at 1 output pixel per game pixel. Only quads that draw a
/// pixel are kept: a glyph with nothing to draw is the blank pixel, as it was before.
fn drawn(sprites: &Arc<SpriteFile>, font: &str, text: &str) -> Vec<RenderQuad> {
    drawn_with(sprites, font, text, "")
}

/// [`drawn`], with more of the element's keys.
fn drawn_with(sprites: &Arc<SpriteFile>, font: &str, text: &str, more_keys: &str) -> Vec<RenderQuad> {
    drawn_at(sprites, font, text, WRITTEN_AT, more_keys)
}

/// [`drawn_with`], the element written at `at`.
pub(super) fn drawn_at(
    sprites: &Arc<SpriteFile>,
    font: &str,
    text: &str,
    at: Vec2,
    more_keys: &str,
) -> Vec<RenderQuad> {
    let mut page = Page::new(font_of(sprites));
    let _view = write_element(&mut page, sprites, font, text, at, more_keys);
    drawing(page.quads())
}

/// Only the quads that draw a pixel: a glyph with nothing to draw is the blank pixel.
fn drawing(quads: Vec<RenderQuad>) -> Vec<RenderQuad> {
    quads
        .into_iter()
        .filter(|quad| texels(quad).iter().any(|texel| texel[3] != 0))
        .collect()
}

/// Writes, on `page`, an element writing `text` with the font selection `font` at `at`, with
/// `more_keys`, and shows it.
fn write_element(
    page: &mut Page,
    sprites: &Arc<SpriteFile>,
    font: &str,
    text: &str,
    at: Vec2,
    more_keys: &str,
) -> ElementView {
    let keys = format!(
        "[Screen]\nglyphs.font = {font}\nglyphs.text = \"{text}\"\nglyphs.offset = {},{}\n{more_keys}",
        at.x, at.y
    );
    let definitions = TextFile::parse(&keys);
    let element = ElementDefinition::from_section(definitions.section("Screen").unwrap(), "glyphs");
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
    view
}

/// The colours a quad samples, row by row: a true-colour page's own, or an indexed page's
/// through its palette row, index 0 transparent.
pub(super) fn texels(quad: &RenderQuad) -> Vec<[u8; 4]> {
    let rect = quad.source_rect;
    let at = |x: u32, y: u32| match &quad.texture {
        RenderTexture::BitmapFontPage { page, .. } => {
            let start = ((y * page.width + x) * 4) as usize;
            page.pixels[start..start + 4].try_into().unwrap()
        }
        RenderTexture::Indexed {
            indices,
            palette,
            palette_row,
        } => {
            let index = indices.indices.read()[(y * indices.width + x) as usize];
            if index == 0 {
                [0; 4]
            } else {
                let start = ((palette_row * engine::PALETTE_PAGE_SIZE + index as u32) * 4) as usize;
                palette.pixels[start..start + 4].try_into().unwrap()
            }
        }
        other => panic!("not a bitmap glyph: {other:?}"),
    };
    (rect.y..rect.y + rect.height)
        .flat_map(|y| (rect.x..rect.x + rect.width).map(move |x| (x, y)))
        .map(|(x, y)| at(x, y))
        .collect()
}

/// Whether a quad draws a true-colour glyph: from a page of its own colours multiplied by their
/// alpha, sampled linearly, as a true-colour sprite is drawn.
pub(super) fn is_true_color(quad: &RenderQuad) -> bool {
    matches!(
        quad.texture,
        RenderTexture::BitmapFontPage {
            filter: TextureFilter::Linear,
            alpha: AlphaMode::Premultiplied,
            ..
        }
    )
}

fn corner(quad: &RenderQuad) -> Vec2 {
    quad.positions[0]
}

fn size(quad: &RenderQuad) -> Vec2 {
    quad.positions[3] - quad.positions[0]
}

#[test]
fn an_opaque_true_color_glyph_is_drawn_in_its_own_colours() {
    let sprites = sprite_file_with_true_color(&[], &[opaque_a()]);
    let quads = drawn(&sprites, "1,0,1", "AA");
    assert_eq!(quads.len(), 2, "{quads:?}");
    // Left-aligned from the pen, the second a glyph's width on.
    assert_eq!(corner(&quads[0]), PEN);
    assert_eq!(corner(&quads[1]), PEN + Vec2::new(GLYPH_SIZE.x, 0.0));
    for quad in &quads {
        assert!(is_true_color(quad), "drawn through no palette: {:?}", quad.texture);
        assert_eq!(size(quad), GLYPH_SIZE);
        assert!(texels(quad).iter().all(|texel| *texel == RED), "{:?}", texels(quad));
        assert_eq!(quad.color_mod, Color::WHITE, "untinted");
    }
}

#[test]
fn a_true_color_glyph_keeps_its_alpha_and_a_transparent_one_draws_nothing() {
    // `T` is 7 by 5: its first two columns fully transparent, the rest half transparent but for
    // one opaque pixel. `Z` is 3 by 3 and fully transparent.
    const HALF: u8 = 128;
    let half = |column: usize, row: usize| match (column, row) {
        (0 | 1, _) => [10, 20, 30, 0],
        (3, 2) => [250, 251, 252, u8::MAX],
        _ => [60, 70, 80, HALF],
    };
    let sprites = sprite_file_with_true_color(
        &[],
        &[
            true_color_glyph('T', 7, 5, half),
            true_color_glyph('Z', 3, 3, |_, _| [90, 90, 90, 0]),
        ],
    );
    let quads = drawn(&sprites, "1,0,1", "ZT");
    assert_eq!(quads.len(), 1, "Z draws nothing: {quads:?}");
    let quad = &quads[0];
    assert!(is_true_color(quad), "{:?}", quad.texture);
    // `Z` still moves the pen 3. `T` keeps one transparent column before what it draws, which
    // linear sampling reads half of at a half-pixel position, so it starts 1 on.
    assert_eq!(corner(quad), PEN + Vec2::new(3.0 + 1.0, 0.0));
    assert_eq!(size(quad), Vec2::new(6.0, 5.0));
    // Each colour multiplied by its alpha and rounded down, as a true-colour sprite shows:
    // 60 × 128 / 255 = 30.1, 70 × 128 / 255 = 35.1, 80 × 128 / 255 = 40.2. The kept transparent
    // column is nothing, so sampling halfway fades the pixel beside it rather than darkening it.
    let expected: Vec<[u8; 4]> = (0..5)
        .flat_map(|row| {
            (1..7).map(move |column| match half(column, row) {
                [_, _, _, 0] => [0; 4],
                [_, _, _, HALF] => [30, 35, 40, HALF],
                opaque => opaque,
            })
        })
        .collect();
    assert_eq!(texels(quad), expected);
}

#[test]
fn a_bank_doesnt_change_a_true_color_glyph_and_a_tint_multiplies_it() {
    let sprites = sprite_file_with_true_color(&[], &[opaque_a()]);
    let bank_zero = drawn(&sprites, "1,0,1", "A");
    let bank_three = drawn(&sprites, "1,3,1", "A");
    assert_eq!(bank_three.len(), 1);
    assert_eq!(texels(&bank_three[0]), texels(&bank_zero[0]));
    assert_eq!(bank_three[0].positions, bank_zero[0].positions);
    // The text's tint multiplies a true-colour sprite's colours too.
    let tinted = drawn(&sprites, "1,0,1,128,255,64", "A");
    assert_eq!(tinted[0].color_mod, Color::rgb(0.5, 1.0, 0.25));
    assert_eq!(texels(&tinted[0]), texels(&bank_zero[0]));
}

#[test]
fn an_indexed_font_keeps_its_palette_tint_and_place() {
    // The control: an indexed glyph is drawn through the bank's palette, tinted, at its place, as
    // before.
    let sprites = sprite_file_with_true_color(&[indexed_b()], &[]);
    let quads = drawn(&sprites, "1,0,1,128,255,64", "BB");
    assert_eq!(quads.len(), 2, "{quads:?}");
    for (number, quad) in quads.iter().enumerate() {
        assert!(
            matches!(quad.texture, RenderTexture::Indexed { .. }),
            "through a palette: {:?}",
            quad.texture
        );
        assert_eq!(corner(quad), PEN + Vec2::new(GLYPH_SIZE.x * number as f32, 0.0));
        assert_eq!(size(quad), GLYPH_SIZE);
        assert!(texels(quad).iter().all(|texel| *texel == WHITE));
        assert_eq!(quad.color_mod, Color::rgb(0.5, 1.0, 0.25));
    }
}

#[test]
fn a_font_of_both_kinds_draws_each_glyph_its_own_way() {
    let sprites = sprite_file_with_true_color(&[indexed_b()], &[opaque_a()]);
    for (alignment, start) in [(1, PEN.x), (0, PEN.x - GLYPH_SIZE.x * 3.0 / 2.0)] {
        let quads = drawn(&sprites, &format!("1,0,{alignment}"), "ABA");
        assert_eq!(quads.len(), 3, "alignment {alignment}: {quads:?}");
        let pen = |glyph: f32| Vec2::new(start + GLYPH_SIZE.x * glyph, PEN.y);
        assert!(is_true_color(&quads[0]) && is_true_color(&quads[2]));
        assert_eq!(corner(&quads[0]), pen(0.0));
        assert_eq!(corner(&quads[2]), pen(2.0));
        assert!(texels(&quads[0]).iter().all(|texel| *texel == RED));
        assert!(matches!(quads[1].texture, RenderTexture::Indexed { .. }));
        assert_eq!(corner(&quads[1]), pen(1.0));
        assert!(texels(&quads[1]).iter().all(|texel| *texel == WHITE));
        for quad in &quads {
            assert_eq!(size(quad), GLYPH_SIZE);
        }
    }
}

/// [`DEFINITION`] with a negative spacing, as fonts whose letters touch have: each 8-wide glyph
/// starts [`OVERLAPPING_ADVANCE`] pixels after the one before it, so neighbours overlap by half.
const OVERLAPPING_DEFINITION: &[u8] = b"[FNT v2]\n[Def]\nType = bitmap\nSize = 8,12\nSpacing = -4,0\nFile = rgba.sff\n";
/// A glyph's width plus the spacing, in font pixels.
const OVERLAPPING_ADVANCE: f32 = 4.0;

#[test]
fn overlapping_glyphs_of_both_kinds_draw_left_to_right_each_over_the_one_before() {
    // A line's glyph sprites are drawn left to right, so where neighbours overlap,
    // the one further right is on top, whatever its kind.
    let sprites = sprite_file_with_true_color(&[indexed_b()], &[opaque_a()]);
    for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
        for scale in [1.0, 2.0] {
            let value = |flipped: bool| if flipped { -1 } else { 1 };
            let keys = format!(
                "glyphs.facing = {}\nglyphs.vfacing = {}\nglyphs.scale = {scale},{scale}\n",
                value(horizontal),
                value(vertical)
            );
            let case = format!("facing {horizontal} {vertical} at {scale}");
            let mut page = Page::new(font_defined_as(OVERLAPPING_DEFINITION, &sprites));
            let _view = write_element(&mut page, &sprites, "1,0,1", "ABAB", WRITTEN_AT, &keys);
            let quads = drawing(page.quads_in_draw_order());
            let kinds: Vec<bool> = quads.iter().map(is_true_color).collect();
            assert_eq!(kinds, [true, false, true, false], "{case}: in the line's order");
            // Each glyph a pen step right of the one before, whatever its kind. Where the first
            // goes, flipped or not, is the facing tests' to check.
            let first = corner(&quads[0]);
            let placed: Vec<Vec2> = (0..quads.len())
                .map(|index| first + Vec2::new(OVERLAPPING_ADVANCE * scale * index as f32, 0.0))
                .collect();
            for (quad, expected) in quads.iter().zip(&placed) {
                assert!(
                    (corner(quad) - *expected).abs().max_element() < 1e-4,
                    "{case}: {quads:?}"
                );
                assert_eq!(size(quad), GLYPH_SIZE * scale, "{case}");
            }
            // On every pixel, the glyph that shows is the last drawn over it, which is the
            // furthest right of those placed over it.
            let covers = |corner: Vec2, centre: Vec2| {
                let inside = (centre - corner) / (GLYPH_SIZE * scale);
                (0.0..1.0).contains(&inside.x) && (0.0..1.0).contains(&inside.y)
            };
            let mut overlapped = 0;
            for y in 20..100 {
                for x in 70..140 {
                    let centre = Vec2::new(x as f32, y as f32) + Vec2::splat(0.5);
                    let drawn_last = quads.iter().rposition(|quad| covers(corner(quad), centre));
                    let furthest_right = placed.iter().rposition(|corner| covers(*corner, centre));
                    assert_eq!(drawn_last, furthest_right, "{case}: pixel {x},{y}");
                    if quads.iter().filter(|quad| covers(corner(quad), centre)).count() > 1 {
                        overlapped += 1;
                    }
                }
            }
            assert!(overlapped > 0, "{case}: the glyphs overlap");
        }
    }
}

/// A true-colour glyph `F`, 4 by 3, its axis 1 right of its left edge and 2 below its top: an
/// opaque top row and left column, which read differently mirrored either way.
const F_WIDTH: u16 = 4;
const F_HEIGHT: u16 = 3;
const F_AXIS: IVec2 = IVec2::new(1, 2);
const F_INKED: [(usize, usize); 6] = [(0, 0), (1, 0), (2, 0), (3, 0), (0, 1), (0, 2)];

fn f_glyph() -> WrittenTrueColorSprite {
    let mut glyph = true_color_glyph('F', F_WIDTH, F_HEIGHT, |column, row| {
        if F_INKED.contains(&(column, row)) {
            RED
        } else {
            [0; 4]
        }
    });
    glyph.axis = F_AXIS;
    glyph
}

/// The centre of every texel `quad` draws that isn't fully transparent, where it lands: its
/// corners say where its source rectangle's corners go, whichever way round.
fn drawn_texel_centres(quad: &RenderQuad) -> Vec<Vec2> {
    let rect = quad.source_rect;
    let [top_left, top_right, bottom_left, _] = quad.positions;
    let texels = texels(quad);
    let mut points = Vec::new();
    for row in 0..rect.height {
        for column in 0..rect.width {
            if texels[(row * rect.width + column) as usize][3] == 0 {
                continue;
            }
            let across = (column as f32 + 0.5) / rect.width as f32;
            let down = (row as f32 + 0.5) / rect.height as f32;
            points.push(top_left + (top_right - top_left) * across + (bottom_left - top_left) * down);
        }
    }
    points.sort_by(|left, right| left.x.total_cmp(&right.x).then(left.y.total_cmp(&right.y)));
    points
}

#[test]
fn a_flipped_true_color_glyph_mirrors_as_an_indexed_one_does() {
    let sprites = sprite_file_with_true_color(&[], &[f_glyph()]);
    for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
        for scale in [1.0, 2.0] {
            let value = |flipped: bool| if flipped { -1 } else { 1 };
            let keys = format!(
                "glyphs.facing = {}\nglyphs.vfacing = {}\nglyphs.scale = {scale},{scale}\n",
                value(horizontal),
                value(vertical)
            );
            let quads = drawn_with(&sprites, "1,0,1", "F", &keys);
            let case = format!("facing {horizontal} {vertical} at {scale}");
            assert_eq!(quads.len(), 1, "{case}: {quads:?}");
            assert!(is_true_color(&quads[0]), "{case}");
            // The model of the facing tests (`text_facing_tests.rs`): the pen at the line's start,
            // the glyphs hanging from the bottom row, the height less one row above it scaled as a
            // whole, taken the other way upside down; each pixel's centre back from the pen by
            // the axis, and mirrored about the corner there along each flipped axis; moved no
            // further, as a flipped text off the fight screen isn't. Follows Ikemen-GO.
            let mirror = |flipped: bool| if flipped { -1.0 } else { 1.0 };
            let mirroring = Vec2::new(mirror(horizontal), mirror(vertical));
            let pen = Vec2::new(WRITTEN_AT.x, WRITTEN_AT.y - (GLYPH_SIZE.y - 1.0) * scale * mirroring.y);
            let mut expected: Vec<Vec2> = F_INKED
                .iter()
                .map(|&(column, row)| {
                    let centre = Vec2::new(column as f32, row as f32) + Vec2::splat(0.5);
                    pen + (centre * mirroring - F_AXIS.as_vec2()) * scale
                })
                .collect();
            expected.sort_by(|left, right| left.x.total_cmp(&right.x).then(left.y.total_cmp(&right.y)));
            let actual = drawn_texel_centres(&quads[0]);
            assert_eq!(
                actual.len(),
                expected.len(),
                "{case}: {actual:?}, expected {expected:?}"
            );
            for (one, expected_one) in actual.iter().zip(&expected) {
                assert!(
                    (*one - *expected_one).abs().max_element() < 1e-3,
                    "{case}: {actual:?}, expected {expected:?}"
                );
            }
        }
    }
}

/// What a glyph that draws something is, where, and what clips it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Seen {
    true_color: bool,
    corner: Vec2,
    clip: Option<[i32; 4]>,
}

/// Every glyph `page` draws that shows a pixel, left to right and top to bottom.
fn seen(page: &mut Page) -> Vec<Seen> {
    let mut seen: Vec<Seen> = page
        .quads()
        .into_iter()
        .filter(|quad| texels(quad).iter().any(|texel| texel[3] != 0))
        .map(|quad| {
            let true_color = is_true_color(&quad);
            let expected_texel = if true_color { RED } else { WHITE };
            assert!(texels(&quad).iter().all(|texel| *texel == expected_texel), "{quad:?}");
            Seen {
                true_color,
                corner: corner(&quad),
                clip: quad
                    .state
                    .clip
                    .map(|clip| [clip.x, clip.y, clip.width as i32, clip.height as i32]),
            }
        })
        .collect();
    seen.sort_by(|left, right| {
        left.corner
            .y
            .total_cmp(&right.corner.y)
            .then(left.corner.x.total_cmp(&right.corner.x))
    });
    seen
}

#[test]
fn a_mixed_font_writes_each_line_as_one_item_as_lines_come_and_go() {
    use crate::views::text::{LineWrap, TextLine, WHOLE_OUTPUT_PIXELS};
    use mugen_fonts::{FontSelection, TextAlignment, TextWrap, Tint};

    let sprites = sprite_file_with_true_color(&[indexed_b()], &[opaque_a()]);
    let mut page = Page::new(font_of(&sprites));
    let selection = FontSelection {
        font: 1,
        bank: 0,
        alignment: TextAlignment::Left,
        tint: Tint::NONE,
    };
    let wrap = LineWrap {
        wrap: TextWrap::Characters,
        left: 0.0,
        right: 300.0,
        units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
    };
    let mut line = TextLine::new(selection, WRITTEN_AT, Vec2::ONE, OUTPUT_PIXEL_SHIFT).wrapped(Some(wrap));
    // Prepared for a text of up to 6 letters: as it wraps, up to 6 lines, each one item holding
    // both kinds, as a combo's text is.
    line.prepare(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, 6, 1)
        .unwrap();
    let clip = ItemClip::screen_xywh(0.0, 0.0, 320.0, 200.0).unwrap();
    line.set_clip(&mut page.renderer, clip).unwrap();
    let items = line.items();
    assert_eq!(items.len(), 6, "an item a line");
    let clipped = Some([0, 0, 320, 200]);
    // `A` is true-colour, drawn at the pen; `B` indexed, a glyph on.
    let a_and_b = |at: Vec2, line_number: f32| {
        let pen = Vec2::new(at.x, at.y - GLYPH_SIZE.y + 1.0 + GLYPH_SIZE.y * line_number);
        [
            Seen {
                true_color: true,
                corner: pen,
                clip: clipped,
            },
            Seen {
                true_color: false,
                corner: pen + Vec2::new(GLYPH_SIZE.x, 0.0),
                clip: clipped,
            },
        ]
    };
    let mut write = |page: &mut Page, text: &str| {
        line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, text)
            .unwrap();
    };
    for (text, lines) in [("AB", 1.0), ("AB\nAB", 2.0), ("AB", 1.0)] {
        write(&mut page, text);
        let expected: Vec<Seen> = (0..lines as usize)
            .flat_map(|number| a_and_b(WRITTEN_AT, number as f32))
            .collect();
        assert_eq!(seen(&mut page), expected, "{text:?}");
    }
    // Moved where its room is 12 pixels, "AB", 16 wide, wraps after `A`: `B` starts the next
    // line, still indexed.
    let narrow = Vec2::new(288.0, WRITTEN_AT.y);
    line.place(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        narrow,
    )
    .unwrap();
    let [a, _] = a_and_b(narrow, 0.0);
    let [_, b] = a_and_b(narrow - Vec2::new(GLYPH_SIZE.x, 0.0), 1.0);
    assert_eq!(seen(&mut page), [a, b], "wrapped");
    assert_eq!(line.items(), items, "the same items throughout, none made or destroyed");
}
