//! [`GlyphCodes`]: a set of a font's character codes.

/// Character codes 1 to 127, one bit each: for a colour bank, the glyphs it draws in their own
/// sprite's palette rather than its own. A plain value, worked out when the font is read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct GlyphCodes {
    bits: u128,
}

impl GlyphCodes {
    /// No character.
    pub const NONE: Self = Self { bits: 0 };

    /// Adds character code `code`, one a font can have a glyph for.
    pub(crate) fn insert(&mut self, code: u8) {
        if u32::from(code) < u128::BITS {
            self.bits |= 1 << code;
        }
    }

    pub fn contains(self, character: char) -> bool {
        u32::from(character) < u128::BITS && self.bits & (1 << u32::from(character)) != 0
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
}
