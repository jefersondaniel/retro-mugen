//! [`SlowMotion`]: how a knockout slows a fight, by skipping whole ticks.

/// Full speed, in thousandths.
const FULL_SPEED: i32 = 1000;
/// The speed slow motion starts at, in thousandths of full speed. Follows Ikemen-GO's default
/// slow.speed of 0.25.
const SLOWEST_SPEED: i32 = 250;
/// The last share of slow.time over which the speed rises linearly back to full speed: three
/// quarters. Follows Ikemen-GO's default slow.fadetime.
const SPEED_UP_SHARE_NUMERATOR: i32 = 3;
const SPEED_UP_SHARE_DENOMINATOR: i32 = 4;

/// The slow motion that follows a knockout. Follows Ikemen-GO: the speed starts at a quarter and
/// rises linearly to full speed over the last three quarters of slow.time, and every tick that
/// runs runs whole. The fight screen steps only on the ticks that run, so it slows with the
/// fight. What runs at full speed through it, the round end's calls and the announcements, steps
/// on every tick anyway. While `NoKOSlow` is in force the ticks run at full speed, and its time
/// still counts down with each of them.
///
/// Which ticks run follows Ikemen-GO's frame clock: each engine tick adds the speed to an
/// accumulator, and a tick runs each time the accumulator reaches the next whole tick; the others
/// are held back whole. The accumulator keeps what is left over past a whole tick, so a speed of a
/// third runs one tick in three however the ticks fall.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SlowMotion {
    /// Ticks that run before it ends.
    pub time: i32,
    /// Whether `NoKOSlow` is in force for the next tick, which then runs at full speed. The
    /// round sets it from what players asserted, once they have run.
    pub at_full_speed: bool,
    /// The speed of the ticks to come, in thousandths of full speed: worked out on each tick of
    /// the round's end that runs, from the ticks left.
    speed: i32,
    /// How far the ticks since the last that ran have gone toward the next, in thousandths of a
    /// tick: always less than a whole tick.
    progress: i32,
    /// Whether the tick under way is held back.
    held: bool,
}

impl SlowMotion {
    /// Starts it for `time` ticks that run. No time starts nothing.
    pub(crate) fn start(&mut self, time: i32) {
        if time <= 0 {
            return;
        }
        // Follows Ikemen-GO, whose fight runs at whole ticks up to the knockout: nothing is left
        // over toward the next tick as slow motion starts.
        *self = Self {
            time,
            at_full_speed: self.at_full_speed,
            speed: speed(time, time),
            progress: 0,
            held: false,
        };
    }

    /// What a tick does first: decides whether this tick runs or is held back.
    pub(crate) fn begin_tick(&mut self) {
        if self.time <= 0 {
            self.held = false;
            return;
        }
        let progress = self.progress_after_next_tick();
        self.held = progress < FULL_SPEED;
        self.progress = if self.held { progress } else { progress - FULL_SPEED };
    }

    /// Whether `NoKOSlow` is in force for the next tick: see
    /// [`at_full_speed`](Self::at_full_speed).
    pub(crate) fn set_at_full_speed(&mut self, at_full_speed: bool) {
        self.at_full_speed = at_full_speed;
    }

    /// Whether the next tick will be held back, asked between ticks: what [`holds_tick`](Self::holds_tick)
    /// answers once that tick has begun.
    pub fn holds_next_tick(&self) -> bool {
        self.time > 0 && self.progress_after_next_tick() < FULL_SPEED
    }

    /// Whether nothing will slow the next tick once it has begun, asked between ticks: what
    /// [`is_off`](Self::is_off) answers as that tick starts.
    pub fn is_off_next_tick(&self) -> bool {
        !self.holds_next_tick()
    }

    /// Whether this tick is held back, so players, the round and the bars wait for the next.
    pub fn holds_tick(&self) -> bool {
        self.held
    }

    /// Whether nothing slows the fight on this tick. Follows Ikemen-GO: a tick that runs runs
    /// whole, so only a held tick is slowed.
    pub fn is_off(&self) -> bool {
        !self.holds_tick()
    }

    /// Changes speed as the round's end goes on, on a tick that runs. `slow_time` is `slow.time`.
    /// Follows Ikemen-GO, which works out the speed at the end of each tick that runs from the
    /// ticks left before it counts that one off; the speed holds for the ticks after it.
    pub(crate) fn follow(&mut self, slow_time: i32) {
        if self.time <= 0 {
            return;
        }
        self.speed = speed(self.time, slow_time);
    }

