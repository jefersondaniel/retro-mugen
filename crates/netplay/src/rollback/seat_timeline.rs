//! [`SeatTimeline`]: one seat's buttons, tick by tick: those that arrived, how far they are
//! confirmed, and those a tick was last run with.

use mugen_input::ButtonSet;

/// Ticks of buttons a seat keeps. The session never needs more than its prediction window and
/// twice its input delay past its confirmed tick (the other peer runs as far ahead of what it
/// has confirmed of ours, and plays its buttons that much later), which at their maxima is 61
/// ticks; this is room for that and for buttons the other peer has not acknowledged yet. A power
/// of two, so that finding a tick's slot is a mask.
pub(crate) const INPUT_RING_TICKS: u32 = 128;
const INPUT_RING_MASK: u32 = INPUT_RING_TICKS - 1;
const _: () = assert!(INPUT_RING_TICKS.is_power_of_two());

/// A slot that holds no tick yet.
const NO_TICK: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct ArrivedButtons {
    tick: u32,
    buttons: ButtonSet,
}

/// What [`SeatTimeline::record`] did with a tick's buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Recorded {
    /// They are new and kept.
    Kept,
    /// The tick's buttons were already known.
    AlreadyKnown,
    /// The tick is too far ahead to keep without losing one still needed; the other peer sends
    /// it again.
    TooFarAhead,
}

#[derive(Clone)]
pub(crate) struct SeatTimeline {
    arrived: [ArrivedButtons; INPUT_RING_TICKS as usize],
    /// The buttons each tick was last run with, real or predicted.
    used: [ButtonSet; INPUT_RING_TICKS as usize],
    /// Every tick below this has arrived.
    confirmed_until: u32,
    /// The buttons of tick `confirmed_until − 1`, what a missing tick is predicted as. Kept apart
    /// because its slot may be taken by a tick a whole ring later.
    last_confirmed: ButtonSet,
}

impl SeatTimeline {
    /// A timeline whose ticks below `input_delay` are known to hold no buttons: nothing pressed
    /// before the match plays in it.
    pub(crate) fn new(input_delay: u32) -> Self {
        let mut timeline = Self {
            arrived: [ArrivedButtons {
                tick: NO_TICK,
                buttons: ButtonSet::EMPTY,
            }; INPUT_RING_TICKS as usize],
            used: [ButtonSet::EMPTY; INPUT_RING_TICKS as usize],
            confirmed_until: input_delay,
            last_confirmed: ButtonSet::EMPTY,
        };
        for tick in 0..input_delay {
            timeline.arrived[slot(tick)] = ArrivedButtons {
                tick,
                buttons: ButtonSet::EMPTY,
            };
        }
        timeline
    }

    /// Every tick below this has arrived.
    pub(crate) fn confirmed_until(&self) -> u32 {
        self.confirmed_until
    }

    /// Keeps `tick`'s buttons, unless they are known or `tick` is a whole ring or more past
    /// `keep_from`, the first tick still needed.
    pub(crate) fn record(&mut self, tick: u32, buttons: ButtonSet, keep_from: u32) -> Recorded {
        if tick < self.confirmed_until || self.arrived[slot(tick)].tick == tick {
            return Recorded::AlreadyKnown;
        }
        if u64::from(tick) >= u64::from(keep_from) + u64::from(INPUT_RING_TICKS) {
            return Recorded::TooFarAhead;
        }
        self.arrived[slot(tick)] = ArrivedButtons { tick, buttons };
        // The last tick a `u32` numbers is never confirmed: it is what an empty slot holds, and a
        // match would have to run for two years to reach it.
        while self.confirmed_until < NO_TICK {
            let Some(confirmed) = self.arrived_at(self.confirmed_until) else {
                break;
            };
            self.last_confirmed = confirmed;
            self.confirmed_until += 1;
        }
        Recorded::Kept
    }

    fn arrived_at(&self, tick: u32) -> Option<ButtonSet> {
        let arrived = self.arrived[slot(tick)];
        (arrived.tick == tick).then_some(arrived.buttons)
    }

    /// The buttons of `tick`, real when they have arrived and predicted otherwise. `tick` is one
    /// the session still keeps.
    pub(crate) fn buttons(&self, tick: u32) -> ButtonSet {
        self.arrived_at(tick).unwrap_or(self.last_confirmed)
    }

    /// The buttons of `tick`, kept as what the tick was run with.
    pub(crate) fn use_for(&mut self, tick: u32) -> ButtonSet {
        let buttons = self.buttons(tick);
        self.used[slot(tick)] = buttons;
        buttons
    }

    /// The buttons `tick` was last run with.
    pub(crate) fn used(&self, tick: u32) -> ButtonSet {
        self.used[slot(tick)]
    }
}

fn slot(tick: u32) -> usize {
    (tick & INPUT_RING_MASK) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_input::PlayerButton;

    const DELAY: u32 = 2;

    fn pressed(button: PlayerButton) -> ButtonSet {
        ButtonSet::EMPTY.with(button)
    }

    #[test]
    fn confirms_only_ticks_that_arrived_in_a_row() {
        let mut timeline = SeatTimeline::new(DELAY);
        assert_eq!(timeline.confirmed_until(), DELAY);
        assert_eq!(timeline.record(DELAY + 1, pressed(PlayerButton::B), 0), Recorded::Kept);
        assert_eq!(timeline.confirmed_until(), DELAY);
        assert_eq!(timeline.record(DELAY, pressed(PlayerButton::A), 0), Recorded::Kept);
        assert_eq!(timeline.confirmed_until(), DELAY + 2);
        assert_eq!(timeline.record(DELAY, ButtonSet::EMPTY, 0), Recorded::AlreadyKnown);
    }

    #[test]
    fn predicts_a_missing_tick_as_the_last_confirmed() {
        let mut timeline = SeatTimeline::new(DELAY);
        assert_eq!(timeline.buttons(0), ButtonSet::EMPTY);
        timeline.record(DELAY, pressed(PlayerButton::A), 0);
        timeline.record(DELAY + 2, pressed(PlayerButton::C), 0);
        assert_eq!(timeline.buttons(DELAY + 1), pressed(PlayerButton::A));
        assert_eq!(timeline.buttons(DELAY + 2), pressed(PlayerButton::C));
    }

    #[test]
    fn keeps_nothing_a_ring_past_what_is_needed() {
        let mut timeline = SeatTimeline::new(DELAY);
        let far = DELAY + INPUT_RING_TICKS;
        assert_eq!(timeline.record(far, ButtonSet::EMPTY, DELAY), Recorded::TooFarAhead);
        assert_eq!(timeline.record(far - 1, ButtonSet::EMPTY, DELAY), Recorded::Kept);
        assert_eq!(
            timeline.record(u32::MAX - 1, ButtonSet::EMPTY, u32::MAX - 2),
            Recorded::Kept
        );
    }
}
