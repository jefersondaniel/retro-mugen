//! [`RetroMugenGame`]: loading, then the screens, one tick at a time: 60 a second, or a fight's rate.

use std::sync::Arc;
use std::time::Duration;

use mugen_file_system::FileCache;
use mugen_input::{FrameInput, InputLatch};
use mugen_screens::{CharacterReference, GameParameters, LargePortraitPlaces, MenuItem, OfferedRows, SelectCache};
use netplay::TransportDesk;

use crate::loading::{
    FightLoader, FightResources, FileNeed, LoadStep, MoveCatalogDesk, PortraitLoader, Progress, ReportedSelectOutcomes,
    SeatLoader, SelectCacheOutcome, SessionLoader, StoryboardStep, VersusSession, WhenMissing,
};
use crate::online::OnlinePlay;
use crate::saved_settings::settings_with_saved;
use crate::{
    GameData, GameEvent, GameState, LoadError, MemoryBudget, MotifLoader, MotifResources, PlayLog, Screen,
    SessionChange, ShownScreen, Storyboard, StoryboardArrival, StoryboardKind, TickClock, TICKS_PER_SECOND,
};

/// The storyboard the screen wants: what it is, and where its loading has got to.
#[derive(Default)]
struct StoryboardSlot {
    kind: Option<StoryboardKind>,
    loader: Option<StoryboardStep>,
    loaded: Option<Storyboard>,
    /// It can't be played.
    missing: bool,
}

impl StoryboardSlot {
    fn arrival(&self) -> StoryboardArrival<'_> {
        match (&self.loaded, self.missing) {
            (Some(storyboard), _) => StoryboardArrival::Loaded(storyboard),
            (None, true) => StoryboardArrival::Missing,
            (None, false) => StoryboardArrival::Waiting,
        }
    }
}

/// Shows the title's Online item when `offered`, from `hidden`, and else hides it there.
fn show_online_item(resources: &mut MotifResources, offered: bool, hidden: &mut Option<MenuItem>) {
    let items = &mut resources.motif.title.menu.items;
    let shown = items
        .iter()
        .position(|item| item.kind == mugen_screens::MainMenuOption::Online);
    match (offered, shown) {
        (false, Some(index)) => *hidden = Some(items.remove(index)),
        (true, None) => {
            if let Some(item) = hidden.take() {
                let order = |kind| mugen_screens::MainMenuOption::ALL.iter().position(|&each| each == kind);
                let place = items
                    .iter()
                    .take_while(|shown| order(shown.kind) < order(item.kind))
                    .count();
                items.insert(place, item);
            }
        }
        _ => {}
    }
}

