//! [`PaletteEffect`]: `PalFX`, and a hit's `palfx`: what happens to a player's colours for a
//! while.
//!
//! Each colour goes grey by `color`, is inverted, gains `add` and the sine of `sinadd`, and is
//! multiplied by `mul / 256`, clamped only at the end. The state
//! keeps the numbers; whoever draws applies them.

use mugen_expressions::ExpressionId;
use mugen_states::{CharacterStates, PaletteEffectParameters};

use crate::fight_tick::FightTick;

/// What a whole channel is: `mul` and `color` are out of this.
pub const FULL_CHANNEL: i32 = 256;
/// `time` when it isn't written: no effect, which ends one running. Follows Ikemen-GO.
const DEFAULT_TIME: i32 = 0;
/// `time` of an effect that shows until another replaces it, the docs' value.
const UNTIL_REPLACED: i32 = -1;

/// The shortest period `sinadd` can turn in, and how far its wave is moved on, in radians: on whole
/// ticks it would be 0 all the time, and so it goes back and forth. Follows Ikemen-GO.
const SHORTEST_PERIOD: i32 = 2;
const SHORTEST_PERIOD_SHIFT: f64 = std::f64::consts::FRAC_PI_4;

/// The colours of red, green and blue as whole numbers.
pub type ChannelValues = [i32; 3];

/// What a palette effect does to colours on one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PaletteColors {
    pub add: ChannelValues,
    /// Out of [`FULL_CHANNEL`].
    pub multiply: ChannelValues,
    /// How much of a colour is kept rather than its grey, out of [`FULL_CHANNEL`].
    pub color: i32,
    pub invert: bool,
}

impl PaletteColors {
    /// Leaves colours as they are.
    pub const IDENTITY: Self = Self {
        add: [0; 3],
        multiply: [FULL_CHANNEL; 3],
        color: FULL_CHANNEL,
        invert: false,
    };

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// These with `other` on top, as two effects on one thing combine (`BGPalFX` with
    /// `AllPalFX` on top): the adds summed, the multipliers and `color` multiplied in whole
    /// 256ths, and inverted when one of the two inverts, back again when both do. Follows
    /// Ikemen-GO.
    pub fn combined(self, other: Self) -> Self {
        let mut combined = self.multiplied(other.multiply);
        for (channel, added) in combined.add.iter_mut().zip(other.add) {
            *channel += added;
        }
        combined.color = self.color * other.color / FULL_CHANNEL;
        combined.invert = self.invert != other.invert;
        combined
    }

    /// These, then `multiply` on top, as a darkening folds into a palette effect: its
    /// multiplier multiplies, in whole 256ths.
    pub fn multiplied(mut self, multiply: ChannelValues) -> Self {
        for (channel, by) in self.multiply.iter_mut().zip(multiply) {
            *channel = *channel * by / FULL_CHANNEL;
        }
        self
    }
}

/// A `PalFX` running on a player, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PaletteEffect {
    /// Ticks it lasts, as its `time` says.
    pub time: i32,
    /// Ticks since it started, which the sine is of.
    pub elapsed: i32,
    pub add: ChannelValues,
    pub multiply: ChannelValues,
    pub sine_add: ChannelValues,
    /// The sine's period in ticks. 0 for none; a negative one turns the wave over.
    pub period: i32,
    pub invert_all: bool,
    pub color: i32,
}

impl PaletteEffect {
    /// One that shows `colors` until another replaces it, the same on every tick however far it
    /// counts on: what a player keeps of colours that no one moves on any more. None for colours
    /// left as they are.
    pub(crate) fn still(colors: PaletteColors) -> Self {
        if colors.is_identity() {
            return Self::default();
        }
        Self {
            time: UNTIL_REPLACED,
            elapsed: 0,
            add: colors.add,
            multiply: colors.multiply,
            sine_add: [0; 3],
            period: 0,
            invert_all: colors.invert,
            color: colors.color,
        }
    }

    /// Whether it still shows: for its `time` in ticks, none for a time of 0, and until another
    /// replaces it for -1, the docs' value, and for any other negative time. Follows Ikemen-GO.
    pub fn is_on(&self) -> bool {
        self.time < 0 || self.elapsed < self.time
    }

    /// One tick on, at the start of a tick its player runs and slow motion doesn't slow. One
    /// that lasts for ever counts on too, as its `sinadd` goes round by the ticks since it began.
    pub(crate) fn advance(&mut self) {
        if self.is_on() {
            self.elapsed = self.elapsed.saturating_add(1);
        }
    }

    /// What it does to colours now: identity once it has ended.
    pub fn colors(&self) -> PaletteColors {
        if !self.is_on() {
            return PaletteColors::IDENTITY;
        }
        let mut add = self.add;
        if self.period != 0 {
            let mut turn = std::f64::consts::TAU * self.elapsed as f64 / self.period as f64;
            if self.period.abs() == SHORTEST_PERIOD {
                turn += SHORTEST_PERIOD_SHIFT * self.period.signum() as f64;
            }
            let sine = libm::sin(turn);
            for (channel, amplitude) in add.iter_mut().zip(self.sine_add) {
                *channel += (amplitude as f64 * sine) as i32;
            }
        }
        PaletteColors {
            add,
            multiply: self.multiply,
            color: self.color,
            invert: self.invert_all,
        }
    }
}

