use std::collections::HashMap;

use mugen_file_system::{FileAnswer, FileLookup, FileRequest};
use mugen_fonts::TrueTypeFile;
use mugen_input::{ButtonSet, FrameInput, PlayerButton};

use super::*;
use mugen_screens::MainMenuOption;

mod online_leave;

/// Stands in for the host's background workers: each job the game left at its desk is done on
/// the spot and brought back, which nothing in the game does.
fn work_out_jobs(game: &mut RetroMugenGame) {
    while let Some(job) = game.move_catalogs.take_job() {
        let result = job.run();
        game.move_catalogs.complete(result);
    }
}

/// An SFF v1 file with no sprites.
fn empty_sprite_file() -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes[..12].copy_from_slice(b"ElecbyteSpr\0");
    bytes[15] = 1;
    bytes
}

/// An SFF v1 file with one sprite, a 2×1 image at 0,0 with its own palette.
fn sprite_file_with_a_standing_frame() -> Vec<u8> {
    sprite_file_of_widths(&[(mugen_sprites::SpriteId::new(0, 0), 2)])
}

/// An SFF v1 file with the given sprites, each one pixel high and as wide as given, with a
/// palette of its own: a sprite's width tells which it is.
pub(crate) fn sprite_file_of_widths(sprites: &[(mugen_sprites::SpriteId, u8)]) -> Vec<u8> {
    const FILE_HEADER_LENGTH: usize = 512;
    const SUBHEADER_LENGTH: usize = 32;
    const PCX_HEADER_LENGTH: usize = 128;
    let mut bytes = vec![0u8; FILE_HEADER_LENGTH];
    bytes[..12].copy_from_slice(b"ElecbyteSpr\0");
    bytes[15] = 1;
    bytes[20] = sprites.len() as u8; // How many images.
    bytes[24..28].copy_from_slice(&(FILE_HEADER_LENGTH as u32).to_le_bytes());
    for (index, &(id, width)) in sprites.iter().enumerate() {
        let mut pcx = vec![0u8; PCX_HEADER_LENGTH];
        pcx[0] = 10; // The PCX signature.
        pcx[1] = 5; // Its version.
        pcx[3] = 8; // Bits per pixel.
        pcx[8] = width - 1; // The last column.
        pcx[65] = 1; // Colour planes.
        pcx[66] = width; // Bytes per line.
        pcx.extend((1..=width).collect::<Vec<u8>>()); // The pixels, unencoded.
        pcx.push(12); // What a palette follows.
        pcx.extend(vec![9; 768]);
        let mut subheader = vec![0u8; SUBHEADER_LENGTH];
        let next = match index + 1 == sprites.len() {
            true => 0,
            false => bytes.len() + SUBHEADER_LENGTH + pcx.len(),
        };
        subheader[0..4].copy_from_slice(&(next as u32).to_le_bytes());
        subheader[4..8].copy_from_slice(&(pcx.len() as u32).to_le_bytes());
        subheader[12..14].copy_from_slice(&(id.group as u16).to_le_bytes());
        subheader[14..16].copy_from_slice(&(id.image as u16).to_le_bytes());
        bytes.extend(subheader);
        bytes.extend(pcx);
    }
    bytes
}

/// An SND file with no sounds.
pub(crate) fn empty_sound_file() -> Vec<u8> {
    let mut bytes = vec![0u8; 512];
    bytes[..12].copy_from_slice(b"ElecbyteSnd\0");
    bytes
}

const CONFIG: &str =
    "[Options]\nmotif = data/missing/system.def\n[Config]\nGameWidth = 640\nGameHeight = 480\n[P1 Keys]\nStart = 13\n";

const MOTIF: &str = "\
[Info]
localcoord = 320,240
[Files]
spr = system.sff
snd = system.snd
font1 = missing.fnt
[Title Info]
fadein.time = 1
fadeout.time = 1
cursor.move.snd = 100,0
[TitleBGdef]
[TitleBG 1]
type = normal
spriteno = 0,0
";

/// Answers file requests from memory, as a host would from disk.
struct Host {
    files: HashMap<&'static str, Vec<u8>>,
    requested: Vec<String>,
}

impl Host {
    fn new() -> Self {
        let mut files = HashMap::new();
        files.insert("data/mugen.cfg", CONFIG.as_bytes().to_vec());
        files.insert("data/system.def", MOTIF.as_bytes().to_vec());
        files.insert("data/system.sff", empty_sprite_file());
        files.insert("data/system.snd", empty_sound_file());
        files.insert("data/unrelated.sff", empty_sprite_file());
        Self {
            files,
            requested: Vec::new(),
        }
    }

    fn serve(&mut self, game: &mut RetroMugenGame) {
        work_out_jobs(game);
        for request in game.files.take_requests() {
            self.requested.push(request.path.clone());
            let answer = match self.files.get(request.path.as_str()) {
                Some(bytes) => FileAnswer::Found(bytes.as_slice().into()),
                None => FileAnswer::NotFound,
            };
            game.files.complete(request, answer);
        }
    }

    fn frame(&mut self, game: &mut RetroMugenGame, held: ButtonSet) -> Vec<GameEvent> {
        self.input(
            game,
            FrameInput {
                held: [held, ButtonSet::EMPTY],
                exit_held: false,
                ..FrameInput::NONE
            },
        )
    }

    fn input(&mut self, game: &mut RetroMugenGame, input: FrameInput) -> Vec<GameEvent> {
        let events = game.update(TICK, input).unwrap();
        self.serve(game);
        events
    }

    /// Presses `button` for a frame, then lets go for one, and gives what both did.
    fn tap(&mut self, game: &mut RetroMugenGame, button: PlayerButton) -> Vec<GameEvent> {
        let mut events = self.frame(game, ButtonSet::EMPTY.with(button));
        events.extend(self.frame(game, ButtonSet::EMPTY));
        events
    }
}

#[test]
fn loads_the_fallback_motif_and_only_the_files_it_needs() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    let mut loaded = false;
    for _ in 0..20 {
        loaded |= host.frame(&mut game, ButtonSet::EMPTY).contains(&GameEvent::Loaded);
    }
    assert!(loaded);
    let resources = game.resources().unwrap();
    assert_eq!(resources.motif.path, "data/system.def");
    assert_eq!(resources.space.scale, 2.0);
    assert_eq!(output_size(&resources.space), mugen_geometry::Size::new(640, 480));
    assert!(resources.fonts[1].is_none(), "a missing font is left out");
    assert!(matches!(game.screen(), Screen::Title(_)));
    assert!(!host.requested.iter().any(|path| path.contains("unrelated")));
    assert!(host.requested.contains(&"data/missing/system.def".to_string()));
}

/// Loads with `host`'s files, and gives what the options screen writes with.
fn loaded_options_fonts(host: &mut Host) -> OptionsFonts {
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        if host.frame(&mut game, ButtonSet::EMPTY).contains(&GameEvent::Loaded) {
            return game.resources().unwrap().options_fonts.clone();
        }
    }
    panic!("loading never ended; requested {:?}", host.requested);
}

/// The TrueType font `font` is, or a panic.
fn truetype(font: &mugen_fonts::Font) -> &mugen_fonts::TrueTypeFont {
    match font {
        mugen_fonts::Font::TrueType(font) => font,
        mugen_fonts::Font::Bitmap(_) => panic!("a bitmap font"),
    }
}

/// The output's height under [`CONFIG`], whose `GameHeight` it is.
const OUTPUT_HEIGHT: u32 = 480;

#[test]
fn without_its_font_the_options_screen_writes_with_a_stand_in_for_the_output_screen() {
    use mugen_screens::{options_font_stand_in, FOOTER_FONT_PATH, OPTIONS_FALLBACK_FONT_PATH, OPTIONS_FONT_PATH};
    let mut host = Host::new();
    let fonts = loaded_options_fonts(&mut host);
    for path in [OPTIONS_FONT_PATH, OPTIONS_FALLBACK_FONT_PATH, FOOTER_FONT_PATH] {
        assert!(
            host.requested.iter().any(|requested| requested == path),
            "{path} is asked for: {:?}",
            host.requested
        );
    }
    assert_eq!(
        *fonts.font,
        mugen_fonts::Font::TrueType(options_font_stand_in(OUTPUT_HEIGHT)),
        "the stand-in, at the output's size"
    );
    assert!(
        fonts.fallback.is_none() && fonts.small.is_none(),
        "the content has neither"
    );
}

#[test]
fn the_options_screen_asks_for_the_programs_fonts_and_goes_without_those_the_content_lacks() {
    let mut host = Host::new();
    let fonts = loaded_options_fonts(&mut host);
    for path in [
        mugen_screens::OPTIONS_FONT_PATH,
        mugen_screens::OPTIONS_FALLBACK_FONT_PATH,
    ] {
        let asked = host.requested.iter().filter(|requested| *requested == path).count();
        assert_eq!(asked, 1, "{path} is asked for once: {:?}", host.requested);
    }
    assert!(fonts.fallback.is_none(), "the content lacks the fallback font");
    assert!(fonts.small.is_none(), "and the small one");
    truetype(&fonts.font);
}

#[test]
fn the_options_font_opens_at_the_screens_height_keeping_its_spacing_and_offset() {
    use mugen_fonts::{BankType, FontVersion2Definition, FontVersion2Kind};
    use mugen_geometry::{IVec2, Size};
    let mut host = Host::new();
    host.files.insert(
        mugen_screens::OPTIONS_FONT_PATH,
        b"[FNT v2]\nfntversion = 2,00\n[Def]\nType = truetype\nSize = 8,16\nSpacing = 3,2\nOffset = 1,-1\n\
          File = written.ttf\nBlend = 0\n"
            .to_vec(),
    );
    host.files.insert("font/written.ttf", b"outlines".to_vec());
    let fonts = loaded_options_fonts(&mut host);
    let font = truetype(&fonts.font);
    let height = mugen_screens::options_font_height(OUTPUT_HEIGHT);
    // Only its height follows the screen; its width keeps the written size's proportion.
    let written = FontVersion2Definition {
        size: Size::new(8, 16),
        spacing: IVec2::new(3, 2),
        offset: IVec2::new(1, -1),
        bank_type: BankType::Palette,
        kind: FontVersion2Kind::TrueType {
            font_file: "written.ttf".to_string(),
            smooth: false,
        },
    };
    assert_eq!(font.size, written.with_height(Some(height)).size);
    assert_eq!(font.size.height, height);
    assert_eq!(
        (font.spacing, font.offset, font.smooth),
        (IVec2::new(3, 2), IVec2::new(1, -1), false)
    );
    assert!(matches!(font.file, TrueTypeFile::Read { .. }), "{:?}", font.file);
}

#[test]
fn an_options_font_that_cant_be_read_gives_way_to_the_stand_in() {
    let mut host = Host::new();
    host.files
        .insert(mugen_screens::OPTIONS_FONT_PATH, b"\xff\xfe not a font".to_vec());
    let fonts = loaded_options_fonts(&mut host);
    assert_eq!(
        *fonts.font,
        mugen_fonts::Font::TrueType(mugen_screens::options_font_stand_in(OUTPUT_HEIGHT))
    );
}

/// Moves the title's cursor down to `item` and chooses it, then lets the fade-out end.
fn choose_on_the_title(host: &mut Host, game: &mut RetroMugenGame, item: MainMenuOption) -> Vec<GameEvent> {
    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    for _ in 0..MainMenuOption::ALL.len() {
        let Screen::Title(state) = game.screen() else {
            panic!("the title")
        };
        if game.resources().unwrap().motif.title.menu.items[state.selected].kind == item {
            break;
        }
        host.frame(game, down);
        host.frame(game, ButtonSet::EMPTY);
    }
    let mut events = host.frame(game, ButtonSet::EMPTY.with(PlayerButton::Start));
    for _ in 0..3 {
        events.extend(host.frame(game, ButtonSet::EMPTY));
    }
    events
}

#[test]
fn choosing_exit_quits_options_opens_its_screen_and_modes_their_select_screens() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    let events = choose_on_the_title(&mut host, &mut game, MainMenuOption::Options);
    assert!(matches!(game.screen(), Screen::Options(_)), "{:?}", game.screen());
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, GameEvent::StopMusic | GameEvent::PlayMusic { .. })),
        "the title's music plays on: {events:?}"
    );
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }

    let events = choose_on_the_title(&mut host, &mut game, MainMenuOption::Exit);
    assert!(events.contains(&GameEvent::Quit));

    // Team versus, team arcade, team co-op, survival, survival co-op and training leave the title
    // for their select screens: team arcade, survival and training on the side of the player who
    // chose them, the co-op modes on the first.
    let team_modes = [
        (MainMenuOption::TeamVersus, mugen_screens::SelectMode::TeamVersus),
        (
            MainMenuOption::TeamArcade,
            mugen_screens::SelectMode::TeamArcade { side: 0 },
        ),
        (
            MainMenuOption::TeamCoop,
            mugen_screens::SelectMode::TeamCoop { side: 0 },
        ),
        (
            MainMenuOption::Survival,
            mugen_screens::SelectMode::Survival { side: 0 },
        ),
        (
            MainMenuOption::SurvivalCoop,
            mugen_screens::SelectMode::SurvivalCoop { side: 0 },
        ),
        (
            MainMenuOption::Training,
            mugen_screens::SelectMode::Training { side: 0 },
        ),
    ];
    for (item, mode) in team_modes {
        let mut host = Host::new();
        let mut game = RetroMugenGame::new(1);
        for _ in 0..20 {
            host.frame(&mut game, ButtonSet::EMPTY);
        }
        choose_on_the_title(&mut host, &mut game, item);
        assert_eq!(game.state().mode, mode);
        assert!(!matches!(game.screen(), Screen::Title(_)), "{:?}", game.screen());
    }
}

/// A player who switched their controls off still moves the title through the menu fallback,
/// which nothing but the title reads.
#[test]
fn the_title_takes_the_menu_fallback_and_nothing_else_does() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    let mut fallback_frame = |game: &mut RetroMugenGame, buttons: ButtonSet| {
        let events = game
            .update(
                TICK,
                FrameInput {
                    menu_fallback_held: [buttons, ButtonSet::EMPTY],
                    ..FrameInput::NONE
                },
            )
            .unwrap();
        host.serve(game);
        events
    };
    // Up from the first item wraps round to Exit.
    fallback_frame(&mut game, ButtonSet::EMPTY.with(PlayerButton::Up));
    assert!(game.state().input.players[0].held.is_empty(), "not in what fights read");
    assert!(game.state().fallback_menu_input.players[0].is_held(PlayerButton::Up));
    assert!(
        game.state().menu_input.players[0].held.is_empty(),
        "nor in what other menus read"
    );
    fallback_frame(&mut game, ButtonSet::EMPTY);
    let mut events = fallback_frame(&mut game, ButtonSet::EMPTY.with(PlayerButton::Start));
    for _ in 0..3 {
        events.extend(fallback_frame(&mut game, ButtonSet::EMPTY));
    }
    assert!(events.contains(&GameEvent::Quit));
}

const LOGO: &str = "\
[SceneDef]
spr = logo.sff
snd = logo.snd
[Scene 0]
end.time = 10
";

/// A request the slow host has not answered yet.
struct Delayed {
    request: FileRequest,
    frames_left: u32,
}

/// Answers like a web host on a slow connection: each request takes one
/// to three frames, later requests may be answered first, and the paths
/// in `failing` fail to fetch.
struct SlowHost {
    files: HashMap<&'static str, Vec<u8>>,
    failing: Vec<&'static str>,
    in_flight: Vec<Delayed>,
    requested: Vec<String>,
}

/// The longest a slow host takes to answer, in frames.
const SLOWEST_ANSWER: u32 = 3;

impl SlowHost {
    fn new() -> Self {
        let mut files = Host::new().files;
        let motif = MOTIF.replace("[Files]\n", "[Files]\nlogo.storyboard = logo.def\n");
        files.insert("data/system.def", motif.into_bytes());
        files.insert("data/logo.def", LOGO.as_bytes().to_vec());
        files.insert("data/logo.sff", empty_sprite_file());
        files.insert("data/logo.snd", empty_sound_file());
        Self {
            files,
            failing: Vec::new(),
            in_flight: Vec::new(),
            requested: Vec::new(),
        }
    }

    fn answer(&self, path: &str) -> FileAnswer {
        if self.failing.contains(&path) {
            return FileAnswer::Failed("HTTP 503".to_string());
        }
        match self.files.get(path) {
            Some(bytes) => FileAnswer::Found(bytes.as_slice().into()),
            None => FileAnswer::NotFound,
        }
    }

    fn frame(&mut self, game: &mut RetroMugenGame) -> Result<Vec<GameEvent>, LoadError> {
        let events = game.update(TICK, FrameInput::default())?;
        work_out_jobs(game);
        for request in game.files.take_requests() {
            self.requested.push(request.path.clone());
            // Delays of 3, 2, 1, 3… frames: a later request often arrives first.
            let frames_left = SLOWEST_ANSWER - self.requested.len() as u32 % SLOWEST_ANSWER;
            self.in_flight.push(Delayed { request, frames_left });
        }
        for delayed in &mut self.in_flight {
            delayed.frames_left -= 1;
        }
        let mut index = self.in_flight.len();
        while index > 0 {
            index -= 1;
            if self.in_flight[index].frames_left == 0 {
                let Delayed { request, .. } = self.in_flight.remove(index);
                let answer = self.answer(&request.path);
                game.files.complete(request, answer);
            }
        }
        Ok(events)
    }

    /// Runs frames until loading ends, and returns how it ended.
    fn load(&mut self, game: &mut RetroMugenGame) -> Result<(), LoadError> {
        for _ in 0..100 {
            if self.frame(game)?.contains(&GameEvent::Loaded) {
                return Ok(());
            }
        }
        panic!("loading never ended; requested {:?}", self.requested);
    }
}

#[test]
fn loads_when_answers_arrive_late_and_out_of_order() {
    let mut host = SlowHost::new();
    let mut game = RetroMugenGame::new(1);
    game.files = mugen_file_system::FileCache::recording();
    host.load(&mut game).unwrap();
    let resources = game.resources().unwrap();
    let logo = resources.logo.as_ref().expect("the logo is loaded");
    assert!(logo.sounds.is_some());
    assert!(matches!(game.screen(), Screen::Logo(_)));
    let history: Vec<&str> = game
        .files
        .history()
        .iter()
        .map(|request| request.path.as_str())
        .collect();
    assert_eq!(history, host.requested, "every request is in the history");
    assert!(!host.requested.iter().any(|path| path.contains("unrelated")));
}

#[test]
fn text_files_are_released_once_read_and_sprite_files_are_kept() {
    let mut host = SlowHost::new();
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    assert!(matches!(game.files.file("data/system.sff"), FileLookup::Ready(_)));
    for text_file in ["data/mugen.cfg", "data/system.def", "data/logo.def"] {
        assert!(
            matches!(game.files.file(text_file), FileLookup::Pending),
            "{text_file} is no longer in the cache"
        );
    }
}

