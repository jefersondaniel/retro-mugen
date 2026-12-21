//! [`InputBuffer`]: how long each key has been held, or let go, which is all commands read.

use mugen_input::{ButtonSet, PlayerButton};

/// The directions. Once relative to facing, forward is `Right` and back is `Left`.
pub(crate) const DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);
/// How many keys are timed: every button, then neutral, which is held while no direction is.
pub(crate) const KEY_COUNT: usize = PlayerButton::COUNT + 1;
/// Neutral's place among the keys timed; a button's place is its [`PlayerButton::index`].
pub(crate) const NEUTRAL: usize = PlayerButton::COUNT;

/// How many ticks a key that hasn't changed since before the first tick is taken to have been
/// held, or let go, and the most a key's time counts to: more than any charge a command can ask
/// for, as its number is read into 16 bits. Our own rule: before the first tick a player is
/// taken to have held nothing for long, so that the first tick presses what it holds and lets
/// go of nothing, and `/N` is true from it.
const LONG_AGO: u32 = 1 << 24;
/// What a key's change tick is when it hasn't changed since before the first tick.
const NEVER_CHANGED: u32 = u32::MAX;

/// How long each key has been held or let go, relative to the way the player faced on each
/// tick: one buffer per player, read by every command of whichever list it reads. Follows
/// Ikemen-GO's buffer of key times, where a key held for `n` ticks reads `n` (1 on the tick it
/// is pressed) and one let go for `n` ticks reads `-n` (-1 on the tick it is let go).
///
/// It keeps the tick of each key's last two changes rather than counting every tick, so a tick
/// on which nothing changes costs nothing but the comparison that finds it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InputBuffer {
    /// What is held, relative to facing.
    held: ButtonSet,
    /// The tick last read.
    now: u32,
    /// The tick each key last changed on.
    changed_on: [u32; KEY_COUNT],
    /// The tick each key changed on before that.
    changed_before_on: [u32; KEY_COUNT],
}

impl Default for InputBuffer {
    fn default() -> Self {
        Self::NOTHING_HELD
    }
}

impl InputBuffer {
    /// A player who has held nothing for long.
    pub(crate) const NOTHING_HELD: Self = Self {
        held: ButtonSet::EMPTY,
        now: 0,
        changed_on: [NEVER_CHANGED; KEY_COUNT],
        changed_before_on: [NEVER_CHANGED; KEY_COUNT],
    };

    /// A player that went from holding `before` to holding `now`, each for long: what commands
    /// read on the tick of that change, as far as it can be told without knowing for how long.
    pub(crate) fn changing(before: ButtonSet, now: ButtonSet) -> Self {
        let mut buffer = Self::NOTHING_HELD;
        let first = 1;
        buffer.update(before, first);
        buffer.update(now, first + LONG_AGO);
        buffer
    }

    /// What is held now, relative to facing.
    pub(crate) fn held(&self) -> ButtonSet {
        self.held
    }

    /// Whether some key was ever held.
    pub(crate) fn ever_held(&self) -> bool {
        self.changed_on.iter().any(|tick| *tick != NEVER_CHANGED)
    }

    /// Takes in what is held on `tick`, relative to the way the player faces on it: whether
    /// anything changed.
    #[inline]
    pub(crate) fn update(&mut self, held: ButtonSet, tick: u32) -> bool {
        self.now = tick;
        if held == self.held {
            return false;
        }
        let changed = held.bits() ^ self.held.bits();
        for button in PlayerButton::ALL {
            if changed & ButtonSet::EMPTY.with(button).bits() != 0 {
                self.change(button.index(), tick);
            }
        }
        if held.contains_any(DIRECTIONS) != self.held.contains_any(DIRECTIONS) {
            self.change(NEUTRAL, tick);
        }
        self.held = held;
        true
    }

    fn change(&mut self, key: usize, tick: u32) {
        self.changed_before_on[key] = self.changed_on[key];
        self.changed_on[key] = tick;
    }

    /// Whether `key` is held now.
    #[inline]
    pub(crate) fn is_held(&self, key: usize) -> bool {
        if key == NEUTRAL {
            !self.held.contains_any(DIRECTIONS)
        } else {
            self.held.bits() & (1 << key) != 0
        }
    }

