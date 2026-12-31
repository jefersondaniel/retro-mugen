//! [`FrameRateMeter`]: how many frames were drawn in the last second, on any screen, when the
//! options' Show FPS is on: a new number twice a second, for the presentation to draw. It counts
//! as the online statistics line does, on the host's clock: only frames with a new picture.
//!
//! While the option is off it holds nothing and measures nothing.

use std::time::Duration;

use retro_mugen_game::per_second;

use crate::host_clock::HostClock;
use crate::last_second::{Interval, LastSecond, Sample};

pub(crate) struct FrameRateMeter {
    clock: HostClock,
    counter: Option<FrameCounter>,
}

impl FrameRateMeter {
    pub(crate) fn new() -> Self {
        Self {
            clock: HostClock::new(),
            counter: None,
        }
    }

    /// After a frame, `drawn` when it drew a new picture: how many were drawn in the last second,
    /// while the number is `wanted`. There is none for the first half second.
    pub(crate) fn after_frame(&mut self, wanted: bool, drawn: bool) -> Option<u32> {
        if !wanted {
            self.counter = None;
            return None;
        }
        let now = Duration::from_micros(self.clock.now_microseconds());
        match &mut self.counter {
            Some(counter) => counter.after_frame(now, drawn),
            // The frame measuring starts on is before the interval.
            None => {
                self.counter = Some(FrameCounter::starting(now));
                None
            }
        }
    }
}

/// How many frames had been drawn by one moment.
#[derive(Clone, Copy, Debug)]
struct FramesDrawn {
    at: Duration,
    count: u32,
}

impl Sample for FramesDrawn {
    fn taken_at(&self) -> Duration {
        self.at
    }
}

/// The frames counted, with no clock of its own: the times are given.
struct FrameCounter {
    last_second: LastSecond<FramesDrawn>,
    frames_drawn: u32,
    frames_per_second: Option<u32>,
}

impl FrameCounter {
    fn starting(now: Duration) -> Self {
        Self {
            last_second: LastSecond::starting(FramesDrawn { at: now, count: 0 }),
            frames_drawn: 0,
            frames_per_second: None,
        }
    }

    /// A frame at `now`, `drawn` when it drew a new picture. After a long gap, as loading a screen
    /// can be, the number before it stays for the half second a new one takes, so that the counter
    /// doesn't blink.
    fn after_frame(&mut self, now: Duration, drawn: bool) -> Option<u32> {
        if drawn {
            self.frames_drawn = self.frames_drawn.wrapping_add(1);
        }
        if self.last_second.is_due(now) {
            let sample = FramesDrawn {
                at: now,
                count: self.frames_drawn,
            };
            if let Interval::Since(earlier) = self.last_second.take(sample) {
                let drawn_since = sample.count.wrapping_sub(earlier.count);
                self.frames_per_second = Some(per_second(drawn_since, now.saturating_sub(earlier.at)));
            }
        }
        self.frames_per_second
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of a display of `hertz` until `until`, of which one in `drawn_every` is new: the
    /// number after each.
    fn frames(
        counter: &mut FrameCounter,
        now: &mut Duration,
        until: Duration,
        hertz: u32,
        drawn_every: u32,
    ) -> Vec<Option<u32>> {
        let mut numbers = Vec::new();
        for frame in 0.. {
            if *now >= until {
                break;
            }
            *now += Duration::from_secs(1) / hertz;
            numbers.push(counter.after_frame(*now, frame % drawn_every == 0));
        }
        numbers
    }

    #[test]
    fn the_number_is_the_last_seconds_and_changes_twice_a_second() {
        let mut now = Duration::ZERO;
        let mut counter = FrameCounter::starting(now);
        let first = frames(&mut counter, &mut now, Duration::from_millis(480), 60, 1);
        assert!(first.iter().all(Option::is_none), "nothing measured yet");
        frames(&mut counter, &mut now, Duration::from_secs(2), 60, 1);
        assert_eq!(counter.frames_per_second, Some(60));
        // The game slows down: the number follows, and stays half a second each time to be read.
        let slower = frames(&mut counter, &mut now, Duration::from_millis(4_000), 30, 1);
        assert_eq!(slower.last(), Some(&Some(30)));
        let changes: Vec<_> = (1..slower.len())
            .filter(|&frame| slower[frame] != slower[frame - 1])
            .collect();
        assert!(changes.windows(2).all(|pair| pair[1] - pair[0] >= 15), "{slower:?}");
    }

    #[test]
    fn a_frame_that_repeats_the_picture_is_not_counted() {
        let mut now = Duration::ZERO;
        let mut counter = FrameCounter::starting(now);
        frames(&mut counter, &mut now, Duration::from_secs(3), 120, 2);
        assert_eq!(
            counter.frames_per_second,
            Some(60),
            "a 120 Hz display, 60 pictures a second"
        );
    }

    #[test]
    fn after_a_long_gap_the_number_stays_until_a_new_one() {
        let mut now = Duration::ZERO;
        let mut counter = FrameCounter::starting(now);
        frames(&mut counter, &mut now, Duration::from_secs(2), 60, 1);
        now += Duration::from_secs(4);
        assert_eq!(counter.after_frame(now, true), Some(60), "not 0 for the gap");
        let until = now + Duration::from_millis(600);
        frames(&mut counter, &mut now, until, 30, 1);
        assert_eq!(counter.frames_per_second, Some(30), "measured since the gap alone");
    }

    #[test]
    fn nothing_is_measured_while_the_number_isnt_wanted() {
        let mut meter = FrameRateMeter::new();
        assert_eq!(meter.after_frame(false, true), None);
        assert!(meter.counter.is_none());
        meter.after_frame(true, true);
        assert!(meter.counter.is_some());
        meter.after_frame(false, true);
        assert!(meter.counter.is_none());
    }
}