#[test]
fn a_failed_fetch_of_the_configured_motif_stops_loading_instead_of_falling_back() {
    let mut host = SlowHost::new();
    host.failing.push("data/missing/system.def");
    let mut game = RetroMugenGame::new(1);
    let error = host.load(&mut game).unwrap_err();
    assert!(matches!(&error, LoadError::FetchFailed { path, .. } if path == "data/missing/system.def"));
    assert!(error.to_string().contains("HTTP 503"));
    assert!(!host.requested.contains(&"data/system.def".to_string()));
}

#[test]
fn a_title_background_whose_own_sprite_file_is_missing_draws_from_the_motifs() {
    let mut host = Host::new();
    let motif = MOTIF.replace("[TitleBGdef]\n", "[TitleBGdef]\nspr = missing-title.sff\n");
    host.files.insert("data/system.def", motif.into_bytes());
    let mut game = RetroMugenGame::new(1);
    let mut loaded = false;
    for _ in 0..20 {
        loaded |= host.frame(&mut game, ButtonSet::EMPTY).contains(&GameEvent::Loaded);
    }
    assert!(loaded, "the title loads");
    assert!(matches!(game.screen(), Screen::Title(_)));
    let looked_for = |path: &str| host.requested.iter().position(|requested| requested == path);
    let own = looked_for("data/missing-title.sff").expect("its own was looked for");
    let motifs = looked_for("data/system.sff").expect("then the motif's");
    assert!(own < motifs, "{:?}", host.requested);
}

#[test]
fn a_broken_logo_is_skipped_and_the_title_comes_first() {
    let mut host = SlowHost::new();
    host.files.insert("data/logo.sff", b"not a sprite file".to_vec());
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    assert!(game.resources().unwrap().logo.is_none());
    assert!(matches!(game.screen(), Screen::Title(_)));
}

#[test]
fn a_logo_whose_sound_file_is_missing_plays_without_sound() {
    let mut host = SlowHost::new();
    host.files.remove("data/logo.snd");
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    let logo = game.resources().unwrap().logo.as_ref().expect("it still plays");
    assert!(logo.sounds.is_none());
}

/// The warnings of `frames` frames.
fn warnings_over(host: &mut SlowHost, game: &mut RetroMugenGame, frames: usize) -> Vec<String> {
    let mut warnings = Vec::new();
    for _ in 0..frames {
        for event in host.frame(game).unwrap() {
            if let GameEvent::Warning(warning) = event {
                warnings.push(warning);
            }
        }
    }
    warnings
}

#[test]
fn a_search_reports_once_what_it_went_without_and_nothing_it_found_in_a_later_place() {
    let mut host = SlowHost::new();
    host.files.remove("data/logo.snd");
    let mut game = RetroMugenGame::new(1);
    let warnings = warnings_over(&mut host, &mut game, 100);
    assert!(game.resources().is_some());
    // Follows Ikemen-GO, which loads every font a motif names: the font no place has is told of
    // once too.
    assert_eq!(
        warnings,
        [
            "data/system.def: font1 missing.fnt is missing, so it is left out; looked for data/missing.fnt, \
             missing.fnt, font/missing.fnt",
            "the sound file of data/logo.def is missing, so it is left out; looked for data/logo.snd, logo.snd"
        ],
        "the motif, missing from its first place and found in its second, is no warning"
    );
    assert!(host.requested.contains(&"data/missing/system.def".to_string()));
}

/// The logo with a scene whose background names `spr = sky/sky.sff` of its own, beside the
/// logo's `.def`.
fn logo_with_its_own_background_file(host: &mut SlowHost) {
    let logo = format!("{LOGO}bg.name = Sky\n[SkyDef]\nspr = sky/sky.sff\n[Sky 0]\ntype = normal\nspriteno = 1,0\n");
    host.files.insert("data/logo.def", logo.into_bytes());
}

#[test]
fn a_storyboard_backgrounds_own_sprite_file_is_read_from_the_storyboards_folder() {
    let mut host = SlowHost::new();
    logo_with_its_own_background_file(&mut host);
    host.files.insert(
        "data/sky/sky.sff",
        sprite_file_of_widths(&[(mugen_sprites::SpriteId::new(1, 0), 3)]),
    );
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    let logo = game.resources().unwrap().logo.as_ref().expect("the logo plays");
    let scene = &logo.definition.scenes[0];
    let sprites = logo.background_sprites_of(scene);
    let sky = sprites.decode(mugen_sprites::SpriteId::new(1, 0)).unwrap();
    assert_eq!(sky.size.width, 3, "drawn from sky.sff, not logo.sff");
    let asked = host.requested.iter().filter(|path| *path == "data/sky/sky.sff").count();
    assert_eq!(asked, 1);
    assert!(
        !host
            .requested
            .iter()
            .any(|path| path.ends_with("/sky.sff") && path != "data/sky/sky.sff"),
        "looked for nowhere else: {:?}",
        host.requested
    );
}

#[test]
fn a_finished_logo_lets_go_of_its_backgrounds_sprite_file() {
    let mut host = SlowHost::new();
    logo_with_its_own_background_file(&mut host);
    host.files.insert(
        "data/sky/sky.sff",
        sprite_file_of_widths(&[(mugen_sprites::SpriteId::new(1, 0), 3)]),
    );
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    assert!(matches!(game.files.file("data/sky/sky.sff"), FileLookup::Ready(_)));
    let mut finished = false;
    for _ in 0..100 {
        finished |= host.frame(&mut game).unwrap().contains(&GameEvent::LogoFinished);
        if finished {
            break;
        }
    }
    assert!(finished, "the logo ends");
    for path in ["data/sky/sky.sff", "data/logo.sff"] {
        assert!(
            matches!(game.files.file(path), FileLookup::Pending),
            "{path} is no longer in the cache"
        );
    }
}

#[test]
fn a_storyboard_whose_backgrounds_sprite_file_is_missing_is_left_out() {
    let mut host = SlowHost::new();
    logo_with_its_own_background_file(&mut host);
    let mut game = RetroMugenGame::new(1);
    host.load(&mut game).unwrap();
    assert!(game.resources().unwrap().logo.is_none(), "it doesn't play");
    assert!(matches!(game.screen(), Screen::Title(_)));
}

const VERSUS_MOTIF: &str = "\
[Info]
localcoord = 320,240
[Files]
spr = system.sff
snd = system.snd
select = select.def
fight = fight.def
[Title Info]
fadein.time = 1
fadeout.time = 1
[TitleBGdef]
[TitleBG 1]
type = normal
spriteno = 0,0
[Select Info]
fadein.time = 1
fadeout.time = 1
rows = 1
columns = 3
cell.size = 20,20
cell.random.switchtime = 2
p2.cursor.startcell = 0,1
[VS Screen]
time = 3
fadein.time = 1
fadeout.time = 1
";

const SELECT_FILE: &str = "\
[Characters]
one, stages/a.def
two, stages/a.def, trailing = 1,
randomselect
[ExtraStages]
stages/missing.def
";

/// A character's sprite file with one sprite: reads end soon, wherever they are.
const PORTRAIT_FILE: &str = "chars/one/one.sff";

/// How the sprite file parts of a run arrive.
#[derive(Clone, Copy, PartialEq)]
enum PortraitArrival {
    Immediately,
    AfterFrames(u32),
    Never,
}

/// A host for a whole versus session, whose character sprite files arrive as told.
struct SessionHost {
    files: HashMap<String, Vec<u8>>,
    arrival: PortraitArrival,
    late: Vec<Delayed>,
    /// A file whose answer stays on its way until let through.
    held_back: Option<&'static str>,
    /// Files whose fetch fails, as a server error would.
    failing: Vec<String>,
    requested: Vec<String>,
    /// What its background workers do with the game's jobs.
    workers: StandInWorkers,
}

/// What a [`SessionHost`]'s background workers do with the jobs the game leaves at its desk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StandInWorkers {
    /// Each job is done and brought back.
    Working,
    /// Each fails at its job, as a worker that panicked does.
    Failing,
    /// There are none to take a job, and the host hasn't said so.
    Absent,
}

impl SessionHost {
    fn new(arrival: PortraitArrival) -> Self {
        let mut files: HashMap<String, Vec<u8>> = Host::new()
            .files
            .into_iter()
            .map(|(path, bytes)| (path.to_string(), bytes))
            .collect();
        files.insert("data/system.def".to_string(), VERSUS_MOTIF.as_bytes().to_vec());
        files.insert("data/select.def".to_string(), SELECT_FILE.as_bytes().to_vec());
        files.insert(
            "chars/one/one.def".to_string(),
            b"[Info]\nname = One\n[Files]\nsprite = one.sff\nanim = one.air\ncns = one.cns\nst = one.cns\ncmd = one.cmd\npal1 = a.act\n".to_vec(),
        );
        files.insert(
            "chars/two/two.def".to_string(),
            b"[Info]\nname = Two\n[Files]\nsprite = two.sff\nanim = two.air\ncns = two.cns\nst = two.cns\ncmd = two.cmd\npal1 = a.act\npal3 = c.act\n".to_vec(),
        );
        files.insert("stages/a.def".to_string(), b"[Info]\nname = A\n".to_vec());
        files.insert(PORTRAIT_FILE.to_string(), empty_sprite_file());
        files.insert("chars/two/two.sff".to_string(), empty_sprite_file());
        Self {
            files,
            arrival,
            late: Vec::new(),
            held_back: None,
            failing: Vec::new(),
            requested: Vec::new(),
            workers: StandInWorkers::Working,
        }
    }

    fn carry_jobs(&self, game: &mut RetroMugenGame) {
        match self.workers {
            StandInWorkers::Working => work_out_jobs(game),
            StandInWorkers::Failing => {
                while let Some(job) = game.move_catalogs.take_job() {
                    game.move_catalogs.fail(job.tag, "panicked: asked to".to_string());
                }
            }
            StandInWorkers::Absent => {}
        }
    }

    fn answer(&self, request: &FileRequest) -> FileAnswer {
        if self.failing.contains(&request.path) {
            return FileAnswer::Failed("HTTP 503".to_string());
        }
        let Some(bytes) = self.files.get(&request.path) else {
            return FileAnswer::NotFound;
        };
        match request.range {
            None => FileAnswer::Found(bytes.as_slice().into()),
            Some(range) if range.start > bytes.len() as u64 => FileAnswer::PastEnd,
            Some(range) => FileAnswer::FoundRange(mugen_file_system::RangeBytes {
                start: range.start,
                bytes: bytes[range.start as usize..range.end().min(bytes.len() as u64) as usize].into(),
                file_length: Some(bytes.len() as u64),
            }),
        }
    }

    fn frame(&mut self, game: &mut RetroMugenGame, input: FrameInput) -> Vec<GameEvent> {
        let events = game.update(TICK, input).unwrap();
        self.carry_jobs(game);
        // Parts of files asked for while the session loads are its own, not portraits: the start
        // of each sprite file, for the palettes it lists. They come as whole files do.
        let portraits_asked = game.session().is_some();
        for request in game.files.take_requests() {
            self.requested.push(request.path.clone());
            let frames_left = match (request.range.is_some() && portraits_asked, self.arrival) {
                _ if self.held_back == Some(request.path.as_str()) => u32::MAX,
                (false, _) | (true, PortraitArrival::Immediately) => 0,
                (true, PortraitArrival::AfterFrames(frames)) => frames,
                (true, PortraitArrival::Never) => u32::MAX,
            };
            self.late.push(Delayed { request, frames_left });
        }
        let mut index = 0;
        while index < self.late.len() {
            if self.late[index].frames_left == 0 {
                let Delayed { request, .. } = self.late.remove(index);
                let answer = self.answer(&request);
                game.files.complete(request, answer);
            } else {
                self.late[index].frames_left = self.late[index].frames_left.saturating_sub(1);
                index += 1;
            }
        }
        events
    }
}

/// The input of each frame of a whole visit to the screens: to the select screen, a
/// look at the random cell, choices, the versus screen, and back.
fn session_script() -> Vec<FrameInput> {
    let held = |first: &[PlayerButton], second: &[PlayerButton]| {
        let set = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        FrameInput {
            held: [set(first), set(second)],
            exit_held: false,
            ..FrameInput::NONE
        }
    };
    let idle = held(&[], &[]);
    let mut script = vec![idle; 20];
    script.extend([held(&[PlayerButton::Down], &[]), idle]);
    script.extend([held(&[PlayerButton::Start], &[]), idle]);
    script.extend(vec![idle; 10]);
    script.extend([held(&[PlayerButton::Right], &[]), idle]);
    script.extend([held(&[PlayerButton::Right], &[]), idle]);
    script.extend(vec![idle; 9]);
    script.extend([held(&[PlayerButton::A], &[]), idle]);
    script.extend([held(&[PlayerButton::Left], &[]), idle]);
    script.extend([held(&[], &[PlayerButton::B]), idle]);
    script.extend([held(&[PlayerButton::C], &[]), idle]);
    script.extend(vec![idle; 40]);
    script
}

/// All a character needs of its constants, and a state.
const CHARACTER_CONSTANTS: &[u8] = b"[Data]
life = 1000
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
[Size]
xscale = .5
ground.back = 15
ground.front = 16
air.back = 12
air.front = 12
[Velocity]
walk.fwd = 2.4
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
[Statedef 0]
[State 0, 1]
type = Null
trigger1 = 1
";

/// A command, and states of its own as a `.cmd` file has to have.
const CHARACTER_COMMANDS: &[u8] = b"[Command]
name = \"holdfwd\"
command = /$F
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = command = \"holdfwd\"
";

/// What a fight reads, as [`SessionHost`] answers it.
fn add_fight_files(files: &mut HashMap<String, Vec<u8>>) {
    files.insert(
        "data/fight.def".to_string(),
        b"[Files]\nsff = fight.sff\nsnd = fight.snd\nfont2 = num.fnt\nfont3 = unused.fnt\n[Time]\ncounter.font = 2,0,0\n"
            .to_vec(),
    );
    files.insert("data/fight.sff".to_string(), empty_sprite_file());
    files.insert(
        "stages/a.def".to_string(),
        b"[Info]\nname = A\n[Music]\nbgmusic = sound/a.mp3\n[BGdef]\nspr = a.sff\n".to_vec(),
    );
    files.insert("stages/a.sff".to_string(), empty_sprite_file());
    for character in ["one", "two"] {
        files.insert(
            format!("chars/{character}/{character}.air"),
            b"[Begin Action 0]\n0,0, 0,0, 5\n[Begin Action 200]\n200,0, 0,0, 5\n".to_vec(),
        );
        files.insert(
            format!("chars/{character}/{character}.cns"),
            CHARACTER_CONSTANTS.to_vec(),
        );
        files.insert(
            format!("chars/{character}/{character}.cmd"),
            CHARACTER_COMMANDS.to_vec(),
        );
        files.insert(
            format!("chars/{character}/{character}.sff"),
            sprite_file_with_a_standing_frame(),
        );
    }
    files.insert("chars/one/a.act".to_string(), vec![7; 768]);
    files.insert("chars/two/a.act".to_string(), vec![8; 768]);
    files.insert("chars/two/c.act".to_string(), vec![9; 768]);
}

/// Plays `script`, with the host answering.
fn play(host: &mut SessionHost, game: &mut RetroMugenGame, script: &[FrameInput]) -> Vec<GameEvent> {
    script.iter().flat_map(|input| host.frame(game, *input)).collect()
}

fn idle_frames(frames: usize) -> Vec<FrameInput> {
    vec![FrameInput::default(); frames]
}

const EXIT: FrameInput = FrameInput {
    held: [ButtonSet::EMPTY, ButtonSet::EMPTY],
    exit_held: true,
    ..FrameInput::NONE
};

/// A session up to the fight, with the fight's files answered.
fn fight_script() -> Vec<FrameInput> {
    let mut script = session_script();
    script.extend(idle_frames(40));
    script
}

/// Common states with one state, as a `stcommon` file has.
const COMMON_STATES: &[u8] = b"[Statedef 5900]\n[State 5900, 1]\ntype = Null\ntrigger1 = 1\n";

/// A fight whose files are written by name only, in a motif kept in `data/skin` whose
/// `fight.def` is in `data/bars`: each is in both `data/skin` and `data/`, and the motif's is
/// taken.
#[test]
fn a_fights_files_are_found_beside_the_motif_before_the_root_and_data() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let motif = host.files.remove("data/system.def").unwrap();
    let motif = String::from_utf8(motif)
        .unwrap()
        .replace("fight = fight.def", "fight = bars/fight.def");
    host.files
        .insert("data/skin/system.def".to_string(), motif.into_bytes());
    let config = CONFIG.replace("data/missing/system.def", "data/skin/system.def");
    host.files.insert("data/mugen.cfg".to_string(), config.into_bytes());
    host.files.remove("data/fight.def");
    host.files.remove("data/fight.sff");
    host.files.insert(
        "data/bars/fight.def".to_string(),
        b"[Files]\nsff = shared.sff\nsnd = shared.snd\nfont2 = shared.fnt\n[Time]\ncounter.font = 2,0,0\n".to_vec(),
    );
    for folder in ["data/skin", "data"] {
        host.files.insert(format!("{folder}/shared.sff"), empty_sprite_file());
        host.files.insert(format!("{folder}/shared.snd"), empty_sound_file());
        host.files
            .insert(format!("{folder}/common1.cns"), COMMON_STATES.to_vec());
    }
    // Both sides fight as the second character.
    let two = host.files.remove("chars/two/two.def").unwrap();
    let two = String::from_utf8(two)
        .unwrap()
        .replace("[Files]\n", "[Files]\nstcommon = common1.cns\n");
    host.files.insert("chars/two/two.def".to_string(), two.into_bytes());
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    let requested = |path: &str| host.requested.iter().position(|requested| requested == path);
    for name in ["shared.sff", "shared.snd"] {
        assert!(
            requested(&format!("data/bars/{name}")).is_some(),
            "beside fight.def first"
        );
        assert!(
            requested(&format!("data/skin/{name}")).is_some(),
            "then beside the motif"
        );
        assert_eq!(requested(&format!("data/{name}")), None, "found, so data/ isn't asked");
    }
    // `stcommon` is looked for beside the character, at the root, then beside the motif, where it
    // is found.
    let common_order: Vec<_> = ["chars/two/common1.cns", "common1.cns", "data/skin/common1.cns"]
        .iter()
        .map(|path| requested(path).unwrap_or_else(|| panic!("{path} asked for")))
        .collect();
    assert!(common_order.is_sorted(), "{common_order:?}");
    assert_eq!(requested("data/common1.cns"), None, "found, so data/ isn't asked");
    // A font found nowhere is asked for everywhere a font is looked for, in order.
    let font_order: Vec<_> = [
        "data/bars/shared.fnt",
        "data/skin/shared.fnt",
        "shared.fnt",
        "data/shared.fnt",
        "font/shared.fnt",
    ]
    .iter()
    .map(|path| requested(path).unwrap_or_else(|| panic!("{path} asked for")))
    .collect();
    assert!(font_order.is_sorted(), "{font_order:?}");
}

