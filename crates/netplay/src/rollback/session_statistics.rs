//! [`SessionStatistics`]: what a session measures of the connection and of what rollback costs,
//! kept as plain numbers that are copied out and compared.
//!
//! Three kinds of number are kept. **Gauges** say how things are now: the round trip, the time
//! sync's measures. **Counters** only grow from the session's start: datagrams, ticks run,
//! corrections, stalls, skips; a host that reports every few seconds keeps an earlier copy and
//! reports [`since`](SessionStatistics::since) it. **Peaks** are the least or the most seen: kept
//! twice, once since the start and once since the host last restarted them
//! ([`RollbackSession::restart_recent_peaks`](crate::RollbackSession::restart_recent_peaks)).

use std::fmt;

use crate::rollback::session_settings::MAXIMUM_PREDICTION_WINDOW;

/// A gap between two datagrams longer than this counts as long: three ticks at 60 a second. A
/// transport that holds datagrams back and lets them go together shows as long gaps.
pub const LONG_GAP_MILLISECONDS: u64 = 50;

/// A new round trip moves the smoothed one by this fraction of the difference, as TCP smooths
/// its round trip: an eighth. The smoothed one is kept in eighths of a millisecond, as TCP keeps
/// it, so that a change smaller than the divisor is not thrown away on every sample.
const ROUND_TRIP_SMOOTHING_DIVISOR: u64 = 8;

/// Corrections counted by how many ticks they ran again: one count for each depth from 1 to the
/// largest prediction window, which no correction goes past.
pub const CORRECTION_DEPTHS: usize = MAXIMUM_PREDICTION_WINDOW as usize;

/// The round trip, from the clocks the peers echo to each other.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RoundTrip {
    /// How many round trips were measured; the others are 0 until one is.
    pub samples: u32,
    pub newest_milliseconds: u32,
    /// The smoothed round trip in eighths of a millisecond: each new round trip moves it an
    /// eighth of the way. [`smoothed_milliseconds`](Self::smoothed_milliseconds) reads it.
    pub smoothed_eighths: u64,
}

impl RoundTrip {
    /// The smoothed round trip, rounded to the nearest millisecond.
    pub fn smoothed_milliseconds(&self) -> u32 {
        rounded_eighth(self.smoothed_eighths).min(u64::from(u32::MAX)) as u32
    }

    fn take(&mut self, milliseconds: u32) {
        let first = self.samples == 0;
        self.samples = self.samples.saturating_add(1);
        self.newest_milliseconds = milliseconds;
        let sample = u64::from(milliseconds);
        self.smoothed_eighths = if first {
            sample * ROUND_TRIP_SMOOTHING_DIVISOR
        } else {
            // smoothed + (sample - smoothed) / 8, in eighths. The eighth taken off is rounded as
            // it is when read, so that a steady round trip reads as itself from either side.
            self.smoothed_eighths - rounded_eighth(self.smoothed_eighths) + sample
        };
    }
}

/// An eighth of `value`, to the nearest whole number.
fn rounded_eighth(value: u64) -> u64 {
    (value + ROUND_TRIP_SMOOTHING_DIVISOR / 2) / ROUND_TRIP_SMOOTHING_DIVISOR
}

/// What the time sync measures, as it stood at one moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TimeSyncReading {
    /// This peer's tick less the tick the peer was on when it sent, a low one of the latest
    /// datagrams' measures: of the last half second's 32, the lowest once the three lowest are left
    /// out (fewer while there are fewer), so that a datagram held back cannot raise it and a rare
    /// early one cannot lower it (see `time_sync.rs`). How far ahead this peer is, plus the trip,
    /// in ticks.
    pub local_advantage: i8,
    /// The same, as the peer measures it and last sent it.
    pub remote_advantage: i8,
    /// Half their difference: how many ticks ahead of the peer this one is taken to run.
    pub ticks_ahead: i32,
}

/// The datagrams that came from the peer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DatagramCounts {
    /// Datagrams of this match from the peer's seats, read.
    pub received: u32,
    /// Of those, the ones that came after a newer one: still read, as they may hold buttons the
    /// newer one lacked.
    pub late: u32,
    /// Dropped: of another match, most likely one before a rematch.
    pub other_match: u32,
    /// Dropped: of another wire version, from seats the peer does not hold, or not a datagram.
    pub malformed: u32,
    /// Gaps between two datagrams received longer than [`LONG_GAP_MILLISECONDS`].
    pub long_gaps: u32,
}

