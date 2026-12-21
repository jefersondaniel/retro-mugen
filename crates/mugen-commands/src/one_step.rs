//! The commands of a name that are each one step ([`OneStep`]), read for a
//! character's own markers: a press, a release, or what is held. Read at load; nothing a fight
//! runs depends on it.

use mugen_input::ButtonSet;

use crate::command_list::CommandList;
use crate::command_step::StepShape;

/// What a command of one step asks, its buttons forward and back as the player faces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OneStep {
    /// These buttons start being held.
    Press(ButtonSet),
    /// These buttons are let go.
    Release(ButtonSet),
    /// Every button of `all` held and none of `none`.
    Held { all: ButtonSet, none: ButtonSet },
    /// One of these at least held.
    HeldAnyOf(ButtonSet),
}

impl OneStep {
    /// Whether the step is true on a tick the hands go from holding `before` to holding `now`,
    /// both forward and back as the one hearing them faces. A press is true on the tick its
    /// buttons are all held and one of them wasn't; a release on the tick they are all let go.
    pub fn true_on(&self, before: ButtonSet, now: ButtonSet) -> bool {
        match *self {
            OneStep::Press(buttons) => now.contains_all(buttons) && !before.contains_all(buttons),
            OneStep::Release(buttons) => before.contains_all(buttons) && !now.contains_any(buttons),
            OneStep::Held { all, none } => now.contains_all(all) && !now.contains_any(none),
            OneStep::HeldAnyOf(buttons) => now.contains_any(buttons),
        }
    }

    /// Whether it stays true while what it asks goes on being held: a hold does, a press and a
    /// release are true on one tick.
    pub fn true_while_held(&self) -> bool {
        matches!(self, OneStep::Held { .. } | OneStep::HeldAnyOf(_))
    }
}

/// How many commands of one name are read as one step at most: more than a name has but rarely.
pub const MOST_ONE_STEPS: usize = 4;

/// The commands of a name read as one step each, and how long the longest stays true.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OneStepCommands {
    pub steps: [OneStep; MOST_ONE_STEPS],
    pub count: u8,
    /// The most ticks one of them stays true once done (`buffer.time`): one for a hold.
    pub true_for: u8,
}

impl CommandList {
    /// Every command of `name` as one step, where each of them is one: `None` where one has more
    /// steps, can never be made, or the name has none or more than [`MOST_ONE_STEPS`].
    pub fn one_steps_of(&self, name: u16) -> Option<OneStepCommands> {
        let mut read = OneStepCommands {
            steps: [OneStep::Press(ButtonSet::EMPTY); MOST_ONE_STEPS],
            count: 0,
            true_for: 0,
        };
        let mut add = |step: OneStep, true_for: i32| -> Option<()> {
            if read.count as usize == MOST_ONE_STEPS {
                return None;
            }
            read.steps[read.count as usize] = step;
            read.count += 1;
            read.true_for = read.true_for.max(true_for.clamp(1, u8::MAX as i32) as u8);
            Some(())
        };
        for command in self.sequences.iter().filter(|command| command.name == name) {
            let steps = self.steps_of(command);
            let [step] = steps else {
                return None;
            };
            let one = match step.shape() {
                StepShape::Never => return None,
                StepShape::Press(buttons) => OneStep::Press(buttons),
                StepShape::Release { buttons, .. } => OneStep::Release(buttons),
                StepShape::Held { all, none } => OneStep::Held { all, none },
            };
            add(one, command.buffer_time)?;
        }
        for hold in self.holds.iter().filter(|hold| hold.name == name) {
            let one = match hold.step.shape() {
                StepShape::Held { all, none } => OneStep::Held { all, none },
                _ => return None,
            };
            add(one, 1)?;
        }
        (read.count > 0).then_some(read)
    }

    /// The most ticks a command of one of `names` stays true once done (`buffer.time`).
    pub fn most_true_for(&self, names: &[u16]) -> u32 {
        let sequences = self
            .sequences
            .iter()
            .filter(|command| names.contains(&command.name))
            .map(|command| command.buffer_time.max(1) as u32);
        let holds = self.holds.iter().filter(|hold| names.contains(&hold.name)).map(|_| 1);
        sequences.chain(holds).max().unwrap_or(1)
    }
}
