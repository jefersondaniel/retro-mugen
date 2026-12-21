//! [`StepKey`]: one key of a command's step, such as `~30$B`, and how it reads an
//! [`InputBuffer`].

use mugen_input::{ButtonSet, PlayerButton};

use crate::input_buffer::{InputBuffer, DIRECTIONS, NEUTRAL};

/// The directions, one by one.
const DIRECTION_KEYS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];
/// The buttons that aren't directions.
pub(crate) const ATTACK_BUTTONS: [PlayerButton; 7] = [
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
    PlayerButton::Start,
];
/// A step's key is met on the tick its state is this: the tick it is pressed, or let go.
const ENTERED_NOW: i32 = 1;
/// A charge of this or less asks for nothing more than the key itself.
const NO_CHARGE: u16 = 1;

/// What one key of a step names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum CommandKey {
    /// One direction or a diagonal, relative to facing: `B` is `Left`, `DF` is `Down` and
    /// `Right`.
    Directions(ButtonSet),
    /// `N`: no direction.
    Neutral,
    /// One button, as the file's `[Remap]` has it: the set of it alone.
    Button(ButtonSet),
}

impl CommandKey {
    /// `button`, as a key of a step.
    pub(crate) const fn button(button: PlayerButton) -> Self {
        Self::Button(ButtonSet::EMPTY.with(button))
    }
}

/// One key of a step and what is asked of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct StepKey {
    pub key: CommandKey,
    /// `~`: let go of.
    pub release: bool,
    /// `/`: held, on any tick, rather than pressed or let go on one.
    pub hold: bool,
    /// `$`: a direction among others (`$D` is `D`, `DB` or `DF`); `$N` is any key changing.
    pub any_direction: bool,
    /// The number after `~` or `/`: how long the key must have been held, or let go, for.
    pub charge: u16,
}

impl StepKey {
    /// `key` pressed, or let go when `release`, with nothing else asked of it: what a `>` step
    /// checks other keys for.
    pub(crate) fn plain(key: CommandKey, release: bool) -> Self {
        Self {
            key,
            release,
            hold: false,
            any_direction: false,
            charge: 0,
        }
    }

    /// Whether it names a direction, or `N`.
    pub(crate) fn names_a_direction(&self) -> bool {
        matches!(self.key, CommandKey::Directions(_) | CommandKey::Neutral)
    }

    /// Whether it names a button, pressed or let go.
    pub(crate) fn names_a_button(&self) -> bool {
        matches!(self.key, CommandKey::Button(_))
    }

    /// Whether `buffer` meets it on its tick. Follows Ikemen-GO: a held key is met while its
    /// [`state`](Self::state) is above zero, any other on the tick it is one, and a charge
    /// above one also asks that the key was held, or let go, for that long.
    #[inline]
    pub(crate) fn is_met(&self, buffer: &InputBuffer) -> bool {
        let state = self.state(buffer);
        let met = if self.hold { state > 0 } else { state == ENTERED_NOW };
        met && (self.charge <= NO_CHARGE || self.charge_state(buffer) >= i32::from(self.charge))
    }

    /// How long what it names has been so, positive while it is, as Ikemen-GO reads a key: 1
    /// on the tick it becomes so.
    ///
    /// - A direction, exactly: the least of how long its directions are held and how long every
    ///   other direction is let go. So `F` becomes so when forward is pressed with nothing
    ///   else, and when down is let go of down-forward.
    /// - `$` and a direction: while its directions are held, how long ago any direction
    ///   changed.
    /// - `~` and a direction, exactly: the way back from its exact state, once none of its
    ///   directions was pressed on this tick. So `~D` is let go when down goes to down-forward,
    ///   to nothing, or down-back to down-forward.
    /// - `~$` and a direction: how long its directions have been let go, or, while they are
    ///   still held, how long ago another direction changed.
    /// - `N`: how long no direction has been held; `~N`, how long one has. `$N`: how long ago
    ///   any key changed.
    /// - A button: how long it is held; `~` and a button, how long it has been let go once it
    ///   is.
    pub(crate) fn state(&self, buffer: &InputBuffer) -> i32 {
        match self.key {
            CommandKey::Button(button) => {
                let key = key_of(button);
                let time = buffer.time(key);
                if !self.release {
                    time
                } else if time < 0 || buffer.time_before(key) > 0 {
                    -time
                } else {
                    0
                }
            }
            CommandKey::Neutral if self.any_direction => since_any_change(buffer),
            CommandKey::Neutral => {
                let time = buffer.time(NEUTRAL);
                if self.release {
                    -time
                } else {
                    time
                }
            }
            CommandKey::Directions(directions) => match (self.release, self.any_direction) {
                (false, false) => exactly(directions, buffer),
                (false, true) => {
                    if all_held(directions, buffer) {
                        least_of(DIRECTIONS, buffer, |time| time.abs())
                    } else {
                        0
                    }
                }
                (true, false) => {
                    if none_pressed_now(directions, buffer) {
                        -exactly(directions, buffer)
                    } else {
                        0
                    }
                }
                (true, true) => {
                    if !none_pressed_now(directions, buffer) {
                        0
                    } else if directions_of(directions).any(|key| buffer.time(key) < 0) {
                        -least_of(directions, buffer, |time| time)
                    } else {
                        least_of(DIRECTIONS.difference(directions), buffer, |time| time.abs())
                    }
                }
            },
        }
    }

