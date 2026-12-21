//! What [`MoveAnalysis`] reads from state code written the ways characters write it.

use mugen_commands::CommandList;
use mugen_expressions::{HitAttributes, MoveType, StateType};
use mugen_text::TextFile;

use crate::{
    Changes, CharacterStates, DistanceMeasure, MoveAnalysis, StateFileCursor, StateRange, StateTypes, StatesBuilder,
    Timing,
};

const COMMANDS: &str = r#"
[Command]
name = "x"
command = x
[Command]
name = "y"
command = y
[Command]
name = "holddown"
command = /$D
[Command]
name = "holdfwd"
command = /$F
[Command]
name = "QCF_x"
command = ~D, DF, F, x
[Command]
name = "ai_only"
command = a, b, c, x, y, z
[Command]
name = "z"
command = z
[Command]
name = "down"
command = D
[Command]
name = "fwd"
command = F
"#;

const STATES: &str = r#"
[Statedef -1]
[State -1, super]
type = ChangeState
value = 3000
triggerall = command = "QCF_x"
triggerall = power >= 1000
trigger1 = statetype = S
trigger1 = ctrl
trigger2 = statetype != A
trigger2 = stateno != [3000,3050)
trigger2 = movecontact
trigger3 = stateno = 1310 || stateno = 1330

[State -1, flag reset]
type = VarSet
trigger1 = 1
var(1) = 0

[State -1, flag set]
type = VarSet
trigger1 = statetype != A
trigger1 = ctrl
trigger2 = (stateno = [200,299]) || (stateno = [400,499])
trigger2 = stateno != 440
trigger2 = movecontact
var(1) = 1

[State -1, special by the flag]
type = ChangeState
value = 1000
triggerall = command = "QCF_x"
trigger1 = var(1)

[State -1, by another variable]
type = ChangeState
value = 1100
triggerall = command = "y"
trigger1 = var(7) > 3

[State -1, throw]
type = ChangeState
value = 800
triggerall = command = "y"
triggerall = statetype = S
triggerall = ctrl
trigger1 = command = "holdfwd"
trigger1 = p2bodydist X < 3
trigger1 = (p2statetype = S) || (p2statetype = C)
trigger1 = p2movetype != H

; A character that reads its buttons through a helper, and remembers each as an explod.
[State -1, the helper that reads the buttons]
type = Helper
trigger1 = !NumHelper(9005)
id = 9005
stateno = 9005
keyctrl = 1

[State -1, z was pressed]
type = Explod
triggerall = NumHelper(9005) && !IsHelper
trigger1 = Helper(9005), command = "z"
anim = 1
id = 9200
removetime = 3

[State -1, down is held]
type = Explod
triggerall = !NumExplod(9002)
trigger1 = Helper(9005), command = "down" || Helper(9005), command = "holddown"
trigger1 = Helper(9005), command != "fwd"
anim = 1
id = 9002
removetime = -1

[State -1, forward was pressed]
type = Explod
trigger1 = Helper(9005), command = "fwd"
anim = 1
id = 9006
removetime = 10

[State -1, forward and then z: a motion spelled in explods]
type = Explod
trigger1 = NumExplod(9006)
trigger1 = Helper(9005), command = "z"
anim = 1
id = 9106
removetime = 3

[State -1, asked of a helper that reads no buttons]
type = Explod
trigger1 = Helper(9777), command = "z"
anim = 1
id = 9300
removetime = 3

[State -1, a stand attack by the explod or the command]
type = ChangeState
value = 220
triggerall = NumExplod(9200) || command = "z"
trigger1 = statetype = S
trigger1 = ctrl

[State -1, a crouch attack by two explods]
type = ChangeState
value = 420
triggerall = NumExplod(9200)
triggerall = NumExplod(9002)
trigger1 = statetype != A
trigger1 = ctrl

[State -1, a special by the motion]
type = ChangeState
value = 1220
triggerall = NumExplod(9106)
trigger1 = ctrl

[State -1, a special by the motion and a button]
type = ChangeState
value = 1230
triggerall = NumExplod(9106) && NumExplod(9200)
trigger1 = ctrl

[State -1, by an explod of a helper that reads nothing]
type = ChangeState
value = 1240
triggerall = NumExplod(9300)
trigger1 = ctrl

[State -1, a command with an explod nobody makes]
type = ChangeState
value = 1250
triggerall = command = "y"
triggerall = NumExplod(9999)
trigger1 = ctrl

