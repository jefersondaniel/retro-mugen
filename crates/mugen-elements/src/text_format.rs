//! [`TextFormat`]: an element's text with values written into it: a match number, a count of
//! rounds or hits, or a winner's name, written into a motif's or fight screen's text.
//!
//! These texts take their values through `%` conversions, each an integer or a text, written as
//! the `printf` notation writes them. Follows Ikemen-GO where it writes them otherwise: `u` is
//! signed, octal and hexadecimal write a negative number with a minus sign and a positive one
//! with the sign `+` or a space asks for, a text's width and precision count letters rather than
//! bytes, a length letter changes nothing, flags a conversion doesn't use are ignored, and a
//! conversion that can't be written, or has no value of its kind, doesn't end the text: it is
//! written as it stands.

/// The widest a value is written, and the most bytes or digits a precision keeps. Our own safety
/// bound against malformed files: a width or precision written with a run of digits would
/// otherwise have every redraw fill that much memory. A kilobyte is far past any field a screen
/// can show, and small enough to write each frame.
pub const WIDEST_FIELD: usize = 1024;

/// The most conversions a format keeps: our own bound against malformed files, far past any text
/// a person writes. A conversion past it is written as it stands, as one without a value is.
pub const MOST_FORMAT_VALUES: usize = 2048;

/// What a percent sign starts, and the sign written for `%%`.
const PERCENT: char = '%';
/// What starts a precision.
const PRECISION_MARK: char = '.';
/// The most digits an integer is written with: a `u32`'s largest, in octal.
const MOST_INTEGER_DIGITS: usize = 11;
const DECIMAL_BASE: u32 = 10;
const OCTAL_BASE: u32 = 8;
const HEXADECIMAL_BASE: u32 = 16;
/// What a hexadecimal number written with `#` starts with, by the case of its letters.
const LOWER_HEXADECIMAL_PREFIX: &str = "0x";
const UPPER_HEXADECIMAL_PREFIX: &str = "0X";
/// What a precision of a conversion that doesn't write one is, for an integer: at least one digit.
const DEFAULT_INTEGER_PRECISION: usize = 1;
/// A letter of this byte ends the text where it is written, as it ends a C string.
const TEXT_END_BYTE: u8 = 0;
/// The highest byte a letter is written as: the fonts draw ASCII only. Our own rule: a letter past
/// it ends the text, as one that ends a C string does.
const HIGHEST_LETTER_BYTE: u8 = 127;
/// The length letters a conversion may give before its letter, which change nothing. Follows
/// Ikemen-GO, which takes out one of them.
const LENGTH_LETTERS: [char; 3] = ['h', 'l', 'L'];

/// A value written into a text in place of a conversion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatValue<'a> {
    /// An integer.
    Integer(i32),
    /// A text.
    Text(&'a str),
}

/// How an integer conversion writes its digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Digits {
    Decimal,
    Octal,
    LowerHexadecimal,
    UpperHexadecimal,
}

impl Digits {
    fn base(self) -> u32 {
        match self {
            Digits::Decimal => DECIMAL_BASE,
            Digits::Octal => OCTAL_BASE,
            Digits::LowerHexadecimal | Digits::UpperHexadecimal => HEXADECIMAL_BASE,
        }
    }

    /// The letter of `digit`, below the base.
    fn letter(self, digit: u32) -> u8 {
        let letter = char::from_digit(digit, self.base()).unwrap_or('0');
        match self {
            Digits::UpperHexadecimal => letter.to_ascii_uppercase() as u8,
            _ => letter as u8,
        }
    }
}

/// What a conversion writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ConversionKind {
    /// An integer in `Digits`, a minus sign before a negative one, and before a positive one
    /// what `+` or a space asks for, in every base.
    Integer(Digits),
    /// An integer written as a letter.
    Letter,
    /// A text.
    Text,
}

