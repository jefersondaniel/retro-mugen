//! The controls of [`WindowMeasurement`]: small characters whose state a command of theirs names
//! as the opponent's, held there in each of the ways that aren't a finishing window, and one that
//! is. Only the last is measured a window, and its finishing move a finisher of it.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, MoveCatalog, MoveCatalogInput, PlayerConstants};
use mugen_commands::CommandList;
use mugen_geometry::Size;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use mugen_expressions::cell;

use super::move_probe::DUMMY;
use super::rehearsal_room::RehearsalRoom;
use super::{put_in_own_state, HeldRun, Placement, WindowMeasurement, WindowReport, PRESS_AFTER_TICKS};

const GAME_WIDTH: u32 = 320;
const GAME_HEIGHT: u32 = 240;
/// The state the controls' finishing move names as the opponent's, and the move's own; the
/// state of a move that names it too and only plays while the window runs its course; and that
/// of a finishing move made from a band of distance between axes, and the band.
const WINDOW: i32 = 7010;
const FINISHER: i32 = 3000;
const HARMLESS: i32 = 3001;
const FROM_AXES: i32 = 3002;
/// The state of a finishing move that reaches only a body touching its player's.
const SHORT: i32 = 3003;
/// The state of a finishing move whose strike reaches the middle of the band below
/// [`BAND_WITHIN`] that its command allows, between the bodies, and not the band's far edge.
const MIDDLE_REACH: i32 = 3004;
const BAND_WITHIN: i32 = 100;
/// The least distance between bodies a way asking no most allows.
const BAND_BEYOND: i32 = 20;
const AXES_BEYOND: i32 = 100;
const AXES_WITHIN: i32 = 110;
/// A state of the control after the window, where one has one.
const AFTER_THE_WINDOW: i32 = 7011;
/// How many player-ticks a step of a game's rehearsal job runs (`retro-mugen-game`'s
/// `REHEARSAL_STEP_PLAYER_TICKS`).
const THE_JOBS_STEP: u32 = 2048;
/// When the real window's opponent is taken to another state of it, and dies there.
const REAL_WINDOW_HOLDS: u32 = 151;
const REAL_WINDOW_KILLS: u32 = REAL_WINDOW_HOLDS + 20;

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
attack = 100
defence = 100
airjuggle = 15
fall.defence_up = 50
liedown.time = 60
[Size]
ground.back = 15
ground.front = 16
height = 60
air.back = 12
air.front = 12
[Velocity]
walk.fwd = 2.4
walk.back = -2.2
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

/// Buttons, and the moves on them made standing free with the opponent in the window: the
/// finishing move, one that does nothing to it, and a finishing move made from a band of
/// distance between the two axes.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
time = 1
[Command]
name = \"a\"
command = a
time = 1
[Command]
name = \"b\"
command = b
time = 1
[Statedef -1]
[State -1, finisher]
type = ChangeState
value = 3000
triggerall = command = \"x\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
[State -1, harmless]
type = ChangeState
value = 3001
triggerall = command = \"y\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
[State -1, from the axes]
type = ChangeState
value = 3002
triggerall = command = \"a\"
triggerall = p2stateno = 7010
triggerall = p2dist x > 100
triggerall = p2dist x < 110
trigger1 = statetype = S
trigger1 = ctrl
[State -1, short]
type = ChangeState
value = 3003
triggerall = command = \"b\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
";

