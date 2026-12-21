//! [`RandomPick`]: the character a cursor on a random cell shows, drawn from a
//! shuffled bag so every character comes up before any comes up again.

use mugen_random::Random;

use crate::CharacterReference;

/// A player's bag of characters and the last one drawn.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct RandomPick {
    bag: Vec<CharacterReference>,
    pub(crate) current: Option<CharacterReference>,
    /// The ticks on a random cell left before the next draw: none, at first and after a pick
    /// from a random cell, draws on the next tick there.
    pub(crate) ticks_to_next_draw: u32,
}

impl RandomPick {
    /// The same bag for the screen's next visit: what it has still to give, and the last
    /// character drawn, which a refilled bag doesn't start with. The next draw comes on the
    /// first tick on a random cell.
    pub(crate) fn for_the_next_visit(&self) -> Self {
        Self {
            bag: self.bag.clone(),
            current: self.current,
            ticks_to_next_draw: 0,
        }
    }

    /// Draws the next character. `count` is how many there are.
    pub(crate) fn draw(&mut self, count: usize, random: &mut Random) -> Option<CharacterReference> {
        if self.bag.is_empty() {
            self.refill(count, random);
        }
        self.current = self.bag.pop().or(self.current);
        self.current
    }

    /// Fills the bag, shuffled. The last character drawn doesn't come up first.
    fn refill(&mut self, count: usize, random: &mut Random) {
        self.bag.extend((0..count).map(CharacterReference));
        for last in (1..count).rev() {
            let other = random.new_int(0, last as i32) as usize;
            self.bag.swap(last, other);
        }
        if count > 1 && self.bag.last().copied() == self.current {
            let other = random.new_int(0, count as i32 - 2) as usize;
            self.bag.swap(other, count - 1);
        }
    }
}