impl ConversionKind {
    /// The conversion `letter` names: `d`, `i` and `u` a decimal integer, `o` an octal one, `x`
    /// and `X` a hexadecimal one in small or capital letters, `c` a letter and `s` a text. Follows
    /// Ikemen-GO, which writes `i` and `u` as `d`. `None` for any other letter.
    fn from_letter(letter: char) -> Option<Self> {
        match letter {
            'd' | 'i' | 'u' => Some(Self::Integer(Digits::Decimal)),
            'o' => Some(Self::Integer(Digits::Octal)),
            'x' => Some(Self::Integer(Digits::LowerHexadecimal)),
            'X' => Some(Self::Integer(Digits::UpperHexadecimal)),
            'c' => Some(Self::Letter),
            's' => Some(Self::Text),
            _ => None,
        }
    }

    fn takes_integer(self) -> bool {
        self != Self::Text
    }
}

/// The flags after a percent sign, in any order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Flags {
    /// `-`: the value at the left of its width, spaces after it.
    left: bool,
    /// `+`: a positive signed number written with its sign.
    sign: bool,
    /// A space: a positive signed number written with a space where its sign would be.
    space: bool,
    /// `#`: the alternate form.
    alternate: bool,
    /// `0`: an integer's width filled with zeros.
    zeros: bool,
}

impl Flags {
    /// Reads the flags that come next.
    fn read(characters: &mut FormatCharacters) -> Self {
        let mut flags = Self::default();
        while let Some(flag) = characters.peek() {
            match flag {
                '-' => flags.left = true,
                '+' => flags.sign = true,
                ' ' => flags.space = true,
                '#' => flags.alternate = true,
                '0' => flags.zeros = true,
                _ => break,
            }
            characters.next();
        }
        flags
    }
}

/// A percent sign and what follows it, up to its letter. Follows Ikemen-GO in writing every
/// combination of flags, width and precision: one a conversion doesn't use is ignored, as `#`, `0`
/// and a precision are for a letter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Conversion {
    kind: ConversionKind,
    flags: Flags,
    /// The fewest letters written, filled from the left, or the right with `-`.
    width: usize,
    /// For an integer, the fewest digits; for a text, the most letters.
    precision: Option<usize>,
}

/// A piece of a format: text written as it is, or a value.
#[derive(Clone, PartialEq, Eq, Debug)]
enum FormatPiece {
    Literal(String),
    /// What takes the next value: a conversion, `None` for one whose letter names none, and the
    /// format's text of it, from its percent sign to its letter, written in its place when it
    /// has no value of its kind.
    Value {
        conversion: Option<Conversion>,
        as_written: String,
    },
}

/// What a percent sign and the letters after it are.
enum Form {
    /// `%%`: a percent sign.
    Percent,
    /// A conversion, `None` for a letter that names none.
    Conversion(Option<Conversion>),
    /// A percent sign the format ends after, before any letter.
    Unfinished,
}

/// A form read after a percent sign, and how many bytes of the format it takes.
struct ReadForm {
    form: Form,
    length: usize,
}

/// The characters of a format being read, a letter at a time.
struct FormatCharacters<'a> {
    rest: &'a str,
}

impl FormatCharacters<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.rest = &self.rest[character.len_utf8()..];
        Some(character)
    }
}

/// A text read once as what it writes, and written again for each value without allocating
/// beyond the room of the text it is written into.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextFormat {
    pieces: Vec<FormatPiece>,
}

impl TextFormat {
    /// Reads `format`. `%%` writes a percent sign. A conversion whose letter names none (a width
    /// or a precision given as a value, `*`, among them) still takes a value, as Ikemen-GO's
    /// formatting does, and is written as it stands; so is a percent sign the format ends after,
    /// which takes none.
    pub fn parse(format: &str) -> Self {
        let mut pieces = Vec::new();
        let mut literal = String::new();
        let mut conversions = 0;
        let mut rest = format;
        while let Some(percent) = rest.find(PERCENT) {
            literal.push_str(&rest[..percent]);
            let after = &rest[percent + PERCENT.len_utf8()..];
            let ReadForm { form, length } = read_form(after);
            let as_written = &rest[percent..percent + PERCENT.len_utf8() + length];
            match form {
                Form::Percent => literal.push(PERCENT),
                Form::Unfinished => literal.push_str(as_written),
                Form::Conversion(_) if conversions >= MOST_FORMAT_VALUES => literal.push_str(as_written),
                Form::Conversion(conversion) => {
                    if !literal.is_empty() {
                        pieces.push(FormatPiece::Literal(std::mem::take(&mut literal)));
                    }
                    pieces.push(FormatPiece::Value {
                        conversion,
                        as_written: as_written.to_string(),
                    });
                    conversions += 1;
                }
            }
            rest = &after[length..];
        }
        literal.push_str(rest);
        if !literal.is_empty() {
            pieces.push(FormatPiece::Literal(literal));
        }
        Self { pieces }
    }

