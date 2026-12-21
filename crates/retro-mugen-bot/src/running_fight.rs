//! [`RunningFight`]: a match's fight from its tick 0, paced by the real clock.

use std::time::Duration;

use retro_mugen_game::TickClock;

use crate::bot_fight::BotFight;
use crate::fight_report::FightReport;

/// A fight that has begun: when it did, the clock that says how many of its ticks are due, and
/// whether its result went to the other peer.
pub struct RunningFight {
    pub fight: BotFight,
    /// When tick 0 was due, on the bot's clock.
    began: Duration,
    /// When ticks were last counted, on the bot's clock.
    counted_until: Duration,
    clock: TickClock,
    ticks_per_second: u32,
    pub result_sent: bool,
    /// The peer's result came, the same as this one's.
    pub peer_result_equal: bool,
    report: FightReport,
}

impl RunningFight {
    /// `fight`, beginning `now` on the bot's clock, its ticks `ticks_per_second` apart.
    pub fn begin(fight: BotFight, now: Duration, ticks_per_second: u32) -> Self {
        Self {
            fight,
            began: now,
            counted_until: now,
            clock: TickClock::default(),
            ticks_per_second,
            result_sent: false,
            peer_result_equal: false,
            report: FightReport::new(now),
        }
    }

    /// The line of what the last few seconds saw, if one is due at `now` on the bot's clock.
    pub fn interval_line(&mut self, now: Duration) -> Option<String> {
        let line = self
            .report
            .interval_line(now, self.fight.statistics(), self.fight.advance_times())?;
        self.fight.restart_recent_peaks();
        Some(line)
    }

    /// The line of the whole fight, which ended as `how_it_ended` says.
    pub fn summary_line(&self, how_it_ended: &str) -> String {
        FightReport::summary_line(how_it_ended, self.fight.statistics(), self.fight.advance_times())
    }

    /// How long the fight has run at `now`, in milliseconds: what its session is told.
    pub fn milliseconds_at(&self, now: Duration) -> u64 {
        now.saturating_sub(self.began).as_millis() as u64
    }

    /// How many ticks are due since the last call, at `now`. A wait too long to catch up on is
    /// dropped, as the game's clock drops it.
    pub fn ticks_due(&mut self, now: Duration) -> u32 {
        let frame = now.saturating_sub(self.counted_until);
        self.counted_until = now;
        self.clock.advance(frame, self.ticks_per_second)
    }
}
