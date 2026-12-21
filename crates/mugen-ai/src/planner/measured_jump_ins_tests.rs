//! The measured jump-in. The hands press a timed jump-in on the tick its plan
//! carries; the tick survives a plan's copies and the string built on it; a complete option that
//! misses doesn't fall back on the reckoning from the arc; a box past the opponent after a cross-over
//! doesn't meet it; and a gap in a timeline isn't taken for an active tick.

use mugen_characters::jump_in_facts::{ActiveTick, JumpInMove, KeptBox, OptionStatus, PressOption};
use mugen_expressions::StateType;
use mugen_input::PlayerButton;

use super::measured_jump_ins::fallback;
use super::measured_jump_ins::{meets, meets_target, one_body, reckon, setup, Body, Down, Measured, Target};
use crate::test_character::{catalog_with_an_air_kick, move_to, AIR_KICK_STATE};
use crate::{Action, Execution, FollowUp, FollowUps, Plan, Preparation, Situation};
use mugen_characters::jump_in_facts::{JumpInFacts, Launch};

/// The body of someone standing 100 game units ahead, 30 wide on each side and 80 tall.
const BODY: Body = KeptBox {
    back: 70,
    front: 130,
    top: -80,
    bottom: 0,
};

/// A box at `forward` game units ahead, 20 wide, from `top` up to `bottom`.
fn kick_box(forward: i16, top: i16, bottom: i16) -> KeptBox {
    KeptBox {
        back: forward,
        front: forward + 20,
        top,
        bottom,
    }
}

/// A move whose one option keeps `ticks`, each with its boxes.
fn one_option(ticks: &[(i16, KeptBox)], status: OptionStatus) -> JumpInMove {
    let mut kept = JumpInMove {
        move_index: 0,
        take_off: 4,
        ..JumpInMove::default()
    };
    for (tick, found) in ticks {
        kept.ticks.push(ActiveTick {
            tick: *tick,
            first_box: kept.boxes.len() as u16,
            box_count: 1,
            forward: 0,
        });
        kept.boxes.push(*found);
    }
    kept.options.push(PressOption {
        asked: 20,
        pressed: 20,
        status,
        came_out: 20,
        first_active: ticks.first().map_or(-1, |tick| tick.0),
        last_active: ticks.last().map_or(-1, |tick| tick.0),
        touchdown: 39,
        control: 42,
        tick_count: ticks.len() as u16,
        ..PressOption::default()
    });
    kept
}

#[test]
fn a_complete_option_that_misses_does_not_fall_back_on_the_old_reckoning() {
    // Passing over the body: well above its top on every active tick.
    let over = one_option(
        &[(25, kick_box(90, -160, -120)), (26, kick_box(95, -150, -110))],
        OptionStatus::Complete,
    );
    assert_eq!(reckon(&over, true, 0, &BODY), Measured::Misses);
    // The same timeline incomplete falls back on the reckoning from the arc; one that never came out doesn't reach.
    let incomplete = JumpInMove {
        options: vec![PressOption {
            status: OptionStatus::Incomplete,
            ..over.options[0]
        }],
        ..over.clone()
    };
    assert_eq!(reckon(&incomplete, true, 0, &BODY), Measured::Fallback(2));
    let never = JumpInMove {
        options: vec![PressOption {
            status: OptionStatus::DidNotComeOut,
            ..over.options[0]
        }],
        ..over.clone()
    };
    assert_eq!(reckon(&never, true, 0, &BODY), Measured::Misses);
    // Low enough, it meets, on its first overlapping tick.
    let low = one_option(
        &[(30, kick_box(90, -90, -50)), (31, kick_box(95, -85, -45))],
        OptionStatus::Complete,
    );
    let Measured::Meets(meeting) = reckon(&low, true, 0, &BODY) else {
        panic!("it overlaps on two ticks");
    };
    assert_eq!((meeting.meet, meeting.meeting_ticks), (30, 2));
}

#[test]
fn a_box_beyond_the_opponent_after_a_cross_over_does_not_meet_it() {
    // The jump has carried its player past the body: the kick, facing on as it took off, is
    // beyond the body's far side.
    let ticks = [
        ActiveTick {
            tick: 30,
            first_box: 0,
            box_count: 1,
            forward: 150,
        },
        ActiveTick {
            tick: 31,
            first_box: 1,
            box_count: 1,
            forward: 155,
        },
    ];
    let boxes = [kick_box(160, -60, -20), kick_box(165, -55, -15)];
    let boxes_of = |tick: &ActiveTick| &boxes[tick.first_box as usize..tick.first_box as usize + 1];
    assert_eq!(meets(&ticks, boxes_of, &BODY), None);
    // A box that reaches back over it does.
    let behind = [KeptBox {
        back: 110,
        front: 170,
        top: -60,
        bottom: -20,
    }; 2];
    let behind_of = |tick: &ActiveTick| &behind[tick.first_box as usize..tick.first_box as usize + 1];
    assert_eq!(meets(&ticks, behind_of, &BODY), Some((30, 2)));
}

