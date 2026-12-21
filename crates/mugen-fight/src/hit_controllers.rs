//! What the controllers of hits do when they fire: an attack, what can hit a player, what a hit
//! leaves for state code, and what an attacker does to its targets.

use mugen_expressions::{cell, ExpressionId, MoveType};
use mugen_geometry::Vec2;
use mugen_states::{
    AxisParameters, BindParameters, BindPoint, CharacterStates, HitByParameters, HitFallSetParameters,
    HitOverrideParameters, LifeAddParameters, TargetDropParameters,
};

use crate::attack::{Target, TARGETS_KEPT};
use crate::fight_tick::{FightTick, FightWorld};
use crate::get_hit::KEEP_FALL_VELOCITY;
use crate::hit_resolution::{damage_against, Life};
use crate::hold::HoldTime;
use crate::player::{HitOverrideSlot, HIT_OVERRIDE_SLOTS};

/// What `id` says to mean every target.
pub(crate) const EVERY_TARGET: i32 = -1;
/// `time` of `HitBy`, `HitOverride` and `TargetBind` when they don't say.
const ONE_TICK: i32 = 1;
/// What `HitFallSet`'s `value` says to leave the fall as it is.
const FALL_UNCHANGED: i32 = -1;
/// A `HitOverride` `time` that lasts until another override replaces it.
const OVERRIDE_LASTS: i32 = -1;
/// What `attack` and `defence` are written in.
const PERCENT: f32 = 100.0;

/// What an amount of life taken away comes to at least, however strong the defence. Follows
/// Ikemen-GO.
const LEAST_LIFE_TAKEN: f64 = -1.0;

impl FightWorld<'_> {
    /// Where among players the one with `id` is.
    pub(crate) fn player_with_id(&self, id: i32) -> Option<usize> {
        self.players
            .iter()
            .position(|player| player.in_use && player.cells[cell::ID] == id)
    }

    /// The targets of `slot` that a controller naming `id` acts on, as places among players: those
    /// whose last hit was `id`, or all for -1, guarding or not.
    pub(crate) fn targets_named(&self, slot: usize, id: i32) -> TargetList {
        let mut found = TargetList::default();
        for index in self.targets_with_hit_id(slot, id) {
            found.push(index);
        }
        found
    }

    /// Where `slot`'s targets last hit by `id` are, in the order it reached them, guarding or not,
    /// as `NumTarget`, the `Target` redirection and the target controllers read them. An `id` below
    /// -1 means every one.
    pub(crate) fn targets_with_hit_id(&self, slot: usize, id: i32) -> impl Iterator<Item = usize> + '_ {
        let id = id.max(EVERY_TARGET);
        self.players[slot].attack.targets.iter().filter_map(move |target| {
            let index = self.player_with_id(target.id)?;
            (id == EVERY_TARGET || self.players[index].get_hit.hit_id == id).then_some(index)
        })
    }

    /// Adds `value` to a player's life, as `LifeAdd` does: what takes life away is scaled by its
    /// defence unless `absolute`, rounded, a point at least, and `kill` lets it reach 0. Its defence
    /// counts what `DefenceMulSet` set while it is being hit. Adding nothing changes nothing, not
    /// even for a player at none. Follows Ikemen-GO.
    pub(crate) fn add_life(&mut self, slot: usize, value: i32, kill: bool, absolute: bool) {
        if value == 0 {
            return;
        }
        let player = &mut self.players[slot];
        let mut change = value;
        if value < 0 && !absolute {
            let multiplier = player
                .get_hit
                .damage_multiplier(player.move_type() == MoveType::BeingHit);
            change = (multiplier as f64 * value as f64).min(LEAST_LIFE_TAKEN).round() as i32;
        }
        let life = player.life();
        let mut new_life = life.saturating_add(change);
        if !kill && new_life < 1 {
            // It can't take the last point, and gives one back to a player at none.
            new_life = 1;
        }
        self.count_combo_damage(slot, change.saturating_neg());
        self.set_life(slot, new_life);
    }

    /// Sets a player's life, as state code does, within 0 and its most, a helper's as any
    /// player's. Taking a root player's last life before the round is counted records how it was won:
    /// by whoever last hit it, or by itself. A helper's records nothing, whatever its `helpertype`.
    /// Not in training, where nobody is knocked out. Follows Ikemen-GO.
    pub(crate) fn set_life(&mut self, slot: usize, life: i32) {
        if !self.land_life(slot, life) {
            return;
        }
        let knockouts_count = self.rules.training.is_none();
        let player = &self.players[slot];
        if knockouts_count && player.helper.is_none() && player.life() <= 0 && self.round.is_open() {
            let get_hit = &self.players[slot].get_hit;
            let attacker = self.player_with_id(get_hit.attacker_id);
            let attributes = get_hit.attributes;
            self.mark_knock_out(attacker, slot, attributes);
        }
    }

    /// Sets a player's life within what it can have, unless the round's end has stopped it from
    /// changing. False when it didn't change.
    pub(crate) fn land_life(&mut self, slot: usize, life: i32) -> bool {
        if !self.life_can_change(slot) {
            return false;
        }
        // Training keeps nobody's life from running out, only from knocking it out: see
        // `knock_out`. Follows Ikemen-GO.
        let cells = &mut self.players[slot].cells;
        cells[cell::LIFE] = life.clamp(0, cells[cell::LIFE_MAXIMUM]);
        true
    }
}

