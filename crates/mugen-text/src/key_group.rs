//! [`KeyGroup`]: the keys of a section that share a prefix, such as
//! `layer0.anim`, `layer0.offset` and `layer0.starttime`.

use std::borrow::Cow;

use crate::{strip_prefix_ignore_case, TextEntry, TextSection, ValueError, ValueSource};

/// The entries `<prefix>.<key>` of a section, read by `<key>` alone. Keys
/// are compared in place, so no key text is built per lookup.
#[derive(Clone, Copy, Debug)]
pub struct KeyGroup<'a> {
    section: &'a TextSection,
    prefix: &'a str,
}

impl<'a> KeyGroup<'a> {
    pub(crate) fn new(section: &'a TextSection, prefix: &'a str) -> Self {
        Self { section, prefix }
    }

    /// The first entry `<prefix>.<key>`.
    pub fn entry(&self, key: &str) -> Option<TextEntry<'a>> {
        self.section.entries().find(|entry| self.is_member(entry.key, key))
    }

    /// The value of `<prefix>.<key>` as a string, with the escapes of a quoted value read (see
    /// [`TextEntry::string`]). Absent when the key is missing.
    pub fn string(&self, key: &str) -> Option<Cow<'a, str>> {
        self.entry(key).map(|entry| entry.string())
    }

    fn is_member(&self, full_key: &str, key: &str) -> bool {
        strip_prefix_ignore_case(full_key, self.prefix)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|rest| rest.eq_ignore_ascii_case(key))
    }
}

impl ValueSource for KeyGroup<'_> {
    fn raw(&self, key: &str) -> Option<&str> {
        self.entry(key).map(|entry| entry.value)
    }

    fn missing(&self, key: &str) -> ValueError {
        self.section.missing(&format!("{}.{key}", self.prefix))
    }
}