/// The new ticks, and how far each ran past what was confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PredictionCounts {
    /// Ticks run for the first time.
    pub new_ticks: u32,
    /// For each new tick, how many ticks from the confirmed one through it ran on predicted
    /// buttons, summed: over `new_ticks`, the average.
    pub predicted_ticks: u64,
}

/// The ticks run again because the peer's buttons came other than predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CorrectionCounts {
    /// Advances that ran ticks again.
    pub corrections: u32,
    /// Ticks run again, in all.
    pub ticks: u32,
    /// Corrections by how many ticks they ran again: `by_depth[0]` ran one, `by_depth[1]` two…
    pub by_depth: [u32; CORRECTION_DEPTHS],
}

/// The advances that ran no new tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StutterCounts {
    /// The prediction window was used up: the peer's buttons were awaited.
    pub waiting_for_peer: u32,
    /// The peer had not acknowledged enough of this peer's buttons for a new one to be kept.
    pub no_room_for_local: u32,
    /// The session had run its last tick.
    pub tick_limit: u32,
    /// Ticks left out for the peer, which was behind, to catch up.
    pub skips: u32,
}

impl StutterCounts {
    /// Every advance that ran no new tick: stalls of every cause, and skips.
    pub fn all(&self) -> u32 {
        self.stalls() + self.skips
    }

    pub fn stalls(&self) -> u32 {
        self.waiting_for_peer + self.no_room_for_local + self.tick_limit
    }
}

/// The least and the most seen of what has a peak.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StatisticsPeaks {
    /// Round trips measured since these peaks began.
    pub round_trips: u32,
    /// The shortest round trip measured; 0 until one is.
    pub least_round_trip_milliseconds: u32,
    pub most_round_trip_milliseconds: u32,
    /// The longest time between two datagrams received.
    pub longest_gap_milliseconds: u64,
    /// The most ticks a new tick ran past the confirmed one, itself included.
    pub most_predicted_ticks: u32,
    /// The most ticks one correction ran again.
    pub deepest_correction: u32,
}

impl StatisticsPeaks {
    fn take_round_trip(&mut self, milliseconds: u32) {
        if self.round_trips == 0 || milliseconds < self.least_round_trip_milliseconds {
            self.least_round_trip_milliseconds = milliseconds;
        }
        self.most_round_trip_milliseconds = self.most_round_trip_milliseconds.max(milliseconds);
        self.round_trips = self.round_trips.saturating_add(1);
    }
}

/// Everything a session measures; see the module's notes for the three kinds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SessionStatistics {
    pub round_trip: RoundTrip,
    pub time_sync: TimeSyncReading,
    /// The time sync's measures when it last skipped a tick: what made it skip.
    pub time_sync_at_last_skip: TimeSyncReading,
    pub datagrams: DatagramCounts,
    pub prediction: PredictionCounts,
    pub corrections: CorrectionCounts,
    pub stutters: StutterCounts,
    /// Since the session began.
    pub peaks: StatisticsPeaks,
    /// Since the host last restarted them.
    pub recent_peaks: StatisticsPeaks,
}

