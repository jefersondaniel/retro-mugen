//! [`CommandStep`]: one step of a command, turned into data.

use mugen_input::ButtonSet;

use crate::input_buffer::{InputBuffer, DIRECTIONS};
use crate::step_key::{CommandKey, StepKey, ATTACK_BUTTONS};
use crate::written_command::WrittenStep;

/// Nothing else may happen between it and the step before.
const STRICT: u16 = 1 << 0;
/// The step after it may be entered on the same tick as it.
const CHAINS_TO_NEXT: u16 = 1 << 1;
/// Every key of it is held (`/`), rather than pressed or let go.
const HOLDS: u16 = 1 << 2;

/// The exact directions a `>` step's check looks at, as Ikemen-GO looks at them: each
/// direction and each diagonal.
const CHECKED_DIRECTIONS: [ButtonSet; 8] = {
    use mugen_input::PlayerButton::{Down, Left, Right, Up};
    let up = ButtonSet::EMPTY.with(Up);
    let down = ButtonSet::EMPTY.with(Down);
    [
        up,
        down,
        ButtonSet::EMPTY.with(Left),
        ButtonSet::EMPTY.with(Right),
        up.with(Left),
        up.with(Right),
        down.with(Left),
        down.with(Right),
    ]
};

/// One step: where its keys are among those of its [`CommandList`](crate::CommandList), and
/// what it asks of whoever holds the buttons, worked out once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CommandStep {
    first_key: u32,
    key_count: u16,
    flags: u16,
    shape: StepShape,
}

/// What a step asks of whoever holds the buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum StepShape {
    /// Nothing a person holds is sure to make it.
    Never,
    /// These buttons start being held.
    Press(ButtonSet),
    /// These buttons are let go, after being held for at least `held_for` ticks.
    Release { buttons: ButtonSet, held_for: u16 },
    /// Every button of `all` is held and none of `none`. One that is not the last step of a
    /// command is met on any tick it is held after the step before. A blank step is one of
    /// these with both empty: it is met whatever is held.
    Held { all: ButtonSet, none: ButtonSet },
}

impl CommandStep {
    /// The step `written`, its keys put after those of `keys`.
    ///
    /// Follows Ikemen-GO, where every key of a step is met on its own and all of them on one
    /// tick: so `F+x` is forward becoming the only direction held as x is pressed, `D+F` is
    /// never met, as down and forward each ask that the other isn't held, and `~a+b` is a let
    /// go of as b is pressed (`~a+~b` lets go of both). `N` is every direction let go, `~N` a
    /// direction pressed from none, and `$N` any key changing. A held step (`/`) is met while
    /// every key of it is held, its directions exactly unless `$` says otherwise, and `/~x`
    /// while x is not held.
    pub(crate) fn from_written(written: &WrittenStep, keys: &mut Vec<StepKey>) -> Self {
        let first_key = keys.len() as u32;
        keys.extend_from_slice(&written.keys);
        let mut flags = 0;
        if written.strict {
            flags |= STRICT;
        }
        if !written.keys.is_empty() && written.keys.iter().all(|key| key.hold) {
            flags |= HOLDS;
        }
        Self {
            first_key,
            key_count: written.keys.len() as u16,
            flags,
            shape: shape_of(&written.keys),
        }
    }