impl FightTick<'_> {
    fn channels(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        values: [Option<ExpressionId>; 3],
        default: i32,
    ) -> ChannelValues {
        values.map(|value| value.map_or(default, |value| self.evaluate_int(slot, states, value)))
    }

    /// What `parameters` say, from its start.
    pub(crate) fn evaluate_palette_effect(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &PaletteEffectParameters,
    ) -> PaletteEffect {
        let [red, green, blue, period] = parameters.sine_add;
        PaletteEffect {
            // Kept as written: `is_on` says what each value means.
            time: parameters
                .time
                .map_or(DEFAULT_TIME, |time| self.evaluate_int(slot, states, time)),
            elapsed: 0,
            add: self.channels(slot, states, parameters.add, 0),
            multiply: self.channels(slot, states, parameters.multiply, FULL_CHANNEL),
            sine_add: self.channels(slot, states, [red, green, blue], 0),
            period: period.map_or(0, |period| self.evaluate_int(slot, states, period)),
            invert_all: parameters
                .invert_all
                .is_some_and(|invert| self.evaluate_int(slot, states, invert) != 0),
            color: parameters
                .color
                .map_or(FULL_CHANNEL, |color| self.evaluate_int(slot, states, color)),
        }
    }

    /// `PalFX`: replaces what runs on `slot`.
    pub(crate) fn palette_effect(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let effect = self.evaluate_palette_effect(slot, states, states.palette_effect(index));
        self.world.players[slot].palette_effect = effect;
    }
}

crate::digest_fields!(PaletteColors {
    add,
    multiply,
    color,
    invert
});
crate::digest_fields!(PaletteEffect {
    time,
    elapsed,
    add,
    multiply,
    sine_add,
    period,
    invert_all,
    color,
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lasts_its_time_and_its_sine_turns() {
        let mut effect = PaletteEffect {
            time: 3,
            add: [10, 0, 0],
            sine_add: [0, 40, 0],
            period: 4,
            multiply: [FULL_CHANNEL; 3],
            color: FULL_CHANNEL,
            ..Default::default()
        };
        let mut greens = Vec::new();
        for _ in 0..4 {
            greens.push(effect.colors().add[1]);
            effect.advance();
        }
        // A quarter turn a tick: 0, the top, 0 again, then over.
        assert_eq!(greens[..3], [0, 40, 0]);
        assert!(effect.colors().is_identity());
        assert_eq!(greens[3], 0);
    }

    /// Follows Ikemen-GO: the wave of the shortest period goes back and forth between the two ends
    /// of its eighth turn, and the other way round for a negative period.
    #[test]
    fn a_sine_of_two_ticks_goes_back_and_forth() {
        for (period, expected) in [(2, [28, -28, 28]), (-2, [-28, 28, -28])] {
            let mut effect = PaletteEffect {
                time: -1,
                sine_add: [40, 0, 0],
                period,
                ..Default::default()
            };
            let reds: Vec<i32> = (0..expected.len())
                .map(|_| {
                    let red = effect.colors().add[0];
                    effect.advance();
                    red
                })
                .collect();
            assert_eq!(reds, expected, "a period of {period}");
        }
    }

    #[test]
    fn a_negative_time_lasts_and_none_shows_nothing() {
        for time in [-1, -5] {
            let mut effect = PaletteEffect {
                time,
                ..Default::default()
            };
            for _ in 0..100 {
                effect.advance();
            }
            assert!(effect.is_on(), "{time}");
        }
        assert!(!PaletteEffect::default().is_on());
    }

    #[test]
    fn still_colours_stay_as_they_were_however_far_they_count_on() {
        let mut running = PaletteEffect {
            time: 30,
            add: [10, 0, 0],
            sine_add: [0, 40, 0],
            period: 4,
            multiply: [200, FULL_CHANNEL, 128],
            color: 64,
            invert_all: true,
            ..Default::default()
        };
        running.advance();
        let shown = running.colors();
        assert_eq!(shown.add, [10, 40, 0], "a quarter turn of the sine");
        let mut still = PaletteEffect::still(shown);
        for _ in 0..100 {
            assert_eq!(still.colors(), shown);
            still.advance();
        }
        assert!(still.is_on());
    }

    #[test]
    fn still_colours_left_as_they_are_are_no_effect() {
        assert_eq!(PaletteEffect::still(PaletteColors::IDENTITY), PaletteEffect::default());
    }

    #[test]
    fn two_effects_add_multiply_and_invert_once() {
        let under = PaletteColors {
            add: [10, 20, 30],
            multiply: [128, 256, 64],
            color: 128,
            invert: true,
        };
        let over = PaletteColors {
            add: [1, 2, 3],
            multiply: [128, 128, 512],
            color: 64,
            invert: false,
        };
        let combined = under.combined(over);
        assert_eq!(combined.add, [11, 22, 33]);
        assert_eq!(combined.multiply, [64, 128, 128]);
        assert_eq!(combined.color, 32);
        assert!(combined.invert);
        assert!(!under.combined(under).invert, "inverted twice");
        assert_eq!(under.combined(PaletteColors::IDENTITY), under);
    }

    #[test]
    fn a_darkening_multiplies_in_whole_256ths() {
        let colors = PaletteColors::IDENTITY.multiplied([64, 96, 128]);
        assert_eq!(colors.multiply, [64, 96, 128]);
        assert_eq!(colors.multiplied([128, 128, 128]).multiply, [32, 48, 64]);
    }
}
