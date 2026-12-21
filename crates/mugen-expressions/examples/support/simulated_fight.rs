//! A made-up fight that plays out the same on every platform, for what needs a fight to
//! evaluate expressions in before there are states to run one: a benchmark, and tests that
//! compare results. Numbers here only have to look like a fight, and to keep moving.

use mugen_expressions::cell::{self, *};
use mugen_expressions::{
    Axis, MoveType, PlayerIndex, Redirection, ScreenAxis, StateType, StoredValue, TeamMode, Trigger, TriggerSource,
    Unit, Value, CONST_KEYS,
};

const PLAYER_COUNT: usize = 4;
const FIGHTER_COUNT: usize = 2;
const MAXIMUM_COMMANDS: usize = 500;
const CELL_COUNT: usize = cell::FIRST_COMMAND + MAXIMUM_COMMANDS;
const MAXIMUM_ACTIVE_COMMANDS: usize = 4;
const FIRST_PLAYER_ID: i32 = 56;
const GAME_WIDTH: f64 = 640.0;
const STANDARD_SCALE: f64 = 2.0;

pub struct SimulatedPlayer {
    pub cells: Vec<i32>,
    pub float_variables: [f32; 40],
    system_float_variables: [f32; 5],
    position_x: f64,
    position_y: f64,
    velocity_x: f64,
    velocity_y: f64,
    active_commands: [u16; MAXIMUM_ACTIVE_COMMANDS],
    seed: u32,
    scale: f64,
    pub current_state: usize,
    state_ends_at: i32,
}

pub struct SimulatedFight {
    pub players: Vec<SimulatedPlayer>,
    pub random_seed: i32,
    tick: i32,
    const_values: Vec<f64>,
    command_count: usize,
    state_cycle: Vec<(i32, usize)>,
}

fn mix(value: u32) -> u32 {
    let mut mixed = value.wrapping_mul(0x9E37_79B1);
    mixed ^= mixed >> 15;
    mixed.wrapping_mul(0x85EB_CA77)
}

impl SimulatedFight {
    /// `state_cycle` lists the state numbers and places a fighter moves between.
    pub fn new(command_count: usize, state_cycle: Vec<(i32, usize)>, second_ai_level: i32) -> Self {
        let players = (0..PLAYER_COUNT)
            .map(|index| {
                let mut cells = vec![0; CELL_COUNT];
                cells[LIFE] = 1000;
                cells[LIFE_MAXIMUM] = 1000;
                cells[POWER_MAXIMUM] = 3000;
                cells[ROUND_STATE] = 2;
                cells[ALIVE] = 1;
                cells[ENEMY_COUNT] = 1;
                cells[ROUND_NUMBER] = 1;
                cells[MATCH_NUMBER] = 1;
                cells[TICKS_PER_SECOND] = 60;
                cells[ID] = FIRST_PLAYER_ID + index as i32;
                cells[TEAM_SIDE] = 1 + (index as i32 & 1);
                cells[FACING] = if index & 1 == 0 { 1 } else { -1 };
                cells[PALETTE_NUMBER] = 1;
                cells[AI_LEVEL] = if index == 1 { second_ai_level } else { 0 };
                SimulatedPlayer {
                    cells,
                    float_variables: [0.0; 40],
                    system_float_variables: [0.0; 5],
                    position_x: if index & 1 == 0 { -160.0 } else { 160.0 },
                    position_y: 0.0,
                    velocity_x: 0.0,
                    velocity_y: 0.0,
                    active_commands: [0; MAXIMUM_ACTIVE_COMMANDS],
                    seed: 0x1000 + index as u32,
                    scale: STANDARD_SCALE,
                    current_state: 0,
                    state_ends_at: 0,
                }
            })
            .collect();
        Self {
            players,
            random_seed: 12345,
            tick: 0,
            const_values: (0..CONST_KEYS.len()).map(|index| 1.0 + index as f64 * 0.75).collect(),
            command_count,
            state_cycle,
        }
    }

