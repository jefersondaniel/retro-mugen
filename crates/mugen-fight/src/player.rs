//! [`Player`]: one player of a fight, the part that changes.

use mugen_animations::{Animation, AnimationState};
use mugen_characters::{CharacterData, PlayerConstants};
use mugen_commands::{CommandRoom, PlayerCommands};
use mugen_expressions::cell;
use mugen_expressions::{HitAttributes, MoveType, StateType};
use mugen_geometry::{CharacterSpace, GameVector, LocalScale, LocalVector, StageSpace};
use mugen_stages::StagePlayer;
use mugen_states::{Assertion, Assertions, Physics};

use crate::explod::PlayerInSlot;
use crate::helper::Helper;
use crate::hit_definition::REFERENCE_GAME_WIDTH;
use crate::palette_effect::PaletteEffect;
use crate::palette_remap::PaletteRemaps;
use crate::player_drawing::PlayerDrawing;
use crate::player_size::PlayerSize;
use crate::projectile::{Projectile, ProjectileContact, PROJECTILES_PER_PLAYER};
use crate::{Attack, Controller, Facing, GetHit, HitDefinition, Hold, MoveTimes, RootPlayer};

/// How many `FVar`s a player has.
pub const FLOAT_VARIABLE_COUNT: usize = mugen_expressions::FLOAT_VARIABLE_COUNT;
/// How many `SysFVar`s a player has.
pub const SYSTEM_FLOAT_VARIABLE_COUNT: usize = 5;
/// The `VictoryQuote` that leaves the quote to chance, as each match starts.
pub const RANDOM_QUOTE: i32 = -1;

/// The state a player starts a round in.
const START_STATE: i32 = 5900;

/// How many slots `HitOverride` has.
pub const HIT_OVERRIDE_SLOTS: usize = 8;
/// How many slots `HitBy` and `NotHitBy` share.
pub const HIT_BY_SLOTS: usize = 2;
/// What `defence` and `attack` are written in.
const PERCENT: f32 = 100.0;

/// What a `Helper` decided of the helper it makes.
pub(crate) struct HelperStart {
    /// Its `ID`, the next of the match's.
    pub id: i32,
    pub helper: Helper,
    pub state: i32,
    pub position: GameVector,
    pub facing: Facing,
    /// Game units per unit of its character.
    pub scale: f64,
    /// Game units per unit of a game 320 wide.
    pub reference_scale: f64,
}

/// What a new round can keep of a player, held while it starts again.
#[derive(Clone, Copy)]
pub(crate) struct KeptBetweenRounds {
    power: i32,
    rounds_existed: i32,
    variables: [i32; cell::VARIABLE_COUNT],
    float_variables: [f32; FLOAT_VARIABLE_COUNT],
    /// Put back only by [`Player::keep_life`].
    life: i32,
}

impl KeptBetweenRounds {
    /// What a member of a team coming in after this player takes over: only the power. It is a
    /// new player, with no round behind it and no
    /// variables set.
    pub(crate) fn handed_to_a_new_member(self) -> Self {
        Self {
            power: self.power,
            rounds_existed: 0,
            variables: [0; cell::VARIABLE_COUNT],
            float_variables: [0.0; FLOAT_VARIABLE_COUNT],
            life: 0,
        }
    }
}

/// One of the two slots of what can hit a player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HitBySlot {
    pub attributes: HitAttributes,
    /// Ticks more it holds. At 0 it goes back to letting everything hit.
    pub time: i32,
}

impl Default for HitBySlot {
    fn default() -> Self {
        Self {
            attributes: HitAttributes::ALL,
            time: 0,
        }
    }
}

/// One of the slots of `HitOverride`: hits it matches send the player to a state of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HitOverrideSlot {
    pub attributes: HitAttributes,
    pub state: i32,
    /// Ticks more it holds; -1 for as long as nothing replaces it.
    pub time: i32,
    pub force_air: bool,
}

impl HitOverrideSlot {
    pub fn is_on(&self) -> bool {
        self.time != 0
    }
}

/// What `Width` says for this tick, in the character's own coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayerWidth {
    pub edge_front: i32,
    pub edge_back: i32,
    pub player_front: i32,
    pub player_back: i32,
}

