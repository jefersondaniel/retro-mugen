//! A jump-in reckoned from what its rehearsal measured.
//!
//! The rehearsal pressed each air move a plain forward jump can make at a few ticks of that jump,
//! and kept, tick by tick while the attack could hit, its boxes from where its player took off
//! ([`JumpInFacts`]). Here those boxes are laid from where the computer stands, facing as it faces,
//! against the opponent's body as the situation shows it (its observed area: near edge, far edge,
//! top and bottom), the opponent taken to stay where the situation puts it from the decision to
//! each tick tested: an approximation, named as one.
//!
//! An option meets the body when its boxes overlap it on two ticks or more, or on one with
//! [`REACH_MARGIN`] to spare across and up and down. The box around a tick's boxes only rules a
//! tick out quickly; whether they meet is the boxes' own. Ticks on which the attack couldn't hit
//! weren't kept, so a gap in the timeline is never taken for an active tick.
//!
//! What isn't measured falls back on the reckoning from the jump's arc: a move not rehearsed, a jump-in
//! whose options are all incomplete or left the room's bounds, a player not standing free on the
//! ground facing the opponent, an opponent in the air, or a jump that wouldn't leave the ground as
//! a rehearsed one did (the moves are rehearsed from standing ready, from a walk
//! forward and from just out of a run; a jump-in set about from any of these reads that launch's
//! measurements, and one set about from anything else, a crouch, a guard, a landing, a walk back,
//! falls back).
//!
//! Someone lying on the floor is reckoned as the rest of the planner reckons them: until the tick
//! they are taken to be up again, only a move that says it hits there meets them; from that tick
//! on they are taken to stand where they lie, in the body their rehearsal kept them standing ready
//! in, or as their size has it. A measured option that doesn't meet the body doesn't reach; when
//! none meets, the move doesn't reach: the reckoning from the arc isn't brought back.

use mugen_characters::jump_in_facts::{
    launch_kind, ActiveTick, JumpInFacts, JumpInMove, KeptBox, Launch, OptionStatus, PressOption,
    LAUNCH_SPEED_TOLERANCE,
};
use mugen_characters::{AttackProfile, MoveCatalog};
use mugen_expressions::StateType;

use super::{Planner, Reach, REACH_MARGIN, SURE};
use crate::situation::Threat;
use crate::Situation;

/// Why the measured reckoning doesn't apply to a jump-in, and the reckoning from the jump's arc
/// stands for it.
pub(crate) mod fallback {
    /// The move wasn't rehearsed as a jump-in.
    pub const NOT_REHEARSED: u8 = 1;
    /// None of the options looked at was measured whole.
    pub const NOTHING_COMPLETE: u8 = 2;
    /// Its player isn't standing free on the ground outside any mode.
    pub const NOT_STANDING_FREE: u8 = 3;
    /// No option at the press tick asked.
    pub const NO_OPTION_THERE: u8 = 4;
    /// It doesn't face an opponent it sees.
    pub const NOT_FACING_A_SEEN_OPPONENT: u8 = 5;
    /// The opponent is in the air.
    pub const OPPONENT_IN_THE_AIR: u8 = 6;
    /// The jump it would take off on isn't the one rehearsed: another state, or another speed.
    pub const ANOTHER_TAKE_OFF: u8 = 7;
    /// Its catalog holds no jump-in facts at all: no jump-in rehearsal reached it.
    pub const NO_FACTS: u8 = 8;
}

/// How many boxes of the opponent's standing body are kept to test against: more are left out.
pub(crate) const MOST_BODY_BOXES: usize = 8;
/// How many meeting ticks make an option meet without the margin.
const LEAST_MEETING_TICKS: i32 = 2;

/// A measured option that meets the body, with its timeline on the press clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Meeting {
    pub asked: i16,
    pub pressed: i16,
    pub take_off: i16,
    pub came_out: i16,
    pub first_active: i16,
    pub last_active: i16,
    pub meet: i16,
    pub meeting_ticks: i16,
    pub touchdown: i16,
    pub control: i16,
    pub forward_at_meet: i16,
    pub landed_forward: i16,
}

