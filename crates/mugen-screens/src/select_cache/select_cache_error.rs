//! [`SelectCacheError`]: why a select cache isn't used, or can't be written.

use std::fmt;

use mugen_sprites::{SpriteError, SpriteId};

/// Why a select cache isn't used. Each case leaves the game as it is without one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SelectCacheError {
    /// The file doesn't start with a select cache's text and a NUL byte.
    NotASelectCache,
    /// A version this game doesn't read: written by a newer tool, or by an earlier build whose
    /// files hold less or mean it otherwise.
    UnknownVersion(i32),
    /// A line of the text can't be read, as said.
    Unreadable(String),
    /// Its sprite file can't be read.
    Sprites(SpriteError),
    /// It was made from another `select.def`: one changed since.
    SelectFileChanged,
    /// It was made for another `mugen.cfg` language than the game's.
    OtherLanguage { cache: String, game: String },
    /// It was made for a motif whose portraits don't name this sprite, which the game's do.
    OtherPortraits(SpriteId),
    /// What was given can't be written, as said.
    Unwritable(String),
}

impl fmt::Display for SelectCacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotASelectCache => write!(formatter, "it isn't a select cache"),
            Self::UnknownVersion(version) => write!(formatter, "its version, {version}, isn't the one this game reads"),
            Self::Unreadable(reason) => write!(formatter, "it can't be read: {reason}"),
            Self::Sprites(error) => write!(formatter, "its portraits can't be read: {error}"),
            Self::SelectFileChanged => write!(formatter, "select.def has changed since it was made"),
            Self::OtherLanguage { cache, game } => {
                write!(
                    formatter,
                    "it was made for language \"{cache}\", and the game reads \"{game}\""
                )
            }
            Self::OtherPortraits(sprite) => write!(
                formatter,
                "it was made without sprite {},{}, which a portrait of the motif shows",
                sprite.group, sprite.image
            ),
            Self::Unwritable(reason) => write!(formatter, "it can't be written: {reason}"),
        }
    }
}

impl std::error::Error for SelectCacheError {}
