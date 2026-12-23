//! [`RollbackSession`]: runs a [`Simulation`] ahead on predicted buttons and corrects it when the
//! real ones arrive.
//!
//! The game's clock decides when a tick is due and calls [`advance`](RollbackSession::advance)
//! once for each; datagrams from the other peer are handed to
//! [`receive`](RollbackSession::receive) as they come. Everything a call needs was made with the
//! session, so neither allocates.
//!
//! **Settled ticks.** A tick is confirmed once every seat's buttons for it and every tick before
//! have arrived. It is settled once, besides, the simulation's timeline has run it with those
//! buttons: it is below the current tick, and no correction waits at or before it. `receive`
//! confirms ticks but leaves the correction to the next `advance`, so between the two a confirmed
//! tick may still be undone; a settled one never is. Results, and digests, are taken of settled
//! ticks.
//!
//! **When a digest is taken.** A checkpoint's digest is of the state after a tick `T` with `T + 1`
//! a multiple of the interval: snapshot `T + 1`. Each time a snapshot at a multiple of the
//! interval is saved, on a new tick or a replayed one, its digest is taken with it. It is used
//! only once `T` is settled. By then any tick up to `T` that ran with buttons other than the
//! confirmed ones was noticed when they arrived, and the correction ran again from there through
//! `T` and saved snapshot `T + 1` anew; so the snapshot holds the state the confirmed buttons
//! give, whether the last run of those ticks was on predictions that turned out right or a
//! replay. See `checkpoint_exchange.rs` for how the peers agree on `T`.

use std::ops::Range;

use mugen_input::ButtonSet;

use crate::rollback::checkpoint_exchange::{CheckpointExchange, CheckpointRole, TickDigest};
use crate::rollback::confirmed_timeline::{ConfirmedInput, ConfirmedTimeline};
use crate::rollback::seat_set::SeatSet;
use crate::rollback::seat_timeline::{Recorded, SeatTimeline, INPUT_RING_TICKS};
use crate::rollback::session_event::{AdvanceReport, NewTick, SessionEvent, SessionEvents};
use crate::rollback::session_settings::{
    SessionSettings, MAXIMUM_DIGEST_INTERVAL, MAXIMUM_INPUT_DELAY, MAXIMUM_PREDICTION_WINDOW,
};
use crate::rollback::session_statistics::{SessionStatistics, StatisticsPeaks, TimeSyncReading};
use crate::rollback::simulation::{Simulation, INPUT_SEATS};
use crate::rollback::snapshot_ring::SnapshotRing;
use crate::rollback::time_sync::TimeSync;
use crate::rollback::wire::{self, ClockEcho, DatagramFault, DatagramHeader, MAXIMUM_SENT_TICKS};
use crate::transport::DatagramBytes;

/// What the seat rings must hold at the most: the other peer runs as far as the prediction window
/// past what it has of ours, which is the delay past our tick, and plays its own buttons the
/// delay later still; a tick of slack.
const _: () = assert!(2 * MAXIMUM_PREDICTION_WINDOW + 2 * MAXIMUM_INPUT_DELAY + 1 < INPUT_RING_TICKS);

/// No tick needs correcting.
const NO_CORRECTION: u32 = u32::MAX;

/// The last tick a session runs; then it stalls and says so. Over a year at 60 ticks a second,
/// and half of what a `u32` numbers, so that no tick plus a delay, a window, a ring or a
/// datagram's span ever overflows.
pub const LAST_SESSION_TICK: u32 = u32::MAX / 2;

/// Why no new tick ran.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StallCause {
    /// The prediction window is used up: the peer's buttons are awaited.
    WaitingForPeer,
    /// The peer has not acknowledged enough of this peer's buttons for a new one to be kept.
    NoRoomForLocal,
}

/// The newest clock of the peer's, and when it came on this peer's clock: what the next datagram
/// echoes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PeerClock {
    clock_milliseconds: u32,
    received_at_milliseconds: u64,
}

/// Which seats each peer holds. Seats neither holds have no buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionSeats {
    pub local: SeatSet,
    pub remote: SeatSet,
}