impl SessionStatistics {
    /// The counters' growth since `earlier`, a copy of these statistics taken before: what an
    /// interval saw. Gauges and peaks are this copy's.
    pub fn since(&self, earlier: &SessionStatistics) -> SessionStatistics {
        let datagrams = DatagramCounts {
            received: self.datagrams.received.wrapping_sub(earlier.datagrams.received),
            late: self.datagrams.late.wrapping_sub(earlier.datagrams.late),
            other_match: self.datagrams.other_match.wrapping_sub(earlier.datagrams.other_match),
            malformed: self.datagrams.malformed.wrapping_sub(earlier.datagrams.malformed),
            long_gaps: self.datagrams.long_gaps.wrapping_sub(earlier.datagrams.long_gaps),
        };
        let prediction = PredictionCounts {
            new_ticks: self.prediction.new_ticks.wrapping_sub(earlier.prediction.new_ticks),
            predicted_ticks: self
                .prediction
                .predicted_ticks
                .wrapping_sub(earlier.prediction.predicted_ticks),
        };
        let corrections = CorrectionCounts {
            corrections: self
                .corrections
                .corrections
                .wrapping_sub(earlier.corrections.corrections),
            ticks: self.corrections.ticks.wrapping_sub(earlier.corrections.ticks),
            by_depth: std::array::from_fn(|depth| {
                self.corrections.by_depth[depth].wrapping_sub(earlier.corrections.by_depth[depth])
            }),
        };
        let stutters = StutterCounts {
            waiting_for_peer: self
                .stutters
                .waiting_for_peer
                .wrapping_sub(earlier.stutters.waiting_for_peer),
            no_room_for_local: self
                .stutters
                .no_room_for_local
                .wrapping_sub(earlier.stutters.no_room_for_local),
            tick_limit: self.stutters.tick_limit.wrapping_sub(earlier.stutters.tick_limit),
            skips: self.stutters.skips.wrapping_sub(earlier.stutters.skips),
        };
        SessionStatistics {
            datagrams,
            prediction,
            corrections,
            stutters,
            ..*self
        }
    }

    /// How many ticks past the confirmed one a new tick ran on average, itself included; 0
    /// before any.
    pub fn average_predicted_ticks(&self) -> f32 {
        if self.prediction.new_ticks == 0 {
            return 0.0;
        }
        self.prediction.predicted_ticks as f32 / self.prediction.new_ticks as f32
    }

    /// A line of what an interval saw since `earlier`, with the recent peaks: for a host that
    /// reports every few seconds.
    pub fn interval_line(&self, earlier: &SessionStatistics) -> StatisticsLine {
        StatisticsLine {
            statistics: self.since(earlier),
            peaks: self.recent_peaks,
        }
    }

    /// A line of everything since the session began, with its peaks.
    pub fn whole_line(&self) -> StatisticsLine {
        StatisticsLine {
            statistics: *self,
            peaks: self.peaks,
        }
    }

    /// Takes a round trip measured.
    pub(crate) fn take_round_trip(&mut self, milliseconds: u32) {
        self.round_trip.take(milliseconds);
        self.peaks.take_round_trip(milliseconds);
        self.recent_peaks.take_round_trip(milliseconds);
    }

    /// Takes the time between a datagram and the one received before it.
    pub(crate) fn take_gap(&mut self, milliseconds: u64) {
        if milliseconds > LONG_GAP_MILLISECONDS {
            self.datagrams.long_gaps = self.datagrams.long_gaps.saturating_add(1);
        }
        self.peaks.longest_gap_milliseconds = self.peaks.longest_gap_milliseconds.max(milliseconds);
        self.recent_peaks.longest_gap_milliseconds = self.recent_peaks.longest_gap_milliseconds.max(milliseconds);
    }

    /// Takes a new tick run with `predicted_ticks` ticks from the confirmed one through it on
    /// predicted buttons.
    pub(crate) fn take_new_tick(&mut self, predicted_ticks: u32) {
        self.prediction.new_ticks = self.prediction.new_ticks.saturating_add(1);
        self.prediction.predicted_ticks = self
            .prediction
            .predicted_ticks
            .saturating_add(u64::from(predicted_ticks));
        self.peaks.most_predicted_ticks = self.peaks.most_predicted_ticks.max(predicted_ticks);
        self.recent_peaks.most_predicted_ticks = self.recent_peaks.most_predicted_ticks.max(predicted_ticks);
    }

    /// Takes a correction that ran `depth` ticks again.
    pub(crate) fn take_correction(&mut self, depth: u32) {
        if depth == 0 {
            return;
        }
        self.corrections.corrections = self.corrections.corrections.saturating_add(1);
        self.corrections.ticks = self.corrections.ticks.saturating_add(depth);
        let bucket = (depth as usize).min(CORRECTION_DEPTHS) - 1;
        self.corrections.by_depth[bucket] = self.corrections.by_depth[bucket].saturating_add(1);
        self.peaks.deepest_correction = self.peaks.deepest_correction.max(depth);
        self.recent_peaks.deepest_correction = self.recent_peaks.deepest_correction.max(depth);
    }
}

