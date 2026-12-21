//! [`Projectile`]: an attack that leaves its player and goes on by itself.
//!
//! A projectile belongs to the player that fired it, which keeps it in a list of fixed room, so
//! a save copies it with the player and firing allocates nothing. Everything it says is worked
//! out once, when it is fired. Each tick, after players' animations, it moves, plays its action
//! and ends at a bound, at its time or out of hits, playing a last action first when it has one.

use mugen_animations::{Animation, AnimationFile, AnimationState};
use mugen_expressions::{cell, ExpressionId, HitAttributes};
use mugen_geometry::{GameVector, Vec2};
use mugen_stages::{CameraView, PlayerSpace};
use mugen_states::{CharacterStates, PositionType, ProjectileParameters, Shadow};

use crate::fight_tick::{FightTick, FightWorld};
use crate::player_look::facing_turn;
use crate::room_places::{PlaceChoice, Placed};
use crate::{Facing, FightPauses, HitDefinition, MoveTimes, PaletteRemaps, PauseKind, SpriteLook, SpritePlacement};

/// The most projectiles a root player has at once in the stock `mugen.cfg`: its
/// `PlayerProjectileMax`, unless the fight's [`FightRules`](crate::FightRules) say otherwise. Past
/// it, a `Projectile` does nothing.
pub const PROJECTILES_PER_PLAYER: usize = 32;
/// What `projhitanim`, `projremanim` and `projcancelanim` say to end at once, with no action.
pub const NO_PROJECTILE_ACTION: i32 = -1;
/// `projremovetime` for a projectile that only ends at a bound or out of hits, and what it is
/// when it isn't written.
const NEVER: i32 = -1;
/// `projremovetime` for a projectile that ends once its action has played through, and what any
/// time below it reads as: an action that never ends keeps it going. Follows Ikemen-GO.
const UNTIL_ITS_ACTION_ENDS: i32 = -2;
/// `projmisstime` when it isn't written, and what a negative one reads as: it can hit again on
/// the tick after its hit pause. Follows Ikemen-GO.
const DEFAULT_MISS_TIME: i32 = 0;
/// `projanim` when it isn't written, and the action that a `projanim` or `projhitanim` below
/// [`LOWEST_ACTION`] plays. Follows Ikemen-GO.
const DEFAULT_ACTION: i32 = 0;
/// The lowest action number a projectile keeps as written: -2 is an action no character has, so
/// it shows what it showed, and -1 is no action. A `projremanim` below it reads as it. Follows
/// Ikemen-GO.
const LOWEST_ACTION: i32 = -2;
/// The lowest `projcancelanim`: one below it reads as no action. Follows Ikemen-GO.
const LOWEST_CANCEL_ACTION: i32 = NO_PROJECTILE_ACTION;
/// `air.juggle` when a projectile's HitDef leaves it out: its hits cost no juggle points. Follows
/// Ikemen-GO and the docs.
const DEFAULT_AIR_JUGGLE: i32 = 0;
/// The `pausemovetime` or `supermovetime` of a projectile that always moves in that pause.
const ALWAYS_MOVES: i32 = -1;
/// `projsprpriority` when it isn't written.
const DEFAULT_SPRITE_PRIORITY: i32 = 3;
/// `projhits` and `projpriority` when they aren't written.
const DEFAULT_HITS: i32 = 1;
const DEFAULT_PRIORITY: i32 = 1;
/// How far off the screen's edge and the stage's a projectile goes before it is removed, and how
/// high and low, in units of a character 320 wide.
const EDGE_BOUND: f64 = 40.0;
const STAGE_BOUND: f64 = 40.0;
const HEIGHT_BOUND_HIGH: f64 = -240.0;
const HEIGHT_BOUND_LOW: f64 = 1.0;
const REFERENCE_LOCAL_WIDTH: f64 = 320.0;
/// How far behind a target a projectile still reaches it for a guard: nowhere, as `guard.dist`
/// measures only in front. Follows Ikemen-GO, whose back guard distance is 0 for characters
/// written for M.U.G.E.N.
const GUARD_DISTANCE_BEHIND: f64 = 0.0;
/// How far above and below a projectile a target is still in its guard distance, in local units
/// of whoever fired it. Follows Ikemen-GO's default for a projectile attack's guard height, which
/// M.U.G.E.N characters have no key for.
const GUARD_HEIGHT: f64 = 1000.0;

/// Where a projectile is in its life. Only one that can still hit, live or being removed, stands
/// still for a hit pause.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectilePhase {
    /// Moving and able to hit.
    Live,
    /// Ending at a bound, at its time or by a player's attack. It can still hit as it does.
    Removing,
    /// Ending after another projectile took its last hit.
    Cancelled,
    /// Ending after it gave its last hit, at once: it has no hit pause.
    Hit,
}

