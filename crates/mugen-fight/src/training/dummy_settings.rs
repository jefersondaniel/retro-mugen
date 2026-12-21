//! [`DummySettings`]: how training's dummy is played, as its menu sets it.

use mugen_input::PlayerButton;

use crate::{HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL};

/// Who plays the dummy: the menu's first row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DummyControl {
    /// A short script of its own, by the menu's choices.
    Cooperative,
    /// The computer, as it plays an opponent, at the menu's AI level. The menu calls it AI.
    Computer,
    /// The other person, with their own keys.
    Manual,
}

impl DummyControl {
    /// In the menu's order.
    pub const ALL: [DummyControl; 3] = [DummyControl::Cooperative, DummyControl::Computer, DummyControl::Manual];

    /// What the menu shows.
    pub fn name(self) -> &'static str {
        match self {
            DummyControl::Cooperative => "Cooperative",
            DummyControl::Computer => "AI",
            DummyControl::Manual => "Manual",
        }
    }
}

/// Whether the cooperative dummy guards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuardMode {
    None,
    /// It guards on its own: its cooperative script holds back as an attack comes, while it
    /// can guard.
    Auto,
}

impl GuardMode {
    pub const ALL: [GuardMode; 2] = [GuardMode::None, GuardMode::Auto];

    pub fn name(self) -> &'static str {
        match self {
            GuardMode::None => "None",
            GuardMode::Auto => "Auto",
        }
    }
}

/// How the cooperative dummy stands: the menu's "Dummy mode".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DummyStance {
    Stand,
    Crouch,
    /// It jumps again each time it lands.
    Jump,
    /// It jumps, and jumps again in the air as long as it can: the menu's "W Jump".
    AirJump,
}

impl DummyStance {
    pub const ALL: [DummyStance; 4] = [
        DummyStance::Stand,
        DummyStance::Crouch,
        DummyStance::Jump,
        DummyStance::AirJump,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DummyStance::Stand => "Stand",
            DummyStance::Crouch => "Crouch",
            DummyStance::Jump => "Jump",
            DummyStance::AirJump => "W Jump",
        }
    }
}

/// How far the cooperative dummy keeps from its opponent, walking. Distances are along x, from
/// the front of its body to its opponent's, as `P2BodyDist X` measures them, in the units of a
/// game 320 wide, so wider games scale them. It walks back no nearer than 10 units to the screen's
/// edge behind it. Follows Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DummyDistance {
    /// It doesn't walk.
    Any,
    /// It walks forward while its front is more than 10 units from its opponent's, or back when
    /// its opponent is behind it by more than its own width and 10 units.
    Close,
    /// It walks forward while more than 130 units from its opponent, or back while less than 80.
    Medium,
    /// It walks back while less than 260 units from its opponent.
    Far,
}

impl DummyDistance {
    pub const ALL: [DummyDistance; 4] = [
        DummyDistance::Any,
        DummyDistance::Close,
        DummyDistance::Medium,
        DummyDistance::Far,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DummyDistance::Any => "Any",
            DummyDistance::Close => "Close",
            DummyDistance::Medium => "Medium",
            DummyDistance::Far => "Far",
        }
    }
}

/// The button the cooperative dummy mashes, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonJam {
    None,
    Button(PlayerButton),
}

impl ButtonJam {
    pub const ALL: [ButtonJam; 8] = [
        ButtonJam::None,
        ButtonJam::Button(PlayerButton::A),
        ButtonJam::Button(PlayerButton::B),
        ButtonJam::Button(PlayerButton::C),
        ButtonJam::Button(PlayerButton::X),
        ButtonJam::Button(PlayerButton::Y),
        ButtonJam::Button(PlayerButton::Z),
        ButtonJam::Button(PlayerButton::Start),
    ];

    pub fn name(self) -> &'static str {
        match self {
            ButtonJam::None => "None",
            ButtonJam::Button(PlayerButton::A) => "A",
            ButtonJam::Button(PlayerButton::B) => "B",
            ButtonJam::Button(PlayerButton::C) => "C",
            ButtonJam::Button(PlayerButton::X) => "X",
            ButtonJam::Button(PlayerButton::Y) => "Y",
            ButtonJam::Button(PlayerButton::Z) => "Z",
            ButtonJam::Button(PlayerButton::Start) => "Start",
            ButtonJam::Button(_) => "",
        }
    }
}

/// How the dummy is played.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DummySettings {
    pub control: DummyControl,
    pub guard: GuardMode,
    pub stance: DummyStance,
    pub distance: DummyDistance,
    pub jam: ButtonJam,
    /// The level the computer plays it at, from 1 to 8.
    pub ai_level: i32,
}

impl DummySettings {
    /// As a fight starts: the menu's first choices, its cooperative script among them, and the
    /// computer at `ai_level`. Follows Ikemen-GO.
    pub fn at_start(ai_level: i32) -> Self {
        Self {
            control: DummyControl::Cooperative,
            guard: GuardMode::None,
            stance: DummyStance::Stand,
            distance: DummyDistance::Any,
            jam: ButtonJam::None,
            ai_level: ai_level.clamp(LOWEST_AI_LEVEL, HIGHEST_AI_LEVEL),
        }
    }

    /// The level the computer plays the dummy at when its menu says it does, which is what
    /// `AILevel` answers where it says who plays: [`PERSON_AI_LEVEL`](crate::PERSON_AI_LEVEL)
    /// when a person plays it, or its cooperative script.
    pub fn computer_level(&self) -> i32 {
        match self.control {
            DummyControl::Computer => self.ai_level,
            DummyControl::Manual | DummyControl::Cooperative => crate::PERSON_AI_LEVEL,
        }
    }
}

crate::digest_variants!(DummyControl {
    Cooperative => 0,
    Computer => 1,
    Manual => 2,
});
crate::digest_variants!(GuardMode {
    None => 0,
    Auto => 1,
});
crate::digest_variants!(DummyStance {
    Stand => 0,
    Crouch => 1,
    Jump => 2,
    AirJump => 3,
});
crate::digest_variants!(DummyDistance {
    Any => 0,
    Close => 1,
    Medium => 2,
    Far => 3,
});

/// Whether a button is jammed, then which.
impl crate::StateDigest for ButtonJam {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        match self {
            Self::None => hasher.write_word(0),
            Self::Button(button) => {
                hasher.write_word(1);
                crate::StateDigest::digest_into(button, hasher);
            }
        }
    }
}

crate::digest_fields!(DummySettings {
    control,
    guard,
    stance,
    distance,
    jam,
    ai_level,
});