/// Where a body is, counted as a jump's boxes are: forward of where the computer stands, toward the
/// opponent, and up negative.
pub(crate) type Body = KeptBox;

/// How a tick's boxes meet `body`: not at all, or overlapping by so much across and so much up and
/// down at the most.
fn overlap(boxes: &[KeptBox], body: &Body) -> Option<(i32, i32)> {
    let mut best: Option<(i32, i32)> = None;
    for found in boxes {
        let across = found.front.min(body.front) as i32 - found.back.max(body.back) as i32;
        let up = found.bottom.min(body.bottom) as i32 - found.top.max(body.top) as i32;
        if across < 0 || up < 0 {
            continue;
        }
        if best.is_none_or(|(a, u)| across.min(up) > a.min(u)) {
            best = Some((across, up));
        }
    }
    best
}

/// When the kept ticks `ticks` (with `boxes_of` giving each one's boxes) meet `body`: the first
/// meeting tick and how many met, when they meet on [`LEAST_MEETING_TICKS`] or more, or on one with
/// [`REACH_MARGIN`] to spare both ways. The tests' own reading of one body seen standing.
#[cfg(test)]
pub(crate) fn meets<'a>(
    ticks: &'a [ActiveTick],
    boxes_of: impl Fn(&'a ActiveTick) -> &'a [KeptBox],
    body: &Body,
) -> Option<(i16, i16)> {
    let target = Target {
        seen: *body,
        down: None,
    };
    meets_target(ticks, boxes_of, &target, 0).map(|met| (met.first, met.count))
}

/// How a timeline meets a target: its first and last meeting ticks and how many met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Met {
    pub first: i16,
    pub last: i16,
    pub count: i16,
}

/// A body of a few boxes, met where any of them is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Bodies {
    boxes: [KeptBox; MOST_BODY_BOXES],
    count: u8,
}

impl Bodies {
    /// Its boxes.
    pub(crate) fn boxes(&self) -> &[KeptBox] {
        &self.boxes[..self.count as usize]
    }
}

/// The body someone stands ready in, as their own rehearsal kept it.
pub(crate) type StandingBody = Bodies;

/// A body of one box.
pub(crate) fn one_body(body: Body) -> Bodies {
    let mut boxes = [KeptBox::default(); MOST_BODY_BOXES];
    boxes[0] = body;
    Bodies { boxes, count: 1 }
}

/// The body `catalog`'s character stands ready in, as its jump-in rehearsal kept it: up to
/// [`MOST_BODY_BOXES`] of its boxes. `None` where it kept none.
pub(crate) fn standing_body(catalog: &MoveCatalog) -> Option<StandingBody> {
    let profile = catalog.jump_ins().stand.as_ref()?;
    if profile.boxes.is_empty() {
        return None;
    }
    let mut boxes = [KeptBox::default(); MOST_BODY_BOXES];
    let count = profile.boxes.len().min(MOST_BODY_BOXES);
    boxes[..count].copy_from_slice(&profile.boxes[..count]);
    Some(Bodies {
        boxes,
        count: count as u8,
    })
}

/// Someone lying on the floor, as the planner reckons them: down for
/// `up_in` ticks from the decision, where only a move that `hits_lying` meets them, and from then on
/// up again, standing where they lie in the body `standing`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Down {
    pub up_in: i32,
    pub hits_lying: bool,
    pub standing: Bodies,
}

/// The body a jump-in is reckoned against: as seen, or tick by tick for someone lying down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Target {
    pub seen: Body,
    pub down: Option<Down>,
}

impl Target {
    /// The body to meet on press-clock `tick` of a jump that leaves the ground `take_off` ticks after
    /// the decision: `None` where nothing can be met then.
    fn body_on(&self, tick: i16, take_off: i16) -> Option<Bodies> {
        match self.down {
            None => Some(one_body(self.seen)),
            Some(down) if take_off as i32 + tick as i32 >= down.up_in => Some(down.standing),
            Some(down) => down.hits_lying.then_some(one_body(self.seen)),
        }
    }
}

