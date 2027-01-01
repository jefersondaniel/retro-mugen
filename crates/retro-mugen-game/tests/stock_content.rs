//! Loads the motifs of a M.U.G.E.N content folder from disk. Runs only
//! when `RETRO_MUGEN_CONTENT` names that folder; the content is never part
//! of this repository.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mugen_config::Stereo;
use mugen_fight::{FightRumble, FightSoundStop};
use mugen_file_system::{FileAnswer, FileRequest, Necessity, RangeBytes};
use mugen_fonts::{BankType, Font, FontVersion2Definition, FontVersion2Kind, TrueTypeFile};
use mugen_geometry::{IVec2, Size};
use mugen_input::TickInput;
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::{
    options_font_height, CellPosition, CharacterReference, LargePortraitPlace, MainMenuOption, SelectCell,
    LARGE_PORTRAIT, SMALL_PORTRAIT,
};
use mugen_sounds::SoundId;
use mugen_sprites::{SpriteError, SpriteId};
use retro_mugen_game::{
    output_size, FightRequests, GameEvent, PortraitChange, PortraitKind, RetroMugenGame, Screen, SoundRequest,
    StoryboardKind, StoryboardScreen,
};

/// Makes a select cache from a content folder, as the tool does.
#[path = "../../mugen-screens/examples/write_select_cache.rs"]
#[allow(dead_code)]
mod write_select_cache;

/// Files answered in place of the content folder's, by path.
type Overlay = HashMap<String, Vec<u8>>;

const TICKS_PLAYED: u32 = 600;
const PRESS_EVERY_TICKS: u32 = 40;
const TICKS_BETWEEN_ROLLBACKS: u32 = 7;
const ROLLBACK_LENGTH: u32 = 12;

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Stands in for the host's background workers: each job the game left at its desk is done on
/// the spot and brought back.
fn work_out_jobs(game: &mut RetroMugenGame) {
    while let Some(job) = game.move_catalogs.take_job() {
        let result = job.run();
        game.move_catalogs.complete(result);
    }
}