/// What a `HitOverride`'s written `time` lasts: 0 and anything below -1 last a tick, as one not
/// written does; -1 lasts until another override replaces it. Follows Ikemen-GO.
fn hit_override_time(written: i32) -> i32 {
    if written == 0 || written < OVERRIDE_LASTS {
        ONE_TICK
    } else {
        written
    }
}

/// The players a target controller acts on, as places among players, in the order their
/// attacker reached them: every one named, as there is no limit on targets. Follows Ikemen-GO.
/// It is kept on the stack, with room for every player a fight can hold.
pub(crate) struct TargetList {
    places: [usize; TARGETS_KEPT],
    count: usize,
}

impl Default for TargetList {
    fn default() -> Self {
        Self {
            places: [0; TARGETS_KEPT],
            count: 0,
        }
    }
}

impl TargetList {
    pub(crate) fn push(&mut self, place: usize) {
        // Each player is a target once, so there is always room.
        if self.count < TARGETS_KEPT {
            self.places[self.count] = place;
            self.count += 1;
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.places[..self.count].iter().copied()
    }
}

impl FightTick<'_> {
    fn id_of(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> i32 {
        id.map_or(EVERY_TARGET, |id| self.evaluate_int(slot, states, id))
    }

    /// `HitDef` and `ReversalDef`: the attack it says, which can hit from now on. A player's own
    /// `air.juggle` counts for nothing, as the state's `juggle` is what its hits cost.
    pub(crate) fn hit_definition(&mut self, slot: usize, states: &CharacterStates, index: u32) {
        let parameters = states.hit_definition(index);
        let definition = self.evaluate_hit_definition(slot, states, parameters);
        let attack = &mut self.world.players[slot].attack;
        if let Some(distance) = definition.guard_distance {
            attack.guard_distance = distance;
        }
        attack.definition = Some(definition);
        attack.active = true;
        // Follows Ikemen-GO and the documentation's walk-through of `HitDef`: each time the
        // controller fires it is a new attack, which can reach again whom the last one reached.
        attack.start();
    }

    pub(crate) fn hit_by(&mut self, slot: usize, states: &CharacterStates, parameters: HitByParameters) {
        let time = parameters
            .time
            .map_or(ONE_TICK, |id| self.evaluate_int(slot, states, id));
        let hit_by = &mut self.world.players[slot].hit_by[parameters.slot];
        hit_by.attributes = parameters.attributes;
        hit_by.time = time;
    }

    /// `HitOverride`. A `time` of 0, or below -1, lasts a tick, as one not written does. Follows
    /// Ikemen-GO.
    pub(crate) fn hit_override(&mut self, slot: usize, states: &CharacterStates, parameters: HitOverrideParameters) {
        let override_slot = parameters.slot.map_or(0, |id| self.evaluate_int(slot, states, id));
        let state = parameters.state.map_or(-1, |id| self.evaluate_int(slot, states, id));
        let time = hit_override_time(
            parameters
                .time
                .map_or(ONE_TICK, |id| self.evaluate_int(slot, states, id)),
        );
        let force_air = parameters
            .force_air
            .is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        // A slot out of range is the first.
        let override_slot = usize::try_from(override_slot)
            .ok()
            .filter(|override_slot| *override_slot < HIT_OVERRIDE_SLOTS)
            .unwrap_or(0);
        self.world.players[slot].hit_overrides[override_slot] = HitOverrideSlot {
            attributes: parameters.attributes,
            state,
            time,
            force_air,
        };
    }

    /// `HitVelSet`: the velocity the last hit gave, on the axes it names.
    pub(crate) fn hit_velocity_set(&mut self, slot: usize, states: &CharacterStates, axes: AxisParameters) {
        let x = axes.x.is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        let y = axes.y.is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        let player = &mut self.world.players[slot];
        if x {
            player.velocity.x = player.get_hit.velocity.x;
        }
        if y {
            player.velocity.y = player.get_hit.velocity.y;
        }
    }

    /// `HitFallVel`: the velocity a fall bounces with. It acts whenever the player is being hit,
    /// falling or not, and does nothing otherwise. Follows Ikemen-GO: the docs' "in a falling
    /// state" is left to the states that use it, the common states' falls.
    pub(crate) fn hit_fall_velocity(&mut self, slot: usize) {
        if self.world.players[slot].move_type() != MoveType::BeingHit {
            return;
        }
        let player = &mut self.world.players[slot];
        if player.get_hit.fall_velocity_x != KEEP_FALL_VELOCITY {
            player.velocity.x = player.get_hit.fall_velocity_x * player.facing.sign() as f64;
        }
        player.velocity.y = player.get_hit.fall_velocity_y;
    }

    /// `HitFallDamage`: the damage of a fall, once, while the player is being hit. It is taken as
    /// `LifeAdd` takes damage, scaled by defence, and doesn't kill when `fall.kill` is 0, as the
    /// docs say. A fall of no damage changes nothing. Follows Ikemen-GO; authors describe it as not
    /// scaled: <https://w.atwiki.jp/mugencns/pages/237.html>.
    pub(crate) fn hit_fall_damage(&mut self, slot: usize) {
        let player = &mut self.world.players[slot];
        if player.move_type() != MoveType::BeingHit {
            return;
        }
        let damage = std::mem::take(&mut player.get_hit.fall_damage);
        let kill = player.get_hit.fall_kill;
        self.world.add_life(slot, damage.saturating_neg(), kill, false);
    }

    pub(crate) fn hit_fall_set(&mut self, slot: usize, states: &CharacterStates, parameters: HitFallSetParameters) {
        let scale = self.world.running_scale(slot);
        let value = parameters
            .value
            .map_or(FALL_UNCHANGED, |id| self.evaluate_int(slot, states, id));
        let x = parameters
            .velocity_x
            .map(|id| self.evaluate_float(slot, states, id) * scale);
        let y = parameters
            .velocity_y
            .map(|id| self.evaluate_float(slot, states, id) * scale);
        let player = &mut self.world.players[slot];
        // Any negative `value` leaves the fall as it is, -1 as the docs say and the others alike.
        // Follows Ikemen-GO.
        if value > FALL_UNCHANGED {
            player.set_falling(value != 0);
        }
        if let Some(x) = x {
            player.get_hit.fall_velocity_x = x;
        }
        if let Some(y) = y {
            player.get_hit.fall_velocity_y = y;
        }
    }

    pub(crate) fn attack_distance(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) {
        // A whole number in the state's units, as the docs say.
        let distance = self.evaluate_int(slot, states, value) as f64 * self.world.running_scale(slot);
        self.world.players[slot].attack.guard_distance = distance;
    }

    pub(crate) fn attack_multiplier_set(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) {
        let value = self.evaluate_float(slot, states, value) as f32;
        let attack = self.world.character_of(slot).constants.attack;
        self.world.players[slot].attack.attack_multiplier = value * attack / PERCENT;
    }

    /// `DefenceMulSet`: damage taken is multiplied by `value`, on top of the `defence`
    /// constant, while the player is being hit, until it sets another. Follows Ikemen-GO.
    pub(crate) fn defence_multiplier_set(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) {
        let value = self.evaluate_float(slot, states, value) as f32;
        self.world.players[slot].get_hit.defence_multiplier_set = value;
    }

    pub(crate) fn life_add(&mut self, slot: usize, states: &CharacterStates, parameters: LifeAddParameters) {
        let value = self.evaluate_int(slot, states, parameters.value);
        let kill = parameters
            .kill
            .is_none_or(|id| self.evaluate_int(slot, states, id) != 0);
        let absolute = parameters
            .absolute
            .is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        self.world.add_life(slot, value, kill, absolute);
    }

    pub(crate) fn life_set(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) {
        let value = self.evaluate_int(slot, states, value);
        self.world.set_life(slot, value);
    }

    pub(crate) fn move_hit_reset(&mut self, slot: usize) {
        let cells = &mut self.world.players[slot].cells;
        cells[cell::MOVE_HIT] = 0;
        cells[cell::MOVE_CONTACT] = 0;
        cells[cell::MOVE_GUARDED] = 0;
        cells[cell::MOVE_REVERSED] = 0;
    }

    /// `HitAdd`: adds to the player's `HitCount` and `UniqHitCount`, and to its side's combo
    /// counter through whom it has hit. Follows Ikemen-GO:
    ///
    /// - With targets, the first of them still in the fight receives the hits, and the combo
    ///   counter grows by them; only that one, as only the combo it is in is counted.
    /// - With none, each root player of the other side that has received hits in its current
    ///   combo, or is being hit, receives them, and the counter grows by them for each: a combo
    ///   goes on, an idle opponent starts none.
    /// - A value of 0 does nothing.
    pub(crate) fn hit_add(&mut self, slot: usize, states: &CharacterStates, value: ExpressionId) {
        let value = self.evaluate_int(slot, states, value);
        if value == 0 {
            return;
        }
        let cells = &mut self.world.players[slot].cells;
        cells[cell::HIT_COUNT] = cells[cell::HIT_COUNT].saturating_add(value);
        cells[cell::UNIQUE_HIT_COUNT] = cells[cell::UNIQUE_HIT_COUNT].saturating_add(value);
        if !self.world.players[slot].attack.targets.is_empty() {
            let first_target = self.world.targets_with_hit_id(slot, EVERY_TARGET).next();
            if let Some(target) = first_target {
                self.world.add_received_hits(slot, target, value);
            }
            return;
        }
        let side = self.world.players[slot].side;
        for root in 0..self.world.players.root_count() {
            let player = &self.world.players[root];
            let in_a_combo = player.get_hit.received_hits != 0 || player.move_type() == MoveType::BeingHit;
            if player.in_use && player.side != side && in_a_combo {
                self.world.add_received_hits(slot, root, value);
            }
        }
    }

    /// `TargetBind`: holds targets at a place from the attacker, which happens at the end of the
    /// attacker's tick.
    /// Each parameter is worked out once, `pos` whole, in the state's units. A `time` of 0 ends
    /// the bind, and a negative one holds while the target is being hit. Follows Ikemen-GO.
    pub(crate) fn target_bind(&mut self, slot: usize, states: &CharacterStates, parameters: BindParameters) {
        let time = parameters
            .time
            .map_or(ONE_TICK, |id| self.evaluate_int(slot, states, id));
        let scale = self.world.running_scale(slot);
        let [x, y] = parameters
            .position
            .map(|axis| axis.map_or(0.0, |id| self.evaluate_float(slot, states, id) * scale));
        let id = self.id_of(slot, states, parameters.id);
        for place in self.world.targets_named(slot, id).iter() {
            self.world
                .hold_target(slot, place, [Some(x), Some(y)], HoldTime::of_controller(time));
        }
    }

    /// `BindToTarget`: moves the player to its first target named, from the target's feet,
    /// middle or head, and holds that target where it leaves it, from the player, for `time` ticks.
    /// `pos` is whole, in the state's units; the target's middle and head are its own, whole.
    /// An `x` not written is 0, and a `y` not written leaves the player's height alone. Follows
    /// Ikemen-GO.
    pub(crate) fn bind_to_target(&mut self, slot: usize, states: &CharacterStates, parameters: BindParameters) {
        let time = parameters
            .time
            .map_or(ONE_TICK, |id| self.evaluate_int(slot, states, id));
        let scale = self.world.running_scale(slot);
        let [x, y] = parameters
            .position
            .map(|axis| axis.map(|id| self.evaluate_float(slot, states, id) * scale));
        let id = self.id_of(slot, states, parameters.id);
        let Some(place) = self.world.targets_named(slot, id).iter().next() else {
            return;
        };
        let target = &self.world.players[place];
        let point = match parameters.point {
            BindPoint::Foot => Vec2::ZERO,
            BindPoint::Mid => target.size.mid_position,
            BindPoint::Head => target.size.head_position,
        };
        let target_scale = self.world.scale_of(place);
        let x = x.unwrap_or(0.0) + point.x as f64 * target_scale;
        let y = y.map(|y| y + point.y as f64 * target_scale);
        let (target_position, target_facing) = (target.position, target.facing.sign() as f64);
        let player = &mut self.world.players[slot];
        player.position.x = target_position.x + x * target_facing;
        if let Some(y) = y {
            player.position.y = target_position.y + y;
        }
        // The target is held where it is now from the player.
        let offset = [
            player.facing.sign() as f64 * (target_position.x - player.position.x),
            target_position.y - player.position.y,
        ];
        self.world
            .hold_target(slot, place, offset.map(Some), HoldTime::of_controller(time));
    }

    /// `TargetState`: targets run the states the attacker runs, from `value`, out of control.
    /// From its own `-2` states, those are its own character's. A negative `value` does nothing.
    /// Each parameter is worked out once. Follows Ikemen-GO.
    pub(crate) fn target_state(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        value: ExpressionId,
        id: Option<ExpressionId>,
    ) {
        let number = self.evaluate_int(slot, states, value);
        let id = self.id_of(slot, states, id);
        if number < 0 {
            return;
        }
        let attacker = &self.world.players[slot];
        let own = attacker.character;
        let owner = if std::ptr::eq(states, &self.world.data.characters[own].states) {
            own
        } else {
            attacker.state_owner
        };
        for place in self.world.targets_named(slot, id).iter() {
            let target = &mut self.world.players[place];
            target.state_owner = owner;
            target.cells[cell::CONTROL] = 0;
            self.world.change_state(place, number);
        }
    }

    pub(crate) fn target_life_add(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        life: LifeAddParameters,
        id: Option<ExpressionId>,
    ) {
        let value = self.evaluate_int(slot, states, life.value);
        let kill = life.kill.is_none_or(|id| self.evaluate_int(slot, states, id) != 0);
        let absolute = life.absolute.is_some_and(|id| self.evaluate_int(slot, states, id) != 0);
        let id = self.id_of(slot, states, id);
        if value == 0 {
            return;
        }
        for place in self.world.targets_named(slot, id).iter() {
            self.world.add_target_life(place, value, kill, absolute);
        }
    }

    pub(crate) fn target_power_add(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        value: ExpressionId,
        id: Option<ExpressionId>,
    ) {
        // Follows Ikemen-GO: `id`, then `value`, are read once, before the targets are looked
        // for, so they run even with no target.
        let id = self.id_of(slot, states, id);
        let value = self.evaluate_int(slot, states, value);
        for place in self.world.targets_named(slot, id).iter() {
            // A normal helper takes no power, so its side gets none through it: only root
            // players and `player` helpers do. Follows Ikemen-GO.
            let not_a_player = self.world.players[place]
                .helper
                .is_some_and(|helper| !helper.is_player_type());
            if not_a_player {
                continue;
            }
            self.world.add_power(place, value);
        }
    }

    /// `TargetFacing`: a positive value turns targets the way the attacker faces, a negative one
    /// the other way. Follows Ikemen-GO: `id`, then `value`, are read once, before the targets
    /// are looked for, so they run even with no target.
    pub(crate) fn target_facing(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        value: ExpressionId,
        id: Option<ExpressionId>,
    ) {
        let id = self.id_of(slot, states, id);
        let value = self.evaluate_int(slot, states, value);
        let facing = self.world.players[slot].facing;
        let wanted = match value.signum() {
            1 => facing,
            -1 => facing.turned(),
            _ => return,
        };
        for place in self.world.targets_named(slot, id).iter() {
            self.world.players[place].set_facing(wanted);
        }
    }

    /// `TargetVelSet` and `TargetVelAdd`: `x` is forward of each target. Follows Ikemen-GO: `id`,
    /// then `x` and `y`, are read once, before the targets are looked for, so they run even with
    /// no target.
    pub(crate) fn target_velocity(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        axes: AxisParameters,
        id: Option<ExpressionId>,
        adds: bool,
    ) {
        let scale = self.world.running_scale(slot);
        let id = self.id_of(slot, states, id);
        let x = axes.x.map(|id| self.evaluate_float(slot, states, id) * scale);
        let y = axes.y.map(|id| self.evaluate_float(slot, states, id) * scale);
        for place in self.world.targets_named(slot, id).iter() {
            let target = &mut self.world.players[place];
            let facing = target.facing.sign() as f64;
            if let Some(x) = x {
                target.velocity.x = if adds {
                    target.velocity.x + x * facing
                } else {
                    x * facing
                };
            }
            if let Some(y) = y {
                target.velocity.y = if adds { target.velocity.y + y } else { y };
            }
        }
    }

    /// `TargetDrop`: lets go of every target but those last hit with `excludeid`, one of them
    /// picked at random with `keepone`, as the docs say. Each parameter is worked out once.
    pub(crate) fn target_drop(&mut self, slot: usize, states: &CharacterStates, parameters: TargetDropParameters) {
        let exclude_id = parameters
            .exclude_id
            .map_or(EVERY_TARGET, |id| self.evaluate_int(slot, states, id));
        let keep_one = parameters
            .keep_one
            .is_none_or(|id| self.evaluate_int(slot, states, id) != 0);
        self.world.drop_targets(slot, exclude_id, keep_one);
    }
}

impl FightWorld<'_> {
    /// `hits` more received by `target` in its current combo, from `slot`, and as many more on
    /// `slot`'s side's combo counter.
    fn add_received_hits(&mut self, slot: usize, target: usize, hits: i32) {
        let get_hit = &mut self.players[target].get_hit;
        get_hit.received_hits = get_hit.received_hits.saturating_add(hits);
        self.count_combo_hits(slot, hits);
    }

