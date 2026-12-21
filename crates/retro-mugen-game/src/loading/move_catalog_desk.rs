//! [`MoveCatalogDesk`]: where what a fight needs worked out of its characters is asked for
//! and comes back: their move catalogs, and their rehearsals.
//!
//! Working a catalog out goes through every command and state of a character, and a rehearsal
//! is some thousands of ticks of a fight of its own: far more than the frames of a loading
//! screen have room for, on any device. So loading leaves each as a job here, the host carries
//! the jobs to its background workers and brings the results back, and the fight doesn't start
//! until they are here: loading waits at that barrier, whatever the frame.
//!
//! Background workers are required. Nothing here works a job out, and no part of the game
//! does it in a worker's place: a host that can't work in the background says so
//! ([`close`](MoveCatalogDesk::close)), and whoever waits for a job is told why it will never
//! come, as it is told when a worker failed at one. The fight then doesn't start.
//!
//! What a job comes to is a plain function of what it is made from, so which worker does it,
//! and when it is done, changes nothing in it. Nothing is ever taken because it happened to
//! be ready, and a result that isn't the one waited for is dropped: each job has a
//! [`JobTag`] no other job has.
//!
//! A rehearsed catalog is kept for the rest of the run ([`RehearsedCatalogs`]).

use std::sync::Arc;

use mugen_characters::{CharacterData, MoveCatalog, MoveCatalogInput};

use super::background_job::{BackgroundJob, BackgroundResult, JobTag};
use super::background_work::{BackgroundWork, Rehearsed, WorkedOut};
use super::move_catalog_work::MoveCatalogWork;
use super::rehearsal_work::RehearsalWork;
use super::{LoadError, RehearsedCatalogs};

/// What became of the jobs, for whoever checks that every one is done once and none is taken
/// twice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DeskCounters {
    /// Catalogs the host's workers worked out.
    pub catalogs: u32,
    /// Rehearsals the host's workers did.
    pub rehearsed: u32,
    /// Characters whose rehearsed catalog was already kept.
    pub rehearsals_kept: u32,
    /// Results dropped: no job waited for them.
    pub dropped: u32,
    /// Jobs a worker failed at.
    pub failed: u32,
}

enum Stage {
    /// Nobody has taken it yet.
    Waiting(BackgroundWork),
    /// The host took it to a worker.
    WithTheHost,
    /// Boxed: a catalog with its measurements is far larger than nothing at all.
    Done(Box<WorkedOut>),
    /// The worker that had it failed, and said this.
    Failed(String),
}

struct Entry {
    tag: JobTag,
    stage: Stage,
}

/// The jobs asked for, and where each one is.
#[derive(Default)]
pub struct MoveCatalogDesk {
    generation: u32,
    next_sequence: u32,
    entries: Vec<Entry>,
    /// Why no job will be done, once the host has said that it can't work in the background.
    closed: Option<String>,
    /// The catalogs of the characters rehearsed in this run of the game: a character is
    /// rehearsed once, and letting go of what was asked for lets go of none of them.
    pub rehearsed: RehearsedCatalogs,
    pub counters: DeskCounters,
}

impl MoveCatalogDesk {
    /// Asks for the catalog made from `input`. The tag is what to take it with.
    pub fn ask_for_catalog(&mut self, input: MoveCatalogInput) -> JobTag {
        self.ask(BackgroundWork::MoveCatalog(Box::new(MoveCatalogWork { input })))
    }

    /// Asks for the rehearsal of `character`, whose catalog is the one its files give, for a
    /// game `game_width` wide. The tag is what to take its measurements with.
    pub fn ask_for_rehearsal(&mut self, character: Arc<CharacterData>, game_width: u32) -> JobTag {
        self.ask(BackgroundWork::Rehearsal(RehearsalWork { character, game_width }))
    }

    fn ask(&mut self, work: BackgroundWork) -> JobTag {
        let tag = JobTag {
            generation: self.generation,
            sequence: self.next_sequence,
        };
        self.next_sequence += 1;
        self.entries.push(Entry {
            tag,
            stage: Stage::Waiting(work),
        });
        tag
    }

    /// The next job nobody has taken, for a worker of the host's that is free: jobs go out in
    /// the order they were asked for.
    pub fn take_job(&mut self) -> Option<BackgroundJob> {
        if self.closed.is_some() {
            return None;
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| matches!(entry.stage, Stage::Waiting(_)))?;
        let Stage::Waiting(work) = std::mem::replace(&mut entry.stage, Stage::WithTheHost) else {
            return None;
        };
        Some(BackgroundJob { tag: entry.tag, work })
    }