/// A player of a fight, a root player or a helper: all a fight changes of it, and nothing it
/// could read from its character.
///
/// What triggers ask about most is in [`cells`](Self::cells), one flat array of ints, so an
/// answer is one load. They aren't a copy of anything: this is where a player's
/// state number, time, control and variables are.
#[derive(PartialEq, Debug)]
pub struct Player {
    /// Whether its slot holds someone: for a root player, until a scene after the match takes
    /// it off; for a helper, until it goes. What a free slot holds means nothing.
    pub in_use: bool,
    /// The side it fights for: its own for a root player, its root's for a helper.
    pub side: usize,
    /// Its player number, from 1, which says where the stage starts it: its root's for a helper.
    pub player_number: usize,
    /// Which of the fight's characters it is: its root's for a helper.
    pub character: usize,
    /// Who plays it, as the member it fights as: its root's for a helper. It is set as it
    /// starts, so that a tick reads it here rather than working it out from the teams.
    pub controller: Controller,
    /// Who it fights, its `P2`: the nearest of the other side's players, worked out as each tick
    /// begins and again before it runs its states. `None` when there is no one it can fight: they
    /// all lie knocked out.
    pub opponent: Option<usize>,
    /// The last of the other side's players it had as its `P2`, a root player or a `player`
    /// helper, which it turns to when it has none: by its slot and `ID`, so that one taking the
    /// slot after it has gone isn't taken for it (see [`faced_opponent`](Self::faced_opponent)).
    pub last_opponent: Option<PlayerInSlot>,
    /// What makes it a helper, and whose: `None` for a root player.
    pub helper: Option<Helper>,
    /// What `Trans` and the `Angle` controllers change in how it is drawn.
    pub drawing: PlayerDrawing,
    /// The quote `VictoryQuote` chose, from 0 to 99, or [`RANDOM_QUOTE`]. Kept for the match.
    pub victory_quote: i32,
    /// Its body's `size` constants.
    pub size: PlayerSize,
    /// See [`mugen_expressions::cell`]. Its length is the character's, and never changes.
    pub cells: Vec<i32>,
    /// What commands remember of what it pressed, for the command list of each root player's
    /// character: state code reads the list of whoever owns the states it runs.
    pub commands: PlayerCommands,
    /// Whether its commands are held as they are one more tick after a hit pause, which a
    /// character older than 1.0 has.
    pub commands_held_over: bool,
    /// How long more it can move during a `Pause` and during a `SuperPause`.
    pub move_times: MoveTimes,
    pub float_variables: [f32; FLOAT_VARIABLE_COUNT],
    pub system_float_variables: [f32; SYSTEM_FLOAT_VARIABLE_COUNT],
    /// From the middle of the stage and the floor. Which `localcoord` it is read in
    /// depends on whose state is running, so it is kept in none of them.
    pub position: GameVector,
    /// Which way it moves on the screen, not which way it faces.
    pub velocity: GameVector,
    pub facing: Facing,
    pub animation: AnimationState,
    /// Where what it plays is in its character's animations.
    pub animation_index: usize,
    pub physics: Physics,
    /// Where the state it is in is, among its state owner's. `None` for a number they don't
    /// have, which is allowed, and where nothing runs.
    pub state_index: Option<u32>,
    /// The character whose states it is running, and so whose coordinates what they read and
    /// write are in. Its own, until a throw says otherwise.
    pub state_owner: usize,
    /// How many more times it can jump in the air.
    pub air_jumps: i32,
    /// `PosFreeze` for this tick.
    pub position_frozen: bool,
    /// Who goes in front when they overlap.
    pub sprite_priority: i32,
    /// `AssertSpecial` flags. What state code sets on one tick is read on the next.
    pub assertions: Assertions,
    /// `ScreenBound` and `PlayerPush` for this tick.
    pub stays_on_screen: bool,
    pub moves_camera_x: bool,
    pub moves_camera_y: bool,
    pub pushes_players: bool,
    pub width: PlayerWidth,
    /// `Offset` and `draw.offset`, in game units: where it shows from where it is.
    pub draw_offset: GameVector,
    /// Whether [`draw_offset`](Self::draw_offset) holds the character's `draw.offset` yet. It
    /// doesn't while the player's states run on a tick, where it is only what `Offset` says; the
    /// `draw.offset` comes once they have run.
    pub draw_offset_has_size: bool,
    /// The character whose animations it plays: its own, unless `ChangeAnim2` played its state
    /// owner's.
    pub animation_owner: usize,
    /// Where the action it plays starts in its animation owner's
    /// [`CollisionTable`](mugen_animations::CollisionTable).
    pub boxes_from: u32,
    pub attack: Attack,
    pub get_hit: GetHit,
    /// What holds it in place, if anything does.
    pub hold: Option<Hold>,
    pub hit_by: [HitBySlot; HIT_BY_SLOTS],
    pub hit_overrides: [HitOverrideSlot; HIT_OVERRIDE_SLOTS],
    /// Whether a hit would be guarded: it holds back, idle with control or landing, or in a
    /// guarding state, in a state type that may guard. It is worked out once its state code has
    /// run, so hits go by the state that code left.
    pub guarding: bool,
    /// Whether it held back, relative to the way it faced, when its buttons were last read. The
    /// guard flag goes by it.
    pub holds_back: bool,
    /// Whether an enemy's attack or projectile was close enough in front of it to guard when the
    /// last hit check started: what walking back, starting to guard and `InGuardDist` go by
    /// until the next one. Follows Ikemen-GO: worked out with hits, not when asked.
    pub in_guard_distance: bool,
    /// How many ticks it has run since it last raised dust, which `MakeDust`'s `spacing` waits on.
    pub ticks_since_dust: i32,
    /// Whether the round's end has stopped it acting on its buttons: no commands, and nothing the
    /// engine starts from them.
    pub input_stopped: bool,
    /// Its projectiles, in the order it fired them, its helpers' among them. Its room is the most
    /// it can have, the fight's `PlayerProjectileMax`, so firing allocates nothing.
    pub projectiles: Vec<Projectile>,
    /// What its projectiles last did.
    pub projectile_contact: ProjectileContact,
    /// `PalFX`, or what a hit's `palfx` left.
    pub palette_effect: PaletteEffect,
    /// `RemapPal`. What a new round keeps of it: see
    /// [`carry_palette_remaps`](Self::carry_palette_remaps).
    pub palette_remaps: PaletteRemaps,
    /// Where its after-image runs among the fight's [`AfterImages`](crate::AfterImages), while
    /// one does.
    pub after_image: Option<usize>,
}

