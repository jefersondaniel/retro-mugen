//! Helpers: players that state code makes with `Helper`, each in a free slot, running its root's
//! states as a player of its own until `DestroySelf` or the round's end.

use mugen_expressions::{cell, ExpressionId};
use mugen_geometry::{GameVector, Vec2};
use mugen_sprites::PaletteId;
use mugen_states::{
    CharacterStates, DestroySelfParameters, FamilyBindParameters, HelperParameters, HelperType, PositionType,
    VariableKind, VariableWrite,
};

use crate::explod::{PlayerInSlot, EVERY_EXPLOD};
use crate::fight_tick::{FightTick, FightWorld};
use crate::hit_definition::REFERENCE_GAME_WIDTH;
use crate::hold::{HeldFacing, Hold, HoldTime};
use crate::palette_effect::PaletteEffect;
use crate::player::HelperStart;
use crate::player_size::PlayerSize;
use crate::{Facing, MoveTimes};

/// `time` of `BindToParent` and `BindToRoot` when it isn't written. Any negative time holds the
/// helper until something ends the bind, and 0 ends it. Follows Ikemen-GO and the docs.
const DEFAULT_BIND_TIME: i32 = 1;
/// `remappal`'s group that keeps the parent's remaps.
const KEEP_PARENTS_REMAPS: i32 = -1;
/// What a new helper's action is until its state says.
const FIRST_ACTION: i32 = 0;
/// `stateno` when it isn't written, and the state a negative one starts the helper in.
const FIRST_STATE: i32 = 0;

/// What makes a player a helper, and whose it is. Its root is the root player that made it, or
/// made the helper that made it, and so on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Helper {
    /// `id` of the `Helper` that made it: what `helper(id)`, `IsHelper(id)` and `NumHelper(id)`
    /// look for. Many can share one.
    pub id: i32,
    /// The slot of the player that made it, with that player's `ID`: once the parent goes, a
    /// player that takes its slot isn't its parent.
    pub parent: usize,
    pub parent_id: i32,
    /// The slot of its root, which stays in the fight as long as it does.
    pub root: usize,
    pub helper_type: HelperType,
    /// `keyctrl`: it reads its root's buttons and runs the -1 state.
    pub key_control: bool,
    /// `ownpal`: it shows its own palette effects. Without, it shows its parent's.
    pub own_palette: bool,
    /// Without `ownpal`, once its parent has gone: the player whose colours it showed through
    /// its parent, the root or a helper further up, which it goes on showing while that one is
    /// in the fight. `None` while its parent is there, and once it keeps colours of its own.
    pub follows_colors_of: Option<PlayerInSlot>,
    /// The tick of the fight it was made on: with its slot, what tells it from whatever held
    /// the slot before it.
    pub born: u32,
}

impl Helper {
    pub fn is_player_type(&self) -> bool {
        self.helper_type == HelperType::Player
    }
}

