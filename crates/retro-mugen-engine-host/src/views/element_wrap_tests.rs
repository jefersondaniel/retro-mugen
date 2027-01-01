//! A motif element's text broken into lines as its `textwrap` says, on the engine's real
//! renderer without a GPU: where each letter is drawn.

use engine::prelude::*;
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_fonts::{Font, FontFile, FontVersion2Definition, TextWrap};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use crate::views::element_view::{
    element_wrap, ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::fight_making::{DrawnFrom, ElementMaking, Shown};
use crate::views::picture_plan::PreparationBudget;
use crate::views::tests::sprite_file_of;
use crate::views::text::{screen_pixel_shift, LineWrap};
use crate::views::text_tests::Page;

/// Every letter of the font is this wide, with no spacing between them.
const LETTER_WIDTH: u16 = 8;
/// From one line to the next: the font's height, with no spacing.
const LINE_HEIGHT: f32 = 8.0;
/// Where the element is written from, low enough that its first line is on the screen.
const ANCHOR: Vec2 = Vec2::new(0.0, 20.0);

fn font() -> Font {
    let letters: Vec<_> = ('A'..='D')
        .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH))
        .collect();
    let sprites = sprite_file_of(&letters, |_| 0);
    font_of(&sprites)
}

/// The font whose letters are `sprites`.
fn font_of(sprites: &SpriteFile) -> Font {
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 8,8\nSpacing = 0,0\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, sprites).unwrap())
}

/// The lines the element `keys` write draws, each as the left edges of its letters, relative to
/// where the element is written from.
fn lines_of(keys: &str) -> Vec<Vec<f32>> {
    let mut page = Page::new(font());
    // Left-aligned, so its letters start where it is written from.
    let text = TextFile::parse(&format!("[Screen]\nmatch.font = 1,0,1\n{keys}"));
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "match");
    lines_written(&mut page, &element)
}

/// The lines `element` draws on `page`, as [`lines_of`] gives them.
fn lines_written(page: &mut Page, element: &ElementDefinition) -> Vec<Vec<f32>> {
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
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
        element,
        ANCHOR,
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    let mut lines: Vec<(f32, Vec<f32>)> = Vec::new();
    for quad in page.quads() {
        let corner = quad.positions[0];
        match lines.iter_mut().find(|(top, _)| *top == corner.y) {
            Some((_, letters)) => letters.push(corner.x - ANCHOR.x),
            None => lines.push((corner.y, vec![corner.x - ANCHOR.x])),
        }
    }
    lines.sort_by(|first, second| first.0.total_cmp(&second.0));
    for pair in lines.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, LINE_HEIGHT, "one line under the other");
    }
    lines.into_iter().map(|(_, letters)| letters).collect()
}

#[test]
fn a_word_wider_than_the_room_is_never_split_and_a_hyphen_is_no_break() {
    // Words wrap only between words (Ikemen-GO): a word wider than the room keeps its line, which
    // the window cuts, so C and D are drawn outside it and not at all.
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = w\nmatch.window = 0,0,16,100\n"),
        [vec![0.0, 8.0]],
        "ABCD on one line"
    );
    // Only spaces part words, so AB-CD is one word. The font has no hyphen, so it takes a
    // space's room and draws nothing.
    assert_eq!(
        lines_of("match.text = \"AB-CD\"\nmatch.textwrap = w\nmatch.window = 0,0,32,100\n"),
        [vec![0.0, 8.0, 24.0]],
        "AB-CD on one line, D outside the window"
    );
}

/// The wrap an element `match` with `keys` has, in a motif `motif` big drawn `output_width`
/// wide.
fn wrap_of(keys: &str, motif: Size, output_width: u32) -> Option<LineWrap> {
    let text = TextFile::parse(&format!("[Screen]\nmatch.font = 1,0,1\n{keys}"));
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "match");
    element_wrap(&element, &CoordinateSpace::fit_width(motif, output_width))
}

/// Follows Ikemen-GO: a window's edges are kept as written even past the screen's, so a text
/// wraps at its window's edge, not the screen's.
#[test]
fn a_window_past_the_screens_edge_wraps_at_its_own() {
    let motif = Size::new(320, 240);
    assert_eq!(
        wrap_of("match.textwrap = c\nmatch.window = -40,0,400,100\n", motif, 320),
        Some(LineWrap {
            wrap: TextWrap::Characters,
            left: -40.0,
            right: 400.0,
            units_per_output_pixel: 1.0,
        })
    );
    // 44 pixels from 296 to the window's right edge, past the screen's at 320: "ABCD", 32 wide,
    // is one line.
    let lines =
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = c\nmatch.offset = 296,0\nmatch.window = 0,0,340,100\n");
    assert_eq!(lines.len(), 1, "{lines:?}");
}

/// Follows Ikemen-GO: without a window, a text has its room within the screen's edges; the room
/// and its lines are counted in whole units of a space 320 across the motif, or across its 4:3
/// part when the motif is wider, whatever its size and the output's.
#[test]
fn a_texts_room_is_counted_in_a_space_320_across() {
    for (motif, output_width, units_per_output_pixel) in [
        (Size::new(320, 240), 320, 1.0),
        (Size::new(320, 240), 960, 1.0 / 3.0),
        (Size::new(640, 480), 640, 0.5),
        (Size::new(640, 480), 1280, 0.25),
        (Size::new(1280, 720), 1280, 1.0 / 3.0),
    ] {
        let wrap = wrap_of("match.textwrap = w\n", motif, output_width).unwrap();
        assert_eq!(
            (wrap.left, wrap.right),
            (0.0, output_width as f32),
            "{motif:?} at {output_width}"
        );
        assert!(
            (wrap.units_per_output_pixel - units_per_output_pixel).abs() < 1e-6,
            "{motif:?} at {output_width}: {}",
            wrap.units_per_output_pixel
        );
    }
}

