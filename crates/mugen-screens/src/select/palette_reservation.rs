//! Which palettes are taken, so that two players on one character differ.

use mugen_random::Random;

use super::random_palette;
use crate::{CharacterReference, SelectCharacter};

/// The buttons without Start choose palettes from 0 up to this…
const FIRST_SET: u8 = 6;
/// …and with Start, from there up to this.
const ALL_PALETTES: u8 = 12;

/// How many palettes a character can be picked with, from 0: a palette asked for must be below
/// this.
pub const SELECTABLE_PALETTES: u8 = ALL_PALETTES;

/// The palettes of the first set, one bit each.
const FIRST_SET_PALETTES: u32 = (1 << FIRST_SET) - 1;
/// Every palette, one bit each.
const EVERY_PALETTE: u32 = (1 << ALL_PALETTES) - 1;

/// The palettes taken so far on a select screen, so that two picks of one character differ.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PaletteReservations {
    reservations: Vec<Reservation>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Reservation {
    character: CharacterReference,
    /// The palettes some pick has, one bit each.
    taken: u32,
}

impl PaletteReservations {
    /// Takes `wanted` when no pick of the character has it, even when the character has no such
    /// palette, as Ikemen-GO gives it. Otherwise another one the character has, so that two
    /// picks of one character differ: the next free one after `wanted` round the first six
    /// palettes, or round all twelve when `wanted` is past the first six. With none free,
    /// `wanted` all the same. `existing` holds the character's palettes, one bit each.
    pub fn reserve(&mut self, character: CharacterReference, existing: u32, wanted: u8) -> u8 {
        self.reserve_round(character, existing, 0, wanted)
    }

    /// [`reserve`](Self::reserve) for a character of the select screen, whose `pal.defaults`
    /// past the first six join the palettes gone round, as in Ikemen-GO.
    pub fn reserve_for(&mut self, character: CharacterReference, profile: &SelectCharacter, wanted: u8) -> u8 {
        let defaults_past_first_set = profile
            .default_palettes_it_has()
            .fold(0, |palettes, palette| palettes | bit(palette))
            & !FIRST_SET_PALETTES;
        self.reserve_round(character, profile.palettes, defaults_past_first_set, wanted)
    }

    /// Takes the palette the computer gives `character` when no button chooses one: without
    /// `random_color` (`AI.RandomColor`), the first of its `pal.defaults` it has that no pick has; else, or
    /// when each is taken, one drawn at random among the palettes it has that no pick has; when
    /// each of those is taken, one drawn among all it has; the first palette when it has none.
    /// Every computer pick takes it, on the select screen and in each match of a run. Follows
    /// Ikemen-GO.
    pub fn reserve_for_computer(
        &mut self,
        character: CharacterReference,
        profile: &SelectCharacter,
        random_color: bool,
        random: &mut Random,
    ) -> u8 {
        let taken = self.taken(character);
        let first_free_default = profile
            .default_palettes_it_has()
            .find(|&palette| taken & bit(palette) == 0);
        let wanted = match first_free_default {
            Some(palette) if !random_color => palette,
            _ => {
                let free = profile.palettes & !taken;
                random_palette(if free != 0 { free } else { profile.palettes }, random)
            }
        };
        // Free, or every palette it has is taken: either way it is given as chosen.
        self.reserve_for(character, profile, wanted)
    }

    /// The palettes some pick of `character` has, one bit each.
    pub fn taken(&self, character: CharacterReference) -> u32 {
        self.reservations
            .iter()
            .find(|entry| entry.character == character)
            .map_or(0, |entry| entry.taken)
    }

    fn reserve_round(&mut self, character: CharacterReference, existing: u32, extra_round: u32, wanted: u8) -> u8 {
        let index = match self.reservations.iter().position(|entry| entry.character == character) {
            Some(index) => index,
            None => {
                self.reservations.push(Reservation { character, taken: 0 });
                self.reservations.len() - 1
            }
        };
        let reservation = &mut self.reservations[index];
        let palette = choose(existing, reservation.taken, extra_round, wanted);
        reservation.taken |= bit(palette);
        palette
    }
}

