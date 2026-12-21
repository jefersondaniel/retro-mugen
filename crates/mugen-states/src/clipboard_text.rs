//! [`ClipboardText`]: the `text` of `DisplayToClipboard` and `AppendToClipboard`, read and
//! written with the values of its `params`.
//!
//! The text is written between double quotes. Inside, `\"`, `\n`, `\t` and `\\` are escapes. A
//! backslash before any other character is written with it, as it stands, and one right before
//! the closing quote is written as itself. `%%` is a percent sign. A conversion is `%`, flags
//! (`-`, `+`, space, `#` and `0`, in any order), a width, a precision after `.`, a length letter
//! (`h`, `l` or `L`) that changes nothing, then `d`, `i` or `u` for an integer or `e`, `E`, `f`,
//! `F`, `g` or `G` for a float. The flags and length letters it reads, and `%u`, follow
//! Ikemen-GO. More than [`MOST_CLIPBOARD_VALUES`] conversions, which the documentation doesn't allow,
//! or a text not quoted so, leaves the controller out. A conversion letter it doesn't know refuses nothing,
//! as in Ikemen-GO, though the documentation accepts only those above: by our own rule for what
//! is written, the percent sign and what follows it are written as they stand and take no value,
//! so `50% off` is written whole.
//!
//! Writing reads every value, once and in order, as the text comes to it: reading one can
//! change the fight (`:=`, `Random`), so every value is read however much of the text is kept,
//! and [`ClipboardText::read_values`] reads the same ones without writing. Values are written as
//! C's `printf` writes them, rounded on their exact digits with a tie going to the even digit,
//! as Ikemen-GO rounds them.

use std::fmt::Write as _;

/// The most conversions, and so values, a clipboard text can have.
pub const MOST_CLIPBOARD_VALUES: usize = 6;

const QUOTE: u8 = b'"';
const ESCAPE: u8 = b'\\';
const PERCENT: u8 = b'%';
const PRECISION_MARK: u8 = b'.';
const LINE_BREAK: u8 = b'\n';
const TAB: u8 = b'\t';
/// What a value that is bottom writes, whatever its conversion says: Ikemen-GO's text for it.
const BOTTOM: &[u8] = b"(Undefined)";
/// The precision a float is written with when its conversion gives none.
const DEFAULT_FLOAT_PRECISION: usize = 6;
/// What infinity and what isn't a number write, as Ikemen-GO writes them.
const INFINITY: &[u8] = b"Inf";
const NOT_A_NUMBER: &[u8] = b"NaN";
/// The sign infinity is written with when it isn't negative and no flag asks for another.
const INFINITY_SIGN: u8 = b'+';
/// The fewest digits an exponent is written with, as C and Ikemen-GO write it: `1e+05`.
const EXPONENT_DIGITS: usize = 2;
const DECIMAL_BASE: u32 = 10;
/// The digit that is half of a unit of the place before it.
const HALF_DIGIT: u8 = 5;
const LARGEST_DIGIT: u8 = 9;
/// The exponents `%g` writes without one: from 10⁻⁴ up to its precision.
const LOWEST_GENERAL_FIXED_EXPONENT: i32 = -4;
/// How many significant decimal digits a float is expanded to: every one a 32-bit float or a
/// 32-bit integer has. The longest is a 32-bit float's just above 2⁻¹²⁶, a 24-bit mantissa over
/// 2¹⁴⁹, whose exact decimal digits are those of the mantissa times 5¹⁴⁹: 112 at most.
const EXACT_DIGITS: usize = 112;
/// Room for those digits as Rust writes them in its `e` form: the point, the `e`, the
/// exponent's sign and at most three digits of it besides.
const EXACT_TEXT_ROOM: usize = EXACT_DIGITS + 6;
/// The most digits of an `i32`, unsigned.
const MOST_INTEGER_DIGITS: usize = 10;
/// The largest width or precision a conversion reads: a larger one is read as this. Our own
/// rule: it is far wider than a line of the debug display, and it keeps what one controller
/// writes on a tick small, whatever its text says.
const WIDEST_FIELD: usize = 256;

/// A value written into a clipboard text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ClipboardValue {
    Integer(i32),
    Float(f32),
    Bottom,
}

impl From<mugen_expressions::Value> for ClipboardValue {
    fn from(value: mugen_expressions::Value) -> Self {
        match value {
            mugen_expressions::Value::Int(value) => Self::Integer(value),
            mugen_expressions::Value::Float(value) => Self::Float(value),
            mugen_expressions::Value::Bottom => Self::Bottom,
        }
    }
}

