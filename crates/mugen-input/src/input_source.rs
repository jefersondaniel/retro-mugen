//! [`InputSource`]: a key or a pad input, whichever a player pressed.

use crate::{KeyCode, PadInput};

/// A key or something on a pad: what a player can bind a button to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InputSource {
    Key(KeyCode),
    Pad(PadInput),
}

impl InputSource {
    /// The key's or pad input's name.
    pub const fn name(self) -> &'static str {
        match self {
            InputSource::Key(key) => key.name(),
            InputSource::Pad(input) => input.name(),
        }
    }

    /// What the key config screen shows for it: the key's or pad input's label.
    pub fn label(self) -> &'static str {
        match self {
            InputSource::Key(key) => key.label(),
            InputSource::Pad(input) => input.label(),
        }
    }
}
