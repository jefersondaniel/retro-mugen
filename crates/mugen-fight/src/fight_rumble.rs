//! [`FightRumble`]: `ForceFeedback`, which rumbles a player's pad. A tick asks for it as a value,
//! as it asks for sounds, for whoever shows the fight to carry out.

use mugen_states::{CharacterStates, Waveform};

use crate::fight_tick::FightTick;

/// `time` of `ForceFeedback` when it isn't written, in ticks.
const DEFAULT_TIME: i32 = 60;
/// `ampl`'s start when it isn't written, out of [`FULL_AMPLITUDE`].
const DEFAULT_AMPLITUDE: i32 = 128;
const FULL_AMPLITUDE: f32 = 255.0;

/// A pad to rumble, or to stop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FightRumble {
    /// The tick that asked, so a tick run again isn't carried out twice.
    pub tick: u32,
    /// Whose pad it is: 0 for the first player's, 1 for the second's.
    pub pad: usize,
    /// How hard each motor runs, from 0 to 1: the large slow one, then the small fast one. Both 0
    /// stops what runs.
    pub strong: f32,
    pub weak: f32,
    /// In ticks.
    pub time: i32,
}

impl FightTick<'_> {
    /// Whose pad a `ForceFeedback` run by `slot` rumbles: its own player's for `own_pad`, else its
    /// `P2`'s. `None` for no one's. Follows Ikemen-GO: only a root player's pad rumbles, so
    /// nothing does when the one it would rumble is a helper, the one running it or its `P2`, nor
    /// with no `P2`.
    fn rumbled_pad(&self, slot: usize, own_pad: bool) -> Option<usize> {
        let rumbled = if own_pad { slot } else { self.world.opponent_of(slot)? };
        let player = &self.world.players[rumbled];
        player.helper.is_none().then(|| player.controller.pad_on(player.side))
    }

    /// `ForceFeedback`. Its amplitude is its start: how it changes over the rumble isn't followed.
    pub(crate) fn force_feedback(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let parameters = *states.force_feedback(index);
        let own_pad = parameters
            .own_pad
            .is_none_or(|own| self.evaluate_int(slot, states, own) != 0);
        let time = parameters
            .time
            .map_or(DEFAULT_TIME, |time| self.evaluate_int(slot, states, time));
        let amplitude = parameters.amplitude[0].map_or(DEFAULT_AMPLITUDE, |amplitude| {
            self.evaluate_int(slot, states, amplitude)
        });
        let strength = (amplitude as f32 / FULL_AMPLITUDE).clamp(0.0, 1.0);
        let (strong, weak) = match parameters.waveform {
            Waveform::Sine => (strength, 0.0),
            Waveform::Square => (0.0, strength),
            Waveform::Both => (strength, strength),
            Waveform::Off => (0.0, 0.0),
        };
        let Some(pad) = self.rumbled_pad(slot, own_pad) else {
            return;
        };
        let rumble = FightRumble {
            tick: self.world.tick,
            pad,
            strong,
            weak,
            time: time.max(0),
        };
        self.world.rumbles.push(rumble);
    }
}