    /// How long it was held, or let go, for its charge, as Ikemen-GO counts it: what was held
    /// on the tick before for a key let go, and for `~` and an exact direction, ignoring other
    /// directions pressed on this very tick, so that forward to down-forward still lets go of a
    /// forward held long.
    fn charge_state(&self, buffer: &InputBuffer) -> i32 {
        match self.key {
            CommandKey::Button(button) if self.release => buffer.time_before(key_of(button)),
            CommandKey::Button(button) => buffer.time(key_of(button)),
            // Ikemen-GO gives `$N` no charge.
            CommandKey::Neutral if self.any_direction => 0,
            CommandKey::Neutral if self.release => buffer.time_before(NEUTRAL),
            CommandKey::Neutral => buffer.time(NEUTRAL),
            CommandKey::Directions(directions) => match (self.release, self.any_direction) {
                (false, true) => least_of(directions, buffer, |time| time),
                (true, true) => least_of_before(directions, buffer),
                (false, false) => exactly(directions, buffer).max(0),
                (true, false) => {
                    let others = directions_of(DIRECTIONS.difference(directions))
                        .map(|key| buffer.time(key))
                        .filter(|time| *time != ENTERED_NOW)
                        .max();
                    // With every other direction pressed on this tick, nothing stands against it.
                    let against = others.map_or(i32::MAX, |most| most.saturating_neg());
                    against.min(least_of_before(directions, buffer)).max(0)
                }
            },
        }
    }
}

/// The place among the keys timed of the one button of `button`.
fn key_of(button: ButtonSet) -> usize {
    button.bits().trailing_zeros() as usize
}

/// The places among the keys timed of the directions of `directions`.
fn directions_of(directions: ButtonSet) -> impl Iterator<Item = usize> {
    DIRECTION_KEYS
        .into_iter()
        .filter(move |direction| directions.contains(*direction))
        .map(PlayerButton::index)
}

/// The least of what `measure` makes of the time of each direction of `directions`.
fn least_of(directions: ButtonSet, buffer: &InputBuffer, measure: impl Fn(i32) -> i32) -> i32 {
    directions_of(directions)
        .map(|key| measure(buffer.time(key)))
        .min()
        .unwrap_or(0)
}

/// The least time, on the tick before, of the directions of `directions`.
fn least_of_before(directions: ButtonSet, buffer: &InputBuffer) -> i32 {
    directions_of(directions)
        .map(|key| buffer.time_before(key))
        .min()
        .unwrap_or(0)
}

/// How long `directions` have been held and nothing else, or let go of, as a negative number.
fn exactly(directions: ButtonSet, buffer: &InputBuffer) -> i32 {
    let held = least_of(directions, buffer, |time| time);
    let others = directions_of(DIRECTIONS.difference(directions)).map(|key| buffer.time(key));
    let against = others.max().map_or(i32::MAX, i32::saturating_neg);
    held.min(against)
}

fn all_held(directions: ButtonSet, buffer: &InputBuffer) -> bool {
    directions_of(directions).all(|key| buffer.time(key) > 0)
}

/// Whether none of `directions` was pressed on this tick: each is let go, or was held on the
/// tick before.
fn none_pressed_now(directions: ButtonSet, buffer: &InputBuffer) -> bool {
    directions_of(directions).all(|key| buffer.time(key) < 0 || buffer.time_before(key) > 0)
}

