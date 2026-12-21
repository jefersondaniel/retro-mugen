//! [`PlayerSize`]: the `size` constants a player goes by, which a helper can change from its
//! parent's.

use mugen_characters::CharacterData;
use mugen_expressions::ConstKey;
use mugen_geometry::Vec2;

/// The first and last of the `Const` keys a player's size answers, which lie together.
const FIRST_SIZE_KEY: ConstKey = ConstKey::named("size.xscale");
const LAST_SIZE_KEY: ConstKey = ConstKey::named("size.shadowoffset");
const X_SCALE: ConstKey = ConstKey::named("size.xscale");
const Y_SCALE: ConstKey = ConstKey::named("size.yscale");
const GROUND_BACK: ConstKey = ConstKey::named("size.ground.back");
const GROUND_FRONT: ConstKey = ConstKey::named("size.ground.front");
const AIR_BACK: ConstKey = ConstKey::named("size.air.back");
const AIR_FRONT: ConstKey = ConstKey::named("size.air.front");
const HEIGHT: ConstKey = ConstKey::named("size.height");
const PROJECTILES_SCALED: ConstKey = ConstKey::named("size.proj.doscale");
const HEAD_X: ConstKey = ConstKey::named("size.head.pos.x");
const HEAD_Y: ConstKey = ConstKey::named("size.head.pos.y");
const MID_X: ConstKey = ConstKey::named("size.mid.pos.x");
const MID_Y: ConstKey = ConstKey::named("size.mid.pos.y");
const SHADOW_OFFSET: ConstKey = ConstKey::named("size.shadowoffset");

/// What a character's `[Size]` says of a player's body, in the character's own units: its
/// character's, or for a helper its parent's with what its `size.*` replaced.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlayerSize {
    /// `xscale` and `yscale`.
    pub scale: Vec2,
    pub ground_back: i32,
    pub ground_front: i32,
    pub air_back: i32,
    pub air_front: i32,
    pub height: i32,
    /// `proj.doscale`: whether its projectiles take its scale.
    pub projectiles_scaled: bool,
    pub head_position: Vec2,
    pub mid_position: Vec2,
    /// `shadowoffset`.
    pub shadow_offset: f32,
}

impl Default for PlayerSize {
    fn default() -> Self {
        Self {
            scale: Vec2::ONE,
            ground_back: 0,
            ground_front: 0,
            air_back: 0,
            air_front: 0,
            height: 0,
            projectiles_scaled: false,
            head_position: Vec2::ZERO,
            mid_position: Vec2::ZERO,
            shadow_offset: 0.0,
        }
    }
}

impl PlayerSize {
    /// What `character` says.
    pub fn of(character: &CharacterData) -> Self {
        let constants = &character.constants;
        Self {
            scale: character.size.scale,
            ground_back: constants.ground_back,
            ground_front: constants.ground_front,
            air_back: constants.air_back,
            air_front: constants.air_front,
            height: constants.height,
            projectiles_scaled: constants.projectiles_scaled,
            head_position: constants.head_position,
            mid_position: constants.mid_position,
            shadow_offset: character.size.shadow_offset,
        }
    }

    /// What `Const(key)` answers from it, before units, for the keys a helper can replace:
    /// what the player goes by, not what its character's file says. `None` for any other key.
    #[inline]
    pub fn constant(&self, key: ConstKey) -> Option<f32> {
        if !(FIRST_SIZE_KEY.0..=LAST_SIZE_KEY.0).contains(&key.0) {
            return None;
        }
        Some(match key {
            X_SCALE => self.scale.x,
            Y_SCALE => self.scale.y,
            GROUND_BACK => self.ground_back as f32,
            GROUND_FRONT => self.ground_front as f32,
            AIR_BACK => self.air_back as f32,
            AIR_FRONT => self.air_front as f32,
            HEIGHT => self.height as f32,
            PROJECTILES_SCALED => self.projectiles_scaled as i32 as f32,
            HEAD_X => self.head_position.x,
            HEAD_Y => self.head_position.y,
            MID_X => self.mid_position.x,
            MID_Y => self.mid_position.y,
            // A whole number in the file, as `Const` reads it.
            SHADOW_OFFSET => self.shadow_offset.trunc(),
            // `attack.dist` and `proj.attack.dist`, which lie between, aren't the size's.
            _ => return None,
        })
    }

    /// How far its body reaches behind and in front, on the ground or in the air.
    pub fn body(&self, in_air: bool) -> BodyWidth {
        if in_air {
            BodyWidth {
                back: self.air_back,
                front: self.air_front,
            }
        } else {
            BodyWidth {
                back: self.ground_back,
                front: self.ground_front,
            }
        }
    }
}

/// How far a body reaches from its axis, behind and in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BodyWidth {
    pub back: i32,
    pub front: i32,
}

crate::digest_fields!(PlayerSize {
    scale,
    ground_back,
    ground_front,
    air_back,
    air_front,
    height,
    projectiles_scaled,
    head_position,
    mid_position,
    shadow_offset,
});
