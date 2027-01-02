//! How far a player has gone through a command, tick by tick: what a [`CommandState`] and a
//! [`NamesReading`] both keep of each command with steps.
//!
//! [`CommandState`]: crate::CommandState
//! [`NamesReading`]: crate::NamesReading

use crate::command_list::SequenceCommand;
use crate::input_buffer::InputBuffer;
use crate::CommandList;

/// No motion has reached this step.
pub(crate) const NOT_ENTERED: u32 = u32::MAX;

/// Whether this tick completes `command`. Each matched step keeps the start of the motion
/// that reached it. A second attempt can catch up, but can't give the first one more time.
/// For example, in `~D, DF, F, x` a second release of down doesn't renew the earlier forward.
///
/// As in Ikemen-GO, only holds and blank steps can advance without a button change, so a
/// command without either can skip those ticks. Expire its steps when it is next read.
///
/// The comments in the stock command file call `time` the "time allowed to do the command", so
/// the whole command has to fit in it. In [Ikemen-GO] each new first step restarts one clock for
/// the command, which can then take longer than its time. Here each attempt has its own
/// deadline, as observed in M.U.G.E.N 1.1.
///
/// `latest_start` just lets us skip checking each step when all attempts have expired or
/// none have started.
///
/// [Ikemen-GO]: https://github.com/ikemen-engine/Ikemen-GO/blob/v1.0.0/src/input.go#L2562-L2596
pub(crate) fn read_command(
    list: &CommandList,
    command: &SequenceCommand,
    buffer: &InputBuffer,
    tick: u32,
    latest_start: &mut u32,
    motion_starts: &mut [u32],
) -> bool {
    let time = i64::from(command.time);
    if *latest_start != NOT_ENTERED {
        let elapsed = i64::from(tick) - i64::from(*latest_start);
        if elapsed > time {
            // It was over at the end of an earlier tick.
            start_over(latest_start, motion_starts);
        } else {
            for start in motion_starts.iter_mut() {
                if *start != NOT_ENTERED && i64::from(tick) - i64::from(*start) > time {
                    *start = NOT_ENTERED;
                }
            }
        }
    }
    // Chained steps are consecutive in step_order_of. A strict step allows the changes
    // that entered its predecessor on this tick, regardless of when the motion started.
    // Any other change ends the attempt waiting for it, and leaves one already past it alone.
    let mut last_match = None;
    let steps = list.steps_of(command);
    for &index in list.step_order_of(command) {
        let index = index as usize;
        if index > 0 && motion_starts[index - 1] == NOT_ENTERED {
            continue;
        }
        let step = &steps[index];
        let mut met = step.is_met(&list.keys, buffer);
        if step.is_strict() && index > 0 {
            let previous = &steps[index - 1];
            let previous_now = (last_match == Some(index - 1)).then_some(previous);
            if step.changes_besides(previous_now, &list.keys, buffer) {
                met = false;
                motion_starts[index - 1] = NOT_ENTERED;
            }
        }
        if met {
            if index + 1 == steps.len() {
                start_over(latest_start, motion_starts);
                return true;
            }
            last_match = Some(index);
            if index == 0 {
                *latest_start = tick;
                motion_starts[index] = tick;
            } else {
                motion_starts[index] = motion_starts[index - 1];
                motion_starts[index - 1] = NOT_ENTERED;
            }
        }
    }
    // The last tick still counts. Only discard unfinished attempts after checking it.
    if *latest_start != NOT_ENTERED && i64::from(tick) - i64::from(*latest_start) >= time {
        start_over(latest_start, motion_starts);
    }
    false
}

/// Forgets every step entered.
#[inline]
pub(crate) fn start_over(latest_start: &mut u32, motion_starts: &mut [u32]) {
    *latest_start = NOT_ENTERED;
    motion_starts.fill(NOT_ENTERED);
}
