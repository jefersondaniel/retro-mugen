//! [`MoveCatalogWork`]: working a character's move catalog out from what its files say.

use mugen_characters::{MoveCatalog, MoveCatalogInput};

use super::background_work::{WorkSteps, WorkedOut};

/// A character's move catalog to work out. It goes through every command and state of the
/// character once, which is one step: the slowest phone takes a fraction of a second over it.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct MoveCatalogWork {
    pub input: MoveCatalogInput,
}

impl WorkSteps for MoveCatalogWork {
    fn step(&mut self) -> Option<WorkedOut> {
        Some(WorkedOut::MoveCatalog(MoveCatalog::build(&self.input)))
    }
}
