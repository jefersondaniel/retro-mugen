//! [`RetroMugen`], the engine's [`Game`]: once per display frame it moves
//! finished files, input and time into [`RetroMugenGame`], turns the game's events
//! into engine calls, and draws the screen the game shows.
//!
//! Each step lives with the adapter that does it: files in
//! `retro_mugen_engine_host::files`, input in `…::input`, sound in `…::audio`
//! and drawing in `…::views`. Event handling is in `events.rs`.

use std::sync::OnceLock;

use engine::prelude::*;
use engine::HostEffect;
use mugen_config::{DEFAULT_GAME_SIZE, DEFAULT_SAMPLE_RATE};
use retro_mugen_engine_host::audio::AudioPlayer;
use retro_mugen_engine_host::available_memory::available_memory;
use retro_mugen_engine_host::files::FileFetcher;
use retro_mugen_engine_host::input::{input_config, InputReader};
use retro_mugen_engine_host::move_catalogs::{MoveCatalogCourier, MoveCatalogWorker, WorkersWanted, WORKER_COUNT};
use retro_mugen_engine_host::play_logs::{keeps_play_logs, PlayLogShelf};
use retro_mugen_engine_host::saved_settings::SaveFollower;
use retro_mugen_engine_host::views::{BeforeGame, Presentation};
use retro_mugen_game::{GameEvent, MemoryBudget, RetroMugenGame};

use crate::deferred_preparations::DeferredPreparation;
use crate::frame_rate_meter::FrameRateMeter;
use crate::held_memory_report::{HeldBesideImages, HeldMemoryReport};
use crate::host_prompts::{HostPrompts, HostReadings};
use crate::online_carrier::OnlineCarrier;
use crate::screen_making_report::ScreenMakingReport;

/// The program: the game and the adapters that connect it to the engine.
pub struct RetroMugen {
    /// Boxed, as is the presentation: see [`MOST_BYTES_BY_VALUE`].
    pub(crate) game: Box<RetroMugenGame>,
    pub(crate) files: FileFetcher,
    pub(crate) presentation: Box<Presentation>,
    pub(crate) audio: AudioPlayer,
    pub(crate) input: InputReader,
    /// Takes what a fight needs worked out of its characters, their move catalogs and their
    /// rehearsals, to background workers while the fight loads.
    pub(crate) move_catalogs: MoveCatalogCourier,
    /// The last Save, until storage has written it.
    pub(crate) save_follower: SaveFollower,
    /// Where the logs of the matches played are kept, on a host that keeps them.
    pub(crate) play_logs: PlayLogShelf,
    /// Screens to make again once the face their texts wait for is here.
    pub(crate) deferred: Vec<DeferredPreparation>,
    /// The sounds and rumbles of a fight's first tick, until the fight is drawn.
    held_sounds: Vec<GameEvent>,
    /// Carries online play's transport desk to the network.
    pub(crate) online: OnlineCarrier,
    /// The prompts that tell what a phone's or a tablet's browser needs: a tap to start the
    /// sound, and a controller.
    pub(crate) host_prompts: HostPrompts,
    /// Tells what the game holds against its memory budget.
    held_memory: HeldMemoryReport,
    /// Tells how long each menu screen took to make.
    screen_making: ScreenMakingReport,
    /// How many frames were drawn in the last second, when the options' Show FPS is on.
    frame_rate: FrameRateMeter,
    /// Logs what an online fight measures.
    #[cfg(feature = "netplay")]
    pub(crate) online_report: crate::online_report::OnlineReport,
    /// What the statistics line along the bottom of an online fight shows, when it is on.
    #[cfg(feature = "netplay")]
    pub(crate) online_statistics: crate::online_statistics_meter::OnlineStatisticsMeter,
    #[cfg(feature = "measurement-window")]
    pub(crate) measurement_window: crate::measurement_window::MeasurementWindow,
}

/// The most the program itself may take. The engine hands it on by value several times while it
/// starts, each a copy on the main thread's stack: at 128 KiB those copies took nearly 1 MiB,
/// all the stack some systems give, and the program ended before its first frame. What is large
/// goes in a box.
const MOST_BYTES_BY_VALUE: usize = 8 * 1024;
const _: () = assert!(size_of::<RetroMugen>() <= MOST_BYTES_BY_VALUE);

/// The window size before `mugen.cfg` is read, the default game size. The
/// real size is set once the configuration has loaded.
const STARTUP_SIZE: UVec2 = uvec2(DEFAULT_GAME_SIZE.width, DEFAULT_GAME_SIZE.height);