/// Standing, being hit, the finishing moves, which take whatever life is left of whoever they
/// reach, and the move that only stands a second.
const STANDING_AND_FINISHER: &str = "\
[Statedef 0]
type = S
movetype = I
physics = S
ctrl = 1
anim = 0
[State 0, nothing]
type = Null
trigger1 = 0
[Statedef 5000]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 5000, nothing]
type = Null
trigger1 = 0
[Statedef 3000]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 3000, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.type = High
ground.hittime = 20
ground.velocity = 0
[State 3000, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 3001]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 3001, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 3002]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 3002, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.type = High
ground.hittime = 20
ground.velocity = 0
[State 3002, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 3003]
type = S
movetype = A
physics = S
ctrl = 0
anim = 201
[State 3003, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.type = High
ground.hittime = 20
ground.velocity = 0
[State 3003, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 3004]
type = S
movetype = A
physics = S
ctrl = 0
anim = 202
[State 3004, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.type = High
ground.hittime = 20
ground.velocity = 0
[State 3004, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -80, 200, 0
0,0, 0,0, -1
[Begin Action 201]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -80, 30, 0
0,0, 0,0, -1
[Begin Action 202]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -80, 90, 0
0,0, 0,0, -1
";

/// A dizzy stun: control comes back after two seconds.
const DIZZY: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, wakes]
type = ChangeState
trigger1 = Time = 120
value = 0
ctrl = 1
";

/// A hold that lets go once the opponent stands idle, before a lethal step it would come to.
const LETS_GO_WHEN_IDLE: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, lets go]
type = SelfState
trigger1 = Time > 30 && p2movetype = I && p2stateno = 0
value = 0
ctrl = 1
[State 7010, on]
type = ChangeState
trigger1 = Time = 150
value = 7011
[Statedef 7011]
type = S
movetype = H
physics = S
ctrl = 0
[State 7011, dies]
type = LifeAdd
trigger1 = Time = 20
value = -9999
";

/// A knock-down its fighter gets up from.
const KNOCK_DOWN: &str = "\
[Statedef 7010]
type = L
movetype = H
physics = N
ctrl = 0
anim = 0
[State 7010, gets up]
type = ChangeState
trigger1 = Time = 60
value = 7011
[Statedef 7011]
type = S
movetype = I
physics = S
ctrl = 0
[State 7011, up]
type = ChangeState
trigger1 = Time = 20
value = 0
ctrl = 1
";

/// A held state that starts itself again for ever.
const RESTARTS: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, again]
type = ChangeState
trigger1 = Time = 100
value = 7010
";

/// A throw's hold of its victim, lethal only once the attacker follows up with the finishing
/// move; let go otherwise.
const HELD_THROW: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, followed up]
type = LifeAdd
trigger1 = p2stateno = 3000
value = -9999
absolute = 1
[State 7010, let go]
type = ChangeState
trigger1 = Time = 150
value = 0
ctrl = 1
";

/// A finishing window: held at two points of life, then a state that takes the rest.
const REAL_WINDOW: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, held]
type = LifeSet
trigger1 = Time = 0
value = 2
[State 7010, time is up]
type = ChangeState
trigger1 = Time = 150
value = 7011
[Statedef 7011]
type = S
movetype = H
physics = S
ctrl = 0
[State 7011, dies]
type = LifeAdd
trigger1 = Time = 20
value = -9999
";

/// The control whose window is written as `window`, its catalog in it.
fn control(window: &str) -> CharacterData {
    control_with(COMMANDS, window)
}

