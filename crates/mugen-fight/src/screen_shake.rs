//! [`ScreenShake`]: `EnvShake`, a hit's `envshake`, and `FallEnvShake`: the stage and what is
//! on it bob up and down for a while. The fight screen stays still.
//!
//! There is one shake in a fight, and a new one replaces it. It goes on through pauses.
//!
//! Follows Ikemen-GO: on each of its ticks the stage moves by its amplitude times the sine of its
//! phase plus its frequency for each tick gone, in degrees, unrounded; a hit's shake fades out
//! over its time.

use mugen_states::CharacterStates;

use crate::fight_tick::{FightTick, FightWorld};
use crate::Shake;

/// How the screen shakes now.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ScreenShake {
    /// Ticks it lasts; 0 for no shake.
    pub time: i32,
    pub elapsed: i32,
    /// Degrees a tick.
    pub frequency: f32,
    /// In game units.
    pub amplitude: f64,
    /// In degrees.
    pub phase: f32,
    /// How far the stage is moved up on this tick, in game units.
    pub offset: f64,
    /// Whether it fades out over its time, as a hit's does, rather than keeping its amplitude to
    /// the end.
    pub fades: bool,
}

impl ScreenShake {
    /// A shake of `shake`, its amplitude `scale` game units per unit. Follows Ikemen-GO: a
    /// negative frequency is none, and the amplitude is cut to whole game units once scaled.
    pub(crate) fn new(shake: &Shake, scale: f64) -> Self {
        Self {
            time: shake.time.max(0),
            elapsed: 0,
            frequency: shake.frequency.max(0.0),
            amplitude: (shake.amplitude as f64 * scale).trunc(),
            phase: shake.phase,
            offset: 0.0,
            fades: false,
        }
    }

    /// One tick of the shake: the stage moves on each of the `time` ticks of a shake, and on the
    /// next it is over. Follows Ikemen-GO.
    pub(crate) fn step(&mut self) {
        if self.elapsed >= self.time {
            if self.time > 0 {
                *self = Self::default();
            }
            return;
        }
        let degrees = self.phase + self.frequency * self.elapsed as f32;
        let mut amplitude = self.amplitude;
        if self.fades {
            amplitude *= (self.time - self.elapsed) as f64 / self.time as f64;
        }
        // `libm` rather than the platform's maths library, so that every platform shakes alike.
        self.offset = amplitude * libm::sin((degrees as f64).to_radians());
        self.elapsed += 1;
    }
}

impl FightWorld<'_> {
    /// Starts a hit's `shake`. Follows Ikemen-GO: only a hit whose shake has some time replaces
    /// the one there is, and its shake fades out over its time.
    pub(crate) fn start_shake(&mut self, shake: &Shake) {
        if shake.time > 0 {
            *self.shake = ScreenShake {
                fades: true,
                ..ScreenShake::new(shake, shake.units)
            };
        }
    }

    /// One tick of the shake, after players' updates.
    pub(crate) fn step_shake(&mut self) {
        self.shake.step();
    }
}

impl FightTick<'_> {
    /// `EnvShake`.
    pub(crate) fn environment_shake(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &mugen_states::ShakeParameters,
    ) {
        // It replaces the shake there is, even with no time, which ends it.
        let shake = self.evaluate_shake(slot, states, parameters);
        *self.world.shake = ScreenShake::new(&shake, shake.units);
    }

    /// `FallEnvShake`: the shake the last hit left for `slot`'s fall, once.
    ///
    /// Follows Ikemen-GO: the hit left its amplitude in the units of the player it hit, cut to
    /// whole ones, and it is taken in the units of the states that run `FallEnvShake`, uncut.
    pub(crate) fn fall_environment_shake(&mut self, slot: usize) {
        let shake = self.world.players[slot].get_hit.fall_shake;
        if shake.time > 0 {
            let running = self.world.running_scale(slot);
            let amplitude_of_the_hit = (shake.amplitude as f64 * shake.units / running).trunc();
            *self.world.shake = ScreenShake {
                amplitude: amplitude_of_the_hit * running,
                ..ScreenShake::new(&shake, running)
            };
            self.world.players[slot].get_hit.fall_shake.time = 0;
        }
    }
}

crate::digest_fields!(ScreenShake {
    time,
    elapsed,
    frequency,
    amplitude,
    phase,
    offset,
    fades,
});

#[cfg(test)]
mod tests {
    use super::*;

    fn shake(time: i32, frequency: f32, amplitude: i32, phase: f32) -> Shake {
        Shake {
            time,
            frequency,
            amplitude,
            phase,
            units: 1.0,
        }
    }

    fn offsets(mut screen_shake: ScreenShake, ticks: usize) -> Vec<f64> {
        (0..ticks)
            .map(|_| {
                screen_shake.step();
                screen_shake.offset
            })
            .collect()
    }

    fn close(found: &[f64], expected: &[f64]) {
        assert_eq!(found.len(), expected.len());
        for (found, expected) in found.iter().zip(expected) {
            assert!((found - expected).abs() < 1e-9, "{found} for {expected}");
        }
    }

    #[test]
    fn it_moves_by_the_sine_on_each_of_its_ticks_unrounded_and_ends_on_the_next() {
        let screen_shake = ScreenShake::new(&shake(4, 90.0, -4, 90.0), 1.0);
        close(&offsets(screen_shake, 6), &[-4.0, 0.0, 4.0, 0.0, 0.0, 0.0]);
        let mut screen_shake = screen_shake;
        for _ in 0..4 {
            screen_shake.step();
        }
        assert_eq!(screen_shake.time, 4, "on its last tick it still shakes");
        screen_shake.step();
        assert_eq!(screen_shake, ScreenShake::default(), "the next it is over");
        let fractions = ScreenShake::new(&shake(2, 30.0, 4, 0.0), 1.0);
        close(&offsets(fractions, 2), &[0.0, 2.0]);
        let third = offsets(ScreenShake::new(&shake(3, 45.0, 4, 0.0), 1.0), 2)[1];
        assert!((third - 4.0 * std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-6, "{third}");
    }

    #[test]
    fn a_shake_of_no_time_moves_nothing() {
        let mut screen_shake = ScreenShake::new(&shake(0, 60.0, -4, 0.0), 1.0);
        screen_shake.step();
        assert_eq!(screen_shake.offset, 0.0);
        assert_eq!(screen_shake.time, 0);
    }

    #[test]
    fn a_negative_frequency_is_none_and_none_stays_none() {
        assert_eq!(ScreenShake::new(&shake(5, -30.0, -4, 0.0), 1.0).frequency, 0.0);
        let still = ScreenShake::new(&shake(3, 0.0, -4, 90.0), 1.0);
        close(&offsets(still, 3), &[-4.0, -4.0, -4.0]);
    }

    #[test]
    fn the_amplitude_is_scaled_then_cut_to_whole_game_units() {
        assert_eq!(ScreenShake::new(&shake(5, 60.0, -8, 0.0), 0.5).amplitude, -4.0);
        assert_eq!(ScreenShake::new(&shake(5, 60.0, -4, 0.0), 1.334).amplitude, -5.0);
        assert_eq!(ScreenShake::new(&shake(5, 60.0, 3, 0.0), 1.5).amplitude, 4.0);
    }

    #[test]
    fn a_fading_shake_loses_its_amplitude_in_a_straight_line() {
        let fading = ScreenShake {
            fades: true,
            ..ScreenShake::new(&shake(4, 0.0, -8, 90.0), 1.0)
        };
        close(&offsets(fading, 5), &[-8.0, -6.0, -4.0, -2.0, 0.0]);
    }
}