/// [`meets`] against `target`, for a jump that leaves the ground `take_off`
/// ticks after the decision.
pub(crate) fn meets_target<'a>(
    ticks: &'a [ActiveTick],
    boxes_of: impl Fn(&'a ActiveTick) -> &'a [KeptBox],
    target: &Target,
    take_off: i16,
) -> Option<Met> {
    let mut first: Option<i16> = None;
    let mut last = 0;
    let mut count = 0;
    let mut with_margin = false;
    for tick in ticks {
        let Some(bodies) = target.body_on(tick.tick, take_off) else {
            continue;
        };
        let boxes = boxes_of(tick);
        // The box around them rules a tick out at once; a body of several boxes is met where any is.
        let hull = boxes.iter().copied().reduce(KeptBox::around);
        let best = bodies
            .boxes()
            .iter()
            .filter(|body| hull.is_some_and(|hull| overlap(&[hull], body).is_some()))
            .filter_map(|body| overlap(boxes, body))
            .max_by_key(|(across, up)| (*across).min(*up));
        if let Some((across, up)) = best {
            first.get_or_insert(tick.tick);
            last = tick.tick;
            count += 1;
            with_margin |= across >= REACH_MARGIN && up >= REACH_MARGIN;
        }
    }
    let met = count >= LEAST_MEETING_TICKS || with_margin;
    first.filter(|_| met).map(|first| Met {
        first,
        last,
        count: count as i16,
    })
}

/// The opponent's standing body laid where `situation` shows its axis, facing the computer: the
/// body it was rehearsed standing ready in (`stand`); where it has none, as its size has it (as
/// wide as its front on either side, as tall as it stands).
fn standing_where_seen(situation: &Situation, stand: Option<&StandingBody>) -> Bodies {
    let clamp = |value: i32| value.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    if let Some(stand) = stand {
        let mut laid = [KeptBox::default(); MOST_BODY_BOXES];
        for (place, found) in stand.boxes().iter().enumerate() {
            laid[place] = KeptBox {
                back: clamp(situation.gap - found.front as i32),
                front: clamp(situation.gap - found.back as i32),
                top: found.top,
                bottom: found.bottom,
            };
        }
        return Bodies {
            boxes: laid,
            count: stand.count,
        };
    }
    one_body(Body {
        back: clamp(situation.gap - situation.their_front),
        front: clamp(situation.gap + situation.their_front),
        top: clamp(-situation.their_body_height),
        bottom: 0,
    })
}

/// What a jump-in with `attack` is reckoned against from `situation`, the opponent standing
/// ready in `stand` once up.
pub(crate) fn target_of(situation: &Situation, attack: Option<&AttackProfile>, stand: Option<&StandingBody>) -> Target {
    let down = match situation.threat {
        Threat::Down { ticks } => Some(Down {
            up_in: ticks,
            hits_lying: attack.is_some_and(|attack| attack.hits.lying_down),
            standing: standing_where_seen(situation, stand),
        }),
        _ => None,
    };
    Target {
        seen: body_as_seen(situation),
        down,
    }
}

/// The opponent's body as `situation` shows it.
pub(crate) fn body_as_seen(situation: &Situation) -> Body {
    let clamp = |value: i32| value.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    Body {
        back: clamp(situation.gap - situation.their_near_edge),
        front: clamp(situation.gap + situation.their_far_edge),
        top: clamp(-situation.their_top_up),
        bottom: clamp(-situation.their_bottom_up),
    }
}

/// What the measurement of one jump-in says from here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Measured {
    /// Nothing measured applies: the reckoning from the jump's arc and its press stand. Why: one
    /// of [`fallback`].
    Fallback(u8),
    /// Measured, and no option offered meets the body: the move doesn't reach.
    Misses,
    /// The first option offered (or the one at the press tick asked) that meets it.
    Meets(Meeting),
}

