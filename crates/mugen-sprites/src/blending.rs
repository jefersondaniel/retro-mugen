//! How a sprite's colours combine with what is already drawn, and the
//! animation codes that choose it.

/// A weight of 1: weights are out of 256.
pub const FULL_WEIGHT: u16 = 256;
/// A weight of one half.
const HALF_WEIGHT: u16 = FULL_WEIGHT / 2;
/// The weight `AS…D…` gives a missing destination part.
const NO_WEIGHT: u16 = 0;
/// The source weight of `AS…` written without digits (`AS`, `ASD128`). Follows Ikemen-GO.
const UNWRITTEN_SOURCE_WEIGHT: u16 = 0;
/// The bits of a written weight that count: the lowest 14. Follows Ikemen-GO.
const WRITTEN_WEIGHT_MASK: u32 = (1 << 14) - 1;
/// The decimal base of the digits of a written weight.
const DECIMAL_BASE: u32 = 10;
/// What follows `A` in `A1`, the half-destination addition.
const HALF_DESTINATION_CODE: &str = "1";
/// What starts the destination part of `AS…D…`.
const DESTINATION_MARK: char = 'D';

/// How a sprite's colours combine with what is already drawn.
///
/// Weights are out of 256: the result is
/// `source × source_weight / 256 + destination × destination_weight / 256`
/// for [`Blending::Add`], and `destination − source` for
/// [`Blending::Subtract`]. A weight an animation writes counts from 0 to [`FULL_WEIGHT`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Blending {
    /// The sprite covers what is behind it.
    #[default]
    None,
    Add {
        source_weight: u16,
        destination_weight: u16,
    },
    Subtract,
}

impl Blending {
    /// `add`, `A` in animations: full addition.
    pub const ADD: Blending = Blending::Add {
        source_weight: FULL_WEIGHT,
        destination_weight: FULL_WEIGHT,
    };
    /// `add1`, `A1` in animations: addition with the background at half
    /// brightness.
    pub const ADD_HALF_DESTINATION: Blending = Blending::Add {
        source_weight: FULL_WEIGHT,
        destination_weight: HALF_WEIGHT,
    };

    /// An addition with the weights written in place of its own, as `alpha` gives them to
    /// `Trans` and `Explod`. Any other blending has no weights to replace.
    pub fn with_weights(self, source: Option<u16>, destination: Option<u16>) -> Blending {
        match self {
            Blending::Add {
                source_weight,
                destination_weight,
            } => Blending::Add {
                source_weight: source.unwrap_or(source_weight),
                destination_weight: destination.unwrap_or(destination_weight),
            },
            other => other,
        }
    }

    /// `addalpha` with nothing written: the sprite whole, and nothing of what is behind it.
    pub const ADD_ALPHA: Blending = Blending::Add {
        source_weight: FULL_WEIGHT,
        destination_weight: 0,
    };

    /// Reads the blending of an animation element. The code starts at the field's first `A` or
    /// `S`, text before it left out (`zA1` is `A1`), and case is ignored:
    ///
    /// - `S…` subtracts;
    /// - `A1`, and nothing after it, adds with the background at half brightness;
    /// - `AS<source>D<destination>` adds with those weights. The `D` part counts only right
    ///   after the source digits (`AS128xD64` has no `D` part): a missing one means a
    ///   destination weight of 0, and a source part without digits a source weight of 0. Of a
    ///   weight's digits, the lowest 14 bits count, and above [`FULL_WEIGHT`] the weight is full
    ///   (Ikemen-GO's rule);
    /// - any other `A…` adds fully, `A1x` and `A10` among them;
    /// - anything else, including empty text, is [`Blending::None`].
    ///
    /// Follows Ikemen-GO.
    pub fn from_animation_code(code: &str) -> Blending {
        let start = code.find(['A', 'S', 'a', 's']).unwrap_or(0);
        let code = code[start..].trim_end().to_ascii_uppercase();
        if code.starts_with('S') {
            return Blending::Subtract;
        }
        let Some(rest) = code.strip_prefix('A') else {
            return Blending::None;
        };
        if rest == HALF_DESTINATION_CODE {
            return Blending::ADD_HALF_DESTINATION;
        }
        let Some(weights) = rest.strip_prefix('S') else {
            return Blending::ADD;
        };
        let source_end = weights.bytes().take_while(u8::is_ascii_digit).count();
        let (source, after_source) = weights.split_at(source_end);
        let destination = after_source.strip_prefix(DESTINATION_MARK);
        let source = leading_number(source).unwrap_or(UNWRITTEN_SOURCE_WEIGHT);
        let destination = destination.and_then(leading_number).unwrap_or(NO_WEIGHT);
        Blending::Add {
            source_weight: source,
            destination_weight: destination,
        }
    }
}

