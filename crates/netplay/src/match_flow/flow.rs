//! [`MatchFlow`]: one peer's side of the match flow.

use std::collections::VecDeque;

use netplay_protocol::MatchKey;

use crate::match_flow::after_choice::{AfterChoice, AfterOutcome};
use crate::match_flow::loaded_digests::LoadedDigests;
use crate::match_flow::match_action_error::MatchActionError;
use crate::match_flow::match_description::{MatchDescription, Pick};
use crate::match_flow::match_event::{EndReason, MatchEvent, ProtocolError};
use crate::match_flow::match_message::{cut_name, MatchMessage, PeerKind, MAXIMUM_MESSAGE_LENGTH};
use crate::match_flow::match_phase::MatchPhase;
use crate::match_flow::match_result::MatchResult;
use crate::match_flow::match_rules::MatchRules;
use crate::match_flow::match_seat::{MatchSeat, MATCH_SEATS};
use crate::match_flow::refusal_reason::{KeyPart, RefusalReason};
use crate::transport::{TransportDesk, TransportRequest, TRANSPORT_QUEUE_CAPACITY};

/// Room for the events of a few messages before the game takes them, made once.
const EVENT_ROOM: usize = 16;

/// What a flow is made with.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MatchFlowSetup {
    pub seat: MatchSeat,
    pub key: MatchKey,
    pub kind: PeerKind,
    /// The name the peer shows; cut to [`MAXIMUM_NAME_LENGTH`](crate::MAXIMUM_NAME_LENGTH).
    pub name: String,
    /// Paired by the queue: no stage select, and the rules are the game's own defaults.
    pub quick_match: bool,
}

/// One peer's side of the match flow. It is made once the peer is connected and sends `Hello`
/// at once.
///
/// - The game calls a method when the local player acts. Each checks that the phase and the seat
///   allow it, leaves the message on the desk as a [`TransportRequest::Message`], and moves the
///   flow on. A refused action, a full desk included, changes nothing.
/// - The game hands in what arrived on the reliable lane with [`receive`](Self::receive), the
///   time with [`poll`](Self::poll), and that the transport closed with
///   [`peer_left`](Self::peer_left), and takes [`MatchEvent`]s with
///   [`next_event`](Self::next_event).
/// - When the flow ends for a reason the peer should know, it leaves a `Refused` on the desk. It
///   never closes the transport; the game does once it has seen [`MatchEvent::Ended`] and
///   [`has_unsent_farewell`](Self::has_unsent_farewell) is false.
///
/// Timeouts count only while the flow waits for the peer: a player taking their time on the
/// select screen is timed out by the other peer, not by their own. A phase's clock starts on the
/// first call after the phase began that is given the time.
pub struct MatchFlow {
    seat: MatchSeat,
    key: MatchKey,
    quick_match: bool,
    phase: MatchPhase,
    end: Option<EndReason>,
    rules: Option<MatchRules>,
    /// Each seat's pick, by seat, on the select screen and through the matches played with them.
    picks: [Option<Pick>; MATCH_SEATS],
    /// Seat 0's stage, in a room.
    stage: Option<u32>,
    description: Option<MatchDescription>,
    /// The sequence of the last description agreed on this connection, 0 before the first.
    last_match_sequence: u32,
    own_loaded: Option<LoadedDigests>,
    peer_loaded: Option<LoadedDigests>,
    own_result: Option<MatchResult>,
    peer_result: Option<MatchResult>,
    own_after: Option<AfterChoice>,
    peer_after: Option<AfterChoice>,
    phase_began_milliseconds: Option<u64>,
    last_heard_milliseconds: Option<u64>,
    events: VecDeque<MatchEvent>,
    /// The last word to the peer, a `Leave` or a `Refused`, that the desk had no room for: it is
    /// left again on every later call until the desk takes it.
    unsent_farewell: Option<Vec<u8>>,
}

impl MatchFlow {
    /// A flow in [`MatchPhase::Greeting`], its `Hello` left on `desk`.
    pub fn new(setup: MatchFlowSetup, desk: &mut TransportDesk) -> Result<Self, MatchActionError> {
        let hello = MatchMessage::Hello {
            key: setup.key.clone(),
            kind: setup.kind,
            name: cut_name(setup.name),
        };
        send(&hello, desk)?;
        Ok(Self {
            seat: setup.seat,
            key: setup.key,
            quick_match: setup.quick_match,
            phase: MatchPhase::Greeting,
            end: None,
            rules: None,
            picks: [None; MATCH_SEATS],
            stage: None,
            description: None,
            last_match_sequence: 0,
            own_loaded: None,
            peer_loaded: None,
            own_result: None,
            peer_result: None,
            own_after: None,
            peer_after: None,
            phase_began_milliseconds: None,
            last_heard_milliseconds: None,
            events: VecDeque::with_capacity(EVENT_ROOM),
            unsent_farewell: None,
        })
    }

