//! A move with the moves that follow it, said beforehand, as one candidate of a decision.
//!
//! Someone who knows a character presses a string: a move and, without waiting to see what
//! it did, the move that follows it. Whether the first one hit is known too late to choose
//! by ([`OwnEvents`](crate::OwnEvents)), so a follow-up that is to come out in time is
//! chosen with the plan, and its buttons go in on a tick set then: just after the first
//! move can first touch, as its catalog says, earlier by as long as the follow-up's own
//! buttons take. They go in whether the first move hit, was guarded or missed, and the
//! character's own commands and triggers say what comes of them.
//!
//! So a string is weighed as what it is, against the same things the opponent may begin as
//! any candidate. Where the first move hits, what follows it lands as far as it reaches,
//! and takes what it takes. Where the first is guarded, what follows is guarded too: it
//! takes what a guard lets through, and leaves its player open for as long as it does,
//! which is paid in the first move's place. Where the first touches nothing, a follow-up
//! whose triggers ask for a contact doesn't come out and costs nothing, and one that needs
//! none comes out into the air and leaves its player open for all of it. Its power is paid
//! as often as it comes out.
//!
//! The best few attacks of a decision are weighed this way, each with the most promising
//! move that can follow it, then the most promising after that one, for as many as the
//! level cancels. Of the strings that begin so, the one worth most is kept, a shorter one
//! before a longer one worth the same; and it stands in its first move's place as the
//! candidate when it is worth more than that move alone.
//!
//! One button press is planned for each move that follows, on the tick after the move
//! before can first touch. A move that touches later than it first could has its follow-up
//! pressed too early, and nothing comes of it: someone who mashes the button would get it,
//! and nothing here mashes.
//!
//! A follow-up whose triggers ask for a contact is pressed after a miss too, and then its
//! buttons make whatever else the state of the move before lets through without one, as a
//! plain attack of one of its buttons. That is known from the catalog beforehand: while what
//! they would make rests, or will once the string's moves before the follow-up have started,
//! its first among them, the follow-up isn't planned, since a miss would start it once too
//! often. So a miss doesn't make the string's own first move again.
//!
//! No move is twice in a string and at most one of them fires, so that a string never starts
//! an attack more often than the rest rule allows: each of its moves is one that doesn't
//! rest now, and is started once.

use mugen_characters::MoveProfile;
use mugen_expressions::MoveType;

use super::standpoint::{power_left, way_from, LookedFor, Standpoint};
use super::{Candidate, Opposition, Outcome, Planner, Prospect, Response, Scores, Shortlist, POWER_PER_POINT, SURE};
use crate::recent_starts::{pressed_at_the_end_of, AttackStart, LaidButtons, MotionDirections};
use crate::{Action, FollowUp, FollowUps, Plan, Preparation, MOST_FOLLOW_UPS};

/// How many of a decision's best attacks are weighed again with what would follow them. Each
/// costs a look through the character's moves for every move of its string.
const STRINGS_WEIGHED: usize = 3;
/// How many ticks after the tick a move can first touch on the last button of what follows
/// it goes in. A hit holds both players for some ticks, and buttons pressed while it does
/// are kept until it is over; pressed on the tick of the hit itself, before anything
/// touched, they come to nothing. One tick later is the first tick that works.
const PRESS_AFTER_REACHING: i32 = 1;

/// A string as far as it is weighed: what it has spent of the bar, how many moves it pressed as cancels,
/// the states of its moves, what starting each of them counts as, whether one of them fires,
/// and what the hands hold for it up to the last press of its last move.
#[derive(Clone, Copy)]
pub(super) struct StringSoFar<'a> {
    pub(super) power_spent: i32,
    pub(super) made: u8,
    pub(super) states: &'a [i32],
    pub(super) started: &'a [AttackStart],
    pub(super) fired: bool,
    pub(super) laid: &'a LaidButtons,
}

/// Where a string's follow-up that needs a contact would be pressed after a miss: in the state
/// of `before`'s move on its tick `at`, with `power` left, once the string's moves before it
/// have started as `started` says, and whether anything rests then
/// ([`Rested::is_anything_once_started`](crate::Rested::is_anything_once_started)).
#[derive(Clone, Copy)]
pub(super) struct MissedFollowUp<'a> {
    pub(super) before: &'a MoveProfile,
    pub(super) at: i32,
    pub(super) power: i32,
    pub(super) started: &'a [AttackStart],
    pub(super) anything_rests: bool,
}