/// The same, with `commands` for its command file.
fn control_with(commands: &str, window: &str) -> CharacterData {
    let command_file = TextFile::parse(commands);
    let commands = CommandList::from_text(&command_file, mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let states = format!("{STANDING_AND_FINISHER}{window}");
    for file in [TextFile::parse(&states), command_file] {
        let mut cursor = StateFileCursor::new(file, true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    let mut character = CharacterData::new(
        Size::new(GAME_WIDTH, GAME_HEIGHT),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap();
    let input = MoveCatalogInput::of(&mut character, GAME_WIDTH);
    character.moves = MoveCatalog::build(&input);
    character
}

fn measured(window: &str) -> WindowReport {
    measured_of(&control(window))
}

fn measured_of(character: &CharacterData) -> WindowReport {
    let mut measurement = WindowMeasurement::new(character, &character.moves, GAME_WIDTH);
    measurement.run_to_the_end(character, &character.moves);
    measurement.report().clone()
}

/// The run of the window, the only candidate.
fn window_run(report: &WindowReport) -> &HeldRun {
    assert!(report.stood_ready);
    assert_eq!(report.windows.len(), 1);
    let run = &report.windows[0];
    assert_eq!(run.window, WINDOW);
    run
}

#[test]
fn the_state_a_command_names_as_the_opponents_is_the_candidate() {
    let character = control(REAL_WINDOW);
    assert_eq!(character.moves.window_candidates(), [WINDOW]);
    let naming: Vec<i32> = (character.moves.ways_naming(WINDOW))
        .map(|naming| character.moves.moves()[naming.move_index as usize].state)
        .collect();
    assert_eq!(naming.len(), 4, "{naming:?}");
    for state in [FINISHER, HARMLESS, FROM_AXES, SHORT] {
        assert!(naming.contains(&state), "{naming:?}");
    }
    assert_eq!(character.moves.ways_naming(AFTER_THE_WINDOW).count(), 0);
}

/// The place in `character`'s catalog of the move whose state is `state`.
fn move_of(character: &CharacterData, state: i32) -> u16 {
    let moves = character.moves.moves();
    moves
        .iter()
        .position(|profile| profile.state == state)
        .expect("the move") as u16
}

/// The run of the move whose state is `state`, in `report`.
fn run_of<'a>(report: &'a WindowReport, character: &CharacterData, state: i32) -> &'a super::FinisherRun {
    let index = move_of(character, state);
    let mut runs = report.finishers.iter().filter(|tried| tried.move_index == index);
    runs.next().expect("the move was tried")
}

/// The same button, its finishing move asking nothing of the opponent's state.
const COMMANDS_ASKING_NOTHING: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, finisher]
type = ChangeState
value = 3000
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

#[test]
fn a_character_whose_commands_name_no_state_of_the_opponents_pays_nothing() {
    let character = control_with(COMMANDS_ASKING_NOTHING, REAL_WINDOW);
    assert!(character.moves.window_candidates().is_empty());
    let mut measurement = WindowMeasurement::new(&character, &character.moves, GAME_WIDTH);
    assert!(measurement.is_over(), "nothing to measure");
    assert!(measurement.advance(&character, &character.moves, THE_JOBS_STEP));
    assert_eq!(measurement.report().spent(), 0, "no fight was made");
    assert_eq!(measurement.report().fights_started, 0);
    assert!(measurement.into_facts().is_empty());
}

#[test]
fn a_dizzy_stun_gives_control_back_and_is_no_window() {
    let report = measured(DIZZY);
    let run = window_run(&report);
    assert!(!run.is_a_window(report.rest_state));
    assert!(run.control_back.is_some() && run.death.is_none());
    assert!(report.finishers.is_empty());
}

#[test]
fn a_hold_that_lets_go_of_an_idle_opponent_is_no_window() {
    let report = measured(LETS_GO_WHEN_IDLE);
    let run = window_run(&report);
    assert!(!run.is_a_window(report.rest_state));
    assert!(run.control_back.is_some() && run.death.is_none());
    assert!(!run.opponent_states.contains(&AFTER_THE_WINDOW));
}

#[test]
fn a_knock_down_its_fighter_gets_up_from_is_no_window() {
    let report = measured(KNOCK_DOWN);
    let run = window_run(&report);
    assert!(!run.is_a_window(report.rest_state));
    assert!(run.control_back.is_some());
    assert_eq!(run.opponent_states, vec![WINDOW, AFTER_THE_WINDOW, 0]);
}

#[test]
fn a_held_state_that_starts_again_for_ever_is_no_window() {
    let report = measured(RESTARTS);
    let run = window_run(&report);
    assert!(!run.is_a_window(report.rest_state));
    assert!(run.control_back.is_none() && run.death.is_none());
    assert_eq!(run.ticks, super::MOST_WINDOW_TICKS);
}

#[test]
fn a_held_throw_lethal_only_after_the_follow_up_is_no_window() {
    let report = measured(HELD_THROW);
    let run = window_run(&report);
    assert!(!run.is_a_window(report.rest_state));
    assert!(run.control_back.is_some() && run.death.is_none());
}

#[test]
fn a_real_window_is_measured_and_its_finishing_move_comes_out() {
    let report = measured(REAL_WINDOW);
    let run = window_run(&report);
    assert!(run.is_a_window(report.rest_state));
    let death = run.death.expect("it dies");
    assert_eq!(death.state, AFTER_THE_WINDOW);
    assert_eq!(run.opponent_states, vec![WINDOW, AFTER_THE_WINDOW]);
    assert_eq!(run.subject_states, vec![report.rest_state]);
    // From where they started, the first placement tried for a way that asks no distance.
    let character = control(REAL_WINDOW);
    let finisher = run_of(&report, &character, FINISHER);
    assert_eq!(finisher.placement, Placement::WhereTheyStarted);
    assert!(finisher.came_out.is_some());
    assert!(finisher.run.subject_states.contains(&FINISHER));
    assert_eq!(report.kind_of(finisher), super::FinisherKind::Kills);
    // What the catalog keeps of it.
    let facts = report.facts();
    let [window] = facts.windows[..] else {
        panic!("one window: {facts:?}")
    };
    assert_eq!(window.state, WINDOW);
    assert_eq!(window.held_in_it as u32, REAL_WINDOW_HOLDS);
    assert_eq!(window.dies_after as u32, REAL_WINDOW_KILLS);
    let kept = facts
        .finisher(WINDOW, finisher.move_index)
        .expect("the finisher is kept");
    assert_eq!(kept.stance, mugen_characters::Stance::Standing);
    assert!(kept.entered_after as u32 <= finisher.came_out.unwrap() - PRESS_AFTER_TICKS);
    let died_after = kept.opponent_died_after.expect("it takes the opponent's life");
    assert!(
        died_after as u32 + finisher.came_out.unwrap() < REAL_WINDOW_KILLS,
        "sooner than the window would have"
    );
}

#[test]
fn a_way_that_only_plays_while_the_window_runs_its_course_is_no_finisher() {
    let character = control(REAL_WINDOW);
    let report = measured_of(&character);
    let harmless = run_of(&report, &character, HARMLESS);
    assert!(harmless.came_out.is_some(), "its state is entered");
    let death = harmless.run.death.expect("the opponent dies all the same");
    assert_eq!(death.tick, REAL_WINDOW_KILLS, "when the window would have");
    assert_eq!(report.kind_of(harmless), super::FinisherKind::ChangesNothing);
    let facts = report.facts();
    assert_eq!(facts.finisher(WINDOW, harmless.move_index), None, "{facts:?}");
}

#[test]
fn a_way_asking_a_distance_between_axes_is_kept_between_axes() {
    let character = control(REAL_WINDOW);
    let report = measured_of(&character);
    let tried = run_of(&report, &character, FROM_AXES);
    assert!(
        matches!(tried.placement, Placement::BetweenAxes(_)),
        "{:?}",
        tried.placement
    );
    assert!(tried.came_out.is_some(), "it comes out from the middle of its band");
    let kept = report
        .facts()
        .finisher(WINDOW, tried.move_index)
        .copied()
        .expect("a finisher");
    let pressed_at = kept.pressed_at as i32;
    assert!(
        pressed_at > AXES_BEYOND && pressed_at < AXES_WITHIN,
        "pressed {pressed_at} apart, as its band reads distance"
    );
}

#[test]
fn a_way_that_changes_nothing_from_where_they_stood_is_tried_again_touching() {
    let character = control(REAL_WINDOW);
    let report = measured_of(&character);
    let index = move_of(&character, SHORT);
    let tried: Vec<_> = report
        .finishers
        .iter()
        .filter(|tried| tried.move_index == index)
        .collect();
    let [from_where_they_stood, touching] = tried[..] else {
        panic!("tried from both placements: {tried:?}")
    };
    assert_eq!(from_where_they_stood.placement, Placement::WhereTheyStarted);
    assert_eq!(
        report.kind_of(from_where_they_stood),
        super::FinisherKind::ChangesNothing
    );
    assert_eq!(touching.placement, Placement::Touching);
    assert_eq!(report.kind_of(touching), super::FinisherKind::Kills);
    let kept = report
        .facts()
        .finisher(WINDOW, index)
        .copied()
        .expect("kept from touching");
    assert!(kept.pressed_at.abs() <= 1, "pressed touching: {}", kept.pressed_at);
}

/// A command file whose `count` moves each name the window, each on a button and direction of
/// its own, and each the finishing move.
fn many_finishers(count: usize) -> String {
    let directions = ["", "F, ", "B, ", "D, ", "U, ", "DF, ", "DB, ", "UF, ", "UB, "];
    let buttons = ["x", "y", "z", "a", "b", "c"];
    let commands: Vec<String> = (0..count)
        .map(|place| {
            let direction = directions[place % directions.len()];
            let button = buttons[place / directions.len() % buttons.len()];
            format!("{direction}{button}")
        })
        .collect();
    moves_naming_the_window(&commands, &vec![FINISHER; count])
}

/// A command file with a move for each of `states`, in order, on the command of `commands` in
/// the same place, each naming the window.
fn moves_naming_the_window(commands: &[String], states: &[i32]) -> String {
    let mut written = String::new();
    let mut entries = String::from("[Statedef -1]\n");
    for (place, (command, state)) in commands.iter().zip(states).enumerate() {
        written += &format!("[Command]\nname = \"move {place}\"\ncommand = {command}\ntime = 15\n");
        entries += &format!(
            "[State -1, move {place}]\ntype = ChangeState\nvalue = {state}\ntriggerall = command = \"move {place}\"\n\
             triggerall = p2stateno = 7010\ntrigger1 = statetype = S\ntrigger1 = ctrl\n"
        );
    }
    written + &entries
}

#[test]
fn a_finishing_move_after_more_moves_that_make_no_attack_than_the_budget_is_still_tried() {
    // Moves that only stand, on motions, more of them than the budget tries; then the finishing
    // move, last in the catalog, on a button none of them ends in alone.
    let directions = ["F, ", "B, ", "D, ", "U, ", "DF, ", "DB, ", "UF, ", "UB, "];
    let buttons = ["y", "z", "a", "b"];
    let mut commands: Vec<String> = buttons
        .iter()
        .flat_map(|button| directions.iter().map(move |direction| format!("{direction}{button}")))
        .take(super::MOST_FINISHER_TRIALS + 6)
        .collect();
    let mut states = vec![HARMLESS; commands.len()];
    commands.push("x".to_string());
    states.push(FINISHER);
    let character = control_with(&moves_naming_the_window(&commands, &states), REAL_WINDOW);
    let report = measured_of(&character);
    assert!(report.left_out > 0, "the budget cuts some ways");
    let index = move_of(&character, FINISHER);
    let facts = report.facts();
    let kept = facts
        .finisher(WINDOW, index)
        .expect("the finishing move is tried and kept");
    assert!(kept.opponent_died_after.is_some());
}

/// A finishing window whose own course hangs on how near the other stands: it ends sooner with
/// the other touching.
const TIMED_BY_DISTANCE: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, held]
type = LifeSet
trigger1 = Time = 0
value = 2
[State 7010, sooner when touched]
type = ChangeState
trigger1 = Time = 60 && p2bodydist x < 8
value = 7011
[State 7010, time is up]
type = ChangeState
trigger1 = Time = 150
value = 7011
[Statedef 7011]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7011, dies]
type = LifeAdd
trigger1 = Time = 20
value = -9999
";