/// The whole game, without its host engine.
pub struct RetroMugenGame {
    /// Files loading has asked for; the host fills it.
    pub files: FileCache,
    /// What loading has asked to have worked out of a fight's characters, their move catalogs
    /// and their rehearsals; the host takes each to a background worker and brings back what
    /// it comes to. Nothing here does that work: a host that can't closes the desk, saying
    /// why, and no fight starts.
    pub move_catalogs: MoveCatalogDesk,
    /// What online play asks of the network, and what the network brought back: the host carries
    /// it each frame, as it does `files`, once it has said it can
    /// ([`RetroMugenGame::set_online_transport_available`]).
    pub online: TransportDesk,
    /// The record of the matches played, for a host that keeps it.
    pub play_log: PlayLog,
    /// Whether the host was told of as one that can't work in the background.
    told_host_is_not_supported: bool,
    /// Loading, until it is done; then dropped, so nothing it held stays
    /// in memory twice.
    loader: Option<MotifLoader>,
    pub(crate) resources: Option<MotifResources>,
    /// What a versus session reads when it starts.
    session_loader: Option<SessionLoader>,
    /// What has been told of the files `select.def` names that couldn't be used, so a new
    /// session tells only of what changed.
    reported_select_outcomes: ReportedSelectOutcomes,
    /// Back at the title before the session loaded: it goes as soon as it ends,
    /// since dropping it now would leave its answers in the cache for good.
    session_abandoned: bool,
    /// Lives from the moment it is loaded until back at the title.
    pub(crate) session: Option<VersusSession>,
    /// The motif's select cache, when the session uses it: the portraits of the characters it
    /// holds are decoded from it each time select comes back. Lives as long as the session.
    select_cache: Option<Arc<SelectCache>>,
    /// What was last told of the select cache, so each session tells only of a change.
    reported_select_cache: Option<String>,
    portraits: Option<PortraitLoader>,
    /// What the next fight needs, while it loads.
    fight_loader: Option<FightLoader>,
    /// Lives from the moment it is loaded until the fight is over.
    pub(crate) fight: Option<FightResources>,
    /// Survival's next member of the computer's team, while it is read into its seat.
    seat_loader: Option<SeatLoader>,
    /// The seat and member that couldn't be read, which isn't tried again.
    failed_seat: Option<(usize, u32)>,
    /// Loading ended without what a fight needs.
    pub(crate) fight_failed: bool,
    /// The storyboard the screen wants, while it loads and while it plays.
    storyboard: StoryboardSlot,
    /// A fight's files let go of. Those that arrive late are dropped too, as long as
    /// answers are on their way.
    released_files: Vec<String>,
    clock: TickClock,
    /// How many ticks the last [`RetroMugenGame::update`] ran.
    ticks_in_last_update: u32,
    /// See [`RetroMugenGame::replayed_ticks_in_last_update`].
    replayed_ticks_in_last_update: u32,
    latch: InputLatch,
    /// The host has been asked for the saved settings.
    saved_settings_asked: bool,
    /// The settings saved last, as the host keeps them: what the host handed over, or what the
    /// game has saved since.
    pub(crate) saved_settings: Option<String>,
    /// Whether the host remaps controls itself, as the program last said.
    host_remaps_controls: bool,
    /// Whether the host carries [`RetroMugenGame::online`], as it last said.
    online_transport_available: bool,
    /// The service the host names in place of `mugen.cfg`'s `[Online] Service`.
    online_service_override: Option<String>,
    /// The title's Online item while online play isn't offered, to show again once it is.
    hidden_online_item: Option<MenuItem>,
    pub(crate) online_play: OnlinePlay,
    pub(crate) state: GameState,
    /// What the game's memory is planned from: a fight is checked against its sprites' share.
    memory_budget: MemoryBudget,
}

impl RetroMugenGame {
    /// `seed` starts the random generator: the host takes it from its clock.
    pub fn new(seed: i32) -> Self {
        Self {
            files: FileCache::new(),
            move_catalogs: MoveCatalogDesk::default(),
            play_log: PlayLog::default(),
            told_host_is_not_supported: false,
            loader: Some(MotifLoader::new()),
            resources: None,
            session_loader: None,
            reported_select_outcomes: ReportedSelectOutcomes::default(),
            session_abandoned: false,
            session: None,
            select_cache: None,
            reported_select_cache: None,
            portraits: None,
            fight_loader: None,
            fight: None,
            seat_loader: None,
            failed_seat: None,
            fight_failed: false,
            storyboard: StoryboardSlot::default(),
            released_files: Vec::new(),
            clock: TickClock::default(),
            ticks_in_last_update: 0,
            replayed_ticks_in_last_update: 0,
            latch: InputLatch::default(),
            saved_settings_asked: false,
            saved_settings: None,
            host_remaps_controls: false,
            online: TransportDesk::new(),
            online_transport_available: false,
            online_service_override: None,
            hidden_online_item: None,
            online_play: OnlinePlay::new(seed),
            state: GameState::new(seed),
            memory_budget: MemoryBudget::DEFAULT,
        }
    }

    /// Says whether the host remaps controls itself, as a frontend that owns the pads' layout
    /// does. The options screen then shows the pads always on, and their rows fixed. It is a
    /// fact of the host, which never changes during a run; a screen already open keeps what it
    /// was told.
    pub fn set_host_remaps_controls(&mut self, host_remaps_controls: bool) {
        self.host_remaps_controls = host_remaps_controls;
    }

    pub fn resources(&self) -> Option<&MotifResources> {
        self.resources.as_ref()
    }

    pub fn screen(&self) -> &Screen {
        &self.state.screen
    }

    pub fn state(&self) -> &GameState {
        &self.state
    }

    pub fn session(&self) -> Option<&VersusSession> {
        self.session.as_ref()
    }

    pub fn fight(&self) -> Option<&FightResources> {
        self.fight.as_ref()
    }

