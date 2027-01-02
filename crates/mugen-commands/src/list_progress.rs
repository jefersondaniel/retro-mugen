//! [`ListProgress`]: how far a player has gone through the commands of one list, tick by tick.

use crate::command_list::{SequenceCommand, HOLD_BUFFER_TIME};
use crate::command_progress::{read_command, start_over, NOT_ENTERED};
use crate::input_buffer::InputBuffer;
use crate::{CommandList, CommandRoom};

pub(crate) const BITS_PER_WORD: usize = u32::BITS as usize;
/// How much longer than its `buffer.time` a command done while the buffers are held stays
/// true, so that it is still true on the first tick after they are let go. Follows Ikemen-GO.
const HELD_BUFFER_EXTRA_TIME: i32 = 1;

/// How far a player has gone through each command of one list, and which of its names count
/// down. How much longer each name is true is kept by whoever holds it, one int to a name, and
/// handed to each tick.
#[derive(PartialEq, Eq, Debug, Default)]
pub(crate) struct ListProgress {
    /// For each command with steps of the list, the tick its first step was last entered on.
    started_on: Vec<u32>,
    /// For each matched step, the first tick of the motion that reached it.
    motion_starts: Vec<u32>,
    /// One bit per name whose time isn't over, so a tick counts down only those. Usually none.
    running: Vec<u32>,
    /// One bit per name made true on the tick being read; none between ticks.
    made_true: Vec<u32>,
}

impl Clone for ListProgress {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        let mut clone = Self {
            started_on: Vec::with_capacity(self.started_on.capacity()),
            motion_starts: Vec::with_capacity(self.motion_starts.capacity()),
            running: Vec::with_capacity(self.running.capacity()),
            made_true: Vec::with_capacity(self.made_true.capacity()),
        };
        clone.clone_from(self);
        clone
    }

    /// Naming every field means a new one can't be left out of a save, and saving allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        let Self {
            started_on,
            motion_starts,
            running,
            made_true,
        } = source;
        self.started_on.clone_from(started_on);
        self.motion_starts.clone_from(motion_starts);
        self.running.clone_from(running);
        self.made_true.clone_from(made_true);
    }
}

/// Whether what is true is held where it is on a tick, as Ikemen-GO holds it: `Some(0)` lets it
/// count down; `None`, as a hit pause does, and a time above zero, as the end of a `Pause` or
/// `SuperPause` does for a player that can't move, keep it where it is.
#[inline]
pub(crate) fn buffers_held(least_time: Option<i32>) -> bool {
    least_time.is_none_or(|time| time > 0)
}

impl ListProgress {
    /// Nothing of any list yet, with `room` for any list it may follow.
    pub(crate) fn with_room(room: CommandRoom) -> Self {
        let mut progress = Self::default();
        progress.make_room(room);
        progress
    }

    /// Room for any list `room` covers. Allocates only when it had less.
    pub(crate) fn make_room(&mut self, room: CommandRoom) {
        let words = room.name_words();
        for (field, length) in [
            (&mut self.started_on, room.sequences),
            (&mut self.motion_starts, room.steps),
            (&mut self.running, words),
            (&mut self.made_true, words),
        ] {
            field.reserve(length.saturating_sub(field.len()));
        }
    }

    /// Fits `list`, with nothing of it entered and no name counting down. Allocates only for a
    /// list with more than it had room for.
    pub(crate) fn start_again(&mut self, list: &CommandList) {
        let words = list.names().len().div_ceil(BITS_PER_WORD);
        for (field, length, value) in [
            (&mut self.started_on, list.sequences.len(), NOT_ENTERED),
            (&mut self.motion_starts, list.steps.len(), NOT_ENTERED),
            (&mut self.running, words, 0),
            (&mut self.made_true, words, 0),
        ] {
            field.clear();
            field.resize(length, value);
        }
    }

    /// Fits no list, keeping its room.
    pub(crate) fn clear(&mut self) {
        self.started_on.clear();
        self.motion_starts.clear();
        self.running.clear();
        self.made_true.clear();
    }

    /// No name counts down any more, as whoever holds `active` has cleared it.
    pub(crate) fn forget_what_is_true(&mut self) {
        self.running.fill(0);
    }

