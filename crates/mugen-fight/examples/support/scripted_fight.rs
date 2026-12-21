//! A fight played out by a script, the same on every platform: what a benchmark times and what
//! compares platforms. It walks, crouches, jumps and turns, goes on long enough to reach the stage's
//! ends, presses attacks and goes through the motions of special moves, and those that reach hit
//! or are guarded. It is a match with its rounds, intros and win poses, and its presses can skip
//! those as a player's would.

use mugen_expressions::cell;
use mugen_fight::{
    ButtonSource, Controller, FightCharacters, FightData, FightState, RootPlayer, TeamMember, Teams, MOST_ROOT_PLAYERS,
};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

/// How long a fight goes on.
pub const TICKS: usize = 3600;
/// How long, at most, each player holds one thing.
const MOST_HELD_TICKS: u32 = 64;
/// How long a step of a motion is held, a pace that a command's time allows.
const MOTION_STEP_TICKS: u32 = 3;
const ATTACKS: [PlayerButton; 6] = [
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
];
const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);
const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
const BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
const NOTHING: ButtonSet = ButtonSet::EMPTY;
/// The motions it goes through, directions as they are for a player facing right.
const MOTIONS: [[ButtonSet; 3]; 4] = [
    [DOWN, DOWN.union(FORWARD), FORWARD],
    [DOWN, DOWN.union(BACK), BACK],
    [FORWARD, DOWN, DOWN.union(FORWARD)],
    [FORWARD, NOTHING, FORWARD],
];
const FIRST_SEED: u32 = 0x4D55_4745;
const SECOND_SEED: u32 = 0x4E31_2E31;
/// What the fight's own random numbers start from.
const RANDOM_SEED: i32 = 20_260_101;
/// The counts of a round's timer: short, so the script's time sees rounds end, win poses and
/// the next round start, which a timer of 99 doesn't leave room for.
const ROUND_TIME: i32 = 20;
const CHECKSUM_ROTATION: u32 = 7;

/// A small generator of its own, so a script doesn't depend on what the fight draws.
#[derive(Clone, Copy)]
struct ScriptRandom {
    value: u32,
}

impl ScriptRandom {
    fn next(&mut self) -> u32 {
        self.value ^= self.value << 13;
        self.value ^= self.value >> 17;
        self.value ^= self.value << 5;
        self.value
    }
}

/// One player's script: hold something for a while, then something else.
#[derive(Clone, Copy)]
struct PlayerScript {
    random: ScriptRandom,
    held: ButtonSet,
    ticks_left: u32,
    /// What is left to do of what it is doing, last first.
    planned: [ButtonSet; 4],
    planned_count: usize,
}

impl PlayerScript {
    fn new(seed: u32) -> Self {
        Self {
            random: ScriptRandom { value: seed },
            held: ButtonSet::EMPTY,
            ticks_left: 0,
            planned: [NOTHING; 4],
            planned_count: 0,
        }
    }

    /// A motion, then the button that ends it.
    fn plan_motion(&mut self) {
        let motion = MOTIONS[(self.random.next() as usize) % MOTIONS.len()];
        let attack = ATTACKS[(self.random.next() as usize) % ATTACKS.len()];
        self.planned = [motion[2].with(attack), motion[2], motion[1], motion[0]];
        self.planned_count = self.planned.len();
    }

    fn next(&mut self) -> ButtonSet {
        if self.ticks_left == 0 && self.planned_count > 0 {
            self.planned_count -= 1;
            self.held = self.planned[self.planned_count];
            self.ticks_left = MOTION_STEP_TICKS;
        }
        if self.ticks_left == 0 {
            self.ticks_left = self.random.next() % MOST_HELD_TICKS + 1;
            let right = ButtonSet::EMPTY.with(PlayerButton::Right);
            let left = ButtonSet::EMPTY.with(PlayerButton::Left);
            let up = ButtonSet::EMPTY.with(PlayerButton::Up);
            let down = ButtonSet::EMPTY.with(PlayerButton::Down);
            let mut plan_motion = false;
            self.held = match self.random.next() % 12 {
                0 | 1 => right,
                2 => left,
                3 => down,
                4 => up,
                5 => up.union(right),
                6 => up.union(left),
                7 | 8 => {
                    self.ticks_left = MOTION_STEP_TICKS;
                    ButtonSet::EMPTY.with(ATTACKS[(self.random.next() as usize) % ATTACKS.len()])
                }
                9 | 10 => {
                    plan_motion = true;
                    ButtonSet::EMPTY
                }
                _ => ButtonSet::EMPTY,
            };
            if plan_motion {
                self.plan_motion();
            }
        }
        self.ticks_left -= 1;
        self.held
    }
}

