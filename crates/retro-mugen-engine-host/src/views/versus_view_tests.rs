//! The versus screen's match number on the engine's real renderer, without a GPU: read from a
//! `[VS Screen]`, made as the screen prepares, then written as matches go by.

use engine::prelude::*;
use mugen_animations::AnimationFile;
use mugen_config::DEFAULT_LANGUAGE;
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_screens::VersusScreenDefinition;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::MatchNumberText;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::screen_pixel_shift;
use crate::views::text_tests::Page;

/// How wide each digit of the font is drawn.
const DIGIT_WIDTH: f32 = 3.0;

/// A bitmap font of digits, as font 1.
fn font() -> Font {
    let digits: Vec<_> = ('0'..='9')
        .map(|digit| (SpriteId::new(0, digit as i32), DIGIT_WIDTH as u16))
        .collect();
    let sprites = sprite_file_of(&digits, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

#[test]
fn a_flipped_match_number_has_its_font_made_while_the_screen_prepares() {
    let mut page = Page::new(font());
    // Another text of the screen already writes with the font, unflipped.
    let unflipped = page.fonts[1].clone().expect("font 1");
    page.images.fonts().font(&mut page.renderer, &unflipped).unwrap();
    assert_eq!(page.images.fonts().made_fonts(), 1);
    let text = TextFile::parse(
        "[VS Screen]\nmatch.font = 1,0,0\nmatch.offset = 160,40\nmatch.facing = -1\nmatch.text = \"%i\"\n",
    );
    let definition = VersusScreenDefinition::from_text(&text, DEFAULT_LANGUAGE);
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let element = &definition.match_number;
    let mut match_number =
        MatchNumberText::create(&mut page.renderer, &mut page.images, &page.fonts, element, &space).unwrap();
    assert_eq!(
        page.images.fonts().made_fonts(),
        2,
        "the match number's mirrored font, made with the screen"
    );
    // The first match shown, the next, a mode without match numbers, and arcade again: nothing
    // more is made.
    for (number, digits) in [(Some(1), 1), (Some(12), 2), (None, 0), (Some(3), 1)] {
        match_number
            .show(
                &mut page.renderer,
                &mut page.images,
                &mut page.layer,
                &page.fonts,
                element,
                number,
            )
            .unwrap();
        assert_eq!(page.quads().len(), digits, "match {number:?}");
        assert_eq!(page.images.fonts().made_fonts(), 2, "no font made as it shows");
    }
}

/// The motif's size, and the output twice as wide.
const MOTIF: Size = Size::new(320, 240);
const OUTPUT_WIDTH: u32 = 640;

/// A line's height and the room between lines, in font pixels: `Size = 2,4` and `Spacing = 1,2`.
const LINE_ADVANCE: f32 = 6.0;

/// Each glyph drawn, left to right, as its top-left corner and its clip as x, y, width and
/// height.
fn drawn(page: &mut Page) -> Vec<(Vec2, Option<[i32; 4]>)> {
    page.quads()
        .iter()
        .map(|quad| {
            let clip = quad
                .state
                .clip
                .map(|clip| [clip.x, clip.y, clip.width as i32, clip.height as i32]);
            (quad.positions[0], clip)
        })
        .collect()
}

/// The versus screen whose `match` keys follow `[VS Screen]`.
fn versus_screen(keys: &str) -> VersusScreenDefinition {
    let text = TextFile::parse(&format!(
        "[VS Screen]\nmatch.font = 1,0,1\nmatch.offset = 100,40\n{keys}"
    ));
    VersusScreenDefinition::from_text(&text, DEFAULT_LANGUAGE)
}

/// What arcade's first match draws on a versus screen read from `keys`, at twice the motif's
/// size.
fn first_match_drawn(keys: &str) -> Vec<(Vec2, Option<[i32; 4]>)> {
    first_match_drawn_at(keys, OUTPUT_WIDTH)
}

/// What arcade's first match draws on a versus screen read from `keys`, `output_width` wide.
fn first_match_drawn_at(keys: &str, output_width: u32) -> Vec<(Vec2, Option<[i32; 4]>)> {
    let mut page = Page::new(font());
    let definition = versus_screen(keys);
    let space = CoordinateSpace::fit_width(MOTIF, output_width);
    let element = &definition.match_number;
    let mut match_number =
        MatchNumberText::create(&mut page.renderer, &mut page.images, &page.fonts, element, &space).unwrap();
    match_number
        .show(
            &mut page.renderer,
            &mut page.images,
            &mut page.layer,
            &page.fonts,
            element,
            Some(1),
        )
        .unwrap();
    drawn(&mut page)
}

fn clips(drawn: &[(Vec2, Option<[i32; 4]>)]) -> Vec<Option<[i32; 4]>> {
    drawn.iter().map(|(_, clip)| *clip).collect()
}

#[test]
fn the_match_number_keeps_to_its_scaled_window_as_any_text_element_does() {
    let window = "match.window = 90,30, 131,47\n";
    let match_drawn = first_match_drawn(&format!("match.text = \"%i\"\n{window}"));
    assert_eq!(match_drawn.len(), 1, "{match_drawn:?}");
    assert!(clips(&match_drawn)[0].is_some(), "clipped to its window");
    // A text element of the motif's screens writing the same number in the same window.
    let element = versus_screen(&format!("match.text = \"1\"\n{window}")).match_number;
    let mut page = Page::new(font());
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(MOTIF, OUTPUT_WIDTH);
    let source = ElementSource {
        sprites: &sprites,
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
    assert_eq!(clips(&match_drawn), clips(&drawn(&mut page)));
}

#[test]
fn the_match_number_shows_nothing_in_an_empty_window_and_everything_without_one() {
    // At the motif's own size.
    assert_eq!(
        first_match_drawn_at("match.text = \"%i\"\nmatch.window = 100,30, 100,45\n", MOTIF.width),
        [],
        "an empty window"
    );
    // A window of four zeros is none (Ikemen-GO): any other is a window between its corners,
    // so -1,-1,-1,-1 has no width or height and shows nothing.
    for keys in ["", "match.window = 0,0,0,0\n"] {
        let drawn = first_match_drawn(&format!("match.text = \"%i\"\n{keys}"));
        assert_eq!(clips(&drawn), [None], "no window: {keys:?}");
    }
    assert_eq!(
        first_match_drawn("match.text = \"%i\"\nmatch.window = -1,-1,-1,-1\n"),
        [],
        "an empty window at -1"
    );
}

#[test]
fn a_line_break_written_in_the_match_text_breaks_the_line() {
    let drawn = first_match_drawn("match.text = \"%i\\n2\"\n");
    assert_eq!(drawn.len(), 2, "one digit on each line: {drawn:?}");
    let (first, second) = (drawn[0].0, drawn[1].0);
    assert_eq!(second.x, first.x, "both lines start at the offset");
    assert_eq!(
        second.y - first.y,
        LINE_ADVANCE * OUTPUT_WIDTH as f32 / MOTIF.width as f32,
        "a line's height and the font's spacing apart"
    );
    // Unquoted, a written line break breaks the line too: a backslash and an `n` are a line
    // break in any text (Ikemen-GO).
    let unquoted = first_match_drawn("match.text = %i\\n2\n");
    assert_eq!(unquoted.len(), 2, "1 and 2: {unquoted:?}");
    assert_eq!(
        unquoted[1].0.x, unquoted[0].0.x,
        "unquoted, both lines start at the offset"
    );
    assert_eq!(
        unquoted[1].0.y - unquoted[0].0.y,
        second.y - first.y,
        "unquoted, on two lines as quoted"
    );
}

/// Follows Ikemen-GO: `match` is a text only. Given as a sprite or an animation it draws
/// nothing; a font written beside one still writes the number.
#[test]
fn a_match_number_given_as_a_sprite_or_an_animation_draws_nothing() {
    let picture_only = |keys: &str| {
        let text = TextFile::parse(&format!("[VS Screen]\nmatch.offset = 100,40\n{keys}"));
        VersusScreenDefinition::from_text(&text, DEFAULT_LANGUAGE).match_number
    };
    for keys in ["match.spr = 5,0\n", "match.anim = 7\n"] {
        let element = picture_only(keys);
        let mut page = Page::new(font());
        let space = CoordinateSpace::fit_width(MOTIF, OUTPUT_WIDTH);
        let mut match_number =
            MatchNumberText::create(&mut page.renderer, &mut page.images, &page.fonts, &element, &space).unwrap();
        match_number
            .show(
                &mut page.renderer,
                &mut page.images,
                &mut page.layer,
                &page.fonts,
                &element,
                Some(1),
            )
            .unwrap();
        assert!(drawn(&mut page).is_empty(), "{keys:?}");
    }
    let beside = first_match_drawn("match.spr = 5,0\nmatch.text = \"%i\"\n");
    assert_eq!(
        beside.len(),
        1,
        "the number, written with the font beside the sprite: {beside:?}"
    );
}
