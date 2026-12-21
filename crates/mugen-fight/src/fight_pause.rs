//! [`FightPauses`]: `Pause` and `SuperPause`, which stop whoever they don't let move.

/// What a player that can't move keeps its commands at near a pause's end: true on the pause's
/// last tick and on the first tick after it, as Ikemen-GO's one tick added to each command's
/// buffer does.
const COMMAND_TIME_PAST_THE_END: i32 = 2;
/// The tick a pause is in, counted in what it has left of itself as `endcmdbuftime` is.
const THIS_TICK: i32 = 1;

/// The two kinds of pause.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PauseKind {
    /// `Pause`.
    Pause,
    /// `SuperPause`, which goes before a pause.
    SuperPause,
}

/// How long something moves in each kind of pause. What a value allows, and how it is spent, is
/// for whoever keeps it to say: a player, a helper and a projectile spend theirs, an explod
/// measures its age against it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MoveTimes {
    pub in_pause: i32,
    pub in_super_pause: i32,
}

impl MoveTimes {
    /// No time to move in either.
    pub const NONE: Self = Self::in_both(0);

    pub const fn in_both(time: i32) -> Self {
        Self {
            in_pause: time,
            in_super_pause: time,
        }
    }

    /// How long it moves in a pause of `kind`.
    pub fn in_kind(&self, kind: PauseKind) -> i32 {
        match kind {
            PauseKind::Pause => self.in_pause,
            PauseKind::SuperPause => self.in_super_pause,
        }
    }

    pub(crate) fn in_kind_mut(&mut self, kind: PauseKind) -> &mut i32 {
        match kind {
            PauseKind::Pause => &mut self.in_pause,
            PauseKind::SuperPause => &mut self.in_super_pause,
        }
    }
}

/// A pause that runs, or waits for a super pause to be over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RunningPause {
    /// Ticks it has left, the one in force on its last tick having none.
    pub time: i32,
    pub pauses_background: bool,
    /// How long before its end what is pressed is kept for when it ends (`endcmdbuftime`).
    pub end_command_buffer_time: i32,
}

impl RunningPause {
    fn has_time_left(&self) -> bool {
        self.time > 0
    }
}

/// A super pause that runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RunningSuperPause {
    pub pause: RunningPause,
    /// The slot of the player that made it, when it darkens the others.
    pub darkened_by: Option<usize>,
}

/// The pauses of the fight, one of each kind at most: a new one takes the place of the one of
/// its kind, however long either lasts, as authors found:
/// <https://w.atwiki.jp/mugencns/pages/248.html>. Ikemen-GO keeps the longer one unless one player made
/// both. A super pause goes before a pause, which goes on once it is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightPauses {
    pub(crate) pause: Option<RunningPause>,
    pub(crate) super_pause: Option<RunningSuperPause>,
    /// Which one holds the fight on this tick. Kept, as one that state code starts holds it only
    /// from the next tick, and one on its last tick has no time left.
    pub(crate) in_force: Option<PauseKind>,
}

impl FightPauses {
    /// Which one is in force on this tick, and one tick less of it unless `counts_down` is false.
    /// One that has run out goes.
    ///
    /// Follows Ikemen-GO: a pause counts down on every tick that runs, slowed by a knockout or
    /// not, so `counts_down` is false only on a tick slow motion holds back, on which nothing of
    /// the fight runs.
    pub(crate) fn begin_tick(&mut self, counts_down: bool) {
        self.pause = self.pause.filter(RunningPause::has_time_left);
        self.super_pause = self.super_pause.filter(|running| running.pause.has_time_left());
        self.in_force = if self.super_pause.is_some() {
            Some(PauseKind::SuperPause)
        } else {
            self.pause.map(|_| PauseKind::Pause)
        };
        let spent = i32::from(counts_down);
        if let Some(running) = &mut self.super_pause {
            running.pause.time -= spent;
        } else if let Some(pause) = &mut self.pause {
            pause.time -= spent;
        }
    }

    /// The pause in force on this tick.
    fn running(&self) -> Option<&RunningPause> {
        match self.in_force? {
            PauseKind::Pause => self.pause.as_ref(),
            PauseKind::SuperPause => self.super_pause.as_ref().map(|running| &running.pause),
        }
    }

    /// The slot of the player whose super pause darkens everything else on this tick, if one does.
    /// Follows Ikemen-GO: on every tick the super pause is in force, from its first to its last.
    pub fn darkened_by(&self) -> Option<usize> {
        self.super_pause
            .filter(|_| self.in_force == Some(PauseKind::SuperPause))?
            .darkened_by
    }

    /// The kind of pause in force on this tick, if one is: what the screen shows frozen.
    pub fn kind_in_force(&self) -> Option<PauseKind> {
        self.in_force
    }

    pub(crate) fn stops_background(&self) -> bool {
        self.running().is_some_and(|pause| pause.pauses_background)
    }

    /// Whether a player with what it has left of moving may run on this tick.
    pub(crate) fn lets_run(&self, move_times: &MoveTimes) -> bool {
        self.in_force.is_none_or(|kind| move_times.in_kind(kind) != 0)
    }