    /// Whether the job the host took with `tag` is still waited for. One that isn't was let
    /// go of, and its worker can let go of it too.
    pub fn waits_for(&self, tag: JobTag) -> bool {
        self.with_the_host(tag).is_some()
    }

    /// The host brings a result. One nothing waits for is dropped: its job was let go of, or
    /// it came twice.
    pub fn complete(&mut self, result: BackgroundResult) {
        let Some(index) = self.with_the_host(result.tag) else {
            self.counters.dropped += 1;
            return;
        };
        match result.worked_out {
            WorkedOut::MoveCatalog(_) => self.counters.catalogs += 1,
            WorkedOut::Rehearsal(_) => self.counters.rehearsed += 1,
        }
        self.entries[index].stage = Stage::Done(Box::new(result.worked_out));
    }

    /// The host says the worker that had the job with `tag` failed at it, and why. Whoever
    /// waits for the job is told.
    pub fn fail(&mut self, tag: JobTag, reason: String) {
        if let Some(index) = self.with_the_host(tag) {
            self.entries[index].stage = Stage::Failed(reason);
            self.counters.failed += 1;
        }
    }

    /// Where the job the host took with `tag` is, while it is waited for.
    fn with_the_host(&self, tag: JobTag) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.tag == tag && matches!(entry.stage, Stage::WithTheHost))
    }

    /// The host says that it can't work in the background, and why. No job is done from here
    /// on, and whoever waits for one, now or later, is told.
    pub fn close(&mut self, reason: String) {
        self.closed.get_or_insert(reason);
    }

    /// Why no job will be done, once the host has said that it can't work in the background.
    pub fn closed_because(&self) -> Option<&str> {
        self.closed.as_deref()
    }

    /// The catalog asked for with `tag`, once it is here. It is given once. The error says
    /// why it will never be.
    pub fn take_catalog(&mut self, tag: JobTag) -> Result<Option<MoveCatalog>, LoadError> {
        match self.take(tag)? {
            Some(WorkedOut::MoveCatalog(catalog)) => Ok(Some(catalog)),
            Some(WorkedOut::Rehearsal(_)) => Err(another_kind()),
            None => Ok(None),
        }
    }

    /// What the rehearsal asked for with `tag` measured, with the jump-ins and landings
    /// rehearsed after it, once it is here. It is given once. The error says why it will never
    /// be.
    pub fn take_rehearsed(&mut self, tag: JobTag) -> Result<Option<Rehearsed>, LoadError> {
        match self.take(tag)? {
            Some(WorkedOut::Rehearsal(rehearsed)) => Ok(Some(rehearsed)),
            Some(WorkedOut::MoveCatalog(_)) => Err(another_kind()),
            None => Ok(None),
        }
    }

    fn take(&mut self, tag: JobTag) -> Result<Option<WorkedOut>, LoadError> {
        if let Some(reason) = &self.closed {
            return Err(LoadError::NoBackgroundWork { reason: reason.clone() });
        }
        let Some(index) = self.entries.iter().position(|entry| entry.tag == tag) else {
            return Ok(None);
        };
        if matches!(self.entries[index].stage, Stage::Waiting(_) | Stage::WithTheHost) {
            return Ok(None);
        }
        match self.entries.swap_remove(index).stage {
            Stage::Done(worked_out) => Ok(Some(*worked_out)),
            Stage::Failed(reason) => Err(LoadError::BackgroundWorkFailed { reason }),
            Stage::Waiting(_) | Stage::WithTheHost => Ok(None),
        }
    }

    /// Lets go of everything asked for: whoever asked is gone. What the host still brings for
    /// those jobs is dropped.
    pub fn let_go(&mut self) {
        self.entries.clear();
        self.generation += 1;
    }

    /// How many jobs are asked for and not taken yet.
    pub fn outstanding(&self) -> usize {
        self.entries.len()
    }
}