impl Clone for Player {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        let mut clone = Self::with_buffers(
            Vec::with_capacity(self.cells.capacity()),
            self.commands.clone(),
            Attack::with_lists(
                Vec::with_capacity(self.attack.targets.capacity()),
                Vec::with_capacity(self.attack.reached.capacity()),
            ),
            Vec::with_capacity(self.projectiles.capacity()),
        );
        clone.clone_from(self);
        clone
    }

    /// Naming every field means a new one can't be left out of a save, and the cells are
    /// written over, so saving allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        let Self {
            in_use,
            side,
            player_number,
            character,
            controller,
            opponent,
            last_opponent,
            helper,
            drawing,
            victory_quote,
            size,
            cells,
            commands,
            commands_held_over,
            move_times,
            float_variables,
            system_float_variables,
            position,
            velocity,
            facing,
            animation,
            animation_index,
            physics,
            state_index,
            state_owner,
            air_jumps,
            position_frozen,
            sprite_priority,
            assertions,
            stays_on_screen,
            moves_camera_x,
            moves_camera_y,
            pushes_players,
            width,
            draw_offset,
            draw_offset_has_size,
            animation_owner,
            boxes_from,
            attack,
            get_hit,
            hold,
            hit_by,
            hit_overrides,
            guarding,
            holds_back,
            in_guard_distance,
            ticks_since_dust,
            input_stopped,
            projectiles,
            projectile_contact,
            palette_effect,
            palette_remaps,
            after_image,
        } = source;
        self.in_use = *in_use;
        self.side = *side;
        self.player_number = *player_number;
        self.character = *character;
        self.controller = *controller;
        self.drawing = *drawing;
        self.victory_quote = *victory_quote;
        self.opponent = *opponent;
        self.last_opponent = *last_opponent;
        self.helper = *helper;
        self.size = *size;
        self.cells.clone_from(cells);
        self.commands.clone_from(commands);
        self.commands_held_over = *commands_held_over;
        self.move_times = *move_times;
        self.float_variables = *float_variables;
        self.system_float_variables = *system_float_variables;
        self.position = *position;
        self.velocity = *velocity;
        self.facing = *facing;
        self.animation = *animation;
        self.animation_index = *animation_index;
        self.physics = *physics;
        self.state_index = *state_index;
        self.state_owner = *state_owner;
        self.air_jumps = *air_jumps;
        self.position_frozen = *position_frozen;
        self.sprite_priority = *sprite_priority;
        self.assertions = *assertions;
        self.stays_on_screen = *stays_on_screen;
        self.moves_camera_x = *moves_camera_x;
        self.moves_camera_y = *moves_camera_y;
        self.pushes_players = *pushes_players;
        self.width = *width;
        self.draw_offset = *draw_offset;
        self.draw_offset_has_size = *draw_offset_has_size;
        self.animation_owner = *animation_owner;
        self.boxes_from = *boxes_from;
        self.attack.copy_from(attack);
        self.get_hit = *get_hit;
        self.hold = *hold;
        self.hit_by = *hit_by;
        self.hit_overrides = *hit_overrides;
        self.guarding = *guarding;
        self.holds_back = *holds_back;
        self.in_guard_distance = *in_guard_distance;
        self.ticks_since_dust = *ticks_since_dust;
        self.input_stopped = *input_stopped;
        self.projectiles.clone_from(projectiles);
        self.projectile_contact = *projectile_contact;
        self.palette_effect = *palette_effect;
        self.palette_remaps = *palette_remaps;
        self.after_image = *after_image;
    }
}

