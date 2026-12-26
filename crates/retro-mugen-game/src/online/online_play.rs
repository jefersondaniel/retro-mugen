//! [`OnlinePlay`]: online play in the game's flow, from the title's Online item through the
//! lobby, the select screen, loading, the fight under its session and what comes after, to the
//! online menu again.
//!
//! The game's state holds the screens; this holds what can't be part of it, the match flow and
//! the loading of a match's entries, and moves both on each tick: before it, what the desk brought
//! goes where it belongs; after it, what the person here did goes on the desk.

use std::time::Duration;

use mugen_random::Random;
use mugen_screens::{
    CellPosition, CharacterReference, ComputerSettings, MainMenuOption, SelectMemory, SelectMode, SelectScreenState,
    SelectedCharacter, StageBag, StageChoice, StageChooser, StageReference,
};
use netplay::rollback::DEFAULT_NOTICE_MILLISECONDS;
use netplay::{
    AfterChoice, AfterOutcome, DatagramReceipt, EndReason, MatchDescription, MatchEvent, MatchFlow, MatchFlowSetup,
    MatchPhase, MatchSeat, PeerKind, Pick, ReplayRecord, SessionEvent, SessionStatistics, TransportEvent,
    TransportRequest, WIRE_PROTOCOL_VERSION,
};
use netplay_protocol::{LobbyReply, MatchKey, Seat};

use super::online_match::{
    character_of, describe_match, loaded_digests, match_parameters, match_paths, match_result, palette_of, pick_of,
    quick_match_stage, resolve_palettes, starting_digest, starting_fight,
};
use super::online_messages::{end_lines, failure_lines, out_of_sync_lines, refusal_lines};
use super::online_screen::{
    bot_line, bot_notice_view, fight_overlay, follow_items, leave_match_view, opponent_quiet_view, OnlinePage,
    OnlineScreen, OnlineScreenAction, AFTER_CHANGE_CHARACTERS, AFTER_ITEMS, AFTER_REMATCH, LEAVE_MATCH_LEAVE,
    MENU_CREATE_ROOM, MENU_JOIN_ROOM, MENU_QUICK_MATCH, NOTICE_ACCEPT,
};
use super::online_texts::*;
use super::out_of_sync_report::out_of_sync_report;
use super::play_clock::{OnlineClock, PlayClock};
use super::{
    engine_version, match_key, GameLayout, GameManifest, GameManifestLoader, MatchEntries, MatchEntriesLoader,
    OnlineChange, OnlineCombat, OnlineFight, OnlineRules, OnlineSeating, OnlineView, LOCAL_DEVICE,
};
use crate::game_state::play_or_stop;
use crate::loading::{LoadStep, Progress};
use crate::saved_settings::settings_with_saved;
use crate::{GameEvent, RetroMugenGame, Screen, SessionChange};

/// Our rule for an online fight, where Start can't pause: hold it for a second to ask to leave.
const START_HOLD_TIME: Duration = Duration::from_secs(1);
/// The first match of a connection is 1; each later one is one more.
const FIRST_MATCH_SEQUENCE: u32 = 1;
/// How long a farewell to the peer, a leave or a refusal, is waited for to leave the desk before
/// the transport is closed anyway: a transport that can't carry it shouldn't hold the game.
const FAREWELL_TIMEOUT: Duration = Duration::from_secs(2);
/// The most one frame moves online play's clock on: a frame held up here, by a slow load or a
/// window put aside, isn't the peer's silence. It is the session's notice time: one such frame
/// can show that the other player has gone quiet, never lose them.
const LONGEST_FRAME: Duration = Duration::from_millis(DEFAULT_NOTICE_MILLISECONDS);
/// The longest seat 0's versus screen shows once both peers loaded the same match: a motif's
/// screen can last longer than seat 1 waits for the start.
const LONGEST_VERSUS_WAIT: Duration = Duration::from_secs(30);
/// What the stage cursor on Random is sent as: no stage has that place.
const RANDOM_STAGE_CURSOR: u32 = u32::MAX;

/// Online play's part of the game, outside its state.
pub(crate) struct OnlinePlay {
    /// Online play's clock: the frames' lengths added up since the game started, or, when the host
    /// gave one, its clock, read as the time is needed. Nothing else reads a clock.
    clock: PlayClock,
    /// When the host's transport last brought in what came, on online play's clock: when a datagram
    /// the next tick takes was received. None when the host does not say.
    brought_in_at: Option<Duration>,
    /// The time, on the fight's clock, a datagram taken from the desk is received at.
    datagrams_received_milliseconds: u64,
    /// The online fight's statistics as its last tick left them, kept for the update in which the
    /// fight goes.
    latest_fight_statistics: Option<SessionStatistics>,
    /// The statistics of an online fight that went during the last update.
    ended_fight_statistics: Option<SessionStatistics>,
    /// What a seat 0 draws a match's seed from, and what seeds the screens of a match on this
    /// machine: the menus' generator is left as offline play had it.
    random: Random,
    /// Between the title's Online item and back at the title.
    open: bool,
    manifest_loader: Option<GameManifestLoader>,
    /// Worked out once, the first time online play is opened, and kept.
    manifest: Option<GameManifest>,
    key: Option<MatchKey>,
    /// A lobby request was made and the transport not left since.
    transport_open: bool,
    /// The transport is to be left once the flow's farewell has left the desk, waited for since
    /// then.
    leaving_since: Option<Duration>,
    /// The seat the lobby gave, until the transport is left.
    seat: Option<(MatchSeat, bool)>,
    /// Made once the peer is connected; kept after it ends, until the transport is left, for its
    /// farewell to go.
    flow: Option<MatchFlow>,
    online_match: Option<OnlineMatch>,
    /// Over the fight: the choice Esc or a hold of Start opens.
    leave_choice: Option<OnlineView>,
    /// Over the fight: the other player has gone quiet.
    opponent_quiet: Option<OnlineView>,
}

/// One connection's matches.
struct OnlineMatch {
    seat: MatchSeat,
    quick_match: bool,
    rules: Option<OnlineRules>,
    /// What of the local choices has gone to the peer.
    sent_cursor: Option<u32>,
    sent_pick: bool,
    sent_stage_cursor: Option<u32>,
    sent_stage: bool,
    /// Seat 0: what a stage left to chance is drawn from, so that the connection's matches go
    /// through every offered stage before one comes again.
    stage_bag: StageBag,
    /// Seat 0: the sequence of the next match it describes.
    next_sequence: u32,
    agreed: Option<AgreedMatch>,
    /// The last match agreed, which a rematch plays again.
    last_description: Option<MatchDescription>,
    own_after: Option<AfterChoice>,
    peer_after: Option<AfterChoice>,
    out_of_sync_reported: bool,
    /// When the peer greeted as a bot: the line saying so, and the view over its fights, made
    /// once.
    bot_line: Option<String>,
    bot_notice: Option<OnlineView>,
}

/// The match both peers agreed on, from its loading to its result.
struct AgreedMatch {
    description: MatchDescription,
    parameters: mugen_screens::GameParameters,
    rules: OnlineRules,
    character_paths: [String; 2],
    stage_path: String,
    entries_loader: Option<MatchEntriesLoader>,
    entries: Option<MatchEntries>,
    loaded_sent: bool,
    /// When the peer was found to have loaded what this peer did, on online play's clock.
    peer_loaded_at: Option<Duration>,
    /// The fight ran once more before it went, for its session's last word.
    last_word_taken: bool,
    started: bool,
    /// When the fight's first tick ran, on online play's clock.
    fight_began: Option<Duration>,
    /// A press on the local pad during this fight, kept until Start is let go.
    start_pressed_at: Option<Duration>,
    replay: Option<ReplayRecord>,
    result_sent: bool,
    /// The peer's result came and is the same: the fight goes once one more tick's report has
    /// nothing that ends the match otherwise.
    peer_result_equal: bool,
}

impl OnlinePlay {
    pub(crate) fn new(seed: i32) -> Self {
        Self {
            clock: PlayClock::new(LONGEST_FRAME),
            brought_in_at: None,
            datagrams_received_milliseconds: 0,
            latest_fight_statistics: None,
            ended_fight_statistics: None,
            random: Random::new(seed),
            open: false,
            manifest_loader: None,
            manifest: None,
            key: None,
            transport_open: false,
            leaving_since: None,
            seat: None,
            flow: None,
            online_match: None,
            leave_choice: None,
            opponent_quiet: None,
        }
    }

