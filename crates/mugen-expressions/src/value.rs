//! [`Value`]: what an expression evaluates to, and what operators do with it.
//!
//! Everything is 32-bit, whatever a fight stores: the answers characters were written against
//! round and wrap as 32-bit numbers do.
//!
//! What bottom does in each operator is stated where the operator is.

/// An int, a float or bottom, the error value.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Value {
    Int(i32),
    Float(f32),
    Bottom,
}

impl Value {
    pub const FALSE: Self = Self::Int(0);
    pub const TRUE: Self = Self::Int(1);

    pub fn from_bool(value: bool) -> Self {
        Self::Int(value as i32)
    }

    /// As the condition of a trigger line. Bottom is false, as the docs say, and so is a float
    /// zero of either sign. Follows Ikemen-GO: a float that is not a number counts as bottom, so
    /// it is false too.
    #[inline]
    pub fn is_true(self) -> bool {
        match self {
            Self::Int(value) => value != 0,
            Self::Float(value) => value != 0.0 && !value.is_nan(),
            Self::Bottom => false,
        }
    }

    /// What an operator or a function that works on floats comes to. Follows Ikemen-GO: a result
    /// that is not a number is bottom, so no value is ever a float that isn't one.
    #[inline]
    pub(crate) fn float_result(value: f32) -> Self {
        if value.is_nan() {
            Self::Bottom
        } else {
            Self::Float(value)
        }
    }

    /// A float that is already a whole number, as an int: `Floor`, `Ceil` and rounding. One past
    /// the int range gives the int at that end, as the release notes of 1.0 say `Floor` and
    /// `Ceil` do. Our own rule: one that is not a number is bottom.
    #[inline]
    pub(crate) fn whole_number(value: f64) -> Self {
        if value.is_nan() {
            Self::Bottom
        } else {
            // Rust's conversion saturates at both ends of the range.
            Self::Int(value as i32)
        }
    }

    pub fn is_bottom(self) -> bool {
        matches!(self, Self::Bottom)
    }

    /// What an operator sees: bottom counts as int 0.
    #[inline]
    fn operand(self) -> Self {
        match self {
            Self::Bottom => Self::Int(0),
            other => other,
        }
    }

    /// As an int, truncating a float, where a parameter or an argument wants one.
    #[inline]
    pub fn to_int(self) -> i32 {
        match self {
            Self::Int(value) => value,
            Self::Float(value) => truncate(value),
            Self::Bottom => 0,
        }
    }

    /// As a float, where a parameter wants one.
    #[inline]
    pub fn to_float(self) -> f32 {
        match self {
            Self::Int(value) => value as f32,
            Self::Float(value) => value,
            Self::Bottom => 0.0,
        }
    }

    #[inline]
    pub fn subtract(self, other: Self) -> Self {
        arithmetic(self, other, i32::wrapping_sub, |left, right| left - right)
    }

    #[inline]
    pub fn multiply(self, other: Self) -> Self {
        arithmetic(self, other, i32::wrapping_mul, |left, right| left * right)
    }

    /// By zero gives bottom. Ints truncate toward zero. A float result that is not a number, as
    /// an infinity divided by another gives, is bottom, as in [`Value::add`](std::ops::Add).
    #[inline]
    pub fn divide(self, other: Self) -> Self {
        match (self.operand(), other.operand()) {
            (Self::Int(_), Self::Int(0)) => Self::Bottom,
            (Self::Int(left), Self::Int(right)) => Self::Int(left.wrapping_div(right)),
            (left, right) => {
                let divisor = right.to_float();
                if divisor == 0.0 {
                    Self::Bottom
                } else {
                    Self::float_result(left.to_float() / divisor)
                }
            }
        }
    }

    /// Takes the sign of the dividend. By zero or on floats gives bottom.
    #[inline]
    pub fn modulo(self, other: Self) -> Self {
        match (self.operand(), other.operand()) {
            (Self::Int(_), Self::Int(0)) => Self::Bottom,
            (Self::Int(left), Self::Int(right)) => Self::Int(left.wrapping_rem(right)),
            _ => Self::Bottom,
        }
    }

    /// `**`. Ints stay ints while the exponent isn't negative, and a result past the int range
    /// gives the int at that end: the docs say so for the highest, and the 1.0 release notes
    /// for both ends, which only a negative base can reach. A result that isn't a number is
    /// bottom, and an infinite one stays infinite.
    pub fn power(self, other: Self) -> Self {
        match (self.operand(), other.operand()) {
            (Self::Int(0), Self::Int(0)) => Self::Int(1),
            (Self::Int(base), Self::Int(exponent)) if exponent >= 0 => {
                let result = libm::pow(base as f64, exponent as f64);
                if result >= i32::MAX as f64 {
                    Self::Int(i32::MAX)
                } else if result <= i32::MIN as f64 {
                    Self::Int(i32::MIN)
                } else {
                    Self::Int(result as i32)
                }
            }
            (base, exponent) => {
                let result = libm::pow(base.to_float() as f64, exponent.to_float() as f64);
                if result.is_nan() {
                    Self::Bottom
                } else {
                    Self::Float(result as f32)
                }
            }
        }
    }

