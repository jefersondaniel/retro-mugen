//! Text on the engine's real renderer, without a GPU: where the engine would draw each glyph
//! of a text.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, RenderTexture, Renderer};
use mugen_fonts::{
    Font, FontFile, FontSelection, FontVersion2Definition, TextAlignment, TextWrap, Tint, TrueTypeFile, TrueTypeFont,
};
use mugen_geometry::{IVec2, Size};
use mugen_sprites::SpriteId;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::tests::sprite_file_of;
use crate::views::text::{LineWrap, MotifFonts, TextLine, TextMaker, OUTPUT_PIXEL_SHIFT, WHOLE_OUTPUT_PIXELS};

const SCREEN: UVec2 = UVec2::new(320, 240);

/// A screen to write on.
pub(super) struct Page {
    pub(super) renderer: Renderer,
    pub(super) images: ScreenImages,
    pub(super) layer: DrawLayer,
    pub(super) fonts: MotifFonts,
}

impl Page {
    pub(super) fn new(font: Font) -> Self {
        Self::with_shared_fonts(font, &crate::images::SharedFonts::default())
    }

    /// A screen whose fonts share `shared` with the run's other screens.
    pub(super) fn with_shared_fonts(font: Font, shared: &crate::images::SharedFonts) -> Self {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: SCREEN,
                projection: Projection::Letterbox,
            })
            .unwrap();
        let images = ScreenImages::new(&mut renderer, shared).unwrap();
        let layer = renderer.create_layer(LayerConfig { priority: 0 }).unwrap();
        let mut fonts: MotifFonts = Default::default();
        fonts[1] = Some(Arc::new(font));
        Self {
            renderer,
            images,
            layer: DrawLayer::from_layer(layer),
            fonts,
        }
    }

    fn write(&mut self, alignment: TextAlignment, text: &str, position: Vec2, scale: f32) {
        let written = TextMaker {
            layer: &mut self.layer,
            fonts: &self.fonts,
            scale: Vec2::splat(scale),
            right_aligned_shift: OUTPUT_PIXEL_SHIFT,
        }
        .make(
            &mut self.renderer,
            &mut self.images,
            selection(alignment),
            text,
            position,
        )
        .unwrap();
        written.set_visible(&mut self.renderer, true).unwrap();
    }

    /// What the engine would draw now, left to right.
    pub(super) fn quads(&mut self) -> Vec<RenderQuad> {
        let mut quads = self.quads_in_draw_order();
        quads.sort_by(|left, right| left.positions[0].x.total_cmp(&right.positions[0].x));
        quads
    }

    /// What the engine would draw now, in the order it draws it, each over those before it.
    pub(super) fn quads_in_draw_order(&mut self) -> Vec<RenderQuad> {
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }

    fn corners(&mut self) -> Vec<Vec2> {
        self.quads().iter().map(|quad| quad.positions[0]).collect()
    }
}

fn selection(alignment: TextAlignment) -> FontSelection {
    FontSelection {
        font: 1,
        bank: 0,
        alignment,
        tint: Tint::NONE,
    }
}

/// A bitmap font: "A" 3 pixels square, "B" 1 pixel; size 2×4, spacing 1.
fn bitmap_font() -> Font {
    let sprites = sprite_file_of(
        &[(SpriteId::new(0, 'A' as i32), 3), (SpriteId::new(0, 'B' as i32), 1)],
        |_| 0,
    );
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

#[test]
fn a_bitmap_text_draws_each_glyph_with_its_axis_at_the_pen() {
    let mut page = Page::new(bitmap_font());
    page.write(TextAlignment::Left, "AB A\tB", Vec2::new(10.0, 20.0), 2.0);
    // The glyphs hang from the bottom row, the font's offset less its height and one row above
    // it scaled as a whole (Ikemen-GO): 20 + (0 - 4 + 1) × 2.
    // "A" takes 3 + 1, "B" 1 + 1, a space and an unknown character 2 + 1, a tab four of those.
    // Each glyph is a paletted sprite, drawn where it is placed.
    let top = 14.0;
    let expected = [10.0, 18.0, 28.0, 36.0 + 4.0 * 6.0];
    let corners = page.corners();
    assert_eq!(corners.len(), expected.len(), "{corners:?}");
    for (corner, x) in corners.iter().zip(expected) {
        assert_eq!(*corner, Vec2::new(x, top));
    }
    let quads = page.quads();
    let a = &quads[0];
    assert_eq!(
        a.positions[3] - a.positions[0],
        Vec2::new(6.0, 6.0),
        "glyphs stretch with the scale"
    );
    assert!(
        matches!(a.texture, RenderTexture::Indexed { .. }),
        "glyphs draw through their bank's palette"
    );
}

/// Where the engine would draw each glyph on an output of `physical` pixels, left to right.
fn corners_on(page: &mut Page, physical: UVec2) -> Vec<Vec2> {
    let fit = page.renderer.viewport().fit_to_physical_output(physical);
    let context = engine::host::RendererOutputContext::from_projection_fit(fit);
    let mut corners: Vec<Vec2> = engine::host::render_primitives_for_host(&mut page.renderer, context)
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad.positions[0]),
            RenderPrimitive::Mesh(_) => None,
        })
        .collect();
    corners.sort_by(|left, right| left.x.total_cmp(&right.x));
    corners
}

