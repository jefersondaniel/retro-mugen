//! The INI-like text format of M.U.G.E.N files (`.def`, `.cfg`, `.air`,
//! `.cns`).
//!
//! - `[Section]` headers and keys are matched without regard to case.
//! - `;` starts a comment that runs to the end of the line.
//! - `key = value` lines are entries. Other lines (such as animation
//!   elements in `.air` files) are kept as plain lines.
//! - Values are read leniently: `10abc` reads as `10`, and missing list items read
//!   as absent.
//! - A single number or switch written with an empty value (`volume =`) reads as absent, so
//!   `get_or` keeps the caller's default as it does for a key that isn't written. One written
//!   with no number in it (`volume = loud`) reads as 0. Both follow Ikemen-GO.
//!
//! File readers find sections through [`TextFile`] (`section_or_empty`,
//! `sections_named`, `numbered_sections`) and read entries through
//! [`ValueSource`] (`text`, `get`, `get_or`, `get_or_fail`…), which both
//! sections and [`KeyGroup`]s implement. Types read themselves from a value
//! by implementing [`FromValue`] next to their definition.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod escapes;
mod key_group;
mod text_file;
mod text_line;
mod text_section;
pub mod value;
mod value_error;
mod value_source;

pub use escapes::{read_escapes, read_written_line_breaks};
pub use key_group::KeyGroup;
pub use text_file::{NumberedSection, TextFile, NO_LANGUAGE};
pub use text_line::{SourceLocation, TextEntry, TextLine};
pub use text_section::{starts_with_ignore_case, strip_prefix_ignore_case, TextSection};
pub use value::{FromValue, ValueList};
pub use value_error::ValueError;
pub use value_source::ValueSource;
