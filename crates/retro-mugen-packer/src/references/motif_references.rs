//! The files a motif's `system.def` names: its sprites, sounds, storyboards, select list, fight
//! screen and fonts in `[Files]`, its music, its screens' background sprites, and the
//! storyboards arcade mode ends with.

use mugen_fonts::FONT_COUNT;
use mugen_screens::ArcadeStoryboards;

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::{entry_line, languages, sections_in_every_language, SpanAnchor};
use crate::references::{MusicBase, ReferenceKind, ReferenceList, SearchRule, WrittenForm};

/// `[Files]`: each key and what it names.
const FILES: [(&str, ReferenceKind); 6] = [
    ("spr", ReferenceKind::Sprites),
    ("snd", ReferenceKind::Sounds),
    ("logo.storyboard", ReferenceKind::Storyboard),
    ("intro.storyboard", ReferenceKind::Storyboard),
    ("select", ReferenceKind::SelectList),
    ("fight", ReferenceKind::FightScreen),
];

/// `[Music]`: the screens' music, each from the content folder.
const MUSIC_KEYS: [&str; 4] = ["title.bgm", "select.bgm", "vs.bgm", "victory.bgm"];

/// The screens whose `[<name>def] spr` is a background's own sprite file, looked for in the
/// motif's folder only.
const BACKGROUNDS: [&str; 5] = ["TitleBG", "SelectBG", "VersusBG", "VictoryBG", "OptionBG"];

/// The sections naming the storyboards arcade mode ends with, read only when `enabled`.
const ARCADE_STORYBOARDS: [&str; 3] = ["Game Over Screen", "Default Ending", "End Credits"];

pub struct MotifReferences;

impl ReferenceReader for MotifReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for section in sections_in_every_language(text, "Files") {
            for (key, kind) in FILES {
                references.key(section, key, kind, SearchRule::FileFolderThenRoot);
            }
            for number in 0..FONT_COUNT {
                references.key(
                    section,
                    &format!("font{number}"),
                    ReferenceKind::Font,
                    SearchRule::FontFolderThenRoot,
                );
            }
        }
        for section in sections_in_every_language(text, "Music") {
            for key in MUSIC_KEYS {
                references.key_written(
                    section,
                    key,
                    ReferenceKind::Music,
                    WrittenForm::Music(MusicBase::Root),
                    SearchRule::MusicFromRoot,
                );
            }
        }
        for background in BACKGROUNDS {
            for section in sections_in_every_language(text, &format!("{background}def")) {
                references.key(section, "spr", ReferenceKind::Sprites, SearchRule::FileFolderThenRoot);
            }
        }
        read_arcade_storyboards(references);
    }
}

/// The storyboards of `[Game Over Screen]`, `[Default Ending]` and `[End Credits]` that
/// [`ArcadeStoryboards`] reads as enabled, in each language.
fn read_arcade_storyboards(references: &mut ReferenceList) {
    let text = &references.source.text;
    for language in languages(text) {
        let storyboards = ArcadeStoryboards::from_text(text, &language);
        let enabled = [storyboards.game_over, storyboards.default_ending, storyboards.credits];
        for (name, written) in ARCADE_STORYBOARDS.into_iter().zip(enabled) {
            let Some(written) = written else {
                continue;
            };
            let Some(section) = text.localized_section(name, &language) else {
                continue;
            };
            if let Some((line, _)) = entry_line(section, "storyboard") {
                references.add(
                    line.location.line,
                    SpanAnchor::AfterEquals,
                    &written,
                    ReferenceKind::Storyboard,
                    WrittenForm::Path,
                    SearchRule::FileFolderThenRoot,
                );
            }
        }
    }
}
