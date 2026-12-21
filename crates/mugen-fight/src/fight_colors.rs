//! [`FightColors`]: what `BGPalFX`, `AllPalFX` and `EnvColor` do to the colours of the whole
//! fight, which any player's state code can set, one of each at a time.
//!
//! The palette effects count their time at the start of every tick that runs, pauses included,
//! unlike a player's `PalFX`. The state keeps the numbers; whoever draws applies them.

use mugen_expressions::ExpressionId;
use mugen_states::{CharacterStates, EnvironmentColorParameters};

use crate::fight_tick::FightTick;
use crate::palette_effect::{ChannelValues, PaletteColors, PaletteEffect};

/// `EnvColor`'s `value` when it doesn't say: white.
const WHITE: i32 = 255;
/// `EnvColor`'s `time` when it doesn't say.
const DEFAULT_ENVIRONMENT_TIME: i32 = 1;
/// The end of the tick an `EnvColor` fires on, which its time left outlasts on top of its
/// `time`: it is drawn after that tick ends, and then for `time - 1` more.
const END_OF_FIRING_TICK: i32 = 1;

/// The screen filled with one colour, or nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EnvironmentColor {
    pub color: ChannelValues,
    /// How many more ends of ticks it shows through, the one it fires on included: it shows
    /// while this isn't 0. One of a negative `time` keeps it, and shows until another
    /// `EnvColor` replaces it.
    remaining: i32,
    /// Whether players and what they show are drawn over it, rather than under.
    pub under: bool,
}

impl EnvironmentColor {
    /// One fired with `time`: shown from the tick it fires for `time` ticks, none for a time of
    /// 0, and until another replaces it for -1, as the docs say, and any other negative time.
    /// Follows Ikemen-GO.
    fn new(color: ChannelValues, time: i32, under: bool) -> Self {
        let remaining = if time > 0 {
            time.saturating_add(END_OF_FIRING_TICK)
        } else {
            time
        };
        Self {
            color,
            remaining,
            under,
        }
    }

    pub fn is_on(&self) -> bool {
        self.remaining != 0
    }
}

/// The colour effects on the whole fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightColors {
    /// `BGPalFX`: on the stage alone.
    pub stage: PaletteEffect,
    /// `AllPalFX`: on everything shown.
    pub all: PaletteEffect,
    pub environment: EnvironmentColor,
}

impl FightColors {
    /// At the start of a tick that runs and slow motion doesn't slow.
    pub(crate) fn begin_tick(&mut self) {
        self.stage.advance();
        self.all.advance();
    }

    /// At the end of a tick that runs: an `EnvColor` with time left has a tick less.
    pub(crate) fn end_tick(&mut self) {
        let environment = &mut self.environment;
        if environment.remaining > 0 {
            environment.remaining -= 1;
        }
    }

    /// What a new round does to the fight's colour effects: it ends `BGPalFX`, `AllPalFX` and
    /// `EnvColor` alike. Follows Ikemen-GO.
    pub(crate) fn start_round(&mut self) {
        *self = Self::default();
    }

    /// What the stage shows: `BGPalFX`, with `AllPalFX` on top.
    pub fn stage_colors(&self) -> PaletteColors {
        self.stage.colors().combined(self.all.colors())
    }

    /// What everything else shows from these: `AllPalFX`.
    pub fn all_colors(&self) -> PaletteColors {
        self.all.colors()
    }
}

impl FightTick<'_> {
    /// `BGPalFX`: replaces the stage's palette effect.
    pub(crate) fn background_palette_effect(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let effect = self.evaluate_palette_effect(slot, states, states.palette_effect(index));
        self.world.colors.stage = effect;
    }

    /// `AllPalFX`: replaces the palette effect on everything.
    pub(crate) fn all_palette_effect(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let effect = self.evaluate_palette_effect(slot, states, states.palette_effect(index));
        self.world.colors.all = effect;
    }

    /// `EnvColor`: fills the screen with one colour for `time` ticks.
    pub(crate) fn environment_color(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &EnvironmentColorParameters,
    ) {
        let mut evaluate = |value: Option<ExpressionId>, default: i32| {
            value.map_or(default, |value| self.evaluate_int(slot, states, value))
        };
        let color = parameters.color.map(|channel| evaluate(channel, WHITE));
        let time = evaluate(parameters.time, DEFAULT_ENVIRONMENT_TIME);
        let under = evaluate(parameters.under, 0) != 0;
        self.world.colors.environment = EnvironmentColor::new(color, time, under);
    }
}

crate::digest_fields!(EnvironmentColor {
    color,
    remaining,
    under
});
crate::digest_fields!(FightColors {
    stage,
    all,
    environment
});

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(time: i32, add: i32) -> PaletteEffect {
        PaletteEffect {
            time,
            add: [add; 3],
            multiply: [crate::FULL_CHANNEL; 3],
            color: crate::FULL_CHANNEL,
            ..PaletteEffect::default()
        }
    }

    #[test]
    fn an_effect_of_two_ticks_shows_on_two_frames() {
        let mut colors = FightColors {
            stage: effect(2, 10),
            ..FightColors::default()
        };
        assert_eq!(colors.stage_colors().add, [10; 3]);
        colors.begin_tick();
        assert_eq!(colors.stage_colors().add, [10; 3]);
        colors.begin_tick();
        assert!(colors.stage_colors().is_identity());
    }

    #[test]
    fn the_stage_shows_both_effects_and_the_rest_only_all() {
        let colors = FightColors {
            stage: effect(5, 10),
            all: effect(5, 20),
            ..FightColors::default()
        };
        assert_eq!(colors.stage_colors().add, [30; 3]);
        assert_eq!(colors.all_colors().add, [20; 3]);
    }

    /// The ticks an `EnvColor` fired with `time` is drawn on, of `ticks` from the one it fires
    /// on: each is drawn once it has ended.
    fn ticks_shown(time: i32, ticks: usize) -> usize {
        let mut colors = FightColors {
            environment: EnvironmentColor::new([WHITE; 3], time, false),
            ..FightColors::default()
        };
        (0..ticks)
            .filter(|_| {
                colors.end_tick();
                colors.environment.is_on()
            })
            .count()
    }

    #[test]
    fn an_environment_color_shows_for_its_time_in_ticks_and_then_stops() {
        assert_eq!(ticks_shown(DEFAULT_ENVIRONMENT_TIME, 10), 1);
        assert_eq!(ticks_shown(3, 10), 3);
        assert_eq!(ticks_shown(0, 10), 0);
        for lasting in [-1, -7] {
            assert_eq!(ticks_shown(lasting, 10), 10, "{lasting}");
        }
    }

    #[test]
    fn a_new_round_ends_every_colour_effect() {
        let mut colors = FightColors {
            stage: effect(-1, 10),
            all: effect(-1, 20),
            environment: EnvironmentColor::new([WHITE; 3], -1, true),
        };
        colors.start_round();
        assert!(colors.stage_colors().is_identity());
        assert!(!colors.environment.is_on());
    }
}
