//! A rehearsal measures what a character's moves do, the same however it is cut into runs, and
//! what it measures agrees with files that are known to be right. An attack is measured as
//! hitting only on the ticks the fight would let it hit. It tries a move from where
//! the reading of its command file has its buttons make it, and a reading it contradicts is
//! never taken for sure again. It tries a character's plain normals before its other moves,
//! a move its allowance never reached says so, and a move that is never over is told to leave
//! its player falling through the floor only where it does. The tests on the stock
//! character run only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, Rehearsal, HIGHEST_LEVEL, REHEARSAL_PLAYER_TICKS};
use mugen_characters::{
    CharacterData, CountTestsHeld, DistanceSpan, EnemyFacts, FightFacts, MoveMeasurements, PressOutcome, PressedFrom,
    RehearsedMove, RoleTestsHeld, WayVerdict,
};
use mugen_expressions::StateType;

use fight_files::{stock_definition, CharacterText, DiskFiles};
use synthetic_fight::{character_with, GAME_WIDTH};

/// One button, and a punch it makes from standing free.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The punch: it can hit from its fifth tick for three, takes 30, and is over after twelve.
const PUNCH: &str = "\
[Statedef 200]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 30
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 12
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
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 50, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// The sizes of the runs a rehearsal is cut into.
const SLICES: [u32; 3] = [1, 7, 100];

