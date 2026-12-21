//! Dust: what `MakeDust` raises, and what the fight raises by itself under players. Each cloud
//! is one of the fight's explods.
//!
//! Follows Ikemen-GO: each player counts the ticks it runs, and raises a cloud only once as many
//! have passed since its last one as the spacing asks, whoever asks for it.

use mugen_expressions::{ExpressionId, MoveType, StateType};
use mugen_geometry::GameVector;
use mugen_states::{CharacterStates, DustParameters};

use crate::explod::{lifetime_of_action, Explod, ExplodAnimations};
use crate::fight_tick::{FightTick, FightWorld};
use crate::Facing;

/// The fight's action of a small cloud of dust.
pub(crate) const DUST_ACTION: i32 = 120;
/// The sprite priority dust is drawn at: over every player and explod not drawn on top of
/// everything. Follows Ikemen-GO.
const DUST_SPRITE_PRIORITY: i32 = i32::MAX;
/// `spacing` when it isn't written: a cloud every third tick.
const DEFAULT_SPACING: i32 = 3;
/// The least `spacing` there is: a cloud on every tick.
const LEAST_SPACING: i32 = 1;
/// The spacing of the dust the fight raises by itself under a player. Follows Ikemen-GO.
const OWN_DUST_SPACING: i32 = 3;
/// Jump land, which raises dust as it lands.
const LANDING_STATE: i32 = 52;
/// How far a player has to have moved along x in the tick, in units of the states it runs, for
/// dust to rise under it by itself. Follows Ikemen-GO.
const LEAST_MOVE_FOR_DUST: f64 = 1.0;

impl FightWorld<'_> {
    /// A cloud of dust at `position`, turned the way `facing` says: the fight's dust action,
    /// played once and then gone. It belongs to no one, so nothing counts or removes it. Follows
    /// Ikemen-GO: it is exactly where it is asked for.
    pub(crate) fn raise_dust(&mut self, position: GameVector, facing: Facing) {
        let effects = &self.data.fight_screen.effects;
        let Some(action) = effects.index_of(DUST_ACTION) else {
            return;
        };
        let action_time = effects.at(action).total_time_or_never();
        let dust = Explod {
            sprite_priority: DUST_SPRITE_PRIORITY,
            remove_time: lifetime_of_action(action_time),
            ..Explod::of_the_fight(ExplodAnimations::Fight, action, position, facing, self.effects_scale())
        };
        self.add_explod(dust);
    }

    /// The dust the fight raises by itself under players. `starting_x` is where each was when
    /// the tick began, by slot: one made during the tick, past them, began at 0.
    ///
    /// Follows Ikemen-GO: while nothing pauses the fight, dust rises under a player on the floor
    /// that moved along x during the tick, sliding from a hit standing or crouching, or in jump
    /// land, as often as [`OWN_DUST_SPACING`] lets it. Then each player a pause doesn't hold
    /// counts one more tick towards its next cloud.
    pub(crate) fn raise_own_dust(&mut self, starting_x: &[f64]) {
        let nothing_pauses = self.pauses.in_force.is_none();
        for slot in 0..self.players.reach() {
            if !self.players[slot].in_use {
                continue;
            }
            let started_at = starting_x.get(slot).copied().unwrap_or(0.0);
            if nothing_pauses && self.raises_own_dust(slot, started_at) && self.dust_is_due(slot, OWN_DUST_SPACING) {
                let player = &self.players[slot];
                self.raise_dust(player.position, player.facing);
            }
            let player = &mut self.players[slot];
            if self.pauses.lets_run(&player.move_times) {
                player.ticks_since_dust = player.ticks_since_dust.saturating_add(1);
            }
        }
    }

    /// Whether dust rises under `slot` by itself on this tick, which it began at `started_at`
    /// along x.
    fn raises_own_dust(&self, slot: usize, started_at: f64) -> bool {
        let player = &self.players[slot];
        let on_the_ground = matches!(player.state_type(), StateType::Standing | StateType::Crouching);
        let sliding = player.move_type() == MoveType::BeingHit && on_the_ground;
        let landing = player.state_number() == LANDING_STATE;
        let moved = (player.position.x - started_at).abs() / self.running_scale(slot);
        (sliding || landing) && player.position.y == 0.0 && moved >= LEAST_MOVE_FOR_DUST
    }

    /// Whether `slot` has run `spacing` ticks since its last cloud; if it has, it starts counting
    /// again.
    fn dust_is_due(&mut self, slot: usize, spacing: i32) -> bool {
        let player = &mut self.players[slot];
        if player.ticks_since_dust < spacing {
            return false;
        }
        player.ticks_since_dust = 0;
        true
    }
}

impl FightTick<'_> {
    /// `MakeDust`: a cloud at `pos` from the player, and another at once at `pos2` when it is
    /// written, both turned the way the player faces, when its `spacing` lets it.
    pub(crate) fn make_dust(&mut self, slot: usize, states: &CharacterStates, parameters: &DustParameters) {
        let spacing = parameters
            .spacing
            .map_or(DEFAULT_SPACING, |spacing| self.evaluate_int(slot, states, spacing))
            .max(LEAST_SPACING);
        if !self.world.dust_is_due(slot, spacing) {
            return;
        }
        let facing = self.world.players[slot].facing;
        let position = self.dust_position(slot, states, parameters.position);
        self.world.raise_dust(position, facing);
        // As the documentation says, `pos2` raises its cloud on the same tick as `pos`: the
        // spacing it waited on is the same.
        if parameters.second_position.iter().any(Option::is_some) {
            let position = self.dust_position(slot, states, parameters.second_position);
            self.world.raise_dust(position, facing);
        }
    }

    /// Where a cloud goes from `slot`, forward of where it faces. Follows Ikemen-GO, which reads
    /// fractions for `pos` and `pos2` both; the documentation gives `pos` as whole numbers.
    fn dust_position(&mut self, slot: usize, states: &CharacterStates, pair: [Option<ExpressionId>; 2]) -> GameVector {
        let [x, y] = pair.map(|value| value.map_or(0.0, |value| self.evaluate_float(slot, states, value)));
        let scale = self.world.running_scale(slot);
        let player = &self.world.players[slot];
        player.position + GameVector::new(x * scale * player.facing.sign() as f64, y * scale)
    }
}