#[test]
fn a_gap_in_the_timeline_is_not_counted_as_active() {
    // Two kept ticks around a gap: one before the body, one past it. The box around them would
    // cover the body; neither tick does, and the gap between them kept nothing.
    let ticks = [
        ActiveTick {
            tick: 25,
            first_box: 0,
            box_count: 1,
            forward: 0,
        },
        ActiveTick {
            tick: 28,
            first_box: 1,
            box_count: 1,
            forward: 0,
        },
    ];
    let boxes = [kick_box(40, -60, -20), kick_box(140, -60, -20)];
    let boxes_of = |tick: &ActiveTick| &boxes[tick.first_box as usize..tick.first_box as usize + 1];
    assert_eq!(meets(&ticks, boxes_of, &BODY), None);
    // One meeting tick beside a gap is one tick: without the margin to spare, it doesn't meet.
    let edge = [kick_box(125, -60, -20), kick_box(200, -60, -20)];
    let edge_of = |tick: &ActiveTick| &edge[tick.first_box as usize..tick.first_box as usize + 1];
    assert_eq!(meets(&ticks, edge_of, &BODY), None);
    // With the margin to spare across and up and down, one tick is enough.
    let deep = [kick_box(90, -60, -20), kick_box(200, -60, -20)];
    let deep_of = |tick: &ActiveTick| &deep[tick.first_box as usize..tick.first_box as usize + 1];
    assert_eq!(meets(&ticks, deep_of, &BODY), Some((25, 1)));
}

/// Its player on the ground, free, or in the air, as the hands see it.
fn seen(in_the_air: bool) -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.in_own_states = true;
    situation.me.body.state_type = if in_the_air {
        StateType::Air
    } else {
        StateType::Standing
    };
    situation.facing_opponent = true;
    situation
}

/// The press-clock tick on which the hands give the kick's button to the game, for a plan that
/// presses on `press_at`: the first tick they see their player in the air is 1.
fn kick_pressed_on(press_at: u8) -> Option<u8> {
    let mine = catalog_with_an_air_kick();
    let mut hands = Execution::default();
    hands.start(
        Plan {
            action: Action::Move(move_to(&mine, AIR_KICK_STATE)),
            preparation: Preparation::JumpIn,
            press_at,
            ..Plan::default()
        },
        1,
    );
    // Three ticks on the ground, then in the air, rising: the usual press would wait for the fall.
    let mut air_ticks = 0;
    for update in 0..60 {
        let in_the_air = update >= 3;
        air_ticks += in_the_air as u8;
        let mut situation = seen(in_the_air);
        situation.me.body.motion.y = -16;
        situation.me.body.spot.y = -100;
        let (held, _) = hands.step(&situation, &mine, None);
        hands.held(held);
        if held.contains(PlayerButton::Z) {
            return Some(air_ticks);
        }
    }
    None
}

#[test]
fn the_press_tick_reaches_the_game_on_the_chosen_update() {
    for press_at in [5, 12, 30] {
        assert_eq!(kick_pressed_on(press_at), Some(press_at), "pressed on its own tick");
    }
    // Untimed, the hands wait for the way down, which this jump never takes.
    assert_eq!(kick_pressed_on(0), None);
}

#[test]
fn the_chosen_press_tick_survives_copies_of_the_plan_and_its_string() {
    let plan = Plan {
        action: Action::Move(3),
        preparation: Preparation::JumpIn,
        press_at: 17,
        ..Plan::default()
    };
    // A string is built on the plan by copying it with its follow-ups.
    let mut string = FollowUps::default();
    string.push(FollowUp {
        index: 4,
        begins_at: 6,
        is_a_motion: false,
    });
    let with_string = Plan {
        string,
        expected: 9,
        ..plan
    };
    assert_eq!(with_string.press_at, 17);
    // The hands carry it as they got it.
    let mut hands = Execution::default();
    hands.start(with_string, 1);
    assert_eq!(hands.plan().press_at, 17);
    let copied = hands;
    assert_eq!(copied.plan().press_at, 17);
    assert_eq!(copied.plan().string.len(), 1);
}

/// A kick at the height of a standing body's middle on ticks 20 and 21 of its jump, 10 ticks after
/// a decision (its take-off): ticks 30 and 31 from the decision.
fn mid_kick() -> (JumpInMove, [ActiveTick; 2]) {
    let kept = one_option(
        &[(20, kick_box(90, -60, -20)), (21, kick_box(95, -55, -15))],
        OptionStatus::Complete,
    );
    let ticks = [kept.ticks[0], kept.ticks[1]];
    (kept, ticks)
}

