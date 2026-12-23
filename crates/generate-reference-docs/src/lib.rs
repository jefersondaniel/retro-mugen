//! Writes the documentation site's state controller and trigger pages from the code.
//!
//! The text of each page is the `# Reference` section of the doc comment on the code that
//! implements the controller or trigger, mostly a variant of `ControllerKind` or `Trigger`, so a
//! change to a controller and to its page are made in the same place. docs/REFERENCE-COMMENTS.md
//! gives the format. Names the engine accepts without a section yet are listed in this crate's
//! `not-documented/` files; the tests keep those lists and the code in step.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod accepted_names;
mod badge;
mod catalog;
mod documented_items;
mod mdx;
mod pages;
mod reference_section;
mod repository;

pub use accepted_names::names_matched_in;
pub use badge::{Origin, Support};
pub use catalog::{AcceptedKey, Catalog, DocumentedKey, DocumentedName, ItemGroup, KeyGroup};
pub use documented_items::{documentation, documented_items, DocumentedItem};
pub use pages::{reference_pages, write_pages, Page, STATE_CONTROLLER_FOLDER, TRIGGER_FOLDER};
pub use reference_section::{
    reference_blocks, KeyTableRow, ReferenceBlock, ReferenceSection, SectionPart, DIFFERS_HEADING, KEY_TABLE_COLUMNS,
    REFERENCE_HEADING,
};
pub use repository::{source_link, Repository};
