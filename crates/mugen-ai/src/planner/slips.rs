//! What a motion comes to when its player's hands get it wrong, as a decision weighs it.
//!
//! A move whose buttons take more than one frame is a motion, and a level's hands get a motion
//! right only so often ([`Difficulty::recipe_success_percent`]). When they don't, its
//! directions are lost, and only what its last frame holds goes in ([`Execution::start_fumbling`]):
//!
//! - Its buttons, with its directions, on the tick the whole motion would have ended, the
//!   ticks of the frames before passing with nothing held but the stance its last frame leads
//!   to, when they are taken for a move the decision can weigh from here: the move they make
//!   alone from that stance, one of the catalog pressed with just them, or, failing that, with
//!   just those of them that aren't directions, as a button pressed while a direction is held
//!   still makes the move of the button; and then as the command file's order reads that
//!   press going in by itself: another move where it is read to make that one, and none
//!   where it is read never to make the move found and what it makes isn't told. A last frame
//!   that holds down from the ground crouches its player on the way: down is held all through
//!   the motion, and the buttons wait for the crouch. It is weighed from here as any move is,
//!   whether or not the decision would have looked at it, and is set about as if it had been
//!   picked. And only when that press would start no attack that rests, by anything the rest
//!   rule knows of what a press starts: the rule has no exception.
//! - Otherwise no button goes in: not one whose attack rests, nor one no move the decision
//!   can weigh from here is made of, out of reach say, since what it starts would be a start
//!   nobody weighed or waited on. The last frame's directions are held for the whole motion's
//!   ticks, as with a last frame that has no button, as a dash's, and that is the plain action
//!   those directions are: walking in, holding back, a jump. With no direction either, or none
//!   a plain action holds, it is waiting through the motion.
//!
//! So whatever a slip does is what it was weighed as.
//!
//! So a candidate whose buttons are a motion is worth what it comes to as often as the level's
//! hands get it right, and what its slip comes to the rest of the time. That is the only place
//! a decision counts the hands: nothing else charges a motion for being one.
//!
//! [`Difficulty::recipe_success_percent`]: crate::Difficulty::recipe_success_percent
//! [`Execution::start_fumbling`]: crate::Execution::start_fumbling

use mugen_characters::{MoveProfile, MoveWay, PressOutcome, Stance, StanceAtTheButton, WayVerdict};
use mugen_commands::RecipeFrame;
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::standpoint::{pressed_from, way_from, LookedFor, Standpoint};
use super::{Candidate, Opposition, PlainCandidates, Planner, PressedAt, Prospect, Shortlist, PLAIN_ACTIONS};
use crate::recent_starts::{pressed_at_the_end_of, pressed_of, AttackStart};
use crate::{Action, Plan, Preparation, MOTION_FRACTION};

/// What a hundred in a hundred is: hands that get every motion right.
const WHOLE_PERCENT: i64 = 100;
/// How many ticks more than the ticks since an opponent was seen and those until a press it
/// waits for one in the air to come over its player: the turn comes on the tick after their
/// axes pass, and a sight's position and speed are rounded, so a crossing just in time or just
/// too late can't be told apart.
const TURN_SLACK_TICKS: i32 = 2;

/// What a decision's motion comes to when the hands get it wrong: the move its last frame's
/// buttons make, or the plain action its last frame's directions are, set about as if that
/// had been picked. Its kind is its action's, and
/// what it would come to had its move been sure to touch, and sure to miss, is worked out
/// when it is set about, on the same tick, as [`Planner::given_contact`] says: neither is
/// kept with a decision, which a computer player keeps while it gets up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Slip {
    /// The move those buttons make alone, as it would be set about from here, or the plain
    /// action those directions are, or waiting through the motion. Prepared as the motion was.
    pub plan: Plan,
    /// What starting it counts as, when it is an attack.
    pub start: Option<AttackStart>,
    /// The hands hold nothing through the motion: down held for it could put the player in
    /// an attack that rests ([`Planner::slip_hold_finishes_a_resting_command`]).
    pub holds_nothing: bool,
}

/// The stance the buttons `profile`'s motion ends in are read in, pressed with the directions
/// its last frame holds: the motion's own, unless that frame holds down from the ground, where
/// the player crouches before its state code reads the buttons, so they make what they make
/// crouching; or up from the ground, where it starts a jump first and is without control on
/// the jump's first tick, so they make no attack of the ground or the air: `None`. In the air
/// the buttons are read in the air whatever is held.
fn stance_pressed_in(profile: &MoveProfile, frames: &[RecipeFrame]) -> Option<Stance> {
    let last = frames.last().map_or(ButtonSet::EMPTY, |frame| frame.held);
    match profile.stance {
        Stance::Air => Some(Stance::Air),
        _ if last.contains(PlayerButton::Up) => None,
        _ if last.contains(PlayerButton::Down) => Some(Stance::Crouching),
        stance => Some(stance),
    }
}