impl Default for Player {
    /// A player of no character in particular, with what a character that doesn't say has.
    fn default() -> Self {
        let mut cells = vec![0; cell::FIRST_COMMAND];
        cells[cell::LIFE] = DEFAULT_LIFE;
        cells[cell::LIFE_MAXIMUM] = DEFAULT_LIFE;
        cells[cell::POWER_MAXIMUM] = DEFAULT_POWER_MAXIMUM;
        Self::with_buffers(
            cells,
            PlayerCommands::default(),
            Attack::default(),
            Vec::with_capacity(PROJECTILES_PER_PLAYER),
        )
    }
}

impl Player {
    /// A root player's slot before it starts, with room for `cells` cells, the commands of
    /// `command_lists` lists of `command_room`, one for each root player, so that any character
    /// of the fight can take it over, and `projectiles` projectiles, its `PlayerProjectileMax`.
    pub(crate) fn root_slot(cells: usize, command_lists: usize, command_room: CommandRoom, projectiles: usize) -> Self {
        let mut player = Self::default();
        player.cells.reserve(cells.saturating_sub(player.cells.len()));
        player
            .projectiles
            .reserve_exact(projectiles.saturating_sub(player.projectiles.len()));
        player.commands = PlayerCommands::with_room(command_lists, command_room);
        player
    }

    /// A slot no one is in yet, with room for a helper of `cells` cells and the commands of
    /// `command_lists` lists of `command_room`.
    pub(crate) fn free_slot(cells: usize, command_lists: usize, command_room: CommandRoom) -> Self {
        let mut player = Self::with_buffers(
            Vec::with_capacity(cells),
            PlayerCommands::with_room(command_lists, command_room),
            Attack::default(),
            Vec::new(),
        );
        player.in_use = false;
        player
    }

    /// A player with what nothing has changed yet, in these buffers.
    fn with_buffers(cells: Vec<i32>, commands: PlayerCommands, attack: Attack, projectiles: Vec<Projectile>) -> Self {
        Self {
            in_use: true,
            side: 0,
            player_number: 1,
            character: 0,
            controller: Controller::Person { input: 0 },
            opponent: Some(1),
            last_opponent: None,
            helper: None,
            drawing: PlayerDrawing::default(),
            victory_quote: RANDOM_QUOTE,
            size: PlayerSize::default(),
            cells,
            commands,
            commands_held_over: false,
            move_times: MoveTimes::NONE,
            float_variables: [0.0; FLOAT_VARIABLE_COUNT],
            system_float_variables: [0.0; SYSTEM_FLOAT_VARIABLE_COUNT],
            position: GameVector::ZERO,
            velocity: GameVector::ZERO,
            facing: Facing::Right,
            animation: AnimationState::new(),
            animation_index: 0,
            physics: Physics::Standing,
            state_index: None,
            state_owner: 0,
            air_jumps: 0,
            position_frozen: false,
            sprite_priority: 0,
            assertions: Assertions::NONE,
            stays_on_screen: true,
            moves_camera_x: true,
            moves_camera_y: true,
            pushes_players: true,
            width: PlayerWidth::default(),
            draw_offset: GameVector::ZERO,
            draw_offset_has_size: false,
            animation_owner: 0,
            boxes_from: 0,
            attack,
            get_hit: GetHit::new(0, 1.0, 1.0),
            hold: None,
            hit_by: [HitBySlot::default(); HIT_BY_SLOTS],
            hit_overrides: [HitOverrideSlot::default(); HIT_OVERRIDE_SLOTS],
            guarding: false,
            holds_back: false,
            in_guard_distance: false,
            ticks_since_dust: 0,
            input_stopped: false,
            projectiles,
            projectile_contact: ProjectileContact::default(),
            palette_effect: PaletteEffect::default(),
            palette_remaps: PaletteRemaps::default(),
            after_image: None,
        }
    }
}

