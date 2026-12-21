//! The file references a game makes: what they are ([`Reference`]), where each is searched for
//! ([`SearchRule`]), how its path is written and spelled again ([`WrittenForm`]), the readers
//! that find them in each kind of file ([`FileKind`]), and the [`ReferenceInventory`] that
//! follows a game's files from `data/mugen.cfg`.

mod character_references;
mod configuration_references;
mod fight_screen_references;
mod file_kind;
mod font_references;
mod motif_references;
mod reference;
mod reference_inventory;
mod reference_list;
mod search_rule;
mod select_list_references;
mod source_text;
mod stage_references;
mod storyboard_references;
mod written_form;

pub use file_kind::FileKind;
pub use reference::{ByteSpan, Necessity, Reference, ReferenceKind, ReferencePlace};
pub use reference_inventory::{reached, ReferenceInventory};
pub use reference_list::ReferenceList;
pub use search_rule::{SearchFolders, SearchRule};
pub use source_text::{entry_line, sections_in_every_language, SourceText};
pub use written_form::{MusicBase, WrittenForm};
