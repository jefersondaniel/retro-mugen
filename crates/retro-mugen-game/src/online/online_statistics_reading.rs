//! [`OnlineStatisticsReading`]: what the line along the bottom of an online fight says, when the
//! options' Online Statistics is on, worked out from two [`OnlineStatisticsSample`]s a program took
//! about a second apart. The game knows the statistics, the program the time and the frames it
//! drew, and the program's adapter draws the line: the reading is the plain value handed between
//! them, and writes its own words into a string kept for it.
//!
//! Nothing here reads a clock or keeps anything: the samples are the program's.

use std::fmt::Write as _;
use std::time::Duration;

use netplay::SessionStatistics;

use super::online_texts::{
    STATISTICS_AHEAD, STATISTICS_DEEPEST, STATISTICS_FRAMES, STATISTICS_MILLISECONDS, STATISTICS_PER_SECOND,
    STATISTICS_PING, STATISTICS_PREDICTED, STATISTICS_ROLLBACK, STATISTICS_SEPARATOR, STATISTICS_SKIPS,
    STATISTICS_STALLS, STATISTICS_UNMEASURED,
};

/// Milliseconds in a second, which counts over an interval are brought to.
const MILLISECONDS_PER_SECOND: u64 = 1_000;
/// The predicted ticks are shown to a tenth.
const TENTHS: f32 = 10.0;
const TENTHS_PER_UNIT: u32 = 10;

/// What a program took of an online fight at one moment: when, on its own clock, what the
/// session had measured, and how many frames it had drawn since the fight began.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OnlineStatisticsSample {
    pub at: Duration,
    pub statistics: SessionStatistics,
    pub frames_drawn: u32,
}

/// What the statistics line shows: the connection now, and what the interval between two samples
/// saw, brought to a second.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OnlineStatisticsReading {
    /// The smoothed round trip, in milliseconds: `None` until one is measured.
    pub ping_milliseconds: Option<u32>,
    /// The least round trip of the whole fight: the network's floor.
    pub least_ping_milliseconds: u32,
    /// Frames drawn a second.
    pub frames_per_second: u32,
    /// How many ticks ahead of the other player this one runs; behind when below 0.
    pub ticks_ahead: i32,
    /// How many ticks a new tick ran past the confirmed one, on average, in tenths.
    pub predicted_tenths: u32,
    /// Corrections a second, and the most ticks one of them ran again.
    pub rollbacks_per_second: u32,
    pub deepest_rollback: u32,
    /// Advances that ran no new tick for want of the peer's buttons or of room, a second, and in
    /// the whole fight.
    pub stalls_per_second: u32,
    pub fight_stalls: u32,
    /// Ticks left out for the peer to catch up, a second, and in the whole fight.
    pub skips_per_second: u32,
    pub fight_skips: u32,
}

/// How the line is written: at once, or broken in two after the predicted ticks, where it
/// doesn't fit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatisticsLines {
    One,
    Two,
}

impl OnlineStatisticsReading {
    /// What happened from `earlier` to `later`: counts brought to a second, with the gauges and
    /// the whole fight's numbers as `later` has them. An interval of no time counts nothing.
    pub fn between(later: &OnlineStatisticsSample, earlier: &OnlineStatisticsSample) -> Self {
        let statistics = &later.statistics;
        let interval = later.statistics.since(&earlier.statistics);
        let milliseconds = u64::try_from(later.at.saturating_sub(earlier.at).as_millis()).unwrap_or(u64::MAX);
        let per_second = |count: u32| -> u32 {
            if milliseconds == 0 {
                return 0;
            }
            let rounded = (u64::from(count) * MILLISECONDS_PER_SECOND + milliseconds / 2) / milliseconds;
            u32::try_from(rounded).unwrap_or(u32::MAX)
        };
        let round_trip = &statistics.round_trip;
        let deepest_rollback = interval
            .corrections
            .by_depth
            .iter()
            .rposition(|&count| count > 0)
            .map_or(0, |bucket| bucket as u32 + 1);
        Self {
            ping_milliseconds: (round_trip.samples > 0).then(|| round_trip.smoothed_milliseconds()),
            least_ping_milliseconds: statistics.peaks.least_round_trip_milliseconds,
            frames_per_second: per_second(later.frames_drawn.wrapping_sub(earlier.frames_drawn)),
            ticks_ahead: statistics.time_sync.ticks_ahead,
            predicted_tenths: (interval.average_predicted_ticks() * TENTHS).round() as u32,
            rollbacks_per_second: per_second(interval.corrections.corrections),
            deepest_rollback,
            stalls_per_second: per_second(interval.stutters.stalls()),
            fight_stalls: statistics.stutters.stalls(),
            skips_per_second: per_second(interval.stutters.skips),
            fight_skips: statistics.stutters.skips,
        }
    }

