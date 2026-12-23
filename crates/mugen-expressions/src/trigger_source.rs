//! [`TriggerSource`]: what evaluating an expression asks of the fight.

use crate::{Redirection, Trigger, Value};

/// A player, as whatever holds them numbers them. Not a pointer, so nothing here gets in a
/// rollback's way.
pub type PlayerIndex = usize;

/// An answer as a fight stores it: lengths are in game units, in 64 bits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StoredValue {
    Int(i32),
    Float(f64),
    Bottom,
}

impl From<Value> for StoredValue {
    fn from(value: Value) -> Self {
        match value {
            Value::Int(value) => Self::Int(value),
            Value::Float(value) => Self::Float(value as f64),
            Value::Bottom => Self::Bottom,
        }
    }
}

/// The fight an expression is evaluated in. The evaluator is generic over it, so these calls
/// are direct and can be inlined: dynamic dispatch would cost more than a whole test on a
/// 32-bit browser.
pub trait TriggerSource {
    /// The player's [cells](crate::cell). What lies past the end reads as 0.
    fn cells(&self, player: PlayerIndex) -> &[i32];

    /// Answers a trigger that has no cell, for `target`. Lengths come back in game units and
    /// are converted in one place, by the trigger's [`Unit`](crate::Unit), so nothing here
    /// knows who is asking. `argument` is 0 for a trigger that takes none.
    fn read(&mut self, target: PlayerIndex, trigger: &Trigger, argument: Value) -> StoredValue;

    /// Whether `trigger`, one that compares with a text, holds for `target`: `Name = "..."`,
    /// `P2Name`, `AuthorName`, `StageVar(info.name)` and the others. `text` is what the
    /// expression was written with, in lower case, from the program it belongs to. A trigger written with `!=` says so in its
    /// `negated`, which the answer must apply.
    fn text_matches(&self, target: PlayerIndex, trigger: &Trigger, text: &str) -> bool;

    /// Who `player`'s `P2` triggers read, `P2Life` and the others: its opponent, as the fight
    /// works it out. `None` when it has none, and those triggers answer bottom.
    fn opponent(&self, player: PlayerIndex) -> Option<PlayerIndex>;

    /// Who a redirection leads to from `from`, if anyone.
    fn redirect(&self, from: PlayerIndex, redirection: Redirection, argument: Option<i32>) -> Option<PlayerIndex>;

    /// How much longer the command numbered `index` is true for `target`, someone other than
    /// `home` that a redirection leads `home`'s code to, however deep, as `Target, Command = "x"`
    /// asks it: `index` numbers it in the command list the code running for `home` was made
    /// with. By default what `target`'s [cells](crate::cell) hold at that command's place, which
    /// is right when both read the same list.
    fn redirected_command(&self, home: PlayerIndex, target: PlayerIndex, index: u16) -> i32 {
        let _ = home;
        self.cells(target)
            .get(crate::cell::FIRST_COMMAND + usize::from(index))
            .copied()
            .unwrap_or(0)
    }

    /// Game units per unit of the coordinates `player`'s running state is written in: what
    /// `GameWidth / localcoord` of the state's owner comes to.
    fn scale(&self, player: PlayerIndex) -> f64;

    /// `var(index) := value`, with `index` known to be in range.
    fn set_variable(&mut self, player: PlayerIndex, index: usize, value: i32);

    /// `fvar(index) := value`, with `index` known to be in range.
    fn set_float_variable(&mut self, player: PlayerIndex, index: usize, value: f32);
}
