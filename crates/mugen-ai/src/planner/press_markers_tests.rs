//! The press-marker check and the double motion's tail, on characters written out
//! for the purpose ([`catalog_of_text`]).
//!
//! [`catalog_of_text`]: crate::test_character::catalog_of_text

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use super::press_markers::{judge_press_markers, judge_tail, Base, Course, Ends, Judgement, Unknown, Verdict};
use super::slips_tests::{with_planner_seeing, HUNDRED};
use crate::planner_tests::sight;
use crate::recent_starts::LaidButtons;
use crate::test_character::{catalog_of_text, move_to, plain_attack_and_action};
use crate::{
    Action, AttackStart, HeldChanges, HeldDirections, MarkersOut, MoveExperiences, Preparation, RecentStarts, RestRule,
    Rested,
};

/// The tick of the decisions of these tests: long after anything in them began.
const NOW: u32 = 1000;
/// The strong attack these characters' markers feed, and the cancel laid from it.
const STRONG: i32 = 250;
const CANCEL: i32 = 3010;

/// The strong attack on `c`, entered by `{reads}` (its marker, its command, another marker) by
/// control, from the light attack once it has gone on four ticks, from the low attack after
/// contact and from the cancel; the cancel on `a` and `c` from the strong attack.
const COMMANDS: &str = "\
[Command]
name = \"c\"
command = c
time = 1
[Command]
name = \"holddown\"
command = /D
time = 1
[Command]
name = \"ac\"
command = a+c
time = 1
[Command]
name = \"a\"
command = a
time = 1
[Statedef -1]
[State -1, cancel]
type = ChangeState
value = 3010
triggerall = command = \"ac\"
trigger1 = stateno = 250
[State -1, strong]
type = ChangeState
value = 250
triggerall = {reads}
trigger1 = statetype = S
trigger1 = ctrl
trigger2 = stateno = 200
trigger2 = time >= 4
trigger3 = stateno = 220
trigger3 = movecontact
trigger4 = stateno = 3010
";

/// The -2 rules: a marker of the press of `c` living `{life}`, and one made while down is held.
const RULES: &str = "\
[Statedef -2]
[State -2, press c]
type = Explod
trigger1 = !HitPauseTime || !NumExplod(250)
trigger1 = command = \"c\"
anim = 200
ID = 250
removetime = {life}
ignorehitpause = 1
[State -2, press a]
type = Explod
trigger1 = !HitPauseTime || !NumExplod(252)
trigger1 = command = \"a\"
anim = 200
ID = 252
removetime = 3
ignorehitpause = 1
[State -2, down]
type = Explod
trigger1 = command = \"holddown\"
anim = 200
ID = 251
removetime = 10
ignorehitpause = 1
";

/// What the strong attack's entry reads: its marker or its command, its marker alone, or its marker
/// with the one made holding down.
const MARKER_OR_COMMAND: &str = "NumExplod(250) || command = \"c\"";
const MARKER_ALONE: &str = "NumExplod(250)";
const WITH_ANOTHER_MARKER: &str = "NumExplod(250) && NumExplod(251)";
/// Its marker with the press marker of `a`: a press of both together.
const WITH_TWO_PRESSES: &str = "NumExplod(250) && NumExplod(252)";
/// A life of three ticks, with and without the hit pause's lengthening.
const THREE: &str = "3";
const THREE_LENGTHENED: &str = "3 + ifElse(HitPauseTime, HitPauseTime - 1, 0)";

fn character(reads: &str, life: &str) -> MoveCatalog {
    let mut states = String::new();
    let mut actions = String::new();
    for state in [STRONG, CANCEL, 200, 220] {
        let (attack, action) = plain_attack_and_action(state, 60);
        states.push_str(&attack);
        actions.push_str(&action);
    }
    let commands = COMMANDS.replace("{reads}", reads);
    let rules = RULES.replace("{life}", life);
    catalog_of_text(&commands, &format!("{states}{rules}"), &actions)
}

fn c() -> ButtonSet {
    ButtonSet::EMPTY.with(PlayerButton::C)
}

