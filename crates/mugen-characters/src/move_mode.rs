//! [`MoveMode`]: a lasting condition one of a character's moves leaves it in, in which what it
//! can do is different.
//!
//! Characters are written with conditions that outlast the move that starts them: one flies,
//! steered by held directions, until it lands or lets go; one transforms, and hits harder or
//! has other moves for as long as that lasts; one takes a stance its attacks are made from.
//! Nothing in M.U.G.E.N names these. Each is a state the character stays in, or a variable its
//! commands ask about, and what tells one from a pose is that something changes for whoever
//! plays it: moves come out that didn't, a hit takes more or less, or directions move it another
//! way.
//!
//! A rehearsal finds them by trying, and writes each down here with the move that enters it,
//! a [`ModeSign`] that is cheap to look for on a tick, what entering costs, how the character
//! moves in it, the moves that were seen to come out there, and how it ends. Everything is whole
//! numbers in the units a fight runs in, so that it hashes the same on every host.

use crate::AttackMeasurement;

/// The most modes kept of one character: those found first.
pub const MOST_MODES: usize = 4;
/// The most states a mode can be told by: the one it rests in, and those held directions take
/// it through.
pub const MODE_SIGN_STATES: usize = 6;
/// The most moves kept as coming out in one mode.
pub const MOST_MODE_MOVES: usize = 12;
/// A whole, for what a mode scales: a hit that takes 256 of these takes what it takes in the
/// plain condition.
pub const MODE_SCALE_WHOLE: i32 = 256;
/// The ticks the power a mode takes while it lasts is counted over.
pub const MODE_DRAIN_TICKS: i32 = 16;

/// How a mode is told on a tick, from the state and the variables of the player in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ModeSign {
    /// Its player is in one of these states of its own: the first `count` of them.
    States { states: [i32; MODE_SIGN_STATES], count: u8 },
    /// One of its int variables holds something other than `plain`, which is what it holds in
    /// the plain condition.
    Variable { index: u8, plain: i32 },
    /// The same of a float variable, whose plain value is kept as its bits.
    FloatVariable { index: u8, plain_bits: u32 },
}

impl ModeSign {
    /// A sign of one state.
    pub fn of_state(state: i32) -> Self {
        let mut states = [0; MODE_SIGN_STATES];
        states[0] = state;
        Self::States { states, count: 1 }
    }

    /// The states it is told by. None, for one told by a variable.
    pub fn states(&self) -> &[i32] {
        match self {
            Self::States { states, count } => &states[..*count as usize],
            Self::Variable { .. } | Self::FloatVariable { .. } => &[],
        }
    }

    /// Takes `state` in as one more it is told by, when it is told by states and has room.
    pub fn add_state(&mut self, state: i32) {
        if let Self::States { states, count } = self {
            let known = states[..*count as usize].contains(&state);
            if !known && (*count as usize) < MODE_SIGN_STATES {
                states[*count as usize] = state;
                *count += 1;
            }
        }
    }

    /// Whether a player in `state` shows it: only a sign told by states can be seen this way,
    /// which is all anyone but the player itself is shown.
    pub fn shows_in_state(&self, state: i32) -> bool {
        self.states().contains(&state)
    }

    /// Whether a player in `state` of its own, with these variables, shows it.
    pub fn shows(&self, state: i32, variables: &[i32], float_variables: &[f32]) -> bool {
        match *self {
            Self::States { .. } => self.shows_in_state(state),
            Self::Variable { index, plain } => variables.get(index as usize).is_some_and(|held| *held != plain),
            Self::FloatVariable { index, plain_bits } => float_variables
                .get(index as usize)
                .is_some_and(|held| held.to_bits() != plain_bits),
        }
    }

    /// Whether the mode takes the place of what its player does otherwise: one told by states
    /// does, as its player is in none of the states its other moves are made from. One told by
    /// a variable leaves its player standing, walking and jumping as it did.
    pub fn replaces_moves(&self) -> bool {
        matches!(self, Self::States { .. })
    }
}