/// The palette given for `wanted`: itself when it isn't `taken`; else the next of the round that
/// exists and isn't taken, after `wanted` and back to it; else `wanted`. The round is the first
/// six palettes and `extra_round`, or every palette when `wanted` is past the first six and
/// `extra_round` is empty. A `wanted` outside the round starts from the round's first. Follows
/// Ikemen-GO.
fn choose(existing: u32, taken: u32, extra_round: u32, wanted: u8) -> u8 {
    if taken & bit(wanted) == 0 {
        return wanted;
    }
    let round = if extra_round == 0 && wanted >= FIRST_SET {
        EVERY_PALETTE
    } else {
        FIRST_SET_PALETTES | extra_round
    };
    let start = if round & bit(wanted) != 0 {
        wanted
    } else {
        round.trailing_zeros() as u8
    };
    let free = existing & !taken & round;
    (1..=ALL_PALETTES)
        .map(|offset| (start + offset) % ALL_PALETTES)
        .find(|&palette| free & bit(palette) != 0)
        .unwrap_or(wanted)
}

/// `palette`'s bit. None for a palette past the twelve, which no character has.
fn bit(palette: u8) -> u32 {
    if palette < ALL_PALETTES {
        1 << palette
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use mugen_sprites::PaletteId;

    use super::*;

    const ALL: u32 = (1 << ALL_PALETTES) - 1;
    const CHARACTER: CharacterReference = CharacterReference(0);

    #[test]
    fn a_free_palette_is_given_and_taken() {
        let mut reservations = PaletteReservations::default();
        assert_eq!(reservations.reserve(CHARACTER, ALL, 3), 3);
        assert_eq!(
            reservations.reserve(CHARACTER, ALL, 3),
            4,
            "a second pick of a taken palette gives the next"
        );
        assert_eq!(reservations.taken(CHARACTER), 0b1_1000);
        assert_eq!(
            reservations.reserve(CharacterReference(1), ALL, 3),
            3,
            "another character is free"
        );
    }

    #[test]
    fn a_palette_no_pick_has_is_given_as_asked_even_one_the_character_lacks() {
        let mut reservations = PaletteReservations::default();
        let first_two = 0b11;
        assert_eq!(reservations.reserve(CHARACTER, first_two, 4), 4);
        assert_eq!(
            reservations.reserve(CHARACTER, first_two, 4),
            0,
            "taken: the next it has, round the first six"
        );
    }

    #[test]
    fn a_taken_palette_goes_round_the_first_six_then_gives_itself() {
        let mut reservations = PaletteReservations::default();
        let first_three = 0b111;
        assert_eq!(reservations.reserve(CHARACTER, first_three, 1), 1);
        assert_eq!(reservations.reserve(CHARACTER, first_three, 1), 2);
        assert_eq!(
            reservations.reserve(CHARACTER, first_three, 1),
            0,
            "round past the sixth"
        );
        assert_eq!(
            reservations.reserve(CHARACTER, first_three, 1),
            1,
            "none free: the one asked for"
        );
        let mut second_set = PaletteReservations::default();
        let first_and_last = 0b1000_0000_0001;
        second_set.reserve(CHARACTER, ALL, 0);
        assert_eq!(
            second_set.reserve(CHARACTER, first_and_last, 0),
            0,
            "asked from the first six, the round stays in them"
        );
    }

    #[test]
    fn a_taken_palette_past_the_first_six_goes_round_all_twelve() {
        let mut reservations = PaletteReservations::default();
        let first_and_ninth = 0b1_0000_0001;
        assert_eq!(reservations.reserve(CHARACTER, ALL, 11), 11);
        assert_eq!(
            reservations.reserve(CHARACTER, first_and_ninth, 11),
            0,
            "from the twelfth round to the first"
        );
        assert_eq!(reservations.reserve(CHARACTER, first_and_ninth, 11), 8);
        assert_eq!(reservations.reserve(CHARACTER, first_and_ninth, 11), 11, "none free");
    }

    /// A character with `palettes` and `default_palettes`.
    fn profile(palettes: u32, default_palettes: Vec<u8>) -> SelectCharacter {
        SelectCharacter {
            definition_path: "chars/a/a.def".to_string(),
            sprite_file: "a.sff".to_string(),
            name: "A".to_string(),
            local_width: 320,
            palette_keymap: std::array::from_fn(|button| button as u8),
            palettes,
            default_palettes,
            intro_storyboard: None,
            ending_storyboard: None,
        }
    }

    #[test]
    fn default_palettes_past_the_first_six_join_the_round() {
        // The first, second, ninth and tenth.
        let profile = profile(0b11_0000_0011, vec![0, 8]);
        let mut reservations = PaletteReservations::default();
        assert_eq!(reservations.reserve_for(CHARACTER, &profile, 1), 1);
        assert_eq!(
            reservations.reserve_for(CHARACTER, &profile, 1),
            8,
            "the ninth is in the round"
        );
        assert_eq!(
            reservations.reserve_for(CHARACTER, &profile, 1),
            0,
            "and the tenth isn't"
        );
        assert_eq!(
            reservations.reserve_for(CHARACTER, &profile, 9),
            9,
            "asked for, it is given"
        );
    }

    #[test]
    fn the_palettes_a_sprite_file_lists_in_group_1_can_be_picked_and_gone_round() {
        // No `[Files] palN`, as the stock character, whose SFF v2 file lists its palettes.
        let mut profile = profile(0, vec![2, 0, 1]);
        assert_eq!(
            profile.default_palettes_it_has().collect::<Vec<_>>(),
            [0],
            "it has none of its defaults yet: the first palette"
        );
        profile.add_listed_palettes([
            PaletteId::new(1, 1),
            PaletteId::new(1, 2),
            PaletteId::new(9000, 1),
            PaletteId::new(2, 3),
            PaletteId::new(1, 13),
        ]);
        assert_eq!(profile.palettes, 0b11, "group 1's first twelve, from 1");
        assert_eq!(
            profile.default_palettes_it_has().collect::<Vec<_>>(),
            [0, 1],
            "the defaults it has, in order"
        );
        let mut reservations = PaletteReservations::default();
        assert_eq!(reservations.reserve_for(CHARACTER, &profile, 0), 0);
        assert_eq!(
            reservations.reserve_for(CHARACTER, &profile, 0),
            1,
            "a second pick of one character differs"
        );
        let mut random = Random::new(1);
        let mut computer = PaletteReservations::default();
        assert_eq!(
            computer.reserve_for_computer(CHARACTER, &profile, false, &mut random),
            0
        );
        assert_eq!(
            computer.reserve_for_computer(CHARACTER, &profile, false, &mut random),
            1,
            "the default it has that isn't taken"
        );
    }

    #[test]
    fn the_computer_takes_its_default_palettes_in_order_then_a_free_one() {
        let profile = profile(0b1111, vec![2, 0]);
        let mut reservations = PaletteReservations::default();
        let mut random = Random::new(1);
        assert_eq!(
            reservations.reserve_for_computer(CHARACTER, &profile, false, &mut random),
            2
        );
        assert_eq!(
            reservations.reserve_for_computer(CHARACTER, &profile, false, &mut random),
            0
        );
        let third = reservations.reserve_for_computer(CHARACTER, &profile, false, &mut random);
        assert!(
            [1, 3].contains(&third),
            "the defaults taken: a free one it has, not {third}"
        );
        let fourth = reservations.reserve_for_computer(CHARACTER, &profile, false, &mut random);
        assert_eq!(1 << third | 1 << fourth, 0b1010, "the last free one");
        let again = reservations.reserve_for_computer(CHARACTER, &profile, false, &mut random);
        assert!(again < 4, "all taken: any it has, not {again}");
    }

    #[test]
    fn with_random_color_the_computer_skips_its_defaults_and_keeps_clear_of_taken_palettes() {
        // The first and the ninth.
        let profile_with_two = profile(0b1_0000_0001, vec![0]);
        let mut random = Random::new(1);
        let mut drawn = 0;
        for _ in 0..40 {
            let mut reservations = PaletteReservations::default();
            drawn |= 1 << reservations.reserve_for_computer(CHARACTER, &profile_with_two, true, &mut random);
        }
        assert_eq!(
            drawn, profile_with_two.palettes,
            "either one it has, its default no more than the other"
        );
        for _ in 0..40 {
            let mut reservations = PaletteReservations::default();
            reservations.reserve(CHARACTER, profile_with_two.palettes, 8);
            assert_eq!(
                reservations.reserve_for_computer(CHARACTER, &profile_with_two, true, &mut random),
                0,
                "the only free one it has"
            );
        }
        let without = profile(0, vec![0]);
        let mut reservations = PaletteReservations::default();
        assert_eq!(
            reservations.reserve_for_computer(CHARACTER, &without, true, &mut random),
            0
        );
    }
}