/// A fight whose `fight.def` names `font7 = special.def`, with `fight_def` after `[Files]` and
/// `motif` added to the motif: whether font 7 is loaded, and how many times its file is asked for.
fn special_font_of_a_fight(fight_def: &str, motif: &str) -> (bool, usize) {
    special_font_of_a_fight_whose_fetch(fight_def, motif, false)
}

/// The same, the fetch of `special.def` failing when `fails`: a failed fetch stops loading, so
/// the fight starts only if the font isn't asked for.
fn special_font_of_a_fight_whose_fetch(fight_def: &str, motif: &str, fails: bool) -> (bool, usize) {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    if fails {
        host.failing.push("data/special.def".to_string());
    }
    add_fight_files(&mut host.files);
    host.files.insert(
        "data/fight.def".to_string(),
        format!("[Files]\nsff = fight.sff\nsnd = fight.snd\nfont3 = unused.fnt\nfont7 = special.def\n{fight_def}")
            .into_bytes(),
    );
    host.files.insert(
        "data/special.def".to_string(),
        b"[FNT v2]\n[Def]\nType = bitmap\nSize = 8,8\nFile = special.sff\n".to_vec(),
    );
    host.files.insert("data/special.sff".to_string(), empty_sprite_file());
    host.files.insert(
        "data/system.def".to_string(),
        format!("{VERSUS_MOTIF}{motif}").into_bytes(),
    );
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    assert!(
        !host.requested.iter().any(|path| path.ends_with("unused.fnt")),
        "a font nothing draws with isn't read"
    );
    let asked = host
        .requested
        .iter()
        .filter(|path| path.ends_with("special.def"))
        .count();
    (game.fight().unwrap().fonts[7].is_some(), asked)
}

#[test]
fn a_font_only_the_timers_background_writes_with_is_loaded_once() {
    assert_eq!(
        special_font_of_a_fight("[Time]\nbg.font = 7,0,0\nbg.text = READY\n", ""),
        (true, 1)
    );
}

#[test]
fn a_font_only_the_continue_screen_writes_with_is_loaded_with_the_fights() {
    let continue_screen = "[Continue Screen]\nenabled = 1\ncontinue.font = 7,0,0\ncontinue.text = CONTINUE?\n";
    assert_eq!(special_font_of_a_fight("", continue_screen), (true, 1));
    let turned_off = continue_screen.replace("enabled = 1", "enabled = 0");
    assert_eq!(
        special_font_of_a_fight("", &turned_off),
        (false, 0),
        "a continue screen that is off writes nothing"
    );
    assert_eq!(special_font_of_a_fight("", ""), (false, 0), "nothing writes with it");
    // Follows Ikemen-GO: an answer given a font and no text is still drawn with that font, so the
    // font is loaded.
    let answers = "[Continue Screen]\nenabled = 1\nyes.font = 7,0,0\nyes.active.font = 7,0,0\n\
                   no.font = 7,0,0\nno.active.font = 7,0,0\n";
    assert_eq!(special_font_of_a_fight("", answers), (true, 1));
}

#[test]
fn a_font_only_a_power_bars_mid_writes_with_is_loaded_once() {
    // Follows Ikemen-GO: a power bar draws its mid, as a life bar does.
    assert_eq!(
        special_font_of_a_fight("[Powerbar]\np1.mid.font = 7,0,0\np1.mid.text = MID\n", ""),
        (true, 1)
    );
}

#[test]
fn a_font_only_what_is_never_drawn_writes_with_isnt_asked_for() {
    // Follows Ikemen-GO: a Turns fight shows the names of its first two players only, so a third
    // player's name is read and never drawn.
    assert_eq!(
        special_font_of_a_fight("[Turns Name]\np3.name.font = 7,0,0\n", ""),
        (false, 0),
        "a Turns third player's name is never drawn"
    );
}

/// A motif whose grid shows 9000,1, whose first face shows 9000,0 and whose versus screen names
/// 9000,2 reads those of the first character, the one a cursor starts on.
#[test]
fn the_portraits_read_are_the_sprites_the_motif_names() {
    use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces, LARGE_PORTRAIT, SMALL_PORTRAIT};
    use mugen_sprites::SpriteId;
    const THIRD_PORTRAIT: SpriteId = SpriteId::new(9000, 2);
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let motif = VERSUS_MOTIF
        .replace(
            "[Select Info]\n",
            "[Select Info]\nportrait.spr = 9000,1\np1.face.spr = 9000,0\np2.face.spr = 9000,0\n",
        )
        .replace("[VS Screen]\n", "[VS Screen]\np1.spr = 9000,2\np2.spr = 9000,2\n");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    // Told apart by their widths.
    host.files.insert(
        PORTRAIT_FILE.to_string(),
        sprite_file_of_widths(&[(SMALL_PORTRAIT, 1), (LARGE_PORTRAIT, 2), (THIRD_PORTRAIT, 3)]),
    );
    let mut game = RetroMugenGame::new(7);
    let events = play(&mut host, &mut game, &session_script()[..40]);
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    let mut loaded: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Portrait(PortraitChange::Loaded {
                character: CharacterReference(0),
                kind,
                sprite,
            }) => Some((*kind, sprite.size.width)),
            _ => None,
        })
        .collect();
    loaded.sort_by_key(|&(_, width)| width);
    // For both players at once, though only the first one's cursor is on the character.
    let faces = LargePortraitPlaces::from_iter([0, 1].map(LargePortraitPlace::Face));
    let versus = LargePortraitPlaces::from_iter([0, 1].map(LargePortraitPlace::Versus));
    assert_eq!(
        loaded,
        [
            (PortraitKind::Large(faces), 1),
            (PortraitKind::Small(LARGE_PORTRAIT), 2),
            (PortraitKind::Large(versus), 3),
        ]
    );
}

/// The first player picks before the second one's cursor comes to another character, and the
/// second player goes back to the title while the screen fades out to the match.
#[test]
fn a_portrait_is_read_only_for_the_places_that_may_still_change() {
    use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces, LARGE_PORTRAIT, SMALL_PORTRAIT};
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let both_start_on_the_first = VERSUS_MOTIF.replace("p2.cursor.startcell = 0,1", "p2.cursor.startcell = 0,0");
    let motif = both_start_on_the_first.replace("fadeout.time = 1\nrows", "fadeout.time = 30\nrows");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    for path in [PORTRAIT_FILE, "chars/two/two.sff"] {
        host.files.insert(
            path.to_string(),
            sprite_file_of_widths(&[(SMALL_PORTRAIT, 1), (LARGE_PORTRAIT, 2)]),
        );
    }
    let press = |player: usize, button: PlayerButton| {
        let mut input = FrameInput::NONE;
        input.held[player] = ButtonSet::EMPTY.with(button);
        input
    };
    // To the select screen.
    let mut script = session_script()[..34].to_vec();
    for input in [
        press(0, PlayerButton::A),
        press(1, PlayerButton::Right),
        press(1, PlayerButton::A),
        press(1, PlayerButton::A),
        EXIT,
    ] {
        script.push(input);
        script.extend(idle_frames(8));
    }
    script.extend(idle_frames(40));
    let mut game = RetroMugenGame::new(7);
    let events = play(&mut host, &mut game, &script);
    assert!(matches!(game.screen(), Screen::Title(_)), "{:?}", game.screen());
    let read: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Portrait(PortraitChange::Loaded {
                character,
                kind: PortraitKind::Large(places),
                ..
            }) => Some((*character, *places)),
            _ => None,
        })
        .collect();
    let second = [LargePortraitPlace::Face(1), LargePortraitPlace::Versus(1)];
    assert_eq!(
        read,
        [
            (
                CharacterReference(0),
                LargePortraitPlaces::from_iter(LargePortraitPlace::ALL)
            ),
            (CharacterReference(1), LargePortraitPlaces::from_iter(second)),
        ]
    );
}

/// The select screen's faces stay while it shows and fades, and through the first frame of the
/// versus screen, which a host may still be making; then only the versus screen's are kept.
#[test]
fn once_the_versus_screen_has_run_only_its_portraits_are_kept() {
    use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces, LARGE_PORTRAIT, SMALL_PORTRAIT};
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    for path in [PORTRAIT_FILE, "chars/two/two.sff"] {
        host.files.insert(
            path.to_string(),
            sprite_file_of_widths(&[(SMALL_PORTRAIT, 1), (LARGE_PORTRAIT, 2)]),
        );
    }
    let mut game = RetroMugenGame::new(7);
    let mut dropped = Vec::new();
    let mut read = Vec::new();
    for input in fight_script() {
        for event in host.frame(&mut game, input) {
            if let GameEvent::Portrait(PortraitChange::Loaded {
                character,
                kind: PortraitKind::Large(_),
                ..
            }) = event
            {
                read.push(character);
            } else if let GameEvent::Portrait(PortraitChange::Dropped { character, kept }) = event {
                let ticks_on_versus = match game.screen() {
                    Screen::Versus(state) => Some(state.tick),
                    _ => None,
                };
                dropped.push((ticks_on_versus, character, kept));
            }
        }
    }
    // Both players pick the second character, and the first player's cursor passed over the first.
    let sides = LargePortraitPlaces::from_iter([LargePortraitPlace::Versus(0), LargePortraitPlace::Versus(1)]);
    assert_eq!(
        dropped,
        [
            (None, CharacterReference(0), LargePortraitPlaces::NONE),
            (Some(1), CharacterReference(1), sides),
        ]
    );
    // The first player's cursor came to the one the second player's was on.
    read.sort_by_key(|character| character.0);
    assert_eq!(read, [CharacterReference(0), CharacterReference(1)], "each once");
}

#[test]
fn a_fight_starts_after_versus_and_esc_lets_it_all_go() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    let events = play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    let sprites = events
        .iter()
        .find_map(|event| match event {
            GameEvent::FightLoaded(sprites) => Some(sprites),
            _ => None,
        })
        .expect("the fight loaded");
    let sides: Vec<usize> = sprites
        .characters
        .iter()
        .flat_map(|character| character.characters.clone())
        .collect();
    assert_eq!(sides.len(), 2, "both sides show someone");
    for character in &sprites.characters {
        let mut source = character.source.clone();
        let standing = mugen_sprites::SpriteId::new(0, 0);
        let decoded = source.decode(standing).expect("what its actions show, of what it has");
        let palettes = source.palettes();
        let own = match &decoded.sprite.pixels {
            mugen_sprites::SpritePixels::Indexed { palette, .. } => palette.clone(),
            mugen_sprites::SpritePixels::TrueColor { .. } => panic!("an indexed sprite"),
        };
        assert_eq!(
            palettes
                .shown(character.chosen_palettes[0], decoded.palette_source, &own)
                .color(1)
                .red,
            8,
            "its .act stands in for the palette of its standing frame"
        );
        // Every palette is read, chosen or not, for a remap to draw in.
        let third = palettes.get(2).expect("1,3 though nobody chose it");
        assert_eq!(third.palette.color(1).red, 9);
        let remap = palettes
            .remap_source(decoded.palette_source)
            .expect("a remap can draw it");
        assert_eq!(remap.id, mugen_sprites::PaletteId::new(1, 1));
        assert!(
            source.decode(mugen_sprites::SpriteId::new(7, 7)).is_none(),
            "nor what it lacks"
        );
    }
    assert_eq!(
        sprites.characters.len(),
        1,
        "the same character on both sides is read once"
    );
    let fight = game.fight().unwrap();
    assert_eq!(fight.characters[0].size.scale.x, 0.5);
    assert_eq!(
        fight.characters[0]
            .animations
            .at(fight.characters[0].idle_animation)
            .number,
        0
    );
    assert!(events.contains(&GameEvent::PortraitsReleased));
    let music = events.iter().rev().find_map(|event| match event {
        GameEvent::PlayMusic { music, .. } => Some(music.path.as_str()),
        _ => None,
    });
    assert_eq!(music, Some("sound/a.mp3"), "the stage's music is the last asked for");
    let requested = &host.requested;
    assert!(requested.iter().any(|path| path == "stages/a.sff"));
    assert!(requested.iter().any(|path| path == "data/num.fnt"));
    assert!(
        requested.iter().any(|path| path.ends_with("fight.snd")),
        "states may name its sounds"
    );
    assert!(
        !requested.iter().any(|path| path.ends_with("unused.fnt")),
        "only what it shows is read: {requested:?}"
    );

    let Screen::Fight(state) = &mut game.state.screen else {
        panic!("the fight screen")
    };
    state.fight.random.random();
    let generator = state.fight.random;
    let mut leaving = vec![EXIT, FrameInput::default()];
    leaving.extend(idle_frames(40));
    // Esc goes back to versus mode's select screen, and lets the fight go. The
    // fight hands the generator back as it ends, before select draws from it.
    let mut events = play(&mut host, &mut game, &[EXIT]);
    while matches!(game.screen(), Screen::Fight(_)) {
        events.extend(play(&mut host, &mut game, &idle_frames(1)));
    }
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    assert_eq!(game.state().mode, mugen_screens::SelectMode::Versus);
    assert_eq!(game.state.random, generator, "the fight handed the generator back");
    events.extend(play(&mut host, &mut game, &idle_frames(40)));
    assert!(events.contains(&GameEvent::FightReleased));
    assert!(game.fight().is_none());
    // …and Esc there ends the mode, letting everything go.
    let events = play(&mut host, &mut game, &leaving);
    assert!(matches!(game.screen(), Screen::Title(_)), "{:?}", game.screen());
    assert!(events.contains(&GameEvent::VersusSessionEnded));
    assert!(game.fight().is_none() && game.session().is_none());
    assert!(
        matches!(game.files.file("stages/a.sff"), FileLookup::Pending),
        "the cache let go of the stage's sprites"
    );
}

/// Choosing again at the select screen, with the cursors where they were left.
fn choose_again_script() -> Vec<FrameInput> {
    let held = |first: &[PlayerButton], second: &[PlayerButton]| {
        let set = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, &button| set.with(button));
        FrameInput {
            held: [set(first), set(second)],
            exit_held: false,
            ..FrameInput::NONE
        }
    };
    let idle = held(&[], &[]);
    let mut script = vec![idle; 10];
    script.extend([held(&[PlayerButton::A], &[]), idle]);
    script.extend([held(&[], &[PlayerButton::B]), idle]);
    script.extend([held(&[PlayerButton::C], &[]), idle]);
    script.extend(vec![idle; 80]);
    script
}

/// Plays idle frames until the select screen is back, at most `limit`.
fn until_select(host: &mut SessionHost, game: &mut RetroMugenGame, limit: usize) -> Vec<GameEvent> {
    let mut events = Vec::new();
    for _ in 0..limit {
        events.extend(host.frame(game, FrameInput::default()));
        if matches!(game.screen(), Screen::Select(_)) {
            return events;
        }
    }
    panic!("select never came back: {:?}", game.screen());
}

#[test]
fn a_finished_match_goes_back_to_select_and_matches_after_it_hold_no_more() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    // Rounds of one count are draws once it runs out, with no one fighting, and one draw ends
    // the match. A count lasts long enough for the scripts below to see the fight.
    host.files.insert(
        "data/mugen.cfg".to_string(),
        CONFIG.replace("[Options]\n", "[Options]\nTime = 1\n").into_bytes(),
    );
    let mut fight_screen = String::from_utf8(host.files["data/fight.def"].clone()).unwrap();
    fight_screen.push_str(
        "[Round]\nmatch.wins = 1\nmatch.maxdrawgames = 0\nstart.waittime = 1\ncallfight.time = 0\n\
         over.waittime = 0\nover.wintime = 2\nover.time = 20\n",
    );
    host.files
        .insert("data/fight.def".to_string(), fight_screen.into_bytes());
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());

    let mut held = Vec::new();
    for round_trip in 0..3 {
        let events = until_select(&mut host, &mut game, 2000);
        assert!(events.contains(&GameEvent::FightReleased), "after match {round_trip}");
        assert!(game.fight().is_none());
        assert!(game.session().is_some(), "the session goes on");
        // What was let go of leaves as the answers on their way arrive.
        play(&mut host, &mut game, &idle_frames(5));
        held.push(game.files.held_bytes());
        play(&mut host, &mut game, &choose_again_script());
        assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    }
    assert_eq!(held[1], held[0], "a second match holds no more than the first");
    assert_eq!(held[2], held[0], "nor does a third");
}

/// The old combo layout keeps one `pos` for both sides, the second's mirrored across the width
/// `fight.def` is written for: the motif's, whatever `[Video]` draws at. Our own rule, as
/// Ikemen-GO mirrors it.
#[test]
fn the_old_combo_layout_mirrors_the_second_side_across_the_motifs_width() {
    const MOTIF_WIDTH: u32 = 320;
    const COMBO_X: i32 = 10;
    for video in [
        "",
        "[Video]\nWidth = 1280\nHeight = 960\nRenderMode = System\n",
        "[Video]\nWidth = 1280\nHeight = 960\nRenderMode = OpenGL\n",
        "[Video]\nWidth = 800\nHeight = 600\nRenderMode = DirectX\n",
    ] {
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        add_fight_files(&mut host.files);
        host.files.insert(
            "data/fight.def".to_string(),
            format!("[Files]\nsff = fight.sff\nsnd = fight.snd\n[Combo]\npos = {COMBO_X},80\nstart.x = -40\n")
                .into_bytes(),
        );
        host.files
            .insert("data/mugen.cfg".to_string(), format!("{CONFIG}{video}").into_bytes());
        let mut game = RetroMugenGame::new(7);
        play(&mut host, &mut game, &fight_script());
        let fight_screen = &game.fight().expect("the fight loaded").fight_screen;
        assert_eq!(fight_screen.local_width, MOTIF_WIDTH, "{video}");
        let [first, second] = &fight_screen.combos;
        assert_eq!(first.resting_x(fight_screen.local_width), COMBO_X, "{video}");
        assert_eq!(
            second.resting_x(fight_screen.local_width),
            MOTIF_WIDTH as i32 - COMBO_X,
            "{video}"
        );
    }
}

/// The fight [`fight_script`] reaches with `mugen.cfg` as `config`.
fn fight_with_config(config: &str) -> FightResources {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.files
        .insert("data/mugen.cfg".to_string(), config.as_bytes().to_vec());
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    game.fight().expect("the fight loaded").clone()
}

#[test]
fn a_fights_stage_is_read_with_the_forced_zoomout() {
    let plain = fight_with_config(CONFIG);
    assert_eq!(plain.stage.camera.zoom_out, mugen_stages::UNZOOMED);
    let forced = fight_with_config(&format!("{CONFIG}[Misc]\nForceStageZoomout = .75\n"));
    assert_eq!(forced.stage.camera.zoom_out, 0.75, "the test stage zooms neither way");
    assert_eq!(forced.stage.camera.zoom_in, mugen_stages::UNZOOMED);
}