/// Statistics as one line, formatted only when it is shown:
///
/// `rtt 142 ms (138-171), ahead 0 | ticks 300, predicted 2.1 avg 7 most | again 61 in 23,
/// deepest 5 | stalls 0 (peer 0, room 0, limit 0), skips 1 (5/2) | datagrams 300, gap 70 ms,
/// 2 long, 0 late, 0 dropped`
///
/// The skip's two numbers are this peer's measure and the peer's when it last skipped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatisticsLine {
    statistics: SessionStatistics,
    peaks: StatisticsPeaks,
}

impl fmt::Display for StatisticsLine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let statistics = &self.statistics;
        let peaks = &self.peaks;
        let stutters = &statistics.stutters;
        let datagrams = &statistics.datagrams;
        let skip = &statistics.time_sync_at_last_skip;
        write!(
            formatter,
            "rtt {} ms ({}-{}), ahead {} | ticks {}, predicted {:.1} avg {} most | again {} in {}, deepest {} \
             | stalls {} (peer {}, room {}, limit {}), skips {} ({}/{}) | datagrams {}, gap {} ms, {} long, \
             {} late, {} dropped",
            statistics.round_trip.smoothed_milliseconds(),
            peaks.least_round_trip_milliseconds,
            peaks.most_round_trip_milliseconds,
            statistics.time_sync.ticks_ahead,
            statistics.prediction.new_ticks,
            statistics.average_predicted_ticks(),
            peaks.most_predicted_ticks,
            statistics.corrections.ticks,
            statistics.corrections.corrections,
            peaks.deepest_correction,
            stutters.stalls(),
            stutters.waiting_for_peer,
            stutters.no_room_for_local,
            stutters.tick_limit,
            stutters.skips,
            skip.local_advantage,
            skip.remote_advantage,
            datagrams.received,
            peaks.longest_gap_milliseconds,
            datagrams.long_gaps,
            datagrams.late,
            datagrams.other_match + datagrams.malformed,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooths_the_round_trip_and_keeps_its_peaks() {
        let mut statistics = SessionStatistics::default();
        statistics.take_round_trip(140);
        assert_eq!(statistics.round_trip.smoothed_milliseconds(), 140);
        statistics.take_round_trip(220);
        assert_eq!(statistics.round_trip.smoothed_milliseconds(), 150);
        assert_eq!(statistics.round_trip.newest_milliseconds, 220);
        assert_eq!(statistics.peaks.least_round_trip_milliseconds, 140);
        assert_eq!(statistics.peaks.most_round_trip_milliseconds, 220);
        statistics.recent_peaks = StatisticsPeaks::default();
        statistics.take_round_trip(160);
        assert_eq!(statistics.recent_peaks.least_round_trip_milliseconds, 160);
        assert_eq!(statistics.peaks.least_round_trip_milliseconds, 140);
    }

    #[test]
    fn a_steady_round_trip_is_reached_however_small_the_change() {
        let mut statistics = SessionStatistics::default();
        statistics.take_round_trip(7);
        for _ in 0..100 {
            statistics.take_round_trip(14);
        }
        assert_eq!(statistics.round_trip.smoothed_milliseconds(), 14);
        for _ in 0..100 {
            statistics.take_round_trip(9);
        }
        assert_eq!(statistics.round_trip.smoothed_milliseconds(), 9);
    }

    #[test]
    fn an_interval_is_what_the_counters_grew_by() {
        let mut statistics = SessionStatistics::default();
        statistics.take_correction(3);
        statistics.take_new_tick(2);
        let earlier = statistics;
        statistics.take_correction(3);
        statistics.take_correction(CORRECTION_DEPTHS as u32 + 5);
        statistics.take_new_tick(4);
        let interval = statistics.since(&earlier);
        assert_eq!(interval.corrections.corrections, 2);
        assert_eq!(interval.corrections.ticks, 3 + CORRECTION_DEPTHS as u32 + 5);
        assert_eq!(interval.corrections.by_depth[2], 1);
        assert_eq!(interval.corrections.by_depth[CORRECTION_DEPTHS - 1], 1);
        assert_eq!(interval.prediction.new_ticks, 1);
        assert_eq!(interval.average_predicted_ticks(), 4.0);
        assert_eq!(interval.peaks.deepest_correction, CORRECTION_DEPTHS as u32 + 5);
        let line = statistics.interval_line(&earlier).to_string();
        assert!(line.contains("again 38 in 2, deepest 35"), "{line}");
    }
}
