//! A computer player is free to act in a mode of its character's whose states never give
//! control, once it is out of a hit there: being free is being where its rehearsal saw moves
//! come out, not the fight's control flag. And it is not freed by that from a state that holds
//! it: a stun of its own after a hit, with no control, is waited out as before. The characters
//! are written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Policy};
use mugen_characters::CharacterData;
use mugen_fight::{FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH};

/// A body standing, a strike that reaches forward low and high on its fifth tick for three, and
/// a blow that reaches the whole stage.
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
 Clsn1[0] = 0, -90, 60, 20
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 300]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 2
Clsn1: 1
 Clsn1[0] = -600, -400, 600, 20
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 2
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// The buttons and held directions.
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
";

/// One button takes off and the same lands; the other strikes, only from the flight. Nothing is
/// made on the ground but the take-off: to attack, the flier flies.
const FLIGHT_COMMANDS: &str = "\
[State -1, strike from the flight]
type = ChangeState
value = 920
triggerall = command = \"x\"
trigger1 = stateno = 910
[State -1, land]
type = ChangeState
value = 930
triggerall = command = \"y\"
trigger1 = stateno = 910
[State -1, take off]
type = ChangeState
value = 900
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// A flight that never gives control: rising, then a state it stays in steered by held
/// directions, a strike that comes back to it, a landing; and a hit in the air that comes back to
/// the flight, with no control, as the hit is over. A hit on the ground stands it again.
const FLIGHT: &str = "\
[Statedef 900]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,-4
[State 900, up there]
type = ChangeState
trigger1 = Time = 8
value = 910
[Statedef 910]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,0
[State 910, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
[State 910, forward]
type = VelSet
trigger1 = command = \"holdfwd\"
x = 3
[State 910, back]
type = VelSet
trigger1 = command = \"holdback\"
x = -3
[State 910, up]
type = VelSet
trigger1 = command = \"holdup\"
y = -2
[State 910, down]
type = VelSet
trigger1 = command = \"holddown\"
trigger1 = Pos Y < -8
y = 2
[Statedef 920]
type = A
movetype = A
physics = N
ctrl = 0
anim = 200
velset = 0,0
[State 920, hit]
type = HitDef
trigger1 = Time = 0
attr = A, NA
damage = 25
guardflag = HA
pausetime = 0,0
ground.hittime = 5
[State 920, back to the flight]
type = ChangeState
trigger1 = Time = 12
value = 910
[Statedef 930]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,8
[State 930, floor]
type = PosSet
trigger1 = Pos Y >= 0
y = 0
[State 930, landed]
type = ChangeState
trigger1 = Pos Y >= 0
value = 0
ctrl = 1
[Statedef 5020]
type = A
movetype = H
physics = N
ctrl = 0
velset = 0,0
[State 5020, the hit is over]
type = ChangeState
trigger1 = Time = 15
value = 910
ctrl = 0
";

/// What the flier's hit on the ground does instead: the stun of the second character, or a
/// plain one that stands it again.
const STANDS_AGAIN: &str = "\
[Statedef 5000]
type = S
movetype = H
physics = S
ctrl = 0
velset = 0,0
[State 5000, the hit is over]
type = ChangeState
trigger1 = Time = 15
value = 0
ctrl = 1
";

/// A hit on the ground leaves it in a stun of its own, standing with no control, for a long
/// while: a state that holds it as a dizzy does, which nothing is made from.
const STUNNED: &str = "\
[Statedef 5000]
type = S
movetype = H
physics = S
ctrl = 0
velset = 0,0
[State 5000, into the stun]
type = ChangeState
trigger1 = Time = 15
value = 5300
ctrl = 0
[Statedef 5300]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 5300, over]
type = ChangeState
trigger1 = Time = 180
value = 0
ctrl = 1
";

/// The other side: a person who presses the blow that reaches the whole stage, which can't be
/// guarded, and stands again when hit.
const HITTER_COMMANDS: &str = "\
[State -1, blow]
type = ChangeState
value = 300
triggerall = command = \"x\"
trigger1 = ctrl
";