/// Reads a file as a desktop host would: only a missing file is "not
/// found"; any other error is a failure.
fn read(path: &Path) -> FileAnswer {
    match std::fs::read(path) {
        Ok(bytes) => FileAnswer::Found(bytes.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
        Err(error) => FileAnswer::Failed(error.to_string()),
    }
}

/// Loads with `mugen.cfg` naming `motif`, and returns the files requested.
fn load(content: &Path, motif: &str) -> (RetroMugenGame, Vec<String>) {
    load_with(content, motif, &Overlay::new())
}

/// The same, answering the files of `overlay` with its bytes.
fn load_with(content: &Path, motif: &str, overlay: &Overlay) -> (RetroMugenGame, Vec<String>) {
    let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
    let config = config.replace("motif = data/mugen1/system.def", &format!("motif = {motif}"));
    let mut game = RetroMugenGame::new(1);
    let mut requested = Vec::new();
    for _ in 0..50 {
        let events = game.update(Duration::ZERO, FrameInput::default()).unwrap();
        for request in game.files.take_requests() {
            requested.push(request.path.clone());
            let answer = if request.path == "data/mugen.cfg" {
                FileAnswer::Found(config.as_bytes().into())
            } else if let Some(bytes) = overlay.get(&request.path) {
                FileAnswer::Found(bytes.as_slice().into())
            } else {
                read(&content.join(&request.path))
            };
            game.files.complete(request, answer);
        }
        if events.contains(&GameEvent::Loaded) {
            break;
        }
    }
    assert!(
        game.resources().is_some(),
        "{motif} did not load; requested {requested:?}"
    );
    (game, requested)
}

/// The stock motifs.
const STOCK_MOTIFS: [&str; 3] = ["data/system.def", "data/kfm/system.def", "data/mugen1/system.def"];
/// The motif whose logo storyboard plays first.
const KFM_MOTIF: &str = "data/kfm/system.def";
/// The stock `mugen.cfg`'s `[Sound]`: `StereoEffects = 1`, `PanningWidth = 240`,
/// `ReverseStereo = 0`.
const STOCK_STEREO: Stereo = Stereo {
    effects: true,
    panning_width: 240,
    reversed: false,
};
/// `pN.random.move.snd` in every stock motif.
const STOCK_RANDOM_MOVE_SOUND: SoundId = SoundId::new(100, 0);
/// `[Option Info]`'s `cursor.move.snd`, `cursor.done.snd` and `cancel.snd` in every stock motif.
const STOCK_OPTION_SOUNDS: [SoundId; 3] = [SoundId::new(100, 0), SoundId::new(100, 1), SoundId::new(100, 2)];
/// The sprite every stock options background tiles.
const STOCK_OPTION_BACKGROUND_SPRITE: SpriteId = SpriteId::new(100, 0);
/// The stock `font/options.def`: its `Size`, `Spacing`, `Offset` and `Blend`, and the TrueType
/// file it names, which the stock content doesn't have.
const STOCK_OPTIONS_FONT_SIZE: Size = Size::new(6, 11);
const STOCK_OPTIONS_FONT_SPACING: IVec2 = IVec2::new(1, 0);
const STOCK_OPTIONS_FONT_OFFSET: IVec2 = IVec2::ZERO;
const STOCK_OPTIONS_FONT_SMOOTH: bool = true;
const STOCK_OPTIONS_TRUETYPE_FILE: &str = "arial.ttf";

#[test]
fn loads_the_stock_motifs() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for motif_path in STOCK_MOTIFS {
        let (game, requested) = load(&content, motif_path);
        let resources = game.resources().unwrap();
        let motif = &resources.motif;
        let items = &motif.title.menu.items;
        for option in [MainMenuOption::Arcade, MainMenuOption::Options, MainMenuOption::Exit] {
            assert!(
                items.iter().any(|item| item.kind == option),
                "{motif_path}: its menu has {option:?}"
            );
        }
        for (slot, named) in motif.files.fonts.iter().enumerate() {
            assert_eq!(
                resources.fonts[slot].is_some(),
                named.is_some(),
                "{motif_path}: font{slot} loads when named"
            );
        }
        let sounds = resources.sounds.as_ref().expect("the motif's sounds load");
        assert_eq!(
            resources.config.stereo, STOCK_STEREO,
            "{motif_path}: mugen.cfg's [Sound]"
        );
        for player in &motif.select.players {
            assert_eq!(player.random_move_sound, Some(STOCK_RANDOM_MOVE_SOUND), "{motif_path}");
        }
        assert!(sounds.contains(STOCK_RANDOM_MOVE_SOUND));
        assert!(
            !motif.select.random_move_sound_cancels,
            "{motif_path}: random move sounds play over each other"
        );
        let unloaded: Vec<&String> = requested
            .iter()
            .filter(|path| path.starts_with("chars/") || path.starts_with("stages/") || path.ends_with("fight.def"))
            .collect();
        assert!(
            unloaded.is_empty(),
            "{motif_path}: no character, stage or fight is read to load the motif: {unloaded:?}"
        );
        assert_eq!(
            matches!(game.screen(), Screen::Logo(_)),
            motif_path == KFM_MOTIF,
            "{motif_path} starts on its logo only when it has one: {:?}",
            game.screen()
        );
        assert_options_screen(&game, motif_path);
    }
}