    /// What changes between ticks, whatever state code does.
    pub fn begin_tick(&mut self) {
        self.tick += 1;
        let tick = self.tick;
        for index in 0..FIGHTER_COUNT {
            let cycle_length = self.state_cycle.len().max(1);
            let commands = self.command_count.min(MAXIMUM_COMMANDS);
            let player = &mut self.players[index];
            player.cells[TIME] += 1;
            player.cells[ANIMATION_TIME] -= 1;
            player.cells[GAME_TIME] = tick;
            if tick >= player.state_ends_at && !self.state_cycle.is_empty() {
                player.seed = mix(player.seed);
                let (state_number, state_index) = self.state_cycle[player.seed as usize % cycle_length];
                player.cells[PREVIOUS_STATE_NUMBER] = player.cells[STATE_NUMBER];
                player.cells[STATE_NUMBER] = state_number;
                player.cells[ANIMATION] = state_number;
                player.cells[TIME] = 0;
                player.cells[ANIMATION_TIME] = -((player.seed >> 8) as i32 % 40);
                player.cells[CONTROL] = (state_number < 200) as i32;
                let state_type = if (40..60).contains(&state_number) || (600..700).contains(&state_number) {
                    StateType::Air
                } else if (10..13).contains(&state_number) || (400..500).contains(&state_number) {
                    StateType::Crouching
                } else if state_number >= 5100 {
                    StateType::LyingDown
                } else {
                    StateType::Standing
                };
                player.cells[STATE_TYPE] = state_type_number(state_type);
                let move_type = if (200..1000).contains(&state_number) {
                    MoveType::Attack
                } else if state_number >= 5000 {
                    MoveType::BeingHit
                } else {
                    MoveType::Idle
                };
                player.cells[MOVE_TYPE] = move_type_number(move_type);
                player.current_state = state_index;
                player.state_ends_at = tick + 20 + (player.seed >> 16) as i32 % 80;
            }
            player.cells[POWER] = (player.cells[POWER] + 3).min(3000);
            player.seed = mix(player.seed);
            player.cells[LIFE] = 1000 - (tick / 7) % 900;
            player.cells[MOVE_HIT] = ((player.seed >> 3) & 15 == 0) as i32;
            player.cells[MOVE_CONTACT] = player.cells[MOVE_HIT];
            player.velocity_x = ((player.seed >> 11) & 15) as f64 * 0.5 - 3.0;
            player.position_x = (player.position_x + player.velocity_x).clamp(-300.0, 300.0);
            player.position_y = if player.cells[STATE_TYPE] == state_type_number(StateType::Air) {
                -((tick % 64) as f64) * 2.5
            } else {
                0.0
            };
            player.velocity_y = player.position_y * 0.125;
            for slot in 0..MAXIMUM_ACTIVE_COMMANDS {
                let old = player.active_commands[slot] as usize;
                player.cells[FIRST_COMMAND + old] = 0;
                if commands > 0 && (player.seed >> (20 + slot)) & 3 == 0 {
                    let new = (mix(player.seed ^ slot as u32) as usize) % commands;
                    player.active_commands[slot] = new as u16;
                    player.cells[FIRST_COMMAND + new] = 1;
                }
            }
        }
    }

    pub fn set_scale(&mut self, player: PlayerIndex, scale: f64) {
        self.players[player].scale = scale;
    }

    /// Mixes what the fighters' expressions wrote into `checksum`.
    pub fn mix_results_into(&self, checksum: u32) -> u32 {
        let mut mixed = checksum;
        for player in &self.players[..FIGHTER_COUNT] {
            for at in FIRST_VARIABLE..FIRST_SYSTEM_VARIABLE {
                mixed = mixed.rotate_left(1) ^ player.cells[at] as u32;
            }
        }
        mixed ^ self.random_seed as u32
    }
}

impl TriggerSource for SimulatedFight {
    #[inline(always)]
    fn cells(&self, player: PlayerIndex) -> &[i32] {
        &self.players[player].cells
    }

