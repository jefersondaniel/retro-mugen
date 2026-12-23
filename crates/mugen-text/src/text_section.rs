//! A `[Section]` of a text file. Its entries are read through
//! [`ValueSource`]; this file adds what is specific to sections: their
//! name and the groups of keys that share a prefix.

use crate::{KeyGroup, SourceLocation, TextEntry, TextLine, ValueError, ValueSource};

/// A `[Section]` and the lines under it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextSection {
    pub(crate) name: String,
    pub(crate) location: SourceLocation,
    pub(crate) lines: Vec<TextLine>,
}

/// The section returned for a missing one: it has no entries, so every
/// reading gives its default. Static, so asking for it allocates nothing.
pub(crate) static EMPTY_SECTION: TextSection = TextSection {
    name: String::new(),
    location: SourceLocation { line: 0 },
    lines: Vec::new(),
};

impl TextSection {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn location(&self) -> SourceLocation {
        self.location
    }

    /// Whether the section name is `name`, ignoring case and the spaces around `name`. Spaces
    /// inside the file's brackets count: `[ Title Info ]` isn't `Title Info`.
    pub fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name.trim())
    }

    /// The rest of the name after the word `base`, trimmed: `"3"` for
    /// `[Scene 3]` and `""` for `[Scene]`. Absent when the name doesn't start
    /// with that word: `[SceneDef]` is not a `Scene` section.
    pub fn name_after(&self, base: &str) -> Option<&str> {
        let rest = strip_prefix_ignore_case(&self.name, base.trim())?;
        if rest.is_empty() {
            Some(rest)
        } else if rest.starts_with(char::is_whitespace) {
            Some(rest.trim())
        } else {
            None
        }
    }

    /// Every non-empty line, in file order.
    pub fn lines(&self) -> &[TextLine] {
        &self.lines
    }

    /// Every `key = value` entry, in file order.
    pub fn entries(&self) -> impl Iterator<Item = TextEntry<'_>> {
        self.lines.iter().filter_map(TextLine::entry)
    }

    /// A text such as `[Info] displayname`: the value as [`string`](Self::string) reads it,
    /// absent when the key is missing or the text blank, as [`ValueSource::text`] is.
    pub fn unescaped_text(&self, key: &str) -> Option<std::borrow::Cow<'_, str>> {
        self.string(key).filter(|text| !text.trim().is_empty())
    }

    /// The value of `key` as a string, with the escapes of a quoted value read
    /// (see [`TextEntry::string`]). Absent when the key is missing.
    pub fn string(&self, key: &str) -> Option<std::borrow::Cow<'_, str>> {
        self.entries()
            .find(|entry| entry.key.eq_ignore_ascii_case(key))
            .map(|entry| entry.string())
    }

    /// The entries `<prefix>.<key>`, read by `<key>`: `layer0.anim` is
    /// `section.key_group("layer0").get("anim")`.
    pub fn key_group<'a>(&'a self, prefix: &'a str) -> KeyGroup<'a> {
        KeyGroup::new(self, prefix)
    }
}

impl ValueSource for TextSection {
    fn raw(&self, key: &str) -> Option<&str> {
        self.entries()
            .find(|entry| entry.key.eq_ignore_ascii_case(key))
            .map(|entry| entry.value)
    }

    fn missing(&self, key: &str) -> ValueError {
        ValueError {
            section: self.name.clone(),
            key: key.to_string(),
            location: self.location,
        }
    }
}

pub fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    strip_prefix_ignore_case(text, prefix).is_some()
}

/// `text` without `prefix`, compared ignoring ASCII case.
pub fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let matches = text.len() >= prefix.len()
        && text.is_char_boundary(prefix.len())
        && text[..prefix.len()].eq_ignore_ascii_case(prefix);
    matches.then(|| &text[prefix.len()..])
}