/// The stock motifs' options screen: its sounds, its background and the sprite it tiles, its
/// TrueType font opened at the output screen's size with its spacing and file, and the bitmap
/// font behind it.
fn assert_options_screen(game: &RetroMugenGame, motif_path: &str) {
    let resources = game.resources().unwrap();
    let options = &resources.motif.options;
    assert_eq!(
        [
            options.cursor_move_sound,
            options.cursor_done_sound,
            options.cancel_sound
        ],
        STOCK_OPTION_SOUNDS.map(Some),
        "{motif_path}: [Option Info]'s sounds"
    );
    let sounds = resources.sounds.as_ref().unwrap();
    assert!(STOCK_OPTION_SOUNDS.iter().all(|sound| sounds.contains(*sound)));
    assert!(
        !resources.motif.options_background.elements.is_empty(),
        "{motif_path}: [OptionBGdef]'s elements"
    );
    assert!(resources.options_sprites.contains(STOCK_OPTION_BACKGROUND_SPRITE));

    let height = options_font_height(output_size(&resources.space).height);
    let written = FontVersion2Definition {
        size: STOCK_OPTIONS_FONT_SIZE,
        spacing: STOCK_OPTIONS_FONT_SPACING,
        offset: STOCK_OPTIONS_FONT_OFFSET,
        bank_type: BankType::Palette,
        kind: FontVersion2Kind::TrueType {
            font_file: STOCK_OPTIONS_TRUETYPE_FILE.to_string(),
            smooth: STOCK_OPTIONS_FONT_SMOOTH,
        },
    };
    let Font::TrueType(font) = &*resources.options_fonts.font else {
        panic!("{motif_path}: the options font is TrueType");
    };
    assert_eq!(font.size, written.with_height(Some(height)).size, "{motif_path}");
    assert_eq!(
        (font.spacing, font.offset, font.smooth),
        (
            STOCK_OPTIONS_FONT_SPACING,
            STOCK_OPTIONS_FONT_OFFSET,
            STOCK_OPTIONS_FONT_SMOOTH
        )
    );
    assert!(
        matches!(&font.file, TrueTypeFile::Missing { name } if name.ends_with(STOCK_OPTIONS_TRUETYPE_FILE)),
        "{motif_path}: the file it names, which the content lacks: {:?}",
        font.file
    );
    assert!(
        matches!(resources.options_fonts.fallback.as_deref(), Some(Font::Bitmap(_))),
        "{motif_path}: the bitmap font behind it"
    );
}

#[test]
fn the_kfm_logo_and_intro_play_once_then_the_title_starts() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let (mut game, _) = load(&content, "data/kfm/system.def");
    let mut logo_finished = 0;
    let mut intro_shown = false;
    let mut intro_released = 0;
    for _ in 0..TICKS_TO_WAIT {
        let events = game.update(retro_mugen_game::TICK, FrameInput::default()).unwrap();
        serve(&mut game, &content);
        logo_finished += events.iter().filter(|event| **event == GameEvent::LogoFinished).count();
        intro_released += events
            .iter()
            .filter(|event| **event == GameEvent::StoryboardReleased)
            .count();
        intro_shown |= matches!(
            game.screen(),
            Screen::Storyboard(StoryboardScreen {
                kind: StoryboardKind::Intro { .. },
                state: Some(_),
            })
        );
        if matches!(game.screen(), Screen::Title(_)) {
            break;
        }
    }
    assert!(matches!(game.screen(), Screen::Title(_)));
    assert_eq!(logo_finished, 1);
    assert!(intro_shown, "the motif's intro plays after its logo");
    assert_eq!(intro_released, 1, "and is let go of once the title starts");
    assert!(game.storyboard().is_none());
}

#[test]
fn no_tick_runs_on_a_menu_screen_in_the_update_that_changes_to_it_or_on_the_first_screen_as_it_loads() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    // Updates several ticks long, as many as one runs at most: each would run on whatever screen
    // its first ticks lead to.
    const TICKS_PER_UPDATE: u32 = 6;
    let long_update = retro_mugen_game::TICK * TICKS_PER_UPDATE;
    let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
    let config = config.replace("motif = data/mugen1/system.def", "motif = data/kfm/system.def");
    let mut game = RetroMugenGame::new(1);
    let mut loaded = false;
    for _ in 0..50 {
        let events = game.update(long_update, FrameInput::default()).unwrap();
        if events.contains(&GameEvent::Loaded) {
            assert_eq!(game.ticks_in_last_update(), 0, "the first screen waits to be drawn");
            loaded = true;
            break;
        }
        for request in game.files.take_requests() {
            let answer = match request.path.as_str() {
                "data/mugen.cfg" => FileAnswer::Found(config.as_bytes().into()),
                path => read(&content.join(path)),
            };
            game.files.complete(request, answer);
        }
    }
    assert!(loaded);
    for _ in 0..TICKS_TO_WAIT {
        let was_title = matches!(game.screen(), Screen::Title(_));
        game.update(long_update, FrameInput::default()).unwrap();
        serve(&mut game, &content);
        if !was_title && matches!(game.screen(), Screen::Title(_)) {
            assert!(
                game.ticks_in_last_update() < TICKS_PER_UPDATE,
                "the update stopped where the title began"
            );
            game.update(long_update, FrameInput::default()).unwrap();
            assert_eq!(game.ticks_in_last_update(), TICKS_PER_UPDATE, "then the title runs");
            return;
        }
    }
    panic!("the title never started");
}

