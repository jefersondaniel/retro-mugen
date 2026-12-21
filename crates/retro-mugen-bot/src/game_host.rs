//! [`GameHost`]: what the engine does for a game, done here without it: the files loading asks
//! for, answered from the game's folder on disk, and the background work a fight needs, done on
//! this thread a little at a time.

use std::path::Path;
use std::time::{Duration, Instant};

use mugen_file_system::FileCache;
use retro_mugen_game::loading::{LoadStep, Progress};
use retro_mugen_game::{JobUnderWay, LoadError, MoveCatalogDesk};

use crate::disk_files::DiskFolder;

/// How long one call works on move catalogs and rehearsals before it lets the transport be carried
/// again: well under the time a session notices a quiet peer.
const WORK_BUDGET: Duration = Duration::from_millis(20);

/// The files and the background work of one game.
pub struct GameHost {
    folder: DiskFolder,
    pub files: FileCache,
    pub move_catalogs: MoveCatalogDesk,
    /// The job being worked on, between two calls.
    job: Option<JobUnderWay>,
}

impl GameHost {
    pub fn new(game_folder: &Path) -> Self {
        Self {
            folder: DiskFolder::new(game_folder),
            files: FileCache::new(),
            move_catalogs: MoveCatalogDesk::default(),
            job: None,
        }
    }

    /// Answers every file request waiting, with its case exact as every host does. A
    /// request for part of a file is answered with the whole of it, which the cache takes as a
    /// host that doesn't serve ranges.
    pub fn answer_files(&mut self) {
        for request in self.files.take_requests() {
            let answer = self.folder.read(&request.path);
            self.files.complete(request, answer);
        }
    }

    /// Works on the move catalogs and rehearsals asked for, for a short while, as a host's
    /// background workers would.
    pub fn work(&mut self) {
        let began = Instant::now();
        while began.elapsed() < WORK_BUDGET {
            let job = match &mut self.job {
                Some(job) => job,
                None => match self.move_catalogs.take_job() {
                    Some(job) => self.job.insert(JobUnderWay::begin(job)),
                    None => return,
                },
            };
            if let Some(result) = job.step() {
                self.job = None;
                self.move_catalogs.complete(result);
            }
        }
    }

    /// Does what this host does once a loop: answers files and works a little.
    pub fn serve(&mut self) {
        self.answer_files();
        self.work();
    }

    /// Moves `step` on once with the files that came, then asks for what it lacks.
    pub fn poll<S: LoadStep>(&mut self, step: &mut S) -> Result<Progress<S::Output>, LoadError> {
        let progress = step.poll(&mut self.files)?;
        self.answer_files();
        Ok(progress)
    }

    /// Polls `step` to its end, answering everything it asks for at once: for what is loaded
    /// before the bot is in touch with anyone.
    pub fn load<S: LoadStep>(&mut self, step: &mut S) -> Result<S::Output, LoadError> {
        loop {
            if let Progress::Done(output) = self.poll(step)? {
                return Ok(output);
            }
            self.work();
        }
    }
}