    /// Writes the text with `values` into `written`, which it clears first. Each conversion takes
    /// the next value, and values past the last are left out. A conversion with no value, or a
    /// value of the other kind, is written as it stands, and the text goes on.
    pub fn write_into(&self, values: &[FormatValue], written: &mut String) {
        written.clear();
        let mut values = values.iter();
        for piece in &self.pieces {
            match piece {
                FormatPiece::Literal(literal) => written.push_str(literal),
                FormatPiece::Value { conversion, as_written } => match (conversion, values.next()) {
                    (Some(conversion), Some(&FormatValue::Integer(value))) => match conversion.kind {
                        ConversionKind::Integer(digits) => write_integer(conversion, digits, value, written),
                        ConversionKind::Letter => {
                            if !write_letter(conversion, value, written) {
                                return;
                            }
                        }
                        ConversionKind::Text => written.push_str(as_written),
                    },
                    (Some(conversion), Some(&FormatValue::Text(value))) if !conversion.kind.takes_integer() => {
                        write_text(conversion, value, written)
                    }
                    _ => written.push_str(as_written),
                },
            }
        }
    }

    /// Whether it never writes anything, whatever its values.
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The text written with `values`, for a text written once.
    pub fn written(&self, values: &[FormatValue]) -> String {
        let mut written = String::new();
        self.write_into(values, &mut written);
        written
    }
}

/// Writes `character` `count` times.
fn push_repeated(written: &mut String, character: char, count: usize) {
    written.extend(std::iter::repeat_n(character, count));
}

/// Writes `body`, `length` letters long, in a field `width` letters wide: spaces before it, or
/// after it when `left`.
fn push_field(written: &mut String, width: usize, length: usize, left: bool, body: impl FnOnce(&mut String)) {
    let fill = width.saturating_sub(length);
    let before = if left { 0 } else { fill };
    push_repeated(written, ' ', before);
    body(written);
    push_repeated(written, ' ', fill - before);
}

/// Reads what follows a percent sign, the format's text `after` it: its flags, a width, a
/// precision (a mark with no digits being 0), one length letter, which changes nothing, and its
/// letter. Follows Ikemen-GO.
fn read_form(after: &str) -> ReadForm {
    let mut characters = FormatCharacters { rest: after };
    let flags = Flags::read(&mut characters);
    let width = read_number(&mut characters).unwrap_or(0);
    let precision = (characters.peek() == Some(PRECISION_MARK)).then(|| {
        characters.next();
        read_number(&mut characters).unwrap_or(0)
    });
    if characters.peek().is_some_and(|letter| LENGTH_LETTERS.contains(&letter)) {
        characters.next();
    }
    let form = match characters.next() {
        None => Form::Unfinished,
        Some(PERCENT) => Form::Percent,
        Some(letter) => Form::Conversion(ConversionKind::from_letter(letter).map(|kind| Conversion {
            kind,
            flags,
            width,
            precision,
        })),
    };
    ReadForm {
        form,
        length: after.len() - characters.rest.len(),
    }
}

/// The digits that come next, as a number no larger than [`WIDEST_FIELD`]. `None` without one.
fn read_number(characters: &mut FormatCharacters) -> Option<usize> {
    let mut number: Option<usize> = None;
    while let Some(digit) = characters.peek().and_then(|character| character.to_digit(DECIMAL_BASE)) {
        characters.next();
        let read = number.unwrap_or(0).saturating_mul(DECIMAL_BASE as usize) + digit as usize;
        number = Some(read.min(WIDEST_FIELD));
    }
    number
}

