//! [`BackgroundJob`]: a piece of work on its way to a background worker, the [`JobTag`] that
//! tells it from every other, what comes back ([`BackgroundResult`]), and the job as a worker
//! holds it while it does it ([`JobUnderWay`]).

use super::background_work::{BackgroundWork, WorkSteps, WorkUnderWay, WorkedOut};

/// What tells a job from every other: one made for a fight that was left, or an earlier one
/// for the same character.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
pub struct JobTag {
    /// Counts the times everything asked for was let go of, as when a fight is left before
    /// it loaded.
    pub generation: u32,
    /// Counts the jobs of a run of the game.
    pub sequence: u32,
}

/// Something to work out away from the game's thread.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct BackgroundJob {
    pub tag: JobTag,
    pub work: BackgroundWork,
}

/// What a job came to, for the job with its tag.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct BackgroundResult {
    pub tag: JobTag,
    pub worked_out: WorkedOut,
}

impl BackgroundJob {
    /// Does the whole job on the spot, step after step. The game never does: this is how a
    /// test or a tool stands in for a host's workers.
    pub fn run(self) -> BackgroundResult {
        let mut job = JobUnderWay::begin(self);
        loop {
            if let Some(result) = job.step() {
                return result;
            }
        }
    }
}

/// A job a worker has taken up and not finished.
pub struct JobUnderWay {
    tag: JobTag,
    work: WorkUnderWay,
}

impl JobUnderWay {
    /// Takes `job` up. Nothing of it is done yet beyond getting ready.
    pub fn begin(job: BackgroundJob) -> Self {
        Self {
            tag: job.tag,
            work: job.work.begin(),
        }
    }

    pub fn tag(&self) -> JobTag {
        self.tag
    }

    /// Does the next step of it, which is bounded: a worker asked to let a job go, or to
    /// stop, does so between two steps. The result, once that was the last step: the job is
    /// over then, and isn't stepped again.
    pub fn step(&mut self) -> Option<BackgroundResult> {
        let worked_out = self.work.step()?;
        Some(BackgroundResult {
            tag: self.tag,
            worked_out,
        })
    }
}