#[test]
fn bitmap_glyphs_keep_their_place_at_full_size_and_snap_to_a_smaller_drawing() {
    let mut page = Page::new(bitmap_font());
    page.write(TextAlignment::Left, "AA", Vec2::new(10.3, 20.0), 1.0);
    // At the game's size and larger, each glyph keeps its place, a fraction of a pixel included:
    // the top row is 20 + (0 - 4) + 1, and "A" takes 3 + 1.
    let exact = [Vec2::new(10.3, 17.0), Vec2::new(14.3, 17.0)];
    for physical in [SCREEN, SCREEN * 2] {
        let corners = corners_on(&mut page, physical);
        assert_eq!(corners.len(), exact.len(), "{corners:?}");
        for (corner, expected) in corners.iter().zip(exact) {
            let error = (*corner - expected).abs().max_element();
            assert!(error < 1e-4, "at {physical}: {corner} against {expected}");
        }
    }
    // Drawn at half the size, each glyph starts on a pixel of that drawing, so every copy of a
    // letter keeps the same texels under nearest sampling.
    let half = 0.5;
    let corners = corners_on(&mut page, SCREEN / 2);
    assert_eq!(corners.len(), exact.len(), "{corners:?}");
    for corner in corners {
        let on_the_drawing = corner * half;
        let error = (on_the_drawing - on_the_drawing.round()).abs().max_element();
        assert!(error < 1e-4, "{corner} is between the drawing's pixels");
    }
}

/// The colour a bitmap glyph of `"A"` is multiplied by when written with `tint`.
fn bitmap_glyph_color(tint: Tint) -> (f32, f32, f32) {
    let mut page = Page::new(bitmap_font());
    let tinted = FontSelection {
        tint,
        ..selection(TextAlignment::Left)
    };
    TextMaker {
        layer: &mut page.layer,
        fonts: &page.fonts,
        scale: Vec2::ONE,
        right_aligned_shift: OUTPUT_PIXEL_SHIFT,
    }
    .make(&mut page.renderer, &mut page.images, tinted, "A", Vec2::new(10.0, 20.0))
    .unwrap()
    .set_visible(&mut page.renderer, true)
    .unwrap();
    let color = page.quads()[0].color_mod;
    (color.r, color.g, color.b)
}

#[test]
fn a_bitmap_tint_above_256_brightens_its_glyphs() {
    // Each channel multiplies by its value over 255 (Ikemen-GO), kept over 256 cut toward zero:
    // 510 doubles, 128 halves. The engine multiplies unclamped and clamps what it draws.
    assert_eq!(bitmap_glyph_color(Tint::new(510, 128, 0)), (2.0, 0.5, 0.0));
}

#[test]
fn a_bitmap_tint_with_a_negative_channel_is_no_tint() {
    // A font colour with a negative channel tints nothing (Ikemen-GO).
    assert_eq!(bitmap_glyph_color(Tint::new(512, 128, -5)), (1.0, 1.0, 1.0));
}

#[test]
fn bitmap_lines_align_on_their_own() {
    let mut page = Page::new(bitmap_font());
    page.write(TextAlignment::Right, "AB\nA", Vec2::new(100.0, 20.0), 1.0);
    let corners = page.corners();
    // "AB" is 3 + 1 + 1 wide and "A" 3: each ends on the anchor column. The second line
    // is 4 + 2 below the first.
    assert!(corners.contains(&Vec2::new(100.0 - 5.0 + 1.0, 17.0)), "{corners:?}");
    assert!(corners.contains(&Vec2::new(100.0 - 3.0 + 1.0, 23.0)), "{corners:?}");
}