/// One move of a string after its first, as it is weighed.
#[derive(Clone, Copy)]
pub(super) struct Cancel {
    pub(super) prospect: Prospect,
    /// Its triggers ask that the move before it touched: after a miss nothing comes out.
    needs_contact: bool,
    /// The tick of the state of the move before it on which its buttons begin.
    begins_at: u8,
    /// What it is expected to cost when guarded, in thousandths of the player's life.
    punished: i32,
    /// What the hands hold from the decision's tick up to its last press, the moves of the
    /// string before it among that: what a move that follows it is laid after.
    laid: LaidButtons,
}

impl Planner<'_> {
    /// Weighs the best attacks among `candidates`, which are sorted best first, again as
    /// strings, and puts a string in the place of its first move where it is worth more.
    /// Says how many strings were weighed. `shortlist` holds the moves the candidates were
    /// made from.
    pub(super) fn add_strings(
        &self,
        opposition: &Opposition,
        shortlist: &Shortlist,
        candidates: &mut [Candidate],
    ) -> usize {
        if self.cancels_left() == 0 {
            return 0;
        }
        let (mut looked_at, mut weighed) = (0, 0);
        for candidate in candidates.iter_mut() {
            if looked_at == STRINGS_WEIGHED {
                break;
            }
            // A string starts with an attack made from where its player is, or from a
            // jump: not with what already follows a move, nor with a change of mode.
            let starts_one = candidate.start.is_some()
                && matches!(
                    candidate.plan.preparation,
                    Preparation::None | Preparation::Crouch | Preparation::JumpIn
                );
            let Action::Move(index) = candidate.plan.action else {
                continue;
            };
            let first = shortlist
                .most_promising_first()
                .find(|prospect| prospect.index == index && prospect.start.is_some());
            let (Some(first), true) = (first, starts_one) else {
                continue;
            };
            looked_at += 1;
            if let Some(string) = self.string_after(opposition, first, candidate) {
                // A string whose first move is a motion slips as that move does.
                let string = if string.complex {
                    self.counting_slips_of_string(string, candidate)
                } else {
                    string
                };
                weighed += 1;
                if string.score > candidate.score {
                    *candidate = string;
                }
            }
        }
        weighed
    }

    /// How many moves its level follows a move with: a string starts with a move made from
    /// standing free, whatever was pressed as a cancel before it.
    fn cancels_left(&self) -> usize {
        (self.difficulty.cancels as usize).min(MOST_FOLLOW_UPS)
    }

    /// `first`, whose candidate by itself is `alone`, with the moves that would follow it,
    /// as a candidate: as long a string as is worth most. `None` when nothing follows it.
    fn string_after(&self, opposition: &Opposition, first: &Prospect, alone: &Candidate) -> Option<Candidate> {
        let moves = self.mine.moves();
        let mut cancels: [Option<Cancel>; MOST_FOLLOW_UPS] = [None; MOST_FOLLOW_UPS];
        let mut count = 0;
        // The states of the moves of the string so far, its first among them.
        let first_profile = moves.get(first.index as usize)?;
        let mut states = [first_profile.state; MOST_FOLLOW_UPS + 1];
        // What its moves so far start, its first among them: once each, before what follows.
        let mut started = [first.start?; MOST_FOLLOW_UPS + 1];
        let mut started_count = 1;
        let (mut before, mut power_spent, mut fired) = (*first, first.power_cost, first.fired);
        let mut laid = self.laid_to_the_press(first_profile, first.preparation);
        while count < self.cancels_left() {
            let profile = moves.get(before.index as usize)?;
            let made = count as u8;
            let string = StringSoFar {
                power_spent,
                made,
                states: &states,
                started: &started[..started_count],
                fired,
                laid: &laid,
            };
            let Some(cancel) = self.best_follow_up(opposition, profile, &before, &string) else {
                break;
            };
            before = cancel.prospect;
            if let Some(start) = before.start {
                started[started_count] = start;
                started_count += 1;
            }
            laid = cancel.laid;
            power_spent = power_spent.saturating_add(before.power_cost);
            fired |= before.fired;
            states[count + 1] = moves.get(before.index as usize)?.state;
            cancels[count] = Some(cancel);
            count += 1;
        }
        let kind = alone.kind as usize;
        let (fixed, _) = self.fixed_of(first);
        let punished = self.punished_when_guarded(opposition, first);
        // A string begun with a jump-in lands as the jump-in alone does, priced as it was: what
        // the valuation counts of those starts is left out while it is weighed.
        let landing_span = if self.difficulty.weighs_landings {
            self.jump_in_span(first)
        } else {
            None
        };
        let priced_apart = Prospect {
            landing_priced_apart: landing_span,
            ..*first
        };
        let landing_points = alone.exposure.map_or(0, |exposure| exposure.points());
        // As long a string as is worth most: a move that follows well may be followed badly.
        let weighed = (1..=count).map(|length| {
            let string = &cancels[..length];
            let scores = self.weigh(kind, fixed, first.mine.lands_in, |response| {
                self.string_against(opposition, &priced_apart, punished, string, response)
            });
            let scores = Scores {
                expected: scores.expected - landing_points,
                corrected: scores.corrected - landing_points,
            };
            (length, scores)
        });
        let (length, scores) = weighed.max_by_key(|(length, scores)| (scores.corrected, std::cmp::Reverse(*length)))?;
        let mut string = FollowUps::default();
        for cancel in cancels[..length].iter().flatten() {
            string.push(FollowUp {
                index: cancel.prospect.index,
                begins_at: cancel.begins_at,
                is_a_motion: cancel.prospect.complex,
            });
        }
        Some(Candidate {
            plan: Plan {
                string,
                expected: scores.expected,
                ..alone.plan
            },
            score: scores.corrected,
            known_score: scores.expected,
            ..*alone
        })
    }

    /// The most promising move that can follow `before`, the move of `profile`, in `string`.
    /// It is looked for as the player would stand just after `before` could first touch: in
    /// its state, without control, having touched.
    pub(super) fn best_follow_up(
        &self,
        opposition: &Opposition,
        profile: &MoveProfile,
        before: &Prospect,
        string: &StringSoFar,
    ) -> Option<Cancel> {
        let StringSoFar {
            power_spent,
            made,
            states,
            started,
            fired,
            laid,
        } = *string;
        let reaches_at = before.startup + PRESS_AFTER_REACHING;
        let lasts = before.startup + before.after_startup;
        let mut after = *self.situation;
        after.me.body.state = profile.state;
        after.me.body.state_type = profile.stance.state_type();
        after.me.body.move_type = MoveType::Attack;
        after.me.control = false;
        after.me.move_contact = true;
        after.me.power = power_left(after.me.power, power_spent);
        let follows = |way: &mugen_characters::MoveWay| {
            (way.allowed_count > 0 || way.after_contact) && self.mine.way_allows_state(way, profile.state)
        };
        // Whether anything rests once the string so far has started, asked once for all the
        // moves looked at.
        let anything_rests = self.rested.is_anything_once_started(started);
        let mut best: Option<(i32, Cancel)> = None;
        for (index, next) in self.mine.moves().iter().enumerate() {
            // Most moves follow nothing, and are told so by their ways alone.
            if states.contains(&next.state) || !self.mine.ways_of(next).iter().any(follows) {
                continue;
            }
            // Its buttons are in just after the move before can touch, or as late as its
            // triggers ask, while that move lasts.
            after.me.body.state_time = (lasts - 1).max(0) as u16;
            let then = Planner {
                situation: &after,
                cancels_made: made,
                ..*self
            };
            let Some((way, Preparation::Cancel)) = then.way_from_here(next) else {
                continue;
            };
            let (needs_contact, at) = (way.after_contact, reaches_at.max(way.least_time));
            if at >= lasts {
                continue;
            }
            // Its buttons go in whatever the move before did, and its contact is known to
            // nobody beforehand: what they make after a miss, while that rests, is a start
            // over the rule. So it doesn't follow. They are looked at as late as the move
            // before lasts, since they go in a little after the tick planned, as its player's
            // own state is seen, and what that state lets through only grows with its time.
            // What rests then counts the string's own starts before it.
            let latest = lasts - 1;
            let missed = MissedFollowUp {
                before: profile,
                at: latest,
                power: after.me.power,
                started,
                anything_rests,
            };
            if needs_contact && self.missed_follow_up_rests(&missed, index as u16, next) {
                continue;
            }
            after.me.body.state_time = at as u16;
            let then = Planner {
                situation: &after,
                cancels_made: made,
                ..*self
            };
            let follows_it = |prospect: &Prospect| {
                prospect.preparation == Preparation::Cancel && prospect.start.is_some() && !(fired && prospect.fired)
            };
            let Some(prospect) = then.prospect(index as u16, next).filter(follows_it) else {
                continue;
            };
            let promise = then.promise(&prospect);
            if best.as_ref().is_none_or(|(kept, _)| promise > *kept) {
                let press_ticks = (next.ticks_to_enter as i32 - 1).max(0);
                let begins_at = (at - press_ticks).clamp(0, u8::MAX as i32) as u8;
                // Its buttons, laid where the plan puts them after the string before it, make
                // no resting move's commands true, as far as can be told.
                let mut its_laid = *laid;
                if self.follow_up_finishes_a_resting_command(&mut its_laid, index as u16, next, begins_at) {
                    continue;
                }
                // Nor do its presses leave a marker a resting move reads where it can be entered.
                let pressed: u32 = self
                    .mine
                    .frames_of(next)
                    .iter()
                    .map(|frame| frame.ticks.max(1) as u32)
                    .sum();
                let from = its_laid.ticks().saturating_sub(pressed);
                if self.follow_up_press_marker_refuses(&its_laid, from, index as u16, next, profile, begins_at) {
                    continue;
                }
                let cancel = Cancel {
                    prospect,
                    needs_contact,
                    begins_at,
                    punished: 0,
                    laid: its_laid,
                };
                best = Some((promise, cancel));
            }
        }
        let (_, cancel) = best?;
        Some(Cancel {
            punished: self.punished_when_guarded(opposition, &cancel.prospect),
            ..cancel
        })
    }

    /// Whether the buttons of `next`, the move at `index`, pressed after `missed`'s move as it
    /// says, make an attack that rests when that move touched nothing: another move of the
    /// catalog that follows that state without a contact and is pressed by the same buttons,
    /// by some of them, or by a motion they hold. It rests when it rests now, and when it will
    /// once the string's moves before it have started, each once: a follow-up whose miss makes
    /// the string's own first move again starts that move once more than the string did.
    pub(super) fn missed_follow_up_rests(&self, missed: &MissedFollowUp, index: u16, next: &MoveProfile) -> bool {
        let MissedFollowUp {
            before,
            at,
            power,
            started,
            anything_rests,
        } = *missed;
        if !anything_rests {
            return false;
        }
        let frames = self.mine.frames_of(next);
        let pressed = pressed_at_the_end_of(frames);
        if pressed.is_empty() {
            return false;
        }
        let touched_nothing = Standpoint {
            power,
            state: before.state,
            state_time: at,
            state_type: before.stance.state_type(),
            control: false,
            move_contact: false,
            body_distance: None,
        };
        self.mine.moves().iter().enumerate().any(|(other, fallback)| {
            let its_frames = self.mine.frames_of(fallback);
            let its_press = pressed_at_the_end_of(its_frames);
            if other == index as usize || its_press.is_empty() || !pressed.contains_all(its_press) {
                return false;
            }
            if fallback.frame_count > 1 && !MotionDirections::of(its_frames, its_press).made_by(frames) {
                return false;
            }
            let start = AttackStart::of_catalog(Action::Move(other as u16), self.mine);
            let rests = self.rested_moves.holds(other as u16)
                || start.is_some_and(|start| self.rested.holds_once_started(start, started));
            rests
                && matches!(
                    way_from(
                        self.mine,
                        fallback,
                        &touched_nothing,
                        self.verdicts,
                        LookedFor::WhatComesOut,
                        false,
                        true
                    ),
                    Some((_, Preparation::Cancel))
                )
        })
    }

    /// What `first` followed by `string` comes to against `response`: what `first` comes to
    /// by itself, `punished` being what it costs when guarded, and what each move after it
    /// adds where it comes out.
    fn string_against(
        &self,
        opposition: &Opposition,
        first: &Prospect,
        punished: i32,
        string: &[Option<Cancel>],
        response: Response,
    ) -> Outcome {
        let part = |value: i32, chance: i32| value * chance / SURE;
        let mut outcome = self.move_against(opposition, first, punished, response);
        // How often the move before hit, and how often it was guarded.
        let (mut hit, guarded) = (outcome.hit, outcome.guarded);
        let mut punished_before = punished;
        for cancel in string.iter().flatten() {
            let follow = &cancel.prospect;
            let comes_out = if cancel.needs_contact { hit + guarded } else { SURE };
            // After a hit it lands as far as it reaches; into a guard it is guarded.
            let lands = part(hit, follow.reaches);
            outcome.dealt += part(follow.damage, lands) + part(follow.guard_damage, guarded);
            // Whoever guarded hits back after the last move guarded, not after one that was
            // followed.
            outcome.taken += part(cancel.punished - punished_before, guarded);
            let touches_nothing = (comes_out - lands - guarded).max(0);
            outcome.open += part(follow.startup, comes_out) + part(follow.after_startup, touches_nothing);
            outcome.extra -= part(follow.power_cost / POWER_PER_POINT + follow.uncertainty, comes_out);
            hit = lands;
            punished_before = cancel.punished;
        }
        outcome
    }
}
