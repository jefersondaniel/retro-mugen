//! [`FightReport`]: what the bot says of a fight's connection and of what rollback cost it, every
//! few seconds and once when the fight ends, however it ends.

use std::time::Duration;

use netplay::rollback::TimeTally;
use netplay::SessionStatistics;

/// How often a fight's line is printed.
pub const REPORT_INTERVAL: Duration = Duration::from_secs(5);

/// How long the session's advance took, apart for the advances that ran ticks again: those are
/// the ones a slow simulation shows in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AdvanceTimes {
    /// Advances that ran no tick again.
    pub plain: TimeTally,
    /// Advances that ran ticks again.
    pub correcting: TimeTally,
}

impl AdvanceTimes {
    pub fn take(&mut self, microseconds: u64, replayed_ticks: u32) {
        if replayed_ticks > 0 {
            self.correcting.take(microseconds);
        } else {
            self.plain.take(microseconds);
        }
    }

    fn since(&self, earlier: &AdvanceTimes) -> AdvanceTimes {
        AdvanceTimes {
            plain: self.plain.since(&earlier.plain),
            correcting: self.correcting.since(&earlier.correcting),
        }
    }

    fn restart_recent_most(&mut self) {
        self.plain.restart_recent_most();
        self.correcting.restart_recent_most();
    }
}

/// When the next line is due, and what the last one was taken from, so that each line says what
/// its interval saw.
pub struct FightReport {
    next_line_at: Duration,
    earlier_statistics: SessionStatistics,
    earlier_times: AdvanceTimes,
}

impl FightReport {
    /// A report of a fight that began `began` on the bot's clock.
    pub fn new(began: Duration) -> Self {
        Self {
            next_line_at: began + REPORT_INTERVAL,
            earlier_statistics: SessionStatistics::default(),
            earlier_times: AdvanceTimes::default(),
        }
    }

    /// The line of the interval that ends at `now`, if one is due. The peaks of `statistics` and
    /// `times` are to be restarted once it is taken.
    pub fn interval_line(
        &mut self,
        now: Duration,
        statistics: &SessionStatistics,
        times: &AdvanceTimes,
    ) -> Option<String> {
        if now < self.next_line_at {
            return None;
        }
        self.next_line_at = now + REPORT_INTERVAL;
        let interval_times = times.since(&self.earlier_times);
        let line = format!(
            "link, last {} s: {} | advance {}, again {}",
            REPORT_INTERVAL.as_secs(),
            statistics.interval_line(&self.earlier_statistics),
            interval_times.plain,
            interval_times.correcting
        );
        self.earlier_statistics = *statistics;
        self.earlier_times = *times;
        Some(line)
    }

    /// The line of the whole fight.
    pub fn summary_line(how_it_ended: &str, statistics: &SessionStatistics, times: &AdvanceTimes) -> String {
        format!(
            "link, whole fight ({how_it_ended}): {} | advance {}, again {}",
            statistics.whole_line(),
            times.plain,
            times.correcting
        )
    }

    /// Restarts the recent peaks of `times`, after an interval's line.
    pub fn restart(times: &mut AdvanceTimes) {
        times.restart_recent_most();
    }
}
