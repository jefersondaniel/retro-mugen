//! [`ClearColorParts`]: the three numbers of a background's `bgclearcolor` or a storyboard
//! scene's `clearcolor`, and the colour they clear to.

use mugen_sprites::Color;
use mugen_text::ValueList;

/// The red that clears nothing, as the documentation writes it. Any red below 0 clears nothing
/// too. Follows Ikemen-GO.
pub const NO_CLEAR_RED: i32 = -1;

/// The bits of a part that make its byte of the colour: the bits above it are dropped.
const BYTE_MASK: i32 = 0xff;

/// Red, green and blue as written, before they are turned into a colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClearColorParts(pub [i32; 3]);

impl ClearColorParts {
    /// What the parts are before anything is written: a red that clears nothing, and the green
    /// and blue that a red alone keeps.
    pub const UNWRITTEN: Self = Self([NO_CLEAR_RED, 0, 0]);

    /// Writes over the parts the numbers `value` starts with, keeping the others
    /// ([`ValueList::scan_integers`]): `100,,7` over `10,20,30` gives `100,20,7`.
    pub fn read(&mut self, value: ValueList) {
        value.scan_integers(&mut self.0);
    }

    /// The colour the screen is cleared to, or `None` when it is not cleared: a red below 0
    /// clears nothing. Each part keeps only its own byte, so 256 is 0 and -1 is 255, and no
    /// part spills into another. Follows Ikemen-GO.
    pub fn color(self) -> Option<Color> {
        let [red, green, blue] = self.0;
        if red < 0 {
            return None;
        }
        let byte = |part: i32| (part & BYTE_MASK) as u8;
        Some(Color::new(byte(red), byte(green), byte(blue)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_red_below_zero_clears_nothing() {
        assert_eq!(ClearColorParts::UNWRITTEN.color(), None);
        assert_eq!(ClearColorParts([NO_CLEAR_RED, 10, 20]).color(), None);
        assert_eq!(
            ClearColorParts([-2, 10, 20]).color(),
            None,
            "not only the documented -1"
        );
        assert_eq!(ClearColorParts([i32::MIN, 0, 0]).color(), None);
        assert_eq!(ClearColorParts([0, 10, 20]).color(), Some(Color::new(0, 10, 20)));
    }

    #[test]
    fn each_part_keeps_only_its_own_byte() {
        assert_eq!(
            ClearColorParts([256, 257, 511]).color(),
            Some(Color::new(0, 1, 255)),
            "the bits above a byte are dropped"
        );
        assert_eq!(
            ClearColorParts([5, -1, -256]).color(),
            Some(Color::new(5, 255, 0)),
            "a negative green or blue is its own low byte, and leaves red alone"
        );
        assert_eq!(
            ClearColorParts([255, 255, 255]).color(),
            Some(Color::new(255, 255, 255))
        );
    }

    #[test]
    fn reading_keeps_the_parts_it_doesnt_write() {
        let mut parts = ClearColorParts([10, 20, 30]);
        parts.read(ValueList::new("100,,7"));
        assert_eq!(parts, ClearColorParts([100, 20, 7]));
        let mut parts = ClearColorParts::UNWRITTEN;
        parts.read(ValueList::new("7,,9"));
        assert_eq!(parts.color(), Some(Color::new(7, 0, 9)));
    }
}