/// How held directions move a player in a mode, each in sixteenths of a game unit a tick as
/// measured over the first ticks of holding it. 0 for a direction that takes it nowhere, or out
/// of the mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Steering {
    /// Toward where it faces, and away from it, each as a number above 0.
    pub forward: i32,
    pub back: i32,
    /// Up from the floor, and down to it, each as a number above 0.
    pub up: i32,
    pub down: i32,
    /// How fast it sinks with nothing held. 0 for one that holds its height, and less for one
    /// that rises.
    pub sinks: i32,
}

impl Steering {
    /// Whether any direction moves it.
    pub const fn moves(&self) -> bool {
        self.forward > 0 || self.back > 0 || self.up > 0 || self.down > 0
    }
}

/// How a mode ends when its player does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ModeEnding {
    /// It was still there this many ticks after it was entered, which is as long as it was
    /// watched.
    Outlasts { ticks: i32 },
    /// It was over by itself this many ticks after it was entered.
    ByItself { ticks: i32 },
}

/// A move that was seen to come out in a mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModeMove {
    /// Its place in the catalog.
    pub move_index: u16,
    /// Its player was out of the mode when the move was over.
    pub leaves: bool,
    /// It didn't come out in the plain condition, or wasn't tried there because it only
    /// follows something: the mode is what makes it.
    pub unlocked: bool,
    /// What it did as it was made in the mode, for one that attacks: counted from where its
    /// player was in the mode, which for a mode off the floor isn't where it stands to make
    /// the same move otherwise.
    pub seen: Option<AttackMeasurement>,
}

/// A lasting condition a move leaves its character in. See the module's notes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveMode {
    /// The move that enters it: its place in the catalog.
    pub entered_by: u16,
    pub sign: ModeSign,
    /// Ticks from entering that move's state until the sign showed.
    pub enter_ticks: i32,
    /// The power entering took.
    pub power_spent: i32,
    /// Whether its player had control in it, as it rested with nothing held.
    pub control: bool,
    /// Whether its player rested off the floor in it, and how high its feet were, in game
    /// units.
    pub airborne: bool,
    pub height: i32,
    /// How much higher its feet were then than on the tick the move that enters it came out:
    /// entered from another height, the mode rests that much above it.
    pub rise: i32,
    /// How held directions move it, for a mode told by states.
    pub steering: Steering,
    /// How fast it walks forward in it, in sixteenths of a game unit a tick, for a mode that
    /// leaves it walking. `None` when that wasn't tried.
    pub walk_forward: Option<i32>,
    /// The moves seen to come out in it, in the order of the catalog.
    pub moves: Vec<ModeMove>,
    /// The first move seen to end it that hits nothing by itself: its place in the catalog,
    /// and the ticks from entering that move's state until its player was free out of the
    /// mode.
    pub left_by: Option<u16>,
    pub leave_ticks: i32,
    /// What a hit of a move that is made in both takes in it, in [`MODE_SCALE_WHOLE`]ths of
    /// what it takes in the plain condition. `None` when no hit was compared.
    pub damage_scale: Option<i32>,
    /// What its player's attack and defence multipliers were in it, in
    /// [`MODE_SCALE_WHOLE`]ths of what they are in the plain condition.
    pub attack_scale: i32,
    pub defence_scale: i32,
    pub ending: ModeEnding,
    /// The power it takes for each [`MODE_DRAIN_TICKS`] it lasts. Less than 0 for one that
    /// gives some.
    pub power_drain: i32,
}

impl MoveMode {
    /// Whether the move at `index` of the catalog was seen to come out in it.
    pub fn has_move(&self, index: u16) -> bool {
        self.moves.iter().any(|kept| kept.move_index == index)
    }

