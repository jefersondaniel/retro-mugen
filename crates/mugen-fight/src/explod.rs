//! [`Explod`]: an animation a player, or the fight, shows by itself for a while: sparks of its
//! own, dust, pieces of the stage, a super pause's charge.
//!
//! The fight keeps them in one list of fixed room, `ExplodMax`, so creating one allocates
//! nothing and a full list creates nothing. The sparks of hits are explods of that
//! list too, as are the fight's own dust and a super pause's charge. Everything a controller says is worked
//! out when it fires. Explods move once a tick, at its end, after hits and the camera, so one
//! made on a tick has moved once when it is first drawn.

use mugen_animations::{AnimationFile, AnimationState, Flip};
use mugen_expressions::{cell, ExpressionId};
use mugen_geometry::{GameVector, Vec2};
use mugen_sprites::{Blending, PaletteId};
use mugen_stages::{CameraView, PlayerSpace};
use mugen_states::{ActionSource, CharacterStates, ExplodParameters, ExplodSpace, PositionType, Shadow, Transparency};

use crate::fight_pause::MoveTimes;
use crate::fight_tick::{FightTick, FightWorld};
use crate::palette_remap::WrittenRemap;
use crate::room_places::{PlaceChoice, Placed};
use crate::{Facing, FightData, PaletteColors, PaletteRemaps, SpriteLook, SpritePlacement};

/// `sprpriority` when it isn't written, as the documentation says.
pub(crate) const DEFAULT_SPRITE_PRIORITY: i32 = 0;

/// `ExplodMax` of the stock `mugen.cfg`: the most explods a fight shows at once, unless its
/// [`FightRules`](crate::FightRules) say otherwise.
pub const EXPLODS_SHOWN: usize = 256;
/// A `removetime` that keeps an explod until something removes it.
pub const EXPLOD_STAYS: i32 = -1;
/// A `removetime` that removes an explod once its action has played.
pub const EXPLOD_UNTIL_ITS_ACTION_ENDS: i32 = -2;
/// A pause's `movetime` for an explod that always moves through it. Follows Ikemen-GO.
const ALWAYS_MOVES: i32 = -1;
/// A written `movetime` that, like -1, never stops the explod in a pause. Follows Ikemen-GO.
const ALSO_ALWAYS_MOVES: i32 = -2;
/// A pause's `movetime` for an explod that never moves through it, for a written time below
/// [`ALSO_ALWAYS_MOVES`]. Follows Ikemen-GO.
const NEVER_MOVES: i32 = i32::MIN;
/// `bindid` for no bind, and for its own player.
const NOT_BOUND: i32 = -2;
const BOUND_TO_ITS_PLAYER: i32 = -1;
/// What `ExplodBindTime`, `RemoveExplod` and `NumExplod` say for every explod of a player.
pub(crate) const EVERY_EXPLOD: i32 = -1;
/// The first `mugenversion` whose explods count from the stage's middle when they don't say.
const VERSION_WITH_NO_POSITION_TYPE: f32 = 1.1;
/// `bindtime` when it isn't written.
const DEFAULT_BIND_TIME: i32 = 1;
/// The palette `ModifyExplod`'s `remappal` draws in another.
const MODIFIED_PALETTE: PaletteId = PaletteId::new(1, 1);
/// The weights `alpha` has when it isn't written.
const FULL_WEIGHT: u16 = 256;
/// The action an explod plays when it has no `anim`: its character's action 0. Games
/// use such explods, scaled to nothing, as flags that `NumExplod` counts.
const ACTION_WITHOUT_ANIM: i32 = 0;
/// What an action's [`total_time_or_never`](mugen_animations::Animation::total_time_or_never)
/// is for one that never ends.
const ACTION_NEVER_ENDS: i32 = -1;
/// The fewest ticks an explod that plays its action once is shown: one of an action that plays
/// for no time is still shown once. Follows Ikemen-GO.
const SHORTEST_LIFETIME: i32 = 1;

/// Whose actions an explod plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExplodAnimations {
    /// The fight's own effects, `fightfx.air`.
    Fight,
    /// One of the fight's characters, by its index.
    Character(usize),
}

/// What an explod is drawn with when it says, over what its action's elements say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExplodBlending {
    FromAction,
    Fixed(Blending),
}

impl Placed for Explod {
    fn place(&self) -> u16 {
        self.place
    }

    fn set_place(&mut self, place: u16) {
        self.place = place;
    }
}

/// A player by its slot and the `ID` it had there, so that one taking the slot after isn't taken
/// for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlayerInSlot {
    pub slot: usize,
    pub id: i32,
}

impl PlayerInSlot {
    /// The player in `slot` now.
    pub(crate) fn of(players: &crate::PlayerSlots, slot: usize) -> Self {
        Self {
            slot,
            id: players[slot].cells[cell::ID],
        }
    }

    /// Its slot, while it is still there.
    pub fn in_fight(self, players: &crate::PlayerSlots) -> Option<usize> {
        let player = &players[self.slot];
        (player.in_use && player.cells[cell::ID] == self.id).then_some(self.slot)
    }
}