/// Answers the files the game asks for from the content folder.
fn serve(game: &mut RetroMugenGame, content: &Path) {
    work_out_jobs(game);
    for request in game.files.take_requests() {
        let answer = read(&content.join(&request.path));
        game.files.complete(request, answer);
    }
}

/// Twenty seconds: longer than the stock kfm logo and intro together.
const TICKS_TO_WAIT: u32 = 60 * 20;

/// Answers a request as a desktop host would, ranges included.
fn answer(content: &Path, request: &FileRequest) -> FileAnswer {
    let whole = read(&content.join(&request.path));
    let Some(range) = request.range else {
        return whole;
    };
    let FileAnswer::Found(bytes) = whole else {
        return whole;
    };
    if range.start > bytes.len() as u64 {
        return FileAnswer::PastEnd;
    }
    let end = range.end().min(bytes.len() as u64) as usize;
    FileAnswer::FoundRange(RangeBytes {
        start: range.start,
        bytes: bytes[range.start as usize..end].into(),
        file_length: Some(bytes.len() as u64),
    })
}

const MUGEN1_MOTIF: &str = "data/mugen1/system.def";

/// A game on the mugen1 motif, driven tick by tick.
struct Driven {
    content: PathBuf,
    overlay: Overlay,
    game: RetroMugenGame,
    requests: Vec<FileRequest>,
    events: Vec<GameEvent>,
}

impl Driven {
    fn new(content: PathBuf) -> Self {
        Self::with_overlay(content, Overlay::new())
    }

    fn with_overlay(content: PathBuf, overlay: Overlay) -> Self {
        let (game, _) = load_with(&content, MUGEN1_MOTIF, &overlay);
        Self {
            content,
            overlay,
            game,
            requests: Vec::new(),
            events: Vec::new(),
        }
    }

    fn frame(&mut self, held: ButtonSet, exit_held: bool) {
        self.frame_both([held, ButtonSet::EMPTY], exit_held);
    }

    /// One tick, each player holding theirs.
    fn frame_both(&mut self, held: [ButtonSet; 2], exit_held: bool) {
        let input = FrameInput {
            held,
            exit_held,
            ..FrameInput::NONE
        };
        self.events
            .extend(self.game.update(retro_mugen_game::TICK, input).unwrap());
        work_out_jobs(&mut self.game);
        for request in self.game.files.take_requests() {
            let answer = match self.overlay.get(&request.path) {
                Some(bytes) => FileAnswer::Found(bytes.as_slice().into()),
                None => answer(&self.content, &request),
            };
            self.requests.push(request.clone());
            self.game.files.complete(request, answer);
        }
    }

    fn tap(&mut self, button: PlayerButton) {
        self.frame(ButtonSet::EMPTY.with(button), false);
        self.frame(ButtonSet::EMPTY, false);
    }

    /// Player 2 presses and lets go of `button`.
    fn tap_second(&mut self, button: PlayerButton) {
        self.frame_both([ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)], false);
        self.frame(ButtonSet::EMPTY, false);
    }

    /// Versus: player 1 picks with A and player 2 with B, each where their cursor starts, then
    /// player 1's A confirms the stage. Follows Ikemen-GO: the stage is chosen once every side
    /// has picked, by anyone's choose button.
    fn pick_both_then_the_stage(&mut self) {
        self.tap(PlayerButton::A);
        self.tap_second(PlayerButton::B);
        self.tap(PlayerButton::A);
    }

    fn run_until(&mut self, reached: impl Fn(&Screen) -> bool) {
        for _ in 0..TICKS_TO_WAIT {
            if reached(self.game.screen()) {
                return;
            }
            self.frame(ButtonSet::EMPTY, false);
        }
        panic!("the wanted screen never came: {:?}", self.game.screen());
    }

    /// From the title, once its fade-in is over and its menu takes presses: Versus.
    fn reach_select(&mut self) {
        self.run_until(|screen| matches!(screen, Screen::Title(title) if title.is_waiting()));
        self.tap(PlayerButton::Down);
        self.tap(PlayerButton::Start);
        self.run_until(|screen| matches!(screen, Screen::Select(_)));
    }
}

