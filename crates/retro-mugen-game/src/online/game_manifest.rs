//! [`GameManifest`]: every entry of a game, and the [`GameDataDigest`] people are matched on.

use netplay_protocol::GameDataDigest;
use sha2::{Digest, Sha256};

use super::entry_hasher::{add_framed, ABSENT, PRESENT};
use super::{EntryContents, EntryKind, ManifestEntry};

/// What the game data digest starts with, so it is never the digest of anything else.
const GAME_DATA_LABEL: &str = "retro-mugen game data 1";

/// A game's entries, sorted by kind then name, each once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GameManifest {
    entries: Vec<ManifestEntry>,
}

impl GameManifest {
    /// The manifest of `entries`, sorted. Of two entries of the same kind and name, the first is
    /// kept.
    pub fn new(mut entries: Vec<ManifestEntry>) -> Self {
        // A stable sort keeps the first of two with the same kind and name first.
        entries.sort_by(|first, second| (first.kind, &first.name).cmp(&(second.kind, &second.name)));
        entries.dedup_by(|later, earlier| later.kind == earlier.kind && later.name == earlier.name);
        Self { entries }
    }

    /// Its entries, sorted by kind then name.
    pub fn entries(&self) -> &[ManifestEntry] {
        &self.entries
    }

    /// The entry of `kind` called `name`, if the game has one.
    pub fn entry(&self, kind: EntryKind, name: &str) -> Option<&ManifestEntry> {
        self.entries
            .binary_search_by(|entry| (entry.kind, entry.name.as_str()).cmp(&(kind, name)))
            .ok()
            .map(|index| &self.entries[index])
    }

    /// The SHA-256 of its entries in order: each one's kind, name, and digest or absence, framed.
    pub fn digest(&self) -> GameDataDigest {
        let mut hasher = Sha256::new();
        add_framed(&mut hasher, GAME_DATA_LABEL.as_bytes());
        for entry in &self.entries {
            add_framed(&mut hasher, entry.kind.word().as_bytes());
            add_framed(&mut hasher, entry.name.as_bytes());
            match &entry.contents {
                EntryContents::Present(digest) => {
                    hasher.update([PRESENT]);
                    hasher.update(digest.bytes());
                }
                EntryContents::Missing => hasher.update([ABSENT]),
            }
        }
        GameDataDigest::from_bytes(hasher.finalize().into())
    }
}