    #[inline]
    pub fn greater(self, other: Self) -> Self {
        comparison(self, other, |left, right| left > right, |left, right| left > right)
    }

    #[inline]
    pub fn greater_or_equal(self, other: Self) -> Self {
        comparison(self, other, |left, right| left >= right, |left, right| left >= right)
    }

    #[inline]
    pub fn less(self, other: Self) -> Self {
        comparison(self, other, |left, right| left < right, |left, right| left < right)
    }

    #[inline]
    pub fn less_or_equal(self, other: Self) -> Self {
        comparison(self, other, |left, right| left <= right, |left, right| left <= right)
    }

    #[inline]
    pub fn equal(self, other: Self) -> Self {
        comparison(self, other, |left, right| left == right, |left, right| left == right)
    }

    #[inline]
    pub fn not_equal(self, other: Self) -> Self {
        comparison(self, other, |left, right| left != right, |left, right| left != right)
    }

    /// `&`. Floats give bottom, and so for `|` and `^`.
    #[inline]
    pub fn bit_and(self, other: Self) -> Self {
        bitwise(self, other, |left, right| left & right)
    }

    #[inline]
    pub fn bit_or(self, other: Self) -> Self {
        bitwise(self, other, |left, right| left | right)
    }

    #[inline]
    pub fn bit_xor(self, other: Self) -> Self {
        bitwise(self, other, |left, right| left ^ right)
    }

    #[inline]
    pub fn logical_and(self, other: Self) -> Self {
        Self::from_bool(self.is_true() && other.is_true())
    }

    #[inline]
    pub fn logical_or(self, other: Self) -> Self {
        Self::from_bool(self.is_true() || other.is_true())
    }

    #[inline]
    pub fn logical_xor(self, other: Self) -> Self {
        Self::from_bool(self.is_true() != other.is_true())
    }

    /// `!`: 1 for a value that is false, 0 for one that is true. Follows Ikemen-GO: the not of
    /// bottom stays bottom, as bottom does through what tests it, so `!(partner, StateType = S)`
    /// with no partner is false.
    #[inline]
    pub fn logical_not(self) -> Self {
        match self {
            Self::Bottom => Self::Bottom,
            other => Self::from_bool(!other.is_true()),
        }
    }

    #[inline]
    pub fn negate(self) -> Self {
        match self.operand() {
            Self::Int(value) => Self::Int(value.wrapping_neg()),
            Self::Float(value) => Self::Float(-value),
            Self::Bottom => Self::Bottom,
        }
    }

    /// `~`. Floats give bottom.
    #[inline]
    pub fn bit_not(self) -> Self {
        match self.operand() {
            Self::Int(value) => Self::Int(!value),
            _ => Self::Bottom,
        }
    }

    /// `value = [low, high]` and its open forms. Follows Ikemen-GO: bottom, in the value or in
    /// either bound, gives bottom; and when any of the three is a float, all three are compared
    /// as floats, as the docs say, else all as ints.
    pub fn in_interval(self, low: Self, high: Self, low_open: bool, high_open: bool) -> Self {
        let inside = match (self, low, high) {
            (Self::Bottom, _, _) | (_, Self::Bottom, _) | (_, _, Self::Bottom) => return Self::Bottom,
            (Self::Int(value), Self::Int(low), Self::Int(high)) => between(value, low, high, low_open, high_open),
            (value, low, high) => between(value.to_float(), low.to_float(), high.to_float(), low_open, high_open),
        };
        Self::from_bool(inside)
    }
}

impl std::ops::Add for Value {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        arithmetic(self, other, i32::wrapping_add, |left, right| left + right)
    }
}

/// A float as an integer, truncated toward zero, as the docs say `:=` and int parameters do.
/// Our own rule, after the documented one for `Floor`, `Ceil` and `**`: one past the int range,
/// an infinity included, gives the int at that end, and one that is not a number gives 0, which
/// is what bottom comes to as an int.
#[inline]
pub fn truncate(value: f32) -> i32 {
    // Rust's conversion does exactly this: it truncates, saturates at both ends, and gives 0 for
    // a float that is not a number.
    value as i32
}

/// Whether `value` is between `low` and `high`, each end left out when it is open.
#[inline(always)]
fn between<T: PartialOrd>(value: T, low: T, high: T, low_open: bool, high_open: bool) -> bool {
    let above_low = if low_open { value > low } else { value >= low };
    let below_high = if high_open { value < high } else { value <= high };
    above_low && below_high
}