    /// Runs one frame: loading, then as many ticks as the frame covers, all with this frame's
    /// input. A tick lasts 1/60 s, or a tick at the settings' game speed while a fight shows;
    /// the screen shown when the frame starts picks it.
    pub fn update(&mut self, frame: Duration, input: FrameInput) -> Result<Vec<GameEvent>, LoadError> {
        let mut events = Vec::new();
        self.ticks_in_last_update = 0;
        self.online_play.add_time(frame);
        self.tell_of_a_host_not_supported(&mut events);
        self.online_update_began();
        let replayed_before = self.online_replayed_ticks();
        let ran = self.run_frame(frame, input, &mut events);
        self.online_update_ended();
        self.count_replayed_ticks(replayed_before);
        ran?;
        // Files the searches went on without, reported once each.
        let missing_files = self.files.take_missing_files();
        events.extend(
            missing_files
                .into_iter()
                .map(|missing| GameEvent::Warning(missing.to_string())),
        );
        Ok(events)
    }

    /// Tells, once, of a host that has said it can't work in the background: on the frame
    /// it says so, which is before anyone has chosen a fight that won't start.
    fn tell_of_a_host_not_supported(&mut self, events: &mut Vec<GameEvent>) {
        if self.told_host_is_not_supported {
            return;
        }
        if let Some(reason) = self.move_catalogs.closed_because() {
            let why = LoadError::NoBackgroundWork {
                reason: reason.to_string(),
            };
            events.push(GameEvent::HostNotSupported(why.to_string()));
            self.told_host_is_not_supported = true;
        }
    }

    fn run_frame(
        &mut self,
        frame: Duration,
        mut input: FrameInput,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), LoadError> {
        let mut loaded_now = false;
        if let Some(loader) = &mut self.loader {
            let progress = loader.poll(&mut self.files)?;
            let settings_key = match &progress {
                Progress::Waiting => loader.settings_key(),
                Progress::Done(resources) => Some(&resources.settings_key),
            };
            if let Some(key) = settings_key.filter(|_| !self.saved_settings_asked) {
                self.saved_settings_asked = true;
                events.push(GameEvent::SavedSettingsWanted(key.clone()));
            }
            let Progress::Done(mut resources) = progress else {
                return Ok(());
            };
            self.loader = None;
            let offered = self.online_play_offered_by(&resources);
            show_online_item(&mut resources, offered, &mut self.hidden_online_item);
            // The settings start as `mugen.cfg` writes them, with the saved ones over them.
            self.state.settings = settings_with_saved(&resources.config, self.saved_settings.as_deref(), events);
            // Before the first screen's music starts, so it starts at the settings' volume.
            events.push(GameEvent::VolumesChanged(self.state.settings.volumes));
            self.state.start_first_screen(&resources, events);
            self.resources = Some(resources);
            events.insert(0, GameEvent::Loaded);
            loaded_now = true;
        }
        self.poll_session_loader(events)?;
        self.poll_fight_loader(events);
        self.poll_seat_loader(events);
        self.poll_storyboard(events);
        self.drop_released_files();
        let ticks_per_second = self.resources.as_ref().map_or(TICKS_PER_SECOND, |resources| {
            self.state.ticks_per_second(&resources.config)
        });
        let mut ticks = self.clock.advance(frame, ticks_per_second);
        // The first screen isn't drawn yet: it runs from the next update, once it can be.
        if loaded_now {
            ticks = 0;
        }
        if ticks == 0 {
            self.latch.carry(input);
            if self.resources.is_some() {
                self.online_between_ticks(events);
            }
        }
        let mut ran = 0;
        while ran < ticks {
            let tick_input = self.latch.take(input);
            let was_menu = self
                .state
                .screen
                .shows_a_menu()
                .then(|| std::mem::discriminant(&self.state.screen));
            self.run_tick(tick_input, events);
            ran += 1;
            // What was first pressed counts on one tick only, however many the frame runs.
            input.first_pressed = None;
            // A menu screen just changed to isn't drawn yet: its ticks wait for the next update,
            // so nothing pressed reaches it unseen.
            let changed_to_menu =
                self.state.screen.shows_a_menu() && was_menu != Some(std::mem::discriminant(&self.state.screen));
            if changed_to_menu {
                break;
            }
        }
        self.ticks_in_last_update = ran;
        self.poll_portraits(events);
        Ok(())
    }

