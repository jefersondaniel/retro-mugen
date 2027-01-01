//! [`GameState`]: everything that decides what happens next, moved one tick at a
//! time by data that doesn't change and the input of that tick.
//!
//! It holds no file, handle or clock, and doesn't know what has arrived, except
//! for one gate: leaving [`Screen::WaitingForSelect`] and [`Screen::Versus`] waits
//! for what they load. A gate can delay ticks, but it doesn't change what they do.
//! What a fight needs can't be read only on a broken install, and then
//! the fight doesn't start.

use mugen_ai::HabitsOfPeople;
use mugen_config::{Config, GameSettings};
use mugen_fight::{FightRules, TeamVariables, TrainingRules, HIGHEST_AI_LEVEL};
use mugen_input::{FrameInput, TickInput};
use mugen_random::Random;
use mugen_screens::{
    anyone_pressed, demo_parameters, ArcadeRun, CharacterReference, ComputerSettings, ContinueChoice,
    ContinueScreenEvent, GameParameters, LargePortraitPlace, MainMenuOption, OfferedRows, OptionsScreenEvent,
    OptionsScreenState, PadsGoingBack, SelectMemory, SelectMode, SelectScreenEvent, SelectScreenState, StoryboardEvent,
    StoryboardState, TeamMode, TitleScreenEvent, TitleScreenState, VersusScreenEvent, VersusScreenState,
    VictoryScreenState, VictoryWinner,
};

use crate::events::FightEvents;
use crate::loading::{fight_members, FightResources, NeededPortraits, VersusSession};
use crate::online::{OnlineChange, OnlineSeating};
use crate::survival_run::{survival_level, FIRST_MEMBER};
use crate::AfterVictory;
use crate::{
    CombatScreenEvent, CombatScreenState, GameEvent, MotifResources, SceneDefinitions, Screen, SoundBank,
    StoryboardArrival, StoryboardKind, StoryboardScreen, SurvivalRun, VictoryScreen, TICKS_PER_SECOND,
};

/// What the computer players of the fight on `state` learned of the people in it, to keep for
/// the next fight. Nothing from an online fight: its computer seats ran on predicted buttons
/// too, a peer's habits are not this machine's person's, and an online match starts with none.
fn habits_kept_from(state: &CombatScreenState) -> Option<HabitsOfPeople> {
    state.online.is_none().then(|| state.computers.habits_of_people())
}

/// The level a demo's fighters are played at by the computer: its hardest. Follows Ikemen-GO.
const DEMO_LEVEL: i32 = HIGHEST_AI_LEVEL;

/// What a tick reads and never changes.
#[derive(Clone, Copy)]
pub struct GameData<'a> {
    pub resources: &'a MotifResources,
    pub session: Option<&'a VersusSession>,
    /// Whether what the versus screen waits for has ended loading.
    pub match_loaded: bool,
    /// What a fight needs. `None` once loading has ended when it couldn't be read.
    pub fight: Option<&'a FightResources>,
    /// The storyboard the screen wants.
    pub storyboard: StoryboardArrival<'a>,
    /// The settings saved last, as the host keeps them: what loading the saved settings again
    /// reads.
    pub saved_settings: Option<&'a str>,
    /// Whether the host remaps controls itself, as a frontend does, which the options screen
    /// shows as pads that are always on. A fact of the host, the same for the whole run: it
    /// isn't part of [`GameState`], so rollback and replays never carry it.
    pub host_remaps_controls: bool,
    /// Which of the options' rows that only some games have this one has. A fact of the host and
    /// the configuration, outside [`GameState`] too.
    pub offered_option_rows: OfferedRows,
}

/// What should load or go after a tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionChange {
    /// A mode that goes to the select screen was chosen: start loading what it needs.
    Start,
    /// Back to the title: let it all go.
    End,
    /// The versus screen has started: start loading what the fight needs.
    LoadFight(GameParameters),
    /// Back to select from the versus screen: the fight won't happen.
    ReleaseFight,
    /// The fight has started: portraits don't show any more.
    FightStarted,
    /// The match is over and select is back: the fight goes, and portraits show again.
    MatchOver,
    /// Arcade mode's next match: the fight goes, portraits show again, and what the next
    /// fight needs starts loading.
    NextMatch(GameParameters),
    /// A screen of online play asks the game's flow to go on.
    Online(OnlineChange),
}

/// Everything that changes from tick to tick.
#[derive(Clone, PartialEq, Debug)]
pub struct GameState {
    /// The input as a running fight reads it, and anything a replay keeps: a pad's buttons drive
    /// what they are bound to, and its Start pauses.
    pub input: TickInput,
    /// The input as menus read it ([`FrameInput::for_menus`]): a pad's South confirms, its East
    /// goes back, as Esc does, and its other buttons only move. Every screen but a running fight
    /// reads it: select's team menus and stage, versus, victory, storyboards, and the continue,
    /// win and results screens on a fight's stage. It moves with every tick, as the others do,
    /// so a screen that comes next finds the buttons held then already held.
    pub menu_input: TickInput,
    /// The input the select screen picks characters with ([`FrameInput::for_picking`]): a pad's
    /// East goes back, and every other button picks with its palette, as keys do.
    pub picking_input: TickInput,
    /// [`GameState::menu_input`] with each player's
    /// [`menu fallback`](FrameInput::menu_fallback_held), so a player who switched their controls
    /// off can still reach the options. Only the title and the options screen read it.
    pub fallback_menu_input: TickInput,
    /// One generator for menus and matches. The host seeds it once. A fight holds it
    /// while it lasts, so what a rollback saves is complete, then hands it back.
    pub random: Random,
    /// Where the select screen's cursors and team menus were last confirmed, and the stages its
    /// Random has still to give, until the title.
    pub select_memory: SelectMemory,
    /// Who chooses and who plays, from the title's item and the player who chose it.
    pub mode: SelectMode,
    /// The run of arcade mode, team arcade or team co-op, from its first select screen until it
    /// is won or lost.
    pub arcade: Option<ArcadeRun>,
    /// What the people's team of the run keeps past its characters' persist indexes, from one
    /// match to the next. It starts empty with each run.
    pub people_variables: TeamVariables,
    /// What the computer has learned of the characters people play, from one fight to the next:
    /// someone who goes on with the same character meets a computer that knows their habits,
    /// in whichever mode the fights come one after the other. A fight lets go of what was
    /// learned of a character nobody plays in it, and the title of all of it.
    pub habits_of_people: HabitsOfPeople,
    /// The run of survival or survival co-op, from the end of its select screen until the
    /// screens after its results have played.
    pub survival: Option<SurvivalRun>,
    /// Whether a demo is playing, from the title's wait until it ends.
    pub demo: bool,
    /// Ticks the title has waited since its cursor last moved, toward its demo.
    pub title_idle: u32,
    /// The title's item selected as the demo playing left it, which it comes back on.
    pub demo_title_item: MainMenuOption,
    /// The demos played since the intro last played after one, or the title's cursor last
    /// moved, toward `intro.waitcycles`.
    pub completed_demos: u32,
    /// Whether the arcade run has been continued since it started: its character intro doesn't
    /// play again.
    pub run_continued: bool,
    /// What the options screen changes. It starts from `mugen.cfg`'s values once they have loaded.
    pub settings: GameSettings,
    pub screen: Screen,
    /// Whether Pause has stopped the screen shown, when it isn't a fight's: a fight keeps its
    /// own pause.
    pub paused: bool,
    /// While an online match's screens show: its seats, and what its fight starts from.
    pub online: Option<OnlineSeating>,
}

