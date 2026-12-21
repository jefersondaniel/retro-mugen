//! [`GameAnimation`]: what `GameMakeAnim` shows where it says, one of the fight's actions played
//! once by itself.

use mugen_animations::{AnimationFile, AnimationState};
use mugen_geometry::{GameVector, Vec2};
use mugen_stages::{CameraView, PlayerSpace};

use mugen_expressions::ExpressionId;
use mugen_states::{CharacterStates, GameAnimationParameters};

use crate::explod::{drawn_position, random_offset, PlayerInSlot, EVERY_EXPLOD};
use crate::fight_tick::{FightTick, FightWorld};
use crate::player::character_draw_offset;
use crate::player_look::facing_turn;
use crate::{Facing, FightData, PlayerSlots, SpriteLook, SpritePlacement};

/// `value` when it isn't written: the fight's action 0. A number the fight's effects haven't,
/// a negative one among them, shows nothing. Follows Ikemen-GO and the docs.
pub(crate) const DEFAULT_GAME_ANIMATION_ACTION: i32 = 0;

/// The `ID` that what `GameMakeAnim` shows has among its player's explods. Follows Ikemen-GO.
const GAME_ANIMATION_ID: i32 = 0;

/// An action of the fight's own, shown where a `GameMakeAnim` said for as long as it plays.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GameAnimation {
    /// Whose `GameMakeAnim` it is.
    pub owner: PlayerInSlot,
    /// Its action's number.
    pub action: i32,
    /// Where its action shows, in game units.
    pub position: GameVector,
    pub facing: Facing,
    pub animation: AnimationState,
    /// Where its action is in the fight's effects, found as it is made; `None` shows nothing,
    /// though [`game_make_anim`](FightTick::game_make_anim) makes none whose action isn't found.
    pub animation_index: Option<usize>,
    /// Game units per unit of the fight's effects.
    pub scale: f64,
    /// Whether it shows under the players, over their shadows; else over everything but the
    /// fight screen.
    pub under: bool,
}

impl GameAnimation {
    /// Whether it is one of the explods of the player in `slot` with `id`, for `NumExplod` and
    /// `RemoveExplod`. Follows Ikemen-GO, where it is one of its player's explods.
    pub(crate) fn is_of(&self, players: &PlayerSlots, slot: usize, id: i32) -> bool {
        self.owner.in_fight(players) == Some(slot) && [EVERY_EXPLOD, GAME_ANIMATION_ID].contains(&id)
    }

    /// The actions it plays from: the fight's own effects.
    pub fn animations<'a>(&self, data: &FightData<'a>) -> &'a AnimationFile {
        &data.fight_screen.effects
    }

    /// What it shows, placed on the output as `view` sees it, zoomed with it, in `animations`,
    /// which [`animations`](Self::animations) gives. `None` while its action isn't found.
    pub fn look(&self, animations: &AnimationFile, view: &CameraView, space: &PlayerSpace) -> Option<SpriteLook> {
        let frame = self.animation.frame(animations.at(self.animation_index?));
        Some(SpriteLook {
            sprite: frame.sprite,
            placement: SpritePlacement::of_frame(
                &frame,
                space.to_output(self.position, view),
                Vec2::splat(self.scale as f32 * view.scale),
                facing_turn(self.facing),
            ),
        })
    }
}