    /// Hands `fold` how far each command has gone and which names count down, as 64-bit words in
    /// a fixed order.
    pub(crate) fn fold(&self, fold: &mut impl FnMut(u64)) {
        let Self {
            started_on,
            motion_starts,
            running,
            // Empty between ticks.
            made_true: _,
        } = self;
        for words in [started_on, motion_starts, running] {
            fold(words.len() as u64);
            for word in words {
                fold(u64::from(*word));
            }
        }
    }

    /// One tick of `list`, which this fits, read from `buffer` once it has taken in the tick:
    /// whether that `changed` what is held, and whether the buffers are held
    /// ([`buffers_held`]). Writes how much longer each name is true into `active`, one int to a
    /// name, in place.
    ///
    /// What is pressed counts whether the buffers are held or not; while they are, nothing
    /// counts down, and a command done stays true one tick longer than its `buffer.time`, so
    /// that it is still true on the first tick after.
    #[inline]
    pub(crate) fn step(
        &mut self,
        list: &CommandList,
        buffer: &InputBuffer,
        tick: u32,
        changed: bool,
        buffers_held: bool,
        active: &mut [i32],
    ) {
        if !buffers_held {
            self.count_down(active);
        }
        let extra_time = if buffers_held { HELD_BUFFER_EXTRA_TIME } else { 0 };
        self.read_commands(list, buffer, tick, changed, extra_time, active);
    }

    /// Whatever a name is true for, one tick less.
    #[inline]
    fn count_down(&mut self, active: &mut [i32]) {
        for (word_index, word) in self.running.iter_mut().enumerate() {
            let mut bits = *word;
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let time = &mut active[word_index * BITS_PER_WORD + bit];
                if *time > 0 {
                    *time -= 1;
                }
                if *time <= 0 {
                    *word &= !(1 << bit);
                }
            }
        }
    }

    /// The commands read on this tick, and the names they make true.
    #[inline]
    fn read_commands(
        &mut self,
        list: &CommandList,
        buffer: &InputBuffer,
        tick: u32,
        changed: bool,
        extra_time: i32,
        active: &mut [i32],
    ) {
        let mut any_made_true = false;
        for_each_sequence_read(list, changed, |index| {
            any_made_true |= self.read_sequence(list, buffer, index, tick, extra_time, active);
        });
        for hold in &list.holds {
            if hold.step.is_met(&list.keys, buffer) {
                make_true(active, &mut self.running, hold.name, HOLD_BUFFER_TIME + extra_time);
                if hold.shares_its_name {
                    set_bit(&mut self.made_true, hold.name as usize);
                    any_made_true = true;
                }
            }
        }
        if any_made_true {
            self.start_over_names_made_true(list);
        }
    }

    /// One command with steps read: whether it was done on this tick.
    #[inline]
    fn read_sequence(
        &mut self,
        list: &CommandList,
        buffer: &InputBuffer,
        index: usize,
        tick: u32,
        extra_time: i32,
        active: &mut [i32],
    ) -> bool {
        let command = &list.sequences[index];
        let entered = &mut self.motion_starts[command_steps(command)];
        let done = read_command(list, command, buffer, tick, &mut self.started_on[index], entered);
        if done {
            make_true(
                active,
                &mut self.running,
                command.name,
                command.buffer_time.saturating_add(extra_time),
            );
            set_bit(&mut self.made_true, command.name as usize);
        }
        done
    }

    /// Every command with steps of a name made true on this tick starts over. Follows Ikemen-GO,
    /// so that the presses of one command don't make its name true again through another: what
    /// each was true for is kept, as two commands of one name done together keep the longer.
    #[cold]
    fn start_over_names_made_true(&mut self, list: &CommandList) {
        for (index, command) in list.sequences.iter().enumerate() {
            if has_bit(&self.made_true, command.name as usize) {
                start_over(
                    &mut self.started_on[index],
                    &mut self.motion_starts[command_steps(command)],
                );
            }
        }
        self.made_true.fill(0);
    }
}

/// Calls `read` with the place of each command with steps of `list` that a tick reads: every
/// one on a tick that `changed` what is held; otherwise only those with a step that holds or is
/// blank, as nothing else can go further on it, and what their time took away is taken the next
/// time they are read ([`read_command`]).
#[inline]
fn for_each_sequence_read(list: &CommandList, changed: bool, mut read: impl FnMut(usize)) {
    if changed {
        (0..list.sequences.len()).for_each(read);
    } else {
        for index in &list.read_without_change {
            read(*index as usize);
        }
    }
}