/// Which screen a tick starts on, to tell when it is replaced.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScreenShown {
    kind: std::mem::Discriminant<Screen>,
    storyboard: Option<StoryboardKind>,
}

impl GameState {
    pub fn new(seed: i32) -> Self {
        Self {
            input: TickInput::default(),
            menu_input: TickInput::default(),
            picking_input: TickInput::default(),
            fallback_menu_input: TickInput::default(),
            random: Random::new(seed),
            select_memory: SelectMemory::default(),
            mode: SelectMode::Versus,
            arcade: None,
            people_variables: TeamVariables::default(),
            habits_of_people: HabitsOfPeople::default(),
            survival: None,
            demo: false,
            title_idle: 0,
            demo_title_item: MainMenuOption::Arcade,
            completed_demos: 0,
            run_continued: false,
            settings: GameSettings::default(),
            screen: Screen::Loading,
            paused: false,
            online: None,
        }
    }

    /// Runs one tick: every reading of the input moves on, and the screen shown runs unless
    /// Pause stops it.
    pub fn tick(&mut self, data: GameData, input: FrameInput, events: &mut Vec<GameEvent>) -> Option<SessionChange> {
        self.input = self.input.next_frame(input);
        let menu_frame = input.for_menus();
        self.menu_input = self.menu_input.next_frame(menu_frame);
        self.picking_input = self.picking_input.next_frame(input.for_picking());
        self.fallback_menu_input = self.fallback_menu_input.next_frame(menu_frame.with_menu_fallback());
        if self.stands_paused(data.resources.config.any_key_unpauses) {
            return None;
        }
        let shown = self.shown();
        let change = self.tick_screen(data, events);
        self.unpause_a_new_screen(shown);
        change
    }

    /// After a tick that began on `shown`: a screen that replaced it, a storyboard after another one
    /// too, starts unpaused, when a step of a paused screen ended it. Our own rule.
    fn unpause_a_new_screen(&mut self, shown: ScreenShown) {
        if self.shown() != shown {
            self.paused = false;
        }
    }

    /// Whether the screen shown can be paused here: the logo, select, versus, victory and
    /// storyboards, in any mode. Follows Ikemen-GO for the victory screen and the storyboards; its
    /// select and versus screens run on, and that ours stand still is our own rule. Not the title,
    /// whose Pause opens its information box, nor the options, which read a pad's Start as a key to
    /// bind, nor a demo's screens, which any press ends, nor the waits for loading, nor online
    /// play's, which the other machine goes on with.
    fn pauses_here(&self) -> bool {
        let pausable = matches!(
            self.screen,
            Screen::Logo(_) | Screen::Select(_) | Screen::Versus(_) | Screen::Victory(_) | Screen::Storyboard(_)
        );
        pausable && !self.demo && self.online.is_none()
    }

    /// Pauses or unpauses the screen shown with this tick's input, and says whether it stands
    /// still on this tick.
    ///
    /// Follows Ikemen-GO: Pause pauses, and the tick it is pressed on doesn't run; while paused,
    /// Pause unpauses and that tick runs, and Scroll Lock runs one tick and it stays paused. Any
    /// button unpauses as Pause does when `[Input] AnyKeyUnpauses` says.
    ///
    /// Esc unpauses and that tick runs, so it leaves the screen as it does when nothing is
    /// paused. Ikemen-GO has no one answer: Esc leaves its select and versus screens, which no
    /// pause stops, does nothing on a paused storyboard and only unpauses its victory screen. So
    /// one rule for every screen is our own.
    ///
    /// A press made while paused isn't taken later: the inputs move on every tick.
    fn stands_paused(&mut self, any_key_unpauses: bool) -> bool {
        if !self.pauses_here() {
            self.paused = false;
            return false;
        }
        let input = &self.menu_input;
        if !self.paused {
            self.paused = input.pause.pressed;
            return self.paused;
        }
        let any_button = input.players.iter().any(|player| !player.pressed.is_empty());
        if input.pause.pressed || input.exit.pressed || (any_key_unpauses && any_button) {
            self.paused = false;
            return false;
        }
        !input.step.pressed
    }

