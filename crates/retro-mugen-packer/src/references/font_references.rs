//! The file an FNT v2 font's `.def` names in `[Def] file`: its sprites or its TrueType file,
//! beside the `.def`. An FNT v1 `.fnt` names nothing.

use mugen_fonts::FontFile;

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::sections_in_every_language;
use crate::references::{ReferenceKind, ReferenceList, SearchRule};

pub struct FontReferences;

impl ReferenceReader for FontReferences {
    fn read(&self, references: &mut ReferenceList) {
        // An FNT v1 font is binary, whatever it is named.
        if FontFile::is_version1(&references.source.bytes) {
            return;
        }
        let text = &references.source.text;
        if text.section("FNT v2").is_none() {
            return;
        }
        for definition in sections_in_every_language(text, "Def") {
            references.key(definition, "file", ReferenceKind::FontGlyphs, SearchRule::FileFolder);
        }
    }
}