/// What a conversion writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum ConversionLetter {
    /// `%d` and `%i`, and `%u`, which Ikemen-GO reads as `%d`.
    Integer,
    /// `%f` and `%F`.
    Fixed,
    /// `%e` and `%E`.
    Exponent { upper: bool },
    /// `%g` and `%G`.
    General { upper: bool },
}

impl ConversionLetter {
    fn of(letter: u8) -> Option<Self> {
        Some(match letter {
            b'd' | b'i' | b'u' => Self::Integer,
            b'f' | b'F' => Self::Fixed,
            b'e' => Self::Exponent { upper: false },
            b'E' => Self::Exponent { upper: true },
            b'g' => Self::General { upper: false },
            b'G' => Self::General { upper: true },
            _ => return None,
        })
    }
}

/// One conversion of a clipboard text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct Conversion {
    /// How many bytes of the text's runs come before it.
    at: usize,
    /// `-`: at the left of its width.
    left: bool,
    /// `+`: a positive value gets its sign.
    plus: bool,
    /// A space: a positive value gets a space where its sign would be, unless `+` says.
    space: bool,
    /// `#`: a float always has its point, and `%g` keeps its zeros.
    alternate: bool,
    /// `0`: filled with zeros after the sign.
    zeros: bool,
    width: usize,
    precision: Option<usize>,
    letter: ConversionLetter,
}

impl Conversion {
    /// A conversion with no flags, width or precision, writing `letter`.
    const fn plain(letter: ConversionLetter) -> Self {
        Self {
            at: 0,
            left: false,
            plus: false,
            space: false,
            alternate: false,
            zeros: false,
            width: 0,
            precision: None,
            letter,
        }
    }
}

/// How a float given to an integer conversion is written: in its own plain form, `%g` with
/// none of the conversion's flags, width or precision, as the documentation says of a value
/// whose type isn't its conversion's. Our own rule for the other way: an integer given to a
/// float conversion is written as that float, with the conversion's flags, width and
/// precision, so `%.2f` of 1 writes `1.00`.
const PLAIN_FLOAT: Conversion = Conversion::plain(ConversionLetter::General { upper: false });

/// What follows a percent sign: a conversion, a second percent sign, or no conversion.
enum PercentForm {
    Conversion(Conversion),
    /// `%%`, or a percent sign after flags, a width or a precision: one percent sign, as
    /// Ikemen-GO writes it.
    Percent,
    /// No conversion: the text ends, or an escape comes, before a conversion letter, or the
    /// letter is none it knows. Our own rule: the percent sign and what follows it are written as
    /// they stand, an escape read as one, and no value is taken.
    AsWritten,
}

/// A clipboard text, read once when its character loads.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ClipboardText {
    /// Its text without the conversions, escapes read: a percent sign for each `%%`, and both
    /// bytes of an escape it doesn't know.
    runs: Box<[u8]>,
    conversions: Box<[Conversion]>,
}

impl ClipboardText {
    /// Reads `written`, the value of `text` as written, quotes included. Says why it leaves the
    /// controller out, when it does.
    pub fn parse(written: &str) -> Result<Self, String> {
        let bytes = written.as_bytes();
        if bytes.first() != Some(&QUOTE) {
            return Err(format!("{written}: the text isn't between double quotes"));
        }
        let not_closed = || format!("{written}: the text has no closing double quote");
        let mut runs = Vec::new();
        let mut conversions = Vec::new();
        let mut index = 1;
        loop {
            match bytes.get(index).copied() {
                None => return Err(not_closed()),
                Some(QUOTE) => break,
                Some(PERCENT) => {
                    let (form, length) = read_percent(&bytes[index..]);
                    match form {
                        PercentForm::Percent | PercentForm::AsWritten => runs.push(PERCENT),
                        PercentForm::Conversion(conversion) => {
                            if conversions.len() == MOST_CLIPBOARD_VALUES {
                                return Err(format!("{written}: more than {MOST_CLIPBOARD_VALUES} values"));
                            }
                            conversions.push(Conversion {
                                at: runs.len(),
                                ..conversion
                            });
                        }
                    }
                    index += length;
                }
                Some(ESCAPE) => {
                    let next = bytes.get(index + 1).copied();
                    // Our own rule: a backslash right before the quote that ends the value is
                    // itself, and that quote closes the text.
                    let ends_the_value = next == Some(QUOTE) && index + 2 == bytes.len();
                    match next {
                        Some(b'n') => runs.push(LINE_BREAK),
                        Some(b't') => runs.push(TAB),
                        Some(escaped @ (QUOTE | ESCAPE)) if !ends_the_value => runs.push(escaped),
                        // Our own rule: an escape it doesn't know is written as it stands, both
                        // bytes, so whoever wrote it sees it on the clipboard.
                        Some(other) if !ends_the_value => runs.extend_from_slice(&[ESCAPE, other]),
                        _ => {
                            runs.push(ESCAPE);
                            index += 1;
                            continue;
                        }
                    }
                    index += 2;
                }
                Some(byte) => {
                    runs.push(byte);
                    index += 1;
                }
            }
        }
        // Our own rule: what follows the closing double quote is passed over, and the
        // character loads.
        Ok(Self {
            runs: runs.into_boxed_slice(),
            conversions: conversions.into_boxed_slice(),
        })
    }