    /// One tick of the screen shown.
    fn tick_screen(&mut self, data: GameData, events: &mut Vec<GameEvent>) -> Option<SessionChange> {
        // Whether anyone pressed anything, in a fight's reading or a menu's: a demo ends when
        // someone does.
        let someone_pressed = anyone_pressed(&self.input) || anyone_pressed(&self.fallback_menu_input);
        let resources = data.resources;
        let motif = &resources.motif;
        let change = match &mut self.screen {
            // Online play's own screens follow the input where the game's flow runs them.
            Screen::Loading | Screen::Quit | Screen::Online(_) => None,
            Screen::Logo(state) => {
                let storyboard = resources.logo.as_ref().expect("the logo screen has a logo");
                if play_storyboard_tick(
                    state,
                    storyboard,
                    &self.menu_input,
                    SoundBank::Logo,
                    self.settings.stereo_effects,
                    events,
                ) {
                    events.push(GameEvent::LogoFinished);
                    return self.play_storyboard(
                        StoryboardKind::Intro {
                            selected: MainMenuOption::Arcade,
                        },
                        resources,
                        None,
                        events,
                    );
                }
                None
            }
            Screen::Victory(screen) => {
                let ended = screen.state.tick(
                    &motif.victory,
                    &motif.victory_background,
                    &motif.animations,
                    &self.menu_input,
                );
                if ended.is_some() && self.online.is_some() {
                    return Some(SessionChange::Online(OnlineChange::VictoryOver));
                }
                if ended.is_some() {
                    let session = data.session.expect("the victory screen runs inside a session");
                    match screen.then {
                        AfterVictory::Select => self.start_select(resources, session, events),
                        AfterVictory::Versus(parameters) => self.start_versus(resources, parameters, events),
                    }
                }
                None
            }
            Screen::Storyboard(screen) => {
                let kind = screen.kind;
                let storyboard = match data.storyboard {
                    StoryboardArrival::Waiting => return None,
                    StoryboardArrival::Missing => return self.after_storyboard(kind, resources, data.session, events),
                    StoryboardArrival::Loaded(storyboard) => storyboard,
                };
                let state = screen
                    .state
                    .get_or_insert_with(|| StoryboardState::new(&storyboard.definition));
                if play_storyboard_tick(
                    state,
                    storyboard,
                    &self.menu_input,
                    SoundBank::Storyboard,
                    self.settings.stereo_effects,
                    events,
                ) {
                    return self.after_storyboard(kind, resources, data.session, events);
                }
                None
            }
            Screen::Title(state) => {
                // A pad's East doesn't leave the title, so a stray press can't quit the game.
                let title_input = self.fallback_menu_input.with_exit_of(&self.input);
                let selected_before = state.selected;
                let box_shown_before = state.shows_information_box();
                let tick_events = state.tick(&motif.title, &motif.title_background, &motif.animations, &title_input);
                // Follows Ikemen-GO: moving the cursor starts the count of demos toward the
                // intro again, and the title's wait.
                let cursor_moved = state.selected != selected_before;
                if cursor_moved {
                    self.completed_demos = 0;
                }
                let mut change = None;
                for event in tick_events {
                    match event {
                        TitleScreenEvent::PlaySound(sound) => {
                            events.push(GameEvent::play_sound(SoundBank::Motif, sound))
                        }
                        // Loading starts as the fade-out does, to be ready when it ends.
                        TitleScreenEvent::Chosen(item) if select_mode(item, 0).is_some() => {
                            change = Some(SessionChange::Start)
                        }
                        TitleScreenEvent::Chosen(_) => {}
                        TitleScreenEvent::Finished {
                            item: MainMenuOption::Exit,
                            ..
                        } => {
                            self.screen = Screen::Quit;
                            events.push(GameEvent::Quit);
                            return change;
                        }
                        // The title's music plays on.
                        TitleScreenEvent::Finished {
                            item: MainMenuOption::Online,
                            ..
                        } => return Some(SessionChange::Online(OnlineChange::Opened)),
                        TitleScreenEvent::Finished {
                            item: MainMenuOption::Options,
                            ..
                        } => {
                            let options = OptionsScreenState::new(
                                &motif.options,
                                &motif.options_background,
                                data.host_remaps_controls,
                            );
                            self.screen = Screen::Options(options.with_offered_rows(data.offered_option_rows));
                            return change;
                        }
                        TitleScreenEvent::Finished { item, player } => {
                            // Every other item leads to a mode's select screen.
                            // The title's music plays on while the select screen loads: the select
                            // screen's own takes over as it starts.
                            if let Some(mode) = select_mode(item, player) {
                                self.mode = mode;
                                self.arcade = None;
                                self.screen = Screen::WaitingForSelect(Default::default());
                            }
                            return change;
                        }
                    }
                }
                // A title left alone for long enough plays a demo: `self.title_idle` counts the
                // ticks it waits (`TitleScreenState::is_waiting`), from 0 again when the cursor
                // moves or while it doesn't wait, as once an item is chosen, and
                // `DemoModeDefinition::starts_from_title` says when that is long enough. The
                // information box holds the count where it is on the ticks it opens, shows or
                // closes on (`TitleScreenState::shows_information_box`).
                // Follows Ikemen-GO: any other press changes nothing, a tick the title waits on
                // counts, then the demo starts once the count reaches `title.waittime`, never on
                // a tick it doesn't wait.
                let held = box_shown_before || state.shows_information_box();
                if !held && (cursor_moved || !state.is_waiting()) {
                    self.title_idle = 0;
                } else if !held {
                    self.title_idle = self.title_idle.saturating_add(1);
                }
                let due = state.is_waiting() && motif.demo.starts_from_title(&motif.title, self.title_idle);
                if due && !state.is_leaving() {
                    self.demo_title_item = motif
                        .title
                        .menu
                        .items
                        .get(state.selected)
                        .map_or(MainMenuOption::Arcade, |item| item.kind);
                    self.demo = true;
                    // A demo's fight is a versus fight, whatever mode was played before.
                    self.mode = SelectMode::Versus;
                    self.arcade = None;
                    self.screen = Screen::WaitingForSelect(Default::default());
                    return Some(SessionChange::Start);
                }
                change
            }
            Screen::Options(state) => {
                // While the key config asks for an input, a pad's East is one to bind; only the
                // host's back button cancels it.
                let options_input = if state.is_capturing() {
                    self.fallback_menu_input.with_exit_of(&self.input)
                } else {
                    self.fallback_menu_input
                };
                let tick_events = state.tick(
                    &motif.options,
                    &motif.options_background,
                    &motif.animations,
                    &options_input,
                    &mut self.settings,
                );
                for event in tick_events {
                    match event {
                        OptionsScreenEvent::PlaySound(sound) => {
                            events.push(GameEvent::play_sound(SoundBank::Motif, sound))
                        }
                        OptionsScreenEvent::VolumesChanged => {
                            events.push(GameEvent::VolumesChanged(self.settings.volumes))
                        }
                        OptionsScreenEvent::ControlsChanged => {
                            events.push(GameEvent::ControlsChanged(self.settings.controls))
                        }
                        OptionsScreenEvent::VibrationChanged => self.stop_unwanted_rumbles(events),
                        OptionsScreenEvent::Save => self.save_settings(resources, events),
                        OptionsScreenEvent::Load => self.load_settings(resources, data.saved_settings, events),
                        OptionsScreenEvent::Finished => {
                            self.start_title(resources, MainMenuOption::Options, events);
                            return None;
                        }
                    }
                }
                None
            }
            Screen::WaitingForSelect(animation) => {
                if self.demo && someone_pressed {
                    return self.end_demo(resources, true, events);
                }
                if self.menu_input.exit.pressed {
                    self.back_to_title(resources, events);
                    return Some(SessionChange::End);
                }
                if let (true, Some(session)) = (self.demo, data.session) {
                    // Follows Ikemen-GO, which plays no demo without characters: here they are
                    // known only once the session has loaded, so the demo ends as it finds none,
                    // and isn't counted.
                    let Some(parameters) = demo_parameters(&session.data, DEMO_LEVEL, &mut self.random) else {
                        return self.end_demo(resources, false, events);
                    };
                    if motif.demo.shows_select {
                        self.start_demo_select(resources, parameters);
                        return None;
                    }
                    if motif.demo.shows_versus {
                        self.start_versus(resources, parameters, events);
                    } else {
                        self.screen = Screen::WaitingForFight(parameters);
                    }
                    return Some(SessionChange::LoadFight(parameters));
                }
                if let Some(session) = data.session {
                    self.start_select(resources, session, events);
                } else {
                    motif.title.loading_wait.step_animation(&motif.animations, animation);
                }
                None
            }
            Screen::Select(state) if self.online.is_some() => {
                let session = data.session.expect("the select screen runs inside a session");
                let online = self.online.as_mut().expect("an online match's select screen");
                // The person here chooses for their seat's side alone; the other side's choices
                // come from the other peer.
                let menu_input = online.seated_input(&self.menu_input.with_exit_of(&self.input));
                let picking_input = online.seated_input(&self.picking_input);
                let tick_events = state.tick(
                    &motif.select,
                    &motif.select_background,
                    &motif.animations,
                    &session.data,
                    &menu_input,
                    &picking_input,
                    &mut online.random,
                );
                for event in tick_events {
                    match event {
                        SelectScreenEvent::PlaySound(sound) => {
                            events.push(GameEvent::play_sound(SoundBank::Motif, sound))
                        }
                        SelectScreenEvent::RestartSound(sound) => {
                            events.push(GameEvent::restart_sound(SoundBank::Motif, sound))
                        }
                        SelectScreenEvent::Cancelled => return Some(SessionChange::Online(OnlineChange::Left)),
                        SelectScreenEvent::Finished(_) => {
                            return Some(SessionChange::Online(OnlineChange::SelectFinished))
                        }
                    }
                }
                None
            }
            Screen::Select(state) => {
                let session = data.session.expect("the select screen runs inside a session");
                // A demo's select screen fades out to the title at any button.
                if self.demo && someone_pressed {
                    state.cancel(&motif.select);
                }
                // The screen reads whose pad's East goes back by its mode, so its back button
                // is the host's alone.
                let tick_events = state.tick(
                    &motif.select,
                    &motif.select_background,
                    &motif.animations,
                    &session.data,
                    &self.menu_input.with_exit_of(&self.input),
                    &self.picking_input,
                    &mut self.random,
                );
                for event in tick_events {
                    match event {
                        SelectScreenEvent::PlaySound(sound) => {
                            events.push(GameEvent::play_sound(SoundBank::Motif, sound))
                        }
                        SelectScreenEvent::RestartSound(sound) => {
                            events.push(GameEvent::restart_sound(SoundBank::Motif, sound))
                        }
                        SelectScreenEvent::Cancelled if self.demo => return self.end_demo(resources, true, events),
                        SelectScreenEvent::Cancelled => {
                            self.back_to_title(resources, events);
                            return Some(SessionChange::End);
                        }
                        SelectScreenEvent::Finished(parameters) if self.demo => {
                            if motif.demo.shows_versus {
                                self.start_versus(resources, parameters, events);
                            } else {
                                self.screen = Screen::WaitingForFight(parameters);
                            }
                            return Some(SessionChange::LoadFight(parameters));
                        }
                        SelectScreenEvent::Finished(parameters) => {
                            self.select_memory = state.memory();
                            // Team arcade's and team co-op's run is drawn on the screen, once the
                            // computer's team is chosen.
                            if self.arcade.is_none() {
                                self.arcade = state.drawn_run().cloned();
                            }
                            // Survival's computer team holds two members as its run starts,
                            // drawn from the roster the screen drew its first from.
                            if let Some(side) = self.mode.survival_side() {
                                self.survival = Some(SurvivalRun::new(
                                    side,
                                    &parameters,
                                    &session.data,
                                    state.survival_roster(),
                                    resources.config.computer_random_palette,
                                    &mut self.random,
                                ));
                            }
                            // The fight loads while what comes next plays: before an arcade run's
                            // first match, its leader's character intro, then the versus screen.
                            // Follows Ikemen-GO, and the storyboard documentation's "once": not
                            // again after a continue.
                            let intro_side = self
                                .arcade
                                .as_ref()
                                .filter(|run| run.matches_won() == 0 && !self.run_continued)
                                .map(|run| run.side);
                            match intro_side {
                                Some(side) => {
                                    let intro = StoryboardKind::CharacterIntro { parameters, side };
                                    self.play_storyboard(intro, resources, Some(session), events);
                                }
                                None => self.start_versus(resources, parameters, events),
                            }
                            return Some(SessionChange::LoadFight(parameters));
                        }
                    }
                }
                None
            }
            Screen::Versus(state) => {
                let session = data.session.expect("the versus screen runs inside a session");
                // Whose pad's East goes back is the mode's to say, so the screen's back button
                // is the host's alone. A demo's versus screen is nobody's run: any pad's does.
                let pads_going_back = if self.demo {
                    PadsGoingBack::Any
                } else {
                    self.mode.pads_going_back()
                };
                let tick_events = state.tick(
                    &motif.versus,
                    &motif.versus_background,
                    &motif.animations,
                    &self.menu_input.with_exit_of(&self.input),
                    pads_going_back,
                    data.match_loaded,
                );
                match tick_events.first() {
                    Some(VersusScreenEvent::Cancelled) if self.online.is_some() => {
                        Some(SessionChange::Online(OnlineChange::Left))
                    }
                    Some(VersusScreenEvent::Cancelled) if self.demo => self.end_demo(resources, true, events),
                    Some(VersusScreenEvent::Cancelled) => {
                        // Arcade mode starts its run again.
                        self.arcade = None;
                        self.start_select(resources, session, events);
                        Some(SessionChange::ReleaseFight)
                    }
                    Some(&VersusScreenEvent::Finished(parameters)) => {
                        self.start_fight(resources, session, data.fight, parameters, events)
                    }
                    None => None,
                }
            }
            Screen::WaitingForFight(parameters) => {
                let parameters = *parameters;
                if someone_pressed {
                    return self.end_demo(resources, true, events);
                }
                if !data.match_loaded {
                    return None;
                }
                let session = data.session.expect("a demo runs inside a session");
                self.start_fight(resources, session, data.fight, parameters, events)
            }
            Screen::Fight(_) => self.tick_fight(data, events),
        };
        // The fight's first tick runs on the frame its screen starts on, with that frame's
        // input, so the first frame shown is already the fight's.
        // Should that tick already leave the fight, what it leaves for is what changes.
        if change == Some(SessionChange::FightStarted) {
            if let Some(left) = self.tick_fight(data, events) {
                return Some(left);
            }
        }
        change
    }

