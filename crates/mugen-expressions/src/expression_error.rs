//! [`ExpressionError`]: why an expression can't load.

use std::fmt;

/// An expression that can't be read when the character loads, which leaves out whatever it was
/// written in. Nothing about a name waits until the fight.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExpressionError {
    pub message: String,
    /// Where in the expression's text, in bytes.
    pub position: usize,
}

impl fmt::Display for ExpressionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (at byte {})", self.message, self.position)
    }
}

impl std::error::Error for ExpressionError {}
