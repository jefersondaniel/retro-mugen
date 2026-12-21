//! [`FontError`]: why a font could not be read.

use std::fmt;

use mugen_sprites::SpriteError;
use mugen_text::ValueError;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FontError {
    NotAFont,
    Truncated,
    MissingSection(&'static str),
    /// A required key of the font's text is missing or unreadable.
    Value(ValueError),
    Unsupported(&'static str),
    Sprites(SpriteError),
}

impl fmt::Display for FontError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::NotAFont => write!(formatter, "not a M.U.G.E.N font"),
            FontError::Truncated => write!(formatter, "the font file ends early"),
            FontError::MissingSection(section) => write!(formatter, "the font has no [{section}] section"),
            FontError::Value(error) => write!(formatter, "font: {error}"),
            FontError::Unsupported(what) => write!(formatter, "unsupported font: {what}"),
            FontError::Sprites(error) => write!(formatter, "font sprites: {error}"),
        }
    }
}

impl std::error::Error for FontError {}

impl From<SpriteError> for FontError {
    fn from(error: SpriteError) -> Self {
        FontError::Sprites(error)
    }
}

impl From<ValueError> for FontError {
    fn from(error: ValueError) -> Self {
        FontError::Value(error)
    }
}