    /// How many ticks the last [`RetroMugenGame::update`] ran: none on a display frame shorter than a
    /// tick, or while loading. A frame in which none ran shows nothing new.
    pub fn ticks_in_last_update(&self) -> u32 {
        self.ticks_in_last_update
    }

    /// How many ticks the last [`update`](Self::update) or [`tick`](Self::tick) ran again in an
    /// online fight, because the other player's buttons came other than predicted.
    pub fn replayed_ticks_in_last_update(&self) -> u32 {
        self.replayed_ticks_in_last_update
    }

    /// Runs exactly one tick, whatever the rate. Hosts that pace ticks themselves can call this
    /// instead of [`RetroMugenGame::update`] once loading is done, and [`GameState::ticks_per_second`]
    /// gives the rate. Online play's clock moves on by one tick at that rate, where
    /// [`RetroMugenGame::update`] moves it on by the frame's real time.
    pub fn tick(&mut self, input: FrameInput, events: &mut Vec<GameEvent>) {
        let ticks_per_second = self.resources.as_ref().map_or(TICKS_PER_SECOND, |resources| {
            self.state.ticks_per_second(&resources.config)
        });
        self.online_play
            .add_time(Duration::from_secs(1) / ticks_per_second.max(1));
        self.online_update_began();
        let replayed_before = self.online_replayed_ticks();
        self.run_tick(input, events);
        self.online_update_ended();
        self.count_replayed_ticks(replayed_before);
    }

    /// How many ticks ran again since the online fight had run `before` again. A fight that
    /// began meanwhile counts from 0.
    fn count_replayed_ticks(&mut self, before: Option<u32>) {
        let after = self.online_replayed_ticks().unwrap_or(0);
        let before = before.filter(|before| *before <= after).unwrap_or(0);
        self.replayed_ticks_in_last_update = after - before;
    }

    /// One tick, the clocks already moved on.
    fn run_tick(&mut self, input: FrameInput, events: &mut Vec<GameEvent>) {
        if self.resources.is_some() {
            self.online_before_tick(events);
        }
        let Some(resources) = &self.resources else { return };
        let first_event = events.len();
        // An online fight waits for the other peer's start too, and one that can't load ends
        // the match instead.
        let match_loaded = match self.state.online {
            Some(_) => self.online_fight_may_start(),
            None => self.fight.is_some() || self.fight_failed,
        };
        let data = GameData {
            resources,
            session: self.session.as_ref(),
            match_loaded,
            fight: self.fight.as_ref(),
            storyboard: self.storyboard.arrival(),
            saved_settings: self.saved_settings.as_deref(),
            host_remaps_controls: self.host_remaps_controls,
            offered_option_rows: self.offered_option_rows(),
        };
        let change = self.state.tick(data, input, events);
        // While what the fight was read from is still here.
        self.play_log.watch(&self.state, self.fight.as_ref(), input, events);
        let logo_finished = events[first_event..].contains(&GameEvent::LogoFinished);
        self.follow_saved_settings(&events[first_event..]);
        if let Some(change) = change {
            self.follow_session_change(change, events);
        }
        self.online_after_tick(events);
        if logo_finished {
            self.release_logo();
        }
        self.follow_storyboard(events);
    }

    /// Loads or lets go of what `change` says.
    pub(crate) fn follow_session_change(&mut self, change: SessionChange, events: &mut Vec<GameEvent>) {
        match change {
            SessionChange::Start => self.start_session(),
            SessionChange::End => self.end_session(events),
            SessionChange::LoadFight(parameters) => self.start_fight_loading(parameters, events),
            SessionChange::ReleaseFight => self.release_fight(events),
            SessionChange::FightStarted => self.release_portraits(events),
            SessionChange::MatchOver => self.end_match(events),
            SessionChange::NextMatch(parameters) => {
                self.end_match(events);
                self.start_fight_loading(parameters, events);
            }
            SessionChange::Online(change) => self.follow_online_change(change, events),
        }
    }

    /// Plans the game's memory from `budget`, as the program's views do: a fight's characters
    /// are checked against what their largest sprites may take.
    pub fn set_memory_budget(&mut self, budget: MemoryBudget) {
        self.memory_budget = budget;
    }