/// The weight the digits `text` starts with write: its lowest 14 bits, no more than
/// [`FULL_WEIGHT`]. `None` without a digit first. Follows Ikemen-GO.
fn leading_number(text: &str) -> Option<u16> {
    let digits = text.bytes().take_while(u8::is_ascii_digit);
    // Wrapping keeps the lowest bits of any number of digits as they are.
    let written = digits.clone().fold(0u32, |value, digit| {
        value.wrapping_mul(DECIMAL_BASE).wrapping_add(u32::from(digit - b'0'))
    });
    (digits.count() > 0).then(|| (written & WRITTEN_WEIGHT_MASK).min(u32::from(FULL_WEIGHT)) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_animation_codes() {
        assert_eq!(Blending::from_animation_code(""), Blending::None);
        assert_eq!(Blending::from_animation_code("a"), Blending::ADD);
        assert_eq!(Blending::from_animation_code("A1"), Blending::ADD_HALF_DESTINATION);
        assert_eq!(Blending::from_animation_code("S"), Blending::Subtract);
        assert_eq!(Blending::from_animation_code("Add"), Blending::ADD);
        assert_eq!(
            Blending::from_animation_code("AS128D64"),
            Blending::Add {
                source_weight: 128,
                destination_weight: 64
            }
        );
        assert_eq!(
            Blending::from_animation_code("as128"),
            Blending::Add {
                source_weight: 128,
                destination_weight: 0
            }
        );
        assert_eq!(Blending::from_animation_code("x"), Blending::None);
    }

    #[test]
    fn the_code_starts_at_its_first_a_or_s() {
        let add = |source_weight, destination_weight| Blending::Add {
            source_weight,
            destination_weight,
        };
        let read = Blending::from_animation_code;
        assert_eq!(read("A1"), Blending::ADD_HALF_DESTINATION);
        assert_eq!(read("a1"), Blending::ADD_HALF_DESTINATION);
        assert_eq!(read("A1x"), Blending::ADD, "only A1 itself is half the destination");
        assert_eq!(read("A10"), Blending::ADD);
        assert_eq!(read(" x A"), Blending::ADD, "text before the code is left out");
        assert_eq!(read("zA1"), Blending::ADD_HALF_DESTINATION);
        assert_eq!(read("1A"), Blending::ADD);
        assert_eq!(read("xS"), Blending::Subtract);
        assert_eq!(read("AS128D64"), add(128, 64));
        assert_eq!(read("AS128xD64"), add(128, 0), "D only right after the source digits");
        assert_eq!(read("AS D64"), add(0, 0));
        assert_eq!(read("none"), Blending::None);
    }

    #[test]
    fn a_source_weight_without_digits_is_0() {
        let add = |source_weight, destination_weight| Blending::Add {
            source_weight,
            destination_weight,
        };
        assert_eq!(Blending::from_animation_code("AS"), add(0, 0));
        assert_eq!(Blending::from_animation_code("asd128"), add(0, 128));
        assert_eq!(Blending::from_animation_code("ASD"), add(0, 0));
    }

    #[test]
    fn written_weights_keep_their_lowest_14_bits_and_stop_at_a_full_weight() {
        let add = |source_weight, destination_weight| Blending::Add {
            source_weight,
            destination_weight,
        };
        assert_eq!(Blending::from_animation_code("AS256D0"), add(FULL_WEIGHT, 0));
        assert_eq!(
            Blending::from_animation_code("AS300D999"),
            add(FULL_WEIGHT, FULL_WEIGHT)
        );
        // 16400 keeps 16 of its lowest 14 bits; 17000 keeps 616, a full weight.
        assert_eq!(Blending::from_animation_code("AS16400D17000"), add(16, FULL_WEIGHT));
        assert_eq!(
            Blending::from_animation_code("AS99999999999999999999"),
            add(FULL_WEIGHT, NO_WEIGHT)
        );
    }
}
