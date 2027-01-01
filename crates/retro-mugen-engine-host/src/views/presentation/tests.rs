//! The presentation run in the program's frame order, the Japanese face fetched as the web build
//! fetches it: a screen whose texts wait for the face is drawn before the game runs on it; a
//! screen made ahead never holds the game for the face; while the game waits on black, black is
//! drawn; and nothing half made outlives the screen it was made for. Runs only when
//! `RETRO_MUGEN_CONTENT` names a M.U.G.E.N content folder; fonts are served naming MS Gothic, so
//! the screens that write with them want the face.

use std::path::{Path, PathBuf};

use engine::prelude::*;
use engine::{RenderPrimitive, RenderStats, Renderer, WorkerRegistry, Workers};
use mugen_file_system::FileAnswer;
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::MainMenuOption;
use retro_mugen_game::{output_size, CombatScene, GameEvent, MemoryBudget, RetroMugenGame, ShownScreen, TICK};

use super::{BeforeGame, Presentation};
use crate::images::{japanese_face, JapaneseFaceDelivery, SharedFonts};
use crate::move_catalogs::{MoveCatalogCourier, MoveCatalogWorker, WorkersWanted, WORKER_COUNT};
use crate::views::menu_screen::MenuScreen;
use crate::views::picture_plan::PreparationBudget;

const OPTIONS_FONT: &str = "font/options.def";
const KFM_MOTIF: &str = "data/kfm/system.def";
const CONFIG: &str = "data/mugen.cfg";
const FIGHT_SCREEN: &str = "data/fight.def";
/// Where the fight screen's fonts are listed.
const FIRST_FONT: &str = "font1 = jg.fnt";

/// A Continue screen served in place of the KFM motif's, which writes nothing of its own.
#[derive(Clone, Copy)]
struct ServedContinueScreen {
    keys: &'static str,
    /// The fight screen's font 4, which nothing else writes with.
    font: &'static str,
}

/// Yes and No in a bitmap font.
const ANSWERS_IN_A_FONT_OF_THEIR_OWN: ServedContinueScreen = ServedContinueScreen {
    keys: "pos = 160,120\nyes.text = YES\nyes.font = 4,0\nyes.active.text = YES\nyes.active.font = 4,0\nno.text = NO\nno.font = 4,0\nno.active.text = NO\nno.active.font = 4,0\n",
    font: "f-6x9.fnt",
};
/// A question whose letters its TrueType font lacks, on a screen that doesn't fade in.
const A_QUESTION_THAT_NEEDS_THE_FACE: ServedContinueScreen = ServedContinueScreen {
    keys: "pos = 160,120\nfadein.time = 0\ncontinue.text = つづける\ncontinue.font = 4,0\n",
    font: "options.def",
};

/// Which screens' fonts are served naming MS Gothic.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WantsFace {
    /// None: the face is never wanted.
    Nothing,
    /// The options screen's font.
    Options,
    /// The options screen's font, and the title's and the select screen's, which it stands in for.
    TitleToo,
}

/// The game and its views, fonts fetched as the web build's are, run in the program's order.
struct Fetching {
    content: PathBuf,
    wants_face: WantsFace,
    continue_screen: Option<ServedContinueScreen>,
    game: RetroMugenGame,
    presentation: Presentation,
    renderer: Renderer,
    scratch: Vec<RenderPrimitive>,
    /// Whether the last frame asked the host to show the frame before again.
    repeated: bool,
    fight_made: FightMade,
    /// Where a fight's move catalogs are worked out, in the test's own thread.
    workers: Workers,
    move_catalogs: MoveCatalogCourier,
}

/// When the program makes a fight that has loaded.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FightMade {
    WhileTheScreenBeforeShows,
    WhenItStarts,
    /// As in an online match (`events.rs` in `retro-mugen`).
    OnceLoaded,
}

/// What a frame did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Frame {
    /// Held while the face is fetched.
    WaitedForFonts,
    /// Held while uploads finish or the screen is made.
    Waited,
    DrawnFirst,
    Ran,
}

