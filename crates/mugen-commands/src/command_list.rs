//! [`CommandList`]: the commands of a character's `.cmd` file.

use mugen_text::{TextFile, ValueSource};

use crate::command_step::CommandStep;
use crate::step_key::StepKey;
use crate::written_command::{read_steps, ButtonNames, WrittenStep};

const COMMAND_SECTION: &str = "Command";
const DEFAULTS_SECTION: &str = "Defaults";
/// What `command.time` is when nothing says.
const DEFAULT_TIME: i32 = 15;
/// What `command.buffer.time` is when nothing says.
const DEFAULT_BUFFER_TIME: i32 = 1;
const LEAST_DEFAULT_TIME: i32 = 1;
const LEAST_DEFAULT_BUFFER_TIME: i32 = 1;
const MOST_BUFFER_TIME: i32 = 30;
/// The least a command's own `buffer.time` is read as. Follows Ikemen-GO, which sets no most.
const LEAST_BUFFER_TIME: i32 = 1;
/// How long a command that only holds stays true once done: the tick it is held. The
/// documentation's own words for `buffer.time`.
pub(crate) const HOLD_BUFFER_TIME: i32 = 1;

/// A command with steps to go through: one of more steps, or one that isn't a hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct SequenceCommand {
    pub first_step: u32,
    pub step_count: u16,
    pub name: u16,
    pub time: i32,
    pub buffer_time: i32,
    /// A step of it holds or is blank, which a tick that changes nothing can still meet.
    pub met_without_change: bool,
}

/// A command of one step that only holds, such as `/$F`: true on every tick its keys are held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct HoldCommand {
    pub step: CommandStep,
    pub name: u16,
    /// Its name has commands with steps too, which it starts over when it is true.
    pub shares_its_name: bool,
}

/// The names a `.cmd` file gives to what a player does with the buttons, each with one or more
/// commands, any of which makes it true.
///
/// It is flat, in the file's order.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CommandList {
    names: Vec<String>,
    pub(crate) sequences: Vec<SequenceCommand>,
    pub(crate) steps: Vec<CommandStep>,
    /// The order the steps of each of `sequences` are tried in on a tick, as their places in
    /// it, laid out as `steps` is.
    pub(crate) step_order: Vec<u16>,
    /// The keys of every step.
    pub(crate) keys: Vec<StepKey>,
    pub(crate) holds: Vec<HoldCommand>,
    /// The places in `sequences` of those with a step that a tick that changes nothing can
    /// still meet: one that holds, or a blank one.
    pub(crate) read_without_change: Vec<u16>,
}

impl CommandList {
    /// Reads each `[Command]`. One with no name, or that can't be read, is skipped, but what it
    /// names still exists so state code asking for it reads false. `[Defaults]` and `[Remap]` are
    /// `[<language>.Defaults]` and `[<language>.Remap]` where the file has them; the commands,
    /// read in file order, are never replaced.
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let defaults = text.localized_section_or_empty(DEFAULTS_SECTION, language);
        let default_time = defaults.get_or("command.time", DEFAULT_TIME).max(LEAST_DEFAULT_TIME);
        let default_buffer_time = defaults
            .get_or("command.buffer.time", DEFAULT_BUFFER_TIME)
            .clamp(LEAST_DEFAULT_BUFFER_TIME, MOST_BUFFER_TIME);
        let button_names = ButtonNames::from_text(text, language);
        let mut list = Self::default();
        for section in text.sections_named(COMMAND_SECTION) {
            let Some(name) = section.text("name") else {
                continue;
            };
            let name = list.number_of(name);
            let Some(steps) = section
                .text("command")
                .and_then(|written| read_steps(written, &button_names))
            else {
                continue;
            };
            let time = section.get_or("time", default_time);
            // Follows Ikemen-GO: below one it is one, so a command always stays true for the
            // tick it is done, and there is no most.
            let buffer_time = section
                .get_or("buffer.time", default_buffer_time)
                .max(LEAST_BUFFER_TIME);
            list.add(name, &steps, time, buffer_time);
        }
        for hold in &mut list.holds {
            hold.shares_its_name = list.sequences.iter().any(|command| command.name == hold.name);
        }
        list
    }

    fn number_of(&mut self, name: &str) -> u16 {
        let number = self.names.iter().position(|known| known == name).unwrap_or_else(|| {
            self.names.push(name.to_string());
            self.names.len() - 1
        });
        number as u16
    }

    /// Stores a command. Follows Ikemen-GO: one whose every key is held (`/`), its blank steps
    /// asking for none, is hold-only and stays true one tick at a time, whatever its
    /// `buffer.time`; one of a single such step is kept apart, as it has nothing to remember
    /// from tick to tick. A command ending in a hold is one like any other: its hold is met on
    /// any tick after the step before, so `x, /F` with forward held is true on the tick after x,
    /// as `x,` is.
    fn add(&mut self, name: u16, written: &[WrittenStep], time: i32, buffer_time: i32) {
        let mut steps: Vec<CommandStep> = written
            .iter()
            .map(|step| CommandStep::from_written(step, &mut self.keys))
            .collect();
        for index in 1..steps.len() {
            steps[index - 1] = steps[index - 1].chaining_to(&steps[index], &self.keys);
        }
        let hold_only = steps.iter().all(CommandStep::met_without_change);
        if let ([step], true) = (steps.as_slice(), hold_only) {
            self.holds.push(HoldCommand {
                step: *step,
                name,
                shares_its_name: false,
            });
            return;
        }
        let met_without_change = steps.iter().any(CommandStep::met_without_change);
        if met_without_change {
            self.read_without_change.push(self.sequences.len() as u16);
        }
        self.sequences.push(SequenceCommand {
            first_step: self.steps.len() as u32,
            step_count: steps.len() as u16,
            name,
            time,
            buffer_time: if hold_only { HOLD_BUFFER_TIME } else { buffer_time },
            met_without_change,
        });
        self.step_order.extend(step_order(&steps));
        self.steps.extend(steps);
    }

    /// Every name, whose place here is its number.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// How many commands it has, with those of a name counted apart.
    pub fn command_count(&self) -> usize {
        self.sequences.len() + self.holds.len()
    }

    pub(crate) fn steps_of(&self, command: &SequenceCommand) -> &[CommandStep] {
        let first = command.first_step as usize;
        &self.steps[first..first + command.step_count as usize]
    }

    /// The order `command`'s steps are tried in on a tick, as their places in it.
    pub(crate) fn step_order_of(&self, command: &SequenceCommand) -> &[u16] {
        let first = command.first_step as usize;
        &self.step_order[first..first + command.step_count as usize]
    }
}