    /// How long `key` has been held, or let go as a negative number, counting this tick.
    #[inline]
    pub(crate) fn time(&self, key: usize) -> i32 {
        let length = self.ticks_since(self.changed_on[key]) + 1;
        signed(length, self.is_held(key))
    }

    /// What [`time`](Self::time) was on the tick before.
    #[inline]
    pub(crate) fn time_before(&self, key: usize) -> i32 {
        let held = self.is_held(key);
        if self.changed_on[key] == self.now {
            // It changed on this tick: before, it was the other way, since the change before.
            let length = self.ticks_since(self.changed_before_on[key]).max(1);
            signed(length, !held)
        } else {
            signed(self.ticks_since(self.changed_on[key]), held)
        }
    }

    /// How many ticks before this one `tick` is, at most [`LONG_AGO`].
    fn ticks_since(&self, tick: u32) -> u32 {
        if tick == NEVER_CHANGED {
            return LONG_AGO;
        }
        self.now.saturating_sub(tick).min(LONG_AGO)
    }

    /// Hands `fold` everything it holds, as 64-bit words in a fixed order.
    pub(crate) fn fold(&self, fold: &mut impl FnMut(u64)) {
        let Self {
            held,
            now,
            changed_on,
            changed_before_on,
        } = self;
        fold(u64::from(held.bits()));
        fold(u64::from(*now));
        for tick in changed_on.iter().chain(changed_before_on) {
            fold(u64::from(*tick));
        }
    }
}

/// `length` ticks, held or let go.
fn signed(length: u32, held: bool) -> i32 {
    let length = length.min(LONG_AGO) as i32;
    if held {
        length
    } else {
        -length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: usize = PlayerButton::Down as usize;
    const X: usize = PlayerButton::X as usize;

    fn down() -> ButtonSet {
        ButtonSet::EMPTY.with(PlayerButton::Down)
    }

    #[test]
    fn a_key_counts_up_while_held_and_down_once_let_go() {
        let mut buffer = InputBuffer::NOTHING_HELD;
        assert_eq!(buffer.time(X), -(LONG_AGO as i32), "let go of since long ago");
        assert_eq!(buffer.time(NEUTRAL), LONG_AGO as i32, "nothing held since long ago");
        let x = ButtonSet::EMPTY.with(PlayerButton::X);
        assert!(buffer.update(x, 10));
        assert_eq!((buffer.time(X), buffer.time_before(X)), (1, -(LONG_AGO as i32)));
        assert!(!buffer.update(x, 11), "nothing changed");
        assert!(!buffer.update(x, 12));
        assert_eq!((buffer.time(X), buffer.time_before(X)), (3, 2));
        assert!(buffer.update(ButtonSet::EMPTY, 13));
        assert_eq!((buffer.time(X), buffer.time_before(X)), (-1, 3));
        assert!(!buffer.update(ButtonSet::EMPTY, 15));
        assert_eq!((buffer.time(X), buffer.time_before(X)), (-3, -2));
    }

    #[test]
    fn neutral_is_held_while_no_direction_is() {
        let mut buffer = InputBuffer::NOTHING_HELD;
        buffer.update(down(), 1);
        assert_eq!((buffer.time(NEUTRAL), buffer.time(DOWN)), (-1, 1));
        buffer.update(down().with(PlayerButton::X), 2);
        assert_eq!(buffer.time(NEUTRAL), -2, "a button is no direction");
        buffer.update(ButtonSet::EMPTY, 3);
        assert_eq!((buffer.time(NEUTRAL), buffer.time_before(NEUTRAL)), (1, -2));
    }

    #[test]
    fn a_change_from_one_set_to_another_reads_as_both_held_long() {
        let buffer = InputBuffer::changing(down(), ButtonSet::EMPTY.with(PlayerButton::X));
        assert_eq!((buffer.time(DOWN), buffer.time_before(DOWN)), (-1, LONG_AGO as i32));
        assert_eq!((buffer.time(X), buffer.time_before(X)), (1, -(LONG_AGO as i32)));
        assert!(buffer.ever_held());
        assert!(!InputBuffer::NOTHING_HELD.ever_held());
    }
}
