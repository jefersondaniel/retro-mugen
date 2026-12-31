//! [`LastSecond`]: samples of something that is counted, taken twice a second, so that what the
//! last second saw can be told from the newest and the one a second before it. It has no clock of
//! its own: each sample says when it was taken.

use std::time::Duration;

/// How often a reading of the last second changes: twice a second, slow enough to read.
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);
/// How many samples back the interval of a reading starts: two refreshes, a second.
const SAMPLES_PER_READING: usize = 2;
/// The oldest a reading's interval may start: a little over the second it covers. After a frame
/// held up longer, as a tab put aside is, what came before it isn't "the last second".
const OLDEST_BASELINE: Duration = Duration::from_millis(1_500);

/// What was counted by one moment.
pub(crate) trait Sample: Copy {
    /// When it was taken, on the program's clock.
    fn taken_at(&self) -> Duration;
}

/// The last samples taken, and when the next is due.
pub(crate) struct LastSecond<S> {
    /// Oldest first: a reading's interval starts at the oldest still young enough. The first is
    /// where measuring began, or began again.
    earlier: [Option<S>; SAMPLES_PER_READING],
    next_reading_at: Duration,
}

/// What a sample taken when one was due says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Interval<S> {
    /// The last second, or as much of it as was measured, began at this sample.
    Since(S),
    /// Every sample is from before a long gap: measuring starts again from this one.
    StartedAgain,
}

impl<S: Sample> LastSecond<S> {
    /// Measuring from `start`: the first reading is due half a second later.
    pub(crate) fn starting(start: S) -> Self {
        let mut earlier = [None; SAMPLES_PER_READING];
        earlier[SAMPLES_PER_READING - 1] = Some(start);
        Self {
            earlier,
            next_reading_at: start.taken_at() + REFRESH_INTERVAL,
        }
    }

    /// Whether a new reading is due at `now`.
    pub(crate) fn is_due(&self, now: Duration) -> bool {
        now >= self.next_reading_at
    }

    /// Takes `sample`, once one is due, and says from where to it the last second goes.
    pub(crate) fn take(&mut self, sample: S) -> Interval<S> {
        let now = sample.taken_at();
        let baseline = self
            .earlier
            .iter()
            .flatten()
            .copied()
            .find(|earlier| now.saturating_sub(earlier.taken_at()) <= OLDEST_BASELINE);
        let Some(baseline) = baseline else {
            *self = Self::starting(sample);
            return Interval::StartedAgain;
        };
        self.earlier.rotate_left(1);
        self.earlier[SAMPLES_PER_READING - 1] = Some(sample);
        self.next_reading_at = now + REFRESH_INTERVAL;
        Interval::Since(baseline)
    }
}
