//! [`PastSituations`]: the situation a computer player was in on each of the last ticks.
//!
//! The opponent is read late. What it is seen to begin, it began in the situation of the tick
//! the sight is of, not in the one the player is in when it reads it: so the last situations
//! are kept for as long as sights are.

use crate::{TacticalContext, SIGHTS_KEPT};

/// What is noted in the place of a situation for a tick nobody fought on: an intro, a win
/// pose, the time between two rounds.
const NOT_FOUGHT: u8 = u8::MAX;

/// The situation the player was in on each of the last [`SIGHTS_KEPT`] ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PastSituations {
    /// By their indexes, [`NOT_FOUGHT`] for a tick nobody fought on.
    situations: [u8; SIGHTS_KEPT],
    /// Where the next goes.
    next: u8,
}

impl Default for PastSituations {
    fn default() -> Self {
        Self {
            situations: [NOT_FOUGHT; SIGHTS_KEPT],
            next: 0,
        }
    }
}

impl PastSituations {
    /// Takes note of the situation the player is in on this tick, and of whether the tick is
    /// `fought`.
    pub fn note(&mut self, context: TacticalContext, fought: bool) {
        self.situations[self.next as usize] = if fought { context.index() as u8 } else { NOT_FOUGHT };
        self.next = (self.next + 1) % SIGHTS_KEPT as u8;
    }

    /// The situation the player was in `ticks` ago, asked on a tick whose own situation
    /// isn't noted yet. `None` when nobody fought on that tick: in an intro an opponent
    /// stands there because it can do nothing else, which says nothing of what it does.
    pub fn ago(&self, ticks: u32) -> Option<TacticalContext> {
        let ago = (ticks as usize).clamp(1, SIGHTS_KEPT);
        let index = self.situations[(self.next as usize + SIGHTS_KEPT - ago) % SIGHTS_KEPT];
        (index != NOT_FOUGHT).then(|| TacticalContext::from_index(index as usize))
    }

    /// Forgets everything, as when a new opponent walks in.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for situations in self.situations.chunks(4) {
            fold(situations.iter().fold(0, |folded, index| folded << 8 | *index as u32));
        }
        fold(self.next as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How late the hardest level sees, in ticks.
    const DELAY: u32 = 15;

    #[test]
    fn a_sight_read_late_is_of_the_situation_of_its_own_tick() {
        let far = TacticalContext::new(false, false, false);
        let near = TacticalContext::new(true, false, false);
        let mut past = PastSituations::default();
        assert_eq!(past.ago(DELAY), None, "nothing was fought yet");
        past.note(far, true);
        for _ in 0..DELAY - 1 {
            past.note(near, true);
        }
        // On the tick after those, a sight that is DELAY ticks old is of the first.
        assert_eq!(past.ago(DELAY), Some(far));
        past.note(near, true);
        assert_eq!(past.ago(DELAY), Some(near));
    }

    #[test]
    fn a_tick_nobody_fought_on_has_no_situation() {
        let far = TacticalContext::new(false, false, false);
        let mut past = PastSituations::default();
        for _ in 0..2 * SIGHTS_KEPT {
            past.note(far, false);
        }
        assert_eq!(past.ago(DELAY), None);
        past.note(far, true);
        assert_eq!(past.ago(1), Some(far));
        assert_eq!(past.ago(2), None);
    }
}
