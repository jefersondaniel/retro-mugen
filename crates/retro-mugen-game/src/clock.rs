//! The ticks the game logic runs, whatever the frame rate: 60 a second, or a fight's own rate.

use std::time::Duration;

use mugen_config::MINIMUM_TICKS_PER_SECOND;

/// The fewest ticks a second any rate runs at: as few as a fight may, and never under one, the
/// floor Ikemen-GO keeps, so a tick always has a length.
const FEWEST_TICKS_PER_SECOND: u32 = if MINIMUM_TICKS_PER_SECOND > 1 {
    MINIMUM_TICKS_PER_SECOND
} else {
    1
};

/// M.U.G.E.N runs 60 ticks per second; storyboard and animation times are
/// counted in these ticks. Every screen but a fight runs at this rate.
pub const TICKS_PER_SECOND: u32 = 60;

const NANOSECONDS_PER_SECOND: u64 = 1_000_000_000;

/// How long one tick lasts at 60 ticks a second.
pub const TICK: Duration = TickRate::NORMAL.tick();

/// The most ticks one frame may run at 60 ticks a second, so a long pause does not make the
/// game race to catch up: 100 ms of game time. Other rates allow the same game time.
const MAXIMUM_TICKS_PER_FRAME: u32 = 6;

/// How fast ticks run: how long each lasts, and how many one frame may run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TickRate {
    ticks_per_second: u32,
    tick: Duration,
    most_ticks_per_frame: u32,
}

impl TickRate {
    /// 60 ticks a second.
    pub const NORMAL: TickRate = TickRate::new(TICKS_PER_SECOND);

    /// `ticks_per_second`, raised to the fewest a game runs at when it is slower.
    pub const fn new(ticks_per_second: u32) -> Self {
        let ticks_per_second = at_least_the_minimum(ticks_per_second);
        Self {
            ticks_per_second,
            // Whole nanoseconds, so time adds up exactly; a tick is under a nanosecond short.
            tick: Duration::from_nanos(NANOSECONDS_PER_SECOND / ticks_per_second as u64),
            most_ticks_per_frame: MAXIMUM_TICKS_PER_FRAME
                .saturating_mul(ticks_per_second)
                .div_ceil(TICKS_PER_SECOND),
        }
    }

    pub const fn ticks_per_second(&self) -> u32 {
        self.ticks_per_second
    }

    /// How long one tick lasts.
    pub const fn tick(&self) -> Duration {
        self.tick
    }

    /// How long `ticks` ticks last.
    pub fn duration(&self, ticks: u32) -> Duration {
        self.tick * ticks
    }
}

impl Default for TickRate {
    /// [`TickRate::NORMAL`].
    fn default() -> Self {
        Self::NORMAL
    }
}

/// The rate a requested one runs at: a rate slower than [`FEWEST_TICKS_PER_SECOND`] is raised to
/// it, whatever made it that slow, and a faster one is kept. Only the speed changes: ticks still
/// count as ticks. Follows Ikemen-GO, whose only floor is one tick a second. The stock `mugen.cfg`
/// advises against a `GameSpeed` under 10, but one written runs as it is.
const fn at_least_the_minimum(ticks_per_second: u32) -> u32 {
    if ticks_per_second < FEWEST_TICKS_PER_SECOND {
        FEWEST_TICKS_PER_SECOND
    } else {
        ticks_per_second
    }
}

/// Milliseconds in a second, which counts over some time are brought to.
const MILLISECONDS_PER_SECOND: u64 = 1_000;

/// How many a second `count` over `time` is, rounded. Over no time it is none.
pub fn per_second(count: u32, time: Duration) -> u32 {
    let milliseconds = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
    if milliseconds == 0 {
        return 0;
    }
    let rounded = (u64::from(count) * MILLISECONDS_PER_SECOND + milliseconds / 2) / milliseconds;
    u32::try_from(rounded).unwrap_or(u32::MAX)
}

/// Turns frame times, which vary, into a whole number of ticks at the rate the screen asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TickClock {
    unspent: Duration,
    rate: TickRate,
}

impl TickClock {
    /// Adds a frame's duration and returns how many ticks to run, each lasting a tick at
    /// `ticks_per_second`, raised to the fewest a game runs at when it is slower. Time left over
    /// carries to the next frame, whatever its rate.
    pub fn advance(&mut self, frame: Duration, ticks_per_second: u32) -> u32 {
        // The rate is worked out again only when it changes: it takes divisions.
        if at_least_the_minimum(ticks_per_second) != self.rate.ticks_per_second {
            self.rate = TickRate::new(ticks_per_second);
        }
        let TickRate {
            tick,
            most_ticks_per_frame,
            ..
        } = self.rate;
        self.unspent += frame;
        let mut ticks = 0;
        while self.unspent >= tick && ticks < most_ticks_per_frame {
            self.unspent -= tick;
            ticks += 1;
        }
        // A frame too long to catch up on drops what it couldn't run. Reaching the most ticks
        // with less than a tick left isn't falling behind: at slow rates one tick may be the most.
        if self.unspent >= tick {
            self.unspent = Duration::ZERO;
        }
        ticks
    }