    /// One tick of the fight screen.
    fn tick_fight(&mut self, data: GameData, events: &mut Vec<GameEvent>) -> Option<SessionChange> {
        let Screen::Fight(state) = &mut self.screen else {
            return None;
        };
        let resources = data.resources;
        let motif = &resources.motif;
        let fight = data.fight.expect("the fight screen runs on what it loaded");
        let session = data.session.expect("the fight screen runs inside a session");
        // Survival's fight waits for its computer's member to be read; Esc leaves it, or a pad
        // with Start then East.
        if let Some(run) = &self.survival {
            if state.scene.is_none() && run.fight_waits(&state.fight, fight) {
                if !state.follow_input_while_waiting(&self.input) {
                    return None;
                }
                self.random = state.fight.random;
                if let Some(habits) = habits_kept_from(state) {
                    self.habits_of_people = habits;
                }
                self.start_select(resources, session, events);
                return Some(SessionChange::MatchOver);
            }
        }
        let scenes = SceneDefinitions {
            continue_screen: &motif.continue_screen,
            win_screen: &motif.win_screen,
            survival_results: &motif.survival_results,
            motif_animations: &motif.animations,
            fight_animations: &fight.fight_screen.animations,
        };
        // What the fight's tick asks of the host becomes events as it runs: a round's start
        // stopping every sound, then its stops, then its sounds with its pans among them in the
        // order they were asked for, then its rumbles.
        let mut requests = FightEvents {
            events,
            fight,
            ticks_per_second: self.online.as_ref().map_or_else(
                || self.settings.fight_ticks_per_second(&resources.config),
                |online| online.fight_ticks_per_second,
            ),
            rumbles: self.settings.gamepad_vibration,
            rumbling_seat: self.online.as_ref().map(|online| online.local_side),
            stereo: self.settings.stereo(&resources.config),
        };
        // An online fight runs under its session until the game's flow takes it off: it doesn't
        // end here, whatever it reports, and no screen of offline play follows it.
        if let Some(online) = &self.online {
            let mut input = self.input;
            if online.buttons_held_back {
                input.players = Default::default();
            }
            state.tick(fight.data(), &fight.briefs, &input, &mut requests);
            return None;
        }
        let result = if state.scene.is_some() {
            state.tick_scene(
                fight.data(),
                &fight.briefs,
                &self.input,
                &self.menu_input,
                scenes,
                &mut requests,
            )
        } else {
            state.tick(fight.data(), &fight.briefs, &self.input, &mut requests)
        };
        if let (Some(run), None) = (&mut self.survival, &state.scene) {
            run.follow(
                &mut state.fight,
                &session.data,
                &resources.config,
                self.settings.difficulty,
            );
        }
        if result.is_some() {
            events.push(GameEvent::StopRumbles);
            // Whatever the fight ends for, or the screen on its stage after it: what its
            // computer players learned of the people in it goes on to the next fight.
            if let Some(habits) = habits_kept_from(state) {
                self.habits_of_people = habits;
            }
        }
        match result {
            Some(CombatScreenEvent::Cancelled) => {
                // The fight has held the generator until now.
                self.random = state.fight.random;
                // Every mode goes back to its own select screen, without the
                // screens a result would bring: arcade modes start their run again there.
                self.arcade = None;
                self.start_select(resources, session, events);
                Some(SessionChange::MatchOver)
            }
            Some(CombatScreenEvent::MatchOver) => {
                self.random = state.fight.random;
                let parameters = state.parameters;
                let winner = state.fight.score.winner;
                // Survival's run is over: its results on the stage when the motif has them, then
                // it ends as a lost arcade run does, with the game over storyboard, the intro and
                // the title. Follows Ikemen-GO. The stage's music goes on under the results.
                if let Some(run) = &self.survival {
                    let side = run.side;
                    if motif.survival_results.enabled {
                        let rounds_won = state.fight.score.wins[side];
                        state.begin_survival_results(fight.data(), side, scenes, rounds_won);
                        return None;
                    }
                    // Without a game over storyboard or an intro, the title comes at once, and the
                    // session goes with the fight.
                    let ended = self.play_storyboard(StoryboardKind::GameOver, resources, Some(session), events);
                    return ended.or(Some(SessionChange::ReleaseFight));
                }
                let victory = winner.map(|side| victory_winner(state, fight, side, &mut self.random));
                if let Some(run) = &self.arcade {
                    // A lost run asks whether to continue, and a won one without an ending
                    // poses on the stage, before the fight goes. The people's team goes on
                    // in the order it was chosen in, a Turns team too, whoever fought last:
                    // follows Ikemen-GO, which keeps the chosen team as it is between matches.
                    // What the team keeps is by member, so it stays with each member.
                    let side = run.side;
                    let won = winner == Some(side);
                    self.people_variables = state.fight.team_variables(fight.data(), side);
                    let ending = StoryboardKind::CharacterEnding { parameters, side };
                    let has_ending = ending.candidates(motif, Some(&session.data)).is_some();
                    // The stage's music goes on under the scenes on its stage, as in Ikemen-GO.
                    if !won && motif.continue_screen.enabled {
                        state.begin_continue(fight.data(), side, scenes);
                        return None;
                    }
                    if won && run.is_last_match() && !has_ending && motif.win_screen.enabled {
                        state.begin_win_screen(fight.data(), side, scenes);
                        return None;
                    }
                    return self.arcade_match_over(resources, session, parameters, winner, victory, events);
                }
                // A versus, team versus or watch match: its winner on the victory screen, then
                // select. Follows Ikemen-GO: a match nobody won shows no victory screen.
                match victory {
                    Some(winner) if motif.victory.enabled => {
                        self.start_victory(resources, Some(winner), AfterVictory::Select, events)
                    }
                    _ => self.start_select(resources, session, events),
                }
                Some(SessionChange::MatchOver)
            }
            Some(CombatScreenEvent::Continue(ContinueScreenEvent::PlaySound(sound))) => {
                events.push(GameEvent::play_sound(SoundBank::Motif, sound));
                None
            }
            Some(CombatScreenEvent::Continue(ContinueScreenEvent::Answered(ContinueChoice::Yes))) => {
                // The same opponents again, from select, where other characters can be
                // chosen, and team menus confirm what they chose.
                self.random = state.fight.random;
                self.run_continued = true;
                self.start_select(resources, session, events);
                if let Screen::Select(state) = &mut self.screen {
                    state.continue_run();
                }
                Some(SessionChange::MatchOver)
            }
            Some(CombatScreenEvent::Continue(ContinueScreenEvent::Answered(ContinueChoice::No))) => {
                self.random = state.fight.random;
                self.play_storyboard(StoryboardKind::GameOver, resources, Some(session), events);
                Some(SessionChange::ReleaseFight)
            }
            // Follows Ikemen-GO: a demo counts toward the intro whether it played to its end or
            // was cut.
            Some(CombatScreenEvent::DemoOver { .. }) => {
                self.random = state.fight.random;
                self.end_demo(resources, true, events)
            }
            // After survival's results, the run ends as a lost arcade run does. Follows Ikemen-GO.
            Some(CombatScreenEvent::SurvivalResultsOver) => {
                self.random = state.fight.random;
                let ended = self.play_storyboard(StoryboardKind::GameOver, resources, Some(session), events);
                ended.or(Some(SessionChange::ReleaseFight))
            }
            Some(CombatScreenEvent::WinScreenOver) => {
                self.random = state.fight.random;
                self.play_storyboard(StoryboardKind::DefaultEnding, resources, Some(session), events);
                Some(SessionChange::ReleaseFight)
            }
            None => None,
        }
    }