/// What a projectile last did, for its owner's `ProjHit`, `ProjGuarded`, `ProjContact` and
/// `ProjCancelTime`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectileContactKind {
    Hit,
    Guarded,
    Cancelled,
}

/// The last thing one of a player's projectiles did, and how long ago in the player's ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProjectileContact {
    pub kind: Option<ProjectileContactKind>,
    /// The `projid` of the projectile that did it.
    pub id: i32,
    /// Ticks since, counted after the player's states run: 0 on the tick after it happened.
    pub time: i32,
}

impl ProjectileContact {
    /// One more tick since the contact, once the player's states ran out of its hit pause.
    /// Nothing counts before the first contact. Follows Ikemen-GO.
    pub(crate) fn count_tick(&mut self) {
        if self.kind.is_some() {
            self.time = self.time.saturating_add(1);
        }
    }
}

/// The bounds a projectile ends at, in game units. The stage's are where it was fired, past
/// the stage's walls ([`FightData::stage_wall_left`](crate::FightData::stage_wall_left)).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ProjectileBounds {
    pub stage_left: f64,
    pub stage_right: f64,
    /// How far past the screen's edges.
    pub edge: f64,
    /// The highest it goes, which is the lowest number.
    pub high: f64,
    pub low: f64,
}

/// A projectile in flight, or playing its last action.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Projectile {
    /// `projid`.
    pub id: i32,
    /// Its place in its player's room, which orders it among the others.
    pub place: u16,
    pub phase: ProjectilePhase,
    /// Ticks it has moved since it was fired.
    pub age: i32,
    /// The tick of the fight it was fired on: with its place in its player's room, what tells
    /// it from whatever held the place before it.
    pub born: u32,
    /// Whether what it ends with has begun: from then on it plays the action its phase ends with.
    pub ending_started: bool,
    /// Ticks it stands still after it hits, as its attack's `pausetime` says. Written as it
    /// lands.
    pub hit_pause: i32,
    /// Ticks before it can hit again.
    pub miss_time_left: i32,
    pub miss_time: i32,
    /// Hits it has left.
    pub hits: i32,
    pub priority: i32,
    /// `projremove`: whether it ends with its last hit.
    pub removed_by_last_hit: bool,
    pub remove_time: i32,
    pub hit_action: i32,
    pub remove_action: i32,
    pub cancel_action: i32,
    pub position: GameVector,
    pub velocity: GameVector,
    pub remove_velocity: GameVector,
    pub velocity_multiplier: GameVector,
    pub acceleration: GameVector,
    pub facing: Facing,
    pub bounds: ProjectileBounds,
    pub definition: HitDefinition,
    /// `air.juggle`: what its first hit that makes one fall costs.
    pub air_juggle: i32,
    /// `guard.dist`, or the player's `proj.attack.dist`, in game units.
    pub guard_distance: f64,
    /// How far above and below it a target is still in its guard distance, in game units.
    pub guard_height: f64,
    /// The side whose actions it plays, its player's.
    pub animation_owner: usize,
    pub animation_index: usize,
    pub animation: AnimationState,
    /// The action it flew with, by its place in its animation owner's: what its ending is told
    /// from on the screen, which shows another action only where the ending has one.
    pub flown_animation_index: usize,
    /// Where its action starts in its animation owner's boxes.
    pub boxes_from: u32,
    pub sprite_priority: i32,
    /// How many ticks it has left to move before a `Pause` or a `SuperPause` holds it: what
    /// [`is_held_by`](Self::is_held_by) goes by.
    pub move_times: MoveTimes,
    /// `projshadow`'s red, green and blue, each 0 when left out: what
    /// [`shadow`](Self::shadow) reads.
    pub shadow_values: [i32; 3],
    /// `projscale`.
    pub scale: Vec2,
    /// Output pixels per pixel of its sprites: `projscale` in its character's units, with the
    /// `xscale` and `yscale` of whoever fired it, a helper's own, when `proj.doscale` says so.
    pub drawn_scale: Vec2,
    /// Where its after-image runs among the fight's, while `afterimage.*` gave it one that does.
    pub after_image: Option<usize>,
    /// `ownpal`: whether its player's palette effects leave it alone.
    pub own_palette: bool,
    /// With its own palette, the remaps it is drawn with whatever its player remaps later: those
    /// its player was drawn with as it was fired, with its `remappal`. `None` for one that
    /// follows its player's. Follows Ikemen-GO.
    pub kept_remaps: Option<PaletteRemaps>,
    /// Whether it has landed on someone, hit or guarded, since it was fired.
    pub touched: bool,
    /// Whether it landed on someone this tick: what that costs it is carried out once, when
    /// everyone it reaches has been tried.
    pub(crate) landed: bool,
}

impl Placed for Projectile {
    fn place(&self) -> u16 {
        self.place
    }

    fn set_place(&mut self, place: u16) {
        self.place = place;
    }
}