#[test]
fn a_press_tried_nearer_is_set_beside_a_run_from_as_near() {
    let character = control(TIMED_BY_DISTANCE);
    let report = measured_of(&character);
    let index = move_of(&character, HARMLESS);
    let tried: Vec<_> = report
        .finishers
        .iter()
        .filter(|tried| tried.move_index == index)
        .collect();
    let touching = tried
        .iter()
        .find(|tried| tried.placement == Placement::Touching)
        .expect("the harmless move, changing nothing from where they stood, is tried touching");
    assert!(touching.came_out.is_some());
    let control = report
        .unattended(WINDOW, Placement::Touching)
        .expect("a control from touching");
    let from_where_they_stood = report
        .unattended(WINDOW, Placement::WhereTheyStarted)
        .expect("the window's run");
    assert_ne!(
        control.death, from_where_they_stood.death,
        "the window ends sooner touching"
    );
    assert_eq!(report.kind_of(touching), super::FinisherKind::ChangesNothing);
    assert_eq!(report.facts().finisher(WINDOW, index), None);
}

#[test]
fn a_character_with_more_ways_than_its_budget_tries_the_first_and_counts_the_rest() {
    const WAYS: usize = 40;
    let character = control_with(&many_finishers(WAYS), REAL_WINDOW);
    let naming = character.moves.ways_naming(WINDOW).count();
    assert!(naming > super::MOST_FINISHER_TRIALS, "{naming} ways name the window");
    let report = measured_of(&character);
    assert!(report.finishers.len() <= super::MOST_FINISHER_TRIALS);
    assert!(report.left_out > 0, "what wasn't tried is counted");
    assert!(report.spent() <= super::MOST_WINDOW_PLAYER_TICKS + THE_JOBS_STEP);
    // The same ways on every host: the catalog's first.
    let tried: Vec<u16> = report.finishers.iter().map(|tried| tried.move_index).collect();
    let mut in_order = tried.clone();
    in_order.sort_unstable();
    assert_eq!(tried, in_order, "in the catalog's order");
    for slice in [1, 7, THE_JOBS_STEP] {
        let mut measurement = WindowMeasurement::new(&character, &character.moves, GAME_WIDTH);
        while !measurement.advance(&character, &character.moves, slice) {}
        assert_eq!(measurement.report(), &report, "in steps of {slice}");
    }
}