    /// Starts the first screen, once the motif has loaded: the logo, else the intro, else the
    /// title.
    pub(crate) fn start_first_screen(&mut self, resources: &MotifResources, events: &mut Vec<GameEvent>) {
        match &resources.logo {
            Some(logo) => self.screen = Screen::Logo(StoryboardState::new(&logo.definition)),
            None => {
                let intro = StoryboardKind::Intro {
                    selected: MainMenuOption::Arcade,
                };
                self.play_storyboard(intro, resources, None, events);
            }
        }
    }

    /// The character whose portrait the victory screen shows.
    pub fn victory_character(&self) -> Option<CharacterReference> {
        match &self.screen {
            Screen::Victory(screen) => screen.state.winner.as_ref().map(|winner| winner.character),
            _ => None,
        }
    }

    /// How many ticks a second the screen shown runs at: a fight, its win screens and results
    /// too, at the settings' game speed, and every other screen at 60.
    pub fn ticks_per_second(&self, config: &Config) -> u32 {
        match (&self.screen, &self.online) {
            (Screen::Fight(_), Some(online)) => online.fight_ticks_per_second,
            (Screen::Fight(_), None) => self.settings.fight_ticks_per_second(config),
            _ => TICKS_PER_SECOND,
        }
    }

    /// Which screen is shown: two storyboards one after the other, an ending and its credits,
    /// are two screens.
    fn shown(&self) -> ScreenShown {
        ScreenShown {
            kind: std::mem::discriminant(&self.screen),
            storyboard: self.wanted_storyboard(),
        }
    }

    /// The storyboard the screen wants, if any.
    pub fn wanted_storyboard(&self) -> Option<StoryboardKind> {
        match &self.screen {
            Screen::Storyboard(screen) => Some(screen.kind),
            _ => None,
        }
    }

    /// Starts the title screen with `selected` selected, and its music.
    pub(crate) fn start_title(
        &mut self,
        resources: &MotifResources,
        selected: MainMenuOption,
        events: &mut Vec<GameEvent>,
    ) {
        let motif = &resources.motif;
        self.title_idle = 0;
        // Whoever chooses a mode from here is taken to be someone new.
        self.habits_of_people = HabitsOfPeople::default();
        self.screen = Screen::Title(TitleScreenState::new(&motif.title, &motif.title_background, selected));
        events.push(play_or_stop(&motif.title_music));
    }

    /// Back to the title from the mode, with its item selected.
    fn back_to_title(&mut self, resources: &MotifResources, events: &mut Vec<GameEvent>) {
        self.select_memory = SelectMemory::default();
        self.start_title(resources, menu_item(self.mode), events);
    }

