//! [`BackgroundLayer`]: when an element is drawn, from `layerno`.

use mugen_text::FromValue;

/// When an element is drawn: `layerno`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BackgroundLayer {
    /// `0`: behind the screen's other content.
    #[default]
    Back,
    /// `1`: in front of it.
    Front,
    /// Any other number: never drawn.
    Hidden,
}

impl FromValue for BackgroundLayer {
    fn from_value(value: &str) -> Option<Self> {
        Some(match i32::from_value(value)? {
            0 => Self::Back,
            1 => Self::Front,
            _ => Self::Hidden,
        })
    }
}
