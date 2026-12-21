//! [`BackgroundWork`]: the kinds of work a fight has done away from the game's thread, each
//! a strategy of its own, and what each comes to ([`WorkedOut`]).
//!
//! - A character's move catalog, from what its files say ([`MoveCatalogWork`]).
//! - A character's rehearsal: its moves tried in a fight of its own ([`RehearsalWork`]).
//!
//! A kind is a plain value that says everything its work reads, so that it can cross to a
//! worker with a memory of its own, and a strategy that does it a bounded step at a time
//! ([`WorkSteps`]). Whatever else is to be worked out of characters in a fight nobody watches
//! is one more kind here, carried and waited for like these.

use mugen_characters::jump_in_facts::JumpInFacts;
use mugen_characters::landing_facts::LandingFacts;
use mugen_characters::{MoveCatalog, MoveMeasurements};

use super::move_catalog_work::MoveCatalogWork;
use super::rehearsal_work::{RehearsalSteps, RehearsalWork};

/// Work being done, a bounded step at a time. A worker heeds nothing else while a step runs:
/// neither a job that was let go of, nor its host shutting down.
pub(crate) trait WorkSteps {
    /// Does the next step. What it all came to, once that was the last: it isn't asked again.
    fn step(&mut self) -> Option<WorkedOut>;
}

/// Something to work out away from the game's thread. A catalog's input is boxed: it is
/// far larger than what a rehearsal is asked with, and it is boxed once taken up anyway.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum BackgroundWork {
    MoveCatalog(Box<MoveCatalogWork>),
    Rehearsal(RehearsalWork),
}

/// What a piece of work came to.
// One is made a job, and handed over a few times on its way back: a box would only allocate.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum WorkedOut {
    MoveCatalog(MoveCatalog),
    Rehearsal(Rehearsed),
}

/// What a character's rehearsal measured, with its jump-ins and its landings, rehearsed after it
/// on the catalog as it will be.
#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Rehearsed {
    pub measurements: MoveMeasurements,
    pub jump_ins: JumpInFacts,
    pub landing: LandingFacts,
}

/// A piece of work taken up, with what it keeps from one step to the next.
///
/// Both are boxed: a rehearsal holds its fights, which are far larger than a catalog's input,
/// and a job under way is moved about as one value.
pub(crate) enum WorkUnderWay {
    MoveCatalog(Box<MoveCatalogWork>),
    Rehearsal(Box<RehearsalSteps>),
}

impl BackgroundWork {
    /// Takes the work up. Nothing of it is done yet beyond getting ready.
    pub(crate) fn begin(self) -> WorkUnderWay {
        match self {
            Self::MoveCatalog(work) => WorkUnderWay::MoveCatalog(work),
            Self::Rehearsal(work) => WorkUnderWay::Rehearsal(Box::new(RehearsalSteps::new(work))),
        }
    }
}

impl WorkSteps for WorkUnderWay {
    fn step(&mut self) -> Option<WorkedOut> {
        match self {
            Self::MoveCatalog(work) => work.step(),
            Self::Rehearsal(steps) => steps.step(),
        }
    }
}