    /// Reads the values as [`write`](Self::write) reads them, without writing the text: each,
    /// once, in order.
    pub fn read_values(&self, mut value_of: impl FnMut(usize) -> ClipboardValue) {
        for index in 0..self.conversions.len() {
            value_of(index);
        }
    }

    /// How many values it writes.
    pub fn value_count(&self) -> usize {
        self.conversions.len()
    }

    /// Writes the text, each byte to `push`, asking `value_of` for each conversion's value as it
    /// comes to it. All of it is written, and every value is asked for.
    pub fn write(&self, mut value_of: impl FnMut(usize) -> ClipboardValue, push: impl FnMut(u8)) {
        let mut output = Output { push };
        let mut written_up_to = 0;
        for (index, conversion) in self.conversions.iter().enumerate() {
            output.bytes(&self.runs[written_up_to..conversion.at]);
            written_up_to = conversion.at;
            write_value(conversion, value_of(index), &mut output);
        }
        output.bytes(&self.runs[written_up_to..]);
    }
}

/// Reads what starts with a percent sign, giving it and how many bytes it takes.
fn read_percent(bytes: &[u8]) -> (PercentForm, usize) {
    let mut conversion = Conversion::plain(ConversionLetter::Integer);
    // Past the percent sign.
    let mut index = 1;
    loop {
        match bytes.get(index).copied() {
            Some(b'-') => conversion.left = true,
            Some(b'+') => conversion.plus = true,
            Some(b' ') => conversion.space = true,
            Some(b'#') => conversion.alternate = true,
            Some(b'0') => conversion.zeros = true,
            _ => break,
        }
        index += 1;
    }
    let (width, length) = read_number(&bytes[index..]);
    conversion.width = width;
    index += length;
    if bytes.get(index) == Some(&PRECISION_MARK) {
        index += 1;
        let (precision, length) = read_number(&bytes[index..]);
        conversion.precision = Some(precision);
        index += length;
    }
    if matches!(bytes.get(index), Some(b'h' | b'l' | b'L')) {
        index += 1;
    }
    // Without a conversion only the percent sign is taken: what follows it is read as text.
    let as_written = (PercentForm::AsWritten, 1);
    let letter = match bytes.get(index).copied() {
        None | Some(QUOTE | ESCAPE) => return as_written,
        Some(PERCENT) => return (PercentForm::Percent, index + 1),
        Some(letter) => match ConversionLetter::of(letter) {
            Some(letter) => letter,
            None => return as_written,
        },
    };
    (PercentForm::Conversion(Conversion { letter, ..conversion }), index + 1)
}

/// The number the digits at the start of `bytes` write, up to [`WIDEST_FIELD`], and how many
/// digits there are.
fn read_number(bytes: &[u8]) -> (usize, usize) {
    let length = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let number = bytes[..length].iter().fold(0, |number: usize, digit| {
        (number * DECIMAL_BASE as usize + usize::from(digit - b'0')).min(WIDEST_FIELD)
    });
    (number, length)
}

/// Where a text is written.
struct Output<Push> {
    push: Push,
}

impl<Push: FnMut(u8)> Output<Push> {
    fn byte(&mut self, byte: u8) {
        (self.push)(byte);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.byte(*byte);
        }
    }

    fn repeat(&mut self, byte: u8, count: usize) {
        for _ in 0..count {
            self.byte(byte);
        }
    }

    /// `body`, `length` bytes long once `write_body` writes it, in the conversion's width.
    /// `sign` comes before any zeros that fill it.
    fn field(
        &mut self,
        conversion: &Conversion,
        sign: Option<u8>,
        length: usize,
        zeros: bool,
        body: impl FnOnce(&mut Self),
    ) {
        let length = length + usize::from(sign.is_some());
        let room = conversion.width.saturating_sub(length);
        if conversion.left {
            self.bytes(sign.as_slice());
            body(self);
            self.repeat(b' ', room);
        } else if zeros {
            self.bytes(sign.as_slice());
            self.repeat(b'0', room);
            body(self);
        } else {
            self.repeat(b' ', room);
            self.bytes(sign.as_slice());
            body(self);
        }
    }
}

