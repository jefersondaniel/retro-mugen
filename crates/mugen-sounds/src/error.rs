//! Why a sound bank or one of its sounds can't be read.

use std::fmt;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SoundError {
    NotASoundFile,
    Truncated,
    UnsupportedWave(&'static str),
}

impl fmt::Display for SoundError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SoundError::NotASoundFile => write!(formatter, "not a M.U.G.E.N sound file"),
            SoundError::Truncated => write!(formatter, "the sound file ends early"),
            SoundError::UnsupportedWave(reason) => write!(formatter, "unsupported WAV sound: {reason}"),
        }
    }
}

impl std::error::Error for SoundError {}