    pub fn seat(&self) -> MatchSeat {
        self.seat
    }

    pub fn is_quick_match(&self) -> bool {
        self.quick_match
    }

    /// The phase the flow is in, or ended in.
    pub fn phase(&self) -> MatchPhase {
        self.phase
    }

    pub fn end_reason(&self) -> Option<EndReason> {
        self.end
    }

    pub fn is_ended(&self) -> bool {
        self.end.is_some()
    }

    pub fn rules(&self) -> Option<&MatchRules> {
        self.rules.as_ref()
    }

    /// A seat's pick, once made, until the players change characters.
    pub fn chosen_pick(&self, seat: MatchSeat) -> Option<&Pick> {
        self.picks[seat.index()].as_ref()
    }

    /// Seat 0's stage, once picked in a room.
    pub fn stage(&self) -> Option<u32> {
        self.stage
    }

    /// The match being loaded, fought or just over.
    pub fn description(&self) -> Option<&MatchDescription> {
        self.description.as_ref()
    }

    /// The oldest event not yet taken.
    pub fn next_event(&mut self) -> Option<MatchEvent> {
        self.events.pop_front()
    }

    /// Seat 0, once greeted: the rules of the match. The flow goes to picking.
    pub fn send_rules(&mut self, rules: MatchRules, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_owner()?;
        self.check_phase(MatchPhase::Rules)?;
        send(&MatchMessage::Rules(rules.clone()), desk)?;
        self.rules = Some(rules);
        self.begin(MatchPhase::Picking);
        Ok(())
    }

    /// The local cursor moved, before the local pick.
    pub fn move_cursor(&mut self, cell: u32, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_phase(MatchPhase::Picking)?;
        if self.picks[self.seat.index()].is_some() {
            return Err(MatchActionError::AlreadyDone);
        }
        send(&MatchMessage::Cursor { cell }, desk)
    }

    /// The local player picked, once.
    pub fn pick(&mut self, pick: Pick, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_phase(MatchPhase::Picking)?;
        if self.picks[self.seat.index()].is_some() {
            return Err(MatchActionError::AlreadyDone);
        }
        send(&MatchMessage::Pick(pick), desk)?;
        self.picks[self.seat.index()] = Some(pick);
        Ok(())
    }

    /// Seat 0, in a room: the stage cursor moved, before the stage is picked.
    pub fn move_stage_cursor(&mut self, index: u32, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_stage_select()?;
        send(&MatchMessage::StageCursor { index }, desk)
    }

    /// Seat 0, in a room: the stage, once.
    pub fn pick_stage(&mut self, index: u32, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_stage_select()?;
        send(&MatchMessage::StagePick { index }, desk)?;
        self.stage = Some(index);
        Ok(())
    }

    /// Seat 0: the match both peers load, once both picks (and the stage in a room) are known, or
    /// after both chose a rematch, with a new seed. Its picks must be of the characters picked,
    /// its stage the one picked in a room, its rules those sent, and its match sequence greater
    /// than the last agreed. The flow goes to loading.
    pub fn agree(&mut self, description: MatchDescription, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_owner()?;
        self.check_not_ended()?;
        if !matches!(self.phase, MatchPhase::Picking | MatchPhase::Agreeing) {
            return Err(MatchActionError::WrongPhase(self.phase));
        }
        if !self.is_ready_to_agree() {
            return Err(MatchActionError::NotReadyToAgree);
        }
        if !description.has_valid_settings() {
            return Err(MatchActionError::SettingsOutOfRange);
        }
        if !self.fits_choices(&description) {
            return Err(MatchActionError::DescriptionDisagrees);
        }
        if description.match_sequence <= self.last_match_sequence {
            return Err(MatchActionError::StaleMatchSequence);
        }
        send(&MatchMessage::Agreed(description.clone()), desk)?;
        self.adopt(description);
        Ok(())
    }