impl SessionSeats {
    fn held(self) -> SeatSet {
        self.local.union(self.remote)
    }
}

/// Why a session could not be made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionSetupError {
    NoLocalSeat,
    NoRemoteSeat,
    /// A seat is both this peer's and the other's.
    SeatHeldTwice,
    /// Above [`MAXIMUM_INPUT_DELAY`].
    InputDelayTooLong,
    /// 0, or above [`MAXIMUM_PREDICTION_WINDOW`].
    PredictionWindowOutOfRange,
    /// 0, or above [`MAXIMUM_DIGEST_INTERVAL`].
    DigestIntervalOutOfRange,
}

/// What [`RollbackSession::receive`] did with a datagram.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DatagramReceipt {
    Accepted,
    /// It was malformed, of another wire version or match, or from seats the other peer does not hold.
    Dropped,
}

pub struct RollbackSession<S: Simulation> {
    settings: SessionSettings,
    seats: SessionSeats,
    timelines: [SeatTimeline; INPUT_SEATS],
    snapshots: SnapshotRing<S::Saved>,
    confirmed: ConfirmedTimeline,
    checkpoints: CheckpointExchange,
    time_sync: TimeSync,
    /// The next tick to run.
    current_tick: u32,
    /// The earliest tick whose buttons arrived other than those it ran with.
    correct_from: u32,
    /// The other peer has every tick of this peer's seats below this.
    acknowledged_by_peer: u32,
    /// The last tick this session runs: [`LAST_SESSION_TICK`], lower in tests.
    last_tick: u32,
    tick_limit_reported: bool,
    misbehavior_reported: bool,
    last_heard_milliseconds: u64,
    quiet_reported: bool,
    lost_reported: bool,
    out_of_sync_reported: bool,
    pending_events: SessionEvents,
    statistics: SessionStatistics,
    /// When the last datagram was received, for the gap to the next.
    last_arrival_milliseconds: Option<u64>,
    newest_peer_clock: Option<PeerClock>,
}

/// A copy that goes on from where this one is, as a save of the whole game copies it.
impl<S: Simulation> Clone for RollbackSession<S>
where
    S::Saved: Clone,
{
    fn clone(&self) -> Self {
        Self {
            settings: self.settings,
            seats: self.seats,
            timelines: self.timelines.clone(),
            snapshots: self.snapshots.clone(),
            confirmed: self.confirmed.clone(),
            checkpoints: self.checkpoints.clone(),
            time_sync: self.time_sync.clone(),
            current_tick: self.current_tick,
            correct_from: self.correct_from,
            acknowledged_by_peer: self.acknowledged_by_peer,
            last_tick: self.last_tick,
            tick_limit_reported: self.tick_limit_reported,
            misbehavior_reported: self.misbehavior_reported,
            last_heard_milliseconds: self.last_heard_milliseconds,
            quiet_reported: self.quiet_reported,
            lost_reported: self.lost_reported,
            out_of_sync_reported: self.out_of_sync_reported,
            pending_events: self.pending_events,
            statistics: self.statistics,
            last_arrival_milliseconds: self.last_arrival_milliseconds,
            newest_peer_clock: self.newest_peer_clock,
        }
    }
}

impl<S: Simulation> RollbackSession<S> {
    /// A session at tick 0, with `simulation` as the state before it. The snapshots are made here,
    /// each with [`Simulation::new_saved`].
    pub fn new(settings: SessionSettings, seats: SessionSeats, simulation: &S) -> Result<Self, SessionSetupError> {
        Self::starting_from(settings, seats, simulation)
    }