fn a_and_c() -> ButtonSet {
    c().with(PlayerButton::A)
}

/// Pressed on its first laid tick and held for one more, then let go.
fn pressed(buttons: ButtonSet) -> LaidButtons {
    let mut laid = LaidButtons::NONE;
    laid.hold(buttons, 2);
    laid.hold(ButtonSet::EMPTY, 1);
    laid
}

fn in_state(state: i32, contact: Option<bool>, ends: Ends) -> Base {
    Base::InState {
        state,
        state_type: StateType::Standing,
        time_at_zero: 0,
        contact,
        ends,
    }
}

/// Laid for a move no way of the strong attack follows, unless a test says otherwise.
const UNFOLLOWED: i32 = 400;

fn course(base: Base, hit_pause: u32) -> Course {
    Course {
        base,
        last_press: 0,
        intended_state: UNFOLLOWED,
        intended_type: StateType::Standing,
        intended_contact_from: None,
        power: 0,
        hit_pause,
        from: 0,
    }
}

fn nothing_out() -> MarkersOut {
    MarkersOut::NONE
}

/// The verdict on `laid` after `held_before`, the strong attack resting, going through `course`.
fn judged(
    mine: &MoveCatalog,
    course: &Course,
    laid: &LaidButtons,
    held_before: ButtonSet,
    live: &MarkersOut,
) -> Judgement {
    let strong = move_to(mine, STRONG);
    judge_press_markers(mine, course, laid, held_before, |fed| fed == strong, None, live)
}

fn verdict_of(mine: &MoveCatalog, base: Base, hit_pause: u32) -> (Verdict, Option<Unknown>, u32) {
    let found = judged(
        mine,
        &course(base, hit_pause),
        &pressed(a_and_c()),
        ButtonSet::EMPTY,
        &nothing_out(),
    );
    (found.verdict, found.unknown, found.entered_at)
}

#[test]
fn the_catalog_keeps_the_press_marker_and_counts_what_it_leaves_out() {
    let mine = character(MARKER_OR_COMMAND, THREE_LENGTHENED);
    // One a way in: control, the light attack's time, contact, the cancel.
    let feeds = mine.press_marker_feeds();
    assert_eq!(feeds.len(), 4);
    for feed in feeds {
        assert_eq!(
            (feed.marker, feed.button, feed.life, feed.lengthened),
            (250, c(), 3, true)
        );
        assert!(feed.with_command && !feed.unread && feed.other_count == 0);
        assert_eq!(feed.move_index, move_to(&mine, STRONG));
        assert_eq!(mine.ways_of_feed(feed).len(), 1);
    }
    // A marker made while a direction is held is no press's: the way that asks it with the press
    // marker keeps the press marker and asks the other out.
    let other = character(WITH_ANOTHER_MARKER, THREE);
    let feed = other.press_marker_feeds()[0];
    assert_eq!((feed.other_count, feed.others[0], feed.with_command), (1, 251, false));
}

#[test]
fn a_cancel_pressed_into_a_move_that_ends_while_its_marker_is_read_is_possible() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    // Pressed on 0, read on 0..=3, control back on 2: the marker starts the strong attack there.
    let found = verdict_of(&mine, in_state(STRONG, Some(false), Ends::Settled(2)), 0);
    assert_eq!(found, (Verdict::Possible, None, 2));
    // Control back on 5: the marker is gone.
    assert_eq!(
        verdict_of(&mine, in_state(STRONG, Some(false), Ends::Settled(5)), 0).0,
        Verdict::RuledOut
    );
}

