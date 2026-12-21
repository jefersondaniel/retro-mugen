//! [`HeldChanges`]: what a computer player's hands held lately, buttons and directions, each
//! change with its tick.
//!
//! A command reads a player's buttons over some ticks: presses, and what was let go of in
//! between. Buttons pressed for one move, then for another, are read together, and three
//! presses of one button meant for three moves can make the command of a fourth that presses
//! that button three times. So the hands keep every change of what they hold, a press and a
//! release alike and nothing held between, with the tick it came on, for a press to be read
//! beforehand after them as the character's commands would read it.
//!
//! Room for the changes is a choice, not a bound anything proves: older changes are pushed out
//! by newer ones. Where a command would still read back to a change that was pushed out,
//! nothing here says what it would make of it ([`HeldChanges::read_from`]).
//!
//! The hands press forward and back as their player faces when they press, and the fight reads
//! the buttons as it faces once it has turned it around, if it does on that tick: on a turn it
//! reads them the other way round from how they were pressed, and reads the turn itself in the
//! directions it holds. So each change keeps the buttons as they were on the screen, and the
//! way the player faced when they were pressed; what the fight read on a tick is those buttons
//! as the player faced on the tick after, when its hands next pressed.

use mugen_commands::{CommandList, NamesReading};
use mugen_input::ButtonSet;

/// How many changes of what the hands hold are kept: a button pressed and let go is two, and a
/// motion and its button half a dozen, so ten hold a press, a release and a press again after
/// a motion. They take the 64 bytes a seat sets aside for them.
pub const CHANGES_KEPT: usize = 10;

/// The mark, past one bit for each place, that a change was pushed out to make room: what was
/// held before the oldest kept isn't known.
const PUSHED_OUT: u16 = 1 << CHANGES_KEPT;
/// The mark, after that, that the player faces left on the tick its hands are about to press:
/// how the fight read the tick before.
const FACING_LEFT_NOW: u16 = 1 << (CHANGES_KEPT + 1);

/// The changes of what its hands held lately, the newest last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeldChanges {
    /// The player's tick of each change, and what was held from then on, as the screen has it:
    /// right is right, whichever way the player faced.
    ticks: [u32; CHANGES_KEPT],
    held: [ButtonSet; CHANGES_KEPT],
    /// One bit for each place, set when the player faced left as that change was pressed, then
    /// [`PUSHED_OUT`] and [`FACING_LEFT_NOW`].
    marks: u16,
    /// Where the next change goes: the place of the oldest, once all are taken.
    next: u8,
    /// How many places hold a change.
    count: u8,
}

impl Default for HeldChanges {
    fn default() -> Self {
        Self::NONE
    }
}

/// One change kept: its tick, what was held on the screen from then on, and whether the player
/// faced left as it was pressed.
#[derive(Clone, Copy)]
struct Change {
    tick: u32,
    on_the_screen: ButtonSet,
    facing_left: bool,
}

impl HeldChanges {
    /// Nothing held yet.
    pub const NONE: Self = Self {
        ticks: [0; CHANGES_KEPT],
        held: [ButtonSet::EMPTY; CHANGES_KEPT],
        marks: 0,
        next: 0,
        count: 0,
    };

    /// Its hands held `held` on its player's tick `tick`, forward and back as a player facing
    /// right holds them.
    pub fn held(&mut self, held: ButtonSet, tick: u32) {
        self.held_facing(held, false, tick);
    }

    /// Its player faces left, or doesn't, on the tick its hands are about to press: the way the
    /// fight read what they held on the tick before.
    pub fn faces_now(&mut self, facing_left: bool) {
        self.marks = if facing_left {
            self.marks | FACING_LEFT_NOW
        } else {
            self.marks & !FACING_LEFT_NOW
        };
    }