#[test]
fn the_fight_screen_and_game_height_follow_the_motif_whatever_the_video_settings_say() {
    let plain = fight_with_config(CONFIG);
    // A 4:3 motif 640 wide: 480 tall.
    assert_eq!(plain.game_height, 480);
    assert_eq!(plain.fight_screen.local_width, 320);
    let video = "[Video]\nRenderMode = System\nSafeMode = 1\nWindowScaleMode = 0\nKeepAspect = 0\nStageFit = 0\n";
    let other_drawing = fight_with_config(&format!("{CONFIG}{video}"));
    assert_eq!(other_drawing.fight_screen, plain.fight_screen);
    assert_eq!(other_drawing.game_height, plain.game_height);
    // `[Config] GameHeight` sets the window's shape, not the fight's: the motif's shape wins.
    let wide = fight_with_config(&CONFIG.replace("GameHeight = 480", "GameHeight = 360"));
    assert_eq!(wide.game_height, 480);
}

/// A character with a box list shorter than its count fights with the boxes the list has and the
/// element after it, and is told of once.
#[test]
fn a_box_list_shorter_than_its_count_fights_and_is_told_of_once() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.files.insert(
        "chars/two/two.air".to_string(),
        b"[Begin Action 0]\nClsn2: 2\n Clsn2[0] = -10, 0, 10, -80\n0,0, 0,0, 5\n[Begin Action 200]\n200,0, 0,0, 5\n"
            .to_vec(),
    );
    let mut game = RetroMugenGame::new(7);
    let warnings: Vec<String> = play(&mut host, &mut game, &fight_script())
        .into_iter()
        .filter_map(|event| match event {
            GameEvent::Warning(warning) => Some(warning),
            _ => None,
        })
        .filter(|warning| warning.contains("its actions"))
        .collect();
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    assert_eq!(
        warnings,
        ["chars/two/two.def: its actions in two.air, action 0, line 2: a box list counts 2 lines and ends after 1"]
    );
    let character = &game.fight().unwrap().characters[0];
    let standing = character.animations.at(character.idle_animation);
    assert_eq!(standing.elements().len(), 1);
    assert_eq!(standing.elements()[0].hurt_boxes.len(), 1);
}

#[test]
fn a_character_that_cant_be_read_goes_back_to_select() {
    for (broken, what) in [
        ("chars/two/two.air", "actions"),
        ("chars/two/two.sff", "sprites"),
        ("chars/two/two.cns", "constants and states"),
        ("chars/two/two.cmd", "commands"),
        ("chars/two/two.def", "definition"),
    ] {
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        add_fight_files(&mut host.files);
        let mut game = RetroMugenGame::new(7);
        let script = fight_script();
        let select_started = script
            .iter()
            .position(|input| input.held[0].contains(PlayerButton::Start))
            .unwrap()
            + 10;
        play(&mut host, &mut game, &script[..select_started]);
        host.files.remove(broken);
        let events = play(&mut host, &mut game, &script[select_started..]);
        assert!(
            matches!(game.screen(), Screen::Select(_)),
            "{what}: {:?}",
            game.screen()
        );
        assert!(game.fight().is_none(), "{what}");
        assert!(
            events
                .iter()
                .any(|event| matches!(event, GameEvent::Warning(warning) if warning.contains("the fight can't start"))),
            "{what}"
        );
    }
}

#[test]
fn a_character_with_a_controller_that_cant_be_read_fights_and_the_controller_is_logged() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut states = host.files.remove("chars/two/two.cns").unwrap();
    states.extend_from_slice(b"\n[Statedef 777]\n[State 777, 1]\ntype = Nonsense\ntrigger1 = 1\n");
    host.files.insert("chars/two/two.cns".to_string(), states);
    let mut game = RetroMugenGame::new(7);
    let logged: Vec<String> = play(&mut host, &mut game, &fight_script())
        .into_iter()
        .filter_map(|event| match event {
            GameEvent::Warning(warning) if warning.contains("left out of its states") => Some(warning),
            _ => None,
        })
        .collect();
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    assert_eq!(
        logged,
        ["chars/two/two.def: left out of its states: [State 777, 1]: no controller is called nonsense"]
    );
}

#[test]
fn a_character_can_do_without_its_palettes() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.files.remove("chars/two/a.act");
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
}

#[test]
fn a_character_that_names_no_command_file_fights_without_commands() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let two = host.files.remove("chars/two/two.def").unwrap();
    let two = String::from_utf8(two).unwrap().replace("cmd = two.cmd\n", "");
    host.files.insert("chars/two/two.def".to_string(), two.into_bytes());
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
    assert!(game.fight().is_some(), "it fights");
}

#[test]
fn a_stage_that_cant_be_read_goes_back_to_select() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.files.remove("stages/a.sff");
    let mut game = RetroMugenGame::new(7);
    let events = play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    assert!(game.fight().is_none());
    assert!(events
        .iter()
        .any(|event| matches!(event, GameEvent::Warning(warning) if warning.contains("the fight can't start"))));
}

/// The warnings that say a fight can't start, among `events`.
fn fights_that_cant_start(events: &[GameEvent]) -> Vec<&String> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Warning(warning) if warning.contains("the fight can't start") => Some(warning),
            _ => None,
        })
        .collect()
}

#[test]
fn a_host_that_cant_work_in_the_background_is_told_of_once_and_starts_no_fight() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    // The host finds out as the game starts, as a browser does that can't start a worker.
    game.move_catalogs
        .close("background workers can't run here".to_string());
    let events = play(&mut host, &mut game, &fight_script());
    let told: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::HostNotSupported(why) => Some(why.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [
            "this device or browser is not supported: fights need work done in the background, and background \
          workers can't run here"
        ],
        "once, in words a person can read"
    );
    assert_eq!(
        events
            .iter()
            .position(|event| matches!(event, GameEvent::HostNotSupported(_))),
        Some(0),
        "on the first frame, before anyone chose a fight"
    );
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    assert!(game.fight().is_none());
    let refused = fights_that_cant_start(&events);
    assert_eq!(refused.len(), 1);
    assert!(refused[0].contains("is not supported"), "{}", refused[0]);
    assert_eq!(
        game.move_catalogs.counters,
        DeskCounters::default(),
        "and nothing was worked out in a worker's place"
    );
}

#[test]
fn a_fight_whose_worker_failed_goes_back_to_select_and_the_next_one_starts() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.workers = StandInWorkers::Failing;
    let mut game = RetroMugenGame::new(7);
    let events = play(&mut host, &mut game, &fight_script());
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    assert!(game.fight().is_none());
    let refused = fights_that_cant_start(&events);
    assert_eq!(refused.len(), 1);
    assert!(
        refused[0].contains("failed in the background: panicked"),
        "{}",
        refused[0]
    );
    assert_eq!(
        game.move_catalogs.counters.catalogs, 0,
        "nothing did the job in its place"
    );
    assert!(!events
        .iter()
        .any(|event| matches!(event, GameEvent::HostNotSupported(_))));
    // With its workers working again, the same choice starts the fight.
    host.workers = StandInWorkers::Working;
    let again = fight_script();
    let select_started = again
        .iter()
        .position(|input| input.held[0].contains(PlayerButton::Start))
        .unwrap()
        + 10;
    play(&mut host, &mut game, &again[select_started..]);
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
}

#[test]
fn with_no_worker_to_take_its_jobs_a_fight_waits_and_nothing_does_them_here() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.workers = StandInWorkers::Absent;
    let mut game = RetroMugenGame::new(7);
    let mut script = fight_script();
    script.extend(idle_frames(600));
    let events = play(&mut host, &mut game, &script);
    assert!(matches!(game.screen(), Screen::Versus(_)), "{:?}", game.screen());
    assert!(game.fight().is_none());
    assert!(game.move_catalogs.outstanding() > 0, "the jobs wait at the desk");
    assert_eq!(game.move_catalogs.counters, DeskCounters::default());
    assert!(fights_that_cant_start(&events).is_empty());
}

#[test]
fn esc_on_the_versus_screen_lets_what_is_on_its_way_go_when_it_arrives() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    // The session reads this stage whole before select: only the fight's read waits.
    let script = session_script();
    let select_started = script
        .iter()
        .position(|input| input.held[0].contains(PlayerButton::Start))
        .unwrap()
        + 10;
    play(&mut host, &mut game, &script[..select_started]);
    host.held_back = Some("stages/a.def");
    play(&mut host, &mut game, &script[select_started..]);
    assert!(matches!(game.screen(), Screen::Versus(_)), "{:?}", game.screen());
    assert_eq!(host.late.len(), 1, "the stage's file is on its way");

    let mut leaving = vec![EXIT, FrameInput::default()];
    leaving.extend(idle_frames(15));
    play(&mut host, &mut game, &leaving);
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());

    host.late[0].frames_left = 0;
    play(&mut host, &mut game, &idle_frames(2));
    assert!(game.fight().is_none());
    assert!(
        matches!(game.files.file("stages/a.def"), FileLookup::Pending),
        "the answer that came late wasn't kept"
    );
}

/// The states and cells of a run.
fn run_session(arrival: PortraitArrival) -> Vec<GameState> {
    let mut host = SessionHost::new(arrival);
    let mut game = RetroMugenGame::new(7);
    let mut states = Vec::new();
    for input in session_script() {
        host.frame(&mut game, input);
        states.push(game.state().clone());
    }
    states
}

#[test]
fn what_happens_doesnt_depend_on_when_portraits_arrive() {
    let immediately = run_session(PortraitArrival::Immediately);
    assert!(
        immediately
            .iter()
            .any(|state| matches!(state.screen, Screen::Select(_))),
        "the script reaches the select screen"
    );
    assert!(
        immediately
            .iter()
            .any(|state| matches!(state.screen, Screen::Versus(_))),
        "the script reaches the versus screen"
    );
    assert_eq!(immediately, run_session(PortraitArrival::AfterFrames(7)));
    assert_eq!(immediately, run_session(PortraitArrival::Never));
}

#[test]
fn a_saved_state_replays_to_the_same_states() {
    let script = session_script();
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(7);
    let mut events = Vec::new();
    for input in &script[..40] {
        host.frame(&mut game, *input);
    }
    assert!(matches!(game.screen(), Screen::Select(_)));
    let saved = game.state().clone();
    let resources = game.resources().unwrap();
    let session = game.session();
    let data = GameData {
        resources,
        session,
        match_loaded: true,
        fight: None,
        storyboard: crate::StoryboardArrival::Waiting,
        saved_settings: None,
        host_remaps_controls: false,
        offered_option_rows: Default::default(),
    };
    let replay = |mut state: GameState, events: &mut Vec<GameEvent>| {
        let mut states = Vec::new();
        for input in &script[40..] {
            state.tick(data, *input, events);
            states.push(state.clone());
        }
        states
    };
    let first = replay(saved.clone(), &mut events);
    let second = replay(saved, &mut events);
    assert_eq!(first, second);
    assert!(first.iter().any(|state| matches!(state.screen, Screen::Versus(_))));
}

#[test]
fn a_definition_that_cant_be_read_leaves_its_cell_empty_and_stages_are_kept_apart() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    host.files.remove("chars/two/two.def");
    let mut game = RetroMugenGame::new(7);
    let mut warnings = Vec::new();
    for input in session_script().into_iter().take(40) {
        for event in host.frame(&mut game, input) {
            if let GameEvent::Warning(warning) = event {
                warnings.push(warning);
            }
        }
    }
    let data = &game.session().expect("the session loads without it").data;
    let cell = |column| data.cell(mugen_screens::CellPosition { row: 0, column });
    assert!(matches!(cell(0), mugen_screens::SelectCell::Character(_)));
    assert_eq!(cell(1), mugen_screens::SelectCell::Empty);
    assert_eq!(cell(2), mugen_screens::SelectCell::RandomSelect);
    assert_eq!(data.offered_stage_count(), 1, "the missing stage is left out");
    assert_eq!(warnings.len(), 2, "{warnings:?}");
}

#[test]
fn a_file_named_on_many_lines_is_warned_about_once() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    host.files.insert(
        "data/select.def".to_string(),
        b"[Characters]\nblank\nblank\none, stages/a.def\n".to_vec(),
    );
    let mut game = RetroMugenGame::new(7);
    let mut warnings = Vec::new();
    for input in session_script().into_iter().take(40) {
        for event in host.frame(&mut game, input) {
            if let GameEvent::Warning(warning) = event {
                warnings.push(warning);
            }
        }
    }
    let data = &game.session().expect("the session loads without it").data;
    let cell = |column| data.cell(mugen_screens::CellPosition { row: 0, column });
    assert_eq!(cell(0), mugen_screens::SelectCell::Empty);
    assert_eq!(cell(1), mugen_screens::SelectCell::Empty);
    assert!(matches!(cell(2), mugen_screens::SelectCell::Character(_)));
    let about_it = warnings.iter().filter(|warning| warning.contains("blank")).count();
    assert_eq!(about_it, 1, "{warnings:?}");
}

/// A `select.def` with one character that can be read, a name on two lines and a label on
/// another that no folder has, a random cell, and a stage written as a folder.
const SELECT_FILE_WITH_GAPS: &str = "\
[Characters]
good
-
-
-add new character here
randomselect
[ExtraStages]
stages/
stages/good.def
";

/// A host for [`SELECT_FILE_WITH_GAPS`], in a grid with a cell for each of its lines.
fn host_with_gaps() -> SessionHost {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    host.files.insert(
        "data/system.def".to_string(),
        VERSUS_MOTIF.replace("columns = 3", "columns = 5").into_bytes(),
    );
    host.files
        .insert("data/select.def".to_string(), SELECT_FILE_WITH_GAPS.as_bytes().to_vec());
    host.files.insert(
        "chars/good/good.def".to_string(),
        b"[Info]\nname = Good\n[Files]\nsprite = good.sff\n".to_vec(),
    );
    host.files
        .insert("chars/good/good.sff".to_string(), empty_sprite_file());
    host.files
        .insert("stages/good.def".to_string(), b"[Info]\nname = Good\n".to_vec());
    host
}

/// Frames until `reached` says the screen is there, at most `limit`, with the warnings they gave.
fn warnings_until(
    game: &mut RetroMugenGame,
    limit: usize,
    mut frame: impl FnMut(&mut RetroMugenGame, FrameInput) -> Vec<GameEvent>,
    script: &[FrameInput],
    reached: impl Fn(&Screen) -> bool,
) -> Vec<String> {
    let mut events: Vec<GameEvent> = script.iter().flat_map(|input| frame(game, *input)).collect();
    for _ in 0..limit {
        if reached(game.screen()) {
            return events
                .into_iter()
                .filter_map(|event| match event {
                    GameEvent::Warning(warning) => Some(warning),
                    _ => None,
                })
                .collect();
        }
        events.extend(frame(game, FrameInput::default()));
    }
    panic!("never reached: {:?}", game.screen());
}

/// Goes from the title to the select screen of a new versus session, and back the second time
/// on, with the warnings each session gave.
fn select_sessions(
    game: &mut RetroMugenGame,
    sessions: usize,
    mut frame: impl FnMut(&mut RetroMugenGame, FrameInput) -> Vec<GameEvent>,
    mut seen: impl FnMut(&RetroMugenGame),
) -> Vec<Vec<String>> {
    // Versus mode is the title's second item; back at the title, the item chosen is kept.
    let to_versus = &session_script()[..24];
    let start = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::Start), ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    };
    let mut warnings = Vec::new();
    for session in 0..sessions {
        let script = if session == 0 {
            to_versus.to_vec()
        } else {
            warnings_until(game, 40, &mut frame, &[EXIT], |screen| {
                matches!(screen, Screen::Title(_))
            });
            let mut again = idle_frames(10);
            again.extend([start, FrameInput::default()]);
            again
        };
        let reached = warnings_until(game, 60, &mut frame, &script, |screen| {
            matches!(screen, Screen::Select(_))
        });
        seen(game);
        warnings.push(reached);
    }
    warnings
}

#[test]
fn each_file_select_def_names_is_told_of_once_and_its_cells_stay_apart() {
    let mut host = host_with_gaps();
    let mut game = RetroMugenGame::new(7);
    let mut grids = Vec::new();
    let warnings = select_sessions(
        &mut game,
        3,
        |game, input| host.frame(game, input),
        |game| {
            let data = &game.session().expect("the session has loaded").data;
            assert_eq!(data.characters.len(), 1);
            assert_eq!(data.offered_stage_count(), 1, "the folder is left out");
            let cells: Vec<_> = (0..5)
                .map(|column| data.cell(mugen_screens::CellPosition { row: 0, column }))
                .collect();
            grids.push(cells);
        },
    );
    // Each session: the character, three empty cells kept apart, the random cell.
    use mugen_screens::SelectCell::{Character, Empty, RandomSelect};
    let grid = vec![
        Character(mugen_screens::CharacterReference(0)),
        Empty,
        Empty,
        Empty,
        RandomSelect,
    ];
    assert_eq!(grids, [grid.clone(), grid.clone(), grid]);
    assert_eq!(
        warnings,
        [
            vec![
                "chars/-/-.def is missing; 2 cells left empty, the first at [Characters] line 3".to_string(),
                "chars/-add new character here/-add new character here.def is missing; 1 cell left empty, at \
                 [Characters] line 5"
                    .to_string(),
                "stages/ is a folder, not a stage's .def file; 1 stage line left out, at [ExtraStages] line 8"
                    .to_string(),
            ],
            Vec::new(),
            Vec::new(),
        ],
        "told of once, in the first session"
    );
    let asked = |path: &str| host.requested.iter().filter(|asked| *asked == path).count();
    assert_eq!(asked("chars/-/-.def"), 1, "a missing file is remembered");
    assert_eq!(asked("chars/-add new character here/-add new character here.def"), 1);
    assert_eq!(asked("stages"), 0, "the folder is never asked for");
    assert_eq!(asked("data/select.def"), 3, "each session reads select.def again");
}

#[test]
fn a_character_written_as_a_folder_leaves_its_cell_empty_and_is_never_asked_for() {
    let mut host = host_with_gaps();
    host.files.insert(
        "data/select.def".to_string(),
        b"[Characters]\ngood\ngood/\ngood/good\nrandomselect\n[ExtraStages]\nstages/good.def\n".to_vec(),
    );
    let mut game = RetroMugenGame::new(7);
    let mut cells = Vec::new();
    let warnings = select_sessions(
        &mut game,
        1,
        |game, input| host.frame(game, input),
        |game| {
            let data = &game.session().expect("the session has loaded").data;
            cells = (0..4)
                .map(|column| data.cell(mugen_screens::CellPosition { row: 0, column }))
                .collect();
        },
    );
    use mugen_screens::SelectCell::{Character, Empty, RandomSelect};
    assert_eq!(
        cells,
        [
            Character(mugen_screens::CharacterReference(0)),
            Empty,
            Character(mugen_screens::CharacterReference(1)),
            RandomSelect,
        ],
        "good/good is chars/good/good.def"
    );
    assert_eq!(
        warnings,
        [vec![
            "good/ is a folder, not a character's .def file; 1 cell left empty, at [Characters] line 3".to_string()
        ]]
    );
    assert!(
        !host
            .requested
            .iter()
            .any(|path| path.starts_with("chars/good/.def") || path == "good/"),
        "{:?}",
        host.requested
    );
}