#[test]
fn made_in_a_hit_pause_it_lives_the_pause_longer_only_where_written_so() {
    // Six ticks of hit pause left: no entry runs before laid tick 6; control is back on 5.
    let lengthened = character(MARKER_OR_COMMAND, THREE_LENGTHENED);
    let found = verdict_of(&lengthened, in_state(STRONG, Some(true), Ends::Settled(5)), 6);
    assert_eq!(found, (Verdict::Possible, None, 6));
    let plain = character(MARKER_OR_COMMAND, THREE);
    assert_eq!(
        verdict_of(&plain, in_state(STRONG, Some(true), Ends::Settled(5)), 6).0,
        Verdict::RuledOut
    );
    // Out of a pause, the lengthening adds nothing.
    assert_eq!(
        verdict_of(&lengthened, in_state(STRONG, Some(true), Ends::Settled(5)), 0).0,
        Verdict::RuledOut
    );
}

#[test]
fn an_earliest_end_inside_the_marker_is_refused_apart_and_an_unknown_one_is_uncertain() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    let earliest = verdict_of(&mine, in_state(STRONG, None, Ends::Earliest(2)), 0);
    assert_eq!(earliest, (Verdict::EarliestEnd, None, 2));
    // The end can only come later than the marker is read.
    assert_eq!(
        verdict_of(&mine, in_state(STRONG, None, Ends::Earliest(9)), 0).0,
        Verdict::RuledOut
    );
    let unknown = verdict_of(&mine, in_state(STRONG, None, Ends::Unknown), 0);
    assert_eq!((unknown.0, unknown.1), (Verdict::Uncertain, Some(Unknown::End)));
}

#[test]
fn only_a_press_edge_makes_a_marker() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    let base = course(in_state(STRONG, Some(false), Ends::Settled(2)), 0);
    // `c` held already: holding it on presses nothing.
    let held = judged(&mine, &base, &pressed(a_and_c()), c(), &nothing_out());
    assert_eq!(held.verdict, Verdict::RuledOut);
    // `a` first, `c` added on laid tick 2: the press is there, read on 2..=5; control back on 3,
    // after its own command's tick.
    let mut later = LaidButtons::NONE;
    later.hold(ButtonSet::EMPTY.with(PlayerButton::A), 2);
    later.hold(a_and_c(), 1);
    later.hold(ButtonSet::EMPTY, 1);
    let base = course(in_state(STRONG, Some(false), Ends::Settled(3)), 0);
    let found = judged(&mine, &base, &later, ButtonSet::EMPTY, &nothing_out());
    assert_eq!(
        (found.verdict, found.press_at, found.entered_at),
        (Verdict::Possible, 2, 3)
    );
    // Control back on the press's own tick: its command makes the attack by itself.
    let at_the_press = course(in_state(STRONG, Some(false), Ends::Settled(2)), 0);
    let found = judged(&mine, &at_the_press, &later, ButtonSet::EMPTY, &nothing_out());
    assert_eq!(found.verdict, Verdict::RuledOut);
    // The strong attack not resting: nothing to refuse.
    let not_resting = judge_press_markers(&mine, &base, &later, ButtonSet::EMPTY, |_| false, None, &nothing_out());
    assert_eq!(not_resting.verdict, Verdict::RuledOut);
}

#[test]
fn each_way_in_is_read_for_when_it_can_pass() {
    let with_command = character(MARKER_OR_COMMAND, THREE);
    let alone = character(MARKER_ALONE, THREE);
    // Pressed free with control: the press's command makes the attack by itself, as the order of the
    // entries decides; an entry that reads only the marker is made by it on the press's tick.
    let free = Base::Free {
        state_type: StateType::Standing,
    };
    assert_eq!(verdict_of(&with_command, free, 0).0, Verdict::RuledOut);
    assert_eq!(verdict_of(&alone, free, 0), (Verdict::Possible, None, 0));
    // From the light attack once it has gone on four ticks: past a marker of three, inside one of five.
    let light = in_state(200, Some(false), Ends::Settled(20));
    assert_eq!(verdict_of(&with_command, light, 0).0, Verdict::RuledOut);
    let five = character(MARKER_OR_COMMAND, "5");
    assert_eq!(verdict_of(&five, light, 0), (Verdict::Possible, None, 4));
    // From the low attack after contact: contact known, the press's own command makes it; contact
    // that may still come leaves it uncertain; with only the marker read, possible.
    let touched = in_state(220, Some(true), Ends::Settled(20));
    assert_eq!(verdict_of(&with_command, touched, 0).0, Verdict::RuledOut);
    assert_eq!(verdict_of(&alone, touched, 0), (Verdict::Possible, None, 0));
    let may_touch = verdict_of(&with_command, in_state(220, None, Ends::Settled(20)), 0);
    assert_eq!((may_touch.0, may_touch.1), (Verdict::Uncertain, Some(Unknown::Contact)));
    // From the cancel laid for, once it came out after its press.
    let mut laid_for_cancel = course(in_state(UNFOLLOWED, Some(false), Ends::Settled(20)), 0);
    laid_for_cancel.intended_state = CANCEL;
    let found = judged(
        &with_command,
        &laid_for_cancel,
        &pressed(a_and_c()),
        ButtonSet::EMPTY,
        &nothing_out(),
    );
    assert_eq!((found.verdict, found.entered_at), (Verdict::Possible, 1));
}

