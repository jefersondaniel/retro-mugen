//! [`stored_entries`]: how many entries a zip says its central directory holds, read from its
//! end record before the directory itself, so an archive past the entry limit is refused before
//! its listing is built. The layout is PKWARE's APPNOTE, section 4.3.16 for the end record and
//! 4.3.14 and 4.3.15 for the zip64 record and its locator.

use std::io::{self, Read, Seek, SeekFrom};

/// What starts the end of central directory record.
const END_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
/// The end record's size without its comment.
const END_RECORD_BYTES: u64 = 22;
/// The longest comment the end record can carry: its length is 16 bits.
const MOST_COMMENT_BYTES: u64 = u16::MAX as u64;
/// Where the end record keeps its total count of entries, a 16-bit number.
const END_ENTRIES_OFFSET: usize = 10;
/// What the end record's count is when the real one is in the zip64 record.
const ZIP64_ENTRIES_MARK: u16 = u16::MAX;

/// What starts the zip64 end record's locator, just before the end record.
const LOCATOR_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x06, 0x07];
/// The locator's size.
const LOCATOR_BYTES: u64 = 20;
/// Where the locator keeps the zip64 end record's place, a 64-bit number.
const LOCATOR_RECORD_OFFSET: usize = 8;
/// What starts the zip64 end record.
const ZIP64_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];
/// The zip64 end record's size up to and including its total count of entries.
const ZIP64_RECORD_BYTES: usize = 40;
/// Where the zip64 end record keeps its total count of entries, a 64-bit number.
const ZIP64_ENTRIES_OFFSET: usize = 32;

/// The entries the zip read by `reader` says it holds, or `None` when no end record is found:
/// then the zip reader itself refuses it.
pub fn stored_entries<R: Read + Seek>(reader: &mut R) -> io::Result<Option<u64>> {
    let length = reader.seek(SeekFrom::End(0))?;
    let tail_length = length.min(END_RECORD_BYTES + MOST_COMMENT_BYTES);
    let tail_start = length - tail_length;
    reader.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0; tail_length as usize];
    reader.read_exact(&mut tail)?;
    reader.seek(SeekFrom::Start(0))?;
    // The last signature, as a comment may hold the bytes of one.
    let Some(end) = tail
        .windows(END_SIGNATURE.len())
        .rposition(|window| window == END_SIGNATURE)
        .filter(|&end| end + END_RECORD_BYTES as usize <= tail.len())
    else {
        return Ok(None);
    };
    let entries = u16::from_le_bytes([tail[end + END_ENTRIES_OFFSET], tail[end + END_ENTRIES_OFFSET + 1]]);
    if entries != ZIP64_ENTRIES_MARK {
        return Ok(Some(u64::from(entries)));
    }
    let end_place = tail_start + end as u64;
    let Some(locator_place) = end_place.checked_sub(LOCATOR_BYTES) else {
        return Ok(Some(u64::from(entries)));
    };
    let mut locator = [0; LOCATOR_BYTES as usize];
    reader.seek(SeekFrom::Start(locator_place))?;
    reader.read_exact(&mut locator)?;
    if locator[..LOCATOR_SIGNATURE.len()] != LOCATOR_SIGNATURE {
        return Ok(Some(u64::from(entries)));
    }
    let record_place = u64::from_le_bytes(eight_bytes(&locator, LOCATOR_RECORD_OFFSET));
    let mut record = [0; ZIP64_RECORD_BYTES];
    reader.seek(SeekFrom::Start(record_place))?;
    let read = reader.read_exact(&mut record);
    reader.seek(SeekFrom::Start(0))?;
    read?;
    if record[..ZIP64_SIGNATURE.len()] != ZIP64_SIGNATURE {
        return Ok(Some(u64::from(entries)));
    }
    Ok(Some(u64::from_le_bytes(eight_bytes(&record, ZIP64_ENTRIES_OFFSET))))
}

fn eight_bytes(bytes: &[u8], offset: usize) -> [u8; 8] {
    let mut eight = [0; 8];
    eight.copy_from_slice(&bytes[offset..offset + 8]);
    eight
}