/// The fight files of [`add_fight_files`], with a `[ja.*]` section in place of what each file's
/// own says: the stage's name and music, and the characters' `[Info]` and `[Size]`.
fn add_japanese_sections(files: &mut HashMap<String, Vec<u8>>) {
    let mut stage = files["stages/a.def"].clone();
    stage.extend_from_slice(b"[ja.Info]\nname = \"Ja\\tA\"\n[ja.Music]\nbgmusic = sound/ja.mp3\n");
    files.insert("stages/a.def".to_string(), stage);
    for character in ["one", "two"] {
        let definition_path = format!("chars/{character}/{character}.def");
        let mut definition = files[&definition_path].clone();
        definition.extend_from_slice(b"[ja.Info]\nname = Japanese\n");
        files.insert(definition_path, definition);
        let constants_path = format!("chars/{character}/{character}.cns");
        let mut constants = files[&constants_path].clone();
        constants.extend_from_slice(
            b"[ja.Size]\nxscale = .25\nground.back = 15\nground.front = 16\nair.back = 12\nair.front = 12\n",
        );
        files.insert(constants_path, constants);
    }
}

#[test]
fn the_language_mugen_cfg_names_picks_the_sections_every_file_is_read_from() {
    for (language, scale, expected_music, stage_name, character_name) in [
        // Follows Ikemen-GO: a name is what is between its quotes, taken as written, so the
        // backslash of `\t` stays.
        ("ja", 0.25, "sound/ja.mp3", "Ja\\tA", "Japanese"),
        ("en", 0.5, "sound/a.mp3", "A", "Two"),
    ] {
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        add_fight_files(&mut host.files);
        add_japanese_sections(&mut host.files);
        host.files.insert(
            "data/mugen.cfg".to_string(),
            CONFIG
                .replace("[Config]\n", &format!("[Config]\nLanguage = {language}\n"))
                .into_bytes(),
        );
        let mut game = RetroMugenGame::new(7);
        let events = play(&mut host, &mut game, &fight_script());
        let session = game.session().expect("the session has loaded");
        assert_eq!(session.data.stages[0].name, stage_name, "{language}");
        assert_eq!(session.data.characters[1].name, character_name, "{language}");
        let music = events.iter().rev().find_map(|event| match event {
            GameEvent::PlayMusic { music, .. } => Some(music.path.as_str()),
            _ => None,
        });
        assert_eq!(music, Some(expected_music), "{language}");
        assert_eq!(game.fight().unwrap().characters[0].size.scale.x, scale, "{language}");
    }
}

#[test]
fn a_failed_fetch_is_told_of_once_and_tried_again_each_session() {
    let host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(7);
    let fails = std::cell::Cell::new(true);
    let mut asked_for_two = 0;
    let mut two_in_grid = Vec::new();
    let warnings = select_sessions(
        &mut game,
        3,
        |game, input| {
            let events = game.update(TICK, input).unwrap();
            for request in game.files.take_requests() {
                let answer = if request.path == "chars/two/two.def" {
                    asked_for_two += 1;
                    if fails.get() {
                        FileAnswer::Failed("the disk didn't answer".to_string())
                    } else {
                        host.answer(&request)
                    }
                } else {
                    host.answer(&request)
                };
                game.files.complete(request, answer);
            }
            events
        },
        |game| {
            let data = &game.session().expect("the session has loaded").data;
            let cell = data.cell(mugen_screens::CellPosition { row: 0, column: 1 });
            two_in_grid.push(matches!(cell, mugen_screens::SelectCell::Character(_)));
            // The third session finds it.
            fails.set(two_in_grid.len() < 2);
        },
    );
    let failure = "chars/two/two.def could not be fetched: the disk didn't answer; 1 cell left empty, at \
                   [Characters] line 3";
    let about_two = |session: &Vec<String>| session.iter().filter(|warning| warning.contains("two.def")).count();
    assert!(warnings[0].iter().any(|warning| warning == failure), "{warnings:?}");
    assert_eq!(warnings.iter().map(about_two).collect::<Vec<_>>(), [1, 0, 0]);
    assert_eq!(
        asked_for_two, 3,
        "a failure may be temporary, so each session asks again"
    );
    assert_eq!(two_in_grid, [false, false, true]);
}

#[test]
fn a_file_is_told_of_at_the_line_highest_in_select_def() {
    // `[ExtraStages]` above `[Characters]`: stages are gathered from characters' lines first.
    let mut host = host_with_gaps();
    host.files.insert(
        "data/select.def".to_string(),
        b"[ExtraStages]\nstages/missing.def\nstages/\n[Characters]\ngood, stages/missing.def\ngood, stages/\n".to_vec(),
    );
    let mut game = RetroMugenGame::new(7);
    let warnings = select_sessions(&mut game, 1, |game, input| host.frame(game, input), |_| {});
    assert_eq!(
        warnings[0],
        [
            "stages/missing.def is missing; 2 stage lines left out, the first at [ExtraStages] line 2",
            "stages/ is a folder, not a stage's .def file; 2 stage lines left out, the first at [ExtraStages] line 3",
        ]
    );
}

#[test]
fn what_changes_in_select_def_between_sessions_is_told_of_again() {
    let mut host = host_with_gaps();
    // The second session's file names the missing folder on the label's line too.
    let changed = SELECT_FILE_WITH_GAPS.replace("-add new character here", "-");
    let next_select_file = std::cell::RefCell::new(None::<String>);
    let mut sessions_seen = 0;
    let mut game = RetroMugenGame::new(7);
    let warnings = select_sessions(
        &mut game,
        3,
        |game, input| {
            if let Some(text) = next_select_file.borrow_mut().take() {
                host.files.insert("data/select.def".to_string(), text.into_bytes());
            }
            host.frame(game, input)
        },
        |_| {
            sessions_seen += 1;
            let next = if sessions_seen == 1 {
                &changed
            } else {
                SELECT_FILE_WITH_GAPS
            };
            *next_select_file.borrow_mut() = Some(next.to_string());
        },
    );
    let missing =
        |cells| format!("chars/-/-.def is missing; {cells} cells left empty, the first at [Characters] line 3");
    let label = "chars/-add new character here/-add new character here.def is missing; 1 cell left empty, at \
                 [Characters] line 5";
    assert_eq!(warnings[0].len(), 3, "{warnings:?}");
    assert_eq!(warnings[1], [missing(3)], "only what changed: the folder is the same");
    assert_eq!(
        warnings[2],
        [missing(2), label.to_string()],
        "back as it was: told again"
    );
}

#[test]
fn leaving_before_the_session_has_loaded_lets_it_go_when_it_ends() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(7);
    let script = session_script();
    // Up to choosing versus mode, with `select.def` held back.
    let select_def = host.files.remove("data/select.def").unwrap();
    let mut held_back = Vec::new();
    for input in &script[..24] {
        game.update(TICK, *input).unwrap();
        for request in game.files.take_requests() {
            if request.path == "data/select.def" {
                held_back.push(request);
            } else {
                let answer = host.answer(&request);
                game.files.complete(request, answer);
            }
        }
    }
    assert_eq!(held_back.len(), 1, "loading starts as the title's fade-out does");
    for _ in 0..5 {
        game.update(TICK, FrameInput::default()).unwrap();
    }
    assert!(matches!(game.screen(), Screen::WaitingForSelect(_)));

    // Esc leaves the wait. The file arrives after that, and nothing keeps it.
    let exit = FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY],
        exit_held: true,
        ..FrameInput::NONE
    };
    let mut events = game.update(TICK, exit).unwrap();
    assert!(matches!(game.screen(), Screen::Title(_)));
    assert!(events.contains(&GameEvent::VersusSessionEnded));
    let request = held_back.remove(0);
    game.files
        .complete(request, FileAnswer::Found(select_def.as_slice().into()));
    host.files.insert("data/select.def".to_string(), select_def);
    for _ in 0..3 {
        events.extend(host.frame(&mut game, FrameInput::default()));
    }
    assert!(game.session().is_none());
    assert!(matches!(game.screen(), Screen::Title(_)));
    assert!(
        matches!(game.files.file("data/select.def"), FileLookup::Pending),
        "the file was released once read"
    );
}

/// Arcade mode chosen by the first player: they choose a character, and the computer the rest.
fn arcade_script() -> Vec<FrameInput> {
    let idle = FrameInput::default();
    let first = |button: PlayerButton| FrameInput {
        held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    };
    let mut script = vec![idle; 20];
    // Arcade is the first item of the title's menu.
    script.extend([first(PlayerButton::Start), idle]);
    script.extend(vec![idle; 10]);
    script.extend([first(PlayerButton::Right), idle]);
    script.extend([first(PlayerButton::Right), idle]);
    script.extend(vec![idle; 9]);
    script.extend([first(PlayerButton::A), idle]);
    script.extend(idle_frames(80));
    script
}

/// Plays idle frames until `reached`, at most `most`.
fn play_until(
    host: &mut SessionHost,
    game: &mut RetroMugenGame,
    reached: impl Fn(&RetroMugenGame) -> bool,
    most: usize,
) {
    for _ in 0..most {
        if reached(game) {
            return;
        }
        host.frame(game, FrameInput::default());
    }
    assert!(reached(game), "never reached: {:?}", game.screen());
}

/// A demo's fight is under way.
fn in_a_demo_fight(game: &RetroMugenGame) -> bool {
    matches!(game.screen(), Screen::Fight(state) if state.demo.is_some())
}

fn on_the_title(game: &RetroMugenGame) -> bool {
    matches!(game.screen(), Screen::Title(_))
}

/// A session host whose motif's `[Demo Mode]` is on and says `demo_mode` as well.
fn demo_host(demo_mode: &str) -> SessionHost {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let motif = format!("{VERSUS_MOTIF}[Demo Mode]\nenabled = 1\n{demo_mode}");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    host
}

/// The first person's tap of A, which ends a demo.
fn tap_a() -> [FrameInput; 2] {
    tap(PlayerButton::A)
}

#[test]
fn an_idle_title_plays_demos_that_end_by_themselves_or_at_a_button() {
    const END_TIME: usize = 60;
    let mut host = demo_host(&format!(
        "title.waittime = 30\nfight.endtime = {END_TIME}\nintro.waitcycles = 1\n"
    ));
    let mut game = RetroMugenGame::new(7);
    play_until(&mut host, &mut game, in_a_demo_fight, 2000);
    let Screen::Fight(state) = game.screen() else {
        unreachable!()
    };
    for side in 0..2 {
        assert_eq!(
            state.parameters.leader(side).played_by,
            mugen_screens::PlayedBy::Computer {
                level: mugen_fight::HIGHEST_AI_LEVEL
            },
            "the computer at its hardest on side {side}"
        );
    }
    // It ends by itself, back to the title on the item it left from.
    play_until(&mut host, &mut game, on_the_title, END_TIME + 500);
    assert!(!game.state().demo);
    assert_eq!(game.state().completed_demos, 1);
    assert_eq!(title_item(&game), MainMenuOption::Arcade);
    // The next is cut by a button: it counts too, and as intro.waitcycles demos came before it,
    // the intro, which this motif doesn't have, comes before the title and the count starts
    // again.
    play_until(&mut host, &mut game, in_a_demo_fight, 2000);
    play(&mut host, &mut game, &tap_a());
    play_until(&mut host, &mut game, on_the_title, END_TIME);
    assert_eq!(game.state().completed_demos, 0);
    // Moving the title's cursor starts the count again too.
    play_until(&mut host, &mut game, in_a_demo_fight, 2000);
    play_until(&mut host, &mut game, on_the_title, END_TIME + 500);
    assert_eq!(game.state().completed_demos, 1);
    /// Less than `title.waittime`, and longer than the title's fade-in.
    const SETTLE: usize = 20;
    play(&mut host, &mut game, &idle_frames(SETTLE));
    play(&mut host, &mut game, &tap(PlayerButton::Down));
    assert_ne!(title_item(&game), MainMenuOption::Arcade, "the cursor moved");
    assert_eq!(game.state().completed_demos, 0);
}

#[test]
fn a_demo_with_its_select_screen_picks_there_by_itself_then_fights() {
    let mut host = demo_host("select.enabled = 1\ntitle.waittime = 30\nfight.endtime = 60\nintro.waitcycles = 1\n");
    let mut game = RetroMugenGame::new(7);
    let on_select = |game: &RetroMugenGame| matches!(game.screen(), Screen::Select(_));
    play_until(&mut host, &mut game, on_select, 2000);
    let Screen::Select(select) = game.screen() else {
        unreachable!()
    };
    assert!(select.plays_itself());
    play_until(&mut host, &mut game, in_a_demo_fight, 2000);
    play_until(&mut host, &mut game, on_the_title, 2000);
    assert_eq!(game.state().completed_demos, 1);
    // One cut on its select screen counts as well.
    play_until(&mut host, &mut game, on_select, 2000);
    play(&mut host, &mut game, &tap_a());
    play_until(&mut host, &mut game, on_the_title, 200);
    assert_eq!(
        game.state().completed_demos,
        0,
        "the intro's turn came, and the count starts again"
    );
}

#[test]
fn a_demo_with_its_select_screen_and_no_characters_goes_back_to_the_title() {
    const WAIT: usize = 30;
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    host.files.insert(
        "data/select.def".to_string(),
        b"[Characters]\n[ExtraStages]\nstages/a.def\n".to_vec(),
    );
    let motif = format!("{VERSUS_MOTIF}[Demo Mode]\nenabled = 1\nselect.enabled = 1\ntitle.waittime = {WAIT}\n");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    let mut game = RetroMugenGame::new(7);
    // The title, then the demo it starts, then the title again.
    let mut seen_the_title = false;
    let mut left_the_title = false;
    for _ in 0..(20 + WAIT + 200) {
        play(&mut host, &mut game, &idle_frames(1));
        match game.screen() {
            Screen::Title(_) if left_the_title => return,
            Screen::Title(_) => seen_the_title = true,
            Screen::Select(_) => panic!("a select screen with nothing to pick"),
            _ => left_the_title = seen_the_title,
        }
    }
    panic!("the demo never went back to the title: {:?}", game.screen());
}

#[test]
fn f1_or_the_pause_button_opens_the_information_box_which_holds_the_demo_off() {
    const WAIT: usize = 30;
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let motif = format!("{VERSUS_MOTIF}[Demo Mode]\nenabled = 1\ntitle.waittime = {WAIT}\nfight.endtime = 100\n");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    let mut game = RetroMugenGame::new(7);
    // The title's menu takes F1 once its fade-in is over.
    while !matches!(game.screen(), Screen::Title(title) if title.is_waiting()) {
        play(&mut host, &mut game, &idle_frames(1));
    }
    let box_out = |game: &RetroMugenGame| matches!(game.screen(), Screen::Title(title) if !title.is_waiting());
    let f1 = FrameInput {
        function_keys_held: mugen_input::FunctionKeySet::EMPTY.with(mugen_input::FunctionKey::F1),
        ..FrameInput::NONE
    };
    // The title has counted one tick of its wait, and counts a few more.
    const WAITED: usize = 5;
    play(&mut host, &mut game, &idle_frames(WAITED));
    play(&mut host, &mut game, &[f1]);
    assert!(box_out(&game));
    // The open box holds the demo off however long it stays out…
    play(&mut host, &mut game, &idle_frames(3 * WAIT));
    assert!(box_out(&game), "{:?}", game.screen());
    // …F1 lifts it…
    play(&mut host, &mut game, &[f1]);
    assert!(!box_out(&game), "{:?}", game.screen());
    // …and a host without F1 has its pause button, a pad's Start or a remote's Menu, which opens
    // and closes the box too.
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    play(&mut host, &mut game, &[FrameInput::NONE, pause, FrameInput::NONE]);
    assert!(box_out(&game), "{:?}", game.screen());
    play(&mut host, &mut game, &idle_frames(WAIT));
    play(&mut host, &mut game, &[pause, FrameInput::NONE]);
    assert!(!box_out(&game), "{:?}", game.screen());
    // The wait goes on from where it was held: the title leaves on the tick its count reaches
    // the wait, the ticks before the box and the idle ones since it was closed, F1's release and
    // pause's included.
    const COUNTED_SINCE_CLOSED: usize = 2;
    let mut idle_after = 0;
    while on_the_title(&game) {
        assert!(idle_after <= WAIT, "the demo never started");
        host.frame(&mut game, FrameInput::default());
        idle_after += 1;
    }
    assert_eq!(1 + WAITED + COUNTED_SINCE_CLOSED + idle_after, WAIT);
}

/// How many ticks an untouched title whose `[Demo Mode]` says `demo_mode` waited for anyone
/// before the tick it left for its demo on, if it left in `most` ticks.
fn ticks_waited_before_the_demo(demo_mode: &str, most: usize) -> Option<usize> {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let motif = format!("{VERSUS_MOTIF}[Demo Mode]\n{demo_mode}\n");
    host.files.insert("data/system.def".to_string(), motif.into_bytes());
    let mut game = RetroMugenGame::new(7);
    play_until(&mut host, &mut game, on_the_title, 200);
    let mut waited = 0;
    for _ in 0..most {
        host.frame(&mut game, FrameInput::default());
        match game.screen() {
            Screen::Title(title) if title.is_waiting() => waited += 1,
            Screen::Title(_) => {}
            _ => return Some(waited),
        }
    }
    None
}

#[test]
fn the_title_plays_a_demo_once_it_has_waited_its_wait() {
    // The tick that makes the count reach title.waittime leaves.
    for wait in [1, 30, 45] {
        assert_eq!(
            ticks_waited_before_the_demo(&format!("enabled = 1\ntitle.waittime = {wait}"), 500),
            Some(wait - 1),
            "title.waittime = {wait}"
        );
    }
    assert_eq!(
        ticks_waited_before_the_demo("enabled = 2\ntitle.waittime = 30", 500),
        Some(29),
        "any flag but 0 is on"
    );
    assert_eq!(
        ticks_waited_before_the_demo("enabled = 0\ntitle.waittime = 30", 500),
        None
    );
}

/// Follows Ikemen-GO: only the cursor moving, or an item chosen, starts the title's wait again.
#[test]
fn the_titles_wait_starts_again_when_its_cursor_moves_and_at_no_other_press() {
    const WAIT: usize = 30;
    const BEFORE: usize = 20;
    /// How many ticks the title still shows once it has waited [`BEFORE`] ticks, with `press` held
    /// on the first of them.
    fn ticks_after(press: FrameInput) -> usize {
        let mut host = demo_host(&format!("title.waittime = {WAIT}\n"));
        let mut game = RetroMugenGame::new(7);
        play_until(
            &mut host,
            &mut game,
            |game| game.state().title_idle == BEFORE as u32,
            500,
        );
        let mut ticks = 0;
        let mut input = press;
        while on_the_title(&game) {
            assert!(ticks <= 2 * WAIT, "the demo never started");
            host.frame(&mut game, input);
            input = FrameInput::NONE;
            ticks += 1;
        }
        ticks
    }
    let untouched = WAIT - BEFORE;
    assert_eq!(ticks_after(FrameInput::NONE), untouched);
    // The stock keys' Esc leaves the game and a choose button chooses; a pad's East does nothing.
    let east = FrameInput {
        menu_back_held: true,
        ..FrameInput::NONE
    };
    assert_eq!(ticks_after(east), untouched, "a press that moves nothing");
    let down = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY],
        ..FrameInput::NONE
    };
    assert_eq!(ticks_after(down), 1 + WAIT, "the cursor's move");
}

