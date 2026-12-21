//! [`quotient`]: a division of 64-bit numbers made in 32 bits wherever both numbers fit them.
//!
//! A decision weighs some of what it divides in 64 bits, as products of chances, shares and
//! weights can outgrow a word. Nearly always they don't. A division of 64 bits is a call into the
//! runtime on 32-bit ARM, natively and in WebAssembly in V8: measured in Chromium 108 on a
//! Cortex-A7, about 700 ns, against about 20 ns for one of 32 bits.

/// `numerator / denominator`, toward 0, exactly as the 64-bit division gives it: in 32 bits where
/// both fit an `i32`, and in 64 otherwise.
///
/// Both divisions round toward 0, so where both numbers are `i32`s the quotient is the same, and
/// fits one too, but for `i32::MIN / -1`: a denominator of -1 is left to the 64-bit division. A
/// denominator of 0 panics either way, as it did.
#[inline]
pub(crate) fn quotient(numerator: i64, denominator: i64) -> i64 {
    match (i32::try_from(numerator), i32::try_from(denominator)) {
        (Ok(numerator), Ok(denominator)) if denominator != -1 => i64::from(numerator / denominator),
        _ => numerator / denominator,
    }
}

#[cfg(test)]
mod tests {
    use mugen_random::Random;

    use super::*;

    /// Numbers at every border a quotient could go wrong at, either side of it.
    fn borders() -> Vec<i64> {
        let word = [i64::from(i32::MIN), i64::from(i32::MAX), 1 << 31, 1 << 32];
        let mut numbers = vec![i64::MIN, i64::MIN + 1, i64::MAX, i64::MAX - 1];
        for border in word.into_iter().chain([0, 1 << 16, 255, 256]) {
            for near in -3..=3 {
                numbers.push(border + near);
                numbers.push(-border + near);
            }
        }
        numbers
    }

    #[test]
    fn a_quotient_made_in_32_bits_is_the_one_of_64() {
        let numbers = borders();
        for numerator in &numbers {
            // Nothing but 0 to divide by, and not the one quotient that overflows 64 bits.
            let dividing = |denominator: &&i64| **denominator != 0 && !(*numerator == i64::MIN && **denominator == -1);
            for denominator in numbers.iter().filter(dividing) {
                assert_eq!(
                    quotient(*numerator, *denominator),
                    numerator / denominator,
                    "{numerator} / {denominator}"
                );
            }
        }
        // And numbers drawn over the words' range and beyond it.
        let mut random = Random::new(0x9407);
        let mut drawn = || {
            let low = i64::from(random.new_int(i32::MIN, i32::MAX));
            match random.new_int(0, 2) {
                0 => low,
                1 => low >> random.new_int(0, 24),
                _ => low * i64::from(random.new_int(1, 1 << 20)),
            }
        };
        for _ in 0..1_000_000 {
            let (numerator, denominator) = (drawn(), drawn());
            if denominator != 0 {
                assert_eq!(
                    quotient(numerator, denominator),
                    numerator / denominator,
                    "{numerator} / {denominator}"
                );
            }
        }
    }
}
