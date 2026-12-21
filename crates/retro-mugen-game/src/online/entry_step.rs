//! [`EntryStep`]: works out one entry, a character's, a stage's or the fight screen's, from the
//! files the cache gives it.
//!
//! The entry's main file comes first; what it names is asked for once it has arrived, found
//! where a fight finds it. The files are hashed in a fixed order, each with its role, and the
//! cache lets go of each one's bytes as soon as it has arrived.

use mugen_characters::CharacterDefinition;
use mugen_fight::FightScreenDefinition;
use mugen_file_system::{parent_folder, ContentPath, FileBytes, FileCache, FirstFound};
use mugen_text::TextFile;

use super::entry_hasher::EntryHasher;
use super::hashing_allowance::HashingAllowance;
use super::{EntryContents, EntryKind, GameLayout, ManifestEntry, FIGHT_SCREEN_ENTRY_NAME};
use crate::loading::{common_states_candidates, LoadError, Progress};

/// What the main file of an entry names that a fight computes with: the strategy of each kind.
#[derive(Clone, PartialEq, Eq, Debug)]
enum NamedFiles {
    /// A stage: a fight reads its `.def` alone; the rest is pictures and sounds.
    None,
    /// A character: what [`CharacterLoader`](crate::loading::CharacterLoader) reads to make its
    /// constants, states, commands and actions. Its sprites, palettes and sounds aren't in it.
    Character { motif_folder: String, language: String },
    /// The fight screen: `fight.def` names its sparks' actions (`fightfx.air`), whose lengths
    /// decide how long a spark's explod lives in the fight. Its sprites, sounds and fonts aren't in
    /// it.
    FightScreen { motif_folder: String, language: String },
}

impl NamedFiles {
    /// The files the main file, found at `path`, names, in the order they are hashed.
    fn of(&self, path: &str, bytes: &[u8]) -> Vec<EntryFile> {
        match self {
            NamedFiles::None => Vec::new(),
            NamedFiles::Character { motif_folder, language } => {
                let Some(definition) = CharacterDefinition::from_text(path, &TextFile::from_bytes(bytes), language)
                else {
                    // A `.def` that names no sprites or actions is no character a fight can read.
                    return Vec::new();
                };
                character_files(&definition, motif_folder)
            }
            NamedFiles::FightScreen { motif_folder, language } => {
                let definition =
                    FightScreenDefinition::from_localized_text(path, &TextFile::from_bytes(bytes), language);
                let beside = ContentPath::Beside {
                    folder: parent_folder(path),
                    motif_folder,
                };
                definition
                    .files
                    .effects_animation_file
                    .iter()
                    .map(|written| EntryFile::new("sparks' actions", beside.candidates(written)))
                    .collect()
            }
        }
    }
}

/// A character's files after its `.def`, found as the character loader finds them: its
/// constants, its state files in their order, its common states, its commands and its actions.
fn character_files(definition: &CharacterDefinition, motif_folder: &str) -> Vec<EntryFile> {
    let files = &definition.files;
    let mut named = Vec::new();
    if let Some(written) = &files.constants {
        named.push(EntryFile::new("constants", definition.candidates(written)));
    }
    for (index, written) in files.states.iter().enumerate() {
        named.push(EntryFile::new(
            format!("states {index}"),
            definition.candidates(written),
        ));
    }
    if let Some(written) = &files.common_states {
        // Found where the character loader finds it: beside the character, at the root, beside
        // the motif, then in `data/`.
        named.push(EntryFile::new(
            "common states",
            common_states_candidates(definition, motif_folder, written),
        ));
    }
    if let Some(written) = &files.commands {
        named.push(EntryFile::new("commands", definition.candidates(written)));
    }
    named.push(EntryFile::new("actions", definition.candidates(&files.animation)));
    named
}

/// How far one file has got.
#[derive(Clone, PartialEq, Eq, Debug)]
enum FileState {
    Waiting,
    /// Arrived from `path`.
    Found {
        path: String,
        bytes: FileBytes,
    },
    /// At none of its candidates: hashed as absent.
    Absent,
    Hashed,
}

/// One of an entry's files.
#[derive(Clone, PartialEq, Eq, Debug)]
struct EntryFile {
    /// What it is to the entry, hashed before it.
    role: String,
    candidates: Vec<String>,
    state: FileState,
}

impl EntryFile {
    fn new(role: impl Into<String>, candidates: Vec<String>) -> Self {
        Self {
            role: role.into(),
            candidates,
            state: FileState::Waiting,
        }
    }
}

