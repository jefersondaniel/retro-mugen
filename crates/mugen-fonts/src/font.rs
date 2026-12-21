//! [`Font`]: a loaded font of either kind, and [`FontReference`], how a file
//! names one.

use mugen_text::{TextSection, ValueSource};

use crate::{FontFile, TrueTypeFont, FONT_COUNT};

/// A loaded font: bitmap (FNT v1, or FNT v2 with an SFF file) or TrueType.
#[derive(Clone, PartialEq, Debug)]
pub enum Font {
    Bitmap(FontFile),
    TrueType(TrueTypeFont),
}

impl Font {
    /// How tall its letters are, in font pixels: what places a text written by its top.
    pub fn height(&self) -> u32 {
        match self {
            Font::Bitmap(font) => font.size.height,
            Font::TrueType(font) => font.size.height,
        }
    }

    /// The room from one line's position to the next's, in font pixels.
    pub fn line_height(&self) -> f32 {
        let (height, spacing) = match self {
            Font::Bitmap(font) => (font.size.height, font.spacing.y),
            Font::TrueType(font) => (font.size.height, font.spacing.y),
        };
        height as f32 + spacing as f32
    }
}

/// `fontN` in a file's `[Files]` (or a storyboard's `[SceneDef]`), with its
/// `fontN.height`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FontReference {
    /// The file as written.
    pub file: String,
    /// The height a TrueType font opens at instead of its own. A bitmap font
    /// ignores it.
    pub height: Option<u32>,
}

impl FontReference {
    /// `font0` to `font9` of `section`, with their heights. Blank names are absent.
    pub fn read_all(section: &TextSection) -> [Option<FontReference>; FONT_COUNT] {
        std::array::from_fn(|number| {
            let key = format!("font{number}");
            Some(FontReference {
                file: section.text(&key)?.to_string(),
                height: section
                    .get::<i32>(&format!("{key}.height"))
                    .and_then(|height| u32::try_from(height).ok())
                    .filter(|height| *height > 0),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    #[test]
    fn reads_font_names_and_heights() {
        let text = TextFile::parse("[Files]\nfont1 = f-4x6.fnt\nfont5 = arial.def\nfont5.height = 22\nfont6 = a.def\nfont6.height = -3\nfont7 =\n");
        let fonts = FontReference::read_all(text.section("Files").unwrap());
        assert_eq!(
            fonts[1],
            Some(FontReference {
                file: "f-4x6.fnt".to_string(),
                height: None
            })
        );
        assert_eq!(fonts[5].as_ref().and_then(|font| font.height), Some(22));
        assert_eq!(
            fonts[6].as_ref().and_then(|font| font.height),
            None,
            "a height must be positive"
        );
        assert_eq!(fonts[7], None, "a blank name is no font");
        assert_eq!(fonts[0], None);
    }
}
