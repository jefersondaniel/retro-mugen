//! What each screen needs, read from the motif before anything is
//! requested: these manifests are the whole list of files a screen loads,
//! with where each is searched for and whether the screen can do
//! without it.

use mugen_backgrounds::BackgroundDefinition;
use mugen_screens::{
    options_font_height, MotifFile, FONT_COUNT, FOOTER_FONT_PATH, OPTIONS_FALLBACK_FONT_PATH, OPTIONS_FONT_PATH,
};

use super::{FileNeed, FontNeed, WhenMissing};

/// The files of the title screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TitleNeeds {
    /// The sprites of the title background and menu. Required.
    pub sprites: FileNeed,
    /// The motif's sound file, when it names one. Required then.
    pub sounds: Option<FileNeed>,
    /// The motif's own sprite file, when the title background has another one
    /// and something else may need this one.
    pub motif_sprites: Option<FileNeed>,
    /// The select background's own sprite file, when it names one.
    pub select_sprites: Option<FileNeed>,
    /// The versus background's own sprite file, when it names one.
    pub versus_sprites: Option<FileNeed>,
    /// The victory background's own sprite file, when it names one and the screen shows.
    pub victory_sprites: Option<FileNeed>,
    /// The options background's own sprite file, when it names one.
    pub options_sprites: Option<FileNeed>,
    /// The fonts the options screen writes with, which are the program's.
    pub options_fonts: OptionsFontNeeds,
    /// The fonts the motif names in `[Files]`, by their `fontN` number. Follows Ikemen-GO,
    /// which loads every font the motif names, each in its slot. A font that can't be used is
    /// skipped: its slot stays empty and its text is not drawn.
    pub fonts: [Option<FontNeed>; FONT_COUNT],
}

impl TitleNeeds {
    /// What `motif`'s screens need, on a screen `screen_height` pixels tall.
    pub fn of(motif: &MotifFile, screen_height: u32) -> Self {
        Self {
            sprites: title_sprites_need(motif),
            sounds: motif.files.sound_file.as_ref().map(|written| {
                FileNeed::new(
                    format!("{}: the sound file {written}", motif.path),
                    motif.file_candidates(written),
                    WhenMissing::Fail,
                )
            }),
            motif_sprites: motif_sprites_need(motif),
            select_sprites: background_sprites_need(motif, &motif.select_background, "select"),
            versus_sprites: background_sprites_need(motif, &motif.versus_background, "versus"),
            victory_sprites: background_sprites_need(motif, &motif.victory_background, "victory")
                .filter(|_| motif.victory.enabled),
            options_sprites: background_sprites_need(motif, &motif.options_background, "options"),
            options_fonts: OptionsFontNeeds::of(screen_height),
            fonts: std::array::from_fn(|number| font_need(motif, number)),
        }
    }
}

/// The title's sprite file: `[TitleBGdef] spr` when given, else the motif's
/// `spr`, looked for where [`MotifFile::title_sprite_candidates`] says. Nothing is searched for
/// when neither names a file.
///
/// Follows Ikemen-GO: a title background whose own sprite file is found nowhere draws from the
/// motif's sprite file, which its candidates end with, so the title still loads; loading fails
/// only when neither is found, as for a motif without its sprite file.
fn title_sprites_need(motif: &MotifFile) -> FileNeed {
    let written = motif
        .title_background
        .sprite_file
        .as_deref()
        .unwrap_or(&motif.files.sprite_file);
    let candidates = if written.trim().is_empty() {
        Vec::new()
    } else {
        motif.title_sprite_candidates()
    };
    FileNeed::new(
        format!("{}: the title sprite file", motif.path),
        candidates,
        WhenMissing::Fail,
    )
}

/// The motif's `spr`, when the title's sprite file isn't that one. Without it, the
/// screens that use it draw from the title's.
fn motif_sprites_need(motif: &MotifFile) -> Option<FileNeed> {
    motif.title_background.sprite_file.as_ref()?;
    let written = &motif.files.sprite_file;
    (!written.trim().is_empty()).then(|| {
        FileNeed::new(
            format!("{}: the sprite file", motif.path),
            motif.file_candidates(written),
            WhenMissing::Skip,
        )
    })
}

/// A background's own sprite file, looked for beside the motif, then at the content root, then
/// in `data/` ([`MotifFile::background_sprite_candidates`]). A screen does without it, as it does
/// without any of the sprites it can't find.
fn background_sprites_need(motif: &MotifFile, background: &BackgroundDefinition, screen: &str) -> Option<FileNeed> {
    let written = background.sprite_file.as_ref()?;
    Some(FileNeed::new(
        format!("{}: the {screen} sprite file", motif.path),
        motif.background_sprite_candidates(written),
        WhenMissing::Skip,
    ))
}