    /// What this peer loaded for the match, once. When the peer's is known too, the two are
    /// compared: equal, the flow is ready; unequal, it ends.
    pub fn loaded(&mut self, digests: LoadedDigests, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_phase(MatchPhase::Loading)?;
        if self.own_loaded.is_some() {
            return Err(MatchActionError::AlreadyDone);
        }
        if !digests.is_well_formed() {
            return Err(MatchActionError::MalformedDigests);
        }
        send(&MatchMessage::Loaded(digests.clone()), desk)?;
        self.own_loaded = Some(digests);
        self.compare_loads(desk);
        Ok(())
    }

    /// Seat 0, once both loaded the same: the fight begins at tick 0.
    pub fn start(&mut self, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_owner()?;
        self.check_phase(MatchPhase::Ready)?;
        send(&MatchMessage::Start, desk)?;
        self.begin(MatchPhase::Fighting);
        Ok(())
    }

    /// How the match ended, once the tick it ended on is confirmed. The flow stays in the fight
    /// until then, whenever the peer's result came. When the peer's is known, the two are
    /// compared at once: equal, the flow goes to what comes after; unequal, it ends. When it is
    /// not, the flow waits for it in [`MatchPhase::Result`].
    pub fn result(&mut self, result: MatchResult, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        if self.end.is_none() && self.phase == MatchPhase::Result {
            return Err(MatchActionError::AlreadyDone);
        }
        self.check_phase(MatchPhase::Fighting)?;
        send(&MatchMessage::Result(result), desk)?;
        self.own_result = Some(result);
        self.begin(MatchPhase::Result);
        self.compare_results(desk);
        Ok(())
    }

    /// The session found the digests of a confirmed tick to differ. The peer is told, as the
    /// session may have found it on this side only, and the flow ends; a peer told ends with the
    /// same reason.
    /// Allowed in the fight, while waiting for the peer's result, and after the results until
    /// the choices of what comes next are decided.
    pub fn out_of_sync(&mut self, tick: u32, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_not_ended()?;
        // Equal results move the flow on to what comes after, while the game may still run a
        // last tick of the session; until the choices are decided, that tick may still differ.
        if !matches!(
            self.phase,
            MatchPhase::Fighting | MatchPhase::Result | MatchPhase::After
        ) {
            return Err(MatchActionError::WrongPhase(self.phase));
        }
        self.end(EndReason::OutOfSync { tick }, desk);
        Ok(())
    }

    /// What the local player chose after the match, once. Leaving ends the flow at once; the
    /// other choices wait for the peer's.
    pub fn after(&mut self, choice: AfterChoice, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_phase(MatchPhase::After)?;
        if self.own_after.is_some() {
            return Err(MatchActionError::AlreadyDone);
        }
        send(&MatchMessage::After(choice), desk)?;
        self.own_after = Some(choice);
        // The wait for the peer's choice starts now, not when the result screen came up.
        self.phase_began_milliseconds = None;
        if choice == AfterChoice::Leave {
            self.events.push_back(MatchEvent::AfterDecided(AfterOutcome::Left));
            self.end(EndReason::Left, desk);
        } else {
            self.decide_after();
        }
        Ok(())
    }

    /// The local player leaves, in any phase. The flow ends even when the desk has no room for
    /// the `Leave`: it is then kept, and left on the desk by a later call.
    pub fn leave(&mut self, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
        self.check_not_ended()?;
        self.send_farewell(&MatchMessage::Leave, desk);
        self.end(EndReason::Left, desk);
        Ok(())
    }

    /// Whether the flow's last word to the peer, a `Leave` or a `Refused`, still waits for room on
    /// the desk. The game keeps the transport open, and calls [`poll`](Self::poll), until it does
    /// not.
    pub fn has_unsent_farewell(&self) -> bool {
        self.unsent_farewell.is_some()
    }

    /// The transport reported the peer gone.
    pub fn peer_left(&mut self) {
        if self.end.is_none() {
            self.finish(EndReason::PeerLeft);
        }
    }

    /// A message from the peer, `now_milliseconds` after any fixed moment the game keeps to.
    /// Anything malformed, oversized, out of order or not the peer's to send ends the flow.
    pub fn receive(&mut self, bytes: &[u8], now_milliseconds: u64, desk: &mut TransportDesk) {
        self.retry_farewell(desk);
        if self.end.is_some() {
            return;
        }
        self.note_time(now_milliseconds);
        self.last_heard_milliseconds = Some(now_milliseconds);
        let taken = match MatchMessage::decode(bytes) {
            Ok(message) => self.take(message, desk),
            Err(error) => self.take_unreadable(bytes, error, desk),
        };
        if let Err(error) = taken {
            self.end(EndReason::ProtocolError(error), desk);
        }
        self.note_time(now_milliseconds);
    }

