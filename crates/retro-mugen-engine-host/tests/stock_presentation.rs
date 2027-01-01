//! Runs the game and its views on the engine's real renderer, without a
//! GPU, over the stock motifs. Runs only when `RETRO_MUGEN_CONTENT` names a
//! M.U.G.E.N content folder; the content is never part of this repository.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use engine::prelude::*;
use engine::{
    RenderMesh, RenderPrimitive, RenderQuad, RenderStats, RenderTexture, Renderer, SpriteRegionRect, WorkerRegistry,
    Workers,
};
use mugen_animations::AnimationState;
use mugen_expressions::{cell, MoveType};
use mugen_fight::{
    Explod, ExplodAnimations, ExplodBlending, ExplodSpace, Facing, FightRumble, FightSoundStop, PaletteColors,
    PaletteEffect, ScreenShake, FULL_CHANNEL,
};
use mugen_file_system::FileAnswer;
use mugen_geometry::{GameVector, Vec2 as GameVec2};
use mugen_input::{ButtonSet, FrameInput, PlayerButton, TickInput};
use mugen_sprites::Blending;
use retro_mugen_engine_host::images::blend_mode;
use retro_mugen_engine_host::move_catalogs::{MoveCatalogCourier, MoveCatalogWorker, WorkersWanted, WORKER_COUNT};
use retro_mugen_engine_host::views::{BeforeGame, Presentation};
use retro_mugen_game::{
    output_size, CombatScreenState, FightRequests, GameEvent, MemoryBudget, PortraitChange, PortraitKind,
    RetroMugenGame, ShownScreen, SoundRequest, TICK,
};

#[allow(dead_code)]
#[path = "../../mugen-ai/examples/support/test_tactics.rs"]
mod test_tactics;
use test_tactics::StandIn;

thread_local! {
    /// Allocations made on this thread: tests run side by side, each on its own.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// Counts the allocations of each thread.
struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

fn content() -> Option<PathBuf> {
    std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from)
}

/// What a frame in the program's order did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ProgramFrame {
    /// The game didn't run: the frame before stayed, or black.
    Waited,
    /// A menu screen was drawn for the first time, the game not running.
    DrawnFirst,
    /// The game ran a frame; `drawn` when its screen was drawn after, and `music_may_start` when
    /// the program would let the screen's music start.
    Ran { drawn: bool, music_may_start: bool },
}

/// How many frames the program may take to run one tick and draw it: a screen made a share a
/// frame and uploaded takes a few dozen.
const MOST_FRAMES_FOR_A_TICK: usize = 1000;

/// The game, its views and the renderer they draw on.
struct Running {
    content: PathBuf,
    config: String,
    game: RetroMugenGame,
    /// The engine's workers, run on this thread with every message encoded as a browser's is,
    /// and the courier that takes them the game's jobs.
    workers: Workers,
    move_catalogs: MoveCatalogCourier,
    presentation: Presentation,
    renderer: Renderer,
    /// What the host renders after each frame, kept from one to the next.
    render_scratch: Vec<RenderPrimitive>,
    /// Whether the last frame asked the host to show the frame before again.
    repeated: bool,
    logo_released: bool,
    /// How many large portraits the game read and handed on.
    large_portraits_read: usize,
    /// Keys added to a section of a file, as the file is read: its path, the section's header,
    /// and the keys.
    added_keys: Option<(String, String, String)>,
}

impl Running {
    /// Loads `motif` and shows the first frame.
    fn new(content: &Path, motif: &str) -> Self {
        Self::with_budget(content, motif, MemoryBudget::DEFAULT)
    }

    /// As [`new`](Self::new), the presentation planning its memory from `budget`.
    fn with_budget(content: &Path, motif: &str, budget: MemoryBudget) -> Self {
        Self::with_config(content, &Self::stock_config(content, motif), budget)
    }

    /// As [`new`](Self::new), with the stock `mugen.cfg`'s `RenderMode` replaced by `render_mode`.
    fn with_render_mode(content: &Path, motif: &str, render_mode: &str) -> Self {
        let config =
            Self::stock_config(content, motif).replace("RenderMode = OpenGL", &format!("RenderMode = {render_mode}"));
        Self::with_config(content, &config, MemoryBudget::DEFAULT)
    }

    /// The stock `mugen.cfg`, naming `motif`.
    fn stock_config(content: &Path, motif: &str) -> String {
        let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
        config.replace("motif = data/mugen1/system.def", &format!("motif = {motif}"))
    }

    /// As [`new`](Self::new), with `keys` added to the motif's `section`, named by its header,
    /// right under the header.
    fn with_motif_keys(content: &Path, motif: &str, section: &str, keys: &str) -> Self {
        let added_keys = Some((motif.to_owned(), section.to_owned(), keys.to_owned()));
        Self::loaded(
            content,
            &Self::stock_config(content, motif),
            MemoryBudget::DEFAULT,
            added_keys,
        )
    }

    fn with_config(content: &Path, config: &str, budget: MemoryBudget) -> Self {
        Self::loaded(content, config, budget, None)
    }

    fn loaded(
        content: &Path,
        config: &str,
        budget: MemoryBudget,
        added_keys: Option<(String, String, String)>,
    ) -> Self {
        let config = config.to_owned();
        let renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        let mut registry = WorkerRegistry::new();
        registry.add::<MoveCatalogWorker>();
        let mut running = Self {
            content: content.to_path_buf(),
            config,
            game: RetroMugenGame::new(1),
            workers: Workers::inline(registry),
            // A test's workers run where the test does; the game's own never do.
            move_catalogs: MoveCatalogCourier::new(WorkersWanted::Anywhere, WORKER_COUNT),
            presentation: Presentation::with_budget(budget),
            renderer,
            render_scratch: Vec::new(),
            repeated: false,
            logo_released: false,
            large_portraits_read: 0,
            added_keys,
        };
        while running.game.resources().is_none() {
            running.frame(Duration::ZERO, FrameInput::default());
        }
        running
    }

    /// What a host does before a frame of the game: its workers' results come back and their
    /// next jobs go out, and the files asked for are answered.
    fn answer_requests(&mut self) {
        self.workers.pump();
        self.move_catalogs
            .update(&mut self.game.move_catalogs, &mut self.workers);
        for request in self.game.files.take_requests() {
            let added = self
                .added_keys
                .as_ref()
                .filter(|(path, ..)| path.eq_ignore_ascii_case(&request.path));
            let answer = if request.path == "data/mugen.cfg" {
                FileAnswer::Found(self.config.as_bytes().into())
            } else if let Some((path, section, keys)) = added {
                let text = std::fs::read_to_string(self.content.join(path)).unwrap();
                let with_keys = text.replacen(section, &format!("{section}\n{keys}"), 1);
                FileAnswer::Found(with_keys.into_bytes().into())
            } else {
                match std::fs::read(self.content.join(&request.path)) {
                    Ok(bytes) => FileAnswer::Found(bytes.into()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
                    Err(error) => FileAnswer::Failed(error.to_string()),
                }
            };
            self.game.files.complete(request, answer);
        }
    }

    /// Runs the game for a frame and carries out its events, as the program's `run_game` does.
    fn run_game(&mut self, dt: Duration, input: FrameInput) {
        for event in self.game.update(dt, input).unwrap() {
            match event {
                GameEvent::Loaded => {
                    let resources = self.game.resources().unwrap();
                    let size = output_size(&resources.space);
                    self.renderer
                        .set_logical_viewport(ViewportConfig {
                            size: uvec2(size.width, size.height),
                            projection: Projection::Letterbox,
                        })
                        .unwrap();
                    self.presentation.prepare(&mut self.renderer, resources).unwrap();
                }
                GameEvent::LogoFinished => {
                    self.presentation.release_logo(&mut self.renderer).unwrap();
                    self.logo_released = true;
                }
                GameEvent::FightLoaded(sprites) => {
                    let resources = self.game.resources().unwrap();
                    let fight = self.game.fight().unwrap();
                    self.presentation
                        .prepare_fight(&mut self.renderer, resources, fight, sprites)
                        .unwrap();
                }
                GameEvent::FightReleased => self.presentation.release_fight(&mut self.renderer).unwrap(),
                GameEvent::FightCharactersArrived(sprites) => self
                    .presentation
                    .fight_characters_arrived(&mut self.renderer, self.game.fight(), sprites)
                    .unwrap(),
                GameEvent::Portrait(change) => self.carry_out_portrait(change),
                GameEvent::PortraitsReleased => self.presentation.release_portraits(&mut self.renderer).unwrap(),
                _ => {}
            }
        }
    }

    fn carry_out_portrait(&mut self, change: PortraitChange) {
        if let PortraitChange::Loaded {
            kind: PortraitKind::Large(_),
            ..
        } = change
        {
            self.large_portraits_read += 1;
        }
        let character = change.character();
        let (resources, session) = (self.game.resources().unwrap(), self.game.session().unwrap());
        self.presentation
            .portrait_change(&mut self.renderer, resources, session, change)
            .unwrap();
        let held = self.presentation.large_portrait_places(character);
        self.game.large_portraits_held(character, held);
    }

    /// One frame, in the order the program runs one (`RetroMugen::frame_steps` in `retro-mugen`):
    /// what it waits for, whether the game runs, whether a screen's music may start, and what is
    /// drawn. Online play's transport, the sound and the host's prompts are left out.
    fn program_frame(&mut self, dt: Duration, input: FrameInput) -> ProgramFrame {
        let done = self.program_frame_steps(dt, input);
        self.host_renders();
        done
    }

    /// What a host does after each frame: it renders, uploading what was asked for, and reports
    /// the render, so that a warm-up sees what is uploaded.
    fn host_renders(&mut self) {
        self.repeated = engine::host::take_repeat_request(&mut self.renderer);
        self.render_scratch.clear();
        self.renderer.render_primitives_into(&mut self.render_scratch);
        self.renderer.record_render(&RenderStats::default());
    }

    fn program_frame_steps(&mut self, dt: Duration, input: FrameInput) -> ProgramFrame {
        self.answer_requests();
        if self.presentation.fonts_waiting() {
            return ProgramFrame::Waited;
        }
        if self.presentation.warm_up(&mut self.renderer).unwrap() {
            return ProgramFrame::Waited;
        }
        let before_game = self
            .presentation
            .before_game(&mut self.renderer, &self.game.shown_screen())
            .unwrap();
        let music_may_start = match before_game {
            BeforeGame::Wait => return ProgramFrame::Waited,
            BeforeGame::ShowFirst => true,
            BeforeGame::Run => {
                self.run_game(dt, input);
                let music_may_start = !self.presentation.screen_waits(&self.game.shown_screen());
                if self.presentation.fonts_waiting() || self.presentation.warm_up(&mut self.renderer).unwrap() {
                    return ProgramFrame::Ran {
                        drawn: false,
                        music_may_start,
                    };
                }
                music_may_start
            }
        };
        self.presentation
            .show(&mut self.renderer, &self.game.shown_screen())
            .unwrap();
        self.presentation
            .make_fight_ahead(&mut self.renderer, self.game.resources(), self.game.fight())
            .unwrap();
        self.presentation
            .show_screen_pause(&mut self.renderer, self.game.resources(), self.game.screen_paused())
            .unwrap();
        match before_game {
            BeforeGame::ShowFirst => ProgramFrame::DrawnFirst,
            // A menu screen the game has just changed to, not made yet, isn't drawn.
            _ => ProgramFrame::Ran {
                drawn: !self.presentation.screen_waits(&self.game.shown_screen()),
                music_may_start,
            },
        }
    }

    /// Runs the game for one tick, over as many frames as the program would take: those it
    /// waits, those that draw a screen before the game runs on it, and, after the tick, those
    /// that upload what the game made, until the tick's screen is drawn.
    fn frame(&mut self, dt: Duration, input: FrameInput) {
        for _ in 0..MOST_FRAMES_FOR_A_TICK {
            match self.program_frame(dt, input) {
                ProgramFrame::Waited | ProgramFrame::DrawnFirst => continue,
                ProgramFrame::Ran { drawn: true, .. } => return,
                ProgramFrame::Ran { drawn: false, .. } => break,
            }
        }
        // The tick ran and is not drawn yet: what it made uploads, or its screen is made.
        for _ in 0..MOST_FRAMES_FOR_A_TICK {
            if self.presentation.fonts_waiting() || self.presentation.warm_up(&mut self.renderer).unwrap() {
                self.host_renders();
                self.answer_requests();
                continue;
            }
            let shown = self.game.shown_screen();
            if self.presentation.screen_waits(&shown) {
                let before_game = self.presentation.before_game(&mut self.renderer, &shown).unwrap();
                if before_game == BeforeGame::Wait {
                    self.host_renders();
                    continue;
                }
            }
            self.presentation
                .show(&mut self.renderer, &self.game.shown_screen())
                .unwrap();
            self.presentation
                .make_fight_ahead(&mut self.renderer, self.game.resources(), self.game.fight())
                .unwrap();
            self.presentation
                .show_screen_pause(&mut self.renderer, self.game.resources(), self.game.screen_paused())
                .unwrap();
            self.host_renders();
            return;
        }
        panic!("a tick's screen never showed");
    }

    fn tick(&mut self, held: ButtonSet) {
        let input = FrameInput {
            held: [held, ButtonSet::EMPTY],
            exit_held: false,
            ..FrameInput::NONE
        };
        self.frame(TICK, input);
    }

    fn idle(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.tick(ButtonSet::EMPTY);
        }
    }