#[test]
fn a_marker_out_already_is_no_excuse_and_one_another_needs_must_be_out() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    let base = course(in_state(STRONG, Some(false), Ends::Settled(2)), 0);
    // Out until laid tick 1, before control is back on 2: the press makes a new one that lives to 3.
    let mut live = nothing_out();
    live.take(250, 1);
    let refreshed = judged(&mine, &base, &pressed(a_and_c()), ButtonSet::EMPTY, &live);
    assert_eq!(refreshed.verdict, Verdict::Possible);
    assert!(refreshed.already_out);
    // The entry asks for the marker of down held too: not out, uncertain; out to control, possible.
    let other = character(WITH_ANOTHER_MARKER, THREE);
    let without = judged(&other, &base, &pressed(a_and_c()), ButtonSet::EMPTY, &nothing_out());
    assert_eq!(
        (without.verdict, without.unknown),
        (Verdict::Uncertain, Some(Unknown::OtherMarker))
    );
    let mut down_out = nothing_out();
    down_out.take(251, 5);
    let with = judged(&other, &base, &pressed(a_and_c()), ButtonSet::EMPTY, &down_out);
    assert_eq!(with.verdict, Verdict::Possible);
    // Two press markers asked together: made by one press of both; `a` held from before makes none.
    let two = character(WITH_TWO_PRESSES, THREE);
    let together = judged(&two, &base, &pressed(a_and_c()), ButtonSet::EMPTY, &nothing_out());
    assert_eq!(together.verdict, Verdict::Possible);
    let a_held = ButtonSet::EMPTY.with(PlayerButton::A);
    let only_c = judged(&two, &base, &pressed(a_and_c()), a_held, &nothing_out());
    assert_eq!(
        (only_c.verdict, only_c.unknown),
        (Verdict::Uncertain, Some(Unknown::OtherMarker))
    );
}

/// The light attack on `y`, a quarter circle on `y` that stays true `{buffer}` ticks and is made
/// with control, and a double motion on `y` made only as a cancel of the light attack.
const DOUBLE_COMMANDS: &str = "\
[Command]
name = \"y\"
command = y
time = 1
[Command]
name = \"quarter_y\"
command = ~D, DF, F, y
time = 15
buffer.time = {buffer}
[Command]
name = \"double_y\"
command = ~D, DB, B, $D, F, y
time = 25
[Statedef -1]
[State -1, double]
type = ChangeState
value = 2100
triggerall = command = \"double_y\"
trigger1 = stateno = 210
[State -1, quarter]
type = ChangeState
value = 1030
triggerall = command = \"quarter_y\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, light]
type = ChangeState
value = 210
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
";

fn quarter_of(mine: &MoveCatalog) -> &mugen_characters::MoveProfile {
    &mine.moves()[move_to(mine, 1030) as usize]
}

fn double_character(buffer: u32) -> MoveCatalog {
    let mut states = String::new();
    let mut actions = String::new();
    for (state, damage) in [(210, 30), (1030, 80), (2100, 150)] {
        let (attack, action) = plain_attack_and_action(state, damage);
        states.push_str(&attack);
        actions.push_str(&action);
    }
    catalog_of_text(
        &DOUBLE_COMMANDS.replace("{buffer}", &buffer.to_string()),
        &states,
        &actions,
    )
}