/// The sign C writes before a value.
fn sign_of(conversion: &Conversion, negative: bool) -> Option<u8> {
    if negative {
        Some(b'-')
    } else if conversion.plus {
        Some(b'+')
    } else if conversion.space {
        Some(b' ')
    } else {
        None
    }
}

/// One value under its conversion: a bottom value writes [`BOTTOM`], whatever the conversion
/// says, and a value whose type isn't its conversion's is written as [`PLAIN_FLOAT`] says.
fn write_value<Push: FnMut(u8)>(conversion: &Conversion, value: ClipboardValue, output: &mut Output<Push>) {
    match (value, conversion.letter) {
        (ClipboardValue::Bottom, _) => output.bytes(BOTTOM),
        (ClipboardValue::Integer(value), ConversionLetter::Integer) => write_integer(conversion, value, output),
        (ClipboardValue::Integer(value), _) => write_float(conversion, f64::from(value), output),
        (ClipboardValue::Float(value), _) => write_float(conversion, f64::from(value), output),
    }
}

/// The decimal digits of `magnitude`, none for 0, written at the end of `room`.
fn decimal_digits(mut magnitude: u32, room: &mut [u8; MOST_INTEGER_DIGITS]) -> &[u8] {
    let mut count = 0;
    while magnitude > 0 {
        room[MOST_INTEGER_DIGITS - 1 - count] = b'0' + (magnitude % DECIMAL_BASE) as u8;
        magnitude /= DECIMAL_BASE;
        count += 1;
    }
    &room[MOST_INTEGER_DIGITS - count..]
}

/// `%d` and `%i` of an integer: its precision the fewest digits it writes, none for 0 at a
/// precision of 0. A precision leaves the width's zeros out, and `#` changes nothing.
fn write_integer<Push: FnMut(u8)>(conversion: &Conversion, value: i32, output: &mut Output<Push>) {
    let mut room = [0u8; MOST_INTEGER_DIGITS];
    let digits = decimal_digits(value.unsigned_abs(), &mut room);
    let precision = conversion.precision.unwrap_or(1);
    let leading_zeros = precision.saturating_sub(digits.len());
    let zeros = conversion.zeros && conversion.precision.is_none();
    output.field(
        conversion,
        sign_of(conversion, value < 0),
        leading_zeros + digits.len(),
        zeros,
        |output| {
            output.repeat(b'0', leading_zeros);
            output.bytes(digits);
        },
    );
}

/// The decimal digits of a float: it is `d.ddd… × 10^exponent`, the first digit not 0
/// unless it is 0.
#[derive(Clone, Copy)]
struct Digits {
    /// Each digit's value, 0 to 9.
    digits: [u8; EXACT_DIGITS],
    exponent: i32,
    zero: bool,
}

impl Digits {
    const ZERO: Self = Self {
        digits: [0; EXACT_DIGITS],
        exponent: 0,
        zero: true,
    };

    /// Every decimal digit of `magnitude`, which is 0 or more and a widened 32-bit float or
    /// integer, so that [`EXACT_DIGITS`] hold it exactly.
    fn of(magnitude: f64) -> Self {
        if magnitude == 0.0 {
            return Self::ZERO;
        }
        let mut text = StackText::<EXACT_TEXT_ROOM>::new();
        // Rust writes as many digits as asked, correctly rounded, so those of a value with no
        // more digits than that are exact. The room holds all of them.
        let _ = write!(text, "{:.*e}", EXACT_DIGITS - 1, magnitude);
        let written = text.as_bytes();
        let exponent_mark = written.iter().position(|byte| *byte == b'e').unwrap_or(written.len());
        let (mantissa, exponent) = written.split_at(exponent_mark);
        let mut digits = [0; EXACT_DIGITS];
        for (digit, written) in digits
            .iter_mut()
            .zip(mantissa.iter().filter(|byte| byte.is_ascii_digit()))
        {
            *digit = written - b'0';
        }
        Self {
            digits,
            exponent: read_exponent(exponent),
            zero: false,
        }
    }

