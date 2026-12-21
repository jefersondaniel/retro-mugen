//! An opaque red, green, blue colour.

use mugen_text::{FromValue, ValueList};

/// An opaque colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const BLACK: Color = Color::new(0, 0, 0);
    pub const WHITE: Color = Color::new(u8::MAX, u8::MAX, u8::MAX);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

/// `red, green, blue`, each 0 to 255. Missing or out-of-range components
/// read as 0 or are clamped, so any value gives a colour.
impl FromValue for Color {
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        let channel = |index: usize| list.integer(index).unwrap_or(0).clamp(0, u8::MAX as i32) as u8;
        Some(Color::new(channel(0), channel(1), channel(2)))
    }
}
