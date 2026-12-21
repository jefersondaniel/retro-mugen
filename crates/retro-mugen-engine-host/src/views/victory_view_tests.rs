//! The victory screen's winner texts on the engine's real renderer, without a GPU: what shows of
//! a name and a quote as one view goes from a winner to a match nobody won and back.

use engine::prelude::*;
use mugen_config::DEFAULT_LANGUAGE;
use mugen_fonts::{Font, FontFile, FontSelection, FontVersion2Definition, TextAlignment, Tint};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_screens::VictoryScreenDefinition;
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::{WinnerTexts, WinnerWords};
use crate::views::tests::sprite_file_of;
use crate::views::text::{TextLine, OUTPUT_PIXEL_SHIFT};
use crate::views::text_tests::Page;

/// The rows the name and the quote are written on, far enough apart to tell their letters apart.
const NAME_ROW: f32 = 20.0;
const QUOTE_ROW: f32 = 100.0;
const LEFT: f32 = 10.0;
/// How wide each letter of the font is drawn, to tell one winner's words from another's.
const A_WIDTH: f32 = 3.0;
const B_WIDTH: f32 = 1.0;

/// A bitmap font with "A" 3 pixels square and "B" 1, as font 1.
fn font() -> Font {
    let sprites = sprite_file_of(
        &[
            (SpriteId::new(0, 'A' as i32), A_WIDTH as u16),
            (SpriteId::new(0, 'B' as i32), B_WIDTH as u16),
        ],
        |_| 0,
    );
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

fn texts() -> WinnerTexts {
    let selection = FontSelection {
        font: 1,
        bank: 0,
        alignment: TextAlignment::Left,
        tint: Tint::NONE,
    };
    let line = |row: f32| {
        Some(TextLine::new(
            selection,
            Vec2::new(LEFT, row),
            Vec2::ONE,
            OUTPUT_PIXEL_SHIFT,
        ))
    };
    WinnerTexts {
        name: line(NAME_ROW),
        quote: line(QUOTE_ROW),
    }
}

/// The widths of the letters drawn on the name's row, then on the quote's, left to right.
#[derive(PartialEq, Debug)]
struct Shown {
    name: Vec<f32>,
    quote: Vec<f32>,
}

fn shown(page: &mut Page) -> Shown {
    let middle = (NAME_ROW + QUOTE_ROW) / 2.0;
    let mut shown = Shown {
        name: Vec::new(),
        quote: Vec::new(),
    };
    for quad in page.quads() {
        let width = quad.positions[3].x - quad.positions[0].x;
        if quad.positions[0].y < middle {
            shown.name.push(width);
        } else {
            shown.quote.push(width);
        }
    }
    shown
}

fn show(page: &mut Page, texts: &mut WinnerTexts, words: Option<WinnerWords>) -> Shown {
    texts
        .show(
            &mut page.renderer,
            &mut page.images,
            &mut page.layer,
            None,
            &page.fonts,
            words,
        )
        .unwrap();
    shown(page)
}

fn nothing() -> Shown {
    Shown {
        name: Vec::new(),
        quote: Vec::new(),
    }
}

#[test]
fn a_match_nobody_won_shows_neither_the_last_winners_name_nor_a_quote() {
    let mut page = Page::new(font());
    let mut texts = texts();
    let first = WinnerWords {
        name: "AA",
        quote: Some("A"),
    };
    assert_eq!(
        show(&mut page, &mut texts, Some(first)),
        Shown {
            name: vec![A_WIDTH; 2],
            quote: vec![A_WIDTH],
        }
    );
    // The screen is hidden, as the view hides its layers, and shown again for a draw.
    page.renderer.set_layer_visible(page.layer.id, false).unwrap();
    assert_eq!(shown(&mut page), nothing());
    page.renderer.set_layer_visible(page.layer.id, true).unwrap();
    assert_eq!(show(&mut page, &mut texts, None), nothing(), "only the background");
    let second = WinnerWords {
        name: "BBB",
        quote: Some("BB"),
    };
    assert_eq!(
        show(&mut page, &mut texts, Some(second)),
        Shown {
            name: vec![B_WIDTH; 3],
            quote: vec![B_WIDTH; 2],
        },
        "the next winner's own words"
    );
}

#[test]
fn a_match_nobody_won_shows_nothing_on_first_use() {
    let mut page = Page::new(font());
    let mut texts = texts();
    assert_eq!(show(&mut page, &mut texts, None), nothing());
    let winner = WinnerWords {
        name: "A",
        quote: Some("B"),
    };
    assert_eq!(
        show(&mut page, &mut texts, Some(winner)),
        Shown {
            name: vec![A_WIDTH],
            quote: vec![B_WIDTH],
        }
    );
}

#[test]
fn a_flipped_quote_has_its_font_made_while_the_screen_prepares() {
    let mut page = Page::new(font());
    // Another text of the screen already writes with the font, unflipped.
    let unflipped = page.fonts[1].clone().expect("font 1");
    page.images.fonts().font(&mut page.renderer, &unflipped).unwrap();
    assert_eq!(page.images.fonts().made_fonts(), 1);
    let text = TextFile::parse(&format!(
        "[Victory Screen]\np1.name.font = 1,0,1\np1.name.offset = {LEFT},{NAME_ROW}\n\
         winquote.font = 1,0,1\nwinquote.offset = {LEFT},{QUOTE_ROW}\nwinquote.facing = -1\n\
         winquote.vfacing = -1\nwinquote.text = \"B\"\n"
    ));
    let definition = VictoryScreenDefinition::from_text(&text, DEFAULT_LANGUAGE);
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let mut texts =
        WinnerTexts::create(&mut page.renderer, &mut page.images, &page.fonts, &definition, &space).unwrap();
    assert_eq!(
        page.images.fonts().made_fonts(),
        2,
        "the quote's mirrored font, made with the screen"
    );
    // The first winner shown, a match nobody won, and the next winner: nothing more is made.
    for (words, quote) in [
        (Some(("AB", "A")), vec![A_WIDTH]),
        (None, Vec::new()),
        (Some(("B", "BBA")), vec![B_WIDTH, B_WIDTH, A_WIDTH]),
    ] {
        let words = words.map(|(name, quote)| WinnerWords {
            name,
            quote: Some(quote),
        });
        assert_eq!(show(&mut page, &mut texts, words).quote, quote);
        assert_eq!(page.images.fonts().made_fonts(), 2, "no font made as it shows");
    }
}

/// The clip of each letter of the quote, as x, y, width and height, when the winner says `AB`
/// on a victory screen whose quote has `window`.
fn quote_clips(window: &str) -> Vec<Option<[i32; 4]>> {
    let mut page = Page::new(font());
    let text = TextFile::parse(&format!(
        "[Victory Screen]\nwinquote.font = 1,0,1\nwinquote.offset = {LEFT},{QUOTE_ROW}\n\
         winquote.window = {window}\n"
    ));
    let definition = VictoryScreenDefinition::from_text(&text, DEFAULT_LANGUAGE);
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let mut texts =
        WinnerTexts::create(&mut page.renderer, &mut page.images, &page.fonts, &definition, &space).unwrap();
    let winner = WinnerWords {
        name: "A",
        quote: Some("AB"),
    };
    show(&mut page, &mut texts, Some(winner));
    page.quads()
        .iter()
        .map(|quad| {
            quad.state
                .clip
                .map(|clip| [clip.x, clip.y, clip.width as i32, clip.height as i32])
        })
        .collect()
}

#[test]
fn the_quote_keeps_to_its_window_and_shows_nothing_in_an_empty_one() {
    let window = Some([0, 90, 40, 30]);
    assert_eq!(quote_clips("0,90, 40,120"), [window, window]);
    assert_eq!(quote_clips("0,90, 0,120"), [], "an empty window");
    // A window of four zeros is none (Ikemen-GO): any other is a window between its corners,
    // so -1,-1,-1,-1 has no width or height and shows nothing.
    assert_eq!(quote_clips("0,0,0,0"), [None, None], "a window turned off");
    assert_eq!(quote_clips("-1,-1,-1,-1"), [], "an empty window at -1");
}