#[test]
fn stock_kfm_goes_through_select_and_versus_to_the_fight() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut driven = Driven::new(content);
    driven.reach_select();

    let data = &driven.game.session().expect("the session has loaded").data;
    let kfm = data
        .characters
        .iter()
        .position(|character| character.name == "Kung Fu Man");
    let kfm = CharacterReference(kfm.expect("kfm is on the stock roster"));
    assert_eq!(
        data.cell(CellPosition { row: 0, column: 0 }),
        SelectCell::Character(kfm)
    );

    // Player 1 chooses with A. Follows Ikemen-GO: the stage waits until every side has picked.
    driven.tap(PlayerButton::A);
    let Screen::Select(state) = driven.game.screen() else {
        panic!("still choosing")
    };
    assert_eq!(state.players[0].last_pick().unwrap().character.reference, kfm);
    assert!(!state.stage.done, "the stage waits for player 2");

    // Player 2 chooses too. Nothing moved them, so this is their start cell. Then anyone's
    // choose button confirms the stage.
    driven.tap_second(PlayerButton::B);
    driven.tap(PlayerButton::A);
    let Screen::Select(state) = driven.game.screen() else {
        panic!("still on the select screen as it fades out")
    };
    assert!(state.stage.done);
    driven.run_until(|screen| matches!(screen, Screen::Versus(_)));
    let Screen::Versus(state) = driven.game.screen() else {
        panic!("the versus screen")
    };
    let parameters = state.parameters;
    assert_eq!(parameters.leader(0).character.reference, kfm);
    let data = &driven.game.session().unwrap().data;
    let keymap = data.characters[kfm.0].palette_keymap;
    assert_eq!(parameters.leader(0).character.palette, keymap[0], "button A's palette");

    // The fight starts on what was chosen, with only the files it needs read.
    driven.run_until(|screen| matches!(screen, Screen::Fight(_)));
    let Screen::Fight(fight) = driven.game.screen() else {
        panic!("the fight screen")
    };
    assert_eq!(fight.parameters, parameters);
    assert!(driven
        .events
        .iter()
        .any(|event| matches!(event, GameEvent::FightLoaded(_))));
    assert!(driven.events.contains(&GameEvent::PortraitsReleased));
    // Stock files sit in later places of their searches (common.snd and fightfx.sff in data/,
    // num48.def in font/): the places before are optional, so the host warns of none of them,
    // and no search, finding its file, has anything to report.
    let missed: Vec<&FileRequest> = driven
        .requests
        .iter()
        .filter(|request| matches!(answer(&driven.content, request), FileAnswer::NotFound))
        .collect();
    assert!(missed.len() > 10, "the searches pass missing places: {missed:?}");
    assert!(
        missed.iter().all(|request| request.necessity == Necessity::Optional),
        "{missed:?}"
    );
    let warnings: Vec<&GameEvent> = driven
        .events
        .iter()
        .filter(|event| matches!(event, GameEvent::Warning(_)))
        .collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    let requested = |ending: &str| driven.requests.iter().any(|request| request.path.ends_with(ending));
    assert!(requested("fight.def") && requested("fight.sff") && requested("fight.snd") && requested("kfm.snd"));
    assert!(requested("common.snd") && requested("fightfx.sff") && requested("fightfx.air"));

    let sprite_requests: Vec<&FileRequest> = driven
        .requests
        .iter()
        .filter(|request| request.path.ends_with("chars/kfm/kfm.sff"))
        .collect();
    let whole_reads = sprite_requests.iter().filter(|request| request.range.is_none()).count();
    assert_eq!(whole_reads, 1, "a fight reads the file once: {sprite_requests:?}");
    assert!(
        sprite_requests[0].range.is_some(),
        "portraits only read parts of it: {sprite_requests:?}"
    );
    let loaded = |wanted: fn(PortraitKind) -> bool| {
        driven.events.iter().any(|event| {
            matches!(event, GameEvent::Portrait(PortraitChange::Loaded { character, kind, .. })
                if *character == kfm && wanted(*kind))
        })
    };
    assert!(loaded(|kind| kind == PortraitKind::Small(SMALL_PORTRAIT)));
    assert!(loaded(is_large));
    // A character's other files are only read to fight, and only the chosen ones'.
    assert!(!driven
        .requests
        .iter()
        .any(|request| request.path.starts_with("chars/") && request.path.ends_with(".act")));
    let unchosen_read = driven.requests.iter().any(|request| {
        request.path.starts_with("chars/")
            && !request.path.starts_with("chars/kfm/")
            && [".cns", ".air", ".sff", ".snd"]
                .iter()
                .any(|kind| request.path.ends_with(kind))
            && request.range.is_none()
    });
    assert!(!unchosen_read, "only the chosen characters' files are read whole");
    assert!(requested("chars/kfm/kfm.air") && requested("chars/kfm/kfm.cns") && requested("chars/kfm/kfm.cmd"));
    assert!(requested("data/common1.cns"), "its common states");

    // A fight has every sprite KFM's actions show, each with the palette chosen, which reaches
    // KFM's SFF v2 sprites through the `RemapPal` its state 5900 runs as the round starts:
    // nothing for the first side's 1,1, 1,1 to 1,2 for the second's.
    let sprites = driven
        .events
        .iter()
        .find_map(|event| match event {
            GameEvent::FightLoaded(sprites) => Some(sprites.clone()),
            _ => None,
        })
        .expect("the fight loaded");
    driven.run_until(|screen| matches!(screen, Screen::Fight(combat) if combat.fight.tick > 1));
    let Screen::Fight(combat) = driven.game.screen() else {
        panic!("the fight screen")
    };
    let file = std::fs::read(driven.content.join("chars/kfm/kfm.sff")).unwrap();
    let file = mugen_sprites::SpriteFile::parse(file.as_slice().into()).unwrap();
    let standing = mugen_sprites::SpriteId::new(0, 0);
    for side in 0..2 {
        let player = &combat.fight.players[side];
        let kfm_sprites = sprites
            .characters
            .iter()
            .find(|character| character.characters.contains(&player.character))
            .expect("each side shows someone");
        let order = kfm_sprites
            .characters
            .iter()
            .position(|&character| character == player.character)
            .unwrap();
        let mut source = kfm_sprites.source.clone();
        let decoded = source.decode(standing).expect("decoded when it is to show");
        assert!(source.largest().is_some_and(|largest| largest.bytes() > 0));
        let chosen = mugen_sprites::PaletteId::new(1, parameters.leader(side).character.palette as i32 + 1);
        let remaps = player.palette_remaps;
        let drawn = source
            .palettes()
            .drawn_in(kfm_sprites.chosen_palettes[order], decoded.palette_source, |palette| {
                remaps.remapped_to(palette)
            })
            .expect("a palette the file lists");
        assert_eq!(
            **drawn,
            **file.palette(chosen).unwrap(),
            "side {side}: the palette chosen"
        );
    }
}

