//! A parsed SND file: where each sound's WAV bytes are.

use std::collections::HashMap;

use mugen_file_system::FileBytes;

use crate::bytes::read_u32;
use crate::{SoundError, SoundId, SoundSample};

/// Every sound bank starts with this.
const SIGNATURE: &[u8] = b"ElecbyteSnd\0";

/// File header field offsets.
mod header {
    pub const SOUND_COUNT: usize = 16;
    pub const FIRST_SUBHEADER: usize = 20;
    /// The header's full length; the first subheader usually follows it.
    #[cfg(test)]
    pub const LENGTH: usize = 512;
}

/// Subheader field offsets.
mod subheader {
    pub const NEXT: usize = 0;
    pub const DATA_LENGTH: usize = 4;
    pub const GROUP: usize = 8;
    pub const NUMBER: usize = 12;
    /// The subheader's full length; the sound's WAV file follows it.
    pub const LENGTH: usize = 16;
}

#[derive(Clone, Copy, Debug)]
struct SoundLocation {
    start: usize,
    length: usize,
}

/// A parsed SND file: where each sound's WAV bytes are.
#[derive(Clone, Debug)]
pub struct SoundFile {
    bytes: FileBytes,
    sounds: HashMap<SoundId, SoundLocation>,
}

impl SoundFile {
    pub fn parse(bytes: FileBytes) -> Result<Self, SoundError> {
        if !bytes.starts_with(SIGNATURE) {
            return Err(SoundError::NotASoundFile);
        }
        let count = read_u32(&bytes, header::SOUND_COUNT)? as usize;
        let mut offset = read_u32(&bytes, header::FIRST_SUBHEADER)? as usize;
        let mut sounds = HashMap::new();
        for _ in 0..count {
            if offset == 0 || offset.saturating_add(subheader::LENGTH) > bytes.len() {
                break;
            }
            let next = read_u32(&bytes, offset + subheader::NEXT)? as usize;
            let length = read_u32(&bytes, offset + subheader::DATA_LENGTH)? as usize;
            let id = SoundId::new(
                read_u32(&bytes, offset + subheader::GROUP)? as i32,
                read_u32(&bytes, offset + subheader::NUMBER)? as i32,
            );
            let start = offset + subheader::LENGTH;
            let length = length.min(bytes.len() - start);
            // The first sound with an id wins.
            sounds.entry(id).or_insert(SoundLocation { start, length });
            if next <= offset {
                break;
            }
            offset = next;
        }
        Ok(Self { bytes, sounds })
    }

    pub fn len(&self) -> usize {
        self.sounds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sounds.is_empty()
    }

    pub fn contains(&self, id: SoundId) -> bool {
        self.sounds.contains_key(&id)
    }

    /// The ids of the bank's sounds, in no particular order.
    pub fn ids(&self) -> impl Iterator<Item = SoundId> + '_ {
        self.sounds.keys().copied()
    }

    /// The WAV bytes of a sound.
    pub fn wave(&self, id: SoundId) -> Option<&[u8]> {
        let location = self.sounds.get(&id)?;
        self.bytes.get(location.start..location.start + location.length)
    }

    /// A sound decoded to PCM.
    pub fn sample(&self, id: SoundId) -> Option<Result<SoundSample, SoundError>> {
        self.wave(id).map(SoundSample::from_wave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave::tests::wave_bytes;

    fn sound_file_bytes(sounds: &[(SoundId, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = vec![0u8; header::LENGTH];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[header::SOUND_COUNT..][..4].copy_from_slice(&(sounds.len() as u32).to_le_bytes());
        bytes[header::FIRST_SUBHEADER..][..4].copy_from_slice(&(header::LENGTH as u32).to_le_bytes());
        for (index, (id, wave)) in sounds.iter().enumerate() {
            let next = if index + 1 == sounds.len() {
                0
            } else {
                bytes.len() + subheader::LENGTH + wave.len()
            };
            let mut fields = vec![0u8; subheader::LENGTH];
            fields[subheader::NEXT..][..4].copy_from_slice(&(next as u32).to_le_bytes());
            fields[subheader::DATA_LENGTH..][..4].copy_from_slice(&(wave.len() as u32).to_le_bytes());
            fields[subheader::GROUP..][..4].copy_from_slice(&(id.group as u32).to_le_bytes());
            fields[subheader::NUMBER..][..4].copy_from_slice(&(id.number as u32).to_le_bytes());
            bytes.extend_from_slice(&fields);
            bytes.extend_from_slice(wave);
        }
        bytes
    }

    #[test]
    fn finds_sounds_by_id_and_decodes_them() {
        let bytes = sound_file_bytes(&[
            (SoundId::new(100, 0), wave_bytes(22050, &[1, -1])),
            (SoundId::new(100, 1), wave_bytes(11025, &[5])),
        ]);
        let file = SoundFile::parse(bytes.into()).unwrap();
        assert_eq!(file.len(), 2);
        let sample = file.sample(SoundId::new(100, 1)).unwrap().unwrap();
        assert_eq!(sample.sample_rate, 11025);
        assert_eq!(sample.samples, [5]);
        assert!(file.wave(SoundId::new(1, 1)).is_none());
    }

    #[test]
    fn rejects_other_files() {
        assert_eq!(
            SoundFile::parse((*b"RIFF").into()).unwrap_err(),
            SoundError::NotASoundFile
        );
    }
}
