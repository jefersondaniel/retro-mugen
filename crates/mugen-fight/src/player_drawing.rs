//! [`PlayerDrawing`]: what `Trans` and the `Angle` controllers change in how a player is drawn.

use mugen_expressions::ExpressionId;
use mugen_geometry::Vec2;
use mugen_sprites::Blending;
use mugen_states::{AngleDrawParameters, CharacterStates, TransParameters, Transparency};

use crate::fight_tick::FightTick;

/// A blend's weights are out of this.
const FULL_WEIGHT: i32 = 256;

/// How a player is drawn, past what its action says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlayerDrawing {
    /// The angle `AngleSet`, `AngleAdd` and `AngleMul` keep, in degrees.
    pub angle: f32,
    /// Whether `AngleDraw` turns it this tick.
    pub turned: bool,
    /// What `AngleDraw` scales it by this tick.
    pub scale: Vec2,
    /// What `Trans` blends it with this tick, in place of its action's.
    pub blending: Option<Blending>,
}

impl Default for PlayerDrawing {
    fn default() -> Self {
        Self {
            angle: 0.0,
            turned: false,
            scale: Vec2::ONE,
            blending: None,
        }
    }
}

impl PlayerDrawing {
    /// A tick starts drawn as its action says, at the angle kept.
    pub(crate) fn begin_tick(&mut self) {
        *self = Self {
            angle: self.angle,
            ..Self::default()
        };
    }
}

impl FightTick<'_> {
    fn drawing_float_or(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        value: Option<ExpressionId>,
        default: f64,
    ) -> f64 {
        value.map_or(default, |value| self.evaluate_float(slot, states, value))
    }

    /// `Trans`: blends the player as it says for this tick. `default` leaves the action's.
    pub(crate) fn trans(&mut self, slot: usize, states: &CharacterStates, parameters: TransParameters) {
        let weight = |tick: &mut Self, value: Option<ExpressionId>| {
            value.map(|value| tick.evaluate_int(slot, states, value).clamp(0, FULL_WEIGHT) as u16)
        };
        // `alpha` gives its weights to any addition, and what it leaves out is the mode's own.
        let (source, destination) = (weight(self, parameters.alpha[0]), weight(self, parameters.alpha[1]));
        let blending = match parameters.transparency.unwrap_or(Transparency::Default) {
            Transparency::Default => None,
            Transparency::None => Some(Blending::None),
            Transparency::Add => Some(Blending::ADD.with_weights(source, destination)),
            Transparency::AddHalf => Some(Blending::ADD_HALF_DESTINATION.with_weights(source, destination)),
            Transparency::AddAlpha => Some(Blending::ADD_ALPHA.with_weights(source, destination)),
            Transparency::Subtract => Some(Blending::Subtract),
        };
        self.world.players[slot].drawing.blending = blending;
    }

    /// `AngleDraw`: turns, and scales, the player's drawing for this tick.
    pub(crate) fn angle_draw(&mut self, slot: usize, states: &CharacterStates, parameters: AngleDrawParameters) {
        let angle = parameters.value.map(|value| self.evaluate_float(slot, states, value));
        let x = self.drawing_float_or(slot, states, parameters.scale[0], 1.0) as f32;
        let y = self.drawing_float_or(slot, states, parameters.scale[1], 1.0) as f32;
        let drawing = &mut self.world.players[slot].drawing;
        if let Some(angle) = angle {
            drawing.angle = angle as f32;
        }
        drawing.turned = true;
        // Each one multiplies what the tick's drawing has, which starts at 1, with no limit.
        // Follows Ikemen-GO.
        drawing.scale *= Vec2::new(x, y);
    }

    /// `AngleSet`, `AngleAdd` and `AngleMul`: the angle kept, by `change`.
    pub(crate) fn change_angle(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        value: Option<ExpressionId>,
        change: fn(f32, f32) -> f32,
    ) {
        let value = self.drawing_float_or(slot, states, value, 0.0) as f32;
        let drawing = &mut self.world.players[slot].drawing;
        drawing.angle = change(drawing.angle, value);
    }
}

crate::digest_fields!(PlayerDrawing {
    angle,
    turned,
    scale,
    blending
});
