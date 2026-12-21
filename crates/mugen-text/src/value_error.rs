//! The error for a required value that is missing or unreadable.

use std::fmt;

use crate::SourceLocation;

/// A required key that is missing or whose value can't be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ValueError {
    pub section: String,
    pub key: String,
    /// Where the section starts.
    pub location: SourceLocation,
}

impl fmt::Display for ValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "line {}: [{}] {} is missing or invalid",
            self.location.line, self.section, self.key
        )
    }
}

impl std::error::Error for ValueError {}
