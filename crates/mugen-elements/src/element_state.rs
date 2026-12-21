//! [`ElementState`] and [`DisplayTime`]: an element's drawn picture, from tick to tick.

use std::num::NonZeroU32;

use mugen_animations::{Animation, AnimationState};

/// `displaytime`: how long an element shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DisplayTime {
    /// When it isn't given, or is 0 or less: it shows on.
    #[default]
    Unlimited,
    /// How many ticks it shows.
    Ticks(NonZeroU32),
}

impl DisplayTime {
    /// The display time a written `displaytime` gives. Follows Ikemen-GO: only a value above 0 ever
    /// hides an element.
    pub(crate) fn from_value(value: i32) -> Self {
        match u32::try_from(value).ok().and_then(NonZeroU32::new) {
            Some(ticks) => Self::Ticks(ticks),
            None => Self::Unlimited,
        }
    }
}

/// How far along an element is: where its action is and for how many ticks it has run, from the
/// first it was shown on. A plain value, for rollback.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ElementState {
    animation: AnimationState,
    /// The ticks since it was first shown, that one included: 0 before.
    ticks: u32,
    /// Whether it has shown for all its `displaytime`.
    time_over: bool,
}

impl ElementState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hands `fold` what can be read of it, each as a 64-bit word in a fixed order, for a hash
    /// of the state it is part of.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self {
            animation,
            ticks,
            time_over,
        } = self;
        animation.fold(&mut fold);
        fold(u64::from(*ticks));
        fold(u64::from(*time_over));
    }

    /// Where its action is. An element not shown yet is on its first frame.
    pub fn animation(&self) -> &AnimationState {
        &self.animation
    }

    /// Whether its time is over: it has shown for a `displaytime` above 0, so it is hidden until its
    /// owner [starts it again](Self::start_again). Follows Ikemen-GO, which stops drawing an element
    /// once its `displaytime` is over, until the element is reset.
    pub fn time_is_over(&self) -> bool {
        self.time_over
    }

    /// Starts the element again, as its owner does when it shows it anew: from its action's first
    /// frame and with all its time.
    pub fn start_again(&mut self) {
        *self = Self::new();
    }

    /// One tick of an element that plays `animation`, or of a sprite or a text when it is `None`,
    /// for `display_time`, the element `shown` this tick or not.
    ///
    /// Its time and its action start on the first tick it is shown, and go on from there on every
    /// tick, shown or not, as Ikemen-GO moves an element's action on each tick.
    pub(crate) fn step(&mut self, animation: Option<&Animation>, display_time: DisplayTime, shown: bool) {
        if self.ticks == 0 && !shown {
            return;
        }
        if let Some(animation) = animation {
            self.animation.step(animation);
        }
        self.ticks = self.ticks.saturating_add(1);
        if let DisplayTime::Ticks(ticks) = display_time {
            self.time_over |= self.ticks > ticks.get();
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_sprites::SpriteId;
    use mugen_text::TextFile;

    use super::*;

    fn for_ticks(ticks: i32) -> DisplayTime {
        DisplayTime::from_value(ticks)
    }

    #[test]
    fn only_a_displaytime_above_0_is_a_count() {
        for value in [i32::MIN, -9, -2, -1, 0] {
            assert_eq!(DisplayTime::from_value(value), DisplayTime::Unlimited, "{value}");
        }
        for value in [1, 60] {
            let DisplayTime::Ticks(ticks) = DisplayTime::from_value(value) else {
                panic!("{value} is a count")
            };
            assert_eq!(ticks.get(), value as u32);
        }
    }

    /// Whether a sprite's or a text's time is over after each of `ticks` ticks, for
    /// `display_time`, shown on the ticks, from 1, that `shown` says.
    fn over_after(display_time: DisplayTime, shown: impl Fn(u32) -> bool, ticks: u32) -> Vec<bool> {
        let mut state = ElementState::new();
        (1..=ticks)
            .map(|tick| {
                state.step(None, display_time, shown(tick));
                state.time_is_over()
            })
            .collect()
    }

    #[test]
    fn only_a_positive_displaytime_runs_out() {
        let always = |_| true;
        assert_eq!(over_after(DisplayTime::Unlimited, always, 9), [false; 9]);
        assert_eq!(over_after(for_ticks(3), always, 5), [false, false, false, true, true]);
    }

    #[test]
    fn a_picture_whose_time_ran_out_while_hidden_stays_hidden_once_shown() {
        // Shown on tick 1 and hidden on ticks 2 to 4, its time over on tick 4: asked for again from
        // tick 5, it isn't drawn.
        let shown = |tick| tick == 1 || tick >= 5;
        assert_eq!(
            over_after(for_ticks(3), shown, 8),
            [false, false, false, true, true, true, true, true]
        );
        assert_eq!(
            over_after(for_ticks(3), |tick| tick >= 3, 6),
            [false, false, false, false, false, true],
            "its time counts from the tick it is first shown"
        );
    }

    /// An action of four frames of 2 ticks, sprites 1,0 to 1,3, looping at its third.
    fn action() -> AnimationFile {
        let text =
            TextFile::parse("[Begin Action 900]\n1,0, 0,0, 2\n1,1, 0,0, 2\nLoopstart\n1,2, 0,0, 2\n1,3, 0,0, 2\n");
        AnimationFile::from_text(&text)
    }

    /// The sprite number an action's picture shows after each of `ticks` ticks, shown each
    /// tick, through `state`: `None` once its time is over, as it is hidden.
    fn frames_shown_by(state: &mut ElementState, display_time: DisplayTime, ticks: u32) -> Vec<Option<i32>> {
        let animations = action();
        let animation = animations.get(900).unwrap();
        (0..ticks)
            .map(|_| {
                state.step(Some(animation), display_time, true);
                (!state.time_is_over()).then(|| state.animation().frame(animation).sprite.image)
            })
            .collect()
    }

    /// [`frames_shown_by`] from an element not shown yet.
    fn frames_shown(display_time: DisplayTime, ticks: u32) -> Vec<Option<i32>> {
        frames_shown_by(&mut ElementState::new(), display_time, ticks)
    }

    #[test]
    fn an_action_that_lives_on_loops_at_its_loop_start() {
        let looping = [0, 0, 1, 1, 2, 2, 3, 3, 2, 2, 3, 3].map(Some);
        assert_eq!(frames_shown(DisplayTime::Unlimited, 12), looping);
    }

    #[test]
    fn a_count_of_ticks_hides_the_picture_until_it_is_started_again() {
        let mut state = ElementState::new();
        assert_eq!(
            frames_shown_by(&mut state, for_ticks(3), 4),
            [Some(0), Some(0), Some(1), None],
            "three ticks drawn, then hidden"
        );
        assert_eq!(
            frames_shown_by(&mut state, for_ticks(3), 3),
            [None; 3],
            "hidden till it is started again"
        );
        state.start_again();
        assert!(!state.time_is_over());
        assert_eq!(
            frames_shown_by(&mut state, for_ticks(3), 4),
            [Some(0), Some(0), Some(1), None],
            "from its first frame, for its whole time again"
        );
        assert_eq!(frames_shown(for_ticks(1), 3), [Some(0), None, None], "a tick only");
    }

    #[test]
    fn an_action_waits_for_its_element_to_show() {
        let animations = action();
        let animation = animations.get(900).unwrap();
        let mut state = ElementState::new();
        assert_eq!(
            state.animation().frame(animation).sprite,
            SpriteId::new(1, 0),
            "not started"
        );
        for _ in 0..5 {
            state.step(Some(animation), DisplayTime::Unlimited, false);
        }
        assert_eq!(state, ElementState::new(), "not shown yet");
        state.step(Some(animation), DisplayTime::Unlimited, true);
        assert_ne!(state, ElementState::new(), "from the first tick shown");
    }
}
