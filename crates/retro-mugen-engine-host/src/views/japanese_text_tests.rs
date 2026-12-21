//! Japanese letters in TrueType text: drawn with the bundled Japanese face, from a font that
//! names MS Gothic or from one whose face lacks them; and, where the face is fetched, written
//! only once it is here.

use engine::prelude::*;
use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fonts::{Font, FontSelection, TextAlignment, Tint, TrueTypeFile, TrueTypeFont};
use mugen_geometry::{CoordinateSpace, IVec2, Size};

use crate::images::{japanese_face, JapaneseFaceDelivery, SharedFonts};
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::{screen_pixel_shift, TextLine, OUTPUT_PIXEL_SHIFT};
use crate::views::text_tests::Page;

/// The font's height, in font pixels: a full-width Japanese letter is as wide.
const HEIGHT: u32 = 11;

/// How far a measured width may be from what was worked out: a pixel's rounding.
const ROUNDING: f32 = 1.0;

/// A TrueType font, `name`, which the content doesn't have.
fn missing_font(name: &str) -> Font {
    Font::TrueType(TrueTypeFont {
        size: Size::new(6, HEIGHT),
        spacing: IVec2::ZERO,
        offset: IVec2::ZERO,
        smooth: true,
        file: TrueTypeFile::Missing { name: name.to_string() },
    })
}

fn line_selection() -> FontSelection {
    FontSelection {
        font: 1,
        bank: 0,
        alignment: TextAlignment::Left,
        tint: Tint::NONE,
    }
}

fn line() -> TextLine {
    TextLine::new(line_selection(), Vec2::new(10.0, 100.0), Vec2::ONE, OUTPUT_PIXEL_SHIFT)
}

/// Writes `text` on `page` with `line`, and gives how wide it was measured, in font pixels.
fn write(page: &mut Page, line: &mut TextLine, text: &str) -> f32 {
    line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, text)
        .unwrap();
    line.measure(&mut page.renderer, &mut page.images, &page.fonts, text)
        .unwrap()
}

/// Run fonts whose Japanese face is fetched, as the web build's is.
fn fetched() -> SharedFonts {
    SharedFonts {
        japanese_face: JapaneseFaceDelivery::fetched(),
        ..SharedFonts::default()
    }
}

fn assert_near(width: f32, expected: f32) {
    assert!((width - expected).abs() <= ROUNDING, "{width} isn't {expected}");
}

#[test]
fn ms_gothic_draws_japanese_with_the_bundled_face() {
    let mut page = Page::new(missing_font("font/msgothic.ttc"));
    let width = write(&mut page, &mut line(), "カンフー");
    assert_near(width, 4.0 * HEIGHT as f32);
    assert_eq!(page.quads().len(), 4);
}

#[test]
fn a_latin_font_draws_the_japanese_letters_it_lacks_with_the_bundled_face() {
    let shared = SharedFonts::default();
    let mut page = Page::with_shared_fonts(missing_font("font/arial.ttf"), &shared);
    let mut line = line();
    let latin = write(&mut page, &mut line, "A");
    let mixed = write(&mut page, &mut line, "Aあ");
    assert_near(mixed - latin, HEIGHT as f32);
    assert_eq!(page.quads().len(), 2, "the line's item writes with the font made again");
    assert!(
        shared.reports.told().iter().any(|told| told
            == "font/arial.ttf: the Japanese letters it lacks are drawn with the bundled font, BIZ UDGothic"),
        "{:?}",
        shared.reports.told()
    );
}

#[test]
fn latin_text_never_asks_for_the_japanese_face() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/arial.ttf"), &shared);
    write(&mut page, &mut line(), "KUNG FU MAN wins!\nÀ bientôt");
    assert!(!shared.waiting());
    assert_eq!(shared.japanese_face.waits(), 0);
    assert!(shared.japanese_face.current().is_none(), "nothing fetched");
}

#[test]
fn a_text_waits_for_the_fetched_face_and_is_written_once_it_is_here() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/arial.ttf"), &shared);
    let mut line = line();
    write(&mut page, &mut line, "A");
    assert!(!shared.waiting());

    write(&mut page, &mut line, "Aあ");
    assert!(shared.waiting(), "the face is asked for");
    assert!(page.quads().is_empty(), "nothing is drawn missing");

    assert_eq!(shared.japanese_face.arrive(Ok(japanese_face().clone())), None);
    assert!(!shared.waiting());
    // The screen writes the same text again, as it does each time it shows.
    line.set_text(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        "Aあ",
    )
    .unwrap();
    assert_eq!(page.quads().len(), 2);
}

#[test]
fn ms_gothic_waits_for_the_fetched_face() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/msgothic.ttc"), &shared);
    let mut line = line();
    write(&mut page, &mut line, "Round 1");
    assert!(shared.waiting(), "its face is the Japanese face, whatever it writes");
    assert!(page.quads().is_empty());
    assert!(shared.reports.told().is_empty(), "told of once it is made");

    shared.japanese_face.arrive(Ok(japanese_face().clone()));
    let width = write(&mut page, &mut line, "カンフー");
    assert_near(width, 4.0 * HEIGHT as f32);
    assert_eq!(
        shared.reports.told(),
        ["font/msgothic.ttc isn't in the content; its text is drawn with the bundled font, BIZ UDGothic"]
    );
}

#[test]
fn a_fetch_that_fails_is_reported_and_texts_are_written_without_the_face() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/msgothic.ttc"), &shared);
    let mut line = line();
    write(&mut page, &mut line, "あ");
    let failure = shared
        .japanese_face
        .arrive(Err(anyhow::anyhow!("HTTP 404")))
        .expect("reported");
    assert!(failure.contains("HTTP 404"), "{failure}");
    assert!(!shared.waiting(), "nothing waits for a face that won't come");

    write(&mut page, &mut line, "Aあ");
    assert!(!shared.waiting());
    assert_eq!(
        page.quads().len(),
        2,
        "written, the Japanese letter as the missing glyph"
    );
}

#[test]
fn a_text_written_only_when_it_changes_is_written_once_the_face_is_here() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/arial.ttf"), &shared);
    let mut line = line();
    write(&mut page, &mut line, "Aあ");
    assert!(line.waiting());
    shared.japanese_face.arrive(Ok(japanese_face().clone()));
    // A caller that skips writing what it wrote before, as a storyboard's text or a stage's
    // name does, calls this each frame instead.
    line.write_waiting(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts)
        .unwrap();
    assert!(!line.waiting());
    assert_eq!(page.quads().len(), 2);
    line.write_waiting(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts)
        .unwrap();
    assert_eq!(page.quads().len(), 2, "nothing to write again");
}

#[test]
fn an_element_made_while_its_screen_shows_writes_its_text_once_the_face_is_here() {
    let shared = fetched();
    let mut page = Page::with_shared_fonts(missing_font("font/arial.ttf"), &shared);
    let element = ElementDefinition {
        element_type: ElementType::Text {
            font: line_selection(),
            text: "Aあ".to_string(),
        },
        ..ElementDefinition::default()
    };
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let screen = Size::new(320, 240);
    let space = CoordinateSpace::fit_width(screen, screen.width);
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
        Vec2::new(10.0, 100.0),
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    assert!(shared.waiting());
    assert!(page.quads().is_empty(), "nothing is drawn missing");

    shared.japanese_face.arrive(Ok(japanese_face().clone()));
    view.write_waiting_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts)
        .unwrap();
    assert_eq!(page.quads().len(), 2, "written, and shown as the element is");
}