    /// Its keys, out of those of its list.
    #[inline]
    pub(crate) fn keys<'a>(&self, keys: &'a [StepKey]) -> &'a [StepKey] {
        let first = self.first_key as usize;
        &keys[first..first + self.key_count as usize]
    }

    /// What the step asks of whoever holds the buttons, for something that works out what to
    /// hold to enter a command.
    pub(crate) fn shape(&self) -> StepShape {
        self.shape
    }

    /// The step with `next` known to come after it: whether `next` may be entered on the same
    /// tick as it. Follows Ikemen-GO: only when `next` holds nothing, this step names no
    /// button, the two name no key in common, and either `next` presses a button or this step
    /// lets go of a direction and `next` has a key that doesn't. So `~D, DF` and `F, x` may be
    /// entered on one tick, and `D, DF` or `F, ~F` may not.
    pub(crate) fn chaining_to(self, next: &CommandStep, keys: &[StepKey]) -> Self {
        let (own, after) = (self.keys(keys), next.keys(keys));
        let lets_go_of_a_direction = |key: &StepKey| key.release && key.names_a_direction();
        let chains = !after.iter().any(|key| key.hold)
            && !own.iter().any(StepKey::names_a_button)
            && !own.iter().any(|key| after.iter().any(|other| other.key == key.key))
            && (after.iter().any(|key| key.names_a_button() && !key.release)
                || own.iter().any(lets_go_of_a_direction) && !after.iter().all(lets_go_of_a_direction));
        Self {
            flags: if chains {
                self.flags | CHAINS_TO_NEXT
            } else {
                self.flags & !CHAINS_TO_NEXT
            },
            ..self
        }
    }

    /// Whether the step after it may be entered on the same tick as it.
    #[inline]
    pub(crate) fn chains_to_next(&self) -> bool {
        self.flags & CHAINS_TO_NEXT != 0
    }

    #[inline]
    pub(crate) fn is_strict(&self) -> bool {
        self.flags & STRICT != 0
    }

    /// Whether every key of it is held (`/`): it is met on any tick they are, with no change.
    #[inline]
    pub(crate) fn holds(&self) -> bool {
        self.flags & HOLDS != 0
    }

    /// Whether it was written blank, with no key: it is met on any tick, with no change.
    #[inline]
    pub(crate) fn is_blank(&self) -> bool {
        self.key_count == 0
    }

    /// Whether a tick that changes nothing may still meet it: it holds, or is blank.
    #[inline]
    pub(crate) fn met_without_change(&self) -> bool {
        self.holds() || self.is_blank()
    }

    /// The longest any key of it asks to have been held, or let go.
    pub(crate) fn longest_charge(&self, keys: &[StepKey]) -> u16 {
        self.keys(keys).iter().map(|key| key.charge).max().unwrap_or(0)
    }

    /// Whether `buffer` meets every key of it on its tick.
    #[inline]
    pub(crate) fn is_met(&self, keys: &[StepKey], buffer: &InputBuffer) -> bool {
        self.keys(keys).iter().all(|key| key.is_met(buffer))
    }

    /// Whether, on `buffer`'s tick, a key other than this step's, or those of `previous`, is
    /// pressed or let go, which a `>` step doesn't allow. Follows Ikemen-GO, which looks at each
    /// exact direction and diagonal and at each button, and allows a key the step itself
    /// presses or lets go of. `previous` is the step before it when that was entered on this
    /// very tick: our own rule lets its keys change too, as Ikemen-GO, counting them, leaves no
    /// way to enter a `>` step chained to the one before it, such as `F, >x`.
    pub(crate) fn changes_besides(
        &self,
        previous: Option<&CommandStep>,
        keys: &[StepKey],
        buffer: &InputBuffer,
    ) -> bool {
        let own = self.keys(keys);
        let before = previous.map_or(&[][..], |previous| previous.keys(keys));
        let allowed = |key: CommandKey, release: bool| {
            own.iter()
                .chain(before)
                .any(|named| named.key == key && named.release == release)
        };
        let directions = CHECKED_DIRECTIONS.into_iter().map(CommandKey::Directions);
        let buttons = ATTACK_BUTTONS.into_iter().map(CommandKey::button);
        directions.chain(buttons).any(|key| {
            if StepKey::plain(key, false).state(buffer) == 1 {
                !allowed(key, false)
            } else {
                StepKey::plain(key, true).state(buffer) == 1 && !allowed(key, true)
            }
        })
    }

    /// Whether going from holding `within` less `pressed`, and `released`, to holding `within`,
    /// each for long, may make this step: every key read as the matcher reads it on that tick,
    /// with a charge taken as long enough and `>` left to the matcher, which needs what came
    /// before.
    #[inline]
    pub(crate) fn may_be_made_of(
        &self,
        keys: &[StepKey],
        within: ButtonSet,
        pressed: ButtonSet,
        released: ButtonSet,
    ) -> bool {
        let before = within.difference(pressed).union(released);
        self.is_met(keys, &InputBuffer::changing(before, within))
    }
}