    /// Like [`new`](Self::new), from a simulation of any type that saves what `S` saves. A
    /// simulation that borrows what it runs on is made for one call and let go, so the session's
    /// type names it with any lifetime, and each call is given one made for it: the session keeps
    /// only what is saved.
    pub fn starting_from<T: Simulation<Saved = S::Saved>>(
        settings: SessionSettings,
        seats: SessionSeats,
        simulation: &T,
    ) -> Result<Self, SessionSetupError> {
        if seats.local.is_empty() {
            return Err(SessionSetupError::NoLocalSeat);
        }
        if seats.remote.is_empty() {
            return Err(SessionSetupError::NoRemoteSeat);
        }
        if seats.local.intersects(seats.remote) {
            return Err(SessionSetupError::SeatHeldTwice);
        }
        if settings.input_delay > MAXIMUM_INPUT_DELAY {
            return Err(SessionSetupError::InputDelayTooLong);
        }
        if settings.prediction_window == 0 || settings.prediction_window > MAXIMUM_PREDICTION_WINDOW {
            return Err(SessionSetupError::PredictionWindowOutOfRange);
        }
        if settings.digest_interval == 0 || settings.digest_interval > MAXIMUM_DIGEST_INTERVAL {
            return Err(SessionSetupError::DigestIntervalOutOfRange);
        }
        let delay = settings.input_delay;
        let lowest_seat = seats.held().iter().next();
        let role = if lowest_seat.is_some_and(|seat| seats.local.contains(seat)) {
            CheckpointRole::Chooser
        } else {
            CheckpointRole::Follower
        };
        // Snapshots from the confirmed tick to the current one, both included.
        let mut snapshots = SnapshotRing::new(settings.prediction_window + 1, simulation);
        snapshots.save(0, simulation, false);
        let mut session = Self {
            settings,
            seats,
            timelines: std::array::from_fn(|_| SeatTimeline::new(delay)),
            snapshots,
            confirmed: ConfirmedTimeline::new(),
            checkpoints: CheckpointExchange::new(role, settings.digest_interval),
            time_sync: TimeSync::new(),
            current_tick: 0,
            correct_from: NO_CORRECTION,
            acknowledged_by_peer: delay,
            last_tick: LAST_SESSION_TICK,
            tick_limit_reported: false,
            misbehavior_reported: false,
            last_heard_milliseconds: 0,
            quiet_reported: false,
            lost_reported: false,
            out_of_sync_reported: false,
            pending_events: SessionEvents::default(),
            statistics: SessionStatistics::default(),
            last_arrival_milliseconds: None,
            newest_peer_clock: None,
        };
        session.extend_confirmed();
        Ok(session)
    }

    /// Runs the tick that is due: corrects what arrived differently, then runs a new tick, or
    /// stalls, or skips one, and writes the datagram to send into `outgoing`. Call it once per
    /// due tick, stalled or not, so the other peer keeps hearing from this one.
    ///
    /// `local_buttons` are read for this peer's seats only. They are played `input_delay` ticks
    /// later, and only when a new tick runs: a call that stalls or skips leaves them out, and the
    /// next call gives the buttons held then.
    ///
    /// `simulation` may be of any type that saves what `S` saves; see
    /// [`starting_from`](Self::starting_from).
    pub fn advance<T: Simulation<Saved = S::Saved>>(
        &mut self,
        now_milliseconds: u64,
        local_buttons: &[ButtonSet; INPUT_SEATS],
        simulation: &mut T,
        outgoing: &mut DatagramBytes,
    ) -> AdvanceReport {
        let replayed_ticks = self.correct(simulation);
        self.settle_checkpoint();
        self.statistics.time_sync = self.time_sync_reading();
        self.time_sync.count_due_tick();
        let new_tick = if self.current_tick > self.last_tick {
            if !std::mem::replace(&mut self.tick_limit_reported, true) {
                self.pending_events.push(SessionEvent::TickLimitReached);
            }
            self.statistics.stutters.tick_limit = self.statistics.stutters.tick_limit.saturating_add(1);
            NewTick::Stalled
        } else if let Some(cause) = self.stall_cause() {
            match cause {
                StallCause::WaitingForPeer => {
                    self.statistics.stutters.waiting_for_peer =
                        self.statistics.stutters.waiting_for_peer.saturating_add(1);
                    // A tick this peer waited is a tick of its lead given up: it stands for the
                    // skip the time sync was about to make.
                    if self.time_sync.skip_is_due() {
                        self.time_sync.skipped();
                    }
                }
                StallCause::NoRoomForLocal => {
                    self.statistics.stutters.no_room_for_local =
                        self.statistics.stutters.no_room_for_local.saturating_add(1)
                }
            }
            NewTick::Stalled
        } else if self.time_sync.skip_is_due() {
            self.time_sync.skipped();
            self.statistics.stutters.skips = self.statistics.stutters.skips.saturating_add(1);
            self.statistics.time_sync_at_last_skip = self.statistics.time_sync;
            NewTick::Skipped
        } else {
            self.run_new_tick(local_buttons, simulation);
            self.settle_checkpoint();
            NewTick::Ran
        };
        if new_tick != NewTick::Ran {
            self.time_sync.tick_not_run();
        }
        self.listen_for_silence(now_milliseconds);
        self.checkpoints
            .choose(self.recorded_until(self.seats.local), self.last_tick);
        self.write_datagram(now_milliseconds, outgoing);
        AdvanceReport {
            new_tick,
            replayed_ticks,
            events: self.pending_events.take(),
        }
    }