    /// Moves the clock on by a frame, of no more than [`LONGEST_FRAME`], or by what the host's
    /// clock says passed.
    pub(crate) fn add_time(&mut self, frame: Duration) {
        self.clock.add_frame(frame);
    }

    /// The time on online play's clock, as it was last moved on.
    fn elapsed(&self) -> Duration {
        self.clock.elapsed()
    }

    fn now_milliseconds(&self) -> u64 {
        self.elapsed().as_millis() as u64
    }

    /// A fresh seed: two draws make its 64 bits.
    fn new_seed(&mut self) -> u64 {
        let high = self.random.random() as u32;
        let low = self.random.random() as u32;
        (u64::from(high) << u32::BITS) | u64::from(low)
    }

    fn agreed(&self) -> Option<&AgreedMatch> {
        self.online_match.as_ref()?.agreed.as_ref()
    }

    /// The rules of the match both peers agreed on, while there is one.
    pub(crate) fn agreed_rules(&self) -> Option<&OnlineRules> {
        self.agreed().map(|agreed| &agreed.rules)
    }

    fn agreed_mut(&mut self) -> Option<&mut AgreedMatch> {
        self.online_match.as_mut()?.agreed.as_mut()
    }
}

impl OnlineMatch {
    fn new(seat: MatchSeat, quick_match: bool) -> Self {
        Self {
            seat,
            quick_match,
            rules: None,
            sent_cursor: None,
            sent_pick: false,
            sent_stage_cursor: None,
            sent_stage: false,
            stage_bag: StageBag::default(),
            next_sequence: FIRST_MATCH_SEQUENCE,
            agreed: None,
            last_description: None,
            own_after: None,
            peer_after: None,
            out_of_sync_reported: false,
            bot_line: None,
            bot_notice: None,
        }
    }
}

impl RetroMugenGame {
    /// What the session of the online fight on the screen has measured, or nothing outside an
    /// online fight.
    pub fn online_statistics(&self) -> Option<SessionStatistics> {
        let Screen::Fight(state) = &self.state.screen else {
            return None;
        };
        state.online.as_ref().map(|online| *online.fight.statistics())
    }

    /// The same, only while the options' Online Statistics is on: what the line along the bottom
    /// of an online fight is worked out from. Nothing otherwise, so a program measures nothing
    /// for it.
    pub fn shown_online_statistics(&self) -> Option<SessionStatistics> {
        if !self.state.settings.online_statistics_shown {
            return None;
        }
        self.online_statistics()
    }

    /// The statistics of the online fight that went during the last update, as its last tick
    /// left them: what [`online_statistics`](Self::online_statistics), which says nothing once the
    /// fight is gone, would have said after that update.
    pub fn ended_online_fight_statistics(&self) -> Option<SessionStatistics> {
        self.online_play.ended_fight_statistics
    }

    /// From now on online play's clock follows `clock`, the host's, read whenever online play needs
    /// the time, so that it moves within a frame. Each step is still at most the longest frame. A
    /// host that gives it calls [`online_transport_carried`](Self::online_transport_carried) too.
    pub fn set_online_clock(&mut self, clock: Box<dyn OnlineClock>) {
        self.online_play.clock.follow_host(clock);
    }

    /// The host's transport has just brought in what came: a datagram the game takes from the desk
    /// before the next call is taken as received now, not when a tick gets to it. For a host that
    /// gave online play its clock, right after each carry.
    pub fn online_transport_carried(&mut self) {
        self.online_play.clock.catch_up();
        self.online_play.brought_in_at = Some(self.online_play.elapsed());
    }

    /// Starts the recent peaks of [`online_statistics`](Self::online_statistics) again, for a
    /// host that reports every few seconds.
    pub fn restart_online_recent_peaks(&mut self) {
        if let Screen::Fight(state) = &mut self.state.screen {
            if let Some(online) = &mut state.online {
                online.fight.restart_recent_peaks();
            }
        }
    }

    /// The ticks run again of the online fight on the screen so far, for
    /// [`replayed_ticks_in_last_update`](Self::replayed_ticks_in_last_update).
    pub(crate) fn online_replayed_ticks(&self) -> Option<u32> {
        let shown = match &self.state.screen {
            Screen::Fight(state) => state.online.as_ref(),
            _ => None,
        };
        match shown {
            Some(online) => Some(online.fight.statistics().corrections.ticks),
            // A fight that went during the update counts as it was left.
            None => self
                .online_play
                .ended_fight_statistics
                .map(|statistics| statistics.corrections.ticks),
        }
    }

    /// Before an update's frame runs: no online fight has gone during it yet.
    pub(crate) fn online_update_began(&mut self) {
        self.online_play.ended_fight_statistics = None;
    }

    /// After an update's frame ran: an online fight that went during it leaves its statistics
    /// as its last tick left them.
    pub(crate) fn online_update_ended(&mut self) {
        let fight_shown = matches!(&self.state.screen, Screen::Fight(state) if state.online.is_some());
        if !fight_shown {
            self.online_play.ended_fight_statistics = self.online_play.latest_fight_statistics.take();
        }
    }

    /// Keeps what the online fight's session measured, after a tick it ran.
    fn keep_fight_statistics(&mut self) {
        if let Screen::Fight(state) = &self.state.screen {
            if let Some(online) = &state.online {
                self.online_play.latest_fight_statistics = Some(*online.fight.statistics());
            }
        }
    }

    /// What shows over the fight of an online match, if anything: the choice to leave it, or
    /// that the other player has gone quiet.
    pub fn online_overlay(&self) -> Option<&OnlineView> {
        if !matches!(self.state.screen, Screen::Fight(_)) {
            return None;
        }
        let play = &self.online_play;
        let bot_notice = play
            .online_match
            .as_ref()
            .and_then(|online_match| online_match.bot_notice.as_ref());
        let began = play.agreed().and_then(|agreed| agreed.fight_began);
        let fight_time = began.map(|began| play.elapsed().saturating_sub(began));
        fight_overlay(
            play.leave_choice.as_ref(),
            play.opponent_quiet.as_ref(),
            bot_notice,
            fight_time,
        )
    }

    /// Whether the fight of an online match can start: it has loaded, both peers compared what
    /// they loaded, and the start has passed.
    pub(crate) fn online_fight_may_start(&self) -> bool {
        let prepared = self
            .state
            .online
            .as_ref()
            .is_some_and(|online| online.prepared_fight.is_some());
        let started = self.online_play.agreed().is_some_and(|agreed| agreed.started);
        prepared && started && self.fight.is_some()
    }

    /// What a screen of online play asks for.
    pub(crate) fn follow_online_change(&mut self, change: OnlineChange, events: &mut Vec<GameEvent>) {
        match change {
            OnlineChange::Opened => self.open_online_play(),
            OnlineChange::SelectFinished => {
                self.state.screen = Screen::Online(OnlineScreen::waiting_for_match());
            }
            OnlineChange::Left => self.leave_online_match(events),
            OnlineChange::VictoryOver => self.show_after_match(),
        }
    }

    fn open_online_play(&mut self) {
        let play = &mut self.online_play;
        play.open = true;
        if play.manifest.is_none() && play.manifest_loader.is_none() {
            play.manifest_loader = Some(GameManifestLoader::new());
        }
        self.state.screen = Screen::Online(OnlineScreen::preparing());
        self.follow_session_change(SessionChange::Start, &mut Vec::new());
    }

    /// Back to the title, Online selected: the session goes, and so does the transport.
    fn close_online_play(&mut self, events: &mut Vec<GameEvent>) {
        self.drop_online_match(events);
        self.leave_transport_now();
        self.online_play.open = false;
        self.online_play.manifest_loader = None;
        self.follow_session_change(SessionChange::End, events);
        if let Some(resources) = &self.resources {
            self.state.start_title(resources, MainMenuOption::Online, events);
        }
    }