#[inline(always)]
fn arithmetic(
    left: Value,
    right: Value,
    on_ints: impl FnOnce(i32, i32) -> i32,
    on_floats: impl FnOnce(f32, f32) -> f32,
) -> Value {
    match (left.operand(), right.operand()) {
        (Value::Int(left), Value::Int(right)) => Value::Int(on_ints(left, right)),
        // Follows Ikemen-GO: a result that is not a number, as an infinity less itself gives, is
        // bottom.
        (left, right) => Value::float_result(on_floats(left.to_float(), right.to_float())),
    }
}

#[inline(always)]
fn comparison(
    left: Value,
    right: Value,
    on_ints: impl FnOnce(i32, i32) -> bool,
    on_floats: impl FnOnce(f32, f32) -> bool,
) -> Value {
    Value::from_bool(match (left.operand(), right.operand()) {
        (Value::Int(left), Value::Int(right)) => on_ints(left, right),
        (left, right) => on_floats(left.to_float(), right.to_float()),
    })
}

#[inline(always)]
fn bitwise(left: Value, right: Value, on_ints: impl FnOnce(i32, i32) -> i32) -> Value {
    match (left.operand(), right.operand()) {
        (Value::Int(left), Value::Int(right)) => Value::Int(on_ints(left, right)),
        _ => Value::Bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_zeroes_and_what_is_not_a_number_are_false() {
        assert!(!Value::Bottom.is_true());
        assert!(!Value::Int(0).is_true());
        assert!(!Value::Float(0.0).is_true());
        assert!(!Value::Float(-0.0).is_true());
        assert!(!Value::Float(f32::NAN).is_true());
        assert!(Value::Int(-2).is_true());
        assert!(Value::Float(0.5).is_true());
        assert!(Value::Float(f32::INFINITY).is_true());
    }

    #[test]
    fn the_not_of_bottom_stays_bottom() {
        assert_eq!(Value::Bottom.logical_not(), Value::Bottom);
        assert_eq!(Value::Float(-0.0).logical_not(), Value::TRUE);
        assert_eq!(Value::Int(3).logical_not(), Value::FALSE);
    }

    #[test]
    fn a_float_becomes_an_int_toward_zero_and_within_the_range() {
        assert_eq!(truncate(2.9), 2);
        assert_eq!(truncate(-2.9), -2);
        // The largest float below 2^31, which fits.
        assert_eq!(truncate(2_147_483_520.0), 2_147_483_520);
        assert_eq!(truncate(2_147_483_648.0), i32::MAX);
        assert_eq!(truncate(-2_147_483_648.0), i32::MIN);
        assert_eq!(truncate(-1.0e10), i32::MIN);
        assert_eq!(truncate(f32::INFINITY), i32::MAX);
        assert_eq!(truncate(f32::NEG_INFINITY), i32::MIN);
        assert_eq!(truncate(f32::NAN), 0);
        assert_eq!(Value::whole_number(f64::NAN), Value::Bottom);
        assert_eq!(Value::whole_number(3.0e9), Value::Int(i32::MAX));
    }

    #[test]
    fn a_float_result_that_is_not_a_number_is_bottom() {
        let infinity = Value::Float(f32::INFINITY);
        assert_eq!(infinity + Value::Float(f32::NEG_INFINITY), Value::Bottom);
        assert_eq!(infinity.subtract(infinity), Value::Bottom);
        assert_eq!(infinity.multiply(Value::Int(0)), Value::Bottom);
        assert_eq!(infinity.divide(infinity), Value::Bottom);
        assert_eq!(infinity + Value::Int(1), infinity);
    }

    #[test]
    fn int_powers_stop_at_both_ends_of_the_range() {
        assert_eq!(Value::Int(-3).power(Value::Int(21)), Value::Int(i32::MIN));
        assert_eq!(Value::Int(-3).power(Value::Int(20)), Value::Int(i32::MAX));
        assert_eq!(Value::Int(-2).power(Value::Int(31)), Value::Int(i32::MIN));
        assert_eq!(Value::Int(-2).power(Value::Int(3)), Value::Int(-8));
    }

    #[test]
    fn intervals_give_bottom_for_bottom_anywhere_and_compare_as_one_type() {
        let interval = |value: Value, low: Value, high: Value| value.in_interval(low, high, false, false);
        assert_eq!(interval(Value::Bottom, Value::Int(0), Value::Int(1)), Value::Bottom);
        assert_eq!(interval(Value::Int(0), Value::Bottom, Value::Int(1)), Value::Bottom);
        assert_eq!(interval(Value::Int(0), Value::Int(0), Value::Bottom), Value::Bottom);
        assert_eq!(
            interval(Value::Int(16_777_217), Value::Float(0.0), Value::Int(16_777_216)),
            Value::TRUE
        );
        assert_eq!(
            Value::Int(3).in_interval(Value::Int(1), Value::Int(3), true, true),
            Value::FALSE
        );
        assert_eq!(
            Value::Float(1.5).in_interval(Value::Int(1), Value::Int(2), true, true),
            Value::TRUE
        );
    }
}