impl Projectile {
    /// The shadow it casts, as its `projshadow` values say: none for a colour of 0.
    pub fn shadow(&self) -> Shadow {
        Shadow::from_values(self.shadow_values)
    }

    /// What it shows now, placed on the output as `view` sees it, zoomed with it: a frame of
    /// `animations`, its animation owner's, at its [`drawn_scale`](Self::drawn_scale).
    pub fn look(&self, animations: &AnimationFile, view: &CameraView, space: &PlayerSpace) -> SpriteLook {
        let frame = self.animation.frame(animations.at(self.animation_index));
        SpriteLook {
            sprite: frame.sprite,
            placement: SpritePlacement::of_frame(
                &frame,
                space.to_output(self.position, view),
                self.drawn_scale * view.scale,
                facing_turn(self.facing),
            ),
        }
    }

    /// Whether the pause in force on this tick holds it still: it has no time left to move in
    /// that kind of pause, or never had any.
    ///
    /// Follows Ikemen-GO. What is counted is the ticks it moves, with a pause in force or
    /// without: the one it is fired on, then as many as its `pausemovetime` or `supermovetime`
    /// says. The ticks it stands still for a hit aren't, and the one it landed on is only once
    /// they are over. A time of -1 never runs out, and one below that never lets it move in a
    /// pause.
    ///
    /// Authors found that one whose player the pause stops stands still too:
    /// <https://w.atwiki.jp/mugencns/pages/257.html>. Ikemen-GO goes by the projectile alone.
    pub fn is_held_by(&self, pauses: &FightPauses) -> bool {
        pauses.in_force.is_some_and(|kind| {
            let left = self.move_times.in_kind(kind);
            left == 0 || left < ALWAYS_MOVES
        })
    }

    /// One tick less to move in a pause, once it has moved on this tick or its hit pause is over.
    fn spend_move_times(&mut self, pauses: &FightPauses) {
        if self.hit_pause > 0 || self.is_held_by(pauses) {
            return;
        }
        for kind in [PauseKind::Pause, PauseKind::SuperPause] {
            let left = self.move_times.in_kind_mut(kind);
            if *left > 0 {
                *left -= 1;
            }
        }
    }

    /// Whether it can hit a player now, before what the player allows: moving or being removed,
    /// not standing still from the hit of an earlier tick, and with hits left. The pause of a hit
    /// of this tick doesn't keep it from the others it reaches. Follows Ikemen-GO.
    pub fn can_hit(&self) -> bool {
        matches!(self.phase, ProjectilePhase::Live | ProjectilePhase::Removing)
            && (self.hit_pause == 0 || self.landed)
            && self.miss_time_left == 0
            && self.hits > 0
    }

    pub fn is_live(&self) -> bool {
        self.phase == ProjectilePhase::Live
    }

    /// Whether the end of the action it plays is what it goes with: it is ending, or flies with
    /// `projremovetime = -2`.
    fn goes_with_its_action(&self) -> bool {
        !self.is_live() || self.remove_time <= UNTIL_ITS_ACTION_ENDS
    }

    /// The action its phase ends with.
    fn ending_action(&self) -> i32 {
        match self.phase {
            ProjectilePhase::Live | ProjectilePhase::Removing => self.remove_action,
            ProjectilePhase::Cancelled => self.cancel_action,
            ProjectilePhase::Hit => self.hit_action,
        }
    }

    /// Starts ending with `phase`, from the next update, with no pause before it.
    ///
    /// For one ended by its last hit, hit or guarded, whatever the `pausetime`: authors found that
    /// its pause doesn't hold back its end: <https://w.atwiki.jp/mugencns/pages/257.html>. That it
    /// plays its hit action and goes at its `remvelocity` from the tick after it lands is our own
    /// rule, the first tick it can. Ikemen-GO holds it still for the pause first.
    pub(crate) fn end(&mut self, phase: ProjectilePhase) {
        self.phase = phase;
        self.ending_started = false;
        self.hit_pause = 0;
    }
}

/// What working out a projectile reads of the fight that isn't its parameters.
struct Firing {
    slot: usize,
    scale: f64,
    local_width: f64,
}

