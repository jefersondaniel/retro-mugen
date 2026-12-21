//! [`StateError`]: why something of a character's states can't be read.

use std::fmt;

/// Why a controller or a `[Statedef]`'s parameter can't be read, which leaves that one thing out
/// of the character (see [`StatesBuilder::problems`](crate::StatesBuilder::problems)), or why its
/// states can't be compiled at all, which stops it from loading.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StateError {
    /// The section, as written.
    pub section: String,
    pub message: String,
}

impl fmt::Display for StateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "[{}]: {}", self.section, self.message)
    }
}

impl std::error::Error for StateError {}
