//! [`SurvivalRoster`]: the characters survival's computer team has still to fight with before
//! any comes again.

use mugen_random::Random;

use crate::{CharacterReference, SelectData, DEFAULT_ORDER};

/// The characters survival's computer team draws its members from, and which of them it hasn't
/// fought with yet. Each comes once, in a random order, before any comes again; then the list
/// starts again. Follows Ikemen-GO, whose survival roster takes a character out of its pool once
/// it is drawn and makes the roster again once every one has come.
///
/// It is part of the run, cloned and compared with it, so a run restored from a save draws the
/// same members again. It is filled as the run starts, with room for every character, which a
/// copy keeps, so a draw and a fresh start of the list allocate nothing.
#[derive(PartialEq, Eq, Debug)]
pub struct SurvivalRoster {
    /// Not fought yet, in no order: a draw takes any of them, each as likely.
    not_yet_fought: Vec<CharacterReference>,
}

impl Clone for SurvivalRoster {
    /// Keeps the room for every character, which a derived copy would cut to those not fought
    /// yet: the list fills up again when they run out.
    fn clone(&self) -> Self {
        let mut not_yet_fought = Vec::with_capacity(self.not_yet_fought.capacity());
        not_yet_fought.extend_from_slice(&self.not_yet_fought);
        Self { not_yet_fought }
    }
}

impl SurvivalRoster {
    /// Every character survival fights, none fought yet.
    pub fn new(data: &SelectData) -> Self {
        let mut roster = Self {
            not_yet_fought: Vec::with_capacity(data.characters.len()),
        };
        roster.start_again(data);
        roster
    }

    /// Takes `character` out of those not fought yet, as when the select screen gave it to the
    /// computer's team. Nothing happens when it isn't among them.
    pub fn mark_fought(&mut self, character: CharacterReference) {
        if let Some(index) = self.not_yet_fought.iter().position(|&left| left == character) {
            self.not_yet_fought.swap_remove(index);
        }
    }

    /// Draws one with `random` and takes it out of those not fought yet. When none is left, the
    /// list starts again first. One that is in `taken`, the members already drawn for the same
    /// turn, is left for later when another is there to draw, so that a Simul pair is two
    /// characters while the roster has two. `None` only without any character to fight.
    pub fn draw(
        &mut self,
        data: &SelectData,
        taken: &[CharacterReference],
        random: &mut Random,
    ) -> Option<CharacterReference> {
        if self.not_yet_fought.is_empty() {
            self.start_again(data);
        }
        let others = self
            .not_yet_fought
            .iter()
            .filter(|character| !taken.contains(character))
            .count();
        let candidates = if others > 0 { others } else { self.not_yet_fought.len() };
        if candidates == 0 {
            return None;
        }
        let mut chosen = random.new_int(0, candidates as i32 - 1) as usize;
        let index = self
            .not_yet_fought
            .iter()
            .position(|character| {
                if others > 0 && taken.contains(character) {
                    return false;
                }
                let found = chosen == 0;
                chosen = chosen.saturating_sub(1);
                found
            })
            .expect("the chosen candidate is in the list");
        Some(self.not_yet_fought.swap_remove(index))
    }

    /// Fills the list with every character survival fights: every one of order 1, as Ikemen-GO's
    /// survival takes all of order 1 by default, the person's own included. Our own rule: without
    /// any of order 1, every character.
    fn start_again(&mut self, data: &SelectData) {
        let has_order_one = data.arcade.iter().any(|line| line.order == DEFAULT_ORDER);
        self.not_yet_fought.clear();
        self.not_yet_fought.extend(
            (0..data.characters.len())
                .map(CharacterReference)
                .filter(|character| !has_order_one || data.arcade[character.0].order == DEFAULT_ORDER),
        );
    }
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;
    use crate::{SelectCharacter, SelectFile, SelectStage};

