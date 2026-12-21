//! Entering a mode, and leaving one, as candidates of a decision.
//!
//! Neither is worth anything by itself: a move that enters a mode hits nothing. What it is
//! worth is what can be done once it is over, so each is weighed as a preparation is, like
//! jumping in before an attack: the best of what follows, as it would be made from where the
//! move leaves the player, later by the ticks the move takes, less what the move costs.
//! Entering a flight pays when something made in it reaches an opponent nothing reaches from
//! the ground; leaving one pays when what is made out of it, from where leaving it puts the
//! player, is worth more than what is made in it. No rule says either.
//!
//! What follows is weighed against the opponent as it stands now, as every candidate is. A
//! mode that lasts pays for more than the one move counted here, and that isn't counted: the
//! next decision, made inside it, weighs what the mode offers then.

use mugen_characters::{MoveMode, MoveProfile, MODE_SCALE_WHOLE};
use mugen_expressions::StateType;

use super::{
    power_left, Candidate, Opposition, Planner, Prospect, CROUCH_TICKS, MOST_CANDIDATES, OPEN_TICK_WEIGHT,
    POWER_PER_POINT, SURE,
};
use crate::{Action, Plan, Preparation, Situation};

/// How many of the moves that could follow entering or leaving a mode are weighed in full:
/// the most promising.
const FOLLOW_UPS_WEIGHED: usize = 4;

/// The move that takes the player into or out of a mode, and what it costs.
struct Change<'a> {
    /// Its place in the catalog, and how it is set about from here.
    index: u16,
    profile: &'a MoveProfile,
    preparation: Preparation,
    /// Ticks from setting about it until the player is where it leaves it, and those of
    /// them the move itself holds its player for.
    ticks: i32,
    held_ticks: i32,
    /// Ticks until the player is off the floor on the way. `None` when it stays on it, or
    /// is off it already.
    leaves_the_floor_in: Option<i32>,
    power: i32,
    /// The ticks after which what it leads to was seen to be over by itself. `None` for
    /// what lasts, and for leaving a mode.
    lasts_for: Option<i32>,
}

