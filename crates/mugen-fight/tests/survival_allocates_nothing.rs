//! Survival's next opponent, read once the match has started with a command list far longer than
//! any its characters had, comes in without a tick allocating, once the fight has made room for
//! it outside its ticks; and the person who survives, put in that opponent's states, does its
//! long command there.
//!
//! Every character is 320 wide in a game 320 wide, so their units are the game's.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::cell;
use mugen_fight::{
    Controller, EndlessMember, FightCharacters, FightData, FightRules, FightScreenDefinition, FightState, RootPlayer,
    Teams, MOST_CHARACTERS,
};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use counting_allocator::allocations;

const GAME_WIDTH: u32 = 320;
/// Longer than anything here takes.
const PATIENCE: usize = 900;
/// The root slots of a fight of one against one.
const P1: usize = 0;
const P2: usize = 1;
/// The character of the second seat, where the endless team's second member comes in.
const SECOND_SEAT: usize = 2;
/// Where each stands in the second round, close enough for the newcomer's hit.
const P1_X: f64 = -10.0;
const P2_X: f64 = 10.0;
/// The state the newcomer's hit puts the person in.
const GIVEN: i32 = 800;
/// The variable the given state sets once the long command is done.
const DONE_VARIABLE: usize = 5;
/// The long command's `time`, as long as real content writes, and how far apart its three
/// presses come: the last of them well past any `time` the other characters have.
const LONG_TIME: usize = 400;
const TICKS_BETWEEN_PRESSES: usize = 150;
// The presses fit in the long command's time.
const _: () = assert!(2 * TICKS_BETWEEN_PRESSES < LONG_TIME);

const STAGE: &str = "\
[Camera]
boundleft = -100
boundright = 100
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
";

/// Rounds that start at once.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
";

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
[Size]
ground.back = 15
ground.front = 16
air.back = 12
air.front = 12
height = 60
[Velocity]
walk.fwd = 0
walk.back = 0
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2Default: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -50, 40, -10
0,0, 0,0, -1
";

/// Standing, knocked out: lying down at once, and the win and lose poses.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
anim = 0
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 170]
type = S
ctrl = 0
[State 170, 1]
type = Null
trigger1 = 0
[Statedef 180]
type = S
ctrl = 0
[State 180, 1]
type = Null
trigger1 = 0
[Statedef 5030]
type = L
movetype = H
physics = N
[State 5030, 1]
type = ChangeState
trigger1 = 1
value = 5150
[Statedef 5150]
type = L
movetype = H
physics = N
ctrl = 0
[State 5150, 1]
type = Null
trigger1 = 0
";

/// The newcomer's commands: a long one, whose `time` is [`LONG_TIME`], and more names than any
/// other character has.
const NEWCOMER_COMMANDS: &str = "\
[Command]
name = \"long\"
command = x, y, z
time = 400
[Command]
name = \"quarter\"
command = ~D, DF, F, a
[Command]
name = \"dash\"
command = F, F
[Command]
name = \"back dash\"
command = B, B
[Command]
name = \"b\"
command = b
";

/// The newcomer's states: once the fight is on, one hit that puts its opponent in its own state
/// [`GIVEN`], where the long command is read.
const NEWCOMER_STATES: &str = "\
[Statedef 0]
type = S
ctrl = 1
anim = 0
[State 0, throw]
type = ChangeState
trigger1 = RoundState = 2 && Var(1) = 0
value = 200
[Statedef 200]
type = S
movetype = A
physics = S
anim = 200
ctrl = 0
[State 200, once]
type = VarSet
trigger1 = 1
v = 1
value = 1
[State 200, hit]
type = HitDef
trigger1 = 1
attr = S, NT
damage = 0
hitflag = MAF
pausetime = 0, 0
sparkno = -1
p2stateno = 800
p2getp1state = 1
[State 200, done]
type = ChangeState
trigger1 = Time = 5
value = 0
ctrl = 1
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, long]
type = VarSet
trigger1 = Command = \"long\"
v = 5
value = 1
";

