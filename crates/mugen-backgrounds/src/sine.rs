//! [`Sine`]: the `sin.x` and `sin.y` motion of an element.

use std::f64::consts::TAU;

use mugen_text::{FromValue, ValueList};

/// A phase of a whole turn, in the degrees `sin.x` writes it in.
const DEGREES_PER_TURN: f32 = 360.0;
/// The shortest period that moves anything, in ticks.
pub(crate) const SHORTEST_PERIOD: f32 = 1.0;
/// Where a sine's time starts, and starts again once it reaches the period.
pub(crate) const SINE_START: u32 = 0;

/// A sine motion on one axis: `sin.x = amplitude, period, phase`.
///
/// The period is a whole number of ticks; one below a tick moves nothing. The phase is where in
/// its period the sine starts, also in whole ticks: `sin.x` writes it in degrees and `SinX` as a
/// tick count. At a phase of 0 the element starts in the middle of its range, moving the way the
/// amplitude's sign says. Follows Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sine {
    pub amplitude: f32,
    pub period: f32,
    pub phase: f32,
}

impl Sine {
    /// The offset once its time has run `time` ticks: the amplitude times the sine of the share
    /// of a turn the phase and the time come to, wrapped into the period and worked out in
    /// double precision. 0 for a period below a tick.
    pub fn offset(&self, time: u32) -> f32 {
        if self.period < SHORTEST_PERIOD {
            return 0.0;
        }
        let period = f64::from(self.period);
        let tick = (f64::from(self.phase) + f64::from(time)).rem_euclid(period);
        self.amplitude * libm::sin(TAU * tick / period) as f32
    }

    /// Its time a tick after `time`: it goes on only with a period of at least a tick, and
    /// starts again at [`SINE_START`] when it reaches the period.
    pub(crate) fn time_after(&self, time: u32) -> u32 {
        if self.period < SHORTEST_PERIOD {
            return time;
        }
        let next = time.saturating_add(1);
        if next as f32 >= self.period {
            SINE_START
        } else {
            next
        }
    }
}

/// `amplitude, period, phase`: the amplitude a decimal, the period a whole number of ticks, and
/// the phase in degrees, turned into the tick of the period the sine starts at (cut to a whole
/// tick and wrapped into the period). Missing numbers read as 0, and a negative period as 0.
/// Follows Ikemen-GO.
impl FromValue for Sine {
    fn from_value(value: &str) -> Option<Self> {
        let numbers = ValueList::new(value);
        let amplitude = numbers.float(0).unwrap_or(0.0);
        let period = numbers.integer(1).unwrap_or(0).max(0);
        let degrees = numbers.float(2).unwrap_or(0.0);
        let phase = if period == 0 {
            0
        } else {
            ((degrees * period as f32 / DEGREES_PER_TURN) as i32).rem_euclid(period)
        };
        Some(Self {
            amplitude,
            period: period as f32,
            phase: phase as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: f32 = 1e-4;

    fn close(found: f32, expected: f32) -> bool {
        (found - expected).abs() < TOLERANCE
    }

    #[test]
    fn a_sine_starts_in_the_middle_and_turns_once_a_period() {
        let sine = Sine {
            amplitude: 4.0,
            period: 8.0,
            phase: 0.0,
        };
        assert_eq!(sine.offset(0), 0.0);
        assert!(close(sine.offset(2), 4.0), "a quarter turn reaches the amplitude");
        assert!(close(sine.offset(4), 0.0));
        assert!(close(sine.offset(6), -4.0));
        assert!(close(sine.offset(8), 0.0), "a whole turn later it is back");
        assert!(close(sine.offset(10), sine.offset(2)));
    }

    #[test]
    fn the_phase_starts_the_sine_that_far_into_its_period() {
        let shifted = Sine {
            amplitude: 4.0,
            period: 8.0,
            phase: 2.0,
        };
        let plain = Sine { phase: 0.0, ..shifted };
        assert!(close(shifted.offset(0), 4.0));
        assert!(close(shifted.offset(3), plain.offset(5)));
    }

    #[test]
    fn a_period_below_a_tick_moves_nothing_and_its_time_stands_still() {
        let still = Sine {
            amplitude: 4.0,
            period: 0.0,
            phase: 0.0,
        };
        assert_eq!(still.offset(3), 0.0);
        assert_eq!(still.time_after(3), 3);
        let moving = Sine { period: 3.0, ..still };
        assert_eq!(moving.time_after(0), 1);
        assert_eq!(moving.time_after(2), 0, "the time starts again at the period");
    }

    #[test]
    fn sin_keys_read_a_whole_period_and_a_phase_in_degrees() {
        let read = |value: &str| {
            let sine = Sine::from_value(value).unwrap();
            (sine.amplitude, sine.period, sine.phase)
        };
        assert_eq!(read("2.5, 60.9, 90"), (2.5, 60.0, 15.0));
        assert_eq!(read("2, 60, 450"), (2.0, 60.0, 15.0), "the phase wraps into the period");
        assert_eq!(read("2, 60, -90"), (2.0, 60.0, 45.0), "and stays positive");
        assert_eq!(read("2, 60, 1"), (2.0, 60.0, 0.0), "cut to a whole tick");
        assert_eq!(read("2, -60, 90"), (2.0, 0.0, 0.0), "a negative period moves nothing");
        assert_eq!(read("2"), (2.0, 0.0, 0.0), "missing numbers read as 0");
        assert_eq!(read(""), (0.0, 0.0, 0.0));
    }
}
