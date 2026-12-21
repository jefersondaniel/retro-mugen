//! [`HitAttributes`]: the state types and kinds of an attack, as `attr` and its like write them.

use crate::StateType;

/// How many characters of a kind are read: a level and a kind, `NA`.
const KIND_LENGTH: usize = 2;

/// The state types an attack is made in and the kinds it is, as bits, one per letter and
/// pair: what a `HitDef`'s `attr` says, and what `HitDefAttr`, `HitBy`, `NotHitBy`,
/// `HitOverride` and `ReversalDef` name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitAttributes {
    pub states: u8,
    pub kinds: u16,
}

impl HitAttributes {
    pub const STANDING: u8 = 1;
    pub const CROUCHING: u8 = 1 << 1;
    pub const AIR: u8 = 1 << 2;
    const EVERY_STATE: u8 = Self::STANDING | Self::CROUCHING | Self::AIR;
    /// Three levels (normal, special, hyper) of three kinds (attack, throw, projectile).
    const EVERY_KIND: u16 = 0b111_111_111;

    /// What nothing is protected from: every state and every kind.
    pub const ALL: Self = Self {
        states: Self::EVERY_STATE,
        kinds: Self::EVERY_KIND,
    };

    /// What matches nothing.
    pub const NONE: Self = Self { states: 0, kinds: 0 };

    /// The bits of `NA`, `ST` and their like, in lower case: three levels of three kinds, or a
    /// whole level or a whole kind with `N`, `S`, `H` or `AA`, `AT`, `AP`. `A` alone is the whole
    /// hyper level, as `H` is: follows Ikemen-GO, which reads it so in an `attr` and in
    /// `HitDefAttr` alike.
    pub fn kinds_named(name: &str) -> Option<u16> {
        const LEVEL_WIDTH: u16 = 3;
        const WHOLE_LEVEL: u16 = 0b111;
        const WHOLE_KIND: u16 = 0b001_001_001;
        const HYPER_LEVEL: u16 = 2;
        let bytes = name.as_bytes();
        let level = match bytes.first()? {
            b'n' => Some(0),
            b's' => Some(1),
            b'h' => Some(HYPER_LEVEL),
            b'a' => None,
            _ => return None,
        };
        let kind = match bytes.get(1) {
            Some(b'a') => Some(0),
            Some(b't') => Some(1),
            Some(b'p') => Some(2),
            None => None,
            _ => return None,
        };
        if bytes.len() > 2 {
            return None;
        }
        match (level, kind) {
            (Some(level), Some(kind)) => Some(1 << (level * LEVEL_WIDTH + kind)),
            (Some(level), None) => Some(WHOLE_LEVEL << (level * LEVEL_WIDTH)),
            (None, Some(kind)) => Some(WHOLE_KIND << kind),
            (None, None) => Some(WHOLE_LEVEL << (HYPER_LEVEL * LEVEL_WIDTH)),
        }
    }

    /// The bit of a state type's letter. Lying down has none: no attack is made lying down.
    pub fn state_of(state_type: StateType) -> u8 {
        match state_type {
            StateType::Standing => Self::STANDING,
            StateType::Crouching => Self::CROUCHING,
            StateType::Air => Self::AIR,
            StateType::LyingDown => 0,
        }
    }

    /// Reads a value written `SCA, NA, SP`: state letters, then kinds after commas. An empty
    /// value matches nothing. `None` when a letter among the state letters isn't S, C or A,
    /// which is an error. Follows Ikemen-GO, which reads it leniently in state files:
    ///
    /// - Among the state letters, a character that isn't a letter (`S C`, `S+C`) ends the whole
    ///   reading: the letters before it are kept, and no kind is read.
    /// - A kind is read from its first two characters, so `NAX` is `NA`, and one written longer
    ///   than two ends the list after it.
    /// - A kind it doesn't know, an empty one included (`S, , NA`), ends the list: the kinds
    ///   before it are kept.
    pub fn from_text(written: &str) -> Option<Self> {
        let mut parts = written.split(',').map(str::trim);
        let mut attributes = Self::NONE;
        for letter in parts.next().unwrap_or_default().bytes() {
            attributes.states |= match letter.to_ascii_lowercase() {
                b's' => Self::STANDING,
                b'c' => Self::CROUCHING,
                b'a' => Self::AIR,
                other if other.is_ascii() && !other.is_ascii_alphabetic() => return Some(attributes),
                _ => return None,
            };
        }
        for part in parts {
            let overlong = part.len() > KIND_LENGTH;
            let kind = if part.len() >= KIND_LENGTH {
                part.get(..KIND_LENGTH).map(str::trim)
            } else {
                Some(part)
            };
            let Some(kinds) = kind.and_then(|kind| Self::kinds_named(&kind.to_ascii_lowercase())) else {
                break;
            };
            attributes.kinds |= kinds;
            if overlong {
                break;
            }
        }
        Some(attributes)
    }

    /// Whether they have a state type and a kind in common, which is how an attack's `attr`
    /// is matched against what names attacks.
    pub fn shares_with(self, other: Self) -> bool {
        self.states & other.states != 0 && self.kinds & other.kinds != 0
    }

