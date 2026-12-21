//! [`GameManifestLoader`]: a game's manifest, from the file it ships, or worked out from its
//! files a few at a time.
//!
//! ```text
//! data/online.manifest     used as it is when it reads as a manifest
//! data/mugen.cfg           the rules, and the motif it names (defaults when missing)
//! the motif                where select.def and fight.def are
//! select.def               the roster, and the characters and stages it names
//! ├─ each character        its .def, then the files it names that a fight computes with
//! ├─ each stage            its .def
//! └─ fight.def             and its sparks' actions
//! ```
//!
//! A character or a stage whose `.def` is nowhere is an entry marked missing; a file of it that
//! is nowhere is hashed as absent. Only a fetch that failed, or a game without a motif, stops it.

use std::collections::VecDeque;

use mugen_config::{Config, CONFIG_PATH};
use mugen_file_system::{FileCache, FileLookup, FirstFound};
use mugen_screens::{MotifFile, SelectFile};
use mugen_text::TextFile;

use super::entry_hasher::EntryHasher;
use super::entry_step::EntryStep;
use super::hashing_allowance::HashingAllowance;
use super::{
    EntryContents, EntryKind, GameLayout, GameManifest, ManifestEntry, ROSTER_ENTRY_NAME, SHIPPED_MANIFEST_PATH,
};
use crate::loading::{LoadError, LoadStep, Progress};

/// How many entries are worked out at once: each asks for its files together, so this many
/// characters' files travel side by side.
const ENTRIES_UNDER_WAY: usize = 8;

/// The roster's entry: the hash of `select.def`'s bytes, or missing.
fn roster_entry(bytes: Option<&[u8]>) -> ManifestEntry {
    let contents = match bytes {
        Some(bytes) => {
            let mut hasher = EntryHasher::new(EntryKind::Roster);
            hasher.add_file("definition", Some(bytes));
            EntryContents::Present(hasher.finish())
        }
        None => EntryContents::Missing,
    };
    ManifestEntry::new(EntryKind::Roster, ROSTER_ENTRY_NAME, contents)
}

/// The paths of every character and stage `file` names, each once, in its order: its characters,
/// then the stages versus mode offers, those only arcade mode fights on, and the
/// start stage.
fn named_definitions(file: &SelectFile, start_stage: &str) -> (Vec<String>, Vec<String>) {
    let mut characters: Vec<String> = Vec::new();
    for line in file.character_lines().filter(|line| !line.written_as_folder) {
        if !characters.contains(&line.definition_path) {
            characters.push(line.definition_path.clone());
        }
    }
    let mut stages: Vec<String> = Vec::new();
    let every_stage = file
        .stage_paths()
        .into_iter()
        .chain(file.arcade_only_stage_paths())
        .chain([start_stage.to_string()]);
    for stage in every_stage {
        if !stages.contains(&stage) {
            stages.push(stage);
        }
    }
    (characters, stages)
}

/// How far it has got.
enum Phase {
    /// Looking for `data/online.manifest`.
    Shipped,
    /// Reading `mugen.cfg`.
    Configuration,
    /// Reading the motif `mugen.cfg` names.
    Motif { config: Config },
    /// Reading `select.def`.
    Roster { layout: GameLayout },
    /// Working out every other entry.
    Entries {
        waiting: VecDeque<EntryStep>,
        under_way: Vec<EntryStep>,
    },
}

/// Works out a [`GameManifest`], a little more each poll, never blocking.
pub struct GameManifestLoader {
    phase: Phase,
    entries: Vec<ManifestEntry>,
}

impl Default for GameManifestLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl GameManifestLoader {
    /// Uses `data/online.manifest` if the game ships one that reads, else works the manifest out.
    pub fn new() -> Self {
        Self {
            phase: Phase::Shipped,
            entries: Vec::new(),
        }
    }

    /// Works the manifest out from the game's files, whatever it ships: what writes the shipped
    /// file uses.
    pub fn working_out() -> Self {
        Self {
            phase: Phase::Configuration,
            entries: Vec::new(),
        }
    }

