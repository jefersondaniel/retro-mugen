//! [`read_escapes`]: what a quoted value says once its escapes are read, and
//! [`read_written_line_breaks`]: a text with only its written line breaks read.

use std::borrow::Cow;

/// What starts an escape.
const BACKSLASH: char = '\\';
/// A line break as a value writes it: a backslash and an `n`.
const WRITTEN_LINE_BREAK: &str = "\\n";
/// What breaks a text into lines.
const LINE_BREAK: &str = "\n";

/// `inner`, the text between a quoted value's quotes, with its escapes read.
///
/// Only a value written between quotes has its escapes read: an unquoted one is taken as written.
pub fn read_escapes(inner: &str) -> Cow<'_, str> {
    if !inner.contains(BACKSLASH) {
        return Cow::Borrowed(inner);
    }
    let mut read = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != BACKSLASH {
            read.push(character);
            continue;
        }
        match characters.clone().next().and_then(escaped) {
            Some(meant) => {
                read.push(meant);
                characters.next();
            }
            None => read.push(BACKSLASH),
        }
    }
    Cow::Owned(read)
}

/// `text` with each written line break, a backslash and an `n`, turned into a line break, and
/// everything else as written: for a value whose other escapes aren't read but which can still
/// break its lines.
pub fn read_written_line_breaks(text: &str) -> Cow<'_, str> {
    if text.contains(WRITTEN_LINE_BREAK) {
        Cow::Owned(text.replace(WRITTEN_LINE_BREAK, LINE_BREAK))
    } else {
        Cow::Borrowed(text)
    }
}

/// The character the escape a backslash and `letter` make stands for, if it is one.
fn escaped(letter: char) -> Option<char> {
    match letter {
        'n' => Some('\n'),
        't' => Some('\t'),
        BACKSLASH => Some(BACKSLASH),
        '"' => Some('"'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_escape_it_knows() {
        assert_eq!(read_escapes(r"One\nTwo"), "One\nTwo");
        assert_eq!(read_escapes(r"A\tB"), "A\tB");
        assert_eq!(read_escapes(r"back\\slash"), "back\\slash");
        assert_eq!(read_escapes(r#"say \"hi\""#), "say \"hi\"");
        assert_eq!(
            read_escapes(r"\\n"),
            "\\n",
            "an escaped backslash doesn't start another escape"
        );
    }

    #[test]
    fn keeps_an_escape_it_doesnt_know_as_written() {
        assert_eq!(read_escapes(r"C:\data\x"), r"C:\data\x");
        assert_eq!(read_escapes(r"100\%"), r"100\%");
    }

    #[test]
    fn a_backslash_at_the_end_stays() {
        assert_eq!(read_escapes(r"end\"), r"end\");
        assert_eq!(read_escapes(r"\"), r"\");
    }

    #[test]
    fn reads_only_written_line_breaks() {
        assert_eq!(read_written_line_breaks(r"A\nB\tC\\"), "A\nB\\tC\\\\");
        assert!(matches!(read_written_line_breaks(r"A\tB"), Cow::Borrowed(r"A\tB")));
    }

    #[test]
    fn text_without_a_backslash_is_borrowed() {
        assert!(matches!(read_escapes("Match %i"), Cow::Borrowed("Match %i")));
    }
}