fn puncher() -> CharacterData {
    let mut character = character_with(COMMANDS, PUNCH, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    character
}

fn rehearsed_in_runs_of(character: &CharacterData, width: u32, ticks: u32) -> MoveMeasurements {
    let mut rehearsal = Rehearsal::new(character, width);
    while !rehearsal.advance(character, ticks) {}
    rehearsal.into_measurements()
}

fn stock_character() -> Option<CharacterData> {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let text = CharacterText::read(&DiskFiles, &content, &stock_definition(&content, "kfm")).unwrap();
    Some(rehearsed_files::cataloged(text, 640).unwrap())
}

#[test]
fn a_punch_measures_as_it_is_written() {
    let mut character = puncher();
    let as_read = character.moves.clone();
    assert_eq!(as_read.moves().len(), 1);
    rehearse_moves(&mut character, GAME_WIDTH);
    let catalog = &character.moves;
    let measured = catalog.measurements();
    assert_eq!(measured.outcome_of(0), RehearsedMove::CameOut);
    let seen = measured.attack_in_state(200).expect("the punch was entered");
    let body = seen.body.expect("its box was seen");
    assert_eq!((body.first_tick, body.last_tick), (4, 6));
    assert_eq!(body.reach_at_first.front, 50);
    assert_eq!((body.reach_at_first.top, body.reach_at_first.bottom), (-40, -30));
    assert_eq!(seen.sent, None, "it sends nothing out");
    assert_eq!(seen.control_back, Some(12));
    assert_eq!(seen.ends_forward, 0);
    assert_eq!(seen.damage, Some(30), "from someone standing where it reaches");
    assert_eq!(seen.guarded_standing, None, "its files say how it is guarded");
    let attack = catalog.attack_in_state(200).unwrap();
    assert_eq!((attack.startup, attack.active, attack.duration), (4, 3, 12));
    assert_eq!(attack.reach.front, 50);
    assert_eq!(attack.damage, 30);
    assert!(attack.known.everything());
    // The files said the same of when and where it hits.
    let file = as_read.attack_in_state(200).unwrap();
    assert_eq!((file.startup, file.active), (attack.startup, attack.active));
    assert_eq!(file.reach.front, attack.reach.front);
    assert_eq!(catalog.moves(), as_read.moves(), "no move is added or taken out");
    assert_ne!(
        catalog.digest(),
        as_read.digest(),
        "a rehearsed catalog is another catalog"
    );
    assert_eq!(measured.life_maximum, 1000);
}

/// The punch, with its player made idle on tick `idle_from` of it while its `HitDef` stays on.
fn punch_made_idle_from(idle_from: i32) -> CharacterData {
    let idle = format!("[State 200, idle]\ntype = StateTypeSet\ntrigger1 = Time = {idle_from}\nmovetype = I\n");
    let states = PUNCH.replacen("[State 200, end]", &format!("{idle}[State 200, end]"), 1);
    let mut character = character_with(COMMANDS, &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    character
}

#[test]
fn a_punch_whose_player_is_idle_while_its_boxes_are_out_measures_as_hitting_nothing() {
    // Idle from its second tick: its boxes come out on ticks 4 to 6 with its `HitDef` on, and
    // the fight lets none of them hit.
    let mut character = punch_made_idle_from(2);
    let as_read = character.moves.clone();
    rehearse_moves(&mut character, GAME_WIDTH);
    let catalog = &character.moves;
    let measured = catalog.measurements();
    assert_eq!(measured.outcome_of(0), RehearsedMove::CameOut);
    let seen = measured.attack_in_state(200).expect("the punch was entered");
    assert_eq!(seen.body, None, "an idle player's boxes hit nothing");
    assert_eq!(seen.damage, None);
    // What wasn't seen to hit keeps what its files say of when and where it hits.
    let attack = catalog.attack_in_state(200).unwrap();
    let file = as_read.attack_in_state(200).unwrap();
    assert_eq!((attack.startup, attack.active), (file.startup, file.active));
    assert_eq!(attack.reach, file.reach);
}

#[test]
fn a_punch_whose_player_turns_idle_on_its_way_hits_only_until_then() {
    // Idle from its fifth tick: of its boxes' ticks 4 to 6, only the first can hit.
    let mut character = punch_made_idle_from(5);
    rehearse_moves(&mut character, GAME_WIDTH);
    let measured = character.moves.measurements();
    let seen = measured.attack_in_state(200).expect("the punch was entered");
    let body = seen.body.expect("its box was seen on the tick it could hit");
    assert_eq!((body.first_tick, body.last_tick), (4, 4));
}

#[test]
fn a_rehearsal_measures_the_same_however_it_is_cut_into_runs() {
    let character = puncher();
    let whole = rehearsed_in_runs_of(&character, GAME_WIDTH, u32::MAX);
    assert!(whole.counters.finished);
    assert!(whole.counters.player_ticks <= REHEARSAL_PLAYER_TICKS);
    for ticks in SLICES {
        let sliced = rehearsed_in_runs_of(&character, GAME_WIDTH, ticks);
        assert_eq!(sliced.digest(), whole.digest(), "in runs of {ticks}");
        assert_eq!(sliced, whole);
    }
}

#[test]
fn a_character_that_never_stands_ready_is_rehearsed_in_nothing_and_keeps_its_catalog() {
    // Its own code keeps it from ever being free: the round never has both standing ready.
    let never_free = "[Statedef -2]\n[State -2, held]\ntype = CtrlSet\ntrigger1 = 1\nvalue = 0\n";
    let mut character = character_with("", never_free, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let measured = rehearsed_in_runs_of(&character, GAME_WIDTH, u32::MAX);
    assert!(!measured.counters.finished);
    assert_eq!(measured.mobility, Default::default());
    assert!(measured.attacks.is_empty());
    assert_eq!(measured.life_maximum, 0);
}

#[test]
fn the_stock_character_measures_the_same_however_it_is_cut_into_runs_and_twice() {
    let Some(character) = stock_character() else {
        return;
    };
    let whole = rehearsed_in_runs_of(&character, 640, u32::MAX);
    assert_eq!(rehearsed_in_runs_of(&character, 640, u32::MAX).digest(), whole.digest());
    for ticks in SLICES {
        assert_eq!(
            rehearsed_in_runs_of(&character, 640, ticks).digest(),
            whole.digest(),
            "in runs of {ticks}"
        );
    }
    assert!(whole.counters.finished, "the stock character fits the allowance");
}

#[test]
fn the_stock_characters_moves_measure_as_its_files_say() {
    let Some(mut character) = stock_character() else {
        return;
    };
    let as_read = character.moves.clone();
    rehearse_moves(&mut character, 640);
    let catalog = &character.moves;
    let measured = catalog.measurements();
    // Wherever the files say when an attack first hits, the engine agrees.
    let mut compared = 0;
    for (index, profile) in as_read.moves().iter().enumerate() {
        let (Some(file), Some(seen)) = (as_read.attack_of(profile), measured.attack_in_state(profile.state)) else {
            continue;
        };
        let Some(first) = seen.first_hostile_tick() else {
            continue;
        };
        if file.known.startup {
            assert_eq!(first, file.startup, "the move at {index}, state {}", profile.state);
            compared += 1;
        }
    }
    assert!(compared >= 25, "{compared} attacks compared");
    // The standing light punch: three ticks in, for four, 61 of its units forward, free after
    // twelve, and 23 off whoever it hits.
    let punch = measured.attack_in_state(200).expect("the punch was entered");
    let body = punch.body.expect("its box was seen");
    assert_eq!((body.first_tick, body.last_tick), (3, 6));
    assert_eq!(body.reach_farthest.front, 122);
    assert_eq!(punch.control_back, Some(12));
    assert_eq!(punch.damage, Some(23));
    // Two hits are what both take: measured, and read from the files hit by hit, one for
    // each moment a `HitDef` is set off.
    let two_hits = measured
        .attack_in_state(410)
        .expect("the crouching strong punch was entered");
    assert_eq!(two_hits.damage, Some(73));
    assert_eq!(as_read.attack_in_state(410).unwrap().damage, 73);
    // How it gets about.
    let mobility = catalog.mobility();
    assert_eq!(
        mobility.walk_forward,
        Some(76),
        "2.4 of its units a tick, in sixteenths of a game unit"
    );
    assert_eq!(mobility.crouch_ticks, Some(1));
    let jump = mobility.jump_forward.expect("it jumps");
    assert_eq!((jump.take_off_ticks, jump.air_ticks), (4, 39));
    assert!(mobility.jump_back.is_some_and(|jump| jump.travel < 0));
    assert!(mobility.air_jump.is_some(), "it has a second jump");
    // Nothing is lost: every move is still there, and no fewer are known in full.
    assert_eq!(catalog.moves().len(), as_read.moves().len());
    let known = |catalog: &mugen_characters::MoveCatalog| {
        let attacks = catalog.attacks().iter();
        attacks.filter(|attack| attack.known.everything()).count()
    };
    assert!(known(catalog) > known(&as_read));
    assert_ne!(catalog.digest(), as_read.digest());
}

/// The punch on `x`, and a far punch on the same button written above it, made only with the
/// other player more than forty units away.
const FAR_ABOVE_NEAR: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, far punch]
type = ChangeState
value = 300
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = p2bodydist X > 40
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The far punch: the punch's state with another number, and the action of the punch.
fn far_punch() -> String {
    PUNCH.replace("200", "300")
}

/// What the move of `character` to `state` is, by its place.
fn move_to(character: &CharacterData, state: i32) -> u16 {
    let moves = character.moves.moves();
    moves.iter().position(|profile| profile.state == state).unwrap() as u16
}

#[test]
fn a_move_is_rehearsed_from_where_its_buttons_make_it() {
    let actions = format!(
        "{ACTIONS}{}",
        ACTIONS
            .split("[Begin Action 200]")
            .nth(1)
            .map_or(String::new(), |rest| format!("[Begin Action 300]{rest}"))
    );
    let mut character = character_with(FAR_ABOVE_NEAR, &format!("{PUNCH}{}", far_punch()), &actions);
    character.catalog_moves(GAME_WIDTH);
    let (near, far) = (move_to(&character, 200), move_to(&character, 300));
    let mut rehearsal = Rehearsal::new(&character, GAME_WIDTH);
    while !rehearsal.advance(&character, u32::MAX) {}
    let witnesses = rehearsal.witnesses().to_vec();
    let measured = rehearsal.into_measurements();
    // The two start farther apart than forty: the near punch is tried with the bodies
    // touching, where its buttons make it.
    assert_eq!(measured.outcome_of(near), RehearsedMove::CameOut);
    assert_eq!(measured.outcome_of(far), RehearsedMove::CameOut);
    let of_near = witnesses.iter().find(|witness| witness.move_index == near).unwrap();
    assert_eq!(of_near.predicted, PressOutcome::ThisMove);
    assert!(
        of_near.between_bodies.is_some_and(|span| span.most <= 40),
        "{of_near:?}"
    );
    assert!(witnesses.iter().all(|witness| !witness.contradicts()), "{witnesses:?}");
}

/// The punch on `x`, and a step on the same button written above it whose state goes on into
/// the punch's at once.
const STEP_INTO_THE_PUNCH: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, step]
type = ChangeState
value = 210
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The step: it goes on into the punch on the tick it is entered.
const STEP: &str = "\
[Statedef 210]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 210, on]
type = ChangeState
trigger1 = 1
value = 200
";

#[test]
fn an_entry_its_rehearsal_contradicts_is_never_taken_as_known_to_pass() {
    let mut character = character_with(STEP_INTO_THE_PUNCH, &format!("{PUNCH}{STEP}"), ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let punch = move_to(&character, 200);
    let from = PressedFrom {
        state_type: StateType::Standing,
        power: 0,
        state: Some(0),
        between_bodies: Some(DistanceSpan::at(50)),
        between_axes: None,
    };
    assert_eq!(
        character.moves.press_makes(punch, &from),
        PressOutcome::AnotherMove { comes_out: Some(210) },
        "read, the step's entry comes first"
    );
    let mut rehearsal = Rehearsal::new(&character, GAME_WIDTH);
    while !rehearsal.advance(&character, u32::MAX) {}
    let witnesses = rehearsal.witnesses().to_vec();
    character.moves.take_measurements(rehearsal.into_measurements());
    // Its buttons were seen to lead to the punch's state all the same.
    let of_punch = witnesses.iter().find(|witness| witness.move_index == punch).unwrap();
    assert!(of_punch.came_out && of_punch.contradicts(), "{of_punch:?}");
    assert!(character.moves.measurements().press_was_contradicted(punch));
    assert_eq!(character.moves.press_makes(punch, &from), PressOutcome::CantTell);
}

#[test]
fn a_move_that_goes_by_who_plays_is_not_proven_by_coming_out_between_two_people() {
    // The punch for a person who fights a person: its controller asks who plays the enemy, so
    // it is told who plays its own player too, and the computer's never makes it.
    let between_people = COMMANDS.replace(
        "trigger1 = ctrl\n",
        "trigger1 = ctrl\ntriggerall = !AILevel && !(enemy, AILevel)\n",
    );
    assert_ne!(between_people, COMMANDS);
    let standing_free = PressedFrom {
        state_type: StateType::Standing,
        power: 0,
        state: Some(0),
        between_bodies: Some(DistanceSpan::at(50)),
        between_axes: None,
    };
    let mut character = character_with(&between_people, PUNCH, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let punch = move_to(&character, 200);
    let measured = rehearsed_in_runs_of(&character, GAME_WIDTH, u32::MAX);
    assert_eq!(
        measured.moves[punch as usize],
        RehearsedMove::CameOut,
        "two people play a rehearsal, and there it comes out"
    );
    character.moves.take_measurements(measured);
    let profile = character.moves.moves()[punch as usize];
    let ways = character.moves.ways_of(&profile);
    // What came out names nothing the fight decides: the way keeps its condition, and the
    // computer's verdict on it, against a person, is that it can't come out.
    assert!(ways
        .iter()
        .all(|way| way.asks_what_kind_of_fight && way.condition.is_some()));
    let computer_against_a_person = FightFacts {
        own_level: HIGHEST_LEVEL as u8,
        enemies: [
            Some(EnemyFacts {
                level: 0,
                seen_state: None,
                seen_in_its_place: None,
            }),
            None,
        ],
        tests_held: RoleTestsHeld::NONE,
        counts_held: CountTestsHeld::NONE,
    };
    let verdicts = ways
        .iter()
        .map(|way| character.moves.verdict_of(way, &computer_against_a_person));
    assert!(verdicts.into_iter().all(|verdict| verdict == WayVerdict::Impossible));
    assert_eq!(
        character.moves.press_makes(punch, &standing_free),
        PressOutcome::CantTell
    );

    // The plain punch is known to come out, as ever.
    let mut plain = puncher();
    let punch = move_to(&plain, 200);
    let measured = rehearsed_in_runs_of(&plain, GAME_WIDTH, u32::MAX);
    plain.moves.take_measurements(measured);
    assert_eq!(plain.moves.press_makes(punch, &standing_free), PressOutcome::ThisMove);
}

#[test]
fn the_stock_throw_pressed_out_of_its_reach_comes_out_as_the_strong_punch() {
    let Some(character) = stock_character() else {
        return;
    };
    let catalog = &character.moves;
    let throw = move_to(&character, 800);
    let strong_punch_state = 210;
    let standing_free = |bodies: i32| PressedFrom {
        state_type: StateType::Standing,
        power: 0,
        state: None,
        between_bodies: Some(DistanceSpan::at(bodies)),
        between_axes: None,
    };
    assert_eq!(
        catalog.press_makes(throw, &standing_free(30)),
        PressOutcome::AnotherMove {
            comes_out: Some(strong_punch_state)
        }
    );
    // Within its reach, whether it takes the opponent is the opponent's to say.
    assert_eq!(catalog.press_makes(throw, &standing_free(0)), PressOutcome::CantTell);
}

/// A special on `y`, a crouching kick on `a` with down held and the punch on `x`, the special
/// written first, and how to crouch: down held from standing free.
const SPECIAL_KICK_AND_PUNCH: &str = "\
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
name = \"holddown\"
command = /D
time = 1
[Statedef -1]
[State -1, special]
type = ChangeState
value = 1000
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, kick]
type = ChangeState
value = 400
triggerall = command = \"a\"
triggerall = command = \"holddown\"
trigger1 = statetype = C
trigger1 = ctrl
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, crouch]
type = ChangeState
value = 11
trigger1 = command = \"holddown\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// Crouching, for as long as down is held.
const CROUCH: &str = "\
[Statedef 11]
type = C
physics = C
ctrl = 1
anim = 0
[State 11, up]
type = ChangeState
trigger1 = command != \"holddown\"
value = 0
";

/// The punch's state as a crouching kick at `400`, and as a special at `1000` whose files don't
/// say what it takes: today's order alone would try it first, least being known of it.
fn kick_and_special() -> String {
    let kick = PUNCH
        .replace("200", "400")
        .replace("type = S\n", "type = C\n")
        .replace("physics = S", "physics = C")
        .replace("attr = S, NA", "attr = C, NA");
    let special = PUNCH
        .replace("200", "1000")
        .replace("attr = S, NA", "attr = S, SA")
        .replace("damage = 30\n", "");
    format!("{kick}{special}")
}

/// `ACTIONS` with the punch's action under each of `numbers` as well.
fn actions_also_as(numbers: &[i32]) -> String {
    let punch = ACTIONS.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let mut actions = ACTIONS.to_string();
    for number in numbers {
        actions.push_str(&format!("[Begin Action {number}]{punch}"));
    }
    actions
}

#[test]
fn plain_normals_are_rehearsed_before_a_characters_other_moves() {
    let states = format!("{PUNCH}{CROUCH}{}", kick_and_special());
    let mut character = character_with(SPECIAL_KICK_AND_PUNCH, &states, &actions_also_as(&[400, 1000]));
    character.catalog_moves(GAME_WIDTH);
    let (punch, kick, special) = (
        move_to(&character, 200),
        move_to(&character, 400),
        move_to(&character, 1000),
    );
    let known = |index: u16| {
        let catalog = &character.moves;
        catalog
            .attack_of(&catalog.moves()[index as usize])
            .unwrap()
            .known
            .count()
    };
    assert!(known(special) < known(punch) && known(special) < known(kick));
    let mut rehearsal = Rehearsal::new(&character, GAME_WIDTH);
    while !rehearsal.advance(&character, u32::MAX) {}
    // Each try of a move on the ground leaves a witness of what its press was read to make,
    // in the order the moves were tried; crouching, a move that hits nothing, comes after.
    let attacks = [punch, kick, special];
    let tried: Vec<u16> = rehearsal
        .witnesses()
        .iter()
        .map(|witness| witness.move_index)
        .filter(|index| attacks.contains(index))
        .collect();
    assert_eq!(tried, [punch, kick, special], "standing, crouching, then the rest");
    let measured = rehearsal.into_measurements();
    for index in attacks {
        assert_eq!(measured.outcome_of(index), RehearsedMove::CameOut);
    }
}

/// How many helpers each of the heavy moves makes, one a tick from its start, and on which
/// tick it hands control back: a try of one costs at least this many ticks with all its
/// helpers out.
const HEAVY_MOVE_HELPERS: u32 = 40;
const HEAVY_MOVE_TICKS: u32 = 200;

/// A move on the pair of buttons `buttons` to state `state` that makes many helpers.
fn heavy_move(buttons: &str, state: i32) -> (String, String, String) {
    let command = format!("[Command]\nname = \"{buttons}\"\ncommand = {buttons}\ntime = 1\n");
    let entry = format!(
        "[State -1, {state}]\ntype = ChangeState\nvalue = {state}\ntriggerall = command = \"{buttons}\"\ntrigger1 = statetype = S\ntrigger1 = ctrl\n"
    );
    let states = format!(
        "[Statedef {state}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 0\n\
         [State {state}, helpers]\ntype = Helper\ntrigger1 = Time < {HEAVY_MOVE_HELPERS}\nstateno = 7000\n\
         [State {state}, hit]\ntype = HitDef\ntrigger1 = Time = 0\nattr = S, NA\ndamage = 30\nguardflag = MA\n\
         [State {state}, end]\ntype = ChangeState\ntrigger1 = Time = {HEAVY_MOVE_TICKS}\nvalue = 0\nctrl = 1\n"
    );
    (command, entry, states)
}

#[test]
fn a_move_the_allowance_never_reached_says_so() {
    // Enough moves that their first tries alone, helpers counted, are more than the allowance.
    let least_per_try = (HEAVY_MOVE_TICKS - HEAVY_MOVE_HELPERS) * HEAVY_MOVE_HELPERS;
    let wanted = (REHEARSAL_PLAYER_TICKS / least_per_try + 2) as usize;
    let buttons = ["a", "b", "c", "x", "y", "z"];
    let pairs: Vec<String> = buttons
        .iter()
        .enumerate()
        .flat_map(|(place, first)| {
            buttons[place + 1..]
                .iter()
                .map(move |second| format!("{first}+{second}"))
        })
        .collect();
    assert!(
        pairs.len() >= wanted,
        "{} pairs of buttons for {wanted} moves",
        pairs.len()
    );
    let (mut commands, mut entries, mut states) = (String::new(), String::from("[Statedef -1]\n"), String::new());
    for (place, pair) in pairs.iter().take(wanted).enumerate() {
        let (command, entry, state) = heavy_move(pair, 1000 + place as i32);
        commands.push_str(&command);
        entries.push_str(&entry);
        states.push_str(&state);
    }
    states.push_str("[Statedef 7000]\ntype = S\nphysics = N\nanim = 0\n");
    let mut character = character_with(&format!("{commands}{entries}"), &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    assert_eq!(character.moves.moves().len(), wanted);
    let measured = rehearsed_in_runs_of(&character, GAME_WIDTH, u32::MAX);
    assert!(!measured.counters.finished);
    let outcomes: Vec<RehearsedMove> = (0..wanted as u16).map(|index| measured.outcome_of(index)).collect();
    assert!(outcomes.contains(&RehearsedMove::CameOut), "{outcomes:?}");
    assert!(outcomes.contains(&RehearsedMove::NotReached), "{outcomes:?}");
    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(outcome, RehearsedMove::CameOut | RehearsedMove::NotReached)),
        "{outcomes:?}"
    );
}