/// The WebAssembly memory the web program reserves when it starts, in MiB, so that loading
/// doesn't grow it in hundreds of small steps: where a browser can't grow it in place (32-bit
/// devices), each step copies the whole memory, and once it was past 30 MiB those frames took
/// 100 to 450 ms on a Cortex-A7 device with a Mali-450. Measured in Chrome with the stock
/// content, the title, its attract fight and a Watch fight reach 61 MiB (60.6 on a desktop, 61.4
/// on that device); this leaves a third more for longer sessions. Larger content grows past it
/// in a few large steps (a 129-character game reached 107 MiB on its menus). Memory the game
/// doesn't touch costs address space, not RAM. Native builds ignore it.
const WEB_HEAP_MEBIBYTES: u32 = 96;

/// The mix runs at `mugen.cfg`'s default rate, so music at that rate, nearly all of it, plays
/// with no conversion. Converting 44.1 kHz music to 48 kHz dulled its treble. The engine
/// falls back to the rate the device prefers when it can't play this one. The rate is chosen
/// before `mugen.cfg` is read, so a game's own `SampleRate` isn't followed.
const MIX_FORMAT: AudioConfig = AudioConfig {
    sample_rate: DEFAULT_SAMPLE_RATE,
    channels: STEREO_CHANNELS,
};

/// Left and right: the mix is always stereo.
const STEREO_CHANNELS: u16 = 2;

/// The game's memory budget: planned from `heap`, which is what the engine says a program can
/// allocate where that is fixed, or else from what the device has free, where the system says. It
/// is the default elsewhere. The system is asked once: a game RetroArch starts over is made while
/// the one before still holds its memory.
fn memory_budget(heap: Option<u64>) -> MemoryBudget {
    static AVAILABLE_BEFORE_THE_FIRST_GAME: OnceLock<Option<u64>> = OnceLock::new();
    let Some(available) = *AVAILABLE_BEFORE_THE_FIRST_GAME.get_or_init(|| heap.or_else(available_memory)) else {
        return MemoryBudget::DEFAULT;
    };
    let budget = MemoryBudget::for_available(available);
    engine::log::info!(
        "the device has {} MiB of memory free: the game plans to use {} MiB, and {} MiB for the images of the \
         screen showing",
        available / BYTES_PER_MEBIBYTE,
        budget.total() / BYTES_PER_MEBIBYTE,
        budget.showing_screen() / BYTES_PER_MEBIBYTE
    );
    budget
}

const BYTES_PER_MEBIBYTE: u64 = 1024 * 1024;

impl Game for RetroMugen {
    fn config() -> GameConfig {
        GameConfig {
            title: "retro-mugen",
            icon: Some(WindowIcon::png(include_bytes!("../icons/window.png"))),
            internal_resolution: STARTUP_SIZE,
            projection: Projection::Letterbox,
            // Always offscreen, with no more pixels than the screen shows.
            render_resolution: RenderResolution::LogicalCapped,
            present_filter: PresentFilter::Linear,
            input: input_config(),
            audio: MIX_FORMAT,
            // Where the saved settings are kept. It must never change: a new id starts with
            // empty storage, losing what every player saved. It names no project on purpose, as
            // the project's name may change.
            storage_id: StorageId::new("mugen-engine"),
            // A phone's browser enters fullscreen at a tap, and a TV's at a press of the remote,
            // as the Android app always is; a desktop's stays windowed.
            fullscreen: FullscreenPolicy::WHEN_ASKED.on_touchscreens().on_televisions(),
            web_heap: WebHeap::reserve_mebibytes(WEB_HEAP_MEBIBYTES),
            ..GameConfig::default()
        }
    }

    fn workers(registry: &mut WorkerRegistry) {
        registry.add::<MoveCatalogWorker>();
    }

    fn new(context: &mut FrameContext<'_>) -> anyhow::Result<Self> {
        context.renderer.set_clear_color(Color::BLACK);
        // The clock is read for the game here and nowhere else: from now on, what happens
        // depends only on input. (A match's log is dated when the host keeps it, which the
        // game never sees.)
        let mut game = Box::new(RetroMugenGame::new(context.time.unix_time().as_nanos() as i32));
        game.play_log.set_recording(keeps_play_logs());
        // One budget, which the game checks a fight against and the views keep their images in.
        let budget = memory_budget(context.available_heap_bytes);
        game.set_memory_budget(budget);
        let online = OnlineCarrier::new(&mut game);
        Ok(Self {
            game,
            files: FileFetcher::default(),
            presentation: Box::new(Presentation::with_budget(budget)),
            audio: AudioPlayer::new(context.audio)?,
            input: InputReader::new(context.input_bindings)?,
            // The game is never run with workers on its own thread: a host that has no others
            // is told of as not supported, and starts no fight.
            move_catalogs: MoveCatalogCourier::new(WorkersWanted::InTheBackground, WORKER_COUNT),
            save_follower: SaveFollower::default(),
            play_logs: PlayLogShelf::default(),
            deferred: Vec::new(),
            held_sounds: Vec::new(),
            online,
            host_prompts: HostPrompts::new(),
            held_memory: HeldMemoryReport::default(),
            screen_making: ScreenMakingReport::new(),
            frame_rate: FrameRateMeter::new(),
            #[cfg(feature = "netplay")]
            online_report: crate::online_report::OnlineReport::new(),
            #[cfg(feature = "netplay")]
            online_statistics: crate::online_statistics_meter::OnlineStatisticsMeter::new(),
            #[cfg(feature = "measurement-window")]
            measurement_window: Default::default(),
        })
    }