impl FightTick<'_> {
    /// `Projectile`: fires one from `slot`, unless its root's list is full. A helper's goes to its root
    /// at once: it is in that player's list and counts against it, and
    /// what it hits and how it does is that player's. Where it starts, and its damage, are the
    /// helper's.
    pub(crate) fn fire_projectile(&mut self, slot: usize, states: &CharacterStates, hit_definition: u32, index: u32) {
        let owner_slot = self.world.players.root_slot_of(slot);
        if self.world.players[owner_slot].projectiles.len() >= self.world.rules.projectile_maximum {
            return;
        }
        let definition = self.evaluate_hit_definition(slot, states, states.hit_definition(hit_definition));
        let parameters = *states.projectile(index);
        let owner = self.world.players[slot].state_owner;
        let firing = Firing {
            slot,
            scale: self.world.running_scale(slot),
            local_width: self.world.data.characters[owner].local_size.width as f64,
        };
        let mut projectile = self.work_out_projectile(&firing, states, &parameters, definition, hit_definition);
        if crate::after_image::is_written(&parameters.after_image) {
            // As the player that fires it reads it, in the fight's first free place, if any.
            projectile.after_image = self.start_after_image_in(None, slot, states, &parameters.after_image);
        }
        // After those its player holds.
        PlaceChoice::AfterTheLast.insert(&mut self.world.players[owner_slot].projectiles, projectile);
        self.world.count_projectiles(owner_slot);
    }

    fn int_or(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>, default: i32) -> i32 {
        id.map_or(default, |id| self.evaluate_int(slot, states, id))
    }

    fn float_or(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>, default: f64) -> f64 {
        id.map_or(default, |id| self.evaluate_float(slot, states, id))
    }

    /// A pair in local units, as a vector in game units, `x` forward of `facing`.
    fn local_vector(
        &mut self,
        firing: &Firing,
        states: &CharacterStates,
        pair: [Option<ExpressionId>; 2],
        facing: Facing,
    ) -> GameVector {
        let x = self.float_or(firing.slot, states, pair[0], 0.0);
        let y = self.float_or(firing.slot, states, pair[1], 0.0);
        GameVector::new(x * facing.sign() as f64 * firing.scale, y * firing.scale)
    }

    fn work_out_projectile(
        &mut self,
        firing: &Firing,
        states: &CharacterStates,
        parameters: &ProjectileParameters,
        definition: HitDefinition,
        hit_definition: u32,
    ) -> Projectile {
        let slot = firing.slot;
        let facing = self.world.players[slot].facing;
        let per_width = firing.local_width / REFERENCE_LOCAL_WIDTH;
        // A bound's default is cut to a whole local unit.
        let default_bound = |value: f64| (value * per_width).trunc() as i32;
        // `projremanim` defaults to `projhitanim`, and `projcancelanim` to `projremanim`.
        let hit_action = action_of(self.int_or(slot, states, parameters.hit_animation, NO_PROJECTILE_ACTION));
        let remove_action = parameters.remove_animation.map_or(hit_action, |remove| {
            self.evaluate_int(slot, states, remove).max(LOWEST_ACTION)
        });
        let cancel_action = parameters.cancel_animation.map_or(remove_action, |cancel| {
            self.evaluate_int(slot, states, cancel).max(LOWEST_CANCEL_ACTION)
        });
        let remove_time = self.int_or(slot, states, parameters.remove_time, NEVER);
        let miss_time = self
            .int_or(slot, states, parameters.miss_time, DEFAULT_MISS_TIME)
            .max(DEFAULT_MISS_TIME);
        let edge = self.int_or(slot, states, parameters.edge_bound, default_bound(EDGE_BOUND)) as f64 * firing.scale;
        let stage_bound =
            self.int_or(slot, states, parameters.stage_bound, default_bound(STAGE_BOUND)) as f64 * firing.scale;
        let high = self.int_or(
            slot,
            states,
            parameters.height_bound[0],
            default_bound(HEIGHT_BOUND_HIGH),
        ) as f64
            * firing.scale;
        let low = self.int_or(
            slot,
            states,
            parameters.height_bound[1],
            default_bound(HEIGHT_BOUND_LOW),
        ) as f64
            * firing.scale;
        let velocity = self.local_vector(firing, states, parameters.velocity, facing);
        let remove_velocity = self.local_vector(firing, states, parameters.remove_velocity, facing);
        let acceleration = self.local_vector(firing, states, parameters.acceleration, facing);
        let velocity_multiplier = GameVector::new(
            self.float_or(slot, states, parameters.velocity_multiplier[0], 1.0),
            self.float_or(slot, states, parameters.velocity_multiplier[1], 1.0),
        );
        let position = self.starting_position(firing, states, parameters, facing);
        let scale = Vec2::new(
            self.float_or(slot, states, parameters.scale[0], 1.0) as f32,
            self.float_or(slot, states, parameters.scale[1], 1.0) as f32,
        );
        let character = self.world.character_of(slot);
        let mut drawn_scale = scale * character.local_scale_in(self.world.data.game_width).factor();
        // Whoever fires it says whether it is scaled: a helper by its own `size.proj.doscale`.
        if self.world.players[slot].size.projectiles_scaled {
            // The size of whoever fires it: a helper's own, which `size.xscale` can change.
            drawn_scale *= self.world.players[slot].size.scale;
        }
        let constants = &character.constants;
        let guard_distance = definition
            .guard_distance
            .unwrap_or(constants.projectile_attack_distance as f64 * firing.scale);
        let air_juggle = match states.hit_definition(hit_definition).air_juggle {
            Some(air_juggle) => self.evaluate_int(slot, states, air_juggle),
            None => DEFAULT_AIR_JUGGLE,
        };
        let data = &self.world.data;
        let bounds = ProjectileBounds {
            stage_left: data.stage_wall_left() - stage_bound,
            stage_right: data.stage_wall_right() + stage_bound,
            edge,
            high,
            low,
        };
        // -2 is an action it doesn't have, and below that, the first.
        let action = action_of(self.int_or(slot, states, parameters.animation, DEFAULT_ACTION));
        let own_palette = self.int_or(slot, states, parameters.own_palette, 0) != 0;
        let kept_remaps = own_palette.then(|| self.kept_palette_remaps(slot, states, parameters.remap_palette));
        let mut projectile = Projectile {
            id: self.int_or(slot, states, parameters.id, 0).max(0),
            place: 0,
            phase: ProjectilePhase::Live,
            age: 0,
            born: self.world.tick,
            ending_started: false,
            hit_pause: 0,
            miss_time_left: 0,
            miss_time,
            // As written: a projectile with fewer than one hit can't hit.
            hits: self.int_or(slot, states, parameters.hits, DEFAULT_HITS),
            priority: self.int_or(slot, states, parameters.priority, DEFAULT_PRIORITY),
            removed_by_last_hit: self.int_or(slot, states, parameters.remove, 1) != 0,
            remove_time,
            hit_action,
            remove_action,
            cancel_action,
            position,
            velocity,
            remove_velocity,
            velocity_multiplier,
            acceleration,
            facing,
            bounds,
            definition,
            air_juggle,
            guard_distance,
            guard_height: GUARD_HEIGHT * firing.scale,
            animation_owner: self.world.players[slot].character,
            animation_index: 0,
            animation: AnimationState::new(),
            flown_animation_index: 0,
            boxes_from: 0,
            sprite_priority: self.int_or(slot, states, parameters.sprite_priority, DEFAULT_SPRITE_PRIORITY),
            move_times: MoveTimes {
                in_pause: move_time_of(self.int_or(slot, states, parameters.pause_move_time, 0)),
                in_super_pause: move_time_of(self.int_or(slot, states, parameters.super_move_time, 0)),
            },
            shadow_values: parameters
                .shadow
                .map(|part| part.map_or(0, |part| self.evaluate_int(slot, states, part))),
            scale,
            drawn_scale,
            after_image: None,
            own_palette,
            kept_remaps,
            touched: false,
            landed: false,
        };
        if !self.world.play_projectile_action(&mut projectile, action) {
            // An action it doesn't have shows what its player plays, from its start.
            let player = &self.world.players[slot];
            projectile.animation_owner = player.animation_owner;
            projectile.animation_index = player.animation_index;
            projectile.boxes_from = player.boxes_from;
            projectile.animation = AnimationState::new();
        }
        projectile.flown_animation_index = projectile.animation_index;
        projectile
    }

    /// Where it starts: from what `postype` says, `offset` forward of where it faces. The edges
    /// of the screen are where the docs put them, not the middle.
    fn starting_position(
        &mut self,
        firing: &Firing,
        states: &CharacterStates,
        parameters: &ProjectileParameters,
        facing: Facing,
    ) -> GameVector {
        let slot = firing.slot;
        let offset_x = self.float_or(slot, states, parameters.offset[0], 0.0).trunc() * firing.scale;
        let offset_y = self.float_or(slot, states, parameters.offset[1], 0.0).trunc() * firing.scale;
        let world = &self.world;
        let player = &world.players[slot];
        let camera_x = world.camera.position().x;
        let half_width = world.camera.half_width(world.data.game_width);
        let (front_edge, back_edge) = if facing.is_left() {
            (camera_x - half_width, camera_x + half_width)
        } else {
            (camera_x + half_width, camera_x - half_width)
        };
        let forward = offset_x * facing.sign() as f64;
        match parameters.position_type.unwrap_or(PositionType::Player) {
            PositionType::Player => GameVector::new(player.position.x + forward, player.position.y + offset_y),
            // With no opponent, it counts from its maker.
            PositionType::Opponent => {
                let opponent = &world.players[world.opponent_of(slot).unwrap_or(slot)];
                GameVector::new(opponent.position.x + forward, opponent.position.y + offset_y)
            }
            PositionType::Front => GameVector::new(front_edge + forward, offset_y),
            PositionType::Back => GameVector::new(back_edge + forward, offset_y),
            PositionType::Left => GameVector::new(camera_x - half_width + offset_x, offset_y),
            PositionType::Right => GameVector::new(camera_x + half_width + offset_x, offset_y),
            // Where `offset` says, on the stage, whichever way it faces. Follows Ikemen-GO.
            PositionType::None => GameVector::new(offset_x, offset_y),
        }
    }
}