/// `life` of a player of no character.
const DEFAULT_LIFE: i32 = 1000;
/// `power` of a full bar of a player of no character.
const DEFAULT_POWER_MAXIMUM: i32 = 3000;

impl Player {
    /// `root`, which is `character`, where the stage says it starts, in the state a round starts
    /// in. It has no control, until the fight gives it, and no `ID` or opponent, until the fight
    /// says.
    pub fn at_start(
        root: &RootPlayer,
        character: &CharacterData,
        start: &StagePlayer,
        stage_scale: LocalScale<StageSpace>,
        game_width: u32,
    ) -> Self {
        let mut player = Self::default();
        let cell_count = character.states.cell_count();
        player.start_again(root, character, cell_count, start, stage_scale, game_width);
        player
    }

    /// Makes it what [`at_start`](Self::at_start) makes, in place: its lists keep their room, so
    /// a new round allocates nothing. It has `cell_count` cells, which must be at least its
    /// character's, so the states of any character with no more can run on it.
    pub(crate) fn start_again(
        &mut self,
        root: &RootPlayer,
        character: &CharacterData,
        cell_count: usize,
        start: &StagePlayer,
        stage_scale: LocalScale<StageSpace>,
        game_width: u32,
    ) {
        let mut cells = std::mem::take(&mut self.cells);
        cells.clear();
        cells.resize(cell_count, 0);
        let constants = &character.constants;
        let facing = Facing::from_stage(start.facing);
        cells[cell::LIFE] = constants.life;
        cells[cell::LIFE_MAXIMUM] = constants.life;
        cells[cell::POWER_MAXIMUM] = constants.power;
        cells[cell::ROUND_NUMBER] = 1;
        cells[cell::MATCH_NUMBER] = 1;
        cells[cell::ALIVE] = 1;
        cells[cell::ENEMY_COUNT] = 1;
        cells[cell::TEAM_SIDE] = root.side as i32 + 1;
        cells[cell::IS_HOME_TEAM] = (root.side == 0) as i32;
        cells[cell::PALETTE_NUMBER] = 1;
        cells[cell::STATE_NUMBER] = START_STATE;
        cells[cell::FACING] = facing.as_cell();
        let animation_index = character.idle_animation;
        cells[cell::ANIMATION] = character.animations.at(animation_index).number;
        let scale = character.local_scale_in(game_width).game_units_per_local();
        let mut commands = std::mem::take(&mut self.commands);
        commands.start_again();
        let mut attack = Attack::with_lists(
            std::mem::take(&mut self.attack.targets),
            std::mem::take(&mut self.attack.reached),
        );
        attack.attack_multiplier = constants.attack / PERCENT;
        attack.guard_distance = constants.attack_distance as f64 * scale;
        let mut projectiles = std::mem::take(&mut self.projectiles);
        projectiles.clear();
        *self = Self {
            side: root.side,
            player_number: root.player_number,
            character: root.character,
            controller: root.controller,
            size: PlayerSize::of(character),
            animation_owner: root.character,
            boxes_from: character.collision.first_element(animation_index),
            get_hit: GetHit::new(
                constants.lie_down_time,
                PERCENT / constants.defence,
                f64::from(game_width) / REFERENCE_GAME_WIDTH,
            ),
            position: stage_scale.to_game(LocalVector::new(start.start_x as f64, start.start_y as f64)),
            facing,
            animation_index,
            state_index: character.states.index_of(START_STATE),
            state_owner: root.character,
            ..Self::with_buffers(cells, commands, attack, projectiles)
        };
        self.set_animation_time(character.animations.at(animation_index));
        self.draw_offset = character_draw_offset(character, facing, character.local_scale_in(game_width));
        self.draw_offset_has_size = true;
        // `HitOver` and `HitShakeOver` are true before any hit, from the first tick's states.
        self.refresh_hit_cells();
    }