#[test]
fn arcade_mode_fights_the_computer_and_esc_starts_its_run_again() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &arcade_script());
    assert_eq!(game.state().mode, mugen_screens::SelectMode::Arcade { side: 0 });
    let Screen::Fight(fight) = game.screen() else {
        panic!("{:?}", game.screen());
    };
    assert_eq!(
        [0, 1].map(|side| fight.parameters.leader(side).played_by.ai_level()),
        [0, 4],
        "mugen.cfg's difficulty when it gives none"
    );
    assert_eq!(fight.parameters.home_side, 1);
    assert_eq!(fight.parameters.match_number, Some(1));
    // Esc starts the run again at select…
    let mut exit = vec![EXIT; 1];
    exit.extend(idle_frames(40));
    play(&mut host, &mut game, &exit);
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    assert!(game.state().arcade.is_some(), "a new run");
    // …and Esc there ends the mode at its own item of the title.
    play(&mut host, &mut game, &exit);
    let Screen::Title(title) = game.screen() else {
        panic!("{:?}", game.screen());
    };
    let motif = &game.resources().unwrap().motif;
    assert_eq!(motif.title.menu.items[title.selected].kind, MainMenuOption::Arcade);
}

/// Saved settings that change what a fight plays by, and the first player's Start key. Each
/// value differs from what the test's `mugen.cfg` gives, which writes no `Team.LoseOnKO`.
const SAVED_SETTINGS: &str = "[Settings]\nVersion = 3\n[Options]\nDifficulty = 7\nLife = 60\nTime = -1\n\
    Team.LoseOnKO = 0\n[Sound]\nBGMVolume = 20\n[P1 Keys]\nStart = KeyU\n";

/// Hands `saved` to the game when it asks, as the program does, and returns the key it asked for.
fn answer_saved_settings(
    game: &mut RetroMugenGame,
    events: &[GameEvent],
    saved: Option<&str>,
) -> Option<mugen_config::SettingsKey> {
    let key = events.iter().find_map(|event| match event {
        GameEvent::SavedSettingsWanted(key) => Some(key.clone()),
        _ => None,
    })?;
    assert!(
        game.use_saved_settings(saved.map(str::to_string)).is_empty(),
        "nothing to do before loading ends"
    );
    Some(key)
}

/// Loads with `saved` handed over when asked, and returns every event and the keys asked for.
fn load_with_saved_settings(
    host: &mut Host,
    game: &mut RetroMugenGame,
    saved: Option<&str>,
) -> (Vec<GameEvent>, Vec<mugen_config::SettingsKey>) {
    let mut events = Vec::new();
    let mut keys = Vec::new();
    for _ in 0..20 {
        let frame = host.frame(game, ButtonSet::EMPTY);
        keys.extend(answer_saved_settings(game, &frame, saved));
        events.extend(frame);
    }
    (events, keys)
}

#[test]
fn saved_settings_are_asked_for_once_and_read_before_the_first_screen() {
    let mut host = Host::new();
    // A motif whose files are all there, so that loading has nothing to warn of.
    host.files.insert(
        "data/system.def",
        MOTIF.replace("font1 = missing.fnt\n", "").into_bytes(),
    );
    let mut game = RetroMugenGame::new(1);
    let (events, keys) = load_with_saved_settings(&mut host, &mut game, Some(SAVED_SETTINGS));
    assert_eq!(keys, [mugen_config::SettingsKey::of_config(CONFIG.as_bytes())]);
    let asked = events
        .iter()
        .position(|event| matches!(event, GameEvent::SavedSettingsWanted(_)))
        .unwrap();
    let loaded = events.iter().position(|event| event == &GameEvent::Loaded).unwrap();
    assert!(asked < loaded, "asked for while loading");
    let resources = game.resources().unwrap();
    assert_eq!(resources.settings_key, keys[0]);
    let settings = &game.state().settings;
    assert_eq!(settings.difficulty, 7);
    assert_eq!(settings.life_percent, 60);
    assert_eq!(settings.volumes.music, 20);
    assert_eq!(
        settings.controls[0].keys.input(PlayerButton::Start),
        Some(mugen_input::KeyCode::KeyU),
        "the controls bound when loading ends are the saved ones"
    );
    assert_eq!(settings.volumes.master, 100, "what isn't saved is the file's");
    assert_eq!(game.saved_settings(), Some(SAVED_SETTINGS));
    assert!(matches!(game.screen(), Screen::Title(_)));
    assert!(!events.iter().any(|event| matches!(event, GameEvent::Warning(_))));
}

#[test]
fn without_saved_settings_the_files_are_used() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    let (_, keys) = load_with_saved_settings(&mut host, &mut game, None);
    assert_eq!(keys.len(), 1);
    let file = mugen_config::GameSettings::from_config(&game.resources().unwrap().config);
    assert_eq!(game.state().settings, file);

    // A host that never answers, as these tests' others, gives the same.
    let mut unanswered = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut unanswered, ButtonSet::EMPTY);
    }
    assert_eq!(unanswered.state().settings, file);
}

#[test]
fn saved_settings_that_cant_be_read_are_left_out_with_a_warning() {
    for unreadable in [
        "not settings at all",
        "[Settings]\nVersion = 99\n[Options]\nDifficulty = 7\n",
    ] {
        let mut host = Host::new();
        let mut game = RetroMugenGame::new(1);
        let (events, _) = load_with_saved_settings(&mut host, &mut game, Some(unreadable));
        let file = mugen_config::GameSettings::from_config(&game.resources().unwrap().config);
        assert_eq!(game.state().settings, file, "{unreadable}");
        assert!(
            events
                .iter()
                .any(|event| matches!(event, GameEvent::Warning(warning) if warning.contains("mugen.cfg's settings are used"))),
            "{events:?}"
        );
        assert!(matches!(game.screen(), Screen::Title(_)), "the game goes on");
    }
}

#[test]
fn each_mugen_cfg_keeps_its_own_saved_settings() {
    let key = |config: Option<&str>| {
        let mut host = Host::new();
        match config {
            Some(config) => host.files.insert("data/mugen.cfg", config.as_bytes().to_vec()),
            None => host.files.remove("data/mugen.cfg"),
        };
        let mut game = RetroMugenGame::new(1);
        let (_, keys) = load_with_saved_settings(&mut host, &mut game, None);
        assert_eq!(keys.len(), 1);
        keys[0].clone()
    };
    let stock = key(Some(CONFIG));
    let edited = key(Some(&CONFIG.replace("[P1 Keys]", "[Options]\nLife = 90\n[P1 Keys]")));
    assert_ne!(stock, edited, "an edited file starts from what it writes");
    assert_eq!(stock, key(Some(CONFIG)));
    assert_eq!(
        key(None),
        mugen_config::SettingsKey::default(),
        "no file hashes no bytes"
    );
}

#[test]
fn saving_loading_and_forgetting_keep_what_the_host_holds() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    load_with_saved_settings(&mut host, &mut game, None);
    let resources = game.resources().unwrap().clone();

    // Saving asks the host to keep the settings in use, and the game keeps what it saved.
    game.state.settings.difficulty = 2;
    let mut events = Vec::new();
    game.state.save_settings(&resources, &mut events);
    let GameEvent::SaveSettings { key, text } = &events[0] else {
        panic!("{events:?}")
    };
    assert_eq!(key, &resources.settings_key);
    assert_eq!(text, &game.state.settings.saved_text());
    game.follow_saved_settings(&events);
    assert_eq!(game.saved_settings(), Some(text.as_str()));

    // Loading takes them back over the file's, losing what changed since.
    game.state.settings.difficulty = 5;
    let saved = game.saved_settings().map(str::to_string);
    let mut events = Vec::new();
    game.state.load_settings(&resources, saved.as_deref(), &mut events);
    assert_eq!(game.state.settings.difficulty, 2);
    assert_eq!(
        events,
        [
            GameEvent::ControlsChanged(game.state.settings.controls),
            GameEvent::VolumesChanged(game.state.settings.volumes)
        ]
    );

    // Forgetting lets go of them, and loading then gives the file's.
    let mut events = Vec::new();
    game.state.forget_saved_settings(&resources, &mut events);
    assert_eq!(events, [GameEvent::ForgetSavedSettings(resources.settings_key.clone())]);
    game.follow_saved_settings(&events);
    assert_eq!(game.saved_settings(), None);
    game.state.load_settings(&resources, None, &mut Vec::new());
    assert_eq!(game.state.settings.difficulty, 4, "mugen.cfg's");
}

#[test]
fn saved_settings_handed_over_after_loading_apply_at_once() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    let events = game.use_saved_settings(Some(SAVED_SETTINGS.to_string()));
    assert_eq!(game.state().settings.difficulty, 7);
    let settings = &game.state().settings;
    assert_eq!(settings.volumes.music, 20);
    assert_eq!(
        events,
        [
            GameEvent::ControlsChanged(settings.controls),
            GameEvent::VolumesChanged(settings.volumes)
        ]
    );
}

#[test]
fn the_volumes_go_to_the_host_once_loading_ends_and_sounds_carry_only_their_own() {
    let mut host = Host::new();
    let config = format!("{CONFIG}[Sound]\nMasterVolume = 50\nWavVolume = 40\n");
    host.files.insert("data/mugen.cfg", config.into_bytes());
    let mut game = RetroMugenGame::new(1);
    let (events, _) = load_with_saved_settings(&mut host, &mut game, Some(SAVED_SETTINGS));
    let volumes = game.state().settings.volumes;
    assert_eq!(
        (volumes.master, volumes.sound, volumes.music),
        (50, 40, 20),
        "the file's, with the saved ones over them"
    );
    let changes: Vec<_> = events
        .iter()
        .filter(|event| matches!(event, GameEvent::VolumesChanged(_)))
        .collect();
    assert_eq!(
        changes,
        [&GameEvent::VolumesChanged(volumes)],
        "once, with the saved ones"
    );
    let loaded = events.iter().position(|event| event == &GameEvent::Loaded).unwrap();
    let changed = events
        .iter()
        .position(|event| matches!(event, GameEvent::VolumesChanged(_)))
        .unwrap();
    assert!(loaded < changed, "{events:?}");

    // The title's cursor sound plays as loud as it was recorded: the host applies the volumes.
    let mut events = host.frame(&mut game, ButtonSet::EMPTY.with(PlayerButton::Down));
    events.extend(host.frame(&mut game, ButtonSet::EMPTY));
    let sound_volumes: Vec<f32> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::PlaySound { volume, .. } => Some(*volume),
            _ => None,
        })
        .collect();
    assert_eq!(sound_volumes, [1.0], "{events:?}");
}

#[test]
fn the_first_fight_plays_by_the_saved_settings() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    let mut asked = 0;
    for input in fight_script() {
        let events = host.frame(&mut game, input);
        asked += answer_saved_settings(&mut game, &events, Some(SAVED_SETTINGS))
            .iter()
            .count();
    }
    assert_eq!(asked, 1);
    let Screen::Fight(state) = game.screen() else {
        panic!("{:?}", game.screen())
    };
    let rules = &state.fight.rules;
    assert_eq!(rules.life_percent, 60);
    assert!(
        rules.ai_partner_keeps_fighting,
        "the saved Team.LoseOnKO = 0 over the file's unwritten one: the partner fights on"
    );
    assert_eq!(state.fight.round_time, -1, "no time limit, as saved");
}

/// How many frames of a 60 Hz display, each lasting [`TICK`], `seconds` last.
fn frames_of(seconds: u32) -> u32 {
    seconds * crate::TICKS_PER_SECOND
}

#[test]
fn the_first_frame_of_a_fight_is_its_first_tick_black_as_its_round_fades_in() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    let mut levels = Vec::new();
    for input in fight_script().into_iter().chain(idle_frames(120)) {
        host.frame(&mut game, input);
        if let Screen::Fight(state) = game.screen() {
            if levels.is_empty() {
                assert_eq!(state.fight.tick, 1, "its first tick ran on the frame it started");
            }
            levels.push(state.screen_fade().level);
        }
    }
    assert_eq!(levels.first(), Some(&0), "black");
    assert!(levels.is_sorted(), "then brighter: {levels:?}");
    assert_eq!(levels.last(), Some(&mugen_screens::UNFADED_LEVEL));
}

#[test]
fn a_fight_runs_at_the_settings_game_speed_and_the_title_at_60_ticks_a_second() {
    const FASTER: i32 = 5;
    let title_ticks = |game: &RetroMugenGame| match game.screen() {
        Screen::Title(state) => state.tick,
        screen => panic!("the title: {screen:?}"),
    };
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    game.state.settings.game_speed = FASTER;
    let before = title_ticks(&game);
    for _ in 0..frames_of(1) {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    assert_eq!(title_ticks(&game) - before, 60, "menus stay at 60");

    let fight_ticks = |game: &RetroMugenGame| match game.screen() {
        Screen::Fight(state) => state.fight.tick,
        screen => panic!("a fight: {screen:?}"),
    };
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    game.state.settings.game_speed = FASTER;
    let before = fight_ticks(&game);
    for _ in 0..frames_of(1) {
        host.frame(&mut game, FrameInput::default());
    }
    let ran = fight_ticks(&game) - before;
    assert!(ran.abs_diff(85) <= 1, "60 + 5 × 5 a second, not {ran}");
}

#[test]
fn ticks_per_second_answers_the_game_speed_the_fight_runs_at() {
    use mugen_expressions::cell;
    let ticks_per_second = |game_speed: &str| {
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        add_fight_files(&mut host.files);
        let config = CONFIG.replace("[Options]\n", &format!("[Options]\nGameSpeed = {game_speed}\n"));
        host.files.insert("data/mugen.cfg".to_string(), config.into_bytes());
        let mut game = RetroMugenGame::new(7);
        play(&mut host, &mut game, &fight_script());
        let Screen::Fight(state) = game.screen() else {
            panic!("a fight: {:?}", game.screen())
        };
        state
            .fight
            .players
            .iter()
            .filter(|player| player.in_use)
            .map(|player| player.cells[cell::TICKS_PER_SECOND])
            .collect::<Vec<_>>()
    };
    assert_eq!(ticks_per_second("5"), [85, 85], "60 + 5 × 5");
    assert_eq!(ticks_per_second("0"), [60, 60]);
    assert_eq!(ticks_per_second("-9"), [15, 15]);
}

/// Commands whose states play a looping sound left of the middle on the player's first channel,
/// then move it right of the middle. Both characters get them, so the sound plays whoever each
/// side picks: its pans are absolute, the same from either player.
const PANNING_COMMANDS: &[u8] = b"[Command]
name = \"holdfwd\"
command = /$F
[Statedef -1]
[State -1, play]
type = PlaySnd
trigger1 = GameTime = 30
value = F5,0
channel = 1
loop = 1
abspan = -60
[State -1, move]
type = SndPan
trigger1 = GameTime = 40
channel = 1
abspan = 90
";

/// The pans of the sound a character plays left of the middle, then of the `SndPan` that moves
/// it right, with `sound` in `mugen.cfg`'s `[Sound]`.
fn pans_of_a_fight_sound(sound: &str) -> (f32, f32) {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    for character in ["one", "two"] {
        host.files
            .insert(format!("chars/{character}/{character}.cmd"), PANNING_COMMANDS.to_vec());
    }
    host.files.insert(
        "data/mugen.cfg".to_string(),
        format!("{CONFIG}[Sound]\n{sound}\n").into_bytes(),
    );
    let mut game = RetroMugenGame::new(7);
    let mut events = play(&mut host, &mut game, &fight_script());
    events.extend(play(&mut host, &mut game, &idle_frames(60)));
    const FIRST_CHANNEL: u8 = 1;
    let first_channel = |channel: &FightSoundChannel| channel.number == FIRST_CHANNEL;
    let played = events.iter().find_map(|event| match event {
        GameEvent::PlayFightSound(sound) if sound.channel.as_ref().is_some_and(first_channel) => Some(sound.pan),
        _ => None,
    });
    let moved = events.iter().find_map(|event| match event {
        GameEvent::PanFightSound { channel, pan, .. } if *channel == Some(FIRST_CHANNEL) => Some(*pan),
        _ => None,
    });
    (played.expect("the sound played"), moved.expect("the sound was moved"))
}

#[test]
fn a_fights_sounds_pan_by_mugen_cfgs_stereo_and_snd_pan_moves_one_playing() {
    let (left, right) = pans_of_a_fight_sound("StereoEffects = 1\nPanningWidth = 240");
    assert!(left < 0.0 && right > 0.0, "left, then right: {left}, {right}");
    // Twice as wide a PanningWidth pans as far half as much, in a straight line.
    let (wide_left, wide_right) = pans_of_a_fight_sound("StereoEffects = 1\nPanningWidth = 480");
    assert!((wide_left - left / 2.0).abs() < PAN_TOLERANCE, "{wide_left} for {left}");
    assert!(
        (wide_right - right / 2.0).abs() < PAN_TOLERANCE,
        "{wide_right} for {right}"
    );
    // Without stereo effects every sound stays in the middle, one a SndPan moves included.
    // Follows Ikemen-GO.
    let (middle, moved) = pans_of_a_fight_sound("StereoEffects = 0\nPanningWidth = 240");
    assert!(middle.abs() < PAN_TOLERANCE, "{middle}");
    assert!(moved.abs() < PAN_TOLERANCE, "{moved}");
}

/// Commands whose states rumble the player's own pad, and pan a sound, a while into the fight.
const RUMBLING_COMMANDS: &[u8] = b"[Command]
name = \"holdfwd\"
command = /$F
[Statedef -1]
[State -1, rumble]
type = ForceFeedback
trigger1 = GameTime = 30
waveform = sine
time = 20
[State -1, play]
type = PlaySnd
trigger1 = GameTime = 30
value = F5,0
channel = 1
abspan = -60
";

/// A fight whose characters rumble and pan, played with `change` made to the settings: the fight
/// as it ends up, how many rumbles it asked of the host, and its sounds' pans.
fn a_rumbling_fight(change: impl Fn(&mut mugen_config::GameSettings)) -> (String, usize, Vec<f32>) {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    for character in ["one", "two"] {
        host.files
            .insert(format!("chars/{character}/{character}.cmd"), RUMBLING_COMMANDS.to_vec());
    }
    let mut game = RetroMugenGame::new(7);
    let (first, rest) = {
        let script = fight_script();
        let (first, rest) = script.split_at(20);
        (first.to_vec(), rest.to_vec())
    };
    play(&mut host, &mut game, &first);
    change(&mut game.state.settings);
    let mut events = play(&mut host, &mut game, &rest);
    events.extend(play(&mut host, &mut game, &idle_frames(60)));
    let Screen::Fight(state) = game.screen() else {
        panic!("a fight: {:?}", game.screen())
    };
    let rumbles = events
        .iter()
        .filter(|event| matches!(event, GameEvent::Rumble(_)))
        .count();
    let pans = events.iter().filter_map(|event| match event {
        GameEvent::PlayFightSound(sound) if sound.channel.is_some() => Some(sound.pan),
        _ => None,
    });
    let pans = pans.collect();
    (format!("{:?}", state.fight), rumbles, pans)
}

/// The settings a player sees, hears and feels by reach the host alone: the fight is the same.
#[test]
fn the_advanced_settings_change_what_the_host_does_and_no_fight() {
    let (fight, rumbles, pans) = a_rumbling_fight(|_| {});
    assert!(rumbles > 0, "the pads rumble");
    assert!(!pans.is_empty() && pans.iter().all(|&pan| pan < 0.0), "{pans:?}");
    let (still, rumbles, pans) = a_rumbling_fight(|settings| {
        settings.gamepad_vibration = false;
        settings.stereo_effects = false;
        settings.frame_rate_shown = true;
        settings.online_statistics_shown = true;
    });
    assert_eq!(rumbles, 0, "none with Gamepad Vibration off");
    assert!(!pans.is_empty() && pans.iter().all(|&pan| pan == 0.0), "{pans:?}");
    assert!(still == fight, "the same fight");
}

/// Gamepad Vibration turned off, by its row or by the settings loaded again, stops what rumbles.
#[test]
fn turning_gamepad_vibration_off_stops_a_running_rumble() {
    use mugen_screens::{OptionRow, OptionSetting};
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    let off = "[Settings]\nVersion = 3\n[Input]\nGamepadVibration = 0\n";
    load_with_saved_settings(&mut host, &mut game, Some(off));
    assert!(!game.state().settings.gamepad_vibration, "saved off");
    for input in to_the_options() {
        host.input(&mut game, input);
        host.input(&mut game, input);
    }
    for input in taps_to_the_row(options_state(&game), OptionRow::Advanced) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::A);
    let row = OptionRow::Setting(OptionSetting::GamepadVibration);
    for input in taps_to_the_row(options_state(&game), row) {
        host.input(&mut game, input);
    }
    let on = host.tap(&mut game, PlayerButton::Right);
    assert!(game.state().settings.gamepad_vibration);
    assert!(!on.contains(&GameEvent::StopRumbles), "{on:?}");
    let turned_off = host.tap(&mut game, PlayerButton::Left);
    assert!(!game.state().settings.gamepad_vibration);
    assert!(turned_off.contains(&GameEvent::StopRumbles), "{turned_off:?}");

    game.state.settings.gamepad_vibration = true;
    let loaded = game.use_saved_settings(Some(off.to_string()));
    assert!(loaded.contains(&GameEvent::StopRumbles), "{loaded:?}");
}