impl Planner<'_> {
    /// Adds to `candidates`, after the `count` there are, entering each mode the player can
    /// enter from here, or leaving the one it is in. Says how many there are then.
    pub(super) fn add_mode_plans(
        &self,
        opposition: &Opposition,
        candidates: &mut [Candidate; MOST_CANDIDATES],
        count: usize,
    ) -> usize {
        let modes = self.mine.modes();
        if !self.uses_modes || modes.is_empty() {
            return count;
        }
        let mut count = count;
        let mut add = |candidate: Option<Candidate>| {
            if let (Some(candidate), true) = (candidate, count < MOST_CANDIDATES) {
                candidates[count] = candidate;
                count += 1;
            }
        };
        match self.situation.me.mode {
            None => {
                for (place, mode) in modes.iter().enumerate() {
                    add(self.entering(opposition, place as u8, mode));
                }
            }
            Some(place) => add(modes
                .get(place as usize)
                .and_then(|mode| self.leaving(opposition, mode))),
        }
        count
    }

    /// Entering `mode`, the one at `place` of the catalog's, as a candidate. `None` when it
    /// can't be entered from here, when nothing measured says it could pay, or when nothing
    /// that follows from inside it is worth weighing.
    fn entering(&self, opposition: &Opposition, place: u8, mode: &MoveMode) -> Option<Candidate> {
        let situation = self.situation;
        let me = &situation.me;
        // Getting somewhere first is what a level that plans two steps does.
        if self.difficulty.plan_steps < 2 || !me.control || !can_pay(mode) {
            return None;
        }
        let profile = self.mine.moves().get(mode.entered_by as usize)?;
        let power = profile.power_cost.max(mode.power_spent);
        let jump = &self.my_brief.jump;
        let (preparation, prepare_ticks, leaves_the_floor_in) = match self.way_from_here(profile)?.1 {
            Preparation::None => (Preparation::None, 0, None),
            Preparation::Crouch => {
                let crouch = self.mine.mobility().crouch_ticks.unwrap_or(CROUCH_TICKS);
                (Preparation::Crouch, crouch, None)
            }
            // Made in the air, it is pressed as soon as its player is up.
            Preparation::JumpIn => (Preparation::TakeOff, jump.take_off_ticks + 1, Some(jump.take_off_ticks)),
            _ => return None,
        };
        let enter = profile.ticks_to_enter as i32;
        let change = Change {
            index: mode.entered_by,
            profile,
            preparation,
            ticks: prepare_ticks + enter + mode.enter_ticks,
            held_ticks: mode.enter_ticks,
            leaves_the_floor_in: leaves_the_floor_in.or(mode.airborne.then_some(prepare_ticks + enter)),
            power,
            lasts_for: mode.over_by_itself_after(),
        };
        // The player as the mode was measured to leave it.
        let mut inside = *situation;
        inside.me.mode = Some(place);
        inside.me.control = mode.control;
        inside.me.power = power_left(inside.me.power, power);
        if let Some(rests_in) = mode.sign.states().first() {
            inside.me.body.state = *rests_in;
            inside.me.body.state_time = 0;
        }
        if mode.airborne {
            // Entered from the floor it rests as high as it was measured to; entered from
            // up in the air, as much above where the move comes out as it was measured to.
            let from = -me.body.spot.y;
            let height = if from > 0 { from + mode.rise } else { mode.height };
            inside.me.body.spot.y = -height.max(0);
        }
        self.after_change(opposition, &inside, &change, |index| follows(mode, index))
    }

    /// Leaving `mode`, which the player is in, as a candidate. `None` when no move was seen
    /// to leave it, or nothing that follows out of it is worth weighing.
    fn leaving(&self, opposition: &Opposition, mode: &MoveMode) -> Option<Candidate> {
        let index = mode.left_by?;
        let profile = self.mine.moves().get(index as usize)?;
        let (_, preparation) = if mode.sign.replaces_moves() {
            self.way_in_mode(profile)?
        } else {
            self.way_from_here(profile)?
        };
        let change = Change {
            index,
            profile,
            preparation,
            ticks: profile.ticks_to_enter as i32 + mode.leave_ticks,
            held_ticks: mode.leave_ticks,
            leaves_the_floor_in: None,
            power: profile.power_cost,
            lasts_for: None,
        };
        // The player free where it is, as the plain condition rests: standing, or, out of a
        // mode that rests off the floor, in the air at the height it is, with its fall ahead
        // of it. What it can make then is what it makes from a fall, and nothing made on the
        // floor is counted on.
        let falls = self.off_the_floor();
        let mut outside = *self.situation;
        outside.me.mode = None;
        outside.me.control = true;
        outside.me.power = power_left(outside.me.power, change.power);
        outside.me.body.state = self.mine.measurements().rest_state;
        outside.me.body.state_time = 0;
        if falls {
            outside.me.body.state_type = StateType::Air;
        } else {
            outside.me.body.state_type = StateType::Standing;
            outside.me.body.spot.y = 0;
        }
        self.after_change(opposition, &outside, &change, |_| true)
    }

    /// The candidate of `change`, which leaves the player as `after` has it: what the change's
    /// own ticks come to, and the best of the moves `follows` says yes to as made from there,
    /// counted on as far as the opponent is taken to stay as it is seen until then.
    ///
    /// A plan this long was first weighed at the whole worth of what follows, against an
    /// opponent that stood where it was: the farther a level looked, the more it flew in at
    /// someone who had moved. A follow-up that comes to less than nothing adds nothing: once
    /// there the player decides again, and needn't make it.
    fn after_change(
        &self,
        opposition: &Opposition,
        after: &Situation,
        change: &Change,
        follows: impl Fn(u16) -> bool,
    ) -> Option<Candidate> {
        // A change whose buttons were seen to come out as an attack that rests is a way to
        // that attack once more.
        let pressed_for_it = self.mine.frames_of(change.profile);
        if self.rested_moves.holds(change.index) || self.rested.holds_a_press_that_fires(pressed_for_it) {
            return None;
        }
        // So is one whose buttons, after what its hands held lately, make a resting move's
        // commands true; nor one whose press leaves a marker a resting move reads where it can
        // be entered.
        if self.rest_refuses(change.index, change.profile, change.preparation) {
            return None;
        }
        let then = Planner {
            situation: after,
            ..*self
        };
        // The most promising of what follows, kept sorted, the most promising first.
        let mut kept: [Option<Prospect>; FOLLOW_UPS_WEIGHED] = [None; FOLLOW_UPS_WEIGHED];
        let mut promises = [i32::MIN; FOLLOW_UPS_WEIGHED];
        for (index, profile) in self.mine.moves().iter().enumerate() {
            let index = index as u16;
            if !follows(index) {
                continue;
            }
            let Some(mut prospect) = then
                .prospect(index, profile)
                .filter(|prospect| prospect.moving.is_none())
            else {
                continue;
            };
            let mine = &mut prospect.mine;
            // What would land after the mode was seen to be over isn't made in it.
            if change.lasts_for.is_some_and(|ticks| mine.lands_in > ticks) {
                continue;
            }
            if change.leaves_the_floor_in.is_some() {
                // It is weighed as made once the change is over: off the floor by then.
                mine.grounded_for = 0;
            }
            let promise = then.promise(&prospect);
            let Some(place) = promises.iter().position(|kept| promise > *kept) else {
                continue;
            };
            promises.copy_within(place..FOLLOW_UPS_WEIGHED - 1, place + 1);
            kept.copy_within(place..FOLLOW_UPS_WEIGHED - 1, place + 1);
            promises[place] = promise;
            kept[place] = Some(prospect);
        }
        // The follow-up is made once the change is over and its player has got where it is
        // made from: it is counted on as far as the opponent is taken to stay as it is seen
        // until then.
        let leads_to_an_attack = kept.iter().flatten().any(|prospect| prospect.start.is_some());
        let weighed = kept.iter().flatten().map(|prospect| {
            let still = self
                .their_shares
                .stays_put_for(change.ticks + prospect.mine.prepared_in);
            let candidate = then.move_candidate(opposition, prospect);
            Candidate {
                score: candidate.score.max(0) * still / SURE,
                known_score: candidate.known_score.max(0) * still / SURE,
                ..candidate
            }
        });
        let follow_up =
            weighed.max_by_key(|candidate| (candidate.score, std::cmp::Reverse(candidate.plan.action.order())))?;
        // What the change itself costs: its power, and the ticks its move holds its player.
        let cost = change.power / POWER_PER_POINT + OPEN_TICK_WEIGHT * change.held_ticks;
        let action = Action::Move(change.index);
        let kind = action.kind(self.mine);
        // What its own ticks are expected to come to, which is what its outcome is held
        // against: what follows is held against what follows, when that is made.
        let like = match change.preparation {
            Preparation::TakeOff => Action::JumpUp,
            _ => Action::Wait,
        };
        let from_experience = self.experiences.of(change.index).correction();
        // The change holds its player until it is over: it answers nothing before then.
        let motion = self.plain_motion(like, 0).answering_no_sooner_than(change.ticks);
        let alone = self.weigh(kind, from_experience - cost, 0, |response| {
            self.plain_against(opposition, like, motion, response)
        });
        // A change that didn't get its player there before is trusted that much less.
        let trust = self.experiences.of(change.index).acceptance();
        let trusted = |score: i32| score * trust / SURE;
        Some(Candidate {
            plan: Plan {
                action,
                preparation: change.preparation,
                expected: alone.expected,
                from_experience,
                ..Plan::default()
            },
            kind: kind as u8,
            score: alone.corrected + trusted(follow_up.score),
            known_score: alone.expected + trusted(follow_up.known_score),
            complex: change.profile.frame_count > 1,
            untried: false,
            // A change of mode is how a player gets about, and never rests.
            start: None,
            slip_score: 0,
            slip_known_score: 0,
            leads_to_an_attack,
            exposure: None,
        })
    }
}

/// Whether anything measured of `mode` says entering it could pay: it has moves of its own,
/// or a hit takes more in it. One that only takes less from a hit, or only lasts, has nothing
/// a decision counts.
fn can_pay(mode: &MoveMode) -> bool {
    mode.sign.replaces_moves() || !mode.moves.is_empty() || mode.damage_in_it() > MODE_SCALE_WHOLE
}

/// Whether the move at `index` is weighed as following the entering of `mode`: one seen to
/// come out in it, and, where the mode leaves every move as it was and makes hits take more,
/// any move.
fn follows(mode: &MoveMode, index: u16) -> bool {
    mode.has_move(index) || !mode.sign.replaces_moves() && mode.damage_in_it() > MODE_SCALE_WHOLE
}