    fn tap(&mut self, button: PlayerButton) {
        self.tick(ButtonSet::EMPTY.with(button));
        self.tick(ButtonSet::EMPTY);
    }

    /// Runs until the title has faded in.
    fn reach_settled_title(&mut self) {
        for _ in 0..3000 {
            self.idle(1);
            if let ShownScreen::Title { state, .. } = self.game.shown_screen() {
                if state.fade_level() == mugen_screens::UNFADED_LEVEL {
                    return;
                }
            }
        }
        panic!("the title never settled");
    }

    fn quads(&mut self) -> Vec<RenderQuad> {
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }

    /// The box cursor's quad: the white one-pixel picture stretched over the selected item, as
    /// wide as the motif's box. Found by what it is drawn from and its size, not by how it
    /// blends: the cursor is mixed with what is under it by its glow. It keeps to its own box, so
    /// its layer isn't clipped, as Ikemen-GO draws it, and the fade, stretched from such a
    /// picture over the whole screen, is told apart by its width.
    fn cursor(&mut self) -> Option<RenderQuad> {
        let width = match self.game.shown_screen() {
            ShownScreen::Title { resources, .. } => {
                let cursor = resources.motif.title.menu.box_cursor?;
                ((cursor.bottom_right.x - cursor.top_left.x + 1) as f32 * self.scale()).round()
            }
            _ => return None,
        };
        self.quads().into_iter().find(|quad| {
            let drawn_width = (quad.positions[1].x - quad.positions[0].x).abs();
            is_one_pixel_picture(quad) && (drawn_width - width).abs() <= 1.0
        })
    }

    /// The menu's letters, by item: the quads clipped to the menu's window, the smallest clip
    /// that holds the middle of the box cursor, which is over the selected item. Backgrounds
    /// with windows of their own are clipped too, to larger ones.
    fn letters(&mut self) -> HashMap<ItemId, Vec2> {
        let cursor = self.cursor().expect("the cursor shows on a settled title");
        let middle = cursor.positions.iter().copied().sum::<Vec2>() / cursor.positions.len() as f32;
        let quads = self.quads();
        let window = quads
            .iter()
            .filter_map(|quad| quad.state.clip)
            .filter(|clip| {
                (clip.x as f32..clip.right() as f32).contains(&middle.x)
                    && (clip.y as f32..(clip.y + clip.height as i32) as f32).contains(&middle.y)
            })
            .min_by_key(|clip| u64::from(clip.width) * u64::from(clip.height))
            .expect("the menu's window holds the cursor");
        quads
            .into_iter()
            .filter(|quad| quad.state.clip == Some(window) && !is_one_pixel_picture(quad))
            .map(|quad| (quad.item, quad.positions[0]))
            .collect()
    }

    /// Selection and scroll, and the scale they are drawn at.
    fn menu(&self) -> mugen_screens::MenuLook {
        match self.game.shown_screen() {
            ShownScreen::Title { state, .. } => state.menu_look(),
            _ => panic!("not on the title"),
        }
    }

    fn scale(&self) -> f32 {
        self.game.resources().unwrap().space.scale
    }
}

/// Whether `quad` is drawn from a one-pixel picture, as the white one boxes and bars are
/// stretched from.
fn is_one_pixel_picture(quad: &RenderQuad) -> bool {
    matches!(quad.texture, RenderTexture::Image { .. }) && quad.source_rect.width == 1 && quad.source_rect.height == 1
}

#[test]
fn an_idle_menu_stays_as_it_is() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    let letters = running.letters();
    assert!(!letters.is_empty());
    running.idle(120);
    assert_eq!(running.letters(), letters);
}

#[test]
fn selecting_shows_another_font_without_moving_the_other_items() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    let before = running.letters();
    let selected = running.menu().selected;
    running.tap(PlayerButton::Down);
    assert_eq!(running.menu().selected, selected + 1);
    let after = running.letters();
    let kept = before.keys().filter(|item| after.contains_key(item)).count();
    assert!(kept < before.len(), "the old selection's letters changed font");
    assert!(kept > 0, "the other items' letters stayed");
    running.idle(30);
    assert_eq!(running.menu().selected, selected + 1);
}

#[test]
fn scrolling_moves_every_letter_by_the_scroll() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    let before = running.letters();
    let scroll_before = running.menu().scroll;
    for _ in 0..8 {
        running.tap(PlayerButton::Down);
    }
    running.idle(60);
    let scroll = running.menu().scroll;
    assert_ne!(scroll, scroll_before, "eight items down scrolls the default menu");
    let moved = (scroll - scroll_before) as f32 * running.scale();
    // Letters above the selected item are other texts, under the cursor, laid out where the
    // ones over it are: compared by where they are, what shows in both is where it was, moved by
    // the scroll.
    let after = running.letters();
    let mut compared = 0;
    for position in after.values() {
        let unscrolled = *position + Vec2::new(0.0, moved);
        if before
            .values()
            .any(|previous| (*previous - unscrolled).abs().max_element() < 1e-3)
        {
            compared += 1;
        }
    }
    assert!(compared > 0, "the item shown before and after");
}

#[test]
fn the_box_cursor_follows_the_selected_item_and_hides_during_fades() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    let first = running.cursor().expect("shown once the fade is over");
    running.tap(PlayerButton::Down);
    running.idle(20);
    let second = running.cursor().expect("still shown");
    let spacing = match running.game.shown_screen() {
        ShownScreen::Title { resources, .. } => resources.motif.title.menu.spacing,
        _ => panic!("not on the title"),
    };
    let moved = second.positions[0].y - first.positions[0].y;
    assert!((moved - spacing as f32 * running.scale()).abs() <= 1.0, "moved {moved}");

    running.tap(PlayerButton::A);
    assert!(running.cursor().is_none(), "choosing an item starts a fade");
}

/// Follows Ikemen-GO: F1 opens the information box over the title, which draws no menu under it,
/// and the box writes the motif's text, or what powers the game for a motif with none, and how to
/// close it, inside the screen; the next key closes it, the menu as it was.
#[test]
fn f1_opens_the_information_box_over_the_title_and_a_key_closes_it() {
    use mugen_input::FunctionKey;
    let Some(content) = content() else { return };
    // The letters of the box's closing line, "Press F1 to continue".
    const CLOSING_LETTERS: usize = 17;
    // The frame's four sides, drawn after the panel.
    const FRAME_SIDES: usize = 4;
    // The text has at least the letters of the engine's name, "retro-mugen", which a motif without
    // `[Infobox Text]` shows with its version; the stock motif's text has many more.
    const LEAST_TEXT_LETTERS: usize = 11;
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        running.reach_settled_title();
        let menu = running.menu();
        assert!(running.cursor().is_some(), "{motif}");
        tap_function_key(&mut running, FunctionKey::F1);
        assert!(running.menu().hidden, "{motif}: the items hide under the box");
        assert!(running.cursor().is_none(), "{motif}: and so does the cursor");
        let screen = match running.game.shown_screen() {
            ShownScreen::Title { resources, .. } => retro_mugen_game::output_size(&resources.space),
            _ => panic!("{motif}: not on the title"),
        };
        let screen = Vec2::new(screen.width as f32, screen.height as f32);
        let quads = running.quads();
        let corners = |quad: &RenderQuad| {
            let near = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
            let far = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
            (near, far)
        };
        // The box's panel is the last quad drawn over nearly the whole screen; the frame, the
        // closing line and the text follow it.
        let panel = quads
            .iter()
            .rposition(|quad| {
                let (near, far) = corners(quad);
                let size = far - near;
                size.x >= screen.x * 0.9 && size.y >= screen.y * 0.9
            })
            .unwrap_or_else(|| panic!("{motif}: the box's panel"));
        let written = &quads[panel + 1..];
        assert!(
            written.len() >= FRAME_SIDES + CLOSING_LETTERS + LEAST_TEXT_LETTERS,
            "{motif}: the frame, the closing line and the text: {} quads",
            written.len()
        );
        for quad in written {
            let (mut near, mut far) = corners(quad);
            if let Some(clip) = quad.state.clip {
                near = near.max(Vec2::new(clip.x as f32, clip.y as f32));
                far = far.min(Vec2::new(clip.right() as f32, clip.bottom() as f32));
            }
            if far.x <= near.x || far.y <= near.y {
                continue;
            }
            assert!(
                near.x >= 0.0 && near.y >= 0.0 && far.x <= screen.x && far.y <= screen.y,
                "{motif}: drawn inside the screen: {near} to {far}"
            );
        }
        running.tap(PlayerButton::Down);
        assert_eq!(running.menu(), menu, "{motif}: lifted, the menu as it was");
        assert!(running.cursor().is_some(), "{motif}: the cursor back");
    }
}

#[test]
fn the_logo_gives_way_to_the_title_and_is_released() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/kfm/system.def");
    assert!(matches!(
        running.game.shown_screen(),
        ShownScreen::Logo { .. } | ShownScreen::Loading
    ));
    running.reach_settled_title();
    assert!(running.logo_released);
    assert!(!running.quads().is_empty());
    running.idle(10);
}

/// Goes from the settled title through select and versus, into a fight.
fn reach_fight(running: &mut Running) {
    reach_versus_mode(running, |shown| matches!(shown, ShownScreen::Fight { .. }));
}

/// Chooses versus mode, then picks for both players until the screen is `arrived`.
fn reach_versus_mode(running: &mut Running, arrived: impl Fn(&ShownScreen) -> bool) {
    running.reach_settled_title();
    for _ in 0..12 {
        if matches!(running.menu().selected, 1) {
            break;
        }
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        match running.game.shown_screen() {
            shown if arrived(&shown) => return,
            ShownScreen::Select { .. } => {
                let held = ButtonSet::EMPTY.with(PlayerButton::A);
                running.frame(
                    TICK,
                    FrameInput {
                        held: [held, held],
                        exit_held: false,
                        ..FrameInput::NONE
                    },
                );
                running.idle(1);
            }
            _ => {}
        }
    }
    panic!("versus mode never got there");
}

/// Everything a frame shows: each quad as drawn, what the frame starts from and how it is
/// shown, to tell whether a frame is drawn again unchanged.
fn picture(running: &mut Running) -> String {
    let quads: Vec<_> = running
        .quads()
        .into_iter()
        .map(|quad| (quad.item, quad.positions, quad.color_mod, quad.color_transform))
        .collect();
    format!(
        "{quads:?} {:?} {:?} {:?}",
        running.renderer.clear_color(),
        running.renderer.clear_mode(),
        running.renderer.present_color()
    )
}

