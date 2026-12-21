//! [`MissingFile`]: a file reported missing once, by the cache, for whoever
//! tells the player about loading problems.

use std::fmt;

/// A missing file that nothing has reported yet.
///
/// The host reports a file it doesn't find for a [`Necessity::Required`]
/// request itself. A search's places are [`Necessity::Optional`]: the host
/// keeps quiet, and the search says what it found once it ends, through
/// [`FileCache::report_left_out`] when it goes on without the file. A
/// required request that meets a miss nobody reported yet makes the cache
/// report it too.
///
/// [`Necessity::Required`]: crate::Necessity::Required
/// [`Necessity::Optional`]: crate::Necessity::Optional
/// [`FileCache::report_left_out`]: crate::FileCache::report_left_out
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MissingFile {
    /// A search found its file at none of its places, and loading goes on
    /// without it.
    LeftOut {
        /// What the file is, as the search names it: "the fight screen's sounds".
        what: String,
        /// Every place looked in, in order.
        looked_for: Vec<String>,
    },
    /// A search found its file, but not a file that one needs, so it goes on
    /// without it: a font whose sprite file is missing.
    NeedsMissing {
        /// What was left out: "the font label.def".
        what: String,
        /// The file it needs that is missing: "the sprite file of the font label.sff".
        missing: String,
        /// Every path read or looked for, in order, the found files and the ones
        /// they need.
        looked_for: Vec<String>,
    },
    /// A file needed at one path is not there.
    Required { path: String },
}

impl fmt::Display for MissingFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MissingFile::LeftOut { what, looked_for } => write!(
                formatter,
                "{what} is missing, so it is left out; looked for {}",
                looked_for.join(", ")
            ),
            MissingFile::NeedsMissing {
                what,
                missing,
                looked_for,
            } => write!(
                formatter,
                "{what} is left out, as {missing} is missing; looked for {}",
                looked_for.join(", ")
            ),
            MissingFile::Required { path } => write!(formatter, "{path} is missing"),
        }
    }
}
