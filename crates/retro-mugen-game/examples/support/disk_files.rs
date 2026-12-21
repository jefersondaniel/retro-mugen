//! Drives a loading step with the files of a game folder on disk, without the engine: each poll,
//! the requests it made are answered as a desktop host would answer them.
//!
//! Paths are case-sensitive on every host, so a path is found only when each of its
//! parts names an entry of its folder exactly, even on a filesystem that ignores case: the same
//! folder gives the same answers, and the same manifest, on Linux, macOS, Windows and the web.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mugen_file_system::{FileAnswer, FileCache};
use retro_mugen_game::loading::{LoadStep, Progress};
use retro_mugen_game::LoadError;

/// Polls before a step is taken to be stuck: every poll answers all its requests, and a manifest
/// asks for a few characters' files a poll.
const MOST_POLLS: usize = 1_000_000;

/// A game folder on disk, whose folders' listings are read once each.
pub struct DiskFolder {
    root: PathBuf,
    /// The names in each folder read so far; `None` for a folder that isn't there.
    listings: HashMap<PathBuf, Option<HashSet<OsString>>>,
}

impl DiskFolder {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            listings: HashMap::new(),
        }
    }

    /// Whether `folder` holds an entry called exactly `name`.
    fn holds(&mut self, folder: &Path, name: &str) -> Result<bool, String> {
        if !self.listings.contains_key(folder) {
            let listing = match std::fs::read_dir(folder) {
                Ok(entries) => Some(
                    entries
                        .map(|entry| entry.map(|entry| entry.file_name()))
                        .collect::<Result<HashSet<_>, _>>()
                        .map_err(|error| error.to_string())?,
                ),
                Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => None,
                Err(error) => return Err(error.to_string()),
            };
            self.listings.insert(folder.to_path_buf(), listing);
        }
        Ok(self.listings[folder]
            .as_ref()
            .is_some_and(|names| names.contains(&OsString::from(name))))
    }

    /// Reads the file at `path`, from the game folder, as a desktop host would but with its case
    /// exact: only a missing file is "not found"; any other error is a failure.
    pub fn read(&mut self, path: &str) -> FileAnswer {
        let mut folder = self.root.clone();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            match self.holds(&folder, part) {
                Ok(true) => folder.push(part),
                Ok(false) => return FileAnswer::NotFound,
                Err(reason) => return FileAnswer::Failed(reason),
            }
        }
        match std::fs::read(&folder) {
            Ok(bytes) => FileAnswer::Found(bytes.into()),
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::IsADirectory) => FileAnswer::NotFound,
            Err(error) => FileAnswer::Failed(error.to_string()),
        }
    }
}

/// Polls `step` to its end through `files`, answering its requests from `game_folder`.
pub fn drive<S: LoadStep>(
    step: &mut S,
    files: &mut FileCache,
    game_folder: &mut DiskFolder,
) -> Result<S::Output, LoadError> {
    for _ in 0..MOST_POLLS {
        if let Progress::Done(output) = step.poll(files)? {
            return Ok(output);
        }
        for request in files.take_requests() {
            let answer = game_folder.read(&request.path);
            files.complete(request, answer);
        }
    }
    panic!("loading never ended")
}
