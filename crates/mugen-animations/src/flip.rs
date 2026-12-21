//! [`Flip`]: whether an image is mirrored.

use mugen_text::FromValue;

/// Whether an image is mirrored.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Flip {
    pub horizontal: bool,
    pub vertical: bool,
}

impl Flip {
    /// Mirrors this flip by another one, as when an element flip is applied
    /// on top of its owner's flip.
    pub fn combined(self, other: Flip) -> Flip {
        Flip {
            horizontal: self.horizontal != other.horizontal,
            vertical: self.vertical != other.vertical,
        }
    }
}

/// `H`, `V`, `HV` or `VH`, ignoring case. Any other text is no flip.
impl FromValue for Flip {
    fn from_value(value: &str) -> Option<Self> {
        Some(Self {
            horizontal: value.contains(['H', 'h']),
            vertical: value.contains(['V', 'v']),
        })
    }
}
