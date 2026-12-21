//! Why loading stopped.

use std::fmt;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LoadError {
    /// A file that must be there was found at none of its search paths.
    Missing { what: String, candidates: Vec<String> },
    /// A file that must be there is not valid.
    Broken { path: String, reason: String },
    /// The host could not fetch a file, so whether it exists is unknown.
    /// Never treated as "missing": that could quietly load another file.
    FetchFailed { path: String, reason: String },
    /// What a fight needs at once takes more memory than it has.
    TooLarge { what: String, bytes: u64, allowance: u64 },
    /// The host can't work in the background, where what a fight needs of its characters is
    /// worked out. The game doesn't do that work in a worker's place, so no fight starts on
    /// such a host.
    NoBackgroundWork { reason: String },
    /// A background worker failed at what a fight needs worked out of one of its characters.
    BackgroundWorkFailed { reason: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Missing { what, candidates } if candidates.is_empty() => {
                write!(formatter, "{what} is not named")
            }
            LoadError::Missing { what, candidates } => {
                write!(formatter, "{what} is missing; looked for {}", candidates.join(", "))
            }
            LoadError::Broken { path, reason } => write!(formatter, "{path}: {reason}"),
            LoadError::FetchFailed { path, reason } => write!(formatter, "{path} could not be fetched: {reason}"),
            LoadError::TooLarge { what, bytes, allowance } => {
                formatter.write_str(&LoadError::describe_too_large(what, *bytes, *allowance))
            }
            LoadError::NoBackgroundWork { reason } => write!(
                formatter,
                "this device or browser is not supported: fights need work done in the background, and {reason}"
            ),
            LoadError::BackgroundWorkFailed { reason } => write!(
                formatter,
                "what the fight needs worked out of a character failed in the background: {reason}"
            ),
        }
    }
}

impl std::error::Error for LoadError {}