    /// Its hands held `held` on its player's tick `tick`, forward and back as the player faced
    /// then, left when `facing_left`: kept when it isn't what they held on the tick before, or
    /// the player faces the other way.
    pub fn held_facing(&mut self, held: ButtonSet, facing_left: bool, tick: u32) {
        self.faces_now(facing_left);
        let on_the_screen = held.relative_to_facing(facing_left);
        if let Some(newest) = self.newest_change() {
            if newest.on_the_screen == on_the_screen && newest.facing_left == facing_left {
                return;
            }
        }
        if self.count as usize == CHANGES_KEPT {
            self.marks |= PUSHED_OUT;
        }
        let place = self.next as usize;
        self.ticks[place] = tick;
        self.held[place] = on_the_screen;
        let bit = 1 << place;
        self.marks = if facing_left {
            self.marks | bit
        } else {
            self.marks & !bit
        };
        self.next = ((place + 1) % CHANGES_KEPT) as u8;
        self.count = (self.count + 1).min(CHANGES_KEPT as u8);
    }

    /// Whether its player faces left on the tick its hands are about to press.
    pub fn faces_left_now(&self) -> bool {
        self.marks & FACING_LEFT_NOW != 0
    }

    /// What its hands hold now, forward and back as they pressed it: what the newest change
    /// left, or nothing.
    pub fn newest(&self) -> ButtonSet {
        self.newest_change().map_or(ButtonSet::EMPTY, |newest| {
            newest.on_the_screen.relative_to_facing(newest.facing_left)
        })
    }

    fn newest_change(&self) -> Option<Change> {
        (self.count > 0).then(|| self.change_at((self.next as usize + CHANGES_KEPT - 1) % CHANGES_KEPT))
    }

    fn change_at(&self, place: usize) -> Change {
        Change {
            tick: self.ticks[place],
            on_the_screen: self.held[place],
            facing_left: self.marks & (1 << place) != 0,
        }
    }