impl Fetching {
    fn new(content: &Path, budget: MemoryBudget, wants_face: WantsFace) -> Self {
        let renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        let mut registry = WorkerRegistry::new();
        registry.add::<MoveCatalogWorker>();
        let mut presentation = Presentation::with_budget(budget);
        presentation.shared_fonts = SharedFonts {
            japanese_face: JapaneseFaceDelivery::fetched(),
            ..SharedFonts::default()
        };
        Self {
            content: content.to_path_buf(),
            wants_face,
            continue_screen: None,
            game: RetroMugenGame::new(1),
            presentation,
            renderer,
            scratch: Vec::new(),
            repeated: false,
            fight_made: FightMade::WhileTheScreenBeforeShows,
            workers: Workers::inline(registry),
            move_catalogs: MoveCatalogCourier::new(WorkersWanted::Anywhere, WORKER_COUNT),
        }
    }

    fn answer_requests(&mut self) {
        self.workers.pump();
        self.move_catalogs
            .update(&mut self.game.move_catalogs, &mut self.workers);
        for request in self.game.files.take_requests() {
            let path = self.content.join(&request.path);
            let served =
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|text| match (self.wants_face, request.path.as_str()) {
                        // The KFM motif, which has a logo and an intro.
                        (_, CONFIG) => {
                            Some(text.replace("motif = data/mugen1/system.def", &format!("motif = {KFM_MOTIF}")))
                        }
                        (WantsFace::Nothing, KFM_MOTIF) => self.continue_screen.map(|screen| {
                            text.replace("[Continue Screen]", &format!("[Continue Screen]\n{}", screen.keys))
                        }),
                        (WantsFace::Nothing, FIGHT_SCREEN) => self
                            .continue_screen
                            .map(|screen| text.replace(FIRST_FONT, &format!("{FIRST_FONT}\nfont4 = {}", screen.font))),
                        (WantsFace::Nothing, _) => None,
                        (_, OPTIONS_FONT) => Some(text.replace("arial.ttf", "msgothic.ttc")),
                        (WantsFace::TitleToo, KFM_MOTIF) => Some(text.replace("font/jg.fnt", OPTIONS_FONT)),
                        _ => None,
                    });
            let answer = match served {
                Some(text) => FileAnswer::Found(text.into_bytes().into()),
                None => match std::fs::read(&path) {
                    Ok(bytes) => FileAnswer::Found(bytes.into()),
                    Err(_) => FileAnswer::NotFound,
                },
            };
            self.game.files.complete(request, answer);
        }
    }

    /// One frame in the program's order (`RetroMugen::frame_steps` in `retro-mugen`), then the
    /// host's render.
    fn frame(&mut self, input: FrameInput) -> Frame {
        self.answer_requests();
        let done = self.frame_steps(input);
        self.repeated = engine::host::take_repeat_request(&mut self.renderer);
        self.scratch.clear();
        self.renderer.render_primitives_into(&mut self.scratch);
        self.renderer.record_render(&RenderStats::default());
        done
    }

    fn frame_steps(&mut self, input: FrameInput) -> Frame {
        if self.presentation.fonts_waiting() {
            self.presentation.hold(&mut self.renderer);
            return Frame::WaitedForFonts;
        }
        if self.presentation.warm_up(&mut self.renderer).unwrap() {
            self.presentation.hold(&mut self.renderer);
            return Frame::Waited;
        }
        let before_game = self
            .presentation
            .before_game(&mut self.renderer, &self.game.shown_screen())
            .unwrap();
        match before_game {
            BeforeGame::Wait => return Frame::Waited,
            BeforeGame::ShowFirst => {}
            BeforeGame::Run => {
                let events = self.game.update(TICK, input).unwrap();
                self.presentation
                    .finish_shown_fight(&mut self.renderer, &self.game.shown_screen())
                    .unwrap();
                // A fight's sounds are among the events: none plays before all it shows is made.
                let starts_whole = !matches!(self.game.shown_screen(), ShownScreen::Fight { .. })
                    || self.presentation.fight_making.is_none();
                assert!(starts_whole, "a fight's events come while it is being made");
                for event in events {
                    self.carry_out(event);
                }
                if self.presentation.fonts_waiting() {
                    self.presentation.hold(&mut self.renderer);
                    return Frame::WaitedForFonts;
                }
                if self.presentation.warm_up(&mut self.renderer).unwrap() {
                    self.presentation.hold(&mut self.renderer);
                    return Frame::Ran;
                }
            }
        }
        self.presentation
            .show(&mut self.renderer, &self.game.shown_screen())
            .unwrap();
        if self.fight_made == FightMade::WhileTheScreenBeforeShows {
            self.presentation
                .make_fight_ahead(&mut self.renderer, self.game.resources(), self.game.fight())
                .unwrap();
        }
        // The program's end of a frame: one in which nothing new was drawn is held.
        let first_drawing = before_game == BeforeGame::ShowFirst;
        if !first_drawing && (self.game.ticks_in_last_update() == 0 || self.presentation.fonts_waiting()) {
            self.presentation.hold(&mut self.renderer);
        }
        match before_game {
            BeforeGame::ShowFirst => Frame::DrawnFirst,
            _ => Frame::Ran,
        }
    }

    /// What the program does with an event (`events.rs` in `retro-mugen`), as far as the views go.
    fn carry_out(&mut self, event: GameEvent) {
        let renderer = &mut self.renderer;
        match event {
            GameEvent::Loaded => {
                let resources = self.game.resources().unwrap();
                let size = output_size(&resources.space);
                renderer
                    .set_logical_viewport(ViewportConfig {
                        size: uvec2(size.width, size.height),
                        projection: Projection::Letterbox,
                    })
                    .unwrap();
                self.presentation.prepare(renderer, resources).unwrap();
            }
            GameEvent::LogoFinished => self.presentation.release_logo(renderer).unwrap(),
            GameEvent::StoryboardReleased => self.presentation.release_storyboard(renderer).unwrap(),
            GameEvent::FightLoaded(sprites) => {
                let resources = self.game.resources().unwrap();
                let fight = self.game.fight().unwrap();
                self.presentation.prepare_fight(renderer, fight, sprites).unwrap();
                if self.fight_made == FightMade::OnceLoaded {
                    self.presentation.finish_fight(renderer, resources, fight).unwrap();
                }
            }
            GameEvent::FightReleased => self.presentation.release_fight(renderer).unwrap(),
            GameEvent::FightCharactersArrived(sprites) => self
                .presentation
                .fight_characters_arrived(renderer, self.game.fight(), sprites)
                .unwrap(),
            GameEvent::PortraitsReleased => self.presentation.release_portraits(renderer).unwrap(),
            _ => {}
        }
    }

    /// Lets go of the title, if it is made, and makes a picture of it ahead, as the select
    /// screen's making ahead would, while the select screen still shows.
    fn half_make_title(&mut self) {
        let shown = self.game.shown_screen();
        let Some(resources) = super::motif_resources(&shown) else {
            return;
        };
        if !matches!(shown, ShownScreen::Select { .. }) {
            return;
        }
        if self.presentation.menu_made(MenuScreen::Title) {
            self.presentation
                .release_menu(&mut self.renderer, MenuScreen::Title)
                .unwrap();
        }
        self.presentation
            .advance_menu(
                &mut self.renderer,
                MenuScreen::Title,
                resources,
                PreparationBudget::ONE_PICTURE,
                false,
            )
            .unwrap();
        assert!(
            self.presentation
                .making
                .as_ref()
                .is_some_and(|making| making.menu == MenuScreen::Title)
                || self.presentation.menu_made(MenuScreen::Title),
            "the title is half made"
        );
    }

    /// Whether this frame is black, drawn rather than repeated: nothing drawn but the quads that
    /// only upload a prewarmed texture, which have no area.
    fn black(&self) -> bool {
        let drawn = self.scratch.iter().any(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => quad.positions != [Vec2::ZERO; 4],
            RenderPrimitive::Mesh(_) => true,
        });
        !self.repeated && self.renderer.clear_color() == Color::BLACK && !drawn
    }

    fn deliver_face(&mut self) {
        self.presentation
            .shared_fonts
            .japanese_face
            .arrive(Ok(japanese_face().clone()));
    }

    /// Runs frames until the title shows, settled, its cursor on the `wanted` item.
    fn reach_title_item(&mut self, wanted: MainMenuOption) {
        for _ in 0..5000 {
            self.frame(FrameInput::NONE);
            if self.presentation.fonts_waiting() {
                self.deliver_face();
            }
            if let ShownScreen::Title { resources, state } = self.game.shown_screen() {
                if state.fade_level() != mugen_screens::UNFADED_LEVEL {
                    continue;
                }
                if resources.motif.title.menu.items[state.selected].kind == wanted {
                    return;
                }
                self.frame(holding(PlayerButton::Up));
            }
        }
        panic!("the title never settled on {wanted:?}");
    }
}