    /// Characters of `orders`, one each.
    fn data(orders: &[i32]) -> SelectData {
        let lines: String = orders
            .iter()
            .enumerate()
            .map(|(index, order)| format!("c{index}, order={order}\n"))
            .collect();
        let file = SelectFile::from_text(
            &TextFile::parse(&format!("[Characters]\n{lines}")),
            mugen_text::NO_LANGUAGE,
        );
        let characters = file
            .character_lines()
            .map(|line| {
                let text = "[Files]\nsprite = a.sff\npal1 = a.act\n";
                SelectCharacter::from_text(&line.definition_path, &TextFile::parse(text), mugen_text::NO_LANGUAGE)
            })
            .collect();
        let start = SelectStage::from_text("stages/start.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
        SelectData::new(4, 4, &file, characters, Vec::new(), Vec::new(), start)
    }

    fn draws(roster: &mut SurvivalRoster, data: &SelectData, count: usize, random: &mut Random) -> Vec<usize> {
        (0..count)
            .map(|_| roster.draw(data, &[], random).expect("a character").0)
            .collect()
    }

    #[test]
    fn each_of_order_1_comes_once_in_a_random_order_before_any_comes_again() {
        let data = data(&[1, 1, 2, 1]);
        let mut roster = SurvivalRoster::new(&data);
        let mut random = Random::new(11);
        let mut orders_seen = std::collections::HashSet::new();
        for _ in 0..10 {
            let mut round = draws(&mut roster, &data, 3, &mut random);
            orders_seen.insert(round.clone());
            round.sort_unstable();
            assert_eq!(round, [0, 1, 3], "the three of order 1, once each");
        }
        assert!(orders_seen.len() > 1, "in a random order: {orders_seen:?}");
    }

    #[test]
    fn without_any_of_order_1_every_character_comes() {
        let data = data(&[2, 3]);
        let mut roster = SurvivalRoster::new(&data);
        let mut drawn = draws(&mut roster, &data, 2, &mut Random::new(5));
        drawn.sort_unstable();
        assert_eq!(drawn, [0, 1]);
    }

    #[test]
    fn a_pair_is_two_characters_while_there_are_two_and_one_marked_fought_comes_last() {
        let three = data(&[1, 1, 1]);
        let mut roster = SurvivalRoster::new(&three);
        roster.mark_fought(CharacterReference(1));
        let mut random = Random::new(2);
        let first = roster.draw(&three, &[], &mut random).unwrap();
        let second = roster.draw(&three, &[first], &mut random).unwrap();
        let mut pair = [first.0, second.0];
        pair.sort_unstable();
        assert_eq!(pair, [0, 2], "the one marked fought waits for the list to start again");
        // The list starts again for the next pair, two characters again.
        let third = roster.draw(&three, &[], &mut random).unwrap();
        let fourth = roster.draw(&three, &[third], &mut random).unwrap();
        assert_ne!(third, fourth);
        let one = data(&[1]);
        let only = CharacterReference(0);
        let mut alone = SurvivalRoster::new(&one);
        alone.draw(&one, &[], &mut random);
        assert_eq!(
            alone.draw(&one, &[only], &mut random),
            Some(only),
            "a character alone pairs with itself"
        );
    }

    #[test]
    fn a_clone_draws_the_same_next() {
        let data = data(&[1, 1, 1, 1, 1]);
        let mut roster = SurvivalRoster::new(&data);
        let mut random = Random::new(9);
        roster.draw(&data, &[], &mut random);
        let (mut copy, mut copy_random) = (roster.clone(), random);
        assert_eq!(copy, roster);
        assert_eq!(
            draws(&mut roster, &data, 6, &mut random),
            draws(&mut copy, &data, 6, &mut copy_random)
        );
    }

    #[test]
    fn a_copy_keeps_the_room_for_every_character_and_starts_again_without_growing() {
        let empty = data(&[]);
        let data = data(&[1, 1, 2, 1, 1]);
        let mut roster = SurvivalRoster::new(&data);
        let mut random = Random::new(3);
        roster.draw(&data, &[], &mut random);
        roster.mark_fought(CharacterReference(0));
        roster.mark_fought(CharacterReference(1));
        // A copy of a copy, as a run made from the select screen's roster is copied again.
        let mut copy = roster.clone().clone();
        let room = copy.not_yet_fought.capacity();
        assert!(room >= data.characters.len(), "room for every character: {room}");
        draws(&mut copy, &data, 4, &mut random);
        assert_eq!(
            copy.not_yet_fought.capacity(),
            room,
            "the list started again in its room"
        );
        assert_eq!(SurvivalRoster::new(&empty).clone().draw(&empty, &[], &mut random), None);
    }
}