/// Font `number`, when the motif names it.
fn font_need(motif: &MotifFile, number: usize) -> Option<FontNeed> {
    let written = motif.files.fonts[number].as_ref()?;
    Some(FontNeed {
        file: FileNeed::new(
            format!("{}: font{number} {}", motif.path, written.file),
            motif.font_candidates(&written.file),
            WhenMissing::Skip,
        ),
        height: written.height,
    })
}

/// The fonts of the options screen, which are the program's own in `font/`, never the motif's,
/// and which other screens borrow. Each is looked for at its one path only. Any of them can be
/// missing, and none is warned about then: what writes with it uses a stand-in in its place
/// (see [`OptionsFonts`](super::OptionsFonts)).
///
/// Our own rule, as Ikemen-GO has none: the options screen writes with [`OPTIONS_FONT_PATH`],
/// opened as tall as [`options_font_height`] says for the screen, so a TrueType font keeps its
/// size on the screen at any resolution. The stock bitmap font [`OPTIONS_FALLBACK_FONT_PATH`]
/// stands in for it when it can't be written with; it also writes the online screens, and the
/// title's information box when the motif names no font for it. The stock small font
/// [`FOOTER_FONT_PATH`] writes the line along the title's bottom.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OptionsFontNeeds {
    /// The options screen's own font, [`OPTIONS_FONT_PATH`].
    pub font: FontNeed,
    /// The font for when the screen can't write with the other, [`OPTIONS_FALLBACK_FONT_PATH`].
    pub fallback: FontNeed,
    /// A small font, [`FOOTER_FONT_PATH`].
    pub small: FontNeed,
    /// How tall the screen is, in its pixels, which the font's stand-in is sized for.
    pub screen_height: u32,
}

impl OptionsFontNeeds {
    /// The fonts, for a screen `screen_height` pixels tall.
    pub fn of(screen_height: u32) -> Self {
        Self {
            font: program_font_need(
                "the options screen's font",
                OPTIONS_FONT_PATH,
                Some(options_font_height(screen_height)),
            ),
            fallback: program_font_need("the fallback font", OPTIONS_FALLBACK_FONT_PATH, None),
            small: program_font_need("the small font", FOOTER_FONT_PATH, None),
            screen_height,
        }
    }
}

/// A font of the program's own, at `path` from the content folder, opened at `height` when
/// given. What writes with it has a stand-in, so a missing one is no warning.
fn program_font_need(what: &str, path: &str, height: Option<u32>) -> FontNeed {
    FontNeed {
        file: FileNeed::new(format!("{what} {path}"), vec![path.to_string()], WhenMissing::Fallback),
        height,
    }
}

/// The files of the logo screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LogoNeeds {
    /// The logo storyboard, when the motif names one. Skipped when it
    /// can't be used: the title screen comes first then.
    pub storyboard: Option<FileNeed>,
}