/// The buttons of both players, tick by tick.
#[derive(Clone, Copy)]
pub struct FightScript {
    first: PlayerScript,
    second: PlayerScript,
}

impl FightScript {
    pub fn new() -> Self {
        Self {
            first: PlayerScript::new(FIRST_SEED),
            second: PlayerScript::new(SECOND_SEED),
        }
    }

    /// A script for the fight of [`turns_data`] in which the first side loses a round in time
    /// for its next member to come in. Which side a scripted fight's rounds go to is down to
    /// chance, so its first player's seed is its own.
    #[allow(dead_code, reason = "the turns tests use it, not every example")]
    pub fn for_turns() -> Self {
        /// What it changes of the first player's seed: one, the first change under which the
        /// first side of [`turns_data`] loses a round within [`TICKS`].
        const TURNS_FIRST_SEED_CHANGE: u32 = 1;
        Self {
            first: PlayerScript::new(FIRST_SEED ^ TURNS_FIRST_SEED_CHANGE),
            second: PlayerScript::new(SECOND_SEED),
        }
    }

    pub fn next(&mut self) -> [ButtonSet; 2] {
        [self.first.next(), self.second.next()]
    }
}

/// Scripts of their own for the root players no person plays, such as the partners of a fight
/// of two against two: they fight as the people's scripts do, without the computer. A rollback
/// saves and restores them with the fight.
#[derive(Clone, Copy)]
pub struct ScriptedPartners {
    scripts: [PlayerScript; MOST_ROOT_PLAYERS],
}

impl ScriptedPartners {
    pub fn new() -> Self {
        Self {
            scripts: std::array::from_fn(|slot| PlayerScript::new(FIRST_SEED ^ SECOND_SEED.rotate_left(slot as u32))),
        }
    }
}

impl ButtonSource for ScriptedPartners {
    fn hold(&mut self, fight: &FightState, _data: &FightData, by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS]) {
        for (slot, root) in fight.players.roots().iter().enumerate() {
            if !matches!(root.controller, Controller::Person { .. }) {
                by_root[slot] = self.scripts[slot].next();
            }
        }
    }
}

pub fn new_fight(data: FightData) -> FightState {
    FightState::new(data, Random::new(RANDOM_SEED), ROUND_TIME)
}

/// Folds what a tick decided into `checksum`, bit for bit: anything that differs between two
/// platforms, however little, shows.
pub fn fold_state(checksum: u32, state: &FightState) -> u32 {
    let mut checksum = checksum;
    let mut fold = |value: u32| checksum = checksum.rotate_left(CHECKSUM_ROTATION) ^ value;
    let split = |value: f64| {
        let bits = value.to_bits();
        [bits as u32, (bits >> 32) as u32]
    };
    for player in &state.players {
        for cell in &player.cells {
            fold(*cell as u32);
        }
        for value in [
            player.position.x,
            player.position.y,
            player.velocity.x,
            player.velocity.y,
        ] {
            let [low, high] = split(value);
            fold(low);
            fold(high);
        }
        fold(player.facing.as_cell() as u32);
        fold(player.animation.element() as u32);
    }
    for sound in &state.sounds {
        fold(sound.tick);
        fold(sound.sound.group as u32);
        fold(sound.sound.number as u32);
        fold(sound.volume.to_bits());
        fold(sound.screen_x as u32);
    }
    // The sparks of hits are among the explods.
    for explod in &state.explods {
        fold(explod.animation_index as u32);
        for value in [explod.position.x, explod.position.y] {
            let [low, high] = split(value);
            fold(low);
            fold(high);
        }
    }
    let round = &state.round;
    const NOT_NOW: i32 = -1;
    for value in [
        round.phase().number(),
        round.call_ticks().unwrap_or(NOT_NOW),
        round.fight_ticks().unwrap_or(NOT_NOW),
        round.ending_ticks().unwrap_or(NOT_NOW),
        round.pose_ticks().unwrap_or(NOT_NOW),
        round.time_left,
    ] {
        fold(value as u32);
    }
    let score = &state.score;
    for value in [score.round_number, score.wins[0], score.wins[1], score.draws] {
        fold(value as u32);
    }
    fold(state.announcements.iter().count() as u32);
    let camera = state.camera.position();
    for value in [camera.x, camera.y] {
        let [low, high] = split(value);
        fold(low);
        fold(high);
    }
    // The buttons every root player held.
    for player in &state.input.players {
        fold(player.held.bits() as u32);
    }
    checksum
}

