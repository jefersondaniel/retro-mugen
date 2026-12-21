//! What [`MathFunction`]s compute. Each goes through one software `libm` on every
//! platform, as the platform's own functions may give different last digits.

use crate::{MathFunction, Value};

impl MathFunction {
    /// The answer for its arguments, of which [`Log`](Self::Log) takes two and the rest
    /// one. Bottom in gives bottom out.
    pub fn apply(self, arguments: &[Value]) -> Value {
        if arguments.iter().any(|argument| argument.is_bottom()) {
            return Value::Bottom;
        }
        let first = arguments[0];
        let number = exact_double(first);
        match self {
            Self::Absolute => match first {
                Value::Int(value) => Value::Int(value.wrapping_abs()),
                other => Value::Float(libm::fabsf(other.to_float())),
            },
            // An int is returned unchanged, as the docs' `floor(-2)` is. A float past the int
            // range gives the int at that end, as the release notes of 1.0 say.
            Self::Floor | Self::Ceiling => match first {
                Value::Int(_) => first,
                _ if self == Self::Floor => Value::whole_number(libm::floor(number)),
                _ => Value::whole_number(libm::ceil(number)),
            },
            Self::Sine => float(libm::sin(number)),
            Self::Cosine => float(libm::cos(number)),
            Self::Tangent => float(libm::tan(number)),
            Self::ArcTangent => float(libm::atan(number)),
            Self::Exponential => float(libm::exp(number)),
            Self::ArcSine if (-1.0..=1.0).contains(&number) => float(libm::asin(number)),
            Self::ArcCosine if (-1.0..=1.0).contains(&number) => float(libm::acos(number)),
            Self::ArcSine | Self::ArcCosine => Value::Bottom,
            Self::NaturalLog if number > 0.0 => float(libm::log(number)),
            Self::NaturalLog => Value::Bottom,
            // Follows Ikemen-GO for a base of 1, which the docs leave out: dividing by its
            // logarithm, 0, gives an infinity, or bottom when the value is 1 too.
            Self::Log => {
                let argument = exact_double(arguments[1]);
                if number <= 0.0 || argument <= 0.0 {
                    Value::Bottom
                } else {
                    float(libm::log(argument) / libm::log(number))
                }
            }
        }
    }
}

/// A result as a 32-bit float, or bottom for one that is not a number.
fn float(value: f64) -> Value {
    Value::float_result(value as f32)
}

/// An argument as the double-precision number the functions run on. Follows Ikemen-GO, which
/// keeps numbers in double precision: an int is exact there, however large, and so is a float.
fn exact_double(value: Value) -> f64 {
    match value {
        Value::Int(value) => f64::from(value),
        other => f64::from(other.to_float()),
    }
}