fn content() -> Option<PathBuf> {
    std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from)
}

/// Input with `button` held by the first player.
fn holding(button: PlayerButton) -> FrameInput {
    FrameInput {
        held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    }
}

#[test]
fn a_menu_screen_whose_texts_wait_for_a_face_is_drawn_before_the_game_runs_on_it() {
    let Some(content) = content() else { return };
    // No room for screens not showing: the options screen is made when the game changes to it.
    let mut fetching = Fetching::new(&content, MemoryBudget::of(0), WantsFace::Options);
    fetching.reach_title_item(MainMenuOption::Options);
    assert!(
        fetching.presentation.shared_fonts.japanese_face.waits() == 0,
        "the title didn't want the face"
    );
    // The options screen's texts, in the options font, want it.
    let mut frames = Vec::new();
    let mut changed = None;
    let mut delivered = false;
    for _ in 0..5000 {
        let done = fetching.frame(holding(PlayerButton::A));
        frames.push(done);
        let on_options = matches!(fetching.game.shown_screen(), ShownScreen::Options { .. });
        if on_options && changed.is_none() {
            changed = Some(frames.len() - 1);
        }
        // The face arrives a while after the screen asked for it, as a fetch does.
        let waited_for_fonts = frames.iter().filter(|&&frame| frame == Frame::WaitedForFonts).count();
        if !delivered && waited_for_fonts == 10 {
            fetching.deliver_face();
            delivered = true;
        }
        if done == Frame::DrawnFirst && on_options {
            break;
        }
    }
    let changed = changed.expect("the game changed to the options screen");
    let into = &frames[changed..];
    assert!(delivered, "the options screen's texts waited for the face: {into:?}");
    assert_eq!(
        into[0],
        Frame::Ran,
        "the frame the game changed to the options screen in"
    );
    assert_eq!(into.last(), Some(&Frame::DrawnFirst), "{into:?}");
    assert!(
        into[1..].iter().all(|&frame| frame != Frame::Ran),
        "the game didn't run between changing to the screen and drawing it: {into:?}"
    );
}

