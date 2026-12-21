//! [`LogLine`]: one line of a play log, written field by field.

use std::fmt::{Display, Write};

/// One line of a play log: a JSON object on a line of its own, written into a text that has
/// the room for it, so that nothing is allocated. Its first field is `"t"`, the kind of line.
pub(crate) struct LogLine<'a> {
    text: &'a mut String,
}

impl<'a> LogLine<'a> {
    /// Starts a line of `kind` at the end of `text`.
    pub fn begin(text: &'a mut String, kind: &str) -> Self {
        let _ = write!(text, "{{\"t\":\"{kind}\"");
        Self { text }
    }

    /// A number, or anything else written as it stands.
    pub fn number(self, key: &str, value: impl Display) -> Self {
        let _ = write!(self.text, ",\"{key}\":{value}");
        self
    }

    pub fn flag(self, key: &str, value: bool) -> Self {
        self.number(key, value)
    }

    /// A number when there is one, else `null`.
    pub fn number_if_any(self, key: &str, value: Option<impl Display>) -> Self {
        match value {
            Some(value) => self.number(key, value),
            None => self.number(key, "null"),
        }
    }

    /// A text, with what JSON can't hold as it stands written its way.
    pub fn text(self, key: &str, value: &str) -> Self {
        self.text_within(key, value, usize::MAX)
    }

    /// A text someone else wrote, such as a name in a character's files: as much of it as
    /// takes `most_bytes` in the log at most, so that a line has a longest length whatever
    /// the files hold.
    pub fn text_within(self, key: &str, value: &str, most_bytes: usize) -> Self {
        let _ = write!(self.text, ",\"{key}\":\"");
        write_escaped(self.text, value, most_bytes);
        self.text.push('"');
        self
    }

    /// Something written as it shows, such as a digest in hexadecimal, as a text. For what
    /// shows no quote and no backslash.
    pub fn shown(self, key: &str, value: impl Display) -> Self {
        let _ = write!(self.text, ",\"{key}\":\"{value}\"");
        self
    }

    /// Something a `Debug` names in letters and digits, such as a variant, as a text.
    pub fn name(self, key: &str, value: impl std::fmt::Debug) -> Self {
        let _ = write!(self.text, ",\"{key}\":\"{value:?}\"");
        self
    }

    /// A list of things a `Debug` names in letters and digits, each as a text.
    pub fn names(self, key: &str, values: impl IntoIterator<Item = impl std::fmt::Debug>) -> Self {
        let _ = write!(self.text, ",\"{key}\":[");
        for (index, value) in values.into_iter().enumerate() {
            if index > 0 {
                self.text.push(',');
            }
            let _ = write!(self.text, "\"{value:?}\"");
        }
        self.text.push(']');
        self
    }

    /// A list of numbers.
    pub fn numbers(self, key: &str, values: impl IntoIterator<Item = impl Display>) -> Self {
        let _ = write!(self.text, ",\"{key}\":");
        write_numbers(self.text, values);
        self
    }

    /// A list of lists of numbers.
    pub fn rows<Row, Value>(self, key: &str, rows: impl IntoIterator<Item = Row>) -> Self
    where
        Row: IntoIterator<Item = Value>,
        Value: Display,
    {
        let _ = write!(self.text, ",\"{key}\":[");
        for (index, row) in rows.into_iter().enumerate() {
            if index > 0 {
                self.text.push(',');
            }
            write_numbers(self.text, row);
        }
        self.text.push(']');
        self
    }

    /// Ends the line.
    pub fn end(self) {
        self.text.push_str("}\n");
    }
}

fn write_numbers(text: &mut String, values: impl IntoIterator<Item = impl Display>) {
    text.push('[');
    for (index, value) in values.into_iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        let _ = write!(text, "{value}");
    }
    text.push(']');
}

/// How many bytes a character that can't be shown takes written as its code: `\u0000`.
const CODE_BYTES: usize = 6;
/// How many a quote or a backslash takes behind its backslash.
const BEHIND_A_BACKSLASH_BYTES: usize = 2;

/// `value` as the inside of a JSON text: a quote and a backslash behind a backslash, and what
/// can't be shown as its code. Stops before the character that would take it past
/// `most_bytes` written.
fn write_escaped(text: &mut String, value: &str, most_bytes: usize) {
    let mut written = 0usize;
    for character in value.chars() {
        let takes = match character {
            '"' | '\\' => BEHIND_A_BACKSLASH_BYTES,
            control if control.is_control() => CODE_BYTES,
            other => other.len_utf8(),
        };
        if takes > most_bytes - written {
            return;
        }
        written += takes;
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            control if control.is_control() => {
                let _ = write!(text, "\\u{:04x}", control as u32);
            }
            other => text.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_one_json_object_on_a_line_of_its_own() {
        let mut text = String::new();
        LogLine::begin(&mut text, "life")
            .number("tick", 120)
            .flag("low", true)
            .number_if_any("winner", None::<usize>)
            .number_if_any("side", Some(1))
            .numbers("wins", [2, 0])
            .rows("seen", [[1, 2], [3, 4]])
            .end();
        assert_eq!(
            text,
            "{\"t\":\"life\",\"tick\":120,\"low\":true,\"winner\":null,\"side\":1,\"wins\":[2,0],\"seen\":[[1,2],[3,4]]}\n"
        );
    }

    #[test]
    fn a_name_someone_wrote_is_kept_whatever_it_holds() {
        let mut text = String::new();
        LogLine::begin(&mut text, "player")
            .text("name", "Kung \"Fu\" Man\\\n")
            .end();
        assert_eq!(text, "{\"t\":\"player\",\"name\":\"Kung \\\"Fu\\\" Man\\\\\\u000a\"}\n");
    }

    #[test]
    fn a_name_longer_than_its_room_is_cut_between_characters() {
        let mut text = String::new();
        LogLine::begin(&mut text, "player")
            .text_within("name", "ab\"cdé\nfgh", 8)
            .text_within("author", &"x".repeat(300_000), 5)
            .text_within("none", "é", 1)
            .end();
        // a, b, the quote behind its backslash, c, d and the two bytes of é are 8; the line
        // feed's code would be 6 more.
        assert_eq!(
            text,
            "{\"t\":\"player\",\"name\":\"ab\\\"cdé\",\"author\":\"xxxxx\",\"none\":\"\"}\n"
        );
    }

    #[test]
    fn a_variant_is_named_as_it_is_written() {
        #[derive(Debug)]
        enum End {
            TimeOver,
        }
        let mut text = String::new();
        LogLine::begin(&mut text, "round_end").name("end", End::TimeOver).end();
        assert_eq!(text, "{\"t\":\"round_end\",\"end\":\"TimeOver\"}\n");
        let mut text = String::new();
        LogLine::begin(&mut text, "match")
            .names("ends", [End::TimeOver, End::TimeOver])
            .names("none", [End::TimeOver; 0])
            .end();
        assert_eq!(
            text,
            "{\"t\":\"match\",\"ends\":[\"TimeOver\",\"TimeOver\"],\"none\":[]}\n"
        );
    }
}
