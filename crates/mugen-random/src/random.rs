//! [`Random`]: a Lehmer generator, following Ikemen-GO's arithmetic, seeds and
//! ranges, so the same seed gives the same numbers.

/// Each number is the last one times this…
const MULTIPLIER: i32 = 16807;
/// …modulo this, the prime 2³¹ − 1.
const MODULUS: i32 = i32::MAX;
/// With the next constant, splits the product so that it fits in 32 bits
/// (Schrage's method).
const QUOTIENT: i32 = MODULUS / MULTIPLIER;
const REMAINDER: i32 = MODULUS % MULTIPLIER;

/// A generator of random numbers, in full-word `Clone` state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Random {
    value: i32,
}

impl Random {
    /// A generator from a seed, which the host gives once. Any seed works.
    pub fn new(seed: i32) -> Self {
        Self { value: seed }
    }

    /// Hands `fold` what decides the generator's next numbers, as a 64-bit word, for a hash of
    /// the state it is part of.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self { value } = self;
        fold(i64::from(*value) as u64);
    }

    /// The next number, from 1 up to but not including 2³¹ − 1.
    pub fn random(&mut self) -> i32 {
        let quotient = self.value / QUOTIENT;
        self.value = (self.value - quotient * QUOTIENT) * MULTIPLIER - quotient * REMAINDER;
        if self.value <= 0 {
            self.value += MODULUS - i32::from(self.value == 0);
        }
        self.value
    }

    /// The next number, from `minimum` to `maximum`, both included. It uses the
    /// number's high part. `minimum` when the range has one number or none. The division rounds,
    /// so in some ranges of tens of thousands of numbers or more the last ones are never drawn.
    ///
    /// Any two `i32`s make a range. One of more numbers than an `i32` holds is worked out in
    /// 64 bits, where each number the generator gives is added to `minimum`. 32-bit ARM divides 64 bits by a slow call, so ranges that fit,
    /// which are all but these, stay in 32 bits.
    pub fn new_int(&mut self, minimum: i32, maximum: i32) -> i32 {
        let value = self.random();
        if maximum <= minimum {
            return minimum;
        }
        match maximum.checked_sub(minimum).and_then(|span| span.checked_add(1)) {
            Some(length) => minimum + value / (MODULUS / length + 1),
            None => {
                let length = i64::from(maximum) - i64::from(minimum) + 1;
                let step = i64::from(MODULUS) / length + 1;
                (i64::from(minimum) + i64::from(value) / step) as i32
            }
        }
    }

    /// The next number, as a fraction anywhere between `minimum` and `maximum`, which may be
    /// given either way round. Follows Ikemen-GO.
    pub fn new_float(&mut self, minimum: f64, maximum: f64) -> f64 {
        minimum + f64::from(self.random()) / f64::from(MODULUS) * (maximum - minimum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_float_takes_its_share_of_the_range() {
        let share = |number: i32| f64::from(number) / f64::from(i32::MAX);
        let mut random = Random::new(1);
        assert_eq!(random.new_float(0.0, 1.0), share(16807));
        assert_eq!(random.new_float(-20.0, 20.0), -20.0 + 40.0 * share(282475249));
        assert_eq!(random.new_float(20.0, -20.0), 20.0 - 40.0 * share(1622650073));
    }

    #[test]
    fn follows_the_known_sequence() {
        // The sequence from seed 1 is the published minimal standard.
        let mut random = Random::new(1);
        assert_eq!(random.random(), 16807);
        assert_eq!(random.random(), 282475249);
        assert_eq!(random.random(), 1622650073);
    }

    #[test]
    fn computes_the_same_product_as_the_plain_formula() {
        let mut random = Random::new(1);
        let mut expected = 1_i64;
        for _ in 0..10_000 {
            expected = expected * i64::from(MULTIPLIER) % i64::from(MODULUS);
            assert_eq!(i64::from(random.random()), expected);
        }
    }

    #[test]
    fn seeds_outside_the_cycle_join_it_as_ikemen_go_does() {
        assert_eq!(Random::new(0).random(), 2147483646);
        assert_eq!(Random::new(i32::MAX).random(), 2147483646);
        assert_eq!(Random::new(-1).random(), 2147466840);
        assert_eq!(Random::new(i32::MIN).random(), 2147466840);
    }

    #[test]
    fn new_int_takes_the_high_part_of_the_number() {
        // 16807, 282475249 and 1622650073 over 2³¹ − 1, in three parts.
        let mut random = Random::new(1);
        assert_eq!(random.new_int(0, 2), 0);
        assert_eq!(random.new_int(0, 2), 0);
        assert_eq!(random.new_int(0, 2), 2);
        let mut random = Random::new(1);
        assert_eq!(random.new_int(5, 7), 5);
        assert_eq!(random.new_int(5, 7), 5);
        assert_eq!(random.new_int(5, 7), 7);
    }

    #[test]
    fn new_int_stays_in_its_range() {
        let mut random = Random::new(7);
        for _ in 0..1000 {
            assert!((0..3).contains(&random.new_int(0, 2)));
        }
    }

    #[test]
    fn new_int_takes_ranges_wider_than_an_i32() {
        let mut random = Random::new(7);
        for (minimum, maximum) in [
            (i32::MIN, 0),
            (i32::MIN, i32::MAX),
            (-1, i32::MAX),
            (i32::MIN, i32::MIN + 1),
        ] {
            for _ in 0..1000 {
                let value = random.new_int(minimum, maximum);
                assert!((minimum..=maximum).contains(&value), "{value} in {minimum}..={maximum}");
            }
        }
    }

    #[test]
    fn new_int_of_one_number_or_none_is_its_minimum() {
        let mut random = Random::new(7);
        assert_eq!(random.new_int(3, 3), 3);
        assert_eq!(random.new_int(3, 2), 3);
    }
}
