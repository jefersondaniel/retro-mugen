//! [`OnlineSeating`]: what the game's state holds of an online match while its select, versus,
//! fight and win screens show, and [`OnlineChange`]: what those screens tell the game's flow.

use mugen_input::{PlayerInput, SystemButton, TickInput};
use mugen_random::Random;

use crate::CombatScreenState;

/// The device of the person at this machine: the first. It plays the local seat, whichever side
/// that is.
pub const LOCAL_DEVICE: usize = 0;

/// An online match as the screens see it.
#[derive(Clone, PartialEq, Debug)]
pub struct OnlineSeating {
    /// The side the person here plays: their seat's.
    pub local_side: usize,
    /// The agreed rules' rate, which the fight runs at whatever the local settings say.
    pub fight_ticks_per_second: u32,
    /// What the match's screens draw from on this machine alone, such as a random cell: the
    /// menus' generator is left as offline play had it.
    pub random: Random,
    /// The fight as both peers agreed to start it, built while it loaded, until its screen
    /// starts.
    pub prepared_fight: Option<Box<CombatScreenState>>,
    /// While a choice shows over the fight, the person's buttons don't reach it.
    pub buttons_held_back: bool,
}

impl OnlineSeating {
    pub fn new(local_side: usize, random: Random) -> Self {
        Self {
            local_side,
            fight_ticks_per_second: crate::TICKS_PER_SECOND,
            random,
            prepared_fight: None,
            buttons_held_back: false,
        }
    }

    /// `input` as the select screen of this match reads it: the first device on the local side,
    /// and nothing on the other, whose choices come from the other peer.
    pub fn seated_input(&self, input: &TickInput) -> TickInput {
        let side = self.local_side;
        let mut seated = *input;
        seated.players = [PlayerInput::default(); 2];
        seated.players[side] = input.players[LOCAL_DEVICE];
        seated.pad_back = [SystemButton::default(); 2];
        seated.pad_back[side] = input.pad_back[LOCAL_DEVICE];
        seated.pad_pause = [SystemButton::default(); 2];
        seated.pad_pause[side] = input.pad_pause[LOCAL_DEVICE];
        seated
    }
}

/// What a screen of an online match asks of the game's flow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnlineChange {
    /// Online was chosen on the title.
    Opened,
    /// The select screen has faded out with both picks made.
    SelectFinished,
    /// The person here went back, from the select or versus screen.
    Left,
    /// The win screen is over.
    VictoryOver,
}