    /// Takes a datagram from the other peer, received at `now_milliseconds`. Untrusted bytes:
    /// what is not a datagram of this match from the other peer's seats is dropped. Corrections
    /// it calls for run at the next [`advance`](Self::advance): until then
    /// [`confirmed_tick`](Self::confirmed_tick) may be past ticks that are still to be undone, and
    /// [`settled_tick`](Self::settled_tick) is not.
    pub fn receive(&mut self, datagram: &[u8], now_milliseconds: u64) -> DatagramReceipt {
        let received = match wire::decode(datagram, self.settings.match_identifier) {
            Ok(received) => received,
            Err(DatagramFault::OtherMatch) => {
                self.statistics.datagrams.other_match = self.statistics.datagrams.other_match.saturating_add(1);
                return DatagramReceipt::Dropped;
            }
            Err(DatagramFault::Malformed) => {
                self.statistics.datagrams.malformed = self.statistics.datagrams.malformed.saturating_add(1);
                return DatagramReceipt::Dropped;
            }
        };
        let header = received.header;
        if header.sender_seats != self.seats.remote {
            self.statistics.datagrams.malformed = self.statistics.datagrams.malformed.saturating_add(1);
            return DatagramReceipt::Dropped;
        }
        self.measure_arrival(&header, now_milliseconds);
        self.last_heard_milliseconds = self.last_heard_milliseconds.max(now_milliseconds);
        self.quiet_reported = false;
        let local_recorded_until = self.recorded_until(self.seats.local);
        self.acknowledged_by_peer = self
            .acknowledged_by_peer
            .max(header.received_until.min(local_recorded_until));
        let keep_from = self.confirmed.confirmed_until();
        for tick_offset in 0..usize::from(header.input_ticks) {
            // `decode` made sure the last tick sent fits.
            let tick = header.first_input_tick + tick_offset as u32;
            for (seat_position, seat) in self.seats.remote.iter().enumerate() {
                let buttons = received.buttons(tick_offset, seat_position);
                let timeline = &mut self.timelines[seat];
                let kept = timeline.record(tick, buttons, keep_from) == Recorded::Kept;
                if kept && tick < self.current_tick && buttons != timeline.used(tick) {
                    self.correct_from = self.correct_from.min(tick);
                }
            }
        }
        self.extend_confirmed();
        self.time_sync.observe(
            self.current_tick,
            header.sender_tick,
            header.sender_advantage,
            // A datagram echoes this peer's clock once its sender has heard from this peer.
            header.echo.is_some(),
        );
        // The sender chose its checkpoint at or before its own buttons ended, and at most two
        // intervals further.
        let plausible_until = u64::from(header.sender_tick)
            + u64::from(MAXIMUM_INPUT_DELAY)
            + 2 * u64::from(self.settings.digest_interval);
        let (current_tick, last_tick) = (self.current_tick, self.last_tick);
        let snapshots = &self.snapshots;
        // The snapshot after the tick is yet to be made, or is kept with its digest; once kept,
        // it stays until the tick settles (see `checkpoint_exchange.rs`).
        let settleable = |tick: u32| {
            let after = u64::from(tick) + 1;
            u64::from(tick) <= plausible_until
                && tick <= last_tick
                && (after > u64::from(current_tick) || snapshots.digest(tick + 1).is_some())
        };
        let receipt = self.checkpoints.receive(header.checkpoint, settleable);
        if receipt.misbehaved && !std::mem::replace(&mut self.misbehavior_reported, true) {
            self.pending_events.push(SessionEvent::PeerMisbehaved);
        }
        if let Some(event) = receipt.event {
            self.report_out_of_sync(event);
        }
        DatagramReceipt::Accepted
    }