/// The items drawn, to tell two frames apart.
fn drawn(running: &mut Running) -> std::collections::HashSet<ItemId> {
    running.quads().into_iter().map(|quad| quad.item).collect()
}

#[test]
fn team_versus_shows_both_team_menus_then_four_characters_fight() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    // Team versus is the title's fourth item.
    for _ in 0..3 {
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
            break;
        }
    }
    running.idle(60);
    let on_simul = drawn(&mut running);
    running.tap(PlayerButton::Down);
    running.idle(2);
    assert_ne!(drawn(&mut running), on_simul, "the highlight moved to Turns");
    // The first side takes Turns of two, the second Simul, each picks its two, then the stage.
    for _ in 0..3000 {
        if matches!(running.game.shown_screen(), ShownScreen::Fight { .. }) {
            break;
        }
        let held = ButtonSet::EMPTY.with(PlayerButton::A);
        running.frame(
            TICK,
            FrameInput {
                held: [held, held],
                exit_held: false,
                ..FrameInput::NONE
            },
        );
        running.idle(1);
    }
    assert!(matches!(running.game.shown_screen(), ShownScreen::Fight { .. }));
    running.idle(ROUND_FADE_TICKS);
    let shadows = running
        .quads()
        .iter()
        .filter(|quad| quad.color_mod == Color::BLACK)
        .count();
    assert_eq!(
        shadows, 3,
        "one member of the first side and both of the second cast shadows"
    );
}

/// A round's fade-in, 30 ticks, and two more: the fight shows unfaded by then.
const ROUND_FADE_TICKS: u32 = ROUND_FADE_IN + 2;
/// How long a round's screen takes to fade in.
const ROUND_FADE_IN: u32 = 30;

#[test]
fn training_shows_its_menu_on_pause_with_each_pages_rows() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    // Training is the title's eighth item.
    for _ in 0..7 {
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        if matches!(running.game.shown_screen(), ShownScreen::Fight { .. }) {
            break;
        }
        running.tap(PlayerButton::A);
    }
    assert!(matches!(running.game.shown_screen(), ShownScreen::Fight { .. }));
    running.idle(ROUND_FADE_TICKS);
    assert_eq!(
        shown_fight(&running).screen_fade().level,
        mugen_screens::UNFADED_LEVEL,
        "faded in"
    );
    let fighting = running.quads().len();
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::default()
    };
    running.frame(TICK, pause);
    running.idle(1);
    assert!(shown_fight(&running).paused);
    let cooperative = running.quads().len();
    running.tap(PlayerButton::Right);
    let computer = running.quads().len();
    // M minimizes it, and brings it back.
    let minimize = FrameInput {
        minimize_held: true,
        ..FrameInput::default()
    };
    running.frame(TICK, minimize);
    running.idle(1);
    let pause_word = running.quads().len();
    assert!(
        fighting < pause_word && pause_word < computer && computer < cooperative,
        "fighting {fighting}, the word PAUSE {pause_word}, the AI page {computer}, the cooperative page {cooperative}"
    );
    running.frame(TICK, minimize);
    running.idle(1);
    assert_eq!(running.quads().len(), computer, "the menu again");
    running.tap(PlayerButton::A);
    assert!(!shown_fight(&running).paused, "a button closes it");
}

#[test]
fn team_coop_draws_the_partners_cursor_then_both_people_fight_the_computers_team() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    // Team co-op is the title's fifth item.
    for _ in 0..4 {
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
            break;
        }
    }
    running.idle(60);
    let first_picking = drawn(&mut running);
    running.tap(PlayerButton::A);
    running.idle(2);
    let partner_picking = drawn(&mut running);
    assert_ne!(
        partner_picking, first_picking,
        "the partner's cursor is the second side's, beside the first pick's done box"
    );
    // The second person picks the partner, then the first chooses Simul for the computer: a team
    // menu starts on its first item, Single, as Ikemen-GO's does, and Simul is under it.
    running.frame(
        TICK,
        FrameInput {
            held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::A)],
            exit_held: false,
            ..FrameInput::NONE
        },
    );
    running.idle(2);
    running.tap(PlayerButton::Down);
    for _ in 0..3000 {
        if matches!(running.game.shown_screen(), ShownScreen::Fight { .. }) {
            break;
        }
        let held = ButtonSet::EMPTY.with(PlayerButton::A);
        running.frame(
            TICK,
            FrameInput {
                held: [held, held],
                exit_held: false,
                ..FrameInput::NONE
            },
        );
        running.idle(1);
    }
    assert!(matches!(running.game.shown_screen(), ShownScreen::Fight { .. }));
    running.idle(ROUND_FADE_TICKS);
    let shadows = running
        .quads()
        .iter()
        .filter(|quad| quad.color_mod == Color::BLACK)
        .count();
    assert_eq!(
        shadows, 4,
        "both people's characters and the computer's two cast shadows"
    );
}

/// Survival is the title's sixth item.
const SURVIVAL_ITEM: usize = 5;
/// The person's team in turns: four members, so the computer has to beat each.
const TURNS_MEMBERS: usize = 4;
/// Turns starts on two members.
const TURNS_START: usize = 2;

#[test]
fn survival_shows_each_new_opponent_in_its_own_images_then_its_results() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    for _ in 0..SURVIVAL_ITEM {
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
            break;
        }
    }
    running.idle(60);
    // Turns of four from Single, a pick each, Single for the computer, then the stage.
    running.tap(PlayerButton::Down);
    running.tap(PlayerButton::Down);
    for _ in TURNS_START..TURNS_MEMBERS {
        running.tap(PlayerButton::Right);
    }
    for _ in 0..TURNS_MEMBERS + 3 {
        running.tap(PlayerButton::A);
    }
    for _ in 0..3000 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Fight { .. }) {
            break;
        }
    }
    running.idle(ROUND_FADE_TICKS);
    let shadows = |running: &mut Running| {
        running
            .quads()
            .iter()
            .filter(|quad| quad.color_mod == Color::BLACK)
            .count()
    };
    assert_eq!(
        shadows(&mut running),
        2,
        "the computer's first member shows from its seat"
    );
    // The person plays as the hardest computer does, until the computer's third member, read
    // during the fight, comes in.
    let mut buttons = StandIn::new(3);
    let fighting_number = |running: &Running| match running.game.shown_screen() {
        ShownScreen::Fight { state, .. } if state.scene.is_none() => {
            state.fight.endless_team().map(|team| team.fighting_number)
        }
        _ => None,
    };
    for _ in 0..60 * 60 * 20 {
        if fighting_number(&running).is_none_or(|number| number >= 2) {
            break;
        }
        let held = match (running.game.shown_screen(), running.game.fight()) {
            (ShownScreen::Fight { state, .. }, Some(fight)) => {
                buttons.next_for_person(&state.fight, &fight.data(), &fight.briefs, 0)
            }
            _ => ButtonSet::EMPTY,
        };
        running.tick(held);
    }
    assert_eq!(fighting_number(&running), Some(2), "two members beaten");
    running.idle(ROUND_FADE_TICKS);
    assert_eq!(
        shadows(&mut running),
        2,
        "the third member shows in the images it arrived with"
    );
    // Then the computer wins, and the results show on the stage before the run ends as a lost
    // arcade run does: the stock motif has no game over storyboard and no intro, so on the title.
    for _ in 0..60 * 60 * 60 {
        if !matches!(running.game.shown_screen(), ShownScreen::Fight { .. }) {
            break;
        }
        running.idle(1);
    }
    assert!(matches!(running.game.shown_screen(), ShownScreen::Title { .. }));
}

/// The stock motifs show one sprite on both screens, and a portrait whole on each: one image.
#[test]
fn going_back_from_versus_to_select_reads_no_portrait_whose_image_stayed() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_versus_mode(&mut running, |shown| matches!(shown, ShownScreen::Select { .. }));
    running.idle(60);
    // The first player picks, so what the second one comes to after is read for their places.
    running.tap(PlayerButton::A);
    let second_presses = |button: PlayerButton| FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)],
        ..FrameInput::NONE
    };
    let first_read = running.large_portraits_read;
    for _ in 0..10 {
        running.frame(TICK, second_presses(PlayerButton::Right));
        running.idle(10);
        if running.large_portraits_read > first_read {
            break;
        }
    }
    assert!(running.large_portraits_read > first_read, "another character");
    while !matches!(running.game.shown_screen(), ShownScreen::Versus { .. }) {
        running.frame(TICK, second_presses(PlayerButton::A));
        running.idle(1);
    }
    // Past the first drawing, after which the select screen's portraits go.
    running.idle(5);
    let read = running.large_portraits_read;
    let exit = FrameInput {
        exit_held: true,
        ..FrameInput::NONE
    };
    running.frame(TICK, exit);
    while !matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
        running.idle(1);
    }
    running.idle(60);
    assert_eq!(running.large_portraits_read, read);
}

#[test]
fn a_fight_shows_its_stage_bars_and_characters_then_goes_back_to_select_and_the_title() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    // A round fades in from black, and every quad is black until it has.
    running.idle(ROUND_FADE_TICKS);
    let quads = running.quads();
    let shadows = quads.iter().filter(|quad| quad.color_mod == Color::BLACK).count();
    assert_eq!(shadows, 2, "each character casts a shadow");
    let left_bar_clip = quads.iter().filter(|quad| quad.state.clip.is_some()).count();
    assert!(quads.len() > 10, "stage, bars and counters show: {}", quads.len());
    assert!(left_bar_clip >= 2, "each side's life shows clipped: {left_bar_clip}");

    // Pause writes its word over the fight; again, it goes.
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::default()
    };
    assert!(!shows_the_pause_word(&mut running));
    running.frame(TICK, pause);
    running.idle(1);
    assert!(shown_fight(&running).paused);
    assert!(shows_the_pause_word(&mut running), "the word PAUSE");
    running.frame(TICK, pause);
    running.idle(1);
    assert!(!shown_fight(&running).paused);
    assert!(!shows_the_pause_word(&mut running));

    let exit = FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY],
        exit_held: true,
        ..FrameInput::NONE
    };
    // Esc goes back to the mode's select screen, and Esc there to the title.
    let back_to = |running: &mut Running, wanted: fn(&ShownScreen) -> bool| {
        running.frame(TICK, exit);
        for _ in 0..30 {
            running.idle(1);
            if wanted(&running.game.shown_screen()) {
                break;
            }
        }
        assert!(wanted(&running.game.shown_screen()));
    };
    back_to(&mut running, |screen| matches!(screen, ShownScreen::Select { .. }));
    assert!(running.game.fight().is_none());
    back_to(&mut running, |screen| matches!(screen, ShownScreen::Title { .. }));
    running.idle(3);
    assert!(!running.quads().is_empty(), "the title shows again");
}

#[test]
fn menu_screens_stay_within_their_share_and_one_let_go_of_is_made_again_before_it_shows() {
    let Some(content) = content() else { return };
    // The stock motif's screens fit in the default share: none is let go of.
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    let kept = running.presentation.held_memory(&running.renderer).resting_screens;
    assert!(kept > 0, "the menu screens stay made during the fight");

    // With no room, every screen not showing goes.
    let mut running = Running::with_budget(&content, "data/mugen1/system.def", MemoryBudget::of(0));
    reach_fight(&mut running);
    running.idle(1);
    let held = running.presentation.held_memory(&running.renderer);
    assert_eq!(held.resting_screens, 0, "only the fight holds images");
    assert!(held.fight_sprites > 0);
    let exit = FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY],
        exit_held: true,
        ..FrameInput::NONE
    };
    running.frame(TICK, exit);
    for _ in 0..30 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
            break;
        }
    }
    assert!(matches!(running.game.shown_screen(), ShownScreen::Select { .. }));
    running.idle(3);
    let held = running.presentation.held_memory(&running.renderer);
    assert!(held.shown_screen > 0, "select was made again");
    assert!(!running.quads().is_empty(), "and shows");
}