    /// Makes this free slot a new helper of `parent`'s side, in place, so its lists keep their
    /// room. It is its root's character, and starts with all of its parent's life maximum as its
    /// life and life maximum, no variables, control, its parent's palette, team and `AILevel`, and
    /// the side's power, in `start.state` with nothing of it run yet. It has `cell_count` cells, as
    /// [`start_again`](Self::start_again) says.
    ///
    /// Its commands start afresh: the root's buttons are read into them only for a helper with
    /// `keyctrl`.
    pub(crate) fn start_as_helper(
        &mut self,
        parent: &Player,
        character: &CharacterData,
        cell_count: usize,
        start: HelperStart,
    ) {
        let mut cells = std::mem::take(&mut self.cells);
        cells.clear();
        cells.resize(cell_count, 0);
        let constants = &character.constants;
        // Follows Ikemen-GO: its parent's life maximum, as the Life option and the team rules
        // left it, is both its life and its maximum.
        let life = parent.cells[cell::LIFE_MAXIMUM];
        cells[cell::LIFE] = life;
        cells[cell::LIFE_MAXIMUM] = life;
        for shared in [
            cell::POWER,
            cell::POWER_MAXIMUM,
            cell::ROUND_STATE,
            cell::ROUND_NUMBER,
            cell::ROUNDS_EXISTED,
            cell::MATCH_NUMBER,
            cell::ENEMY_COUNT,
            cell::PARTNER_COUNT,
            cell::TEAM_SIDE,
            cell::IS_HOME_TEAM,
            cell::AI_LEVEL,
            cell::COMPUTER_LEVEL,
            cell::PALETTE_NUMBER,
            cell::GAME_TIME,
            cell::TICKS_PER_SECOND,
        ] {
            cells[shared] = parent.cells[shared];
        }
        cells[cell::ALIVE] = 1;
        cells[cell::ID] = start.id;
        cells[cell::CONTROL] = 1;
        cells[cell::STATE_NUMBER] = start.state;
        cells[cell::FACING] = start.facing.as_cell();
        // Follows Ikemen-GO: with `keyctrl` or without, its commands start with nothing entered
        // yet, in a list of its own for each root player's. Without, nothing reads buttons into
        // them, so none is ever active.
        let mut commands = std::mem::take(&mut self.commands);
        commands.start_again();
        // A new helper's attack has reached no one, whatever the helper that left the slot had.
        let mut attack = Attack::with_lists(
            std::mem::take(&mut self.attack.targets),
            std::mem::take(&mut self.attack.reached),
        );
        attack.attack_multiplier = constants.attack / PERCENT;
        attack.guard_distance = constants.attack_distance as f64 * start.scale;
        let projectiles = std::mem::take(&mut self.projectiles);
        let normal = !start.helper.is_player_type();
        *self = Self {
            in_use: true,
            side: parent.side,
            player_number: parent.player_number,
            character: parent.character,
            controller: parent.controller,
            opponent: parent.opponent,
            last_opponent: None,
            helper: Some(start.helper),
            drawing: PlayerDrawing::default(),
            victory_quote: RANDOM_QUOTE,
            size: parent.size,
            animation_owner: parent.character,
            state_owner: parent.character,
            state_index: character.states.index_of(start.state),
            position: start.position,
            facing: start.facing,
            get_hit: GetHit::new(
                constants.lie_down_time,
                PERCENT / constants.defence,
                start.reference_scale,
            ),
            palette_remaps: parent.palette_remaps,
            stays_on_screen: !normal,
            moves_camera_x: !normal,
            moves_camera_y: !normal,
            pushes_players: !normal,
            ..Self::with_buffers(cells, commands, attack, projectiles)
        };
        // `HitOver` and `HitShakeOver` are true before any hit, from its first states.
        self.refresh_hit_cells();
    }

    /// What a new round keeps of this player.
    pub(crate) fn kept_between_rounds(&self) -> KeptBetweenRounds {
        KeptBetweenRounds {
            power: self.cells[cell::POWER],
            rounds_existed: self.cells[cell::ROUNDS_EXISTED],
            variables: std::array::from_fn(|index| self.cells[cell::FIRST_VARIABLE + index]),
            float_variables: self.float_variables,
            life: self.cells[cell::LIFE],
        }
    }

    /// Puts back what a new round keeps: power, `RoundsExisted`, and the `Var`s and `FVar`s from
    /// the persist indexes on.
    pub(crate) fn keep_between_rounds(&mut self, kept: &KeptBetweenRounds, constants: &PlayerConstants) {
        self.cells[cell::POWER] = kept.power;
        self.cells[cell::ROUNDS_EXISTED] = kept.rounds_existed;
        let first_kept = constants.int_persist_index.clamp(0, cell::VARIABLE_COUNT as i32) as usize;
        let variables = &mut self.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
        variables[first_kept..].copy_from_slice(&kept.variables[first_kept..]);
        let first_kept = constants.float_persist_index.clamp(0, FLOAT_VARIABLE_COUNT as i32) as usize;
        self.float_variables[first_kept..].copy_from_slice(&kept.float_variables[first_kept..]);
    }

