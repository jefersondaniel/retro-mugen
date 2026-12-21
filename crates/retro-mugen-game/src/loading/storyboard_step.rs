//! [`StoryboardStep`]: a storyboard's `.def` file, then the sprite and
//! sound files and the fonts it names, side by side.

use std::sync::Arc;

use mugen_file_system::FileCache;
use mugen_fonts::{Font, FONT_COUNT};
use mugen_screens::{SceneDefinition, StoryboardDefinition};
use mugen_sounds::SoundFile;
use mugen_sprites::SpriteFile;

use super::{
    FileNeed, FileStep, FontNeed, FontStep, LoadError, LoadStep, Progress, Slot, SoundFormat, SpriteFormat,
    StoryboardFormat, WhenMissing,
};

/// A storyboard and the files it draws and plays from.
#[derive(Clone, Debug)]
pub struct Storyboard {
    pub definition: StoryboardDefinition,
    pub sprites: Arc<SpriteFile>,
    /// The sprite files the scenes' backgrounds name of their own, as
    /// [`StoryboardDefinition::background_sprite_files`] lists them.
    pub background_sprites: Vec<Arc<SpriteFile>>,
    pub sounds: Option<Arc<SoundFile>>,
    /// The fonts its text layers write with, by their `fontN` number.
    pub fonts: [Option<Arc<Font>>; FONT_COUNT],
}

impl Storyboard {
    /// The sprites `scene`'s background draws from: its own file, or the storyboard's.
    pub fn background_sprites_of(&self, scene: &SceneDefinition) -> &Arc<SpriteFile> {
        match scene.background_sprite_file {
            Some(index) => &self.background_sprites[index],
            None => &self.sprites,
        }
    }

    /// The files it holds the bytes of, to let go of with it. A path the cache doesn't hold
    /// is left alone, and bytes something else holds stay with it.
    pub fn file_paths(&self) -> Vec<String> {
        dependency_paths(&self.definition)
    }
}

/// Every file `definition` names that a storyboard reads: its sprite file, its backgrounds' own,
/// and where its sound file and its fonts may be.
fn dependency_paths(definition: &StoryboardDefinition) -> Vec<String> {
    let mut paths = vec![definition.sprite_file.clone()];
    paths.extend(definition.background_sprite_files.iter().cloned());
    if let Some(sound_file) = &definition.sound_file {
        paths.extend(definition.sound_candidates(sound_file));
    }
    for font in definition.fonts.iter().flatten() {
        paths.extend(definition.font_candidates(&font.file));
    }
    paths
}

/// Loads a storyboard. A storyboard plays only when its
/// `.def` and its sprite files can all be read; otherwise that storyboard is
/// left out as a whole. It plays without its sound file or a font that is
/// missing. Whether
/// leaving it out is allowed is the storyboard's [`WhenMissing`]: its files
/// share it.
pub struct StoryboardStep {
    need: Option<FileNeed>,
    /// Every file it may read, kept whatever its steps have got to: where its `.def` may be, then,
    /// once that is read, the files it names. So all of them can be let go of, however it ends.
    paths: Vec<String>,
    /// `mugen.cfg`'s language, which picks localized sections.
    language: String,
    when_missing: WhenMissing,
    definition: Slot<FileStep<StoryboardFormat>>,
    sprites: Slot<FileStep<SpriteFormat>>,
    /// One for each of the definition's `background_sprite_files`, once it is read.
    background_sprites: Option<Vec<Slot<FileStep<SpriteFormat>>>>,
    sounds: Slot<FileStep<SoundFormat>>,
    fonts: [Slot<FontStep>; FONT_COUNT],
}