    /// Moves the phase on once; `Some` once the manifest is known.
    fn advance(&mut self, files: &mut FileCache) -> Result<Option<GameManifest>, LoadError> {
        match &mut self.phase {
            Phase::Shipped => match files.optional_file(SHIPPED_MANIFEST_PATH) {
                FileLookup::Pending => {}
                FileLookup::Ready(bytes) => {
                    files.release(SHIPPED_MANIFEST_PATH);
                    match GameManifest::from_text(&bytes) {
                        Some(manifest) => return Ok(Some(manifest)),
                        None => self.phase = Phase::Configuration,
                    }
                }
                // A shipped file that can't be had is as good as none.
                FileLookup::Missing | FileLookup::Failed(_) => self.phase = Phase::Configuration,
            },
            Phase::Configuration => {
                let config = match files.optional_file(CONFIG_PATH) {
                    FileLookup::Pending => return Ok(None),
                    FileLookup::Ready(bytes) => {
                        files.release(CONFIG_PATH);
                        Config::from_text(&TextFile::from_bytes(&bytes))
                    }
                    FileLookup::Missing => Config::default(),
                    FileLookup::Failed(reason) => {
                        return Err(LoadError::FetchFailed {
                            path: CONFIG_PATH.to_string(),
                            reason,
                        })
                    }
                };
                self.phase = Phase::Motif { config };
            }
            Phase::Motif { config } => {
                // The motif loader's search: the one `mugen.cfg` names, then `data/system.def`.
                let candidates = [config.motif.clone(), Config::FALLBACK_MOTIF.to_string()];
                let motif = match files.first_found(&candidates) {
                    FirstFound::Pending => return Ok(None),
                    FirstFound::Ready { path, bytes } => {
                        let path = path.to_string();
                        files.release(&path);
                        MotifFile::from_text(&path, &TextFile::from_bytes(&bytes), &config.language)
                    }
                    FirstFound::Missing => {
                        return Err(LoadError::Missing {
                            what: "the motif".to_string(),
                            candidates: candidates.to_vec(),
                        })
                    }
                    FirstFound::Failed { path, reason } => {
                        return Err(LoadError::FetchFailed {
                            path: path.to_string(),
                            reason,
                        })
                    }
                };
                let layout = GameLayout::new(config, &motif);
                self.entries.push(layout.rules_entry());
                self.phase = Phase::Roster { layout };
            }
            Phase::Roster { layout } => {
                let file = match files.first_found(&layout.select_candidates) {
                    FirstFound::Pending => return Ok(None),
                    FirstFound::Ready { path, bytes } => {
                        let path = path.to_string();
                        files.release(&path);
                        self.entries.push(roster_entry(Some(&bytes)));
                        // Every entry is hashed, past the grid's cells too: every line's character
                        // is in play, for arcade mode and random picks, as in Ikemen-GO.
                        SelectFile::from_text(&TextFile::from_bytes(&bytes), &layout.language)
                    }
                    FirstFound::Missing => {
                        self.entries.push(roster_entry(None));
                        SelectFile::default()
                    }
                    FirstFound::Failed { path, reason } => {
                        return Err(LoadError::FetchFailed {
                            path: path.to_string(),
                            reason,
                        })
                    }
                };
                let (characters, stages) = named_definitions(&file, &layout.start_stage);
                let mut waiting: VecDeque<EntryStep> = characters
                    .iter()
                    .map(|path| EntryStep::character(path, layout))
                    .chain(stages.iter().map(|path| EntryStep::stage(path)))
                    .collect();
                waiting.push_back(EntryStep::fight_screen(layout));
                self.phase = Phase::Entries {
                    waiting,
                    under_way: Vec::new(),
                };
            }
            Phase::Entries { waiting, under_way } => {
                while under_way.len() < ENTRIES_UNDER_WAY {
                    let Some(step) = waiting.pop_front() else {
                        break;
                    };
                    under_way.push(step);
                }
                let mut allowance = HashingAllowance::per_poll();
                let mut index = 0;
                while index < under_way.len() {
                    match under_way[index].poll(files, &mut allowance)? {
                        Progress::Waiting => index += 1,
                        Progress::Done(entry) => {
                            self.entries.push(entry);
                            under_way.swap_remove(index);
                        }
                    }
                }
                if waiting.is_empty() && under_way.is_empty() {
                    return Ok(Some(GameManifest::new(std::mem::take(&mut self.entries))));
                }
                // Waits for the next poll, which asks for the next entries' files.
                return Ok(None);
            }
        }
        Ok(None)
    }
}

impl LoadStep for GameManifestLoader {
    type Output = GameManifest;

    /// Moves on through every phase the files at hand allow.
    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<GameManifest>, LoadError> {
        loop {
            let entries_before = matches!(self.phase, Phase::Entries { .. });
            let phase_before = std::mem::discriminant(&self.phase);
            if let Some(manifest) = self.advance(files)? {
                return Ok(Progress::Done(manifest));
            }
            // Another phase may start with what the cache already has; the same one waits.
            if entries_before || std::mem::discriminant(&self.phase) == phase_before {
                return Ok(Progress::Waiting);
            }
        }
    }
}
