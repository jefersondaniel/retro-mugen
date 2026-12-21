//! [`HeldDirections`]: the directions a computer player's hands held lately, in order.
//!
//! A character's commands read a player's buttons over some ticks, not one. Directions held
//! for one thing, a motion, a guard, a crouch, are still read when a button is pressed for
//! another, and with it they can make a motion the button wasn't pressed for. So what the
//! hands held lately is kept, each set of directions once for as long as it was held, so that
//! a press is known beforehand to make such a motion.

use mugen_input::{ButtonSet, PlayerButton};

/// How many sets of directions held one after another are kept: more than a motion of the
/// longest kind holds, two quarter circles one after the other, with a guard or a crouch
/// before them.
pub const DIRECTIONS_KEPT: usize = 8;

const DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);

/// One set of directions, held from one tick to another without a change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct HeldRun {
    directions: ButtonSet,
    /// The player's tick it was last held on.
    last_held: u32,
}

/// The directions its hands held lately, the newest last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeldDirections {
    runs: [HeldRun; DIRECTIONS_KEPT],
    /// Where the next set goes: the place of the oldest.
    next: u8,
}

impl Default for HeldDirections {
    fn default() -> Self {
        Self::NONE
    }
}

impl HeldDirections {
    /// Nothing held yet.
    pub const NONE: Self = Self {
        runs: [HeldRun {
            directions: ButtonSet::EMPTY,
            last_held: 0,
        }; DIRECTIONS_KEPT],
        next: 0,
    };

    /// Its hands held `held` on its player's tick `tick`. Holding nothing ends what was held.
    pub fn held(&mut self, held: ButtonSet, tick: u32) {
        let directions = held.intersection(DIRECTIONS);
        if directions.is_empty() {
            return;
        }
        let newest = (self.next as usize + DIRECTIONS_KEPT - 1) % DIRECTIONS_KEPT;
        let run = &mut self.runs[newest];
        if run.directions == directions && run.last_held.wrapping_add(1) == tick {
            run.last_held = tick;
            return;
        }
        self.runs[self.next as usize] = HeldRun {
            directions,
            last_held: tick,
        };
        self.next = (self.next + 1) % DIRECTIONS_KEPT as u8;
    }

    /// Whether the sets of `wanted`, in order, can be read among the directions held or let go
    /// on or after the tick `since`, followed by those of `then`: each found later than the
    /// one before it, whatever else was held in between. A set let go is read on the tick
    /// after it was last held, as a command that asks for it to be let go reads it.
    pub fn lead_to(&self, wanted: &[ButtonSet], since: u32, then: impl Iterator<Item = ButtonSet>) -> bool {
        let mut wanted = wanted.iter().filter(|directions| !directions.is_empty()).peekable();
        let held = (0..DIRECTIONS_KEPT)
            .map(|place| self.runs[(self.next as usize + place) % DIRECTIONS_KEPT])
            .filter(|run| {
                !run.directions.is_empty() && run.last_held.wrapping_add(1).wrapping_sub(since) < u32::MAX / 2
            })
            .map(|run| run.directions)
            .chain(then.map(|held| held.intersection(DIRECTIONS)));
        for directions in held {
            if wanted.peek().is_some_and(|next| **next == directions) {
                wanted.next();
            }
        }
        wanted.peek().is_none()
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.next as u32);
        for run in &self.runs {
            fold(run.directions.bits() as u32);
            fold(run.last_held);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);
    const DOWN_FORWARD: ButtonSet = DOWN.with(PlayerButton::Right);
    const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
    const PUNCH: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::X);
    const QUARTER: [ButtonSet; 3] = [DOWN, DOWN_FORWARD, FORWARD];

    #[test]
    fn directions_held_lately_are_read_in_order_with_what_is_held_after_them() {
        let mut held = HeldDirections::default();
        for (tick, buttons) in [DOWN, ButtonSet::EMPTY, DOWN_FORWARD, FORWARD, FORWARD.union(PUNCH)]
            .into_iter()
            .enumerate()
        {
            held.held(buttons, 10 + tick as u32);
        }
        let nothing = || std::iter::empty();
        assert!(held.lead_to(&QUARTER, 10, nothing()));
        assert!(
            held.lead_to(&QUARTER, 11, nothing()),
            "down was let go on the tick asked for"
        );
        assert!(
            !held.lead_to(&QUARTER, 12, nothing()),
            "down was let go before the tick asked for"
        );
        assert!(!held.lead_to(&[FORWARD, DOWN], 10, nothing()), "not in the order held");
        // A crouch after it leaves the motion where it was; and down held now begins one.
        assert!(held.lead_to(&QUARTER, 10, [DOWN].into_iter()));
        assert!(held.lead_to(&[DOWN], 30, [DOWN].into_iter()));
        assert!(!held.lead_to(&QUARTER, 30, [DOWN].into_iter()));
    }

    #[test]
    fn a_set_held_over_many_ticks_is_one_and_room_goes_to_the_newest() {
        let mut held = HeldDirections::default();
        for tick in 0..DIRECTIONS_KEPT as u32 * 4 {
            held.held(FORWARD, tick);
        }
        assert!(held.lead_to(&[FORWARD], 0, std::iter::empty()));
        let after = DIRECTIONS_KEPT as u32 * 4;
        for (step, directions) in QUARTER.iter().cycle().take(DIRECTIONS_KEPT).enumerate() {
            held.held(*directions, after + 2 * step as u32);
        }
        assert!(held.lead_to(&QUARTER, after, std::iter::empty()));
        assert!(
            !held.lead_to(&[FORWARD, DOWN, DOWN, DOWN, DOWN], 0, std::iter::empty()),
            "the oldest made room"
        );
    }
}