/// How long ago any direction or button changed.
fn since_any_change(buffer: &InputBuffer) -> i32 {
    let directions = DIRECTION_KEYS.into_iter();
    let keys = directions.chain(ATTACK_BUTTONS).map(PlayerButton::index);
    keys.map(|key| buffer.time(key).saturating_abs()).min().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    const D: PlayerButton = PlayerButton::Down;
    const B: PlayerButton = PlayerButton::Left;
    const F: PlayerButton = PlayerButton::Right;

    fn direction(directions: &[PlayerButton], release: bool, any_direction: bool) -> StepKey {
        StepKey {
            any_direction,
            ..StepKey::plain(CommandKey::Directions(set(directions)), release)
        }
    }

    /// Whether `key` is met on the tick the held go from `before` to `now`.
    fn met_going(key: StepKey, before: &[PlayerButton], now: &[PlayerButton]) -> bool {
        key.is_met(&InputBuffer::changing(set(before), set(now)))
    }

    #[test]
    fn an_exact_direction_is_entered_by_whatever_leaves_it_alone() {
        let forward = direction(&[F], false, false);
        assert!(met_going(forward, &[], &[F]));
        assert!(met_going(forward, &[D, F], &[F]), "down let go of down-forward");
        assert!(!met_going(forward, &[D], &[D, F]), "down still held");
        assert!(!met_going(forward, &[F], &[F]), "nothing changed");
        let any_forward = direction(&[F], false, true);
        assert!(met_going(any_forward, &[D], &[D, F]));
        assert!(
            met_going(any_forward, &[D, F], &[F]),
            "a change among those with forward"
        );
        assert!(!met_going(any_forward, &[F], &[]), "a release is no press");
    }

    #[test]
    fn letting_go_of_a_direction_is_read_as_ikemen_go_reads_it() {
        let down = direction(&[D], true, false);
        assert!(met_going(down, &[D], &[D, F]), "down to down-forward lets go of down");
        assert!(met_going(down, &[D, B], &[]), "down-back to nothing");
        assert!(met_going(down, &[D, B], &[D, F]), "down-back to down-forward");
        assert!(!met_going(down, &[D, F], &[F]), "forward stays held");
        let back = direction(&[B], true, false);
        assert!(met_going(back, &[D, B], &[]));
        let any_down = direction(&[D], true, true);
        assert!(met_going(any_down, &[D, F], &[F]));
        assert!(met_going(any_down, &[D], &[D, F]), "still held, another changed");
        assert!(!met_going(any_down, &[], &[D]));
    }

    #[test]
    fn buttons_and_neutral_are_pressed_and_let_go() {
        let x = CommandKey::button(PlayerButton::X);
        assert!(met_going(StepKey::plain(x, false), &[], &[PlayerButton::X]));
        assert!(met_going(StepKey::plain(x, true), &[PlayerButton::X], &[]));
        assert!(!met_going(StepKey::plain(x, true), &[], &[]));
        let neutral = StepKey::plain(CommandKey::Neutral, false);
        assert!(met_going(neutral, &[D], &[PlayerButton::X]), "every direction let go");
        assert!(met_going(StepKey::plain(CommandKey::Neutral, true), &[], &[D]));
        let any_change = StepKey {
            any_direction: true,
            ..neutral
        };
        assert!(met_going(any_change, &[], &[PlayerButton::X]));
        assert!(!met_going(any_change, &[D], &[D]));
    }

    #[test]
    fn a_charge_counts_what_was_held_before_it_was_let_go() {
        let charged_back = StepKey {
            charge: 30,
            ..direction(&[B], true, true)
        };
        let mut buffer = InputBuffer::NOTHING_HELD;
        for tick in 0..30 {
            buffer.update(set(&[B]), tick);
        }
        let mut down_added = buffer;
        down_added.update(set(&[D, B]), 30);
        assert!(
            charged_back.is_met(&down_added),
            "down added to a held back keeps its charge"
        );
        buffer.update(ButtonSet::EMPTY, 30);
        assert!(charged_back.is_met(&buffer));
        let mut short = InputBuffer::NOTHING_HELD;
        for tick in 0..29 {
            short.update(set(&[B]), tick);
        }
        short.update(ButtonSet::EMPTY, 29);
        assert!(!charged_back.is_met(&short), "held 29 ticks");
        let charged_forward = StepKey {
            charge: 10,
            ..direction(&[F], true, false)
        };
        let mut rolled = InputBuffer::NOTHING_HELD;
        for tick in 0..10 {
            rolled.update(set(&[F]), tick);
        }
        rolled.update(set(&[D, F]), 10);
        assert!(
            charged_forward.is_met(&rolled),
            "forward to down-forward keeps forward's charge"
        );
    }
}
