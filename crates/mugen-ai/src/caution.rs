//! [`CautionAllowance`]: how much of the fight lately a computer player spent on caution it
//! chose, and whether that may go on.
//!
//! Two kinds of not attacking are kept apart. **Defence needed now** is answering what is seen
//! coming, or the guard step of coming in on an enemy that fires ([`ApproachPlan`]): it is
//! decided as ever, everything weighed, and nothing here limits it
//! ([`Planner::response_needed_now`]). **Discretionary caution** is holding an idle option
//! ([`is_idle_option`]) while no response is needed now, in a spell in which its player thinks
//! of attacking: a pause, a step back for spacing, a guard in doubt. That is play, and a
//! person does it, but a person doesn't do it for ever against an opponent who does nothing.
//!
//! So caution has an allowance: of the last [`CAUTION_WINDOW_TICKS`] fought ticks, at most
//! [`CAUTION_ALLOWANCE_TICKS`] may go on it. Only ticks its player is free and holds an idle
//! option chosen so are charged, by ticks held, whatever the option: a change of stance, one
//! shot or a step in between doesn't begin the count again. The window ages with the fight
//! whatever its player does, so attacking at close range for ten seconds gives the whole of
//! it back. Spent, idle options aren't among what a decision weighs until the window frees
//! some ([`Planner`]); what is left is weighed and picked as ever. Unless nothing that
//! attacks or leads to an attack is left to do: idle options are then weighed for that
//! decision, as they are whenever a response is needed now. An idle option held from such a
//! decision is forced, not chosen, and isn't charged: what is bounded is chosen caution, not
//! all inactivity, and charging it would let the rest rule, which leaves attacks resting,
//! use up the room for a pause chosen afterwards.
//!
//! A level's hesitation is the level's ([`Willingness`]): in a spell in which its player
//! doesn't think of attacking nothing changes and nothing is charged. Those ticks are counted
//! apart, for whoever measures.
//!
//! No number here differs between levels.
//!
//! [`ApproachPlan`]: crate::ApproachPlan
//! [`Planner`]: crate::planner::Planner
//! [`Planner::response_needed_now`]: crate::planner::Planner::response_needed_now
//! [`Willingness`]: crate::Willingness

use mugen_characters::{MoveCatalog, MoveRole};

use crate::Action;

/// How many of the last fought ticks the allowance is counted over, and how many of them may
/// go on caution chosen with nothing needed now: two seconds of every ten. Starting policies,
/// the same at every level.
pub const CAUTION_WINDOW_TICKS: u32 = 600;
pub const CAUTION_ALLOWANCE_TICKS: u32 = 120;
/// The window is counted in this many spans of equal length, the oldest forgotten whole when
/// a new one begins: a second each.
const CAUTION_SPANS: usize = 10;
const SPAN_TICKS: u32 = CAUTION_WINDOW_TICKS / CAUTION_SPANS as u32;

/// Whether `action`, as a plan holds it, is an idle option: one that neither attacks nor comes
/// in. Waiting, guarding standing or crouching, jumping back or up, and a move of the catalog
/// whose role is to back off. Walking in and jumping at the opponent come in; a move that
/// attacks, a dash in and a change of mode are none of these. A motion the hands got wrong
/// is what its slip holds: holding back or nothing is idle.
pub fn is_idle_option(action: Action, mine: &MoveCatalog) -> bool {
    match action {
        Action::Wait | Action::GuardBack | Action::GuardLow | Action::JumpBack | Action::JumpUp => true,
        Action::WalkForward | Action::JumpForward => false,
        Action::Move(index) => mine
            .moves()
            .get(index as usize)
            .is_some_and(|profile| profile.role == MoveRole::BackDash),
    }
}

/// What the ticks of the plan under way are charged to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CautionCharge {
    /// Nothing: it was set about as a response needed now, or chosen while its player could
    /// do nothing.
    #[default]
    Nothing,
    /// The allowance, while it holds an idle option: chosen with no response needed now, in
    /// a spell in which its player thought of attacking.
    Caution,
    /// Nothing either, but counted apart: chosen with no response needed now in a spell in
    /// which its player didn't think of attacking.
    Hesitation,
    /// Nothing either, but counted apart: weighed with the allowance spent because nothing
    /// engaging was left to do. That idle is forced, not chosen: charging it would let the
    /// rest rule use up the room for a pause chosen later.
    Relief,
}

