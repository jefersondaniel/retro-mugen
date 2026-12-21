//! Floats turned into integers as `as` turns them, rounded toward zero, held to the integer's
//! range at both ends, and a NaN to zero, worked out on the float's bits with integer
//! operations where that is cheaper.
//!
//! A conversion is one instruction in native code, and one in WebAssembly too. But a browser
//! of the slowest targets, on a 32-bit ARM processor, runs the WebAssembly one as a call out of
//! the compiled code, measured there at several times the integer operations that give the
//! same. So these work on the bits when built for WebAssembly, and are `as` everywhere else.
//! Both ways are built and tested on every target. They are here, beside the positions they
//! mostly turn into screen units, so that the fight can use them as well as its players.

/// The bias of an `f32`'s exponent, and where its fields lie.
const F32_EXPONENT_BIAS: i32 = 127;
const F32_SIGNIFICAND_BITS: u32 = 23;
const F32_EXPONENT_MASK: u32 = 0xff;
const F32_INFINITY_BITS: u32 = 0x7f80_0000;
/// The same of an `f64`'s, in its high word.
const F64_EXPONENT_BIAS: i32 = 1023;
const F64_HIGH_SIGNIFICAND_BITS: u32 = 20;
const F64_EXPONENT_MASK: u32 = 0x7ff;
const F64_HIGH_INFINITY_BITS: u32 = 0x7ff0_0000;
/// The bits of a float's word that aren't its sign.
const MAGNITUDE_MASK: u32 = 0x7fff_ffff;
/// The first exponent whose magnitudes no longer fit 31 bits: 2^31 and above.
const FIRST_EXPONENT_OUT_OF_RANGE: i32 = 31;
/// The significand's leading one, put at the top of a word.
const LEADING_ONE: u32 = 0x8000_0000;

/// `value as i32`.
#[inline(always)]
pub fn truncate_f32_to_i32(value: f32) -> i32 {
    if cfg!(target_arch = "wasm32") {
        truncate_f32_to_i32_by_bits(value)
    } else {
        value as i32
    }
}

/// `value as i32`.
#[inline(always)]
pub fn truncate_f64_to_i32(value: f64) -> i32 {
    if cfg!(target_arch = "wasm32") {
        truncate_f64_to_i32_by_bits(value)
    } else {
        value as i32
    }
}

/// `value as i16`: what [`truncate_f32_to_i32`] gives, held to the range of an `i16`, as `as`
/// holds it.
#[inline(always)]
pub fn truncate_f32_to_i16(value: f32) -> i16 {
    if cfg!(target_arch = "wasm32") {
        narrowed_to_i16(truncate_f32_to_i32_by_bits(value))
    } else {
        value as i16
    }
}

/// `value as i16`, as [`truncate_f32_to_i16`] is.
#[inline(always)]
pub fn truncate_f64_to_i16(value: f64) -> i16 {
    if cfg!(target_arch = "wasm32") {
        narrowed_to_i16(truncate_f64_to_i32_by_bits(value))
    } else {
        value as i16
    }
}