    /// An online fight about to be dropped runs once more, with nobody's buttons and nothing of
    /// it heard, so that its session says what it still has to: the corrections and checkpoint
    /// the peer's last datagrams called for are run and compared. Its report is left in the
    /// fight's `last_report`. Once a match at most, so it may allocate.
    pub(crate) fn run_online_fight_once_more(&mut self, resources: &MotifResources, fight: &FightResources) {
        let (Screen::Fight(state), Some(online)) = (&mut self.screen, &self.online) else {
            return;
        };
        if state.online.is_none() {
            return;
        }
        let mut unheard = Vec::new();
        let mut requests = FightEvents {
            events: &mut unheard,
            fight,
            ticks_per_second: online.fight_ticks_per_second,
            rumbles: self.settings.gamepad_vibration,
            rumbling_seat: Some(online.local_side),
            stereo: self.settings.stereo(&resources.config),
        };
        let mut input = self.input;
        input.players = Default::default();
        state.tick(fight.data(), &fight.briefs, &input, &mut requests);
    }

    /// An online match is over, its result the same on both peers: the fight's screen goes, and
    /// who won shows on the win screen, when the motif has one. Says whether it does. The fight's
    /// generator was the match's, and is not the menus'.
    pub(crate) fn finish_online_fight(
        &mut self,
        resources: &MotifResources,
        fight: &FightResources,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        events.push(GameEvent::StopRumbles);
        let (Screen::Fight(state), Some(online)) = (&self.screen, &mut self.online) else {
            return false;
        };
        if !resources.motif.victory.enabled {
            return false;
        }
        let winner = state
            .fight
            .score
            .winner
            .map(|side| victory_winner(state, fight, side, &mut online.random));
        self.start_victory(resources, winner, AfterVictory::Select, events);
        true
    }

    /// The select screen. Arcade mode's run starts with its first, and the computer takes its
    /// opponent and stage from it; team arcade's and team co-op's start on it once the
    /// computer's team is chosen.
    fn start_select(&mut self, resources: &MotifResources, session: &VersusSession, events: &mut Vec<GameEvent>) {
        let motif = &resources.motif;
        // A survival run starts again with each visit.
        self.survival = None;
        if self.arcade.is_none() {
            self.people_variables = TeamVariables::default();
            self.run_continued = false;
            if let SelectMode::Arcade { side } = self.mode {
                self.arcade = ArcadeRun::new(side, &session.data, &mut self.random);
            }
        }
        self.screen = Screen::Select(self.new_select_screen(resources));
        // Its music, which goes on from the screen before's when they are the same looping file,
        // as the `[Music]` documentation says: the host keeps a looping file that plays already.
        events.push(play_or_stop(&motif.select_music));
    }

    /// A demo's select screen, which picks `demo` by itself. It leaves the music to the demo's
    /// fight.
    fn start_demo_select(&mut self, resources: &MotifResources, demo: GameParameters) {
        self.screen = Screen::Select(self.new_select_screen(resources).showing_demo(demo));
    }

    fn new_select_screen(&self, resources: &MotifResources) -> SelectScreenState {
        SelectScreenState::new(
            &resources.motif.select,
            &resources.motif.select_background,
            self.select_memory.clone(),
            self.mode,
            self.computer_settings(resources),
        )
    }

    /// How the computer plays the next match: at the difficulty, raised against a run along
    /// `arcade.AIramp`, or `team.AIramp` for its teams of two or more.
    fn computer_settings(&self, resources: &MotifResources) -> ComputerSettings {
        let config = &resources.config;
        let difficulty = self.settings.difficulty;
        let (level, team_level) = match (self.mode.arcade_side(), self.mode.survival_side()) {
            (Some(_), _) => {
                let won = self.arcade.as_ref().map_or(0, ArcadeRun::matches_won);
                (
                    config.arcade_ai_ramp.level(difficulty, won),
                    config.team_ai_ramp.level(difficulty, won),
                )
            }
            // Survival's first member and the people's computer partner: along `survival.AIramp`,
            // as no opponent is beaten yet.
            (None, Some(_)) => {
                let level = survival_level(config, difficulty, FIRST_MEMBER);
                (level, level)
            }
            (None, None) => (difficulty, difficulty),
        };
        ComputerSettings {
            level,
            team_level,
            random_palette: config.computer_random_palette,
            arcade_match: self.arcade.as_ref().map(|run| run.current),
        }
    }

    pub(crate) fn start_versus(
        &mut self,
        resources: &MotifResources,
        parameters: GameParameters,
        events: &mut Vec<GameEvent>,
    ) {
        let motif = &resources.motif;
        self.screen = Screen::Versus(VersusScreenState::new(
            &motif.versus,
            &motif.versus_background,
            parameters,
        ));
        events.push(play_or_stop(&motif.versus_music));
    }

    /// An arcade match is over: on to the next opponent after a win, else the run ends. A match
    /// both sides won is the computer's.
    fn arcade_match_over(
        &mut self,
        resources: &MotifResources,
        session: &VersusSession,
        parameters: GameParameters,
        winner: Option<usize>,
        victory: Option<VictoryWinner>,
        events: &mut Vec<GameEvent>,
    ) -> Option<SessionChange> {
        let run = self.arcade.as_mut().expect("an arcade match is in a run");
        let side = run.side;
        let won = winner == Some(side);
        if won && run.win(&session.data, &mut self.random) {
            let settings = self.computer_settings(resources);
            let run = self.arcade.as_ref().expect("still running");
            let level = match run.computer_team.mode {
                TeamMode::Single => settings.level,
                TeamMode::Simul | TeamMode::Turns => settings.team_level,
            };
            // Every character the computer plays, the people's Simul partner too, is at the level
            // of the computer's team.
            let mut people = parameters.teams[side];
            people.play_computers_at(level);
            let next = run.team_parameters(&session.data, people, level, settings.random_palette, &mut self.random);
            if resources.motif.victory.enabled {
                self.start_victory(resources, victory, AfterVictory::Versus(next), events);
            } else {
                self.start_versus(resources, next, events);
            }
            return Some(SessionChange::NextMatch(next));
        }
        if won {
            let ending = StoryboardKind::CharacterEnding { parameters, side };
            let next = match ending.candidates(&resources.motif, Some(&session.data)) {
                Some(_) => ending,
                None => StoryboardKind::DefaultEnding,
            };
            self.play_storyboard(next, resources, Some(session), events);
            return Some(SessionChange::ReleaseFight);
        }
        // Lost with the motif's continue screen disabled: nobody can answer Yes, so the run ends
        // as a No ends it, with the game over storyboard, the intro and the title. Follows
        // Ikemen-GO, where a run without the continue screen counts as not continued. The
        // victory screen shows only between won matches.
        let ended = self.play_storyboard(StoryboardKind::GameOver, resources, Some(session), events);
        ended.or(Some(SessionChange::ReleaseFight))
    }

    fn start_victory(
        &mut self,
        resources: &MotifResources,
        winner: Option<VictoryWinner>,
        then: AfterVictory,
        events: &mut Vec<GameEvent>,
    ) {
        let motif = &resources.motif;
        self.screen = Screen::Victory(VictoryScreen {
            state: VictoryScreenState::new(&motif.victory, &motif.victory_background, winner),
            then,
        });
        events.push(play_or_stop(&motif.victory.music));
    }