impl CautionCharge {
    /// Numbers for it, for telling two computer players apart.
    pub const fn order(self) -> u32 {
        self as u32
    }
}

/// The ticks spent on caution chosen with nothing needed now, over the last fought ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CautionAllowance {
    /// The ticks fought so far.
    fought: u32,
    /// The ticks charged in each span of the window, at the place of its number among the
    /// spans; the place of the span under way is that of the oldest, forgotten as it began.
    charged: [u8; CAUTION_SPANS],
}

impl CautionAllowance {
    /// One more tick of the fight was fought, whatever its player did on it: the window ages
    /// by it, and a span beginning forgets the oldest.
    pub fn fought_a_tick(&mut self) {
        let span = self.fought / SPAN_TICKS;
        self.fought = self.fought.wrapping_add(1);
        let now = self.fought / SPAN_TICKS;
        if now != span {
            self.charged[now as usize % CAUTION_SPANS] = 0;
        }
    }

    /// The tick just fought was spent on caution chosen with nothing needed now.
    pub fn charge(&mut self) {
        let place = (self.fought / SPAN_TICKS) as usize % CAUTION_SPANS;
        self.charged[place] = self.charged[place].saturating_add(1);
    }

    /// The ticks of the window spent on it.
    pub fn spent_ticks(&self) -> u32 {
        self.charged.iter().map(|ticks| *ticks as u32).sum()
    }

    /// Whether the window has none left: idle options aren't weighed then, unless something
    /// is needed now or nothing else is left to do.
    pub fn is_spent(&self) -> bool {
        self.spent_ticks() >= CAUTION_ALLOWANCE_TICKS
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.fought);
        for pair in self.charged.chunks(2) {
            fold(pair.iter().fold(0, |folded, ticks| folded << 8 | *ticks as u32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Charges `ticks` fought ticks.
    fn spend(allowance: &mut CautionAllowance, ticks: u32) {
        for _ in 0..ticks {
            allowance.fought_a_tick();
            allowance.charge();
        }
    }

    /// Fights `ticks` ticks charging nothing.
    fn fight(allowance: &mut CautionAllowance, ticks: u32) {
        for _ in 0..ticks {
            allowance.fought_a_tick();
        }
    }

    #[test]
    fn caution_held_in_pieces_is_counted_together() {
        // Guarding, a shot, crouching, a step in: pieces of caution add up whatever is
        // between them.
        let mut allowance = CautionAllowance::default();
        let piece = CAUTION_ALLOWANCE_TICKS / 4;
        for _ in 0..3 {
            spend(&mut allowance, piece);
            fight(&mut allowance, piece / 2);
        }
        assert_eq!(allowance.spent_ticks(), 3 * piece);
        assert!(!allowance.is_spent());
        spend(&mut allowance, piece);
        assert!(allowance.is_spent());
    }

    #[test]
    fn the_window_frees_what_was_spent_as_the_fight_goes_on_whatever_its_player_does() {
        let mut allowance = CautionAllowance::default();
        spend(&mut allowance, CAUTION_ALLOWANCE_TICKS);
        assert!(allowance.is_spent());
        // Attacking for most of a window frees nothing yet; the whole of it frees it all.
        fight(
            &mut allowance,
            CAUTION_WINDOW_TICKS - CAUTION_ALLOWANCE_TICKS - SPAN_TICKS,
        );
        assert!(allowance.is_spent(), "{}", allowance.spent_ticks());
        fight(&mut allowance, CAUTION_ALLOWANCE_TICKS + SPAN_TICKS);
        assert_eq!(allowance.spent_ticks(), 0);
        assert!(!allowance.is_spent());
    }

    #[test]
    fn idle_options_are_those_that_neither_attack_nor_come_in() {
        let mine = MoveCatalog::empty();
        for idle in [
            Action::Wait,
            Action::GuardBack,
            Action::GuardLow,
            Action::JumpBack,
            Action::JumpUp,
        ] {
            assert!(is_idle_option(idle, &mine), "{idle:?}");
        }
        for coming_in in [Action::WalkForward, Action::JumpForward] {
            assert!(!is_idle_option(coming_in, &mine), "{coming_in:?}");
        }
    }
}