impl StoryboardStep {
    /// Loads the storyboard `need` points to, in `language`; `None` means there is none.
    pub fn new(need: Option<FileNeed>, language: &str) -> Self {
        Self {
            when_missing: need.as_ref().map_or(WhenMissing::Skip, |need| need.when_missing),
            paths: need.iter().flat_map(|need| need.candidates.iter().cloned()).collect(),
            need,
            language: language.to_string(),
            definition: Slot::NotStarted,
            sprites: Slot::NotStarted,
            background_sprites: None,
            sounds: Slot::NotStarted,
            fonts: std::array::from_fn(|_| Slot::NotStarted),
        }
    }
}

impl StoryboardStep {
    /// Every file it may have read or be reading, those it has finished with too, to let go of
    /// when it is dropped halfway or fails.
    pub fn file_paths(&self) -> Vec<String> {
        let mut paths = self.paths.clone();
        // A font's `.def` names a file of its own, its glyphs' sprite file or its TrueType file,
        // known only once the `.def` is read: the one a font is reading now. One read already
        // was let go of as it was read.
        for font in &self.fonts {
            if let Slot::Loading(step) = font {
                paths.extend(step.candidates().iter().cloned());
            }
        }
        paths
    }

    /// Lets go of every file it read, as it ends without a storyboard to hold them. It ends only
    /// once every read has been answered, so none comes after.
    fn release_files(&self, files: &mut FileCache) {
        for path in &self.paths {
            files.release(path);
        }
    }
}

/// The storyboard's sprite file. Paths in a storyboard are already joined
/// to its folder, and are searched for nowhere else.
fn sprites_need(definition: &StoryboardDefinition, when_missing: WhenMissing) -> Option<FileNeed> {
    let written = &definition.sprite_file;
    (!written.is_empty()).then(|| {
        FileNeed::new(
            format!("the sprite file of {}", definition.path),
            vec![written.clone()],
            when_missing,
        )
    })
}

/// A background's own sprite file, `[<bg.name>Def] spr`, at `path`: already joined to the
/// storyboard's folder and looked for nowhere else, as the storyboard's own sprite file is. The
/// storyboard can't go without it any more than without its own: they share `when_missing`.
/// Our own rule, as Ikemen-GO reads no such key: it is read as a stage's `[BGdef] spr` is, the
/// scene's background drawing from it in place of the storyboard's sprite file.
fn background_sprites_need(definition: &StoryboardDefinition, path: &str, when_missing: WhenMissing) -> FileNeed {
    FileNeed::new(
        format!("the background sprite file {path} of {}", definition.path),
        vec![path.to_string()],
        when_missing,
    )
}

/// Font `number`, when a text layer writes with it. A storyboard goes on
/// without it, and that layer writes nothing.
fn font_need(definition: &StoryboardDefinition, number: usize) -> Option<FontNeed> {
    let written = definition.fonts[number]
        .as_ref()
        .filter(|_| definition.uses_font(number))?;
    Some(FontNeed {
        file: FileNeed::new(
            format!("{}: font{number} {}", definition.path, written.file),
            definition.font_candidates(&written.file),
            WhenMissing::Skip,
        ),
        height: written.height,
    })
}

/// The storyboard's sound file, when it names one, looked for in the storyboard's folder, the
/// content root, then `data/` ([`StoryboardDefinition::sound_candidates`]). A storyboard goes on
/// without it.
fn sounds_need(definition: &StoryboardDefinition) -> Option<FileNeed> {
    let written = definition.sound_file.as_ref()?;
    Some(FileNeed::new(
        format!("the sound file of {}", definition.path),
        definition.sound_candidates(written),
        WhenMissing::Skip,
    ))
}

