//! What [`RollbackSession::advance`](crate::RollbackSession::advance) reports: what it did with
//! the tick, and what the game should know.

/// What a session tells the game, once each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionEvent {
    /// The two peers' digests of a confirmed tick differ: they no longer play the same fight.
    /// Reported once, for the first checkpoint that differs.
    OutOfSync { tick: u32, ours: u64, theirs: u64 },
    /// Nothing has come from the other peer for longer than the notice time. Reported again
    /// after the peer is heard from and goes quiet again.
    PeerQuiet,
    /// Nothing has come from the other peer for longer than the timeout. Reported once.
    PeerLost,
    /// The other peer sent a checkpoint no peer keeping to the protocol sends: off the digest
    /// interval, one this peer could never digest, or a new one before the open one was
    /// compared. The match should end, as a desync would, since comparing may never happen
    /// again; the session goes on comparing what valid checkpoints come. Reported once.
    PeerMisbehaved,
    /// The session ran [`LAST_SESSION_TICK`](crate::rollback::LAST_SESSION_TICK) and runs no
    /// more: every call stalls. Reported once.
    TickLimitReached,
}

/// Room for every event one call can report: an out-of-sync, a quiet peer, a lost one, a
/// misbehaving one and the tick limit.
const MAXIMUM_EVENTS: usize = 5;

/// A few events, in the order they happened, kept without allocating.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SessionEvents {
    events: [Option<SessionEvent>; MAXIMUM_EVENTS],
}

impl SessionEvents {
    /// Keeps `event`. Each kind happens at most once between two reports, so the room is never
    /// short; if it were, the newest would be left out.
    pub(crate) fn push(&mut self, event: SessionEvent) {
        if let Some(free) = self.events.iter_mut().find(|slot| slot.is_none()) {
            *free = Some(event);
        }
    }

    /// Hands the events over and keeps none.
    pub(crate) fn take(&mut self) -> SessionEvents {
        std::mem::take(self)
    }

    pub fn iter(&self) -> impl Iterator<Item = SessionEvent> + '_ {
        self.events.iter().flatten().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.events[0].is_none()
    }

    pub fn contains(&self, event: SessionEvent) -> bool {
        self.iter().any(|kept| kept == event)
    }
}

/// What happened to the tick that was due.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewTick {
    /// A new tick ran.
    Ran,
    /// No new tick ran: it would have been further past the confirmed tick than the prediction
    /// window allows.
    Stalled,
    /// No new tick ran, to let the other peer, which is behind, catch up.
    Skipped,
}

/// What one [`advance`](crate::RollbackSession::advance) did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AdvanceReport {
    pub new_tick: NewTick,
    /// Ticks run again because buttons that arrived differed from those predicted.
    pub replayed_ticks: u32,
    pub events: SessionEvents,
}
