//! [`MotifFile`]: a motif's `system.def`, with the parts the screens use.

use mugen_animations::AnimationFile;
use mugen_backgrounds::BackgroundDefinition;
use mugen_file_system::{parent_folder, ContentPath};
use mugen_fonts::{FontReference, FONT_COUNT};
use mugen_geometry::Size;
use mugen_sounds::MusicDefinition;
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::local_size::read_local_size;
use crate::{
    ArcadeStoryboards, ContinueScreenDefinition, DemoModeDefinition, OptionScreenDefinition, PortraitSprites,
    SelectScreenDefinition, SurvivalResultsDefinition, TitleScreenDefinition, VersusScreenDefinition,
    VictoryScreenDefinition, WinScreenDefinition,
};

/// The files a motif's `[Files]` section names, as written there.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MotifFiles {
    pub sprite_file: String,
    pub sound_file: Option<String>,
    pub logo_storyboard: Option<String>,
    pub intro_storyboard: Option<String>,
    /// `select.def`: the characters and stages offered. `select.def` when the key is missing,
    /// none when it is written blank.
    pub select: Option<String>,
    /// `fight.def`: what the fight screen shows. `fight.def` when the key is missing, none when
    /// it is written blank.
    pub fight: Option<String>,
    /// `select.cache`, a key of this engine's, which 1.1 ignores: the select cache, a faster way
    /// to load the select and versus screens ([`SelectCache`](crate::SelectCache)).
    pub select_cache: Option<String>,
    pub fonts: [Option<FontReference>; FONT_COUNT],
}

impl MotifFiles {
    /// Reads `[Files]`. Blank names are absent.
    pub fn from_section(files: &TextSection) -> Self {
        let file = |key: &str| files.text(key).map(str::to_string);
        let file_or_default = |key: &str, default: &str| {
            if files.has(key) {
                file(key)
            } else {
                Some(default.to_string())
            }
        };
        Self {
            sprite_file: file("spr").unwrap_or_default(),
            sound_file: file("snd"),
            logo_storyboard: file("logo.storyboard"),
            intro_storyboard: file("intro.storyboard"),
            select: file_or_default("select", DEFAULT_SELECT_FILE),
            fight: file_or_default("fight", DEFAULT_FIGHT_FILE),
            select_cache: file("select.cache"),
            fonts: FontReference::read_all(files),
        }
    }
}

/// `[Files] select` when the motif doesn't write the key. Follows Ikemen-GO, whose default is
/// this name, looked for as any file the motif names ([`MotifFile::file_candidates`]): beside
/// the motif, at the content root, then in `data/`. A key written blank names no file.
const DEFAULT_SELECT_FILE: &str = "select.def";

/// `[Files] fight` when the motif doesn't write the key, as for [`DEFAULT_SELECT_FILE`].
const DEFAULT_FIGHT_FILE: &str = "fight.def";

/// A motif's `system.def`: the parts the screens use so far.
#[derive(Clone, PartialEq, Debug)]
pub struct MotifFile {
    /// Where the file is, from the content folder.
    pub path: String,
    /// The coordinates the motif was made for (`[Info] localcoord`).
    pub local_size: Size,
    pub files: MotifFiles,
    pub title_music: Option<MusicDefinition>,
    pub title: TitleScreenDefinition,
    pub title_background: BackgroundDefinition,
    pub select_music: Option<MusicDefinition>,
    pub select: SelectScreenDefinition,
    pub select_background: BackgroundDefinition,
    pub versus_music: Option<MusicDefinition>,
    pub versus: VersusScreenDefinition,
    pub versus_background: BackgroundDefinition,
    pub victory: VictoryScreenDefinition,
    pub victory_background: BackgroundDefinition,
    /// Which character sprite each portrait of the select, versus and victory screens shows.
    pub portrait_sprites: PortraitSprites,
    pub arcade_storyboards: ArcadeStoryboards,
    pub continue_screen: ContinueScreenDefinition,
    pub win_screen: WinScreenDefinition,
    pub survival_results: SurvivalResultsDefinition,
    pub demo: DemoModeDefinition,
    pub options: OptionScreenDefinition,
    /// `[OptionBGdef]` and `[OptionBG n]`.
    pub options_background: BackgroundDefinition,
    /// Every `[Begin Action]` in the file.
    pub animations: AnimationFile,
}