impl FightWorld<'_> {
    /// Plays `number` of its animation owner's actions from its start. False when it hasn't it,
    /// which changes nothing.
    fn play_projectile_action(&self, projectile: &mut Projectile, number: i32) -> bool {
        let character = self.data.characters.get(projectile.animation_owner);
        let Some(index) = character.animations.index_of(number) else {
            return false;
        };
        projectile.animation_index = index;
        projectile.boxes_from = character.collision.first_element(index);
        projectile.animation = AnimationState::new();
        true
    }

    /// The action a projectile plays.
    pub(crate) fn projectile_animation(&self, projectile: &Projectile) -> &Animation {
        self.data.characters[projectile.animation_owner]
            .animations
            .at(projectile.animation_index)
    }

    /// `NumProj`: how many of `slot`'s projectiles are still moving.
    pub(crate) fn count_projectiles(&mut self, slot: usize) {
        let player = &mut self.players[slot];
        let count = player
            .projectiles
            .iter()
            .filter(|projectile| projectile.is_live())
            .count();
        player.cells[cell::PROJECTILE_COUNT] = count as i32;
    }

    /// Moves every root player's projectiles, in slot order, and lets go of those that have ended.
    /// Who runs this tick doesn't matter: a pause holds each projectile by its own `movetime`.
    /// Follows Ikemen-GO.
    pub(crate) fn update_projectiles(&mut self) {
        for slot in 0..self.players.root_count() {
            if !self.players[slot].in_use {
                continue;
            }
            let mut projectiles = std::mem::take(&mut self.players[slot].projectiles);
            let mut ended_after_images = std::mem::take(self.after_images);
            projectiles.retain_mut(|projectile| {
                let goes_on = self.update_projectile(projectile);
                if !goes_on {
                    // Its after-image goes with it.
                    ended_after_images.release(projectile.after_image.take());
                }
                goes_on
            });
            *self.after_images = ended_after_images;
            self.players[slot].projectiles = projectiles;
            self.count_projectiles(slot);
        }
    }

    /// One tick less to move in a pause for every projectile that isn't held on this tick. Run
    /// once what landed has set its hit pause and nothing else asks whether a pause holds it.
    pub(crate) fn spend_projectile_move_times(&mut self) {
        for slot in 0..self.players.root_count() {
            for projectile in self.players[slot].projectiles.iter_mut() {
                projectile.spend_move_times(self.pauses);
            }
        }
    }

    /// One tick of a projectile. False once it has ended.
    ///
    /// A live one is checked first, where it is: past a bound or out of time, it starts ending
    /// and moves this tick as an ending one does. Otherwise it moves at its velocity, which then
    /// gains its `accel` and is multiplied by its `velmul`, it turns to face where it goes, and its
    /// action steps. Follows Ikemen-GO.
    ///
    /// In its hit pause it stands still while its action plays on, as authors found:
    /// <https://w.atwiki.jp/mugencns/pages/257.html>. Its boxes are the action's, so they change with
    /// it. Its remove time waits, as this thread says with the rest, though that page can be read
    /// as saying that it doesn't:
    /// <https://web.archive.org/web/20150101054833/http://elecbyte.com/forum/index.php?action=printpage;topic=2704.0>.
    /// Ikemen-GO holds the action until the hit pause's last tick. One that goes when its action
    /// ends goes after the pause, as it would with a remove time, and shows the action's end until
    /// then: our own rule, as no source says.
    fn update_projectile(&self, projectile: &mut Projectile) -> bool {
        if projectile.is_held_by(&*self.pauses) {
            return true;
        }
        if projectile.hit_pause > 0 {
            projectile.hit_pause -= 1;
            if !(projectile.goes_with_its_action() && self.projectile_action_is_over(projectile)) {
                projectile.animation.step(self.projectile_animation(projectile));
            }
            return true;
        }
        if projectile.miss_time_left > 0 {
            projectile.miss_time_left -= 1;
        }
        if projectile.is_live() && (self.projectile_is_out(projectile) || self.projectile_time_is_up(projectile)) {
            projectile.end(ProjectilePhase::Removing);
        }
        // After its time was looked at, so that it is in flight for `projremovetime` ticks.
        projectile.age = projectile.age.saturating_add(1);
        if !projectile.is_live() {
            return self.update_ending_projectile(projectile);
        }
        projectile.position += projectile.velocity;
        let velocity = projectile.velocity + projectile.acceleration;
        projectile.velocity = GameVector::new(
            velocity.x * projectile.velocity_multiplier.x,
            velocity.y * projectile.velocity_multiplier.y,
        );
        face_where_it_goes(projectile);
        projectile.animation.step(self.projectile_animation(projectile));
        true
    }

    /// Whether a live projectile's `projremovetime` has run out, counted in the ticks it has moved.
    fn projectile_time_is_up(&self, projectile: &Projectile) -> bool {
        match projectile.remove_time {
            NEVER => false,
            time if time <= UNTIL_ITS_ACTION_ENDS => self.projectile_action_is_over(projectile),
            time => projectile.age >= time,
        }
    }

    /// Whether the action it plays has played through.
    fn projectile_action_is_over(&self, projectile: &Projectile) -> bool {
        let animation = self.projectile_animation(projectile);
        !animation.never_ends() && projectile.animation.animation_time(animation) >= 0
    }

    /// Whether it has gone past a bound, in the direction it goes, or off the screen.
    fn projectile_is_out(&self, projectile: &Projectile) -> bool {
        let position = projectile.position;
        let velocity = projectile.velocity;
        let bounds = projectile.bounds;
        let camera_x = self.camera.position().x;
        let half_width = self.camera.half_width(self.data.game_width);
        let off_the_screen = (position.x - camera_x).abs() > half_width + bounds.edge;
        let past_a_wall = (velocity.x < 0.0 && position.x < bounds.stage_left)
            || (velocity.x > 0.0 && position.x > bounds.stage_right);
        let past_a_height =
            (velocity.y < 0.0 && position.y < bounds.high) || (velocity.y > 0.0 && position.y > bounds.low);
        off_the_screen || past_a_wall || past_a_height
    }

    /// A tick of a projectile playing its last action. False once it has played through.
    fn update_ending_projectile(&self, projectile: &mut Projectile) -> bool {
        // From the tick it starts ending, it goes at its `remvelocity`, which nothing speeds up
        // or slows down, the way it was fired. Follows Ikemen-GO.
        projectile.velocity = projectile.remove_velocity;
        projectile.position += projectile.velocity;
        face_where_it_goes(projectile);
        let action = projectile.ending_action();
        if action == NO_PROJECTILE_ACTION {
            return false;
        }
        if !projectile.ending_started {
            projectile.ending_started = true;
            let character = self.data.characters.get(projectile.animation_owner);
            let current = character.animations.at(projectile.animation_index).number;
            // One it hasn't, or the one it plays, goes on.
            if action != current {
                self.play_projectile_action(projectile, action);
            }
            if self
                .projectile_animation(projectile)
                .total_time()
                .is_none_or(|total| total == 0)
            {
                return false;
            }
        }
        if self.projectile_action_is_over(projectile) {
            return false;
        }
        projectile.animation.step(self.projectile_animation(projectile));
        true
    }
}

