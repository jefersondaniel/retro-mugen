//! [`LargePortraitPlace`]: where a character's large portraits show, and [`LargePortraitPlaces`],
//! some of those places.
//!
//! The motif places, scales, mirrors and cuts each on its own, so each can show another part of
//! the character's sprite.

/// How many players have a large portrait on each screen.
const PLAYERS: usize = 2;

/// A place that shows a character's large portrait.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LargePortraitPlace {
    /// The select screen's, of this player.
    Face(usize),
    /// The versus screen's, of this side.
    Versus(usize),
}

impl LargePortraitPlace {
    pub const COUNT: usize = 2 * PLAYERS;

    /// Each of them, in the order of [`Self::index`]: the select screen's first, as they show
    /// first.
    pub const ALL: [Self; Self::COUNT] = [Self::Face(0), Self::Face(1), Self::Versus(0), Self::Versus(1)];

    /// Its place in [`Self::ALL`].
    pub fn index(self) -> usize {
        match self {
            Self::Face(player) => player,
            Self::Versus(side) => PLAYERS + side,
        }
    }
}

/// Some of the places that show large portraits.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct LargePortraitPlaces([bool; LargePortraitPlace::COUNT]);

impl LargePortraitPlaces {
    pub const NONE: Self = Self([false; LargePortraitPlace::COUNT]);

    pub fn contains(self, place: LargePortraitPlace) -> bool {
        self.0[place.index()]
    }

    pub fn is_empty(self) -> bool {
        self == Self::NONE
    }

    pub fn iter(self) -> impl Iterator<Item = LargePortraitPlace> {
        LargePortraitPlace::ALL
            .into_iter()
            .filter(move |&place| self.contains(place))
    }
}

impl FromIterator<LargePortraitPlace> for LargePortraitPlaces {
    fn from_iter<T: IntoIterator<Item = LargePortraitPlace>>(places: T) -> Self {
        let mut some = Self::NONE;
        for place in places {
            some.0[place.index()] = true;
        }
        some
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_places_are_those_they_were_made_of() {
        for (index, place) in LargePortraitPlace::ALL.into_iter().enumerate() {
            assert_eq!(place.index(), index);
        }
        let places = LargePortraitPlaces::from_iter([LargePortraitPlace::Versus(1), LargePortraitPlace::Face(0)]);
        assert!(places.contains(LargePortraitPlace::Face(0)) && !places.contains(LargePortraitPlace::Face(1)));
        assert!(places
            .iter()
            .eq([LargePortraitPlace::Face(0), LargePortraitPlace::Versus(1)]));
        assert!(LargePortraitPlaces::NONE.is_empty() && !places.is_empty());
    }
}
