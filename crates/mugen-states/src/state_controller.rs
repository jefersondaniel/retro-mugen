//! [`StateController`]: a `[State]` section.

use crate::{ControllerKind, Persistence};

/// A controller of a state.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateController {
    pub kind: ControllerKind,
    pub persistence: Persistence,
    /// The cell that holds the `Time` it can next fire at. `None` when it can fire on every
    /// tick, as nearly all do.
    pub held_until_cell: Option<u16>,
    /// `ignorehitpause`: it also runs during a hit pause.
    pub ignores_hit_pause: bool,
}
