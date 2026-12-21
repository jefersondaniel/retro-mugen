//! [`Assertion`] and [`Assertions`]: the flags `AssertSpecial` sets for one tick.

/// A flag of `AssertSpecial`, in the order the docs list them, with `noko`, which they leave out
/// and Ikemen-GO reads, before the knockout flags they have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Assertion {
    Intro,
    Invisible,
    RoundNotOver,
    NoBarDisplay,
    NoBackground,
    NoForeground,
    NoStandGuard,
    NoCrouchGuard,
    NoAirGuard,
    NoAutoTurn,
    NoJuggleCheck,
    NoKo,
    NoKoSound,
    NoKoSlow,
    NoShadow,
    GlobalNoShadow,
    NoMusic,
    NoWalk,
    TimerFreeze,
    Unguardable,
}

impl Assertion {
    /// The flag written as `name`, whatever its case.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "intro" => Self::Intro,
            "invisible" => Self::Invisible,
            "roundnotover" => Self::RoundNotOver,
            "nobardisplay" => Self::NoBarDisplay,
            "nobg" => Self::NoBackground,
            "nofg" => Self::NoForeground,
            "nostandguard" => Self::NoStandGuard,
            "nocrouchguard" => Self::NoCrouchGuard,
            "noairguard" => Self::NoAirGuard,
            "noautoturn" => Self::NoAutoTurn,
            "nojugglecheck" => Self::NoJuggleCheck,
            "noko" => Self::NoKo,
            "nokosnd" => Self::NoKoSound,
            "nokoslow" => Self::NoKoSlow,
            "noshadow" => Self::NoShadow,
            "globalnoshadow" => Self::GlobalNoShadow,
            "nomusic" => Self::NoMusic,
            "nowalk" => Self::NoWalk,
            "timerfreeze" => Self::TimerFreeze,
            "unguardable" => Self::Unguardable,
            _ => return None,
        })
    }

    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// A set of [`Assertion`]s, one bit each, so it costs nothing to save or clear.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Assertions {
    bits: u32,
}

impl Assertions {
    pub const NONE: Self = Self { bits: 0 };

    pub fn insert(&mut self, assertion: Assertion) {
        self.bits |= assertion.bit();
    }

    pub fn remove(&mut self, assertion: Assertion) {
        self.bits &= !assertion.bit();
    }

    /// `assertion` in or out of the set, as `asserted` says.
    pub fn set(&mut self, assertion: Assertion, asserted: bool) {
        if asserted {
            self.insert(assertion);
        } else {
            self.remove(assertion);
        }
    }

    /// The set with nothing but `assertion`, if it holds it.
    pub fn only(self, assertion: Assertion) -> Self {
        Self {
            bits: self.bits & assertion.bit(),
        }
    }

    pub fn contains(self, assertion: Assertion) -> bool {
        self.bits & assertion.bit() != 0
    }

    pub fn add(&mut self, others: Self) {
        self.bits |= others.bits;
    }

    /// The set as one number, one bit per [`Assertion`], for a hash of the state it is part of.
    pub const fn bits(self) -> u32 {
        self.bits
    }
}