#[test]
fn sitting_on_the_title_while_the_options_screen_would_want_the_face_the_game_runs_on() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Options);
    fetching.reach_title_item(MainMenuOption::Options);
    // Long enough for every screen that can follow the title to be made ahead, not for its demo.
    for _ in 0..200 {
        let done = fetching.frame(FrameInput::NONE);
        assert_eq!(done, Frame::Ran, "the title runs and is drawn every frame");
    }
    let face = &fetching.presentation.shared_fonts.japanese_face;
    assert!(!face.waiting(), "nothing fetches the face for a screen not shown");
    assert!(
        !fetching.presentation.menu_made(MenuScreen::Options),
        "the options screen waits for the face to be made"
    );
    assert!(
        fetching.presentation.menu_made(MenuScreen::Select),
        "the screens that don't want it are made ahead"
    );
    // Chosen, the options screen asks for the face, and the game waits for it then.
    let mut waited_for_fonts = 0;
    for _ in 0..5000 {
        let done = fetching.frame(holding(PlayerButton::A));
        if done == Frame::WaitedForFonts {
            waited_for_fonts += 1;
            if waited_for_fonts == 10 {
                fetching.deliver_face();
            }
        }
        if done == Frame::DrawnFirst && matches!(fetching.game.shown_screen(), ShownScreen::Options { .. }) {
            assert!(waited_for_fonts >= 10);
            return;
        }
    }
    panic!("the options screen never showed");
}

#[test]
fn the_logo_and_intro_play_on_while_the_title_made_ahead_would_want_the_face() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::TitleToo);
    let mut storyboard_frames = 0;
    for _ in 0..5000 {
        let done = fetching.frame(FrameInput::NONE);
        match fetching.game.shown_screen() {
            ShownScreen::Logo { .. } | ShownScreen::Storyboard { .. } => {
                storyboard_frames += 1;
                assert_ne!(
                    done,
                    Frame::WaitedForFonts,
                    "a storyboard never waits for the title's face"
                );
                assert!(
                    !fetching.presentation.shared_fonts.japanese_face.waiting(),
                    "nothing fetches the face while a storyboard plays"
                );
            }
            ShownScreen::Title { .. } => break,
            _ => {}
        }
    }
    assert!(
        storyboard_frames > 100,
        "the logo and the intro played: {storyboard_frames}"
    );
}