    fn frame(&mut self, context: &mut FrameContext<'_>) -> anyhow::Result<()> {
        let started = self.screen_making.now();
        let at_start = self.presentation.screen_being_made();
        let result = self.frame_steps(context);
        let at_end = self.presentation.screen_being_made();
        let made = self.presentation.take_made_screen();
        self.screen_making.frame_ended(started, at_start, at_end, made);
        result
    }
}

impl RetroMugen {
    /// One frame. The game runs only on a screen that has been drawn: a menu screen it has just
    /// changed to is made first, a share a frame, while it waits, then drawn once before the game
    /// runs on it (`Presentation::before_game`).
    fn frame_steps(&mut self, context: &mut FrameContext<'_>) -> anyhow::Result<()> {
        // A key pressed on a frame that waits below is still seen: only its first frame says so.
        // Read only while a prompt could still want it, on a phone or a tablet.
        if self.host_prompts.listens_for_keys() {
            self.host_prompts
                .notice_key_press(context.input.keyboard().pressed_keys().next().is_some());
        }
        self.files.update(&mut self.game.files, context.assets)?;
        self.move_catalogs.update(&mut self.game.move_catalogs, context.workers);
        // Before anything that may hold the game this frame: the network is carried every frame.
        // What the update writes is sent after it, below.
        self.online.carry(&mut self.game, context.time);
        if let Some(failure) = self.presentation.update_fonts(context.assets)? {
            context.host_effects.push(HostEffect::ReportError(failure));
        }
        // While a face a screen's texts need is fetched, the game waits, so those texts are laid
        // out once, with the fonts they keep. What every waiting frame shows, the last frame or
        // black once what it showed is gone, is the presentation's to say (`Presentation::hold`).
        if self.presentation.fonts_waiting() {
            self.presentation.hold(context.renderer);
            return Ok(());
        }
        self.prepare_deferred(context)?;
        // While prepared images upload, the game waits, so a screen's first
        // frames don't pay for uploads.
        // Nothing changes, so a screen that isn't cleared isn't drawn over again.
        if self.presentation.warm_up(context.renderer)? {
            self.presentation.hold(context.renderer);
            return Ok(());
        }
        let before_game = self
            .presentation
            .before_game(context.renderer, &self.game.shown_screen())?;
        match before_game {
            // What was on screen stays, and the game takes no input, while its screen is made.
            BeforeGame::Wait => {
                self.online.send(&mut self.game, context.time);
                return Ok(());
            }
            // Drawn below without a tick, its music starting with it.
            BeforeGame::ShowFirst => {
                self.play_held_sounds(context)?;
                self.audio.update(context.audio)?;
            }
            BeforeGame::Run => {
                let game_started = self.screen_making.now();
                self.run_game(context)?;
                self.screen_making.game_updated(game_started);
                // What the update wrote leaves now, not a frame later at the next carry.
                self.online.send(&mut self.game, context.time);
                // A screen's music starts when it shows: not while the game waits for it.
                if !self.presentation.screen_waits(&self.game.shown_screen()) {
                    self.audio.update(context.audio)?;
                }
                if self.presentation.fonts_waiting() {
                    self.presentation.hold(context.renderer);
                    return Ok(());
                }
                // The game may just have prepared images: upload them first.
                if self.presentation.warm_up(context.renderer)? {
                    self.presentation.hold(context.renderer);
                    return Ok(());
                }
            }
        }
        let shown = self.game.shown_screen();
        #[cfg(feature = "measurement-window")]
        self.measurement_window
            .update(context, &shown, self.game.ticks_in_last_update());
        // `mugen.cfg` may let the device sleep everywhere. The engine does nothing when this
        // repeats what it was last told.
        let configured_to_keep_screen_on = self
            .game
            .resources()
            .is_some_and(|resources| resources.config.keeps_screen_on);
        context.host_effects.push(HostEffect::SetKeepScreenOn(
            configured_to_keep_screen_on && shown.keeps_screen_on(),
        ));
        self.audio.set_music_paused(context.audio, shown.pauses_music())?;
        // Before the screens: an opaque prompt on the screen has them start from black.
        let (audio, input) = (&*context.audio, context.input);
        let host_prompt = self.host_prompts.wanted(|| HostReadings {
            sound_unlocked: audio.is_unlocked(),
            controller_connected: input.controllers().connected().next().is_some(),
        });
        self.presentation
            .show_host_prompt(context.renderer, self.game.resources(), host_prompt)?;
        self.presentation.show(context.renderer, &shown)?;
        self.presentation
            .make_fight_ahead(context.renderer, self.game.resources(), self.game.fight())?;
        if self.held_memory.is_due(&shown) {
            let images = self.presentation.held_memory(context.renderer);
            let beside = HeldBesideImages {
                cached_files: self.game.files.held_bytes() as u64,
                mapped_files: self.game.files.mapped_bytes() as u64,
                decoded_sounds: self.audio.decoded_bytes(),
            };
            self.held_memory.tell(self.presentation.budget(), images, beside);
        }
        self.presentation
            .show_screen_pause(context.renderer, self.game.resources(), self.game.screen_paused())?;
        self.presentation
            .show_online_overlay(context.renderer, self.game.resources(), self.game.online_overlay())?;
        // A screen that isn't cleared builds up its pictures once a tick, whatever the
        // display's rate. A text that has just started waiting for a face
        // isn't shown missing either: the frame before stays.
        // A screen drawn first, before the game runs on it, is new whatever the last update did.
        let first_drawing = before_game == BeforeGame::ShowFirst;
        let repeated = !first_drawing && (self.game.ticks_in_last_update() == 0 || self.presentation.fonts_waiting());
        #[cfg(feature = "netplay")]
        {
            let reading = self.online_statistics.after_frame(&self.game, !repeated);
            self.presentation
                .show_online_statistics(context.renderer, self.game.resources(), reading.as_ref())?;
        }
        let frame_rate_shown = self.game.state().settings.frame_rate_shown;
        let frames_per_second = self.frame_rate.after_frame(frame_rate_shown, !repeated);
        self.presentation
            .show_frame_rate(context.renderer, self.game.resources(), frames_per_second)?;
        if repeated {
            self.presentation.hold(context.renderer);
        }
        Ok(())
    }
}

