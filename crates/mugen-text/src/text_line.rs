//! The lines of a section and the `key = value` entries among them.

use std::borrow::Cow;

use crate::read_escapes;

/// Where a line came from, for error messages.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SourceLocation {
    /// 1-based line number.
    pub line: u32,
}

/// One line of a section, with its comment removed and its spaces trimmed.
#[derive(Clone, PartialEq, Debug)]
pub struct TextLine {
    pub text: String,
    pub location: SourceLocation,
}

impl TextLine {
    /// Splits a `key = value` line at its first `=`. A line without `=`, or with nothing before
    /// it, is no entry. The key is the first word before the `=`, so `two words = 5` is the key
    /// `two`, except that a key a parenthesis follows keeps all of it, so `var (19) = 0` names
    /// a variable as `var(19) = 0` does. The value is trimmed and has surrounding double quotes
    /// removed. Follows Ikemen-GO's reading of characters' states; its reading of other files
    /// also takes a line with no `=`, as a key with an empty value.
    pub fn entry(&self) -> Option<TextEntry<'_>> {
        let (before_equals, value) = self.text.split_once('=')?;
        let key = key_of(before_equals);
        if key.is_empty() {
            return None;
        }
        let value = value.trim();
        let unquoted = unquote(value);
        Some(TextEntry {
            key,
            value: unquoted,
            quoted: unquoted.len() != value.len(),
        })
    }
}

/// A `key = value` line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextEntry<'a> {
    pub key: &'a str,
    pub value: &'a str,
    /// Whether the value was written between double quotes.
    pub quoted: bool,
}

impl<'a> TextEntry<'a> {
    /// The value as a string: when written between double quotes, its escapes
    /// are read (see [`read_escapes`]). Unquoted values are taken as written.
    pub fn string(&self) -> Cow<'a, str> {
        if self.quoted {
            read_escapes(self.value)
        } else {
            Cow::Borrowed(self.value)
        }
    }
}

/// The key written before an entry's `=`: its first word, unless a parenthesis follows that
/// word, as in `var (19)`, where it is all the text.
fn key_of(before_equals: &str) -> &str {
    let written = before_equals.trim();
    match written.find([' ', '\t']) {
        Some(end) if !written[end..].trim_start().starts_with('(') => &written[..end],
        _ => written,
    }
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> TextLine {
        TextLine {
            text: text.to_string(),
            location: SourceLocation::default(),
        }
    }

    fn string(text: &str) -> String {
        line(text).entry().unwrap().string().into_owned()
    }

    /// The key and value of a line, when it is an entry.
    fn split(text: &str) -> Option<(String, String)> {
        let line = line(text);
        let entry = line.entry()?;
        Some((entry.key.to_string(), entry.value.to_string()))
    }

    fn pair(key: &str, value: &str) -> Option<(String, String)> {
        Some((key.to_string(), value.to_string()))
    }

    #[test]
    fn keys_end_at_the_first_word_before_the_equals_sign() {
        assert_eq!(split("key = value"), pair("key", "value"));
        assert_eq!(split("key=value"), pair("key", "value"));
        assert_eq!(split("key\t=  a = b "), pair("key", "a = b"), "the first `=` splits");
        assert_eq!(split("two words = value"), pair("two", "value"));
        assert_eq!(
            split("var (19) = 0"),
            pair("var (19)", "0"),
            "a parenthesis keeps it all"
        );
        assert_eq!(split("fvar(var(0)) = 1"), pair("fvar(var(0))", "1"));
        assert_eq!(split("key ="), pair("key", ""));
        assert_eq!(split("key value"), None, "no `=`, no entry");
        assert_eq!(split("Loopstart"), None);
        assert_eq!(split("= value"), None, "no key, no entry");
    }

    #[test]
    fn quoted_strings_read_their_escapes() {
        assert_eq!(string(r#"text = "One\n \nTwo\t\"3\"\\""#), "One\n \nTwo\t\"3\"\\");
        assert_eq!(
            string(r#"text = "C:\data\fight.def \q""#),
            r#"C:\data\fight.def \q"#,
            "an escape it doesn't know keeps its backslash"
        );
        assert_eq!(
            string(r#"text = One\nTwo"#),
            r#"One\nTwo"#,
            "unquoted text is as written"
        );
    }
}