/// `value`'s digits as `digits` writes them, at the end of `room`: at least one, `0` for 0.
fn digits_of(value: u32, digits: Digits, room: &mut [u8; MOST_INTEGER_DIGITS]) -> &[u8] {
    let base = digits.base();
    let mut left = value;
    let mut start = MOST_INTEGER_DIGITS;
    loop {
        start -= 1;
        room[start] = digits.letter(left % base);
        left /= base;
        if left == 0 {
            return &room[start..];
        }
    }
}

/// Writes `value` as an integer conversion writes it, in `digits`. Follows Ikemen-GO: a negative
/// number has a minus sign in every base, and `+`, or else a space, writes a positive number's
/// sign in every base too, so `%+x` of 255 is `+ff` and the stray `% o` of "100% off" writes a
/// space before its octal digits. As the notation writes it otherwise: a precision is the fewest
/// digits, none for 0 with a precision of 0; `#` starts an octal number with a 0 and a
/// hexadecimal one other than 0 with `0x` or `0X`; `0` fills the width with zeros after the sign
/// and the `0x`, unless there is a precision or `-`.
fn write_integer(conversion: &Conversion, digits: Digits, value: i32, written: &mut String) {
    let flags = conversion.flags;
    let magnitude = value.unsigned_abs();
    let sign = if value < 0 {
        "-"
    } else if flags.sign {
        "+"
    } else if flags.space {
        " "
    } else {
        ""
    };
    let mut room = [0u8; MOST_INTEGER_DIGITS];
    let precision = conversion.precision.unwrap_or(DEFAULT_INTEGER_PRECISION);
    let written_digits = if magnitude == 0 && precision == 0 {
        &[][..]
    } else {
        digits_of(magnitude, digits, &mut room)
    };
    let prefix = match digits {
        Digits::LowerHexadecimal if flags.alternate && magnitude != 0 => LOWER_HEXADECIMAL_PREFIX,
        Digits::UpperHexadecimal if flags.alternate && magnitude != 0 => UPPER_HEXADECIMAL_PREFIX,
        _ => "",
    };
    let mut zeros = precision.saturating_sub(written_digits.len());
    if digits == Digits::Octal && flags.alternate && zeros == 0 && written_digits.first() != Some(&b'0') {
        zeros = 1;
    }
    if flags.zeros && !flags.left && conversion.precision.is_none() {
        let length = sign.len() + prefix.len() + zeros + written_digits.len();
        zeros += conversion.width.saturating_sub(length);
    }
    let length = sign.len() + prefix.len() + zeros + written_digits.len();
    // Digits are ASCII letters.
    let written_digits = std::str::from_utf8(written_digits).unwrap_or_default();
    push_field(written, conversion.width, length, flags.left, |written| {
        written.push_str(sign);
        written.push_str(prefix);
        push_repeated(written, '0', zeros);
        written.push_str(written_digits);
    });
}

/// Writes the letter of `value`, in its width: its lowest byte, as the notation writes it. A byte
/// of 0, or one past ASCII, ends the text there, the spaces before it in a field already written.
/// False when the text ends.
fn write_letter(conversion: &Conversion, value: i32, written: &mut String) -> bool {
    let [byte, ..] = value.to_le_bytes();
    let letter = char::from(byte);
    let (width, left) = (conversion.width, conversion.flags.left);
    if byte == TEXT_END_BYTE || byte > HIGHEST_LETTER_BYTE {
        if !left {
            push_repeated(written, ' ', width.saturating_sub(letter.len_utf8()));
        }
        return false;
    }
    push_field(written, width, letter.len_utf8(), left, |written| written.push(letter));
    true
}

