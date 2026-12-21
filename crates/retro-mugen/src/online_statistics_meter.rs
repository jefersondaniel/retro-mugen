//! [`OnlineStatisticsMeter`]: what the line along the bottom of an online fight shows, when the
//! options' Online Statistics is on. The game gives the session's statistics; this counts the
//! frames drawn and takes a sample of both on the host's clock, and twice a second makes a new
//! [`OnlineStatisticsReading`] of the second gone by, for the presentation to draw.
//!
//! While the option is off, or no online fight shows, it holds nothing and measures nothing. It
//! reads the session's counters only, never its recent peaks, which the five-second report
//! restarts: the two never disturb each other.

use std::time::Duration;

use netplay::SessionStatistics;
use retro_mugen_game::online::{OnlineStatisticsReading, OnlineStatisticsSample};
use retro_mugen_game::RetroMugenGame;

use crate::host_clock::HostClock;

/// How often the line changes: twice a second, slow enough to read.
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);
/// How many samples back the interval of a reading starts: two refreshes, a second.
const SAMPLES_PER_READING: usize = 2;
/// The oldest a reading's interval may start: a little over the second it covers. After a frame
/// held up longer, as a tab put aside is, what came before it isn't "the last second": nothing
/// shows until a fresh interval has been measured.
const OLDEST_BASELINE: Duration = Duration::from_millis(1_500);

pub(crate) struct OnlineStatisticsMeter {
    clock: HostClock,
    sampler: StatisticsSampler,
}

impl OnlineStatisticsMeter {
    pub(crate) fn new() -> Self {
        Self {
            clock: HostClock::new(),
            sampler: StatisticsSampler::default(),
        }
    }

    /// After a frame, `drawn` when it drew a new picture: what the line shows now, if anything.
    pub(crate) fn after_frame(&mut self, game: &RetroMugenGame, drawn: bool) -> Option<OnlineStatisticsReading> {
        let Some(statistics) = game.shown_online_statistics() else {
            self.sampler.stop();
            return None;
        };
        let now = Duration::from_micros(self.clock.now_microseconds());
        self.sampler.after_frame(now, statistics, drawn)
    }
}

/// The samples of the fight followed, with no clock of its own: the times are given.
#[derive(Default)]
struct StatisticsSampler {
    fight: Option<FollowedFight>,
}

/// The fight followed, and the samples taken of it.
struct FollowedFight {
    /// The last samples, oldest first: a reading's interval starts at the oldest still young
    /// enough. The first is the fight's start, or where measuring began again.
    earlier: [Option<OnlineStatisticsSample>; SAMPLES_PER_READING],
    frames_drawn: u32,
    /// The new ticks the session had run when last seen: fewer is a new fight's session.
    new_ticks: u32,
    next_reading_at: Duration,
    reading: Option<OnlineStatisticsReading>,
}

impl FollowedFight {
    /// Measuring from `now`, with `statistics` as they are: nothing to show for half a second.
    fn starting(now: Duration, statistics: SessionStatistics, frames_drawn: u32) -> Self {
        let start = OnlineStatisticsSample {
            at: now,
            statistics,
            frames_drawn,
        };
        let mut earlier = [None; SAMPLES_PER_READING];
        earlier[SAMPLES_PER_READING - 1] = Some(start);
        Self {
            earlier,
            frames_drawn,
            new_ticks: statistics.prediction.new_ticks,
            next_reading_at: now + REFRESH_INTERVAL,
            reading: None,
        }
    }
}

impl StatisticsSampler {
    fn stop(&mut self) {
        self.fight = None;
    }