    /// Before the tick: the manifest works on, what the desk brought goes where it belongs, the
    /// flow is told the time, and a match's loading goes on.
    pub(crate) fn online_before_tick(&mut self, events: &mut Vec<GameEvent>) {
        if !self.online_play.open {
            // A transport left on the way out, on a desk that couldn't take it then, is left now.
            self.leave_transport_now();
            return;
        }
        self.poll_manifest(events);
        let now = self.take_transport_events(events);
        if let Some(flow) = &mut self.online_play.flow {
            flow.poll(now, &mut self.online);
        }
        self.take_match_events(events);
        self.poll_match_loading(events);
        self.leave_transport_when_said_farewell();
    }

    /// A frame that runs no tick, while an online fight runs: what the desk brought goes where it
    /// belongs now, so that a datagram is received in the frame it came in, which the echo of its
    /// clock then counts as held, and not when the next frame's tick gets to it.
    pub(crate) fn online_between_ticks(&mut self, events: &mut Vec<GameEvent>) {
        let fight_began = self
            .online_play
            .agreed()
            .is_some_and(|agreed| agreed.fight_began.is_some());
        if self.online_play.open && fight_began {
            self.take_transport_events(events);
        }
    }

    /// What the desk brought goes where it belongs, at the time it returns.
    fn take_transport_events(&mut self, events: &mut Vec<GameEvent>) -> u64 {
        self.online_play.clock.catch_up();
        self.set_fight_time();
        let now = self.online_play.now_milliseconds();
        while let Some(event) = self.online.next_event() {
            self.take_transport_event(event, now, events);
        }
        now
    }

    /// The fight's time, for the tick to come, and for the datagrams the desk brought: when the
    /// host's transport brought them in. From 0 on its first tick, so that the session's silence is
    /// counted from then.
    fn set_fight_time(&mut self) {
        let elapsed = self.online_play.elapsed();
        let brought_in_at = self
            .online_play
            .brought_in_at
            .filter(|at| *at <= elapsed)
            .unwrap_or(elapsed);
        let Screen::Fight(state) = &mut self.state.screen else {
            return;
        };
        let (Some(online), Some(agreed)) = (&mut state.online, self.online_play.agreed_mut()) else {
            return;
        };
        let began = *agreed.fight_began.get_or_insert(elapsed);
        online.now_milliseconds = elapsed.saturating_sub(began).as_millis() as u64;
        self.online_play.datagrams_received_milliseconds = brought_in_at.saturating_sub(began).as_millis() as u64;
    }

    /// After the tick: an online screen follows the input, the select screen's local choices and
    /// the fight's datagram go on the desk, and what the fight's session reported is followed.
    pub(crate) fn online_after_tick(&mut self, events: &mut Vec<GameEvent>) {
        if !self.online_play.open {
            return;
        }
        match &self.state.screen {
            Screen::Online(_) => self.follow_online_screen(events),
            Screen::Select(_) if self.state.online.is_some() => self.send_local_choices(events),
            Screen::Fight(state) if state.online.is_some() => self.after_online_fight_tick(events),
            Screen::Versus(_) if self.state.online.is_some() => self.start_once_both_ready(events),
            _ => {}
        }
        self.show_versus_once_agreed(events);
        self.leave_transport_when_said_farewell();
    }