    /// The changes kept, the oldest first.
    fn kept(&self) -> impl Iterator<Item = Change> + '_ {
        let oldest = (self.next as usize + CHANGES_KEPT - self.count as usize) % CHANGES_KEPT;
        (0..self.count as usize).map(move |place| self.change_at((oldest + place) % CHANGES_KEPT))
    }

    /// What the fight read of its hands on each tick from `from` to the one before `now`, one
    /// set a tick, forward and back as the player faced when it read them, with the way it
    /// faced then: on each tick, what was on the screen, read as the player faced when its
    /// hands next pressed, on the tick after; on the tick before `now`, as it faces now
    /// ([`faces_now`](Self::faces_now)). Nothing held before the first change, read as the
    /// player faced then. `None` when a change was pushed out that may have been on `from` or
    /// after it: what was held on `from` and since isn't all known then.
    pub fn read_from(&self, from: u32, now: u32) -> Option<impl Iterator<Item = (ButtonSet, bool)> + Clone> {
        let facing_left_now = self.faces_left_now();
        let oldest = self.kept().next();
        let known_from = if self.marks & PUSHED_OUT != 0 {
            oldest.map_or(u32::MAX, |change| change.tick)
        } else {
            0
        };
        if from < known_from {
            return None;
        }
        let before_any = Change {
            tick: 0,
            on_the_screen: ButtonSet::EMPTY,
            facing_left: oldest.map_or(facing_left_now, |change| change.facing_left),
        };
        let mut kept = [before_any; CHANGES_KEPT];
        for (place, change) in self.kept().enumerate() {
            kept[place] = change;
        }
        let count = self.count as usize;
        // The changes on or before each tick are passed one by one: the last of them is what
        // was held on it, and the last on or before the tick after is how the player faced
        // when it was read.
        let last_on_or_before = move |tick: u32| {
            let passed = kept[..count].iter().take_while(|change| change.tick <= tick).count();
            passed.checked_sub(1).map_or(before_any, |last| kept[last])
        };
        Some((from..now).map(move |tick| {
            let held = last_on_or_before(tick).on_the_screen;
            let facing_left = if tick + 1 < now {
                last_on_or_before(tick + 1).facing_left
            } else {
                facing_left_now
            };
            (held.relative_to_facing(facing_left), facing_left)
        }))
    }

    /// `names` of `commands` read over what its hands held, from as far back as they read to
    /// the tick before `now`: what a press on `now` is read after. `None` when that can't be
    /// told: a change was pushed out that they would read, or they are more than one reading
    /// follows.
    pub fn read_names(&self, commands: &CommandList, names: &[u16], now: u32) -> Option<NamesReading> {
        let since = now.saturating_sub(commands.ticks_read_back(names));
        let before = self.read_from(since, now)?;
        let mut reading = NamesReading::new(commands, names)?;
        for (held, facing_left) in before {
            reading.turn_to(facing_left);
            reading.hold(commands, held);
        }
        Some(reading)
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.next as u32 | (self.count as u32) << 8 | (self.marks as u32) << 16);
        for change in self.kept() {
            fold(change.tick);
            fold(change.on_the_screen.bits() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::PlayerButton;

    use super::*;

    const PUNCH: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::X);
    const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);

    #[test]
    fn what_was_held_is_read_tick_by_tick_with_nothing_before_the_first_change() {
        let mut changes = HeldChanges::NONE;
        for (tick, held) in [(3, PUNCH), (4, PUNCH), (5, ButtonSet::EMPTY), (7, FORWARD.union(PUNCH))] {
            changes.held(held, tick);
        }
        let read: Vec<ButtonSet> = changes.read_from(1, 9).unwrap().map(|(held, _)| held).collect();
        let both = FORWARD.union(PUNCH);
        let nothing = ButtonSet::EMPTY;
        assert_eq!(read, [nothing, nothing, PUNCH, PUNCH, nothing, nothing, both, both]);
        assert_eq!(changes.newest(), both);
    }

    #[test]
    fn once_a_change_is_pushed_out_nothing_before_the_oldest_kept_is_told() {
        let mut changes = HeldChanges::NONE;
        let pressed_on = |change: u32| 10 + 2 * change;
        for change in 0..CHANGES_KEPT as u32 {
            let held = if change % 2 == 0 { PUNCH } else { ButtonSet::EMPTY };
            changes.held(held, pressed_on(change));
        }
        assert!(changes.read_from(0, 40).is_some(), "nothing was pushed out yet");
        changes.held(PUNCH, pressed_on(CHANGES_KEPT as u32));
        assert!(
            changes.read_from(pressed_on(0), 40).is_none(),
            "the first change was pushed out"
        );
        assert!(
            changes.read_from(pressed_on(1), 40).is_some(),
            "from the oldest kept on, all is known"
        );
    }

    const DOWN_FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::Right);
    const DOWN_BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::Left);

    #[test]
    fn what_was_pressed_as_its_player_turned_around_is_read_as_the_fight_read_it() {
        // As traced: on the tick its player is turned around, the hands still press down and
        // forward as it faced before; then down and back four ticks as it faces now, then
        // nothing. The fight read down and back on all five, the first as a turn.
        let mut changes = HeldChanges::NONE;
        changes.held_facing(ButtonSet::EMPTY, false, 1);
        changes.held_facing(DOWN_FORWARD, false, 10);
        for tick in 11..15 {
            changes.held_facing(DOWN_BACK, true, tick);
        }
        for tick in 15..19 {
            changes.held_facing(ButtonSet::EMPTY, true, tick);
        }
        changes.faces_now(true);
        let read: Vec<(ButtonSet, bool)> = changes.read_from(9, 19).unwrap().collect();
        let nothing = ButtonSet::EMPTY;
        let mut fought = vec![(nothing, false)];
        fought.extend([(DOWN_BACK, true); 5]);
        fought.extend([(nothing, true); 4]);
        assert_eq!(read, fought);
        assert_eq!(changes.newest(), nothing);
    }
}