#[test]
fn only_the_real_window_is_kept_in_the_catalog() {
    for control in [DIZZY, LETS_GO_WHEN_IDLE, KNOCK_DOWN, RESTARTS, HELD_THROW] {
        assert!(measured(control).facts().is_empty(), "{control}");
    }
    let mut character = control(REAL_WINDOW);
    let digest_before = character.moves.digest();
    character.moves.take_measurements(mugen_characters::MoveMeasurements {
        finishing_windows: measured(REAL_WINDOW).facts(),
        ..Default::default()
    });
    assert!(character.moves.finishing_windows().window(WINDOW).is_some());
    assert_ne!(
        character.moves.digest(),
        digest_before,
        "what the computer decides by is in the digest"
    );
}

#[test]
fn how_it_is_cut_into_steps_changes_nothing() {
    let character = control(REAL_WINDOW);
    let whole = measured(REAL_WINDOW);
    for slice in [1, 7, THE_JOBS_STEP] {
        let mut measurement = WindowMeasurement::new(&character, &character.moves, GAME_WIDTH);
        while !measurement.advance(&character, &character.moves, slice) {}
        assert_eq!(measurement.report(), &whole, "in steps of {slice}");
    }
}

#[test]
fn what_crosses_to_a_worker_as_bytes_measures_the_same_and_comes_back_whole() {
    let character = control(REAL_WINDOW);
    let bytes = postcard::to_allocvec(&character).expect("a character encodes");
    let crossed: CharacterData = postcard::from_bytes(&bytes).expect("and decodes");
    assert_eq!(
        crossed.moves.window_candidates(),
        [WINDOW],
        "the candidates cross with the catalog"
    );
    let here = measured_of(&character);
    assert_eq!(measured_of(&crossed), here);
    let facts = here.facts();
    let bytes = postcard::to_allocvec(&facts).expect("what was measured encodes");
    let back: mugen_characters::FinishingWindows = postcard::from_bytes(&bytes).expect("and decodes");
    assert_eq!(back, facts);
}

