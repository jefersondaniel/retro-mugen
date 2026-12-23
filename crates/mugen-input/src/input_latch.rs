//! [`InputLatch`]: keeps a frame's input until a tick has seen it.
//!
//! The game runs whole ticks, usually 60 a second, so on a display faster than that some
//! frames run no tick at all. A key tapped during such a frame would never
//! reach a tick; the latch carries it to the next tick that runs.

use crate::FrameInput;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct InputLatch {
    /// What frames that ran no tick saw since the last tick.
    carried: FrameInput,
}

impl InputLatch {
    /// Keeps the input of a frame that ran no tick.
    pub fn carry(&mut self, input: FrameInput) {
        self.carried = self.carried.union(input);
    }

    /// The input for the next tick: anything carried, which is then cleared so it counts once,
    /// plus this frame's.
    pub fn take(&mut self, input: FrameInput) -> FrameInput {
        let combined = self.carried.union(input);
        self.carried = FrameInput::default();
        combined
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ButtonSet, PlayerButton};

    #[test]
    fn a_tap_on_a_frame_without_a_tick_reaches_the_next_tick_once() {
        let tap = FrameInput {
            held: [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY],
            pause_held: true,
            ..FrameInput::NONE
        };
        let mut latch = InputLatch::default();
        latch.carry(tap);
        assert_eq!(latch.take(FrameInput::default()), tap);
        assert_eq!(latch.take(FrameInput::default()), FrameInput::default());
    }
}
