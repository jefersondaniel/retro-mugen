//! Why a sprite file or one of its sprites can't be read.

use std::fmt;

use crate::SpriteId;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SpriteError {
    NotASpriteFile,
    UnsupportedVersion(u8),
    Truncated,
    MissingSprite(SpriteId),
    UnsupportedFormat(&'static str),
    Corrupt(&'static str),
    /// The sprite file is at none of the places it was looked for.
    FileMissing,
    /// A sprite file can't be written with what was given.
    Unwritable(&'static str),
}

impl fmt::Display for SpriteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpriteError::NotASpriteFile => write!(formatter, "not a M.U.G.E.N sprite file"),
            SpriteError::UnsupportedVersion(version) => write!(formatter, "unsupported SFF version {version}"),
            SpriteError::Truncated => write!(formatter, "the sprite file ends early"),
            SpriteError::MissingSprite(id) => write!(formatter, "sprite {},{} is not in the file", id.group, id.image),
            SpriteError::UnsupportedFormat(format) => write!(formatter, "unsupported sprite format: {format}"),
            SpriteError::Corrupt(reason) => write!(formatter, "corrupt sprite data: {reason}"),
            SpriteError::FileMissing => write!(formatter, "the sprite file is missing"),
            SpriteError::Unwritable(reason) => write!(formatter, "the sprite file can't be written: {reason}"),
        }
    }
}

impl std::error::Error for SpriteError {}