    fn read(&mut self, target: PlayerIndex, trigger: &Trigger, argument: Value) -> StoredValue {
        let tick = self.tick;
        let player = &self.players[target];
        let float = |value: f32| StoredValue::Float(value as f64);
        match *trigger {
            Trigger::Random => {
                // 2147483647 is 2^31 - 1, so what is above 31 bits folds back with no division,
                // which on these CPUs is a slow call to a software helper.
                const MODULUS: u64 = 0x7FFF_FFFF;
                let product = self.random_seed as u64 * 16807;
                let mut folded = (product & MODULUS) + (product >> 31);
                if folded >= MODULUS {
                    folded -= MODULUS;
                }
                self.random_seed = folded as i32;
                StoredValue::Int(self.random_seed % 1000)
            }
            Trigger::FloatVariable => match player.float_variables.get(argument.to_int() as usize) {
                Some(value) => float(*value),
                None => StoredValue::Bottom,
            },
            Trigger::SystemFloatVariable => match player.system_float_variables.get(argument.to_int() as usize) {
                Some(value) => float(*value),
                None => StoredValue::Bottom,
            },
            Trigger::Position(Axis::X) => float(player.position_x as f32),
            Trigger::Position(_) => float(player.position_y as f32),
            Trigger::Velocity(Axis::X) => float(player.velocity_x as f32 * player.cells[FACING] as f32),
            Trigger::Velocity(_) => float(player.velocity_y as f32),
            Trigger::ScreenPosition(ScreenAxis::X) => float(player.position_x as f32 + 320.0),
            Trigger::ScreenPosition(_) => float(player.position_y as f32 + 400.0),
            Trigger::OpponentDistance(Axis::X) | Trigger::OpponentBodyDistance(Axis::X) => {
                let other = &self.players[target ^ 1];
                float(((other.position_x - player.position_x) * player.cells[FACING] as f64) as f32)
            }
            Trigger::OpponentDistance(_) | Trigger::OpponentBodyDistance(_) => {
                float((self.players[target ^ 1].position_y - player.position_y) as f32)
            }
            Trigger::ParentDistance(_) | Trigger::RootDistance(_) => {
                if target >= FIGHTER_COUNT {
                    float((player.position_x - self.players[target & 1].position_x) as f32)
                } else {
                    StoredValue::Bottom
                }
            }
            Trigger::CameraPosition(_) | Trigger::HitVelocity(_) => float(0.0),
            Trigger::BackEdgeDistance | Trigger::BackEdgeBodyDistance => float((300.0 + player.position_x) as f32),
            Trigger::FrontEdgeDistance | Trigger::FrontEdgeBodyDistance => float((300.0 - player.position_x) as f32),
            Trigger::LeftEdge | Trigger::BackEdge => float(-320.0),
            Trigger::RightEdge | Trigger::FrontEdge => float(320.0),
            Trigger::TopEdge => float(-400.0),
            Trigger::BottomEdge => float(80.0),
            Trigger::GameWidth | Trigger::ScreenWidth => float(GAME_WIDTH as f32),
            Trigger::GameHeight | Trigger::ScreenHeight => float(480.0),
            Trigger::CameraZoom => float(1.0),
            Trigger::Const240p => float((GAME_WIDTH * argument.to_float() as f64 / 320.0) as f32),
            Trigger::Const480p => float((GAME_WIDTH * argument.to_float() as f64 / 640.0) as f32),
            Trigger::Const720p => float((GAME_WIDTH * argument.to_float() as f64 / 1280.0) as f32),
            Trigger::Const(key) => {
                let value = self.const_values[key.0 as usize];
                if key.info().is_float || key.info().unit != Unit::None {
                    float(value as f32)
                } else {
                    StoredValue::Int(value as i32)
                }
            }
            Trigger::HitVariable(key) => {
                if key.unit() == Unit::None {
                    StoredValue::Int(key as i32 + (tick & 3))
                } else {
                    float(key as i32 as f32 * 0.5)
                }
            }
            Trigger::AnimationElement { element, time } => {
                let elapsed = player.cells[TIME] - element * 4;
                if element > 64 {
                    StoredValue::Bottom
                } else {
                    StoredValue::Int(time.contains(elapsed) as i32)
                }
            }
            Trigger::AnimationElementTime => {
                let element = argument.to_int();
                if (1..=64).contains(&element) {
                    StoredValue::Int(player.cells[TIME] - element * 4)
                } else {
                    StoredValue::Bottom
                }
            }
            Trigger::AnimationElementNumber => {
                StoredValue::Int(1 + (player.cells[TIME] + argument.to_int()).rem_euclid(16) / 4)
            }
            Trigger::AnimationExists | Trigger::SelfAnimationExists => {
                StoredValue::Int((mix(argument.to_int() as u32) & 7 != 0) as i32)
            }
            Trigger::TimeModulo { divisor, remainder } => {
                StoredValue::Int(remainder.contains(player.cells[TIME] % divisor) as i32)
            }
            Trigger::ExplodCount | Trigger::HelperCount | Trigger::TargetCount | Trigger::ProjectileCountById => {
                // A real count walks a short list.
                let id = argument.to_int() as u32;
                let mut count = 0;
                for slot in 0..4u32 {
                    count += (mix(id.wrapping_add(slot)) & 31 == 0) as i32;
                }
                StoredValue::Int(count)
            }
            Trigger::InGuardDistance => StoredValue::Int(((player.seed >> 7) & 7 == 0) as i32),
            Trigger::IsHelper | Trigger::IsHelperWithId => StoredValue::Int((target >= FIGHTER_COUNT) as i32),
            Trigger::PlayerIdExists => StoredValue::Int(
                (FIRST_PLAYER_ID..FIRST_PLAYER_ID + PLAYER_COUNT as i32).contains(&argument.to_int()) as i32,
            ),
            Trigger::ProjectileContact { expected, time, .. } => {
                let answer = if tick & 63 == 0 {
                    time.contains(0) == expected
                } else {
                    !expected
                };
                StoredValue::Int(answer as i32)
            }
            Trigger::ProjectileContactTime(_) | Trigger::ProjectileCancelTime => StoredValue::Int(-1),
            Trigger::HitDefinitionAttribute { attributes, negated } => {
                let matches = player.cells[MOVE_TYPE] == move_type_number(MoveType::Attack)
                    && attributes.states & 1 != 0
                    && attributes.kinds & 1 != 0;
                StoredValue::Int((matches != negated) as i32)
            }
            Trigger::TeamMode { value, negated } => StoredValue::Int(((value == TeamMode::Single) != negated) as i32),
            _ => StoredValue::Int(0),
        }
    }

