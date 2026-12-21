//! [`RoundStage`]: where a round is, each stage with what only it needs.

use crate::round_ending::RoundEnding;

/// Where a round is.
///
/// A press that skips the intro is kept by the two stages it can still end, until its bars have
/// closed: the skip then lands. Intros that end first leave it behind, and the bars, with nothing
/// to land, only open again. Either way the round goes on to its call, which nothing skips.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RoundStage {
    /// `RoundState` 0: before the intro, for `start.waittime`, while the screen fades in.
    /// Characters already run their states.
    Opening { ticks: i32, skip_pressed: bool },
    /// `RoundState` 1: characters play their intros, for as long as one asserts `Intro`.
    Intros { skip_pressed: bool },
    /// `RoundState` 1: the round is called, and then the fight. Its clock waits for the bars of a
    /// skip to be out of the way.
    RoundCall { ticks: i32 },
    /// From the fight's call, at `RoundState` 1 until `ctrl.time` gives control and 2 from then on,
    /// until the round is decided. One clock for all of it, as the fight's announcement and sound
    /// can come before or after control.
    Fight { ticks: i32 },
    /// `RoundState` 3, then 4: a knockout or the time running out has decided the round.
    Ended(RoundEnding),
}

impl RoundStage {
    /// The round as it starts.
    pub const START: Self = Self::Opening {
        ticks: 0,
        skip_pressed: false,
    };

    /// Whether a press to skip the intro waits for its bars to close.
    pub fn intro_skip_pressed(&self) -> bool {
        matches!(
            self,
            Self::Opening { skip_pressed: true, .. } | Self::Intros { skip_pressed: true }
        )
    }

    /// Keeps a press to skip the intro, where there is still one to skip.
    pub fn press_intro_skip(&mut self) {
        if let Self::Opening { skip_pressed, .. } | Self::Intros { skip_pressed } = self {
            *skip_pressed = true;
        }
    }

    /// The end of a tick: its clock moves on. The round's call stands still while `bars_move`.
    /// Follows Ikemen-GO.
    pub fn end_tick(&mut self, bars_move: bool) {
        match self {
            Self::Opening { ticks, .. } | Self::Fight { ticks } => *ticks += 1,
            Self::RoundCall { ticks } if !bars_move => *ticks += 1,
            Self::Ended(ending) => ending.end_tick(),
            Self::RoundCall { .. } | Self::Intros { .. } => {}
        }
    }
}

/// Which stage, then what it holds. The numbers stay what they are when stages move.
impl crate::StateDigest for RoundStage {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::Opening { ticks, skip_pressed } => {
                hasher.write_word(0);
                ticks.digest_into(hasher);
                skip_pressed.digest_into(hasher);
            }
            Self::Intros { skip_pressed } => {
                hasher.write_word(1);
                skip_pressed.digest_into(hasher);
            }
            Self::RoundCall { ticks } => {
                hasher.write_word(2);
                ticks.digest_into(hasher);
            }
            Self::Fight { ticks } => {
                hasher.write_word(3);
                ticks.digest_into(hasher);
            }
            Self::Ended(ending) => {
                hasher.write_word(4);
                ending.digest_into(hasher);
            }
        }
    }
}