#[test]
fn a_fighter_is_put_in_a_state_as_a_hit_puts_it_and_nothing_else_changes() {
    let character = control(REAL_WINDOW);
    let mut measurement = WindowMeasurement::new(&character, &character.moves, GAME_WIDTH);
    measurement.run_to_the_end(&character, &character.moves);
    let ready = measurement.ready_fight().expect("the two stood ready").clone();
    let room = RehearsalRoom::new(GAME_WIDTH);
    let data = room.data(&character);
    let mut placed = ready.clone();
    put_in_own_state(&mut placed, &data, DUMMY, WINDOW);
    let (before, after) = (&ready.players[DUMMY], &placed.players[DUMMY]);
    assert_eq!(after.state_number(), WINDOW);
    assert_eq!(after.cells[cell::PREVIOUS_STATE_NUMBER], before.state_number());
    assert_eq!(after.time(), 0);
    assert!(!after.has_control());
    assert_eq!(after.state_index, character.states.index_of(WINDOW));
    assert_eq!(after.life(), before.life());
    assert_eq!(after.position, before.position);
    let variables = cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT;
    assert_eq!(after.cells[variables.clone()], before.cells[variables]);
}

/// Two moves on bands of distance between the bodies: the finishing move that reaches far,
/// and the one whose strike reaches the band's middle and not its far edge, both below
/// [`BAND_WITHIN`]; and the far-reaching one again on a band with no most, beyond
/// [`BAND_BEYOND`].
const BANDED: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
time = 1
[Command]
name = \"z\"
command = z
time = 1
[Statedef -1]
[State -1, reaches far]
type = ChangeState
value = 3000
triggerall = command = \"x\"
triggerall = p2stateno = 7010
triggerall = p2bodydist x < 100
trigger1 = statetype = S
trigger1 = ctrl
[State -1, reaches the middle]
type = ChangeState
value = 3004
triggerall = command = \"y\"
triggerall = p2stateno = 7010
triggerall = p2bodydist x < 100
trigger1 = statetype = S
trigger1 = ctrl
[State -1, from beyond]
type = ChangeState
value = 3002
triggerall = command = \"z\"
triggerall = p2stateno = 7010
triggerall = p2bodydist x > 20
trigger1 = statetype = S
trigger1 = ctrl
";