    /// The time passes: a phase that waited for the peer too long ends the flow, and a last word
    /// the desk had no room for is left again.
    pub fn poll(&mut self, now_milliseconds: u64, desk: &mut TransportDesk) {
        self.retry_farewell(desk);
        if self.end.is_some() {
            return;
        }
        self.note_time(now_milliseconds);
        let Some(timeout) = self.phase.timeout_milliseconds() else {
            return;
        };
        if !self.is_waiting_for_peer() {
            return;
        }
        let phase_began = self.phase_began_milliseconds.unwrap_or(now_milliseconds);
        let waiting_since = if self.phase == MatchPhase::Picking {
            phase_began.max(self.last_heard_milliseconds.unwrap_or(phase_began))
        } else {
            phase_began
        };
        if now_milliseconds.saturating_sub(waiting_since) >= timeout {
            self.end(EndReason::Timeout(self.phase), desk);
        }
    }

    fn take(&mut self, message: MatchMessage, desk: &mut TransportDesk) -> Result<(), ProtocolError> {
        let message_kind = message.kind();
        if message_kind.is_owner_only() && self.seat.is_owner() {
            return Err(ProtocolError::NotTheOwner(message_kind));
        }
        if message_kind.is_of_stage_select() && self.quick_match {
            return Err(ProtocolError::Unexpected(message_kind));
        }
        let peer = self.seat.other().index();
        let unexpected = Err(ProtocolError::Unexpected(message_kind));
        match message {
            MatchMessage::Hello { key, kind, name } => {
                if self.phase != MatchPhase::Greeting {
                    return unexpected;
                }
                if let Some(part) = key_difference(&self.key, &key) {
                    self.end(EndReason::KeyDiffers(part), desk);
                    return Ok(());
                }
                self.events.push_back(MatchEvent::PeerGreeted { kind, name });
                self.begin(MatchPhase::Rules);
            }
            MatchMessage::Rules(rules) => {
                if self.phase != MatchPhase::Rules {
                    return unexpected;
                }
                self.rules = Some(rules.clone());
                self.events.push_back(MatchEvent::RulesReceived(rules));
                self.begin(MatchPhase::Picking);
            }
            MatchMessage::Cursor { cell } => {
                if self.phase != MatchPhase::Picking || self.picks[peer].is_some() {
                    return unexpected;
                }
                self.events.push_back(MatchEvent::PeerCursorMoved { cell });
            }
            MatchMessage::Pick(pick) => {
                if self.phase != MatchPhase::Picking || self.picks[peer].is_some() {
                    return unexpected;
                }
                self.picks[peer] = Some(pick);
                self.events.push_back(MatchEvent::PeerPicked(pick));
            }
            MatchMessage::StageCursor { index } => {
                if self.phase != MatchPhase::Picking || self.stage.is_some() {
                    return unexpected;
                }
                self.events.push_back(MatchEvent::StageCursorMoved { index });
            }
            MatchMessage::StagePick { index } => {
                if self.phase != MatchPhase::Picking || self.stage.is_some() {
                    return unexpected;
                }
                self.stage = Some(index);
                self.events.push_back(MatchEvent::StagePicked { index });
            }
            MatchMessage::Agreed(description) => {
                if !matches!(self.phase, MatchPhase::Picking | MatchPhase::Agreeing) || !self.is_ready_to_agree() {
                    return unexpected;
                }
                if !self.fits_choices(&description) {
                    return Err(ProtocolError::DescriptionDisagrees);
                }
                if description.match_sequence <= self.last_match_sequence {
                    return Err(ProtocolError::StaleMatchSequence);
                }
                self.adopt(description.clone());
                self.events.push_back(MatchEvent::Agreed(description));
            }
            MatchMessage::Loaded(digests) => {
                if self.phase != MatchPhase::Loading || self.peer_loaded.is_some() {
                    return unexpected;
                }
                self.peer_loaded = Some(digests);
                self.compare_loads(desk);
            }
            MatchMessage::Start => {
                if self.phase != MatchPhase::Ready {
                    return unexpected;
                }
                self.begin(MatchPhase::Fighting);
                self.events.push_back(MatchEvent::Started);
            }
            MatchMessage::Leave => self.finish(EndReason::PeerLeft),
            MatchMessage::Result(result) => {
                if !matches!(self.phase, MatchPhase::Fighting | MatchPhase::Result) || self.peer_result.is_some() {
                    return unexpected;
                }
                // Kept while this peer's fight still runs; compared once this peer's is given.
                self.peer_result = Some(result);
                self.compare_results(desk);
            }
            MatchMessage::After(choice) => {
                if self.phase != MatchPhase::After || self.peer_after.is_some() {
                    return unexpected;
                }
                self.peer_after = Some(choice);
                self.events.push_back(MatchEvent::PeerChoseAfter(choice));
                if choice == AfterChoice::Leave {
                    self.events.push_back(MatchEvent::AfterDecided(AfterOutcome::Left));
                    self.finish(EndReason::PeerLeft);
                } else {
                    self.decide_after();
                }
            }
            MatchMessage::Refused(RefusalReason::OutOfSync { tick }) => self.finish(EndReason::OutOfSync { tick }),
            MatchMessage::Refused(reason) => self.finish(EndReason::PeerRefused(reason)),
        }
        Ok(())
    }