/// An explod being shown.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Explod {
    /// The slot of the player that made it, or `None` for the fight's own: dust and a super
    /// pause's charge, which nothing counts or removes.
    pub owner: Option<usize>,
    /// Its owner's `ID`. Once a helper that made it goes, it stays without an owner: nothing
    /// counts, changes or removes it, whoever takes the slot.
    pub owner_id: i32,
    /// Its place in the fight's room, which orders it among the others.
    pub place: u16,
    pub id: i32,
    pub animations: ExplodAnimations,
    pub animation_index: usize,
    pub animation: AnimationState,
    pub space: ExplodSpace,
    /// In game units: from the stage's middle and floor, or from the screen's top left corner.
    pub position: GameVector,
    pub velocity: GameVector,
    pub acceleration: GameVector,
    /// Which way its velocity and offsets go.
    pub facing: Facing,
    /// Whether it is drawn turned the other way, and upside down.
    pub flipped: bool,
    pub upside_down: bool,
    /// The side it follows while `bind_time` lasts, and from where.
    pub bound_to: Option<usize>,
    pub bind_time: i32,
    pub bind_offset: GameVector,
    /// Ticks it is shown for, or [`EXPLOD_STAYS`].
    pub remove_time: i32,
    /// How long it moves through a `Pause` and a `SuperPause`, by its age.
    pub move_times: MoveTimes,
    /// Ticks it has moved.
    pub age: i32,
    /// Game units per unit of its sprites.
    pub scale: Vec2,
    /// In degrees.
    pub angle: f32,
    /// `xangle` and `yangle`, in degrees: turns in depth, drawn in perspective.
    pub axis_angles: Vec2,
    pub sprite_priority: i32,
    pub on_top: bool,
    /// `shadow`'s red, green and blue as they were last written, each 0 until it is: what
    /// [`shadow`](Self::shadow) reads. Follows Ikemen-GO, where `ModifyExplod` changes only the
    /// values it gives.
    pub shadow_values: [i32; 3],
    /// Whether its player's palette effects leave it alone.
    pub own_palette: bool,
    /// The colours its owner's palette effect gave it as the helper that made it went, which it
    /// keeps from then on. `None` while its owner is in the fight, and for one that keeps its own.
    pub kept_colors: Option<PaletteColors>,
    /// Whose palette effect it goes on showing once the helper that made it has gone: the player
    /// whose colours that helper showed, its parent or further up, while that one is in the
    /// fight. `None` while its owner is there, and for one that keeps colours.
    pub follows_colors_of: Option<PlayerInSlot>,
    /// The remaps it is drawn with whatever its owner remaps later, as they were when they were
    /// kept: for one of its character's actions with its own palette (`ownpal`), those its owner
    /// was drawn with as it was made, with its `remappal`; and for one whose colours a helper
    /// with its own palette gave it, that helper's as it went. `None` for one that follows the
    /// remaps of the player it takes its colours from ([`colors_from`](Self::colors_from)), and
    /// for one of the fight's own actions, drawn in their own palette. Follows Ikemen-GO.
    pub kept_remaps: Option<PaletteRemaps>,
    /// `removeongethit`: whether a hit its owner takes, not one it guards, removes it.
    pub removed_on_get_hit: bool,
    pub ignores_hit_pause: bool,
    pub blending: ExplodBlending,
}

impl Explod {
    /// A fight's own explod, of one of the fight's actions or one side's, which plays once.
    pub(crate) fn of_the_fight(
        animations: ExplodAnimations,
        animation_index: usize,
        position: GameVector,
        facing: Facing,
        scale: f64,
    ) -> Self {
        Self {
            owner: None,
            owner_id: crate::hit_definition::NO_ID,
            place: 0,
            id: 0,
            animations,
            animation_index,
            animation: AnimationState::new(),
            space: ExplodSpace::Stage,
            position,
            velocity: GameVector::ZERO,
            acceleration: GameVector::ZERO,
            facing,
            flipped: facing.is_left(),
            upside_down: false,
            bound_to: None,
            bind_time: 0,
            bind_offset: GameVector::ZERO,
            remove_time: EXPLOD_UNTIL_ITS_ACTION_ENDS,
            move_times: MoveTimes::NONE,
            age: 0,
            scale: Vec2::splat(scale as f32),
            angle: 0.0,
            axis_angles: Vec2::ZERO,
            sprite_priority: DEFAULT_SPRITE_PRIORITY,
            on_top: false,
            shadow_values: [0; 3],
            own_palette: true,
            kept_colors: None,
            follows_colors_of: None,
            kept_remaps: None,
            removed_on_get_hit: false,
            ignores_hit_pause: true,
            blending: ExplodBlending::FromAction,
        }
    }

    /// Whether it is the fight's own, and not one an `Explod` made: a hit's spark, dust or a super
    /// pause's charge.
    pub fn is_the_fights_own(&self) -> bool {
        self.owner.is_none()
    }

    /// The shadow it casts, as its `shadow` values say: none for a colour of 0.
    pub fn shadow(&self) -> Shadow {
        Shadow::from_values(self.shadow_values)
    }

    /// The spark of a hit or a guard, of the fight's actions or its attacker's: it plays its
    /// action once over everything but the fight screen's last layer, through pauses, and
    /// belongs to no one, so nothing counts or removes it. It is drawn in its own colours, under
    /// all else that is on top. Follows Ikemen-GO, which gives it the lowest sprite priority.
    /// `action_time` is its action's
    /// [`total_time_or_never`](mugen_animations::Animation::total_time_or_never).
    pub(crate) fn hit_spark(
        animations: ExplodAnimations,
        animation_index: usize,
        action_time: i32,
        position: GameVector,
        facing: Facing,
        scale: f64,
    ) -> Self {
        let lifetime = lifetime_of_action(action_time);
        Self {
            sprite_priority: i32::MIN,
            on_top: true,
            remove_time: lifetime,
            move_times: MoveTimes::in_both(lifetime),
            ..Self::of_the_fight(animations, animation_index, position, facing, scale)
        }
    }

