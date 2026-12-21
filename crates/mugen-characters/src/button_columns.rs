//! What each move of a catalog's buttons are, in columns by the move's place, for whoever asks
//! of one move which others its buttons are also the buttons of ([`ButtonColumns`]): the moves
//! made by the very same frames from the same stance, and what the last frame of each motion
//! holds. Asking it of every other move, frame by frame, is a read of the whole catalog for
//! each move asked about.
//!
//! Worked out once the catalog's moves are laid out, and again when a rehearsal adds moves,
//! from their frames, so no part of the digest: the frames are.

use std::collections::HashMap;

use mugen_input::ButtonSet;

use crate::MoveCatalog;

/// Each move's buttons, by its place.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ButtonColumns {
    /// The next move made from the same stance by the very same frames, and on round to the
    /// first of them after the last: the move itself where no other is.
    pub next_twin: Vec<u16>,
    /// What the last frame of each motion holds, a move of two frames or more; nothing for a
    /// move of fewer.
    pub motion_ends_holding: Vec<ButtonSet>,
}

/// The fewest frames a motion has: directions before its last frame.
const MOTION_FRAMES: u16 = 2;

impl ButtonColumns {
    /// The columns of `catalog`'s moves.
    pub(crate) fn of(catalog: &MoveCatalog) -> Self {
        let moves = catalog.moves();
        let mut next_twin: Vec<u16> = (0..moves.len() as u16).collect();
        let mut alike: HashMap<_, Vec<u16>> = HashMap::new();
        for (place, profile) in moves.iter().enumerate() {
            alike
                .entry((profile.stance, catalog.frames_of(profile)))
                .or_default()
                .push(place as u16);
        }
        for twins in alike.values() {
            for (place, twin) in twins.iter().enumerate() {
                next_twin[*twin as usize] = twins[(place + 1) % twins.len()];
            }
        }
        let motion_ends_holding = (moves.iter())
            .map(|profile| {
                let frames = catalog.frames_of(profile);
                match frames.last() {
                    Some(last) if profile.frame_count >= MOTION_FRAMES => last.held,
                    _ => ButtonSet::EMPTY,
                }
            })
            .collect();
        Self {
            next_twin,
            motion_ends_holding,
        }
    }

    /// The other moves made from the same stance as the one at `index` by its very frames.
    /// None where the columns don't reach it.
    pub fn twins_of(&self, index: u16) -> impl Iterator<Item = u16> + '_ {
        let mut next = self.next_twin.get(index as usize).copied().unwrap_or(index);
        std::iter::from_fn(move || {
            if next == index {
                return None;
            }
            let twin = next;
            next = self.next_twin[twin as usize];
            Some(twin)
        })
    }
}