const BLOW: &str = "\
[Statedef 300]
type = S
movetype = A
physics = S
ctrl = 0
anim = 300
[State 300, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 5
pausetime = 0,0
ground.hittime = 10
air.hittime = 10
ground.velocity = 0,0
air.velocity = 0,0
[State 300, end]
type = ChangeState
trigger1 = Time = 10
value = 0
ctrl = 1
";

/// A strike on the ground, so that a character that is stunned would have something to press if
/// it took itself to be free.
const GROUND_STRIKE_COMMANDS: &str = "\
[State -1, strike]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

const GROUND_STRIKE: &str = "\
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
damage = 25
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1
";

const SEED: i32 = 1;
const ROUND_TIME: i32 = 99;
const FLIGHT_STATE: i32 = 910;
/// The states a hit sends a player to, standing and in the air.
const STANDING_HIT_STATE: i32 = 5000;
const AIR_HIT_STATE: i32 = 5020;
const STUN_STATE: i32 = 5300;
/// The states of leaving the flight by a move: the strike from it and the landing.
const STRIKE_FROM_THE_FLIGHT: i32 = 920;
const LANDING: i32 = 930;
/// How often the person presses the blow, in ticks: once every two seconds.
const BLOW_EVERY_TICKS: usize = 120;
/// How long a fight is watched: twenty seconds.
const FIGHT_TICKS: usize = 1200;
/// Long enough after a hit is over for any level to choose: past the slowest level's delay on
/// its own body, and its decision interval.
const ENOUGH_TICKS: usize = 90;

fn rehearsed(commands: &[&str], states: &[&str]) -> CharacterData {
    let commands = format!("{COMMANDS}{}", commands.concat());
    let mut character = character_with(&commands, &states.concat(), ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

fn flier() -> CharacterData {
    rehearsed(&[FLIGHT_COMMANDS], &[FLIGHT, STANDS_AGAIN])
}

fn hitter() -> CharacterData {
    rehearsed(&[HITTER_COMMANDS], &[BLOW, STANDS_AGAIN])
}

/// One tick of the computer's player: the state it was in, and how many decisions it had made
/// by then.
#[derive(Clone, Copy)]
struct Seen {
    state: i32,
    decisions: u32,
}

/// What the computer playing `computer` did over a fight against the hitter, from the tick it
/// first went from `hit_state` to `back_in`: each tick from then. Empty when it never did.
fn after_a_hit(computer: CharacterData, back_in: i32, hit_state: i32) -> Vec<Seen> {
    let fight = Fight {
        first: computer,
        second: hitter(),
        ..Fight::new(BLOW, BLOW)
    };
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut seen: Vec<Seen> = Vec::new();
    let mut previous = 0;
    for tick in 0..FIGHT_TICKS {
        let theirs = if tick % BLOW_EVERY_TICKS == BLOW_EVERY_TICKS - 1 {
            ButtonSet::EMPTY.with(PlayerButton::X)
        } else {
            ButtonSet::EMPTY
        };
        state.tick_with(&data, [ButtonSet::EMPTY, theirs], &mut computers.lent(&briefs));
        let now = state.players.roots()[0].state_number();
        let decisions = computers.player(0).map_or(0, |player| player.counters.decisions);
        if !seen.is_empty() || (now == back_in && previous == hit_state) {
            seen.push(Seen { state: now, decisions });
        }
        previous = now;
    }
    seen
}

#[test]
fn hit_in_a_flight_that_never_gives_control_the_computer_decides_again_and_leaves_or_strikes() {
    let flier = flier();
    let mode = &flier.moves.modes()[0];
    assert!(!mode.control, "the flight gives no control: {mode:?}");
    assert!(!mode.moves.is_empty(), "moves come out in it");
    let after = after_a_hit(flier, FLIGHT_STATE, AIR_HIT_STATE);
    assert!(!after.is_empty(), "the computer was never hit in its flight");
    let soon = after[..ENOUGH_TICKS.min(after.len())].last().expect("a tick");
    assert!(
        soon.decisions > after[0].decisions,
        "{ENOUGH_TICKS} ticks back in the flight out of a hit, and nothing decided"
    );
    // Something is done from there by the end of the fight: the strike from the flight, or the
    // landing out of it.
    assert!(
        after
            .iter()
            .any(|seen| [STRIKE_FROM_THE_FLIGHT, LANDING].contains(&seen.state)),
        "it never struck from its flight nor left it after the hit"
    );
}

#[test]
fn a_stun_of_its_own_with_no_control_is_waited_out_and_nothing_is_decided_in_it() {
    let stunned = rehearsed(&[GROUND_STRIKE_COMMANDS], &[GROUND_STRIKE, STUNNED]);
    assert!(stunned.moves.modes().is_empty(), "a stun is no mode");
    let after = after_a_hit(stunned, STUN_STATE, STANDING_HIT_STATE);
    assert!(!after.is_empty(), "the computer was never stunned");
    let ticks_stunned = after.iter().take_while(|seen| seen.state == STUN_STATE).count();
    assert!(ticks_stunned > ENOUGH_TICKS, "the stun is long");
    assert_eq!(
        after[ticks_stunned - 1].decisions,
        after[0].decisions,
        "it decided while stunned"
    );
}