/// `value`, a float's truncation to an `i32`, held to the range of an `i16`: a float past
/// that range is past it truncated too, and a NaN is zero either way.
#[inline(always)]
fn narrowed_to_i16(value: i32) -> i16 {
    value.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// `value as i32`, on its bits. Kept out of line: called from many places in a sight, it is
/// one copy of its code rather than one at each.
#[inline(never)]
pub fn truncate_f32_to_i32_by_bits(value: f32) -> i32 {
    let bits = value.to_bits();
    let exponent = ((bits >> F32_SIGNIFICAND_BITS) & F32_EXPONENT_MASK) as i32 - F32_EXPONENT_BIAS;
    let is_nan = (bits & MAGNITUDE_MASK) > F32_INFINITY_BITS;
    // The significand with its leading one at the top of the word.
    let leading_bits = (bits << (32 - F32_SIGNIFICAND_BITS - 1)) | LEADING_ONE;
    truncated((bits as i32) < 0, exponent, leading_bits, is_nan)
}

/// `value as i32`, on its bits. Kept out of line: called from many places in a sight, it is
/// one copy of its code rather than one at each.
#[inline(never)]
pub fn truncate_f64_to_i32_by_bits(value: f64) -> i32 {
    let bits = value.to_bits();
    let high = (bits >> 32) as u32;
    let low = bits as u32;
    let exponent = ((high >> F64_HIGH_SIGNIFICAND_BITS) & F64_EXPONENT_MASK) as i32 - F64_EXPONENT_BIAS;
    let magnitude_high = high & MAGNITUDE_MASK;
    let is_nan = magnitude_high > F64_HIGH_INFINITY_BITS || (magnitude_high == F64_HIGH_INFINITY_BITS && low != 0);
    // The top 32 bits of the 53-bit significand, its leading one at the top: 20 from the high
    // word and 11 from the low one. The other 21 lie below the binary point for every exponent
    // that fits, so they are only ever dropped.
    let from_low = 32 - F64_HIGH_SIGNIFICAND_BITS - 1;
    let leading_bits = (high << from_low) | (low >> (32 - from_low)) | LEADING_ONE;
    truncated((high as i32) < 0, exponent, leading_bits, is_nan)
}

/// The integer a float rounds to toward zero, of the sign `negative`, whose magnitude is
/// `leading_bits` times 2 to the `exponent` less 31, held to an `i32`'s range: a NaN, which
/// has the widest exponent, is zero.
#[inline(always)]
fn truncated(negative: bool, exponent: i32, leading_bits: u32, is_nan: bool) -> i32 {
    if exponent < 0 {
        // Less than one in magnitude: zeros and subnormals among them.
        return 0;
    }
    if exponent >= FIRST_EXPONENT_OUT_OF_RANGE {
        // -2^31 itself is here, and is `i32::MIN` as it should be.
        return if is_nan {
            0
        } else if negative {
            i32::MIN
        } else {
            i32::MAX
        };
    }
    // The shift drops exactly the part below the binary point.
    let magnitude = (leading_bits >> (FIRST_EXPONENT_OUT_OF_RANGE - exponent)) as i32;
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Floats of every sign and exponent, with the least, the most and spread significands,
    /// each with its neighbours, and whole numbers about every power of two and their
    /// neighbours, with the infinities and NaNs.
    fn f32_inputs() -> Vec<f32> {
        let mut inputs = vec![
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            -f32::NAN,
            f32::MIN,
            f32::MAX,
            0.0,
            -0.0,
        ];
        let mut random = 0x9e37_79b9_u32;
        for sign in [0_u32, 1 << 31] {
            for exponent in 0..=F32_EXPONENT_MASK {
                for significand in [0, 1, 2, 0x40_0000, 0x7f_fffe, 0x7f_ffff] {
                    inputs.push(f32::from_bits(sign | exponent << F32_SIGNIFICAND_BITS | significand));
                }
                for _ in 0..64 {
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    let significand = random & ((1 << F32_SIGNIFICAND_BITS) - 1);
                    inputs.push(f32::from_bits(sign | exponent << F32_SIGNIFICAND_BITS | significand));
                }
            }
        }
        for power in 0..40 {
            let whole = 2_f32.powi(power);
            for value in [whole, -whole, whole - 1.0, 1.0 - whole, whole + 1.0, -whole - 1.0] {
                inputs.extend([
                    value,
                    f32::from_bits(value.to_bits().wrapping_add(1)),
                    f32::from_bits(value.to_bits().wrapping_sub(1)),
                ]);
            }
        }
        inputs
    }

    /// The same of `f64`s.
    fn f64_inputs() -> Vec<f64> {
        let mut inputs = vec![
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            -f64::NAN,
            f64::MIN,
            f64::MAX,
            0.0,
            -0.0,
        ];
        // A NaN whose only significand bits are in its low word.
        inputs.push(f64::from_bits(0x7ff0_0000_0000_0001));
        let significand_bits = 52;
        let mut random = 0x9e37_79b9_7f4a_7c15_u64;
        for sign in [0_u64, 1 << 63] {
            for exponent in 0..=F64_EXPONENT_MASK as u64 {
                let most = (1_u64 << significand_bits) - 1;
                for significand in [0, 1, 2, 1 << 21, (1 << 21) - 1, 1 << 51, most - 1, most] {
                    inputs.push(f64::from_bits(sign | exponent << significand_bits | significand));
                }
                for _ in 0..64 {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    inputs.push(f64::from_bits(sign | exponent << significand_bits | (random & most)));
                }
            }
        }
        for power in 0..70 {
            let whole = 2_f64.powi(power);
            for value in [
                whole,
                -whole,
                whole - 1.0,
                1.0 - whole,
                whole + 1.0,
                -whole - 1.0,
                whole + 0.5,
            ] {
                inputs.extend([
                    value,
                    f64::from_bits(value.to_bits().wrapping_add(1)),
                    f64::from_bits(value.to_bits().wrapping_sub(1)),
                ]);
            }
        }
        inputs
    }

    #[test]
    fn an_f32_is_truncated_on_its_bits_as_as_truncates_it() {
        for value in f32_inputs() {
            let bits = value.to_bits();
            assert_eq!(
                truncate_f32_to_i32_by_bits(value),
                value as i32,
                "{value} ({bits:#010x})"
            );
            assert_eq!(
                narrowed_to_i16(truncate_f32_to_i32_by_bits(value)),
                value as i16,
                "{value} ({bits:#010x})"
            );
            assert_eq!(truncate_f32_to_i32(value), value as i32);
            assert_eq!(truncate_f32_to_i16(value), value as i16);
        }
    }

    #[test]
    fn an_f64_is_truncated_on_its_bits_as_as_truncates_it() {
        for value in f64_inputs() {
            let bits = value.to_bits();
            assert_eq!(
                truncate_f64_to_i32_by_bits(value),
                value as i32,
                "{value} ({bits:#018x})"
            );
            assert_eq!(
                narrowed_to_i16(truncate_f64_to_i32_by_bits(value)),
                value as i16,
                "{value} ({bits:#018x})"
            );
            assert_eq!(truncate_f64_to_i32(value), value as i32);
            assert_eq!(truncate_f64_to_i16(value), value as i16);
        }
    }

    /// Every one of the 2^32 `f32`s: a few minutes in release, run once by hand.
    #[test]
    #[ignore]
    fn every_f32_is_truncated_on_its_bits_as_as_truncates_it() {
        for bits in 0..=u32::MAX {
            let value = f32::from_bits(bits);
            let truncated = truncate_f32_to_i32_by_bits(value);
            assert_eq!(truncated, value as i32, "{bits:#010x}");
            assert_eq!(narrowed_to_i16(truncated), value as i16, "{bits:#010x}");
        }
    }
}
