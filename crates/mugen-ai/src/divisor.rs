//! [`Divisor`]: a number that many others are divided by, got ready once.
//!
//! The slowest phones the engine runs on divide whole numbers in software, at the price of a
//! dozen multiplications each. A decision divides hundreds of numbers by the same few: how
//! many shares a situation's expectations add up to, how much life a bar holds, how long a
//! jump stays in the air. Each of those is got ready when it is first known, and dividing by
//! it is then a multiplication and a shift that give exactly what `/` gives.

/// The numbers below this many bits are multiplied without leaving a word.
const WORD_BITS: u32 = 32;

/// A whole number, 1 or more, with what turns a division by it into a multiplication.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Divisor {
    divisor: i32,
    /// 2 to the power of 32 + `shift`, over the divisor, rounded up. 0 for the divisor 1,
    /// which changes nothing.
    multiplier: u32,
    shift: u8,
}

impl Default for Divisor {
    fn default() -> Self {
        Self::ONE
    }
}

impl Divisor {
    /// The divisor that changes nothing.
    pub const ONE: Self = Self::of(1);

    /// `divisor` got ready. Less than 1 is taken as 1.
    pub const fn of(divisor: i32) -> Self {
        if divisor <= 1 {
            return Self {
                divisor: 1,
                multiplier: 0,
                shift: 0,
            };
        }
        // The least number of bits the divisor fits in when counted from 0: 2 to that
        // power is the divisor or the next power of 2 above it.
        let bits = WORD_BITS - ((divisor - 1) as u32).leading_zeros();
        let shift = bits - 1;
        // With `whole` 2 to the power of 32 + shift, `whole` < 2 to the 32 times the
        // divisor, so the multiplier fits a word. Rounding it up adds less than
        // number / `whole` to a quotient, which for a number under 2 to the 31 is under
        // 1 / divisor: too little to carry it to the next whole number.
        let whole = 1u64 << (WORD_BITS + shift);
        let multiplier = whole.div_ceil(divisor as u64) as u32;
        Self {
            divisor,
            multiplier,
            shift: shift as u8,
        }
    }

    /// `number / self`, exactly as `/` gives it: toward 0.
    #[inline]
    pub const fn divide(self, number: i32) -> i32 {
        if self.multiplier == 0 {
            return number;
        }
        let size = number.unsigned_abs();
        if size > i32::MAX as u32 {
            // The one number whose size isn't under 2 to the 31.
            return number / self.divisor;
        }
        let product = size as u64 * self.multiplier as u64;
        let quotient = (((product >> WORD_BITS) as u32) >> self.shift) as i32;
        if number < 0 {
            -quotient
        } else {
            quotient
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers all over an `i32`, the same every run.
    fn numbers() -> impl Iterator<Item = i32> {
        let mut state = 0x2545_f491u32;
        let scattered = (0..4_000).map(move |_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as i32
        });
        let edges = [
            0,
            1,
            -1,
            2,
            -2,
            255,
            256,
            4_095,
            4_096,
            i32::MAX,
            i32::MIN,
            i32::MIN + 1,
        ];
        let small = -2_000..2_000;
        edges.into_iter().chain(small).chain(scattered)
    }

    fn divisors() -> impl Iterator<Item = i32> {
        let small = 1..=4_200;
        let near_powers = (1..31).flat_map(|power| {
            let two = 1i32 << power;
            [two - 1, two, two + 1]
        });
        let large = [1_000_003, 16_777_216, 715_827_883, i32::MAX - 1, i32::MAX];
        small.chain(near_powers).chain(large)
    }

    #[test]
    fn dividing_gives_what_the_language_gives() {
        for divisor in divisors() {
            let ready = Divisor::of(divisor);
            for number in numbers() {
                assert_eq!(ready.divide(number), number / divisor, "{number} / {divisor}");
            }
        }
    }

    #[test]
    fn every_number_a_score_can_be_is_divided_right_by_what_shares_add_up_to() {
        // What shares add up to is near 4096; scores times shares stay within a few
        // hundred million either way.
        for divisor in 4_090..=4_103 {
            let ready = Divisor::of(divisor);
            for number in (-300_000_000..300_000_000).step_by(9_973) {
                assert_eq!(ready.divide(number), number / divisor, "{number} / {divisor}");
            }
        }
    }

    #[test]
    fn less_than_one_is_taken_as_one() {
        assert_eq!(Divisor::of(0).divide(-37), -37);
        assert_eq!(Divisor::of(-5).divide(i32::MIN), i32::MIN);
        assert_eq!(Divisor::default(), Divisor::ONE);
    }
}