/// Runs frames in the program's order, `held` held all along, until `until` says the frame's
/// screen is the one looked for and a frame has drawn it; gives what each frame did, and whether
/// its screen was the one looked for after it.
fn program_frames_until(
    running: &mut Running,
    held: ButtonSet,
    until: impl Fn(&ShownScreen) -> bool,
) -> Vec<(ProgramFrame, bool)> {
    let input = FrameInput {
        held: [held, ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    };
    let mut frames = Vec::new();
    for _ in 0..3000 {
        let done = running.program_frame(TICK, input);
        let reached = until(&running.game.shown_screen());
        frames.push((done, reached));
        let drawn = matches!(done, ProgramFrame::DrawnFirst | ProgramFrame::Ran { drawn: true, .. });
        if reached && drawn {
            return frames;
        }
    }
    panic!("the screen looked for never showed: {frames:?}");
}

/// The frames from the one in which the game changed to the screen looked for to the first that
/// drew it.
fn frames_into(frames: &[(ProgramFrame, bool)]) -> &[(ProgramFrame, bool)] {
    let changed = frames
        .iter()
        .position(|&(_, reached)| reached)
        .expect("the screen changed");
    &frames[changed..]
}

#[test]
fn a_menu_screen_the_game_changes_to_is_drawn_before_the_game_runs_on_it_or_its_music_starts() {
    let Some(content) = content() else { return };
    // With no room for the screens not showing, the title isn't made ahead while the logo plays:
    // the game changes to it before it is made.
    let mut running = Running::with_budget(&content, "data/kfm/system.def", MemoryBudget::of(0));
    // A confirm press held all along, which skips the logo and would choose on the title.
    let confirm = ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::Start);
    let frames = program_frames_until(&mut running, confirm, |screen| {
        matches!(screen, ShownScreen::Title { .. })
    });
    let into = frames_into(&frames);
    assert_eq!(
        into[0].0,
        ProgramFrame::Ran {
            drawn: false,
            music_may_start: false
        },
        "the game changed to the title, which wasn't drawn, its music not started: {into:?}"
    );
    let waited = &into[1..into.len() - 1];
    assert!(!waited.is_empty(), "the title was made over frames: {into:?}");
    assert!(
        waited.iter().all(|&(done, _)| done == ProgramFrame::Waited),
        "the game didn't run, so nothing pressed reached the title before it was drawn: {into:?}"
    );
    assert_eq!(into.last().unwrap().0, ProgramFrame::DrawnFirst);
    assert!(!running.quads().is_empty(), "the title is drawn");
    let next = running.program_frame(
        TICK,
        FrameInput {
            held: [confirm, ButtonSet::EMPTY],
            exit_held: false,
            ..FrameInput::NONE
        },
    );
    assert!(
        matches!(
            next,
            ProgramFrame::Ran {
                drawn: true,
                music_may_start: true
            }
        ),
        "then the game runs on it: {next:?}"
    );
}

#[test]
fn while_the_game_waits_for_a_screen_after_one_let_go_of_it_waits_on_black() {
    let Some(content) = content() else { return };
    let mut running = Running::with_budget(&content, "data/kfm/system.def", MemoryBudget::of(0));
    // After the logo, which is let go of when it ends: black, whatever the logo cleared to.
    let mut black_frames = 0;
    for _ in 0..3000 {
        let done = running.program_frame(TICK, FrameInput::NONE);
        if done == ProgramFrame::DrawnFirst {
            break;
        }
        if done == ProgramFrame::Waited && running.logo_released {
            assert!(running.quads().is_empty(), "nothing of the logo is left to draw");
            assert_eq!(running.renderer.clear_color(), Color::BLACK);
            assert!(
                !running.repeated,
                "black is drawn: a host that keeps its last frame would show the logo again"
            );
            black_frames += 1;
        }
    }
    assert!(black_frames > 0, "the game waited for the title, on black");
}

/// Moves the title's cursor to the options item.
fn select_options(running: &mut Running) {
    for _ in 0..12 {
        let ShownScreen::Title { resources, state } = running.game.shown_screen() else {
            panic!("not on the title");
        };
        if resources.motif.title.menu.items[state.selected].kind == mugen_screens::MainMenuOption::Options {
            return;
        }
        running.tap(PlayerButton::Up);
    }
    panic!("the title has no options item");
}

#[test]
fn while_the_game_waits_for_a_menu_screen_the_one_before_is_drawn_unchanged() {
    let Some(content) = content() else { return };
    let mut running = Running::with_budget(&content, "data/kfm/system.def", MemoryBudget::of(0));
    running.reach_settled_title();
    select_options(&mut running);
    let input = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    };
    let mut last_title = None;
    let mut waited = 0;
    for _ in 0..3000 {
        let done = running.program_frame(TICK, input);
        let on_title = matches!(running.game.shown_screen(), ShownScreen::Title { .. });
        match done {
            ProgramFrame::Ran { drawn: true, .. } if on_title => last_title = Some(picture(&mut running)),
            ProgramFrame::Waited | ProgramFrame::Ran { drawn: false, .. } if !on_title => {
                waited += 1;
                assert_eq!(
                    Some(picture(&mut running)),
                    last_title,
                    "the title's last frame stays, drawn again unchanged, while the next is made"
                );
                assert!(running.repeated, "a host that keeps its last frame shows it again");
            }
            ProgramFrame::DrawnFirst => break,
            _ => {}
        }
    }
    assert!(waited > 0, "the game waited for the next screen");
}

#[test]
fn while_the_game_waits_for_the_title_after_a_skipped_intro_its_last_frame_stays_or_black() {
    let Some(content) = content() else { return };
    let mut running = Running::with_budget(&content, "data/kfm/system.def", MemoryBudget::of(0));
    // Into the intro, a while.
    let mut intro_frames = 0;
    for _ in 0..5000 {
        running.program_frame(TICK, FrameInput::NONE);
        if matches!(running.game.shown_screen(), ShownScreen::Storyboard { .. }) {
            intro_frames += 1;
            if intro_frames == 30 {
                break;
            }
        }
    }
    assert_eq!(intro_frames, 30, "the intro plays");
    let confirm = FrameInput {
        held: [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY],
        exit_held: false,
        ..FrameInput::NONE
    };
    let mut last_drawn = picture(&mut running);
    let mut waited = Vec::new();
    for _ in 0..3000 {
        let done = running.program_frame(TICK, confirm);
        let on_title = matches!(running.game.shown_screen(), ShownScreen::Title { .. });
        match done {
            ProgramFrame::Ran { drawn: true, .. } if !on_title => last_drawn = picture(&mut running),
            ProgramFrame::Waited | ProgramFrame::Ran { drawn: false, .. } => {
                let now = picture(&mut running);
                let black = running.quads().is_empty() && running.renderer.clear_color() == Color::BLACK;
                assert!(
                    (now == last_drawn && running.repeated) || (black && !running.repeated),
                    "the intro's last frame stays, or black is drawn once it is gone:\n{last_drawn}\n{now}"
                );
                waited.push(black);
            }
            ProgramFrame::DrawnFirst => break,
            _ => {}
        }
    }
    assert!(!waited.is_empty(), "the game waited for the title");
}

#[test]
fn the_title_is_made_while_the_logo_and_intro_play_so_it_shows_the_frame_the_game_changes_to_it() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/kfm/system.def");
    let frames = program_frames_until(&mut running, ButtonSet::EMPTY, |screen| {
        matches!(screen, ShownScreen::Title { .. })
    });
    let into = frames_into(&frames);
    assert_eq!(
        into.first().map(|&(done, _)| done),
        Some(ProgramFrame::Ran {
            drawn: true,
            music_may_start: true
        }),
        "{into:?}"
    );
    assert!(
        !frames.iter().any(|&(done, _)| done == ProgramFrame::Waited),
        "the game never waited for a menu screen"
    );
}

#[test]
fn the_screens_that_can_follow_are_made_ahead_so_changing_screen_waits_for_nothing() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/kfm/system.def");
    running.reach_settled_title();
    // The title shows long enough for the screens that can follow it to be made.
    running.idle(120);
    for _ in 0..12 {
        if matches!(running.menu().selected, 1) {
            break;
        }
        running.tap(PlayerButton::Down);
    }
    let confirm = ButtonSet::EMPTY.with(PlayerButton::A);
    let frames = program_frames_until(&mut running, confirm, |screen| {
        !matches!(screen, ShownScreen::Title { .. })
    });
    let into = frames_into(&frames);
    assert_eq!(
        into.first().map(|&(done, _)| done),
        Some(ProgramFrame::Ran {
            drawn: true,
            music_may_start: true
        }),
        "the next screen, made while the title showed, is drawn in the frame the game changes to it: {into:?}"
    );
}

/// An explod of KFM's standing action, or of the fight's first effect, on the screen at
/// `position`, which shows until removed.
fn explod(running: &Running, owner: usize, from_fight: bool, position: GameVec2) -> Explod {
    let fight = running.game.fight().unwrap();
    let (animations, animation_index) = if from_fight {
        (ExplodAnimations::Fight, fight.fight_screen.effects.index_of(0).unwrap())
    } else {
        (
            ExplodAnimations::Character(owner),
            fight.characters[owner].animations.index_of(0).unwrap(),
        )
    };
    let owner_id = shown_fight(running).fight.players[owner].cells[cell::ID];
    Explod {
        owner: Some(owner),
        owner_id,
        place: 0,
        id: 0,
        animations,
        animation_index,
        animation: AnimationState::new(),
        space: ExplodSpace::Screen,
        position: GameVector::new(position.x as f64, position.y as f64),
        velocity: GameVector::ZERO,
        acceleration: GameVector::ZERO,
        facing: Facing::Right,
        flipped: false,
        upside_down: false,
        bound_to: None,
        bind_time: 0,
        bind_offset: GameVector::ZERO,
        remove_time: -1,
        move_times: mugen_fight::MoveTimes::in_both(-1),
        age: 0,
        scale: GameVec2::ONE,
        angle: 0.0,
        axis_angles: GameVec2::ZERO,
        sprite_priority: 0,
        on_top: false,
        shadow_values: [0; 3],
        own_palette: false,
        removed_on_get_hit: false,
        ignores_hit_pause: true,
        blending: ExplodBlending::FromAction,
        kept_colors: None,
        follows_colors_of: None,
        kept_remaps: None,
    }
}

/// A palette effect that multiplies by `multiply`, out of 256, until replaced.
fn multiplying(multiply: [i32; 3]) -> PaletteEffect {
    PaletteEffect {
        time: -1,
        multiply,
        color: FULL_CHANNEL,
        ..PaletteEffect::default()
    }
}

/// The colour a palette effect multiplying by `multiply` gives.
fn multiplied(multiply: [i32; 3]) -> Color {
    let [red, green, blue] = multiply.map(|channel| channel as f32 / FULL_CHANNEL as f32);
    Color::rgb(red, green, blue)
}

/// The middle of a quad.
fn middle(quad: &RenderQuad) -> Vec2 {
    quad.positions.iter().copied().sum::<Vec2>() / quad.positions.len() as f32
}

const FIRST_SIDE_MULTIPLY: [i32; 3] = [256, 192, 256];
const SECOND_SIDE_MULTIPLY: [i32; 3] = [256, 256, 192];

/// Whether the word PAUSE shows (`pause_view.rs`), found by its shadow: one black quad for each
/// letter near the top of the screen, where nothing else is black. What a fight draws in black
/// there, the characters' shadows, lies on the floor.
fn shows_the_pause_word(running: &mut Running) -> bool {
    const WORD: &str = "PAUSE";
    const TOP_SHARE: f32 = 0.1;
    let quads = running.quads();
    let bottom = quads
        .iter()
        .flat_map(|quad| quad.positions)
        .map(|corner| corner.y)
        .fold(f32::MIN, f32::max);
    let letters = quads
        .iter()
        .filter(|quad| quad.color_mod == Color::BLACK && !is_one_pixel_picture(quad))
        .filter(|quad| middle(quad).y < bottom * TOP_SHARE)
        .count();
    letters == WORD.len()
}

