//! The text the program writes with a font of its own, which content can't name: here the bundled
//! TrueType font, which takes the same share of a motif of any width.

use std::sync::Arc;

use mugen_elements::{ElementDefinition, ElementType};
use mugen_fonts::{Font as MugenFont, FontSelection, TextAlignment, Tint, TrueTypeFile, TrueTypeFont};
use mugen_geometry::{IVec2, Size};

use crate::views::text::MotifFonts;

/// How tall the program's own text is, in pixels of a motif 320 wide: our own choice.
const BUILT_IN_TEXT_HEIGHT: u32 = 10;
/// The width the program's own drawing is measured against here: its text's height, and the boxes
/// it draws around it.
pub(crate) const BUILT_IN_WIDTH: u32 = 320;

/// The fonts built-in text is written with, in a motif `motif_width` wide: the bundled one, as the
/// first. It names no file, so nothing is told of a file missing: the host's font is chosen.
pub(crate) fn built_in_fonts(motif_width: u32) -> MotifFonts {
    let height = BUILT_IN_TEXT_HEIGHT * motif_width.max(1) / BUILT_IN_WIDTH;
    let mut fonts: MotifFonts = Default::default();
    fonts[0] = Some(built_in_font(height));
    fonts
}

/// The bundled font, `height` pixels tall. It names no file.
pub(crate) fn built_in_font(height: u32) -> Arc<MugenFont> {
    Arc::new(MugenFont::TrueType(TrueTypeFont {
        size: Size::new(height, height),
        spacing: IVec2::ZERO,
        offset: IVec2::ZERO,
        smooth: true,
        file: TrueTypeFile::HostFont,
    }))
}

/// `text` in the first of [`built_in_fonts`], aligned and tinted.
pub(crate) fn built_in_text(text: &str, alignment: TextAlignment, tint: Tint) -> ElementDefinition {
    ElementDefinition {
        element_type: ElementType::Text {
            font: FontSelection {
                font: 0,
                bank: 0,
                alignment,
                tint,
            },
            text: text.to_string(),
        },
        ..ElementDefinition::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_text_names_no_file_and_is_as_tall_for_the_motif() {
        let fonts = built_in_fonts(640);
        let Some(MugenFont::TrueType(font)) = fonts[0].as_deref() else {
            panic!("{:?}", fonts[0]);
        };
        assert_eq!(font.file, TrueTypeFile::HostFont, "no file is missing");
        // 10 pixels in a motif 320 wide: 20 in one 640 wide.
        assert_eq!(font.size, Size::new(20, 20));
        assert!(fonts[1..].iter().all(Option::is_none));
    }
}