/// Where `command`'s steps are among those of its list.
#[inline]
fn command_steps(command: &SequenceCommand) -> std::ops::Range<usize> {
    let first = command.first_step as usize;
    first..first + command.step_count as usize
}

/// `name` true for at least `time` ticks more. Follows Ikemen-GO, where each command keeps
/// how long it is true and a name is true while any of its commands is: the longer stays.
#[inline]
fn make_true(active: &mut [i32], running: &mut [u32], name: u16, time: i32) {
    let name = name as usize;
    active[name] = active[name].max(time);
    set_bit(running, name);
}

#[inline]
fn set_bit(words: &mut [u32], index: usize) {
    words[index / BITS_PER_WORD] |= 1 << (index % BITS_PER_WORD);
}

#[inline]
fn has_bit(words: &[u32], index: usize) -> bool {
    words[index / BITS_PER_WORD] & (1 << (index % BITS_PER_WORD)) != 0
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, PlayerButton};
    use mugen_text::TextFile;

    use super::*;

    /// What a tick that changes nothing can still take further, and what their time takes away
    /// meanwhile, as sets are held for some ticks: a motion, a command ending in a hold, a hold
    /// before a press, a charge, a strict step, and a hold sharing its name with presses.
    const LIST: &str = "\
[Command]
name = \"motion\"
command = ~D, DF, F, x
[Command]
name = \"ending held\"
command = x, /F
[Command]
name = \"held down\"
command = /D, x
[Command]
name = \"charge\"
command = ~12a, x
[Command]
name = \"strict\"
command = x, >a
[Command]
name = \"forward\"
command = /F
[Command]
name = \"forward\"
command = F, F
";

    fn set(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    /// What is true on each tick of `script`, read as a tick reads it, and with every command
    /// read on every tick, as Ikemen-GO reads them.
    fn read_both_ways(list: &CommandList, script: &[ButtonSet]) -> (Vec<Vec<i32>>, Vec<Vec<i32>>) {
        let read = |every_command: bool| {
            let mut buffer = InputBuffer::NOTHING_HELD;
            let mut progress = ListProgress::default();
            progress.start_again(list);
            let mut active = vec![0; list.names().len()];
            (1..)
                .zip(script)
                .map(|(tick, held)| {
                    let changed = buffer.update(*held, tick);
                    progress.step(list, &buffer, tick, changed || every_command, false, &mut active);
                    active.clone()
                })
                .collect()
        };
        (read(false), read(true))
    }

    #[test]
    fn a_tick_that_changes_nothing_reads_its_holds_alone_and_comes_to_reading_them_all() {
        let list = CommandList::from_text(&TextFile::parse(LIST), mugen_text::NO_LANGUAGE);
        // Drawn scripts: sets held for one tick to several.
        const HELD: [&[PlayerButton]; 8] = [
            &[],
            &[PlayerButton::X],
            &[PlayerButton::A],
            &[PlayerButton::X, PlayerButton::A],
            &[PlayerButton::Down],
            &[PlayerButton::Down, PlayerButton::Right],
            &[PlayerButton::Right],
            &[PlayerButton::Down, PlayerButton::X],
        ];
        const TICKS: usize = 240;
        // Long enough for a command's time to run out on ticks that change nothing.
        const LONGEST_HELD: u32 = 10;
        let mut true_ticks = vec![0; list.names().len()];
        for seed in 1..200u32 {
            let mut state = seed;
            let mut next = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state
            };
            let mut script = Vec::new();
            while script.len() < TICKS {
                let buttons = set(HELD[next() as usize % HELD.len()]);
                for _ in 0..1 + next() % LONGEST_HELD {
                    script.push(buttons);
                }
            }
            let (filtered, every_command) = read_both_ways(&list, &script);
            assert_eq!(filtered, every_command, "seed {seed}");
            for active in &filtered {
                for (ticks, time) in true_ticks.iter_mut().zip(active) {
                    *ticks += (*time != 0) as u32;
                }
            }
        }
        for (name, ticks) in list.names().iter().zip(&true_ticks) {
            assert!(*ticks > 0, "{name} was never true: nothing was told of it");
        }
    }
}
