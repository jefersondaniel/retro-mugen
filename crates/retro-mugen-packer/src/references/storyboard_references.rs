//! The files a storyboard names: `[SceneDef]`'s sprites, sounds and fonts, each scene's music,
//! and the sprites of the backgrounds its scenes name with `bg.name`. All but the fonts and the
//! sounds are looked for in the storyboard's folder only.

use mugen_fonts::FONT_COUNT;
use mugen_text::ValueSource;

use crate::references::file_kind::ReferenceReader;
use crate::references::source_text::{name_without_language, sections_in_every_language};
use crate::references::{MusicBase, ReferenceKind, ReferenceList, SearchRule, WrittenForm};

/// The word scene sections start with: `[Scene]`, `[Scene 1]`, but not `[SceneDef]`.
const SCENE: &str = "Scene";

pub struct StoryboardReferences;

impl ReferenceReader for StoryboardReferences {
    fn read(&self, references: &mut ReferenceList) {
        let text = &references.source.text;
        for scene_definition in sections_in_every_language(text, "SceneDef") {
            references.key(scene_definition, "spr", ReferenceKind::Sprites, SearchRule::FileFolder);
            references.key(
                scene_definition,
                "snd",
                ReferenceKind::Sounds,
                SearchRule::StoryboardSound,
            );
            for number in 0..FONT_COUNT {
                references.key(
                    scene_definition,
                    &format!("font{number}"),
                    ReferenceKind::Font,
                    SearchRule::StoryboardFont,
                );
            }
        }
        let scenes = text.sections().iter().filter(|section| is_scene(section.name()));
        for scene in scenes {
            references.key_written(
                scene,
                "bgm",
                ReferenceKind::Music,
                WrittenForm::Music(MusicBase::FileFolder),
                SearchRule::MusicFromFileFolder,
            );
            if let Some(background) = scene.text("bg.name") {
                for definition in sections_in_every_language(text, &format!("{background}def")) {
                    references.key(definition, "spr", ReferenceKind::Sprites, SearchRule::FileFolder);
                }
            }
        }
    }
}

/// Whether a section, in any language, is a scene.
fn is_scene(name: &str) -> bool {
    let name = name_without_language(name);
    match mugen_text::strip_prefix_ignore_case(name, SCENE) {
        Some(rest) => rest.is_empty() || rest.starts_with(char::is_whitespace),
        None => false,
    }
}