[State -1, the character's own decision]
type = ChangeState
value = 200
triggerall = AILevel > 0
trigger1 = random < 100

[State -1, for people only]
type = ChangeState
value = 200
triggerall = AILevel = 0
triggerall = command = "x"
triggerall = command != "holddown"
trigger1 = statetype = S
trigger1 = ctrl

[State -1, for the computer through a command nobody enters]
type = ChangeState
value = 210
triggerall = AILevel
triggerall = command = "ai_only"
trigger1 = ctrl

[State -1, to a state worked out later]
type = ChangeState
value = 200 + var(3)
triggerall = command = "x"
trigger1 = ctrl

[Statedef 200]
type = S
movetype = A
physics = S
juggle = 1
velset = 0, 0
ctrl = 0
anim = 200
poweradd = 10

[State 200, hit]
type = HitDef
trigger1 = AnimElem = 3
attr = S, NA
damage = 23, 2
guardflag = MA
hitflag = MAF

[State 200, cancel]
type = ChangeState
value = 210
trigger1 = command = "y"
trigger1 = movecontact

[State 200, end]
type = ChangeState
trigger1 = AnimTime = 0
value = 0
ctrl = 1

[Statedef 1000]
type = S
movetype = A
physics = N
anim = 1000
poweradd = -330

[State 1000, fire]
type = Projectile
trigger1 = Time = 12
attr = S, SP
damage = 60, 5
guardflag = MA
velocity = 4.5, 0
projanim = 1005

[State 1000, helper]
type = Helper
trigger1 = Time = 0
stateno = 1010

[State 1000, back]
type = CtrlSet
trigger1 = Time >= 40
value = 1

[State 1000, twice]
type = HitDef
trigger1 = AnimElem = 2
trigger2 = AnimElem = 5
attr = C, SA
damage = floor(10 * fvar(3))
guardflag = L
fall = 1
"#;

fn analysis() -> MoveAnalysis {
    analysis_of(STATES)
}

fn analysis_of(states: &str) -> MoveAnalysis {
    let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let mut cursor = StateFileCursor::new(TextFile::parse(states), true);
    while !builder.advance(&mut cursor, usize::MAX).unwrap() {}
    let mut states: CharacterStates = builder.finish();
    states.take_move_analysis()
}

/// Moves that need and spend power in the ways characters write it: as numbers, and as what
/// only the fight works out.
const POWER_STATES: &str = r#"
[Statedef -1]
[State -1, a need read]
type = ChangeState
value = 3000
triggerall = command = "x"
trigger1 = power >= 1000
[State -1, a need worked out]
type = ChangeState
value = 3100
triggerall = command = "y"
trigger1 = power >= var(3)

[Statedef 3000]
type = S
[State 3000, pay]
type = PowerAdd
trigger1 = Time = 0
value = -1000
[State 3000, gain]
type = PowerAdd
trigger1 = MoveHit = 1
value = 30

[Statedef 3100]
type = S
poweradd = -var(4)

[Statedef 3200]
type = S
[State 3200, pay what it says]
type = PowerAdd
trigger1 = Time = 0
value = -var(5)

[Statedef 3300]
type = S
[State 3300, all of it]
type = PowerSet
trigger1 = Time = 0
value = 0
"#;

#[test]
fn power_that_is_worked_out_as_the_fight_runs_is_unread_and_power_written_is_read() {
    let analysis = analysis_of(POWER_STATES);
    let [read] = to(&analysis, 3000)[..] else { panic!() };
    assert!(read.ways.iter().all(|way| way.least_power == 1000 && !way.power_unread));
    let [worked_out] = to(&analysis, 3100)[..] else {
        panic!()
    };
    assert!(worked_out
        .ways
        .iter()
        .all(|way| way.least_power == 0 && way.power_unread));
    let spent = |state: i32| {
        let summary = analysis.state(state).unwrap();
        (summary.power_spent, summary.power_unread)
    };
    // What a hit gives back is no cost.
    assert_eq!(spent(3000), (1000, false));
    assert_eq!(spent(3100), (0, true));
    assert_eq!(spent(3200), (0, true));
    assert_eq!(spent(3300), (0, true));
}

/// A drain of power and one of a held opponent's life written past what a whole number holds,
/// as characters write a cost meant to take everything.
const DRAINS_PAST_THE_RANGE: &str = r#"
[Statedef 3400]
type = S
[State 3400, drain the bar]
type = PowerAdd
trigger1 = Time = 0
value = -99999999999
[State 3400, and again]
type = PowerAdd
trigger1 = Time = 1
value = -99999999999
[State 3400, drain the one held]
type = TargetLifeAdd
trigger1 = Time = 0
value = -99999999999
"#;

#[test]
fn a_state_parameter_left_out_counts_as_not_written() {
    let read = analysis_of("[Statedef 200]\ntype = Q\npoweradd = -1000, 0\nanim = 200\n");
    let summary = read.states.iter().find(|state| state.number == 200).unwrap();
    assert_eq!((summary.power_add, summary.power_unread), (None, false));
    assert_eq!(summary.state_type, Some(StateType::Standing));
    assert_eq!(summary.animation, Some(200));
}

#[test]
fn a_drain_past_the_range_of_a_whole_number_is_read_as_the_most_one_holds() {
    let analysis = analysis_of(DRAINS_PAST_THE_RANGE);
    let summary = analysis.state(3400).unwrap();
    assert_eq!(summary.power_spent, i32::MAX);
    assert_eq!(summary.target_life_taken, i32::MAX);
}

fn to(analysis: &MoveAnalysis, destination: i32) -> Vec<&crate::CommandTransition> {
    let found = analysis.transitions.iter();
    found
        .filter(|transition| transition.destination == Some(destination))
        .collect()
}

#[test]
fn each_group_of_triggers_is_a_way_with_the_shared_lines_in_it() {
    let analysis = analysis();
    let supers = to(&analysis, 3000);
    let [super_move] = supers[..] else { panic!("{supers:?}") };
    assert_eq!(super_move.in_state, -1);
    let [from_standing, cancel, from_blocking] = &super_move.ways[..] else {
        panic!("{:?}", super_move.ways)
    };
    for way in &super_move.ways {
        assert_eq!(way.least_power, 1000);
        assert!(way.wants_a_command() && !way.unproven);
    }
    assert_eq!(from_standing.state_types, StateTypes::only(StateType::Standing));
    assert_eq!(from_standing.control, Some(true));
    assert!(!cancel.state_types.contains(StateType::Air) && cancel.state_types.contains(StateType::Crouching));
    assert!(cancel.after_contact);
    assert_eq!(cancel.not_in_states, [StateRange { low: 3000, high: 3049 }]);
    assert!(!cancel.allows_state(3010) && cancel.allows_state(200));
    assert_eq!(
        from_blocking.in_states,
        [
            StateRange { low: 1310, high: 1310 },
            StateRange { low: 1330, high: 1330 }
        ]
    );
}

#[test]
fn a_flag_set_anew_each_tick_is_replaced_by_what_sets_it() {
    let analysis = analysis();
    let specials = to(&analysis, 1000);
    let [special] = specials[..] else {
        panic!("{specials:?}")
    };
    let [with_control, cancel] = &special.ways[..] else {
        panic!("{:?}", special.ways)
    };
    assert!(!with_control.unproven && with_control.control == Some(true));
    assert!(!with_control.state_types.contains(StateType::Air));
    assert!(cancel.after_contact && cancel.allows_state(210) && cancel.allows_state(410));
    assert!(!cancel.allows_state(440) && !cancel.allows_state(1000));
}

#[test]
fn an_explod_a_command_makes_stands_for_the_command() {
    let analysis = analysis();
    let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
    let name = |wanted: &str| commands.names().iter().position(|name| name == wanted).unwrap() as u16;
    let wanted = |way: &crate::Requirements| -> Vec<u16> {
        let mut names: Vec<u16> = way
            .commands
            .iter()
            .filter(|need| need.wanted)
            .map(|need| need.name)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    };
    // By the explod or by the command: two ways, of the same command.
    let stands = to(&analysis, 220);
    let [stand] = stands[..] else { panic!("{stands:?}") };
    let [by_explod, by_command] = &stand.ways[..] else {
        panic!("{:?}", stand.ways)
    };
    assert_eq!(wanted(by_explod), [name("z")]);
    assert_eq!(by_explod.through_helpers, [9005]);
    assert!(by_explod.explods.is_empty());
    assert_eq!(wanted(by_command), [name("z")]);
    assert!(by_command.through_helpers.is_empty());
    // Two explods at once: the commands of both, each way the second is made.
    let crouches = to(&analysis, 420);
    let [crouch] = crouches[..] else { panic!("{crouches:?}") };
    let [pressed, held] = &crouch.ways[..] else {
        panic!("{:?}", crouch.ways)
    };
    assert_eq!(wanted(pressed), [name("z"), name("down")]);
    assert_eq!(wanted(held), [name("holddown"), name("z")]);
    let not_forward = mugen_commands::CommandNeed {
        name: name("fwd"),
        wanted: false,
    };
    assert!(pressed.commands.contains(&not_forward) && held.commands.contains(&not_forward));
    assert!(!pressed.state_types.contains(StateType::Air) && pressed.control == Some(true));
}

#[test]
fn an_explod_that_stands_for_no_command_is_not_read_as_one() {
    let analysis = analysis();
    // A step of a motion spelled in explods is made while another explod is out: its order
    // in time is not something commands true at once tell, alone or with a button.
    assert!(to(&analysis, 1220).is_empty());
    assert!(to(&analysis, 1230).is_empty());
    // A helper nobody made to read buttons hears no commands.
    assert!(to(&analysis, 1240).is_empty());
    // A way with a command of its own stays, unproven, as with anything not understood.
    let kept = to(&analysis, 1250);
    let [kept] = kept[..] else { panic!("{kept:?}") };
    assert!(kept.ways.iter().all(|way| way.unproven && way.wants_a_command()));
}

#[test]
fn a_variable_nobody_can_follow_leaves_the_way_unproven() {
    let analysis = analysis();
    let [other] = to(&analysis, 1100)[..] else { panic!() };
    assert!(other.ways.iter().all(|way| way.unproven));
}

#[test]
fn how_near_the_opponent_has_to_be_is_kept() {
    let stock_shaped = analysis_of(STATES);
    let [throw] = to(&stock_shaped, 800)[..] else { panic!() };
    let [way] = &throw.ways[..] else { panic!() };
    assert_eq!(way.opponent_within, Some(3.0));
    assert!(
        !way.unproven,
        "what it asks of the opponent's state is left to the fight"
    );
    assert_eq!(way.commands.len(), 2);
}

#[test]
fn what_only_the_computer_would_do_is_no_move_and_what_people_do_is() {
    let analysis = analysis();
    assert_eq!(analysis.controllers_asking_who_plays, 3);
    let to_200 = to(&analysis, 200);
    let [for_people] = to_200[..] else { panic!("{to_200:?}") };
    let [way] = &for_people.ways[..] else { panic!() };
    assert!(way.asks_who_plays && !way.unproven);
    assert!(way.commands.iter().any(|need| !need.wanted), "holddown has to be false");
    // The cancel written in state 200 leads to 210; the computer-only way to 210 doesn't exist.
    let to_210 = to(&analysis, 210);
    let [cancel] = to_210[..] else { panic!("{to_210:?}") };
    assert_eq!(cancel.in_state, 200);
    assert_eq!(cancel.ways[0].in_states, [StateRange { low: 200, high: 200 }]);
}

#[test]
fn a_destination_worked_out_later_is_unknown() {
    let analysis = analysis();
    assert_eq!(
        analysis.transitions.iter().filter(|t| t.destination.is_none()).count(),
        1
    );
}

#[test]
fn a_state_is_summed_up_with_its_hits_and_exits() {
    let analysis = analysis();
    let punch = analysis.state(200).unwrap();
    assert_eq!(punch.state_type, Some(StateType::Standing));
    assert_eq!(punch.move_type, Some(MoveType::Attack));
    assert_eq!(
        (punch.animation, punch.control, punch.power_add),
        (Some(200), Some(false), Some(10))
    );
    let [hit] = punch.hits[..] else { panic!() };
    assert_eq!(hit.when, Timing::AtElement(3));
    assert_eq!((hit.damage, hit.guard_damage), (Some(23), Some(2)));
    assert_eq!(Some(hit.attributes), HitAttributes::from_text("S, NA"));
    assert!(hit.guard_flags.standing && hit.guard_flags.crouching && hit.guard_flags.air);
    let [cancel, end] = punch.exits[..] else { panic!() };
    assert!(cancel.by_command && cancel.destination == Some(210));
    assert_eq!(
        (end.destination, end.when, end.by_command),
        (Some(0), Timing::AtAnimationEnd, false)
    );

    let special = analysis.state(1000).unwrap();
    assert_eq!(special.power_add, Some(-330));
    let [projectile] = special.projectiles[..] else {
        panic!()
    };
    assert_eq!(projectile.when, Timing::AtTime(12));
    assert_eq!((projectile.damage, projectile.velocity_x), (Some(60), Some(4.5)));
    assert_eq!(special.helper_states, [1010]);
    assert_eq!(special.control_back, Some(Timing::AtTime(40)));
    let [first, second] = special.hits[..] else { panic!() };
    assert_eq!((first.when, second.when), (Timing::AtElement(2), Timing::AtElement(5)));
    assert_eq!(first.damage, None, "worked out as the fight runs");
    assert!(first.knocks_down && first.guard_flags.crouching && !first.guard_flags.standing);
}

/// Four shots of one state: one whose course is all numbers from its player, one aimed from
/// where the opponent is, one whose speed is a variable's, and one fired only while a
/// variable says so.
const SHOTS: &str = r#"
[Statedef 1500]
type = S
movetype = A
[State 1500, written]
type = Projectile
trigger1 = Time = 5
offset = 40, -50
velocity = 4, -2
accel = 0, .1
projanim = 1510
[State 1500, aimed]
type = Projectile
trigger1 = Time = 6
postype = p2
velocity = 4
[State 1500, from a variable]
type = Projectile
trigger1 = Time = 7
velocity = var(3), 0
[State 1500, while a variable says]
type = Projectile
trigger1 = Time = 8
trigger1 = var(4) = 1
velocity = 4
"#;

#[test]
fn a_shot_flies_as_written_only_when_its_course_and_its_firing_are_numbers_from_its_player() {
    let analysis = analysis_of(SHOTS);
    let shots = &analysis.state(1500).unwrap().projectiles;
    let flies: Vec<bool> = shots.iter().map(|shot| shot.flies_as_written).collect();
    assert_eq!(flies, [true, false, false, false]);
}

/// An attack made standing or in the air, written as one test of either state type.
const EITHER_STANCE: &str = r#"
[Statedef -1]
[State -1, standing or up]
type = ChangeState
value = 250
triggerall = command = "z" && power >= 200
trigger1 = (statetype = S || statetype = A) && ctrl
"#;

#[test]
fn either_of_two_state_types_is_read_as_both() {
    let analysis = analysis_of(EITHER_STANCE);
    let [attack] = to(&analysis, 250)[..] else { panic!() };
    let [way] = &attack.ways[..] else {
        panic!("{:?}", attack.ways)
    };
    assert_eq!(
        way.state_types,
        StateTypes::only(StateType::Standing).union(StateTypes::only(StateType::Air)),
        "{way:?}"
    );
    assert!(!way.unproven, "{way:?}");
}

/// Explods and a helper with ids past where a 32-bit float tells whole numbers apart, each one
/// away from another, as characters number the explods that remember their buttons.
const LARGE_IDS: &str = r#"
[Statedef -1]
[State -1, the helper that reads the buttons]
type = Helper
trigger1 = !NumHelper(90000001)
id = 90000001
stateno = 9005
keyctrl = 1

[State -1, z was pressed]
type = Explod
trigger1 = Helper(90000001), command = "z"
anim = 1
id = 90000000
removetime = 3

[State -1, forward was pressed]
type = Explod
trigger1 = Helper(90000001), command = "fwd"
anim = 1
id = 90000016
removetime = 10

[State -1, forward and then z, one id past the one z makes]
type = Explod
trigger1 = NumExplod(90000016)
trigger1 = Helper(90000001), command = "z"
anim = 1
id = 90000001
removetime = 3

[State -1, by z]
type = ChangeState
value = 1300
triggerall = NumExplod(90000000)
trigger1 = ctrl

[State -1, by forward and then z]
type = ChangeState
value = 1310
triggerall = NumExplod(90000001)
trigger1 = ctrl

[State -1, by z asked of a helper one id away, which reads no buttons]
type = ChangeState
value = 1320
triggerall = Helper(90000000), command = "z"
trigger1 = ctrl
"#;

#[test]
fn ids_one_apart_stay_two_ids_however_large() {
    let analysis = analysis_of(LARGE_IDS);
    let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
    let z = commands.names().iter().position(|name| name == "z").unwrap() as u16;
    // The explod z makes stands for z, though a step of a motion is made with the next id.
    let by_z = to(&analysis, 1300);
    let [by_z] = by_z[..] else { panic!("{by_z:?}") };
    let [way] = &by_z.ways[..] else {
        panic!("{:?}", by_z.ways)
    };
    assert!(way.commands.iter().any(|need| need.name == z && need.wanted), "{way:?}");
    assert_eq!(way.through_helpers, [90000001]);
    // The step is a step, and not the explod one id before it.
    assert!(to(&analysis, 1310).is_empty());
    // The helper one id before the one that reads the buttons hears nothing.
    assert!(to(&analysis, 1320).is_empty());
}

/// Entries of a command file written as characters write them around a fight: asked only
/// while the round is fought, from control or from a run, near or far, of an opponent
/// standing or not.
const ENTRIES: &str = r#"
[Statedef -1]
[State -1, while the round is fought]
type = ChangeState
value = 600
triggerall = command = "x"
triggerall = RoundState = 2
trigger1 = statetype = S
trigger1 = ctrl

[State -1, only once the round is over]
type = ChangeState
value = 601
triggerall = command = "x"
triggerall = RoundState = 3
trigger1 = ctrl

[State -1, standing, of an opponent that isn't in the air]
type = ChangeState
value = 610
triggerall = command = "y"
trigger1 = statetype = S && ctrl
trigger1 = p2statetype != A

[State -1, of an opponent that attacks, in a line of its own and not]
type = ChangeState
value = 611
triggerall = command = "y"
trigger1 = ctrl
trigger1 = p2movetype = A && power >= 500

[State -1, from control or from a run]
type = ChangeState
value = 620
triggerall = command = "z"
trigger1 = ctrl || stateno = 100

[State -1, from control or from a run, that writes as it is worked out]
type = ChangeState
value = 621
triggerall = command = "z"
trigger1 = ctrl || var(3) := 1

[State -1, from control or from a run, without control]
type = ChangeState
value = 622
triggerall = command = "z"
trigger1 = ctrl || stateno = 100
trigger1 = !ctrl

[State -1, from control or from a run, with control asked as well]
type = ChangeState
value = 623
triggerall = command = "z"
triggerall = ctrl
trigger1 = ctrl || stateno = 100
trigger1 = var(9)

[State -1, far]
type = ChangeState
value = 630
triggerall = command = "x" && command = "holdfwd"
trigger1 = p2bodydist X > 30
trigger1 = ctrl

[State -1, no nearer than]
type = ChangeState
value = 631
triggerall = command = "x" && command = "holdfwd"
trigger1 = p2bodydist X >= 20
trigger1 = p2bodydist X <= 70
trigger1 = ctrl

[State -1, between two numbers]
type = ChangeState
value = 640
triggerall = command = "y" && command = "holdfwd"
trigger1 = p2bodydist X = [-10, 40)
trigger1 = ctrl

[State -1, not between two numbers]
type = ChangeState
value = 641
triggerall = command = "y" && command = "holdfwd"
trigger1 = p2bodydist X != [0, 40]
trigger1 = ctrl

[State -1, near or by a variable]
type = ChangeState
value = 650
triggerall = command = "z" && command = "holdfwd"
trigger1 = p2bodydist X < 20 || var(4)
trigger1 = ctrl

[State -1, near or far]
type = ChangeState
value = 651
triggerall = command = "z" && command = "holdfwd"
trigger1 = (p2bodydist X < 20) || (p2bodydist X > 60)
trigger1 = ctrl

[State -1, between axes]
type = ChangeState
value = 660
triggerall = command = "x" && command = "holddown"
trigger1 = p2dist X < 50
trigger1 = p2dist X >= -5
trigger1 = ctrl

[State -1, between bodies and between axes]
type = ChangeState
value = 661
triggerall = command = "x" && command = "holddown"
trigger1 = p2bodydist X < 20
trigger1 = p2dist X > 10
trigger1 = ctrl
"#;

/// The one way of the one transition to `destination` in `analysis`.
fn only_way(analysis: &MoveAnalysis, destination: i32) -> crate::Requirements {
    let transitions = to(analysis, destination);
    let [transition] = transitions[..] else {
        panic!("{transitions:?}")
    };
    let [way] = &transition.ways[..] else {
        panic!("{:?}", transition.ways)
    };
    way.clone()
}

#[test]
fn a_test_that_the_round_is_fought_asks_nothing() {
    let analysis = analysis_of(ENTRIES);
    let fought = only_way(&analysis, 600);
    assert!(!fought.unproven && fought.while_the_round_is_fought, "{fought:?}");
    assert_eq!(fought.control, Some(true));
    // Any other part of a round is not read: a way asked for there may pass or not.
    let over = only_way(&analysis, 601);
    assert!(over.unproven && !over.while_the_round_is_fought, "{over:?}");
}

#[test]
fn what_is_asked_of_the_opponents_state_is_marked() {
    let analysis = analysis_of(ENTRIES);
    let not_in_the_air = only_way(&analysis, 610);
    assert!(not_in_the_air.asks_of_the_opponents_state, "{not_in_the_air:?}");
    assert!(!not_in_the_air.unproven, "the fight sees the opponent: nothing unread");
    // Asked beside something else in one line, it is marked all the same, and the rest read.
    let attacking = only_way(&analysis, 611);
    assert!(
        attacking.asks_of_the_opponents_state && !attacking.unproven,
        "{attacking:?}"
    );
    assert_eq!(attacking.least_power, 500);
    // A way that asks nothing of the opponent isn't marked.
    assert!(!only_way(&analysis, 600).asks_of_the_opponents_state);
    let stock_shaped = analysis_of(STATES);
    let [throw] = to(&stock_shaped, 800)[..] else { panic!() };
    assert!(throw.ways.iter().all(|way| way.asks_of_the_opponents_state));
}

#[test]
fn control_or_something_else_passes_with_control_and_is_unread_without_it() {
    let analysis = analysis_of(ENTRIES);
    let either = only_way(&analysis, 620);
    assert!(either.unread_without_control && !either.unproven, "{either:?}");
    assert_eq!(either.control, None, "made from a run as well, which isn't read");
    assert!(either.in_states.is_empty(), "no way more for the run");
    // A line that writes a variable as it is worked out writes it however it comes out.
    let writes = only_way(&analysis, 621);
    assert!(writes.unproven && !writes.unread_without_control, "{writes:?}");
    // Without control, only the other side is left, and it isn't read.
    let without = only_way(&analysis, 622);
    assert!(without.unproven && !without.unread_without_control, "{without:?}");
    // With control asked anyway, the line passes, and the rest stays as read or unread as it
    // is.
    let with = only_way(&analysis, 623);
    assert!(with.unproven && !with.unread_without_control, "{with:?}");
    assert_eq!(with.control, Some(true));
}

#[test]
fn an_opponent_asked_farther_than_a_distance_is_read_as_a_least_distance() {
    let analysis = analysis_of(ENTRIES);
    let far = only_way(&analysis, 630);
    assert_eq!((far.opponent_beyond, far.opponent_within), (Some(30.0), None));
    assert!(!far.unproven, "{far:?}");
    let between = only_way(&analysis, 631);
    assert_eq!(
        (between.opponent_beyond, between.opponent_within),
        (Some(20.0), Some(70.0))
    );
    assert_eq!(between.distance_measure, DistanceMeasure::BetweenBodies);
    assert!(!between.unproven, "{between:?}");
}

#[test]
fn a_distance_between_two_numbers_is_read_as_both_bounds() {
    let analysis = analysis_of(ENTRIES);
    let between = only_way(&analysis, 640);
    assert_eq!(
        (between.opponent_beyond, between.opponent_within),
        (Some(-10.0), Some(40.0)),
        "signed, and a bound left out by its bracket is still the bound"
    );
    assert!(!between.unproven, "{between:?}");
    // Out of the two is one side or the other: not read.
    let outside = only_way(&analysis, 641);
    assert!(outside.unproven && !outside.asks_a_distance(), "{outside:?}");
}

#[test]
fn a_distance_inside_an_either_or_is_left_unread() {
    let analysis = analysis_of(ENTRIES);
    for destination in [650, 651] {
        let way = only_way(&analysis, destination);
        assert!(way.unproven && !way.asks_a_distance(), "{way:?}");
    }
}

#[test]
fn a_distance_between_axes_is_kept_apart_from_one_between_bodies() {
    let analysis = analysis_of(ENTRIES);
    let axes = only_way(&analysis, 660);
    assert_eq!(axes.distance_measure, DistanceMeasure::BetweenAxes);
    assert_eq!((axes.opponent_beyond, axes.opponent_within), (Some(-5.0), Some(50.0)));
    assert!(!axes.unproven, "{axes:?}");
    // Asked both ways at once, the first is read and the second left unread.
    let both = only_way(&analysis, 661);
    assert_eq!(both.distance_measure, DistanceMeasure::BetweenBodies);
    assert_eq!((both.opponent_beyond, both.opponent_within), (None, Some(20.0)));
    assert!(both.unproven, "{both:?}");
}

/// Negative states with what changes their player before and among a command file's entries.
const CHANGERS: &str = r#"
[Statedef -2]
[State -2, power back]
type = PowerAdd
trigger1 = var(5)
value = 5
[State -2, a sound]
type = PlaySnd
trigger1 = 1
value = 1, 0
[Statedef -1]
[State -1, control back]
type = CtrlSet
trigger1 = stateno = 52
value = 1
[State -1, a strike]
type = ChangeState
value = 200
trigger1 = command = "x"
[State -1, made by the character itself]
type = ChangeState
value = 300
trigger1 = var(1) = 2
[Statedef 0]
[State 0, wider]
type = Width
trigger1 = 1
value = 10
"#;

#[test]
fn what_changes_its_player_in_the_negative_states_is_listed_in_the_order_it_runs() {
    let analysis = analysis_of(CHANGERS);
    let listed: Vec<(i32, Changes, Option<i32>)> = analysis
        .negative_state_controllers
        .iter()
        .map(|controller| (controller.in_state, controller.changes, controller.destination))
        .collect();
    let power = Changes {
        power: true,
        ..Changes::NOTHING
    };
    let control = Changes {
        control: true,
        ..Changes::NOTHING
    };
    assert_eq!(
        listed,
        [
            (-2, power, None),
            (-1, control, None),
            (-1, Changes::EVERYTHING, Some(200)),
            (-1, Changes::EVERYTHING, Some(300)),
        ]
    );
    let made_by_itself = &analysis.negative_state_controllers[3];
    assert!(made_by_itself.changes_state && !made_by_itself.ways[0].wants_a_command());
    assert!(analysis.sets_its_width, "a width is set in state 0");
    assert!(!analysis_of(STATES).sets_its_width);
}

/// A character that reads its buttons through a helper and keeps a motion as explods, the
/// step forward made while the step down is out; and a plain button read as a command.
const MOTION_STATES: &str = r#"
[Statedef -1]
[State -1, the helper that reads the buttons]
type = Helper
trigger1 = !NumHelper(9005)
id = 9005
stateno = 9005
keyctrl = 1

[State -1, down was pressed]
type = Explod
trigger1 = Helper(9005), command = "down"
anim = 1
id = 9002
removetime = 10

[State -1, forward after down]
type = Explod
trigger1 = NumExplod(9002)
trigger1 = Helper(9005), command = "fwd"
anim = 1
id = 9006
removetime = 10

[State -1, x was pressed]
type = Explod
trigger1 = Helper(9005), command = "x"
anim = 1
id = 9200
removetime = 3

[State -1, a special by the motion and x]
type = ChangeState
value = 1000
triggerall = NumExplod(9006) && NumExplod(9200)
trigger1 = statetype = S
trigger1 = ctrl
trigger2 = statetype = S
trigger2 = ctrl
trigger3 = movecontact
trigger3 = stateno = [200, 299]

[State -1, the computer's own]
type = ChangeState
value = 1010
triggerall = AILevel > 0
triggerall = NumExplod(9006)
trigger1 = ctrl

[State -1, a super by the motion and x, with power, near]
type = ChangeState
value = 3000
triggerall = NumExplod(9006) && NumExplod(9200)
triggerall = power >= 1000
trigger1 = statetype != A
trigger1 = ctrl
trigger1 = p2bodydist X < 40

[State -1, x by itself]
type = ChangeState
value = 200
triggerall = command = "x"
trigger1 = ctrl
"#;

fn unreached_to(analysis: &MoveAnalysis, destination: i32) -> Option<&crate::UnreachedEntry> {
    analysis.unreached.iter().find(|entry| entry.destination == destination)
}

#[test]
fn an_entry_lost_to_a_motion_kept_in_explods_is_kept_as_unreached() {
    let analysis = analysis_of(MOTION_STATES);
    assert!(to(&analysis, 1000).is_empty(), "no buttons read for it");
    let special = unreached_to(&analysis, 1000).expect("kept as unreached");
    assert!(special.asks_a_motion_step && special.in_state == -1);
    // The same way written twice is kept once, beside the one after a hit.
    assert_eq!(special.ways.len(), 2, "{:?}", special.ways);
    assert!(special.ways.iter().all(|way| way.explods.is_empty()));
    assert!(analysis.reads_motions_in_explods());
    // What buttons are read for is no unreached entry.
    assert!(!to(&analysis, 200).is_empty() && unreached_to(&analysis, 200).is_none());
    // A helper that reads nothing loses its entry too, though to no motion.
    let stock_like = analysis_of(STATES);
    let by_nothing = unreached_to(&stock_like, 1240).expect("kept as unreached");
    assert!(!by_nothing.asks_a_motion_step);
    assert!(unreached_to(&stock_like, 1220).is_some_and(|entry| entry.asks_a_motion_step));
    assert!(analysis_of(POWER_STATES).unreached.is_empty());
}

#[test]
fn an_unreached_entry_keeps_what_else_it_asks() {
    let analysis = analysis_of(MOTION_STATES);
    let super_move = unreached_to(&analysis, 3000).expect("kept as unreached");
    let [way] = &super_move.ways[..] else {
        panic!("{:?}", super_move.ways)
    };
    assert_eq!(way.least_power, 1000);
    assert_eq!(way.opponent_within, Some(40.0));
    assert_eq!(way.control, Some(true));
    assert!(!way.state_types.contains(StateType::Air) && way.state_types.contains(StateType::Standing));
    let special = unreached_to(&analysis, 1000).expect("kept as unreached");
    let after_a_hit = special
        .ways
        .iter()
        .find(|way| way.after_contact)
        .expect("the way after a hit");
    assert!(after_a_hit.allows_state(250) && !after_a_hit.allows_state(0));
}

#[test]
fn an_entry_that_asks_who_plays_is_never_unreached() {
    let analysis = analysis_of(MOTION_STATES);
    assert!(unreached_to(&analysis, 1010).is_none());
    assert!(to(&analysis, 1010).is_empty());
}

/// A move for a person who fights the computer, as a game writes one, and one that only a
/// character's own computer player would make.
const FIGHT_KIND_STATES: &str = r#"
[Statedef -1]
[State -1, against the computer]
type = ChangeState
value = 300
triggerall = command = "x"
trigger1 = AILevel = 0 && enemy, AILevel > 0
[State -1, its own computer player]
type = ChangeState
value = 310
triggerall = command = "y"
trigger1 = AILevel > 0
[Statedef 300]
type = S
[State 300, 1]
type = Null
trigger1 = 0
[Statedef 310]
type = S
[State 310, 1]
type = Null
trigger1 = 0
"#;

#[test]
fn what_asks_who_plays_the_enemy_is_a_move_nobody_can_prove() {
    let analysis = analysis_of(FIGHT_KIND_STATES);
    assert_eq!(analysis.controllers_asking_who_plays, 2);
    let against_the_computer = to(&analysis, 300);
    let [against_the_computer] = against_the_computer[..] else {
        panic!("{against_the_computer:?}")
    };
    let [way] = &against_the_computer.ways[..] else {
        panic!()
    };
    // The files don't say what kind of fight it will be: it is told who plays whom.
    assert!(way.asks_who_plays && way.unproven && way.wants_a_command());
    assert!(way.asks_what_kind_of_fight);
    let asked_alone = self::analysis();
    assert!(
        asked_alone
            .transitions
            .iter()
            .flat_map(|transition| &transition.ways)
            .all(|way| !way.asks_what_kind_of_fight),
        "asked of its own side alone, it is no such question"
    );
    assert!(to(&analysis, 310).is_empty(), "asked alone it is answered 0, as ever");
}

/// A punch gated through `var(10)` on two people playing, with `negative_two` saying
/// how the variable is written.
fn gated_punch(negative_two: &str) -> MoveAnalysis {
    analysis_of(&format!(
        r#"
{negative_two}
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = "x"
triggerall = var(10)
trigger1 = statetype = S && ctrl
[Statedef 200]
type = S
[State 200, 1]
type = Null
trigger1 = 0
"#
    ))
}

#[test]
fn a_gate_on_who_plays_through_a_variable_is_followed_however_the_variable_is_written() {
    let cleared_then_set = gated_punch(
        r#"[Statedef -2]
[State -2, cleared]
type = VarSet
trigger1 = 1
v = 10
value = 0
[State -2, between people]
type = VarSet
trigger1 = !AILevel && !(enemy, AILevel)
v = 10
value = 1"#,
    );
    let [punch] = to(&cleared_then_set, 200)[..] else {
        panic!()
    };
    let [way] = &punch.ways[..] else { panic!() };
    // Set anew each tick: what sets it is the way's own, who plays among it.
    assert_eq!(way.roles.at(0, 0), Some(true));
    assert_eq!(way.roles.at(8, 0), Some(false), "shut to the computer");
    assert!(way.role_tests.is_empty() && !way.role_unresolved);
    let set_once = gated_punch(
        r#"[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = !AILevel && !(enemy, AILevel)
v = 10
value = 1"#,
    );
    let value_holds_it = gated_punch(
        r#"[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = 1
v = 10
value = !AILevel && !(enemy, AILevel)"#,
    );
    for analysis in [set_once, value_holds_it] {
        let [punch] = to(&analysis, 200)[..] else { panic!() };
        let [way] = &punch.ways[..] else { panic!() };
        // What it holds is what the fight wrote: read of the fight's own variable.
        assert_eq!(way.role_tests, vec![crate::VariableTest::set(10)], "{way:?}");
        assert!(way.roles.always() && !way.role_unresolved);
        let entries = analysis
            .negative_state_controllers
            .iter()
            .filter(|entry| entry.destination == Some(200));
        for entry in entries {
            let set = [crate::VariableTest::set(10)];
            assert!(entry
                .ways
                .iter()
                .all(|way| way.role_tests == set && way.flags.is_empty()));
        }
    }
    // A variable read some other way than as a flag can't be settled, and one nobody writes by
    // who plays is as it was.
    let compared = analysis_of(
        r#"
[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = !(enemy, AILevel)
v = 10
value = 1
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = "x"
triggerall = var(10) = 2 || var(11) = 3
trigger1 = ctrl
[Statedef 200]
type = S
"#,
    );
    let [punch] = to(&compared, 200)[..] else { panic!() };
    assert!(punch.ways.iter().all(|way| way.role_unresolved), "{:?}", punch.ways);
    // Compared with a number, it is its player's to see held, as a flag is.
    let mode = analysis_of(
        r#"
[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = !(enemy, AILevel)
v = 11
value = 2
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = "x"
triggerall = var(11) = 2
trigger1 = ctrl
[Statedef 200]
type = S
"#,
    );
    let [punch] = to(&mode, 200)[..] else { panic!() };
    let [way] = &punch.ways[..] else { panic!() };
    let in_the_mode = crate::VariableTest {
        variable: crate::OwnVariable {
            kind: crate::VariableKind::Int,
            index: 11,
        },
        comparison: crate::Comparison::Equal,
        value: 2.0,
    };
    assert_eq!(way.role_tests, vec![in_the_mode]);
    assert!(!way.role_unresolved);
    // One whose index is worked out as the fight runs is no link that can be shown.
    let by_expression = analysis_of(
        r#"
[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = !(enemy, AILevel)
v = 11
value = 2
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = "x"
triggerall = var(var(3)) = 2
trigger1 = ctrl
[Statedef 200]
type = S
"#,
    );
    let [punch] = to(&by_expression, 200)[..] else { panic!() };
    assert!(
        punch.ways.iter().all(|way| way.unproven && !way.role_unresolved),
        "{:?}",
        punch.ways
    );
}

/// A change of state's `ctrl` is read as a whole number, its fraction dropped: below 0 it
/// leaves control as it is, 0 takes it, any other number gives it, and one worked out as the
/// fight runs stays unread.
#[test]
fn a_change_of_states_ctrl_keeps_sets_or_leaves_control_unread() {
    use crate::ControlAfter::{Keeps, Sets, Unread};
    let change =
        |ctrl: &str| format!("[State -1, go]\ntype = ChangeState\nvalue = 200\ntrigger1 = command = \"x\"\n{ctrl}");
    let file = [
        "[Statedef -1]\n".to_string(),
        change(""),
        change("ctrl = -1\n"),
        change("ctrl = -0.5\n"),
        change("ctrl = 0\n"),
        change("ctrl = 2\n"),
        change("ctrl = 0.7\n"),
        change("ctrl = var(3)\n"),
    ]
    .concat();
    let after: Vec<_> = analysis_of(&file)
        .negative_state_controllers
        .iter()
        .map(|controller| controller.control_after)
        .collect();
    assert_eq!(
        after,
        [Keeps, Keeps, Sets(false), Sets(false), Sets(true), Sets(false), Unread]
    );
}

/// A hit lifts whoever it hits off the ground with any `ground.velocity` y but 0, down as
/// much as up, and then holds no one standing; one that isn't a number may lift.
#[test]
fn a_hit_with_any_ground_velocity_y_but_0_lifts_whoever_it_hits() {
    let hit = |velocity: &str| format!("[State 200, hit]\ntype = HitDef\ntrigger1 = 1\nattr = S, NA\n{velocity}");
    let file = [
        "[Statedef 200]\nmovetype = A\n".to_string(),
        hit(""),
        hit("ground.velocity = -4\n"),
        hit("ground.velocity = -4, 0\n"),
        hit("ground.velocity = -4, -3\n"),
        hit("ground.velocity = -4, 2\n"),
        hit("ground.velocity = 0, var(1)\n"),
    ]
    .concat();
    let analysis = analysis_of(&file);
    let held: Vec<bool> = analysis
        .state(200)
        .unwrap()
        .hits
        .iter()
        .map(|hit| hit.holds_them_standing)
        .collect();
    assert_eq!(held, [true, true, true, false, false, false]);
}