impl MotifFile {
    /// Reads a motif. `language` picks sections such as `[ja.Files]`.
    pub fn from_text(path: &str, text: &TextFile, language: &str) -> Self {
        let local_size = read_local_size(text, language);
        let music = text.localized_section_or_empty("Music", language);
        let select = SelectScreenDefinition::from_text(text, language);
        let versus = VersusScreenDefinition::from_text(text, language);
        let victory = VictoryScreenDefinition::from_text(text, language);
        Self {
            path: path.to_string(),
            local_size,
            files: MotifFiles::from_section(text.localized_section_or_empty("Files", language)),
            title_music: MusicDefinition::from_section(music, "title.bgm", ""),
            title: TitleScreenDefinition::from_text(text, language),
            title_background: BackgroundDefinition::from_text(text, "TitleBG", language, local_size),
            select_music: MusicDefinition::from_section(music, "select.bgm", ""),
            portrait_sprites: PortraitSprites::from_screens(&select, &versus, &victory),
            select,
            select_background: BackgroundDefinition::from_text(text, "SelectBG", language, local_size),
            versus_music: MusicDefinition::from_section(music, "vs.bgm", ""),
            versus,
            versus_background: BackgroundDefinition::from_text(text, "VersusBG", language, local_size),
            victory,
            victory_background: BackgroundDefinition::from_text(text, "VictoryBG", language, local_size),
            arcade_storyboards: ArcadeStoryboards::from_text(text, language),
            continue_screen: ContinueScreenDefinition::from_text(text, language),
            win_screen: WinScreenDefinition::from_text(text, language),
            survival_results: SurvivalResultsDefinition::from_text(text, language),
            demo: DemoModeDefinition::from_text(text, language),
            options: OptionScreenDefinition::from_text(text, language),
            options_background: BackgroundDefinition::from_text(text, "OptionBG", language, local_size),
            animations: AnimationFile::from_text(text),
        }
    }

    pub fn folder(&self) -> &str {
        parent_folder(&self.path)
    }

    /// Where a file named in the motif may be, in the order to try.
    pub fn file_candidates(&self, written: &str) -> Vec<String> {
        ContentPath::Motif {
            motif_folder: self.folder(),
        }
        .candidates(written)
    }

    /// Where a font named in the motif may be, in the order to try.
    pub fn font_candidates(&self, written: &str) -> Vec<String> {
        ContentPath::Font {
            motif_folder: self.folder(),
        }
        .candidates(written)
    }

    /// Whether a screen draws with font `number`. Every font the motif names is loaded, used or
    /// not, as Ikemen-GO loads them.
    pub fn uses_font(&self, number: usize) -> bool {
        let menu = &self.title.menu;
        [menu.item_font, menu.active_item_font]
            .into_iter()
            .chain(self.title.loading_wait.font())
            .chain(self.title.information_box.font)
            .chain(self.select.fonts())
            .chain(self.versus.fonts())
            .chain(self.victory.fonts())
            .chain(self.win_screen.text.font())
            .chain(self.survival_results.text.font())
            .chain(self.options.title.font())
            .any(|selection| usize::try_from(selection.font) == Ok(number))
    }

    /// Where a background's own sprite file is, in the order to try: the motif's folder, the
    /// content root, then `data/`, as for any file the motif names. Follows Ikemen-GO.
    pub fn background_sprite_candidates(&self, written: &str) -> Vec<String> {
        self.file_candidates(written)
    }

