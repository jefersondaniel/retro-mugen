//! Little-endian integers read from sound bytes. Reading past the end is
//! [`SoundError::Truncated`].

use crate::SoundError;

pub(crate) fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, SoundError> {
    let slice = bytes
        .get(offset..offset.saturating_add(4))
        .ok_or(SoundError::Truncated)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
