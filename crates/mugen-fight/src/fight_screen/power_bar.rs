//! [`PowerBar`]: one player's part of `[Powerbar]`.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_text::TextSection;

use super::bar::{BarAnimations, BarElements};
use super::{BarSpan, BACKGROUND_ELEMENT_COUNT};
use crate::Player;

/// How much power makes one level, which is what the counter shows.
pub const POWER_PER_LEVEL: i32 = 1000;
/// Levels whose reaching can play a sound: `level1.snd` to `level9.snd`.
pub const SOUNDED_LEVELS: usize = 10;

/// How `mid` trails the power shown, after Ikemen-GO's power bar: the mid power falls by a 144th
/// of the bar a tick, and never below a floor that follows the power down, drained by the gap
/// over 12 plus 144 times the gap's share of the bar, and up at once.
const MID_FALL_TICKS: i64 = 144;
const MID_DRAIN_BASE: f64 = 12.0;
const MID_DRAIN_GROWTH: f64 = 144.0;
/// What the mid power is worked out in: thousandths of a power point, in 64 bits, so any power
/// an `i32` holds fits.
const FINE: i64 = 1000;

/// One player's power bar.
#[derive(Clone, PartialEq, Debug)]
pub struct PowerBar {
    pub bar: BarElements,
    /// Shows the levels of power the player has.
    pub counter: ElementDefinition,
}

/// What changes in a power bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PowerBarState {
    /// The power `front` and the counter show.
    pub shown_power: i32,
    /// The power the end of `mid` shows: what the power was, trailing it down.
    pub mid_power: i32,
    /// The mid power and the floor it falls to, in [`FINE`] parts of a power point.
    mid_fine: i64,
    mid_floor: i64,
    /// The player's whole levels of power, as last seen, to know when it reaches a new one.
    level: i32,
    animations: BarAnimations,
    /// The counter's picture.
    counter: ElementState,
}

impl PowerBar {
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        Self {
            bar: BarElements::from_section(section, player),
            counter: ElementDefinition::from_section(section, &format!("{player}.counter")),
        }
    }

    /// Where `front` shows, if it shows.
    /// Follows Ikemen-GO, as the life bar does: the shown power's share of the range's pixels,
    /// both ends counted, rounded to the nearest, from the end it is anchored at.
    pub fn front_span(&self, player: &Player, state: &PowerBarState, scale: f32) -> Option<BarSpan> {
        self.bar
            .pixels(scale)
            .span_between(0, state.shown_power, player.power_maximum())
    }

    /// Where `mid` shows, if it shows: from where the front ends to the mid power's share.
    /// Follows Ikemen-GO.
    pub fn mid_span(&self, player: &Player, state: &PowerBarState, scale: f32) -> Option<BarSpan> {
        self.bar
            .pixels(scale)
            .span_between(state.shown_power, state.mid_power, player.power_maximum())
    }

    /// What the counter shows: the level of the power now. Follows Ikemen-GO.
    pub fn level(state: &PowerBarState) -> i32 {
        state.shown_power / POWER_PER_LEVEL
    }
}

impl PowerBarState {
    pub(crate) fn new(player: &Player) -> Self {
        Self {
            shown_power: player.power(),
            mid_power: player.power(),
            mid_fine: fine(player.power()),
            mid_floor: fine(player.power()),
            level: player.power() / POWER_PER_LEVEL,
            animations: BarAnimations::default(),
            counter: ElementState::new(),
        }
    }

    /// Moves on, and follows `player`'s power. Gives the level it just went up to, if it did,
    /// for its sound. `values_move` is whether the tick runs: false on one that knockout slow
    /// motion holds back. `drawn` is whether the fight screen is drawn: not while `NoBarDisplay`
    /// hides it.
    pub(crate) fn step(
        &mut self,
        bar: &PowerBar,
        animations: &AnimationFile,
        player: &Player,
        values_move: bool,
        drawn: bool,
    ) -> Option<usize> {
        // Follows Ikemen-GO: the bar steps on every tick that runs, whether or not it is drawn;
        // the bar and its counter show the power at once, the mid trails it, and a level
        // reached sounds only while the bars show.
        if !values_move {
            return None;
        }
        self.animations.step(&bar.bar, animations);
        bar.counter.step_animation(animations, &mut self.counter);
        self.shown_power = player.power();
        self.trail_mid(player);
        let level = self.shown_power / POWER_PER_LEVEL;
        let previous = std::mem::replace(&mut self.level, level);
        if !drawn || level <= previous {
            return None;
        }
        usize::try_from(level).ok().filter(|level| *level < SOUNDED_LEVELS)
    }

    /// Moves the mid power one tick down toward the power shown, out of `player`'s most power.
    fn trail_mid(&mut self, player: &Player) {
        let power = fine(self.shown_power);
        let maximum = fine(player.power_maximum().max(1));
        self.mid_fine -= maximum / MID_FALL_TICKS;
        if power < self.mid_floor {
            let gap = (power - self.mid_floor) as f64;
            let share = gap / maximum as f64;
            self.mid_floor += (gap / (MID_DRAIN_BASE - share * MID_DRAIN_GROWTH)) as i64;
        } else {
            self.mid_floor = power;
        }
        self.mid_fine = self.mid_fine.max(self.mid_floor);
        self.mid_power = ((self.mid_fine + FINE / 2) / FINE).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    }

    pub fn background_animations(&self) -> &[ElementState; BACKGROUND_ELEMENT_COUNT] {
        &self.animations.backgrounds
    }