#[test]
fn a_way_that_kills_from_the_middle_of_its_band_and_not_its_far_edge_falls_short_of_it() {
    let character = control_with(BANDED, REAL_WINDOW);
    let report = measured_of(&character);
    let facts = report.facts();
    let short = move_of(&character, MIDDLE_REACH);
    let first = run_of(&report, &character, MIDDLE_REACH);
    assert_eq!(
        report.kind_of(first),
        super::FinisherKind::Kills,
        "from the middle of its band"
    );
    let far = report.far_edge_of(first).expect("tried again from the far edge");
    assert!(far.body_distance > first.body_distance && far.body_distance < BAND_WITHIN as f64);
    assert!(far.came_out.is_some(), "its command allows it there");
    assert_eq!(report.kind_of(far), super::FinisherKind::ChangesNothing);
    let kept = facts.finisher(WINDOW, short).expect("a finisher, nearer");
    assert!(kept.falls_short_of_its_band);
    assert!(
        (kept.pressed_at as i32) < BAND_WITHIN / 2 + 1,
        "kept from the middle: {}",
        kept.pressed_at
    );
    let reaching = move_of(&character, FINISHER);
    let kept = facts.finisher(WINDOW, reaching).expect("a finisher");
    assert!(!kept.falls_short_of_its_band, "it kills from the far edge too");
}

#[test]
fn a_way_with_no_most_is_tried_again_as_far_apart_as_the_screen_lets_them_stand() {
    let character = control_with(BANDED, REAL_WINDOW);
    let report = measured_of(&character);
    let first = run_of(&report, &character, FROM_AXES);
    assert_eq!(report.kind_of(first), super::FinisherKind::Kills);
    let far = report.far_edge_of(first).expect("tried again farther");
    assert_eq!(far.placement, Placement::AtTheScreensEdge);
    assert!(
        far.body_distance > first.body_distance + BAND_BEYOND as f64,
        "{} beside {}",
        far.body_distance,
        first.body_distance
    );
    assert_eq!(report.far_edges_left_out, 0);
}