/// The options of `kept` offered: complete ones; with `only_the_usual_press`, only the usual
/// press: the first, made where the hands press when nothing times them.
pub(crate) fn offered(kept: &JumpInMove, only_the_usual_press: bool) -> impl Iterator<Item = &PressOption> + '_ {
    let usual = kept.options.first().map(|option| option.asked);
    kept.options
        .iter()
        .filter(|option| option.status == OptionStatus::Complete)
        .filter(move |option| !only_the_usual_press || Some(option.asked) == usual)
}

#[cfg(test)]
/// The measured reckoning of `kept` against `body`, at the press tick `wanted` (0: the first that
/// meets), with only the usual press when `only_the_usual_press`.
pub(crate) fn reckon(kept: &JumpInMove, only_the_usual_press: bool, wanted: i16, body: &Body) -> Measured {
    reckon_target(
        kept,
        only_the_usual_press,
        wanted,
        &Target {
            seen: *body,
            down: None,
        },
    )
}

/// [`reckon`] against `target`.
pub(crate) fn reckon_target(kept: &JumpInMove, only_the_usual_press: bool, wanted: i16, target: &Target) -> Measured {
    let considered = || {
        kept.options
            .iter()
            .take(if only_the_usual_press { 1 } else { usize::MAX })
    };
    let any_complete = considered().any(|option| option.status == OptionStatus::Complete);
    let measured_miss =
        considered().all(|option| matches!(option.status, OptionStatus::DidNotComeOut | OptionStatus::NeverHits));
    if !any_complete && !measured_miss {
        return Measured::Fallback(fallback::NOTHING_COMPLETE);
    }
    // A press tick asked of a move that has no option there (the slip of another move's motion,
    // pressed on that move's tick) isn't measured: the reckoning from the arc stands for it.
    if wanted != 0 && !offered(kept, only_the_usual_press).any(|option| option.asked == wanted) {
        return Measured::Fallback(fallback::NO_OPTION_THERE);
    }
    for option in offered(kept, only_the_usual_press) {
        if wanted != 0 && option.asked != wanted {
            continue;
        }
        let ticks = kept.ticks_of(option);
        let Some(Met { first: meet, count, .. }) =
            meets_target(ticks, |tick| kept.boxes_of(tick), target, kept.take_off)
        else {
            continue;
        };
        let forward_at_meet = ticks
            .iter()
            .find(|tick| tick.tick == meet)
            .map_or(0, |tick| tick.forward);
        return Measured::Meets(Meeting {
            asked: option.asked,
            pressed: option.pressed,
            take_off: kept.take_off,
            came_out: option.came_out,
            first_active: option.first_active,
            last_active: option.last_active,
            meet,
            meeting_ticks: count,
            touchdown: option.touchdown,
            control: option.control,
            forward_at_meet,
            landed_forward: option.landed_forward,
        });
    }
    Measured::Misses
}

impl Planner<'_> {
    /// The measured reckoning of the jump-in at `index`: `None` where it doesn't apply and the
    /// reckoning from the jump's arc stands; `Some(None)` where it doesn't reach; else how it
    /// reaches, and its timeline in `meeting`. Only the press the hands make on the way down is
    /// reckoned, against the body as seen.
    pub(super) fn measured_jump_in(
        &self,
        index: u16,
        attack: &AttackProfile,
        meeting: &mut Option<Meeting>,
    ) -> Option<Option<Reach>> {
        *meeting = None;
        let facts = self.mine.jump_ins();
        let measured = match kept_for(self.situation, facts, index) {
            Err(why) => Measured::Fallback(why),
            Ok(kept) => {
                let target = target_of(self.situation, Some(attack), self.their_stand.as_ref());
                reckon_target(kept, true, 0, &target)
            }
        };
        match measured {
            Measured::Fallback(_) => None,
            Measured::Misses => Some(None),
            Measured::Meets(met) => {
                *meeting = Some(met);
                let meeting = met;
                Some(Some(Reach {
                    chance: SURE,
                    prepare_ticks: (meeting.take_off + meeting.pressed) as i32,
                    advance: (meeting.forward_at_meet as i32).min(self.situation.body_gap()),
                    late_by: 0,
                }))
            }
        }
    }
}