    /// The next tick to run: how many ticks have run.
    pub fn current_tick(&self) -> u32 {
        self.current_tick
    }

    /// The highest tick every seat's buttons are known up to, if any is. The simulation may not
    /// have run it with them yet; results are taken at [`settled_tick`](Self::settled_tick).
    pub fn confirmed_tick(&self) -> Option<u32> {
        self.confirmed.confirmed_until().checked_sub(1)
    }

    /// The highest tick the simulation's timeline has run with every seat's confirmed buttons,
    /// through it and every tick before, and that no waiting correction will undo, if any is.
    /// What the simulation showed after this tick is final: a match's result, the knockout, is
    /// taken here.
    pub fn settled_tick(&self) -> Option<u32> {
        self.settled_until().checked_sub(1)
    }

    /// Every seat's confirmed buttons for the ticks of `ticks` that are confirmed and still kept,
    /// in order. The latest [`CONFIRMED_HISTORY_TICKS`](crate::rollback::CONFIRMED_HISTORY_TICKS)
    /// are kept.
    pub fn confirmed_inputs(&self, ticks: Range<u32>) -> impl Iterator<Item = ConfirmedInput> + '_ {
        self.confirmed.inputs(ticks)
    }

    /// The oldest tick [`confirmed_inputs`](Self::confirmed_inputs) still has.
    pub fn oldest_confirmed_input(&self) -> u32 {
        self.confirmed.oldest_kept()
    }

    /// This peer's newest digest of a checkpoint, a settled tick.
    pub fn latest_confirmed_digest(&self) -> Option<TickDigest> {
        self.checkpoints.latest_own()
    }

    /// What the session has measured of the connection and of rollback, since it began.
    pub fn statistics(&self) -> &SessionStatistics {
        &self.statistics
    }

    /// Starts the recent peaks of [`statistics`](Self::statistics) again, for a host that reports
    /// every few seconds.
    pub fn restart_recent_peaks(&mut self) {
        self.statistics.recent_peaks = StatisticsPeaks::default();
    }

    /// How many ticks ahead of the other peer this one is taken to run; behind when negative.
    pub fn ticks_ahead(&self) -> i32 {
        self.time_sync.doubled_advantage() / 2
    }

    pub fn settings(&self) -> &SessionSettings {
        &self.settings
    }

    pub fn seats(&self) -> SessionSeats {
        self.seats
    }

    /// Every tick below this has every held seat's buttons.
    fn confirmed_until(&self) -> u32 {
        self.confirmed.confirmed_until()
    }

    /// Every tick below this is settled.
    fn settled_until(&self) -> u32 {
        self.confirmed_until().min(self.current_tick).min(self.correct_from)
    }

    /// Every tick below this has the buttons of every seat of `seats`.
    fn recorded_until(&self, seats: SeatSet) -> u32 {
        seats
            .iter()
            .map(|seat| self.timelines[seat].confirmed_until())
            .min()
            .unwrap_or(0)
    }

    /// The first tick of this peer's buttons still needed: for corrections, for the confirmed
    /// timeline, or because the other peer has not acknowledged it.
    fn keep_local_from(&self) -> u32 {
        self.confirmed_until().min(self.acknowledged_by_peer)
    }

    /// Why a new tick may not run now, if it may not.
    fn stall_cause(&self) -> Option<StallCause> {
        let tick = u64::from(self.current_tick);
        let within_window = tick < u64::from(self.confirmed_until()) + u64::from(self.settings.prediction_window);
        let newest_local = tick + u64::from(self.settings.input_delay);
        let room_for_local = newest_local < u64::from(self.keep_local_from()) + u64::from(INPUT_RING_TICKS);
        if !within_window {
            Some(StallCause::WaitingForPeer)
        } else if !room_for_local {
            Some(StallCause::NoRoomForLocal)
        } else {
            None
        }
    }

    fn time_sync_reading(&self) -> TimeSyncReading {
        TimeSyncReading {
            local_advantage: self.time_sync.local_advantage(),
            remote_advantage: self.time_sync.remote_advantage(),
            ticks_ahead: self.ticks_ahead(),
        }
    }

    /// Counts a datagram read, the gap since the one before, whether it came after a newer one,
    /// and the round trip its echo gives; and keeps its clock for the next datagram to echo.
    fn measure_arrival(&mut self, header: &DatagramHeader, now_milliseconds: u64) {
        let datagrams = &mut self.statistics.datagrams;
        datagrams.received = datagrams.received.saturating_add(1);
        if let Some(previous) = self.last_arrival_milliseconds {
            self.statistics.take_gap(now_milliseconds.saturating_sub(previous));
        }
        self.last_arrival_milliseconds = Some(now_milliseconds.max(self.last_arrival_milliseconds.unwrap_or(0)));
        let newer = self
            .newest_peer_clock
            .is_none_or(|newest| header.sender_clock_milliseconds >= newest.clock_milliseconds);
        if newer {
            self.newest_peer_clock = Some(PeerClock {
                clock_milliseconds: header.sender_clock_milliseconds,
                received_at_milliseconds: now_milliseconds,
            });
        } else {
            self.statistics.datagrams.late = self.statistics.datagrams.late.saturating_add(1);
        }
        if let Some(echo) = header.echo {
            // This peer's clock as it wrote the datagram echoed, and how long the peer held it.
            let away = u64::from(echo.clock_milliseconds) + u64::from(echo.held_milliseconds);
            if let Some(round_trip) = now_milliseconds.checked_sub(away) {
                self.statistics
                    .take_round_trip(round_trip.min(u64::from(u32::MAX)) as u32);
            }
        }
    }

    fn run_new_tick<T: Simulation<Saved = S::Saved>>(
        &mut self,
        local_buttons: &[ButtonSet; INPUT_SEATS],
        simulation: &mut T,
    ) {
        let tick = self.current_tick;
        let keep_from = self.keep_local_from();
        for seat in self.seats.local.iter() {
            self.timelines[seat].record(tick + self.settings.input_delay, local_buttons[seat], keep_from);
        }
        self.extend_confirmed();
        // This tick and those before it back to the confirmed one run on predicted buttons.
        let predicted_ticks = (tick + 1).saturating_sub(self.confirmed_until());
        self.statistics.take_new_tick(predicted_ticks);
        let buttons = self.buttons_to_run(tick);
        simulation.advance(&buttons, false);
        self.current_tick = tick + 1;
        self.save_snapshot(self.current_tick, simulation);
    }

    /// Restores the snapshot of the earliest tick whose buttons arrived different, and runs from
    /// there to the current tick again. Gives how many ticks ran again.
    fn correct<T: Simulation<Saved = S::Saved>>(&mut self, simulation: &mut T) -> u32 {
        let from = std::mem::replace(&mut self.correct_from, NO_CORRECTION);
        if from >= self.current_tick {
            return 0;
        }
        // The window keeps every tick from the confirmed one on, and only those can differ.
        if !self.snapshots.restore(from, simulation) {
            debug_assert!(false, "the snapshot of tick {from} is kept");
            return 0;
        }
        for tick in from..self.current_tick {
            let buttons = self.buttons_to_run(tick);
            simulation.advance(&buttons, true);
            self.save_snapshot(tick + 1, simulation);
        }
        let depth = self.current_tick - from;
        self.statistics.take_correction(depth);
        depth
    }

    /// Every seat's buttons for `tick`, real or predicted, kept as what it runs with.
    fn buttons_to_run(&mut self, tick: u32) -> [ButtonSet; INPUT_SEATS] {
        let held = self.seats.held();
        let mut buttons = [ButtonSet::EMPTY; INPUT_SEATS];
        for seat in held.iter() {
            buttons[seat] = self.timelines[seat].use_for(tick);
        }
        buttons
    }

    fn save_snapshot<T: Simulation<Saved = S::Saved>>(&mut self, tick: u32, simulation: &T) {
        let interval = self.settings.digest_interval;
        let with_digest = interval != 0 && tick != 0 && tick.is_multiple_of(interval);
        self.snapshots.save(tick, simulation, with_digest);
    }

    /// Moves the confirmed tick up to what every held seat has, writing each tick it passes.
    fn extend_confirmed(&mut self) {
        let until = self.recorded_until(self.seats.held());
        while self.confirmed.confirmed_until() < until {
            let tick = self.confirmed.confirmed_until();
            let mut buttons = [ButtonSet::EMPTY; INPUT_SEATS];
            for seat in self.seats.held().iter() {
                buttons[seat] = self.timelines[seat].buttons(tick);
            }
            self.confirmed.push(buttons);
        }
    }

    /// Takes this peer's digest of the open checkpoint once it is settled; see the module's notes
    /// for why it is right.
    fn settle_checkpoint(&mut self) {
        let settled_until = self.settled_until();
        let snapshots = &self.snapshots;
        if let Some(event) = self.checkpoints.settle(settled_until, |tick| snapshots.digest(tick)) {
            self.report_out_of_sync(event);
        }
    }

    fn report_out_of_sync(&mut self, event: SessionEvent) {
        if !self.out_of_sync_reported {
            self.out_of_sync_reported = true;
            self.pending_events.push(event);
        }
    }

    fn listen_for_silence(&mut self, now_milliseconds: u64) {
        let silence = now_milliseconds.saturating_sub(self.last_heard_milliseconds);
        if silence > self.settings.notice_milliseconds && !self.quiet_reported {
            self.quiet_reported = true;
            self.pending_events.push(SessionEvent::PeerQuiet);
        }
        if silence > self.settings.timeout_milliseconds && !self.lost_reported {
            self.lost_reported = true;
            self.pending_events.push(SessionEvent::PeerLost);
        }
    }

    /// Every tick of this peer's buttons the other peer has not acknowledged, oldest first, at
    /// most [`MAXIMUM_SENT_TICKS`]; what this peer has of the other's; and the open checkpoint.
    fn write_datagram(&self, now_milliseconds: u64, outgoing: &mut DatagramBytes) {
        let recorded_until = self.recorded_until(self.seats.local);
        let first_input_tick = self.acknowledged_by_peer.min(recorded_until);
        let input_ticks = (recorded_until - first_input_tick).min(MAXIMUM_SENT_TICKS as u32);
        let header = DatagramHeader {
            match_identifier: self.settings.match_identifier,
            sender_seats: self.seats.local,
            sender_advantage: self.time_sync.local_advantage(),
            sender_tick: self.current_tick,
            // A session's clock is milliseconds since its match began: a `u32` holds 49 days.
            sender_clock_milliseconds: now_milliseconds as u32,
            echo: self.newest_peer_clock.map(|peer| ClockEcho {
                clock_milliseconds: peer.clock_milliseconds,
                held_milliseconds: now_milliseconds
                    .saturating_sub(peer.received_at_milliseconds)
                    .min(u64::from(u16::MAX)) as u16,
            }),
            received_until: self.recorded_until(self.seats.remote),
            first_input_tick,
            input_ticks: input_ticks as u8,
            checkpoint: self.checkpoints.note(),
        };
        let timelines = &self.timelines;
        wire::encode(
            &header,
            |tick_offset, seat| timelines[seat].buttons(first_input_tick + tick_offset as u32),
            outgoing,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A count of ticks, all a session needs to be run.
    struct Counter {
        ticks: u32,
    }

    impl Simulation for Counter {
        type Saved = u32;

        fn new_saved(&self) -> u32 {
            0
        }

        fn save(&self, into: &mut u32) {
            *into = self.ticks;
        }

        fn restore(&mut self, from: &u32) {
            self.ticks = *from;
        }

        fn advance(&mut self, _buttons: &[ButtonSet; INPUT_SEATS], _replayed: bool) {
            self.ticks += 1;
        }

        fn digest(&self) -> u64 {
            u64::from(self.ticks)
        }
    }

    /// The last tick the sessions of these tests run.
    const LAST_TICK: u32 = 40;

    /// Two sessions that end at [`LAST_TICK`], made with `settings` and run in step, each
    /// datagram arriving on the next call, well past their end. Gives each one's current tick,
    /// how many ticks its simulation ran, and its events.
    fn run_to_the_end(settings: SessionSettings) -> [(u32, u32, Vec<SessionEvent>); 2] {
        let seats = |local, remote| SessionSeats {
            local: SeatSet::one(local),
            remote: SeatSet::one(remote),
        };
        let mut counters = [Counter { ticks: 0 }, Counter { ticks: 0 }];
        let mut sessions = [
            RollbackSession::new(settings, seats(0, 1), &counters[0]).unwrap(),
            RollbackSession::new(settings, seats(1, 0), &counters[1]).unwrap(),
        ];
        for session in &mut sessions {
            session.last_tick = LAST_TICK;
        }
        let mut outgoing = [DatagramBytes::new(); 2];
        let mut events = [Vec::new(), Vec::new()];
        for _ in 0..2 * LAST_TICK {
            for index in 0..2 {
                let incoming = outgoing[1 - index];
                sessions[index].receive(incoming.as_slice(), 0);
                let past_the_last = sessions[index].current_tick() > LAST_TICK;
                let report = sessions[index].advance(
                    0,
                    &[ButtonSet::EMPTY; INPUT_SEATS],
                    &mut counters[index],
                    &mut outgoing[index],
                );
                if past_the_last {
                    assert_eq!(report.new_tick, NewTick::Stalled);
                }
                events[index].extend(report.events.iter());
            }
        }
        std::array::from_fn(|index| {
            (
                sessions[index].current_tick(),
                counters[index].ticks,
                std::mem::take(&mut events[index]),
            )
        })
    }

    #[test]
    fn stops_after_its_last_tick_and_says_so_once() {
        for (current_tick, ticks_run, events) in run_to_the_end(SessionSettings::default()) {
            assert_eq!(current_tick, LAST_TICK + 1);
            assert_eq!(ticks_run, LAST_TICK + 1);
            assert_eq!(events, [SessionEvent::TickLimitReached]);
        }
    }

    #[test]
    fn opens_no_checkpoint_past_its_last_tick() {
        // The first checkpoint would be past the end: none is opened, and the follower has
        // nothing to refuse.
        let settings = SessionSettings {
            digest_interval: 2 * LAST_TICK,
            ..SessionSettings::default()
        };
        for (_, _, events) in run_to_the_end(settings) {
            assert_eq!(events, [SessionEvent::TickLimitReached]);
        }
    }

    #[test]
    fn refuses_a_digest_interval_that_cannot_work() {
        let counter = Counter { ticks: 0 };
        let seats = SessionSeats {
            local: SeatSet::one(0),
            remote: SeatSet::one(1),
        };
        for digest_interval in [0, MAXIMUM_DIGEST_INTERVAL + 1, u32::MAX] {
            let settings = SessionSettings {
                digest_interval,
                ..SessionSettings::default()
            };
            let refused = RollbackSession::new(settings, seats, &counter).err();
            assert_eq!(
                refused,
                Some(SessionSetupError::DigestIntervalOutOfRange),
                "{digest_interval}"
            );
        }
        let longest = SessionSettings {
            digest_interval: MAXIMUM_DIGEST_INTERVAL,
            ..SessionSettings::default()
        };
        assert!(RollbackSession::new(longest, seats, &counter).is_ok());
    }
}