/// How many ticks a projectile with the move time `written` has to move before a pause holds it:
/// the one it is fired on and as many as written. A negative one says whether it always moves, not
/// for how long. Follows Ikemen-GO.
fn move_time_of(written: i32) -> i32 {
    if written < 0 {
        written
    } else {
        written.saturating_add(1)
    }
}

/// A written `projanim` or `projhitanim` below the lowest kept reads as the first action. Follows
/// Ikemen-GO.
fn action_of(written: i32) -> i32 {
    if written < LOWEST_ACTION {
        DEFAULT_ACTION
    } else {
        written
    }
}

/// Turns a projectile to face the way it goes across the stage, when it goes back. Follows
/// Ikemen-GO.
fn face_where_it_goes(projectile: &mut Projectile) {
    if projectile.velocity.x * f64::from(projectile.facing.sign()) < 0.0 {
        projectile.facing = projectile.facing.turned();
    }
}

impl crate::PlayerSlots {
    /// Whether any of `slot`'s projectiles is an attack close enough in front of `target` for
    /// it to guard (see [`guard_distance_reaches`]). Follows Ikemen-GO: only a projectile with an
    /// attack attribute counts, whatever its phase.
    pub(crate) fn a_projectile_is_close_enough_to_guard(&self, slot: usize, target: usize) -> bool {
        let position = self[target].position;
        self[slot].projectiles.iter().any(|projectile| {
            projectile.definition.attributes != HitAttributes::NONE
                && guard_distance_reaches(
                    GuardReach {
                        position: projectile.position,
                        facing: projectile.facing,
                        distance: projectile.guard_distance,
                        height: projectile.guard_height,
                    },
                    position,
                )
        })
    }
}

