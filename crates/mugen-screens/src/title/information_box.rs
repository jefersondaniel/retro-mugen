//! What the box F1 opens on the title says: [`InformationBoxDefinition`], read from `[Infobox]`
//! and `[Infobox Text]`. Whether it shows is the running title's
//! ([`TitleScreenState::shows_information_box`](crate::TitleScreenState::shows_information_box)).

use mugen_fonts::FontSelection;
use mugen_text::{TextFile, ValueSource};

/// The font the line along the title's bottom is written with, whatever the motif: the smallest
/// of the program's own bitmap fonts, the one the stock motif lists first. The line is the
/// program's, not the motif's, so no motif key sets it; Ikemen-GO writes its own with a font of
/// its own too.
pub const FOOTER_FONT_PATH: &str = "font/f-4x6.def";

/// `[Infobox]` and `[Infobox Text]`, or their `[<language>.…]` sections.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InformationBoxDefinition {
    /// `text.font`, which the box's texts are written with, in its colour. Without it, or when
    /// the motif lacks that font, the host writes with a font of the program's own (its
    /// `information_text_font`).
    pub font: Option<FontSelection>,
    /// `[Infobox Text]`'s lines, each as written and ending in a line break: none has a meaning of
    /// its own, a line that is only `_` included. Follows Ikemen-GO. `None` without the section:
    /// the box shows only what powers the game.
    pub text: Option<String>,
}

impl InformationBoxDefinition {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let font = text
            .localized_section("Infobox", language)
            .and_then(|section| section.get::<FontSelection>("text.font"));
        let text = text.localized_section("Infobox Text", language).map(|section| {
            let mut written = String::new();
            for line in section.lines() {
                written.push_str(&line.text);
                written.push('\n');
            }
            written
        });
        Self { font, text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_reads_its_font_and_lines_in_the_language() {
        let text = TextFile::parse(
            "[Infobox]\ntext.font = 3,0,1\n[Infobox Text]\nFirst line.\n_\nThird = line.\n\
             [ja.Infobox Text]\nJapanese.\n",
        );
        let english = InformationBoxDefinition::from_text(&text, "en");
        assert_eq!(english.font.map(|font| (font.font, font.bank)), Some((3, 0)));
        assert_eq!(
            english.text.as_deref(),
            Some("First line.\n_\nThird = line.\n"),
            "each line as written, `_` too"
        );
        let japanese = InformationBoxDefinition::from_text(&text, "ja");
        assert_eq!(japanese.text.as_deref(), Some("Japanese.\n"));
        assert_eq!(japanese.font, english.font, "without its own, the base section");
        assert_eq!(
            InformationBoxDefinition::from_text(&TextFile::default(), "en"),
            InformationBoxDefinition::default()
        );
    }
}
