//! What a decision leaves out once its player's allowance for caution is spent
//! ([`CautionAllowance`]): the idle options, while no response is needed now and its player
//! thinks of attacking, unless nothing that attacks or leads to an attack is left to do.
//!
//! It is a filter on what is weighed, as [`Willingness`] is: nothing is added to any score,
//! and what is left is picked as ever, with the rest rule and coming in on an enemy that
//! fires as they are.
//!
//! [`CautionAllowance`]: crate::CautionAllowance
//! [`Willingness`]: crate::Willingness

use mugen_characters::{MoveMode, MoveRole};

use super::{Candidate, Planner, MOST_CANDIDATES, SURE};
use crate::caution::is_idle_option;
use crate::situation::Threat;
use crate::{approach_destination, Action};

/// What the allowance for caution did at a decision, for whoever counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CautionNote {
    /// A response was needed now: nothing was left out.
    pub needed_now: bool,
    /// The allowance was spent, with no response needed now, its player free and thinking of
    /// attacking.
    pub spent: bool,
    /// Idle options were left out of what was weighed.
    pub left_out: bool,
    /// With them in, one of them would have been picked; and what was picked instead.
    pub picked_instead: Option<PickedInstead>,
    /// Why idle options were weighed although the allowance was spent.
    pub nothing_engaging: Option<NothingEngaging>,
}

/// What a decision picked in place of the idle option it would have picked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickedInstead {
    Attack,
    WalkingIn,
    /// Anything else: jumping in, a dash in, a change of mode, a move that hits nothing.
    Other,
}

/// Why nothing engaging was left to do, so that idle options were weighed although the
/// allowance was spent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NothingEngaging {
    /// Its destination's attack reaches, and every attack rests or can't be paid for:
    /// stepping in further would be shoving for nothing.
    WithinReach,
    /// Out of reach, with nothing that brings it nearer: it can't walk, or has no destination.
    NoWayNearer,
    /// In a mode that offers an attack, nothing but idle options was left from here.
    ModeLeavesNothing,
    /// In a mode that offers no attack, no way toward the opponent and no way out.
    ModeWithoutWayOut,
}