/// Writes `text`, cut by the conversion's precision and filled to its width with spaces before,
/// or after with `-`. Follows Ikemen-GO, whose formatting counts both in letters, not bytes: a
/// precision keeps that many letters whole, and a name with accented letters takes as much of the
/// width as its letters.
fn write_text(conversion: &Conversion, text: &str, written: &mut String) {
    let kept = match conversion.precision {
        Some(letters) => &text[..byte_index_after_letters(text, letters)],
        None => text,
    };
    let length = kept.chars().count();
    push_field(written, conversion.width, length, conversion.flags.left, |written| {
        written.push_str(kept)
    });
}

/// Where `text`'s first `letters` letters end, in bytes: its end when it has no more.
fn byte_index_after_letters(text: &str, letters: usize) -> usize {
    text.char_indices().nth(letters).map_or(text.len(), |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEVEN: [FormatValue; 1] = [FormatValue::Integer(7)];

    fn written(format: &str, values: &[FormatValue]) -> String {
        TextFormat::parse(format).written(values)
    }

    #[test]
    fn integers_take_a_width_zeros_and_a_precision() {
        assert_eq!(written("Round %02d", &SEVEN), "Round 07");
        assert_eq!(written("Won %d", &SEVEN), "Won 7");
        assert_eq!(written("Match %i", &SEVEN), "Match 7");
        assert_eq!(written("[%3d]", &SEVEN), "[  7]");
        assert_eq!(written("[%.3d]", &SEVEN), "[007]");
        assert_eq!(
            written("[%05.3d]", &SEVEN),
            "[  007]",
            "a precision turns the zeros off"
        );
        assert_eq!(
            written("[%04d]", &[FormatValue::Integer(-7)]),
            "[-007]",
            "zeros after the sign"
        );
        assert_eq!(written("[%3d]", &[FormatValue::Integer(-7)]), "[ -7]");
        assert_eq!(written("[%.0d]", &[FormatValue::Integer(0)]), "[]", "0 with no digits");
        assert_eq!(written("%d", &[FormatValue::Integer(i32::MIN)]), "-2147483648");
        assert_eq!(
            written("%2d", &[FormatValue::Integer(123)]),
            "123",
            "a width only fills"
        );
    }

    #[test]
    fn texts_take_a_width_and_a_precision() {
        let player = [FormatValue::Text("Player")];
        assert_eq!(written("%.3s wins!", &player), "Pla wins!");
        assert_eq!(written("%s Wins", &player), "Player Wins");
        assert_eq!(written("[%8s]", &player), "[  Player]");
        assert_eq!(
            written("[%.9s]", &player),
            "[Player]",
            "a precision past the end keeps it all"
        );
        // Width and precision count letters, an accented one written in two bytes or not.
        let accented = [FormatValue::Text("Zoé!")];
        assert_eq!(written("%.3s", &accented), "Zoé", "the é kept whole");
        assert_eq!(written("%.2s", &accented), "Zo");
        assert_eq!(
            written("[%5s]", &accented),
            "[ Zoé!]",
            "four letters in a field of five"
        );
        assert_eq!(written("[%-6.3s]", &accented), "[Zoé   ]");
        let leading = [FormatValue::Text("Éva")];
        assert_eq!(written("%.1s", &leading), "É");
        assert_eq!(written("[%4s]", &leading), "[ Éva]");
        assert_eq!(written("[%.2s]", &[FormatValue::Text("ééé")]), "[éé]");
        assert_eq!(
            written("[%3s]", &[FormatValue::Text("ééé")]),
            "[ééé]",
            "no room to fill"
        );
        let names = [FormatValue::Text("A"), FormatValue::Text("B")];
        assert_eq!(written("%s and %s Win", &names), "A and B Win");
    }

    #[test]
    fn a_doubled_percent_writes_one_and_takes_no_value() {
        assert_eq!(written("Won %%i", &SEVEN), "Won %i");
        assert_eq!(written("100%%", &SEVEN), "100%");
        assert_eq!(written("%d%% done", &[FormatValue::Integer(50)]), "50% done");
        assert_eq!(written("%%%d", &SEVEN), "%7");
    }

    #[test]
    fn a_text_without_conversions_is_written_as_it_is() {
        assert_eq!(written("COMBO", &SEVEN), "COMBO");
        assert_eq!(written("", &SEVEN), "");
        assert_eq!(written("No number", &[]), "No number");
    }

    #[test]
    fn what_cant_be_written_is_written_as_it_stands_and_the_text_goes_on() {
        assert_eq!(written("Round %i!", &[]), "Round %i!", "no value");
        assert_eq!(written("%s Wins", &SEVEN), "%s Wins", "a value of the other kind");
        assert_eq!(
            written("%i and %s Win", &[FormatValue::Text("A")]),
            "%i and %s Win",
            "each takes the next value, of its kind or not"
        );
        assert_eq!(
            written(
                "%d, %d",
                &[
                    FormatValue::Integer(1),
                    FormatValue::Integer(2),
                    FormatValue::Integer(3)
                ]
            ),
            "1, 2",
            "values past the last are left out"
        );
        assert_eq!(written("100%", &SEVEN), "100%", "a percent sign at the end");
        assert_eq!(written("50%5", &SEVEN), "50%5");
        assert_eq!(written("[%5]", &SEVEN), "[%5]", "a letter that names no conversion");
        assert_eq!(
            written("%! %d", &SEVEN),
            "%! %d",
            "a conversion that names none takes a value too"
        );
        assert_eq!(written("%*d", &SEVEN), "%*d", "a width given as a value");
        assert_eq!(written("%.*d", &SEVEN), "%.*d");
        assert_eq!(written("%5%", &SEVEN), "%", "a percent sign, whatever comes between");
    }

    #[test]
    fn a_format_keeps_its_conversions_up_to_the_most() {
        let format = "%d".repeat(MOST_FORMAT_VALUES + 1);
        let values = vec![FormatValue::Integer(1); MOST_FORMAT_VALUES + 1];
        let text = written(&format, &values);
        assert_eq!(text, format!("{}%d", "1".repeat(MOST_FORMAT_VALUES)));
    }

    #[test]
    fn integers_take_every_flag_the_notation_defines_for_them() {
        let minus_seven = [FormatValue::Integer(-7)];
        assert_eq!(written("[%-4d]", &SEVEN), "[7   ]", "- writes it at the left");
        assert_eq!(written("[%-04d]", &SEVEN), "[7   ]", "- turns the zeros off");
        assert_eq!(written("[%+d]", &SEVEN), "[+7]");
        assert_eq!(written("[%+d]", &minus_seven), "[-7]");
        assert_eq!(written("[% d]", &SEVEN), "[ 7]");
        assert_eq!(written("[% +d]", &SEVEN), "[+7]", "+ wins over a space");
        assert_eq!(written("[%+05d]", &SEVEN), "[+0007]");
        assert_eq!(written("[%- 4i]", &SEVEN), "[ 7  ]");
        assert_eq!(
            written("[%+.0d]", &[FormatValue::Integer(0)]),
            "[+]",
            "a sign and no digits"
        );
        // The `% o` of "100% off" is a conversion with a space flag: a space, then the octal
        // digits, then "ff".
        assert_eq!(written("100% off", &SEVEN), "100 7ff");
        assert_eq!(written("100% off", &[FormatValue::Integer(8)]), "100 10ff");
    }

    #[test]
    fn integers_are_written_with_a_minus_sign_in_every_base() {
        let integer = |value: i32| [FormatValue::Integer(value)];
        assert_eq!(written("%u", &integer(-7)), "-7", "u is signed");
        assert_eq!(written("%+u", &SEVEN), "+7");
        assert_eq!(written("%o", &integer(-8)), "-10");
        assert_eq!(
            written("%x %X", &[FormatValue::Integer(-255), FormatValue::Integer(-255)]),
            "-ff -FF"
        );
        assert_eq!(written("%x", &integer(i32::MIN)), "-80000000");
        assert_eq!(written("%o", &integer(i32::MIN)), "-20000000000");
        assert_eq!(written("%#x", &integer(-255)), "-0xff", "the sign before the 0x");
        assert_eq!(written("[%08x]", &integer(-255)), "[-00000ff]");
        assert_eq!(written("[%#06X]", &integer(255)), "[0X00FF]", "zeros after the 0X");
        assert_eq!(written("[%.4x]", &integer(255)), "[00ff]");
        // `+` and a space write a positive number's sign in every base.
        assert_eq!(written("%+x", &integer(255)), "+ff");
        assert_eq!(written("%+X", &integer(255)), "+FF");
        assert_eq!(written("% x", &integer(255)), " ff");
        assert_eq!(written("% o", &integer(8)), " 10");
        assert_eq!(written("%+o", &integer(8)), "+10");
        assert_eq!(written("%+#x", &integer(255)), "+0xff", "the sign before the 0x");
        assert_eq!(written("[%+06x]", &integer(255)), "[+000ff]");
        assert_eq!(written("%+o", &integer(-8)), "-10", "a negative one keeps its minus");
        assert_eq!(written("% x", &integer(0)), " 0");
    }

    #[test]
    fn the_alternate_form_starts_octal_with_0_and_hexadecimal_with_0x() {
        let integer = |value: i32| [FormatValue::Integer(value)];
        assert_eq!(written("%#o", &integer(8)), "010");
        assert_eq!(written("%#o", &integer(0)), "0", "already starting with 0");
        assert_eq!(written("[%#.0o]", &integer(0)), "[0]");
        assert_eq!(written("%#x", &integer(255)), "0xff");
        assert_eq!(written("%#x", &integer(0)), "0", "no 0x for 0");
        assert_eq!(written("%#d", &SEVEN), "7", "ignored for a decimal number");
    }

    #[test]
    fn a_length_letter_changes_nothing() {
        let integer = |value: i32| [FormatValue::Integer(value)];
        assert_eq!(written("%hd", &integer(70_000)), "70000", "not narrowed");
        assert_eq!(written("%ld", &integer(-7)), "-7");
        assert_eq!(written("%Lx", &integer(255)), "ff");
        assert_eq!(written("%hs", &[FormatValue::Text("A")]), "A");
        assert_eq!(written("%lld", &SEVEN), "%lld", "one length letter only");
    }

    #[test]
    fn a_letter_is_written_from_its_byte() {
        let integer = |value: i32| [FormatValue::Integer(value)];
        assert_eq!(written("%c", &integer(65)), "A");
        assert_eq!(written("%c", &integer(65 + 256)), "A", "its lowest byte");
        assert_eq!(written("%c", &integer(65 - 256)), "A");
        assert_eq!(written("[%3c]", &integer(66)), "[  B]");
        assert_eq!(written("[%-3c]", &integer(66)), "[B  ]");
        assert_eq!(written("[%03.5c]", &integer(66)), "[  B]", "no zeros, no precision");
        assert_eq!(written("ab%c cd", &integer(0)), "ab", "byte 0 ends the text");
        assert_eq!(written("[%3c]", &integer(0)), "[  ", "the spaces before it show");
        assert_eq!(written("[%-3c]", &integer(200)), "[", "a byte past ASCII ends it too");
        assert_eq!(written("%c", &integer(127)), "\u{7f}");
    }

    #[test]
    fn a_text_can_be_written_at_the_left_of_its_width() {
        let player = [FormatValue::Text("Player")];
        assert_eq!(written("[%-8s]", &player), "[Player  ]");
        assert_eq!(written("[%-8.3s]", &player), "[Pla     ]");
        assert_eq!(
            written("[%+s % s]", &[player[0], player[0]]),
            "[Player Player]",
            "no sign"
        );
    }

    #[test]
    fn widths_and_precisions_stop_at_the_widest_field() {
        assert_eq!(written("%999999999999d", &SEVEN).len(), WIDEST_FIELD);
        assert_eq!(written("%.99999d", &SEVEN).len(), WIDEST_FIELD);
    }

    #[test]
    fn writing_again_clears_what_was_written() {
        let format = TextFormat::parse("%i COMBO");
        let mut text = String::from("left over");
        format.write_into(&[FormatValue::Integer(12)], &mut text);
        assert_eq!(text, "12 COMBO");
        format.write_into(&[FormatValue::Integer(3)], &mut text);
        assert_eq!(text, "3 COMBO");
    }
}