#[test]
fn pause_writes_its_word_over_the_select_screen_and_takes_it_away() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    running.reach_settled_title();
    for _ in 0..12 {
        if matches!(running.menu().selected, 1) {
            break;
        }
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) {
            break;
        }
    }
    running.idle(10);
    let pause = FrameInput {
        pause_held: true,
        ..FrameInput::default()
    };
    assert!(!shows_the_pause_word(&mut running));
    running.frame(TICK, pause);
    running.idle(1);
    assert!(running.game.screen_paused());
    assert!(
        shows_the_pause_word(&mut running),
        "the word PAUSE, over the select screen"
    );
    running.frame(TICK, pause);
    running.idle(1);
    assert!(!running.game.screen_paused());
    assert!(!shows_the_pause_word(&mut running));
}

/// The stock select screen's grid: 4 rows of 3 cells, each 100 pixels of the motif square, 10
/// apart, every one drawn with its background as empty boxes show.
const STOCK_CELLS: usize = 12;
const STOCK_CELL_SIZE: f32 = 100.0;
const STOCK_CELL_STEP: f32 = 110.0;
/// Where the stock grid's top-left cell is, in the motif's pixels, and how many cells it is across
/// and down at the most.
const STOCK_GRID_LEFT: f32 = 480.0;
const STOCK_GRID_TOP: f32 = 128.0;
const STOCK_GRID_CELLS: f32 = 4.0;
/// How long a large portrait may take to arrive, in ticks: far more than it does.
const FACE_WAIT_TICKS: usize = 300;
/// How wide each side's large portrait's window is in the stock motif, in its pixels.
const STOCK_FACE_WINDOW_WIDTH: f32 = 739.0;

/// Whether the select screen shows the first side's cursor, picking.
fn picks_a_character(running: &Running) -> bool {
    match running.game.shown_screen() {
        ShownScreen::Select { state, .. } => state.shows_cursor(0),
        _ => false,
    }
}

/// Where the parts of the select screen are drawn, by their places among the quads in the order
/// they are drawn: every cell's background, told by the picture all the grid's cells share in the
/// grid, and every large portrait, told by the window it is drawn in. The screen is drawn at
/// `scale`, with no offset, as the stock motif is as wide as the output.
fn select_parts(quads: &[RenderQuad], scale: f32) -> (Vec<usize>, Vec<usize>) {
    let grid_size = Vec2::splat(STOCK_CELL_STEP * (STOCK_GRID_CELLS - 1.0) + STOCK_CELL_SIZE);
    let grid_low = Vec2::new(STOCK_GRID_LEFT, STOCK_GRID_TOP) * scale;
    let grid_high = grid_low + grid_size * scale;
    let in_grid = |quad: &RenderQuad| {
        let middle = quad.positions.iter().copied().sum::<Vec2>() / quad.positions.len() as f32;
        middle.cmpge(grid_low).all() && middle.cmple(grid_high).all()
    };
    let picture = |quad: &RenderQuad| format!("{:?} {:?}", quad.texture, quad.source_rect);
    let mut counts = HashMap::new();
    for quad in quads.iter().filter(|quad| in_grid(quad)) {
        *counts.entry(picture(quad)).or_insert(0) += 1;
    }
    let backgrounds = (0..quads.len())
        .filter(|&index| in_grid(&quads[index]) && counts[&picture(&quads[index])] == STOCK_CELLS)
        .collect();
    let faces = (0..quads.len())
        .filter(|&index| {
            quads[index]
                .state
                .clip
                .is_some_and(|clip| (clip.width as f32 - STOCK_FACE_WINDOW_WIDTH * scale).abs() <= scale)
        })
        .collect();
    (backgrounds, faces)
}

/// Follows Ikemen-GO, which draws each `layerno` in the screen's order every frame: with the
/// faces, the grid and the cursors all on layer 1, the faces draw under the grid and the cursor
/// over it, as they do on layer 0, whenever the grid is made and however the cursor moves, a new
/// face shown under it.
#[test]
fn select_parts_on_layer_one_keep_the_screens_order_as_the_cursor_moves() {
    let Some(content) = content() else { return };
    let keys: String = [
        "p1.face",
        "p2.face",
        "cell.bg",
        "cell.random",
        "portrait",
        "p1.cursor.active",
        "p2.cursor.active",
        "p1.cursor.done",
        "p2.cursor.done",
    ]
    .map(|element| format!("{element}.layerno = 1\n"))
    .concat();
    let mut running = Running::with_motif_keys(&content, "data/mugen1/system.def", "[Select Info]", &keys);
    let select = &running.game.resources().unwrap().motif.select;
    assert_eq!(
        [
            &select.players[0].face,
            &select.cell_background,
            &select.players[0].cursor_active
        ]
        .map(|element| element.layer),
        [1; 3],
        "the motif read with the keys added"
    );
    running.reach_settled_title();
    // Arcade, the title's first item; the team menu's first item, Single, then the cursor picks.
    running.tap(PlayerButton::A);
    for tick in 0..3000 {
        if picks_a_character(&running) {
            break;
        }
        if matches!(running.game.shown_screen(), ShownScreen::Select { .. }) && tick % 30 == 0 {
            running.tap(PlayerButton::A);
        }
        running.idle(1);
    }
    assert!(picks_a_character(&running), "the cursor picks");
    let scale = running.scale();
    // Until the face hovered over is here, and once it is, where everything is drawn.
    let settled = |running: &mut Running| {
        for _ in 0..FACE_WAIT_TICKS {
            running.idle(1);
            let quads = running.quads();
            if !select_parts(&quads, scale).1.is_empty() {
                return quads;
            }
        }
        panic!("the face never showed");
    };
    let before = settled(&mut running);
    running.tap(PlayerButton::Right);
    let after = settled(&mut running);
    // The cursor: the item drawn over the first cell before the move and over the next after
    // it, its middle inside each.
    let cell = |column: f32| {
        let left = (STOCK_GRID_LEFT + column * STOCK_CELL_STEP) * scale;
        let top = STOCK_GRID_TOP * scale;
        move |point: Vec2| {
            (left..left + STOCK_CELL_SIZE * scale).contains(&point.x)
                && (top..top + STOCK_CELL_SIZE * scale).contains(&point.y)
        }
    };
    let middles = |quads: &[RenderQuad]| -> HashMap<ItemId, Vec2> {
        let middle = |quad: &RenderQuad| quad.positions.iter().copied().sum::<Vec2>() / quad.positions.len() as f32;
        quads.iter().map(|quad| (quad.item, middle(quad))).collect()
    };
    let (middles_before, middles_after) = (middles(&before), middles(&after));
    let (first_cell, next_cell) = (cell(0.0), cell(1.0));
    let cursor = middles_after
        .iter()
        .find(|(item, middle)| {
            next_cell(**middle) && middles_before.get(item).is_some_and(|before| first_cell(*before))
        })
        .map(|(item, _)| *item)
        .expect("the cursor moves a cell to the right");
    for (quads, moment) in [(&before, "before the move"), (&after, "after the move")] {
        let (backgrounds, faces) = select_parts(quads, scale);
        assert_eq!(backgrounds.len(), STOCK_CELLS, "{moment}");
        let (first_background, last_background) = (backgrounds[0], backgrounds[STOCK_CELLS - 1]);
        assert!(!faces.is_empty(), "{moment}");
        assert!(
            faces.iter().all(|&face| face < first_background),
            "the face under the grid, {moment}: {faces:?} {backgrounds:?}"
        );
        let cursor_place = quads.iter().position(|quad| quad.item == cursor).unwrap();
        assert!(
            cursor_place > last_background,
            "the cursor over the grid, {moment}: {cursor_place} {backgrounds:?}"
        );
    }
    let face_items = |quads: &[RenderQuad]| -> Vec<ItemId> {
        select_parts(quads, scale)
            .1
            .into_iter()
            .map(|index| quads[index].item)
            .collect()
    };
    assert_ne!(
        face_items(&before),
        face_items(&after),
        "another face shows after the move"
    );
}

#[test]
fn the_debug_display_shows_the_clipboard_of_the_player_it_is_on_and_goes() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    running.idle(ROUND_FADE_TICKS);
    // The stock mugen.cfg allows it: Ctrl+D puts it on the first player.
    let ctrl_d = FrameInput {
        debug_held: true,
        ..FrameInput::default()
    };
    running.frame(TICK, ctrl_d);
    running.idle(1);
    let mut state = shown_fight(&running);
    assert_eq!(state.debug_display, Some(0));
    assert!(state.fight.clipboards.are_kept());

    // The same tick shown with the display and without it.
    // The same tick shown with the display and without it. A change of what shows reaches the
    // second frame drawn after it.
    let quads_shown = |running: &mut Running, state: &CombatScreenState| {
        show(running, state);
        running.quads();
        running.quads().len()
    };
    let mut hidden = state.clone();
    hidden.debug_display = None;
    let nothing = quads_shown(&mut running, &hidden);
    let name = quads_shown(&mut running, &state);
    // "Kung Fu Man 56": a quad for each letter.
    assert_eq!(name - nothing, "KungFuMan56".len(), "the player's name and ID");
    let clipboard = state.fight.clipboards.writable(0).unwrap();
    b"Life 1000\nwritten".iter().for_each(|byte| clipboard.push(*byte));
    let written = quads_shown(&mut running, &state);
    assert_eq!(written - name, "Life1000written".len(), "and its clipboard's two lines");
    assert_eq!(quads_shown(&mut running, &hidden), nothing, "hidden, it shows nothing");
}

/// The fight as it shows now, ready to change.
fn shown_fight(running: &Running) -> CombatScreenState {
    match running.game.shown_screen() {
        ShownScreen::Fight { state, .. } => state.clone(),
        _ => panic!("not in a fight"),
    }
}

/// Shows `state` in place of what the game holds.
fn show(running: &mut Running, state: &CombatScreenState) {
    let screen = ShownScreen::Fight {
        resources: running.game.resources().unwrap(),
        fight: running.game.fight().unwrap(),
        state,
    };
    running.presentation.show(&mut running.renderer, &screen).unwrap();
}

#[test]
fn players_and_explods_sort_by_priority_and_on_top_ones_go_over_the_stage() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    running.idle(ROUND_FADE_TICKS);
    let mut state = shown_fight(&running);
    let fight = &mut state.fight;
    for player in fight.players.roots_mut() {
        player.sprite_priority = 0;
    }
    fight.players[0].palette_effect = multiplying(FIRST_SIDE_MULTIPLY);
    fight.players[1].palette_effect = multiplying(SECOND_SIDE_MULTIPLY);
    // On the screen's left, above the players: one under both, one over both, each in the
    // colours of the side it is from. On its right, a fight effect on top.
    let top_left = GameVec2::new(40.0, 40.0);
    let mut over = explod(&running, 0, false, top_left);
    over.sprite_priority = 1;
    let mut under = explod(&running, 1, false, top_left);
    under.sprite_priority = -1;
    let mut on_top = explod(&running, 0, true, GameVec2::new(200.0, 40.0));
    on_top.on_top = true;
    on_top.sprite_priority = -100;
    // Nothing else subtracts, which tells it apart.
    on_top.blending = ExplodBlending::Fixed(Blending::Subtract);
    let fight = &mut state.fight;
    fight.explods.extend([on_top, over, under]);
    show(&mut running, &state);
    let quads = running.quads();
    let place = |color: Color, high: bool| {
        quads
            .iter()
            .position(|quad| quad.color_mod == color && (middle(quad).y < 150.0) == high)
            .unwrap_or_else(|| panic!("a quad coloured {color:?}, high: {high}"))
    };
    let first = place(multiplied(FIRST_SIDE_MULTIPLY), false);
    let second = place(multiplied(SECOND_SIDE_MULTIPLY), false);
    let over = place(multiplied(FIRST_SIDE_MULTIPLY), true);
    let under = place(multiplied(SECOND_SIDE_MULTIPLY), true);
    assert!(under < second, "a lower priority goes under");
    assert!(
        second < first,
        "at equal priorities, the first side goes over the second"
    );
    assert!(first < over, "a higher priority goes over");
    let on_top = quads
        .iter()
        .position(|quad| quad.state.blend == blend_mode(Blending::Subtract))
        .expect("the explod on top shows");
    assert!(on_top > over, "on top goes over what is sorted, whatever its priority");
    assert!(
        quads.iter().all(|quad| quad.color_transform.is_identity()),
        "palette effects that only multiply draw plain"
    );

    // A shake moves the players, not what is on the screen.
    let before = [middle(&quads[first]), middle(&quads[over])];
    state.fight.shake = ScreenShake {
        offset: 4.0,
        ..ScreenShake::default()
    };
    show(&mut running, &state);
    let quads = running.quads();
    let after = [middle(&quads[first]), middle(&quads[over])];
    // A game unit is an output pixel.
    assert_eq!(after[0], before[0] - Vec2::new(0.0, 4.0), "the player moves up");
    assert_eq!(after[1], before[1], "an explod on the screen stays");
}

