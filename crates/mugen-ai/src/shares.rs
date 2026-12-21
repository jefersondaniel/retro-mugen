//! [`Shares`]: how likely each commitment is taken to be, got ready to weigh outcomes by.

use crate::commitment::Distribution;
use crate::exchange::WINDOW;
use crate::planner::SURE;
use crate::{Commitment, Divisor};

/// How likely each [`Commitment`] is taken to be, with what every candidate of a decision
/// is weighed by worked out once: what the shares add up to, with and without "nothing".
///
/// They depend on the opponent's character, on the situation and, for a player that learns,
/// on what the opponent was seen to begin there: a player works one out for each situation
/// when it meets its opponent's character, and again for a situation when a count of it
/// changes. No decision does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shares {
    /// The share of each commitment, by its index.
    pub each: Distribution,
    total: Divisor,
    /// What all but "nothing" add up to, when that is anything.
    others: Divisor,
    has_others: bool,
    nothing_that_begins: i32,
    hits_back: i32,
    stays_put: i32,
}

impl Default for Shares {
    /// No share for anything.
    fn default() -> Self {
        Self::of([0; Commitment::COUNT])
    }
}

impl Shares {
    pub fn of(each: Distribution) -> Self {
        let total = each.iter().map(|share| *share as i32).sum::<i32>().max(1);
        let nothing = each[Commitment::Nothing.index()] as i32;
        let others = total - nothing;
        let punishing: i32 = Commitment::PUNISHING
            .iter()
            .map(|commitment| each[commitment.index()] as i32)
            .sum();
        let guard = each[Commitment::Guard.index()] as i32;
        // What they add up to is got ready first, and divides what is worked out here too.
        let whole = Divisor::of(total);
        Self {
            each,
            total: whole,
            others: Divisor::of(others),
            has_others: others > 0,
            nothing_that_begins: whole.divide(nothing * others),
            hits_back: whole.divide(punishing * SURE),
            stays_put: whole.divide((nothing + guard) * SURE),
        }
    }

    /// The share of "nothing".
    pub fn nothing(&self) -> i32 {
        self.each[Commitment::Nothing.index()] as i32
    }

    /// Whether anything but "nothing" has a share.
    pub fn has_others(&self) -> bool {
        self.has_others
    }

    /// Of the share of "nothing", the part that would begin something in a window as long
    /// again: as much of it as the others have of the whole.
    pub fn nothing_that_begins(&self) -> i32 {
        self.nothing_that_begins
    }

    /// How often, in 256ths, the opponent answers a guarded attack by hitting back: the
    /// share of the commitments that do.
    pub fn hits_back(&self) -> i32 {
        self.hits_back
    }

    /// How likely the opponent is, in 256ths, to be where and as it is seen `ticks` from
    /// now: to begin nothing that moves it or hits, window after window.
    pub fn stays_put_for(&self, ticks: i32) -> i32 {
        let mut chance = SURE;
        for _ in 0..ticks / WINDOW {
            chance = chance * self.stays_put / SURE;
        }
        // Part of a window: as much of what a whole one takes off.
        let part = (SURE - self.stays_put) * (ticks % WINDOW) / WINDOW;
        chance * (SURE - part) / SURE
    }

    /// `sum`, which was added up with every share, over what they add up to.
    pub fn of_total(&self, sum: i32) -> i32 {
        self.total.divide(sum)
    }

    /// `sum`, which was added up with every share but that of "nothing", over what those
    /// add up to.
    pub fn of_others(&self, sum: i32) -> i32 {
        self.others.divide(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TacticalContext;

    #[test]
    fn what_is_got_ready_is_what_dividing_gives() {
        let all = [true; Commitment::COUNT];
        let mut no_throw = all;
        no_throw[Commitment::Throw.index()] = false;
        for can in [all, no_throw] {
            for index in 0..TacticalContext::COUNT {
                let each = TacticalContext::from_index(index).known_beforehand(&can);
                let shares = Shares::of(each);
                let total: i32 = each.iter().map(|share| *share as i32).sum();
                let others = total - shares.nothing();
                assert!(shares.has_others());
                assert_eq!(shares.nothing_that_begins(), shares.nothing() * others / total);
                for sum in [-3_000_000, -4_097, -1, 0, 1, 4_095, 4_096, 977_123, 20_000_000] {
                    assert_eq!(shares.of_total(sum), sum / total);
                    assert_eq!(shares.of_others(sum), sum / others);
                }
            }
        }
    }

    #[test]
    fn staying_put_gets_less_likely_window_after_window() {
        let mut each = [0; Commitment::COUNT];
        each[Commitment::Nothing.index()] = 600;
        each[Commitment::Guard.index()] = 400;
        each[Commitment::Strike.index()] = 700;
        each[Commitment::Jump.index()] = 300;
        // Half of the time it begins nothing that moves it or hits.
        let shares = Shares::of(each);
        assert_eq!(shares.stays_put_for(0), SURE);
        assert_eq!(shares.stays_put_for(WINDOW / 2), SURE * 3 / 4);
        assert_eq!(shares.stays_put_for(WINDOW), SURE / 2);
        assert_eq!(shares.stays_put_for(2 * WINDOW), SURE / 4);
        let mut last = SURE;
        for ticks in 0..6 * WINDOW {
            let chance = shares.stays_put_for(ticks);
            assert!(chance <= last && chance >= 0, "{ticks} ticks: {chance} after {last}");
            last = chance;
        }

        // One that only ever waits or guards is where it is seen for as long as one looks.
        each[Commitment::Strike.index()] = 0;
        each[Commitment::Jump.index()] = 0;
        assert_eq!(Shares::of(each).stays_put_for(10 * WINDOW), SURE);
    }

    #[test]
    fn shares_of_nothing_at_all_divide_by_one() {
        let shares = Shares::default();
        assert_eq!(shares.of_total(-12), -12);
        assert_eq!(shares.of_others(-12), -12);
        assert_eq!(shares.nothing_that_begins(), 0);
    }
}
