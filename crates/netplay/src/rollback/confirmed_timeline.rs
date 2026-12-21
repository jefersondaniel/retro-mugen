//! [`ConfirmedTimeline`]: every seat's confirmed buttons for the latest ticks, what a replay is
//! written from.

use std::ops::Range;

use mugen_input::ButtonSet;

use crate::rollback::simulation::INPUT_SEATS;

/// Ticks of confirmed buttons a session keeps: a little over a minute at 60 ticks a second, so a
/// game that writes a replay reads them at least that often. 32 KiB for four seats. A power of
/// two, so that finding a tick's slot is a mask.
pub const CONFIRMED_HISTORY_TICKS: u32 = 4096;
const CONFIRMED_HISTORY_MASK: u32 = CONFIRMED_HISTORY_TICKS - 1;
const _: () = assert!(CONFIRMED_HISTORY_TICKS.is_power_of_two());

/// Every seat's buttons on one confirmed tick. Seats nobody holds hold none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConfirmedInput {
    pub tick: u32,
    pub buttons: [ButtonSet; INPUT_SEATS],
}

#[derive(Clone)]
pub(crate) struct ConfirmedTimeline {
    buttons: Vec<[ButtonSet; INPUT_SEATS]>,
    /// Every tick below this is confirmed and written.
    confirmed_until: u32,
}

impl ConfirmedTimeline {
    pub(crate) fn new() -> Self {
        Self {
            buttons: vec![[ButtonSet::EMPTY; INPUT_SEATS]; CONFIRMED_HISTORY_TICKS as usize],
            confirmed_until: 0,
        }
    }

    /// Writes the next tick, `confirmed_until`.
    pub(crate) fn push(&mut self, buttons: [ButtonSet; INPUT_SEATS]) {
        self.buttons[(self.confirmed_until & CONFIRMED_HISTORY_MASK) as usize] = buttons;
        self.confirmed_until += 1;
    }

    pub(crate) fn confirmed_until(&self) -> u32 {
        self.confirmed_until
    }

    /// The oldest tick still kept.
    pub(crate) fn oldest_kept(&self) -> u32 {
        self.confirmed_until.saturating_sub(CONFIRMED_HISTORY_TICKS)
    }

    /// The ticks of `ticks` that are confirmed and still kept, in order.
    pub(crate) fn inputs(&self, ticks: Range<u32>) -> impl Iterator<Item = ConfirmedInput> + '_ {
        let start = ticks.start.max(self.oldest_kept());
        let end = ticks.end.min(self.confirmed_until);
        (start..end).map(|tick| ConfirmedInput {
            tick,
            buttons: self.buttons[(tick & CONFIRMED_HISTORY_MASK) as usize],
        })
    }
}