impl LoadStep for StoryboardStep {
    type Output = Option<Storyboard>;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<Option<Storyboard>>, LoadError> {
        let need = &mut self.need;
        let language = &self.language;
        let Progress::Done(definition) = self.definition.poll_with(files, || {
            FileStep::new(
                need.take(),
                StoryboardFormat {
                    language: language.clone(),
                },
            )
        })?
        else {
            return Ok(Progress::Waiting);
        };
        let Some(definition) = definition else {
            return Ok(Progress::Done(None));
        };
        if self.background_sprites.is_none() {
            // The first poll after the `.def` is read: its files are known now.
            self.paths.extend(dependency_paths(definition));
        }
        let when_missing = self.when_missing;
        // The sprite and sound files are polled every frame, so they load
        // side by side.
        let sprites_done = self
            .sprites
            .poll_with(files, || {
                FileStep::new(sprites_need(definition, when_missing), SpriteFormat)
            })?
            .is_done();
        let backgrounds = self.background_sprites.get_or_insert_with(|| {
            let need = |path: &String| background_sprites_need(definition, path, when_missing);
            let start = |path| Slot::Loading(FileStep::new(Some(need(path)), SpriteFormat));
            definition.background_sprite_files.iter().map(start).collect()
        });
        let mut backgrounds_done = true;
        for background in backgrounds.iter_mut() {
            backgrounds_done &= background.poll(files)?.is_done();
        }
        let sounds_done = self
            .sounds
            .poll_with(files, || FileStep::new(sounds_need(definition), SoundFormat))?
            .is_done();
        let mut fonts_done = true;
        for (number, font) in self.fonts.iter_mut().enumerate() {
            fonts_done &= font
                .poll_with(files, || FontStep::new(font_need(definition, number)))?
                .is_done();
        }
        if !(sprites_done && backgrounds_done && sounds_done && fonts_done) {
            return Ok(Progress::Waiting);
        }

        let definition = self.definition.take_loaded().expect("the definition was read");
        let sounds = self.sounds.take_loaded();
        let fonts = self.fonts.each_mut().map(Slot::take_loaded);
        let background_sprites: Option<Vec<Arc<SpriteFile>>> = self
            .background_sprites
            .take()
            .unwrap_or_default()
            .iter_mut()
            .map(Slot::take_loaded)
            .collect();
        let Some(sprites) = self.sprites.take_loaded() else {
            // A sprite file is not named, or was skipped as missing or broken: the storyboard
            // can't be drawn, so it doesn't play. Nothing will hold what was read for it.
            self.release_files(files);
            let not_usable = LoadError::Missing {
                what: format!("the sprite files of {}", definition.path),
                candidates: Vec::new(),
            };
            return when_missing.apply(not_usable).map(Progress::Done);
        };
        let Some(background_sprites) = background_sprites else {
            // A background's own sprite file was skipped as missing or broken: that scene can't
            // be drawn, so the storyboard doesn't play, as without its own sprite file. Nothing
            // will hold what was read for it.
            self.release_files(files);
            let not_usable = LoadError::Missing {
                what: format!("the background sprite files of {}", definition.path),
                candidates: Vec::new(),
            };
            return when_missing.apply(not_usable).map(Progress::Done);
        };
        Ok(Progress::Done(Some(Storyboard {
            definition,
            sprites,
            background_sprites,
            sounds,
            fonts,
        })))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mugen_file_system::{FileAnswer, FileLookup, FileRequest};
    use mugen_sprites::SpriteId;

    use super::*;
    use crate::tests::sprite_file_of_widths;

    const DEFINITION: &str = "data/logo.def";
    const OWN_SPRITES: &str = "data/sky.sff";
    const LOGO_SPRITES: &str = "data/logo.sff";

    fn step() -> StoryboardStep {
        let need = FileNeed::new("the logo", vec![DEFINITION.to_string()], WhenMissing::Skip);
        StoryboardStep::new(Some(need), "en")
    }

    /// A logo whose scenes have backgrounds `names`, each with a sprite file of its own.
    fn files(names: &[&str]) -> HashMap<String, Vec<u8>> {
        let mut definition = String::from("[SceneDef]\nspr = logo.sff\n");
        for (scene, name) in names.iter().enumerate() {
            definition.push_str(&format!("[Scene {scene}]\nend.time = 1\nbg.name = {name}\n"));
            definition.push_str(&format!(
                "[{name}Def]\nspr = {name}.sff\n[{name} 0]\ntype = normal\nspriteno = 1,0\n"
            ));
        }
        let sprites = sprite_file_of_widths(&[(SpriteId::new(1, 0), 2)]);
        HashMap::from([
            (DEFINITION.to_string(), definition.into_bytes()),
            (LOGO_SPRITES.to_string(), sprites.clone()),
            (OWN_SPRITES.to_string(), sprites),
        ])
    }

    /// Answers what was asked for since the last time, but `held_back`, which it gives back.
    fn answer(cache: &mut FileCache, files: &HashMap<String, Vec<u8>>, held_back: &str) -> Vec<FileRequest> {
        let mut held = Vec::new();
        for request in cache.take_requests() {
            if request.path == held_back {
                held.push(request);
                continue;
            }
            let answer = files
                .get(&request.path)
                .map_or(FileAnswer::NotFound, |bytes| FileAnswer::Found(bytes.as_slice().into()));
            cache.complete(request, answer);
        }
        held
    }

    /// Plays a few frames of loading with `held_back`'s answer held, drops the step, then lets
    /// that answer arrive and lets go of the step's files as the game does, each frame until no
    /// answer is on its way. Gives how many bytes the cache still holds.
    fn held_after_dropping_while_waiting_for(files: &HashMap<String, Vec<u8>>, held_back: &str) -> usize {
        const FRAMES: usize = 6;
        let mut step = step();
        let mut cache = FileCache::new();
        let mut late = Vec::new();
        for _ in 0..FRAMES {
            assert!(matches!(step.poll(&mut cache).unwrap(), Progress::Waiting));
            late.extend(answer(&mut cache, files, held_back));
        }
        assert!(
            matches!(cache.file(LOGO_SPRITES), FileLookup::Ready(_)),
            "its own sprites were read"
        );
        let paths = step.file_paths();
        drop(step);
        assert!(paths.iter().any(|path| path == LOGO_SPRITES), "{paths:?}");
        assert!(paths.iter().any(|path| path == held_back), "{paths:?}");
        let release = |cache: &mut FileCache| {
            for path in &paths {
                cache.release(path);
            }
        };
        release(&mut cache);
        let [request] = <[FileRequest; 1]>::try_from(late).unwrap();
        cache.complete(request, FileAnswer::Found(files[held_back].as_slice().into()));
        release(&mut cache);
        cache.held_bytes()
    }

    /// `files` with a text layer in the first scene, written with `font0 = label.def`: an FNT v2
    /// font naming `payload`, of `kind`.
    fn with_a_font(mut files: HashMap<String, Vec<u8>>, kind: &str, payload: &str) -> HashMap<String, Vec<u8>> {
        let definition = String::from_utf8(files.remove(DEFINITION).unwrap()).unwrap().replace(
            "[SceneDef]\nspr = logo.sff\n",
            "[SceneDef]\nspr = logo.sff\nfont0 = label.def\n[Scene 0]\nend.time = 1\nlayer0.text = Hi\nlayer0.font = 0\n",
        );
        files.insert(DEFINITION.to_string(), definition.into_bytes());
        let font = format!("[FNT v2]\n[Def]\nType = {kind}\nSize = 8,8\nFile = label.{payload}\n");
        files.insert("data/label.def".to_string(), font.into_bytes());
        files.insert(
            format!("data/label.{payload}"),
            sprite_file_of_widths(&[(SpriteId::new(0, 0), 2)]),
        );
        files
    }

    #[test]
    fn a_storyboard_dropped_halfway_lets_go_of_what_it_read_and_what_comes_late() {
        assert_eq!(held_after_dropping_while_waiting_for(&files(&["sky"]), OWN_SPRITES), 0);
    }

    #[test]
    fn a_storyboard_dropped_while_a_fonts_own_file_is_on_its_way_lets_go_of_it_when_it_comes() {
        for (kind, payload) in [("bitmap", "sff"), ("truetype", "ttf")] {
            let files = with_a_font(files(&[]), kind, payload);
            let late = format!("data/label.{payload}");
            assert_eq!(held_after_dropping_while_waiting_for(&files, &late), 0, "{kind}");
        }
    }

    #[test]
    fn a_storyboard_whose_backgrounds_sprite_file_is_missing_is_left_out_and_lets_go_of_its_files() {
        // `sea.sff` is nowhere; `sky.sff` and the logo's own are there.
        let files = files(&["sky", "sea"]);
        let mut step = step();
        let mut cache = FileCache::new();
        let mut ended = None;
        for _ in 0..20 {
            if let Progress::Done(storyboard) = step.poll(&mut cache).unwrap() {
                ended = Some(storyboard);
                break;
            }
            answer(&mut cache, &files, "");
        }
        let storyboard = ended.expect("it ends");
        assert!(storyboard.is_none(), "it doesn't play");
        assert_eq!(cache.held_bytes(), 0, "what it read is let go of");
        let reported = cache.take_missing_files();
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].to_string().contains("data/sea.sff"), "{}", reported[0]);
    }

    /// Loads the logo of `files` with `[SceneDef]` naming the sound file `sound`, to its end.
    fn loaded_with_sound(mut files: HashMap<String, Vec<u8>>, sound: &str) -> Option<Storyboard> {
        let definition = String::from_utf8(files.remove(DEFINITION).unwrap())
            .unwrap()
            .replace("[SceneDef]\n", &format!("[SceneDef]\nsnd = {sound}\n"));
        files.insert(DEFINITION.to_string(), definition.into_bytes());
        let mut step = step();
        let mut cache = FileCache::new();
        for _ in 0..20 {
            if let Progress::Done(storyboard) = step.poll(&mut cache).unwrap() {
                return storyboard;
            }
            answer(&mut cache, &files, "");
        }
        panic!("it never ended");
    }

    #[test]
    fn the_sound_file_is_looked_for_beside_the_storyboard_then_at_the_root_then_in_data() {
        let definition = StoryboardDefinition::from_text(
            "data/intro/logo.def",
            &mugen_text::TextFile::parse("[SceneDef]\nspr = logo.sff\nsnd = logo.snd\n"),
            mugen_text::NO_LANGUAGE,
        );
        assert_eq!(definition.sound_file.as_deref(), Some("logo.snd"));
        let need = sounds_need(&definition).expect("a sound file is named");
        assert_eq!(need.candidates, ["data/intro/logo.snd", "logo.snd", "data/logo.snd"]);
        assert_eq!(need.when_missing, WhenMissing::Skip);
    }

    #[test]
    fn a_sound_file_found_at_the_root_plays_and_a_missing_one_stops_nothing() {
        let mut with_sound = files(&[]);
        with_sound.insert("logo.snd".to_string(), crate::tests::empty_sound_file());
        let found = loaded_with_sound(with_sound, "logo.snd").expect("it plays");
        assert!(found.sounds.is_some(), "found at the content root");
        let missing = loaded_with_sound(files(&[]), "nowhere.snd").expect("it plays");
        assert!(missing.sounds.is_none());
    }

    #[test]
    fn a_backgrounds_own_sprite_file_is_looked_for_in_the_storyboards_folder_only() {
        let definition = StoryboardDefinition::from_text(
            DEFINITION,
            &mugen_text::TextFile::parse("[SceneDef]\nspr = logo.sff\n"),
            mugen_text::NO_LANGUAGE,
        );
        let need = background_sprites_need(&definition, OWN_SPRITES, WhenMissing::Skip);
        assert_eq!(need.candidates, [OWN_SPRITES]);
        assert_eq!(need.when_missing, WhenMissing::Skip, "the storyboard's own");
    }
}
