use mugen_geometry::{IVec2, Size, Vec2};

/// A type that can be read from one entry value.
pub trait FromValue: Sized {
    fn from_value(value: &str) -> Option<Self>;

    /// Reads a present value, taking parts it leaves out from `default`:
    /// `start = 10` read with a default of `(0, 5)` is `(10, 5)`. Types made
    /// of one part just fall back to `default` when unreadable.
    fn from_value_or(value: &str, default: Self) -> Self {
        Self::from_value(value).unwrap_or(default)
    }
}

impl FromValue for String {
    fn from_value(value: &str) -> Option<Self> {
        Some(value.to_string())
    }
}

/// Whether a value was written empty (`key =`). A single number written so reads as absent,
/// so [`ValueSource::get_or`](crate::ValueSource::get_or) keeps the caller's default, as it
/// does for a key that isn't written. Follows Ikemen-GO, whose readers leave a number in place
/// when its value is empty.
fn is_blank(value: &str) -> bool {
    value.trim().is_empty()
}

/// A value with no number in it reads as 0; an empty one reads as absent.
impl FromValue for i32 {
    fn from_value(value: &str) -> Option<Self> {
        if is_blank(value) {
            return None;
        }
        Some(parse_integer(value).unwrap_or(0))
    }
}

/// A count or a size: a negative number or a value with no number in it
/// reads as 0; an empty one reads as absent.
impl FromValue for u32 {
    fn from_value(value: &str) -> Option<Self> {
        if is_blank(value) {
            return None;
        }
        Some(parse_integer(value).unwrap_or(0).max(0) as u32)
    }
}

/// A value with no number in it reads as 0; an empty one reads as absent.
impl FromValue for f32 {
    fn from_value(value: &str) -> Option<Self> {
        if is_blank(value) {
            return None;
        }
        Some(parse_float(value).unwrap_or(0.0))
    }
}

/// A switch: true when the integer the value starts with isn't 0, as [`parse_integer`] reads
/// it. So `0.5` is false and `2.9` true (the fraction is cut), `-1` and `1abc` are true, and a
/// value with no number in it, such as `yes`, is false. An empty value reads as absent.
/// Follows Ikemen-GO.
impl FromValue for bool {
    fn from_value(value: &str) -> Option<Self> {
        if is_blank(value) {
            return None;
        }
        Some(parse_integer(value).unwrap_or(0) != 0)
    }
}

/// Two comma-separated numbers, read part by part as [`f32`] reads one. With a default, an
/// empty or missing part keeps the default's: `7` over `(1, 5)` is `(7, 5)`, and `, 3` is
/// `(1, 3)`. A part with no number in it, such as `a`, reads as 0. Without a default the
/// default is `(0, 0)`, and an empty value reads as absent. Follows Ikemen-GO.
impl FromValue for Vec2 {
    fn from_value(value: &str) -> Option<Self> {
        (!is_blank(value)).then(|| Self::from_value_or(value, Self::ZERO))
    }

    fn from_value_or(value: &str, default: Self) -> Self {
        let [x, y] = read_pair(value, [default.x, default.y], |part| parse_float(part).unwrap_or(0.0));
        Self::new(x, y)
    }
}

/// Two comma-separated integers, read as [`Vec2`] reads its numbers, each part read as [`i32`]
/// reads one.
impl FromValue for IVec2 {
    fn from_value(value: &str) -> Option<Self> {
        (!is_blank(value)).then(|| Self::from_value_or(value, Self::ZERO))
    }

    fn from_value_or(value: &str, default: Self) -> Self {
        let [x, y] = read_pair(value, [default.x, default.y], |part| parse_integer(part).unwrap_or(0));
        Self::new(x, y)
    }
}

/// The first two comma-separated parts of `value` read by `read`, an empty or missing part
/// keeping its `default`.
fn read_pair<T: Copy>(value: &str, default: [T; 2], read: impl Fn(&str) -> T) -> [T; 2] {
    let mut parts = default;
    for (part, written) in parts.iter_mut().zip(value.split(',')) {
        let written = written.trim();
        if !written.is_empty() {
            *part = read(written);
        }
    }
    parts
}

/// A width and a height, both positive. Absent otherwise, so a broken
/// `localcoord` falls back to the caller's default size.
impl FromValue for Size {
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        let width = list.integer(0).filter(|width| *width > 0)?;
        let height = list.integer(1).filter(|height| *height > 0)?;
        Some(Size::new(width as u32, height as u32))
    }
}

/// The comma-separated items of a value, such as `font = 4, 5, 0`.
#[derive(Clone, Copy, Debug)]
pub struct ValueList<'a> {
    value: &'a str,
}

