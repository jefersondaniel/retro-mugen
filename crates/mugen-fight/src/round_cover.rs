//! What a round covers the screen with: its [`RoundFade`] as it starts and ends, and the
//! [`SkipBars`] of a press that skips its intro. The bars can close while it still fades in.

/// How long the round's fade in and fade out last, each. Follows Ikemen-GO's default.
pub(crate) const ROUND_FADE_TIME: i32 = 30;
/// What Ikemen-GO counts a fade's darkness in: levels from clear, 0, to black.
const DARKEST_LEVEL: f64 = 255.0;
/// How many ticks a fade in holds black before it lightens, past its first: Ikemen-GO counts a
/// fade in from the tick before.
const FADE_IN_HELD_TICKS: i32 = 1;

/// The round's fade: the whole screen comes out of black as the round starts, or goes to black as
/// it ends, over [`ROUND_FADE_TIME`]. It steps on every tick, slow motion or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RoundFade {
    direction: FadeDirection,
    ticks: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FadeDirection {
    OutOfBlack,
    ToBlack,
}

impl RoundFade {
    pub const fn out_of_black() -> Self {
        Self {
            direction: FadeDirection::OutOfBlack,
            ticks: 0,
        }
    }

    pub const fn to_black() -> Self {
        Self {
            direction: FadeDirection::ToBlack,
            ticks: 0,
        }
    }

    /// One to black that has got there.
    pub const fn black() -> Self {
        Self {
            direction: FadeDirection::ToBlack,
            ticks: ROUND_FADE_TIME,
        }
    }

    /// How dark it makes the screen on the tick shown, from 0, as it is, to 1, black.
    ///
    /// Follows Ikemen-GO, in whole levels of 255: going to black it darkens by the share of its
    /// time gone, cut down; out of black it lightens the same way counted from the tick before, so
    /// it is black on its first two ticks.
    pub fn darkness(&self) -> f32 {
        let levels_after = |ticks: i32| DARKEST_LEVEL * f64::from(ticks) / f64::from(ROUND_FADE_TIME);
        let level = match self.direction {
            FadeDirection::ToBlack => levels_after(self.ticks),
            FadeDirection::OutOfBlack => DARKEST_LEVEL - levels_after(self.ticks - FADE_IN_HELD_TICKS),
        };
        (level.floor().clamp(0.0, DARKEST_LEVEL) / DARKEST_LEVEL) as f32
    }

    /// The next tick of it, `None` once it has run its time, when it goes.
    pub fn stepped(self) -> Option<Self> {
        (self.ticks < ROUND_FADE_TIME).then_some(Self {
            ticks: self.ticks + 1,
            ..self
        })
    }
}

/// The black bars a skipped intro closes from the top and the bottom until they meet, and which
/// open again after. They say nothing of the skip itself: the round's stage does. They step on
/// every tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SkipBars {
    direction: BarsDirection,
    /// How long they take, each way.
    time: i32,
    ticks: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BarsDirection {
    Closing,
    Opening,
}

impl SkipBars {
    pub const fn closing_over(time: i32) -> Self {
        Self {
            direction: BarsDirection::Closing,
            time,
            ticks: 0,
        }
    }

    pub const fn opening_over(time: i32) -> Self {
        Self {
            direction: BarsDirection::Opening,
            time,
            ticks: 0,
        }
    }

    /// The bars that open again once these have closed, over as long. `None` while they are still
    /// closing, and for bars that open.
    pub fn opening_again(&self) -> Option<Self> {
        let closed = self.direction == BarsDirection::Closing && !self.are_moving();
        closed.then_some(Self::opening_over(self.time))
    }

    /// Whether they are still closing or opening.
    pub fn are_moving(&self) -> bool {
        self.ticks < self.time
    }

    /// How far they have closed on the tick shown, from 0 to 1, where they meet: by the share of
    /// their time gone. Follows Ikemen-GO. Bars of no time are already where they go.
    pub fn closed(&self) -> f32 {
        let ticks_closed = match self.direction {
            BarsDirection::Closing => self.ticks,
            BarsDirection::Opening => self.time - self.ticks,
        };
        match self.direction {
            BarsDirection::Closing if self.time <= 0 => 1.0,
            BarsDirection::Opening if self.time <= 0 => 0.0,
            _ => (f64::from(ticks_closed) / f64::from(self.time)) as f32,
        }
    }

    /// The next tick of them, `None` once they have run their time, when they go.
    pub fn stepped(self) -> Option<Self> {
        self.are_moving().then_some(Self {
            ticks: self.ticks + 1,
            ..self
        })
    }
}

crate::digest_variants!(FadeDirection {
    OutOfBlack => 0,
    ToBlack => 1,
});
crate::digest_fields!(RoundFade { direction, ticks });
crate::digest_variants!(BarsDirection {
    Closing => 0,
    Opening => 1,
});
crate::digest_fields!(SkipBars { direction, time, ticks });

#[cfg(test)]
mod tests {
    use super::*;

    /// The `bars` on each tick they last, the first before they step.
    fn by_tick(bars: SkipBars) -> impl Iterator<Item = SkipBars> {
        std::iter::successors(Some(bars), |bars| bars.stepped())
    }

    /// The levels of darkness, of 255, on each tick of `fade`.
    fn levels(fade: RoundFade) -> Vec<i32> {
        std::iter::successors(Some(fade), |fade| fade.stepped())
            .map(|fade| (fade.darkness() * DARKEST_LEVEL as f32).round() as i32)
            .collect()
    }

    #[test]
    fn a_fade_to_black_darkens_by_whole_levels_to_black() {
        let levels = levels(RoundFade::to_black());
        // 255 levels over 30 ticks: 8.5 a tick, cut down.
        assert_eq!(levels[..5], [0, 8, 17, 25, 34]);
        assert_eq!(levels[28..], [238, 246, 255]);
    }

    #[test]
    fn a_fade_out_of_black_is_black_on_its_first_two_ticks_then_lightens() {
        let levels = levels(RoundFade::out_of_black());
        assert_eq!(levels[..5], [255, 255, 246, 238, 229]);
        assert_eq!(levels[28..], [25, 17, 8]);
    }

    #[test]
    fn bars_close_and_open_by_the_share_of_their_time() {
        let shares = |bars: SkipBars| -> Vec<f32> { by_tick(bars).map(|bars| bars.closed()).collect() };
        assert_eq!(shares(SkipBars::closing_over(4)), [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(shares(SkipBars::opening_over(4)), [1.0, 0.75, 0.5, 0.25, 0.0]);
        assert_eq!(shares(SkipBars::closing_over(0)), [1.0], "already closed");
        assert_eq!(shares(SkipBars::opening_over(0)), [0.0], "already open");
    }

    #[test]
    fn only_bars_that_have_closed_open_again() {
        let opens = |bars: SkipBars| -> Vec<_> { by_tick(bars).map(|bars| bars.opening_again()).collect() };
        let opening = Some(SkipBars::opening_over(2));
        assert_eq!(opens(SkipBars::closing_over(2)), [None, None, opening]);
        assert_eq!(opens(SkipBars::opening_over(2)), [None; 3]);
    }
}
