//! [`StoryboardDefinition`]: a storyboard file as read.

use mugen_animations::AnimationFile;
use mugen_file_system::{join, parent_folder, ContentPath};
use mugen_fonts::{FontReference, FONT_COUNT};
use mugen_geometry::Size;
use mugen_text::{TextFile, ValueSource, NO_LANGUAGE};

use super::scene::SceneContext;
use crate::local_size::read_local_size;
use crate::{SceneDefinition, SceneLayer};

/// The second folder a storyboard's fonts are looked for in.
const FONT_FOLDER: &str = "font";

/// A storyboard file, such as the logo shown at startup.
#[derive(Clone, PartialEq, Debug)]
pub struct StoryboardDefinition {
    pub path: String,
    /// The canvas the storyboard was made for.
    pub local_size: Size,
    /// The sprite file, from the content folder.
    pub sprite_file: String,
    /// The sound file, as written: it is looked for where
    /// [`sound_candidates`](Self::sound_candidates) says.
    pub sound_file: Option<String>,
    pub start_scene: usize,
    /// The sprite files the scenes' backgrounds name of their own, `[<name>def] spr`, from the
    /// content folder, each once. Each is looked for in the storyboard's folder, as the
    /// storyboard's own is, and the storyboard plays only when it is there.
    pub background_sprite_files: Vec<String>,
    /// `[SceneDef] font0` to `font9`, which text layers write with.
    pub fonts: [Option<FontReference>; FONT_COUNT],
    pub scenes: Vec<SceneDefinition>,
    pub animations: AnimationFile,
}

impl StoryboardDefinition {
    /// Where a `fontN` file is, in the order to try: the storyboard's folder,
    /// then `font/`.
    pub fn font_candidates(&self, written: &str) -> Vec<String> {
        let mut candidates = ContentPath::Folder {
            folder: parent_folder(&self.path),
        }
        .candidates(written);
        for candidate in (ContentPath::Folder { folder: FONT_FOLDER }).candidates(written) {
            if !candidates.contains(&candidate) {
                candidates.push(candidate);
            }
        }
        candidates
    }

    /// Where the sound file, written `written`, is, in the order to try: the storyboard's folder,
    /// the content root, then `data/`. Follows Ikemen-GO; the documentation names no place for
    /// it, where it puts the sprite file and the music beside the storyboard.
    pub fn sound_candidates(&self, written: &str) -> Vec<String> {
        ContentPath::Motif {
            motif_folder: parent_folder(&self.path),
        }
        .candidates(written)
    }

    /// Whether a text layer of a scene writes with font `number`.
    pub fn uses_font(&self, number: usize) -> bool {
        self.scenes
            .iter()
            .flat_map(|scene| &scene.layers)
            .filter_map(SceneLayer::text)
            .any(|text| usize::try_from(text.font.font) == Ok(number))
    }

    /// Reads `[SceneDef]`, every `[Scene]` or `[Scene …]` in file order, and
    /// the `[Begin Action]`s their layers show.
    ///
    /// `language` picks `[<language>.Info]`, `[<language>.SceneDef]` and the backgrounds'
    /// `[<language>.<name>def]` in place of the plain ones, and a scene's
    /// `[<language>.Scene …]` with exactly its name in place of it. A localized scene without a
    /// plain one of that name is no scene, so the scenes and their order are the plain file's.
    pub fn from_text(path: &str, text: &TextFile, language: &str) -> Self {
        let folder = parent_folder(path);
        let local_size = read_local_size(text, language);
        let context = SceneContext {
            text,
            folder,
            language,
            local_size,
        };
        let mut scenes: Vec<SceneDefinition> = Vec::new();
        for plain in text.sections_named("Scene") {
            let localized = (language != NO_LANGUAGE)
                .then(|| text.section(&format!("{language}.{}", plain.name())))
                .flatten();
            let section = localized.unwrap_or(plain);
            let scene = SceneDefinition::from_section(section, scenes.last(), &context);
            scenes.push(scene);
        }
        let background_sprite_files = name_background_sprite_files(&mut scenes, folder);
        let scene_definition = text.localized_section_or_empty("SceneDef", language);
        let file_in_folder = |key: &str| scene_definition.text(key).map(|file| join(folder, file));
        Self {
            path: path.to_string(),
            local_size,
            sprite_file: file_in_folder("spr").unwrap_or_default(),
            sound_file: scene_definition.text("snd").map(str::to_string),
            start_scene: scene_definition.get_or_default::<u32>("startscene") as usize,
            background_sprite_files,
            fonts: FontReference::read_all(scene_definition),
            scenes,
            animations: AnimationFile::from_text(text),
        }
    }
}

/// The sprite files the scenes' backgrounds name of their own, joined to the storyboard's
/// `folder`, each once; each scene is told which of them its background draws from.
fn name_background_sprite_files(scenes: &mut [SceneDefinition], folder: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for scene in scenes {
        let written = scene
            .background
            .as_ref()
            .and_then(|background| background.sprite_file.as_deref());
        scene.background_sprite_file = written.map(|written| {
            let path = join(folder, written);
            files.iter().position(|known| *known == path).unwrap_or_else(|| {
                files.push(path);
                files.len() - 1
            })
        });
    }
    files
}