    /// Says whether the host carries [`RetroMugenGame::online`] to a network: online play is offered
    /// only when it does, a service is named and the build knows its engine version. A fact of the
    /// host, said before the first frame; off until then.
    pub fn set_online_transport_available(&mut self, available: bool) {
        self.online_transport_available = available;
        self.refresh_online_item();
    }

    /// Names the online service in place of `mugen.cfg`'s `[Online] Service`, or, with `None`,
    /// lets `mugen.cfg` name it. Said before the first frame.
    pub fn set_online_service(&mut self, service: Option<String>) {
        self.online_service_override = service.filter(|service| !service.is_empty());
        self.refresh_online_item();
    }

    /// The online service's address, as the host named it or `mugen.cfg` does, once `mugen.cfg`
    /// has loaded: where the host carries the desk's lobby requests.
    pub fn online_service(&self) -> Option<&str> {
        self.online_service_override.as_deref().or_else(|| {
            self.resources
                .as_ref()
                .and_then(|resources| resources.config.online_service.as_deref())
        })
    }

    /// Whether online play is offered: a service is named, the host carries the desk, and the
    /// build knows its engine version.
    pub fn online_play_offered(&self) -> bool {
        self.online_service().is_some() && self.online_transport_available && crate::online::engine_version().is_some()
    }

    /// Which of the options' rows that only some games have this one has: the screen the player
    /// opens has them, and the host makes its view with them.
    pub fn offered_option_rows(&self) -> OfferedRows {
        OfferedRows {
            online_statistics: self.online_play_offered(),
        }
    }

    /// The same as [`online_play_offered`](Self::online_play_offered), for the resources that just
    /// loaded.
    fn online_play_offered_by(&self, resources: &MotifResources) -> bool {
        let service = self
            .online_service_override
            .as_deref()
            .or(resources.config.online_service.as_deref());
        service.is_some() && self.online_transport_available && crate::online::engine_version().is_some()
    }

    /// Shows the title's Online item when online play is offered, and hides it when not.
    fn refresh_online_item(&mut self) {
        let offered = self.online_play_offered();
        if let Some(resources) = &mut self.resources {
            show_online_item(resources, offered, &mut self.hidden_online_item);
        }
    }

    /// The host's answer to [`GameEvent::SavedSettingsWanted`]: the text saved under its key, or
    /// nothing. Loading always ends later, and the settings it starts with are then read from it.
    /// Handed over once loading has ended, it is read at once, as loading the saved settings
    /// again does, and the events that follow are returned.
    pub fn use_saved_settings(&mut self, text: Option<String>) -> Vec<GameEvent> {
        self.saved_settings = text;
        let mut events = Vec::new();
        if let Some(resources) = &self.resources {
            self.state
                .load_settings(resources, self.saved_settings.as_deref(), &mut events);
        }
        events
    }

    /// The settings saved last, as the host keeps them.
    pub fn saved_settings(&self) -> Option<&str> {
        self.saved_settings.as_deref()
    }

    /// What the host's storage holds after a Save it refused, so Load gives back what is really
    /// kept rather than the text it was asked to keep.
    pub fn keep_saved_settings(&mut self, text: Option<String>) {
        self.saved_settings = text;
    }

    /// Keeps what the host is asked to save, or to forget, as what is saved.
    pub(crate) fn follow_saved_settings(&mut self, events: &[GameEvent]) {
        for event in events {
            match event {
                GameEvent::SaveSettings { text, .. } => self.saved_settings = Some(text.clone()),
                GameEvent::ForgetSavedSettings(_) => self.saved_settings = None,
                _ => {}
            }
        }
    }

    /// Starts loading the storyboard the screen now wants, and lets go of the one it no longer
    /// does.
    fn follow_storyboard(&mut self, events: &mut Vec<GameEvent>) {
        let wanted = self.state.wanted_storyboard();
        if wanted == self.storyboard.kind {
            return;
        }
        if let Some(storyboard) = self.storyboard.loaded.take() {
            self.released_files.extend(storyboard.file_paths());
            events.push(GameEvent::StoryboardReleased);
        }
        if let Some(loader) = self.storyboard.loader.take() {
            self.released_files.extend(loader.file_paths());
        }
        self.storyboard = StoryboardSlot {
            kind: wanted,
            ..StoryboardSlot::default()
        };
        let Some(kind) = wanted else { return };
        let resources = self
            .resources
            .as_ref()
            .expect("storyboards play once the motif has loaded");
        let select = self.session.as_ref().map(|session| &session.data);
        let Some(candidates) = kind.candidates(&resources.motif, select) else {
            self.storyboard.missing = true;
            return;
        };
        self.files.forget_failures();
        let need = FileNeed::new(format!("the storyboard {kind:?}"), candidates, WhenMissing::Skip);
        self.storyboard.loader = Some(StoryboardStep::new(Some(need), &resources.config.language));
    }

