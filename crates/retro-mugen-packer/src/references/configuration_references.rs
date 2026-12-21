//! The files `data/mugen.cfg` names: the motif, and the stage of a debug start.

use mugen_config::Config;

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::entry_line;
use crate::references::{Necessity, ReferenceKind, ReferenceList, SearchRule};

pub struct ConfigurationReferences;

impl ReferenceReader for ConfigurationReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        let options = text.section_or_empty("Options");
        if entry_line(options, "motif").is_some() {
            references.key(options, "motif", ReferenceKind::Motif, SearchRule::MotifChoice);
        } else {
            references.engine_default(
                Config::DEFAULT_MOTIF,
                ReferenceKind::Motif,
                SearchRule::MotifChoice,
                Necessity::Required,
            );
        }
        let debug = text.section_or_empty("Debug");
        if entry_line(debug, "StartStage").is_some() {
            references.key(debug, "StartStage", ReferenceKind::Stage, SearchRule::Root);
        } else {
            references.engine_default(
                Config::DEFAULT_START_STAGE,
                ReferenceKind::Stage,
                SearchRule::Root,
                Necessity::Optional,
            );
        }
    }
}
