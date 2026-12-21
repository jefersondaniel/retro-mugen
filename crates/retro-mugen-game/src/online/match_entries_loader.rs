//! [`MatchEntriesLoader`]: the entries of what one match fights with, from the files as the
//! cache gives them now: what each peer checks it actually loaded before tick 0.

use mugen_file_system::FileCache;

use super::entry_step::EntryStep;
use super::hashing_allowance::HashingAllowance;
use super::{
    EntryContents, EntryKind, GameLayout, GameManifest, ManifestEntry, FIGHT_SCREEN_ENTRY_NAME, RULES_ENTRY_NAME,
};
use crate::loading::{LoadError, LoadStep, Progress};

/// How many entries [`MatchEntries::seat_ordered`] gives: the first seat's character, the
/// second's, the stage, the fight screen and the rules.
pub const SEAT_ORDERED_ENTRIES: usize = 5;

/// The entries of one match: its characters, its stage, the fight screen and the rules, sorted by
/// kind then name, each once.
///
/// It is a set: a character both seats play is one entry, its files hashed once, and nothing in
/// it says which seat plays which character. What two peers compare is built in seat order from
/// it, the first seat's character entry, the second seat's, then the stage, the fight screen and
/// the rules, each found with [`MatchEntries::entry`]: [`MatchEntries::seat_ordered`] does that.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MatchEntries {
    manifest: GameManifest,
}

impl MatchEntries {
    pub fn entries(&self) -> &[ManifestEntry] {
        self.manifest.entries()
    }

    /// Its entry of `kind` called `name`, if the match has one.
    pub fn entry(&self, kind: EntryKind, name: &str) -> Option<&ManifestEntry> {
        self.manifest.entry(kind, name)
    }

    /// What the entries of a match say, in seat order: the character whose `.def` is at
    /// `character_paths[0]`, which the first seat plays, the second seat's, the stage whose
    /// `.def` is at `stage_path`, the fight screen and the rules. `None` when one of them isn't
    /// among its entries, as when it was loaded for another match.
    pub fn seat_ordered(
        &self,
        character_paths: [&str; 2],
        stage_path: &str,
    ) -> Option<[EntryContents; SEAT_ORDERED_ENTRIES]> {
        let contents = |kind: EntryKind, name: &str| self.entry(kind, name).map(|entry| entry.contents);
        Some([
            contents(EntryKind::Character, character_paths[0])?,
            contents(EntryKind::Character, character_paths[1])?,
            contents(EntryKind::Stage, stage_path)?,
            contents(EntryKind::FightScreen, FIGHT_SCREEN_ENTRY_NAME)?,
            contents(EntryKind::Rules, RULES_ENTRY_NAME)?,
        ])
    }

    /// Those of its entries that `other` has otherwise, or lacks: what to name when two peers
    /// didn't load the same match.
    pub fn differences<'a>(&'a self, other: &'a MatchEntries) -> impl Iterator<Item = &'a ManifestEntry> + 'a {
        self.entries()
            .iter()
            .filter(|entry| other.manifest.entry(entry.kind, &entry.name) != Some(*entry))
    }
}

/// Works out one match's entries with the same code as the game's manifest, a little more each
/// poll.
pub struct MatchEntriesLoader {
    under_way: Vec<EntryStep>,
    entries: Vec<ManifestEntry>,
}

impl MatchEntriesLoader {
    /// The entries of a match between the characters whose `.def` files are at
    /// `character_paths` on the stage whose `.def` is at `stage_path`, in the game `layout`
    /// describes.
    pub fn new(layout: &GameLayout, character_paths: &[&str], stage_path: &str) -> Self {
        let mut under_way: Vec<EntryStep> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for &path in character_paths {
            if !seen.contains(&path) {
                seen.push(path);
                under_way.push(EntryStep::character(path, layout));
            }
        }
        under_way.push(EntryStep::stage(stage_path));
        under_way.push(EntryStep::fight_screen(layout));
        Self {
            under_way,
            entries: vec![layout.rules_entry()],
        }
    }
}

impl LoadStep for MatchEntriesLoader {
    type Output = MatchEntries;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<MatchEntries>, LoadError> {
        let mut allowance = HashingAllowance::per_poll();
        let mut index = 0;
        while index < self.under_way.len() {
            match self.under_way[index].poll(files, &mut allowance)? {
                Progress::Waiting => index += 1,
                Progress::Done(entry) => {
                    self.entries.push(entry);
                    self.under_way.swap_remove(index);
                }
            }
        }
        if !self.under_way.is_empty() {
            return Ok(Progress::Waiting);
        }
        Ok(Progress::Done(MatchEntries {
            manifest: GameManifest::new(std::mem::take(&mut self.entries)),
        }))
    }
}