impl<'a> ValueList<'a> {
    pub fn new(value: &'a str) -> Self {
        Self { value }
    }

    /// The trimmed item at `index`. Empty items read as absent.
    pub fn item(&self, index: usize) -> Option<&'a str> {
        let item = self.value.split(',').nth(index)?.trim();
        (!item.is_empty()).then_some(item)
    }

    pub fn len(&self) -> usize {
        if self.value.trim().is_empty() {
            0
        } else {
            self.value.split(',').count()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn integer(&self, index: usize) -> Option<i32> {
        self.item(index).and_then(parse_integer)
    }

    pub fn float(&self, index: usize) -> Option<f32> {
        self.item(index).and_then(parse_float)
    }

    pub fn text(&self, index: usize) -> Option<&'a str> {
        self.item(index)
    }

    /// Writes over `parts` the integers the value starts with, read as a list of whole numbers
    /// written as `n,n,n`, such as a clear colour. Follows Ikemen-GO's reading of a stage's
    /// numbers:
    /// - each item is read from its first character that isn't a space, as [`parse_integer`]
    ///   reads it: `7.9` is 7, and an item with no number in it, such as `red`, is 0;
    /// - an empty item keeps its part: `100,,7` over `10,20,30` gives `100,20,7`;
    /// - reading stops after an item with a space inside or after its number, so `1 2,3` writes
    ///   only the first part, and `1 ,2` too;
    /// - items past the last part are not read.
    pub fn scan_integers(&self, parts: &mut [i32]) {
        for (part, item) in parts.iter_mut().zip(self.value.split(',')) {
            let item = item.trim_start();
            if !item.is_empty() {
                *part = parse_integer(item).unwrap_or(0);
            }
            if item.contains(char::is_whitespace) {
                break;
            }
        }
    }
}

/// An optionally signed run of digits, saturated to the `i32` range.
fn saturating_integer(number: &str) -> i32 {
    number.parse::<i64>().map_or_else(
        |_| if number.starts_with('-') { i32::MIN } else { i32::MAX },
        |value| value.clamp(i32::MIN.into(), i32::MAX.into()) as i32,
    )
}

/// Reads the longest leading integer: `12px` is 12. A
/// decimal value is truncated: `3.7` is 3, and `.5`, a fraction alone, is 0. The digits are read
/// as [`parse_whole_integer`] reads them, so every digit counts and the number is saturated to
/// the `i32` range. `None` when the value doesn't start with a number. Follows Ikemen-GO.
pub fn parse_integer(value: &str) -> Option<i32> {
    parse_whole_integer(value).or_else(|| parse_float(value).map(|_fraction| 0))
}

/// Reads the integer a value starts with digit by digit, as a state's number is read, so
/// every digit counts. Spaces and a sign may come first, reading stops at the first other
/// letter (`3.7` is 3), and the number is saturated to the `i32` range. `None` when no digit
/// comes first.
pub fn parse_whole_integer(value: &str) -> Option<i32> {
    let value = value.trim_start();
    let bytes = value.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    (end > digits_start).then(|| saturating_integer(&value[..end]))
}

/// Reads the decimal number a value starts with, after any spaces: an optional sign, digits
/// with an optional `.` and fraction (`2.` and `-.5` are numbers), then an optional exponent,
/// `e` or `E` with an optional sign and at least one digit (`1e2` is 100; in `1e` the `e` is
/// left as text). Reading stops at the first other character. The number is worked out in
/// double precision and then rounded to single, and one too large for single precision is the
/// largest one with its sign. `None` when no digit comes first. Follows Ikemen-GO, which reads a
/// number the same way and in the same precision.
pub fn parse_float(value: &str) -> Option<f32> {
    let value = value.trim_start();
    let bytes = value.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let integer_digits = count_digits(&bytes[end..]);
    end += integer_digits;
    let mut fraction_digits = 0;
    if bytes.get(end) == Some(&b'.') {
        fraction_digits = count_digits(&bytes[end + 1..]);
        end += 1 + fraction_digits;
    }
    if integer_digits + fraction_digits == 0 {
        return None;
    }
    end += exponent_length(&bytes[end..]);
    let number: f64 = value[..end].parse().ok()?;
    Some(number.clamp(f32::MIN.into(), f32::MAX.into()) as f32)
}

/// How many ASCII digits `bytes` starts with.
fn count_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|byte| byte.is_ascii_digit()).count()
}