/// Whether the measured reckoning applies to a jump-in from `situation`: its
/// player standing free on the ground outside any mode, facing an opponent it sees and who isn't in
/// the air, and the jump it would take off on the one rehearsed ([`takes_off_as_rehearsed`]);
/// otherwise why not ([`fallback`]).
pub(crate) fn setup(situation: &Situation, facts: &JumpInFacts) -> Result<u8, u8> {
    let me = &situation.me;
    if me.body.state_type == StateType::Air || !me.control || me.mode.is_some() {
        return Err(fallback::NOT_STANDING_FREE);
    }
    if !situation.facing_opponent || !situation.opponent_seen {
        return Err(fallback::NOT_FACING_A_SEEN_OPPONENT);
    }
    if situation.they_are_in_the_air {
        return Err(fallback::OPPONENT_IN_THE_AIR);
    }
    match take_off_kind(situation, facts) {
        Some((kind, _)) => Ok(kind),
        None => Err(fallback::ANOTHER_TAKE_OFF),
    }
}

/// The move at `index` as rehearsed from the launch a jump-in set
/// about from `situation` would take off on; otherwise why the measured reckoning doesn't apply,
/// in the order it asks: no facts at all, the move not rehearsed, then [`setup`]'s reasons.
pub(crate) fn kept_for<'f>(situation: &Situation, facts: &'f JumpInFacts, index: u16) -> Result<&'f JumpInMove, u8> {
    if !facts.rehearsed {
        return Err(fallback::NO_FACTS);
    }
    if facts.of_move(index).is_none() {
        return Err(fallback::NOT_REHEARSED);
    }
    let kind = setup(situation, facts)?;
    facts.of_move_from(kind, index).ok_or(fallback::NOT_REHEARSED)
}

/// The rehearsed take-off a jump asked for from where
/// `situation` shows its player would be, and the launch kind whose measurements it reads
/// ([`launch_kind`]): a launch is the one when its player stands (by state type) in the state the
/// launch was asked from, at its speed within [`LAUNCH_SPEED_TOLERANCE`]: standing ready about
/// still; walking forward at the walk's pace; just out of a run, still sliding at its pace, for a
/// character that has one. A walk forward slower than its pace (beginning or ending) reads the
/// standing measurements where its jump was measured to leave the ground as the standing one does.
/// Anything else (walking back, a crouch, a guard, a landing, another state or speed) isn't
/// rehearsed.
fn take_off_kind(situation: &Situation, facts: &JumpInFacts) -> Option<(u8, Launch)> {
    let body = &situation.me.body;
    if body.state_type != StateType::Standing {
        return None;
    }
    let speed = own_speed(situation) as i32;
    let tolerance = LAUNCH_SPEED_TOLERANCE as i32;
    let from =
        |launch: &Launch| body.state == launch.from_state && (speed - launch.from_speed as i32).abs() <= tolerance;
    if let Some(stand) = facts.stand_launch.filter(|stand| from(stand)) {
        return Some((launch_kind::STANDING, stand));
    }
    if let Some(launched) = facts
        .launched
        .iter()
        .find(|launched| !launched.moves.is_empty() && from(&launched.launch))
    {
        return Some((launched.kind, launched.launch));
    }
    facts
        .walk_launch
        .filter(|walk| {
            facts.walk_matches
                && body.state == walk.from_state
                && speed >= -tolerance
                && speed <= walk.from_speed as i32 + tolerance
        })
        .map(|walk| (launch_kind::STANDING, walk))
}

/// The player's own speed forward, as it faces, in sixteenths of a unit a tick.
fn own_speed(situation: &Situation) -> i16 {
    let body = &situation.me.body;
    if body.facing_left {
        body.motion.x.saturating_neg()
    } else {
        body.motion.x
    }
}