    /// A tick that ran: one less of it, and it stops when there is none left.
    pub(crate) fn end_tick(&mut self) {
        if self.time <= 0 {
            return;
        }
        self.time -= 1;
        if self.time == 0 {
            // Over: nothing is left over toward a tick, and nothing slows a later one until the
            // next knockout. `NoKOSlow` stays as the round last set it.
            *self = Self {
                at_full_speed: self.at_full_speed,
                ..Self::default()
            };
        }
    }

    /// What the accumulator reaches once the next tick has added its speed: full speed while
    /// `NoKOSlow` is in force, as in Ikemen-GO, which keeps what was left over past a whole tick
    /// all the same.
    fn progress_after_next_tick(&self) -> i32 {
        let speed = if self.at_full_speed { FULL_SPEED } else { self.speed };
        self.progress + speed
    }
}

crate::digest_fields!(SlowMotion {
    time,
    at_full_speed,
    speed,
    progress,
    held
});

/// The speed with `remaining` ticks that run left of `slow_time`: the slowest speed until the
/// last share of `slow_time`, then rising linearly toward full speed.
fn speed(remaining: i32, slow_time: i32) -> i32 {
    let speed_up_time = slow_time * SPEED_UP_SHARE_NUMERATOR / SPEED_UP_SHARE_DENOMINATOR;
    if speed_up_time <= 0 || remaining >= speed_up_time {
        return SLOWEST_SPEED;
    }
    SLOWEST_SPEED + (FULL_SPEED - SLOWEST_SPEED) * (speed_up_time - remaining) / speed_up_time
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `frames` ticks, ending each that runs as the round does, and counts those that ran.
    fn run(slow_motion: &mut SlowMotion, frames: i32, slow_time: i32) -> i32 {
        let mut ran = 0;
        for _ in 0..frames {
            if slow_motion.time == 0 {
                break;
            }
            let holds = slow_motion.holds_next_tick();
            slow_motion.begin_tick();
            assert_eq!(
                slow_motion.holds_tick(),
                holds,
                "the guess between ticks is what the tick does"
            );
            if !slow_motion.holds_tick() {
                ran += 1;
                slow_motion.follow(slow_time);
                slow_motion.end_tick();
            }
        }
        ran
    }

    #[test]
    fn a_tick_that_runs_is_not_slowed() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(60);
        for _ in 0..4 {
            slow_motion.begin_tick();
            assert_eq!(slow_motion.is_off(), !slow_motion.holds_tick());
        }
    }

    #[test]
    fn the_speed_rises_to_full_over_the_last_three_quarters() {
        assert_eq!(speed(60, 60), SLOWEST_SPEED);
        assert_eq!(speed(45, 60), SLOWEST_SPEED);
        assert_eq!(speed(30, 60), 500);
        assert_eq!(speed(1, 60), 983);
    }

    #[test]
    fn slow_motion_takes_longer_than_its_ticks() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(60);
        let ran = run(&mut slow_motion, 60, 60);
        assert!(ran < 60, "only {ran} of 60 ticks ran in the first 60");
    }

    #[test]
    fn at_full_speed_no_tick_is_held_and_the_time_still_counts_down() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(60);
        slow_motion.set_at_full_speed(true);
        for _ in 0..4 {
            assert!(!slow_motion.holds_next_tick());
            slow_motion.begin_tick();
            assert!(slow_motion.is_off());
            slow_motion.follow(60);
            slow_motion.end_tick();
        }
        assert_eq!(slow_motion.time, 56, "each tick that ran counted");
        slow_motion.set_at_full_speed(false);
        slow_motion.begin_tick();
        assert!(slow_motion.holds_tick(), "slowed again once it is no longer in force");
    }

    /// `slow.time` in the tests below: the stock motif's.
    const SLOW_TIME: i32 = 60;

    /// One engine tick as the fight runs it: begun, and, when it runs, followed and ended as a
    /// tick of the round's end. Says whether it ran, having checked that the answer asked between
    /// ticks is what the tick does.
    fn engine_tick(slow_motion: &mut SlowMotion) -> bool {
        let held_next = slow_motion.holds_next_tick();
        slow_motion.begin_tick();
        assert_eq!(
            slow_motion.holds_tick(),
            held_next,
            "the answer between ticks is what the tick does"
        );
        if slow_motion.holds_tick() {
            return false;
        }
        slow_motion.follow(SLOW_TIME);
        slow_motion.end_tick();
        true
    }

    /// The engine ticks, counted from 1, on which a slow motion of `SLOW_TIME` ran a tick, until
    /// it ended.
    fn ticks_run() -> Vec<i32> {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(SLOW_TIME);
        let most_engine_ticks = SLOW_TIME * FULL_SPEED / SLOWEST_SPEED;
        let mut runs = Vec::new();
        for engine_tick_number in 1..=most_engine_ticks {
            if slow_motion.time == 0 {
                break;
            }
            if engine_tick(&mut slow_motion) {
                runs.push(engine_tick_number);
            }
        }
        assert_eq!(
            slow_motion.time, 0,
            "it ends before every tick could have run at the slowest"
        );
        runs
    }

    #[test]
    fn exactly_its_ticks_run_then_nothing_is_held_and_it_is_back_to_its_default() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(SLOW_TIME);
        let mut ran = 0;
        while slow_motion.time > 0 {
            if engine_tick(&mut slow_motion) {
                ran += 1;
            }
        }
        assert_eq!(ran, SLOW_TIME);
        assert_eq!(slow_motion, SlowMotion::default());
        for _ in 0..SLOW_TIME {
            assert!(engine_tick(&mut slow_motion), "no tick is held once it is over");
        }
        assert_eq!(slow_motion, SlowMotion::default(), "nothing winds it up afterwards");
    }

    #[test]
    fn over_the_slowest_stretch_the_ticks_that_run_are_its_share() {
        // The speed stays the slowest until the last three quarters of slow.time are left.
        let slowest_runs = SLOW_TIME - SLOW_TIME * SPEED_UP_SHARE_NUMERATOR / SPEED_UP_SHARE_DENOMINATOR;
        let stretch = slowest_runs * FULL_SPEED / SLOWEST_SPEED;
        let runs = ticks_run();
        let ran_in_stretch = runs.iter().filter(|&&tick| tick <= stretch).count();
        assert_eq!(ran_in_stretch as i32 * FULL_SPEED, stretch * SLOWEST_SPEED);
        let every = FULL_SPEED / SLOWEST_SPEED;
        let expected: Vec<i32> = (1..=slowest_runs).map(|run| run * every).collect();
        assert_eq!(runs[..slowest_runs as usize], expected[..], "one tick in four, evenly");
    }

    #[test]
    fn the_share_of_ticks_that_run_rises_with_the_speed() {
        const WINDOW: i32 = 20;
        let runs = ticks_run();
        let last_tick = *runs.last().expect("ticks ran");
        let whole_windows = last_tick / WINDOW;
        let ran_in: Vec<usize> = (0..whole_windows)
            .map(|window| {
                runs.iter()
                    .filter(|&&tick| tick > window * WINDOW && tick <= (window + 1) * WINDOW)
                    .count()
            })
            .collect();
        assert!(
            ran_in.windows(2).all(|pair| pair[0] <= pair[1]),
            "the share never falls: {ran_in:?}"
        );
        assert!(ran_in.last() > ran_in.first(), "and it rises: {ran_in:?}");
    }

    #[test]
    fn the_answer_between_ticks_is_what_every_tick_does_through_no_ko_slow() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(SLOW_TIME);
        let mut engine_ticks = 0;
        while slow_motion.time > 0 {
            // `NoKOSlow` comes and goes, as a character asserting it on some ticks makes it.
            const NO_KO_SLOW_EVERY: i32 = 7;
            slow_motion.set_at_full_speed(engine_ticks % NO_KO_SLOW_EVERY == 0);
            engine_tick(&mut slow_motion);
            engine_ticks += 1;
        }
    }

    #[test]
    fn the_digest_changes_when_the_accumulator_does() {
        let digest_of = |slow_motion: &SlowMotion| {
            let mut hasher = crate::state_digest::StateHasher::new();
            crate::state_digest::StateDigest::digest_into(slow_motion, &mut hasher);
            hasher.finish()
        };
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(SLOW_TIME);
        let started = slow_motion;
        let started_digest = digest_of(&slow_motion);
        slow_motion.begin_tick();
        assert!(slow_motion.holds_tick());
        assert_eq!(slow_motion.time, started.time, "a held tick counts nothing off");
        assert_ne!(digest_of(&slow_motion), started_digest);
        let once_held = digest_of(&slow_motion);
        slow_motion.begin_tick();
        assert_ne!(digest_of(&slow_motion), once_held, "the accumulator went on");
    }

    #[test]
    fn no_time_starts_nothing() {
        let mut slow_motion = SlowMotion::default();
        slow_motion.start(0);
        assert_eq!(slow_motion, SlowMotion::default());
    }
}