/// The order a command's steps are tried in on a tick. Follows Ikemen-GO: from the last to the
/// first, so that one change enters one step only, but a run of steps that chain on one tick
/// ([`CommandStep::chains_to_next`]) from its first to its last, so that one change can enter
/// all of them.
fn step_order(steps: &[CommandStep]) -> Vec<u16> {
    let mut order = Vec::with_capacity(steps.len());
    let mut end = steps.len();
    while end > 0 {
        let mut start = end - 1;
        while start > 0 && steps[start - 1].chains_to_next() {
            start -= 1;
        }
        order.extend((start..end).map(|index| index as u16));
        end = start;
    }
    order
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    fn list(text: &str) -> CommandList {
        CommandList::from_text(&TextFile::parse(text), mugen_text::NO_LANGUAGE)
    }

    #[test]
    fn steps_are_tried_last_first_but_a_chained_run_first_to_last() {
        let read = list("[Command]\nname = \"c\"\ncommand = ~D, DF, F, x\n");
        assert_eq!(read.step_order_of(&read.sequences[0]), [2, 3, 0, 1]);
        let read = list("[Command]\nname = \"c\"\ncommand = x, y, z\n");
        assert_eq!(read.step_order_of(&read.sequences[0]), [2, 1, 0]);
    }

    #[test]
    fn a_command_that_only_holds_stays_true_a_tick_at_a_time() {
        let read = list(
            "[Defaults]\ncommand.buffer.time = 5\n[Command]\nname = \"h\"\ncommand = /F\n\
             [Command]\nname = \"two\"\ncommand = /D, /F\n[Command]\nname = \"h\"\ncommand = F, x\n",
        );
        assert_eq!(read.holds.len(), 1);
        assert!(read.holds[0].shares_its_name);
        assert_eq!(read.sequences[0].buffer_time, HOLD_BUFFER_TIME, "every step holds");
        assert!(read.sequences[0].met_without_change);
        assert_eq!(read.sequences[1].buffer_time, 5);
        assert_eq!(read.read_without_change, [0]);
    }

    /// Follows Ikemen-GO: a blank step asks for no key, so it doesn't keep a command that holds
    /// every key from being hold-only, and a tick that changes nothing may meet it.
    #[test]
    fn a_blank_step_is_read_on_a_tick_that_changes_nothing() {
        let read = list(
            "[Defaults]\ncommand.buffer.time = 5\n[Command]\nname = \"after\"\ncommand = x,\n\
             [Command]\nname = \"held\"\ncommand = /F,\n[Command]\nname = \"press\"\ncommand = x\n",
        );
        assert_eq!(read.holds.len(), 0, "two steps");
        assert_eq!(read.sequences[0].buffer_time, 5, "x is pressed");
        assert_eq!(read.sequences[1].buffer_time, HOLD_BUFFER_TIME, "every key holds");
        assert_eq!(read.read_without_change, [0, 1]);
        assert_eq!(read.step_order_of(&read.sequences[0]), [1, 0], "nothing chains to it");
        let read = list("[Command]\nname = \"c\"\ncommand = x,,y\n");
        assert_eq!(
            read.step_order_of(&read.sequences[0]),
            [1, 2, 0],
            "it chains to a button"
        );
    }
}
