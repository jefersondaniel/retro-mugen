//! A press is judged when it is made: a string's next move whose verdict changed since the
//! string was planned isn't begun, and only the ways that can be made from where its player is
//! then speak for it. On the character of [`test_character`], whose motion is a cancel from its
//! punch that asks for a flag its player sets by who plays. A press refused at its button
//! because its player is hit through the directions before it is one that didn't come out; one
//! that the hit left a way for, and its own condition shut, is given up. Hands that slip on a
//! motion press for the move its last frame is taken for, and are asked of that one, or of
//! nothing when they press no button. A button that waits for a crouch is asked on the tick it
//! goes in.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::{FightFacts, MoveCatalog, RoleTestsHeld};
use mugen_input::PlayerButton;

use super::*;
use crate::test_character::{
    catalog_whose_entries_ask, catalog_with_the_motion_as_a_cancel, catalog_with_the_motion_made_from, move_to,
    CROUCHING_PUNCH_STATE, DOWN_MOTION_STATE, MOTION_STATE, PUNCH_STATE,
};

/// The state of a player standing free.
const STANDING_STATE: i32 = 0;
/// The common state of a player crouching free.
const CROUCHING_STATE: i32 = 11;
/// The common state of a player hit standing.
const HIT_STANDING_STATE: i32 = 5000;
use crate::{FollowUp, FollowUps};

/// A flag its player sets against a person, which the motion's entry asks for.
const FLAG_SET_AGAINST_A_PERSON: &str = "\
[Statedef -2]
[State -2, against a person]
type = VarSet
trigger1 = !(enemy, AILevel)
v = 10
value = 1
";
/// The tick of the punch's state on which the motion that follows it begins.
const FOLLOWS_AT: u8 = 4;
/// More ticks than the punch and the motion's first direction take.
const MOST_TICKS: u16 = 24;

/// The motion made as a cancel from the punch while the flag is set, and from standing free
/// while `from_standing_asks` holds.
fn catalog(from_standing_asks: &str) -> MoveCatalog {
    catalog_with_the_motion_as_a_cancel("var(10)", from_standing_asks, FLAG_SET_AGAINST_A_PERSON)
}

/// The verdicts of `mine`'s conditions, its flag set or not.
fn verdicts_with(mine: &MoveCatalog, flag_set: bool) -> WayVerdicts {
    let tests_held = if flag_set {
        RoleTestsHeld::NONE.with(0)
    } else {
        RoleTestsHeld::NONE
    };
    let mut verdicts = WayVerdicts::NONE;
    verdicts.update(
        mine,
        FightFacts {
            tests_held,
            ..FightFacts::default()
        },
    );
    verdicts
}

/// What goes on in the punch's state, by its ticks counted from the tick after its button.
#[derive(Clone, Copy)]
struct InThePunch {
    /// The flag is set until this tick of the punch's state, and cleared from it on.
    flag_until: u16,
    /// The punch is over and gives control back from this tick on: standing free.
    over_at: u16,
}

impl InThePunch {
    /// Nothing happens: the flag stays set, and the punch lasts.
    const AS_IT_WAS: Self = Self {
        flag_until: u16::MAX,
        over_at: u16::MAX,
    };
}

