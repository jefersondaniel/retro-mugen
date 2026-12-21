//! Where a move's buttons are pressed from, and the test that says whether a move can be made
//! from there: the one test a decision makes of every candidate, and that whatever else asks
//! what its player could set about makes too.

use mugen_characters::{way_kinds, DistanceSpan, MoveCatalog, MoveProfile, MoveWay, PressedFrom, WayQuestion};
use mugen_expressions::StateType;

use super::{CROUCH_TICKS, REACH_MARGIN};
use crate::situation::Threat;
use crate::{Difficulty, OwnSight, Preparation, Situation, WayVerdicts, MOTION_FRACTION};

/// The state a player stands free in.
const STANDING_STATE: i32 = 0;
/// What a distance between two players' axes, as a sight shows it, may be off by: each
/// player's place is shown in whole game units, its fraction dropped.
const AXES_ROUNDING: i32 = 2;
/// What a distance between bodies may be off by besides: each body's edge is kept in whole
/// game units, rounded to the nearest.
const EDGES_ROUNDING: i32 = 1;
/// The tick a decision is made on, before its hands begin.
const DECISION_TICK: i32 = 1;

/// What of its player a move's ways go by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Standpoint {
    pub power: i32,
    pub state: i32,
    pub state_time: i32,
    pub state_type: StateType,
    pub control: bool,
    pub move_contact: bool,
    /// How far apart the fronts of the two bodies are, as a way's condition on the opponent's
    /// distance counts it: `None` where that isn't known, which no way is refused for.
    pub body_distance: Option<i32>,
}

impl Standpoint {
    /// Where `me` is.
    pub fn of(me: &OwnSight) -> Self {
        Self {
            power: me.power,
            state: me.body.state,
            state_time: me.body.state_time as i32,
            state_type: me.body.state_type,
            control: me.control,
            move_contact: me.move_contact,
            body_distance: None,
        }
    }

    /// Standing free on the ground, with `power`.
    pub fn standing_free(power: i32) -> Self {
        Self {
            power,
            state: STANDING_STATE,
            state_time: 0,
            state_type: StateType::Standing,
            control: true,
            move_contact: false,
            body_distance: None,
        }
    }
}

/// What is left of `power` once a move whose state takes `taken` is entered. Only what a
/// move's triggers ask of power (each way's least) keeps it from being entered: what its state
/// takes ([`MoveProfile::power_cost`]) empties the bar at most, and the move comes out all the
/// same.
pub(crate) fn power_left(power: i32, taken: i32) -> i32 {
    (power - taken).max(0)
}

/// What a way is looked for: to press for it, or to tell what buttons pressed may make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LookedFor {
    /// A way its player may press for now, as its fight's verdict says
    /// ([`WayVerdict::may_be_pressed`](mugen_characters::WayVerdict::may_be_pressed)).
    Pressing,
    /// A way that may come out of buttons pressed now, as far as anything says
    /// ([`WayVerdict::may_come_out`](mugen_characters::WayVerdict::may_come_out)): what a
    /// slip or a resting attack is weighed by.
    WhatComesOut,
}

/// The first of `profile`'s ways that can be made from `from`, or after a preparation a level
/// that moves in when `can_move_in` plans, and that preparation; a way that follows a move only
/// when `may_cancel`. Of `profile`'s ways, only those `verdicts` admit as `looked_for` says.
pub(crate) fn way_from<'a>(
    mine: &'a MoveCatalog,
    profile: &MoveProfile,
    from: &Standpoint,
    verdicts: &WayVerdicts,
    looked_for: LookedFor,
    can_move_in: bool,
    may_cancel: bool,
) -> Option<(&'a MoveWay, Preparation)> {
    let mut found: Option<(&MoveWay, Preparation)> = None;
    for way in mine.ways_of(profile) {
        if from.power < way.least_power || !mine.way_allows_state(way, from.state) || !near_enough(way, from) {
            continue;
        }
        let admitted = match looked_for {
            LookedFor::Pressing => verdicts.may_press(mine, way),
            LookedFor::WhatComesOut => verdicts.may_come_out(mine, way),
        };
        if !admitted {
            continue;
        }
        let follows_a_move = way.allowed_count > 0 || way.after_contact;
        if follows_a_move {
            let ready = from.state_time >= way.least_time
                && (!way.after_contact || from.move_contact)
                && (way.control != Some(true) || from.control)
                && way.state_types.contains(from.state_type);
            if ready && may_cancel {
                return Some((way, Preparation::Cancel));
            }
            continue;
        }
        if !from.control || way.control == Some(false) {
            continue;
        }
        let on_the_ground = from.state_type != StateType::Air;
        let from_standing = on_the_ground && way.state_types.contains(StateType::Standing);
        let preparation = if way.state_types.contains(from.state_type) || from_standing {
            Preparation::None
        } else if on_the_ground && way.state_types.contains(StateType::Crouching) {
            Preparation::Crouch
        } else if on_the_ground && way.state_types.contains(StateType::Air) && can_move_in {
            Preparation::JumpIn
        } else {
            continue;
        };
        if found.is_none() || preparation == Preparation::None {
            found = Some((way, preparation));
        }
        if preparation == Preparation::None {
            break;
        }
    }
    found
}