impl RetroMugen {
    /// Runs the game for this frame and carries out its events.
    fn run_game(&mut self, context: &mut FrameContext<'_>) -> anyhow::Result<()> {
        // For a fight drawn in the frame it started in, or left before it was drawn.
        self.play_held_sounds(context)?;
        // The engine reports what the host's input can do with each frame's input, not before
        // the first, so the game is told here; it never changes during a run.
        let capabilities = context.input.capabilities();
        self.game.set_host_remaps_controls(capabilities.host_remaps_controls());
        // Storage writes after each frame, so what it did with a Save shows from the next.
        if let Some(status) = self.save_follower.changed(context.storage) {
            self.game.save_status(status);
        }
        let input = self.input.read(context.input);
        #[cfg(feature = "netplay")]
        self.online_report.before_update();
        let updated = self.game.update(context.dt, input);
        #[cfg(feature = "netplay")]
        self.online_report.after_update(&mut self.game, context.time.elapsed());
        // Before the events, which may prepare the screens: the options screen is made with the
        // rows this game has here.
        self.presentation
            .set_offered_option_rows(self.game.offered_option_rows());
        let events = match updated {
            Ok(events) => events,
            Err(error) => {
                context.host_effects.push(HostEffect::ReportError(error.to_string()));
                return Err(error.into());
            }
        };
        // Once a fight starts that isn't all made, even one loaded among these events, what is left
        // of it is made, and its first tick's sounds wait until it is drawn: they would play over
        // the screen before it. Nothing else waits: its music loads and the portraits go meanwhile.
        let mut fight_held = self.finish_shown_fight(context.renderer)?;
        for event in events {
            if fight_held && is_heard_or_felt(&event) {
                self.held_sounds.push(event);
                continue;
            }
            self.handle(context, event)?;
            fight_held |= self.finish_shown_fight(context.renderer)?;
        }
        Ok(())
    }

    fn finish_shown_fight(&mut self, renderer: &mut engine::Renderer) -> anyhow::Result<bool> {
        self.presentation
            .finish_shown_fight(renderer, &self.game.shown_screen())
    }

    /// Plays what was held for a fight's first drawing.
    fn play_held_sounds(&mut self, context: &mut FrameContext<'_>) -> anyhow::Result<()> {
        for event in std::mem::take(&mut self.held_sounds) {
            self.handle(context, event)?;
        }
        Ok(())
    }
}

/// Whether `event` is about a fight's sounds or its rumbles.
fn is_heard_or_felt(event: &GameEvent) -> bool {
    matches!(
        event,
        GameEvent::PlayFightSound(_)
            | GameEvent::PanFightSound { .. }
            | GameEvent::StopFightSound(_)
            | GameEvent::StopFightSounds
            | GameEvent::Rumble(_)
    )
}