#[test]
fn a_double_motions_tail_true_when_control_returns_is_refused_and_one_over_before_is_not() {
    let light = Base::InState {
        state: 210,
        state_type: StateType::Standing,
        time_at_zero: 31,
        contact: Some(false),
        ends: Ends::Settled(12),
    };
    let mut through = course(light, 0);
    through.intended_state = 2100;
    through.last_press = 6;
    // Made true by the tail on laid tick 6 and true ten ticks: control back on 12 is inside.
    let ten = double_character(10);
    let found = judge_tail(&ten, quarter_of(&ten), &through, 6, 15);
    assert_eq!((found.verdict, found.entered_at), (Verdict::Possible, 12));
    // True for one tick: over before control is back.
    let one = double_character(1);
    assert_eq!(
        judge_tail(&one, quarter_of(&one), &through, 6, 6).verdict,
        Verdict::RuledOut
    );
    // Pressed free with control: on the tick it is true the order of the entries chooses.
    let free = course(
        Base::Free {
            state_type: StateType::Standing,
        },
        0,
    );
    assert_eq!(
        judge_tail(&ten, quarter_of(&ten), &free, 6, 15).verdict,
        Verdict::RuledOut
    );
}

/// What rests at the decision with the attacks of `states` started twice lately, after nothing held.
fn resting(mine: &MoveCatalog, states: &[i32]) -> Rested {
    let mut starts = RecentStarts::default();
    for state in states {
        let start = AttackStart::of_catalog(Action::Move(move_to(mine, *state)), mine).unwrap();
        starts.note(start, NOW - 100);
        starts.note(start, NOW - 90);
    }
    starts
        .rested(NOW, &RestRule::FAIR)
        .knowing(mine)
        .after(&HeldDirections::NONE, NOW)
        .after_changes(&HeldChanges::NONE)
}

#[test]
fn the_planner_refuses_the_cancel_whose_press_leaves_a_marker_the_resting_attack_reads() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    let mut seen = sight();
    // In the strong attack at its fifteenth tick, without control: it is over on the next but one.
    seen.me.body.state = STRONG;
    seen.me.body.state_time = 15;
    seen.me.body.state_type = StateType::Standing;
    seen.me.body.move_type = MoveType::Attack;
    seen.me.body.in_own_states = true;
    seen.me.control = false;
    let cancel = move_to(&mine, CANCEL);
    let refuses = |rested: &Rested| {
        with_planner_seeing(&mine, HUNDRED, rested, &MoveExperiences::default(), &seen, |planner| {
            planner.press_marker_refuses(cancel, &mine.moves()[cancel as usize], Preparation::Cancel)
        })
    };
    assert!(refuses(&resting(&mine, &[STRONG])));
    assert!(!refuses(&resting(&mine, &[])), "nothing rests: nothing to refuse");
}

#[test]
fn the_buttons_of_the_feeds_that_rest_are_known_once_a_decision_and_change_no_verdict() {
    let mine = character(MARKER_OR_COMMAND, THREE);
    assert_eq!(resting(&mine, &[STRONG]).resting_feed_buttons(), Some(c()));
    assert_eq!(resting(&mine, &[]).resting_feed_buttons(), Some(ButtonSet::EMPTY));
    let strong = move_to(&mine, STRONG);
    let base = course(in_state(STRONG, Some(false), Ends::Settled(2)), 0);
    let laid = pressed(a_and_c());
    let with = |buttons: Option<ButtonSet>| {
        judge_press_markers(
            &mine,
            &base,
            &laid,
            ButtonSet::EMPTY,
            |fed| fed == strong,
            buttons,
            &nothing_out(),
        )
    };
    // Its press of C is read, whether the buttons that rest are known or not.
    assert_eq!(with(Some(c())), with(None));
    assert_eq!(with(None).verdict, Verdict::Possible);
}
