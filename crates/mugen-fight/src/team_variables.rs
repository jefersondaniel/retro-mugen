//! [`TeamVariables`]: the variables a side's team keeps from one match of a run to the next.
//!
//! A character's `Var`s from `IntPersistIndex` on and `FVar`s from `FloatPersistIndex` on aren't
//! reset "between rounds or matches", as the stock character's `.cns` says. They are kept for
//! each place in a team: in arcade mode, team arcade and team co-op the people's team carries them
//! from one match to the next, and the computer's team starts each match without, as
//! https://web.archive.org/web/20141230214708/http://elecbyte.com/forum/index.php?action=printpage;topic=4593.0
//! says. Keeping them through a continue too is our own rule. In a match a member of a team that
//! fights in turns has its own, which it takes when it comes in.

use mugen_characters::PlayerConstants;
use mugen_expressions::cell;

use crate::player::FLOAT_VARIABLE_COUNT;
use crate::{Player, MOST_TEAM_MEMBERS};

/// The variables one place in a team keeps: those past its character's persist indexes, the
/// others 0.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct KeptVariables {
    variables: [i32; cell::VARIABLE_COUNT],
    float_variables: [f32; FLOAT_VARIABLE_COUNT],
}

impl Default for KeptVariables {
    fn default() -> Self {
        Self {
            variables: [0; cell::VARIABLE_COUNT],
            float_variables: [0.0; FLOAT_VARIABLE_COUNT],
        }
    }
}

/// The first `Var` and the first `FVar` that `constants` keep.
fn first_kept(constants: &PlayerConstants) -> (usize, usize) {
    (
        constants.int_persist_index.clamp(0, cell::VARIABLE_COUNT as i32) as usize,
        constants.float_persist_index.clamp(0, FLOAT_VARIABLE_COUNT as i32) as usize,
    )
}

impl KeptVariables {
    /// What `player`, as a character of `constants`, keeps.
    pub(crate) fn of(player: &Player, constants: &PlayerConstants) -> Self {
        let (first_variable, first_float) = first_kept(constants);
        let mut kept = Self::default();
        let variables = &player.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
        kept.variables[first_variable..].copy_from_slice(&variables[first_variable..]);
        kept.float_variables[first_float..].copy_from_slice(&player.float_variables[first_float..]);
        kept
    }

    /// Puts what was kept into `player`, as a character of `constants`, past its persist indexes.
    pub(crate) fn put_into(&self, player: &mut Player, constants: &PlayerConstants) {
        let (first_variable, first_float) = first_kept(constants);
        let variables = &mut player.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
        variables[first_variable..].copy_from_slice(&self.variables[first_variable..]);
        player.float_variables[first_float..].copy_from_slice(&self.float_variables[first_float..]);
    }
}

/// A side's kept variables, by place in its team: the one alone, Simul's leader then partner, or
/// each member of a team that fights in turns, in the order they were picked. A plain value, which
/// a rollback copies.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct TeamVariables {
    places: [KeptVariables; MOST_TEAM_MEMBERS],
}

impl TeamVariables {
    pub(crate) fn place(&self, place: usize) -> &KeptVariables {
        &self.places[place]
    }

    pub(crate) fn set_place(&mut self, place: usize, kept: KeptVariables) {
        self.places[place] = kept;
    }

    /// The same places for a team whose members are put in `order`, each given by its place now:
    /// they stay with their members, turned with the order of a team that fights in turns.
    pub fn in_order(&self, order: &[usize]) -> Self {
        let mut ordered = *self;
        for (place, &from) in order.iter().enumerate() {
            ordered.places[place] = self.places[from];
        }
        ordered
    }
}

crate::digest_fields!(KeptVariables {
    variables,
    float_variables
});
crate::digest_fields!(TeamVariables { places });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_past_the_persist_indexes_is_kept_and_put_back() {
        let mut constants = PlayerConstants::none();
        constants.int_persist_index = 58;
        constants.float_persist_index = 39;
        let mut player = Player::default();
        player.cells[cell::FIRST_VARIABLE] = 7;
        player.cells[cell::FIRST_VARIABLE + 59] = 9;
        player.float_variables[39] = 1.5;
        let kept = KeptVariables::of(&player, &constants);
        let mut next = Player::default();
        next.cells[cell::FIRST_VARIABLE] = 3;
        kept.put_into(&mut next, &constants);
        assert_eq!(next.cells[cell::FIRST_VARIABLE], 3, "below the index, left alone");
        assert_eq!(next.cells[cell::FIRST_VARIABLE + 59], 9);
        assert_eq!(next.float_variables[39], 1.5);
        assert_eq!(
            KeptVariables::of(&player, &PlayerConstants::none()),
            KeptVariables::default(),
            "by default none is kept"
        );
    }

    #[test]
    fn places_follow_their_members_into_a_turned_order() {
        let mut team = TeamVariables::default();
        let mut kept = KeptVariables::default();
        kept.variables[59] = 2;
        team.set_place(2, kept);
        let turned = team.in_order(&[2, 0, 1]);
        assert_eq!(turned.place(0), &kept);
        assert_eq!(turned.place(2), &KeptVariables::default());
    }
}