    /// The actions it plays from.
    pub fn animation_file<'a>(&self, data: &FightData<'a>) -> &'a AnimationFile {
        match self.animations {
            ExplodAnimations::Fight => &data.fight_screen.effects,
            ExplodAnimations::Character(character) => &data.characters.get(character).animations,
        }
    }

    /// What it shows now, placed on the output: on the stage as `view` sees it, zoomed with
    /// it, or where it is on the screen. `animations` is what
    /// [`animation_file`](Self::animation_file) gives.
    pub fn look(&self, animations: &AnimationFile, view: &CameraView, space: &PlayerSpace) -> SpriteLook {
        let frame = self.animation.frame(animations.at(self.animation_index));
        let (axis, scale) = match self.space {
            ExplodSpace::Stage => (space.to_output(self.position, view), self.scale * view.scale),
            ExplodSpace::Screen => (self.position.to_output(), self.scale),
        };
        let turn = Flip {
            horizontal: self.flipped,
            vertical: self.upside_down,
        };
        let mut placement =
            SpritePlacement::of_frame(&frame, axis, scale, turn).turned(self.angle, self.axis_angles, turn);
        if let ExplodBlending::Fixed(blending) = self.blending {
            placement.blending = blending;
        }
        SpriteLook {
            sprite: frame.sprite,
            placement,
        }
    }

    /// The slot of its owner, while that player is still in the fight.
    pub fn owner_in(&self, players: &crate::PlayerSlots) -> Option<usize> {
        self.owner.filter(|owner| {
            let player = &players[*owner];
            player.in_use && player.cells[cell::ID] == self.owner_id
        })
    }

    /// The slot whose palette effect colours it: its owner's, or once the helper that made it
    /// has gone, the one it follows, while each is in the fight. `None` for one that keeps its
    /// own colours (`ownpal`), and for one showing those it kept.
    pub fn colors_from(&self, players: &crate::PlayerSlots) -> Option<usize> {
        if self.own_palette {
            return None;
        }
        self.owner_in(players)
            .or_else(|| self.follows_colors_of.and_then(|followed| followed.in_fight(players)))
    }

    fn is_of(&self, players: &crate::PlayerSlots, slot: usize, id: i32) -> bool {
        self.owner_in(players) == Some(slot) && (id == EVERY_EXPLOD || self.id == id)
    }
}

/// Where a controller puts an explod, how it moves from there and whom it is held to, as
/// `postype` and what goes with it say.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ExplodPlacement {
    space: ExplodSpace,
    /// Where its postype counts from, with `pos` and `random` added.
    position: GameVector,
    /// `pos` and `random` alone: where a bind holds it, from whom it is bound to.
    offset: GameVector,
    velocity: GameVector,
    acceleration: GameVector,
    /// The way its postype faces it.
    facing: Facing,
    /// Whether that and `facing` together draw it turned, and whether `vfacing` draws it upside
    /// down.
    flipped: bool,
    upside_down: bool,
    bound_to: Option<usize>,
}

/// How an explod is drawn and held, as a controller writes it. What isn't written is `None`, and
/// stays as it was.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ExplodLooks {
    /// In units of the actions it plays from.
    scale: [Option<f64>; 2],
    angle: Option<f32>,
    axis_angles: [Option<f32>; 2],
    sprite_priority: Option<i32>,
    on_top: Option<bool>,
    shadow_values: [Option<i32>; 3],
    removed_on_get_hit: Option<bool>,
    ignores_hit_pause: Option<bool>,
    blending: Option<ExplodBlending>,
}

impl ExplodLooks {
    /// Changes what is written of `explod`, whose actions are drawn at `unit_scale`.
    fn apply_to(&self, explod: &mut Explod, unit_scale: f64) {
        let Self {
            scale,
            angle,
            axis_angles,
            sprite_priority,
            on_top,
            shadow_values,
            removed_on_get_hit,
            ignores_hit_pause,
            blending,
        } = *self;
        let scale = scale.map(|written| written.map(|written| (written * unit_scale) as f32));
        write_over(&mut explod.scale.x, scale[0]);
        write_over(&mut explod.scale.y, scale[1]);
        write_over(&mut explod.angle, angle);
        write_over(&mut explod.axis_angles.x, axis_angles[0]);
        write_over(&mut explod.axis_angles.y, axis_angles[1]);
        write_over(&mut explod.sprite_priority, sprite_priority);
        write_over(&mut explod.on_top, on_top);
        // `ontop = 1` has precedence over `sprpriority`, as the documentation says: the explod goes
        // among the others on top as one of no `sprpriority`. Follows Ikemen-GO.
        if on_top == Some(true) {
            explod.sprite_priority = DEFAULT_SPRITE_PRIORITY;
        }
        for (value, written) in explod.shadow_values.iter_mut().zip(shadow_values) {
            write_over(value, written);
        }
        write_over(&mut explod.removed_on_get_hit, removed_on_get_hit);
        write_over(&mut explod.ignores_hit_pause, ignores_hit_pause);
        write_over(&mut explod.blending, blending);
    }
}

/// `value` becomes what is written, if anything is.
fn write_over<T>(value: &mut T, written: Option<T>) {
    if let Some(written) = written {
        *value = written;
    }
}

/// What a `ModifyExplod` says of where an explod is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum ExplodMove {
    /// With `postype`, it is placed as a new one is.
    Placed(ExplodPlacement),
    /// With `bindid` and no `postype`, only whom it is held to changes.
    BoundTo(Option<usize>),
    Stays,
}

/// What a `ModifyExplod` writes, worked out once for every explod it changes. It holds what was
/// written and nothing that depends on which explod it is.
#[derive(Clone, Copy, PartialEq, Debug)]
struct ExplodChanges {
    /// What `remappal` draws palette 1,1 in, when it is written.
    remap: Option<WrittenRemap>,
    movement: ExplodMove,
    bind_time: Option<i32>,
    /// As written: what -2 means depends on the explod's action.
    remove_time: Option<i32>,
    super_pause_move_time: Option<i32>,
    pause_move_time: Option<i32>,
    looks: ExplodLooks,
}