    /// The animation state of `mid`.
    pub fn mid_animation(&self) -> &ElementState {
        &self.animations.mid
    }

    /// The animation state of `front`.
    pub fn front_animation(&self) -> &ElementState {
        &self.animations.front
    }

    /// The counter's animation, when it is one rather than a number.
    pub fn counter_animation(&self) -> &ElementState {
        &self.counter
    }
}

/// `power` in [`FINE`] parts of a power point.
fn fine(power: i32) -> i64 {
    i64::from(power) * FINE
}

crate::digest_fields!(PowerBarState {
    shown_power,
    mid_power,
    mid_fine,
    mid_floor,
    level,
    animations,
    counter,
});

#[cfg(test)]
mod tests {
    use mugen_geometry::IVec2;
    use mugen_text::TextFile;

    use super::*;

    fn bar(keys: &str) -> PowerBar {
        let file = TextFile::parse(&format!("[Powerbar]\n{keys}"));
        PowerBar::from_section(file.section("Powerbar").unwrap(), "p1")
    }

    /// A player with `power` out of 3000.
    fn with_power_of_3000(power: i32) -> Player {
        let mut player = with_power(power);
        player.cells[mugen_expressions::cell::POWER_MAXIMUM] = 3000;
        player
    }

    /// A bar of `range` from 100 across, of no element, as a file need not say.
    fn bar_of(range: IVec2) -> PowerBar {
        PowerBar {
            bar: BarElements {
                position: IVec2::new(100, 0),
                range,
                backgrounds: Default::default(),
                mid: ElementDefinition::default(),
                front: ElementDefinition::default(),
            },
            counter: ElementDefinition::default(),
        }
    }

    #[test]
    fn no_power_shows_no_front_and_a_third_shows_a_third_from_where_the_bar_starts() {
        let rightwards = bar_of(IVec2::new(0, 89));
        let state = |power| PowerBarState::new(&with_power_of_3000(power));
        assert_eq!(rightwards.front_span(&with_power_of_3000(0), &state(0), 1.0), None);
        let third = with_power_of_3000(1000);
        assert_eq!(
            rightwards.front_span(&third, &state(1000), 1.0),
            Some(BarSpan { left: 100, right: 130 })
        );
        let leftwards = bar_of(IVec2::new(0, -89));
        assert_eq!(
            leftwards.front_span(&third, &state(1000), 1.0),
            Some(BarSpan { left: 71, right: 101 }),
            "from its right end"
        );
        assert_eq!(
            rightwards.front_span(&third, &state(1000), 2.0),
            Some(BarSpan { left: 200, right: 260 })
        );
    }

    #[test]
    fn the_mid_trails_the_power_spent_and_shows_beyond_the_front() {
        let bar = bar_of(IVec2::new(0, 89));
        let animations = AnimationFile::default();
        let full = with_power_of_3000(3000);
        let mut state = PowerBarState::new(&full);
        let spent = with_power_of_3000(1000);
        state.step(&bar, &animations, &spent, true, true);
        assert_eq!(state.shown_power, 1000, "the front shows the power at once");
        assert!(state.mid_power > 2900, "the mid falls slowly: {}", state.mid_power);
        assert_eq!(
            bar.mid_span(&spent, &state, 1.0).map(|span| span.left),
            Some(130),
            "from where the front ends"
        );
        let mut last = state.mid_power;
        for _ in 0..300 {
            state.step(&bar, &animations, &spent, true, true);
            assert!(state.mid_power <= last);
            last = state.mid_power;
        }
        assert_eq!(state.mid_power, 1000, "down to the power");
        assert_eq!(bar.mid_span(&spent, &state, 1.0), None);
        state.step(&bar, &animations, &with_power_of_3000(2000), true, true);
        assert_eq!(state.mid_power, 2000, "and up with it at once");
    }

    #[test]
    fn the_counter_shows_whole_levels() {
        let mut player = Player::default();
        player.cells[mugen_expressions::cell::POWER] = 2999;
        assert_eq!(PowerBar::level(&PowerBarState::new(&player)), 2);
    }

    fn with_power(power: i32) -> Player {
        let mut player = Player::default();
        player.cells[mugen_expressions::cell::POWER] = power;
        player
    }

    #[test]
    fn the_shown_power_and_the_counters_level_follow_the_power_at_once() {
        let bar = bar("p1.counter.font = 4,0,0\n");
        let animations = AnimationFile::default();
        let mut state = PowerBarState::new(&with_power(0));
        let reached = state.step(&bar, &animations, &with_power(2500), true, true);
        assert_eq!((state.shown_power, PowerBar::level(&state)), (2500, 2));
        assert_eq!(reached, Some(2));
        state.step(&bar, &animations, &with_power(400), true, true);
        assert_eq!((state.shown_power, PowerBar::level(&state)), (400, 0));
    }

    #[test]
    fn a_held_tick_moves_nothing_and_hidden_bars_play_no_level_sound() {
        let bar = bar("");
        let animations = AnimationFile::default();
        let mut state = PowerBarState::new(&with_power(0));
        assert_eq!(state.step(&bar, &animations, &with_power(1000), false, true), None);
        assert_eq!(state.shown_power, 0, "held");
        assert_eq!(
            state.step(&bar, &animations, &with_power(1000), true, false),
            None,
            "hidden"
        );
        assert_eq!(state.shown_power, 1000);
        assert_eq!(
            state.step(&bar, &animations, &with_power(1500), true, true),
            None,
            "the level was reached while hidden"
        );
    }
}