#[test]
fn characters_wrap_at_the_windows_right_edge() {
    // The fixture: 16 pixels from where it is written to the window's right edge. Characters wrap
    // under a `textwrap` starting with `c`, and words under any other value but an empty one, `0`
    // or one starting with `n` (Ikemen-GO).
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = c\nmatch.window = 0,0,16,100\n"),
        [vec![0.0, 8.0], vec![0.0, 8.0]],
        "AB, then CD"
    );
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = l\nmatch.window = 0,0,16,100\n"),
        [vec![0.0, 8.0]],
        "`textwrap = l` wraps words: one word, on one line the window cuts"
    );
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = n\nmatch.window = 0,0,16,100\n"),
        [vec![0.0, 8.0]],
        "`textwrap = n` doesn't wrap: one line the window cuts"
    );
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.window = 0,0,16,100\n"),
        [vec![0.0, 8.0]],
        "without textwrap, one line the window cuts: C and D are drawn outside it, so not at all"
    );
}

#[test]
fn words_wrap_between_words_and_the_screens_edge_counts_without_a_window() {
    assert_eq!(
        lines_of("match.text = \"AB CD\"\nmatch.textwrap = w\nmatch.window = 0,0,24,100\n"),
        [vec![0.0, 8.0], vec![0.0, 8.0]],
        "AB, then CD: the space it breaks at is dropped"
    );
    // 20 pixels from 300 to the screen's right edge: two letters a line, wrapped by character.
    assert_eq!(
        lines_of("match.text = \"ABCD\"\nmatch.textwrap = c\nmatch.offset = 300,0\n"),
        [vec![300.0, 308.0], vec![300.0, 308.0]],
    );
}

/// Makes what `texts`, none of which changes, are written with.
fn make_fonts_of(page: &mut Page, texts: &[&ElementDefinition]) {
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let mut shown = Shown::default();
    for text in texts {
        let from = DrawnFrom {
            sprites: &sprites,
            animations: &animations,
            fonts: &page.fonts,
        };
        shown.list_unchanging(text, from).unwrap();
    }
    let mut making = ElementMaking::new(&mut page.images, shown);
    while !making
        .advance(&mut page.renderer, &mut page.images, PreparationBudget::WHOLE)
        .unwrap()
    {}
}

/// A text of a screen played on the stage after a match is made with its own letters alone, and
/// written with those though it wraps.
#[test]
fn a_wrapped_text_is_written_with_the_letters_made_for_it() {
    let mut page = Page::new(font());
    let text = TextFile::parse(
        "[Screen]\nmatch.font = 1,0,1\nmatch.text = \"ABAB\"\nmatch.textwrap = c\nmatch.window = 0,0,16,100\n",
    );
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "match");
    let sprites = sprite_file_of(&[], |_| 0);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    make_fonts_of(&mut page, &[&element]);
    let made_for_it = page.images.fonts().held_bytes();
    assert!(made_for_it > 0);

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
        ANCHOR,
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    assert_eq!(page.quads().len(), 4, "AB, then AB");
    assert_eq!(
        page.images.fonts().held_bytes(),
        made_for_it,
        "no other font is made for it"
    );
}

#[test]
fn texts_in_two_banks_of_a_font_are_written_with_one_engine_font() {
    let mut page = Page::new(font());
    let text = TextFile::parse("[Screen]\nyes.font = 1,0,1\nyes.text = \"AB\"\nno.font = 1,1,1\nno.text = \"BC\"\n");
    let section = text.section("Screen").unwrap();
    let [yes, no] = ["yes", "no"].map(|name| ElementDefinition::from_section(section, name));
    make_fonts_of(&mut page, &[&yes, &no]);
    assert_eq!(page.images.fonts().made_fonts(), 1, "B is made once");
}

/// A font's space can link to a picture as large as the screen, which no text ever draws.
#[test]
fn a_space_takes_its_room_and_its_picture_is_not_made() {
    const PICTURE_WIDTH: u16 = 200;
    let letters = [('A', LETTER_WIDTH), (' ', PICTURE_WIDTH), ('B', LETTER_WIDTH)];
    let sprites = sprite_file_of(
        &letters.map(|(letter, width)| (SpriteId::new(0, letter as i32), width)),
        |_| 0,
    );
    let mut page = Page::new(font_of(&sprites));
    let text = TextFile::parse("[Screen]\nmatch.font = 1,0,1\nmatch.text = \"A \tB\"\n");
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "match");
    make_fonts_of(&mut page, &[&element]);
    let held = page.images.fonts().held_bytes();
    assert!(held > 0 && held < u64::from(PICTURE_WIDTH), "{held} bytes");
    // A, a space, the four a tab is, and B.
    assert_eq!(lines_written(&mut page, &element), [vec![0.0, 48.0]]);
    assert_eq!(page.images.fonts().held_bytes(), held, "no other font is made for it");
}
