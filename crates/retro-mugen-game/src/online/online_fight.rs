//! [`OnlineFight`]: a fight run under a rollback session, one seat played here and the other by
//! the peer.

use std::fmt;
use std::ops::Range;

use mugen_ai::{CharacterBriefs, ComputerSeats};
use mugen_fight::{FightData, FightRumble, FightSoundStop, FightState, PERSON_COUNT};
use mugen_input::ButtonSet;
use netplay::rollback::MAXIMUM_PREDICTION_WINDOW;
use netplay::{
    AdvanceReport, ConfirmedInput, DatagramBytes, DatagramReceipt, RollbackSession, SeatSet, SessionSeats,
    SessionSettings, SessionSetupError, SessionStatistics, TickDigest, INPUT_SEATS,
};

use crate::fight_requests::{CarriedOutRequests, FightRequests, SoundRequest, TICKS_A_REQUEST_IS_REMEMBERED};
use crate::fight_tick::FightTick;
use crate::online::fight_simulation::{FightSimulation, FightTimeline, MatchEnd};

// A correction runs again at most the prediction window's ticks, and what they asked for must
// still be remembered then, or it would be heard twice. The tick a request is kept under and the
// fight's tick at a carry can be one apart, which the strict bound leaves room for.
const _: () = assert!(
    MAXIMUM_PREDICTION_WINDOW < TICKS_A_REQUEST_IS_REMEMBERED,
    "a correction goes back no further than requests are remembered"
);

/// The session's type. The fight it runs borrows what it runs on for one call only, so the
/// session names it with any lifetime; it keeps only what the fight saves.
type FightSession = RollbackSession<FightSimulation<'static, 'static>>;

/// The fight's half of an online match: the session, the seat played here, and where the match
/// ended in the timeline the fight is on. A match makes its own; a rematch starts a new one.
#[derive(Clone)]
pub struct OnlineFight {
    session: FightSession,
    local_seat: usize,
    timeline: FightTimeline,
    /// The highest tick the fight has run with every seat's confirmed buttons, as the last tick
    /// left it: no correction of it can come.
    settled_tick: Option<u32>,
}

impl OnlineFight {
    /// A session at tick 0 for `fight` and its `computers` as they are, the person here playing
    /// `local_seat`, which is the fight's person input of that number, and the peer the other.
    /// `settings` are the match's, as both peers agreed them; `briefs` are those of the
    /// characters of `data`.
    pub fn start(
        settings: SessionSettings,
        local_seat: usize,
        fight: &FightState,
        computers: &ComputerSeats,
        data: FightData,
        briefs: &CharacterBriefs,
    ) -> Result<Self, SessionSetupError> {
        assert!(local_seat < PERSON_COUNT, "the local seat is one of the fight's people");
        let seats = SessionSeats {
            local: SeatSet::one(local_seat),
            remote: SeatSet::one(other_seat(local_seat)),
        };
        let timeline = FightTimeline::default();
        // The session saves the starting state into each of its snapshots and runs no tick, so
        // copies made once stand in for the fight.
        let (mut fight, mut computers, mut starting_timeline) = (fight.clone(), computers.clone(), timeline);
        let mut carried_out = CarriedOutRequests::default();
        let starting = FightSimulation {
            fight_tick: FightTick {
                fight: &mut fight,
                computers: &mut computers,
                data,
                briefs,
                carried_out: &mut carried_out,
                requests: &mut NothingRequested,
            },
            timeline: &mut starting_timeline,
        };
        let session = FightSession::starting_from(settings, seats, &starting)?;
        Ok(Self {
            session,
            local_seat,
            timeline,
            settled_tick: None,
        })
    }

    /// Takes a datagram from the peer, received at `now_milliseconds` since the match began.
    /// Corrections it calls for run at the next [`tick`](Self::tick).
    pub fn receive(&mut self, datagram: &[u8], now_milliseconds: u64) -> DatagramReceipt {
        self.session.receive(datagram, now_milliseconds)
    }