impl LogoNeeds {
    pub fn of(motif: &MotifFile) -> Self {
        Self {
            storyboard: motif.files.logo_storyboard.as_ref().map(|written| {
                FileNeed::new(
                    format!("{}: the logo storyboard {written}", motif.path),
                    motif.file_candidates(written),
                    WhenMissing::Skip,
                )
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    const MOTIF: &str = "\
[Files]
spr = system.sff
snd = system.snd
logo.storyboard = logo.def
font1 = f-4x6.fnt
font2 = f-6x9.def
font3 = jg.fnt
[Title Info]
menu.item.font = 3,0,0
menu.item.active.font = 2,0,0
";

    /// A screen 720 pixels tall, as stock `mugen.cfg`'s.
    const SCREEN_HEIGHT: u32 = 720;

    fn motif(text: &str) -> MotifFile {
        MotifFile::from_text("data/mugen1/system.def", &TextFile::from_bytes(text.as_bytes()), "en")
    }

    fn candidates(need: &Option<FontNeed>) -> Vec<String> {
        need.as_ref()
            .map(|need| need.file.candidates.clone())
            .unwrap_or_default()
    }

    #[test]
    fn the_title_needs_its_sprites_sounds_and_every_font_the_motif_names() {
        let needs = TitleNeeds::of(&motif(MOTIF), SCREEN_HEIGHT);
        assert_eq!(
            needs.sprites.candidates,
            ["data/mugen1/system.sff", "system.sff", "data/system.sff"]
        );
        assert_eq!(needs.sprites.when_missing, WhenMissing::Fail);
        let sounds = needs.sounds.as_ref().expect("snd is named");
        assert_eq!(sounds.when_missing, WhenMissing::Fail);
        assert_eq!(
            sounds.candidates,
            ["data/mugen1/system.snd", "system.snd", "data/system.snd"]
        );

        // Follows Ikemen-GO: every font the motif names is loaded, font1 too, though no screen
        // writes with it.
        assert_eq!(
            candidates(&needs.fonts[1]),
            ["data/mugen1/f-4x6.fnt", "f-4x6.fnt", "data/f-4x6.fnt", "font/f-4x6.fnt"]
        );
        assert_eq!(
            candidates(&needs.fonts[2]),
            ["data/mugen1/f-6x9.def", "f-6x9.def", "data/f-6x9.def", "font/f-6x9.def"]
        );
        for number in 1..=3 {
            assert_eq!(
                needs.fonts[number].as_ref().map(|need| need.file.when_missing),
                Some(WhenMissing::Skip),
                "font{number}"
            );
        }
        let wanted = needs.fonts.iter().filter(|font| font.is_some()).count();
        assert_eq!(wanted, 3, "only the fonts it names");
    }

    #[test]
    fn a_title_backgrounds_own_sprite_file_is_looked_for_beside_the_motif_then_the_root_and_data() {
        let source = format!("{MOTIF}[TitleBGdef]\nspr = title.sff\n");
        let needs = TitleNeeds::of(&motif(&source), SCREEN_HEIGHT);
        // Follows Ikemen-GO: the title's own file in the three places any motif file is looked
        // for, then the motif's own sprite file, which takes its place when it is found nowhere.
        assert_eq!(
            needs.sprites.candidates,
            [
                "data/mugen1/title.sff",
                "title.sff",
                "data/title.sff",
                "data/mugen1/system.sff",
                "system.sff",
                "data/system.sff"
            ]
        );
        assert_eq!(
            needs.sprites.when_missing,
            WhenMissing::Fail,
            "found in neither, as without the motif's own"
        );
        let motif_sprites = needs.motif_sprites.expect("the motif's own is needed too");
        assert_eq!(motif_sprites.candidates[0], "data/mugen1/system.sff");
    }

    #[test]
    fn nothing_is_searched_for_a_sprite_file_that_is_not_named() {
        let needs = TitleNeeds::of(&motif("[Files]\n"), SCREEN_HEIGHT);
        assert!(needs.sprites.candidates.is_empty());
        assert!(needs.sounds.is_none());
        assert!(needs.fonts.iter().all(Option::is_none));
    }

    #[test]
    fn the_options_screen_needs_the_programs_fonts_and_its_backgrounds_own_sprites() {
        /// A screen as tall as stock `mugen.cfg`'s 4:3 one, and one twice as tall.
        const SCREEN_HEIGHTS: [u32; 2] = [480, 960];
        let source = format!("{MOTIF}[OptionBGdef]\nspr = options.sff\n");
        for screen_height in SCREEN_HEIGHTS {
            let needs = TitleNeeds::of(&motif(&source), screen_height);
            let fonts = &needs.options_fonts;
            assert_eq!(fonts.font.file.candidates, [OPTIONS_FONT_PATH]);
            assert_eq!(fonts.font.height, Some(options_font_height(screen_height)));
            assert_eq!(fonts.fallback.file.candidates, [OPTIONS_FALLBACK_FONT_PATH]);
            assert_eq!(fonts.fallback.height, None, "a bitmap font keeps its own size");
            assert_eq!(fonts.small.file.candidates, [FOOTER_FONT_PATH]);
            assert_eq!(fonts.screen_height, screen_height);
            for need in [&fonts.font, &fonts.fallback, &fonts.small] {
                assert_eq!(need.file.when_missing, WhenMissing::Fallback, "{}", need.file.what);
            }
            let options = needs.options_sprites.expect("the background names its own sprites");
            assert_eq!(
                options.candidates,
                ["data/mugen1/options.sff", "options.sff", "data/options.sff"]
            );
            assert_eq!(options.when_missing, WhenMissing::Skip);
        }
    }

    #[test]
    fn the_options_title_font_is_loaded_with_the_motifs() {
        let source = MOTIF.replacen("font3 = jg.fnt\n", "font3 = jg.fnt\nfont4 = arcade.def\n", 1);
        // Follows Ikemen-GO: a font the motif names is loaded whether a screen writes with it or
        // not.
        assert_eq!(
            candidates(&TitleNeeds::of(&motif(&source), SCREEN_HEIGHT).fonts[4])[0],
            "data/mugen1/arcade.def"
        );
        let source = format!("{source}[Option Info]\ntitle.font = 4,0,0\n");
        let needs = TitleNeeds::of(&motif(&source), SCREEN_HEIGHT);
        assert_eq!(candidates(&needs.fonts[4])[0], "data/mugen1/arcade.def");
    }

    #[test]
    fn the_logo_storyboard_is_skipped_when_it_cannot_be_used() {
        let needs = LogoNeeds::of(&motif(MOTIF));
        let storyboard = needs.storyboard.expect("logo.storyboard is named");
        assert_eq!(storyboard.when_missing, WhenMissing::Skip);
        assert_eq!(storyboard.candidates[0], "data/mugen1/logo.def");
        assert!(LogoNeeds::of(&motif("[Files]\n")).storyboard.is_none());
    }
}