/// Follows Ikemen-GO: at equal sprite priority an attacker goes over one that isn't attacking, and
/// players over explods, the older explod over the newer. On top, the newer of two explods made
/// with `ontop` goes over the older, and a hit's spark under both.
#[test]
fn sprites_of_equal_priority_go_over_each_other_by_what_they_are_and_when_they_came() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    running.idle(ROUND_FADE_TICKS);
    let mut state = shown_fight(&running);
    for player in state.fight.players.roots_mut() {
        player.sprite_priority = 0;
        player.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Idle);
    }
    state.fight.players[0].palette_effect = multiplying(FIRST_SIDE_MULTIPLY);
    state.fight.players[1].palette_effect = multiplying(SECOND_SIDE_MULTIPLY);
    // Each in a colour nothing else has, to tell it apart.
    let older = [11, 256, 256];
    let newer = [12, 256, 256];
    let older_on_top = [13, 256, 256];
    let newer_on_top = [14, 256, 256];
    let spark = [15, 256, 256];
    let coloured = |multiply: [i32; 3], on_top: bool| {
        let mut explod = explod(&running, 0, false, GameVec2::ZERO);
        explod.space = ExplodSpace::Stage;
        explod.own_palette = true;
        explod.kept_colors = Some(PaletteColors {
            multiply,
            ..PaletteColors::IDENTITY
        });
        explod.on_top = on_top;
        explod
    };
    let mut hit_spark = coloured(spark, true);
    hit_spark.owner = None;
    hit_spark.sprite_priority = i32::MIN;
    state.fight.explods.extend([
        coloured(older, false),
        coloured(older_on_top, true),
        hit_spark,
        coloured(newer, false),
        coloured(newer_on_top, true),
    ]);
    // From the one under all the others to the one over them.
    let mut drawn = |state: &CombatScreenState, expected: &[[i32; 3]], message: &str| {
        show(&mut running, state);
        let quads = running.quads();
        let place = |multiply: &[i32; 3]| {
            let color = multiplied(*multiply);
            let last = quads.iter().rposition(|quad| quad.color_mod == color);
            last.unwrap_or_else(|| panic!("a quad multiplied by {multiply:?}, {message}"))
        };
        assert!(expected.iter().map(place).is_sorted(), "{message}");
    };
    let on_top = [spark, older_on_top, newer_on_top];
    let [first, second] = [FIRST_SIDE_MULTIPLY, SECOND_SIDE_MULTIPLY];
    let expected = [[newer, older, second, first].as_slice(), &on_top].concat();
    drawn(&state, &expected, "both idle");
    state.fight.players[1].cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::Attack);
    let expected = [[newer, older, first, second].as_slice(), &on_top].concat();
    drawn(&state, &expected, "the second attacks");
}

/// Follows Ikemen-GO: an explod casts the shadow its `shadow` gives whatever layer its body is
/// drawn on, and whether it shows its character's sprites or the fight's own.
#[test]
fn explods_on_top_and_of_the_fights_effects_cast_their_shadows() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    running.idle(ROUND_FADE_TICKS);
    let state = shown_fight(&running);
    // A shadow in a colour of its own is drawn as nothing of the sprite, that colour added, and
    // subtracted from what is under it. Nothing else in the fight is drawn so.
    let coloured_shadows = |running: &mut Running| {
        running
            .quads()
            .iter()
            .filter(|quad| quad.color_mod == Color::BLACK && quad.state.blend == blend_mode(Blending::Subtract))
            .count()
    };
    show(&mut running, &state);
    assert_eq!(coloured_shadows(&mut running), 0);
    for on_top in [false, true] {
        for from_fight in [false, true] {
            let mut explod = explod(&running, 0, from_fight, GameVec2::ZERO);
            explod.space = ExplodSpace::Stage;
            explod.on_top = on_top;
            explod.shadow_values = [255, 0, 0];
            // Drawn plain: a body that adds all it is over casts no colour.
            explod.blending = ExplodBlending::Fixed(Blending::None);
            let mut shown = state.clone();
            shown.fight.explods.push(explod);
            show(&mut running, &shown);
            assert_eq!(
                coloured_shadows(&mut running),
                1,
                "on top: {on_top}, of the fight's effects: {from_fight}"
            );
        }
    }
}

#[test]
fn effects_allocate_only_when_more_show_than_before() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    running.idle(ROUND_FADE_TICKS);
    let mut state = shown_fight(&running);
    state.fight.players[0].palette_effect = PaletteEffect {
        add: [40, 0, 0],
        period: 30,
        sine_add: [40, 40, 40],
        ..multiplying(FIRST_SIDE_MULTIPLY)
    };
    let explods = (0..40).map(|index| {
        let mut explod = explod(
            &running,
            index % 2,
            index % 3 == 0,
            GameVec2::new(index as f32 * 8.0, 60.0),
        );
        explod.space = if index % 4 == 0 {
            ExplodSpace::Screen
        } else {
            ExplodSpace::Stage
        };
        explod.on_top = index % 5 == 0;
        explod.sprite_priority = index as i32 % 7 - 3;
        explod.remove_time = 20 + index as i32 * 3;
        explod
    });
    let explods: Vec<_> = explods.collect();
    let fight = running.game.fight().unwrap();
    let data = fight.data();
    let mut input = TickInput::default();
    let mut primitives = Vec::new();
    let mut counted = 0;
    let frames = 240;
    for frame in 0..frames * 2 {
        // Explods come and go, and shakes start, as a fight's do.
        if frame % 40 == 0 {
            state.fight.explods.clear();
            state.fight.explods.extend_from_slice(&explods);
            state.fight.shake = ScreenShake {
                time: 20,
                frequency: 60.0,
                amplitude: 4.0,
                ..ScreenShake::default()
            };
        }
        input = input.next([ButtonSet::EMPTY; 2], false);
        state.tick(data, &fight.briefs, &input, &mut Unheard);
        let screen = ShownScreen::Fight {
            resources: running.game.resources().unwrap(),
            fight,
            state: &state,
        };
        let before = allocations();
        running.presentation.show(&mut running.renderer, &screen).unwrap();
        // The first half fills what grows once: the items of the most effects a frame shows, made
        // the first time it shows them. The second half shows no more, so it makes nothing.
        if frame >= frames {
            counted += allocations() - before;
        }
        running.renderer.render_primitives_into(&mut primitives);
        // What was drawn holds on to the meshes' vertices, which they would copy to change.
        primitives.clear();
    }
    assert_eq!(
        counted, 0,
        "allocations while showing {frames} frames no busier than before"
    );
}

/// KFM's Triple Kung Fu Palm, facing right: down, forward twice, then x.
fn triple_palm() -> Vec<ButtonSet> {
    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    let down_forward = down.with(PlayerButton::Right);
    let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
    let motion = [down, down, down_forward, down_forward, forward, forward];
    let mut held: Vec<_> = motion.iter().chain(&motion).copied().collect();
    held.push(forward.with(PlayerButton::X));
    held.push(ButtonSet::EMPTY);
    held
}

/// What a darkening super pause multiplies the stage and bars by: half of every channel, as
/// Ikemen-GO's default brightness during a super pause.
const DARKENED_STAGE: [i32; 3] = [FULL_CHANNEL / 2; 3];
/// What it multiplies the players it isn't from by: the same half.
const DARKENED_PLAYER: [i32; 3] = [FULL_CHANNEL / 2; 3];
/// Longer than any intro of the stock content, in ticks.
const LONGEST_INTRO: u32 = 1200;
/// Longer than KFM's super takes to show its after-images.
const SUPER_TICKS: u32 = 120;

/// What showing KFM's super found.
#[derive(Default)]
struct SuperShown {
    darkened: bool,
    after_images: bool,
    allocations: usize,
}

/// Where the fight's sounds and rumbles go in these tests, which only look at the picture:
/// nowhere.
struct Unheard;

impl FightRequests for Unheard {
    fn stop_every_sound(&mut self) {}

    fn stop_sound(&mut self, _: &FightSoundStop) {}

    fn sound(&mut self, _: SoundRequest) {}

    fn rumble(&mut self, _: &FightRumble) {}
}

/// Waits for the first side to have control, fills its power and shows its Triple Kung Fu Palm
/// on `state`, checking each frame's colours.
fn show_super(running: &mut Running, state: &mut CombatScreenState, input: &mut TickInput) -> SuperShown {
    let fight = running.game.fight().unwrap();
    let data = fight.data();
    let mut tick = |state: &mut CombatScreenState, held: ButtonSet| {
        *input = input.next([held, ButtonSet::EMPTY], false);
        state.tick(data, &fight.briefs, input, &mut Unheard);
    };
    for _ in 0..LONGEST_INTRO {
        if state.fight.players[0].has_control() {
            break;
        }
        tick(state, ButtonSet::EMPTY);
    }
    assert!(state.fight.players[0].has_control(), "the first side has control");
    state.fight.players[0].cells[cell::POWER] = state.fight.players[0].power_maximum();
    for held in triple_palm() {
        tick(state, held);
    }
    let mut shown = SuperShown::default();
    let mut primitives = Vec::new();
    for _ in 0..SUPER_TICKS {
        tick(state, ButtonSet::EMPTY);
        let screen = ShownScreen::Fight {
            resources: running.game.resources().unwrap(),
            fight,
            state,
        };
        // As a host does each frame: what is left to prepare goes on.
        running.presentation.warm_up(&mut running.renderer).unwrap();
        let before = allocations();
        running.presentation.show(&mut running.renderer, &screen).unwrap();
        shown.allocations += allocations() - before;
        running.renderer.render_primitives_into(&mut primitives);
        let quads = primitives.iter().filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad),
            RenderPrimitive::Mesh(_) => None,
        });
        let colors: Vec<_> = quads.map(|quad| (quad.color_mod, quad.color_transform)).collect();
        // What was drawn holds on to the meshes' vertices, which they would copy to change.
        primitives.clear();
        if state.fight.pauses.darkened_by() == Some(0) {
            shown.darkened = true;
            assert!(
                colors.iter().any(|(color, _)| *color == multiplied(DARKENED_STAGE)),
                "the stage and the bars darken"
            );
            assert!(
                colors.iter().any(|(color, _)| *color == multiplied(DARKENED_PLAYER)),
                "the other player darkens"
            );
        }
        let player = &state.fight.players[0];
        let running = state.fight.after_images.get(player.after_image);
        if running.is_some_and(|after_image| after_image.images(player.sprite_priority).next().is_some()) {
            shown.after_images = true;
            assert!(
                colors.iter().any(|(_, transform)| !transform.is_identity()),
                "after-images show in their colours"
            );
        }
    }
    shown
}

