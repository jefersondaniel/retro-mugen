//! The files `select.def` names, as [`SelectFile`] reads its lines: each character (`kfm` being
//! `chars/kfm/kfm.def`, `suave.zip` an archive the import unpacks), its stage and its `music`,
//! and `[ExtraStages]`. A row written as a folder (`stages/`) names no file, and is reported as
//! such.

use mugen_screens::{SelectFile, SelectFileEntry, StageLine};

use crate::character_archive_name::CharacterArchiveName;
use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::{languages, SpanAnchor};
use crate::references::{ReferenceKind, ReferenceList, SearchRule, WrittenForm};

/// A line's parameter naming its music.
const MUSIC_PARAMETER: &str = "music";

pub struct SelectListReferences;

impl ReferenceReader for SelectListReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for language in languages(text) {
            let list = SelectFile::from_text(text, &language);
            for entry in &list.entries {
                let SelectFileEntry::Character(line) = entry else {
                    continue;
                };
                let row = line.location.line;
                let source_line = references.source.line_bytes(row).map(String::from_utf8_lossy);
                let name = source_line
                    .as_deref()
                    .and_then(|text| text.split([',', ';']).next())
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string();
                if !name.is_empty() {
                    let (form, rule) = if line.written_as_folder {
                        (WrittenForm::Folder, SearchRule::SelectCharacter)
                    } else if CharacterArchiveName::parse(&name).is_some() {
                        (WrittenForm::CharacterArchive, SearchRule::CharacterArchive)
                    } else {
                        (WrittenForm::CharacterName, SearchRule::SelectCharacter)
                    };
                    references.add(row, SpanAnchor::LineStart, &name, ReferenceKind::Character, form, rule);
                }
                if let Some(stage) = &line.stage {
                    references.add(
                        row,
                        SpanAnchor::AfterComma,
                        stage,
                        ReferenceKind::Stage,
                        WrittenForm::Path,
                        SearchRule::Root,
                    );
                }
                if let Some(music) = &line.music {
                    references.add(
                        row,
                        SpanAnchor::LastParameter(MUSIC_PARAMETER),
                        music,
                        ReferenceKind::Music,
                        WrittenForm::Path,
                        SearchRule::Root,
                    );
                }
            }
            for stage in &list.extra_stages {
                add_stage(references, stage, WrittenForm::Path);
            }
            for stage in &list.folder_stages {
                add_stage(references, stage, WrittenForm::Folder);
            }
        }
    }
}

fn add_stage(references: &mut ReferenceList, stage: &StageLine, form: WrittenForm) {
    let anchor = match stage.line.section {
        mugen_screens::SelectFileSection::Characters => SpanAnchor::AfterComma,
        mugen_screens::SelectFileSection::ExtraStages => SpanAnchor::LineStart,
    };
    let written = stage.path.trim();
    references.add(
        stage.line.location.line,
        anchor,
        written,
        ReferenceKind::Stage,
        form,
        SearchRule::Root,
    );
}