/// How near a pan worked out here is to the game's.
const PAN_TOLERANCE: f32 = 1e-6;

/// The first player's tap of `button`: a frame holding it, then one holding nothing.
fn tap(button: PlayerButton) -> [FrameInput; 2] {
    [
        FrameInput {
            held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
            ..FrameInput::NONE
        },
        FrameInput::NONE,
    ]
}

/// The title's fade-out, then the options screen's fade-in, which takes no input. A motif that
/// doesn't give that one has its default.
fn fades_to_the_options() -> Vec<FrameInput> {
    idle_frames(2 + mugen_screens::DEFAULT_OPTION_FADE_TIME as usize)
}

/// From the title's first item, to the options screen: up to Exit, up to Options, Start, and
/// the fades between.
fn to_the_options() -> Vec<FrameInput> {
    let mut script = Vec::new();
    script.extend(tap(PlayerButton::Up));
    script.extend(tap(PlayerButton::Up));
    script.extend(tap(PlayerButton::Start));
    script.extend(fades_to_the_options());
    script
}

/// Esc, and the options screen's fade-out.
fn leave_the_options() -> Vec<FrameInput> {
    let mut script = vec![EXIT, FrameInput::NONE];
    // A motif that doesn't give the screen's fade-out has its default.
    script.extend(idle_frames(mugen_screens::DEFAULT_OPTION_FADE_TIME as usize));
    script
}

/// The options screen's state, or a panic.
fn options_state(game: &RetroMugenGame) -> &mugen_screens::OptionsScreenState {
    match game.screen() {
        Screen::Options(state) => state,
        screen => panic!("the options screen: {screen:?}"),
    }
}

/// The title's selected item, or a panic.
fn title_item(game: &RetroMugenGame) -> MainMenuOption {
    let Screen::Title(state) = game.screen() else {
        panic!("the title: {:?}", game.screen())
    };
    game.resources().unwrap().motif.title.menu.items[state.selected].kind
}

/// Loads with `host`, and opens the options screen.
fn open_the_options(host: &mut Host, game: &mut RetroMugenGame) {
    for _ in 0..20 {
        host.frame(game, ButtonSet::EMPTY);
    }
    for input in to_the_options() {
        host.input(game, input);
    }
    options_state(game);
}

#[test]
fn leaving_the_options_goes_back_to_the_title_on_options() {
    let mut host = Host::new();
    let motif = format!("{MOTIF}[Option Info]\ncursor.move.snd = 100,0\n");
    host.files.insert("data/system.def", motif.into_bytes());
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    let events = host.tap(&mut game, PlayerButton::Down);
    assert!(
        events.contains(&GameEvent::play_sound(
            SoundBank::Motif,
            mugen_sounds::SoundId::new(100, 0)
        )),
        "{events:?}"
    );
    assert_eq!(options_state(&game).cursor(0), 1);
    for input in leave_the_options() {
        host.input(&mut game, input);
    }
    assert_eq!(title_item(&game), MainMenuOption::Options);
}

/// The taps that move the options screen's cursor, shown in `state`, down to `row` of its page.
fn taps_to_the_row(state: &mugen_screens::OptionsScreenState, row: mugen_screens::OptionRow) -> Vec<FrameInput> {
    let rows = state.rows();
    let index = rows
        .iter()
        .position(|each| each == row)
        .unwrap_or_else(|| panic!("{row:?} on the page"));
    let downs = (index + rows.count() - state.cursor(0)) % rows.count();
    (0..downs).flat_map(|_| tap(PlayerButton::Down)).collect()
}

#[test]
fn what_the_options_change_reaches_the_next_fight() {
    use mugen_screens::{OptionRow, OptionSetting};
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &idle_frames(20));
    play(&mut host, &mut game, &to_the_options());
    let before = game.state().settings.clone();
    for setting in [OptionSetting::Difficulty, OptionSetting::Life, OptionSetting::TimeLimit] {
        let taps = taps_to_the_row(options_state(&game), OptionRow::Setting(setting));
        play(&mut host, &mut game, &taps);
        play(&mut host, &mut game, &tap(PlayerButton::Right));
    }
    let settings = game.state().settings.clone();
    assert_eq!(settings.difficulty, before.difficulty + 1);
    assert_eq!(settings.life_percent, before.life_percent + 10, "life in tens");
    assert_ne!(settings.round_time, before.round_time);
    play(&mut host, &mut game, &leave_the_options());
    // From the title, back on Options, to versus, then the session's picks.
    for _ in 0..MainMenuOption::ALL.len() {
        if title_item(&game) == MainMenuOption::Versus {
            break;
        }
        play(&mut host, &mut game, &tap(PlayerButton::Down));
    }
    play(&mut host, &mut game, &tap(PlayerButton::Start));
    play_until(
        &mut host,
        &mut game,
        |game| matches!(game.screen(), Screen::Select(_)),
        200,
    );
    /// The frames of the session's script spent on the title.
    const ON_THE_TITLE: usize = 24;
    play(&mut host, &mut game, &fight_script()[ON_THE_TITLE..]);
    let Screen::Fight(state) = game.screen() else {
        panic!("a fight: {:?}", game.screen())
    };
    let fight = game.fight().unwrap();
    assert_eq!(state.fight.rules.life_percent, settings.life_percent);
    assert_eq!(
        state.fight.round_time,
        fight.fight_screen.time.round_ticks(settings.round_time)
    );
    assert_eq!(game.state().settings.difficulty, settings.difficulty);
}

#[test]
fn a_volume_change_on_the_options_screen_is_applied_at_once() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    let before = game.state().settings.volumes;
    let volume = mugen_screens::OptionRow::Setting(mugen_screens::OptionSetting::MasterVolume);
    for input in taps_to_the_row(options_state(&game), volume) {
        host.input(&mut game, input);
    }
    let events = host.tap(&mut game, PlayerButton::Left);
    let volumes = game.state().settings.volumes;
    assert!(volumes.master < before.master, "{volumes:?}");
    assert!(events.contains(&GameEvent::VolumesChanged(volumes)), "{events:?}");
}

/// A person with a pad and no keyboard opens Key Config, whose Config all waits for a key.
#[test]
fn a_pads_east_leaves_key_config_and_is_bound_in_joystick_config() {
    use mugen_input::{InputSource, PadInput};
    use mugen_screens::{KeyConfigItem, OptionRow};
    let east = FrameInput {
        menu_back_held: true,
        first_pressed: Some(InputSource::Pad(PadInput::East)),
        ..FrameInput::NONE
    };
    let asked = |game: &RetroMugenGame| options_state(game).key_config().map(|key_config| key_config.asked());
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    let open_row = |host: &mut Host, game: &mut RetroMugenGame, row: OptionRow| {
        for input in taps_to_the_row(options_state(game), row) {
            host.input(game, input);
        }
        host.tap(game, PlayerButton::A);
    };
    let press_east = |host: &mut Host, game: &mut RetroMugenGame| {
        host.input(game, east);
        host.input(game, FrameInput::NONE);
    };
    let first = KeyConfigItem::Button {
        player: 0,
        button: PlayerButton::Up,
    };
    let controls = game.state().settings.controls;
    open_row(&mut host, &mut game, OptionRow::InputConfig);
    open_row(&mut host, &mut game, OptionRow::KeyConfig);
    host.tap(&mut game, PlayerButton::A);
    assert_eq!(asked(&game), Some(Some(first)));
    press_east(&mut host, &mut game);
    assert_eq!(asked(&game), Some(None), "it stays on the key config");
    press_east(&mut host, &mut game);
    assert_eq!(asked(&game), None, "back on the input page");
    assert_eq!(game.state().settings.controls, controls);

    open_row(&mut host, &mut game, OptionRow::JoystickConfig);
    host.tap(&mut game, PlayerButton::Down);
    host.tap(&mut game, PlayerButton::A);
    assert_eq!(asked(&game), Some(Some(first)));
    press_east(&mut host, &mut game);
    assert_eq!(asked(&game), Some(None));
    let pad = game.state().settings.controls[0].pad;
    assert_eq!(pad.input(PlayerButton::Up), Some(PadInput::East));
}

#[test]
fn save_and_load_on_the_options_screen_keep_and_take_back_the_settings() {
    use mugen_screens::{OptionRow, OptionSetting, OptionsMessage, SaveStatus};
    // Save: what the settings are is handed to the host to keep, and the box says how it went.
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    for input in taps_to_the_row(options_state(&game), OptionRow::OptionsFile) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::Right);
    let events = host.tap(&mut game, PlayerButton::A);
    let text = game.state().settings.saved_text();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, GameEvent::SaveSettings { text: saved, .. } if *saved == text)),
        "{events:?}"
    );
    assert_eq!(
        options_state(&game).message(),
        Some(OptionsMessage::Save(SaveStatus::Saving))
    );
    game.save_status(SaveStatus::Saved);
    assert_eq!(
        options_state(&game).message(),
        Some(OptionsMessage::Save(SaveStatus::Saved))
    );

    // Load: what was saved comes back over what changed since.
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    load_with_saved_settings(&mut host, &mut game, Some(SAVED_SETTINGS));
    let saved = game.state().settings.difficulty;
    for input in to_the_options() {
        host.input(&mut game, input);
    }
    for input in taps_to_the_row(options_state(&game), OptionRow::Setting(OptionSetting::Difficulty)) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::Left);
    assert_ne!(game.state().settings.difficulty, saved);
    for input in taps_to_the_row(options_state(&game), OptionRow::OptionsFile) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::A);
    assert_eq!(game.state().settings.difficulty, saved);
    assert_eq!(options_state(&game).message(), Some(OptionsMessage::Loaded));
}

#[test]
fn the_options_screen_takes_the_menu_fallback() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    let cursor = options_state(&game).cursor(0);
    let mut fallback_down = FrameInput::NONE;
    fallback_down.menu_fallback_held[0] = ButtonSet::EMPTY.with(PlayerButton::Down);
    host.input(&mut game, fallback_down);
    host.input(&mut game, FrameInput::NONE);
    assert_ne!(options_state(&game).cursor(0), cursor, "the fallback's Down moves it");
}

/// The team page has no key of its own: F2 on the main page leads nowhere, and its row opens it.
#[test]
fn the_options_team_page_opens_from_its_row_and_not_from_f2() {
    use mugen_screens::{OptionRow, OptionsPage};
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    for input in function_key_tap(mugen_input::FunctionKey::F2) {
        host.input(&mut game, input);
    }
    assert_eq!(options_state(&game).page(), OptionsPage::Main, "F2 leads nowhere");
    for input in taps_to_the_row(options_state(&game), OptionRow::TeamConfig) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::A);
    assert_eq!(options_state(&game).page(), OptionsPage::Team);
}

/// A host that remaps controls says so, and the options screen it opens shows the pads fixed
/// on; one that doesn't leaves them to the players.
#[test]
fn the_options_screen_knows_when_the_host_remaps_controls() {
    for host_remaps_controls in [false, true] {
        let mut host = Host::new();
        let mut game = RetroMugenGame::new(1);
        game.set_host_remaps_controls(host_remaps_controls);
        open_the_options(&mut host, &mut game);
        let state = options_state(&game);
        assert_eq!(state.joystick_fixed(), host_remaps_controls);
        assert_eq!(
            state.joystick_config_available(),
            !host_remaps_controls,
            "the pads' bindings are the game's to change only where the host doesn't remap them"
        );
    }
}

/// Esc pressed or F1 to F4, for one frame, then nothing.
fn function_key_tap(key: mugen_input::FunctionKey) -> [FrameInput; 2] {
    [
        FrameInput {
            function_keys_held: mugen_input::FunctionKeySet::EMPTY.with(key),
            ..FrameInput::NONE
        },
        FrameInput::NONE,
    ]
}

/// A frame in which `key` is newly pressed, then one with nothing.
fn key_tap(key: mugen_input::KeyCode) -> [FrameInput; 2] {
    [
        FrameInput {
            first_pressed: Some(mugen_input::InputSource::Key(key)),
            ..FrameInput::NONE
        },
        FrameInput::NONE,
    ]
}

/// The keys a capture gives player 1, Up to Start.
const CAPTURED_KEYS: [mugen_input::KeyCode; 11] = {
    use mugen_input::KeyCode;
    [
        KeyCode::KeyI,
        KeyCode::KeyK,
        KeyCode::KeyJ,
        KeyCode::KeyL,
        KeyCode::KeyZ,
        KeyCode::KeyX,
        KeyCode::KeyC,
        KeyCode::KeyA,
        KeyCode::KeyS,
        KeyCode::KeyD,
        KeyCode::Enter,
    ]
};

/// From the options' main page: F1 to the input page, F1 to the key config, F1 to ask for
/// player 1's keys, each of [`CAPTURED_KEYS`], then Esc back to the input page. Gives what the
/// game asked for meanwhile.
fn capture_keys_on_the_options_screen(host: &mut Host, game: &mut RetroMugenGame) -> Vec<GameEvent> {
    use mugen_input::FunctionKey;
    let mut script = Vec::new();
    for _ in 0..3 {
        script.extend(function_key_tap(FunctionKey::F1));
    }
    for key in CAPTURED_KEYS {
        script.extend(key_tap(key));
    }
    let mut events = Vec::new();
    for input in script {
        events.extend(host.input(game, input));
    }
    assert!(
        options_state(game)
            .key_config()
            .is_some_and(|key_config| key_config.asked().is_none()),
        "every button was asked for"
    );
    events.extend(host.input(game, EXIT));
    events.extend(host.input(game, FrameInput::NONE));
    events
}

#[test]
fn keys_captured_on_the_options_screen_go_into_the_settings_and_are_bound_at_once() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    let before = game.state().settings.controls;
    let events = capture_keys_on_the_options_screen(&mut host, &mut game);
    let controls = game.state().settings.controls;
    assert_eq!(
        controls[0].keys,
        mugen_input::ButtonBindings::new(CAPTURED_KEYS.map(Some)),
        "the next fight plays with them"
    );
    assert_eq!(controls[1], before[1], "player 2's are kept");
    assert_eq!(controls[0].pad, before[0].pad);
    let bound: Vec<_> = events
        .iter()
        .filter(|event| matches!(event, GameEvent::ControlsChanged(_)))
        .collect();
    assert_eq!(bound, [&GameEvent::ControlsChanged(controls)], "bound once, on leaving");
    let state = options_state(&game);
    assert_eq!(state.key_config(), None);
    assert_eq!(state.page(), mugen_screens::OptionsPage::Input);
}

/// What the key config asks for while it asks for player 1's `button`.
fn asked_of_player_1(button: PlayerButton) -> mugen_screens::KeyConfigItem {
    mugen_screens::KeyConfigItem::Button { player: 0, button }
}

#[test]
fn a_key_pressed_on_a_frame_of_two_ticks_binds_one_button() {
    use mugen_input::{FunctionKey, InputSource, KeyCode};
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    for _ in 0..3 {
        for input in function_key_tap(FunctionKey::F1) {
            host.input(&mut game, input);
        }
    }
    let press = FrameInput {
        first_pressed: Some(InputSource::Key(KeyCode::KeyQ)),
        ..FrameInput::NONE
    };
    game.update(TICK * 2, press).unwrap();
    let key_config = options_state(&game).key_config().expect("the key config");
    assert_eq!(
        key_config.asked(),
        Some(asked_of_player_1(PlayerButton::Down)),
        "Up took the key, Down still asks"
    );
    let keys = game.state().settings.controls[0].keys;
    assert_eq!(keys.input(PlayerButton::Up), Some(KeyCode::KeyQ));
}