impl FightWorld<'_> {
    pub(crate) fn is_helper(&self, slot: usize) -> bool {
        self.players[slot].helper.is_some()
    }

    /// The player that made the helper in `slot`, while it is still in the fight.
    pub(crate) fn parent_of(&self, slot: usize) -> Option<usize> {
        self.players.parent_of(slot)
    }

    /// The root player of a helper. A root player has no root.
    pub(crate) fn root_of(&self, slot: usize) -> Option<usize> {
        self.players[slot].helper.map(|helper| helper.root)
    }

    /// The helpers of `slot`'s root with `id`, or all of them for 0. A helper finds its brothers
    /// and itself too. Only for counting: which comes first is
    /// [`first_family_helper`](Self::first_family_helper)'s.
    pub(crate) fn family_helpers(&self, slot: usize, id: i32) -> impl Iterator<Item = usize> + '_ {
        let root = self.players.root_slot_of(slot);
        (self.players.root_count()..self.players.reach()).filter(move |other| {
            let player = &self.players[*other];
            player.in_use
                && player
                    .helper
                    .is_some_and(|helper| helper.root == root && (id == 0 || helper.id == id))
        })
    }

    /// Takes the helper in `slot` out of the fight: it lets go of its targets, its explods go or
    /// stay without an owner, what is bound to it is let go, and its helpers go too when
    /// `recursive`.
    pub(crate) fn destroy_helper(&mut self, slot: usize, recursive: bool, removes_explods: bool) {
        if !self.players[slot].in_use || !self.is_helper(slot) {
            return;
        }
        self.release_targets(slot);
        self.end_holds_of(self.players[slot].id());
        if removes_explods {
            self.remove_explods_of(slot, EVERY_EXPLOD);
        }
        // What stays shows the colours it shows now: of a helper with its own palette, those it
        // keeps from then on, its palette effect's and its remaps; of one showing its parent's,
        // its parent's, or further up, which it goes on following.
        let colour_owner = self.players.palette_owner(slot);
        let shown = self.players[colour_owner].palette_effect.colors();
        let remaps = self.players[colour_owner].palette_remaps;
        let players = &*self.players;
        let followed = (colour_owner != slot).then(|| PlayerInSlot::of(players, colour_owner));
        let going = PlayerInSlot::of(players, slot);
        for explod in self.explods.iter_mut() {
            let made_by_it = explod.owner_in(players) == Some(slot) && !explod.own_palette;
            if made_by_it {
                explod.follows_colors_of = followed;
                explod.kept_colors = followed.is_none().then_some(shown);
                explod.kept_remaps = followed.is_none().then_some(remaps);
            } else if explod.follows_colors_of == Some(going) {
                explod.follows_colors_of = None;
                explod.kept_colors = Some(shown);
                explod.kept_remaps = Some(remaps);
            }
            if explod.bound_to == Some(slot) {
                explod.bound_to = None;
            }
        }
        self.hand_on_colours(slot, recursive);
        if recursive {
            let id = self.players[slot].cells[cell::ID];
            for child in self.players.root_count()..self.players.reach() {
                let is_child = self.players[child].in_use
                    && self.players[child]
                        .helper
                        .is_some_and(|helper| helper.parent == slot && helper.parent_id == id);
                if is_child {
                    self.destroy_helper(child, recursive, removes_explods);
                }
            }
        }
        let player = &mut self.players[slot];
        self.after_images.release(player.after_image.take());
        player.in_use = false;
        self.players.freed();
    }

    /// What the helpers without `ownpal` that show colours through the helper in `going` show
    /// once it goes: its children, when they stay (not `recursive`), and the helpers that went
    /// on following it after their own parent went. When `going` showed someone else's colours,
    /// the root's or a helper's further up, they go on showing that one's palette effect and
    /// remaps as they change, as an explod of `going` does. When the colours were `going`'s own,
    /// they keep them, its palette effect and its remaps, as they are now and from then on
    /// without change. Follows Ikemen-GO, where such a helper goes on showing the colours it
    /// shared with its parent, which only their owner moves on. Our own rule: a later palette
    /// effect of the helper's own replaces what it kept, as it would for any player.
    fn hand_on_colours(&mut self, going: usize, recursive: bool) {
        let owner = self.players.palette_owner(going);
        let still = PaletteEffect::still(self.players[owner].palette_effect.colors());
        let remaps = self.players[owner].palette_remaps;
        let players = &*self.players;
        let followed = (owner != going).then(|| PlayerInSlot::of(players, owner));
        let going_in_slot = PlayerInSlot::of(players, going);
        let id = players[going].cells[cell::ID];
        for other in self.players.root_count()..self.players.reach() {
            let player = &mut self.players[other];
            if !player.in_use {
                continue;
            }
            let Some(helper) = player.helper.as_mut().filter(|helper| !helper.own_palette) else {
                continue;
            };
            let stays_as_child = !recursive && helper.parent == going && helper.parent_id == id;
            if !stays_as_child && helper.follows_colors_of != Some(going_in_slot) {
                continue;
            }
            helper.follows_colors_of = followed;
            if followed.is_none() {
                player.palette_effect = still;
                player.palette_remaps = remaps;
            }
        }
    }
}