    /// The same number kept to `significant` digits, rounded on all of its digits: up past
    /// half a unit of the last digit kept, down below it, and to an even last digit on a tie,
    /// as Ikemen-GO rounds. Kept to no digits, a number rounds to 0 or to a unit of the power
    /// above its first digit.
    fn rounded(&self, significant: i32) -> Self {
        let Ok(kept) = usize::try_from(significant) else {
            // Below a tenth of a unit of what is kept, so below half of one.
            return Self::ZERO;
        };
        if self.zero || kept >= EXACT_DIGITS {
            return *self;
        }
        let first_dropped = self.digits[kept];
        let more_after = self.digits[kept + 1..].iter().any(|digit| *digit != 0);
        // With nothing kept, the last digit kept is a 0, which is even.
        let last_kept_is_odd = kept > 0 && self.digits[kept - 1] % 2 == 1;
        let rounds_up = first_dropped > HALF_DIGIT || (first_dropped == HALF_DIGIT && (more_after || last_kept_is_odd));
        let mut rounded = *self;
        rounded.digits[kept..].fill(0);
        if !rounds_up {
            return if kept == 0 { Self::ZERO } else { rounded };
        }
        for digit in rounded.digits[..kept].iter_mut().rev() {
            if *digit < LARGEST_DIGIT {
                *digit += 1;
                return rounded;
            }
            *digit = 0;
        }
        // Every digit kept was a 9, or none was kept: a unit of the power above.
        rounded.digits[0] = 1;
        rounded.exponent += 1;
        rounded
    }

    /// The digit of the power of ten `power`.
    fn digit_at_power(&self, power: i32) -> u8 {
        if self.zero {
            return 0;
        }
        usize::try_from(self.exponent - power)
            .ok()
            .and_then(|index| self.digits.get(index).copied())
            .unwrap_or(0)
    }

    /// The exponent `%e` writes.
    fn written_exponent(&self) -> i32 {
        if self.zero {
            0
        } else {
            self.exponent
        }
    }
}

/// The exponent Rust writes after the `e` of its `e` form, which `written` starts with.
fn read_exponent(written: &[u8]) -> i32 {
    let digits = written.get(1..).unwrap_or_default();
    let (negative, digits) = match digits.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, digits),
    };
    let magnitude = digits
        .iter()
        .filter(|byte| byte.is_ascii_digit())
        .fold(0, |number: i32, digit| {
            number * DECIMAL_BASE as i32 + i32::from(digit - b'0')
        });
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// How a float is written once rounded.
#[derive(Clone, Copy)]
enum FloatForm {
    /// `ddd.ddd`, with `fraction` digits after the point.
    Fixed { fraction: usize },
    /// `d.ddd`, then `e` or `E`, the exponent's sign and its digits.
    Exponent { fraction: usize, upper: bool },
}

/// A float's digits as a conversion writes them, without its sign.
struct FloatBody {
    digits: Digits,
    form: FloatForm,
    point: bool,
}

impl FloatBody {
    fn integer_digits(&self) -> i32 {
        match self.form {
            FloatForm::Fixed { .. } if !self.digits.zero => self.digits.exponent.max(0) + 1,
            _ => 1,
        }
    }

    fn length(&self) -> usize {
        let fraction = match self.form {
            FloatForm::Fixed { fraction } => fraction,
            FloatForm::Exponent { fraction, .. } => fraction + 2 + exponent_length(self.digits.written_exponent()),
        };
        self.integer_digits() as usize + usize::from(self.point) + fraction
    }

    fn write<Push: FnMut(u8)>(&self, output: &mut Output<Push>) {
        let digit = |power: i32| b'0' + self.digits.digit_at_power(power);
        match self.form {
            FloatForm::Fixed { fraction } => {
                for power in (0..self.integer_digits()).rev() {
                    output.byte(digit(power));
                }
                if self.point {
                    output.byte(PRECISION_MARK);
                }
                for power in 1..=fraction as i32 {
                    output.byte(digit(-power));
                }
            }
            FloatForm::Exponent { fraction, upper } => {
                let exponent = self.digits.written_exponent();
                let top = if self.digits.zero { 0 } else { self.digits.exponent };
                output.byte(digit(top));
                if self.point {
                    output.byte(PRECISION_MARK);
                }
                for place in 1..=fraction as i32 {
                    output.byte(digit(top - place));
                }
                output.byte(if upper { b'E' } else { b'e' });
                output.byte(if exponent < 0 { b'-' } else { b'+' });
                write_exponent(exponent.unsigned_abs(), output);
            }
        }
    }
}

/// How many digits an exponent is written with: its own, and at least [`EXPONENT_DIGITS`].
fn exponent_length(exponent: i32) -> usize {
    let own = exponent
        .unsigned_abs()
        .checked_ilog10()
        .map_or(0, |power| power as usize + 1);
    own.max(EXPONENT_DIGITS)
}

fn write_exponent<Push: FnMut(u8)>(magnitude: u32, output: &mut Output<Push>) {
    let mut room = [0u8; MOST_INTEGER_DIGITS];
    let digits = decimal_digits(magnitude, &mut room);
    output.repeat(b'0', EXPONENT_DIGITS.saturating_sub(digits.len()));
    output.bytes(digits);
}