#[test]
fn waiting_for_the_face_after_the_logo_is_let_go_of_draws_black() {
    let Some(content) = content() else { return };
    // No room ahead: the title is made, and asks for the face, once the game has changed to it.
    let mut fetching = Fetching::new(&content, MemoryBudget::of(0), WantsFace::TitleToo);
    let (mut waited_for_fonts, mut black_frames) = (0, 0);
    for _ in 0..5000 {
        let done = fetching.frame(FrameInput::NONE);
        let on_title = matches!(fetching.game.shown_screen(), ShownScreen::Title { .. });
        let nothing_left = fetching.presentation.logo.is_none() && fetching.presentation.storyboard.is_none();
        if on_title && done != Frame::DrawnFirst && nothing_left {
            assert!(
                fetching.black(),
                "black is drawn while the title is made and its face fetched: {done:?} {} {:?} {}",
                fetching.repeated,
                fetching.renderer.clear_color(),
                fetching.scratch.len()
            );
            black_frames += 1;
        }
        if done == Frame::WaitedForFonts {
            waited_for_fonts += 1;
            if waited_for_fonts == 10 {
                fetching.deliver_face();
            }
        }
        if on_title && done == Frame::DrawnFirst {
            assert!(waited_for_fonts >= 10, "the title waited for the face");
            assert!(black_frames >= 10, "on black");
            return;
        }
    }
    panic!("the title never showed");
}

#[test]
fn a_screen_half_made_ahead_is_let_go_of_when_the_screen_it_could_follow_goes() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.reach_title_item(MainMenuOption::Arcade);
    let confirm = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::A); 2],
        exit_held: false,
        ..FrameInput::NONE
    };
    // To the select screen, settled.
    for _ in 0..5000 {
        fetching.frame(confirm);
        fetching.frame(FrameInput::NONE);
        if matches!(fetching.game.shown_screen(), ShownScreen::Select { .. })
            && fetching.presentation.menu_made(MenuScreen::Versus)
        {
            break;
        }
    }
    // Chosen: versus, then the fight. On every frame on the select screen the title is let go of
    // and a picture of it made again ahead, so that it is half made when the game leaves.
    let allowance = MemoryBudget::DEFAULT.resting_screens();
    let (mut half_made, mut fight_frames) = (0, 0);
    for frame in 0..5000 {
        let on_select = matches!(fetching.game.shown_screen(), ShownScreen::Select { .. });
        if on_select {
            fetching.frame(if frame % 2 == 0 { confirm } else { FrameInput::NONE });
            fetching.half_make_title();
            half_made += 1;
            continue;
        }
        fetching.frame(FrameInput::NONE);
        assert!(fetching.presentation.making.is_none(), "nothing half made is kept");
        assert!(fetching.presentation.held_memory(&fetching.renderer).resting_screens <= allowance);
        if matches!(fetching.game.shown_screen(), ShownScreen::Fight { .. }) {
            fight_frames += 1;
            if fight_frames == 60 {
                assert!(half_made > 0);
                return;
            }
        }
    }
    panic!("the fight never started: {}", fetching.presentation.drawn.is_some());
}

#[test]
fn screens_that_cant_come_next_give_their_room_to_one_that_can() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.reach_title_item(MainMenuOption::Options);
    for _ in 0..200 {
        fetching.frame(FrameInput::NONE);
    }
    // The title's likeliest next screens are made. Versus, which can't follow it, is made too, as
    // after a fight, and the select screen isn't.
    let shown = fetching.game.shown_screen();
    let resources = super::motif_resources(&shown).unwrap();
    let (presentation, renderer) = (&mut fetching.presentation, &mut fetching.renderer);
    while !presentation.menu_made(MenuScreen::Versus) {
        presentation
            .advance_menu(renderer, MenuScreen::Versus, resources, PreparationBudget::WHOLE, false)
            .unwrap();
    }
    presentation.release_menu(renderer, MenuScreen::Select).unwrap();
    // No more room than what is made takes.
    let held = presentation.resting_bytes(renderer);
    presentation.budget = MemoryBudget::of(held * 100 / 16);
    assert!(presentation.budget.resting_screens() <= held);
    for _ in 0..200 {
        assert_eq!(fetching.frame(FrameInput::NONE), Frame::Ran);
    }
    let presentation = &fetching.presentation;
    assert!(!presentation.menu_made(MenuScreen::Versus), "it can't come next");
    assert!(presentation.uploaded[MenuScreen::Select.index()], "made ahead, whole");
}