    /// A fighter's opponent is the other fighter, and a helper's its root's.
    fn opponent(&self, player: PlayerIndex) -> Option<PlayerIndex> {
        Some((player & 1) ^ 1)
    }

    /// Every name, author and stage text here is `a`.
    fn text_matches(&self, _target: PlayerIndex, trigger: &Trigger, text: &str) -> bool {
        match *trigger {
            Trigger::Name { negated, .. } | Trigger::StageVariable { negated, .. } => (text == "a") != negated,
            _ => false,
        }
    }

    fn redirect(&self, from: PlayerIndex, redirection: Redirection, argument: Option<i32>) -> Option<PlayerIndex> {
        match redirection {
            Redirection::Enemy | Redirection::EnemyNear => (argument.unwrap_or(0) == 0).then_some(from ^ 1),
            Redirection::Helper => match argument {
                Some(id) if mix(id as u32) & 3 == 0 => Some(FIGHTER_COUNT + (from & 1)),
                None if self.tick & 1 == 0 => Some(FIGHTER_COUNT + (from & 1)),
                _ => None,
            },
            Redirection::Parent | Redirection::Root => (from >= FIGHTER_COUNT).then_some(from & 1),
            Redirection::Target => (self.players[from].cells[MOVE_HIT] != 0).then_some(from ^ 1),
            Redirection::Partner => None,
            Redirection::PlayerId => argument.and_then(|id| {
                let place = id - FIRST_PLAYER_ID;
                (0..PLAYER_COUNT as i32).contains(&place).then_some(place as usize)
            }),
        }
    }

    #[inline(always)]
    fn scale(&self, player: PlayerIndex) -> f64 {
        self.players[player].scale
    }

    fn set_variable(&mut self, player: PlayerIndex, index: usize, value: i32) {
        self.players[player].cells[FIRST_VARIABLE + index] = value;
    }

    fn set_float_variable(&mut self, player: PlayerIndex, index: usize, value: f32) {
        self.players[player].float_variables[index] = value;
    }
}