    /// Runs the tick that is due, with `local_held` on the local seat: corrects what arrived
    /// differently, then runs a new tick, or stalls, or skips one. Every tick run, new or run
    /// again, goes through [`FightTick::run`]. The datagram to send is written into `outgoing`.
    pub fn tick(
        &mut self,
        now_milliseconds: u64,
        local_held: ButtonSet,
        fight_tick: FightTick,
        outgoing: &mut DatagramBytes,
    ) -> AdvanceReport {
        let mut local_buttons = [ButtonSet::EMPTY; INPUT_SEATS];
        local_buttons[self.local_seat] = local_held;
        let mut simulation = FightSimulation {
            fight_tick,
            timeline: &mut self.timeline,
        };
        let report = self
            .session
            .advance(now_milliseconds, &local_buttons, &mut simulation, outgoing);
        self.settled_tick = self.session.settled_tick();
        report
    }

    /// How the match ended, once the tick it ended on is settled: run with every seat's
    /// confirmed buttons, so no correction can undo it. A knockout on predicted buttons isn't
    /// the end yet. Both peers give the same tick, digest and winner when they are in step.
    pub fn match_is_over(&self) -> Option<MatchEnd> {
        let end = self.timeline.end?;
        (self.settled_tick? >= end.tick).then_some(end)
    }

    /// Where the match ended in the timeline the fight is on now, settled or not.
    pub fn predicted_end(&self) -> Option<MatchEnd> {
        self.timeline.end
    }

    pub fn local_seat(&self) -> usize {
        self.local_seat
    }

    /// The next tick to run: how many have run.
    pub fn current_tick(&self) -> u32 {
        self.session.current_tick()
    }

    /// The highest tick every seat's buttons are known up to, if any is.
    pub fn confirmed_tick(&self) -> Option<u32> {
        self.session.confirmed_tick()
    }

    /// The highest tick the fight has run with every seat's confirmed buttons, after the last
    /// tick.
    pub fn settled_tick(&self) -> Option<u32> {
        self.settled_tick
    }

    /// Every seat's confirmed buttons for the ticks of `ticks` still kept, in order: what a
    /// replay of the match is written from.
    pub fn confirmed_inputs(&self, ticks: Range<u32>) -> impl Iterator<Item = ConfirmedInput> + '_ {
        self.session.confirmed_inputs(ticks)
    }

    /// The oldest tick [`confirmed_inputs`](Self::confirmed_inputs) still has.
    pub fn oldest_confirmed_input(&self) -> u32 {
        self.session.oldest_confirmed_input()
    }

    /// This peer's newest digest of a confirmed tick.
    pub fn latest_confirmed_digest(&self) -> Option<TickDigest> {
        self.session.latest_confirmed_digest()
    }

    pub fn settings(&self) -> &SessionSettings {
        self.session.settings()
    }

    /// What the session has measured of the connection and of rollback since the fight began.
    pub fn statistics(&self) -> &SessionStatistics {
        self.session.statistics()
    }

    /// Starts the recent peaks of [`statistics`](Self::statistics) again.
    pub fn restart_recent_peaks(&mut self) {
        self.session.restart_recent_peaks();
    }
}

/// Two online fights are alike when they are at the same place of the same match: the session's
/// rings, which only the ticks to come read, are left out.
impl PartialEq for OnlineFight {
    fn eq(&self, other: &Self) -> bool {
        self.local_seat == other.local_seat
            && self.timeline == other.timeline
            && self.settled_tick == other.settled_tick
            && self.session.current_tick() == other.session.current_tick()
            && self.session.confirmed_tick() == other.session.confirmed_tick()
            && self.session.latest_confirmed_digest() == other.session.latest_confirmed_digest()
            && self.session.settings() == other.session.settings()
    }
}

impl fmt::Debug for OnlineFight {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter
            .debug_struct("OnlineFight")
            .field("local_seat", &self.local_seat)
            .field("timeline", &self.timeline)
            .field("settled_tick", &self.settled_tick)
            .field("current_tick", &self.session.current_tick())
            .field("confirmed_tick", &self.session.confirmed_tick())
            .field("latest_confirmed_digest", &self.session.latest_confirmed_digest())
            .field("settings", self.session.settings())
            .finish_non_exhaustive()
    }
}

/// The seat the peer plays: two peers, one person each.
fn other_seat(seat: usize) -> usize {
    PERSON_COUNT - 1 - seat
}

/// Where the requests go of the ticks a starting copy never runs.
struct NothingRequested;

impl FightRequests for NothingRequested {
    fn stop_every_sound(&mut self) {}

    fn stop_sound(&mut self, _: &FightSoundStop) {}

    fn sound(&mut self, _: SoundRequest) {}

    fn rumble(&mut self, _: &FightRumble) {}
}
