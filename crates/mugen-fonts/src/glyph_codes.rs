//! [`GlyphCodes`]: a set of a font's character codes.

use crate::wrap::LINE_BREAK;

/// Character codes 1 to 127, one bit each: the glyphs a colour bank draws in their own sprite's
/// palette rather than its own, or the letters a text is written with. A plain value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct GlyphCodes {
    bits: u128,
}

impl GlyphCodes {
    /// No character.
    pub const NONE: Self = Self { bits: 0 };
    /// Every character a font can have a glyph for.
    pub const ALL: Self = Self { bits: u128::MAX };

    /// The letters that write `text`, a tab written as spaces. A line break, which only parts lines,
    /// isn't among them, so a text wrapped onto more lines has no others. Nor is a character no
    /// bitmap font can have a glyph for.
    pub fn of_text(text: &str) -> Self {
        let mut codes = Self::NONE;
        for character in text.chars().filter(|&character| character != LINE_BREAK) {
            let written = if character == '\t' { ' ' } else { character };
            if let Ok(code) = u8::try_from(written) {
                codes.insert(code);
            }
        }
        codes
    }

    /// Adds character code `code`, one a font can have a glyph for.
    pub(crate) fn insert(&mut self, code: u8) {
        if u32::from(code) < u128::BITS {
            self.bits |= 1 << code;
        }
    }

    pub fn contains(self, character: char) -> bool {
        u32::from(character) < u128::BITS && self.bits & (1 << u32::from(character)) != 0
    }

    /// Whether every character of `others` is among these.
    pub fn contains_all(self, others: Self) -> bool {
        self.bits & others.bits == others.bits
    }

    /// These and `others`.
    pub fn and(self, others: Self) -> Self {
        Self {
            bits: self.bits | others.bits,
        }
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_the_codes_put_in_and_no_others() {
        let mut codes = GlyphCodes::NONE;
        assert!(codes.is_empty());
        codes.insert(b'A');
        codes.insert(127);
        assert!(codes.contains('A') && codes.contains('\u{7f}'));
        assert!(!codes.contains('B') && !codes.contains('é') && !codes.contains('\u{3042}'));
        assert!(!codes.is_empty());
    }

    #[test]
    fn a_texts_letters_are_those_it_is_written_with() {
        let codes = GlyphCodes::of_text("No\té");
        for character in ['N', 'o', ' '] {
            assert!(codes.contains(character), "{character:?}");
        }
        assert!(!codes.contains('\t') && !codes.contains('Y') && !codes.contains('é'));
        assert!(codes.contains_all(GlyphCodes::of_text("o N")));
        assert_eq!(GlyphCodes::of_text("N\no"), GlyphCodes::of_text("No"), "on two lines");
        assert!(!codes.contains_all(GlyphCodes::of_text("Yes")));
        assert!(codes
            .and(GlyphCodes::of_text("Yes"))
            .contains_all(GlyphCodes::of_text("Yes No")));
        assert!(GlyphCodes::ALL.contains_all(codes) && !codes.contains_all(GlyphCodes::ALL));
    }
}
