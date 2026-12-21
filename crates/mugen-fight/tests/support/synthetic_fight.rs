//! A fight of two characters whose states, actions and round are written in the test, with no
//! files.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_fight::{FightData, FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

pub const GAME_WIDTH: u32 = 320;
pub const GAME_HEIGHT: u32 = 240;
pub const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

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
walk.fwd = 0
walk.back = 0
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

const STAGE: &str = "\
[Info]
name = \"Synthetic\"
author = \"Dirt\"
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

/// Rounds that start at once and last long.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
";

/// A standing state, and the states a hit and a guard send a player to, which stand still.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 5000]
type = S
movetype = H
[State 5000, 1]
type = Null
trigger1 = 0
";

/// Every character's actions: a body that can be hit, and the projectile's.
pub const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 500]
Clsn2: 1
 Clsn2[0] = -6, -6, 6, 6
Clsn1: 1
 Clsn1[0] = -6, -6, 6, 6
0,0, 0,0, -1
[Begin Action 501]
0,0, 0,0, 4
";

pub fn character(states: &str) -> CharacterData {
    character_with("", states, ACTIONS)
}

/// A character with commands of its own, whose file is one of its state files as a `.cmd` is,
/// and with its own actions.
pub fn character_with(commands: &str, states: &str, actions: &str) -> CharacterData {
    character_sized(
        Size::new(GAME_WIDTH, GAME_HEIGHT),
        GAME_WIDTH,
        commands,
        states,
        actions,
    )
}

/// A character written for a `localcoord` of `local_size`, for a game `game_width` wide, with
/// commands, states and actions as [`character_with`] takes them.
pub fn character_sized(
    local_size: Size,
    game_width: u32,
    commands: &str,
    states: &str,
    actions: &str,
) -> CharacterData {
    let command_file = TextFile::parse(commands);
    let commands = CommandList::from_text(&command_file, mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    // A character with no commands has no file of them to hold states.
    let command_states = (!commands.names().is_empty()).then_some(command_file);
    let files = [
        Some(TextFile::parse(states)),
        command_states,
        Some(TextFile::parse(COMMON)),
    ];
    for file in files.into_iter().flatten() {
        let mut cursor = StateFileCursor::new(file, true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        local_size,
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, local_size.width, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(actions)),
        commands,
        builder.finish(),
        game_width,
    )
    .unwrap()
}

pub struct Fight {
    pub stage: StageDefinition,
    pub fight_screen: FightScreenDefinition,
    pub first: CharacterData,
    pub second: CharacterData,
}

impl Fight {
    pub fn new(first: &str, second: &str) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(ROUND)),
            first: character(first),
            second: character(second),
        }
    }

    pub fn data(&self) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.first, &self.second],
            Size::new(GAME_WIDTH, GAME_HEIGHT),
        )
    }

    pub fn start(&self) -> FightState {
        FightState::new(self.data(), Random::new(1), 99)
    }

    /// Ticks until `done`, giving how many it took, or panics after `patience`.
    pub fn until(
        &self,
        state: &mut FightState,
        patience: usize,
        what: &str,
        done: impl Fn(&FightState) -> bool,
    ) -> usize {
        for count in 1..=patience {
            state.tick(&self.data(), NOTHING);
            if done(state) {
                return count;
            }
        }
        panic!("never {what}");
    }
}