/// What every way [`way_from`] finds from `from` is, as the columns of a catalog's ways tell
/// ([`mugen_characters::WayColumns`]): a move none of whose ways is all of it has no way found
/// from there, whatever is looked for. `may_cancel` is as `way_from` takes it. Each part is one
/// test `way_from` makes of every way: no more power than `from` has, a state it may be made
/// from, and of a kind it takes, one that follows a move only where it may cancel, and one that
/// follows none only with control, either made in the air from the air.
pub(crate) fn way_question(from: &Standpoint, may_cancel: bool) -> WayQuestion {
    let (follows, pressed) = if from.state_type == StateType::Air {
        (
            way_kinds::FOLLOWS_A_MOVE_IN_THE_AIR,
            way_kinds::PRESSED_WITH_CONTROL_IN_THE_AIR,
        )
    } else {
        (way_kinds::FOLLOWS_A_MOVE, way_kinds::PRESSED_WITH_CONTROL)
    };
    let mut kinds = 0;
    if may_cancel {
        kinds |= follows;
    }
    if from.control {
        kinds |= pressed;
    }
    WayQuestion {
        power: from.power,
        state: from.state,
        kinds,
    }
}

/// Whether the opponent is as near as `way` asks, from `from`, as far as that is known. One a
/// little farther still passes: a move is priced as landing less and less surely from there
/// to [`REACH_MARGIN`] beyond what its reach asks, which is what its press makes there too.
fn near_enough(way: &MoveWay, from: &Standpoint) -> bool {
    match (way.body_within(), from.body_distance) {
        (Some(within), Some(distance)) => distance <= within + REACH_MARGIN,
        _ => true,
    }
}

/// Whether a level that plans as `difficulty` says moves in.
pub(crate) fn moves_in(difficulty: &Difficulty) -> bool {
    difficulty.plan_steps >= 2
}

/// The way `profile` is made by a player standing free on the ground with `power`, as a
/// decision would find it: made from there with the power it asks, and one `verdicts` lets it
/// press for. `None` where it can't be.
pub fn way_standing_free<'a>(
    mine: &'a MoveCatalog,
    profile: &MoveProfile,
    power: i32,
    difficulty: &Difficulty,
    verdicts: &WayVerdicts,
) -> Option<&'a MoveWay> {
    let from = Standpoint::standing_free(power);
    way_from(
        mine,
        profile,
        &from,
        verdicts,
        LookedFor::Pressing,
        moves_in(difficulty),
        false,
    )
    .map(|(way, _)| way)
}

/// What its player has when the buttons of `profile` go in, set about now from `situation`
/// with `preparation`, with control: what a press's reading of the command file's entries
/// goes by ([`MoveCatalog::press_makes`]). The opponent is where the situation has it, which
/// is brought forward through the level's delay as far as it was seen moving; it may have
/// done anything else it can in those ticks and in the ticks until the buttons are in, and
/// so may the player, by walking. A distance is left unknown where what it is measured
/// between isn't told: someone who isn't on its feet, a player turned away, bodies that may
/// pass each other, a width a character's states set, a pace never measured.
pub(crate) fn pressed_from(
    situation: &Situation,
    mine: &MoveCatalog,
    profile: &MoveProfile,
    preparation: Preparation,
    difficulty: &Difficulty,
) -> PressedFrom {
    let me = &situation.me;
    let crouches = preparation == Preparation::Crouch;
    let holds_still = !crouches && me.body.state == STANDING_STATE && me.body.motion.x == 0;
    let mut from = PressedFrom {
        state_type: if crouches {
            StateType::Crouching
        } else {
            me.body.state_type
        },
        power: me.power,
        state: (holds_still && !mine.press_holds_a_direction(profile)).then_some(STANDING_STATE),
        between_bodies: None,
        between_axes: None,
    };
    let on_their_feet = situation.opponent_seen
        && !situation.they_are_in_the_air
        && !situation.they_are_being_hit
        && !matches!(situation.threat, Threat::Down { .. });
    let Some(pace) = situation
        .their_pace
        .filter(|_| on_their_feet && situation.facing_opponent)
    else {
        return from;
    };
    let crouch_ticks = if crouches {
        mine.mobility().crouch_ticks.unwrap_or(CROUCH_TICKS)
    } else {
        0
    };
    let quiet_ticks = profile.most_careful_lead_in().quiet_ticks as i32;
    let ticks = DECISION_TICK + crouch_ticks + quiet_ticks + profile.ticks_to_enter as i32;
    let unseen = difficulty.observation_delay as i32;
    let moving = (me.body.motion.x as i32).abs();
    let my_in = (me.speeds.walk_forward as i32).abs().max(moving) * ticks / MOTION_FRACTION;
    let my_out = (me.speeds.walk_back as i32).abs().max(moving) * ticks / MOTION_FRACTION;
    let nearer = pace.toward * (unseen + ticks) / MOTION_FRACTION + my_in + AXES_ROUNDING;
    let farther = pace.away * (unseen + ticks) / MOTION_FRACTION + my_out + AXES_ROUNDING;
    let axes = DistanceSpan::around(situation.gap, nearer, farther);
    if axes.least <= 0 {
        // They may be through each other by then, and facing the other way.
        return from;
    }
    from.between_axes = Some(axes);
    if let (Some(edges), Some(their_edge)) = (mine.body_edges(), situation.their_body_edge) {
        let bodies = situation.gap - edges.front - their_edge;
        from.between_bodies = Some(DistanceSpan::around(
            bodies,
            nearer + EDGES_ROUNDING,
            farther + EDGES_ROUNDING,
        ));
    }
    from
}
