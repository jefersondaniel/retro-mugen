//! Takes what the game needs worked out of its characters, their move catalogs and their
//! rehearsals, to background workers of the engine's, and brings what it comes to back
//! ([`MoveCatalogWorker`], [`MoveCatalogCourier`]).
//!
//! The workers are the engine's own: threads on the desktop, Android, iOS and libretro, Web
//! Workers in a browser. They are required. The game works none of this out itself, so on a
//! host whose workers would run on the game's thread, as in a browser that can't start a Web
//! Worker, the courier keeps no worker, sends nothing and tells the game's desk that the host
//! can't work in the background ([`WorkersWanted`]): fights then don't start, and the game
//! says why. The game waits at loading for each result, so when one comes back, and from
//! which worker, changes nothing in a fight.
//!
//! A worker does a job a bounded step at a time, a message each, because it heeds nothing
//! while a message is handled: the engine waits for the message under way before it shuts
//! down, and a job of a fight that was left is let go of between two steps. A whole
//! rehearsal in one message would be seconds of that on a slow phone.

use engine::{Outbox, Worker, WorkerHandle, WorkerStatus, Workers};
use retro_mugen_game::{BackgroundJob, BackgroundResult, JobTag, JobUnderWay, MoveCatalogDesk};

/// How many workers the game's jobs are spread over. Two, so that the two characters of a
/// fight are rehearsed side by side. More would help only a fight of more than two characters
/// none of which was rehearsed before, and each costs: in a browser every worker holds a copy
/// of the game's memory for as long as the game runs, and on a phone a worker at work is a
/// core the game's own thread and its sound share with it.
pub const WORKER_COUNT: usize = 2;

/// How many messages a worker has at most, handled or waiting: the step it is doing and one
/// behind it. With one waiting, a worker goes from a step to the next without waiting for
/// the game's next frame; with no more than one, it gets to a job that was let go of, or
/// stops with its host, after two steps at most.
const STEPS_IN_FLIGHT: usize = 2;

/// What the game is told of a host whose workers don't run in the background.
const NOT_IN_THE_BACKGROUND: &str = "background workers can't run here";

/// What the courier sends a worker.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum WorkerRequest {
    /// A job to take up, in place of whatever the worker had under way, and do the first step
    /// of. Boxed: a job is far larger than the other requests.
    Begin(Box<BackgroundJob>),
    /// The next step of the job with this tag, when that is the one under way.
    Continue(JobTag),
    /// Nobody waits for the job under way any more: the worker lets go of it.
    LetGo,
}

/// Does the game's jobs, one at a time and a step a message. It keeps nothing between jobs.
#[derive(Default)]
pub struct MoveCatalogWorker {
    under_way: Option<JobUnderWay>,
}

impl Worker for MoveCatalogWorker {
    const NAME: &'static str = "move-catalogs";
    type Start = ();
    type In = WorkerRequest;
    type Out = BackgroundResult;

    fn start(_start: (), _out: &mut Outbox<BackgroundResult>) -> anyhow::Result<Self> {
        Ok(Self::default())
    }

    fn receive(&mut self, request: WorkerRequest, out: &mut Outbox<BackgroundResult>) -> anyhow::Result<()> {
        match request {
            WorkerRequest::Begin(job) => self.under_way = Some(JobUnderWay::begin(*job)),
            WorkerRequest::Continue(tag) => {
                // A step asked for before the job ended, or before another took its place.
                if self.under_way.as_ref().map(JobUnderWay::tag) != Some(tag) {
                    return Ok(());
                }
            }
            WorkerRequest::LetGo => {
                self.under_way = None;
                return Ok(());
            }
        }
        if let Some(result) = self.under_way.as_mut().and_then(JobUnderWay::step) {
            // The job goes before its result does, with what it held: where the worker
            // shares the game's memory, the character it rehearsed is the game's alone again
            // by the time the game has the result.
            self.under_way = None;
            out.send(result);
        }
        Ok(())
    }
}

/// Where the game's jobs may be worked out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkersWanted {
    /// Off the game's thread only, which is how the game is run. Where the engine's workers
    /// would run on the game's thread, none is started and the game is told that the host
    /// can't work in the background.
    InTheBackground,
    /// Wherever the engine runs its workers, the calling thread too: for tests, which run
    /// them with `Workers::inline` so that every message is encoded as a browser's is.
    Anywhere,
}