#[test]
fn a_screen_made_stays_when_only_the_least_likely_next_one_wants_its_room() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.reach_title_item(MainMenuOption::Options);
    for _ in 0..200 {
        fetching.frame(FrameInput::NONE);
    }
    // Versus is made as after a fight; of the screens the title leads to, only the options screen,
    // the least likely, isn't.
    let shown = fetching.game.shown_screen();
    let resources = super::motif_resources(&shown).unwrap();
    let (presentation, renderer) = (&mut fetching.presentation, &mut fetching.renderer);
    while !presentation.menu_made(MenuScreen::Versus) {
        presentation
            .advance_menu(renderer, MenuScreen::Versus, resources, PreparationBudget::WHOLE, false)
            .unwrap();
    }
    presentation.release_menu(renderer, MenuScreen::Options).unwrap();
    let held = presentation.resting_bytes(renderer);
    presentation.budget = MemoryBudget::of(held * 100 / 16);
    assert!(presentation.budget.resting_screens() <= held);
    for _ in 0..200 {
        assert_eq!(fetching.frame(FrameInput::NONE), Frame::Ran);
    }
    assert!(fetching.presentation.menu_made(MenuScreen::Versus), "it stays");
    assert!(!fetching.presentation.menu_made(MenuScreen::Options));
}

#[test]
fn a_likelier_screen_takes_the_room_of_a_less_likely_one() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.reach_title_item(MainMenuOption::Options);
    for _ in 0..200 {
        fetching.frame(FrameInput::NONE);
    }
    // Every screen the title leads to is made. The select screen goes, with room for it but not
    // for the options screen too, which is less likely.
    let (presentation, renderer) = (&mut fetching.presentation, &mut fetching.renderer);
    assert!(presentation.menu_made(MenuScreen::Options));
    let select = presentation.menu_bytes(renderer, MenuScreen::Select);
    presentation.release_menu(renderer, MenuScreen::Select).unwrap();
    presentation.budget = MemoryBudget::of((select + 100) * 100 / 16);
    let room = presentation.budget.resting_screens();
    assert!(room > select && room < select + presentation.resting_bytes(renderer));
    for _ in 0..200 {
        assert_eq!(fetching.frame(FrameInput::NONE), Frame::Ran);
    }
    assert!(!fetching.presentation.menu_made(MenuScreen::Options), "it gave way");
    assert!(fetching.presentation.menu_made(MenuScreen::Select));
}

/// Plays from the title to a fight. Gives the most frames a fight was being made on the screen
/// before it, and what the frames did from the game's change to the fight to the first it ran on.
fn frames_into_a_fight(fetching: &mut Fetching) -> (usize, Vec<Frame>) {
    fetching.reach_title_item(MainMenuOption::Arcade);
    let confirm = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::A); 2],
        exit_held: false,
        ..FrameInput::NONE
    };
    let (mut making, mut into) = (0, Vec::new());
    for frame in 0..10_000 {
        let choosing = matches!(
            fetching.game.shown_screen(),
            ShownScreen::Title { .. } | ShownScreen::Select { .. }
        );
        let done = fetching.frame(if choosing && frame % 2 == 0 {
            confirm
        } else {
            FrameInput::NONE
        });
        if matches!(fetching.game.shown_screen(), ShownScreen::Fight { .. }) {
            into.push(done);
            if into.len() > 1 && done == Frame::Ran {
                assert!(fetching.presentation.fight.is_some());
                return (making, into);
            }
        } else if fetching.presentation.fight_making.is_some() {
            making += 1;
        }
    }
    panic!("the fight never started");
}

#[test]
fn a_fight_is_made_over_the_frames_of_the_screen_before_it() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    let (making, into) = frames_into_a_fight(&mut fetching);
    assert!(making > 1, "made in more than one frame: {making}");
    assert_eq!(into, [Frame::Ran; 2], "the game never waits for it");
}

#[test]
fn a_fight_made_once_loaded_has_nothing_left_for_the_frames_after() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.fight_made = FightMade::OnceLoaded;
    let (making, into) = frames_into_a_fight(&mut fetching);
    assert_eq!(making, 0, "made in the frame it loaded in");
    assert_eq!(into, [Frame::Ran; 2], "the game never waits for it");
}

