//! How far a player has gone through a command, tick by tick: what a [`CommandState`] and a
//! [`NamesReading`] both keep of each command with steps.
//!
//! [`CommandState`]: crate::CommandState
//! [`NamesReading`]: crate::NamesReading

use crate::command_list::SequenceCommand;
use crate::input_buffer::InputBuffer;
use crate::CommandList;

/// What a step's entry tick, and a command's start, are while it hasn't been entered.
pub(crate) const NOT_ENTERED: u32 = u32::MAX;

/// One tick of `command`, which has gone as far as `started_on` and `entered_on` say: the tick
/// its first step was last entered on, which its time runs from, and the tick each step was
/// entered on. Whether its last step was entered on this tick, which leaves it to start over.
///
/// Follows Ikemen-GO's reading of a command, which a tick that changes no button can only take
/// further through a step that holds or is blank: so a command with no such step can be left
/// unread on such a tick, and what its time took away is taken here the next time it is read.
/// - A step is entered on a tick that meets it after the step before it was entered: on a later
///   tick, steps being tried from the last to the first, or on the same one where they chain
///   ([`CommandList::step_order_of`]). Entering it forgets the step before, so the presses that
///   entered a command can't enter it again.
/// - A command's time runs from the last tick its first step was entered on: once it is over
///   with the last step not entered, it starts over. Each step entered is also forgotten once it
///   is older than that time, as Ikemen-GO's own time for each step is when a file gives none.
/// - A `>` step ([`CommandStep::changes_besides`]) is not entered, and the step before it is
///   forgotten, on a tick another key changes while it waits.
///
/// [`CommandStep::changes_besides`]: crate::command_step::CommandStep::changes_besides
pub(crate) fn read_command(
    list: &CommandList,
    command: &SequenceCommand,
    buffer: &InputBuffer,
    tick: u32,
    started_on: &mut u32,
    entered_on: &mut [u32],
) -> bool {
    let time = i64::from(command.time);
    if *started_on != NOT_ENTERED {
        let elapsed = i64::from(tick) - i64::from(*started_on);
        if elapsed > time {
            // It was over at the end of an earlier tick.
            start_over(started_on, entered_on);
        } else if time > 0 {
            let mut any_entered = false;
            for entered in entered_on.iter_mut().filter(|entered| **entered != NOT_ENTERED) {
                if i64::from(tick) - i64::from(*entered) > time {
                    *entered = NOT_ENTERED;
                } else {
                    any_entered = true;
                }
            }
            if !any_entered {
                start_over(started_on, entered_on);
            }
        }
    }
    let steps = list.steps_of(command);
    for &index in list.step_order_of(command) {
        let index = index as usize;
        if index > 0 && entered_on[index - 1] == NOT_ENTERED {
            continue;
        }
        let step = &steps[index];
        let mut met = step.is_met(&list.keys, buffer);
        if step.is_strict() && index > 0 && entered_on[index] == NOT_ENTERED {
            let previous = &steps[index - 1];
            let previous_now = (entered_on[index - 1] == tick).then_some(previous);
            if step.changes_besides(previous_now, &list.keys, buffer) {
                met = false;
                entered_on[index - 1] = NOT_ENTERED;
            }
        }
        if met {
            entered_on[index] = tick;
            if index > 0 {
                entered_on[index - 1] = NOT_ENTERED;
            } else {
                *started_on = tick;
            }
        }
    }
    let done = entered_on.last().is_some_and(|entered| *entered == tick);
    let time_left = *started_on != NOT_ENTERED && i64::from(tick) - i64::from(*started_on) < time;
    if done || !time_left {
        start_over(started_on, entered_on);
    }
    done
}

/// Forgets every step entered.
#[inline]
pub(crate) fn start_over(started_on: &mut u32, entered_on: &mut [u32]) {
    *started_on = NOT_ENTERED;
    entered_on.fill(NOT_ENTERED);
}