impl FightWorld<'_> {
    /// Game units per unit of the fight's own effects.
    pub(crate) fn effects_scale(&self) -> f64 {
        let fight_screen = self.data.fight_screen;
        fight_screen.effects_scale as f64 * self.data.game_width as f64 / fight_screen.local_width.max(1) as f64
    }

    /// Whether the fight's `ExplodMax` has room for one more: explods, hit sparks, dust and
    /// charges, and what `GameMakeAnim` shows, share it. That it is for the whole fight and holds
    /// the sparks is what the stock `mugen.cfg` says: "Maximum number of explods allowed in total.
    /// Note that hitsparks also count as explods." Ikemen-GO gives each player that many. That the
    /// rest counts too follows Ikemen-GO; `SysExplodMax`, which the stock file has for "system
    /// explods", isn't read.
    pub(crate) fn has_room_for_an_explod(&self) -> bool {
        self.explods.len() + self.game_animations.len() < self.rules.explod_maximum
    }

    /// Adds `explod` if there is room ([`has_room_for_an_explod`](Self::has_room_for_an_explod)).
    /// None past it is an error.
    pub(crate) fn add_explod(&mut self, explod: Explod) {
        if self.has_room_for_an_explod() {
            // A new explod comes after every explod already there, so that they stay in the
            // order they were made. Follows Ikemen-GO, which adds each new explod after the
            // others and draws them in the order they were made.
            PlaceChoice::AfterTheLast.insert(self.explods, explod);
        }
    }

    /// `NumExplod`. What `GameMakeAnim` shows counts too. Follows Ikemen-GO.
    pub(crate) fn explod_count(&self, slot: usize, id: i32) -> usize {
        let explods = self
            .explods
            .iter()
            .filter(|explod| explod.is_of(self.players, slot, id));
        let game_animations = self
            .game_animations
            .iter()
            .filter(|shown| shown.is_of(self.players, slot, id));
        explods.count() + game_animations.count()
    }

    /// Takes `slot`'s explods with `id` out of the fight, and what its `GameMakeAnim`s show.
    /// Follows Ikemen-GO.
    pub(crate) fn remove_explods_of(&mut self, slot: usize, id: i32) {
        let players = &*self.players;
        self.explods.retain(|explod| !explod.is_of(players, slot, id));
        self.game_animations.retain(|shown| !shown.is_of(players, slot, id));
    }

    /// Lets go of `slot`'s explods that go when it is hit (`removeongethit`), as the hit lands. A
    /// guard isn't a hit: they stay through it. Follows Ikemen-GO.
    pub(crate) fn remove_explods_on_get_hit(&mut self, slot: usize) {
        let players = &*self.players;
        self.explods
            .retain(|explod| !(explod.owner_in(players) == Some(slot) && explod.removed_on_get_hit));
    }

    /// One tick of every explod, at the end of the fight's, and lets go of those that end.
    pub(crate) fn update_explods(&mut self) {
        let mut explods = std::mem::take(self.explods);
        explods.retain_mut(|explod| self.update_explod(explod));
        *self.explods = explods;
    }

    /// One tick of `explod`: false once it ends, and is let go of.
    ///
    /// Follows Ikemen-GO's explod update, step by step in its order:
    ///
    /// 1. Its `removetime`, asked before anything moves, against the ticks it has moved so far:
    ///    one of n goes once it has moved n ticks, so it shows for n. One that goes with its
    ///    action holds its action's time here ([`removal_time`]), and -1 never goes.
    /// 2. Whether a pause or its owner's hit pause holds it ([`explod_is_held`](Self::explod_is_held)).
    ///    Held, nothing below happens: it keeps its place, its timers and its picture.
    /// 3. While its bind lasts, it goes to where the player it is bound to is drawn, at its
    ///    offset. Bound to a player no longer in the fight, it stays where it is while the
    ///    bind's time runs out, as in Ikemen-GO. Free, it moves by its velocity, from the tick
    ///    after the one it was made on: Ikemen-GO works out its next place at the end of a tick
    ///    and moves it there on the next. So on the tick it is made it shows where it was placed.
    /// 4. Its timers: its age, and a positive bind time, count one tick. Its velocity takes its
    ///    acceleration on the same ticks it moves by it, so each tick moves it by the velocity
    ///    the tick before left.
    /// 5. Its animation steps.
    fn update_explod(&self, explod: &mut Explod) -> bool {
        if explod.remove_time >= 0 && explod.age >= explod.remove_time {
            return false;
        }
        if self.explod_is_held(explod) {
            return true;
        }
        let moved_before = explod.age > 0;
        if explod.bind_time != 0 {
            let bound = explod.bound_to.map(|slot| &self.players[slot]);
            if let Some(player) = bound.filter(|player| player.in_use) {
                explod.position = drawn_position(player) + explod.bind_offset;
            }
        } else if moved_before {
            explod.position += explod.velocity;
        }
        if moved_before {
            explod.velocity += explod.acceleration;
        }
        explod.age = explod.age.saturating_add(1);
        if explod.bind_time > 0 {
            explod.bind_time -= 1;
        }
        let animation = explod.animation_file(self.data).at(explod.animation_index);
        explod.animation.step(animation);
        true
    }

    /// Puts `explod` where `placement` says. One bound for some time is at its offset from whom it
    /// is bound to at once: a p1 or p2 explod is there already, and one bound by `bindid` goes
    /// there. A bind of no time leaves it where its postype puts it. Follows Ikemen-GO.
    fn place_explod(&self, explod: &mut Explod, placement: &ExplodPlacement, bind_time: i32) {
        // One that looks left keeps the turn its own `facing` gave it, whatever is written now, and
        // one upside down stays so. Follows Ikemen-GO, which keeps this for characters written for
        // M.U.G.E.N, though it calls it a bug there, as some rely on it. A new one has neither turn.
        // https://github.com/ikemen-engine/Ikemen-GO/issues/1252
        // https://github.com/ikemen-engine/Ikemen-GO/issues/3994
        let turned_by_itself = if explod.flipped {
            explod.flipped != explod.facing.is_left()
        } else {
            placement.flipped != placement.facing.is_left()
        };
        explod.flipped = placement.facing.is_left() != turned_by_itself;
        explod.upside_down |= placement.upside_down;
        explod.space = placement.space;
        explod.facing = placement.facing;
        explod.position = placement.position;
        explod.velocity = placement.velocity;
        explod.acceleration = placement.acceleration;
        explod.bound_to = placement.bound_to;
        explod.bind_time = bind_time;
        if let Some(target) = placement.bound_to {
            explod.bind_offset = placement.offset;
            if bind_time != 0 {
                explod.position = drawn_position(&self.players[target]) + placement.offset;
            }
        }
    }

    /// Game units per unit of the sprites of what plays from `animations`, for states whose unit
    /// is `scale`.
    fn explod_unit_scale(&self, animations: ExplodAnimations, scale: f64) -> f64 {
        match animations {
            ExplodAnimations::Fight => self.effects_scale(),
            ExplodAnimations::Character(_) => scale,
        }
    }

    /// Changes `explod` as a `ModifyExplod` run in states whose unit is `scale` says.
    ///
    /// `remappal` is for an explod that has its own palette already, and draws only its palette
    /// 1,1 in another, where making one draws every palette in it. With -1 it draws that palette as
    /// itself again, where the documentation of `Explod` says that -1 is ignored. Follows
    /// Ikemen-GO.
    fn change_explod(&self, explod: &mut Explod, changes: &ExplodChanges, scale: f64) {
        if let (Some(remap), true, Some(remaps)) = (changes.remap, explod.own_palette, &mut explod.kept_remaps) {
            remaps.remap(Some(MODIFIED_PALETTE), remap.destination);
        }
        match &changes.movement {
            ExplodMove::Placed(placement) => {
                // Without `bindtime` it keeps the bind time it has left, and gets a tick when it has
                // none: one bound for ever goes on following from its new place, and one put where
                // it follows nobody stays there until that time is over. On the screen nothing holds
                // it. Follows Ikemen-GO for characters written for 1.1; those older it holds on the
                // screen too.
                let bind_time = changes.bind_time.unwrap_or(match (placement.space, explod.bind_time) {
                    (ExplodSpace::Screen, _) => 0,
                    (ExplodSpace::Stage, 0) => DEFAULT_BIND_TIME,
                    (ExplodSpace::Stage, left) => left,
                });
                self.place_explod(explod, placement, bind_time);
            }
            // One on the screen isn't held.
            ExplodMove::BoundTo(_) if explod.space == ExplodSpace::Screen => {}
            ExplodMove::BoundTo(bound_to) => explod.bound_to = *bound_to,
            ExplodMove::Stays => {}
        }
        write_over(&mut explod.bind_time, changes.bind_time);
        if let Some(written) = changes.remove_time {
            let action_time = explod
                .animation_file(self.data)
                .at(explod.animation_index)
                .total_time_or_never();
            // Counted from when it was made, as `removetime` is when it is: one already as old
            // goes at once.
            explod.remove_time = removal_time(written, action_time);
        }
        write_over(&mut explod.move_times.in_super_pause, changes.super_pause_move_time);
        write_over(&mut explod.move_times.in_pause, changes.pause_move_time);
        let unit_scale = self.explod_unit_scale(explod.animations, scale);
        changes.looks.apply_to(explod, unit_scale);
    }

    /// Whether `explod` holds on this tick: in a `Pause` or `SuperPause`, once it has moved its
    /// `pausemovetime` or `supermovetime` ticks, counted by its age, and at once for a move time
    /// below -2; and, unless it ignores hit pauses, on every tick its owner stood in its hit pause,
    /// the last of it and one on which a hit ended it too, but not the tick of the hit that gave it.
    /// Follows Ikemen-GO, and the documentation, by which an explod isn't updated then.
    fn explod_is_held(&self, explod: &Explod) -> bool {
        let pause_holds = self.pauses.in_force.is_some_and(|kind| {
            let move_time = explod.move_times.in_kind(kind);
            move_time == NEVER_MOVES || (move_time >= 0 && explod.age >= move_time)
        });
        if pause_holds {
            return true;
        }
        if explod.ignores_hit_pause {
            return false;
        }
        explod.owner_in(self.players).is_some_and(|owner| self.frozen[owner])
    }
}