/// Works out one entry.
pub(crate) struct EntryStep {
    kind: EntryKind,
    name: String,
    named_files: NamedFiles,
    /// The main file first, then what it names once it has arrived.
    files: Vec<EntryFile>,
    hasher: Option<EntryHasher>,
    /// How many of `files` are hashed, from the first.
    hashed: usize,
}

impl EntryStep {
    /// The character whose `.def` is at `definition_path`.
    pub(crate) fn character(definition_path: &str, layout: &GameLayout) -> Self {
        Self::new(
            EntryKind::Character,
            definition_path,
            vec![definition_path.to_string()],
            NamedFiles::Character {
                motif_folder: layout.motif_folder.clone(),
                language: layout.language.clone(),
            },
        )
    }

    /// The stage whose `.def` is at `definition_path`.
    pub(crate) fn stage(definition_path: &str) -> Self {
        Self::new(
            EntryKind::Stage,
            definition_path,
            vec![definition_path.to_string()],
            NamedFiles::None,
        )
    }

    /// The fight screen: the `fight.def` the motif names.
    pub(crate) fn fight_screen(layout: &GameLayout) -> Self {
        Self::new(
            EntryKind::FightScreen,
            FIGHT_SCREEN_ENTRY_NAME,
            layout.fight_screen_candidates.clone(),
            NamedFiles::FightScreen {
                motif_folder: layout.motif_folder.clone(),
                language: layout.language.clone(),
            },
        )
    }

    fn new(kind: EntryKind, name: &str, main_candidates: Vec<String>, named_files: NamedFiles) -> Self {
        Self {
            kind,
            name: name.to_string(),
            named_files,
            files: vec![EntryFile::new("definition", main_candidates)],
            hasher: Some(EntryHasher::new(kind)),
            hashed: 0,
        }
    }

    /// Moves it on: asks for the files it still lacks, and hashes those that have arrived, in
    /// their order, as far as `allowance` lets it.
    pub(crate) fn poll(
        &mut self,
        files: &mut FileCache,
        allowance: &mut HashingAllowance,
    ) -> Result<Progress<ManifestEntry>, LoadError> {
        // What the main file names joins the list as it arrives, and is asked for in this poll.
        let mut index = 0;
        while index < self.files.len() {
            if self.files[index].state == FileState::Waiting {
                let state = Self::look_up(&self.files[index].candidates, files)?;
                if index == 0 {
                    match &state {
                        FileState::Found { path, bytes } => {
                            let named = self.named_files.of(path, bytes);
                            self.files.extend(named);
                        }
                        FileState::Absent => {
                            return Ok(Progress::Done(ManifestEntry::new(
                                self.kind,
                                self.name.clone(),
                                EntryContents::Missing,
                            )))
                        }
                        FileState::Waiting | FileState::Hashed => {}
                    }
                }
                self.files[index].state = state;
            }
            index += 1;
        }
        let hasher = self.hasher.as_mut().expect("polled until done, not after");
        while let Some(file) = self.files.get_mut(self.hashed) {
            match &file.state {
                FileState::Waiting => return Ok(Progress::Waiting),
                FileState::Found { bytes, .. } => {
                    if !allowance.take(bytes.len()) {
                        return Ok(Progress::Waiting);
                    }
                    hasher.add_file(&file.role, Some(bytes));
                }
                FileState::Absent => hasher.add_file(&file.role, None),
                FileState::Hashed => {}
            }
            file.state = FileState::Hashed;
            self.hashed += 1;
        }
        let digest = self.hasher.take().expect("just used").finish();
        Ok(Progress::Done(ManifestEntry::new(
            self.kind,
            self.name.clone(),
            EntryContents::Present(digest),
        )))
    }

    /// The first of `candidates` the cache has, once it is known: the cache lets go of its bytes
    /// at once, as the entry keeps them until they are hashed.
    fn look_up(candidates: &[String], files: &mut FileCache) -> Result<FileState, LoadError> {
        match files.first_found(candidates) {
            FirstFound::Pending => Ok(FileState::Waiting),
            FirstFound::Missing => Ok(FileState::Absent),
            FirstFound::Failed { path, reason } => Err(LoadError::FetchFailed {
                path: path.to_string(),
                reason,
            }),
            FirstFound::Ready { path, bytes } => {
                let path = path.to_string();
                files.release(&path);
                Ok(FileState::Found { path, bytes })
            }
        }
    }
}