#[test]
fn a_super_pause_darkens_the_rest_and_after_images_show_again_without_allocating() {
    let Some(content) = content() else { return };
    let mut running = Running::new(&content, "data/mugen1/system.def");
    reach_fight(&mut running);
    let mut state = shown_fight(&running);
    let mut input = TickInput::default();
    // The first moves the stage's floor, which makes room once to move it again, and makes the
    // items of the most after-images and sparks the super shows. The second makes nothing.
    show_super(&mut running, &mut state, &mut input);
    let shown = show_super(&mut running, &mut state, &mut input);
    assert!(shown.darkened, "the super pause darkened");
    assert!(shown.after_images, "the super showed after-images");
    assert_eq!(shown.allocations, 0, "allocations while showing the super again");
}

/// Goes from the settled title to the options screen, and lets it fade in.
fn reach_options(running: &mut Running) {
    running.reach_settled_title();
    for _ in 0..12 {
        let ShownScreen::Title { resources, state } = running.game.shown_screen() else {
            panic!("not on the title");
        };
        if resources.motif.title.menu.items[state.selected].kind == mugen_screens::MainMenuOption::Options {
            break;
        }
        running.tap(PlayerButton::Up);
    }
    running.tap(PlayerButton::A);
    for _ in 0..120 {
        running.idle(1);
        if let ShownScreen::Options { state, .. } = running.game.shown_screen() {
            if state.fade().level == mugen_screens::UNFADED_LEVEL {
                return;
            }
        }
    }
    panic!("the options screen never settled");
}

/// The options screen's state, or a panic.
fn options_state(running: &Running) -> mugen_screens::OptionsScreenState {
    match running.game.shown_screen() {
        ShownScreen::Options { state, .. } => state.clone(),
        _ => panic!("not on the options screen"),
    }
}

/// Runs a frame of the game, and gives how many allocations showing it took.
fn allocations_showing(running: &mut Running, held: ButtonSet) -> usize {
    running.answer_requests();
    let input = FrameInput {
        held: [held, ButtonSet::EMPTY],
        ..FrameInput::NONE
    };
    running.game.update(TICK, input).unwrap();
    let before = allocations();
    running
        .presentation
        .show(&mut running.renderer, &running.game.shown_screen())
        .unwrap();
    allocations() - before
}

/// The options box's panel, the dialog's dark blue at 0.8 opacity, and the solid grey of its
/// frame's lines.
const OPTIONS_PANEL: Color = Color::rgba(16.0 / 255.0, 16.0 / 255.0, 48.0 / 255.0, 0.8);
const OPTIONS_FRAME: Color = Color::rgb(160.0 / 255.0, 160.0 / 255.0, 160.0 / 255.0);

/// How many quads the options screen draws of its panel and of its frame, each with the
/// blending that lays a colour over the picture.
fn options_box(running: &mut Running) -> [usize; 2] {
    let quads = running.quads();
    [OPTIONS_PANEL, OPTIONS_FRAME].map(|color| {
        quads
            .iter()
            .filter(|quad| quad.color_mod == color && quad.state.blend == blend_mode(Blending::None))
            .count()
    })
}

#[test]
fn the_options_screen_draws_its_framed_panel_and_glowing_bar_on_the_stock_motifs() {
    let Some(content) = content() else { return };
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        reach_options(&mut running);
        assert_eq!(
            options_box(&mut running),
            [1, 4],
            "{motif}: the panel and its frame's four lines"
        );
        let bar = |running: &mut Running| {
            running
                .quads()
                .into_iter()
                .find(|quad| quad.state.blend == blend_mode(Blending::ADD))
                .unwrap_or_else(|| panic!("{motif}: the cursor bar"))
        };
        let first = bar(&mut running);
        running.tap(PlayerButton::Down);
        let second = bar(&mut running);
        assert!(
            second.positions[0].y > first.positions[0].y,
            "{motif}: it follows the cursor"
        );
        assert_eq!(options_state(&running).cursor(0), 1);
        // The team page, reached by its row, has a box of its own. Both pages' rows fit
        // Ikemen-GO's 150-unit column in the stock font, so both boxes are that wide.
        // The widest of its frame's lines.
        let panel_width = |running: &mut Running| {
            running
                .quads()
                .iter()
                .filter(|quad| quad.color_mod == OPTIONS_FRAME)
                .map(|quad| {
                    let left = quad.positions.iter().map(|corner| corner.x).fold(f32::MAX, f32::min);
                    let right = quad.positions.iter().map(|corner| corner.x).fold(f32::MIN, f32::max);
                    right - left
                })
                .fold(0.0, f32::max)
        };
        let main_width = panel_width(&mut running);
        let row = |running: &Running| options_state(running).row(0);
        while row(&running) != mugen_screens::OptionRow::TeamConfig {
            running.tap(PlayerButton::Down);
        }
        running.tap(PlayerButton::A);
        assert_eq!(
            options_state(&running).page(),
            mugen_screens::OptionsPage::Team,
            "{motif}"
        );
        let team_width = panel_width(&mut running);
        assert_eq!(team_width, main_width, "{motif}: both at Ikemen-GO's width");
    }
}

#[test]
fn the_options_screen_idles_and_moves_its_cursor_without_allocating() {
    let Some(content) = content() else { return };
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        reach_options(&mut running);
        // A first round of every row, and its dialog, shows each once.
        let rows = options_state(&running).rows().count();
        let round = |running: &mut Running| {
            let mut counted = 0;
            for _ in 0..rows {
                counted += allocations_showing(running, ButtonSet::EMPTY.with(PlayerButton::Down));
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            for _ in 0..60 {
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            counted
        };
        round(&mut running);
        assert_eq!(options_state(&running).cursor(0), 0, "{motif}: round to the first row");
        assert_eq!(round(&mut running), 0, "{motif}: allocations while idling and moving");
    }
}

/// A frame holding F1 to F4, then one holding nothing.
fn tap_function_key(running: &mut Running, key: mugen_input::FunctionKey) {
    let input = FrameInput {
        function_keys_held: mugen_input::FunctionKeySet::EMPTY.with(key),
        ..FrameInput::NONE
    };
    running.frame(TICK, input);
    running.idle(1);
}

/// A frame in which `source` is newly pressed, then one with nothing.
fn press_source(running: &mut Running, source: mugen_input::InputSource) {
    let input = FrameInput {
        first_pressed: Some(source),
        ..FrameInput::NONE
    };
    running.frame(TICK, input);
    running.idle(1);
}

/// The quads added to what is behind: the cursor bars, top to bottom.
fn added_bars(running: &mut Running) -> Vec<RenderQuad> {
    let mut bars: Vec<_> = running
        .quads()
        .into_iter()
        .filter(|quad| quad.state.blend == blend_mode(Blending::ADD))
        .collect();
    bars.sort_by(|first, second| first.positions[0].y.total_cmp(&second.positions[0].y));
    bars
}

#[test]
fn the_input_page_and_key_config_draw_both_players_columns_on_the_stock_motifs() {
    use mugen_input::{FunctionKey, InputSource, KeyCode};
    let Some(content) = content() else { return };
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        reach_options(&mut running);
        let main = drawn(&mut running);
        tap_function_key(&mut running, FunctionKey::F1);
        assert_eq!(options_state(&running).page(), mugen_screens::OptionsPage::Input);
        assert_ne!(drawn(&mut running), main, "{motif}");
        let bars = added_bars(&mut running);
        assert_eq!(bars.len(), 2, "{motif}: a bar for each player's cursor");
        assert!(bars[0].positions[0].x < bars[1].positions[0].x, "{motif}: side by side");
        // Player 2's own cursor moves only their bar.
        let second = FrameInput {
            held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Down)],
            ..FrameInput::NONE
        };
        running.frame(TICK, second);
        running.idle(1);
        let moved = added_bars(&mut running);
        assert_eq!(moved[0].positions, bars[0].positions, "{motif}");
        assert!(moved[1].positions[0].y > bars[1].positions[0].y, "{motif}");

        // KEY CONFIG in its own box, then asking for player 1's keys: the cursor's bar and the
        // entry's.
        let input_page = drawn(&mut running);
        tap_function_key(&mut running, FunctionKey::F1);
        assert!(options_state(&running).key_config().is_some(), "{motif}");
        assert_ne!(drawn(&mut running), input_page, "{motif}");
        assert_eq!(options_box(&mut running), [1, 4], "{motif}: one panel and its frame");
        assert_eq!(added_bars(&mut running).len(), 1, "{motif}: the cursor's bar");
        tap_function_key(&mut running, FunctionKey::F1);
        let asking = added_bars(&mut running);
        assert_eq!(asking.len(), 2, "{motif}: the cursor's and the entry's");
        press_source(&mut running, InputSource::Key(KeyCode::KeyQ));
        let next = added_bars(&mut running);
        assert!(
            next[1].positions[0].y > asking[1].positions[0].y,
            "{motif}: the entry's bar goes down to the next entry"
        );
        let keys = |running: &Running| running.game.state().settings.controls[0].keys;
        assert_eq!(keys(&running).input(PlayerButton::Up), Some(KeyCode::KeyQ));

        // Esc puts it back. Up's own row, one down, then asks for Up alone, with the one bar.
        let exit = FrameInput {
            exit_held: true,
            ..FrameInput::NONE
        };
        running.frame(TICK, exit);
        running.idle(1);
        running.tap(PlayerButton::Down);
        let on_up = added_bars(&mut running);
        running.tap(PlayerButton::A);
        let asking_alone = added_bars(&mut running);
        assert_eq!((on_up.len(), asking_alone.len()), (1, 1), "{motif}: one bar a row");
        assert_eq!(on_up[0].positions, asking[1].positions, "{motif}: on Up");
        assert_eq!(asking_alone[0].positions, on_up[0].positions, "{motif}");
        assert_eq!(asking_alone[0].color_mod.g, 0.0, "{motif}: red while it asks");
        press_source(&mut running, InputSource::Key(KeyCode::KeyM));
        assert_eq!(keys(&running).input(PlayerButton::Up), Some(KeyCode::KeyM));
        assert!(!options_state(&running).is_capturing(), "{motif}: one key ends it");
        running.tap(PlayerButton::A);

        // Esc ends the asking, Esc again leaves to the input page.
        for _ in 0..2 {
            running.frame(TICK, exit);
            running.idle(1);
        }
        assert_eq!(options_state(&running).key_config(), None, "{motif}");
        assert_eq!(
            added_bars(&mut running).len(),
            2,
            "{motif}: the input page's bars again"
        );
    }
}