impl FightTick<'_> {
    fn explod_int(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>, default: i32) -> i32 {
        id.map_or(default, |id| self.evaluate_int(slot, states, id))
    }

    fn explod_float(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>, default: f64) -> f64 {
        id.map_or(default, |id| self.evaluate_float(slot, states, id))
    }

    fn written_int(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> Option<i32> {
        id.map(|id| self.evaluate_int(slot, states, id))
    }

    fn written_flag(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> Option<bool> {
        self.written_int(slot, states, id).map(|value| value != 0)
    }

    fn written_float(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> Option<f64> {
        id.map(|id| self.evaluate_float(slot, states, id))
    }

    /// `Explod`: makes one of `slot`'s, unless there is no room or no such action. Without `anim`
    /// it plays its character's action 0.
    pub(crate) fn make_explod(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let parameters = *states.explod(index);
        // As written: a number the actions lack, a negative one too, makes nothing. Follows
        // Ikemen-GO.
        let number = parameters
            .animation
            .number
            .map_or(ACTION_WITHOUT_ANIM, |number| self.evaluate_int(slot, states, number));
        let from_fight = parameters.animation.source == ActionSource::Fight;
        let animations = if from_fight {
            ExplodAnimations::Fight
        } else {
            ExplodAnimations::Character(self.world.players[slot].character)
        };
        let file = match animations {
            ExplodAnimations::Fight => &self.world.data.fight_screen.effects,
            ExplodAnimations::Character(owner) => &self.world.data.characters[owner].animations,
        };
        let Some(animation_index) = file.index_of(number) else {
            return;
        };
        let action_time = file.at(animation_index).total_time_or_never();
        let unit_scale = self.world.explod_unit_scale(animations, self.world.running_scale(slot));
        let mut explod = Explod {
            owner: Some(slot),
            owner_id: self.world.players[slot].cells[cell::ID],
            place: 0,
            id: self.explod_int(slot, states, parameters.id, 0).max(0),
            animations,
            animation_index,
            own_palette: self.explod_int(slot, states, parameters.own_palette, from_fight as i32) != 0,
            ..Explod::of_the_fight(animations, animation_index, GameVector::ZERO, Facing::Right, unit_scale)
        };
        if explod.own_palette && !from_fight {
            explod.kept_remaps = Some(self.kept_palette_remaps(slot, states, parameters.remap_palette));
        }
        let version = self.world.character_of(slot).version;
        let default_position_type = if version >= VERSION_WITH_NO_POSITION_TYPE {
            PositionType::None
        } else {
            PositionType::Player
        };
        let position_type = parameters.position_type.unwrap_or(default_position_type);
        let placement = self.explod_placement(slot, states, &parameters, position_type);
        let bind_time = if placement.bound_to.is_some() {
            self.written_bind_time(slot, states, &parameters)
                .unwrap_or(DEFAULT_BIND_TIME)
        } else {
            0
        };
        self.world.place_explod(&mut explod, &placement, bind_time);
        let remove_time = self.explod_int(slot, states, parameters.remove_time, EXPLOD_UNTIL_ITS_ACTION_ENDS);
        explod.remove_time = removal_time(remove_time, action_time);
        let super_move = self.explod_int(slot, states, parameters.super_move, 0) != 0;
        let super_move_time = self.explod_int(slot, states, parameters.super_move_time, 0);
        let pause_move_time = self.explod_int(slot, states, parameters.pause_move_time, 0);
        explod.move_times = MoveTimes {
            in_pause: move_time(pause_move_time),
            in_super_pause: super_pause_move_time(
                parameters.super_move_time.map(|_| super_move_time),
                Some(super_move),
            ),
        };
        self.explod_looks(slot, states, &parameters)
            .apply_to(&mut explod, unit_scale);
        self.world.add_explod(explod);
    }

    /// `bindtime`, when it is written: -1 and below for ever.
    fn written_bind_time(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &ExplodParameters,
    ) -> Option<i32> {
        self.written_int(slot, states, parameters.bind_time)
            .map(|time| time.max(EXPLOD_STAYS))
    }

    /// What `parameters` write of how an explod is drawn and held.
    fn explod_looks(&mut self, slot: usize, states: &CharacterStates, parameters: &ExplodParameters) -> ExplodLooks {
        ExplodLooks {
            scale: parameters.scale.map(|part| self.written_float(slot, states, part)),
            angle: self
                .written_float(slot, states, parameters.angle)
                .map(|angle| angle as f32),
            axis_angles: parameters
                .axis_angles
                .map(|angle| self.written_float(slot, states, angle).map(|angle| angle as f32)),
            sprite_priority: self.written_int(slot, states, parameters.sprite_priority),
            on_top: self.written_flag(slot, states, parameters.on_top),
            shadow_values: parameters.shadow.map(|part| self.written_int(slot, states, part)),
            removed_on_get_hit: self.written_flag(slot, states, parameters.remove_on_get_hit),
            ignores_hit_pause: self.written_flag(slot, states, parameters.ignore_hit_pause),
            blending: parameters.transparency.map(|transparency| {
                let [source, destination] = parameters.alpha.map(|weight| {
                    self.written_int(slot, states, weight)
                        .map(|weight| weight.clamp(0, FULL_WEIGHT as i32) as u16)
                });
                explod_blending(transparency, source, destination)
            }),
        }
    }

    /// Where an explod goes and how it moves, from its postype, `pos`, `random`, `vel`, `accel`,
    /// `facing`, `vfacing` and `bindid`.
    fn explod_placement(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &ExplodParameters,
        position_type: PositionType,
    ) -> ExplodPlacement {
        let space = parameters.space.unwrap_or(match position_type {
            PositionType::Front | PositionType::Back | PositionType::Left | PositionType::Right => ExplodSpace::Screen,
            _ => ExplodSpace::Stage,
        });
        // The player whose axis `p1` and `p2` count from: none for `p2` while the maker has no
        // opponent.
        let referenced = match position_type {
            PositionType::Opponent => self.world.opponent_of(slot),
            _ => Some(slot),
        };
        let player = &self.world.players[slot];
        let edges = self.world.screen_edges(space);
        // The front, back, left and right postypes count `y` from 0 in either space: the top of
        // the screen, or on the stage the floor. Follows Ikemen-GO.
        let top = 0.0;
        let (origin, facing, bound) = match position_type {
            PositionType::Player | PositionType::Opponent => match referenced {
                Some(referenced) => {
                    let player = &self.world.players[referenced];
                    // From where the player is drawn, its axis with its draw offset.
                    let drawn = drawn_position(player);
                    let origin = match space {
                        ExplodSpace::Stage => drawn,
                        // As the screen would show it with the camera at the middle of the stage
                        // and the floor. Follows Ikemen-GO.
                        ExplodSpace::Screen => GameVector::new(
                            self.world.data.game_width as f64 / 2.0 + drawn.x,
                            self.world.data.player_space.floor_on_screen() + drawn.y,
                        ),
                    };
                    (origin, player.facing, space == ExplodSpace::Stage)
                }
                // A `p2` explod made with no opponent keeps its plain offset from the origin of
                // its space (on the stage, its middle at the floor; on the screen, its middle at
                // the top), faces right and follows no one, unless its `bindid` binds it. Follows
                // Ikemen-GO.
                None => {
                    let origin = match space {
                        ExplodSpace::Stage => GameVector::ZERO,
                        ExplodSpace::Screen => GameVector::new(self.world.data.game_width as f64 / 2.0, top),
                    };
                    (origin, Facing::Right, false)
                }
            },
            PositionType::Front => {
                let edge = if player.facing.is_left() {
                    edges.left
                } else {
                    edges.right
                };
                (GameVector::new(edge, top), Facing::Right, false)
            }
            PositionType::Back => {
                let edge = if player.facing.is_left() {
                    edges.right
                } else {
                    edges.left
                };
                (GameVector::new(edge, top), player.facing, false)
            }
            PositionType::Left => (GameVector::new(edges.left, top), Facing::Right, false),
            PositionType::Right => (GameVector::new(edges.right, top), Facing::Right, false),
            PositionType::None => (GameVector::ZERO, Facing::Right, false),
        };
        // On the stage, an offset across from the screen's edges is the screen's: the camera's
        // zoom shrinks it as it does the screen. Follows Ikemen-GO.
        let counts_from_an_edge = matches!(
            position_type,
            PositionType::Front | PositionType::Back | PositionType::Left | PositionType::Right
        );
        let across_scale = if counts_from_an_edge && space == ExplodSpace::Stage {
            1.0 / self.world.camera.zoom as f64
        } else {
            1.0
        };
        let scale = self.world.running_scale(slot);
        let x = self.explod_float(slot, states, parameters.position[0], 0.0) * scale * facing.sign() as f64;
        let y = self.explod_float(slot, states, parameters.position[1], 0.0) * scale;
        let random_x = self.explod_random(slot, states, parameters.random[0], scale);
        let random_y = self.explod_random(slot, states, parameters.random[1], scale);
        let offset = GameVector::new((x + random_x * facing.sign() as f64) * across_scale, y + random_y);
        let velocity = [
            self.explod_float(slot, states, parameters.velocity[0], 0.0),
            self.explod_float(slot, states, parameters.velocity[1], 0.0),
        ];
        let acceleration = [
            self.explod_float(slot, states, parameters.acceleration[0], 0.0),
            self.explod_float(slot, states, parameters.acceleration[1], 0.0),
        ];
        let written_facing = self.explod_int(slot, states, parameters.facing, 1);
        let written_vertical_facing = self.explod_int(slot, states, parameters.vertical_facing, 1);
        let bind_id = self.explod_int(slot, states, parameters.bind_id, NOT_BOUND);
        let bound_to = match bind_id {
            _ if space == ExplodSpace::Screen => None,
            NOT_BOUND if bound => referenced,
            NOT_BOUND => None,
            // Follows Ikemen-GO: placed from a player, bindid -1 binds the explod to that player;
            // with no such player (a `p2` explod with no opponent), to its maker.
            BOUND_TO_ITS_PLAYER => Some(referenced.unwrap_or(slot)),
            id => self.world.player_with_id(id),
        };
        ExplodPlacement {
            space,
            position: origin + offset,
            offset,
            velocity: GameVector::new(velocity[0] * scale * facing.sign() as f64, velocity[1] * scale),
            acceleration: GameVector::new(acceleration[0] * scale * facing.sign() as f64, acceleration[1] * scale),
            facing,
            // Any negative `facing` turns it from the facing its postype gives, and any negative
            // `vfacing` turns it upside down. Follows Ikemen-GO.
            flipped: facing.is_left() != (written_facing < 0),
            upside_down: written_vertical_facing < 0,
            bound_to,
        }
    }

    /// `random`: a random offset on one axis, in game units.
    fn explod_random(&mut self, slot: usize, states: &CharacterStates, range: Option<ExpressionId>, scale: f64) -> f64 {
        let Some(range) = range else {
            return 0.0;
        };
        let range = self.evaluate_float(slot, states, range);
        random_offset(self.world.random, range) * scale
    }

    /// `ModifyExplod`: changes what it says of `slot`'s explods with its `id`. Where they are and
    /// how they move change only when it says `postype` too.
    ///
    /// Each parameter is worked out once, whatever the number of explods it changes, so one
    /// written with `random` gives them all the same; with none to change, none is. Follows
    /// Ikemen-GO.
    pub(crate) fn modify_explods(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let parameters = *states.explod(index);
        let id = self.explod_int(slot, states, parameters.id, EVERY_EXPLOD);
        let mut changes = None;
        for place in 0..self.world.explods.len() {
            let mut explod = self.world.explods[place];
            if !explod.is_of(self.world.players, slot, id) {
                continue;
            }
            let changes = changes.get_or_insert_with(|| self.explod_changes(slot, states, &parameters));
            let scale = self.world.running_scale(slot);
            self.world.change_explod(&mut explod, changes, scale);
            self.world.explods[place] = explod;
        }
    }

    /// What a `ModifyExplod` of `slot`'s writes.
    fn explod_changes(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &ExplodParameters,
    ) -> ExplodChanges {
        let remap = self.written_remap(slot, states, parameters.remap_palette);
        let movement = match (parameters.position_type, parameters.bind_id) {
            (Some(position_type), _) => {
                ExplodMove::Placed(self.explod_placement(slot, states, parameters, position_type))
            }
            (None, Some(bind_id)) => ExplodMove::BoundTo(self.rebound_to(slot, states, bind_id)),
            (None, None) => ExplodMove::Stays,
        };
        let bind_time = self.written_bind_time(slot, states, parameters);
        let remove_time = self.written_int(slot, states, parameters.remove_time);
        let super_move_time = self.written_int(slot, states, parameters.super_move_time);
        let super_move = self.written_flag(slot, states, parameters.super_move);
        let writes_super_move = super_move_time.is_some() || super_move.is_some();
        ExplodChanges {
            remap,
            movement,
            bind_time,
            remove_time,
            super_pause_move_time: writes_super_move.then(|| super_pause_move_time(super_move_time, super_move)),
            pause_move_time: self
                .written_int(slot, states, parameters.pause_move_time)
                .map(move_time),
            looks: self.explod_looks(slot, states, parameters),
        }
    }

    /// Whom `ModifyExplod`'s `bindID`, written without `postype`, holds an explod to, at the
    /// offset and for the bind time it has left. -1 is its own player; -2, or an `ID` no player
    /// has, holds it to nobody while its bind time runs on. Follows Ikemen-GO.
    fn rebound_to(&mut self, slot: usize, states: &CharacterStates, bind_id: ExpressionId) -> Option<usize> {
        match self.evaluate_int(slot, states, bind_id) {
            NOT_BOUND => None,
            BOUND_TO_ITS_PLAYER => Some(slot),
            id => self.world.player_with_id(id),
        }
    }

    /// `RemoveExplod`.
    pub(crate) fn remove_explods(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) {
        let id = self.explod_int(slot, states, id, EVERY_EXPLOD).max(EVERY_EXPLOD);
        self.world.remove_explods_of(slot, id);
    }

    /// `ExplodBindTime`.
    pub(crate) fn explod_bind_time(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        id: Option<ExpressionId>,
        time: Option<ExpressionId>,
    ) {
        let id = self.explod_int(slot, states, id, EVERY_EXPLOD).max(EVERY_EXPLOD);
        let time = self.explod_int(slot, states, time, 1).max(EXPLOD_STAYS);
        let players = &*self.world.players;
        for explod in self
            .world
            .explods
            .iter_mut()
            .filter(|explod| explod.is_of(players, slot, id))
        {
            explod.bind_time = time;
        }
    }
}

/// How long an explod the fight makes to play its action once is shown, from its action's
/// [`total_time_or_never`](mugen_animations::Animation::total_time_or_never): until its action
/// has played through, at least once, and for ever for an action that never ends. Follows
/// Ikemen-GO.
pub(crate) fn lifetime_of_action(action_time: i32) -> i32 {
    if action_time == ACTION_NEVER_ENDS {
        EXPLOD_STAYS
    } else {
        action_time.max(SHORTEST_LIFETIME)
    }
}

/// `removetime` as the age an explod goes at, given its action's time: as written from 0 up,
/// never for -1, and once its action has played through for -2 and any time below it. As an
/// explod's action plays on as it ages, that is the same age whenever it is set. Follows
/// Ikemen-GO.
fn removal_time(written: i32, action_time: i32) -> i32 {
    match written {
        EXPLOD_STAYS => EXPLOD_STAYS,
        time if time <= EXPLOD_UNTIL_ITS_ACTION_ENDS => lifetime_of_action(action_time),
        time => time,
    }
}

/// A random offset up to half of `range` either way: 40 gives -20 to 20, fractions included.
/// Follows Ikemen-GO, where the docs' example for `Explod` gives whole numbers.
pub(crate) fn random_offset(random: &mut mugen_random::Random, range: f64) -> f64 {
    let half = range / 2.0;
    random.new_float(-half, half)
}

/// Where `player` is drawn: its axis with its draw offset, `Offset` and `draw.offset`. What a
/// p1 or p2 explod starts from and what a bind holds an explod to. Follows Ikemen-GO.
pub(crate) fn drawn_position(player: &crate::Player) -> GameVector {
    player.position + player.draw_offset
}

/// The screen's left and right edges in one space, in game units.
struct ScreenEdges {
    left: f64,
    right: f64,
}

impl FightWorld<'_> {
    /// Where the screen's left and right edges are in `space`: the screen's own, or on the stage
    /// where the camera shows them. Follows Ikemen-GO.
    fn screen_edges(&self, space: ExplodSpace) -> ScreenEdges {
        match space {
            ExplodSpace::Screen => ScreenEdges {
                left: 0.0,
                right: self.data.game_width as f64,
            },
            ExplodSpace::Stage => {
                let camera_x = self.camera.position().x;
                let half_width = self.camera.half_width(self.data.game_width);
                ScreenEdges {
                    left: camera_x - half_width,
                    right: camera_x + half_width,
                }
            }
        }
    }
}

/// A pause's `movetime` as the age up to which an explod moves through that pause: -1 and -2
/// for always, below that for never. Follows Ikemen-GO.
fn move_time(written: i32) -> i32 {
    match written {
        ALWAYS_MOVES | ALSO_ALWAYS_MOVES => ALWAYS_MOVES,
        time if time < ALSO_ALWAYS_MOVES => NEVER_MOVES,
        time => time,
    }
}

/// How long an explod moves through a super pause, from `supermovetime` and `supermove` when
/// written: `supermove = 1` moves it through always, `supermove = 0` not at all. Our own rule,
/// as the order they are written in isn't kept: a written `supermovetime` wins.
fn super_pause_move_time(super_move_time: Option<i32>, super_move: Option<bool>) -> i32 {
    match (super_move_time, super_move) {
        (Some(time), _) => move_time(time),
        (None, Some(true)) => ALWAYS_MOVES,
        (None, _) => 0,
    }
}

/// `trans` and `alpha`, whose weights any addition takes. `AddAlpha` with no `alpha` keeps
/// nothing behind it.
fn explod_blending(transparency: Transparency, source: Option<u16>, destination: Option<u16>) -> ExplodBlending {
    match transparency {
        Transparency::Default => ExplodBlending::FromAction,
        Transparency::None => ExplodBlending::Fixed(Blending::None),
        Transparency::Add => ExplodBlending::Fixed(Blending::ADD.with_weights(source, destination)),
        Transparency::AddHalf => {
            ExplodBlending::Fixed(Blending::ADD_HALF_DESTINATION.with_weights(source, destination))
        }
        Transparency::AddAlpha => ExplodBlending::Fixed(Blending::ADD_ALPHA.with_weights(source, destination)),
        Transparency::Subtract => ExplodBlending::Fixed(Blending::Subtract),
    }
}

/// Whose animations, then which character's.
impl crate::StateDigest for ExplodAnimations {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::Fight => hasher.write_word(0),
            Self::Character(index) => {
                hasher.write_word(1);
                hasher.write_word(*index as u64);
            }
        }
    }
}