/// Whether `frames` press a button, newly, on a frame before their last.
fn presses_before_its_last(frames: &[RecipeFrame]) -> bool {
    let Some((_, before)) = frames.split_last() else {
        return false;
    };
    let mut held_before = ButtonSet::EMPTY;
    before.iter().any(|frame| {
        let pressed = pressed_of(frame.held).difference(pressed_of(held_before));
        held_before = frame.held;
        !pressed.is_empty()
    })
}

/// How many ticks the hands are busy with `frames`: every frame's, the last one's with them.
fn motion_ticks(frames: &[RecipeFrame]) -> i32 {
    frames.iter().map(|frame| frame.ticks.max(1) as i32).sum()
}

/// What a decision has weighed already, which the slips it weighs take rather than weigh again.
/// `plain_candidate`, `prospect` and `move_candidate` read nothing but the planner and the
/// opposition, so what is taken is what would be weighed.
#[derive(Clone, Copy, Default)]
pub(super) struct Weighed<'w> {
    /// The plain actions, in the order of [`PLAIN_ACTIONS`].
    pub plain: Option<&'w PlainCandidates>,
    /// The moves of its shortlist, and their candidates in the same order, most promising first,
    /// as `move_candidate` made them: a motion's may since count its slips, and isn't taken.
    pub moves: Option<(&'w Shortlist, &'w [Candidate])>,
}

impl Weighed<'_> {
    /// The plain action `action` as weighed: `None` where it wasn't, `Some(None)` where it
    /// can't be done from here.
    fn plain_candidate(&self, action: Action) -> Option<Option<Candidate>> {
        let place = PLAIN_ACTIONS.iter().position(|plain| *plain == action)?;
        self.plain.map(|plain| plain[place])
    }

    /// The prospect of the move at `index`, where the shortlist holds it.
    fn prospect(&self, index: u16) -> Option<Prospect> {
        let (shortlist, _) = self.moves?;
        shortlist
            .most_promising_first()
            .find(|kept| kept.index == index)
            .copied()
    }

    /// The candidate `move_candidate` made of `prospect`, where the shortlist holds its move and
    /// it is no motion.
    fn candidate(&self, prospect: &Prospect) -> Option<Candidate> {
        let (shortlist, candidates) = self.moves?;
        shortlist
            .most_promising_first()
            .zip(candidates)
            .find(|(kept, _)| kept.index == prospect.index && kept.preparation == prospect.preparation)
            .map(|(_, candidate)| *candidate)
            .filter(|candidate| !candidate.complex)
    }
}