/// Whether the button of the motion of `mine` that follows the punch goes in, with the punch
/// going on as `in_the_punch` says.
fn motion_pressed(mine: &MoveCatalog, in_the_punch: InThePunch) -> bool {
    assert_eq!(mine.role_tests().len(), 1, "the flag is read");
    let mut string = FollowUps::default();
    string.push(FollowUp {
        index: move_to(mine, MOTION_STATE),
        begins_at: FOLLOWS_AT,
        is_a_motion: true,
    });
    let mut execution = Execution::default();
    execution.start(
        Plan {
            action: Action::Move(move_to(mine, PUNCH_STATE)),
            string,
            ..Plan::default()
        },
        1,
    );
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.in_own_states = true;
    situation.facing_opponent = true;
    let mut verdicts = verdicts_with(mine, true);
    let mut punched_at = None;
    for tick in 0..MOST_TICKS {
        let (held, _) = execution.step(&situation, mine, Some(&verdicts));
        execution.held(held);
        let pressed = held.contains(PlayerButton::X);
        if pressed && punched_at.is_some_and(|at| tick > at + 1) {
            return true;
        }
        if pressed && punched_at.is_none() {
            punched_at = Some(tick);
        }
        // The punch's state from the tick after its button went in, and what it did.
        let Some(at) = punched_at.filter(|at| tick > *at) else {
            continue;
        };
        let into_it = tick - at - 1;
        let over = into_it >= in_the_punch.over_at;
        situation.me.control = over;
        situation.me.body.state = if over { STANDING_STATE } else { PUNCH_STATE };
        situation.me.body.state_time = if over { into_it - in_the_punch.over_at } else { into_it };
        situation.me.body.move_type = if over { MoveType::Idle } else { MoveType::Attack };
        verdicts = verdicts_with(mine, into_it < in_the_punch.flag_until);
    }
    false
}

/// The tick of the punch's state on which the motion's button goes in.
fn motions_button_at(mine: &MoveCatalog) -> u16 {
    let frames = mine.frames_of(&mine.moves()[move_to(mine, MOTION_STATE) as usize]);
    let lead_in: u16 = frames[..frames.len() - 1].iter().map(|frame| frame.ticks).sum();
    assert!(lead_in > 1, "directions before the button");
    FOLLOWS_AT as u16 + lead_in
}

#[test]
fn a_follow_up_whose_flag_the_move_before_cleared_is_not_pressed() {
    let mine = catalog("var(10)");
    assert!(motion_pressed(&mine, InThePunch::AS_IT_WAS), "the flag still set");
    let cleared = InThePunch {
        flag_until: 0,
        ..InThePunch::AS_IT_WAS
    };
    assert!(!motion_pressed(&mine, cleared), "the punch cleared it");
}

/// Its entry from standing free asks nothing, but asks for control, which the punch doesn't
/// give: that way can't be made from the punch, and doesn't speak for the cancel.
#[test]
fn a_follow_up_is_not_pressed_for_a_way_it_cant_be_made_by_from_where_its_player_is() {
    let mine = catalog("1");
    assert!(
        motion_pressed(&mine, InThePunch::AS_IT_WAS),
        "the cancel's flag still set"
    );
    let cleared = InThePunch {
        flag_until: 0,
        ..InThePunch::AS_IT_WAS
    };
    assert!(
        !motion_pressed(&mine, cleared),
        "a way from standing free can't be made from the punch"
    );
}

/// The flag goes while the motion's directions go in: its command is the button's, and the
/// button doesn't go in.
#[test]
fn a_follow_up_refused_by_the_tick_of_its_button_is_not_pressed() {
    let mine = catalog("var(10)");
    let cleared_on_the_way = InThePunch {
        flag_until: motions_button_at(&mine) - 1,
        ..InThePunch::AS_IT_WAS
    };
    assert!(!motion_pressed(&mine, cleared_on_the_way));
}

/// The punch gives control back while the motion's directions go in: its entry from standing
/// free takes the button then, whatever the cancel's flag says.
#[test]
fn a_follow_up_made_by_the_tick_of_its_button_is_pressed() {
    let mine = catalog("1");
    let over_on_the_way = InThePunch {
        flag_until: 0,
        over_at: motions_button_at(&mine) - 1,
    };
    assert!(motion_pressed(&mine, over_on_the_way));
}