    fn poll_storyboard(&mut self, events: &mut Vec<GameEvent>) {
        let Some(loader) = &mut self.storyboard.loader else {
            return;
        };
        match loader.poll(&mut self.files) {
            Ok(Progress::Waiting) => {}
            Ok(Progress::Done(storyboard)) => {
                // What was read is the storyboard's now: its files go when it does.
                self.storyboard.loader = None;
                match storyboard {
                    Some(storyboard) => {
                        self.storyboard.loaded = Some(storyboard);
                        events.push(GameEvent::StoryboardLoaded);
                    }
                    None => self.storyboard.missing = true,
                }
            }
            Err(error) => {
                events.push(GameEvent::Warning(format!("a storyboard is skipped: {error}")));
                if let Some(loader) = self.storyboard.loader.take() {
                    self.released_files.extend(loader.file_paths());
                }
                self.storyboard.missing = true;
            }
        }
    }

    /// The storyboard playing between screens, once it has loaded.
    pub fn storyboard(&self) -> Option<&Storyboard> {
        self.storyboard.loaded.as_ref()
    }

    /// Starts reading what a session needs. A failed fetch is tried again: it may
    /// have been temporary, and this is a new session.
    fn start_session(&mut self) {
        self.session_abandoned = false;
        if self.session_loader.is_some() {
            return;
        }
        let resources = self.resources.as_ref().expect("the title screen runs on the motif");
        self.files.forget_failures();
        self.session_loader = Some(SessionLoader::new(&resources.config, &resources.motif));
    }

    fn end_session(&mut self, events: &mut Vec<GameEvent>) {
        self.session_abandoned = self.session_loader.is_some();
        self.release_fight(events);
        self.session = None;
        self.select_cache = None;
        self.portraits = None;
        self.files.forget_ranges();
        events.push(GameEvent::VersusSessionEnded);
    }

    /// Starts reading what a fight on the chosen stage needs.
    fn start_fight_loading(&mut self, parameters: GameParameters, events: &mut Vec<GameEvent>) {
        self.release_fight(events);
        let resources = self.resources.as_ref().expect("the select screen runs on the motif");
        let session = self.session.as_ref().expect("the select screen runs inside a session");
        self.files.forget_failures();
        let survival = self.state.survival.as_ref();
        // An online match's stage zooms out as both peers agreed, whatever this game's own
        // `mugen.cfg` says, so that both run the same camera.
        let forced_stage_zoom_out = self
            .online_play
            .agreed_rules()
            .map_or(resources.config.forced_stage_zoom_out, |rules| {
                rules.forced_stage_zoom_out
            });
        self.fight_loader = Some(FightLoader::new(
            resources,
            &session.data,
            &parameters,
            survival,
            self.memory_budget.largest_fight_sprites(),
            forced_stage_zoom_out,
        ));
    }

    /// What a fight needs goes, loaded or on its way.
    fn release_fight(&mut self, events: &mut Vec<GameEvent>) {
        self.fight_failed = false;
        self.failed_seat = None;
        if let Some(loader) = self.fight_loader.take() {
            self.released_files.extend(loader.file_paths());
        }
        if let Some(loader) = self.seat_loader.take() {
            self.released_files.extend(loader.file_paths());
        }
        // Whatever catalogs those loaders waited for, nobody does now.
        self.move_catalogs.let_go();
        if let Some(fight) = self.fight.take() {
            self.released_files.extend(fight.all_file_paths().cloned());
            events.push(GameEvent::FightReleased);
        }
    }