impl Planner<'_> {
    /// [`slip_among`](Self::slip_among), with everything weighed on the spot: for the tests.
    #[cfg(test)]
    pub(super) fn slip_of(&self, opposition: &Opposition, meant: &Plan) -> Option<Candidate> {
        self.slip_among(opposition, meant, &Weighed::default())
    }

    /// What the hands make of the motion `meant` sets about when they get it wrong, as a
    /// candidate: the move its last frame's buttons make alone, weighed from here, or else the
    /// plain action its last frame's directions are, or waiting through the motion. `None`
    /// when `meant` sets about no move of the catalog. What the decision has `weighed` already is
    /// taken from there, and the rest weighed on the spot.
    pub(super) fn slip_among(&self, opposition: &Opposition, meant: &Plan, weighed: &Weighed) -> Option<Candidate> {
        let Action::Move(index) = meant.action else {
            return None;
        };
        let profile = self.mine.moves().get(index as usize)?;
        let frames = self.mine.frames_of(profile);
        let ticks = motion_ticks(frames);
        let pressed = pressed_at_the_end_of(frames);
        // The buttons go in only as a move weighed from here whose start doesn't rest, and
        // that, as the hands lay them after what they held lately, makes no resting move's
        // commands true.
        // Nor is anything held where down held through the motion could itself put its player
        // in a resting move: the hands then hold nothing, waiting through the motion.
        let holds_nothing = self.slip_hold_finishes_a_resting_command(index, profile, meant.preparation);
        let pressing = !pressed.is_empty() && !holds_nothing && !self.last_press_rests(index);
        let made = pressing
            .then(|| self.made_alone(index, profile, meant.preparation, weighed))
            .flatten()
            .filter(|taken| {
                let taken = &self.mine.moves()[taken.index as usize];
                !self.slip_finishes_a_resting_command(index, profile, taken, meant.preparation)
            });
        let slip = match made {
            Some(prospect) => match weighed.candidate(&prospect) {
                Some(taken) => {
                    // Taken by its place in the shortlist: a debug build holds it to the move
                    // weighed anew, so that a pass that moved the candidates shows here.
                    debug_assert_eq!(
                        taken,
                        self.move_candidate(opposition, &prospect),
                        "a slip's move as weighed"
                    );
                    taken
                }
                None => self.move_candidate(opposition, &prospect),
            },
            None if holds_nothing => self.waiting_through(opposition, ticks),
            None => {
                // No button goes in: the directions of the last frame are held for the whole
                // motion, as the plain action they are.
                let held = frames
                    .last()
                    .map_or(ButtonSet::EMPTY, |last| last.held.difference(pressed));
                self.plain_action_held(held)
                    .and_then(|action| match weighed.plain_candidate(action) {
                        Some(taken) => {
                            debug_assert_eq!(
                                taken,
                                self.plain_candidate(opposition, action),
                                "a slip's plain action as weighed"
                            );
                            taken
                        }
                        None => self.plain_candidate(opposition, action),
                    })
                    .unwrap_or_else(|| self.waiting_through(opposition, ticks))
            }
        };
        // Whatever the buttons are taken for, the hands went about them as about the motion.
        Some(Candidate {
            plan: Plan {
                preparation: meant.preparation,
                ..slip.plan
            },
            ..slip
        })
    }

    /// Whether pressing the buttons the move at `index` ends in, less its directions, would
    /// start an attack that rests, by all the rest rule knows of what a press starts: the
    /// plain attack of that press, an attack that fires while everything fired rests, an
    /// attack of any move of the catalog pressed from the same stance with those buttons or
    /// some of them, or one such a move was seen to come out as. The stance is the one the
    /// directions its last frame holds lead to ([`stance_pressed_in`]): a motion that ends
    /// holding down makes the crouching attack of its buttons, and one that ends holding up
    /// from the ground makes a jump, which starts nothing but what fires whatever it is
    /// pressed for. Hands that slip on a motion
    /// leave such a button out, and a motion not yet seen to come out isn't set about while
    /// it is so ([`prospect`](Self::prospect)): either way the rule has no exception.
    pub(crate) fn last_press_rests(&self, index: u16) -> bool {
        // With nothing resting, no press starts what rests.
        if !self.rested.note().is_anything() {
            return false;
        }
        let Some(meant) = self.mine.moves().get(index as usize) else {
            return false;
        };
        let frames = self.mine.frames_of(meant);
        let pressed = pressed_at_the_end_of(frames);
        if pressed.is_empty() {
            return false;
        }
        if self.rested.holds_a_press_that_fires(frames) {
            return true;
        }
        let Some(stance) = stance_pressed_in(meant, frames) else {
            return false;
        };
        self.rested.holds_the_press_of(frames, stance) || self.press_alone_rests(pressed, stance)
    }

    /// Whether a press for the move at `index` by `way` is one that may come out as an attack
    /// that rests, as far as what is cheap to ask says: an attack rests, the move has entries
    /// below its own that may catch its press, and its way may fail, being a live try. A way
    /// that is sure to pass is the move meant. Where it may,
    /// [`falls_through_to_a_resting_attack`](Self::falls_through_to_a_resting_attack) says.
    pub(crate) fn may_fall_through_to_a_resting_attack(&self, index: u16, way: &MoveWay) -> bool {
        self.rested.note().is_anything()
            && !self.mine.fall_throughs_of(index).is_empty()
            && matches!(self.verdicts.of(self.mine, way), WayVerdict::Unresolved { .. })
    }

    /// Whether a press for the move `profile` at `index`, after `preparation`, one that
    /// [may](Self::may_fall_through_to_a_resting_attack) come out as an attack that rests, does:
    /// an entry below its own that catches the press, by the character's own order
    /// ([`MoveCatalog::falls_through_to`]), leads to an attack that rests before one sure to
    /// catch it does. The entries are read where the player is as the buttons go in, as
    /// the press's own are, from `pressed_free` where that was read
    /// ([`Planner::pressed_free`]): a crouching press is caught by what is made crouching.
    ///
    /// [`MoveCatalog::falls_through_to`]: mugen_characters::MoveCatalog::falls_through_to
    pub(crate) fn falls_through_to_a_resting_attack(
        &self,
        index: u16,
        profile: &MoveProfile,
        preparation: Preparation,
        pressed_free: Option<PressedAt>,
    ) -> bool {
        let at = pressed_free.unwrap_or_else(|| self.pressed_at(profile, preparation));
        let control = self.situation.me.control;
        (self.mine).falls_through_to(index, &at.from, at.stance, control, |caught| self.rests(caught))
    }

    /// Whether pressing `pressed` alone from `stance` makes a move of the catalog that leads
    /// to an attack that rests, or was seen to come out as one. Buttons pressed together press
    /// each of them: what any of them starts by itself, the files may start.
    fn press_alone_rests(&self, pressed: ButtonSet, stance: Stance) -> bool {
        self.mine.moves().iter().enumerate().any(|(other, profile)| {
            // The stance first: it is the profile's own, and rules out most moves.
            profile.stance == stance
                && self.pressed_alone(profile).is_some_and(|its| pressed.contains_all(its))
                && self.rests(other as u16)
        })
    }

    /// What the move `profile` is pressed with, less its directions, when it is one press and
    /// presses a button.
    fn pressed_alone(&self, profile: &MoveProfile) -> Option<ButtonSet> {
        // A move of more presses than one is told so by its profile, without its frames.
        if profile.frame_count != 1 {
            return None;
        }
        match self.mine.frames_of(profile) {
            [only] => Some(pressed_at_the_end_of(std::slice::from_ref(only))).filter(|its| !its.is_empty()),
            _ => None,
        }
    }

    /// Whether the move at `index` leads to an attack that rests, or was seen to come out as
    /// one.
    fn rests(&self, index: u16) -> bool {
        let start = AttackStart::of_catalog(Action::Move(index), self.mine);
        self.rested_moves.holds(index) || start.is_some_and(|start| self.rested.holds(start))
    }

    /// Whether a button the motion of `profile` presses before its last press makes alone an
    /// attack that rests, where it goes in. That the motion was seen to come out says its last
    /// press, at the end of the whole motion, makes the move meant; it says nothing of a press
    /// before that, which goes in whatever comes of the motion, as the plain attack of its
    /// buttons where the files make one. So no such press is waived. The first is pressed
    /// from the stance the motion is made in, as its directions then lead
    /// ([`stance_pressed_in`]); each after it from the state the press before it makes,
    /// where the catalog tells one, as a move of a single press with a way from that state,
    /// and otherwise from the same stance. A press that makes nothing leaves its player
    /// where it was. Where the stance can't be told, a press holding up from the ground, it
    /// is taken to make nothing, as the last press is. A motion whose frames before its last
    /// hold directions only presses nothing early, and isn't looked at.
    pub(crate) fn earlier_press_rests(&self, profile: &MoveProfile) -> bool {
        if !self.rested.note().is_anything() {
            return false;
        }
        let Some((_, before)) = self.mine.frames_of(profile).split_last() else {
            return false;
        };
        // The state an earlier press put its player in, as far as the catalog tells, and for
        // how many ticks since it was entered.
        let mut entered: Option<(&MoveProfile, i32)> = None;
        let mut held_before = ButtonSet::EMPTY;
        for frame in before {
            let ticks = frame.ticks.max(1) as i32;
            let pressed = pressed_of(frame.held).difference(pressed_of(held_before));
            held_before = frame.held;
            if pressed.is_empty() {
                entered = entered.map(|(state, since)| (state, since + ticks));
                continue;
            }
            let press = RecipeFrame {
                held: frame.held.difference(pressed_of(frame.held)).union(pressed),
                ticks: frame.ticks,
            };
            let alone = std::slice::from_ref(&press);
            if self.rested.holds_a_press_that_fires(alone) {
                return true;
            }
            let made = match entered {
                Some((state, since)) => {
                    let there = self.in_the_state_of(state, since);
                    if self
                        .made_from(pressed, there)
                        .any(|(index, _)| self.rests(index as u16))
                    {
                        return true;
                    }
                    self.made_from(pressed, there).next()
                }
                None => {
                    let Some(stance) = stance_pressed_in(profile, alone) else {
                        continue;
                    };
                    if self.rested.holds_the_press_of(alone, stance) || self.press_alone_rests(pressed, stance) {
                        return true;
                    }
                    self.mine.moves().iter().enumerate().find(|(_, made)| {
                        made.stance == stance && self.pressed_alone(made).is_some_and(|its| pressed.contains_all(its))
                    })
                }
            };
            match made {
                Some((_, made)) => entered = Some((made, ticks)),
                None => entered = entered.map(|(state, since)| (state, since + ticks)),
            }
        }
        false
    }

    /// Whether the motion of the move at `index`, `profile`, set about with `preparation`, is a
    /// cancel from the very state it leads to that may start that state twice: it presses a
    /// button before its last press, and the rule hasn't room for two more starts of the
    /// state ([`Rested::has_room_for_two_starts`]). Its presses go in after the same buttons
    /// pressed for it just before, and may finish its command early, which starts it again,
    /// and then once more with the presses left. How often they would isn't read: such a cancel
    /// is declined while two starts wouldn't both be allowed.
    ///
    /// [`Rested::has_room_for_two_starts`]: crate::Rested::has_room_for_two_starts
    pub(crate) fn self_cancel_may_start_twice(
        &self,
        index: u16,
        profile: &MoveProfile,
        preparation: Preparation,
    ) -> bool {
        let in_its_state = self.situation.me.body.state == profile.state;
        if preparation != Preparation::Cancel || !in_its_state || !presses_before_its_last(self.mine.frames_of(profile))
        {
            return false;
        }
        AttackStart::of_catalog(Action::Move(index), self.mine)
            .is_some_and(|start| !self.rested.has_room_for_two_starts(start))
    }

    /// Whether the move at `index`, `profile`, made of one press that holds more than one
    /// button or a button with a direction, set about with `preparation`, presses a button
    /// whose plain attack, where the press goes in, rests. Each of its buttons is a press of
    /// that button, and each command on fewer of them, or on the button without the
    /// direction, is true with it: which of the moves comes out is the order of the
    /// character's files to say. As a cancel the press goes in in the state its player is in,
    /// and makes there what a single press of those buttons has a way to make from it; from
    /// anywhere else it is read as the last press of a motion is ([`last_press_rests`]),
    /// from the stance it is pressed in. A press of one button and nothing else is its own
    /// plain attack, and isn't looked at.
    ///
    /// [`last_press_rests`]: Self::last_press_rests
    pub(crate) fn press_together_rests(&self, index: u16, profile: &MoveProfile, preparation: Preparation) -> bool {
        let [only] = self.mine.frames_of(profile) else {
            return false;
        };
        let pressed = pressed_of(only.held);
        if pressed.is_empty() || only.held.bits().count_ones() < 2 {
            return false;
        }
        if preparation != Preparation::Cancel {
            return self.last_press_rests(index);
        }
        if !self.rested.note().is_anything() {
            return false;
        }
        if self.rested.holds_a_press_that_fires(std::slice::from_ref(only)) {
            return true;
        }
        let here = Standpoint::of(&self.situation.me);
        self.made_from(pressed, here).any(|(other, _)| self.rests(other as u16))
    }

    /// The moves of a single press within `pressed` that have a way from `standpoint` as a
    /// cancel, with their places in the catalog: what that press may make there, the first of
    /// them by the catalog's order.
    fn made_from<'s>(
        &'s self,
        pressed: ButtonSet,
        standpoint: Standpoint,
    ) -> impl Iterator<Item = (usize, &'s MoveProfile)> + 's {
        self.mine.moves().iter().enumerate().filter(move |(_, made)| {
            self.pressed_alone(made).is_some_and(|its| pressed.contains_all(its))
                && matches!(
                    way_from(
                        self.mine,
                        made,
                        &standpoint,
                        self.verdicts,
                        LookedFor::WhatComesOut,
                        false,
                        true
                    ),
                    Some((_, Preparation::Cancel))
                )
        })
    }

    /// Where a player is `since` ticks into the state of `state`'s move, without control and
    /// having touched nothing.
    fn in_the_state_of(&self, state: &MoveProfile, since: i32) -> Standpoint {
        Standpoint {
            power: self.situation.me.power,
            state: state.state,
            state_time: since,
            state_type: state.stance.state_type(),
            control: false,
            move_contact: false,
            body_distance: None,
        }
    }

    /// Whether the motion of the move at `index`, `profile`, may be turned around before its
    /// press goes in while what that press makes alone rests. A motion that holds forward or
    /// back before its press is read the way its player faces on each tick, and a player on
    /// its feet is turned to face its opponent once that one is on its other side: turned in
    /// the middle of the motion, its directions make no motion, and its last press goes in
    /// alone ([`last_press_rests`](Self::last_press_rests)). Nothing it holds after the turn
    /// can be changed for it without answering its own body at once, so the motion is
    /// declined beforehand ([`may_be_turned_within`](Self::may_be_turned_within)): while its
    /// player doesn't face its opponent, and while an opponent it sees is up in the air, and
    /// is on its other side or comes over to it, at the speed it was seen coming, before the
    /// press goes in.
    pub(crate) fn turned_motion_rests(&self, index: u16, profile: &MoveProfile) -> bool {
        let Some((_, before)) = self.mine.frames_of(profile).split_last() else {
            return false;
        };
        let sideways = |held: ButtonSet| held.contains(PlayerButton::Left) || held.contains(PlayerButton::Right);
        if !before.iter().any(|frame| sideways(frame.held)) || !self.last_press_rests(index) {
            return false;
        }
        self.may_be_turned_within(profile.ticks_to_enter as i32)
    }

    /// Whether the move at `index`, `profile`, set about on this tick as a cancel of the move its
    /// player is in, would have its last press go in once that move is over, while what that
    /// press makes alone rests. Its buttons go in one after another from this tick, and the
    /// last of them as many ticks later as they take: past the length the catalog tells of the
    /// state it is in, that press goes in from whatever the move leads to, and makes there
    /// what it makes alone ([`last_press_rests`](Self::last_press_rests)). That the cancel came
    /// out before says nothing of a press that lands after the move it follows. A state whose
    /// length isn't known is taken to last.
    pub(crate) fn outlasting_cancel_rests(&self, index: u16, profile: &MoveProfile) -> bool {
        let body = &self.situation.me.body;
        let Some(before) = self.mine.attack_in_state(body.state) else {
            return false;
        };
        let last_press_at = body.state_time as i32 + profile.ticks_to_enter.saturating_sub(1) as i32;
        before.known.duration && last_press_at >= before.duration && self.last_press_rests(index)
    }

    /// Whether its player may be turned around within `ticks`. A player that doesn't face its
    /// opponent, as it takes its own facing and the opponent's side to be, may be: one free on
    /// its feet is turned on its next tick, before that tick's buttons are read, and the first
    /// of them goes in the other way round. So may one that can't tell, with no opponent seen.
    /// Facing it, it may be while an opponent it sees up in the air comes over to it within
    /// `ticks`: from where it was seen, moving along the ground as fast as it was seen moving,
    /// jumping or not, over the ticks since it was seen and those to come, until its axis
    /// reaches the player's or comes within its own front of it. That is what was seen and no
    /// more: a body moved by its own move, or put somewhere else at once, isn't foreseen.
    fn may_be_turned_within(&self, ticks: i32) -> bool {
        let situation = self.situation;
        if !situation.opponent_seen || !situation.facing_opponent {
            return true;
        }
        if !(situation.they_are_in_the_air || situation.they_are_aloft) {
            return false;
        }
        // Where it was seen, going on as fast as it was seen going, for as long ago as that
        // was and until the press, with a little more time and room than that: what was seen
        // is late and rounded, and its player turns once their axes have passed.
        let toward = situation.their_motion_toward.max(0);
        let ticks_until = situation.seen_ago + ticks + TURN_SLACK_TICKS;
        let room = (situation.their_seen_gap - situation.their_front.max(0)).max(0);
        toward * ticks_until >= room * MOTION_FRACTION
    }

    /// The plain action that holding `directions` is, as forward and back are for its player
    /// facing where it faces: toward the opponent walks in, away holds back, up jumps, and
    /// down with back guards low. `None` for nothing held, and for what no plain action holds,
    /// as down alone.
    fn plain_action_held(&self, directions: ButtonSet) -> Option<Action> {
        if directions.is_empty() {
            return None;
        }
        // Frames hold forward as the player faces; a plain action holds toward its opponent.
        let facing = self.situation.facing_opponent;
        let (toward, away) = if facing {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let held = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button));
        [
            (Action::WalkForward, held(&[toward])),
            (Action::GuardBack, held(&[away])),
            (Action::GuardLow, held(&[away, PlayerButton::Down])),
            (Action::JumpUp, held(&[PlayerButton::Up])),
            (Action::JumpForward, held(&[PlayerButton::Up, toward])),
            (Action::JumpBack, held(&[PlayerButton::Up, away])),
        ]
        .into_iter()
        .find_map(|(action, held)| (held == directions).then_some(action))
    }

    /// The move the last frame of `meant`'s buttons makes alone, `meant` being the move at
    /// `index`, from the stance its directions lead to from where `meant` is made
    /// ([`stance_pressed_in`]), prepared as `preparation`, as the decision would weigh it: one
    /// pressed with just those buttons, or else one pressed with just those of them that aren't
    /// directions, holding none but directions the last frame holds, as a crouching attack holds
    /// down. Of several, the first of the catalog the decision can weigh from here. And then as
    /// that press, going in by itself, is read to come out ([`as_it_comes_out`]): what the
    /// command file's order makes of it may be another move, or none of those. `None` when the
    /// catalog has none, when those directions start a jump, and when the press comes out as
    /// nothing the decision can weigh.
    ///
    /// [`as_it_comes_out`]: Self::as_it_comes_out
    fn made_alone(
        &self,
        index: u16,
        meant: &MoveProfile,
        preparation: Preparation,
        weighed: &Weighed,
    ) -> Option<Prospect> {
        let frames = self.mine.frames_of(meant);
        let last = frames.last()?.held;
        let without_directions = pressed_at_the_end_of(frames);
        let stance = stance_pressed_in(meant, frames)?;
        // Down held from standing crouches on the way, as a crouching move is prepared.
        let crouched_into = stance != meant.stance && preparation == Preparation::None;
        let prepared_alike = |prospect: &Prospect| {
            prospect.preparation == preparation || crouched_into && prospect.preparation == Preparation::Crouch
        };
        let pressed_with = |fits: &dyn Fn(ButtonSet) -> bool| {
            self.mine.moves().iter().enumerate().find_map(|(index, profile)| {
                // A move of one press, in the stance, first: what every move of the catalog is
                // asked, from its profile alone.
                if profile.frame_count != 1 || profile.stance != stance {
                    return None;
                }
                let frames = self.mine.frames_of(profile);
                if !matches!(frames, [only] if fits(only.held)) {
                    return None;
                }
                self.prospect_weighed(index as u16, profile, weighed)
                    .filter(prepared_alike)
            })
        };
        let directions_of_last = last.difference(without_directions);
        let its_buttons_and_held_directions = |held: ButtonSet| {
            let buttons = pressed_of(held);
            buttons == without_directions && directions_of_last.contains_all(held.difference(buttons))
        };
        let found = pressed_with(&|held| held == last).or_else(|| {
            let other = !without_directions.is_empty() && without_directions != last;
            other.then(|| pressed_with(&its_buttons_and_held_directions)).flatten()
        })?;
        self.as_it_comes_out(index, stance, found, &prepared_alike, weighed)
    }

    /// The prospect of the move at `index`, `profile`: as the decision `weighed` it, or weighed
    /// now.
    fn prospect_weighed(&self, index: u16, profile: &MoveProfile, weighed: &Weighed) -> Option<Prospect> {
        match weighed.prospect(index) {
            Some(taken) => {
                debug_assert_eq!(
                    Some(taken),
                    self.prospect(index, profile),
                    "a slip's prospect as weighed"
                );
                Some(taken)
            }
            None => self.prospect(index, profile),
        }
    }

    /// `found`, the move the last frame of the motion of the move at `meant` makes alone, as
    /// that frame comes out going in by itself in `stance` ([`MoveCatalog::last_press_alone_makes`]):
    /// itself where it is read to make it, or where that can't be told; the move that is read to
    /// come out instead, where the decision can weigh it from here as `prepared_alike` says and
    /// no attack of it rests; and `None` where the press is read never to make `found` and what
    /// it makes instead isn't told, or can't be weighed, or rests. Read where the planner reads a
    /// press ([`press_outcome`](Self::press_outcome)): from the ground with control, set about
    /// from where the player is or crouching first. Down held from the ground crouches its player
    /// on the way, and the hands wait until it does
    /// ([`Execution::start_fumbling`](crate::Execution::start_fumbling)): the press is read
    /// crouching then. Otherwise nothing is held before it, and it is read from where the player is.
    ///
    /// [`MoveCatalog::last_press_alone_makes`]: mugen_characters::MoveCatalog::last_press_alone_makes
    fn as_it_comes_out(
        &self,
        meant: u16,
        stance: Stance,
        found: Prospect,
        prepared_alike: &dyn Fn(&Prospect) -> bool,
        weighed: &Weighed,
    ) -> Option<Prospect> {
        let me = &self.situation.me;
        let on_the_ground = me.body.state_type != StateType::Air;
        let pressed_free = matches!(found.preparation, Preparation::None | Preparation::Crouch);
        let Some(profile) = self.mine.moves().get(found.index as usize) else {
            return Some(found);
        };
        if !(me.control && on_the_ground && pressed_free) || stance == Stance::Air {
            return Some(found);
        }
        let from = pressed_from(self.situation, self.mine, profile, found.preparation, self.difficulty);
        let at_the_button = if stance == Stance::Crouching {
            StanceAtTheButton::Crouching
        } else {
            StanceAtTheButton::AsReadFrom
        };
        match self
            .mine
            .last_press_alone_makes(meant, found.index, &from, at_the_button)
        {
            PressOutcome::ThisMove | PressOutcome::CantTell => Some(found),
            PressOutcome::AnotherMove { comes_out: None } => None,
            PressOutcome::AnotherMove { comes_out: Some(state) } => {
                let mut in_that_state = self.mine.moves().iter().enumerate();
                in_that_state
                    .find_map(|(index, other)| {
                        let prospect =
                            (other.state == state).then(|| self.prospect_weighed(index as u16, other, weighed));
                        prospect.flatten().filter(prepared_alike)
                    })
                    .filter(|other| !self.rests(other.index))
            }
        }
    }

    /// Waiting for `ticks`, which answers nothing before they are over, as a candidate: what
    /// hands busy with a motion that makes nothing come to.
    fn waiting_through(&self, opposition: &Opposition, ticks: i32) -> Candidate {
        let me = &self.situation.me;
        let held = (self.difficulty.decision_interval as i32).max(ticks);
        let kind = Action::Wait.kind(self.mine);
        let motion = self.plain_motion(Action::Wait, 0).answering_no_sooner_than(ticks);
        let fixed = self.space_after(0) - self.mode_upkeep(held);
        let scores = self.weigh(kind, fixed, 0, |response| {
            self.plain_against(opposition, Action::Wait, motion, response)
        });
        // Holding still lets the clock run, as waiting does.
        let clock = if me.control { self.clock_cost(held) } else { 0 };
        Candidate {
            plan: Plan {
                action: Action::Wait,
                expected: scores.expected,
                ..Plan::default()
            },
            kind: kind as u8,
            score: scores.corrected - clock,
            known_score: scores.expected - clock,
            ..Candidate::default()
        }
    }

    /// `candidate`, whose buttons are a motion, weighed as its level's hands make it: what it
    /// comes to as often as they get the motion right, and what `slip` comes to otherwise,
    /// both as learned and as known beforehand. What `slip` scores is kept with it, for a
    /// string that begins with the same motion.
    pub(super) fn counting_slips(&self, candidate: Candidate, slip: &Candidate) -> Candidate {
        Candidate {
            score: self.as_hands_make_it(candidate.score, slip.score),
            known_score: self.as_hands_make_it(candidate.known_score, slip.known_score),
            slip_score: slip.score,
            slip_known_score: slip.known_score,
            ..candidate
        }
    }

    /// `string`, a candidate whose first move is the motion of `alone`, weighed as its level's
    /// hands make it: the slip of the motion is what it was for `alone`.
    pub(super) fn counting_slips_of_string(&self, string: Candidate, alone: &Candidate) -> Candidate {
        let slip = Candidate {
            score: alone.slip_score,
            known_score: alone.slip_known_score,
            ..*alone
        };
        self.counting_slips(string, &slip)
    }

    /// What scores `right` when the hands get a motion right and `slipped` when they don't
    /// comes to with the level's hands.
    fn as_hands_make_it(&self, right: i32, slipped: i32) -> i32 {
        let percent = self.difficulty.recipe_success_percent as i64;
        let weighed = right as i64 * percent + slipped as i64 * (WHOLE_PERCENT - percent);
        (weighed / WHOLE_PERCENT) as i32
    }

    /// What the decision's motion `meant` comes to when the hands get it wrong, as it is set
    /// about then. Nothing, for a plan that is no move.
    #[cfg(test)]
    pub(crate) fn slip_decided(&self, meant: &Plan) -> Slip {
        self.slip_decided_against(&self.opposition(), meant, &Weighed::default())
    }

    /// The same, against `opposition`, the decision's, taking what the decision has `weighed`
    /// already from there.
    pub(super) fn slip_decided_against(&self, opposition: &Opposition, meant: &Plan, weighed: &Weighed) -> Slip {
        let Some(slip) = self.slip_among(opposition, meant, weighed) else {
            return Slip::default();
        };
        let holds_nothing =
            match meant.action {
                Action::Move(index) => self.mine.moves().get(index as usize).is_some_and(|profile| {
                    self.slip_hold_finishes_a_resting_command(index, profile, meant.preparation)
                }),
                _ => false,
            };
        Slip {
            plan: slip.plan,
            start: slip.start,
            holds_nothing,
        }
    }
}
