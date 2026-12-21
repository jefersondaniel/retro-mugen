//! The files a stage's `.def` names: its background sprites and its music.

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::sections_in_every_language;
use crate::references::{MusicBase, ReferenceKind, ReferenceList, SearchRule, WrittenForm};

pub struct StageReferences;

impl ReferenceReader for StageReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for background in sections_in_every_language(text, "BGdef") {
            references.key(background, "spr", ReferenceKind::Sprites, SearchRule::StageSprites);
        }
        // Searched for as the game does; retro-mugen reads it from the content folder, as
        // [`mugen_sounds::MusicDefinition::from_stage_section`] does.
        for music in sections_in_every_language(text, "Music") {
            references.key_written(
                music,
                "bgmusic",
                ReferenceKind::Music,
                WrittenForm::Music(MusicBase::Root),
                SearchRule::MusicFromRoot,
            );
        }
    }
}
