//! [`information_text_font`]: the font the title's information box writes its text with, which
//! the online screens write their body text with too: plain, with every letter a sentence needs,
//! made for reading more than a word.

use std::sync::Arc;

use mugen_fonts::{Font as MugenFont, FontSelection, TextAlignment, Tint, TrueTypeFont};
use mugen_geometry::IVec2;
use mugen_screens::TitleScreenDefinition;

use crate::views::built_in_text::built_in_font;
use crate::views::text::MotifFonts;

/// How tall the bundled font writes when neither the motif's font nor `font/f-6x9.def` is there:
/// as tall as that one's letters.
const STAND_IN_HEIGHT: u32 = 9;

/// The motif's `[Infobox] text.font` when it has that font, else `medium`, the program's
/// `font/f-6x9.def` in its first bank, else the bundled font: a font table and the selection in
/// it. It always ends in a font that can be drawn. `text.font`'s colour tints the text, whichever
/// font writes it.
///
/// Follows Ikemen-GO, whose box writes with `text.font` and its colour. What stands in for that
/// font, the medium one and then the bundled one, is our own rule: Ikemen-GO falls back on a small
/// font of its own.
pub(crate) fn information_text_font(
    title: &TitleScreenDefinition,
    motif_fonts: &MotifFonts,
    medium: Option<&Arc<MugenFont>>,
) -> (MotifFonts, FontSelection) {
    let named = title.information_box.font;
    if let Some(selection) = named {
        let loaded = usize::try_from(selection.font)
            .ok()
            .and_then(|index| motif_fonts.get(index))
            .is_some_and(Option::is_some);
        if loaded {
            return (motif_fonts.clone(), selection);
        }
    }
    let mut fonts: MotifFonts = Default::default();
    fonts[0] = Some(medium.cloned().unwrap_or_else(|| built_in_font(STAND_IN_HEIGHT)));
    let selection = FontSelection {
        font: 0,
        bank: FIRST_BANK,
        alignment: named.map_or(TextAlignment::Left, |selection| selection.alignment),
        tint: named.map_or(Tint::NONE, |selection| selection.tint),
    };
    (fonts, selection)
}

/// A font's first bank, the one its letters are drawn in as made.
const FIRST_BANK: i32 = 0;

/// A message's lines keep this share of their letters' height between them (a quarter), so a
/// paragraph in large letters reads as one and its lines don't touch.
const LINE_GAP_DIVISOR: u32 = 4;

/// The room between two lines of a message whose letters are `height` pixels tall.
pub(crate) fn program_line_gap(height: u32) -> u32 {
    height / LINE_GAP_DIVISOR
}

/// The font the program's own messages are written with (`prompt_box_view.rs`): the bundled
/// TrueType one, `height` pixels tall with [`program_line_gap`] between its lines, aligned left
/// and never tinted. Not the content's fonts,
/// which may lack letters a message has, align to the right where a message's texts start at its
/// left, or be bitmaps too small to read on a phone: a message the player must read to play is
/// always drawn whole, and large.
pub(crate) fn program_text_font(height: u32) -> (MotifFonts, FontSelection) {
    let mut fonts: MotifFonts = Default::default();
    let font = match built_in_font(height).as_ref() {
        MugenFont::TrueType(font) => MugenFont::TrueType(TrueTypeFont {
            spacing: IVec2::new(font.spacing.x, program_line_gap(height) as i32),
            ..font.clone()
        }),
        bitmap => bitmap.clone(),
    };
    fonts[0] = Some(Arc::new(font));
    let selection = FontSelection {
        font: 0,
        bank: 0,
        alignment: TextAlignment::Left,
        tint: Tint::NONE,
    };
    (fonts, selection)
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    const FONT_HEIGHT: u32 = 6;

    fn title(information_box: &str) -> TitleScreenDefinition {
        TitleScreenDefinition::from_text(&TextFile::parse(&format!("[Title Info]\n{information_box}")), "en")
    }

    #[test]
    fn the_motifs_font_writes_in_its_bank_and_colour() {
        let mut motif_fonts: MotifFonts = Default::default();
        motif_fonts[3] = Some(built_in_font(FONT_HEIGHT));
        let (_, selection) =
            information_text_font(&title("[Infobox]\ntext.font = 3,2,1,255,128,0\n"), &motif_fonts, None);
        assert_eq!((selection.font, selection.bank), (3, 2));
        assert_eq!(selection.tint, Tint::new(255, 128, 0));
        let (_, plain) = information_text_font(&title("[Infobox]\ntext.font = 3,0,1\n"), &motif_fonts, None);
        assert_eq!(plain.tint, Tint::NONE, "no colour written");
    }

    #[test]
    fn without_the_motifs_font_the_medium_font_writes_in_its_first_bank() {
        let medium = built_in_font(FONT_HEIGHT);
        let (fonts, selection) = information_text_font(
            &title("[Infobox]\ntext.font = 6,3,-1,100,100,100\n"),
            &Default::default(),
            Some(&medium),
        );
        assert!(Arc::ptr_eq(fonts[0].as_ref().expect("a font"), &medium));
        assert_eq!((selection.font, selection.bank), (0, FIRST_BANK));
        assert_eq!(selection.alignment, TextAlignment::Right, "the written alignment");
        assert_eq!(selection.tint, Tint::new(100, 100, 100), "and colour");
        let (_, unnamed) = information_text_font(&title(""), &Default::default(), Some(&medium));
        assert_eq!(
            (unnamed.bank, unnamed.alignment, unnamed.tint),
            (FIRST_BANK, TextAlignment::Left, Tint::NONE)
        );
    }
}