/// Where a projectile's guard distance reaches from, and how far, in game units.
#[derive(Clone, Copy, PartialEq, Debug)]
struct GuardReach {
    position: GameVector,
    facing: Facing,
    distance: f64,
    height: f64,
}

/// Whether a target at `target` is in a projectile's guard distance. Follows Ikemen-GO: along
/// where the projectile faces, the target is ahead of it by more than nothing (it is not
/// reached behind, [`GUARD_DISTANCE_BEHIND`]) and by less than the guard distance; and, only
/// when their heights differ, less than [`GUARD_HEIGHT`] above or below it. Both bounds are
/// left out, so a guard distance of 0 reaches no one.
fn guard_distance_reaches(reach: GuardReach, target: GameVector) -> bool {
    let ahead = (target.x - reach.position.x) * reach.facing.sign() as f64;
    let across = ahead < reach.distance && ahead > -GUARD_DISTANCE_BEHIND;
    let below = target.y - reach.position.y;
    let up_and_down = below == 0.0 || (below > -reach.height && below < reach.height);
    across && up_and_down
}

crate::digest_variants!(ProjectilePhase {
    Live => 0,
    Removing => 1,
    Cancelled => 2,
    Hit => 3,
});
crate::digest_variants!(ProjectileContactKind {
    Hit => 0,
    Guarded => 1,
    Cancelled => 2,
});
crate::digest_fields!(ProjectileContact { kind, id, time });
crate::digest_fields!(ProjectileBounds {
    stage_left,
    stage_right,
    edge,
    high,
    low,
});
crate::digest_fields!(Projectile {
    id,
    place,
    phase,
    age,
    born,
    ending_started,
    hit_pause,
    miss_time_left,
    miss_time,
    hits,
    priority,
    removed_by_last_hit,
    remove_time,
    hit_action,
    remove_action,
    cancel_action,
    position,
    velocity,
    remove_velocity,
    velocity_multiplier,
    acceleration,
    facing,
    bounds,
    definition,
    air_juggle,
    guard_distance,
    guard_height,
    animation_owner,
    animation_index,
    animation,
    flown_animation_index,
    boxes_from,
    sprite_priority,
    move_times,
    shadow_values,
    scale,
    drawn_scale,
    after_image,
    own_palette,
    kept_remaps,
    touched,
    landed,
});

