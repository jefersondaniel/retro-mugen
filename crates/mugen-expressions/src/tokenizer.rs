//! [`Tokenizer`]: reads an expression's text piece by piece, as the tree builder asks.
//!
//! It works on demand because the irregular triggers read their own text in their own way
//! (`AnimElem = 3, >= 2`, `Const(size.height)`), which no fixed list of tokens can cover.

use crate::{BinaryOperator, ExpressionError};

/// A number as written: a `.` makes it a float.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Number {
    Int(i32),
    Float(f32),
}

/// An operator between two values, or `:=`, which isn't one of [`BinaryOperator`]s.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Infix {
    Binary(BinaryOperator),
    Assign,
}

pub struct Tokenizer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pub position: usize,
}

impl<'a> Tokenizer<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            position: 0,
        }
    }

    pub fn error(&self, message: impl Into<String>) -> ExpressionError {
        ExpressionError {
            message: message.into(),
            position: self.position,
        }
    }

    pub fn skip_spaces(&mut self) {
        while self.bytes.get(self.position).is_some_and(u8::is_ascii_whitespace) {
            self.position += 1;
        }
    }

    /// The next byte after any spaces, or none at the end.
    pub fn peek(&mut self) -> Option<u8> {
        self.skip_spaces();
        self.bytes.get(self.position).copied()
    }

    pub fn peek_second(&self) -> Option<u8> {
        self.bytes.get(self.position + 1).copied()
    }

    /// Takes `byte` if it comes next.
    pub fn accept(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, byte: u8) -> Result<(), ExpressionError> {
        if self.accept(byte) {
            Ok(())
        } else {
            Err(self.error(format!("expected '{}'", byte as char)))
        }
    }

    pub fn at_end(&mut self) -> bool {
        self.peek().is_none()
    }

    /// Letters, digits and `_`, in lower case when asked. Empty when there are none.
    pub fn read_word(&mut self) -> &'a str {
        self.skip_spaces();
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        {
            self.position += 1;
        }
        &self.text[start..self.position]
    }

    /// What isn't a space or `)`, for the keys `Const(...)` and its family read.
    pub fn read_key(&mut self) -> &'a str {
        self.skip_spaces();
        let start = self.position;
        while self
            .bytes
            .get(self.position)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b')')
        {
            self.position += 1;
        }
        &self.text[start..self.position]
    }

    /// Text up to the closing `"`, with no escapes. The opening one must come next.
    pub fn read_string(&mut self) -> Result<&'a str, ExpressionError> {
        self.expect(b'"')?;
        let start = self.position;
        while let Some(byte) = self.bytes.get(self.position) {
            if *byte == b'"' {
                let text = &self.text[start..self.position];
                self.position += 1;
                return Ok(text);
            }
            self.position += 1;
        }
        Err(self.error("unterminated string"))
    }

    /// Moves past the next `=`, skipping whatever is before it, which is how the operator of an
    /// old-style trigger is read: `AnimElem >= 5` means `AnimElem = 5`. Answers
    /// whether a `!` came right before it: one apart from its `=` is passed over. Follows Ikemen-GO.
    pub fn skip_to_equals(&mut self) -> Result<bool, ExpressionError> {
        while let Some(byte) = self.bytes.get(self.position) {
            if *byte == b'=' {
                let negated = self.position > 0 && self.bytes[self.position - 1] == b'!';
                self.position += 1;
                return Ok(negated);
            }
            self.position += 1;
        }
        Err(self.error("expected '='"))
    }

    /// Digits with no sign, for what old-style triggers take.
    pub fn read_digits(&mut self) -> Result<i32, ExpressionError> {
        self.skip_spaces();
        let start = self.position;
        while self.bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        if start == self.position {
            return Err(self.error("expected a number"));
        }
        Ok(clamped_int(&self.text[start..self.position]))
    }

    /// An int with one `-` before it at most, as an old-style trigger's second part is read once
    /// the operator and what may follow it are past. Follows Ikemen-GO: another sign is an error.
    pub fn read_int_after_one_minus(&mut self) -> Result<i32, ExpressionError> {
        let negative = self.accept(b'-');
        self.read_int_of_sign(negative)
    }

    /// An int for a bound of an old-style trigger's interval. Signs can come before it, `+` or
    /// `-`, and any `-` makes it negative: `[ +1,+3 ]` reads as `[1,3]`.
    pub fn read_signed_int(&mut self) -> Result<i32, ExpressionError> {
        let mut negative = false;
        while let Some(sign @ (b'+' | b'-')) = self.peek() {
            negative |= sign == b'-';
            self.position += 1;
        }
        self.read_int_of_sign(negative)
    }

    /// Digits, with their sign already read.
    fn read_int_of_sign(&mut self, negative: bool) -> Result<i32, ExpressionError> {
        self.skip_spaces();
        let digits = self.position;
        while self.bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        if digits == self.position {
            return Err(self.error("expected a number"));
        }
        let digits = &self.text[digits..self.position];
        Ok(if negative {
            clamped_int(&format!("-{digits}"))
        } else {
            clamped_int(digits)
        })
    }

    /// Moves to the next byte `stops` accepts, past whatever comes before it, as the number after
    /// an old-style trigger's operator is read: `= || 4` is `= 4`.
    /// Without one, it stays where it was and says so.
    pub fn skip_until(&mut self, stops: impl Fn(u8) -> bool) -> bool {
        match self.bytes[self.position..].iter().position(|byte| stops(*byte)) {
            Some(offset) => {
                self.position += offset;
                true
            }
            None => false,
        }
    }

    /// A number, if one starts here. `negative` is for a `-` already taken. Anything stuck
    /// to it (`5abc`, `1.5.5`, `1e3`) is an error.
    pub fn read_number(&mut self, negative: bool) -> Result<Number, ExpressionError> {
        let start = self.position;
        while self.bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        let number = if self.bytes.get(self.position) == Some(&b'.') {
            self.position += 1;
            while self.bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
                self.position += 1;
            }
            self.skip_exponent();
            let mut value = self.text[start..self.position].parse::<f64>().unwrap_or(0.0);
            if negative {
                value = -value;
            }
            Number::Float(value as f32)
        } else {
            let digits = &self.text[start..self.position];
            Number::Int(if negative {
                clamped_int(&format!("-{digits}"))
            } else {
                clamped_int(digits)
            })
        };
        if self
            .bytes
            .get(self.position)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'.')
        {
            return Err(self.error("a malformed number"));
        }
        Ok(number)
    }

    fn skip_exponent(&mut self) {
        if !matches!(self.bytes.get(self.position), Some(b'e' | b'E')) {
            return;
        }
        let mut next = self.position + 1;
        if matches!(self.bytes.get(next), Some(b'+' | b'-')) {
            next += 1;
        }
        if self.bytes.get(next).is_some_and(u8::is_ascii_digit) {
            while self.bytes.get(next).is_some_and(u8::is_ascii_digit) {
                next += 1;
            }
            self.position = next;
        }
    }

    /// The operator between two values that comes next, without taking it. Its length
    /// comes with it.
    pub fn peek_infix(&mut self) -> Option<InfixAt> {
        use BinaryOperator as Binary;
        let first = self.peek()?;
        let second = self.peek_second();
        let (infix, length) = match (first, second) {
            (b'*', Some(b'*')) => (Infix::Binary(Binary::Power), 2),
            (b'*', _) => (Infix::Binary(Binary::Multiply), 1),
            (b'/', _) => (Infix::Binary(Binary::Divide), 1),
            (b'%', _) => (Infix::Binary(Binary::Modulo), 1),
            (b'+', _) => (Infix::Binary(Binary::Add), 1),
            (b'-', _) => (Infix::Binary(Binary::Subtract), 1),
            (b'>', Some(b'=')) => (Infix::Binary(Binary::GreaterOrEqual), 2),
            (b'>', _) => (Infix::Binary(Binary::Greater), 1),
            (b'<', Some(b'=')) => (Infix::Binary(Binary::LessOrEqual), 2),
            (b'<', _) => (Infix::Binary(Binary::Less), 1),
            (b'=', _) => (Infix::Binary(Binary::Equal), 1),
            (b'!', Some(b'=')) => (Infix::Binary(Binary::NotEqual), 2),
            (b':', Some(b'=')) => (Infix::Assign, 2),
            (b'&', Some(b'&')) => (Infix::Binary(Binary::LogicalAnd), 2),
            (b'&', _) => (Infix::Binary(Binary::BitAnd), 1),
            (b'^', Some(b'^')) => (Infix::Binary(Binary::LogicalXor), 2),
            (b'^', _) => (Infix::Binary(Binary::BitXor), 1),
            (b'|', Some(b'|')) => (Infix::Binary(Binary::LogicalOr), 2),
            (b'|', _) => (Infix::Binary(Binary::BitOr), 1),
            _ => return None,
        };
        Some(InfixAt { infix, length })
    }
}

/// An operator that comes next, with how much text it takes.
#[derive(Clone, Copy)]
pub struct InfixAt {
    pub infix: Infix,
    pub length: usize,
}

/// A whole number that doesn't fit gives the nearest one that does.
fn clamped_int(digits: &str) -> i32 {
    match digits.parse::<i64>() {
        Ok(value) => value.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        Err(_) if digits.starts_with('-') => i32::MIN,
        Err(_) => i32::MAX,
    }
}