#[test]
fn captured_keys_saved_on_the_options_screen_come_back_in_a_new_game() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    capture_keys_on_the_options_screen(&mut host, &mut game);
    // Esc to the main page, down past the bottom to Load/Save, right to Save, and choose it.
    let mut script = vec![EXIT, FrameInput::NONE];
    for _ in 0..3 {
        script.extend(tap(PlayerButton::Up));
    }
    script.extend(tap(PlayerButton::Right));
    script.extend(tap(PlayerButton::A));
    let mut events = Vec::new();
    for input in script {
        events.extend(host.input(&mut game, input));
    }
    let saved = events
        .iter()
        .find_map(|event| match event {
            GameEvent::SaveSettings { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("Save asks the host to keep the settings");
    assert!(saved.contains("Jump = KeyI"), "{saved}");

    let mut next_host = Host::new();
    let mut next_game = RetroMugenGame::new(1);
    load_with_saved_settings(&mut next_host, &mut next_game, Some(&saved));
    assert_eq!(
        next_game.state().settings.controls,
        game.state().settings.controls,
        "kept across games"
    );
}

#[test]
fn a_player_with_every_control_off_turns_their_pad_back_on_through_the_menu_fallback() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    let locked_out = "[Settings]\nVersion = 3\n[Input]\nP1.UseKeyboard = 0\nP1.Joystick.type = 0\n";
    load_with_saved_settings(&mut host, &mut game, Some(locked_out));
    let controls = game.state().settings.controls[0];
    assert!(!controls.keyboard_enabled && !controls.pad_enabled, "{controls:?}");
    // Nothing but player 1's fallback: their pad on the default layout, or their stock keys.
    let fallback = |button: PlayerButton| {
        [
            FrameInput {
                menu_fallback_held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
                ..FrameInput::NONE
            },
            FrameInput::NONE,
        ]
    };
    let mut script = Vec::new();
    // Up to Exit, up to Options, Start, the fades.
    for button in [PlayerButton::Up, PlayerButton::Up, PlayerButton::Start] {
        script.extend(fallback(button));
    }
    script.extend(fades_to_the_options());
    // Down to Input Config, choose it, down to Joystick, and right.
    for _ in 0..7 {
        script.extend(fallback(PlayerButton::Down));
    }
    script.extend(fallback(PlayerButton::A));
    script.extend(fallback(PlayerButton::Down));
    script.extend(fallback(PlayerButton::Right));
    let mut events = Vec::new();
    for input in script {
        events.extend(host.input(&mut game, input));
    }
    let controls = game.state().settings.controls;
    assert!(controls[0].pad_enabled, "player 1's pad is on again");
    assert!(events.contains(&GameEvent::ControlsChanged(controls)), "{events:?}");
}

/// What a host reads of player 1's pad on the default layout: what a fight holds, what menus
/// hold, and what picking a character holds.
fn pad_frame(fight: ButtonSet, menus: ButtonSet, picking: ButtonSet) -> FrameInput {
    FrameInput {
        held: [fight, ButtonSet::EMPTY],
        menu_difference: [mugen_input::HeldDifference::between(fight, menus), Default::default()],
        picking_difference: [mugen_input::HeldDifference::between(fight, picking), Default::default()],
        ..FrameInput::NONE
    }
}

/// A pad's face or shoulder button bound to `button`, which confirms in menus only when it is
/// South.
fn pad_button(button: PlayerButton, is_south: bool) -> FrameInput {
    let held = ButtonSet::EMPTY.with(button);
    let menus = if is_south { held } else { ButtonSet::EMPTY };
    pad_frame(held, menus, held)
}

fn pad_south() -> FrameInput {
    pad_button(PlayerButton::A, true)
}

fn pad_west() -> FrameInput {
    pad_button(PlayerButton::X, false)
}

fn pad_north() -> FrameInput {
    pad_button(PlayerButton::Y, false)
}

/// The East of the first player's pad: B in a fight, the back button elsewhere.
fn pad_east() -> FrameInput {
    FrameInput {
        menu_back_held: true,
        pad_back_held: [true, false],
        ..pad_frame(
            ButtonSet::EMPTY.with(PlayerButton::B),
            ButtonSet::EMPTY,
            ButtonSet::EMPTY,
        )
    }
}

/// The Start of the first player's pad: it pauses, and holds nothing.
fn pad_start() -> FrameInput {
    FrameInput {
        pause_held: true,
        pad_pause_held: [true, false],
        ..FrameInput::NONE
    }
}

/// `input` with the pad input `pressed` newly pressed, as a capture reads it.
fn first_pressing(input: FrameInput, pressed: mugen_input::PadInput) -> FrameInput {
    FrameInput {
        first_pressed: Some(mugen_input::InputSource::Pad(pressed)),
        ..input
    }
}

/// Holds `input` for a frame, then lets go for one.
fn tap_input(host: &mut Host, game: &mut RetroMugenGame, input: FrameInput) -> Vec<GameEvent> {
    let mut events = host.input(game, input);
    events.extend(host.input(game, FrameInput::NONE));
    events
}

/// Whether the title is still there and has nothing chosen.
fn title_waits(game: &RetroMugenGame) -> bool {
    matches!(game.screen(), Screen::Title(state) if !state.is_leaving())
}

/// A stray East can't quit the game from the title: the keyboard's Esc and a host's back
/// button still do.
#[test]
fn a_pads_east_does_nothing_on_the_title() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    let item = title_item(&game);
    for _ in 0..3 {
        let events = tap_input(&mut host, &mut game, pad_east());
        assert!(!events.contains(&GameEvent::Quit));
    }
    assert!(title_waits(&game), "{:?}", game.screen());
    assert_eq!(title_item(&game), item);
    let mut events = tap_input(&mut host, &mut game, EXIT);
    events.extend(
        idle_frames(3)
            .into_iter()
            .flat_map(|input| host.input(&mut game, input)),
    );
    assert!(events.contains(&GameEvent::Quit), "Esc still leaves");
}

/// On the title and the options screen a pad confirms with South alone, as Godot's
/// `ui_accept` has it.
#[test]
fn a_pads_west_north_and_start_dont_confirm_on_the_title_or_the_options() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        host.frame(&mut game, ButtonSet::EMPTY);
    }
    for input in [pad_west(), pad_north(), pad_start()] {
        tap_input(&mut host, &mut game, input);
        assert!(title_waits(&game), "{input:?}");
    }
    // Start, the pause button, opened the information box instead: again sends it back up.
    tap_input(&mut host, &mut game, pad_start());
    tap_input(&mut host, &mut game, pad_south());
    assert!(!title_waits(&game), "South confirms");

    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    // Up from the first row wraps round to Return to Main Menu, which leaves when chosen.
    host.tap(&mut game, PlayerButton::Up);
    for input in [pad_west(), pad_north(), pad_start()] {
        tap_input(&mut host, &mut game, input);
        assert!(!options_state(&game).is_leaving(), "{input:?}");
    }
    tap_input(&mut host, &mut game, pad_south());
    assert!(options_state(&game).is_leaving(), "South confirms");
}

#[test]
fn a_pads_east_backs_out_of_the_options_pages() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    for input in function_key_tap(mugen_input::FunctionKey::F1) {
        host.input(&mut game, input);
    }
    assert_eq!(options_state(&game).page(), mugen_screens::OptionsPage::Input);
    tap_input(&mut host, &mut game, pad_east());
    assert_eq!(options_state(&game).page(), mugen_screens::OptionsPage::Main);
    tap_input(&mut host, &mut game, pad_east());
    for input in idle_frames(12) {
        host.input(&mut game, input);
    }
    assert_eq!(title_item(&game), MainMenuOption::Options);
}

/// While Joystick Config asks, East and Start are inputs to bind like any other, and only the
/// host's back button cancels; the press that starts it binds nothing.
#[test]
fn a_joystick_config_capture_takes_east_and_start() {
    use mugen_input::PadInput;
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    open_the_options(&mut host, &mut game);
    for input in function_key_tap(mugen_input::FunctionKey::F1) {
        host.input(&mut game, input);
    }
    host.tap(&mut game, PlayerButton::Down);
    host.tap(&mut game, PlayerButton::Down);
    // South opens Joystick Config, and again starts asking from Config all.
    tap_input(&mut host, &mut game, first_pressing(pad_south(), PadInput::South));
    tap_input(&mut host, &mut game, first_pressing(pad_south(), PadInput::South));
    assert!(options_state(&game).is_capturing());
    let before = game.state().settings.controls[0].pad;
    tap_input(&mut host, &mut game, first_pressing(pad_east(), PadInput::East));
    tap_input(&mut host, &mut game, first_pressing(pad_start(), PadInput::Start));
    let key_config = options_state(&game).key_config().expect("Joystick Config shows");
    assert_eq!(key_config.asked(), Some(asked_of_player_1(PlayerButton::Left)));
    let pad = game.state().settings.controls[0].pad;
    assert_eq!(pad.input(PlayerButton::Up), Some(PadInput::East));
    assert_eq!(pad.input(PlayerButton::Down), Some(PadInput::Start));
    // Esc puts the column back, and Joystick Config stays.
    tap_input(&mut host, &mut game, EXIT);
    let key_config = options_state(&game).key_config().expect("still shows");
    assert_eq!(key_config.asked(), None);
    assert_eq!(game.state().settings.controls[0].pad, before);
}

/// Plays the session host's frames from loading to the select screen, choosing Versus with a
/// pad's South.
fn to_versus_select_with_a_pad(host: &mut SessionHost, game: &mut RetroMugenGame) {
    let down = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::Down), ButtonSet::EMPTY],
        ..FrameInput::NONE
    };
    let mut script = idle_frames(20);
    script.extend([down, FrameInput::NONE, pad_south(), FrameInput::NONE]);
    script.extend(idle_frames(10));
    play(host, game, &script);
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
}

/// Player 1's first pick on the select screen.
fn first_pick(game: &RetroMugenGame) -> Option<mugen_screens::SelectedCharacter> {
    let Screen::Select(state) = game.screen() else {
        panic!("the select screen: {:?}", game.screen())
    };
    state.players[0].last_pick().map(|pick| pick.character)
}

/// Picking a character, a pad's buttons pick with their own palettes, as keys do; East goes
/// back to the title.
#[test]
fn on_the_select_screen_a_pads_west_picks_with_xs_palette_and_east_goes_back() {
    let six_palettes = b"[Info]\nname = One\n[Files]\nsprite = one.sff\nanim = one.air\ncns = one.cns\nst = one.cns\n\
cmd = one.cmd\npal1 = a.act\npal2 = a.act\npal3 = a.act\npal4 = a.act\npal5 = a.act\npal6 = a.act\n";
    let mut palettes = Vec::new();
    for (pick, keyboard) in [(pad_west(), PlayerButton::X), (pad_south(), PlayerButton::A)] {
        let mut chosen = Vec::new();
        let keys = FrameInput {
            held: [ButtonSet::EMPTY.with(keyboard), ButtonSet::EMPTY],
            ..FrameInput::NONE
        };
        for input in [pick, keys] {
            let mut host = SessionHost::new(PortraitArrival::Immediately);
            host.files
                .insert("chars/one/one.def".to_string(), six_palettes.to_vec());
            let mut game = RetroMugenGame::new(1);
            to_versus_select_with_a_pad(&mut host, &mut game);
            play(&mut host, &mut game, &[input, FrameInput::NONE]);
            chosen.push(first_pick(&game).expect("picked").palette);
        }
        assert_eq!(chosen[0], chosen[1], "{keyboard:?} on a pad and a key");
        palettes.push(chosen[0]);
    }
    assert_ne!(palettes[0], palettes[1], "X's palette isn't A's");

    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(1);
    to_versus_select_with_a_pad(&mut host, &mut game);
    let mut script = vec![pad_east(), FrameInput::NONE];
    script.extend(idle_frames(10));
    let events = play(&mut host, &mut game, &script);
    assert!(matches!(game.screen(), Screen::Title(_)), "{:?}", game.screen());
    assert!(events.contains(&GameEvent::VersusSessionEnded));
    let Screen::Title(state) = game.screen() else {
        unreachable!()
    };
    assert_eq!(
        game.resources().unwrap().motif.title.menu.items[state.selected].kind,
        MainMenuOption::Versus
    );
}

/// A pad's Start pauses a fight and unpauses it, and a pad's Select, M.U.G.E.N's Start, doesn't.
#[test]
fn a_pads_start_pauses_a_fight_and_its_select_doesnt() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    play(&mut host, &mut game, &fight_script());
    let paused = |game: &RetroMugenGame| match game.screen() {
        Screen::Fight(state) => state.paused,
        screen => panic!("the fight: {screen:?}"),
    };
    assert!(!paused(&game));
    let select = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::Start), ButtonSet::EMPTY],
        ..FrameInput::NONE
    };
    play(&mut host, &mut game, &[select, FrameInput::NONE]);
    assert!(!paused(&game), "Select is a player's Start");
    play(&mut host, &mut game, &[pad_start(), FrameInput::NONE]);
    assert!(paused(&game));
    assert!(
        !game.state().input.players[0].held.contains(PlayerButton::Start),
        "Start holds no button"
    );
    play(&mut host, &mut game, &[pad_start(), FrameInput::NONE]);
    assert!(!paused(&game));
    // East is B in a fight, and doesn't leave it.
    play(&mut host, &mut game, &[pad_east(), FrameInput::NONE]);
    play(&mut host, &mut game, &idle_frames(40));
    assert!(matches!(game.screen(), Screen::Fight(_)), "{:?}", game.screen());
}

#[test]
fn a_display_frame_shorter_than_a_tick_runs_none_so_the_frame_before_shows_again() {
    let mut host = Host::new();
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        if host.frame(&mut game, ButtonSet::EMPTY).contains(&GameEvent::Loaded) {
            break;
        }
    }
    assert!(game.resources().is_some());
    // Two presentations a tick, as on a display twice the tick rate.
    let half_tick = TICK / 2;
    let mut ran = Vec::new();
    for _ in 0..8 {
        game.update(half_tick, FrameInput::default()).unwrap();
        host.serve(&mut game);
        ran.push(game.ticks_in_last_update());
    }
    assert_eq!(
        ran.iter().sum::<u32>(),
        4,
        "four ticks in eight half-tick frames: {ran:?}"
    );
    assert_eq!(ran.iter().filter(|&&ticks| ticks == 0).count(), 4, "{ran:?}");
}

/// The select screen of a versus session, a few ticks after it starts.
fn on_select(host: &mut SessionHost, game: &mut RetroMugenGame) {
    for input in session_script() {
        host.frame(game, input);
        if matches!(game.screen(), Screen::Select(_)) {
            break;
        }
    }
    assert!(matches!(game.screen(), Screen::Select(_)), "{:?}", game.screen());
    play(host, game, &idle_frames(5));
}

fn select_tick(screen: &Screen) -> u32 {
    let Screen::Select(state) = screen else {
        panic!("the select screen: {screen:?}");
    };
    state.tick
}

fn select_cursors(screen: &Screen) -> [mugen_screens::PlayerSelectionState; 2] {
    let Screen::Select(state) = screen else {
        panic!("the select screen: {screen:?}");
    };
    state.players.clone()
}

fn sounds_in(events: &[GameEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, GameEvent::PlaySound { .. }))
        .count()
}

#[test]
fn pause_stops_a_screen_scroll_lock_steps_it_and_nothing_pressed_meanwhile_comes_back() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(7);
    on_select(&mut host, &mut game);
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    let step = FrameInput {
        step_held: true,
        ..FrameInput::NONE
    };
    let right = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::Right), ButtonSet::EMPTY],
        ..FrameInput::NONE
    };
    let ran = select_tick(game.screen());
    host.frame(&mut game, pause);
    assert!(game.screen_paused());
    assert_eq!(
        select_tick(game.screen()),
        ran,
        "the tick Pause is pressed on doesn't run"
    );
    play(&mut host, &mut game, &idle_frames(10));
    assert_eq!(select_tick(game.screen()), ran);
    // Scroll Lock runs a tick for each press, and it stays paused.
    play(&mut host, &mut game, &[step, step, FrameInput::NONE, step]);
    assert!(game.screen_paused());
    assert_eq!(select_tick(game.screen()), ran + 2);
    // A press made while paused does nothing, then or later.
    let cursors = select_cursors(game.screen());
    let events = play(&mut host, &mut game, &[right, right]);
    assert_eq!(sounds_in(&events), 0);
    // Pause again lets it go on from the tick it is pressed on.
    host.frame(&mut game, FrameInput::NONE);
    host.frame(&mut game, pause);
    assert!(!game.screen_paused());
    assert_eq!(select_tick(game.screen()), ran + 3);
    let events = play(&mut host, &mut game, &idle_frames(3));
    assert_eq!(select_tick(game.screen()), ran + 6);
    assert_eq!(select_cursors(game.screen()), cursors);
    assert_eq!(sounds_in(&events), 0);
}

#[test]
fn pause_on_a_screens_first_tick_pauses_it() {
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    let mut game = RetroMugenGame::new(7);
    for input in session_script() {
        host.frame(&mut game, input);
        if matches!(game.screen(), Screen::Select(_)) {
            break;
        }
    }
    assert_eq!(select_tick(game.screen()), 0, "it hasn't run yet");
    host.frame(&mut game, pause);
    assert!(game.screen_paused());
    assert_eq!(select_tick(game.screen()), 0);

    // The logo's first tick is the first to read the input: a Pause held since the game was loading
    // pauses it, and the next press unpauses it.
    let mut host = Host::new();
    let motif = MOTIF.replace("[Files]\n", "[Files]\nlogo.storyboard = logo.def\n");
    host.files.insert("data/system.def", motif.into_bytes());
    host.files.insert("data/logo.def", LOGO.as_bytes().to_vec());
    host.files.insert("data/logo.sff", empty_sprite_file());
    host.files.insert("data/logo.snd", empty_sound_file());
    let mut game = RetroMugenGame::new(1);
    for _ in 0..20 {
        if host.input(&mut game, pause).contains(&GameEvent::Loaded) {
            break;
        }
    }
    assert!(matches!(game.screen(), Screen::Logo(_)), "{:?}", game.screen());
    host.input(&mut game, pause);
    assert!(game.screen_paused());
    host.input(&mut game, FrameInput::NONE);
    host.input(&mut game, pause);
    assert!(!game.screen_paused());
}

#[test]
fn esc_leaves_a_paused_screen_as_it_leaves_one_that_runs() {
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    /// How many ticks after Esc, its own included, the title is back.
    fn ticks_to_the_title(before_esc: &[FrameInput]) -> usize {
        let mut host = SessionHost::new(PortraitArrival::Immediately);
        let mut game = RetroMugenGame::new(7);
        on_select(&mut host, &mut game);
        play(&mut host, &mut game, before_esc);
        assert_eq!(game.screen_paused(), !before_esc.is_empty());
        let mut input = EXIT;
        for ticks in 0..200 {
            if on_the_title(&game) {
                return ticks;
            }
            host.frame(&mut game, input);
            assert!(!game.screen_paused(), "Esc unpauses");
            input = FrameInput::NONE;
        }
        panic!("Esc never left: {:?}", game.screen());
    }
    let running = ticks_to_the_title(&[]);
    assert!(running > 0);
    assert_eq!(ticks_to_the_title(&[pause, FrameInput::NONE]), running);
}

#[test]
fn the_title_keeps_its_pause_button_for_its_information_box() {
    let mut host = SessionHost::new(PortraitArrival::Immediately);
    add_fight_files(&mut host.files);
    let mut game = RetroMugenGame::new(7);
    while !matches!(game.screen(), Screen::Title(_)) {
        play(&mut host, &mut game, &idle_frames(1));
    }
    play(&mut host, &mut game, &idle_frames(3));
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    host.frame(&mut game, pause);
    assert!(!game.screen_paused());
    assert!(
        matches!(game.screen(), Screen::Title(title) if !title.is_waiting()),
        "the box came down"
    );
}
