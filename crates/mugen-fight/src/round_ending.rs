//! [`RoundEnding`] and [`RoundResult`]: how a round ended, and how far its end has gone.

use crate::round_cover::ROUND_FADE_TIME;
use crate::{MOST_ROOT_PLAYERS, SIDE_COUNT};

/// How a round was decided, with the side that won it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoundResult {
    KnockOut {
        winner: usize,
    },
    /// Both sides knocked out, which nobody wins.
    DoubleKnockOut,
    /// The timer ran out: nobody wins when the life left doesn't tell the sides apart.
    TimeOver {
        winner: Option<usize>,
    },
}

impl RoundResult {
    /// The side that won the round, `None` for a draw.
    pub const fn winner(self) -> Option<usize> {
        match self {
            Self::KnockOut { winner } => Some(winner),
            Self::DoubleKnockOut => None,
            Self::TimeOver { winner } => winner,
        }
    }
}

/// A decided round, from the tick that decided it to the next round.
///
/// Two kinds of ticks count here. Those that run, which knockout slow motion holds some back
/// from, take the round through its end. Every tick, held ones too, goes by for its calls, so that
/// slow motion doesn't stretch them. Follows Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RoundEnding {
    /// What was decided, which can change until the round is counted.
    pub result: RoundResult,
    /// The sides the round counted as a win for, both or neither after a draw. `None` until it
    /// is counted, at `over.hittime`.
    pub wins: Option<[bool; SIDE_COUNT]>,
    /// Ticks run since the one that decided it.
    pub ticks: i32,
    /// Ticks the KO, DKO or TO call has counted: every tick, the one that decided the round
    /// included.
    pub call_ticks: i32,
    /// The win poses' part, `RoundState` 4, once it has started.
    pub poses: Option<WinPoses>,
}

impl RoundEnding {
    /// The end of a round just decided as `result`.
    pub const fn of(result: RoundResult) -> Self {
        Self {
            result,
            wins: None,
            ticks: 0,
            call_ticks: 0,
            poses: None,
        }
    }

    /// The end of a tick that ran.
    pub fn end_tick(&mut self) {
        self.ticks += 1;
        if let Some(poses) = &mut self.poses {
            poses.ticks += 1;
        }
    }
}

/// The win poses' part of a round's end: the wait for `over.wintime`, the poses, and the fade out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WinPoses {
    /// Ticks run since it started.
    pub ticks: i32,
    /// Ticks the win or draw call has counted: every tick, this part's first included.
    pub call_ticks: i32,
    /// Which of [`ticks`](Self::ticks) the round ends on. `RoundNotOver` moves it on, and a press
    /// brings it nearer.
    pub ends_at: i32,
    /// Whether a press skipped the rest of it, which `RoundNotOver` can then no longer hold.
    pub skipped: bool,
    /// From `over.wintime`, as the poses start: the players still to be sent to theirs, as a hit
    /// pause holds them back. `None` before.
    pub posing: Option<RootsWaiting>,
    /// The life each root player of the winning side still gets back for the round. `None` until
    /// the round is counted, which says whether the match goes on.
    pub life_back: Option<LifeBack>,
}

/// By root slot, whether a player is still to be sent to its win, lose or draw state.
pub(crate) type RootsWaiting = [bool; MOST_ROOT_PLAYERS];
/// By root slot, the life points a player still gets back.
pub(crate) type LifeBack = [i32; MOST_ROOT_PLAYERS];

impl WinPoses {
    /// As it starts, to last `over_time` ticks, or as long as the fade out when that is longer.
    /// Follows Ikemen-GO.
    pub fn lasting(over_time: i32) -> Self {
        Self {
            ticks: 0,
            call_ticks: 0,
            ends_at: over_time.max(ROUND_FADE_TIME),
            skipped: false,
            posing: None,
            life_back: None,
        }
    }
}

/// How it ended, then who won where that says it.
impl crate::StateDigest for RoundResult {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::KnockOut { winner } => {
                hasher.write_word(0);
                winner.digest_into(hasher);
            }
            Self::DoubleKnockOut => hasher.write_word(1),
            Self::TimeOver { winner } => {
                hasher.write_word(2);
                winner.digest_into(hasher);
            }
        }
    }
}
crate::digest_fields!(RoundEnding {
    result,
    wins,
    ticks,
    call_ticks,
    poses
});
crate::digest_fields!(WinPoses {
    ticks,
    call_ticks,
    ends_at,
    skipped,
    posing,
    life_back
});
