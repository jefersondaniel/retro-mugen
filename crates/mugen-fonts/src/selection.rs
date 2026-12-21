//! [`FontSelection`]: which font, colour bank, alignment and tint a motif
//! key draws text with.

use mugen_text::{FromValue, ValueList};

/// A tint channel that leaves colours unchanged: channels are multiplied
/// by `value / 256`.
pub const FULL_INTENSITY: u16 = 256;

/// The `font` number of a selection that draws nothing.
const NO_FONT: i32 = -1;

/// The most an 8-bit colour channel holds. Follows Ikemen-GO, which multiplies a text's colours
/// by each written channel over this: a channel of this value leaves colours as they are.
const FULL_8_BIT_CHANNEL: i32 = 255;

/// Where each part of a font selection is in its value: `font, bank, align, red, green, blue`.
const FONT_PART: usize = 0;
const BANK_PART: usize = 1;
const ALIGNMENT_PART: usize = 2;
const RED_PART: usize = 3;
const GREEN_PART: usize = 4;
const BLUE_PART: usize = 5;

/// Where text sits relative to its position.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlignment {
    /// `1`: text starts at the position.
    Left,
    /// `0`: text is centred on the position.
    #[default]
    Center,
    /// `-1`: text ends at the position.
    Right,
}

impl TextAlignment {
    /// The alignment a written number gives. Follows Ikemen-GO: 0 centres, any negative number
    /// aligns right and any positive one left.
    pub fn from_number(number: i32) -> Self {
        match number.cmp(&0) {
            std::cmp::Ordering::Less => TextAlignment::Right,
            std::cmp::Ordering::Equal => TextAlignment::Center,
            std::cmp::Ordering::Greater => TextAlignment::Left,
        }
    }
}

/// The colour values after a font selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tint {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
}

impl Tint {
    pub const NONE: Tint = Tint {
        red: FULL_INTENSITY,
        green: FULL_INTENSITY,
        blue: FULL_INTENSITY,
    };

    /// A tint as a motif writes it. Follows Ikemen-GO: each channel multiplies colours by its
    /// value over 255, which is kept here over 256 cut toward zero, as Ikemen-GO keeps it. So a
    /// channel below 255 is kept as written, 255 leaves colours as they are, and a channel above
    /// brightens them. 256, the neutral value the documentation gives and every channel's
    /// default, stays neutral. A channel below 0 leaves the colours as they are, every channel
    /// of them, as Ikemen-GO tints a text only when all three channels are 0 or more.
    pub fn new(red: i32, green: i32, blue: i32) -> Self {
        if red < 0 || green < 0 || blue < 0 {
            return Tint::NONE;
        }
        Tint {
            red: kept_channel(red),
            green: kept_channel(green),
            blue: kept_channel(blue),
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Tint::NONE
    }
}

impl Default for Tint {
    fn default() -> Self {
        Tint::NONE
    }
}

/// A written channel of 0 or more as [`Tint`] keeps it: its multiplier over 256, at most what a
/// channel holds.
fn kept_channel(written: i32) -> u16 {
    if written == i32::from(FULL_INTENSITY) {
        return FULL_INTENSITY;
    }
    let kept = i64::from(written) * i64::from(FULL_INTENSITY) / i64::from(FULL_8_BIT_CHANNEL);
    u16::try_from(kept).unwrap_or(u16::MAX)
}

/// A font choice in a motif key: `font, bank, align [, red, green, blue]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FontSelection {
    /// The `fontN` number in the motif's `[Files]`. `-1` is no font.
    pub font: i32,
    pub bank: i32,
    pub alignment: TextAlignment,
    pub tint: Tint,
}

impl Default for FontSelection {
    fn default() -> Self {
        Self {
            font: NO_FONT,
            bank: 0,
            alignment: TextAlignment::Center,
            tint: Tint::NONE,
        }
    }
}

impl FromValue for FontSelection {
    /// Missing parts keep their defaults. Follows Ikemen-GO: a text is tinted only when its red,
    /// green and blue are all written, none below 0, so a colour written in part is no tint.
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        let default = Self::default();
        let tint = match [RED_PART, GREEN_PART, BLUE_PART].map(|index| list.integer(index)) {
            [Some(red), Some(green), Some(blue)] => Tint::new(red, green, blue),
            _ => default.tint,
        };
        Some(Self {
            font: list.integer(FONT_PART).unwrap_or(default.font),
            bank: list.integer(BANK_PART).unwrap_or(default.bank),
            alignment: list
                .integer(ALIGNMENT_PART)
                .map_or(default.alignment, TextAlignment::from_number),
            tint,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_font_selection_with_tint() {
        let selection = FontSelection::from_value("4,5,0, 224,240,240").unwrap();
        assert_eq!(selection.font, 4);
        assert_eq!(selection.bank, 5);
        assert_eq!(selection.alignment, TextAlignment::Center);
        assert_eq!(
            selection.tint,
            Tint {
                red: 224,
                green: 240,
                blue: 240
            }
        );
        let selection = FontSelection::from_value("1,0,1").unwrap();
        assert_eq!(selection.alignment, TextAlignment::Left);
        assert!(selection.tint.is_none());
        assert!(
            FontSelection::from_value("1,0,1, 255,256,255").unwrap().tint.is_none(),
            "255 and 256 leave colours as they are"
        );
    }

    #[test]
    fn a_channel_scales_colours_over_255() {
        assert!(Tint::new(255, 256, 255).is_none());
        assert_eq!(
            Tint::new(0, 128, 254),
            Tint {
                red: 0,
                green: 128,
                blue: 254
            },
            "kept as written below 255"
        );
        assert_eq!(
            Tint::new(300, 510, 256),
            Tint {
                red: 301,
                green: 512,
                blue: FULL_INTENSITY
            },
            "above 255 it brightens"
        );
        assert_eq!(Tint::new(i32::MAX, 0, 0).red, u16::MAX);
        assert!(
            Tint::new(-1, 0, 0).is_none(),
            "a channel below 0 leaves every channel as it is"
        );
    }

    #[test]
    fn any_negative_number_aligns_right_and_any_positive_one_left() {
        assert_eq!(TextAlignment::from_number(0), TextAlignment::Center);
        assert_eq!(TextAlignment::from_number(1), TextAlignment::Left);
        assert_eq!(TextAlignment::from_number(7), TextAlignment::Left);
        assert_eq!(TextAlignment::from_number(-1), TextAlignment::Right);
        assert_eq!(TextAlignment::from_number(-3), TextAlignment::Right);
    }

    #[test]
    fn only_a_colour_written_whole_tints() {
        let tint = |value: &str| FontSelection::from_value(value).unwrap().tint;
        assert_eq!(tint("1,0,1, 255"), Tint::NONE, "red alone");
        assert_eq!(tint("1,0,1, 255,128"), Tint::NONE, "red and green");
        assert_eq!(
            tint("1,0,1, 255,128,0"),
            Tint {
                red: FULL_INTENSITY,
                green: 128,
                blue: 0
            },
            "all three"
        );
        assert_eq!(tint("1,0,1, 255,-1,0"), Tint::NONE, "a negative channel");
        assert_eq!(
            tint("1,0,1, 255,128,0, 128"),
            tint("1,0,1, 255,128,0"),
            "an alpha after them"
        );
    }
}