/// A result of one kind came back for a job of another: its worker isn't the game's own.
fn another_kind() -> LoadError {
    LoadError::BackgroundWorkFailed {
        reason: "a result of another kind came back".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(game_width: u32) -> MoveCatalogInput {
        MoveCatalogInput {
            commands: Default::default(),
            analysis: Default::default(),
            actions: Vec::new(),
            scale: 1.0,
            game_width,
            body_height: 60,
            body_edges: None,
        }
    }

    #[test]
    fn with_nobody_to_carry_it_a_job_waits_and_nothing_works_it_out() {
        let mut desk = MoveCatalogDesk::default();
        let tag = desk.ask_for_catalog(input(320));
        for _ in 0..3 {
            assert_eq!(desk.take_catalog(tag), Ok(None), "the barrier holds");
        }
        assert_eq!(desk.outstanding(), 1);
        assert_eq!(desk.counters, DeskCounters::default());
    }

    #[test]
    fn jobs_go_out_in_order_and_loading_waits_for_each() {
        let mut desk = MoveCatalogDesk::default();
        let first = desk.ask_for_catalog(input(320));
        let second = desk.ask_for_catalog(input(640));
        // A host with two workers takes both.
        let first_job = desk.take_job().unwrap();
        let second_job = desk.take_job().unwrap();
        assert_eq!((first_job.tag, second_job.tag), (first, second));
        assert!(desk.take_job().is_none(), "both are out");
        assert!(desk.waits_for(first) && desk.waits_for(second));
        assert_eq!(
            desk.take_catalog(first),
            Ok(None),
            "the barrier holds until the result is here"
        );
        // Whichever worker finishes first, each result is its own job's.
        desk.complete(second_job.run());
        assert_eq!(desk.take_catalog(first), Ok(None));
        assert_eq!(desk.take_catalog(second), Ok(Some(MoveCatalog::build(&input(640)))));
        desk.complete(first_job.run());
        assert_eq!(desk.take_catalog(first), Ok(Some(MoveCatalog::build(&input(320)))));
        assert_eq!(desk.take_catalog(first), Ok(None), "given once");
        assert_eq!(desk.counters.catalogs, 2);
        assert_eq!(desk.outstanding(), 0);
    }

    #[test]
    fn a_result_nothing_waits_for_is_dropped() {
        let mut desk = MoveCatalogDesk::default();
        let old = desk.ask_for_catalog(input(320));
        let old_job = desk.take_job().unwrap();
        // The fight is left before it loaded, and another asks for the same character.
        desk.let_go();
        assert!(!desk.waits_for(old), "its worker can let go of it");
        let new = desk.ask_for_catalog(input(320));
        assert_ne!(old, new);
        desk.complete(old_job.run());
        assert_eq!(desk.counters.dropped, 1, "stale");
        assert_eq!(
            desk.take_catalog(new),
            Ok(None),
            "the new job still waits for its own result"
        );
        let new_job = desk.take_job().unwrap();
        let result = new_job.run();
        desk.complete(result.clone());
        desk.complete(result);
        assert_eq!(desk.counters.dropped, 2, "the same result twice");
        assert!(desk.take_catalog(new).unwrap().is_some());
        // A result for a job never asked for.
        let never_asked = BackgroundJob {
            tag: JobTag {
                generation: 9,
                sequence: 9,
            },
            work: BackgroundWork::MoveCatalog(Box::new(MoveCatalogWork { input: input(1) })),
        };
        desk.complete(never_asked.run());
        assert_eq!(desk.counters.dropped, 3);
    }

    #[test]
    fn a_job_its_worker_failed_at_tells_whoever_waits_why() {
        let mut desk = MoveCatalogDesk::default();
        let tag = desk.ask_for_catalog(input(480));
        let job = desk.take_job().unwrap();
        desk.fail(tag, "panicked: out of range".to_string());
        assert_eq!(
            desk.take_catalog(tag),
            Err(LoadError::BackgroundWorkFailed {
                reason: "panicked: out of range".to_string()
            })
        );
        assert_eq!(desk.counters.failed, 1);
        // What the worker may still bring is not waited for, and nothing works it out instead.
        desk.complete(job.run());
        assert_eq!(desk.counters.dropped, 1);
        assert_eq!(desk.counters.catalogs, 0);
        assert_eq!(desk.outstanding(), 0, "told once");
    }

    #[test]
    fn a_host_that_cant_work_in_the_background_closes_the_desk_for_good() {
        let mut desk = MoveCatalogDesk::default();
        let before = desk.ask_for_catalog(input(320));
        desk.close("background workers can't run here".to_string());
        desk.close("said again".to_string());
        assert_eq!(desk.closed_because(), Some("background workers can't run here"));
        assert!(desk.take_job().is_none(), "nothing goes out");
        let after = desk.ask_for_catalog(input(640));
        for tag in [before, after] {
            assert_eq!(
                desk.take_catalog(tag),
                Err(LoadError::NoBackgroundWork {
                    reason: "background workers can't run here".to_string()
                })
            );
        }
        assert_eq!(desk.counters, DeskCounters::default(), "and nothing was worked out");
    }

    #[test]
    fn a_result_of_another_kind_is_a_failure() {
        let mut desk = MoveCatalogDesk::default();
        let tag = desk.ask_for_catalog(input(320));
        desk.take_job().unwrap();
        desk.complete(BackgroundResult {
            tag,
            worked_out: WorkedOut::Rehearsal(Rehearsed::default()),
        });
        assert!(matches!(
            desk.take_catalog(tag),
            Err(LoadError::BackgroundWorkFailed { .. })
        ));
    }
}
