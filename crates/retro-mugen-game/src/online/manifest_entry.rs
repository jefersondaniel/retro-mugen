//! [`ManifestEntry`]: one character, stage, fight screen, roster or set of rules of a game.

use super::{EntryDigest, EntryKind};

/// What `select.def`'s entry is called.
pub const ROSTER_ENTRY_NAME: &str = "select.def";
/// What `fight.def`'s entry is called, wherever the motif has it.
pub const FIGHT_SCREEN_ENTRY_NAME: &str = "fight.def";
/// What the rules' entry is called.
pub const RULES_ENTRY_NAME: &str = "mugen.cfg";

/// One part of a game the manifest says the files of.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ManifestEntry {
    pub kind: EntryKind,
    /// A character's or a stage's `.def` path as `select.def` names it; the roster, the fight
    /// screen and the rules have the fixed names [`ROSTER_ENTRY_NAME`],
    /// [`FIGHT_SCREEN_ENTRY_NAME`] and [`RULES_ENTRY_NAME`].
    pub name: String,
    pub contents: EntryContents,
}

/// Whether an entry's main file is there, and the digest of its files when it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EntryContents {
    Present(EntryDigest),
    /// Its `.def` (or `select.def`, or `fight.def`) is nowhere: the same game with the same hole
    /// has the same manifest.
    Missing,
}

impl ManifestEntry {
    pub fn new(kind: EntryKind, name: impl Into<String>, contents: EntryContents) -> Self {
        Self {
            kind,
            name: name.into(),
            contents,
        }
    }

    /// Whether this is the entry of `kind` called `name`.
    pub fn is(&self, kind: EntryKind, name: &str) -> bool {
        self.kind == kind && self.name == name
    }
}