    /// Writes the line into `text`, emptied first, so a string kept for it is written again
    /// without allocating once it is long enough:
    ///
    /// `ping 12 ms (8) · 60 fps · ahead 0 · predicted 0.4 · rollback 3/s, deepest 2 · stalls 0 (2) ·
    /// skips 0 (9)`
    ///
    /// The numbers in brackets are the least round trip of the fight, and the fight's stalls and
    /// skips in all.
    pub fn write(&self, text: &mut String, lines: StatisticsLines) {
        text.clear();
        match self.ping_milliseconds {
            Some(ping) => {
                let _ = write!(
                    text,
                    "{STATISTICS_PING} {ping} {STATISTICS_MILLISECONDS} ({})",
                    self.least_ping_milliseconds
                );
            }
            None => {
                let _ = write!(text, "{STATISTICS_PING} {STATISTICS_UNMEASURED}");
            }
        }
        let _ = write!(
            text,
            "{STATISTICS_SEPARATOR}{} {STATISTICS_FRAMES}{STATISTICS_SEPARATOR}{STATISTICS_AHEAD} {}\
             {STATISTICS_SEPARATOR}{STATISTICS_PREDICTED} {}.{}",
            self.frames_per_second,
            self.ticks_ahead,
            self.predicted_tenths / TENTHS_PER_UNIT,
            self.predicted_tenths % TENTHS_PER_UNIT,
        );
        match lines {
            StatisticsLines::One => text.push_str(STATISTICS_SEPARATOR),
            StatisticsLines::Two => text.push('\n'),
        }
        let _ = write!(
            text,
            "{STATISTICS_ROLLBACK} {}{STATISTICS_PER_SECOND}, {STATISTICS_DEEPEST} {}{STATISTICS_SEPARATOR}\
             {STATISTICS_STALLS} {} ({}){STATISTICS_SEPARATOR}{STATISTICS_SKIPS} {} ({})",
            self.rollbacks_per_second,
            self.deepest_rollback,
            self.stalls_per_second,
            self.fight_stalls,
            self.skips_per_second,
            self.fight_skips,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample taken `at_milliseconds` into the fight, `frames_drawn` by then, nothing measured.
    fn sample(at_milliseconds: u64, frames_drawn: u32) -> OnlineStatisticsSample {
        OnlineStatisticsSample {
            at: Duration::from_millis(at_milliseconds),
            statistics: SessionStatistics::default(),
            frames_drawn,
        }
    }

    #[test]
    fn an_interval_is_brought_to_a_second_and_the_deepest_rollback_is_its_own() {
        let mut earlier = sample(30_000, 1_800);
        earlier.statistics.prediction.new_ticks = 1_800;
        earlier.statistics.prediction.predicted_ticks = 900;
        earlier.statistics.corrections.corrections = 40;
        earlier.statistics.corrections.by_depth[6] = 1;
        earlier.statistics.stutters.waiting_for_peer = 2;
        earlier.statistics.stutters.skips = 9;
        let mut later = sample(31_000, 1_859);
        let statistics = &mut later.statistics;
        statistics.round_trip.samples = 50;
        statistics.round_trip.smoothed_eighths = 12 * 8;
        statistics.peaks.least_round_trip_milliseconds = 8;
        // The five-second report restarts these: the reading never reads them.
        statistics.recent_peaks.deepest_correction = 99;
        statistics.time_sync.ticks_ahead = -1;
        statistics.prediction.new_ticks = 1_860;
        statistics.prediction.predicted_ticks = 924;
        statistics.corrections.corrections = 43;
        statistics.corrections.by_depth = earlier.statistics.corrections.by_depth;
        statistics.corrections.by_depth[0] = 2;
        statistics.corrections.by_depth[1] = 1;
        statistics.stutters.waiting_for_peer = 2;
        statistics.stutters.no_room_for_local = 1;
        statistics.stutters.skips = 9;
        let reading = OnlineStatisticsReading::between(&later, &earlier);
        assert_eq!(
            reading,
            OnlineStatisticsReading {
                ping_milliseconds: Some(12),
                least_ping_milliseconds: 8,
                frames_per_second: 59,
                ticks_ahead: -1,
                predicted_tenths: 4,
                rollbacks_per_second: 3,
                deepest_rollback: 2,
                stalls_per_second: 1,
                fight_stalls: 3,
                skips_per_second: 0,
                fight_skips: 9,
            }
        );
        let mut text = String::new();
        reading.write(&mut text, StatisticsLines::One);
        assert_eq!(
            text,
            "ping 12 ms (8) · 59 fps · ahead -1 · predicted 0.4 · rollback 3/s, deepest 2 · stalls 1 (3) · \
             skips 0 (9)"
        );
        reading.write(&mut text, StatisticsLines::Two);
        assert_eq!(
            text,
            "ping 12 ms (8) · 59 fps · ahead -1 · predicted 0.4\nrollback 3/s, deepest 2 · stalls 1 (3) · \
             skips 0 (9)"
        );
    }

    #[test]
    fn half_a_second_counts_double_and_no_time_counts_nothing() {
        let earlier = sample(0, 0);
        let mut later = sample(500, 30);
        later.statistics.corrections.corrections = 2;
        let reading = OnlineStatisticsReading::between(&later, &earlier);
        assert_eq!((reading.frames_per_second, reading.rollbacks_per_second), (60, 4));
        assert_eq!(reading.ping_milliseconds, None);
        let mut text = String::new();
        reading.write(&mut text, StatisticsLines::One);
        assert!(text.starts_with("ping - · 60 fps"), "{text}");
        let still = OnlineStatisticsReading::between(&later, &later);
        assert_eq!((still.frames_per_second, still.rollbacks_per_second), (0, 0));
    }

    #[test]
    fn writing_again_into_the_kept_string_allocates_nothing() {
        let reading = OnlineStatisticsReading {
            ping_milliseconds: Some(u32::MAX),
            least_ping_milliseconds: u32::MAX,
            frames_per_second: u32::MAX,
            ticks_ahead: i32::MIN,
            predicted_tenths: u32::MAX,
            rollbacks_per_second: u32::MAX,
            deepest_rollback: u32::MAX,
            stalls_per_second: u32::MAX,
            fight_stalls: u32::MAX,
            skips_per_second: u32::MAX,
            fight_skips: u32::MAX,
        };
        let mut text = String::new();
        reading.write(&mut text, StatisticsLines::One);
        let room = text.capacity();
        OnlineStatisticsReading::default().write(&mut text, StatisticsLines::Two);
        reading.write(&mut text, StatisticsLines::One);
        assert_eq!(text.capacity(), room);
    }
}