/// Where the blending comes from, then the blending it is fixed at.
impl crate::StateDigest for ExplodBlending {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::FromAction => hasher.write_word(0),
            Self::Fixed(blending) => {
                hasher.write_word(1);
                crate::StateDigest::digest_into(blending, hasher);
            }
        }
    }
}

crate::digest_fields!(PlayerInSlot { slot, id });
crate::digest_fields!(Explod {
    owner,
    owner_id,
    place,
    id,
    animations,
    animation_index,
    animation,
    space,
    position,
    velocity,
    acceleration,
    facing,
    flipped,
    upside_down,
    bound_to,
    bind_time,
    bind_offset,
    remove_time,
    move_times,
    age,
    scale,
    angle,
    axis_angles,
    sprite_priority,
    on_top,
    shadow_values,
    own_palette,
    kept_colors,
    follows_colors_of,
    kept_remaps,
    removed_on_get_hit,
    ignores_hit_pause,
    blending,
});

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWS: usize = 1000;

    #[test]
    fn a_random_offset_lies_anywhere_within_half_its_range_either_way() {
        for range in [40.0, -40.0, 41.0] {
            let mut random = mugen_random::Random::new(1);
            let half = f64::abs(range) / 2.0;
            let offsets: Vec<f64> = (0..DRAWS).map(|_| random_offset(&mut random, range)).collect();
            assert!(offsets.iter().all(|offset| offset.abs() <= half), "{range}");
            assert!(offsets.iter().any(|offset| *offset < -half * 0.9), "{range}");
            assert!(offsets.iter().any(|offset| *offset > half * 0.9), "{range}");
            assert!(offsets.iter().any(|offset| offset.fract() != 0.0), "{range}");
        }
    }

    #[test]
    fn no_range_is_no_offset() {
        assert_eq!(random_offset(&mut mugen_random::Random::new(1), 0.0), 0.0);
    }
}
