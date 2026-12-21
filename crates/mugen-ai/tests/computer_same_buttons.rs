//! Two moves on the same button, told apart by a variable of the character's: one press makes
//! whichever of them the variable lets through. A computer player prices the press as the move
//! it makes. Its rehearsal pressed the button standing free and saw the near punch come out, so
//! the far one is not set about for itself; once the fight is seen to make the far one from the
//! button, it counts as made. The character is written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Policy};
use mugen_characters::{CharacterData, RehearsedMove};
use mugen_expressions::cell;
use mugen_fight::{FightData, FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::ButtonSet;
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH};

/// A body standing, a punch that reaches a little forward on its fifth tick for three, and one
/// that reaches far on the same tick.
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
[Begin Action 300]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 150, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// The variable that tells the two punches apart.
const WHICH_PUNCH: usize = 3;

/// One button, the held directions, and the two punches it makes standing free: the near one
/// while the variable is 0, the far one while it is 1.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"holdfwd\"
command = /$F
time = 1
[Command]
name = \"holdback\"
command = /$B
time = 1
[Command]
name = \"holdup\"
command = /$U
time = 1
[Command]
name = \"holddown\"
command = /$D
time = 1
[Statedef -1]
[State -1, near punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
triggerall = var(3) = 0
trigger1 = statetype = S
trigger1 = ctrl
[State -1, far punch]
type = ChangeState
value = 300
triggerall = command = \"x\"
triggerall = var(3) = 1
trigger1 = statetype = S
trigger1 = ctrl
";

/// A punch in `state` showing action `state`, over in twelve ticks.
fn punch(state: i32, damage: i32) -> String {
    format!(
        "\
[Statedef {state}]
type = S
movetype = A
physics = S
ctrl = 0
anim = {state}
[State {state}, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = {damage}
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State {state}, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1
"
    )
}

const NEAR_PUNCH: i32 = 200;
const FAR_PUNCH: i32 = 300;

/// Where a jump would begin, which ends at once: the fight is about the punches, and nobody here
/// leaves the floor.
const NO_JUMP: &str = "\
[Statedef 40]
type = S
physics = S
ctrl = 1
[State 40, back down]
type = ChangeState
trigger1 = Time = 0
value = 0
ctrl = 1
";

fn two_punches() -> CharacterData {
    let states = format!("{}{}{NO_JUMP}", punch(NEAR_PUNCH, 40), punch(FAR_PUNCH, 80));
    let mut character = character_with(COMMANDS, &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// The place in the catalog of the move that leads to `state`.
fn move_to(character: &CharacterData, state: i32) -> u16 {
    let moves = character.moves.moves();
    moves
        .iter()
        .position(|profile| profile.state == state)
        .expect("a move to the state") as u16
}

/// How long the computer fights before the variable is changed, and after.
const FIGHT_TICKS: usize = 900;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 7;
const COMPUTER: usize = 0;
/// Where the two stand, near enough for the near punch.
const STANDING_AT: [f64; 2] = [-25.0, 25.0];

/// One tick of the fight with nobody's buttons, the two kept where the near punch reaches:
/// nobody here walks.
fn tick_near(state: &mut FightState, data: &FightData, computers: &mut ComputerSeats, briefs: &CharacterBriefs) {
    for (root, x) in state.players.roots_mut().iter_mut().zip(STANDING_AT) {
        root.position.x = x;
    }
    state.tick_with(data, [ButtonSet::EMPTY; 2], &mut computers.lent(briefs));
}

#[test]
fn a_press_is_priced_as_the_move_it_makes() {
    let character = two_punches();
    let (near, far) = (move_to(&character, NEAR_PUNCH), move_to(&character, FAR_PUNCH));
    {
        let measured = character.moves.measurements();
        assert_eq!(measured.outcome_of(near), RehearsedMove::CameOut);
        assert_eq!(measured.outcome_of(far), RehearsedMove::DidNotComeOut);
    }

    let fight = Fight {
        first: character,
        second: two_punches(),
        ..Fight::new(&punch(NEAR_PUNCH, 40), &punch(NEAR_PUNCH, 40))
    };
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..FIGHT_TICKS {
        tick_near(&mut state, &data, &mut computers, &briefs);
    }
    let computer = computers.player(COMPUTER).expect("a computer plays the first side");
    assert!(computer.experience_of(near).accepted > 0, "it punched");
    assert_eq!(
        computer.experience_of(far).attempted,
        0,
        "its button makes the near punch: the far one is never set about for itself"
    );

    // From here the button makes the far punch, which is seen to come out of it.
    state.players.roots_mut()[COMPUTER].cells[cell::FIRST_VARIABLE + WHICH_PUNCH] = 1;
    for _ in 0..FIGHT_TICKS {
        tick_near(&mut state, &data, &mut computers, &briefs);
    }
    let computer = computers.player(COMPUTER).expect("a computer plays the first side");
    assert!(
        computer.experience_of(far).accepted > 0,
        "the far punch came out of its button"
    );
}