/// What came of the motion of `mine` set about standing free, its player hit as soon as its
/// first direction is in or not, and its flag set from then on as `flag_once_hit` says: whether
/// its button went in, and what the hands said when they were through with it.
fn motion_set_about_standing(mine: &MoveCatalog, hit_on_the_way: bool, flag_once_hit: bool) -> (bool, Progress) {
    let mut execution = Execution::default();
    execution.start(
        Plan {
            action: Action::Move(move_to(mine, MOTION_STATE)),
            ..Plan::default()
        },
        1,
    );
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.in_own_states = true;
    situation.facing_opponent = true;
    let mut verdicts = verdicts_with(mine, true);
    let mut pressed = false;
    for _ in 0..MOST_TICKS {
        let (held, progress) = execution.step(&situation, mine, Some(&verdicts));
        execution.held(held);
        pressed |= held.contains(PlayerButton::X);
        if progress != Progress::Busy {
            return (pressed, progress);
        }
        if hit_on_the_way && !held.is_empty() {
            situation.me.control = false;
            situation.me.body.state = HIT_STANDING_STATE;
            situation.me.body.move_type = MoveType::BeingHit;
            verdicts = verdicts_with(mine, flag_once_hit);
        }
    }
    panic!("the hands were never through with the motion");
}

/// Hit while its directions go in, its player can make the motion by no way when its button is
/// due: the button stays out, as for any press refused then, and the motion is told as one whose
/// buttons led to nothing, as it was when the button went in under the hit. Told as given up, the
/// try would be forgotten: a motion that a quick attack keeps hitting through would never be
/// learnt to come out less often than one that comes out at once.
#[test]
fn a_motion_its_player_is_hit_through_is_not_pressed_and_did_not_come_out() {
    let mine = catalog("1");
    let (pressed, _) = motion_set_about_standing(&mine, false, true);
    assert!(pressed, "nothing on the way, the button goes in");
    let (pressed, progress) = motion_set_about_standing(&mine, true, true);
    assert!(!pressed, "no way of the motion can be made while hit");
    assert_eq!(progress, Progress::NotEntered);
}

/// The motion is also made from being hit, while the flag is set: being hit leaves that way
/// open, and only the flag can shut it. Cleared as the player is hit, the button stays out for
/// the flag, not for the hit, and the motion is given up as for any other refusal: nothing was
/// tried, and nothing is learnt of whether it comes out.
#[test]
fn a_motion_refused_at_its_button_by_its_own_condition_while_its_player_is_hit_is_given_up() {
    let mine = catalog_with_the_motion_made_from(HIT_STANDING_STATE, "var(10)", "1", FLAG_SET_AGAINST_A_PERSON, 1);
    let (pressed, _) = motion_set_about_standing(&mine, true, true);
    assert!(pressed, "the way from being hit holds: the button goes in");
    let (pressed, progress) = motion_set_about_standing(&mine, true, false);
    assert!(!pressed, "the flag shuts the way from being hit");
    assert_eq!(progress, Progress::GivenUp);
}

/// The player standing free, facing its opponent.
fn standing_free() -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.in_own_states = true;
    situation.me.body.state_type = StateType::Standing;
    situation.facing_opponent = true;
    situation
}

/// The plan of the move of `mine` leading to `state`, or of walking in.
fn plan_of(mine: &MoveCatalog, state: Option<i32>) -> Plan {
    Plan {
        action: state.map_or(Action::WalkForward, |state| Action::Move(move_to(mine, state))),
        ..Plan::default()
    }
}

/// What came of hands that get the motion of `mine` wrong, standing free, and take what its last
/// frame makes for the move leading to `taken_for`, or for walking in: the flag set on the tick
/// they begin and cleared from the next. Whether `button` went in, on how many ticks something
/// was held, and what the hands said when they were through.
fn slip_of_the_motion(mine: &MoveCatalog, taken_for: Option<i32>, button: PlayerButton) -> (bool, usize, Progress) {
    let mut execution = Execution::default();
    let motion = move_to(mine, MOTION_STATE);
    execution.start_fumbling(motion, Preparation::None, plan_of(mine, taken_for), 1);
    let situation = standing_free();
    let (mut pressed, mut ticks_held) = (false, 0);
    for tick in 0..MOST_TICKS {
        let verdicts = verdicts_with(mine, tick == 0);
        let (held, progress) = execution.step(&situation, mine, Some(&verdicts));
        execution.held(held);
        pressed |= held.contains(button);
        ticks_held += !held.is_empty() as usize;
        if progress != Progress::Busy || matches!(execution.phase, Phase::LookingForState { .. }) {
            return (pressed, ticks_held, progress);
        }
    }
    panic!("the hands were never through with the motion");
}