#[test]
fn going_back_to_the_title_ends_the_session() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut driven = Driven::new(content);
    driven.reach_select();
    assert!(driven.game.session().is_some());
    driven.frame(ButtonSet::EMPTY, true);
    driven.frame(ButtonSet::EMPTY, false);
    driven.run_until(|screen| matches!(screen, Screen::Title(_)));
    assert!(driven.game.session().is_none());
    assert!(driven.events.contains(&GameEvent::VersusSessionEnded));
    let Screen::Title(state) = driven.game.screen() else {
        panic!("the title")
    };
    let motif = &driven.game.resources().unwrap().motif;
    assert_eq!(motif.title.menu.items[state.selected].kind, MainMenuOption::Versus);
    assert_eq!(driven.game.files.range_reads_in_flight(), 0);
}

/// The sounds a fight's ticks hand over, by tick.
#[derive(Default)]
struct Heard {
    sounds: Vec<(u32, SoundId)>,
}

impl FightRequests for Heard {
    fn stop_every_sound(&mut self) {}

    fn stop_sound(&mut self, _: &FightSoundStop) {}

    fn sound(&mut self, request: SoundRequest) {
        if let SoundRequest::Play(sound) = request {
            self.sounds.push((sound.tick, sound.sound));
        }
    }

    fn rumble(&mut self, _: &FightRumble) {}
}