    /// The rate the last frame ran at.
    pub fn rate(&self) -> TickRate {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many ticks `seconds` of frames, each `frame` long, run at `ticks_per_second`.
    fn ticks_in(seconds: u32, frame: Duration, ticks_per_second: u32) -> u32 {
        let mut clock = TickClock::default();
        let frames = Duration::from_secs(seconds as u64).as_nanos() / frame.as_nanos();
        (0..frames).map(|_| clock.advance(frame, ticks_per_second)).sum()
    }

    #[test]
    fn keeps_the_remainder_between_frames() {
        let mut clock = TickClock::default();
        assert_eq!(clock.advance(Duration::from_millis(10), TICKS_PER_SECOND), 0);
        assert_eq!(clock.advance(Duration::from_millis(10), TICKS_PER_SECOND), 1);
        assert_eq!(clock.advance(Duration::from_millis(30), TICKS_PER_SECOND), 2);
        assert_eq!(
            clock.advance(Duration::from_secs(1), TICKS_PER_SECOND),
            MAXIMUM_TICKS_PER_FRAME
        );
        assert_eq!(clock.advance(Duration::ZERO, TICKS_PER_SECOND), 0);
    }

    #[test]
    fn runs_as_many_ticks_a_second_as_asked_whatever_the_frame_rate() {
        let display_frame = Duration::from_nanos(NANOSECONDS_PER_SECOND / 60);
        let slow_display_frame = Duration::from_millis(40);
        for ticks_per_second in [60, 85, 15] {
            for frame in [display_frame, slow_display_frame, Duration::from_millis(7)] {
                let ticks = ticks_in(10, frame, ticks_per_second);
                assert!(
                    ticks.abs_diff(10 * ticks_per_second) <= 1,
                    "{ticks_per_second} a second, {frame:?} frames: {ticks} in 10 s"
                );
            }
        }
        assert_eq!(TickRate::new(85).tick(), Duration::from_nanos(11_764_705));
        assert_eq!(TickRate::NORMAL.tick(), TICK);
    }

    #[test]
    fn never_runs_fewer_ticks_a_second_than_the_fewest() {
        for too_slow in [0, 1, FEWEST_TICKS_PER_SECOND - 1] {
            assert_eq!(
                TickRate::new(too_slow).ticks_per_second(),
                FEWEST_TICKS_PER_SECOND,
                "{too_slow} a second"
            );
            assert_eq!(TickRate::new(too_slow), TickRate::new(FEWEST_TICKS_PER_SECOND));
            let mut clock = TickClock::default();
            clock.advance(Duration::ZERO, too_slow);
            assert_eq!(clock.rate().ticks_per_second(), FEWEST_TICKS_PER_SECOND);
            let ticks = ticks_in(10, Duration::from_millis(7), too_slow);
            assert!(
                ticks.abs_diff(10 * FEWEST_TICKS_PER_SECOND) <= 1,
                "{too_slow} a second runs {ticks} in 10 s"
            );
        }
        // The fewest itself, and anything faster, are kept: there is no most.
        for kept in [FEWEST_TICKS_PER_SECOND, TICKS_PER_SECOND, 1000] {
            assert_eq!(TickRate::new(kept).ticks_per_second(), kept);
        }
        assert!(FEWEST_TICKS_PER_SECOND >= MINIMUM_TICKS_PER_SECOND.max(1));
    }

    #[test]
    fn a_frame_catches_up_the_same_game_time_at_any_rate() {
        let long_pause = Duration::from_secs(1);
        let most = |ticks_per_second| TickClock::default().advance(long_pause, ticks_per_second);
        assert_eq!(most(60), MAXIMUM_TICKS_PER_FRAME);
        assert_eq!(most(85), 9, "8.5 rounded up");
        assert_eq!(most(105), 11);
        assert_eq!(most(15), 2);
        assert_eq!(most(10), 1);
    }

    #[test]
    fn time_left_over_carries_across_a_change_of_rate() {
        let mut clock = TickClock::default();
        assert_eq!(clock.advance(Duration::from_millis(15), TICKS_PER_SECOND), 0);
        // 15 ms are left over: at 85 a second, a tick lasts under 12.
        assert_eq!(clock.advance(Duration::ZERO, 85), 1);
        assert_eq!(clock.rate().ticks_per_second(), 85);
    }
}
