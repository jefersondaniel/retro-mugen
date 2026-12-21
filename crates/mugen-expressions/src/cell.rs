//! Cells: the ints a tick reads most, in one array per player.
//!
//! A character's state code mostly asks about a few ints (`RoundState`, `Ctrl`, `Time`,
//! `Var(3)`, `Command = "x"`). When they sit side by side, an answer is one load, with
//! nothing to call and nothing to dispatch on.
//!
//! These are plain ints, so a rollback saves them as it saves the rest of a player.

use crate::{MoveType, StateType, Trigger};

macro_rules! cells {
    ($($name:ident),* $(,)?) => { cells!(@next 0usize, $($name,)*); };
    (@next $at:expr, $head:ident, $($tail:ident,)*) => {
        pub const $head: usize = $at;
        cells!(@next $at + 1usize, $($tail,)*);
    };
    (@next $at:expr,) => {
        /// How many cells come before the variables.
        pub const FACT_COUNT: usize = $at;
    };
}

cells!(
    TIME,
    STATE_NUMBER,
    CONTROL,
    STATE_TYPE,
    MOVE_TYPE,
    ROUND_STATE,
    AI_LEVEL,
    LIFE,
    LIFE_MAXIMUM,
    POWER,
    POWER_MAXIMUM,
    ANIMATION,
    ANIMATION_TIME,
    FACING,
    MOVE_HIT,
    MOVE_CONTACT,
    MOVE_GUARDED,
    MOVE_REVERSED,
    HIT_PAUSE_TIME,
    HIT_COUNT,
    UNIQUE_HIT_COUNT,
    HIT_OVER,
    HIT_FALL,
    HIT_SHAKE_OVER,
    CAN_RECOVER,
    ENEMY_COUNT,
    PARTNER_COUNT,
    PROJECTILE_COUNT,
    ALIVE,
    ID,
    IS_HOME_TEAM,
    MATCH_NUMBER,
    MATCH_OVER,
    ROUND_NUMBER,
    ROUNDS_EXISTED,
    TEAM_SIDE,
    PALETTE_NUMBER,
    PREVIOUS_STATE_NUMBER,
    GAME_TIME,
    TICKS_PER_SECOND,
    WIN,
    WIN_KO,
    WIN_TIME,
    WIN_PERFECT,
    LOSE,
    LOSE_KO,
    LOSE_TIME,
    DRAW_GAME,
    // 1 while the player is out of play on standby, else 0: what `StandBy` reads
    // (`Trigger::Standby`). Nothing in 1.1 content can put a player there, so it stays 0 unless a
    // fight that takes tag partners out of play sets it.
    STANDBY,
    // The ticks the current state has run, those a hit pause froze included: what `persistent`
    // counts by for a controller that runs in hit pauses, as `Time` doesn't move in them.
    STATE_TICKS,
    // The level the computer plays the player at, 0 for one a person plays: what `AILevel`
    // answers where it is asked what kind of fight this is, which `AI_LEVEL` never says
    // (`Trigger::ComputerLevel`).
    COMPUTER_LEVEL,
);

/// `Var(0)` to `Var(59)`.
pub const VARIABLE_COUNT: usize = 60;
/// `SysVar(0)` to `SysVar(4)`.
pub const SYSTEM_VARIABLE_COUNT: usize = 5;
pub const FIRST_VARIABLE: usize = FACT_COUNT;
pub const FIRST_SYSTEM_VARIABLE: usize = FIRST_VARIABLE + VARIABLE_COUNT;
/// One cell per command a character's `.cmd` names, so `Command = "x"` is one more test. Each
/// holds the ticks its command is still true for, 0 when it isn't.
/// A player's array may stop here, or anywhere after: past its end a cell reads 0, so a
/// helper with no commands of its own simply has none active.
///
/// Past the last command come the cells its states' controllers count their `persistent`
/// waits in, which [`persistence_cell_value`] keeps from reading as an active command.
pub const FIRST_COMMAND: usize = FIRST_SYSTEM_VARIABLE + SYSTEM_VARIABLE_COUNT;

/// What a persistence cell holds for a controller held until its clock reaches `tick`: the tick
/// negated, never more than 0. A `Command` of a character with more commands than the player it
/// reads, as `Enemy, Command = "x"` is, reads a cell past that player's commands; there it finds no
/// active command, as for a name the player doesn't have. A cell no controller has
/// written holds 0, which holds nothing back.
pub const fn persistence_cell_value(tick: i32) -> i32 {
    tick.saturating_neg()
}

/// The tick a persistence cell holding `value` waits for: see [`persistence_cell_value`].
pub const fn persistence_tick(value: i32) -> i32 {
    value.saturating_neg()
}

