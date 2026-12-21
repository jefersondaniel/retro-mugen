//! `data/online.manifest`: a game's manifest, shipped with it so it needn't be worked out.
//!
//! The file is UTF-8 text, one line each, ended with `\n` (a `\r` before it is ignored):
//!
//! ```text
//! retro-mugen online manifest 1
//! digest <64 hexadecimal digits>
//! <kind> <64 hexadecimal digits, or "missing"> <name>
//! ```
//!
//! The first line says the format's version. The second is the game data digest, which must be
//! the digest of the entries that follow. Then one line an entry, sorted by kind then name; a kind
//! is `roster`, `character`, `stage`, `fight-screen` or `rules`, and the name is the rest of the
//! line, spaces and all. A file that doesn't read so, or whose digest isn't its entries', is no
//! manifest: the game works its own out.

use std::str::FromStr;

use netplay_protocol::GameDataDigest;

use super::{EntryContents, EntryDigest, EntryKind, GameManifest, ManifestEntry};

/// Where a game ships its manifest, from the content folder.
pub const SHIPPED_MANIFEST_PATH: &str = "data/online.manifest";
/// The first line of the format this reads and writes.
const VERSION_LINE: &str = "retro-mugen online manifest 1";
/// What the digest's line starts with.
const DIGEST_WORD: &str = "digest";
/// What an entry whose main file is nowhere has in place of its digest.
const MISSING_WORD: &str = "missing";

impl GameManifest {
    /// The manifest as `data/online.manifest` holds it.
    pub fn to_text(&self) -> String {
        let mut text = format!("{VERSION_LINE}\n{DIGEST_WORD} {}\n", self.digest());
        for entry in self.entries() {
            let contents = match &entry.contents {
                EntryContents::Present(digest) => digest.to_string(),
                EntryContents::Missing => MISSING_WORD.to_string(),
            };
            text.push_str(&format!("{} {contents} {}\n", entry.kind.word(), entry.name));
        }
        text
    }

    /// The manifest `bytes` hold, or `None` when they aren't one written as
    /// [`GameManifest::to_text`] writes it, or their digest isn't their entries'.
    pub fn from_text(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = text.lines().map(|line| line.strip_suffix('\r').unwrap_or(line));
        if lines.next()? != VERSION_LINE {
            return None;
        }
        let (word, digest) = lines.next()?.split_once(' ')?;
        if word != DIGEST_WORD {
            return None;
        }
        let digest = GameDataDigest::from_str(digest).ok()?;
        let mut entries = Vec::new();
        for line in lines.filter(|line| !line.is_empty()) {
            entries.push(read_entry(line)?);
        }
        let written = entries.len();
        let manifest = GameManifest::new(entries);
        // An entry written twice was not written by `to_text`.
        let well_formed = manifest.entries().len() == written && manifest.digest() == digest;
        well_formed.then_some(manifest)
    }
}

/// One entry's line.
fn read_entry(line: &str) -> Option<ManifestEntry> {
    let mut parts = line.splitn(3, ' ');
    let kind = EntryKind::from_word(parts.next()?)?;
    let contents = match parts.next()? {
        MISSING_WORD => EntryContents::Missing,
        digest => EntryContents::Present(EntryDigest::from_str(digest).ok()?),
    };
    let name = parts.next().filter(|name| !name.is_empty())?;
    Some(ManifestEntry::new(kind, name, contents))
}