    /// Where the title background's sprite file is, in the order to try.
    ///
    /// Follows Ikemen-GO: `[TitleBGdef] spr`, when given and not the motif's own `spr`, is looked
    /// for as any background's own sprite file is
    /// ([`background_sprite_candidates`](Self::background_sprite_candidates)), and the motif's
    /// sprite file takes its place when it is found nowhere. Without one, the title draws from
    /// the motif's sprite file.
    pub fn title_sprite_candidates(&self) -> Vec<String> {
        let motif_sprites = self.files.sprite_file.trim();
        let mut candidates = match self.title_background.sprite_file.as_deref().map(str::trim) {
            Some(own) if !own.is_empty() && own != motif_sprites => self.background_sprite_candidates(own),
            _ => Vec::new(),
        };
        if !motif_sprites.is_empty() {
            for candidate in self.file_candidates(motif_sprites) {
                if !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
        candidates
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "\
[Info]
localcoord = 1280,720
[Files]
spr = system.sff
snd = system.snd
logo.storyboard =
font4 = arcade.def
[ja.Files]
spr = system.sff
font4 = msgothic.def
[Music]
title.bgm = sound/title.mp3
[Title Info]
[TitleBGdef]
spr = title.sff
[TitleBG 1]
type = normal
spriteno = 0,0
";

    #[test]
    fn reads_files_music_and_language_sections() {
        let motif = MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(SOURCE), "en");
        assert_eq!(motif.local_size, Size::new(1280, 720));
        assert_eq!(motif.files.sound_file.as_deref(), Some("system.snd"));
        assert_eq!(motif.files.logo_storyboard, None);
        assert_eq!(
            motif.files.fonts[4].as_ref().map(|font| font.file.as_str()),
            Some("arcade.def")
        );
        assert_eq!(motif.title_music.as_ref().unwrap().path, "sound/title.mp3");
        assert_eq!(motif.file_candidates("system.snd")[2], "data/system.snd");
        // A background's own sprite file is looked for beside the motif, then at the root, then
        // in `data/`.
        assert_eq!(
            motif.background_sprite_candidates("title.sff"),
            ["data/mugen1/title.sff", "title.sff", "data/title.sff"]
        );
        let japanese = MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(SOURCE), "ja");
        assert_eq!(
            japanese.files.fonts[4].as_ref().map(|font| font.file.as_str()),
            Some("msgothic.def")
        );
        assert_eq!(japanese.files.sound_file, None);
    }

    #[test]
    fn the_title_draws_from_the_motifs_sprite_file_without_its_own() {
        let without = SOURCE.replace("spr = title.sff\n", "");
        let motif = MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(&without), "en");
        assert_eq!(
            motif.title_sprite_candidates(),
            ["data/mugen1/system.sff", "system.sff", "data/system.sff"]
        );
        let same = SOURCE.replace("spr = title.sff", "spr = system.sff");
        let motif = MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(&same), "en");
        assert_eq!(
            motif.title_sprite_candidates(),
            motif.file_candidates("system.sff"),
            "its own, when it is the motif's, is the motif's"
        );
    }

    #[test]
    fn the_titles_own_sprite_file_is_looked_for_before_the_motifs() {
        let motif = MotifFile::from_text("data/mugen1/system.def", &TextFile::parse(SOURCE), "en");
        let candidates = motif.title_sprite_candidates();
        let own = motif.background_sprite_candidates("title.sff");
        assert_eq!(candidates[..own.len()], own[..]);
        assert!(
            candidates.ends_with(&motif.file_candidates("system.sff")),
            "the motif's, when its own is found nowhere: {candidates:?}"
        );
    }

    const LOCALIZED: &str = "\
[Info]
localcoord = 320,240
[ja.Info]
localcoord = 640,480
[TitleBGdef]
spr = default.sff
bgclearcolor = 1,2,3
[ja.TitleBGdef]
spr = localized.sff
bgclearcolor = 4,5,6
[TitleBG 1]
type = normal
spriteno = 0,0
[ja.TitleBG 1]
type = normal
spriteno = 5,5
[SelectBGdef]
spr = select.sff
bgclearcolor = 7,8,9
[ja.SelectBGdef]
bgclearcolor = 10,11,12
[VersusBGdef]
bgclearcolor = 1,1,1
[ja.VictoryBGdef]
bgclearcolor = 2,2,2
[OptionBGdef]
bgclearcolor = 3,3,3
[ja.OptionBGdef]
bgclearcolor = 4,4,4
";

    #[test]
    fn the_language_picks_info_and_each_background_definition() {
        use mugen_sprites::Color;
        let read = |language| MotifFile::from_text("data/system.def", &TextFile::parse(LOCALIZED), language);
        let japanese = read("ja");
        assert_eq!(japanese.local_size, Size::new(640, 480));
        let title = &japanese.title_background;
        assert_eq!(title.sprite_file.as_deref(), Some("localized.sff"));
        assert_eq!(title.clear_color, Some(Color::new(4, 5, 6)));
        assert_eq!(title.elements.len(), 1, "background elements have no language");
        let select = &japanese.select_background;
        assert_eq!(select.clear_color, Some(Color::new(10, 11, 12)));
        assert_eq!(select.sprite_file, None, "the localized section replaces the whole one");
        assert_eq!(
            japanese.versus_background.clear_color,
            Some(Color::new(1, 1, 1)),
            "no ja section"
        );
        assert_eq!(japanese.victory_background.clear_color, Some(Color::new(2, 2, 2)));
        assert_eq!(japanese.options_background.clear_color, Some(Color::new(4, 4, 4)));

        let english = read("en");
        assert_eq!(english.local_size, Size::new(320, 240));
        assert_eq!(english.title_background.sprite_file.as_deref(), Some("default.sff"));
        assert_eq!(english.title_background.clear_color, Some(Color::new(1, 2, 3)));
        assert_eq!(english.select_background.clear_color, Some(Color::new(7, 8, 9)));
        assert_eq!(english.victory_background.clear_color, None, "only a ja section");
        assert_eq!(english.options_background.clear_color, Some(Color::new(3, 3, 3)));
    }

    #[test]
    fn blank_file_names_are_absent_and_local_size_is_clamped() {
        let source = "[Info]\nlocalcoord = 0,240\n[Files]\nspr = \" \"\nsnd = \"\"\nfont1 = \" \"\n";
        let motif = MotifFile::from_text("system.def", &TextFile::parse(source), "en");
        assert_eq!(motif.local_size, Size::new(1, 240));
        assert_eq!(motif.files.sprite_file, "");
        assert_eq!(motif.files.sound_file, None);
        assert_eq!(motif.files.fonts[1], None);
        assert!(motif.title_music.is_none());
    }

    #[test]
    fn a_missing_select_or_fight_names_the_default_file_and_a_blank_one_names_none() {
        let read = |files: &str| {
            MotifFile::from_text("data/system.def", &TextFile::parse(&format!("[Files]\n{files}")), "en").files
        };
        let missing = read("spr = system.sff\n");
        assert_eq!(missing.select.as_deref(), Some("select.def"));
        assert_eq!(missing.fight.as_deref(), Some("fight.def"));
        let blank = read("select =\nfight = \" \"\n");
        assert_eq!((blank.select, blank.fight), (None, None));
        let written = read("select = mine/select.def\nfight = mine/fight.def\n");
        assert_eq!(written.select.as_deref(), Some("mine/select.def"));
        assert_eq!(written.fight.as_deref(), Some("mine/fight.def"));
        let without_section = MotifFile::from_text("data/system.def", &TextFile::parse("[Info]\n"), "en").files;
        assert_eq!(without_section.select.as_deref(), Some("select.def"));
    }
}