    /// A frame at `now` with the session's `statistics`, `drawn` when it drew a new picture.
    fn after_frame(
        &mut self,
        now: Duration,
        statistics: SessionStatistics,
        drawn: bool,
    ) -> Option<OnlineStatisticsReading> {
        let new_ticks = statistics.prediction.new_ticks;
        // A new fight, a rematch's, starts its counters again.
        if self.fight.as_ref().is_some_and(|fight| new_ticks < fight.new_ticks) {
            self.fight = None;
        }
        // The frame the first sample is taken on is before the interval.
        let first_frame = self.fight.is_none();
        let fight = self
            .fight
            .get_or_insert_with(|| FollowedFight::starting(now, statistics, 0));
        fight.new_ticks = new_ticks;
        if drawn && !first_frame {
            fight.frames_drawn = fight.frames_drawn.wrapping_add(1);
        }
        if now < fight.next_reading_at {
            return fight.reading;
        }
        let sample = OnlineStatisticsSample {
            at: now,
            statistics,
            frames_drawn: fight.frames_drawn,
        };
        let baseline = fight
            .earlier
            .iter()
            .flatten()
            .find(|earlier| now.saturating_sub(earlier.at) <= OLDEST_BASELINE);
        match baseline {
            Some(baseline) => {
                fight.reading = Some(OnlineStatisticsReading::between(&sample, baseline));
                fight.earlier.rotate_left(1);
                fight.earlier[SAMPLES_PER_READING - 1] = Some(sample);
                fight.next_reading_at = now + REFRESH_INTERVAL;
            }
            // Every sample is from before a long gap: measuring starts again from now.
            None => *fight = FollowedFight::starting(now, statistics, fight.frames_drawn),
        }
        fight.reading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_micros(16_667);

    /// A fight's frames at 60 a second, each drawn and each running a new tick.
    struct Fight {
        sampler: StatisticsSampler,
        statistics: SessionStatistics,
        now: Duration,
    }

    impl Fight {
        fn new() -> Self {
            Self {
                sampler: StatisticsSampler::default(),
                statistics: SessionStatistics::default(),
                now: Duration::ZERO,
            }
        }

        /// Frames until `until`, and the last reading.
        fn frames_until(&mut self, until: Duration) -> Option<OnlineStatisticsReading> {
            let mut reading = None;
            while self.now < until {
                self.now += FRAME;
                self.statistics.prediction.new_ticks += 1;
                reading = self.sampler.after_frame(self.now, self.statistics, true);
            }
            reading
        }

        fn correction(&mut self, depth: usize) {
            self.statistics.corrections.corrections += 1;
            self.statistics.corrections.by_depth[depth - 1] += 1;
        }
    }

    #[test]
    fn a_steady_fight_reads_its_last_second() {
        let mut fight = Fight::new();
        assert_eq!(
            fight.frames_until(Duration::from_millis(400)),
            None,
            "nothing to show yet"
        );
        fight.correction(5);
        let reading = fight.frames_until(Duration::from_millis(1_100)).unwrap();
        assert_eq!(reading.deepest_rollback, 5, "within the last second");
        assert_eq!(reading.frames_per_second, 60);
        let reading = fight.frames_until(Duration::from_millis(2_100)).unwrap();
        assert_eq!(
            (reading.deepest_rollback, reading.rollbacks_per_second),
            (0, 0),
            "gone by"
        );
    }

    #[test]
    fn after_a_long_frame_nothing_old_shows_as_the_last_second() {
        let mut fight = Fight::new();
        fight.frames_until(Duration::from_millis(1_000));
        fight.correction(7);
        fight.frames_until(Duration::from_millis(1_100));
        // A frame held up two seconds.
        fight.now += Duration::from_secs(2);
        let after_the_gap = fight.sampler.after_frame(fight.now, fight.statistics, true);
        assert_eq!(after_the_gap, None, "no interval young enough");
        // Half a second later, a fresh interval: the correction is before it.
        let reading = fight.frames_until(fight.now + Duration::from_millis(520)).unwrap();
        assert_eq!((reading.deepest_rollback, reading.rollbacks_per_second), (0, 0));
        assert_eq!(reading.frames_per_second, 60);
    }

    #[test]
    fn a_new_fight_starts_measuring_again() {
        let mut fight = Fight::new();
        assert!(fight.frames_until(Duration::from_secs(2)).is_some());
        fight.statistics = SessionStatistics::default();
        assert_eq!(fight.frames_until(fight.now + Duration::from_millis(100)), None);
    }
}