#[cfg(test)]
mod tests {
    use super::*;

    /// A projectile at the stage's middle facing right, reaching 90 ahead and 1000 up and down.
    fn reach() -> GuardReach {
        GuardReach {
            position: GameVector::new(0.0, -30.0),
            facing: Facing::Right,
            distance: 90.0,
            height: GUARD_HEIGHT,
        }
    }

    #[test]
    fn a_projectiles_guard_distance_reaches_only_ahead_of_it_and_short_of_its_end() {
        let at = |x: f64| GameVector::new(x, 0.0);
        assert!(!guard_distance_reaches(reach(), at(0.0)), "at its very place");
        assert!(guard_distance_reaches(reach(), at(1.0)), "just ahead");
        assert!(guard_distance_reaches(reach(), at(89.5)), "just inside");
        assert!(!guard_distance_reaches(reach(), at(90.0)), "exactly at its distance");
        assert!(!guard_distance_reaches(reach(), at(-1.0)), "just behind");
    }

    #[test]
    fn a_projectile_facing_left_reaches_to_its_left() {
        let reach = GuardReach {
            facing: Facing::Left,
            ..reach()
        };
        assert!(guard_distance_reaches(reach, GameVector::new(-40.0, 0.0)));
        assert!(!guard_distance_reaches(reach, GameVector::new(40.0, 0.0)));
    }

    #[test]
    fn a_projectiles_guard_distance_reaches_as_high_and_as_low_as_its_guard_height() {
        let above = |height: f64| GameVector::new(40.0, -30.0 - height);
        assert!(guard_distance_reaches(reach(), above(0.0)), "at its height");
        assert!(guard_distance_reaches(reach(), above(999.0)));
        assert!(!guard_distance_reaches(reach(), above(GUARD_HEIGHT)), "far above");
        assert!(!guard_distance_reaches(reach(), above(-GUARD_HEIGHT)), "far below");
    }

    #[test]
    fn a_guard_distance_of_nothing_reaches_no_one() {
        let reach = GuardReach {
            distance: 0.0,
            ..reach()
        };
        assert!(!guard_distance_reaches(reach, GameVector::new(0.0, 0.0)));
        assert!(!guard_distance_reaches(reach, GameVector::new(1.0, 0.0)));
    }

    #[test]
    fn an_action_below_the_lowest_kept_plays_the_first() {
        assert_eq!(action_of(-3), DEFAULT_ACTION);
        assert_eq!(action_of(LOWEST_ACTION), LOWEST_ACTION, "an action no character has");
        assert_eq!(action_of(NO_PROJECTILE_ACTION), NO_PROJECTILE_ACTION);
        assert_eq!(action_of(200), 200);
    }

    #[test]
    fn the_time_since_a_contact_counts_the_ticks_after_it() {
        let mut contact = ProjectileContact {
            kind: Some(ProjectileContactKind::Hit),
            id: 0,
            time: 0,
        };
        contact.count_tick();
        contact.count_tick();
        assert_eq!(contact.time, 2);
    }

    #[test]
    fn nothing_counts_before_the_first_contact() {
        let mut contact = ProjectileContact::default();
        contact.count_tick();
        assert_eq!(contact, ProjectileContact::default());
    }

    #[test]
    fn the_time_since_a_contact_stops_at_its_most() {
        let mut contact = ProjectileContact {
            kind: Some(ProjectileContactKind::Guarded),
            id: 0,
            time: i32::MAX,
        };
        contact.count_tick();
        assert_eq!(contact.time, i32::MAX);
    }
}