    /// Reads into its seat the member of survival's computer team that the run has drawn and the
    /// fight's characters don't hold yet, one at a time. Once read, it takes the seat, the files
    /// of the member before go, and the host makes its images. A member the run no longer wants
    /// in that seat by then, as after a rollback, is let go of and the seat read again.
    fn poll_seat_loader(&mut self, events: &mut Vec<GameEvent>) {
        let (Some(fight), Some(run)) = (&mut self.fight, &self.state.survival) else {
            return;
        };
        if self.seat_loader.is_none() {
            let wanted = (0..run.seats.len()).find_map(|seat| {
                let seated = run.seats[seat]?;
                let tried = self.failed_seat == Some((seat, seated.number));
                (!fight.seat_holds(seat, seated.number) && !tried).then_some((seat, seated))
            });
            let (Some((seat, seated)), Some(resources), Some(session)) = (wanted, &self.resources, &self.session)
            else {
                return;
            };
            self.files.forget_failures();
            self.seat_loader = Some(SeatLoader::new(resources, &session.data, fight, seat, seated));
        }
        let loader = self.seat_loader.as_mut().expect("just started");
        match loader.poll(&mut self.files, &mut self.move_catalogs) {
            Ok(Progress::Waiting) => {}
            Ok(Progress::Done(mut loaded)) => {
                self.seat_loader = None;
                let still_wanted = run.seats[loaded.seat].is_some_and(|seated| seated.number == loaded.number);
                if !still_wanted {
                    self.released_files.extend(loaded.file_paths);
                    return;
                }
                events.extend(std::mem::take(&mut loaded.warnings).into_iter().map(GameEvent::Warning));
                let (sprites, released) = fight.seat_member(loaded);
                // Room for the member's cells and commands now, so that no tick of the fight
                // allocates for it.
                if let Screen::Fight(combat) = &mut self.state.screen {
                    combat.fight.make_room(&fight.data());
                }
                self.released_files.extend(released);
                events.push(GameEvent::FightCharactersArrived(sprites));
            }
            Err(error) => {
                // The fight waits for a member that can't be read, on a broken install, until Esc
                // leaves it.
                events.push(GameEvent::Warning(format!(
                    "survival's next opponent can't be read: {error}"
                )));
                if let Some(loader) = self.seat_loader.take() {
                    self.failed_seat = Some((loader.seat(), loader.number()));
                    self.released_files.extend(loader.file_paths());
                }
            }
        }
    }

    fn poll_fight_loader(&mut self, events: &mut Vec<GameEvent>) {
        let Some(loader) = &mut self.fight_loader else {
            return;
        };
        match loader.poll(&mut self.files, &mut self.move_catalogs) {
            Ok(Progress::Waiting) => {}
            Ok(Progress::Done(fight)) => {
                self.fight_loader = None;
                events.extend(fight.warnings.into_iter().map(GameEvent::Warning));
                self.fight = Some(fight.resources);
                events.push(GameEvent::FightLoaded(fight.sprites));
            }
            Err(error) => {
                events.push(GameEvent::Warning(format!("the fight can't start: {error}")));
                self.release_fight(events);
                self.fight_failed = true;
            }
        }
    }

    /// Lets go of the files of a fight that is over, as their answers arrive.
    fn drop_released_files(&mut self) {
        for path in &self.released_files {
            self.files.release(path);
        }
        if !self.files.is_waiting() {
            self.released_files.clear();
        }
    }

    /// After a match: the fight goes, and portraits are read again as cursors come to them. After
    /// an online one that ended before its fight, those the host holds are still what it was told
    /// of: their reader goes on, and lets go of them as it would have.
    fn end_match(&mut self, events: &mut Vec<GameEvent>) {
        self.release_fight(events);
        if let (Some(session), None) = (&self.session, &self.portraits) {
            self.portraits = Some(self.portrait_loader(session));
        }
    }

    /// Reads a session's portraits, the victory screen's among them.
    fn portrait_loader(&self, session: &VersusSession) -> PortraitLoader {
        let sprites = self
            .resources
            .as_ref()
            .map(|resources| resources.motif.portrait_sprites)
            .unwrap_or_default();
        PortraitLoader::new(&session.data, &sprites, self.select_cache.as_ref())
    }

    /// Portraits don't show during a fight.
    fn release_portraits(&mut self, events: &mut Vec<GameEvent>) {
        self.portraits = None;
        self.files.forget_ranges();
        events.push(GameEvent::PortraitsReleased);
    }