    /// Bytes that are no message of this version. A `Hello` of another version still says whose
    /// key it is, and a key that differs is the better reason to give.
    fn take_unreadable(
        &mut self,
        bytes: &[u8],
        error: ProtocolError,
        desk: &mut TransportDesk,
    ) -> Result<(), ProtocolError> {
        if self.phase == MatchPhase::Greeting {
            let difference =
                MatchMessage::hello_key_of_any_version(bytes).and_then(|key| key_difference(&self.key, &key));
            if let Some(part) = difference {
                self.end(EndReason::KeyDiffers(part), desk);
                return Ok(());
            }
        }
        Err(error)
    }

    /// Whether both picks are known, and the stage in a room, or both chose a rematch.
    fn is_ready_to_agree(&self) -> bool {
        match self.phase {
            MatchPhase::Picking => self.picks.iter().all(Option::is_some) && (self.quick_match || self.stage.is_some()),
            MatchPhase::Agreeing => true,
            _ => false,
        }
    }

    /// Whether a description is of the characters picked, of the stage picked in a room, and of
    /// the rules sent. Palettes are seat 0's to resolve, and a queue match's stage is drawn from
    /// the seed.
    fn fits_choices(&self, description: &MatchDescription) -> bool {
        let picks_fit = self
            .picks
            .iter()
            .zip(&description.picks)
            .all(|(chosen, described)| chosen.is_some_and(|chosen| chosen.same_character(described)));
        let stage_fits = self.quick_match || self.stage == Some(description.stage);
        picks_fit && stage_fits && self.rules.as_ref() == Some(&description.rules)
    }

    fn adopt(&mut self, description: MatchDescription) {
        self.last_match_sequence = description.match_sequence;
        self.description = Some(description);
        self.own_loaded = None;
        self.peer_loaded = None;
        self.own_result = None;
        self.peer_result = None;
        self.own_after = None;
        self.peer_after = None;
        self.begin(MatchPhase::Loading);
    }

    fn compare_loads(&mut self, desk: &mut TransportDesk) {
        let (Some(own), Some(peer)) = (&self.own_loaded, &self.peer_loaded) else {
            return;
        };
        let difference = own.first_difference(peer);
        self.events.push_back(MatchEvent::PeerLoaded { difference });
        match difference {
            Some(data) => self.end(EndReason::DataDiffers(data), desk),
            None => self.begin(MatchPhase::Ready),
        }
    }

    fn compare_results(&mut self, desk: &mut TransportDesk) {
        let (Some(own), Some(peer)) = (self.own_result, self.peer_result) else {
            return;
        };
        let equal = own == peer;
        self.events.push_back(MatchEvent::PeerResult { result: peer, equal });
        if equal {
            self.begin(MatchPhase::After);
        } else {
            self.end(EndReason::ResultsDiffer, desk);
        }
    }

    /// Both chose, and neither left.
    fn decide_after(&mut self) {
        let (Some(own), Some(peer)) = (self.own_after, self.peer_after) else {
            return;
        };
        if own == AfterChoice::Rematch && peer == AfterChoice::Rematch {
            self.events.push_back(MatchEvent::AfterDecided(AfterOutcome::Rematch));
            self.begin(MatchPhase::Agreeing);
        } else {
            self.events
                .push_back(MatchEvent::AfterDecided(AfterOutcome::ChangeCharacters));
            self.picks = [None; MATCH_SEATS];
            self.stage = None;
            self.description = None;
            self.begin(MatchPhase::Picking);
        }
    }