#[test]
fn a_lying_body_is_met_only_once_taken_to_be_up_or_by_a_move_that_hits_it_there() {
    let (kept, ticks) = mid_kick();
    let boxes_of = |tick: &ActiveTick| kept.boxes_of(tick);
    // Lying low and wide where the kick passes over: its seen body is under the kick.
    let lying = KeptBox {
        back: 60,
        front: 160,
        top: -10,
        bottom: 0,
    };
    let standing = one_body(BODY);
    let down = |up_in: i32, hits_lying: bool| Target {
        seen: lying,
        down: Some(Down {
            up_in,
            hits_lying,
            standing,
        }),
    };
    // Still down on the kick's ticks, a move that doesn't hit lying bodies meets nothing.
    assert_eq!(meets_target(&ticks, boxes_of, &down(60, false), 10), None);
    // Up again by then, it is met as it stands where it lay.
    let met = meets_target(&ticks, boxes_of, &down(8, false), 10).expect("taken to be up by tick 8");
    assert_eq!((met.first, met.count), (20, 2));
    // A move that hits lying bodies meets the lying body itself while it is down: here it passes over it.
    assert_eq!(meets_target(&ticks, boxes_of, &down(60, true), 10), None);
    let low = KeptBox { top: -40, ..lying };
    let met = meets_target(
        &ticks,
        boxes_of,
        &Target {
            seen: low,
            down: Some(Down {
                up_in: 60,
                hits_lying: true,
                standing,
            }),
        },
        10,
    );
    assert!(
        met.is_some(),
        "a lying body as high as the kick is met by what hits lying bodies"
    );
}

/// Facts whose standing jump is asked from state 0 still, and whose walk (state 20, 40 sixteenths a
/// tick) leaves the ground as it does when `walk_matches`; with `launched`, the air kick rehearsed
/// from the walk and from just out of a run (state 0, sliding at 90 sixteenths a tick) too.
fn facts_with_launches(walk_matches: bool, launched: bool) -> JumpInFacts {
    use mugen_characters::jump_in_facts::{launch_kind, LaunchedJumpIns};
    let launch = Launch {
        state: 50,
        speed_forward: 40,
        speed_down: -128,
        take_off: 4,
        ..Launch::default()
    };
    let kick = JumpInMove {
        move_index: 0,
        ..JumpInMove::default()
    };
    let walk = Launch {
        from_state: 20,
        from_speed: 40,
        ..launch
    };
    let run = Launch {
        from_state: 0,
        from_speed: 90,
        forward: 12,
        ..launch
    };
    let from = |kind, launch| LaunchedJumpIns {
        kind,
        launch,
        moves: vec![kick.clone()],
        launch_mismatches: 0,
    };
    JumpInFacts {
        rehearsed: true,
        moves: vec![kick.clone()],
        stand_launch: Some(Launch {
            from_state: 0,
            from_speed: 0,
            ..launch
        }),
        walk_launch: Some(walk),
        walk_matches,
        launched: if launched {
            vec![from(launch_kind::WALKING, walk), from(launch_kind::AFTER_A_RUN, run)]
        } else {
            Vec::new()
        },
        ..JumpInFacts::default()
    }
}

#[test]
fn only_the_rehearsed_take_offs_are_measured() {
    use mugen_characters::jump_in_facts::launch_kind::{AFTER_A_RUN, STANDING, WALKING};
    let mut situation = seen(false);
    situation.opponent_seen = true;
    situation.me.body.state = 0;
    assert_eq!(setup(&situation, &facts_with_launches(false, false)), Ok(STANDING));
    // A walk forward at its pace reads its own measurements where they were rehearsed; without them,
    // the standing ones only where it was measured to leave the ground the same way.
    situation.me.body.state = 20;
    situation.me.body.motion.x = 40;
    assert_eq!(
        setup(&situation, &facts_with_launches(false, false)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    assert_eq!(setup(&situation, &facts_with_launches(true, false)), Ok(STANDING));
    assert_eq!(setup(&situation, &facts_with_launches(false, true)), Ok(WALKING));
    // Slower than the walk's pace: the standing ones, where the walk leaves the ground as standing does.
    situation.me.body.motion.x = 20;
    assert_eq!(
        setup(&situation, &facts_with_launches(false, true)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    assert_eq!(setup(&situation, &facts_with_launches(true, true)), Ok(STANDING));
    // Faster than the walk in its state, or in a run's own state: not rehearsed.
    situation.me.body.motion.x = 90;
    assert_eq!(
        setup(&situation, &facts_with_launches(true, true)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    situation.me.body.state = 100;
    assert_eq!(
        setup(&situation, &facts_with_launches(true, true)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    // Standing again just out of a run, still sliding at its pace: rehearsed where it was.
    situation.me.body.state = 0;
    assert_eq!(
        setup(&situation, &facts_with_launches(true, false)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    assert_eq!(setup(&situation, &facts_with_launches(true, true)), Ok(AFTER_A_RUN));
    situation.me.body.motion.x = 60;
    assert_eq!(
        setup(&situation, &facts_with_launches(true, true)),
        Err(fallback::ANOTHER_TAKE_OFF)
    );
    // Facing left, its speed forward is the other way.
    situation.me.body.facing_left = true;
    situation.me.body.motion.x = -90;
    assert_eq!(setup(&situation, &facts_with_launches(true, true)), Ok(AFTER_A_RUN));
    // In the air (a second jump) it isn't standing free at all.
    let mut aloft = seen(true);
    aloft.opponent_seen = true;
    assert_eq!(
        setup(&aloft, &facts_with_launches(true, true)),
        Err(fallback::NOT_STANDING_FREE)
    );
}
