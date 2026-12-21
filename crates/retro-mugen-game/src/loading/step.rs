//! The pieces every loading step is made of: [`Progress`], the
//! [`LoadStep`] trait and the [`Slot`] a step lives in.

use mugen_file_system::FileCache;

use super::LoadError;

/// How far a step has got: still waiting for files, or done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress<T> {
    Waiting,
    Done(T),
}

impl<T> Progress<T> {
    pub fn is_done(&self) -> bool {
        matches!(self, Progress::Done(_))
    }

    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Progress<U> {
        match self {
            Progress::Waiting => Progress::Waiting,
            Progress::Done(value) => Progress::Done(change(value)),
        }
    }
}

/// One piece of loading. It never blocks: each call moves it on with the
/// files the cache has, requests the ones it lacks, and returns. The game
/// polls it again on a later frame until it is done.
pub trait LoadStep {
    type Output;

    /// Moves the step on. Once it returns [`Progress::Done`], it is not
    /// polled again.
    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<Self::Output>, LoadError>;
}

/// Where a step lives while it loads, then where its result waits to be
/// taken.
pub enum Slot<S: LoadStep> {
    /// The step can't start yet: it needs what an earlier step reads.
    NotStarted,
    Loading(S),
    Loaded(S::Output),
}

impl<S: LoadStep> Slot<S> {
    /// Starts the step with `start` if it has not started yet, then moves
    /// it on.
    pub fn poll_with(
        &mut self,
        files: &mut FileCache,
        start: impl FnOnce() -> S,
    ) -> Result<Progress<&S::Output>, LoadError> {
        if let Slot::NotStarted = self {
            *self = Slot::Loading(start());
        }
        self.poll(files)
    }

    /// Moves a started step on.
    pub fn poll(&mut self, files: &mut FileCache) -> Result<Progress<&S::Output>, LoadError> {
        if let Slot::Loading(step) = self {
            if let Progress::Done(output) = step.poll(files)? {
                *self = Slot::Loaded(output);
            }
        }
        Ok(match self {
            Slot::NotStarted => panic!("a step is started before it is polled"),
            Slot::Loading(_) => Progress::Waiting,
            Slot::Loaded(output) => Progress::Done(output),
        })
    }

    /// What it loaded, while it waits to be taken.
    pub fn loaded_mut(&mut self) -> Option<&mut S::Output> {
        match self {
            Slot::Loaded(output) => Some(output),
            Slot::NotStarted | Slot::Loading(_) => None,
        }
    }

    /// Moves the result out, leaving the slot empty. Only called once every
    /// step reported it is done.
    pub fn take_loaded(&mut self) -> S::Output {
        match std::mem::replace(self, Slot::NotStarted) {
            Slot::Loaded(output) => output,
            _ => panic!("a step is taken only once it is loaded"),
        }
    }
}