/// A worker, and the job it has.
struct BusyWorker {
    handle: WorkerHandle<MoveCatalogWorker>,
    carried: Option<JobTag>,
}

impl BusyWorker {
    /// Brings what the worker finished to `desk`, and keeps it at work. False when the worker
    /// failed: whoever waited for its job is told, and the worker goes.
    fn carry(&mut self, desk: &mut MoveCatalogDesk) -> bool {
        for result in self.handle.messages() {
            if self.carried == Some(result.tag) {
                self.carried = None;
            }
            desk.complete(result);
        }
        if let WorkerStatus::Failed(reason) = self.handle.status() {
            if let Some(tag) = self.carried.take() {
                desk.fail(tag, reason);
            }
            return false;
        }
        let let_go = self.carried.is_some_and(|tag| !desk.waits_for(tag));
        if let_go {
            self.carried = None;
        }
        if self.carried.is_none() {
            match desk.take_job() {
                Some(job) => self.begin(job, desk),
                // Its next job would take the place of the one let go of; with none, it is told.
                None if let_go => drop(self.handle.send(WorkerRequest::LetGo)),
                None => {}
            }
        }
        if let Some(tag) = self.carried {
            while self.handle.pending() < STEPS_IN_FLIGHT {
                if self.handle.send(WorkerRequest::Continue(tag)).is_err() {
                    break;
                }
            }
        }
        true
    }

    fn begin(&mut self, job: BackgroundJob, desk: &mut MoveCatalogDesk) {
        let tag = job.tag;
        // The job is with the worker or with nobody: it is never done here in its place.
        match self.handle.send(WorkerRequest::Begin(Box::new(job))) {
            Ok(()) => self.carried = Some(tag),
            Err(error) => desk.fail(tag, error.to_string()),
        }
    }
}

/// Carries jobs from the game's desk to the workers and results back, once a frame.
pub struct MoveCatalogCourier {
    wanted: WorkersWanted,
    worker_count: usize,
    workers: Vec<BusyWorker>,
}

impl MoveCatalogCourier {
    /// A courier for `worker_count` workers, one at least ([`WORKER_COUNT`] is the game's),
    /// which works where `wanted` says. What the jobs come to doesn't depend on how many
    /// workers there are.
    pub fn new(wanted: WorkersWanted, worker_count: usize) -> Self {
        let worker_count = worker_count.max(1);
        Self {
            wanted,
            worker_count,
            workers: Vec::with_capacity(worker_count),
        }
    }

    /// Brings what the workers finished to `desk`, and takes each free worker its next job.
    /// The workers are started on the first call, and one that failed is started again. On a
    /// host that can't do this work in the background, or can't start a worker, the desk is
    /// closed instead, with the reason, and nothing is carried from then on.
    pub fn update(&mut self, desk: &mut MoveCatalogDesk, workers: &mut Workers) {
        if desk.closed_because().is_some() {
            return;
        }
        if !self.may_work(workers) {
            return self.close(desk, NOT_IN_THE_BACKGROUND.to_string());
        }
        while self.workers.len() < self.worker_count {
            match workers.spawn::<MoveCatalogWorker>(()) {
                Ok(handle) => self.workers.push(BusyWorker { handle, carried: None }),
                Err(error) => return self.close(desk, format!("a background worker couldn't start: {error}")),
            }
        }
        // A browser finds out that it can't start a worker as it tries, or once the worker
        // was to have started. Nothing of a job has run on the game's thread by then, and
        // letting go of the workers here keeps it so.
        if !self.may_work(workers) {
            return self.close(desk, NOT_IN_THE_BACKGROUND.to_string());
        }
        self.workers.retain_mut(|worker| worker.carry(desk));
    }

    fn may_work(&self, workers: &Workers) -> bool {
        self.wanted == WorkersWanted::Anywhere || workers.run_in_background()
    }

    fn close(&mut self, desk: &mut MoveCatalogDesk, reason: String) {
        // Dropping a worker's handle stops it.
        self.workers.clear();
        desk.close(reason);
    }
}
