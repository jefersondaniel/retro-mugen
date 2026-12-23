//! M.U.G.E.N SND sound banks.
//!
//! An SND file is a 512-byte header followed by a chain of sounds. Each
//! sound is a 16-byte subheader (offset of the next sound, data length,
//! group, number) and a WAV file. [`SoundFile::parse`] reads only the
//! subheaders; [`SoundFile::wave`] returns one sound's WAV bytes and
//! [`SoundSample::from_wave`] decodes them to PCM.
//!
//! [`MusicDefinition`] is background music named in a file and how it loops.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod bytes;
mod error;
mod music;
mod sound_file;
mod sound_id;
mod wave;

pub use error::SoundError;
pub use music::{MusicDefinition, FULL_VOLUME_PERCENT};
pub use sound_file::SoundFile;
pub use sound_id::SoundId;
pub use wave::SoundSample;