    /// Starts the fight `parameters` chose, once it has loaded. Without what it needs, back to
    /// select, or the title after a demo.
    fn start_fight(
        &mut self,
        resources: &MotifResources,
        session: &VersusSession,
        fight: Option<&FightResources>,
        parameters: GameParameters,
        events: &mut Vec<GameEvent>,
    ) -> Option<SessionChange> {
        if let Some(online) = &mut self.online {
            // Both peers start from the fight they agreed on and compared before tick 0.
            let fight_resources = fight.expect("an online fight starts once it has loaded");
            let state = online
                .prepared_fight
                .take()
                .expect("an online fight starts once prepared");
            self.screen = Screen::Fight(*state);
            events.push(play_or_stop(&fight_resources.stage.music));
            return Some(SessionChange::FightStarted);
        }
        let Some(fight) = fight else {
            // What it couldn't read was reported when loading ended.
            if self.demo {
                return self.end_demo(resources, false, events);
            }
            self.arcade = None;
            self.start_select(resources, session, events);
            return Some(SessionChange::ReleaseFight);
        };
        let config = &resources.config;
        let settings = &self.settings;
        let rules = FightRules {
            super_target_defence_multiplier: config.super_target_defence_multiplier,
            helper_maximum: config.helper_maximum,
            explod_maximum: config.explod_maximum,
            projectile_maximum: config.projectile_maximum,
            after_image_maximum: config.after_image_maximum,
            layered_sprite_maximum: config.layered_sprite_maximum,
            demo: self.demo,
            life_percent: settings.life_percent,
            single_against_simul_life: settings.single_against_simul_life,
            ai_partner_keeps_fighting: settings.ai_partner_keeps_fighting,
            // Training's dummy is on the side its person doesn't play, and its menu's AI page
            // starts at the difficulty.
            training: self.mode.training_side().map(|side| TrainingRules {
                dummy_side: 1 - side,
                dummy_level: settings.difficulty,
            }),
            ticks_per_second: settings.fight_ticks_per_second(config),
            keeps_clipboards: config.allows_debug_display,
        };
        // Survival's fights too have the options' time, in counts of the timer, which the fight
        // turns into ticks. Follows Ikemen-GO: only training's fights have no limit, which their
        // rules give.
        let mut state = CombatScreenState::new(fight.data(), parameters, self.random, settings.round_time, rules)
            .with_any_key_unpausing(config.any_key_unpauses)
            .with_debug_display(config.allows_debug_display);
        if let Some(run) = &self.survival {
            run.start(&mut state.fight, config, settings.difficulty);
        }
        if let Some(run) = &self.arcade {
            state.fight = state
                .fight
                .with_team_variables(fight.data(), run.side, self.people_variables);
        }
        state.computers = std::mem::take(&mut state.computers).knowing_people_of(fight.data(), self.habits_of_people);
        let demo = &resources.motif.demo;
        self.screen = Screen::Fight(if self.demo {
            state.as_demo(demo.fight_end_time, demo.shows_bars)
        } else {
            state
        });
        // A demo plays the stage's music only when its motif says, and may let the title's go on.
        match (self.demo, demo.plays_music, demo.stops_title_music) {
            (false, ..) | (true, true, _) => events.push(play_or_stop(&fight.stage.music)),
            (true, false, true) => events.push(GameEvent::StopMusic),
            (true, false, false) => {}
        }
        Some(SessionChange::FightStarted)
    }

    /// A demo is over: back to the title, on the item it left from. A demo `counted` toward
    /// `intro.waitcycles` brings the motif's intro first once the demos counted before it reach
    /// that many, and the count starts again. Follows Ikemen-GO.
    fn end_demo(
        &mut self,
        resources: &MotifResources,
        counted: bool,
        events: &mut Vec<GameEvent>,
    ) -> Option<SessionChange> {
        self.demo = false;
        let selected = self.demo_title_item;
        if counted {
            if self.completed_demos >= resources.motif.demo.intro_wait_cycles {
                self.completed_demos = 0;
                self.play_storyboard(StoryboardKind::Intro { selected }, resources, None, events);
                return Some(SessionChange::End);
            }
            self.completed_demos = self.completed_demos.saturating_add(1);
        }
        self.start_title(resources, selected, events);
        Some(SessionChange::End)
    }

    /// Plays a storyboard, or goes on to what follows it when nothing names one.
    fn play_storyboard(
        &mut self,
        kind: StoryboardKind,
        resources: &MotifResources,
        session: Option<&VersusSession>,
        events: &mut Vec<GameEvent>,
    ) -> Option<SessionChange> {
        if kind
            .candidates(&resources.motif, session.map(|session| &session.data))
            .is_none()
        {
            return self.after_storyboard(kind, resources, session, events);
        }
        self.screen = Screen::Storyboard(StoryboardScreen { kind, state: None });
        None
    }

    /// What follows a storyboard that has ended or was skipped: an intro's versus screen, an
    /// ending's credits, or, once a run is over, the motif's intro and the title.
    fn after_storyboard(
        &mut self,
        kind: StoryboardKind,
        resources: &MotifResources,
        session: Option<&VersusSession>,
        events: &mut Vec<GameEvent>,
    ) -> Option<SessionChange> {
        match kind {
            StoryboardKind::Intro { selected } => {
                self.start_title(resources, selected, events);
                None
            }
            StoryboardKind::CharacterIntro { parameters, .. } => {
                self.start_versus(resources, parameters, events);
                None
            }
            StoryboardKind::CharacterEnding { .. } | StoryboardKind::DefaultEnding => {
                self.play_storyboard(StoryboardKind::Credits, resources, session, events)
            }
            StoryboardKind::Credits | StoryboardKind::GameOver => {
                // The run is over: the session goes, and the intro plays before the title.
                self.arcade = None;
                self.survival = None;
                self.people_variables = TeamVariables::default();
                self.select_memory = SelectMemory::default();
                let selected = menu_item(self.mode);
                self.play_storyboard(StoryboardKind::Intro { selected }, resources, None, events);
                Some(SessionChange::End)
            }
        }
    }

    /// Whose large portraits the screen shown needs. On the select screen, each side's face shows
    /// the character its cursor is on, or its last pick, and the versus screen will show its first
    /// pick, for now the one its cursor is on. A character may come to be shown by any side: the
    /// other player's cursor may come to it, or the computer pick it. On the versus screen, each
    /// side's first pick.
    pub fn needed_portraits(&self, session: &VersusSession) -> NeededPortraits {
        let mut needed = NeededPortraits::default();
        match &self.screen {
            Screen::Select(state) => {
                for side in [0, 1] {
                    let shown = state.shown_character(side, &session.data);
                    let first_pick = state.players[side].first_pick().map(|pick| pick.character.reference);
                    needed = needed
                        .with(LargePortraitPlace::Face(side), shown)
                        .with(LargePortraitPlace::Versus(side), first_pick.or(shown));
                }
                let choosing = [0, 1].into_iter().filter(|&side| state.mode.chooser(side).is_some());
                let shown = choosing.map(LargePortraitPlace::Face);
                let versus = [0, 1].map(LargePortraitPlace::Versus);
                needed = needed
                    .that_may_be_needed_in(shown.chain(versus).collect())
                    .with_no_others(state.picks_are_final());
            }
            Screen::Versus(state) => {
                for side in [0, 1] {
                    let leader = state.parameters.leader(side).character.reference;
                    needed = needed.with(LargePortraitPlace::Versus(side), Some(leader));
                }
                // The select screen's stay until the versus screen has been drawn, as a host may
                // still show the select screen's last frame while it makes the versus screen.
                needed = needed.with_no_others(state.tick > 0);
            }
            _ => {}
        }
        needed
    }
}