fn character(commands: &str, states: &str) -> CharacterData {
    let command_file = TextFile::parse(commands);
    let commands = CommandList::from_text(&command_file, mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [states, COMMON] {
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap()
}

/// One person, character 0, against survival's endless team, characters 1 to 3.
struct Survival {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    characters: Vec<CharacterData>,
    teams: Teams,
}

impl Survival {
    fn new() -> Self {
        let teams = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer {
                controller: Controller::Computer { level: 1 },
                ..RootPlayer::alone_on(1)
            },
        ]);
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(ROUND)),
            characters: (0..MOST_CHARACTERS).map(|_| character("", "")).collect(),
            teams: teams.with_endless_team(1),
        }
    }

    fn data(&self) -> FightData<'_> {
        FightData {
            characters: FightCharacters::new(self.characters.iter()),
            teams: self.teams,
            ..FightData::versus(
                &self.stage,
                &self.fight_screen,
                [&self.characters[0], &self.characters[1]],
                Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
            )
        }
    }
}

/// A fight's tick and a rollback's save of it, which allocate nothing.
fn tick(fight: &Survival, state: &mut FightState, saved: &mut FightState, first: ButtonSet) {
    state.tick(&fight.data(), [first, ButtonSet::EMPTY]);
    saved.clone_from(state);
}

#[test]
fn survivals_next_opponent_with_a_long_command_comes_in_allocating_nothing_and_is_read_in_its_states() {
    let mut fight = Survival::new();
    let mut state = FightState::new(fight.data(), Random::new(1), -1).with_rules(fight.data(), FightRules::default());
    for _ in 0..PATIENCE {
        if state.round.fight_ticks().is_some_and(|ticks| ticks > 1) {
            break;
        }
        state.tick(&fight.data(), [ButtonSet::EMPTY; 2]);
    }
    state.give_next_member(EndlessMember {
        palette_numbers: [1; 2],
        controllers: [Controller::Computer { level: 1 }; 2],
    });
    // While the first member fights, the next is read into its seat, and the fight makes room
    // for it, out of its ticks.
    fight.characters[SECOND_SEAT] = character(NEWCOMER_COMMANDS, NEWCOMER_STATES);
    state.make_room(&fight.data());
    let mut saved = state.clone();

    let before = allocations();
    state.players[P2].cells[cell::LIFE] = 0;
    for _ in 0..PATIENCE {
        if state.score.round_number == 2 {
            break;
        }
        tick(&fight, &mut state, &mut saved, ButtonSet::EMPTY);
    }
    assert_eq!(state.players[P2].character, SECOND_SEAT, "the newcomer came in");
    for _ in 0..PATIENCE {
        if state.players[P1].state_number() == GIVEN {
            break;
        }
        // The round's start puts them back where the stage says: close until the hit.
        state.players[P1].position.x = P1_X;
        state.players[P2].position.x = P2_X;
        tick(&fight, &mut state, &mut saved, ButtonSet::EMPTY);
    }
    assert_eq!(state.players[P1].state_owner, SECOND_SEAT, "in the newcomer's states");
    let presses = [PlayerButton::X, PlayerButton::Y, PlayerButton::Z];
    for (index, button) in presses.into_iter().enumerate() {
        tick(&fight, &mut state, &mut saved, ButtonSet::EMPTY.with(button));
        if index + 1 < presses.len() {
            assert_eq!(state.players[P1].cells[cell::FIRST_VARIABLE + DONE_VARIABLE], 0);
            for _ in 0..TICKS_BETWEEN_PRESSES {
                tick(&fight, &mut state, &mut saved, ButtonSet::EMPTY);
            }
        }
    }
    assert_eq!(allocations(), before, "no tick and no save allocated");
    assert_eq!(
        state.players[P1].cells[cell::FIRST_VARIABLE + DONE_VARIABLE],
        1,
        "the long command, pressed over {} ticks in the newcomer's states",
        2 * TICKS_BETWEEN_PRESSES
    );
}
