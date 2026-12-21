//! [`TimeTally`]: how long something a host timed took, each time: how many times, in all, and
//! the longest. The session reads no clock; a host times its own calls and tallies them here, so
//! that its lines say the same as the session's.

use std::fmt;

const MICROSECONDS_PER_MILLISECOND: f64 = 1_000.0;

/// Durations in microseconds, tallied without allocating.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TimeTally {
    pub count: u32,
    pub total_microseconds: u64,
    /// The longest since the tally began.
    pub most_microseconds: u64,
    /// The longest since the host last restarted it.
    pub recent_most_microseconds: u64,
}

impl TimeTally {
    pub fn take(&mut self, microseconds: u64) {
        self.count = self.count.saturating_add(1);
        self.total_microseconds = self.total_microseconds.saturating_add(microseconds);
        self.most_microseconds = self.most_microseconds.max(microseconds);
        self.recent_most_microseconds = self.recent_most_microseconds.max(microseconds);
    }

    pub fn restart_recent_most(&mut self) {
        self.recent_most_microseconds = 0;
    }

    /// The growth since `earlier`, a copy taken before; the longest is the recent one.
    pub fn since(&self, earlier: &TimeTally) -> TimeTally {
        TimeTally {
            count: self.count.wrapping_sub(earlier.count),
            total_microseconds: self.total_microseconds.wrapping_sub(earlier.total_microseconds),
            most_microseconds: self.recent_most_microseconds,
            recent_most_microseconds: self.recent_most_microseconds,
        }
    }

    /// The average, 0 before anything was tallied.
    pub fn average_microseconds(&self) -> u64 {
        self.total_microseconds.checked_div(u64::from(self.count)).unwrap_or(0)
    }
}

/// `average/longest ms ×count`, in milliseconds with two decimals.
impl fmt::Display for TimeTally {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:.2}/{:.2} ms ×{}",
            self.average_microseconds() as f64 / MICROSECONDS_PER_MILLISECOND,
            self.most_microseconds as f64 / MICROSECONDS_PER_MILLISECOND,
            self.count
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interval_has_its_own_longest() {
        let mut tally = TimeTally::default();
        tally.take(3_000);
        let earlier = tally;
        tally.restart_recent_most();
        tally.take(1_000);
        tally.take(2_000);
        let interval = tally.since(&earlier);
        assert_eq!((interval.count, interval.average_microseconds()), (2, 1_500));
        assert_eq!(interval.most_microseconds, 2_000);
        assert_eq!(tally.most_microseconds, 3_000);
        assert_eq!(interval.to_string(), "1.50/2.00 ms ×2");
    }
}