/// `%f`, `%e` and `%g` of `value`, a widened 32-bit float or integer. Under an integer
/// conversion it is written as [`PLAIN_FLOAT`] says.
fn write_float<Push: FnMut(u8)>(conversion: &Conversion, value: f64, output: &mut Output<Push>) {
    let conversion = if conversion.letter == ConversionLetter::Integer {
        &PLAIN_FLOAT
    } else {
        conversion
    };
    if !value.is_finite() {
        write_not_finite(conversion, value, output);
        return;
    }
    let exact = Digits::of(value.abs());
    let precision = conversion.precision.unwrap_or(DEFAULT_FLOAT_PRECISION);
    let point = precision > 0 || conversion.alternate;
    let body = match conversion.letter {
        ConversionLetter::General { upper } => general_body(conversion, &exact, precision, upper),
        ConversionLetter::Exponent { upper } => FloatBody {
            digits: exact.rounded(precision as i32 + 1),
            form: FloatForm::Exponent {
                fraction: precision,
                upper,
            },
            point,
        },
        // An integer letter has become PLAIN_FLOAT's above.
        ConversionLetter::Fixed | ConversionLetter::Integer => FloatBody {
            digits: exact.rounded(exact.exponent + 1 + precision as i32),
            form: FloatForm::Fixed { fraction: precision },
            point,
        },
    };
    output.field(
        conversion,
        sign_of(conversion, value.is_sign_negative()),
        body.length(),
        conversion.zeros,
        |output| body.write(output),
    );
}

/// `%g`: `%e` for an exponent below -4 or from its precision up, else `%f`, each with as many
/// significant digits as its precision, its trailing zeros left out unless `#` says.
fn general_body(conversion: &Conversion, exact: &Digits, precision: usize, upper: bool) -> FloatBody {
    let significant = precision.max(1);
    let digits = exact.rounded(significant as i32);
    let exponent = digits.written_exponent();
    let fixed = exponent >= LOWEST_GENERAL_FIXED_EXPONENT && exponent < significant as i32;
    let mut fraction = if fixed {
        (significant as i32 - 1 - exponent) as usize
    } else {
        significant - 1
    };
    if !conversion.alternate {
        let last_power = if fixed { 0 } else { exponent };
        while fraction > 0 && digits.digit_at_power(last_power - fraction as i32) == 0 {
            fraction -= 1;
        }
    }
    let form = if fixed {
        FloatForm::Fixed { fraction }
    } else {
        FloatForm::Exponent { fraction, upper }
    };
    FloatBody {
        digits,
        form,
        point: fraction > 0 || conversion.alternate,
    }
}

/// Infinity and what isn't a number, as Ikemen-GO writes them: `+Inf`, `-Inf` and `NaN`,
/// whatever the conversion's letter and precision, filled to its width with spaces only.
/// Infinity always has a sign, a space for `+` when the space flag asks and `+` doesn't; what
/// isn't a number has none unless `+` or the space flag asks.
fn write_not_finite<Push: FnMut(u8)>(conversion: &Conversion, value: f64, output: &mut Output<Push>) {
    let (body, sign) = if value.is_nan() {
        (NOT_A_NUMBER, sign_of(conversion, false))
    } else {
        let sign = sign_of(conversion, value < 0.0).unwrap_or(INFINITY_SIGN);
        (INFINITY, Some(sign))
    };
    output.field(conversion, sign, body.len(), false, |output| output.bytes(body));
}

/// Text written on the stack.
struct StackText<const ROOM: usize> {
    bytes: [u8; ROOM],
    length: usize,
}