/// The length of the exponent `bytes` starts with (`e`, an optional sign, then digits), or 0
/// when they don't start with a whole one.
fn exponent_length(bytes: &[u8]) -> usize {
    if !matches!(bytes.first(), Some(b'e' | b'E')) {
        return 0;
    }
    let sign_length = usize::from(matches!(bytes.get(1), Some(b'+' | b'-')));
    let digits = count_digits(&bytes[1 + sign_length..]);
    if digits == 0 {
        0
    } else {
        1 + sign_length + digits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_leniently() {
        assert_eq!(parse_integer("12px"), Some(12));
        assert_eq!(parse_integer(" -3 "), Some(-3));
        assert_eq!(parse_integer("3.7"), Some(3));
        assert_eq!(parse_float("-1.5e"), Some(-1.5));
        assert_eq!(parse_float(".5"), Some(0.5));
        assert_eq!(parse_float("2."), Some(2.0));
        assert_eq!(parse_float("abc"), None);
        assert_eq!(parse_float("-"), None);
    }

    #[test]
    fn whole_integers_keep_every_digit() {
        assert_eq!(parse_whole_integer("90000005"), Some(90_000_005));
        assert_eq!(parse_integer("90000005"), Some(90_000_005), "no digit is lost");
        assert_eq!(parse_integer("2147483647"), Some(i32::MAX));
        assert_eq!(parse_integer("99999999999"), Some(i32::MAX));
        assert_eq!(parse_integer("-99999999999.5"), Some(i32::MIN));
        assert_eq!(parse_whole_integer(" -3 "), Some(-3));
        assert_eq!(parse_whole_integer("+12px"), Some(12));
        assert_eq!(parse_whole_integer("3.7"), Some(3));
        assert_eq!(parse_whole_integer("99999999999"), Some(i32::MAX));
        assert_eq!(parse_whole_integer("-99999999999"), Some(i32::MIN));
        assert_eq!(parse_whole_integer(".5"), None);
        assert_eq!(parse_whole_integer("abc"), None);
        assert_eq!(parse_whole_integer("-"), None);
    }

    #[test]
    fn integers_are_scanned_as_one_line_of_numbers() {
        let scanned = |value: &str| {
            let mut parts = [10, 20, 30];
            ValueList::new(value).scan_integers(&mut parts);
            parts
        };
        assert_eq!(scanned("1,2,3"), [1, 2, 3]);
        assert_eq!(scanned("1, 2,   3"), [1, 2, 3], "spaces before an item are skipped");
        assert_eq!(scanned("1,,3"), [1, 20, 3], "an empty item keeps its part");
        assert_eq!(scanned(""), [10, 20, 30]);
        assert_eq!(scanned("4"), [4, 20, 30], "a short list keeps the rest");
        assert_eq!(scanned("1,2,3,4"), [1, 2, 3], "items past the parts aren't read");
        assert_eq!(scanned("red,2,3"), [0, 2, 3], "an item with no number is 0");
        assert_eq!(
            scanned("7.9,2x,3"),
            [7, 2, 3],
            "a decimal is cut, trailing letters left"
        );
        assert_eq!(scanned("-5,+6,3"), [-5, 6, 3]);
        assert_eq!(scanned("99999999999,-99999999999,3"), [i32::MAX, i32::MIN, 3]);
        assert_eq!(
            scanned("1 2,3"),
            [1, 20, 30],
            "an item with a space inside ends the list"
        );
        assert_eq!(
            scanned("1 ,2,3"),
            [1, 20, 30],
            "so does one with a space after its number"
        );
        assert_eq!(scanned("1, 2 ,3"), [1, 2, 30]);
    }

    #[test]
    fn an_empty_single_number_reads_as_absent() {
        assert_eq!(i32::from_value(""), None);
        assert_eq!(i32::from_value("  "), None);
        assert_eq!(f32::from_value(""), None);
        assert_eq!(u32::from_value(""), None);
        assert_eq!(bool::from_value(""), None);
        assert_eq!(i32::from_value("abc"), Some(0), "a value with no number in it is 0");
        assert_eq!(f32::from_value("abc"), Some(0.0));
        assert_eq!(u32::from_value("abc"), Some(0));
        assert_eq!(bool::from_value("abc"), Some(false));
        assert_eq!(i32::from_value(".5"), Some(0));
        assert_eq!(f32::from_value_or("", 7.5), 7.5, "the caller's default stays");
    }

    #[test]
    fn switches_are_true_when_their_integer_is_not_zero() {
        let read = |value: &str| bool::from_value(value);
        assert_eq!(read("1"), Some(true));
        assert_eq!(read("0"), Some(false));
        assert_eq!(read("0.5"), Some(false), "the fraction is cut");
        assert_eq!(read("2.9"), Some(true));
        assert_eq!(read("-1"), Some(true));
        assert_eq!(read("yes"), Some(false), "no number in it reads as 0");
        assert_eq!(read("1abc"), Some(true));
        assert_eq!(read(""), None, "an empty value keeps the default");
    }

    #[test]
    fn pairs_keep_the_default_of_an_empty_part() {
        let default = Vec2::new(1.0, 5.0);
        let with_default = |value: &str| Vec2::from_value_or(value, default);
        assert_eq!(with_default("7"), Vec2::new(7.0, 5.0));
        assert_eq!(with_default("7,"), Vec2::new(7.0, 5.0));
        assert_eq!(with_default(", 3"), Vec2::new(1.0, 3.0));
        assert_eq!(with_default("a, 3"), Vec2::new(0.0, 3.0), "a part with no number is 0");
        assert_eq!(with_default("3, a"), Vec2::new(3.0, 0.0));
        assert_eq!(with_default(""), default);
        assert_eq!(
            with_default("1.5, -2.25, 9"),
            Vec2::new(1.5, -2.25),
            "a third part isn't read"
        );
        assert_eq!(Vec2::from_value("7"), Some(Vec2::new(7.0, 0.0)));
        assert_eq!(Vec2::from_value("7,"), Some(Vec2::new(7.0, 0.0)));
        assert_eq!(Vec2::from_value(", 3"), Some(Vec2::new(0.0, 3.0)));
        assert_eq!(Vec2::from_value("a, 3"), Some(Vec2::new(0.0, 3.0)));
        assert_eq!(Vec2::from_value("3, a"), Some(Vec2::new(3.0, 0.0)));
        assert_eq!(Vec2::from_value(" "), None);
        let integers = |value: &str| IVec2::from_value_or(value, IVec2::new(1, 5));
        assert_eq!(integers("7"), IVec2::new(7, 5));
        assert_eq!(integers(", 3"), IVec2::new(1, 3));
        assert_eq!(integers("a, 3.9"), IVec2::new(0, 3));
        assert_eq!(IVec2::from_value("7"), Some(IVec2::new(7, 0)));
        assert_eq!(IVec2::from_value(""), None);
    }

    #[test]
    fn decimals_take_a_sign_a_fraction_and_an_exponent() {
        assert_eq!(parse_float("1.5"), Some(1.5));
        assert_eq!(parse_float("-.5"), Some(-0.5));
        assert_eq!(parse_float("+2."), Some(2.0));
        assert_eq!(parse_float("  1e2"), Some(100.0));
        assert_eq!(parse_float("1.5e-1"), Some(0.15));
        assert_eq!(parse_float("-1.5E+1x"), Some(-15.0));
        assert_eq!(parse_float("1e"), Some(1.0), "an `e` with no digits is left as text");
        assert_eq!(parse_float("1e+"), Some(1.0));
        assert_eq!(parse_float("3.5.2"), Some(3.5), "a second point ends the number");
        assert_eq!(parse_float("abc"), None);
        assert_eq!(parse_float("-"), None);
        assert_eq!(parse_float("."), None);
        assert_eq!(parse_float("1e999"), Some(f32::MAX), "too large is the largest");
        assert_eq!(parse_float("-1e999"), Some(f32::MIN));
        // Halfway between 1 and the next single-precision number, and a little more: in double
        // precision the little more is lost, and the halfway number rounds to the even 1.
        assert_eq!(parse_float("1.00000005960464477539062501"), Some(1.0));
    }

    #[test]
    fn list_items_can_be_missing() {
        let list = ValueList::new("4,5,, 224");
        assert_eq!(list.len(), 4);
        assert_eq!(list.integer(1), Some(5));
        assert_eq!(list.integer(2), None);
        assert_eq!(list.integer(3), Some(224));
        assert_eq!(list.integer(9), None);
        assert_eq!(
            Vec2::from_value("7"),
            Some(Vec2::new(7.0, 0.0)),
            "without a default it is 0"
        );
        assert_eq!(Vec2::from_value_or("7", Vec2::new(1.0, 5.0)), Vec2::new(7.0, 5.0));
        assert_eq!(Vec2::from_value_or(", 3", Vec2::new(1.0, 5.0)), Vec2::new(1.0, 3.0));
        assert_eq!(Size::from_value("320, 240"), Some(Size::new(320, 240)));
        assert_eq!(Size::from_value("0, 240"), None);
        assert_eq!(u32::from_value("-4"), Some(0));
    }
}
