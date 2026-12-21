//! [`SeenWindow`]: the opponent seen held in a finishing window, as a person watching the
//! screen sees it.
//!
//! A window is a state of the opponent's own that its own character's rehearsal measured to
//! hold it without control until it dies ([`FinishingWindows`](mugen_characters::FinishingWindows)).
//! So it is looked up in the catalog of the character seen, never in the player's own: a
//! character whose own states throw it out of a state another is held in has no window there,
//! by its own measurement. It is seen as late as the level sees: the opponent in that state of
//! its own, attacking with nothing, for at least [`WINDOW_SEEN_TICKS`]. That it has no control
//! there and is alive is what the state is: the measurement saw it held without control until
//! it died, and its death a state of another number, or the round's end. How long is
//! left of it is what was measured, less what the opponent has been seen in it, less the
//! level's delay. A helper of the enemy's standing in for it is never seen in a window, whatever
//! state it is in: the window is the enemy's own.

use mugen_characters::MoveCatalog;
use mugen_expressions::MoveType;

use crate::OpponentSight;

/// How many ticks running the opponent is seen in a window before it is taken for one: two, so
/// that a state passed through on the way somewhere else isn't.
pub const WINDOW_SEEN_TICKS: i32 = 2;

/// The opponent seen in a finishing window of its character's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SeenWindow {
    /// The state it is held in.
    pub state: i32,
    /// How many ticks it is held in it from now, as its rehearsal measured: 0 or less once that
    /// has run out.
    pub ticks_left: i32,
}

impl SeenWindow {
    /// The window `seen` shows its opponent in, `delay` ticks ago, as `theirs`, its character's
    /// catalog, measured it. `None` when it shows none.
    pub fn of(seen: &OpponentSight, theirs: &MoveCatalog, delay: i32) -> Option<Self> {
        // Only the enemy's own body is held in a window of its own: a helper standing in for it
        // runs states of its own, whatever their numbers.
        if seen.stands_in {
            return None;
        }
        let body = &seen.body;
        // Looked up first: most catalogs have no window, and the rest isn't looked at then.
        let window = theirs.finishing_windows().window(body.state)?;
        let attacking = body.move_type == MoveType::Attack || seen.attack_area.is_shown();
        let something_hits = seen.all_hazards().any(|hazard| hazard.hits);
        if !body.in_own_states || attacking || something_hits {
            return None;
        }
        let seen_for = body.state_time as i32 + 1;
        if seen_for < WINDOW_SEEN_TICKS {
            return None;
        }
        Some(Self {
            state: body.state,
            ticks_left: window.held_in_it as i32 - body.state_time as i32 - delay,
        })
    }
}
