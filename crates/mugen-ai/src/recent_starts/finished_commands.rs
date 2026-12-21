//! Whether buttons about to be held, after what the hands held lately, finish the command of a
//! move whose attack rests ([`Rested::finished_by`]).
//!
//! The rule reads the directions held lately for motions ([`HeldDirections`]); a command of
//! buttons alone, press, let go, press, is read here, with every change of what the hands held
//! ([`HeldChanges`]) and by the commands' own reading of them
//! ([`CommandList::first_true`](mugen_commands::CommandList::first_true)): buttons together,
//! what is let go of and how long it was held, nothing else between two steps, what is held
//! as a step goes in, a command's time and how long it stays true. A press that, laid after
//! what was held, makes a resting move's commands true sooner than it would after nothing
//! held, is not made.
//!
//! [`HeldDirections`]: crate::HeldDirections

use mugen_characters::MoveCatalog;
use mugen_commands::{NamesReading, RecipeFrame, MOST_NAMES_READ};
use mugen_input::ButtonSet;

use super::{made_where_pressed, Rested};
use crate::HeldChanges;

/// How many sets of buttons, each held for some ticks, the buttons of one candidate are laid
/// out in: more than a move and the moves of a string that follow it hold one after another.
pub const MOST_LAID: usize = 48;

/// What the hands are to hold, tick by tick, from the tick of a decision on: sets of buttons
/// each held for some ticks, forward and back as the player faces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LaidButtons {
    held: [RecipeFrame; MOST_LAID],
    count: u8,
    /// More was laid than there is room for: what is laid isn't all of it.
    overflowed: bool,
}

impl Default for LaidButtons {
    fn default() -> Self {
        Self::NONE
    }
}

impl LaidButtons {
    pub const NONE: Self = Self {
        held: [RecipeFrame {
            held: ButtonSet::EMPTY,
            ticks: 0,
        }; MOST_LAID],
        count: 0,
        overflowed: false,
    };

    /// `held` held for `ticks` more, after what is laid.
    pub fn hold(&mut self, held: ButtonSet, ticks: u16) {
        if ticks == 0 {
            return;
        }
        let count = self.count as usize;
        if count > 0 && self.held[count - 1].held == held {
            self.held[count - 1].ticks = self.held[count - 1].ticks.saturating_add(ticks);
        } else if count < MOST_LAID {
            self.held[count] = RecipeFrame { held, ticks };
            self.count += 1;
        } else {
            self.overflowed = true;
        }
    }

    /// A move's frames, each held for its ticks, at the least one.
    pub fn press(&mut self, frames: &[RecipeFrame]) {
        for frame in frames {
            self.hold(frame.held, frame.ticks.max(1));
        }
    }

    /// How many ticks are laid.
    pub fn ticks(&self) -> u32 {
        self.held[..self.count as usize]
            .iter()
            .map(|frame| frame.ticks as u32)
            .sum()
    }

    /// What is held, a set after another, each for some ticks.
    fn each_set(&self) -> impl Iterator<Item = ButtonSet> + '_ {
        self.held[..self.count as usize].iter().map(|frame| frame.held)
    }

    /// Each set laid, with the laid tick it begins on.
    pub(crate) fn each_set_from(&self) -> impl Iterator<Item = (ButtonSet, u32)> + '_ {
        self.held[..self.count as usize].iter().scan(0u32, |begins, frame| {
            let at = *begins;
            *begins += frame.ticks as u32;
            Some((frame.held, at))
        })
    }

    /// What is held on each tick laid, one set a tick.
    fn each_tick(&self) -> impl Iterator<Item = ButtonSet> + Clone + '_ {
        self.held[..self.count as usize]
            .iter()
            .flat_map(|frame| std::iter::repeat_n(frame.held, frame.ticks as usize))
    }
}

/// How many resting moves' commands are read over what the hands held lately once a decision,
/// for every candidate to go on from: more than rest at once but rarely. Any more are read
/// again for each candidate, which comes to the same.
pub const MOST_READ_AHEAD: usize = 12;

/// The commands of one resting move read over what the hands held lately, as far back as they
/// read: `None` where that can't be told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct ReadAhead {
    move_index: u16,
    reading: Option<NamesReading>,
}

impl ReadAhead {
    pub(super) const NONE: Self = Self {
        move_index: 0,
        reading: None,
    };

    /// [`NONE`](Self::NONE), made on the spot rather than copied whole from the constant.
    pub(super) fn none() -> Self {
        Self {
            move_index: 0,
            reading: None,
        }
    }
}