    /// What a root player that stays in the fight keeps into the next round of the `RemapPal`s
    /// it had, `previous`: all of them. Follows Ikemen-GO, which lets a character's remaps go only
    /// before its first round; a member that comes in later in turns starts with none.
    pub(crate) fn carry_palette_remaps(&mut self, previous: &PaletteRemaps) {
        self.palette_remaps = *previous;
    }

    /// Puts back the life it had into the next round, as far as the life maximum it starts the
    /// round with.
    pub(crate) fn keep_life(&mut self, kept: &KeptBetweenRounds) {
        self.cells[cell::LIFE] = kept.life.min(self.cells[cell::LIFE_MAXIMUM]);
    }

    /// A player with this much life, for what only shows it.
    #[cfg(test)]
    pub(crate) fn with_life(life: i32) -> Self {
        let mut player = Self::default();
        player.cells[cell::LIFE] = life;
        player
    }

    /// Whether it shows at all: not while it asserts `Invisible`, which hides its shadow and
    /// reflection with it. Its afterimages still show.
    pub fn is_visible(&self) -> bool {
        !self.assertions.contains(Assertion::Invisible)
    }

    /// Whether it casts its shadow and reflection: not while it asserts `NoShadow`. `GlobalNoShadow`
    /// is the fight's, for every shadow.
    pub fn casts_shadow(&self) -> bool {
        !self.assertions.contains(Assertion::NoShadow)
    }

    pub fn life(&self) -> i32 {
        self.cells[cell::LIFE]
    }

    /// Whom it faces: its `P2`, or with none, the last it had while that one is still in the
    /// fight. Follows Ikemen-GO, which keeps the last by `ID`.
    pub fn faced_opponent(&self, players: &crate::PlayerSlots) -> Option<usize> {
        self.opponent.or_else(|| self.last_opponent?.in_fight(players))
    }

    /// What `ID` answers for it.
    pub fn id(&self) -> i32 {
        self.cells[cell::ID]
    }

    pub fn life_maximum(&self) -> i32 {
        self.cells[cell::LIFE_MAXIMUM]
    }

    pub fn power(&self) -> i32 {
        self.cells[cell::POWER]
    }

    pub fn power_maximum(&self) -> i32 {
        self.cells[cell::POWER_MAXIMUM]
    }

    /// `StateNo`.
    pub fn state_number(&self) -> i32 {
        self.cells[cell::STATE_NUMBER]
    }

    /// `Time`.
    pub fn time(&self) -> i32 {
        self.cells[cell::TIME]
    }

    /// `Ctrl`.
    pub fn has_control(&self) -> bool {
        self.cells[cell::CONTROL] != 0
    }

    /// `Anim`.
    pub fn animation_number(&self) -> i32 {
        self.cells[cell::ANIMATION]
    }

    pub fn state_type(&self) -> StateType {
        match self.cells[cell::STATE_TYPE] {
            value if value == cell::state_type_number(StateType::Crouching) => StateType::Crouching,
            value if value == cell::state_type_number(StateType::Air) => StateType::Air,
            value if value == cell::state_type_number(StateType::LyingDown) => StateType::LyingDown,
            _ => StateType::Standing,
        }
    }

    pub fn move_type(&self) -> MoveType {
        match self.cells[cell::MOVE_TYPE] {
            value if value == cell::move_type_number(MoveType::Attack) => MoveType::Attack,
            value if value == cell::move_type_number(MoveType::BeingHit) => MoveType::BeingHit,
            _ => MoveType::Idle,
        }
    }

    /// The attack it can hit with on this tick, before whom it reaches and where its boxes are:
    /// one that is still on, isn't a reversal, and whose player isn't idle. A `HitDef` stays on
    /// through a change that makes its player idle, and hits nothing while it is.
    pub fn attack_that_can_hit(&self) -> Option<&HitDefinition> {
        let attack = &self.attack;
        attack.definition.as_ref().filter(|definition| {
            attack.active && definition.reversal_attributes.is_none() && self.move_type() != MoveType::Idle
        })
    }

    /// Whether the last hit makes it fall, which `HitFall` reads.
    pub(crate) fn set_falling(&mut self, falling: bool) {
        self.get_hit.fall = falling;
        self.cells[cell::HIT_FALL] = falling as i32;
    }