/// What `keys` ask of whoever holds the buttons, as far as a press, a release or a hold of a
/// set of buttons says it: [`StepShape::Never`] for what none of them is, such as `N`, a
/// release with a press, or two directions together. No key at all, a blank step, holds
/// nothing in particular.
fn shape_of(keys: &[StepKey]) -> StepShape {
    let mut buttons = ButtonSet::EMPTY;
    let mut not_held = ButtonSet::EMPTY;
    let mut direction_keys = 0;
    let mut longest_charge = 0;
    for key in keys {
        let named = match key.key {
            CommandKey::Directions(directions) => {
                direction_keys += 1;
                if key.hold && !key.release && !key.any_direction {
                    not_held = not_held.union(DIRECTIONS.difference(directions));
                }
                directions
            }
            CommandKey::Neutral if key.hold && !key.release && !key.any_direction => {
                not_held = not_held.union(DIRECTIONS);
                ButtonSet::EMPTY
            }
            CommandKey::Neutral => return StepShape::Never,
            CommandKey::Button(button) => button,
        };
        if key.hold && key.release {
            not_held = not_held.union(named);
        } else {
            buttons = buttons.union(named);
        }
        longest_charge = longest_charge.max(key.charge);
    }
    let holds = keys.iter().all(|key| key.hold);
    let releases = keys.iter().all(|key| key.release);
    let presses = keys.iter().all(|key| !key.release);
    if holds {
        if buttons.contains_any(not_held) {
            StepShape::Never
        } else {
            StepShape::Held {
                all: buttons,
                none: not_held,
            }
        }
    } else if direction_keys > 1 || buttons.is_empty() {
        StepShape::Never
    } else if releases {
        StepShape::Release {
            buttons,
            held_for: longest_charge,
        }
    } else if presses {
        StepShape::Press(buttons)
    } else {
        StepShape::Never
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::PlayerButton;

    use super::*;
    use crate::written_command::{read_steps, ButtonNames};

    /// The steps of `written`, chained, with their keys.
    fn steps(written: &str) -> (Vec<CommandStep>, Vec<StepKey>) {
        let names = ButtonNames::from_text(&mugen_text::TextFile::parse(""), mugen_text::NO_LANGUAGE);
        let mut keys = Vec::new();
        let mut steps: Vec<CommandStep> = read_steps(written, &names)
            .unwrap()
            .iter()
            .map(|step| CommandStep::from_written(step, &mut keys))
            .collect();
        for index in 1..steps.len() {
            steps[index - 1] = steps[index - 1].chaining_to(&steps[index], &keys);
        }
        (steps, keys)
    }

    fn set(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    #[test]
    fn steps_chain_as_ikemen_go_lets_them() {
        let chains = |written: &str| steps(written).0[0].chains_to_next();
        assert!(chains("F, x"), "a direction to a button");
        assert!(chains("~D, DF"), "a direction let go of to another");
        assert!(chains("/DB, a"), "a held direction to a button");
        assert!(!chains("x, y"), "a button to anything");
        assert!(!chains("D, DF"), "a direction pressed to another");
        assert!(!chains("F, ~F"), "the same key");
        assert!(!chains("x, /F"), "anything to a hold");
        assert!(!chains("~D, ~F"), "a direction let go of to another let go of");
    }

    #[test]
    fn shapes_say_what_to_hold() {
        let shape = |written: &str| steps(written).0[0].shape();
        let x = set(&[PlayerButton::X]);
        let forward = set(&[PlayerButton::Right]);
        assert_eq!(shape("x"), StepShape::Press(x));
        assert_eq!(shape("F+x"), StepShape::Press(forward.union(x)));
        assert_eq!(
            shape("~20x"),
            StepShape::Release {
                buttons: x,
                held_for: 20
            }
        );
        assert_eq!(
            shape("/F"),
            StepShape::Held {
                all: forward,
                none: DIRECTIONS.difference(forward)
            }
        );
        assert_eq!(
            shape("/$F+x"),
            StepShape::Held {
                all: forward.union(x),
                none: ButtonSet::EMPTY
            }
        );
        for never in ["D+F", "N", "~a+b", "$N"] {
            assert_eq!(shape(never), StepShape::Never, "{never}");
        }
        let blank = steps(", x").0[0];
        assert!(blank.is_blank() && blank.met_without_change() && !blank.holds());
        assert_eq!(
            blank.shape(),
            StepShape::Held {
                all: ButtonSet::EMPTY,
                none: ButtonSet::EMPTY
            },
            "a blank step is met whatever is held"
        );
    }

    /// Follows Ikemen-GO, where a step with no key is read as any other: it chains to a step
    /// that presses a button, and nothing chains to it.
    #[test]
    fn a_blank_step_chains_as_ikemen_go_lets_it() {
        let chains = |written: &str, index: usize| steps(written).0[index].chains_to_next();
        assert!(chains(", x", 0), "to a button");
        assert!(chains("x, , y", 1), "to a button");
        assert!(!chains(", F", 0), "to a direction");
        assert!(!chains(", ~D", 0), "to a direction let go of");
        assert!(!chains(", /x", 0), "to a hold");
        assert!(!chains("x, ", 0), "a button to it");
        assert!(!chains("F, ", 0), "a direction to it");
        assert!(!chains("~D, ", 0), "a direction let go of to it");
    }

    #[test]
    fn a_change_of_held_buttons_may_make_a_step_as_the_matcher_reads_it() {
        let (steps_read, keys) = steps("F+x");
        let both = set(&[PlayerButton::Right, PlayerButton::X]);
        assert!(steps_read[0].may_be_made_of(&keys, both, both, ButtonSet::EMPTY));
        let forward_held = set(&[PlayerButton::X]);
        assert!(!steps_read[0].may_be_made_of(&keys, both, forward_held, ButtonSet::EMPTY));
        let (released, keys) = steps("~D");
        let down_forward = set(&[PlayerButton::Down, PlayerButton::Right]);
        let forward = set(&[PlayerButton::Right]);
        assert!(released[0].may_be_made_of(&keys, down_forward, forward, ButtonSet::EMPTY));
        assert!(!released[0].may_be_made_of(&keys, forward, ButtonSet::EMPTY, set(&[PlayerButton::Down])));
    }
}