#[test]
fn a_changing_line_rewrites_its_item() {
    let mut page = Page::new(bitmap_font());
    let mut line = TextLine::new(
        selection(TextAlignment::Center),
        Vec2::new(50.0, 20.0),
        Vec2::ONE,
        OUTPUT_PIXEL_SHIFT,
    );
    line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, "A")
        .unwrap();
    assert_eq!(page.quads().len(), 1);
    assert_eq!(line.width(), 3.0);
    line.set_text(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        "AAB",
    )
    .unwrap();
    assert_eq!(line.width(), 9.0);
    // 9 pixels wide: 4.5 left of the anchor.
    assert_eq!(page.corners()[0].x, 50.0 - 4.5, "centred again");
    line.set_text(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        "A\nB",
    )
    .unwrap();
    assert_eq!(page.quads().len(), 2, "a line each");
    line.set_visible(&mut page.renderer, false).unwrap();
    assert!(page.quads().is_empty());
}

/// A TrueType font that isn't in the content, so the bundled one draws it.
fn truetype_font(offset: IVec2) -> Font {
    Font::TrueType(TrueTypeFont {
        size: Size::new(6, 11),
        spacing: IVec2::new(1, 0),
        offset,
        smooth: true,
        file: TrueTypeFile::Missing {
            name: "arial.ttf".to_string(),
        },
    })
}

#[test]
fn a_truetype_text_stands_on_its_baseline_and_centres() {
    let mut page = Page::new(truetype_font(IVec2::ZERO));
    let baseline = 100.0;
    page.write(TextAlignment::Center, "HH", Vec2::new(160.0, baseline), 2.0);
    let quads = page.quads();
    assert_eq!(quads.len(), 2);
    let lowest = quads.iter().flat_map(|quad| quad.positions).fold(Vec2::MIN, Vec2::max);
    let highest = quads.iter().flat_map(|quad| quad.positions).fold(Vec2::MAX, Vec2::min);
    // "H" has no descender: it stands on the baseline, to a pixel's rounding.
    assert!((lowest.y - baseline).abs() <= 1.0, "bottom {}", lowest.y);
    // About 11 × 2 × 0.72, the height of a capital in Liberation Sans.
    assert!(
        (14.0..18.0).contains(&(lowest.y - highest.y)),
        "height {}",
        lowest.y - highest.y
    );
    let middle = (lowest.x + highest.x) / 2.0;
    assert!((middle - 160.0).abs() <= 2.0, "centred at {middle}");
}

#[test]
fn a_truetype_offset_moves_the_line() {
    let mut page = Page::new(truetype_font(IVec2::new(3, 4)));
    page.write(TextAlignment::Left, "H", Vec2::new(100.0, 100.0), 2.0);
    let mut moved = Page::new(truetype_font(IVec2::ZERO));
    moved.write(TextAlignment::Left, "H", Vec2::new(106.0, 108.0), 2.0);
    assert_eq!(page.corners(), moved.corners(), "the offset is in font pixels");
}

/// Each line's top and the left edges of its glyphs, from the top.
fn lines_drawn(page: &mut Page) -> Vec<Vec<f32>> {
    let mut lines: Vec<(f32, Vec<f32>)> = Vec::new();
    for corner in page.corners() {
        match lines.iter_mut().find(|(top, _)| *top == corner.y) {
            Some((_, lefts)) => lefts.push(corner.x),
            None => lines.push((corner.y, vec![corner.x])),
        }
    }
    lines.sort_by(|first, second| first.0.total_cmp(&second.0));
    lines.into_iter().map(|(_, lefts)| lefts).collect()
}

#[test]
fn a_wrapped_line_moved_where_its_room_changes_wraps_again_with_the_items_it_has() {
    let mut page = Page::new(bitmap_font());
    let wrap = LineWrap {
        wrap: TextWrap::Characters,
        left: 0.0,
        right: SCREEN.x as f32,
        units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
    };
    // "AA" is 3 + 1 + 3 = 7 wide: it fits 7 pixels from the edge, not 6.
    let two_a_line = Vec2::new(313.0, 20.0);
    let one_a_line = Vec2::new(314.0, 20.0);
    let mut line = TextLine::new(
        selection(TextAlignment::Left),
        two_a_line,
        Vec2::ONE,
        OUTPUT_PIXEL_SHIFT,
    )
    .wrapped(Some(wrap));
    let place = |page: &mut Page, line: &mut TextLine, at: Vec2| {
        line.place(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, at)
            .unwrap();
    };
    line.set_text(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        "AAAA",
    )
    .unwrap();
    place(&mut page, &mut line, one_a_line);
    let items = line.items();
    assert_eq!(items.len(), 4);
    for _ in 0..2 {
        place(&mut page, &mut line, two_a_line);
        assert_eq!(lines_drawn(&mut page), [vec![313.0, 317.0], vec![313.0, 317.0]]);
        place(&mut page, &mut line, one_a_line);
        assert_eq!(lines_drawn(&mut page), vec![vec![314.0]; 4]);
        assert_eq!(line.items(), items, "the same items, none made or destroyed");
    }
    // Moved where its room is the same, it only moves: 7.4 pixels is room for 7.
    place(&mut page, &mut line, two_a_line);
    place(&mut page, &mut line, two_a_line - Vec2::new(0.4, 0.0));
    assert_eq!(lines_drawn(&mut page), [vec![312.6, 316.6], vec![312.6, 316.6]]);
}