/// Who won the match on `side`, and the quote they say: the one in the side's first slot as the
/// match ended, which is its leader, or in Turns its member fighting then, as only that one shows.
/// The quote is the one its `VictoryQuote` chose, else one drawn from theirs.
fn victory_winner(
    state: &CombatScreenState,
    fight: &FightResources,
    side: usize,
    random: &mut Random,
) -> VictoryWinner {
    let leader = &state.fight.players[state.fight.players.leader_of(side)];
    let chosen = leader.victory_quote;
    let member = fight_members(&state.parameters)
        .nth(leader.character)
        .expect("each of the fight's characters is a member of a team");
    VictoryWinner {
        character: member.character.reference,
        quote: fight.characters[leader.character]
            .quotes
            .choose(chosen, random)
            .map(str::to_string),
    }
}

/// Plays one tick of a storyboard, its sounds in the middle without `stereo_effects`, and says
/// whether it has finished.
fn play_storyboard_tick(
    state: &mut StoryboardState,
    storyboard: &crate::Storyboard,
    input: &TickInput,
    bank: SoundBank,
    stereo_effects: bool,
    events: &mut Vec<GameEvent>,
) -> bool {
    let mut finished = false;
    for event in state.tick(&storyboard.definition, input) {
        match event {
            StoryboardEvent::PlaySound { sound, volume, pan } => events.push(GameEvent::play_storyboard_sound(
                bank,
                sound,
                volume,
                pan,
                stereo_effects,
            )),
            StoryboardEvent::PlayMusic(music) => events.push(GameEvent::play_music(music)),
            StoryboardEvent::StopMusic => events.push(GameEvent::StopMusic),
            StoryboardEvent::Finished => finished = true,
        }
    }
    finished
}

/// The side the two people of a co-op mode play together, whoever chose the mode: the first's.
const COOPERATIVE_SIDE: usize = 0;

/// The select screen's mode for a title item chosen by `player`, if the item leads there. A mode
/// one person plays is played on the side of the player whose keys chose it, and watch mode is
/// chosen with those keys. The co-op modes are always played on the first side, whose player
/// picks first and leads. Options and Exit lead to none.
///
/// The documentation states the side rule for arcade: "the key you hit will determine which
/// side you play on". Our own rule: team arcade, survival and training follow it too. Ikemen-GO
/// instead hands the chooser's controller to the first side; here keys stay with their side. For
/// team co-op the documentation and Ikemen-GO agree: "Player One first gets to select his
/// character, followed by Player Two selecting the partner character", whoever chose it. Leading,
/// player 1 alone also goes back with East and answers the continue screen
/// ([`SelectMode::pads_going_back`]): Ikemen-GO keeps each controller with its own player in the
/// co-op modes and reads the continue screen's answer from player 1's.
fn select_mode(item: MainMenuOption, player: usize) -> Option<SelectMode> {
    let side = player;
    match item {
        MainMenuOption::Arcade => Some(SelectMode::Arcade { side }),
        MainMenuOption::Versus => Some(SelectMode::Versus),
        MainMenuOption::Watch => Some(SelectMode::Watch { side }),
        MainMenuOption::TeamVersus => Some(SelectMode::TeamVersus),
        MainMenuOption::TeamArcade => Some(SelectMode::TeamArcade { side }),
        MainMenuOption::TeamCoop => Some(SelectMode::TeamCoop { side: COOPERATIVE_SIDE }),
        MainMenuOption::Survival => Some(SelectMode::Survival { side }),
        MainMenuOption::SurvivalCoop => Some(SelectMode::SurvivalCoop { side: COOPERATIVE_SIDE }),
        MainMenuOption::Training => Some(SelectMode::Training { side }),
        _ => None,
    }
}

/// The title item a mode came from.
fn menu_item(mode: SelectMode) -> MainMenuOption {
    match mode {
        SelectMode::Versus => MainMenuOption::Versus,
        SelectMode::Arcade { .. } => MainMenuOption::Arcade,
        SelectMode::Watch { .. } => MainMenuOption::Watch,
        SelectMode::TeamVersus => MainMenuOption::TeamVersus,
        SelectMode::TeamArcade { .. } => MainMenuOption::TeamArcade,
        SelectMode::TeamCoop { .. } => MainMenuOption::TeamCoop,
        SelectMode::Survival { .. } => MainMenuOption::Survival,
        SelectMode::SurvivalCoop { .. } => MainMenuOption::SurvivalCoop,
        SelectMode::Training { .. } => MainMenuOption::Training,
    }
}

/// Plays a screen's music, or stops what plays when it names none.
pub(crate) fn play_or_stop(music: &Option<mugen_sounds::MusicDefinition>) -> GameEvent {
    match music {
        Some(music) => GameEvent::play_music(music.clone()),
        None => GameEvent::StopMusic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storyboard_that_follows_a_paused_one_starts_unpaused() {
        let mut state = GameState::new(1);
        state.screen = Screen::Storyboard(StoryboardScreen {
            kind: StoryboardKind::DefaultEnding,
            state: None,
        });
        state.paused = true;
        let ending = state.shown();
        // A step's tick ends the ending, and the credits follow.
        state.screen = Screen::Storyboard(StoryboardScreen {
            kind: StoryboardKind::Credits,
            state: None,
        });
        state.unpause_a_new_screen(ending);
        assert!(!state.paused);

        let credits = state.shown();
        state.paused = true;
        state.unpause_a_new_screen(credits);
        assert!(state.paused, "the same screen stays paused");
    }

    #[test]
    fn a_mode_is_played_on_the_choosers_side_but_the_coop_modes_on_the_first() {
        const SECOND_PLAYER: usize = 1;
        for player in [0, SECOND_PLAYER] {
            let side = player;
            let first = 0;
            assert_eq!(
                select_mode(MainMenuOption::Arcade, player),
                Some(SelectMode::Arcade { side })
            );
            assert_eq!(
                select_mode(MainMenuOption::Watch, player),
                Some(SelectMode::Watch { side })
            );
            assert_eq!(
                select_mode(MainMenuOption::TeamArcade, player),
                Some(SelectMode::TeamArcade { side })
            );
            assert_eq!(
                select_mode(MainMenuOption::TeamCoop, player),
                Some(SelectMode::TeamCoop { side: first }),
                "the co-op modes are the first side's, whoever chose them"
            );
            assert_eq!(
                select_mode(MainMenuOption::Survival, player),
                Some(SelectMode::Survival { side })
            );
            assert_eq!(
                select_mode(MainMenuOption::SurvivalCoop, player),
                Some(SelectMode::SurvivalCoop { side: first })
            );
            assert_eq!(
                select_mode(MainMenuOption::Training, player),
                Some(SelectMode::Training { side })
            );
            assert_eq!(select_mode(MainMenuOption::Versus, player), Some(SelectMode::Versus));
            assert_eq!(select_mode(MainMenuOption::Options, player), None);
        }
    }
}
