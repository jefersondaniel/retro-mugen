//! [`FightInput`]: the buttons each root player holds on a tick.

use mugen_input::{ButtonSet, PlayerInput};

use crate::MOST_ROOT_PLAYERS;

/// What each root player holds on a tick, by its slot: its person's buttons, or the computer's for
/// one the computer plays, with what was held on the tick before. A helper with `keyctrl` reads
/// its root's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightInput {
    /// By root slot. Past the last root player, nothing is held.
    pub players: [PlayerInput; MOST_ROOT_PLAYERS],
}

impl FightInput {
    /// The next tick's, on which each root player holds what `held` says.
    pub fn next(&self, held: [ButtonSet; MOST_ROOT_PLAYERS]) -> Self {
        Self {
            players: std::array::from_fn(|slot| self.players[slot].next(held[slot])),
        }
    }
}

crate::digest_fields!(FightInput { players });