/// What buttons laid after what the hands held lately come to, for the moves whose attack rests.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finished {
    /// No command of a resting move is made true by what was held before them.
    Nothing,
    /// The commands of a resting move are made true sooner than the buttons alone make them.
    Resting,
    /// What would be read can't be told: what a command would read back to was pushed out of
    /// what the hands keep, the buttons don't fit what is laid, a move asks more names true at
    /// once than one reading follows, or its commands are more than one reading follows step
    /// by step and laid buttons may make them true.
    CantTell,
}

impl Rested {
    /// What its hands hold now, as the last change of them left it.
    pub(crate) fn held_now(&self) -> ButtonSet {
        self.changes.newest()
    }

    /// The same, knowing every change of what its hands held lately.
    pub fn after_changes(mut self, changes: &HeldChanges) -> Self {
        self.know_changes(changes);
        self
    }

    /// [`after_changes`](Self::after_changes), in place.
    pub fn know_changes(&mut self, changes: &HeldChanges) {
        self.changes = *changes;
    }

    /// The same, with the commands of the first [`MOST_READ_AHEAD`] resting moves of `catalog`
    /// read over what its hands held lately, once, for each candidate of a decision to go on
    /// from. What [`finished_by`](Self::finished_by) says is the same with it or without.
    pub fn read_ahead(mut self, catalog: &MoveCatalog) -> Self {
        self.read_commands_ahead(catalog);
        self
    }

    /// [`read_ahead`](Self::read_ahead), in place: each reading is written once, where it is
    /// kept. The places past those read hold nothing, as they did before.
    pub fn read_commands_ahead(&mut self, catalog: &MoveCatalog) {
        if !self.note().is_anything() || self.changes == HeldChanges::NONE {
            return;
        }
        // The moves first, then their readings: what is read of one is no part of which are.
        let mut moves = [0u16; MOST_READ_AHEAD];
        let mut count = 0;
        let more = self.any_resting_move(catalog, |other| {
            if catalog.command_names_of(other as u16).is_empty() {
                return false;
            }
            moves[count] = other as u16;
            count += 1;
            count == MOST_READ_AHEAD
        });
        for (place, move_index) in moves[..count].iter().enumerate() {
            let reading = self.read_over_held(catalog, catalog.command_names_of(*move_index));
            self.read_ahead[place] = ReadAhead {
                move_index: *move_index,
                reading,
            };
        }
        let read_before = self.read_ahead_count as usize;
        for left in self.read_ahead.iter_mut().take(read_before).skip(count) {
            *left = ReadAhead::NONE;
        }
        self.read_ahead_count = count as u8;
        self.read_ahead_whole = !more;
    }

    /// `names` of `catalog`'s commands read over what its hands held, from as far back as they
    /// read to the tick before this decision's. `None` when that can't be told: a change was
    /// pushed out that they would read, or they are more than one reading follows.
    fn read_over_held(&self, catalog: &MoveCatalog, names: &[u16]) -> Option<NamesReading> {
        self.changes.read_names(catalog.commands(), names, self.now)
    }

    /// Whether `laid`, held from this decision's tick on after what its hands held lately,
    /// makes the commands of a move of `catalog` whose attack rests true, on a tick from the
    /// `from`th laid on, sooner than what is laid from there makes them true after nothing
    /// held: what those buttons make by themselves is the character's to choose between by the
    /// order of its files, and is left to the starts it is seen to make, as a press after
    /// directions held is ([`holds_a_press_after_held_directions`]). A command made true by
    /// what was held before alone, and still true, counts the same: what is pressed then may
    /// come out as it.
    ///
    /// The move at `index`, pressed `in_the_air` or not, is what `laid` is for; a resting move
    /// is read only for buttons pressed where it can be made ([`made_where_pressed`]): one made
    /// in the air for buttons pressed there, one made on the ground for buttons pressed there,
    /// and one made from either, as a special made standing or in the air, for both. Moves found by pressing buttons, which no command of
    /// the files names, aren't read. What was held is read as the fight read it, the player
    /// turned around where it was ([`HeldChanges::read_from`]), and what is laid as the player
    /// faces now, as if it went on facing that way; nothing is frozen.
    ///
    /// [`holds_a_press_after_held_directions`]: Self::holds_a_press_after_held_directions
    pub fn finished_by(
        &self,
        catalog: &MoveCatalog,
        index: u16,
        in_the_air: bool,
        laid: &LaidButtons,
        from: u32,
    ) -> Finished {
        self.finished_by_with_tail(catalog, index, in_the_air, laid, from, None)
    }