impl Planner<'_> {
    /// Whether a response is needed now: something is seen coming, incoming or under way, as
    /// surely as the planner takes what it sees. Defence needed now is never limited by the
    /// allowance for caution. This is the one place that says so: what is predicted of an
    /// opponent's next attack, timed, would say so here too.
    pub fn response_needed_now(&self) -> bool {
        matches!(self.situation.threat, Threat::Incoming { .. } | Threat::UnderWay { .. })
            && self.situation.threat_weight >= SURE
    }

    /// Whether this decision leaves idle options out once nothing says otherwise: the
    /// allowance is spent, no response is needed now, its player is free, and it thinks of
    /// attacking in this spell.
    pub(super) fn caution_is_spent(&self) -> bool {
        self.caution_spent && self.willing.attacks && !self.situation.me.is_helpless() && !self.response_needed_now()
    }

    /// Leaves out of the first `count` of `candidates`, in their order, the idle options,
    /// when the allowance is spent ([`caution_is_spent`](Self::caution_is_spent)) and
    /// something engaging is left to do. Says how many are left, and what it did.
    pub(super) fn keep_from_idling(
        &self,
        candidates: &mut [Candidate; MOST_CANDIDATES],
        count: usize,
    ) -> (usize, CautionNote) {
        let mut note = CautionNote {
            needed_now: self.response_needed_now(),
            ..CautionNote::default()
        };
        if !self.caution_is_spent() {
            return (count, note);
        }
        note.spent = true;
        let weighed = &candidates[..count];
        note.nothing_engaging = self.nothing_engaging(weighed);
        if note.nothing_engaging.is_some() {
            return (count, note);
        }
        let mut left = 0;
        for place in 0..count {
            let candidate = candidates[place];
            if !is_idle_option(candidate.plan.action, self.mine) {
                candidates[left] = candidate;
                left += 1;
            }
        }
        note.left_out = left < count;
        (left, note)
    }

    /// Why nothing among `weighed` that is no idle option engages, or `None` when something
    /// does. Out of a mode: something attacks, leads to an attack, or brings
    /// its player nearer its destination. In a mode that offers an attack, which may only be
    /// resting or out of reach just now: anything at all left. In one that offers none:
    /// something engaging, or the way out.
    fn nothing_engaging(&self, weighed: &[Candidate]) -> Option<NothingEngaging> {
        let mut left = weighed
            .iter()
            .filter(|candidate| !is_idle_option(candidate.plan.action, self.mine));
        // Worked out once for the decision, as coming in on an enemy that fires works it out.
        let out_of_reach = self.out_of_reach();
        let me = &self.situation.me;
        let mode = me.mode.and_then(|place| self.mine.modes().get(place as usize));
        if let Some(mode) = mode {
            if self.offers_an_attack(mode) {
                return left.next().is_none().then_some(NothingEngaging::ModeLeavesNothing);
            }
            let way_out = |candidate: &Candidate| {
                mode.left_by
                    .is_some_and(|index| candidate.plan.action == Action::Move(index))
            };
            let engages = left.any(|candidate| way_out(candidate) || engages(self, candidate, out_of_reach));
            return (!engages).then_some(NothingEngaging::ModeWithoutWayOut);
        }
        if left.any(|candidate| engages(self, candidate, out_of_reach)) {
            return None;
        }
        Some(match out_of_reach {
            Some(true) | None => NothingEngaging::NoWayNearer,
            Some(false) => NothingEngaging::WithinReach,
        })
    }

    /// Whether the opponent is out of the reach of its player's destination: the farthest any
    /// attack of its own that hits with its body reaches from a standstill, as coming in on an
    /// enemy that fires goes by. `None` with no such attack: nowhere to go.
    fn out_of_reach(&self) -> Option<bool> {
        let me = &self.situation.me;
        let destination = approach_destination(
            self.mine,
            self.verdicts,
            self.experiences,
            me.power,
            me.size.front as i32,
            self.difficulty,
        )?;
        Some(self.situation.body_gap() > destination)
    }

    /// Whether `mode` offers an attack, whether or not one can be made just now: one of the
    /// moves seen to come out in it attacks, or, in a mode that leaves every move as it was,
    /// any of the catalog does.
    fn offers_an_attack(&self, mode: &MoveMode) -> bool {
        let attacks = |index: u16| {
            self.mine
                .moves()
                .get(index as usize)
                .is_some_and(|profile| profile.role.attacks() && self.mine.attack_of(profile).is_some())
        };
        let in_it = mode.moves.iter().any(|kept| attacks(kept.move_index));
        let all_kept = !mode.sign.replaces_moves() && (0..self.mine.moves().len() as u16).any(attacks);
        in_it || all_kept
    }
}

/// Whether `candidate`, weighed by `planner`, engages: it attacks, it leads to an attack by
/// what it is set about with (a jump in, a take-off, steering, all of which are made for an
/// attack) or by a change of mode into one it can make and afford, or it brings its player
/// nearer a destination its attacks don't reach from here, as `out_of_reach` says.
fn engages(planner: &Planner, candidate: &Candidate, out_of_reach: Option<bool>) -> bool {
    if candidate.start.is_some() || candidate.leads_to_an_attack {
        return true;
    }
    let comes_in = match candidate.plan.action {
        Action::WalkForward | Action::JumpForward => true,
        Action::Move(index) => planner
            .mine
            .moves()
            .get(index as usize)
            .is_some_and(|profile| profile.role == MoveRole::Dash),
        _ => false,
    };
    comes_in && out_of_reach == Some(true)
}

impl PickedInstead {
    /// What `candidate` is, picked in place of an idle option.
    pub(super) fn of(candidate: &Candidate) -> Self {
        match candidate.plan.action {
            _ if candidate.start.is_some() => Self::Attack,
            Action::WalkForward => Self::WalkingIn,
            _ => Self::Other,
        }
    }
}
