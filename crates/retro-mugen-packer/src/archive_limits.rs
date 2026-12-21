//! [`ArchiveLimits`]: how much an input may hold before it is refused, against archives made to
//! fill a disk, and [`LimitedWriter`], which holds a file to the size its input declared.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::game_source::SourceListing;

pub const BYTES_PER_MEGABYTE: u64 = 1024 * 1024;
/// The largest games known unpack to a few gigabytes; this is several times that.
pub const DEFAULT_SIZE_LIMIT_MEGABYTES: u64 = 32 * 1024;
/// The largest games known hold some tens of thousands of files.
pub const DEFAULT_ENTRY_LIMIT: u64 = 1_000_000;
/// Unpacked bytes for each byte of archive, over the whole archive. Sprites and sounds pack to
/// about a half or a third; only an archive made to fill a disk packs a hundred to one.
pub const DEFAULT_RATIO_LIMIT: u64 = 100;

/// The most memory one 7z decoder may take for its dictionary or model, in kibibytes, and the
/// most its headers may take: 7-Zip's largest LZMA dictionary is 1536 MB (`-md=1536m`), and its
/// "ultra" preset uses 64 MB.
pub const MOST_SEVEN_ZIP_DECODER_KIBIBYTES: usize = 1536 * 1024;
/// The largest RAR5 dictionary accepted. WinRAR 5 writes at most 1 GB; RAR 7 allows up to 64 GB,
/// which is refused rather than allocated.
pub const MOST_RAR_DICTIONARY_BYTES: u64 = 1024 * BYTES_PER_MEGABYTE;
/// The most a RAR member's decoding may hold besides its output: its dictionary, with as much
/// again for filters and staging.
pub const MOST_RAR_WORKSPACE_BYTES: u64 = 2 * MOST_RAR_DICTIONARY_BYTES;
/// The most bytes a RAR archive's headers may hold. A header is some tens of bytes and a name,
/// so a million entries fit in about a tenth of this.
pub const MOST_RAR_HEADER_BYTES: u64 = 1024 * BYTES_PER_MEGABYTE;
/// Headers a RAR archive has besides one for each member: the main header, the end, comments
/// and service records.
const RAR_HEADERS_BESIDE_MEMBERS: u64 = 64;

/// The most an input may hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArchiveLimits {
    pub most_bytes: u64,
    pub most_entries: u64,
    /// The most unpacked bytes for each byte of archive.
    pub most_ratio: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            most_bytes: DEFAULT_SIZE_LIMIT_MEGABYTES * BYTES_PER_MEGABYTE,
            most_entries: DEFAULT_ENTRY_LIMIT,
            most_ratio: DEFAULT_RATIO_LIMIT,
        }
    }
}

impl ArchiveLimits {
    /// Why an input of `members` entries, counted as stored before any is left out, is refused.
    pub fn members_refusal(&self, members: u64) -> Option<String> {
        (members > self.most_entries).then(|| {
            format!(
                "it holds {members} entries, more than the limit of {} (--entry-limit)",
                self.most_entries
            )
        })
    }

    /// The most headers a RAR archive within the entry limit has.
    pub fn most_rar_headers(&self) -> u64 {
        self.most_entries.saturating_add(RAR_HEADERS_BESIDE_MEMBERS)
    }

    /// Why `listing` is refused, if it holds more than the limits allow.
    pub fn refusal(&self, listing: &SourceListing) -> Option<String> {
        if let Some(refusal) = self.members_refusal(listing.members) {
            return Some(refusal);
        }
        // Entries left out but unpacked with the listed ones cost as much as these.
        let declared = listing.unpacked_bytes();
        if declared > self.most_bytes {
            return Some(format!(
                "it unpacks to {} megabytes, more than the limit of {} (--size-limit)",
                declared / BYTES_PER_MEGABYTE,
                self.most_bytes / BYTES_PER_MEGABYTE
            ));
        }
        let packed = listing.packed_bytes?.max(1);
        let ratio = declared / packed;
        (ratio > self.most_ratio).then(|| {
            format!(
                "it unpacks to {ratio} times its own size, more than the limit of {} (--ratio-limit)",
                self.most_ratio
            )
        })
    }
}

/// A writer that refuses bytes past what its file declared, and past what the whole input may
/// unpack to: an archive's declared sizes are only its word.
pub struct LimitedWriter {
    inner: Box<dyn Write>,
    written: u64,
    declared: u64,
    /// The bytes every file of the input has been given so far.
    total: Arc<AtomicU64>,
    most_total: u64,
}

impl LimitedWriter {
    pub fn new(inner: Box<dyn Write>, declared: u64, total: Arc<AtomicU64>, most_total: u64) -> Self {
        Self {
            inner,
            written: 0,
            declared,
            total,
            most_total,
        }
    }
}

impl Write for LimitedWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len() as u64;
        if self.written + count > self.declared {
            return Err(io::Error::other("it unpacks to more bytes than the archive declares"));
        }
        if self.total.fetch_add(count, Ordering::Relaxed) + count > self.most_total {
            return Err(io::Error::other("the input unpacks to more than the size limit"));
        }
        self.written += count;
        self.inner.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