/// KFM's sounds from a fight played straight, and from the same fight going back and running ticks
/// again as a rollback does: the same sounds, each heard once.
#[test]
fn going_back_doesnt_repeat_a_sound() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut driven = Driven::new(content);
    driven.reach_select();
    driven.pick_both_then_the_stage();
    driven.run_until(|screen| matches!(screen, Screen::Fight(_)));
    let Screen::Fight(fresh) = driven.game.screen() else {
        panic!("the fight screen")
    };
    let fresh = fresh.clone();
    let resources = driven.game.fight().expect("it is fighting");
    let data = resources.data();
    let briefs = &resources.briefs;

    // A move every so often, with some that play a sound.
    let buttons = |tick: u32| -> TickInput {
        let held = match tick % PRESS_EVERY_TICKS {
            0 => ButtonSet::EMPTY.with(PlayerButton::X),
            1 => ButtonSet::EMPTY.with(PlayerButton::X),
            _ => ButtonSet::EMPTY,
        };
        TickInput::default().next([held, ButtonSet::EMPTY], false)
    };
    let mut straight = fresh.clone();
    let mut heard_straight = Heard::default();
    for tick in 0..TICKS_PLAYED {
        straight.tick(data, briefs, &buttons(tick), &mut heard_straight);
    }
    let mut heard_straight = heard_straight.sounds;
    assert!(
        !heard_straight.is_empty(),
        "the fight has to make sounds for this to say anything"
    );

    let mut state = fresh;
    let mut heard = Heard::default();
    // What a rollback saves: the fight and its computer players, together.
    let mut saved = (state.fight.clone(), state.computers.clone());
    let mut tick = 0;
    while tick < TICKS_PLAYED {
        saved.0.clone_from(&state.fight);
        saved.1.clone_from(&state.computers);
        for ahead in 0..ROLLBACK_LENGTH.min(TICKS_PLAYED - tick) {
            state.tick(data, briefs, &buttons(tick + ahead), &mut heard);
        }
        state.fight.clone_from(&saved.0);
        state.computers.clone_from(&saved.1);
        for at in tick..(tick + TICKS_BETWEEN_ROLLBACKS).min(TICKS_PLAYED) {
            state.tick(data, briefs, &buttons(at), &mut heard);
        }
        tick += TICKS_BETWEEN_ROLLBACKS;
    }
    let mut heard = heard.sounds;
    heard.sort_unstable_by_key(|(tick, sound)| (*tick, sound.group, sound.number));
    heard_straight.sort_unstable_by_key(|(tick, sound)| (*tick, sound.group, sound.number));
    assert_eq!(heard, heard_straight);
}

/// The mugen1 motif naming a select cache made from the content folder, and that cache.
fn with_select_cache(content: &Path) -> Overlay {
    let cache = write_select_cache::select_cache_from_folder(content).unwrap();
    let motif = std::fs::read_to_string(content.join(MUGEN1_MOTIF)).unwrap();
    let motif = motif.replacen("\n[Files]", "\n[Files]\nselect.cache = select.cache", 1);
    Overlay::from([
        (MUGEN1_MOTIF.to_string(), motif.into_bytes()),
        ("data/mugen1/select.cache".to_string(), cache.bytes),
    ])
}