/// What a `Helper` worked out, before its helper is made.
struct NewHelper {
    helper: Helper,
    state: i32,
    position: GameVector,
    facing: Facing,
    move_times: MoveTimes,
    size: PlayerSize,
    /// `remappal`'s palette, which every sprite of a helper with `ownpal` is drawn in.
    remap: Option<PaletteId>,
}

impl FightWorld<'_> {
    /// The helper of `slot`'s root with `id`, or any for 0, that the `helper` redirection names
    /// when several match: the first made of those in the fight. Follows Ikemen-GO, which goes
    /// through helpers in the order they were made. A slot freed by a helper that went is taken by
    /// the next one made, so the order is that of their `ID`s, which only go up in a match, not
    /// that of their slots.
    pub(crate) fn first_family_helper(&self, slot: usize, id: i32) -> Option<usize> {
        self.family_helpers(slot, id)
            .min_by_key(|helper| self.players[*helper].cells[cell::ID])
    }
}

impl FightTick<'_> {
    /// `Helper`: a new player of `slot`'s root, its character, in the first free slot, in its start state, which
    /// runs on this tick. With no free slot, nothing happens.
    pub(crate) fn make_helper(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let Some(free) = self.world.players.free_slot() else {
            return;
        };
        let parameters = *states.helper(index);
        let made = self.work_out_helper(slot, states, &parameters);
        let id = *self.world.next_player_id;
        *self.world.next_player_id = id.saturating_add(1);
        let character = self.world.character_of(slot);
        let scale = self.world.scale_of(slot);
        let cell_count = self.world.data.characters.most_cells();
        let (parent, player) = self.world.players.read_and_write(slot, free);
        player.start_as_helper(
            parent,
            character,
            cell_count,
            HelperStart {
                id,
                helper: made.helper,
                state: made.state,
                position: made.position,
                facing: made.facing,
                scale,
                reference_scale: f64::from(self.world.data.game_width) / REFERENCE_GAME_WIDTH,
            },
        );
        self.world.players.taken(free);
        // A new helper starts with an empty clipboard, whatever its slot's last helper wrote.
        // Follows Ikemen-GO.
        self.world.clipboards.clear(free);
        let player = &mut self.world.players[free];
        player.move_times = made.move_times;
        player.size = made.size;
        if let Some(palette) = made.remap {
            player.palette_remaps.remap(None, Some(palette));
        }
        // Nothing keeps a new helper from being hit: its `HitBy` and `NotHitBy` slots start
        // empty, so an attack checked later in the tick it is made can hit it. Follows Ikemen-GO.
        let draw_offset = crate::player::character_draw_offset(
            character,
            made.facing,
            character.local_scale_in(self.world.data.game_width),
        );
        self.world.players[free].draw_offset = draw_offset;
        self.world.players[free].draw_offset_has_size = true;
        self.world.change_animation(free, FIRST_ACTION, 0);
        self.world.choose_opponent(free);
        self.world.runs[free] = true;
        self.world.frozen[free] = false;
        self.world.ready_to_guard[free] = false;
        self.made_a_helper = true;
    }

    fn work_out_helper(&mut self, slot: usize, states: &CharacterStates, parameters: &HelperParameters) -> NewHelper {
        let int_or = |tick: &mut Self, id: Option<ExpressionId>, default: i32| {
            id.map_or(default, |id| tick.evaluate_int(slot, states, id))
        };
        let helper_id = int_or(self, parameters.id, 0).max(0);
        // A negative `stateno` starts it in state 0. Follows Ikemen-GO, which enters any state
        // number below 0 as 0.
        let state = int_or(self, parameters.state, FIRST_STATE).max(FIRST_STATE);
        let written_facing = int_or(self, parameters.facing, 1);
        let key_control = int_or(self, parameters.key_control, 0) != 0;
        let own_palette = int_or(self, parameters.own_palette, 0) != 0;
        // As written, a negative time too: as any time but 0, it lets the helper move through
        // that kind of pause, and only a positive one counts down. Follows Ikemen-GO.
        let move_times = MoveTimes {
            in_pause: int_or(self, parameters.pause_move_time, 0),
            in_super_pause: int_or(self, parameters.super_move_time, 0),
        };
        let scale = self.world.running_scale(slot);
        let x = parameters.position[0].map_or(0.0, |id| self.evaluate_float(slot, states, id)) * scale;
        let y = parameters.position[1].map_or(0.0, |id| self.evaluate_float(slot, states, id)) * scale;
        let (origin, origin_facing) = self.helper_origin(slot, parameters.position_type);
        let position = GameVector::new(origin.x + x * origin_facing.sign() as f64, origin.y + y);
        // Any negative `facing` turns it away from its origin's. Follows Ikemen-GO.
        let facing = if written_facing < 0 {
            origin_facing.turned()
        } else {
            origin_facing
        };
        let remap = if own_palette {
            let group = int_or(self, parameters.remap_palette[0], KEEP_PARENTS_REMAPS);
            let item = int_or(self, parameters.remap_palette[1], 0);
            (group != KEEP_PARENTS_REMAPS).then_some(PaletteId::new(group, item))
        } else {
            None
        };
        let size = self.helper_size(slot, states, parameters);
        let parent_id = self.world.players[slot].cells[cell::ID];
        NewHelper {
            helper: Helper {
                id: helper_id,
                parent: slot,
                parent_id,
                root: self.world.players.root_slot_of(slot),
                helper_type: parameters.helper_type.unwrap_or_default(),
                key_control,
                own_palette,
                follows_colors_of: None,
                born: self.world.tick,
            },
            state,
            position,
            facing,
            move_times,
            size,
            remap,
        }
    }

    /// Where `postype` counts a helper's `pos` from, and which way that faces. Away from players,
    /// `y` counts from the floor.
    fn helper_origin(&self, slot: usize, position_type: Option<PositionType>) -> (GameVector, Facing) {
        let world = &self.world;
        let player = &world.players[slot];
        let camera_x = world.camera.position().x;
        let half_width = world.camera.half_width(world.data.game_width);
        let left = camera_x - half_width;
        // The screen's own edge, with nothing taken off. Follows Ikemen-GO.
        let right = camera_x + half_width;
        match position_type.unwrap_or(PositionType::Player) {
            // With no opponent, it counts from the stage's middle at the floor, facing right, as an
            // explod's does. Follows Ikemen-GO, but that `pos` still counts, our own rule.
            PositionType::Opponent => match world.opponent_of(slot) {
                Some(opponent) => (world.players[opponent].position, world.players[opponent].facing),
                None => (GameVector::ZERO, Facing::Right),
            },
            PositionType::Front => {
                let edge = if player.facing.is_left() { left } else { right };
                (GameVector::new(edge, 0.0), player.facing)
            }
            PositionType::Back => {
                let edge = if player.facing.is_left() { right } else { left };
                (GameVector::new(edge, 0.0), player.facing)
            }
            PositionType::Left => (GameVector::new(left, 0.0), Facing::Right),
            PositionType::Right => (GameVector::new(right, 0.0), Facing::Right),
            PositionType::Player => (player.position, player.facing),
            // `pos` is where it is on the stage, facing right. Follows Ikemen-GO.
            PositionType::None => (GameVector::ZERO, Facing::Right),
        }
    }

    /// The parent's `size`, with what `size.*` replaces.
    fn helper_size(&mut self, slot: usize, states: &CharacterStates, parameters: &HelperParameters) -> PlayerSize {
        let written = parameters.size;
        let mut size = self.world.players[slot].size;
        let float = |tick: &mut Self, id: Option<ExpressionId>, value: &mut f32| {
            if let Some(id) = id {
                *value = tick.evaluate_float(slot, states, id) as f32;
            }
        };
        float(self, written.scale[0], &mut size.scale.x);
        float(self, written.scale[1], &mut size.scale.y);
        // `shadowoffset`, `head.pos` and `mid.pos` are whole numbers, as a character's `[Size]`
        // writes them.
        let whole = |tick: &mut Self, id: Option<ExpressionId>, value: &mut f32| {
            if let Some(id) = id {
                *value = tick.evaluate_int(slot, states, id) as f32;
            }
        };
        whole(self, written.shadow_offset, &mut size.shadow_offset);
        let point = |tick: &mut Self, ids: [Option<ExpressionId>; 2], value: &mut Vec2| {
            for (id, axis) in ids.into_iter().zip([&mut value.x, &mut value.y]) {
                whole(tick, id, axis);
            }
        };
        point(self, written.head_position, &mut size.head_position);
        point(self, written.mid_position, &mut size.mid_position);
        let int = |tick: &mut Self, id: Option<ExpressionId>, value: &mut i32| {
            if let Some(id) = id {
                *value = tick.evaluate_int(slot, states, id);
            }
        };
        int(self, written.ground_back, &mut size.ground_back);
        int(self, written.ground_front, &mut size.ground_front);
        int(self, written.air_back, &mut size.air_back);
        int(self, written.air_front, &mut size.air_front);
        int(self, written.height, &mut size.height);
        if let Some(id) = written.projectiles_scaled {
            size.projectiles_scaled = self.evaluate_int(slot, states, id) != 0;
        }
        size
    }

    /// `DestroySelf`: a helper leaves the fight at once, and nothing more of its tick runs. A
    /// root player can't.
    pub(crate) fn destroy_self(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: DestroySelfParameters,
    ) -> bool {
        if !self.world.is_helper(slot) {
            return false;
        }
        let recursive = parameters
            .recursive
            .is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        let removes_explods = parameters
            .remove_explods
            .is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        self.world.destroy_helper(slot, recursive, removes_explods);
        true
    }

    /// `BindToParent` and `BindToRoot`: from the end of this tick, for `time` ticks. A `time` of 0
    /// ends whatever holds the helper. Follows Ikemen-GO, where neither does anything without
    /// someone to hold it to.
    pub(crate) fn bind_to_family(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: FamilyBindParameters,
        to_root: bool,
    ) {
        if !self.world.is_helper(slot) {
            return;
        }
        // As written: any negative time holds until something ends it.
        let time = parameters
            .time
            .map_or(DEFAULT_BIND_TIME, |id| self.evaluate_int(slot, states, id));
        let facing = parameters.facing.map_or(0, |id| self.evaluate_int(slot, states, id));
        let scale = self.world.running_scale(slot);
        let x = parameters.position[0].map_or(0.0, |id| self.evaluate_float(slot, states, id)) * scale;
        let y = parameters.position[1].map_or(0.0, |id| self.evaluate_float(slot, states, id)) * scale;
        let holder = if to_root {
            self.world.root_of(slot)
        } else {
            self.world.parent_of(slot)
        };
        let Some(holder) = holder else {
            return;
        };
        let hold = HoldTime::of_controller(time).map(|time| Hold {
            holder_id: self.world.players[holder].id(),
            offset_x: Some(x),
            offset_y: Some(y),
            facing: HeldFacing::of_controller(facing),
            time,
        });
        self.world.take_hold(holder, slot, hold);
    }

    /// `ParentVarSet` and `ParentVarAdd`: a helper writes its parent's `var` or `fvar`, worked out
    /// as itself. Its parent's system variables can't be written.
    pub(crate) fn parent_variable_write(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        write: VariableWrite,
        adds: bool,
    ) {
        if !matches!(write.kind, VariableKind::Int | VariableKind::Float) {
            return;
        }
        if let Some(parent) = self.world.parent_of(slot) {
            self.variable_write_into(slot, parent, states, write, adds);
        }
    }
}

crate::digest_fields!(Helper {
    id,
    parent,
    parent_id,
    root,
    helper_type,
    key_control,
    own_palette,
    follows_colors_of,
    born,
});