impl<const ROOM: usize> StackText<ROOM> {
    fn new() -> Self {
        Self {
            bytes: [0; ROOM],
            length: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

impl<const ROOM: usize> std::fmt::Write for StackText<ROOM> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let end = self.length + text.len();
        if end > ROOM {
            return Err(std::fmt::Error);
        }
        self.bytes[self.length..end].copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `text` writes with `values`. A conversion `values` gives none for writes 0, as the
    /// fight gives a conversion that `params` doesn't.
    fn written(text: &str, values: &[ClipboardValue]) -> String {
        let text = ClipboardText::parse(text).unwrap();
        let mut bytes = Vec::new();
        text.write(
            |index| values.get(index).copied().unwrap_or(Integer(0)),
            |byte| bytes.push(byte),
        );
        String::from_utf8_lossy(&bytes).into_owned()
    }

    use ClipboardValue::{Bottom, Float, Integer};

    #[test]
    fn every_value_is_read_once_in_order_and_the_whole_text_is_written() {
        let text = ClipboardText::parse(r#""%999999d|%.999f|%e""#).unwrap();
        let mut asked = Vec::new();
        let mut bytes = Vec::new();
        text.write(
            |index| {
                asked.push(index);
                Integer(1)
            },
            |byte| bytes.push(byte),
        );
        assert_eq!(asked, [0, 1, 2]);
        let mut read = Vec::new();
        text.read_values(|index| {
            read.push(index);
            Integer(1)
        });
        assert_eq!(read, asked, "reading without writing reads the same values");
        let written = String::from_utf8(bytes).unwrap();
        let fields: Vec<&str> = written.split('|').collect();
        assert_eq!(fields[0].len(), WIDEST_FIELD, "a width past the widest is read as it");
        assert_eq!(fields[1], format!("1.{}", "0".repeat(WIDEST_FIELD)));
        assert_eq!(fields[2], "1.000000e+00");
        let long = format!("\"{}%d\"", "x".repeat(1000));
        assert_eq!(written_len(&long), 1001, "a long text is written whole");
    }

    fn written_len(text: &str) -> usize {
        written(text, &[Integer(7)]).len()
    }

    #[test]
    fn the_documentations_example_writes_what_it_shows() {
        assert_eq!(
            written(
                r#""The value of var(17) is %d, which is %f%% of 23.\n\t--Kiwi.""#,
                &[Integer(1), Float(1.0 / 0.230)]
            ),
            "The value of var(17) is 1, which is 4.347826% of 23.\n\t--Kiwi."
        );
    }

    #[test]
    fn values_are_written_as_printf_writes_them() {
        assert_eq!(
            written(r#""%f %e %g %E %G""#, &[Float(1.5); 5]),
            "1.500000 1.500000e+00 1.5 1.500000E+00 1.5"
        );
        // An integer under a float conversion is that float, with the conversion's options.
        assert_eq!(
            written(r#""%.2f|%+08.3f|%e""#, &[Integer(1), Integer(-3), Integer(100)]),
            "1.00|-003.000|1.000000e+02"
        );
        assert_eq!(
            written(r#""%d|%8.2f|%-5e|""#, &[Bottom; 3]),
            "(Undefined)|(Undefined)|(Undefined)|"
        );
        assert_eq!(
            written(
                r#""%f|%.2e|%G|""#,
                &[Float(f32::INFINITY), Float(f32::NEG_INFINITY), Float(f32::NAN)]
            ),
            "+Inf|-Inf|NaN|"
        );
        assert_eq!(
            written(
                r#""%+f|% f|% f|%6f|%-6f|%06f|""#,
                &[
                    Float(f32::NAN),
                    Float(f32::NAN),
                    Float(f32::INFINITY),
                    Float(f32::INFINITY),
                    Float(f32::NEG_INFINITY),
                    Float(f32::INFINITY)
                ]
            ),
            "+NaN| NaN| Inf|  +Inf|-Inf  |  +Inf|"
        );
    }

    #[test]
    fn floats_round_on_their_exact_digits_with_a_tie_to_the_even_digit() {
        assert_eq!(
            written(
                r#""%.2f|%.2f|%.0f|%.0f|%.0f|%.1e""#,
                &[
                    Float(0.125),
                    Float(0.375),
                    Float(0.5),
                    Float(1.5),
                    Float(2.5),
                    Float(1.25)
                ]
            ),
            "0.12|0.38|0|2|2|1.2e+00"
        );
        // 0.126 is a little above it as a float, and -0.01 keeps its sign at 0.
        assert_eq!(
            written(
                r#""%.2f|%.1f|%.3f|%.0e""#,
                &[Float(0.126), Float(-0.01), Float(9.9996), Float(9.5)]
            ),
            "0.13|-0.0|10.000|1e+01"
        );
    }

    #[test]
    fn integers_take_flags_width_and_precision() {
        assert_eq!(
            written(
                r#""%5d|%-5d|%+d|%.3d|%05d|%.0d|""#,
                &[
                    Integer(42),
                    Integer(42),
                    Integer(42),
                    Integer(7),
                    Integer(-42),
                    Integer(0)
                ]
            ),
            "   42|42   |+42|007|-0042||"
        );
        assert_eq!(
            written(r#""%#d %i""#, &[Integer(i32::MIN), Integer(-1)]),
            "-2147483648 -1"
        );
    }

    #[test]
    fn general_floats_choose_their_form_by_exponent() {
        assert_eq!(
            written(
                r#""%g|%g|%g|%g|%g|%g""#,
                &[
                    Float(0.0001),
                    Float(0.00001),
                    Float(123456.0),
                    Float(1234567.0),
                    Float(0.0),
                    Float(100.0)
                ]
            ),
            "0.0001|1e-05|123456|1.23457e+06|0|100"
        );
        assert_eq!(
            written(
                r#""%.0g|%.0g|%#g|%G|%#.3g|%.10g""#,
                &[Float(2.5), Float(3.5), Float(1.0), Float(1e-10), Float(0.0), Float(0.1)]
            ),
            "2|4|1.00000|1E-10|0.00|0.1000000015"
        );
    }

    #[test]
    fn a_float_given_to_an_integer_conversion_is_written_plainly() {
        assert_eq!(
            written(
                r#""%d|%+05i|%-8d|%.3d|""#,
                &[Float(2.5), Float(-1.25), Float(1234567.0), Float(0.1)]
            ),
            "2.5|-1.25|1.23457e+06|0.1|"
        );
    }

    #[test]
    fn conversions_without_params_write_zero() {
        assert_eq!(written(r#""%d %.2f %e %g""#, &[]), "0 0.00 0.000000e+00 0");
        assert_eq!(ClipboardText::parse(r#""%d %.2f %e %g""#).unwrap().value_count(), 4);
        assert_eq!(ClipboardText::parse(r#""none %%""#).unwrap().value_count(), 0);
    }

    #[test]
    fn a_text_that_doesnt_read_is_refused() {
        for refused in ["no quotes", r#""never closed"#, r#""%d %d %d %d %d %d %d""#] {
            assert!(ClipboardText::parse(refused).is_err(), "{refused}");
        }
        for read in [
            r#""""#,
            r#""%%""#,
            r#""%-+ #08.3f""#,
            r#""%0-5d""#,
            r#""% d""#,
            r#""%d %i %f %e %g %G""#,
            r#""%d" and more"#,
            r#""50%""#,
            r#""%s""#,
            r#""%D""#,
            r#""%lld""#,
            r#""%5.2q""#,
        ] {
            assert!(ClipboardText::parse(read).is_ok(), "{read}");
        }
    }

    /// A percent sign before a letter it doesn't know is written as it stands, with what follows
    /// it, and takes no value. Our own rule; Ikemen-GO refuses no letter either.
    #[test]
    fn a_conversion_letter_it_doesnt_know_is_written_as_it_stands() {
        for (text, shown) in [
            (r#""%s""#, "%s"),
            (r#""%D""#, "%D"),
            (r#""%lld""#, "%lld"),
            (r#""%5.2q""#, "%5.2q"),
            (r#""50% off""#, "50% off"),
            (r#""100%!""#, "100%!"),
        ] {
            assert_eq!(ClipboardText::parse(text).unwrap().value_count(), 0, "{text}");
            assert_eq!(written(text, &[]), shown, "{text}");
        }
        let text = r#""%s is %d, 50% off %f""#;
        assert_eq!(ClipboardText::parse(text).unwrap().value_count(), 2);
        assert_eq!(written(text, &[Integer(3), Float(0.5)]), "%s is 3, 50% off 0.500000");
    }

    #[test]
    fn flags_come_in_any_order_and_length_letters_change_nothing() {
        assert_eq!(
            written(
                r#""% d|% d|%+ d|%-05d|%+05d""#,
                &[Integer(5), Integer(-5), Integer(5), Integer(42), Integer(42)]
            ),
            " 5|-5|+5|42   |+0042"
        );
        assert_eq!(
            written(
                r#""%hd %lf %Lg %u""#,
                &[Integer(1), Float(0.5), Float(0.5), Integer(-2)]
            ),
            "1 0.500000 0.5 -2"
        );
    }

    #[test]
    fn escapes_it_doesnt_know_and_unfinished_conversions_are_written_as_they_stand() {
        assert_eq!(written(r#""a\tb\\c\"d\ne""#, &[]), "a\tb\\c\"d\ne");
        assert_eq!(written(r#""an \q escape, \%d""#, &[]), r"an \q escape, \%d");
        assert_eq!(ClipboardText::parse(r#""\%d""#).unwrap().value_count(), 0);
        assert_eq!(written(r#""ends in \""#, &[]), r"ends in \");
        assert_eq!(written(r#""%d" and more"#, &[Integer(3)]), "3");
        assert_eq!(written(r#""50%""#, &[]), "50%");
        assert_eq!(written(r#""%-5""#, &[]), "%-5");
        assert_eq!(written(r#""100%\n""#, &[]), "100%\n");
    }

    #[test]
    fn a_percent_sign_is_written_wherever_it_is() {
        assert_eq!(
            written(r#""%%|%d%%|%%%d|100%%|%5%""#, &[Integer(5), Integer(6)]),
            "%|5%|%6|100%|%"
        );
    }
}