    fn poll_manifest(&mut self, events: &mut Vec<GameEvent>) {
        if let Some(loader) = &mut self.online_play.manifest_loader {
            match loader.poll(&mut self.files) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(manifest)) => {
                    self.online_play.manifest_loader = None;
                    self.online_play.key = match_key(WIRE_PROTOCOL_VERSION, manifest.digest());
                    self.online_play.manifest = Some(manifest);
                }
                Err(error) => {
                    self.online_play.manifest_loader = None;
                    self.show_online_message(vec![CANNOT_PREPARE.to_string(), error.to_string()], events);
                }
            }
        }
        let ready = self.online_play.key.is_some() && self.session.is_some();
        if ready && self.online_page() == Some(OnlinePage::Preparing) {
            let notice_accepted = self.state.settings.online_notice_accepted;
            self.state.screen = Screen::Online(if notice_accepted {
                OnlineScreen::menu()
            } else {
                OnlineScreen::notice()
            });
        }
    }

    fn online_page(&self) -> Option<OnlinePage> {
        match &self.state.screen {
            Screen::Online(screen) => Some(screen.page),
            _ => None,
        }
    }

    fn take_transport_event(&mut self, event: TransportEvent, now: u64, events: &mut Vec<GameEvent>) {
        if !self.online_play.transport_open {
            return;
        }
        // A transport being left only carries the flow's farewell: what else it brings is of a
        // match that is over.
        let leaving = self.online_play.leaving_since.is_some();
        if leaving && !matches!(event, TransportEvent::Message(_)) {
            return;
        }
        let flow_runs = self.online_play.flow.as_ref().is_some_and(|flow| !flow.is_ended());
        let has_flow = self.online_play.flow.is_some();
        match event {
            TransportEvent::Lobby(LobbyReply::Queued) => {}
            TransportEvent::Lobby(LobbyReply::Seated(seat)) => self.seated(seat, events),
            TransportEvent::Lobby(LobbyReply::Refused(refusal)) => {
                let own = engine_version().unwrap_or_default();
                self.show_online_message(refusal_lines(&refusal, own), events);
            }
            TransportEvent::PeerConnected => self.peer_connected(events),
            TransportEvent::PeerLeft => {
                if let (Some(flow), true) = (&mut self.online_play.flow, flow_runs) {
                    flow.peer_left();
                } else if !has_flow && self.is_waiting_in_lobby() {
                    self.show_online_message(vec![OPPONENT_LEFT.to_string()], events);
                }
            }
            TransportEvent::Failed(failure) => {
                if flow_runs || self.is_waiting_in_lobby() {
                    if let Some(flow) = &mut self.online_play.flow {
                        let _ = flow.leave(&mut self.online);
                    }
                    self.show_online_message(failure_lines(failure), events);
                }
            }
            TransportEvent::Message(bytes) => {
                if let Some(flow) = &mut self.online_play.flow {
                    flow.receive(&bytes, now, &mut self.online);
                }
            }
            TransportEvent::Datagram(datagram) => {
                let Screen::Fight(state) = &mut self.state.screen else {
                    return;
                };
                let Some(online) = &mut state.online else {
                    return;
                };
                let received = self.online_play.datagrams_received_milliseconds;
                let receipt = online.fight.receive(datagram.as_slice(), received);
                if receipt == DatagramReceipt::Accepted {
                    self.online_play.opponent_quiet = None;
                }
            }
        }
    }

    /// Whether a lobby request or a peer is waited for, before any match.
    fn is_waiting_in_lobby(&self) -> bool {
        matches!(
            self.online_page(),
            Some(
                OnlinePage::CreatingRoom
                    | OnlinePage::RoomCreated(_)
                    | OnlinePage::Joining
                    | OnlinePage::Searching
                    | OnlinePage::Connecting
                    | OnlinePage::WaitingForMatch
            )
        )
    }

    fn seated(&mut self, seat: Seat, events: &mut Vec<GameEvent>) {
        let asked = matches!(
            self.online_page(),
            Some(OnlinePage::CreatingRoom | OnlinePage::Joining | OnlinePage::Searching)
        );
        if !asked {
            return;
        }
        let Some(match_seat) = MatchSeat::from_index(seat.seat) else {
            self.show_online_message(vec![BAD_REQUEST.to_string()], events);
            return;
        };
        self.online_play.seat = Some((match_seat, seat.quick_match));
        let waits_for_a_friend = match_seat == MatchSeat::First && !seat.quick_match;
        self.state.screen = Screen::Online(if waits_for_a_friend {
            OnlineScreen::room_created(seat.code)
        } else {
            OnlineScreen::connecting()
        });
    }

    fn peer_connected(&mut self, events: &mut Vec<GameEvent>) {
        let (Some((seat, quick_match)), Some(key)) = (self.online_play.seat, self.online_play.key.clone()) else {
            return;
        };
        let setup = MatchFlowSetup {
            seat,
            key,
            kind: PeerKind::Person,
            name: PLAYER_NAME.to_string(),
            quick_match,
        };
        match MatchFlow::new(setup, &mut self.online) {
            Ok(flow) => {
                self.online_play.flow = Some(flow);
                self.online_play.online_match = Some(OnlineMatch::new(seat, quick_match));
                self.state.screen = Screen::Online(OnlineScreen::waiting_for_match());
            }
            Err(_) => self.show_online_message(vec![CANNOT_SEND.to_string()], events),
        }
    }

    fn take_match_events(&mut self, events: &mut Vec<GameEvent>) {
        let mut match_events = Vec::new();
        if let Some(flow) = &mut self.online_play.flow {
            while let Some(event) = flow.next_event() {
                match_events.push(event);
            }
        }
        for event in match_events {
            if self.online_play.online_match.is_none() {
                break;
            }
            self.follow_match_event(event, events);
        }
    }

    fn follow_match_event(&mut self, event: MatchEvent, events: &mut Vec<GameEvent>) {
        match event {
            MatchEvent::PeerGreeted { kind, name } => {
                if let (PeerKind::Bot, Some(online_match)) = (kind, &mut self.online_play.online_match) {
                    let line = bot_line(&name);
                    online_match.bot_notice = Some(bot_notice_view(&line));
                    online_match.bot_line = Some(line);
                }
                self.send_rules(events);
            }
            MatchEvent::RulesReceived(rules) => match OnlineRules::decode(&rules) {
                Some(rules) => {
                    if let Some(online_match) = &mut self.online_play.online_match {
                        online_match.rules = Some(rules);
                    }
                    self.start_online_select(events);
                }
                None => self.fail_match(RULES_UNREADABLE, events),
            },
            MatchEvent::PeerCursorMoved { cell } => self.move_peer_cursor(cell),
            MatchEvent::PeerPicked(pick) => {
                let (character, palette) = match self.checked_pick(&pick) {
                    Ok(checked) => checked,
                    Err(text) => {
                        self.fail_match(text, events);
                        return;
                    }
                };
                let (Screen::Select(select), Some(online), Some(resources), Some(session)) = (
                    &mut self.state.screen,
                    &self.state.online,
                    &self.resources,
                    &self.session,
                ) else {
                    return;
                };
                let side = 1 - online.local_side;
                let sound = select.pick_from_outside(side, character, palette, &resources.motif.select, &session.data);
                events.extend(sound.map(|sound| GameEvent::play_sound(crate::SoundBank::Motif, sound)));
                self.agree_when_ready(events);
            }
            MatchEvent::StageCursorMoved { index } => {
                // A stage this game can't show leaves the cursor where it is; picking one it
                // doesn't have ends the match.
                let Some(choice) = self.stage_choice(index) else {
                    return;
                };
                if let (Screen::Select(select), Some(resources)) = (&mut self.state.screen, &self.resources) {
                    let sound = select.move_stage_from_outside(choice, &resources.motif.select);
                    events.extend(sound.map(|sound| GameEvent::play_sound(crate::SoundBank::Motif, sound)));
                }
            }
            MatchEvent::StagePicked { index } => {
                let Some(StageChoice::Stage(stage)) = self.stage_choice(index) else {
                    self.fail_match(PROTOCOL_ERROR, events);
                    return;
                };
                if let (Screen::Select(select), Some(resources)) = (&mut self.state.screen, &self.resources) {
                    let sound = select.choose_stage_from_outside(StageChoice::Stage(stage), &resources.motif.select);
                    events.extend(sound.map(|sound| GameEvent::play_sound(crate::SoundBank::Motif, sound)));
                }
            }
            MatchEvent::Agreed(description) => self.adopt_description(description, events),
            MatchEvent::PeerLoaded { difference: None } => {
                let elapsed = self.online_play.elapsed();
                if let Some(agreed) = self.online_play.agreed_mut() {
                    agreed.peer_loaded_at.get_or_insert(elapsed);
                }
                self.start_once_both_ready(events);
            }
            // The end that follows says what differs.
            MatchEvent::PeerLoaded { difference: Some(_) } => {}
            MatchEvent::Started => {
                if let Some(agreed) = self.online_play.agreed_mut() {
                    agreed.started = true;
                }
                // Seat 0's versus screen has ended, and so does this one: both fights start now.
                if let Screen::Versus(versus) = &mut self.state.screen {
                    versus.end_now();
                }
            }
            MatchEvent::PeerResult { equal: true, .. } => {
                let fight_shows = matches!(&self.state.screen, Screen::Fight(state) if state.online.is_some());
                match self.online_play.agreed_mut() {
                    Some(agreed) if fight_shows => agreed.peer_result_equal = true,
                    _ => self.finish_online_fight(events),
                }
            }
            MatchEvent::PeerResult { equal: false, .. } => {}
            MatchEvent::PeerChoseAfter(choice) => {
                if let Some(online_match) = &mut self.online_play.online_match {
                    online_match.peer_after = Some(choice);
                }
                self.refresh_after_match();
            }
            MatchEvent::AfterDecided(AfterOutcome::Rematch) => {
                if let Some(online_match) = &mut self.online_play.online_match {
                    online_match.own_after = None;
                    online_match.peer_after = None;
                }
                self.state.screen = Screen::Online(OnlineScreen::waiting_for_match());
                self.agree_rematch(events);
            }
            MatchEvent::AfterDecided(AfterOutcome::ChangeCharacters) => {
                if let Some(online_match) = &mut self.online_play.online_match {
                    online_match.own_after = None;
                    online_match.peer_after = None;
                    online_match.agreed = None;
                }
                self.start_online_select(events);
            }
            // The end follows.
            MatchEvent::AfterDecided(AfterOutcome::Left) => {}
            // Leaving here was followed where it was asked for.
            MatchEvent::Ended(EndReason::Left) => {}
            MatchEvent::Ended(reason) => {
                if let EndReason::OutOfSync { tick } = reason {
                    self.report_out_of_sync(tick, None, events);
                }
                self.show_online_message(end_lines(reason), events);
            }
        }
    }

    /// Seat 0, once greeted: the rules, the game's own in a quick match, this player's settings
    /// in a room.
    fn send_rules(&mut self, events: &mut Vec<GameEvent>) {
        let (Some(online_match), Some(resources)) = (&mut self.online_play.online_match, &self.resources) else {
            return;
        };
        if online_match.seat != MatchSeat::First {
            return;
        }
        let rules = if online_match.quick_match {
            OnlineRules::game_defaults(&resources.config)
        } else {
            OnlineRules::from_settings(&resources.config, &self.state.settings)
        };
        let sent = self
            .online_play
            .flow
            .as_mut()
            .is_some_and(|flow| flow.send_rules(rules.encode(), &mut self.online).is_ok());
        if !sent {
            self.fail_match(CANNOT_SEND, events);
            return;
        }
        if let Some(online_match) = &mut self.online_play.online_match {
            online_match.rules = Some(rules);
        }
        self.start_online_select(events);
    }

    /// The select screen of the match: single fighters, each seat on its side, the other seat's
    /// choices set from the peer's messages, and the stage seat 0's in a room, nobody's in a
    /// quick match.
    fn start_online_select(&mut self, events: &mut Vec<GameEvent>) {
        let (Some(online_match), Some(resources)) = (&mut self.online_play.online_match, &self.resources) else {
            return;
        };
        let Some(rules) = online_match.rules else { return };
        let local_side = online_match.seat.index();
        let stage_chooser = match (online_match.quick_match, online_match.seat) {
            (true, _) => StageChooser::Nobody,
            (false, MatchSeat::First) => StageChooser::People,
            (false, MatchSeat::Second) => StageChooser::Outside,
        };
        online_match.sent_cursor = None;
        online_match.sent_pick = false;
        online_match.sent_stage_cursor = None;
        online_match.sent_stage = false;
        online_match.agreed = None;
        let motif = &resources.motif;
        let difficulty = self.state.settings.difficulty;
        let computer = ComputerSettings {
            level: difficulty,
            team_level: difficulty,
            random_palette: resources.config.computer_random_palette,
            arcade_match: None,
        };
        let select = SelectScreenState::new(
            &motif.select,
            &motif.select_background,
            SelectMemory::default(),
            SelectMode::Versus,
            computer,
        )
        .with_side_chosen_from_outside(1 - local_side)
        .with_stage_chooser(stage_chooser);
        let seed = self.online_play.random.random();
        let mut seating = OnlineSeating::new(local_side, Random::new(seed));
        seating.fight_ticks_per_second = rules.fight_ticks_per_second;
        self.state.online = Some(seating);
        self.state.screen = Screen::Select(select);
        events.push(play_or_stop(&motif.select_music));
    }

    /// The peer's cursor goes to `cell`, counted along the rows. A cell this grid doesn't have
    /// leaves it where it is: another motif over the same roster can have a larger grid, and a
    /// cursor shows nothing that is played.
    fn move_peer_cursor(&mut self, cell: u32) {
        let Some(session) = &self.session else {
            return;
        };
        let columns = session.data.columns;
        let cell = cell as usize;
        if columns == 0 || cell >= session.data.rows * columns {
            return;
        }
        let (Screen::Select(select), Some(online), Some(resources)) =
            (&mut self.state.screen, &self.state.online, &self.resources)
        else {
            return;
        };
        let position = CellPosition {
            row: cell / columns,
            column: cell % columns,
        };
        select.move_cursor_from_outside(1 - online.local_side, position, &resources.motif.select);
    }

    /// The character and palette of a pick from the peer, or what to say when this game has no
    /// such character or the pick is out of bounds.
    fn checked_pick(&self, pick: &Pick) -> Result<(CharacterReference, u8), &'static str> {
        let (Some(session), Some(manifest)) = (&self.session, &self.online_play.manifest) else {
            return Err(PICK_UNKNOWN);
        };
        let data = &session.data;
        let within_roster = (pick.roster_index as usize) < data.characters.len();
        let (true, Some(palette)) = (within_roster, palette_of(pick)) else {
            return Err(PROTOCOL_ERROR);
        };
        let character = character_of(pick, data, manifest).ok_or(PICK_UNKNOWN)?;
        Ok((character, palette))
    }

    /// The stage choice a stage cursor's or pick's index stands for, if this game has it.
    fn stage_choice(&self, index: u32) -> Option<StageChoice> {
        if index == RANDOM_STAGE_CURSOR {
            return Some(StageChoice::Random);
        }
        let session = self.session.as_ref()?;
        let index = index as usize;
        (index < session.data.stages.len()).then_some(StageChoice::Stage(StageReference(index)))
    }

    /// After a tick of the select screen: the local cursor's cell when it changed, the local
    /// pick once made, and seat 0's stage, go to the peer.
    fn send_local_choices(&mut self, events: &mut Vec<GameEvent>) {
        let (Screen::Select(select), Some(seating), Some(session), Some(manifest), Some(online_match), Some(flow)) = (
            &self.state.screen,
            &mut self.state.online,
            &self.session,
            &self.online_play.manifest,
            &mut self.online_play.online_match,
            &mut self.online_play.flow,
        ) else {
            return;
        };
        let data = &session.data;
        let player = &select.players[seating.local_side];
        let desk = &mut self.online;
        if player.pick_count() == 0 {
            let cell = player.cursor.current_cell;
            let number = (cell.row * data.columns + cell.column) as u32;
            if online_match.sent_cursor != Some(number) && flow.move_cursor(number, desk).is_ok() {
                online_match.sent_cursor = Some(number);
            }
        }
        let mut unknown_pick = false;
        if let (Some(pick), false) = (player.last_pick(), online_match.sent_pick) {
            // The palette asked for: the one shown here may have moved for the peer's pick, and
            // seat 0 resolves the two once, in seat order.
            let asked = SelectedCharacter {
                palette: pick.asked_palette,
                ..pick.character
            };
            match pick_of(asked, data, manifest) {
                Some(pick) => online_match.sent_pick = flow.pick(pick, desk).is_ok(),
                None => unknown_pick = true,
            }
        }
        let chooses_stage = online_match.seat == MatchSeat::First && !online_match.quick_match;
        if chooses_stage && !online_match.sent_stage {
            let index = match select.stage.choice {
                StageChoice::Random => RANDOM_STAGE_CURSOR,
                StageChoice::Stage(stage) => stage.0 as u32,
            };
            if select.stage.done {
                // A stage left to chance is drawn here, so both peers fight on the one drawn.
                let stage = match select.stage.choice {
                    StageChoice::Stage(stage) => stage,
                    StageChoice::Random => data.random_stage(&mut online_match.stage_bag, &mut seating.random),
                };
                online_match.sent_stage = flow.pick_stage(stage.0 as u32, desk).is_ok();
            } else if online_match.sent_stage_cursor != Some(index) && flow.move_stage_cursor(index, desk).is_ok() {
                online_match.sent_stage_cursor = Some(index);
            }
        }
        if unknown_pick {
            self.fail_match(PICK_UNKNOWN, events);
            return;
        }
        self.agree_when_ready(events);
    }

    /// Seat 0, once both picks are in, and the stage in a room: the match both play.
    fn agree_when_ready(&mut self, events: &mut Vec<GameEvent>) {
        let (Some(online_match), Some(flow), Some(session), Some(manifest)) = (
            &self.online_play.online_match,
            &self.online_play.flow,
            &self.session,
            &self.online_play.manifest,
        ) else {
            return;
        };
        let ready = online_match.seat == MatchSeat::First
            && online_match.agreed.is_none()
            && flow.phase() == MatchPhase::Picking
            && !flow.is_ended()
            && (online_match.quick_match || flow.stage().is_some());
        let (true, Some(&first), Some(&second), Some(rules)) = (
            ready,
            flow.chosen_pick(MatchSeat::First),
            flow.chosen_pick(MatchSeat::Second),
            online_match.rules,
        ) else {
            return;
        };
        let data = &session.data;
        let (Some(first_character), Some(second_character)) = (
            character_of(&first, data, manifest),
            character_of(&second, data, manifest),
        ) else {
            self.fail_match(PICK_UNKNOWN, events);
            return;
        };
        let picks = resolve_palettes([first, second], [first_character, second_character], data);
        let quick_match = online_match.quick_match;
        let stage = flow.stage();
        let sequence = online_match.next_sequence;
        let seed = self.online_play.new_seed();
        let stage = match stage {
            Some(stage) if !quick_match => StageReference(stage as usize),
            _ => quick_match_stage(seed, data),
        };
        let description = describe_match(picks, stage, seed, &rules, sequence);
        self.agree(description, events);
    }

    /// Seat 0, after both chose a rematch: the same picks and stage, from a new seed.
    fn agree_rematch(&mut self, events: &mut Vec<GameEvent>) {
        let Some(online_match) = &self.online_play.online_match else {
            return;
        };
        let Some(last) = online_match.last_description.clone() else {
            return;
        };
        if online_match.seat != MatchSeat::First {
            return;
        }
        let sequence = online_match.next_sequence;
        let description = MatchDescription {
            seed: self.online_play.new_seed(),
            match_sequence: sequence,
            ..last
        };
        self.agree(description, events);
    }

    fn agree(&mut self, description: MatchDescription, events: &mut Vec<GameEvent>) {
        let agreed = self
            .online_play
            .flow
            .as_mut()
            .is_some_and(|flow| flow.agree(description.clone(), &mut self.online).is_ok());
        if !agreed {
            self.fail_match(CANNOT_SEND, events);
            return;
        }
        if let Some(online_match) = &mut self.online_play.online_match {
            online_match.next_sequence += 1;
        }
        self.adopt_description(description, events);
    }

    /// Both peers: the match agreed starts loading, built from its description alone.
    fn adopt_description(&mut self, description: MatchDescription, events: &mut Vec<GameEvent>) {
        let (Some(session), Some(manifest), Some(resources), Some(key)) = (
            &self.session,
            &self.online_play.manifest,
            &self.resources,
            &self.online_play.key,
        ) else {
            return;
        };
        let data = &session.data;
        let characters = description.picks.map(|pick| character_of(&pick, data, manifest));
        let [Some(first), Some(second)] = characters else {
            self.fail_match(PICK_UNKNOWN, events);
            return;
        };
        let Some(rules) = OnlineRules::decode(&description.rules) else {
            self.fail_match(RULES_UNREADABLE, events);
            return;
        };
        // The flow refused an input delay or prediction window a session doesn't take.
        let within_bounds = description
            .picks
            .iter()
            .all(|pick| (pick.roster_index as usize) < data.characters.len() && palette_of(pick).is_some());
        if !within_bounds {
            self.fail_match(PROTOCOL_ERROR, events);
            return;
        }
        let Some(parameters) = match_parameters(&description, [first, second], data) else {
            self.fail_match(STAGE_UNKNOWN, events);
            return;
        };
        let (character_paths, stage_path) = match_paths(&parameters, data);
        let entries_loader = MatchEntriesLoader::new(
            &GameLayout::of(resources),
            &[&character_paths[0], &character_paths[1]],
            &stage_path,
        );
        let replay = ReplayRecord::new(key.clone(), description.clone());
        let Some(online_match) = &mut self.online_play.online_match else {
            return;
        };
        online_match.last_description = Some(description.clone());
        online_match.agreed = Some(AgreedMatch {
            description,
            parameters,
            rules,
            character_paths,
            stage_path,
            entries_loader: Some(entries_loader),
            entries: None,
            loaded_sent: false,
            peer_loaded_at: None,
            last_word_taken: false,
            started: false,
            fight_began: None,
            start_pressed_at: None,
            replay: Some(replay),
            result_sent: false,
            peer_result_equal: false,
        });
        if let Some(seating) = &mut self.state.online {
            seating.fight_ticks_per_second = rules.fight_ticks_per_second;
            seating.prepared_fight = None;
        }
        self.follow_session_change(SessionChange::LoadFight(parameters), events);
    }

    /// The versus screen, once the match is agreed and the select screen has faded out.
    fn show_versus_once_agreed(&mut self, events: &mut Vec<GameEvent>) {
        if self.online_page() != Some(OnlinePage::WaitingForMatch) || self.state.online.is_none() {
            return;
        }
        let (Some(agreed), Some(resources)) = (self.online_play.agreed(), &self.resources) else {
            return;
        };
        let parameters = agreed.parameters;
        let started = agreed.started;
        let seat = self
            .online_play
            .online_match
            .as_ref()
            .map(|online_match| online_match.seat);
        self.state.start_versus(resources, parameters, events);
        // Seat 0's screen ends both: here a button doesn't, and the start does.
        if let (Screen::Versus(versus), Some(MatchSeat::Second)) = (&mut self.state.screen, seat) {
            versus.forbid_skipping();
            if started {
                versus.end_now();
            }
        }
    }

    /// Seat 0: once both peers loaded the same and its versus screen has ended, by its time or a
    /// button, or after [`LONGEST_VERSUS_WAIT`], the fights start, here on the next tick and
    /// there when the start arrives. Neither session runs before.
    fn start_once_both_ready(&mut self, events: &mut Vec<GameEvent>) {
        let first_seat = self
            .online_play
            .online_match
            .as_ref()
            .is_some_and(|online_match| online_match.seat == MatchSeat::First);
        let elapsed = self.online_play.elapsed();
        let loaded_at = self
            .online_play
            .agreed()
            .filter(|agreed| !agreed.started)
            .and_then(|agreed| agreed.peer_loaded_at);
        let (true, Some(loaded_at), Screen::Versus(versus)) = (first_seat, loaded_at, &mut self.state.screen) else {
            return;
        };
        if elapsed.saturating_sub(loaded_at) >= LONGEST_VERSUS_WAIT {
            versus.end_now();
        }
        if !versus.has_ended() {
            return;
        }
        let started = self
            .online_play
            .flow
            .as_mut()
            .is_some_and(|flow| flow.start(&mut self.online).is_ok());
        match self.online_play.agreed_mut() {
            Some(agreed) if started => agreed.started = true,
            _ => self.fail_match(CANNOT_SEND, events),
        }
    }

    /// The match's entries are worked out while its fight loads; once both are done, the fight
    /// is built as both peers start it, and what was loaded goes to the peer.
    fn poll_match_loading(&mut self, events: &mut Vec<GameEvent>) {
        let fight_failed = self.fight_failed;
        let Some(agreed) = self
            .online_play
            .online_match
            .as_mut()
            .and_then(|online_match| online_match.agreed.as_mut())
        else {
            return;
        };
        if let Some(loader) = &mut agreed.entries_loader {
            match loader.poll(&mut self.files) {
                Ok(Progress::Waiting) => {}
                Ok(Progress::Done(entries)) => {
                    agreed.entries = Some(entries);
                    agreed.entries_loader = None;
                }
                Err(_) => {
                    self.fail_match(MATCH_CANNOT_LOAD, events);
                    return;
                }
            }
        }
        if fight_failed && !agreed.loaded_sent {
            self.fail_match(MATCH_CANNOT_LOAD, events);
            return;
        }
        let (Some(entries), Some(fight), Some(resources), Some(seating)) =
            (&agreed.entries, &self.fight, &self.resources, &mut self.state.online)
        else {
            return;
        };
        if agreed.loaded_sent {
            return;
        }
        if seating.prepared_fight.is_none() {
            let data = fight.data();
            let combat = starting_fight(data, agreed.parameters, &agreed.description, &agreed.rules)
                .with_debug_display(resources.config.allows_debug_display);
            let settings = agreed.description.session_settings();
            let online_fight = OnlineFight::start(
                settings,
                seating.local_side,
                &combat.fight,
                &combat.computers,
                data,
                &fight.briefs,
            );
            let Ok(online_fight) = online_fight else {
                self.fail_match(MATCH_CANNOT_LOAD, events);
                return;
            };
            seating.prepared_fight = Some(Box::new(combat.played_online(OnlineCombat::new(online_fight))));
        }
        let paths = [agreed.character_paths[0].as_str(), agreed.character_paths[1].as_str()];
        let Some(seat_ordered) = entries.seat_ordered(paths, &agreed.stage_path) else {
            self.fail_match(MATCH_CANNOT_LOAD, events);
            return;
        };
        let prepared = seating.prepared_fight.as_deref().expect("prepared just now");
        let digests = loaded_digests(seat_ordered, starting_digest(prepared));
        if let Some(flow) = &mut self.online_play.flow {
            agreed.loaded_sent = flow.loaded(digests, &mut self.online).is_ok();
        }
    }

    /// After a tick of the online fight: its datagram goes, its confirmed buttons into the
    /// replay, what its session reported is followed, the result goes once the end is settled,
    /// and the person here can ask to leave or answer the question.
    fn after_online_fight_tick(&mut self, events: &mut Vec<GameEvent>) {
        self.keep_fight_statistics();
        let Screen::Fight(state) = &mut self.state.screen else {
            return;
        };
        let Some(online) = &mut state.online else {
            return;
        };
        let Some(agreed) = self
            .online_play
            .online_match
            .as_mut()
            .and_then(|online_match| online_match.agreed.as_mut())
        else {
            return;
        };
        self.online.send_datagram(&online.outgoing);
        if let Some(replay) = &mut agreed.replay {
            let next = replay.tick_count();
            if replay
                .append_all(online.fight.confirmed_inputs(next..u32::MAX))
                .is_err()
            {
                agreed.replay = None;
            }
        }
        let report = online.last_report.take();
        let leave_pressed = std::mem::take(&mut online.leave_pressed);
        let settled_end = online.fight.match_is_over();
        let mut ending = None;
        for event in report.iter().flat_map(|report| report.events.iter()) {
            match event {
                SessionEvent::OutOfSync { tick, ours, theirs } => {
                    ending = Some(FightEnding::OutOfSync { tick, ours, theirs });
                }
                SessionEvent::PeerQuiet => self.online_play.opponent_quiet = Some(opponent_quiet_view()),
                SessionEvent::PeerLost => ending = ending.or(Some(FightEnding::Failed(OPPONENT_LOST))),
                SessionEvent::PeerMisbehaved => ending = ending.or(Some(FightEnding::Failed(OPPONENT_MISBEHAVED))),
                SessionEvent::TickLimitReached => ending = ending.or(Some(FightEnding::Failed(MATCH_TOO_LONG))),
            }
        }
        if let Some(ending) = ending {
            self.end_fight(ending, events);
            return;
        }
        // The fight stays on its screen, under its session, until the peer's result has come:
        // the peer may still need this peer's last buttons to settle the end.
        if let (Some(end), false) = (settled_end, agreed.result_sent) {
            let flow = self.online_play.flow.as_mut();
            agreed.result_sent = flow.is_some_and(|flow| flow.result(match_result(end), &mut self.online).is_ok());
            if agreed.result_sent {
                if let Some(replay) = &agreed.replay {
                    events.push(GameEvent::OnlineReplay(replay.encode()));
                }
            }
        }
        // The peer's same result came before this tick, whose report ended nothing.
        if agreed.peer_result_equal {
            self.finish_online_fight(events);
            return;
        }

        // The first device plays either seat. Only its pad's Start counts here. Pause can
        // come from any pad or the keyboard, and the fighter's Start is Select by default.
        let start = self.state.menu_input.pad_pause[LOCAL_DEVICE];
        let now = self.online_play.clock.elapsed();
        if !start.held || leave_pressed {
            agreed.start_pressed_at = None;
        } else if start.pressed && self.online_play.leave_choice.is_none() {
            agreed.start_pressed_at = Some(now);
        }
        let held_long_enough = agreed
            .start_pressed_at
            .is_some_and(|pressed| now - pressed >= START_HOLD_TIME);
        if held_long_enough && self.online_play.leave_choice.is_some() {
            // The fight ran, but the menu waits for the Start that opened it to be let go.
            return;
        }
        self.follow_leave_choice(leave_pressed || held_long_enough, events);
    }

    /// What the session reported ends the match: the peer is told, the out-of-sync report goes
    /// when that is why, and the message shows.
    fn end_fight(&mut self, ending: FightEnding, events: &mut Vec<GameEvent>) {
        // This is the session's word: nothing it says on another run takes its place.
        if let Some(agreed) = self.online_play.agreed_mut() {
            agreed.last_word_taken = true;
        }
        let lines = match ending {
            FightEnding::OutOfSync { tick, ours, theirs } => {
                self.report_out_of_sync(tick, Some((ours, theirs)), events);
                if let Some(flow) = &mut self.online_play.flow {
                    // The peer is told the match ended, if not why: it may be past where the
                    // flow can say so.
                    if flow.out_of_sync(tick, &mut self.online).is_err() && !flow.is_ended() {
                        let _ = flow.leave(&mut self.online);
                    }
                }
                out_of_sync_lines(tick)
            }
            FightEnding::Failed(text) => {
                if let Some(flow) = &mut self.online_play.flow {
                    if !flow.is_ended() {
                        let _ = flow.leave(&mut self.online);
                    }
                }
                vec![text.to_string()]
            }
        };
        self.show_online_message(lines, events);
    }

    /// Before an online fight is dropped, for whatever reason: it runs once more, and when its
    /// session then finds the peers out of step, or the peer misbehaving, that ends the match
    /// instead. Says whether it did.
    fn end_with_fight_last_word(&mut self, events: &mut Vec<GameEvent>) -> bool {
        let in_online_fight = matches!(&self.state.screen, Screen::Fight(state) if state.online.is_some());
        let Some(agreed) = self.online_play.agreed_mut() else {
            return false;
        };
        if !in_online_fight || std::mem::replace(&mut agreed.last_word_taken, true) {
            return false;
        }
        let (Some(resources), Some(fight)) = (&self.resources, &self.fight) else {
            return false;
        };
        self.state.run_online_fight_once_more(resources, fight);
        self.keep_fight_statistics();
        let Screen::Fight(state) = &mut self.state.screen else {
            return false;
        };
        let report = state.online.as_mut().and_then(|online| online.last_report.take());
        let mut ending = None;
        for event in report.iter().flat_map(|report| report.events.iter()) {
            match event {
                SessionEvent::OutOfSync { tick, ours, theirs } => {
                    ending = Some(FightEnding::OutOfSync { tick, ours, theirs });
                }
                SessionEvent::PeerMisbehaved => ending = ending.or(Some(FightEnding::Failed(OPPONENT_MISBEHAVED))),
                SessionEvent::PeerQuiet | SessionEvent::PeerLost | SessionEvent::TickLimitReached => {}
            }
        }
        let Some(ending) = ending else {
            return false;
        };
        self.end_fight(ending, events);
        true
    }

    /// Esc and the local pad's Start ask first. The fight goes on meanwhile.
    fn follow_leave_choice(&mut self, leave_pressed: bool, events: &mut Vec<GameEvent>) {
        let mut leaves = false;
        match &mut self.online_play.leave_choice {
            Some(view) => match follow_items(view, &self.state.menu_input) {
                Some(OnlineScreenAction::Chosen(LEAVE_MATCH_LEAVE)) => leaves = true,
                Some(_) => self.online_play.leave_choice = None,
                None => {}
            },
            None if leave_pressed => self.online_play.leave_choice = Some(leave_match_view()),
            None => {}
        }
        if let Some(seating) = &mut self.state.online {
            seating.buttons_held_back = self.online_play.leave_choice.is_some();
        }
        if leaves {
            self.leave_online_match(events);
        }
    }

    fn report_out_of_sync(&mut self, tick: u32, digests: Option<(u64, u64)>, events: &mut Vec<GameEvent>) {
        let Some(online_match) = &mut self.online_play.online_match else {
            return;
        };
        if std::mem::replace(&mut online_match.out_of_sync_reported, true) {
            return;
        }
        let Some(key) = &self.online_play.key else {
            return;
        };
        let fight = match &self.state.screen {
            Screen::Fight(state) => state.online.as_ref().map(|online| &online.fight),
            _ => None,
        };
        let ours = digests.map(|(ours, _)| ours).or_else(|| {
            fight
                .and_then(OnlineFight::latest_confirmed_digest)
                .map(|digest| digest.digest)
        });
        let theirs = digests.map(|(_, theirs)| theirs);
        events.push(GameEvent::OnlineOutOfSyncReport(out_of_sync_report(
            key, fight, tick, ours, theirs,
        )));
    }

    /// Both peers gave the same result: the fight goes, and the win screen shows, else what
    /// comes after.
    fn finish_online_fight(&mut self, events: &mut Vec<GameEvent>) {
        self.online_play.leave_choice = None;
        self.online_play.opponent_quiet = None;
        let shown = match (&self.resources, &self.fight) {
            (Some(resources), Some(fight)) => self.state.finish_online_fight(resources, fight, events),
            _ => false,
        };
        if let Some(seating) = &mut self.state.online {
            seating.buttons_held_back = false;
        }
        self.follow_session_change(SessionChange::MatchOver, events);
        if !shown {
            self.show_after_match();
        }
    }

    fn show_after_match(&mut self) {
        let Some(online_match) = &self.online_play.online_match else {
            return;
        };
        let own = online_match.own_after.map(after_choice_name);
        let opponent = online_match.peer_after.map(after_choice_name);
        let bot_line = online_match.bot_line.as_deref();
        self.state.screen = Screen::Online(OnlineScreen::after_match(own, opponent, bot_line));
    }

    fn refresh_after_match(&mut self) {
        let Some(online_match) = &self.online_play.online_match else {
            return;
        };
        let own = online_match.own_after.map(after_choice_name);
        let opponent = online_match.peer_after.map(after_choice_name);
        let bot_line = online_match.bot_line.as_deref();
        if let Screen::Online(screen) = &mut self.state.screen {
            if screen.page == OnlinePage::AfterMatch {
                screen.show_choices(own, opponent, bot_line);
            }
        }
    }

    /// An online screen follows the menus' input.
    fn follow_online_screen(&mut self, events: &mut Vec<GameEvent>) {
        let Screen::Online(screen) = &mut self.state.screen else {
            return;
        };
        let page = screen.page;
        let Some(action) = screen.follow_input(&self.state.menu_input) else {
            return;
        };
        match (page, action) {
            (OnlinePage::Preparing, _) => self.close_online_play(events),
            (OnlinePage::Notice, OnlineScreenAction::Chosen(NOTICE_ACCEPT)) => {
                self.accept_notice(events);
                self.state.screen = Screen::Online(OnlineScreen::menu());
            }
            (OnlinePage::Notice, _) => self.close_online_play(events),
            (OnlinePage::Menu, OnlineScreenAction::Chosen(MENU_QUICK_MATCH)) => self.request_lobby(
                |key| TransportRequest::JoinQueue { key },
                OnlineScreen::searching(),
                events,
            ),
            (OnlinePage::Menu, OnlineScreenAction::Chosen(MENU_CREATE_ROOM)) => self.request_lobby(
                |key| TransportRequest::CreateRoom { key },
                OnlineScreen::creating_room(),
                events,
            ),
            (OnlinePage::Menu, OnlineScreenAction::Chosen(MENU_JOIN_ROOM)) => {
                self.state.screen = Screen::Online(OnlineScreen::code_entry())
            }
            (OnlinePage::Menu, _) => self.close_online_play(events),
            (OnlinePage::CodeEntry(_), OnlineScreenAction::CodeEntered(code)) => self.request_lobby(
                |key| TransportRequest::JoinRoom { code, key },
                OnlineScreen::joining(),
                events,
            ),
            (OnlinePage::CodeEntry(_), _) => self.state.screen = Screen::Online(OnlineScreen::menu()),
            (OnlinePage::AfterMatch, OnlineScreenAction::Chosen(index)) => self.choose_after(index, events),
            (OnlinePage::AfterMatch, OnlineScreenAction::Back) => self.choose_after(AFTER_ITEMS.len() - 1, events),
            (OnlinePage::AfterMatch, OnlineScreenAction::CodeEntered(_)) => {}
            (OnlinePage::Message, _) => {
                self.say_farewell();
                self.state.screen = Screen::Online(OnlineScreen::menu());
            }
            (
                OnlinePage::CreatingRoom
                | OnlinePage::RoomCreated(_)
                | OnlinePage::Joining
                | OnlinePage::Searching
                | OnlinePage::Connecting
                | OnlinePage::WaitingForMatch,
                _,
            ) => self.leave_online_match(events),
        }
    }

    /// The notice is accepted once and for all: it is saved with the settings saved last, and
    /// nothing else that changed since.
    fn accept_notice(&mut self, events: &mut Vec<GameEvent>) {
        let Some(resources) = &self.resources else {
            return;
        };
        self.state.settings.online_notice_accepted = true;
        let mut saved = settings_with_saved(&resources.config, self.saved_settings.as_deref(), events);
        saved.online_notice_accepted = true;
        let text = saved.saved_text();
        self.saved_settings = Some(text.clone());
        events.push(GameEvent::SaveSettings {
            key: resources.settings_key.clone(),
            text,
        });
    }

    fn choose_after(&mut self, index: usize, events: &mut Vec<GameEvent>) {
        let choice = match index {
            AFTER_REMATCH => AfterChoice::Rematch,
            AFTER_CHANGE_CHARACTERS => AfterChoice::ChangeCharacters,
            _ => AfterChoice::Leave,
        };
        let already_chose = self
            .online_play
            .online_match
            .as_ref()
            .is_none_or(|online_match| online_match.own_after.is_some());
        if already_chose && choice != AfterChoice::Leave {
            return;
        }
        if choice == AfterChoice::Leave {
            self.leave_online_match(events);
            return;
        }
        let chosen = self
            .online_play
            .flow
            .as_mut()
            .is_some_and(|flow| flow.after(choice, &mut self.online).is_ok());
        if !chosen {
            self.fail_match(CANNOT_SEND, events);
            return;
        }
        if let Some(online_match) = &mut self.online_play.online_match {
            online_match.own_after = Some(choice);
        }
        self.refresh_after_match();
    }

    /// Asks the lobby for a room or the queue, after leaving any transport still open.
    fn request_lobby(
        &mut self,
        request: impl FnOnce(MatchKey) -> TransportRequest,
        screen: OnlineScreen,
        events: &mut Vec<GameEvent>,
    ) {
        let Some(key) = self.online_play.key.clone() else {
            return;
        };
        self.leave_transport_now();
        if self.online_play.transport_open || self.online.request(request(key)).is_err() {
            self.show_online_message(vec![CANNOT_SEND.to_string()], events);
            return;
        }
        self.online_play.transport_open = true;
        self.state.screen = Screen::Online(screen);
    }

    /// The person here leaves the match, or the lobby: the peer is told, and the online menu
    /// shows. The transport is left once that has gone.
    fn leave_online_match(&mut self, events: &mut Vec<GameEvent>) {
        if self.end_with_fight_last_word(events) {
            return;
        }
        if let Some(flow) = &mut self.online_play.flow {
            if !flow.is_ended() {
                let _ = flow.leave(&mut self.online);
            }
        }
        let was_in_a_match = self.state.online.is_some();
        self.drop_online_match(events);
        self.say_farewell();
        self.state.screen = Screen::Online(OnlineScreen::menu());
        if was_in_a_match {
            self.play_title_music(events);
        }
    }

    /// A local reason ends the match: the peer is told, and the message shows.
    fn fail_match(&mut self, text: &str, events: &mut Vec<GameEvent>) {
        if self.end_with_fight_last_word(events) {
            return;
        }
        if let Some(flow) = &mut self.online_play.flow {
            if !flow.is_ended() {
                let _ = flow.leave(&mut self.online);
            }
        }
        self.show_online_message(vec![text.to_string()], events);
    }

    /// The match, if any, ends, and the message screen says why. The transport stays open until the
    /// message is confirmed, for what the flow still has to tell the peer to go.
    fn show_online_message(&mut self, lines: Vec<String>, events: &mut Vec<GameEvent>) {
        if self.end_with_fight_last_word(events) {
            return;
        }
        let was_in_a_match = self.state.online.is_some();
        self.drop_online_match(events);
        self.state.screen = Screen::Online(OnlineScreen::message(lines));
        if was_in_a_match {
            self.play_title_music(events);
        }
    }

    fn play_title_music(&self, events: &mut Vec<GameEvent>) {
        if let Some(resources) = &self.resources {
            events.push(play_or_stop(&resources.motif.title_music));
        }
    }

    /// Nothing of the match stays: its screens' state, its fight, what it loaded. What it held
    /// of the people's habits and the menus' generator was never taken from offline play.
    fn drop_online_match(&mut self, events: &mut Vec<GameEvent>) {
        let in_a_match = self.state.online.take().is_some();
        self.online_play.online_match = None;
        self.online_play.leave_choice = None;
        self.online_play.opponent_quiet = None;
        if in_a_match {
            self.follow_session_change(SessionChange::MatchOver, events);
        }
    }

    /// The transport is to be left once the flow's farewell has gone.
    fn say_farewell(&mut self) {
        if self.online_play.transport_open && self.online_play.leaving_since.is_none() {
            self.online_play.leaving_since = Some(self.online_play.elapsed());
        }
        self.online_play.seat = None;
    }

    /// Leaves the transport once nothing of the flow's farewell waits, or it was waited for long
    /// enough.
    fn leave_transport_when_said_farewell(&mut self) {
        let Some(since) = self.online_play.leaving_since else {
            return;
        };
        let waiting = self
            .online_play
            .flow
            .as_ref()
            .is_some_and(MatchFlow::has_unsent_farewell);
        let waited_enough = self.online_play.elapsed().saturating_sub(since) >= FAREWELL_TIMEOUT;
        if !waiting || waited_enough {
            self.leave_transport_now();
        }
    }

    /// Sends the one `Leave` of the transport open, if one is: at once, farewell or not.
    fn leave_transport_now(&mut self) {
        let play = &mut self.online_play;
        if play.transport_open && self.online.request(TransportRequest::Leave).is_ok() {
            play.transport_open = false;
        }
        if !play.transport_open {
            play.leaving_since = None;
            play.flow = None;
            play.seat = None;
        }
    }
}

/// What ends an online fight from its session's report.
enum FightEnding {
    OutOfSync { tick: u32, ours: u64, theirs: u64 },
    Failed(&'static str),
}

fn after_choice_name(choice: AfterChoice) -> &'static str {
    match choice {
        AfterChoice::Rematch => REMATCH_ITEM,
        AfterChoice::ChangeCharacters => CHANGE_CHARACTERS_ITEM,
        AfterChoice::Leave => LEAVE_ITEM,
    }
}
