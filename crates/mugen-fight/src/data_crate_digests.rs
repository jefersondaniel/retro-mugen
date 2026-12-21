//! [`StateDigest`] for the types of other crates that a fight's state holds. Those whose fields
//! are all public are taken apart here; the others hand their values over through their own
//! `fold`, which takes them apart where they are made.

use mugen_animations::AnimationState;
use mugen_backgrounds::BackgroundState;
use mugen_commands::PlayerCommands;
use mugen_elements::ElementState;
use mugen_expressions::HitAttributes;
use mugen_geometry::{GameVector, Vec2};
use mugen_input::{ButtonSet, PlayerButton, PlayerInput};
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_sprites::{Blending, PaletteId};
use mugen_stages::{Camera, CameraRules};
use mugen_states::{
    AffectedTeam, Assertions, ExplodSpace, HelperType, HitAnimationType, HitFlags, HitType, Physics, PriorityClass,
};

use crate::state_digest::{digest_fields, digest_variants, StateDigest, StateHasher};

/// [`StateDigest`] for a type that hands every value it holds to a `fold` as 64-bit words.
macro_rules! digest_by_fold {
    ($($type:ty),+ $(,)?) => {
        $(
            impl StateDigest for $type {
                fn digest_into(&self, hasher: &mut StateHasher) {
                    self.fold(|word| hasher.write_word(word));
                }
            }
        )+
    };
}

digest_by_fold!(
    Random,
    AnimationState,
    ElementState,
    PlayerCommands,
    BackgroundState,
    Camera,
    CameraRules
);

impl StateDigest for Vec2 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        let Self { x, y } = self;
        hasher.write_f32(*x);
        hasher.write_f32(*y);
    }
}

digest_fields!(GameVector { x, y });

impl StateDigest for ButtonSet {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(self.bits()));
    }
}

impl StateDigest for Assertions {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(self.bits()));
    }
}

digest_fields!(PlayerInput {
    held,
    pressed,
    released
});
digest_fields!(HitAttributes { states, kinds });
digest_fields!(HitFlags {
    standing,
    crouching,
    air,
    falling,
    lying_down,
    projectiles,
    only_not_being_hit,
    only_being_hit,
});
digest_fields!(SoundId { group, number });
digest_fields!(PaletteId { group, item });

/// Which blending, then its weights.
impl StateDigest for Blending {
    fn digest_into(&self, hasher: &mut StateHasher) {
        match self {
            Self::None => hasher.write_word(0),
            Self::Add {
                source_weight,
                destination_weight,
            } => {
                hasher.write_word(1);
                source_weight.digest_into(hasher);
                destination_weight.digest_into(hasher);
            }
            Self::Subtract => hasher.write_word(2),
        }
    }
}

digest_variants!(PlayerButton {
    Up => 0,
    Down => 1,
    Left => 2,
    Right => 3,
    A => 4,
    B => 5,
    C => 6,
    X => 7,
    Y => 8,
    Z => 9,
    Start => 10,
});
digest_variants!(ExplodSpace {
    Stage => 0,
    Screen => 1,
});
digest_variants!(Physics {
    Standing => 0,
    Crouching => 1,
    Air => 2,
    None => 3,
});
digest_variants!(HelperType {
    Normal => 0,
    Player => 1,
});
digest_variants!(AffectedTeam {
    Enemy => 0,
    Friend => 1,
    Both => 2,
});
digest_variants!(HitAnimationType {
    Light => 0,
    Medium => 1,
    Hard => 2,
    Back => 3,
    Up => 4,
    DiagonalUp => 5,
});
digest_variants!(PriorityClass {
    Hit => 0,
    Miss => 1,
    Dodge => 2,
});
digest_variants!(HitType {
    None => 0,
    High => 1,
    Low => 2,
    Trip => 3,
});
