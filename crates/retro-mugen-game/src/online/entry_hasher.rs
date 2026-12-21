//! [`EntryHasher`]: how an entry's files become its [`EntryDigest`], and how entries become a
//! [`GameDataDigest`](netplay_protocol::GameDataDigest).
//!
//! Every piece of text or bytes is framed by its length, so two different lists of files never
//! make the same stream: `ab` then `c` is not `a` then `bc`. A file is framed with what it is to
//! the entry (its role), then whether it is there, then its bytes.

use sha2::{Digest, Sha256};

use super::{EntryDigest, EntryKind};

/// What a file that is there, or an entry that is, is marked with.
pub(crate) const PRESENT: u8 = 1;
/// What a file that isn't there, or an entry that isn't, is marked with.
pub(crate) const ABSENT: u8 = 0;
/// What every entry's digest starts with, so it is never the digest of anything else.
const ENTRY_LABEL: &str = "retro-mugen manifest entry 1";

/// Adds `bytes` to `hasher` after their length, as eight little-endian bytes.
pub(crate) fn add_framed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// Hashes one entry's files, in the order they are added.
pub(crate) struct EntryHasher {
    hasher: Sha256,
}

impl EntryHasher {
    pub(crate) fn new(kind: EntryKind) -> Self {
        let mut hasher = Sha256::new();
        add_framed(&mut hasher, ENTRY_LABEL.as_bytes());
        add_framed(&mut hasher, kind.word().as_bytes());
        Self { hasher }
    }

    /// Adds the file that is `role` to the entry: its bytes, or `None` when it isn't there.
    pub(crate) fn add_file(&mut self, role: &str, bytes: Option<&[u8]>) {
        add_framed(&mut self.hasher, role.as_bytes());
        match bytes {
            Some(bytes) => {
                self.hasher.update([PRESENT]);
                add_framed(&mut self.hasher, bytes);
            }
            None => self.hasher.update([ABSENT]),
        }
    }

    pub(crate) fn finish(self) -> EntryDigest {
        EntryDigest::from_bytes(self.hasher.finalize().into())
    }
}
