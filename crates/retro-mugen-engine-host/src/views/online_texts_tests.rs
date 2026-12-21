//! How the online screens wrap a line too wide for the screen, and which fonts they write with.

use std::sync::Arc;

use mugen_fonts::{Font, TrueTypeFile};
use mugen_screens::TitleScreenDefinition;
use mugen_text::TextFile;

use crate::views::built_in_text::built_in_font;
use crate::views::information_text_font::information_text_font;
use crate::views::online_texts_view::{readable_fonts, wrap_line, WrappedRow};
use crate::views::text::MotifFonts;

/// A motif 320 wide.
const MOTIF_WIDTH: u32 = 320;
/// Any height: the tests look only at which font is used.
const FONT_HEIGHT: u32 = 8;

/// Every letter a pixel wide.
fn letters(text: &str) -> anyhow::Result<f32> {
    Ok(text.chars().count() as f32)
}

fn rows_of(text: &str, room: f32) -> Vec<&str> {
    let mut rows = Vec::new();
    wrap_line(0, text, room, &mut letters, &mut rows).unwrap();
    rows.iter().map(|row: &WrappedRow| &text[row.text.clone()]).collect()
}

#[test]
fn a_line_that_fits_is_one_row() {
    assert_eq!(rows_of("Join room", 20.0), ["Join room"]);
}

#[test]
fn a_wide_line_breaks_after_the_last_space_that_fits() {
    assert_eq!(
        rows_of("Your opponent can see your public IP address", 20.0),
        ["Your opponent can", "see your public IP", "address"]
    );
}

#[test]
fn a_word_wider_than_a_row_breaks_inside() {
    assert_eq!(rows_of("abcdefghij klm", 4.0), ["abcd", "efgh", "ij", "klm"]);
}

#[test]
fn an_empty_line_is_one_empty_row() {
    assert_eq!(rows_of("", 4.0), [""]);
}

#[test]
fn letters_of_more_than_a_byte_stay_whole() {
    assert_eq!(rows_of("Waiting…", 7.0), ["Waiting", "…"]);
}

/// A title menu whose items are written in font 1, and the selected one in font 2.
fn menu() -> mugen_screens::MenuDefinition {
    let text = "[Title Info]\nmenu.item.font = 1,0,0\nmenu.item.active.font = 2,0,0\n";
    TitleScreenDefinition::from_text(&TextFile::parse(text), "en").menu
}

#[test]
fn a_missing_item_font_is_written_in_the_active_one() {
    let mut motif_fonts: MotifFonts = Default::default();
    let active = built_in_font(FONT_HEIGHT);
    motif_fonts[2] = Some(active.clone());
    let (fonts, selections) = readable_fonts(&menu(), &motif_fonts, MOTIF_WIDTH);
    for selection in selections {
        let font = fonts[selection.font as usize].as_ref().expect("a font");
        assert!(Arc::ptr_eq(font, &active));
    }
}

#[test]
fn a_motif_without_either_font_writes_in_the_bundled_one() {
    let (fonts, selections) = readable_fonts(&menu(), &Default::default(), MOTIF_WIDTH);
    for selection in selections {
        let font = fonts[selection.font as usize].as_deref().expect("a font");
        assert!(matches!(font, Font::TrueType(truetype) if truetype.file == TrueTypeFile::HostFont));
    }
    assert_ne!(
        selections[0].tint, selections[1].tint,
        "the selected item still stands out"
    );
}

/// The lines are written as the information box writes: its font when the motif names one, else
/// `font/f-6x9.def`, else the bundled font, so a page's sentences can always be read.
#[test]
fn lines_are_written_in_the_information_box_font_or_a_readable_stand_in() {
    let named = "[Title Info]\n[Infobox]\ntext.font = 3,0,1\n";
    let title = TitleScreenDefinition::from_text(&TextFile::parse(named), "en");
    let mut motif_fonts: MotifFonts = Default::default();
    let information = built_in_font(FONT_HEIGHT);
    motif_fonts[3] = Some(information.clone());
    let (fonts, selection) = information_text_font(&title, &motif_fonts, None);
    let font = fonts[selection.font as usize].as_ref().expect("a font");
    assert!(Arc::ptr_eq(font, &information));

    let medium = built_in_font(FONT_HEIGHT);
    let (fonts, selection) = information_text_font(&title, &Default::default(), Some(&medium));
    assert!(Arc::ptr_eq(
        fonts[selection.font as usize].as_ref().expect("a font"),
        &medium
    ));

    let (fonts, selection) = information_text_font(&title, &Default::default(), None);
    let font = fonts[selection.font as usize].as_deref().expect("a font");
    assert!(matches!(font, Font::TrueType(truetype) if truetype.file == TrueTypeFile::HostFont));
}