impl Trigger {
    /// The cell that holds its answer, for a trigger that takes nothing.
    pub fn cell(self) -> Option<usize> {
        Some(match self {
            Self::Time => TIME,
            Self::StateNumber => STATE_NUMBER,
            Self::Control => CONTROL,
            Self::RoundState => ROUND_STATE,
            Self::AiLevel => AI_LEVEL,
            Self::ComputerLevel => COMPUTER_LEVEL,
            Self::Life => LIFE,
            Self::LifeMaximum => LIFE_MAXIMUM,
            Self::Power => POWER,
            Self::PowerMaximum => POWER_MAXIMUM,
            Self::Animation => ANIMATION,
            Self::AnimationTime => ANIMATION_TIME,
            Self::Facing => FACING,
            Self::MoveHit => MOVE_HIT,
            Self::MoveContact => MOVE_CONTACT,
            Self::MoveGuarded => MOVE_GUARDED,
            Self::MoveReversed => MOVE_REVERSED,
            Self::HitPauseTime => HIT_PAUSE_TIME,
            Self::HitCount => HIT_COUNT,
            Self::UniqueHitCount => UNIQUE_HIT_COUNT,
            Self::HitOver => HIT_OVER,
            Self::HitFall => HIT_FALL,
            Self::HitShakeOver => HIT_SHAKE_OVER,
            Self::CanRecover => CAN_RECOVER,
            Self::EnemyCount => ENEMY_COUNT,
            Self::PartnerCount => PARTNER_COUNT,
            Self::ProjectileCount => PROJECTILE_COUNT,
            Self::Alive => ALIVE,
            Self::Id => ID,
            Self::IsHomeTeam => IS_HOME_TEAM,
            Self::MatchNumber => MATCH_NUMBER,
            Self::MatchOver => MATCH_OVER,
            Self::RoundNumber => ROUND_NUMBER,
            Self::RoundsExisted => ROUNDS_EXISTED,
            Self::TeamSide => TEAM_SIDE,
            Self::PaletteNumber => PALETTE_NUMBER,
            Self::PreviousStateNumber => PREVIOUS_STATE_NUMBER,
            Self::GameTime => GAME_TIME,
            Self::TicksPerSecond => TICKS_PER_SECOND,
            Self::Win => WIN,
            Self::WinKo => WIN_KO,
            Self::WinTime => WIN_TIME,
            Self::WinPerfect => WIN_PERFECT,
            Self::Lose => LOSE,
            Self::LoseKo => LOSE_KO,
            Self::LoseTime => LOSE_TIME,
            Self::DrawGame => DRAW_GAME,
            Self::Standby => STANDBY,
            _ => return None,
        })
    }

    /// The cell and range that answer it, for a trigger written with what it compares with.
    pub(crate) fn cell_test(self) -> Option<CellTest> {
        let whether = |cell: usize, value: i32, negated: bool| {
            let range = crate::IntegerRange::equal(value);
            Some(CellTest {
                cell,
                range: if negated { range.negated() } else { range },
            })
        };
        match self {
            Self::StateType { value, negated } => whether(STATE_TYPE, state_type_number(value), negated),
            Self::MoveType { value, negated } => whether(MOVE_TYPE, move_type_number(value), negated),
            // A command's cell holds the ticks it is still true for, its buffer.
            Self::Command { index, negated } => {
                let range = crate::IntegerRange::greater(0);
                Some(CellTest {
                    cell: FIRST_COMMAND + index as usize,
                    range: if negated { range.negated() } else { range },
                })
            }
            _ => None,
        }
    }

    /// The cell of the player's opponent that answers a `P2` trigger, which reads it as it is
    /// when asked, so what changed it earlier in the tick shows.
    pub(crate) fn opponent_cell(self) -> Option<usize> {
        match self {
            Self::OpponentLife => Some(LIFE),
            Self::OpponentStateNumber => Some(STATE_NUMBER),
            _ => None,
        }
    }

    /// The cell of the player's opponent and range that answer a `P2` trigger written with what
    /// it compares with, as [`opponent_cell`](Self::opponent_cell) reads it.
    pub(crate) fn opponent_cell_test(self) -> Option<CellTest> {
        let whether = |cell: usize, value: i32, negated: bool| {
            let range = crate::IntegerRange::equal(value);
            Some(CellTest {
                cell,
                range: if negated { range.negated() } else { range },
            })
        };
        match self {
            Self::OpponentStateType { value, negated } => whether(STATE_TYPE, state_type_number(value), negated),
            Self::OpponentMoveType { value, negated } => whether(MOVE_TYPE, move_type_number(value), negated),
            _ => None,
        }
    }
}

/// What [`STATE_TYPE`] holds for each state type.
pub const fn state_type_number(value: StateType) -> i32 {
    value as i32
}

/// What [`MOVE_TYPE`] holds for each move type.
pub const fn move_type_number(value: MoveType) -> i32 {
    value as i32
}

/// One cell against fixed numbers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellTest {
    pub cell: usize,
    pub range: crate::IntegerRange,
}