#[test]
fn a_fight_not_made_when_it_starts_is_made_before_the_game_runs_on_it() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.fight_made = FightMade::WhenItStarts;
    let (_, into) = frames_into_a_fight(&mut fetching);
    let [.., drawn, ran] = into[..] else {
        panic!("the fight ran at once: {into:?}")
    };
    assert_eq!(
        [drawn, ran],
        [Frame::DrawnFirst, Frame::Ran],
        "drawn, then run: {into:?}"
    );
}

/// Whether the game shows the Continue screen.
fn continue_shows(fetching: &Fetching) -> bool {
    matches!(
        fetching.game.shown_screen(),
        ShownScreen::Fight { state, .. } if matches!(state.scene, Some(CombatScene::Continue { .. }))
    )
}

/// What the fight, its stage and its fight screen hold.
fn held_by_the_fight(fetching: &Fetching) -> u64 {
    fetching.presentation.held_memory(&fetching.renderer).shown_screen
}

#[test]
fn the_screen_after_a_match_is_made_as_it_starts_and_not_held_through_the_fight() {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.continue_screen = Some(ANSWERS_IN_A_FONT_OF_THEIR_OWN);
    frames_into_a_fight(&mut fetching);
    // The person stands still, and loses.
    let mut through_the_fight = held_by_the_fight(&fetching);
    let mut started = None;
    for _ in 0..60 * 60 * 10 {
        let done = fetching.frame(FrameInput::NONE);
        if continue_shows(&fetching) {
            started = Some(done);
            break;
        }
        through_the_fight = through_the_fight.max(held_by_the_fight(&fetching));
    }
    // The frame the game changes to it is black, as its texts aren't made.
    assert_eq!(started, Some(Frame::Ran), "the person lost");
    assert!(fetching.black(), "shown whole or not at all");
    assert!(fetching.presentation.screen_waits(&fetching.game.shown_screen()));
    let mut waited = 0;
    while fetching.frame(FrameInput::NONE) == Frame::Waited {
        assert!(fetching.black() || fetching.repeated, "still black");
        waited += 1;
        assert!(waited < 20, "it never showed");
    }
    assert!(!fetching.black() && !fetching.repeated, "drawn once all of it is made");
    assert!(!fetching.presentation.screen_waits(&fetching.game.shown_screen()));
    assert_eq!(fetching.frame(FrameInput::NONE), Frame::Ran);
    let held = held_by_the_fight(&fetching);
    assert!(
        held > through_the_fight,
        "its letters came with it: {through_the_fight} bytes before, {held} after"
    );
}

/// Runs to a Continue screen whose question needs the face, which comes later as `arrived`.
fn continue_waits_for_the_face(arrived: anyhow::Result<TtfFontData>) {
    let Some(content) = content() else { return };
    let mut fetching = Fetching::new(&content, MemoryBudget::DEFAULT, WantsFace::Nothing);
    fetching.continue_screen = Some(A_QUESTION_THAT_NEEDS_THE_FACE);
    frames_into_a_fight(&mut fetching);
    for _ in 0..60 * 60 * 10 {
        fetching.frame(FrameInput::NONE);
        if continue_shows(&fetching) {
            break;
        }
    }
    assert!(continue_shows(&fetching), "the person lost");
    assert!(fetching.black());
    for _ in 0..20 {
        let done = fetching.frame(FrameInput::NONE);
        assert!(
            matches!(done, Frame::Waited | Frame::WaitedForFonts),
            "its question isn't left out: {done:?}"
        );
        assert!(fetching.black() || fetching.repeated, "still black");
    }
    assert!(fetching.presentation.fonts_waiting(), "the face was asked for");
    fetching.presentation.shared_fonts.japanese_face.arrive(arrived);
    let mut waited = 0;
    while fetching.frame(FrameInput::NONE) != Frame::DrawnFirst {
        waited += 1;
        assert!(waited < 20, "it never showed");
    }
    assert!(!fetching.black() && !fetching.repeated, "drawn whole");
    assert!(!fetching.presentation.fonts_waiting());
}

#[test]
fn a_screen_after_a_match_whose_text_needs_the_face_stays_black_until_it_is_here() {
    continue_waits_for_the_face(Ok(japanese_face().clone()));
}

#[test]
fn a_screen_after_a_match_whose_face_never_comes_shows_without_it() {
    continue_waits_for_the_face(Err(anyhow::anyhow!("no network")));
}
