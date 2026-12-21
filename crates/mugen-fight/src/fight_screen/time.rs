//! [`FightScreenTime`]: `[Time]`, the round's timer.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

/// `framespercount` when it isn't given.
const DEFAULT_FRAMES_PER_COUNT: i32 = 60;
/// A round's time when it has no limit.
const NO_LIMIT: i32 = -1;

/// The round's timer.
#[derive(Clone, PartialEq, Debug)]
pub struct FightScreenTime {
    /// `pos`, in motif pixels.
    pub position: IVec2,
    pub background: ElementDefinition,
    pub counter: ElementDefinition,
    /// How many ticks one count of the timer lasts.
    pub frames_per_count: i32,
}

/// What changes in the timer. What it counts is the round's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightScreenTimeState {
    pub background: ElementState,
    /// The counter's picture.
    pub counter: ElementState,
}

impl FightScreenTimeState {
    /// One tick. Follows Ikemen-GO: the pictures move on every tick the fight screen steps,
    /// whether or not `NoBarDisplay` hides it.
    pub(crate) fn step(&mut self, time: &FightScreenTime, animations: &AnimationFile) {
        time.background.step_animation(animations, &mut self.background);
        time.counter.step_animation(animations, &mut self.counter);
    }
}

/// `framespercount`, [`DEFAULT_FRAMES_PER_COUNT`] when it isn't given. Follows Ikemen-GO: it is
/// kept as written, zero or less too; such a timer shows no count (see
/// [`FightScreenTime::count`]), and what a round lasts with it is
/// [`FightScreenTime::round_ticks`]'s.
fn frames_per_count_of(section: &TextSection) -> i32 {
    section.get_or("framespercount", DEFAULT_FRAMES_PER_COUNT)
}

impl FightScreenTime {
    pub(crate) fn from_section(section: &TextSection) -> Self {
        Self {
            position: section.get_or("pos", IVec2::ZERO),
            background: ElementDefinition::from_section(section, "bg"),
            counter: ElementDefinition::from_section(section, "counter"),
            frames_per_count: frames_per_count_of(section),
        }
    }

    /// Where its elements are drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }

    /// What a round lasts, in ticks, when `mugen.cfg` gives it `round_time` counts: its counts of
    /// `framespercount` ticks, and one tick short of another count, so the first count shown lasts
    /// its full time. Follows Ikemen-GO's `LegacyTime`, the setting it has for counting as
    /// M.U.G.E.N does: 0 shows for a count before the time is over, where by default Ikemen-GO
    /// rounds the count up and ends a count sooner. Follows Ikemen-GO for the rest: a time below 0
    /// has no limit; a time that comes to no ticks, as a `round_time` or a `framespercount` of 0
    /// does, has none added and is over at once; and one that comes to fewer, from a
    /// `framespercount` below 0, has no limit.
    pub fn round_ticks(&self, round_time: i32) -> i32 {
        if round_time < 0 {
            return NO_LIMIT;
        }
        let ticks = round_time.saturating_mul(self.frames_per_count);
        match ticks {
            ticks if ticks < 0 => NO_LIMIT,
            0 => 0,
            ticks => ticks.saturating_add(self.frames_per_count - 1),
        }
    }

    /// The count to show for `time_left` ticks. `None` when the round has no limit, or when a
    /// `framespercount` of zero or less counts nothing.
    pub fn count(&self, time_left: i32) -> Option<i32> {
        (time_left >= 0 && self.frames_per_count > 0).then(|| time_left / self.frames_per_count)
    }
}

crate::digest_fields!(FightScreenTimeState { background, counter });

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn time() -> FightScreenTime {
        let file = TextFile::parse("[Time]\npos = 642,84\ncounter.font = 2,0,0\nframespercount = 30\n");
        FightScreenTime::from_section(file.section("Time").unwrap())
    }

    #[test]
    fn counts_in_its_frames_per_count() {
        let time = time();
        let time_left = time.round_ticks(99);
        assert_eq!(time_left, 2999);
        assert_eq!(time.count(time_left), Some(99));
    }

    #[test]
    fn a_round_without_a_limit_has_no_count() {
        let time = time();
        assert_eq!(time.count(time.round_ticks(-1)), None);
    }

    fn time_counting(frames_per_count: i32) -> FightScreenTime {
        let file = TextFile::parse(&format!("[Time]\nframespercount = {frames_per_count}\n"));
        FightScreenTime::from_section(file.section("Time").unwrap())
    }

    #[test]
    fn a_frames_per_count_is_kept_as_written() {
        assert_eq!(time_counting(60).round_ticks(99), 5999);
        assert_eq!(time_counting(60).count(5999), Some(99));
        assert_eq!(time_counting(0).frames_per_count, 0);
        assert_eq!(time_counting(-30).frames_per_count, -30);
        let unwritten = FightScreenTime::from_section(TextFile::parse("[Time]\n").section("Time").unwrap());
        assert_eq!(unwritten.frames_per_count, DEFAULT_FRAMES_PER_COUNT);
    }

    #[test]
    fn a_frames_per_count_of_zero_or_less_counts_nothing() {
        let zero = time_counting(0);
        assert_eq!(zero.round_ticks(99), 0, "no ticks: over at once");
        assert_eq!(zero.count(0), None);
        let negative = time_counting(-30);
        assert_eq!(negative.round_ticks(99), NO_LIMIT);
        assert_eq!(negative.count(100), None);
    }

    #[test]
    fn a_round_time_of_zero_lasts_no_ticks() {
        let time = time();
        assert_eq!(time.round_ticks(0), 0);
        assert_eq!(time.count(0), Some(0));
        assert_eq!(time.round_ticks(1), 59, "a positive time is unchanged");
        assert_eq!(time.round_ticks(-1), NO_LIMIT);
    }
}
