//! [`OnlineReport`]: what the program logs of an online fight, every few seconds and once when it
//! ends: the session's measures of the connection and of rollback, and how long the game's update
//! took on frames that ran ticks again and on frames that did not. A line is formatted only when
//! it is logged.

use std::time::Duration;

use netplay::rollback::TimeTally;
use netplay::SessionStatistics;
use retro_mugen_game::RetroMugenGame;

use crate::host_clock::HostClock;

/// How often a line is logged during an online fight.
const REPORT_INTERVAL: Duration = Duration::from_secs(5);

/// How long the game's update took, on frames that ran ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct UpdateTimes {
    /// Frames whose ticks ran nothing again.
    plain: TimeTally,
    /// Frames that ran ticks again.
    correcting: TimeTally,
}

impl UpdateTimes {
    /// Tallies an update that took `took` microseconds, if it ran ticks.
    fn take(&mut self, took: u64, game: &RetroMugenGame) {
        if game.ticks_in_last_update() == 0 {
            return;
        }
        if game.replayed_ticks_in_last_update() > 0 {
            self.correcting.take(took);
        } else {
            self.plain.take(took);
        }
    }

    fn since(&self, earlier: &UpdateTimes) -> UpdateTimes {
        UpdateTimes {
            plain: self.plain.since(&earlier.plain),
            correcting: self.correcting.since(&earlier.correcting),
        }
    }
}

/// The fight followed, and what the last line was taken from.
#[derive(Clone, Copy)]
struct FollowedFight {
    next_line_at: Duration,
    /// The statistics as the last frame left them: what the summary says once the fight is gone.
    latest: SessionStatistics,
    earlier: SessionStatistics,
    times: UpdateTimes,
    earlier_times: UpdateTimes,
}

pub(crate) struct OnlineReport {
    clock: HostClock,
    /// When the frame's update began, on the clock.
    update_began: u64,
    fight: Option<FollowedFight>,
}

impl OnlineReport {
    pub(crate) fn new() -> Self {
        Self {
            clock: HostClock::new(),
            update_began: 0,
            fight: None,
        }
    }

    /// Just before the game's update.
    pub(crate) fn before_update(&mut self) {
        self.update_began = self.clock.now_microseconds();
    }

    /// Just after the game's update, `now` on the engine's clock: tallies how long it took, and
    /// logs a line when one is due or a fight has ended.
    pub(crate) fn after_update(&mut self, game: &mut RetroMugenGame, now: Duration) {
        let took = self.clock.now_microseconds().saturating_sub(self.update_began);
        let statistics = game.online_statistics();
        // A fight that ended, or that a new one replaced, has its summary.
        if let Some(fight) = &mut self.fight {
            let replaced = statistics.is_some_and(|new| new.prediction.new_ticks < fight.latest.prediction.new_ticks);
            if statistics.is_none() || replaced {
                // The update the fight went in ran its last ticks, perhaps corrections: they and
                // that update's time are the fight's.
                if let Some(ended) = game.ended_online_fight_statistics() {
                    fight.latest = ended;
                    if statistics.is_none() {
                        fight.times.take(took, game);
                    }
                }
                log_summary(fight);
                self.fight = None;
            }
        }
        let Some(statistics) = statistics else {
            return;
        };
        let fight = self.fight.get_or_insert(FollowedFight {
            next_line_at: now + REPORT_INTERVAL,
            latest: statistics,
            earlier: SessionStatistics::default(),
            times: UpdateTimes::default(),
            earlier_times: UpdateTimes::default(),
        });
        fight.latest = statistics;
        fight.times.take(took, game);
        if now < fight.next_line_at {
            return;
        }
        let times = fight.times.since(&fight.earlier_times);
        engine::log::info!(
            "online fight, last {} s: {} | update {}, with corrections {}",
            REPORT_INTERVAL.as_secs(),
            statistics.interval_line(&fight.earlier),
            times.plain,
            times.correcting
        );
        fight.next_line_at = now + REPORT_INTERVAL;
        fight.earlier = statistics;
        fight.times.plain.restart_recent_most();
        fight.times.correcting.restart_recent_most();
        fight.earlier_times = fight.times;
        game.restart_online_recent_peaks();
    }
}

fn log_summary(fight: &FollowedFight) {
    engine::log::info!(
        "online fight, whole: {} | update {}, with corrections {}",
        fight.latest.whole_line(),
        fight.times.plain,
        fight.times.correcting
    );
}
