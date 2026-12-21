//! [`SelectStage`]: what the select screen reads from a stage's `.def` file.

use mugen_text::{TextFile, ValueSource};

/// One stage of the list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SelectStage {
    /// Its `.def` file, from the content folder.
    pub definition_path: String,
    /// The name the stage list shows: `[Info] displayname` when the key is there, even blank,
    /// else `name`, else the stage's path; without the quotes around it, what is between them
    /// taken as written, as Ikemen-GO reads it.
    pub name: String,
}

impl SelectStage {
    /// Reads a stage's `.def` in `language`: `[<language>.Info]` in place of `[Info]` where the
    /// file has it.
    pub fn from_text(definition_path: &str, text: &TextFile, language: &str) -> Self {
        let info = text.localized_section_or_empty("Info", language);
        let name = info
            .raw("displayname")
            .or_else(|| info.raw("name"))
            .unwrap_or(definition_path);
        Self {
            definition_path: definition_path.to_string(),
            name: name.to_string(),
        }
    }
}