    /// What commands of a player that doesn't move are kept at on this tick: 0, which keeps
    /// nothing, but near the end of the pause in force for a player that can't move in it.
    ///
    /// Follows Ikemen-GO: near the end is while what the pause has left, this tick included, is
    /// at most its `endcmdbuftime`; what is true then is still true on the first tick after it.
    pub(crate) fn least_command_time(&self, move_times: &MoveTimes) -> i32 {
        let near_the_end = self
            .running()
            .is_some_and(|pause| pause.time + THIS_TICK <= pause.end_command_buffer_time);
        if near_the_end && !self.lets_run(move_times) {
            COMMAND_TIME_PAST_THE_END
        } else {
            0
        }
    }
}

crate::digest_variants!(PauseKind {
    Pause => 0,
    SuperPause => 1,
});
crate::digest_fields!(MoveTimes {
    in_pause,
    in_super_pause,
});
crate::digest_fields!(RunningPause {
    time,
    pauses_background,
    end_command_buffer_time,
});
crate::digest_fields!(RunningSuperPause { pause, darkened_by });
crate::digest_fields!(FightPauses {
    pause,
    super_pause,
    in_force,
});

#[cfg(test)]
mod tests {
    use super::*;

    fn lasting(time: i32) -> RunningPause {
        RunningPause {
            time,
            pauses_background: true,
            end_command_buffer_time: 0,
        }
    }

    fn pause(time: i32) -> FightPauses {
        FightPauses {
            pause: Some(lasting(time)),
            ..FightPauses::default()
        }
    }

    fn super_pause(time: i32, darkened_by: Option<usize>) -> FightPauses {
        FightPauses {
            super_pause: Some(RunningSuperPause {
                pause: lasting(time),
                darkened_by,
            }),
            ..FightPauses::default()
        }
    }

    #[test]
    fn a_super_pause_goes_first_and_a_pause_waits() {
        let mut both = FightPauses {
            super_pause: super_pause(1, None).super_pause,
            ..pause(2)
        };
        both.begin_tick(true);
        assert_eq!(both.kind_in_force(), Some(PauseKind::SuperPause));
        both.begin_tick(true);
        assert_eq!(both.kind_in_force(), Some(PauseKind::Pause));
        assert_eq!(
            both.pause.map(|pause| pause.time),
            Some(1),
            "it didn't count down during the super pause"
        );
    }

    #[test]
    fn pauses_that_are_over_leave_nothing() {
        let mut both = FightPauses {
            super_pause: super_pause(1, Some(1)).super_pause,
            ..pause(1)
        };
        for _ in 0..3 {
            both.begin_tick(true);
        }
        assert_eq!(both, FightPauses::default());
    }

    #[test]
    fn who_may_run_is_who_has_time_to_move_in_the_kind_in_force() {
        let in_pause = MoveTimes {
            in_pause: 3,
            in_super_pause: 0,
        };
        let mut paused = pause(5);
        paused.begin_tick(true);
        assert!(paused.lets_run(&in_pause));
        assert!(!paused.lets_run(&MoveTimes::NONE));
        let mut super_paused = super_pause(5, None);
        super_paused.begin_tick(true);
        assert!(!super_paused.lets_run(&in_pause));
        assert!(FightPauses::default().lets_run(&MoveTimes::NONE));
    }

    #[test]
    fn a_super_pause_darkens_on_each_tick_it_is_in_force() {
        let mut pauses = super_pause(2, Some(1));
        let darkened: Vec<Option<usize>> = (0..3)
            .map(|_| {
                pauses.begin_tick(true);
                pauses.darkened_by()
            })
            .collect();
        assert_eq!(darkened, [Some(1), Some(1), None]);
    }

    #[test]
    fn commands_are_kept_only_near_the_end_and_for_who_cant_move() {
        let buffering = |time, end_command_buffer_time| FightPauses {
            pause: Some(RunningPause {
                end_command_buffer_time,
                ..lasting(time)
            }),
            ..FightPauses::default()
        };
        let mut pauses = buffering(4, 2);
        let kept: Vec<i32> = (0..5)
            .map(|_| {
                pauses.begin_tick(true);
                pauses.least_command_time(&MoveTimes::NONE)
            })
            .collect();
        assert_eq!(
            kept,
            [0, 0, COMMAND_TIME_PAST_THE_END, COMMAND_TIME_PAST_THE_END, 0],
            "its last two ticks, and nothing once it is over"
        );
        let mut pauses = buffering(1, 1);
        pauses.begin_tick(true);
        assert_eq!(pauses.least_command_time(&MoveTimes::NONE), COMMAND_TIME_PAST_THE_END);
        assert_eq!(
            pauses.least_command_time(&MoveTimes::in_both(3)),
            0,
            "one that moves keeps nothing"
        );
        let mut pauses = buffering(1, 0);
        pauses.begin_tick(true);
        assert_eq!(pauses.least_command_time(&MoveTimes::NONE), 0, "endcmdbuftime = 0");
    }
}
