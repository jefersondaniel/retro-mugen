//! [`ValueSource`]: the typed reading shared by sections and key groups, so
//! file readers say what they want ("the sprite file, if any", "the start
//! position, else the origin") instead of how to dig it out of the text.

use crate::{FromValue, ValueError, ValueList};

/// Something that holds `key = value` entries. Keys are matched without
/// regard to case, and the first entry with a key wins.
///
/// Only [`raw`](Self::raw) and [`missing`](Self::missing) are required; every
/// reading method is built on them.
pub trait ValueSource {
    /// The value of the first entry named `key`, as written (trimmed, quotes
    /// removed).
    fn raw(&self, key: &str) -> Option<&str>;

    /// The error for a required `key` that is missing or unreadable.
    fn missing(&self, key: &str) -> ValueError;

    fn has(&self, key: &str) -> bool {
        self.raw(key).is_some()
    }

    /// The value as text, absent when the key is missing or blank. Used for
    /// names and file paths, where `spr =` means "no file".
    fn text(&self, key: &str) -> Option<&str> {
        self.raw(key).map(str::trim).filter(|value| !value.is_empty())
    }

    /// The value read as `T`, leniently (see [`FromValue`]). Absent when the
    /// key is missing or `T` can't be read from it.
    fn get<T: FromValue>(&self, key: &str) -> Option<T> {
        self.raw(key).and_then(T::from_value)
    }

    /// The value read as `T`, or `default` when the key is missing. Parts
    /// missing from a present value (`start = 10` has no y) are taken from
    /// `default`.
    fn get_or<T: FromValue>(&self, key: &str, default: T) -> T {
        match self.raw(key) {
            Some(value) => T::from_value_or(value, default),
            None => default,
        }
    }

    fn get_or_default<T: FromValue + Default>(&self, key: &str) -> T {
        self.get_or(key, T::default())
    }

    /// The value read as `T`, or an error naming the key and its section.
    fn get_or_fail<T: FromValue>(&self, key: &str) -> Result<T, ValueError> {
        self.get(key).ok_or_else(|| self.missing(key))
    }

    /// The comma-separated items of the value.
    fn list(&self, key: &str) -> Option<ValueList<'_>> {
        self.raw(key).map(ValueList::new)
    }

    /// The value as an integer, absent when it holds no number: `volume =`
    /// stays absent so the caller's default applies. `get::<i32>` reads a blank value as absent
    /// too, but reads a value with no number in it, such as `loud`, as 0, where this reads it as
    /// absent.
    fn integer(&self, key: &str) -> Option<i32> {
        self.list(key).and_then(|list| list.integer(0))
    }

    /// The value as a decimal number, absent when it holds no number.
    fn float(&self, key: &str) -> Option<f32> {
        self.list(key).and_then(|list| list.float(0))
    }
}