/// Three moves that hit nothing and are never over: on `a`, one whose player sinks through the
/// floor with no control, as broken files leave a hop back; on `b`, one that holds its player
/// still in the air; on `c`, one that holds it still on the floor. And on `x`, one over in a
/// few ticks.
const NEVER_OVER_COMMANDS: &str = "\
[Command]
name = \"a\"
command = a
time = 1
[Command]
name = \"b\"
command = b
time = 1
[Command]
name = \"c\"
command = c
time = 1
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, sinks]
type = ChangeState
value = 600
triggerall = command = \"a\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, hovers]
type = ChangeState
value = 610
triggerall = command = \"b\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, stays]
type = ChangeState
value = 620
triggerall = command = \"c\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, steps]
type = ChangeState
value = 630
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";
const NEVER_OVER_STATES: &str = "\
[Statedef 600]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
velset = 0, 2
[Statedef 610]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0, 0
[State 610, up]
type = PosSet
trigger1 = Time = 0
y = -40
[Statedef 620]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
velset = 0, 0
[Statedef 630]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
velset = -4, 0
[State 630, end]
type = ChangeState
trigger1 = Time = 10
value = 0
ctrl = 1
";

#[test]
fn only_a_move_whose_player_falls_through_the_floor_is_measured_as_never_giving_it_back() {
    let mut character = character_with(NEVER_OVER_COMMANDS, NEVER_OVER_STATES, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let measured = rehearsed_in_runs_of(&character, GAME_WIDTH, u32::MAX);
    let [sinks, hovers, stays, steps] = [600, 610, 620, 630].map(|state| move_to(&character, state));
    let movement = |index: u16| *measured.movement_of(index).expect("measured as a movement");
    for index in [sinks, hovers, stays] {
        assert_eq!(movement(index).ticks, None, "never over: {index}");
    }
    assert!(movement(sinks).falls_through_the_floor);
    assert!(!movement(hovers).falls_through_the_floor);
    assert!(!movement(stays).falls_through_the_floor);
    assert!(!movement(steps).falls_through_the_floor);
    assert_eq!(measured.lost_moves().collect::<Vec<u16>>(), [sinks]);
}
