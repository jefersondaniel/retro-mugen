//! The id that names a sound in a bank.

use mugen_text::{FromValue, ValueList};

/// A sound in a bank, as written in M.U.G.E.N files: `cursor.move.snd = 100,0`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SoundId {
    pub group: i32,
    pub number: i32,
}

impl SoundId {
    pub const fn new(group: i32, number: i32) -> Self {
        Self { group, number }
    }
}

/// `group, number`. A missing number reads as 0.
impl FromValue for SoundId {
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        Some(SoundId::new(list.integer(0)?, list.integer(1).unwrap_or(0)))
    }
}