/// `text`, aligned as `alignment` says, written at `x` at `scale` and wrapped by characters between
/// `left` and `right` counted in whole output pixels: how many letters each line has.
fn letters_a_line(alignment: TextAlignment, text: &str, x: f32, scale: f32, (left, right): (f32, f32)) -> Vec<usize> {
    let mut page = Page::new(bitmap_font());
    let wrap = LineWrap {
        wrap: TextWrap::Characters,
        left,
        right,
        units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
    };
    let mut line = TextLine::new(
        selection(alignment),
        Vec2::new(x, 40.0),
        Vec2::splat(scale),
        OUTPUT_PIXEL_SHIFT,
    )
    .wrapped(Some(wrap));
    line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, text)
        .unwrap();
    lines_drawn(&mut page).iter().map(Vec::len).collect()
}

/// Follows Ikemen-GO: a right-aligned text has the room back from where it is written to the
/// left edge, whatever is before the right one.
#[test]
fn a_right_aligned_text_wraps_with_the_room_back_to_the_left_edge() {
    // 7 pixels from 106 to 113: room for "AA", each line ending where it is written.
    let mut page = Page::new(bitmap_font());
    let wrap = LineWrap {
        wrap: TextWrap::Characters,
        left: 106.0,
        right: 120.0,
        units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
    };
    let mut line = TextLine::new(
        selection(TextAlignment::Right),
        Vec2::new(113.0, 20.0),
        Vec2::ONE,
        OUTPUT_PIXEL_SHIFT,
    )
    .wrapped(Some(wrap));
    line.set_text(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        "AAAA",
    )
    .unwrap();
    assert_eq!(lines_drawn(&mut page), [vec![107.0, 111.0], vec![107.0, 111.0]]);
    // Written 7 pixels from the right edge but far from the left one, it has the room it needs.
    assert_eq!(
        letters_a_line(TextAlignment::Right, "AAAA", 113.0, 1.0, (0.0, 120.0)),
        [4]
    );
}

/// Follows Ikemen-GO: a left-aligned text has the room up to the right edge, and a centred one
/// twice the room to the nearer edge.
#[test]
fn a_texts_room_is_from_where_its_alignment_writes_it() {
    // "AAA" is 11 wide and "AAAA" 15.
    let edges = (100.0, 200.0);
    assert_eq!(
        letters_a_line(TextAlignment::Left, "AAAA", 186.0, 1.0, edges),
        [3, 1],
        "14 to the right"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Left, "AAAA", 185.0, 1.0, edges),
        [4],
        "15 to the right"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Center, "AAAA", 107.0, 1.0, edges),
        [3, 1],
        "7 to the left"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Center, "AAAA", 193.0, 1.0, edges),
        [3, 1],
        "7 to the right"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Center, "AAAA", 107.5, 1.0, edges),
        [4],
        "7.5 to the left"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Right, "AAAA", 114.0, 1.0, edges),
        [3, 1],
        "14 to the left"
    );
}

/// Follows Ikemen-GO: a line's width at its scale and the room are each rounded to whole units
/// before they are compared, so a line half a unit past the room no longer fits.
#[test]
fn a_line_half_a_pixel_past_its_room_wraps() {
    // "AA" is 7 font pixels wide, 10.5 output pixels at a scale of 1.5: rounded, 11.
    let edges = (0.0, 200.0);
    assert_eq!(
        letters_a_line(TextAlignment::Left, "AA", 190.0, 1.5, edges),
        [1, 1],
        "room for 10"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Left, "AA", 189.0, 1.5, edges),
        [2],
        "room for 11"
    );
    assert_eq!(
        letters_a_line(TextAlignment::Left, "AA", 189.4, 1.5, edges),
        [2],
        "room for 10.6, 11"
    );
}