#[test]
fn with_a_select_cache_select_and_versus_read_no_characters_file_until_the_fight() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut driven = Driven::with_overlay(content.clone(), with_select_cache(&content));
    driven.reach_select();
    // The cursor starts on KFM: its large portrait is wanted too.
    for _ in 0..PRESS_EVERY_TICKS {
        driven.frame(ButtonSet::EMPTY, false);
    }
    let characters_files: Vec<&str> = driven
        .requests
        .iter()
        .map(|request| request.path.as_str())
        .filter(|path| path.starts_with("chars/"))
        .collect();
    assert!(characters_files.is_empty(), "{characters_files:?}");
    let data = &driven.game.session().unwrap().data;
    let kfm = CharacterReference(
        data.characters
            .iter()
            .position(|character| character.name == "Kung Fu Man")
            .unwrap(),
    );
    let file = std::fs::read(driven.content.join("chars/kfm/kfm.sff")).unwrap();
    let file = mugen_sprites::SpriteFile::parse(file.as_slice().into()).unwrap();
    let loaded = |wanted: fn(PortraitKind) -> bool| {
        driven.events.iter().find_map(|event| match event {
            GameEvent::Portrait(PortraitChange::Loaded {
                character,
                kind,
                sprite,
            }) if *character == kfm && wanted(*kind) => Some(sprite.clone()),
            _ => None,
        })
    };
    assert_eq!(
        loaded(|kind| kind == PortraitKind::Small(SMALL_PORTRAIT)),
        file.decode(SMALL_PORTRAIT).ok()
    );
    assert_eq!(loaded(is_large), file.decode(LARGE_PORTRAIT).ok());
    let warnings: Vec<&GameEvent> = driven
        .events
        .iter()
        .filter(|event| matches!(event, GameEvent::Warning(_)))
        .collect();
    assert!(warnings.is_empty(), "{warnings:?}");

    // Both sides choose, then the stage; the fight reads KFM's own files.
    driven.pick_both_then_the_stage();
    driven.run_until(|screen| matches!(screen, Screen::Fight(_)));
    assert!(driven
        .events
        .iter()
        .any(|event| matches!(event, GameEvent::FightLoaded(_))));
    assert!(driven
        .requests
        .iter()
        .any(|request| request.path == "chars/kfm/kfm.def"));
}

#[test]
fn a_select_cache_made_from_another_select_def_is_ignored_and_said_so() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut overlay = with_select_cache(&content);
    let select = std::fs::read(content.join("data/select.def")).unwrap();
    overlay.insert(
        "data/select.def".to_string(),
        [select.as_slice(), b"\n; changed\n"].concat(),
    );
    let mut driven = Driven::with_overlay(content, overlay);
    driven.reach_select();
    assert!(driven
        .requests
        .iter()
        .any(|request| request.path == "chars/kfm/kfm.def"));
    let told: Vec<&GameEvent> = driven
        .events
        .iter()
        .filter(|event| matches!(event, GameEvent::Warning(text) if text.contains("select.def has changed")))
        .collect();
    assert_eq!(told.len(), 1, "{:?}", driven.events);
}

fn is_large(kind: PortraitKind) -> bool {
    matches!(kind, PortraitKind::Large(_))
}

/// Its first face names 9000,2, which the cache wasn't made from and the character lacks: the
/// cache isn't taken to say so, and nothing shows in its place.
#[test]
fn a_select_cache_made_for_a_motif_naming_other_portraits_is_ignored_and_said_so() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    const NAMED: SpriteId = SpriteId::new(9000, 2);
    let mut overlay = with_select_cache(&content);
    let motif = String::from_utf8(overlay[MUGEN1_MOTIF].clone()).unwrap();
    let naming = motif.replacen("\np1.face.spr = 9000,1", "\np1.face.spr = 9000,2", 1);
    assert_ne!(naming, motif);
    overlay.insert(MUGEN1_MOTIF.to_string(), naming.into_bytes());
    let mut driven = Driven::with_overlay(content, overlay);
    driven.reach_select();
    for _ in 0..PRESS_EVERY_TICKS {
        driven.frame(ButtonSet::EMPTY, false);
    }
    let told: Vec<&GameEvent> = driven
        .events
        .iter()
        .filter(|event| matches!(event, GameEvent::Warning(text) if text.contains("without sprite 9000,2")))
        .collect();
    assert_eq!(told.len(), 1, "{:?}", driven.events);
    let outcomes: Vec<&PortraitChange> = driven
        .events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Portrait(
                change @ (PortraitChange::Loaded { kind, .. } | PortraitChange::Unavailable { kind, .. }),
            ) if matches!(kind, PortraitKind::Large(places) if places.contains(LargePortraitPlace::Face(0))) => {
                Some(change)
            }
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            outcomes[..],
            [PortraitChange::Unavailable {
                reason: SpriteError::MissingSprite(NAMED),
                ..
            }]
        ),
        "{outcomes:?}"
    );
}