    /// Whether its player rested in it below the floor, with no control: what files that never
    /// stop a fall leave their player in, and no mode anyone enters on purpose.
    pub const fn rests_under_the_floor(&self) -> bool {
        !self.control && self.height < 0
    }

    /// What a hit takes in it, in [`MODE_SCALE_WHOLE`]ths of what it takes otherwise: as a
    /// hit compared, else as its player's attack multiplier says.
    pub fn damage_in_it(&self) -> i32 {
        self.damage_scale.unwrap_or(self.attack_scale)
    }

    /// The power it takes over `ticks`. 0 for one that takes none or gives some.
    pub const fn upkeep(&self, ticks: i32) -> i32 {
        if self.power_drain > 0 {
            self.power_drain * ticks / MODE_DRAIN_TICKS
        } else {
            0
        }
    }

    /// The ticks after which it was seen to be over by itself. `None` for one that was still
    /// there when it stopped being watched.
    pub const fn over_by_itself_after(&self) -> Option<i32> {
        match self.ending {
            ModeEnding::ByItself { ticks } => Some(ticks),
            ModeEnding::Outlasts { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_of_states_shows_in_each_and_takes_more_until_it_is_full() {
        let mut sign = ModeSign::of_state(991);
        assert!(sign.shows_in_state(991) && !sign.shows_in_state(0));
        sign.add_state(992);
        sign.add_state(992);
        assert_eq!(sign.states(), [991, 992]);
        for state in 0..MODE_SIGN_STATES as i32 * 2 {
            sign.add_state(2000 + state);
        }
        assert_eq!(sign.states().len(), MODE_SIGN_STATES);
        assert!(sign.shows(992, &[], &[]), "whatever the variables hold");
        assert!(sign.replaces_moves());
    }

    fn mode(ending: ModeEnding, power_drain: i32) -> MoveMode {
        MoveMode {
            entered_by: 0,
            sign: ModeSign::of_state(991),
            enter_ticks: 0,
            power_spent: 0,
            control: false,
            airborne: true,
            height: 0,
            rise: 0,
            steering: Steering::default(),
            walk_forward: None,
            moves: Vec::new(),
            left_by: None,
            leave_ticks: 0,
            damage_scale: None,
            attack_scale: MODE_SCALE_WHOLE,
            defence_scale: MODE_SCALE_WHOLE,
            ending,
            power_drain,
        }
    }

    #[test]
    fn a_mode_says_what_it_takes_while_it_lasts_and_when_it_was_over_by_itself() {
        let draining = mode(ModeEnding::Outlasts { ticks: 300 }, 32);
        assert_eq!(draining.upkeep(MODE_DRAIN_TICKS), 32);
        assert_eq!(draining.upkeep(4), 8);
        assert_eq!(draining.over_by_itself_after(), None);
        let giving = mode(ModeEnding::ByItself { ticks: 180 }, -8);
        assert_eq!(giving.upkeep(MODE_DRAIN_TICKS), 0, "what it gives is no cost");
        assert_eq!(giving.over_by_itself_after(), Some(180));
        assert_eq!(giving.damage_in_it(), MODE_SCALE_WHOLE);
    }

    #[test]
    fn a_sign_of_a_variable_shows_while_it_holds_anything_but_its_plain_value() {
        let sign = ModeSign::Variable { index: 2, plain: 0 };
        assert!(!sign.shows(0, &[0, 0, 0], &[]));
        assert!(sign.shows(0, &[0, 0, 7], &[]));
        assert!(!sign.shows(0, &[5], &[]), "a variable the player doesn't have");
        assert!(!sign.shows_in_state(0), "nobody else is shown a variable");
        assert!(!sign.replaces_moves());
        let float_sign = ModeSign::FloatVariable {
            index: 1,
            plain_bits: 0f32.to_bits(),
        };
        assert!(float_sign.shows(0, &[], &[0.0, 1.0]));
        assert!(!float_sign.shows(0, &[], &[1.0, 0.0]));
    }
}