    /// What isn't in it: how `NotHitBy` turns into what can hit.
    pub fn complement(self) -> Self {
        Self {
            states: !self.states & Self::EVERY_STATE,
            kinds: !self.kinds & Self::EVERY_KIND,
        }
    }

    /// The same kinds, made in `state_type` alone.
    pub fn made_in(self, state_type: StateType) -> Self {
        Self {
            states: Self::state_of(state_type),
            kinds: self.kinds,
        }
    }

    /// Whether any kind is a throw.
    pub fn is_throw(self) -> bool {
        const THROWS: u16 = 0b010_010_010;
        self.kinds & THROWS != 0
    }

    /// Whether any kind is special: `SA`, `ST` or `SP`.
    pub fn is_special(self) -> bool {
        const SPECIALS: u16 = 0b000_111_000;
        self.kinds & SPECIALS != 0
    }

    /// Whether any kind is hyper: `HA`, `HT` or `HP`.
    pub fn is_hyper(self) -> bool {
        const HYPERS: u16 = 0b111_000_000;
        self.kinds & HYPERS != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attributes(written: &str) -> HitAttributes {
        HitAttributes::from_text(written).unwrap_or_else(|| panic!("{written} should read"))
    }

    fn kinds(names: &[&str]) -> u16 {
        names
            .iter()
            .map(|name| HitAttributes::kinds_named(name).unwrap())
            .fold(0, |kinds, kind| kinds | kind)
    }

    #[test]
    fn tells_the_level_of_its_kinds() {
        let special_throw = attributes("S, ST");
        assert!(special_throw.is_special() && special_throw.is_throw() && !special_throw.is_hyper());
        let hyper = attributes("A, HP");
        assert!(hyper.is_hyper() && !hyper.is_special() && !hyper.is_throw());
        assert!(!attributes("S, NA").is_special());
    }

    #[test]
    fn reads_states_then_kinds() {
        let read = attributes("SC, NA, SP");
        assert_eq!(read.states, HitAttributes::STANDING | HitAttributes::CROUCHING);
        assert_eq!(
            read.kinds,
            HitAttributes::kinds_named("na").unwrap() | HitAttributes::kinds_named("sp").unwrap()
        );
    }

    #[test]
    fn an_attack_matches_what_shares_a_state_and_a_kind() {
        let kick = attributes("S, NA");
        assert!(kick.shares_with(attributes("SA, AA, AP")));
        assert!(!kick.shares_with(attributes("C, AA")));
        assert!(!kick.shares_with(attributes("S, AT")));
    }

    #[test]
    fn not_hit_by_a_throw_leaves_every_other_kind() {
        // KFM's getting up: `NotHitBy value = , NT, ST, HT`.
        let protected = attributes(", NT, ST, HT").complement();
        assert!(!attributes("S, NT").shares_with(protected));
        assert!(attributes("S, NA").shares_with(protected));
    }

    #[test]
    fn an_empty_value_matches_nothing() {
        assert!(!attributes("").shares_with(HitAttributes::ALL));
    }

    #[test]
    fn throws_are_any_level_of_t() {
        assert!(attributes("S, NT").is_throw());
        assert!(!attributes("S, NA, HP").is_throw());
    }

    #[test]
    fn something_other_than_a_letter_among_the_states_ends_the_reading() {
        let read = attributes("S C, NA");
        assert_eq!((read.states, read.kinds), (HitAttributes::STANDING, 0));
        let read = attributes("S+A, NA");
        assert_eq!((read.states, read.kinds), (HitAttributes::STANDING, 0));
    }

    #[test]
    fn a_letter_that_is_no_state_refuses_the_value() {
        assert_eq!(HitAttributes::from_text("SX, NA"), None);
        assert_eq!(HitAttributes::from_text("Q"), None);
    }

    #[test]
    fn a_kind_is_read_from_its_first_two_characters_and_a_longer_one_ends_the_list() {
        assert_eq!(attributes("S, NAX").kinds, kinds(&["na"]));
        assert_eq!(attributes("S, NAX, SA").kinds, kinds(&["na"]));
        assert_eq!(attributes("S, N A, SA").kinds, kinds(&["n"]));
    }

    #[test]
    fn a_kind_it_doesnt_know_ends_the_list_and_keeps_what_came_before() {
        assert_eq!(attributes("S, , NA").kinds, 0);
        assert_eq!(attributes("S, ZZ, NA").kinds, 0);
        assert_eq!(attributes("S, NA, ZZ, SA").kinds, kinds(&["na"]));
        assert_eq!(attributes("S, NA, ZZ, SA").states, HitAttributes::STANDING);
    }

    #[test]
    fn a_level_alone_is_its_three_kinds() {
        assert_eq!(attributes("S, N").kinds, kinds(&["na", "nt", "np"]));
        assert_eq!(attributes("S, S").kinds, kinds(&["sa", "st", "sp"]));
        assert_eq!(attributes("S, H").kinds, kinds(&["ha", "ht", "hp"]));
        assert_eq!(attributes("S, A").kinds, kinds(&["ha", "ht", "hp"]));
    }
}