/// The checksum of a whole fight.
pub fn fight_checksum(data: FightData) -> u32 {
    let mut state = new_fight(data);
    let mut script = FightScript::new();
    let mut checksum = 0;
    for _ in 0..TICKS {
        state.tick(&data, script.next());
        checksum = fold_state(checksum, &state);
    }
    checksum
}

/// The levels the computer plays each side's partner at in a fight of two against two.
pub const PARTNER_LEVELS: [i32; 2] = [6, 2];

/// The fight of `data`, two against two: each side's character twice, the leaders played by the
/// script's people, the partners by the computer at [`PARTNER_LEVELS`], or by
/// [`ScriptedPartners`] where no computer plays.
pub fn simul_data(data: FightData) -> FightData {
    let (first, second) = (data.characters.get(0), data.characters.get(1));
    let partner = |side: usize| {
        let character = side + PARTNER_LEVELS.len();
        RootPlayer::partner_on(
            side,
            character,
            Controller::Computer {
                level: PARTNER_LEVELS[side],
            },
        )
    };
    FightData {
        characters: FightCharacters::new([first, second, first, second]),
        teams: Teams::new(&[RootPlayer::alone_on(0), partner(0), RootPlayer::alone_on(1), partner(1)]),
        ..data
    }
}

/// The members of the first side in a fight in turns, by their index among the fight's characters
/// in [`turns_data`]: the first character, the second, then the first again.
pub const TURNS_MEMBERS: [usize; 3] = [0, 2, 3];

/// The fight of `data`, the first side fighting in turns: three members, the first character, the
/// second, then the first again, against the second character alone. The script's people play
/// both sides, and what the first holds as the match starts and after each lost round turns its
/// order.
pub fn turns_data(data: FightData) -> FightData {
    let (first, second) = (data.characters.get(0), data.characters.get(1));
    let members = TURNS_MEMBERS.map(|character| TeamMember {
        character,
        palette_number: 1,
        controller: Controller::Person { input: 0 },
    });
    FightData {
        characters: FightCharacters::new([first, second, second, first]),
        teams: Teams::versus().with_turns(0, &members),
        ..data
    }
}

/// The checksum of the scripted fight played in turns, three against one.
pub fn turns_fight_checksum(data: FightData) -> u32 {
    fight_checksum(turns_data(data))
}

/// How many attacks of a fight hit, and how many were guarded.
pub struct Contacts {
    pub hits: u32,
    pub guards: u32,
}

/// What the scripted fight's attacks did: an attack counts on the tick it first touches.
pub fn fight_contacts(data: FightData) -> Contacts {
    let mut state = new_fight(data);
    let mut script = FightScript::new();
    let mut contacts = Contacts { hits: 0, guards: 0 };
    for _ in 0..TICKS {
        state.tick(&data, script.next());
        for player in &state.players {
            contacts.hits += u32::from(player.cells[cell::MOVE_HIT] == 1);
            contacts.guards += u32::from(player.cells[cell::MOVE_GUARDED] == 1);
        }
    }
    contacts
}

/// How the scripted match went.
pub struct MatchOutcome {
    pub rounds: i32,
    pub wins: [i32; 2],
    pub winner: Option<usize>,
    /// The tick the match ended on, if it did within the script.
    pub ended_on: Option<usize>,
}

pub fn fight_outcome(data: FightData) -> MatchOutcome {
    let mut state = new_fight(data);
    let mut script = FightScript::new();
    let mut ended_on = None;
    for tick in 0..TICKS {
        state.tick(&data, script.next());
        if ended_on.is_none() && state.score.is_over() {
            ended_on = Some(tick);
        }
    }
    MatchOutcome {
        rounds: state.score.round_number,
        wins: state.score.wins,
        winner: state.score.winner,
        ended_on,
    }
}
