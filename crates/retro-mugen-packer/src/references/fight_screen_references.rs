//! The files `fight.def` names in `[Files]`: its sprites, sounds, sparks and fonts, each looked
//! for beside it, then beside the motif, then at the root and in `data/`, as the fight loader
//! looks for them.

use mugen_fonts::FONT_COUNT;

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::sections_in_every_language;
use crate::references::{ReferenceKind, ReferenceList, SearchRule};

/// `[Files]`: each key and what it names.
const FILES: [(&str, ReferenceKind); 5] = [
    ("sff", ReferenceKind::Sprites),
    ("snd", ReferenceKind::Sounds),
    ("common.snd", ReferenceKind::Sounds),
    ("fightfx.sff", ReferenceKind::Sprites),
    ("fightfx.air", ReferenceKind::Animations),
];

pub struct FightScreenReferences;

impl ReferenceReader for FightScreenReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for files in sections_in_every_language(text, "Files") {
            for (key, kind) in FILES {
                references.key(files, key, kind, SearchRule::Beside);
            }
            for number in 0..FONT_COUNT {
                references.key(
                    files,
                    &format!("font{number}"),
                    ReferenceKind::Font,
                    SearchRule::FontBeside,
                );
            }
        }
    }
}