    fn poll_session_loader(&mut self, events: &mut Vec<GameEvent>) -> Result<(), LoadError> {
        let Some(loader) = &mut self.session_loader else {
            return Ok(());
        };
        let progress = loader.poll(&mut self.files)?;
        if let Progress::Done(session) = progress {
            let reported = self.reported_select_outcomes.report(loader.take_outcomes());
            events.extend(reported.into_iter().map(GameEvent::Warning));
            let select_cache = loader.take_select_cache();
            if let Some(message) = select_cache.as_ref().and_then(SelectCacheOutcome::message) {
                if self.reported_select_cache.as_ref() != Some(&message) {
                    events.push(GameEvent::Warning(message.clone()));
                    self.reported_select_cache = Some(message);
                }
            }
            self.session_loader = None;
            if !std::mem::take(&mut self.session_abandoned) {
                self.select_cache = select_cache.as_ref().and_then(SelectCacheOutcome::cache).cloned();
                self.portraits = Some(self.portrait_loader(&session));
                self.session = Some(session);
            }
        }
        Ok(())
    }

    fn poll_portraits(&mut self, events: &mut Vec<GameEvent>) {
        let (Some(portraits), Some(session)) = (&mut self.portraits, &self.session) else {
            return;
        };
        let needed = self.state.needed_portraits(session);
        let mut changes = Vec::new();
        portraits.poll(&mut self.files, &needed, &mut changes);
        portraits.poll_victory(&mut self.files, self.state.victory_character(), &mut changes);
        events.extend(changes.into_iter().map(GameEvent::Portrait));
    }

    /// The host holds `character`'s large portraits in `places`, and in no others. It says so after
    /// each [`PortraitChange`](crate::PortraitChange), as one image may serve more places than the
    /// portrait was read for, and stay when some of them are let go of: it isn't read again for
    /// those. Without a word from the host, it is.
    pub fn large_portraits_held(&mut self, character: CharacterReference, places: LargePortraitPlaces) {
        if let Some(portraits) = &mut self.portraits {
            portraits.large_portraits_held(character, places);
        }
    }

    /// The logo doesn't show again: its files are let go of, those in the cache too.
    fn release_logo(&mut self) {
        let Some(resources) = &mut self.resources else { return };
        let Some(logo) = resources.logo.take() else { return };
        for path in logo.file_paths() {
            self.files.release(&path);
        }
    }

    /// Whether Pause has stopped the screen shown, when it isn't a fight: the host shows the word
    /// PAUSE over it. A fight says so itself
    /// ([`CombatScreenState::paused`](crate::CombatScreenState::paused)).
    pub fn screen_paused(&self) -> bool {
        self.state.paused
    }

    pub fn shown_screen(&self) -> ShownScreen<'_> {
        let Some(resources) = &self.resources else {
            return ShownScreen::Loading;
        };
        let session = self.session.as_ref();
        match &self.state.screen {
            Screen::Loading => ShownScreen::Loading,
            Screen::Logo(state) => ShownScreen::Logo {
                resources,
                storyboard: resources.logo.as_ref().expect("the logo screen has a logo"),
                state,
            },
            Screen::Title(state) => ShownScreen::Title { resources, state },
            Screen::Options(state) => ShownScreen::Options {
                resources,
                state,
                settings: &self.state.settings,
            },
            Screen::WaitingForSelect(animation) => ShownScreen::WaitingForSelect { resources, animation },
            Screen::Select(state) => ShownScreen::Select {
                resources,
                session: session.expect("the select screen runs inside a session"),
                state,
            },
            Screen::Versus(state) => ShownScreen::Versus {
                resources,
                session: session.expect("the versus screen runs inside a session"),
                state,
            },
            Screen::Fight(state) => ShownScreen::Fight {
                resources,
                fight: self.fight.as_ref().expect("the fight screen runs on what it loaded"),
                state,
            },
            Screen::Victory(screen) => ShownScreen::Victory {
                resources,
                session: session.expect("the victory screen runs inside a session"),
                state: &screen.state,
            },
            Screen::Storyboard(screen) => ShownScreen::Storyboard {
                resources,
                kind: &screen.kind,
                storyboard: self.storyboard.loaded.as_ref(),
                state: screen.state.as_ref(),
            },
            Screen::Online(screen) => ShownScreen::Online {
                resources,
                view: &screen.view,
            },
            Screen::WaitingForFight(_) => ShownScreen::Blank,
            Screen::Quit => ShownScreen::Quit,
        }
    }
}
