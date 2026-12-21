//! Little-endian integers read from sprite file bytes. Reading past the end
//! is [`SpriteError::Truncated`].

use crate::SpriteError;

pub(crate) fn read_u8(bytes: &[u8], offset: usize) -> Result<u8, SpriteError> {
    bytes.get(offset).copied().ok_or(SpriteError::Truncated)
}

pub(crate) fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, SpriteError> {
    let slice = bytes.get(offset..offset + 2).ok_or(SpriteError::Truncated)?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

pub(crate) fn read_i16(bytes: &[u8], offset: usize) -> Result<i16, SpriteError> {
    read_u16(bytes, offset).map(|value| value as i16)
}

pub(crate) fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, SpriteError> {
    let slice = bytes.get(offset..offset + 4).ok_or(SpriteError::Truncated)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