/// The hands slip on the motion, and its last frame's button is taken for the punch: that press
/// is the punch's, and it goes in as the punch's ways let it then, whatever the motion's say.
#[test]
fn a_slips_button_is_asked_of_the_move_it_is_taken_for() {
    let punch_shut = catalog_whose_entries_ask(&[PUNCH_STATE], "var(10)", FLAG_SET_AGAINST_A_PERSON);
    let (pressed, ..) = slip_of_the_motion(&punch_shut, Some(PUNCH_STATE), PlayerButton::X);
    assert!(!pressed, "the punch is shut by its button, the motion isn't");
    let motion_shut = catalog_whose_entries_ask(&[MOTION_STATE], "var(10)", FLAG_SET_AGAINST_A_PERSON);
    let (pressed, ..) = slip_of_the_motion(&motion_shut, Some(PUNCH_STATE), PlayerButton::X);
    assert!(pressed, "the motion is shut by its button, the punch isn't");
}

/// The hands slip on the motion, and its last frame makes nothing weighed: its directions are
/// held through it as walking in, and no button goes in, so nothing is asked of a verdict.
#[test]
fn a_slip_that_presses_no_button_holds_its_directions_whatever_the_motion_asks() {
    let motion_shut = catalog_whose_entries_ask(&[MOTION_STATE], "var(10)", FLAG_SET_AGAINST_A_PERSON);
    let open = catalog("1");
    let (pressed, held_open, ended_open) = slip_of_the_motion(&open, None, PlayerButton::X);
    assert!(!pressed);
    let (pressed, held_shut, ended_shut) = slip_of_the_motion(&motion_shut, None, PlayerButton::X);
    assert!(!pressed);
    assert_eq!((held_shut, ended_shut), (held_open, ended_open), "held as walking in");
}

/// The hands slip on the motion that ends holding down-forward, taken for the crouching punch:
/// its button waits for its player to crouch, and is asked on the tick it goes in. The flag both
/// moves ask for holds as the motion would have ended, and is cleared before the crouch.
#[test]
fn a_slips_button_that_waits_for_a_crouch_is_asked_on_the_tick_it_goes_in() {
    let mine = catalog_whose_entries_ask(
        &[DOWN_MOTION_STATE, CROUCHING_PUNCH_STATE],
        "var(10)",
        FLAG_SET_AGAINST_A_PERSON,
    );
    let down_motion = move_to(&mine, DOWN_MOTION_STATE);
    let last_frame = mine.frames_of(&mine.moves()[down_motion as usize]).len() - 1;
    assert!(Execution::crouch_patience(&mine) > 1, "its button waits for a crouch");
    let pressed_with = |flag_cleared: bool| {
        let mut execution = Execution::default();
        execution.start_fumbling(
            down_motion,
            Preparation::None,
            plan_of(&mine, Some(CROUCHING_PUNCH_STATE)),
            1,
        );
        let mut situation = standing_free();
        let mut waited = false;
        for _ in 0..MOST_TICKS {
            let verdicts = verdicts_with(&mine, !(waited && flag_cleared));
            let (held, progress) = execution.step(&situation, &mine, Some(&verdicts));
            execution.held(held);
            if held.contains(PlayerButton::X) {
                return true;
            }
            if progress != Progress::Busy {
                return false;
            }
            // Waiting on the last frame for the crouch: it comes on the next tick.
            let waiting = matches!(execution.phase, Phase::Entering { frame, ticks_left }
                if frame as usize == last_frame && ticks_left > 0);
            if waiting {
                waited = true;
                situation.me.body.state_type = StateType::Crouching;
                situation.me.body.state = CROUCHING_STATE;
            }
        }
        false
    };
    assert!(pressed_with(false), "the flag still set as it crouches");
    assert!(!pressed_with(true), "cleared before the button goes in");
}
