//! [`LifeScale`] and [`thousandths_of`]: points of a life bar as thousandths of it.

use crate::{Divisor, WHOLE_LIFE};

/// The most points whose thousandfold is still an `i32`. A character's files may give it a
/// life of millions; past this the count is made in 64 bits, which the usual life never pays
/// for.
const MOST_POINTS_COUNTED_IN_A_WORD: u32 = (i32::MAX / WHOLE_LIFE) as u32;

/// The most a planner counts one hit to take or give back, in thousandths of a bar: sixteen
/// bars. Files give moves that take a million points from a bar of a thousand; past a whole
/// bar more is worth nothing more, and what a planner multiplies has to stay in an `i32`.
pub const MOST_DAMAGE_COUNTED: i32 = 16 * WHOLE_LIFE;

/// `points` of a bar that holds `life_maximum` of them, in thousandths of the bar.
#[inline]
pub fn thousandths_of(points: i32, life_maximum: i32) -> i32 {
    // Most characters' life is the thousand a thousandth is counted in: nothing to divide.
    if life_maximum == WHOLE_LIFE {
        return points;
    }
    if points.unsigned_abs() <= MOST_POINTS_COUNTED_IN_A_WORD {
        points * WHOLE_LIFE / life_maximum.max(1)
    } else {
        thousandths_of_many(points, life_maximum)
    }
}

/// The same for points whose thousandfold doesn't fit an `i32`.
#[cold]
fn thousandths_of_many(points: i32, life_maximum: i32) -> i32 {
    let thousandths = points as i64 * WHOLE_LIFE as i64 / life_maximum.max(1) as i64;
    thousandths.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// What turns points of one life bar into thousandths of it, which is what a planner counts
/// damage in.
///
/// Most characters' life is the thousand a thousandth is counted in, and then nothing is
/// divided or got ready. For the others the bar is got ready once a decision: a decision
/// asks this of every move it looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LifeScale {
    life_maximum: i32,
    bar: Divisor,
}

impl LifeScale {
    /// The scale of a bar that holds `life_maximum` points.
    pub fn of(life_maximum: i32) -> Self {
        Self {
            life_maximum,
            bar: if life_maximum == WHOLE_LIFE {
                Divisor::ONE
            } else {
                Divisor::of(life_maximum)
            },
        }
    }

    /// `points` of the bar, in thousandths of it, and no more than [`MOST_DAMAGE_COUNTED`]
    /// either way.
    pub fn thousandths(self, points: i32) -> i32 {
        let thousandths = if self.life_maximum == WHOLE_LIFE {
            points
        } else if points.unsigned_abs() <= MOST_POINTS_COUNTED_IN_A_WORD {
            self.bar.divide(points * WHOLE_LIFE)
        } else {
            thousandths_of_many(points, self.life_maximum)
        };
        thousandths.clamp(-MOST_DAMAGE_COUNTED, MOST_DAMAGE_COUNTED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`thousandths_of`] as main reads it, dividing whatever the bar.
    fn thousandths_by_dividing(points: i32, life_maximum: i32) -> i32 {
        if points.unsigned_abs() <= MOST_POINTS_COUNTED_IN_A_WORD {
            points * WHOLE_LIFE / life_maximum.max(1)
        } else {
            thousandths_of_many(points, life_maximum)
        }
    }

    #[test]
    fn points_of_a_bar_of_a_thousand_are_what_dividing_gives() {
        let edges = [i32::MIN, i32::MIN + 1, -1, 0, 1, i32::MAX - 1, i32::MAX];
        let most = MOST_POINTS_COUNTED_IN_A_WORD as i32;
        let around_the_word = [-most - 1, -most, most, most + 1];
        let swept = (-100_000..=100_000).step_by(37).chain(edges).chain(around_the_word);
        for life_maximum in [WHOLE_LIFE - 1, WHOLE_LIFE, WHOLE_LIFE + 1] {
            for points in swept.clone() {
                assert_eq!(
                    thousandths_of(points, life_maximum),
                    thousandths_by_dividing(points, life_maximum),
                    "{points} of {life_maximum}"
                );
            }
        }
    }

    #[test]
    fn a_bar_of_a_thousand_counts_points_as_they_are() {
        assert_eq!(LifeScale::of(WHOLE_LIFE).thousandths(137), 137);
    }

    #[test]
    fn a_life_of_millions_is_counted_without_leaving_the_word() {
        let millions = 3_000_000;
        assert_eq!(thousandths_of(millions, millions), WHOLE_LIFE);
        assert_eq!(thousandths_of(millions / 2, millions), WHOLE_LIFE / 2);
        assert_eq!(thousandths_of(-millions, millions), -WHOLE_LIFE);
        assert_eq!(thousandths_of(i32::MAX, i32::MAX), WHOLE_LIFE);
        assert_eq!(
            thousandths_of(i32::MIN, 1),
            i32::MIN,
            "what doesn't fit stops at the end"
        );
        assert_eq!(
            thousandths_of(700, 0),
            700 * WHOLE_LIFE,
            "a bar of nothing is a bar of one"
        );
        let scale = LifeScale::of(millions);
        assert_eq!(scale.thousandths(millions), WHOLE_LIFE);
        assert_eq!(scale.thousandths(2_999_999), 999);
        assert_eq!(scale.thousandths(450_000), 150);
        // On the border the two ways agree.
        let border = MOST_POINTS_COUNTED_IN_A_WORD as i32;
        for points in [border - 1, border, border + 1] {
            assert_eq!(thousandths_of(points, millions), thousandths_of_many(points, millions));
            assert_eq!(scale.thousandths(points), thousandths_of_many(points, millions));
        }
        // A move that takes a million from a bar of a thousand is counted as sixteen bars.
        assert_eq!(LifeScale::of(WHOLE_LIFE).thousandths(1_000_000), MOST_DAMAGE_COUNTED);
        assert_eq!(LifeScale::of(500).thousandths(-1_000_000), -MOST_DAMAGE_COUNTED);
        assert_eq!(LifeScale::of(1).thousandths(i32::MAX), MOST_DAMAGE_COUNTED);
    }

    #[test]
    fn any_other_bar_gives_what_dividing_gives() {
        for life_maximum in [0, 1, 500, 999, 1_001, 1_200, 2_500, 30_000] {
            let scale = LifeScale::of(life_maximum);
            for points in [-40, 0, 1, 77, 500, 1_199, 2_600] {
                let divided = points * WHOLE_LIFE / life_maximum.max(1);
                assert_eq!(
                    scale.thousandths(points),
                    divided.clamp(-MOST_DAMAGE_COUNTED, MOST_DAMAGE_COUNTED),
                    "{points} of {life_maximum}"
                );
            }
        }
    }
}
