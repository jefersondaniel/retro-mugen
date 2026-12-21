//! [`SeatSet`]: which of the [`INPUT_SEATS`] seats a peer holds, one bit each.

use crate::rollback::simulation::INPUT_SEATS;

/// One bit for each seat there is.
const EVERY_SEAT: u8 = (1 << INPUT_SEATS) - 1;

/// A set of seats, numbered from 0 to [`INPUT_SEATS`] − 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SeatSet {
    bits: u8,
}

impl SeatSet {
    pub const EMPTY: SeatSet = SeatSet { bits: 0 };

    /// The set of one seat. Panics when `seat` is not below [`INPUT_SEATS`].
    pub const fn one(seat: usize) -> Self {
        assert!(seat < INPUT_SEATS, "a seat is below INPUT_SEATS");
        SeatSet { bits: 1 << seat }
    }

    /// This set and `seat`. Panics when `seat` is not below [`INPUT_SEATS`].
    pub const fn with(self, seat: usize) -> Self {
        SeatSet {
            bits: self.bits | SeatSet::one(seat).bits,
        }
    }

    /// The seats in either set.
    pub const fn union(self, other: SeatSet) -> SeatSet {
        SeatSet {
            bits: self.bits | other.bits,
        }
    }

    pub const fn contains(self, seat: usize) -> bool {
        seat < INPUT_SEATS && self.bits & (1 << seat) != 0
    }

    pub const fn intersects(self, other: SeatSet) -> bool {
        self.bits & other.bits != 0
    }

    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }

    pub const fn count(self) -> usize {
        self.bits.count_ones() as usize
    }

    /// The seats, lowest first.
    pub fn iter(self) -> impl Iterator<Item = usize> {
        (0..INPUT_SEATS).filter(move |seat| self.contains(*seat))
    }

    /// The set as one byte, one bit per seat, as the wire carries it.
    pub const fn bits(self) -> u8 {
        self.bits
    }

    /// The set [`bits`](Self::bits) gave, or nothing when a bit is no seat's.
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits & !EVERY_SEAT == 0 {
            Some(SeatSet { bits })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_its_seats_lowest_first() {
        let seats = SeatSet::one(3).with(1);
        assert_eq!(seats.iter().collect::<Vec<_>>(), [1, 3]);
        assert_eq!(seats.count(), 2);
        assert!(seats.contains(1) && !seats.contains(0) && !seats.contains(INPUT_SEATS));
    }

    #[test]
    fn reads_only_bits_that_are_seats() {
        assert_eq!(SeatSet::from_bits(0b1010), Some(SeatSet::one(1).with(3)));
        assert_eq!(SeatSet::from_bits(1 << INPUT_SEATS), None);
    }
}