    /// Adds `value` to a target's life, as `TargetLifeAdd` does: what is added is taken as a
    /// hit's damage taken the other way, so healing is scaled by the target's defence as damage
    /// is, unless `absolute`. It takes no more than the life there is, and with `kill` off leaves
    /// a point. Follows Ikemen-GO.
    pub(crate) fn add_target_life(&mut self, place: usize, value: i32, kill: bool, absolute: bool) {
        let target = &self.players[place];
        let multiplier = if absolute {
            1.0
        } else {
            target
                .get_hit
                .damage_multiplier(target.move_type() == MoveType::BeingHit)
        };
        let life = target.life();
        let taken = damage_against(
            value.saturating_neg(),
            multiplier,
            Life {
                current: life,
                pending_damage: 0,
            },
            kill,
        );
        if taken != 0 {
            self.count_combo_damage(place, taken);
            self.set_life(place, life.saturating_sub(taken));
        }
    }

    /// Lets go of every target of `slot` but those last hit with `exclude_id`, every one for a
    /// negative `exclude_id`. With `keep_one`, one of those is picked at random and the others
    /// go too. What it held of those that go it holds no more; they stay in the state they are in.
    /// Follows Ikemen-GO, where only a hit on the holder lets those it holds fall, as it lands.
    pub(crate) fn drop_targets(&mut self, slot: usize, exclude_id: i32, keep_one: bool) {
        if exclude_id < 0 {
            self.keep_targets(slot, |_, _| false);
            return;
        }
        self.keep_targets(slot, |world, target| {
            world
                .player_with_id(target.id)
                .is_some_and(|place| world.players[place].get_hit.hit_id == exclude_id)
        });
        let left = self.players[slot].attack.targets.len();
        if !keep_one || left == 0 {
            return;
        }
        let kept = self.random.new_int(0, left as i32 - 1) as usize;
        let mut index = 0;
        self.keep_targets(slot, |_, _| {
            let keeps = index == kept;
            index += 1;
            keeps
        });
    }

    /// Lets go of every target of `slot` but those `keeps` is true of, in the order it reached them.
    /// What it held of those that go it holds no more.
    pub(crate) fn keep_targets(&mut self, slot: usize, mut keeps: impl FnMut(&Self, &Target) -> bool) {
        let mut targets = std::mem::take(&mut self.players[slot].attack.targets);
        targets.retain(|target| {
            let keeps = keeps(self, target);
            if let Some(held) = self.player_with_id(target.id).filter(|_| !keeps) {
                self.end_hold(slot, held);
            }
            keeps
        });
        self.players[slot].attack.targets = targets;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_override_of_no_time_or_below_minus_one_lasts_a_tick() {
        assert_eq!(hit_override_time(0), ONE_TICK);
        assert_eq!(hit_override_time(-5), ONE_TICK);
        assert_eq!(hit_override_time(-2), ONE_TICK);
        assert_eq!(hit_override_time(OVERRIDE_LASTS), OVERRIDE_LASTS, "until replaced");
        assert_eq!(hit_override_time(1), 1);
        assert_eq!(hit_override_time(30), 30);
    }
}
