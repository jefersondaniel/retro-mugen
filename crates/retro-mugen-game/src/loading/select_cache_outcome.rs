//! [`SelectCacheOutcome`]: whether a versus session's select and versus screens load from the
//! motif's select cache.

use std::sync::Arc;

use mugen_screens::SelectCache;

/// What came of the select cache the motif names. Without it, or when it is ignored, the game
/// works the same, only reading each character from its own files.
#[derive(Clone, Debug)]
pub enum SelectCacheOutcome {
    /// The motif names none.
    NotNamed,
    /// It is used for every character of `select.def` it holds.
    Used {
        path: String,
        cache: Arc<SelectCache>,
        /// The characters of `select.def` it doesn't hold, such as ones added after it was made:
        /// they are read from their own files.
        characters_read_directly: usize,
    },
    /// It is ignored as a whole, for `reason`.
    Ignored { path: String, reason: String },
}

impl SelectCacheOutcome {
    /// The cache, when it is used.
    pub fn cache(&self) -> Option<&Arc<SelectCache>> {
        match self {
            Self::Used { cache, .. } => Some(cache),
            Self::NotNamed | Self::Ignored { .. } => None,
        }
    }

    /// What to tell of it, once: nothing when it is used for every character, or not named.
    pub fn message(&self) -> Option<String> {
        match self {
            Self::NotNamed
            | Self::Used {
                characters_read_directly: 0,
                ..
            } => None,
            Self::Used {
                path,
                characters_read_directly,
                ..
            } => Some(format!(
                "{characters_read_directly} of select.def's characters aren't in the select cache {path}, \
                 such as ones added after it was made: they are read from their own files, as without it"
            )),
            Self::Ignored { path, reason } => Some(format!(
                "the select cache {path} is ignored, as {reason}. The game works the same without it: \
                 select and versus read each character from its own files, which only takes longer"
            )),
        }
    }
}