    /// Writes what `HitShakeOver`, `HitOver` and `CanRecover` read, from what they ask about.
    pub(crate) fn refresh_hit_cells(&mut self) {
        let get_hit = &self.get_hit;
        self.cells[cell::HIT_SHAKE_OVER] = (get_hit.shake_time <= 0) as i32;
        self.cells[cell::HIT_OVER] = (get_hit.hit_time < 0) as i32;
        self.cells[cell::CAN_RECOVER] = (get_hit.fall_recover && get_hit.fall_time >= get_hit.fall_recover_time) as i32;
        self.cells[cell::HIT_FALL] = get_hit.fall as i32;
    }

    /// Which way it looks now, which state code and what is drawn both go by.
    pub(crate) fn set_facing(&mut self, facing: Facing) {
        self.facing = facing;
        self.cells[cell::FACING] = facing.as_cell();
    }

    /// Writes down what `AnimTime` reads for what it plays.
    pub(crate) fn set_animation_time(&mut self, animation: &Animation) {
        self.cells[cell::ANIMATION_TIME] = self.animation.animation_time(animation);
    }
}

/// `draw.offset` in game units, mirrored when facing left.
pub(crate) fn character_draw_offset(
    character: &CharacterData,
    facing: Facing,
    scale: LocalScale<CharacterSpace>,
) -> GameVector {
    let local = LocalVector::<CharacterSpace>::from_vec2(character.size.draw_offset);
    let game = scale.to_game(local);
    GameVector::new(game.x * facing.sign() as f64, game.y)
}

crate::digest_fields!(HitBySlot { attributes, time });
/// One that is off only as off: what it still holds is never read, and a new one is written
/// whole.
impl crate::StateDigest for HitOverrideSlot {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let Self {
            attributes,
            state,
            time,
            force_air,
        } = self;
        time.digest_into(hasher);
        if self.is_on() {
            attributes.digest_into(hasher);
            state.digest_into(hasher);
            force_air.digest_into(hasher);
        }
    }
}
crate::digest_fields!(PlayerWidth {
    edge_front,
    edge_back,
    player_front,
    player_back,
});
crate::digest_fields!(Player {
    in_use,
    side,
    player_number,
    character,
    controller,
    opponent,
    last_opponent,
    helper,
    drawing,
    victory_quote,
    size,
    cells,
    commands,
    commands_held_over,
    move_times,
    float_variables,
    system_float_variables,
    position,
    velocity,
    facing,
    animation,
    animation_index,
    physics,
    state_index,
    state_owner,
    air_jumps,
    position_frozen,
    sprite_priority,
    assertions,
    stays_on_screen,
    moves_camera_x,
    moves_camera_y,
    pushes_players,
    width,
    draw_offset,
    draw_offset_has_size,
    animation_owner,
    boxes_from,
    attack,
    get_hit,
    hold,
    hit_by,
    hit_overrides,
    guarding,
    holds_back,
    in_guard_distance,
    ticks_since_dust,
    input_stopped,
    projectiles,
    projectile_contact,
    palette_effect,
    palette_remaps,
    after_image,
});

#[cfg(test)]
mod drawing_rules_tests {
    use super::*;

    #[test]
    fn invisible_hides_the_player_and_no_shadow_only_its_shadow() {
        let mut player = Player::with_life(1000);
        assert!(player.is_visible() && player.casts_shadow());
        player.assertions.insert(Assertion::NoShadow);
        assert!(player.is_visible());
        assert!(!player.casts_shadow());
        player.assertions = Assertions::NONE;
        player.assertions.insert(Assertion::Invisible);
        assert!(!player.is_visible());
    }
}

#[cfg(test)]
mod kept_life_tests {
    use super::*;

    #[test]
    fn a_winner_keeps_the_life_it_had_up_to_its_maximum() {
        let mut player = Player::with_life(700);
        player.cells[cell::LIFE_MAXIMUM] = 1000;
        let kept = player.kept_between_rounds();
        player.cells[cell::LIFE] = 1000;
        player.keep_life(&kept);
        assert_eq!(player.life(), 700);
        player.cells[cell::LIFE_MAXIMUM] = 500;
        player.keep_life(&kept);
        assert_eq!(player.life(), 500, "no more than its maximum");
    }

    #[test]
    fn a_new_member_takes_over_no_life() {
        let player = Player::with_life(700);
        let mut member = Player::with_life(1000);
        member.keep_life(&player.kept_between_rounds().handed_to_a_new_member());
        assert_eq!(member.life(), 0, "only the power is handed over");
    }
}
