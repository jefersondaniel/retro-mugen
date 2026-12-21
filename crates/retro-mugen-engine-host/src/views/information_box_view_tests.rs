//! The title's information box on the engine's real renderer, without a GPU: what it shows,
//! read back from what the engine would draw.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::Size;
use mugen_screens::TitleScreenDefinition;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use crate::images::{blend_mode, engine_color, ScreenImages, SharedFonts};
use crate::views::fight_screen_view::combo_allocation_tests::allocations;
use crate::views::information_box_view::{panel, shapes, InformationBoxSource, InformationBoxView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::tests::sprite_file_of;
use crate::views::text::MotifFonts;
use crate::views::title_footer_view::{BAND_BLENDING, BAND_COLOR, CLOSE_HINT, ENGINE_NAME, ENGINE_VERSION};
use crate::views::view_layers::ViewLayers;

const SCREEN: Size = Size::new(1280, 720);
const LETTER_SIZE: u16 = 3;

fn fonts() -> MotifFonts {
    fonts_of(&['A'])
}

/// The motif's font 2: every letter of `letters` a square [`LETTER_SIZE`] big.
fn fonts_of(letters: &[char]) -> MotifFonts {
    let sprites: Vec<_> = letters
        .iter()
        .map(|&letter| (SpriteId::new(0, letter as i32), LETTER_SIZE))
        .collect();
    let sprites = sprite_file_of(&sprites, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,3\nSpacing = 1,1\nFile = font.sff\n").unwrap();
    let mut fonts: MotifFonts = Default::default();
    fonts[2] = Some(Arc::new(Font::Bitmap(
        FontFile::from_version2(&definition, &sprites).unwrap(),
    )));
    fonts
}

struct Shown {
    renderer: Renderer,
    view: InformationBoxView,
}

impl Shown {
    fn new(motif: &str) -> Self {
        Self::with(motif, fonts())
    }

    /// The box `motif` says, on [`SCREEN`], the motif's fonts being `fonts`.
    fn with(motif: &str, fonts: MotifFonts) -> Self {
        let mut renderer: Renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(SCREEN.width, SCREEN.height),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let title = TitleScreenDefinition::from_text(&TextFile::parse(motif), "en");
        let source = InformationBoxSource {
            title: &title,
            motif_fonts: &fonts,
            medium: None,
            screen: SCREEN,
        };
        let view = InformationBoxView::create(
            &mut renderer,
            &mut images,
            &mut view_layers,
            &mut LayerPriorities::default(),
            source,
        )
        .unwrap();
        Self { renderer, view }
    }

    fn quads(&mut self, shown: bool) -> Vec<RenderQuad> {
        self.view.update(&mut self.renderer, shown).unwrap();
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
}

/// A quad's top-left corner and size.
fn bounds(quad: &RenderQuad) -> (Vec2, Vec2) {
    let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
    let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
    (lowest, highest - lowest)
}

/// The rows letters are drawn on, top to bottom, in the box's pixels.
fn letter_rows(quads: &[RenderQuad]) -> Vec<i32> {
    let mut rows: Vec<i32> = letters(quads)
        .iter()
        .map(|quad| bounds(quad).0.y.round() as i32)
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

/// The quads that are letters: squares, smaller than the frame is long.
fn letters(quads: &[RenderQuad]) -> Vec<&RenderQuad> {
    let letter = letter_size(quads);
    quads.iter().filter(|quad| bounds(quad).1 == letter).collect()
}

/// How big a letter is drawn: as big as the smallest square drawn.
fn letter_size(quads: &[RenderQuad]) -> Vec2 {
    quads
        .iter()
        .map(|quad| bounds(quad).1)
        .filter(|size| size.x == size.y)
        .fold(Vec2::MAX, Vec2::min)
}

/// What of `quad` shows: its bounds, cut to its clip.
fn shown_part(quad: &RenderQuad) -> (Vec2, Vec2) {
    let (corner, size) = bounds(quad);
    let far = corner + size;
    let Some(clip) = quad.state.clip else {
        return (corner, far);
    };
    let near = corner.max(Vec2::new(clip.x as f32, clip.y as f32));
    let far = far.min(Vec2::new(clip.right() as f32, clip.bottom() as f32));
    (near, far)
}

/// Every printable letter.
fn every_letter() -> Vec<char> {
    ('!'..='~').collect()
}

/// How many letters `text` draws: all but spaces and line breaks.
fn non_blank(text: &str) -> usize {
    text.chars().filter(|letter| !letter.is_whitespace()).count()
}

/// A motif whose box writes with font 2, aligned left, its `[Infobox Text]` being `lines`.
fn motif_with_text(lines: &str) -> String {
    format!("[Infobox]\ntext.font = 2,0,1\n[Infobox Text]\n{lines}")
}

/// Follows Ikemen-GO: closed, nothing shows; open, a see-through overlay covers the screen. Our own
/// design: it is the band's navy added over the title, and one frame goes round it.
#[test]
fn the_box_covers_the_screen_with_a_see_through_panel_and_a_frame() {
    let mut shown = Shown::new(&motif_with_text("A\n"));
    assert!(shown.quads(false).is_empty(), "nothing while it is closed");
    let quads = shown.quads(true);
    let size = SCREEN;
    let inside = panel(size);
    let panel_quad = &quads[0];
    assert_eq!(
        bounds(panel_quad),
        (
            Vec2::new(inside.top_left.x as f32, inside.top_left.y as f32),
            inside.size()
        ),
        "the panel, inside the frame"
    );
    assert_eq!(panel_quad.color_mod, engine_color(BAND_COLOR));
    assert_eq!(
        panel_quad.state.blend,
        blend_mode(BAND_BLENDING),
        "the title shows through it"
    );
    let frame = shapes(size);
    assert_eq!(frame.len(), 4, "one ring");
    for (quad, (span, color)) in quads[1..].iter().zip(&frame) {
        let corner = Vec2::new(span.top_left.x as f32, span.top_left.y as f32);
        assert_eq!(bounds(quad), (corner, span.size()));
        assert_eq!(quad.color_mod, engine_color(*color));
    }
    let lowest = quads.iter().map(|quad| bounds(quad).0).fold(Vec2::MAX, Vec2::min);
    let highest = quads
        .iter()
        .map(|quad| bounds(quad).0 + bounds(quad).1)
        .fold(Vec2::MIN, Vec2::max);
    assert_eq!(
        (lowest, highest),
        (Vec2::ZERO, Vec2::new(size.width as f32, size.height as f32))
    );
    assert!(shown.quads(false).is_empty(), "and gone again");
}

/// Our own rule: a long line wraps between its words within the box's margins, and a text with
/// more lines than fit is cut at the panel, above the closing line: no letter shows outside.
#[test]
fn a_long_line_wraps_between_words_and_no_letter_shows_outside_the_box() {
    let long_line = vec!["AAAA"; 40].join(" ");
    let many_lines = "A\n".repeat(60);
    let mut shown = Shown::new(&motif_with_text(&format!("{long_line}\n{many_lines}")));
    let quads = shown.quads(true);
    let letters = letters(&quads);
    let rows = letter_rows(&quads);
    let first_row = rows[0];
    let on_row = |row: i32| {
        letters
            .iter()
            .filter(|quad| bounds(quad).0.y.round() as i32 == row)
            .count()
    };
    // The long line takes the first rows, whole words on each.
    let long_rows: Vec<i32> = rows.iter().copied().take_while(|&row| on_row(row) > 1).collect();
    assert!(long_rows.len() > 1, "it wraps: {rows:?}");
    let words: usize = long_rows.iter().map(|&row| on_row(row)).sum();
    assert_eq!(words, non_blank(&long_line), "every letter of it");
    for row in long_rows {
        assert_eq!(on_row(row) % 4, 0, "whole words on row {row}");
    }
    assert!(first_row >= 0);
    let inside = panel(SCREEN);
    for quad in &letters {
        let (near, far) = shown_part(quad);
        if far.x <= near.x || far.y <= near.y {
            continue;
        }
        assert!(near.x >= inside.top_left.x as f32 && far.x <= (inside.bottom_right.x + 1) as f32);
        assert!(near.y >= inside.top_left.y as f32, "below the frame's top: {near}");
        assert!(
            far.y <= (inside.bottom_right.y + 1) as f32,
            "above the frame's bottom: {far}"
        );
    }
    assert!(
        letters.len() < non_blank(&long_line) + 60,
        "the lines past the room are cut"
    );
}

/// Follows Ikemen-GO: every line shows as written, one that is only `_` too.
#[test]
fn a_line_of_only_an_underscore_is_drawn_as_written() {
    let mut shown = Shown::with(&motif_with_text("A\n_\nA\n"), fonts_of(&['A', '_']));
    let quads = shown.quads(true);
    let rows = letter_rows(&quads);
    assert_eq!(rows.len(), 3, "three lines, the middle one an underscore: {rows:?}");
    assert_eq!(letters(&quads).len(), 3);
}

/// Without `[Infobox Text]`, the box says what powers the game, as Ikemen-GO's own text names its
/// engine and version; with it, the motif's text alone, the footer writing the version.
#[test]
fn what_powers_the_game_is_the_text_without_the_motifs_own() {
    let close = non_blank(CLOSE_HINT);
    let version = non_blank(&format!("{ENGINE_NAME} {ENGINE_VERSION}"));
    let mut without = Shown::with("[Infobox]\ntext.font = 2,0,1\n", fonts_of(&every_letter()));
    assert_eq!(letters(&without.quads(true)).len(), version + close);
    let mut with = Shown::with(&motif_with_text("Hello there\n"), fonts_of(&every_letter()));
    assert_eq!(letters(&with.quads(true)).len(), non_blank("Hello there") + close);
}

/// The box says how to close it in the footer's words, centred at its bottom, a line above its
/// bottom edge.
#[test]
fn the_closing_line_is_the_footers_closing_words_at_the_bottom() {
    let mut shown = Shown::with(&motif_with_text("A\n"), fonts_of(&every_letter()));
    let quads = shown.quads(true);
    let letters = letters(&quads);
    let bottom_row = letter_rows(&quads).into_iter().max().unwrap();
    let closing: Vec<_> = letters
        .iter()
        .filter(|quad| bounds(quad).0.y.round() as i32 == bottom_row)
        .collect();
    assert_eq!(closing.len(), non_blank(CLOSE_HINT));
    let left = closing.iter().map(|quad| bounds(quad).0.x).fold(f32::MAX, f32::min);
    let right = closing
        .iter()
        .map(|quad| bounds(quad).0.x + bounds(quad).1.x)
        .fold(f32::MIN, f32::max);
    let letter = letter_size(&quads);
    assert!(
        ((left + right) / 2.0 - SCREEN.width as f32 / 2.0).abs() <= letter.x,
        "centred"
    );
    let lowest = closing
        .iter()
        .map(|quad| bounds(quad).0.y + bounds(quad).1.y)
        .fold(f32::MIN, f32::max);
    let room_below = SCREEN.height as f32 - lowest;
    assert!(
        room_below >= letter.y && room_below <= 3.0 * letter.y,
        "near the bottom, a line's room under it: {room_below}"
    );
}

/// The panel and the frame keep inside any box, from a prompt's on a tiny screen to full HD.
#[test]
fn the_panel_and_the_frame_keep_inside_boxes_of_every_size() {
    for size in [
        Size::new(1, 1),
        Size::new(2, 2),
        Size::new(3, 3),
        Size::new(304, 44),
        Size::new(144, 100),
        Size::new(1280, 720),
        Size::new(1920, 1080),
    ] {
        let inside = |top_left: mugen_geometry::IVec2, bottom_right: mugen_geometry::IVec2| {
            top_left.x >= 0
                && top_left.y >= 0
                && top_left.x <= bottom_right.x
                && top_left.y <= bottom_right.y
                && bottom_right.x < size.width as i32
                && bottom_right.y < size.height as i32
        };
        let room = panel(size);
        assert!(inside(room.top_left, room.bottom_right), "the panel of {size:?}");
        for (span, _) in shapes(size) {
            assert!(inside(span.top_left, span.bottom_right), "a frame shape of {size:?}");
            let apart = span.bottom_right.x < room.top_left.x
                || span.top_left.x > room.bottom_right.x
                || span.bottom_right.y < room.top_left.y
                || span.top_left.y > room.bottom_right.y;
            assert!(apart, "the frame goes round the panel of {size:?}");
        }
    }
    assert!(shapes(Size::new(2, 2)).is_empty(), "no room for a frame");
    assert_eq!(shapes(Size::new(1920, 1080)).len(), 4);
}

#[test]
fn opening_and_closing_the_box_allocates_nothing() {
    let mut shown = Shown::with(&motif_with_text("Some words\n"), fonts_of(&every_letter()));
    shown.view.update(&mut shown.renderer, true).unwrap();
    for open in [false, true, true, false] {
        let before = allocations();
        shown.view.update(&mut shown.renderer, open).unwrap();
        assert_eq!(allocations() - before, 0, "{open}");
    }
}