impl FightWorld<'_> {
    /// Shows `animation` after the others, if `ExplodMax` has room for one more: what
    /// `GameMakeAnim` shows is an explod there. With no room, nothing is shown. Follows
    /// Ikemen-GO.
    fn add_game_animation(&mut self, animation: GameAnimation) {
        if self.has_room_for_an_explod() {
            self.game_animations.push(animation);
        }
    }

    /// Where `GameMakeAnim`'s `pos` counts from for the player in `slot`: its axis moved by what
    /// `Offset` says, but not by its `draw.offset`. That is where it is drawn, less the
    /// `draw.offset` that [`apply_draw_offset`](Self::apply_draw_offset) adds once its states
    /// have run, mirrored by its facing and in the units of the state it runs. Follows Ikemen-GO.
    fn game_animation_origin(&self, slot: usize) -> GameVector {
        let player = &self.players[slot];
        if !player.draw_offset_has_size {
            return drawn_position(player);
        }
        let state_owner = &self.data.characters[player.state_owner];
        let size_draw_offset = character_draw_offset(
            self.character_of(slot),
            player.facing,
            state_owner.local_scale_in(self.data.game_width),
        );
        drawn_position(player) - size_draw_offset
    }

    /// One tick of every action `GameMakeAnim` shows, letting go of those that have ended: one
    /// that has played its action through, and one with no action to play.
    /// One whose action never ends shows for ever. A `Pause` or a `SuperPause` holds them all,
    /// as it holds an explod with no `pausemovetime` or `supermovetime`. Follows Ikemen-GO.
    pub(crate) fn step_game_animations(&mut self) {
        let held = self.pauses.in_force.is_some();
        let effects = &self.data.fight_screen.effects;
        self.game_animations.retain_mut(|shown| {
            let Some(index) = shown.animation_index else {
                return false;
            };
            let animation = effects.at(index);
            if !animation.never_ends() && shown.animation.animation_time(animation) >= 0 {
                return false;
            }
            if !held {
                shown.animation.step(animation);
            }
            true
        });
    }
}

impl FightTick<'_> {
    /// `GameMakeAnim`: one of the fight's actions where `pos` and `random` say.
    ///
    /// Its action is looked up in the fight's effects as it is made, so it can show on the tick
    /// it is made. One whose action the effects haven't is not made at all, and takes no room
    /// of `ExplodMax`. Follows Ikemen-GO, which makes it an explod and drops an explod with no
    /// action as it is made.
    pub(crate) fn game_make_anim(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: GameAnimationParameters,
    ) {
        let int_or = |tick: &mut Self, value: Option<ExpressionId>| {
            value.map_or(0, |value| tick.evaluate_int(slot, states, value))
        };
        let action = parameters.action.map_or(DEFAULT_GAME_ANIMATION_ACTION, |value| {
            self.evaluate_int(slot, states, value)
        });
        let [x, y] = parameters
            .position
            .map(|value| value.map_or(0.0, |value| self.evaluate_float(slot, states, value)));
        let under = int_or(self, parameters.under) != 0;
        // `random` moves it each way by its own amount, as an explod's does: up to half of it. The
        // docs say both ways, from the one number they give it; our own rule for the rest: in the
        // units of `pos`, and forward of where the player faces, as `pos` is.
        let [random_x, random_y] = match parameters.random {
            Some(range) => {
                let range = self.evaluate_float(slot, states, range);
                [
                    random_offset(self.world.random, range),
                    random_offset(self.world.random, range),
                ]
            }
            None => [0.0, 0.0],
        };
        let facing = self.world.players[slot].facing;
        // `pos` counts from the player's axis moved by `Offset`, without its `draw.offset`, `x`
        // forward of where it faces, in its units. Follows Ikemen-GO.
        let units = self.world.running_scale(slot);
        let position = self.world.game_animation_origin(slot)
            + GameVector::new(
                (x + random_x) * units * f64::from(facing.sign()),
                (y + random_y) * units,
            );
        let scale = self.world.effects_scale();
        let Some(animation_index) = self.world.data.fight_screen.effects.index_of(action) else {
            return;
        };
        let owner = PlayerInSlot::of(self.world.players, slot);
        self.world.add_game_animation(GameAnimation {
            owner,
            action,
            position,
            facing,
            animation: Default::default(),
            animation_index: Some(animation_index),
            scale,
            under,
        });
    }
}

crate::digest_fields!(GameAnimation {
    owner,
    action,
    position,
    facing,
    animation,
    animation_index,
    scale,
    under,
});