#[test]
fn the_input_page_and_key_config_idle_move_and_ask_without_allocating() {
    use mugen_input::FunctionKey;
    let Some(content) = content() else { return };
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        reach_options(&mut running);
        tap_function_key(&mut running, FunctionKey::F1);
        let rows = options_state(&running).rows().count();
        // A round of every row of the input page, both values switched off and on, then
        // KEY CONFIG's rows and a capture's prompt: the first shows each once.
        let round = |running: &mut Running| {
            let mut counted = 0;
            for _ in 0..rows {
                counted += allocations_showing(running, ButtonSet::EMPTY.with(PlayerButton::Down));
                counted += allocations_showing(running, ButtonSet::EMPTY);
                for button in [PlayerButton::Left, PlayerButton::Right] {
                    counted += allocations_showing(running, ButtonSet::EMPTY.with(button));
                    counted += allocations_showing(running, ButtonSet::EMPTY);
                }
            }
            for _ in 0..60 {
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            // Choose Key Config, go round its rows, ask, and wait.
            counted += allocations_showing(running, ButtonSet::EMPTY.with(PlayerButton::A));
            counted += allocations_showing(running, ButtonSet::EMPTY);
            for _ in mugen_screens::KeyConfigItem::column(0) {
                counted += allocations_showing(running, ButtonSet::EMPTY.with(PlayerButton::Down));
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            counted += allocations_showing(running, ButtonSet::EMPTY.with(PlayerButton::A));
            // A second of asking: what it asks never changes, so it shows from the first tick.
            for _ in 0..60 {
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            // Esc ends the capture, Esc again leaves.
            let exit = FrameInput {
                exit_held: true,
                ..FrameInput::NONE
            };
            for _ in 0..2 {
                running.answer_requests();
                running.game.update(TICK, exit).unwrap();
                counted += allocations_showing(running, ButtonSet::EMPTY);
            }
            counted
        };
        round(&mut running);
        let state = options_state(&running);
        assert_eq!(state.key_config(), None, "{motif}");
        assert_eq!(state.cursor(0), 0, "{motif}: round to the first row");
        assert_eq!(
            round(&mut running),
            0,
            "{motif}: allocations while idling, moving and asking"
        );
    }
}

/// Each colour the frame draws in, but the cursor bars', whose glow changes from tick to tick.
fn drawn_colours(running: &mut Running) -> Vec<Color> {
    let mut colours: Vec<Color> = Vec::new();
    for quad in running.quads() {
        let is_bar = quad.state.blend == blend_mode(Blending::ADD);
        if !is_bar && !colours.contains(&quad.color_mod) {
            colours.push(quad.color_mod);
        }
    }
    colours
}

/// Both players tap `button` on the input page, player 1 first.
fn both_tap(running: &mut Running, button: PlayerButton) {
    running.tap(button);
    let second = FrameInput {
        held: [ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)],
        ..FrameInput::NONE
    };
    running.frame(TICK, second);
    running.idle(1);
}

/// On a host that remaps controls, both Joystick rows show dimmed, label and value, and left and
/// right change nothing; elsewhere they don't.
#[test]
fn a_host_that_remaps_controls_draws_the_joystick_rows_dimmed() {
    use mugen_input::FunctionKey;
    let Some(content) = content() else { return };
    let exit = FrameInput {
        exit_held: true,
        ..FrameInput::NONE
    };
    for motif in ["data/mugen1/system.def", "data/system.def"] {
        let mut running = Running::new(&content, motif);
        let open_input_page_on_joystick = |running: &mut Running| {
            reach_options(running);
            tap_function_key(running, FunctionKey::F1);
            both_tap(running, PlayerButton::Down);
            let state = options_state(running);
            assert_eq!([state.cursor(0), state.cursor(1)], [1, 1], "{motif}: on Joystick");
        };

        running.game.set_host_remaps_controls(true);
        open_input_page_on_joystick(&mut running);
        let fixed_colours = drawn_colours(&mut running);
        let fixed_quads = running.quads();
        let settings = running.game.state().settings.clone();
        both_tap(&mut running, PlayerButton::Left);
        both_tap(&mut running, PlayerButton::Right);
        assert_eq!(
            running.game.state().settings,
            settings,
            "{motif}: left and right change nothing"
        );
        assert_eq!(drawn_colours(&mut running), fixed_colours, "{motif}");
        tap_function_key(&mut running, FunctionKey::F2);
        assert_eq!(
            options_state(&running).key_config(),
            None,
            "{motif}: Joystick Config doesn't open where the host remaps controls"
        );
        for _ in 0..2 {
            running.frame(TICK, exit);
            running.idle(1);
        }

        running.game.set_host_remaps_controls(false);
        open_input_page_on_joystick(&mut running);
        let normal_colours = drawn_colours(&mut running);
        let dimmed: Vec<Color> = fixed_colours
            .iter()
            .copied()
            .filter(|colour| !normal_colours.contains(colour))
            .collect();
        assert_eq!(dimmed.len(), 1, "{motif}: one colour only the fixed rows draw in");
        let fixed_dimmed = fixed_quads.iter().filter(|quad| quad.color_mod == dimmed[0]).count();
        // In each column, Joystick's label and its Enabled, and Joystick Config's label: one quad
        // a letter.
        let letters = |text: &str| text.chars().filter(|letter| !letter.is_whitespace()).count();
        let joystick = mugen_screens::OptionSetting::Joystick;
        let enabled = mugen_screens::FIXED_JOYSTICK.to_string();
        let rows = letters(mugen_screens::OptionRow::Setting(joystick).label())
            + letters(&enabled)
            + letters(mugen_screens::OptionRow::JoystickConfig.label());
        assert_eq!(
            fixed_dimmed,
            2 * rows,
            "{motif}: the Joystick rows and Joystick Config are dimmed"
        );
        tap_function_key(&mut running, FunctionKey::F2);
        assert_eq!(
            options_state(&running).key_config().map(|key_config| key_config.device),
            Some(mugen_screens::KeyConfigDevice::Joystick),
            "{motif}: elsewhere it opens"
        );
    }
}

#[test]
fn in_every_render_mode_screens_without_a_clear_colour_clear_to_black_like_fights() {
    let Some(content) = content() else { return };
    // The stock motif's title writes `bgclearcolor = 0,0,0`; its select, versus and victory
    // backgrounds write none. Whatever `RenderMode` says, every frame is cleared, so they show
    // black where nothing draws. Follows Ikemen-GO.
    for render_mode in ["OpenGL", "System"] {
        screens_without_a_clear_colour_clear_to_black(&content, render_mode);
    }
}

fn screens_without_a_clear_colour_clear_to_black(content: &Path, render_mode: &str) {
    let mut running = Running::with_render_mode(content, "data/mugen1/system.def", render_mode);
    running.reach_settled_title();
    assert_eq!(
        running.renderer.clear_mode(),
        ClearMode::Always,
        "{render_mode}: the title clears"
    );
    let mut select_modes = Vec::new();
    let held = ButtonSet::EMPTY.with(PlayerButton::A);
    let choose = FrameInput {
        held: [held, held],
        exit_held: false,
        ..FrameInput::NONE
    };
    // Versus, as `reach_fight` picks.
    for _ in 0..12 {
        if matches!(running.menu().selected, 1) {
            break;
        }
        running.tap(PlayerButton::Down);
    }
    running.tap(PlayerButton::A);
    for _ in 0..3000 {
        running.idle(1);
        match running.game.shown_screen() {
            ShownScreen::Select { .. } => {
                let shown = (running.renderer.clear_mode(), running.renderer.clear_color());
                if select_modes.last() != Some(&shown) {
                    select_modes.push(shown);
                }
                assert_eq!(
                    running.renderer.frame_image(),
                    FrameImage::WhenNeeded,
                    "{render_mode}: nothing is kept"
                );
                running.frame(TICK, choose);
            }
            ShownScreen::Fight { .. } => break,
            _ => {}
        }
    }
    assert_eq!(
        select_modes,
        [(ClearMode::Always, Color::BLACK)],
        "{render_mode}: select clears to black every frame"
    );
    assert!(matches!(running.game.shown_screen(), ShownScreen::Fight { .. }));
    running.idle(1);
    assert_eq!(
        running.renderer.clear_mode(),
        ClearMode::Always,
        "{render_mode}: a fight clears"
    );
    assert_eq!(running.renderer.frame_image(), FrameImage::WhenNeeded);
}

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
/// How many palettes a palette page has, and how many colours each: its texture is square.
const PALETTE_COLORS: usize = 256;

/// The texels of `region` in a texture `width` texels wide, `bytes` each.
fn texels(pixels: &[u8], width: u32, bytes: usize, region: SpriteRegionRect) -> Vec<u8> {
    let columns = region.x as usize * bytes..(region.x + region.width) as usize * bytes;
    pixels
        .chunks_exact(width as usize * bytes)
        .skip(region.y as usize)
        .take(region.height as usize)
        .flat_map(|row| &row[columns.clone()])
        .copied()
        .collect()
}

/// What a primitive samples from `region` of `texture`: its texels, with the palette they are
/// drawn through. Not where they are, as the same picture can be anywhere in an atlas.
fn sampled(texture: &RenderTexture, region: SpriteRegionRect) -> Vec<u8> {
    match texture {
        RenderTexture::Image { snapshot, .. } => texels(&snapshot.pixels.read(), snapshot.width, RGBA_BYTES, region),
        RenderTexture::Indexed {
            indices,
            palette,
            palette_row,
        } => {
            let palette_bytes = PALETTE_COLORS * RGBA_BYTES;
            let row = *palette_row as usize * palette_bytes;
            let mut sampled = texels(&indices.indices.read(), indices.width, 1, region);
            sampled.extend_from_slice(&palette.pixels[row..row + palette_bytes]);
            sampled
        }
        RenderTexture::BitmapFontPage { page, .. } => {
            let bytes = page.pixels.len() / (page.width * page.height) as usize;
            texels(&page.pixels, page.width, bytes, region)
        }
        RenderTexture::GlyphAtlas { .. } => Vec::new(),
    }
}

/// The texels a mesh's texture coordinates span.
fn mesh_region(mesh: &RenderMesh) -> SpriteRegionRect {
    let (width, height) = match &mesh.texture {
        RenderTexture::Image { snapshot, .. } => (snapshot.width, snapshot.height),
        RenderTexture::Indexed { indices, .. } => (indices.width, indices.height),
        RenderTexture::BitmapFontPage { page, .. } => (page.width, page.height),
        RenderTexture::GlyphAtlas { .. } => (1, 1),
    };
    let texel = |at: f32, side: u32| (at * side as f32).round() as u32;
    SpriteRegionRect {
        x: texel(mesh.uv_rect.x, width),
        y: texel(mesh.uv_rect.y, height),
        width: texel(mesh.uv_rect.width, width),
        height: texel(mesh.uv_rect.height, height),
    }
}

/// A number for everything the frame shows: what is drawn, in order, where, how, and its texels.
fn drawing(running: &mut Running) -> u64 {
    let mut primitives = Vec::new();
    running.renderer.render_primitives_into(&mut primitives);
    let mut hasher = std::hash::DefaultHasher::new();
    for primitive in &primitives {
        match primitive {
            RenderPrimitive::Quad(quad) => {
                format!(
                    "{:?} {:?} {:?} {:?}",
                    quad.positions, quad.color_mod, quad.color_transform, quad.state
                )
                .hash(&mut hasher);
                sampled(&quad.texture, quad.source_rect).hash(&mut hasher);
            }
            RenderPrimitive::Mesh(mesh) => {
                format!(
                    "{:?} {:?} {:?} {:?} {:?} {:?}",
                    mesh.geometry.vertices(),
                    mesh.geometry.indices(),
                    mesh.transform,
                    mesh.color_mod,
                    mesh.color_transform,
                    mesh.state
                )
                .hash(&mut hasher);
                sampled(&mesh.texture, mesh_region(mesh)).hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

/// What `count` ticks from now draw, [`TICKS_BETWEEN_DRAWINGS`] apart.
fn drawings(running: &mut Running, count: usize) -> Vec<u64> {
    (0..count)
        .map(|_| {
            running.idle(TICKS_BETWEEN_DRAWINGS);
            drawing(running)
        })
        .collect()
}

/// Few enough that no picture of an animation that shows for a few ticks is missed for long.
const TICKS_BETWEEN_DRAWINGS: u32 = 7;

#[test]
fn a_device_with_no_memory_to_spare_draws_what_one_with_plenty_does() {
    /// Long enough for the title's background and for a round to be announced and start.
    const TITLE_DRAWINGS: usize = 20;
    const FIGHT_DRAWINGS: usize = 40;
    let Some(content) = content() else { return };
    let motif = "data/mugen1/system.def";
    let [plenty, none] = [MemoryBudget::DEFAULT, MemoryBudget::for_available(0)].map(|budget| {
        let mut running = Running::with_budget(&content, motif, budget);
        running.reach_settled_title();
        let title = drawings(&mut running, TITLE_DRAWINGS);
        reach_fight(&mut running);
        let fight = drawings(&mut running, FIGHT_DRAWINGS);
        let held = running.presentation.held_memory(&running.renderer).shown_screen;
        (title, fight, held)
    });
    let differs = |plenty: &[u64], none: &[u64]| plenty.iter().zip(none).position(|(plenty, none)| plenty != none);
    assert_eq!(differs(&plenty.0, &none.0), None, "a tick of the title");
    assert_eq!(differs(&plenty.1, &none.1), None, "a tick of the fight");
    assert!(none.2 < plenty.2, "what isn't drawn is let go of");
}