    /// Whether what the phase waits for is the peer's to send.
    fn is_waiting_for_peer(&self) -> bool {
        let seat_one = self.seat == MatchSeat::Second;
        match self.phase {
            MatchPhase::Greeting => true,
            MatchPhase::Rules | MatchPhase::Agreeing | MatchPhase::Ready => seat_one,
            MatchPhase::Picking => {
                let peer_to_pick = self.picks[self.seat.other().index()].is_none();
                // Seat 1 also waits for seat 0's stage, and once it picked, for the description.
                let owner_to_choose = seat_one
                    && ((!self.quick_match && self.stage.is_none()) || self.picks[self.seat.index()].is_some());
                peer_to_pick || owner_to_choose
            }
            MatchPhase::Loading => self.peer_loaded.is_none(),
            MatchPhase::Fighting => false,
            MatchPhase::Result => self.peer_result.is_none(),
            MatchPhase::After => self.own_after.is_some() && self.peer_after.is_none(),
        }
    }

    fn begin(&mut self, phase: MatchPhase) {
        self.phase = phase;
        self.phase_began_milliseconds = None;
    }

    /// Starts the clock of a phase that just began.
    fn note_time(&mut self, now_milliseconds: u64) {
        self.phase_began_milliseconds.get_or_insert(now_milliseconds);
    }

    /// Ends the flow, telling the peer why when it should know. A refusal the desk has no room
    /// for is kept and left again later.
    fn end(&mut self, reason: EndReason, desk: &mut TransportDesk) {
        if let Some(refusal) = reason.refusal() {
            self.send_farewell(&MatchMessage::Refused(refusal), desk);
        }
        self.finish(reason);
    }

    /// Leaves the flow's last word on the desk, or keeps it when the desk has no room.
    fn send_farewell(&mut self, message: &MatchMessage, desk: &mut TransportDesk) {
        self.unsent_farewell = Some(message.encode());
        self.retry_farewell(desk);
    }

    /// Leaves the kept last word on the desk once it has room. Checking for room first lets the
    /// bytes move onto the desk rather than be copied for each try.
    fn retry_farewell(&mut self, desk: &mut TransportDesk) {
        if self.unsent_farewell.is_none() || desk.waiting_requests() >= TRANSPORT_QUEUE_CAPACITY {
            return;
        }
        if let Some(bytes) = self.unsent_farewell.take() {
            // There is room, so a message is always taken.
            let _ = desk.request(TransportRequest::Message(bytes));
        }
    }

    /// Ends the flow without a word to the peer.
    fn finish(&mut self, reason: EndReason) {
        self.end = Some(reason);
        self.events.push_back(MatchEvent::Ended(reason));
    }

    fn check_not_ended(&self) -> Result<(), MatchActionError> {
        match self.end {
            Some(_) => Err(MatchActionError::Ended),
            None => Ok(()),
        }
    }

    fn check_phase(&self, phase: MatchPhase) -> Result<(), MatchActionError> {
        self.check_not_ended()?;
        if self.phase != phase {
            return Err(MatchActionError::WrongPhase(self.phase));
        }
        Ok(())
    }

    fn check_owner(&self) -> Result<(), MatchActionError> {
        if !self.seat.is_owner() {
            return Err(MatchActionError::NotTheOwner);
        }
        Ok(())
    }

    fn check_stage_select(&self) -> Result<(), MatchActionError> {
        self.check_owner()?;
        if self.quick_match {
            return Err(MatchActionError::NoStageInQuickMatch);
        }
        self.check_phase(MatchPhase::Picking)?;
        if self.stage.is_some() {
            return Err(MatchActionError::AlreadyDone);
        }
        Ok(())
    }
}

/// Leaves `message` on the desk for the peer.
fn send(message: &MatchMessage, desk: &mut TransportDesk) -> Result<(), MatchActionError> {
    let bytes = message.encode();
    if bytes.len() > MAXIMUM_MESSAGE_LENGTH {
        return Err(MatchActionError::TooLarge);
    }
    desk.request(TransportRequest::Message(bytes))
        .map_err(|_| MatchActionError::DeskFull)
}

/// The first part in which `theirs` differs from `ours`, in the order protocol, engine, data.
fn key_difference(ours: &MatchKey, theirs: &MatchKey) -> Option<KeyPart> {
    if ours.protocol_version != theirs.protocol_version {
        Some(KeyPart::ProtocolVersion)
    } else if ours.engine_version != theirs.engine_version {
        Some(KeyPart::EngineVersion)
    } else if ours.game_data_digest != theirs.game_data_digest {
        Some(KeyPart::GameData)
    } else {
        None
    }
}