    /// [`finished_by`](Self::finished_by), where what the laid buttons make by
    /// themselves is asked of `tail` before it is left to the character: told the resting move, the
    /// laid tick its commands are first true and the last they stay true, it says whether that move
    /// can be entered on a tick its order of entries doesn't choose on.
    pub(crate) fn finished_by_with_tail(
        &self,
        catalog: &MoveCatalog,
        index: u16,
        in_the_air: bool,
        laid: &LaidButtons,
        from: u32,
        tail: Option<&dyn Fn(u16, u32, u32) -> bool>,
    ) -> Finished {
        if !self.note().is_anything() || self.changes == HeldChanges::NONE {
            return Finished::Nothing;
        }
        let mut finished = Finished::Nothing;
        let mut each = |other: usize| {
            let motion = &catalog.moves()[other];
            if other == index as usize || !made_where_pressed(catalog, motion, in_the_air) {
                return false;
            }
            let names = catalog.command_names_of(other as u16);
            if names.is_empty() {
                return false;
            }
            match self.finishes(catalog, other as u16, names, laid, from, tail) {
                Finished::Nothing => false,
                Finished::Resting => {
                    finished = Finished::Resting;
                    true
                }
                Finished::CantTell => {
                    finished = Finished::CantTell;
                    false
                }
            }
        };
        // Every resting move with commands was read ahead: those are the ones to go through,
        // in the same order, without looking for them again.
        if self.read_ahead_whole {
            self.read_ahead[..self.read_ahead_count as usize]
                .iter()
                .any(|read| each(read.move_index as usize));
        } else {
            self.any_resting_move(catalog, each);
        }
        finished
    }

    /// What `laid` makes of `names`, the commands of the move at `other`, as
    /// [`finished_by`](Self::finished_by) asks it.
    fn finishes(
        &self,
        catalog: &MoveCatalog,
        other: u16,
        names: &[u16],
        laid: &LaidButtons,
        from: u32,
        tail: Option<&dyn Fn(u16, u32, u32) -> bool>,
    ) -> Finished {
        if names.len() > MOST_NAMES_READ || laid.overflowed {
            return Finished::CantTell;
        }
        let read_ahead = self.read_ahead[..self.read_ahead_count as usize]
            .iter()
            .find(|read| read.move_index == other);
        let read_again;
        let reading = match read_ahead {
            Some(read) => &read.reading,
            None => {
                read_again = self.read_over_held(catalog, names);
                &read_again
            }
        };
        let Some(reading) = reading else {
            return Finished::CantTell;
        };
        // Nothing held as far back as the commands read: the buttons read after it as after
        // nothing, which is what they make by themselves.
        let after_nothing = from == 0 && reading.held_nothing();
        if after_nothing && tail.is_none() {
            return Finished::Nothing;
        }
        // Nor can buttons none of them ends in make them true, unless they are already.
        let commands = catalog.commands();
        if !reading.may_come_true_holding(commands, laid.each_set()) {
            return Finished::Nothing;
        }
        // What is laid is held as the player faces now, which it is taken to go on facing.
        let mut with_them = *reading;
        let first_true = laid
            .each_tick()
            .enumerate()
            .find(|(tick, held)| with_them.hold(commands, *held) && *tick as u32 >= from)
            .map(|(tick, _)| tick as u32);
        let Some(first_true) = first_true else {
            return Finished::Nothing;
        };
        // Commands more than one reading has room for are read by their last steps alone: that
        // tells where they can't be true, as above, but not which buttons make them true first.
        if !reading.is_exact() {
            return Finished::CantTell;
        }
        let alone = commands.first_true(names, laid.each_tick().skip(from as usize), 0);
        if !after_nothing && alone.is_none_or(|alone| first_true - from < alone) {
            return Finished::Resting;
        }
        // What they make by themselves is the character's to choose by its order of entries on
        // the tick they make it: on a later tick they stay true on, it may not be.
        let Some(tail) = tail else {
            return Finished::Nothing;
        };
        let true_for = names
            .iter()
            .map(|name| commands.most_true_for(std::slice::from_ref(name)))
            .min()
            .unwrap_or(1);
        if tail(other, first_true, first_true + true_for - 1) {
            Finished::Resting
        } else {
            Finished::Nothing
        }
    }
}
