//! [`BoxCursor`]: the glowing box behind the selected menu item.

use mugen_geometry::IVec2;
use mugen_sprites::Color;
use mugen_text::{FromValue, ValueList};

/// The glow's brightness, from 0 to 255, rises and falls around this…
const PULSE_MIDDLE: f64 = 30.0;
/// …by up to this either way…
const PULSE_AMPLITUDE: f64 = 20.0;
/// …over a cycle of this many ticks. Follows Ikemen-GO's default `menu.boxcursor.pulse`, a key
/// 1.1 doesn't have.
pub(crate) const PULSE_PERIOD: u32 = 30;
/// The brightest a glow can be.
const FULL_BRIGHTNESS: f64 = 255.0;

/// The highlight box behind the selected item: corners relative to the
/// item's position, inclusive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoxCursor {
    pub top_left: IVec2,
    pub bottom_right: IVec2,
}

impl BoxCursor {
    /// The corners when `menu.boxcursor.coords` is missing. Follows Ikemen-GO's default.
    pub const DEFAULT: BoxCursor = BoxCursor {
        top_left: IVec2::new(-40, -10),
        bottom_right: IVec2::new(39, 2),
    };

    /// The colour the box adds to the screen on the frame drawn at screen
    /// tick `tick`: white, as bright as a pulse is at that tick.
    ///
    /// Follows Ikemen-GO, whose box cursor is white, `menu.boxcursor.col` by default, laid over
    /// the screen at a strength that follows a sine wave around [`PULSE_MIDDLE`], rounded to a
    /// whole step of 255; its phase moves on by a [`PULSE_PERIOD`]th of the cycle a tick, before
    /// the frame is drawn.
    pub fn glow_color(tick: u32) -> Color {
        let phase = f64::from(tick % PULSE_PERIOD) / f64::from(PULSE_PERIOD) * std::f64::consts::TAU;
        let brightness = (PULSE_MIDDLE + PULSE_AMPLITUDE * phase.sin())
            .round()
            .clamp(0.0, FULL_BRIGHTNESS) as u8;
        Color::new(brightness, brightness, brightness)
    }
}

/// `left, top, right, bottom`.
impl FromValue for BoxCursor {
    fn from_value(value: &str) -> Option<Self> {
        Some(Self::from_value_or(value, Self::DEFAULT))
    }

    fn from_value_or(value: &str, default: Self) -> Self {
        let list = ValueList::new(value);
        let corners = [0, 1, 2, 3].map(|index| list.integer(index));
        match corners {
            [Some(left), Some(top), Some(right), Some(bottom)] => Self {
                top_left: IVec2::new(left, top),
                bottom_right: IVec2::new(right, bottom),
            },
            partial => partial_box_cursor(partial, default),
        }
    }
}

/// `menu.boxcursor.coords` written with corners missing (`partial`, by place).
///
/// Follows Ikemen-GO: a value that gives only some of its parts replaces all four, its missing
/// parts 0, so `-40,-12` has its right and bottom edges on the item's anchor. A value that gives
/// no part, such as a blank one, is no value: the default stays.
fn partial_box_cursor(partial: [Option<i32>; 4], default: BoxCursor) -> BoxCursor {
    if partial.iter().all(Option::is_none) {
        return default;
    }
    let [left, top, right, bottom] = partial.map(|part| part.unwrap_or(0));
    BoxCursor {
        top_left: IVec2::new(left, top),
        bottom_right: IVec2::new(right, bottom),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brightness(tick: u32) -> u8 {
        let color = BoxCursor::glow_color(tick);
        assert!(color.red == color.green && color.green == color.blue, "white");
        color.red
    }

    #[test]
    fn the_glow_pulses_around_its_middle_once_a_cycle() {
        assert_eq!(brightness(0), 30);
        assert_eq!(brightness(5), 47);
        assert_eq!(brightness(7), 50, "near the top of the wave");
        assert_eq!(brightness(15), 30, "half way round");
        assert_eq!(brightness(22), 10, "near the bottom");
        assert_eq!(brightness(PULSE_PERIOD + 5), brightness(5), "the cycle repeats");
        let all: Vec<u8> = (0..PULSE_PERIOD).map(brightness).collect();
        assert_eq!((all.iter().min(), all.iter().max()), (Some(&10), Some(&50)));
    }

    #[test]
    fn a_value_with_corners_missing_has_them_at_zero() {
        assert_eq!(BoxCursor::from_value("").unwrap(), BoxCursor::DEFAULT, "no value");
        assert_eq!(
            BoxCursor::from_value("-40,-12").unwrap(),
            BoxCursor {
                top_left: IVec2::new(-40, -12),
                bottom_right: IVec2::ZERO,
            }
        );
        assert_eq!(
            BoxCursor::from_value("-30,,20,4").unwrap(),
            BoxCursor {
                top_left: IVec2::new(-30, 0),
                bottom_right: IVec2::new(20, 4),
            },
            "a blank part"
        );
        assert_eq!(BoxCursor::from_value("").unwrap(), BoxCursor::DEFAULT);
        assert_eq!(
            BoxCursor::from_value("-58,-10,57,2").unwrap(),
            BoxCursor {
                top_left: IVec2::new(-58, -10),
                bottom_right: IVec2::new(57, 2),
            }
        );
    }
}
