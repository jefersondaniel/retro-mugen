//! [`CommandList::first_true`]: what holding buttons, tick after tick, makes of a few names, by
//! the very reading a fight gives a player's buttons.
//!
//! Whoever presses for a player may want to know beforehand whether what it is about to hold,
//! after what it held lately, makes a command true. A player's [`CommandState`] answers that
//! for every name of a list and keeps room for all of them. This reads the names the same way,
//! for the few names asked about, in room of a fixed size, so that it can be asked in a fight's
//! tick without allocating.
//!
//! Names whose commands are more than that room are still read, by the last step of each of
//! their commands alone ([`NamesReading::is_exact`]): that tells where they may be true, never
//! less than where they are, so a question about them is answered on the safe side.
//!
//! [`CommandState`]: crate::CommandState

use mugen_input::ButtonSet;

use crate::command_list::{SequenceCommand, HOLD_BUFFER_TIME};
use crate::command_progress::{read_command, start_over, NOT_ENTERED};
use crate::command_step::CommandStep;
use crate::input_buffer::InputBuffer;
use crate::CommandList;

/// How many names one reading follows at once: more than the commands a move asks to be true
/// together.
pub const MOST_NAMES_READ: usize = 4;
/// How many of a list's commands one reading follows step by step for its names. The stock
/// characters have at most two commands to a name; a file that writes many ways of entering a
/// move under one name can have more, and its names are read by their last steps instead.
const MOST_COMMANDS_PICKED: usize = 16;
/// How many steps the commands one reading follows step by step have, together, at most. The
/// stock characters have at most fourteen to a name; past this, as past
/// [`MOST_COMMANDS_PICKED`], the names are read by their last steps.
const MOST_STEPS_PICKED: usize = 64;
/// How much longer a name has to be true for to still be on the next tick.
const TRUE_ON_THE_NEXT_TICK: i32 = 2;

/// What a reading keeps of one name: how much longer it is true, as
/// [`CommandState`](crate::CommandState) keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct NameRead {
    name: u16,
    active: i32,
}

impl NameRead {
    const NONE: Self = Self { name: 0, active: 0 };
}

/// One of the commands a reading follows, and how far it has gone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PickedCommand {
    /// Its place among the list's commands with steps, or its holds.
    index: u16,
    /// One of the list's holds, which remembers nothing from tick to tick.
    hold: bool,
    /// The place of its name among the reading's.
    name_place: u8,
    /// Where its steps are in the reading's `motion_starts`.
    first_entered: u8,
    /// The tick its first step was last entered on.
    started_on: u32,
}

impl PickedCommand {
    const NONE: Self = Self {
        index: 0,
        hold: false,
        name_place: 0,
        first_entered: 0,
        started_on: NOT_ENTERED,
    };

    /// Its last step, and how long it makes its name true once done.
    fn last_step(&self, list: &CommandList) -> (CommandStep, i32) {
        if self.hold {
            (list.holds[self.index as usize].step, HOLD_BUFFER_TIME)
        } else {
            let command = &list.sequences[self.index as usize];
            (last_step_of(list, command), command.buffer_time)
        }
    }
}

/// A few names of a [`CommandList`] read over buttons held one tick after another, forward and
/// back as the player faces on each, as a fight reads a player who held nothing before the
/// first tick, with nothing frozen. It is plain values of a fixed size: a copy goes on from
/// where it was, so what was held before can be read once and several things that may follow
/// it after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NamesReading {
    buffer: InputBuffer,
    names: [NameRead; MOST_NAMES_READ],
    name_count: u8,
    /// The commands of those names, in the order of the file, those with steps first. None
    /// where they were more than the room.
    picked: [PickedCommand; MOST_COMMANDS_PICKED],
    picked_count: u8,
    /// The first tick of the motion that reached each step, grouped by command.
    motion_starts: [u32; MOST_STEPS_PICKED],
    /// Whether the commands of its names fit the room and are followed step by step; otherwise
    /// they are read by their last steps alone.
    exact: bool,
    /// How many ticks were read.
    ticks: u32,
}

impl NamesReading {
    /// A reading of nothing, which no tick makes true.
    pub const NONE: Self = Self {
        buffer: InputBuffer::NOTHING_HELD,
        names: [NameRead::NONE; MOST_NAMES_READ],
        name_count: 0,
        picked: [PickedCommand::NONE; MOST_COMMANDS_PICKED],
        picked_count: 0,
        motion_starts: [NOT_ENTERED; MOST_STEPS_PICKED],
        exact: true,
        ticks: 0,
    };

    /// A reading of `names` of `list`, with nothing read yet. `None` only when `names` is empty
    /// or has more than [`MOST_NAMES_READ`].
    ///
    /// Where their commands are more than one reading has room for, it reads them by their last
    /// steps alone, which [`is_exact`](Self::is_exact) tells: what it answers then is on the
    /// safe side, a name taken as true wherever it may be.
    pub fn new(list: &CommandList, names: &[u16]) -> Option<Self> {
        if names.is_empty() || names.len() > MOST_NAMES_READ {
            return None;
        }
        let mut reading = Self::NONE;
        for (place, name) in names.iter().enumerate() {
            reading.names[place].name = *name;
        }
        reading.name_count = names.len() as u8;
        let named = reading;
        if reading.pick_commands(list).is_none() {
            reading = Self { exact: false, ..named };
        }
        Some(reading)
    }

    /// Picks every command of its names: `None` where they are more than its room.
    fn pick_commands(&mut self, list: &CommandList) -> Option<()> {
        let mut steps_picked = 0;
        for (index, command) in list.sequences.iter().enumerate() {
            let Some(place) = self.place_of(command.name) else {
                continue;
            };
            let first_entered = steps_picked;
            steps_picked += command.step_count as usize;
            if steps_picked > MOST_STEPS_PICKED {
                return None;
            }
            self.pick(PickedCommand {
                index: index as u16,
                name_place: place as u8,
                first_entered: first_entered as u8,
                ..PickedCommand::NONE
            })?;
        }
        for (index, hold) in list.holds.iter().enumerate() {
            if let Some(place) = self.place_of(hold.name) {
                self.pick(PickedCommand {
                    index: index as u16,
                    hold: true,
                    name_place: place as u8,
                    ..PickedCommand::NONE
                })?;
            }
        }
        Some(())
    }

    fn pick(&mut self, command: PickedCommand) -> Option<()> {
        let place = self.picked.get_mut(self.picked_count as usize)?;
        *place = command;
        self.picked_count += 1;
        Some(())
    }

    /// The place of `name` among its names.
    fn place_of(&self, name: u16) -> Option<usize> {
        self.names[..self.name_count as usize]
            .iter()
            .position(|read| read.name == name)
    }

    /// Whether it follows every command of its names step by step, as a player's
    /// [`CommandState`](crate::CommandState) does, and so answers exactly. `false` where they
    /// were more than its room: it then reads each command by its last step alone, and takes a
    /// name as true, for as long as that command would make it, on every tick that may make that
    /// step. That is never less than where the name is true, and may be more.
    pub fn is_exact(&self) -> bool {
        self.exact
    }

    /// Calls `visit` with each command of its names, as the place of its name, its last step
    /// and how long it makes the name true once done: the commands it picked, or, where they
    /// were more than its room, every command of those names in `list`.
    fn for_each_last_step(&self, list: &CommandList, mut visit: impl FnMut(usize, CommandStep, i32)) {
        if self.exact {
            for picked in &self.picked[..self.picked_count as usize] {
                let (last, true_for) = picked.last_step(list);
                visit(picked.name_place as usize, last, true_for);
            }
            return;
        }
        for command in &list.sequences {
            if let Some(place) = self.place_of(command.name) {
                visit(place, last_step_of(list, command), command.buffer_time);
            }
        }
        for hold in &list.holds {
            if let Some(place) = self.place_of(hold.name) {
                visit(place, hold.step, HOLD_BUFFER_TIME);
            }
        }
    }

    /// Whether no buttons were held on any tick read: it reads on as it did when it began.
    pub fn held_nothing(&self) -> bool {
        !self.buffer.ever_held()
    }

    /// Whether every name could still be true at once on a tick to come, with `held` held
    /// from now on, a set after another, each for one tick or more. `false` only when that
    /// can't happen; `true` when unsure.
    ///
    /// Each name is asked apart, by what is sure: a name true for long enough stays true on the
    /// next tick; otherwise one of its commands has to be done, and a command can only be done
    /// on a tick that meets its last step. Each change from one set to the next, and each set
    /// held on, is read as [`CommandStep::may_be_made_of`] reads it, without what came before
    /// that step. A reading that isn't [exact](Self::is_exact) asks the same of every command
    /// of its names.
    ///
    /// [`CommandStep::may_be_made_of`]: crate::command_step::CommandStep::may_be_made_of
    pub fn may_come_true_holding(&self, list: &CommandList, held: impl IntoIterator<Item = ButtonSet>) -> bool {
        let names = &self.names[..self.name_count as usize];
        let mut may = [false; MOST_NAMES_READ];
        for (may, name) in may.iter_mut().zip(names) {
            *may = name.active >= TRUE_ON_THE_NEXT_TICK;
        }
        let mut before = self.buffer.held();
        for now in held {
            self.for_each_last_step(list, |place, last, _| {
                if !may[place] {
                    let changing = last.may_be_made_of(&list.keys, now, now.difference(before), before.difference(now));
                    let held_on =
                        last.holds() && last.may_be_made_of(&list.keys, now, ButtonSet::EMPTY, ButtonSet::EMPTY);
                    may[place] = changing || held_on;
                }
            });
            before = now;
        }
        may[..names.len()].iter().all(|may| *may)
    }

    /// The player faces left, or right, from the next tick read on, as
    /// [`CommandState::turn_to`](crate::CommandState::turn_to) has it: nothing to do, as what
    /// [`hold`](Self::hold) is given is relative to facing.
    pub fn turn_to(&mut self, _facing_left: bool) {}

    /// One more tick, with `held` held, forward and back as the player faces on it: whether
    /// every name is true on it at once. It reads the names exactly as
    /// [`CommandState::update`](crate::CommandState::update) does for a player with nothing
    /// frozen, the commands of other names left out, as nothing of them changes these. A reading
    /// that isn't [exact](Self::is_exact) says whether every name may be true on it.
    pub fn hold(&mut self, list: &CommandList, held: ButtonSet) -> bool {
        let tick = self.ticks;
        self.ticks = self.ticks.wrapping_add(1);
        let name_count = self.name_count as usize;
        for name in &mut self.names[..name_count] {
            if name.active > 0 {
                name.active -= 1;
            }
        }
        let before = self.buffer.held();
        let changed = self.buffer.update(held, tick);
        if self.exact {
            self.read_picked(list, tick, changed);
        } else {
            self.read_last_steps(list, before, held);
        }
        self.names[..name_count].iter().all(|name| name.active > 0)
    }

    /// Where the commands of its names were more than its room: each name is taken as true for
    /// as long as a command of it would make it on a tick whose change, from holding `before`
    /// to holding `now`, may make that command's last step, as
    /// [`may_come_true_holding`](Self::may_come_true_holding) reads a change. A command can't be
    /// done on any other tick, so a name is never false here where it is true.
    fn read_last_steps(&mut self, list: &CommandList, before: ButtonSet, now: ButtonSet) {
        let (pressed, released) = (now.difference(before), before.difference(now));
        let mut made_for = [0; MOST_NAMES_READ];
        self.for_each_last_step(list, |place, last, true_for| {
            if last.may_be_made_of(&list.keys, now, pressed, released) {
                made_for[place] = made_for[place].max(true_for);
            }
        });
        for (name, time) in self.names.iter_mut().zip(made_for) {
            name.active = name.active.max(time);
        }
    }

    /// The commands it picked, read on `tick` step by step as a player's are.
    fn read_picked(&mut self, list: &CommandList, tick: u32, changed: bool) {
        let mut made_true = [false; MOST_NAMES_READ];
        for picked in &mut self.picked[..self.picked_count as usize] {
            let done_for = if picked.hold {
                let hold = &list.holds[picked.index as usize];
                hold.step.is_met(&list.keys, &self.buffer).then_some(HOLD_BUFFER_TIME)
            } else {
                let command = &list.sequences[picked.index as usize];
                if !changed && !command.met_without_change {
                    continue;
                }
                let first = picked.first_entered as usize;
                let entered = &mut self.motion_starts[first..first + command.step_count as usize];
                let done = read_command(list, command, &self.buffer, tick, &mut picked.started_on, entered);
                done.then_some(command.buffer_time)
            };
            if let Some(time) = done_for {
                let name = &mut self.names[picked.name_place as usize];
                name.active = name.active.max(time);
                made_true[picked.name_place as usize] = true;
            }
        }
        if made_true.contains(&true) {
            for picked in self.picked[..self.picked_count as usize]
                .iter_mut()
                .filter(|picked| !picked.hold)
            {
                if made_true[picked.name_place as usize] {
                    let first = picked.first_entered as usize;
                    let count = list.sequences[picked.index as usize].step_count as usize;
                    start_over(&mut picked.started_on, &mut self.motion_starts[first..first + count]);
                }
            }
        }
    }
}

/// The last step of `command`, the one that is entered on the tick it is done.
fn last_step_of(list: &CommandList, command: &SequenceCommand) -> CommandStep {
    *list.steps_of(command).last().expect("a command has a step")
}

impl CommandList {
    /// How many ticks before a tick what is held can still decide whether any of `names` is
    /// true on it: for a command with steps, its time, from its first step to its last, the
    /// tick before its first step, which tells a press from a hold, the longest it asks a key
    /// to have been held before it is let go, and how long it stays true once done; for a
    /// command that only holds, the tick itself and any time it asks a key to have been held.
    pub fn ticks_read_back(&self, names: &[u16]) -> u32 {
        let sequences = self
            .sequences
            .iter()
            .filter(|command| names.contains(&command.name))
            .map(|command| {
                let longest_charge = self
                    .steps_of(command)
                    .iter()
                    .map(|step| step.longest_charge(&self.keys))
                    .max()
                    .unwrap_or(0);
                let after_done = command.buffer_time.max(HOLD_BUFFER_TIME) - HOLD_BUFFER_TIME;
                let before_first_step = 1;
                (command.time.max(0) as u32)
                    .saturating_add(before_first_step)
                    .saturating_add(u32::from(longest_charge))
                    .saturating_add(after_done as u32)
            });
        let holds = self
            .holds
            .iter()
            .filter(|hold| names.contains(&hold.name))
            .map(|hold| u32::from(hold.step.longest_charge(&self.keys)));
        sequences.chain(holds).max().unwrap_or(0)
    }

    /// The first tick of `held` at or after `from`, counted from 0, on which every name of
    /// `names` is true at once, as a [`NamesReading`] reads them for a player that faces one
    /// way throughout: one that turns is read by a reading told so. `None` when that doesn't
    /// happen, and when `names` is empty or has more than [`MOST_NAMES_READ`]. It allocates
    /// nothing.
    ///
    /// Names whose commands are more than a reading has room for are read by their last steps
    /// ([`NamesReading::is_exact`]): this is then the first tick they may all be true on, never
    /// later than the first they are.
    pub fn first_true(&self, names: &[u16], held: impl IntoIterator<Item = ButtonSet>, from: u32) -> Option<u32> {
        let mut reading = NamesReading::new(self, names)?;
        held.into_iter()
            .enumerate()
            .find(|(index, held)| reading.hold(self, *held) && *index as u32 >= from)
            .map(|(index, _)| index as u32)
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, PlayerButton};
    use mugen_text::TextFile;

    use crate::{CommandList, CommandState, NamesReading};

    /// Commands of every kind of step: buttons pressed one after another and let go of between,
    /// a button held long and let go, buttons together, nothing else between two steps, a
    /// direction held as a button goes in, a motion, a hold, and one that stays true a while.
    const COMMANDS: &str = "\
[Command]
name = \"three\"
command = x, ~x, x, ~x, x
time = 15
[Command]
name = \"charge\"
command = ~12a, x
time = 10
[Command]
name = \"together\"
command = x+a
time = 1
[Command]
name = \"strict\"
command = x, >a
time = 8
[Command]
name = \"held down\"
command = /D, x
time = 1
[Command]
name = \"motion\"
command = ~D, DF, F, x
time = 15
[Command]
name = \"forward\"
command = /$F
time = 1
[Command]
name = \"lasting\"
command = a
time = 1
buffer.time = 4
";

    /// What a player may hold on a tick: one of these.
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

    fn set(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    /// Ticks of held buttons drawn from `seed`, each set held for one to a few ticks.
    fn drawn(seed: u32, ticks: usize) -> Vec<ButtonSet> {
        let mut state = seed.max(1);
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let mut held = Vec::new();
        while held.len() < ticks {
            let buttons = set(HELD[next() as usize % HELD.len()]);
            for _ in 0..1 + next() % 4 {
                held.push(buttons);
            }
        }
        held.truncate(ticks);
        held
    }

    /// Commands with a blank step: after a last comma, between two, before the first, and at the
    /// end of a motion.
    const BLANK_STEPS: &str = "\
[Command]
name = \"after\"
command = x,
[Command]
name = \"between\"
command = x,,a
time = 6
[Command]
name = \"before\"
command = ,x
[Command]
name = \"motion after\"
command = ~D, DF, F, x,
time = 15
";

    #[test]
    fn a_name_is_true_on_the_very_ticks_a_players_commands_make_it_true() {
        reads_as_a_player(COMMANDS);
    }

    /// Follows Ikemen-GO: a blank step is met on any tick, one that changes nothing too, and a
    /// reading follows it as a player's commands do.
    #[test]
    fn a_name_with_blank_steps_is_true_on_the_very_ticks_a_players_commands_make_it_true() {
        reads_as_a_player(BLANK_STEPS);
    }

    /// Holds what is drawn from many seeds in front of a player's [`CommandState`] and asks
    /// [`CommandList::first_true`] about each name of `file` on each tick: both say the same, and
    /// each name is true on some tick.
    fn reads_as_a_player(file: &str) {
        let list = CommandList::from_text(&TextFile::parse(file), mugen_text::NO_LANGUAGE);
        const TICKS: usize = 80;
        let mut true_ticks = vec![0; list.names().len()];
        for seed in 1..200 {
            let held = drawn(seed, TICKS);
            let mut state = CommandState::new(&list);
            let mut active = vec![0; list.names().len()];
            for (index, buttons) in held.iter().enumerate() {
                state.update(&list, *buttons, index as u32 + 1, Some(0), &mut active);
                for name in 0..list.names().len() as u16 {
                    let read = list.first_true(&[name], held[..=index].iter().copied(), index as u32);
                    assert_eq!(
                        read == Some(index as u32),
                        active[name as usize] != 0,
                        "seed {seed}, tick {index}, {}",
                        list.names()[name as usize]
                    );
                    true_ticks[name as usize] += (active[name as usize] != 0) as u32;
                }
            }
        }
        for (name, ticks) in list.names().iter().zip(&true_ticks) {
            assert!(*ticks > 0, "{name} was never true: nothing was told of it");
        }
    }

    #[test]
    fn a_reading_told_of_turns_reads_them_as_a_players_commands_do() {
        // What is drawn is held on the screen, so a turn with a direction held keeps it held.
        let file = format!(
            "{COMMANDS}[Command]\nname = \"back\"\ncommand = /$B\n[Command]\nname = \"back pressed\"\ncommand = $B\n"
        );
        let list = CommandList::from_text(&TextFile::parse(&file), mugen_text::NO_LANGUAGE);
        const TICKS: usize = 80;
        // About one tick in this many turns the player around.
        const TURN_EVERY: u32 = 6;
        let mut true_ticks = vec![0; list.names().len()];
        for seed in 1..200 {
            let on_the_screen = drawn(seed, TICKS);
            let mut drawing = seed;
            let facing: Vec<bool> = (0..TICKS)
                .scan(false, |facing_left, _| {
                    drawing ^= drawing << 13;
                    drawing ^= drawing >> 17;
                    drawing ^= drawing << 5;
                    *facing_left ^= drawing % TURN_EVERY == 0;
                    Some(*facing_left)
                })
                .collect();
            let mut state = CommandState::new(&list);
            let mut active = vec![0; list.names().len()];
            let mut readings: Vec<NamesReading> = (0..list.names().len() as u16)
                .map(|name| NamesReading::new(&list, &[name]).unwrap())
                .collect();
            for (index, (buttons, facing_left)) in on_the_screen.iter().zip(&facing).enumerate() {
                let relative = buttons.relative_to_facing(*facing_left);
                state.turn_to(*facing_left);
                state.update(&list, relative, index as u32 + 1, Some(0), &mut active);
                for (name, reading) in readings.iter_mut().enumerate() {
                    reading.turn_to(*facing_left);
                    assert_eq!(
                        reading.hold(&list, relative),
                        active[name] != 0,
                        "seed {seed}, tick {index}, {}",
                        list.names()[name]
                    );
                    true_ticks[name] += (active[name] != 0) as u32;
                }
            }
        }
        for (name, ticks) in list.names().iter().zip(&true_ticks) {
            assert!(*ticks > 0, "{name} was never true: nothing was told of it");
        }
    }

    #[test]
    fn a_copy_of_a_reading_goes_on_as_the_whole_reading_and_nothing_held_reads_as_nothing_read() {
        let list = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        const TICKS: usize = 60;
        for seed in 1..200 {
            let held = drawn(seed, TICKS);
            let split = seed as usize % TICKS;
            for name in 0..list.names().len() as u16 {
                let mut before = NamesReading::new(&list, &[name]).unwrap();
                for buttons in &held[..split] {
                    before.hold(&list, *buttons);
                }
                let mut copy = before;
                let mut whole = NamesReading::new(&list, &[name]).unwrap();
                let whole_trues: Vec<bool> = held.iter().map(|buttons| whole.hold(&list, *buttons)).collect();
                let copy_trues: Vec<bool> = held[split..].iter().map(|buttons| copy.hold(&list, *buttons)).collect();
                assert_eq!(
                    copy_trues,
                    whole_trues[split..],
                    "seed {seed}, {}",
                    list.names()[name as usize]
                );

                let mut after_nothing = NamesReading::new(&list, &[name]).unwrap();
                for _ in 0..split {
                    after_nothing.hold(&list, ButtonSet::EMPTY);
                }
                assert!(after_nothing.held_nothing());
                let mut fresh = NamesReading::new(&list, &[name]).unwrap();
                for buttons in &held {
                    assert_eq!(
                        after_nothing.hold(&list, *buttons),
                        fresh.hold(&list, *buttons),
                        "seed {seed}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_may_not_come_true_holding_some_buttons_doesnt() {
        let list = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        const TICKS: usize = 40;
        let mut told_not = 0;
        for seed in 1..400 {
            let before = drawn(seed, TICKS);
            // What follows is drawn from fewer sets: a seed's own two of them.
            let pair = [
                HELD[seed as usize % HELD.len()],
                HELD[seed as usize / HELD.len() % HELD.len()],
            ];
            let after: Vec<ButtonSet> = (0..TICKS)
                .map(|tick| set(pair[(tick / 3 + seed as usize) % 2]))
                .collect();
            for name in 0..list.names().len() as u16 {
                let mut reading = NamesReading::new(&list, &[name]).unwrap();
                for held in &before {
                    reading.hold(&list, *held);
                }
                if reading.may_come_true_holding(&list, after.iter().copied()) {
                    continue;
                }
                told_not += 1;
                for held in &after {
                    assert!(
                        !reading.hold(&list, *held),
                        "seed {seed}, {}",
                        list.names()[name as usize]
                    );
                }
            }
        }
        assert!(told_not > 100, "it said no {told_not} times only");
    }

    #[test]
    fn names_asked_together_are_true_on_a_tick_all_of_them_are() {
        let list = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        let number = |name: &str| list.names().iter().position(|known| known == name).unwrap() as u16;
        let (forward, lasting) = (number("forward"), number("lasting"));
        let a = set(&[PlayerButton::A]);
        let forward_held = set(&[PlayerButton::Right]);
        // `a` is pressed, and stays true four ticks; forward comes two ticks later.
        let held = [a, a, a.union(forward_held), forward_held, forward_held, forward_held];
        assert_eq!(list.first_true(&[lasting], held, 0), Some(0));
        assert_eq!(list.first_true(&[forward], held, 0), Some(2));
        assert_eq!(list.first_true(&[forward, lasting], held, 0), Some(2));
        assert_eq!(list.first_true(&[forward, lasting], held, 4), None, "a is over by then");
        assert_eq!(list.first_true(&[], held, 0), None);
    }

    #[test]
    fn a_name_reads_back_its_time_its_charge_and_how_long_it_stays_true() {
        let file = "[Command]\nname = \"two\"\ncommand = x, y\ntime = 10\n\
                    [Command]\nname = \"charge\"\ncommand = ~30$B, F, a\ntime = 10\n\
                    [Command]\nname = \"lasting\"\ncommand = a\ntime = 1\nbuffer.time = 4\n\
                    [Command]\nname = \"forward\"\ncommand = /$F\n";
        let list = CommandList::from_text(&TextFile::parse(file), mugen_text::NO_LANGUAGE);
        let number = |name: &str| list.names().iter().position(|known| known == name).unwrap() as u16;
        let (two, charge, lasting, forward) = (number("two"), number("charge"), number("lasting"), number("forward"));
        assert_eq!(list.ticks_read_back(&[two]), 10 + 1, "its time and the tick before it");
        assert_eq!(
            list.ticks_read_back(&[charge]),
            10 + 1 + 30,
            "and the charge before that"
        );
        assert_eq!(
            list.ticks_read_back(&[lasting]),
            1 + 1 + 3,
            "and the ticks it stays true after"
        );
        assert_eq!(list.ticks_read_back(&[forward]), 0, "a hold reads its own tick only");
        assert_eq!(
            list.ticks_read_back(&[forward, two, charge]),
            41,
            "the furthest of them"
        );
        let longest = format!(
            "[Command]\nname = \"c\"\ncommand = ~30x\ntime = {0}\nbuffer.time = {0}\n",
            i32::MAX
        );
        let longest = CommandList::from_text(&TextFile::parse(&longest), mugen_text::NO_LANGUAGE);
        assert_eq!(longest.ticks_read_back(&[0]), u32::MAX, "as far as can be told");
        // As far back as it says, a fresh reading reads what a whole one does.
        let mut whole = NamesReading::new(&list, &[charge]).unwrap();
        let mut held: Vec<ButtonSet> = vec![set(&[PlayerButton::Left]); 60];
        held.extend([
            set(&[PlayerButton::Right]),
            set(&[PlayerButton::Right, PlayerButton::A]),
        ]);
        let reach = list.ticks_read_back(&[charge]) as usize;
        let mut fresh = NamesReading::new(&list, &[charge]).unwrap();
        let last = held.len() - 1;
        let (mut whole_true, mut fresh_true) = (false, false);
        for (tick, buttons) in held.iter().enumerate() {
            whole_true = whole.hold(&list, *buttons);
            if tick + reach >= last {
                fresh_true = fresh.hold(&list, *buttons);
            }
        }
        assert!(whole_true, "the charge was done");
        assert_eq!(fresh_true, whole_true);
    }

    /// One of each kind of step written `copies` times under the name `crowded`, eight commands
    /// a time: more commands to one name than a reading follows step by step. And one name
    /// with a command of its own.
    fn crowded(copies: usize) -> String {
        const KINDS: [&str; 8] = [
            "x, ~x, x, ~x, x",
            "~12a, x",
            "x+a",
            "x, >a",
            "/D, x",
            "~D, DF, F, x",
            "/$F",
            "a",
        ];
        let mut file = String::from("[Command]\nname = \"alone\"\ncommand = x, ~x, x\n");
        for _ in 0..copies {
            for command in KINDS {
                file.push_str(&format!("[Command]\nname = \"crowded\"\ncommand = {command}\n"));
            }
        }
        file
    }

    #[test]
    fn names_with_more_commands_than_a_reading_has_room_for_are_true_wherever_they_may_be() {
        const COPIES: usize = 3;
        let list = CommandList::from_text(&TextFile::parse(&crowded(COPIES)), mugen_text::NO_LANGUAGE);
        let number = |name: &str| list.names().iter().position(|known| known == name).unwrap() as u16;
        let crowded = number("crowded");
        assert!(!NamesReading::new(&list, &[crowded]).unwrap().is_exact());
        assert!(NamesReading::new(&list, &[number("alone")]).unwrap().is_exact());
        const TICKS: usize = 80;
        let (mut true_ticks, mut told_not, mut told_cant) = (0, 0, 0);
        for seed in 1..200 {
            let held = drawn(seed, TICKS);
            let mut state = CommandState::new(&list);
            let mut active = vec![0; list.names().len()];
            let mut reading = NamesReading::new(&list, &[crowded]).unwrap();
            for (index, buttons) in held.iter().enumerate() {
                let may = reading.may_come_true_holding(&list, [*buttons]);
                state.update(&list, *buttons, index as u32 + 1, Some(0), &mut active);
                let is_true = active[crowded as usize] != 0;
                let read = reading.hold(&list, *buttons);
                assert!(read || !is_true, "seed {seed}, tick {index}: true but read as false");
                assert!(
                    may || !read,
                    "seed {seed}, tick {index}: read as true but told it can't be"
                );
                true_ticks += is_true as u32;
                told_not += !read as u32;
                told_cant += !may as u32;
            }
        }
        assert!(true_ticks > 0, "it was never true");
        assert!(told_not > 1000, "it was read as false {told_not} times only");
        assert!(told_cant > 1000, "it was told it can't be true {told_cant} times only");
    }

    #[test]
    fn names_with_more_steps_than_a_reading_has_room_for_are_true_where_they_are() {
        // Seven steps to a command, ten commands: more steps than a reading follows.
        let file: String = ["x", "y", "z", "a", "b", "c", "x+y", "y+z", "a+b", "b+c"]
            .iter()
            .map(|button| format!("[Command]\nname = \"long\"\ncommand = ~D, DF, F, D, DF, F, {button}\n"))
            .collect();
        let list = CommandList::from_text(&TextFile::parse(&file), mugen_text::NO_LANGUAGE);
        let mut reading = NamesReading::new(&list, &[0]).unwrap();
        assert!(!reading.is_exact());
        let [down, down_forward, forward] = [
            set(&[PlayerButton::Down]),
            set(&[PlayerButton::Down, PlayerButton::Right]),
            set(&[PlayerButton::Right]),
        ];
        let motion = [down, down_forward, forward, down, down_forward, forward];
        let mut held: Vec<ButtonSet> = motion.to_vec();
        held.push(forward.union(set(&[PlayerButton::Y])));
        held.extend([ButtonSet::EMPTY; 3]);
        let mut state = CommandState::new(&list);
        let mut active = vec![0];
        let read: Vec<bool> = held.iter().map(|buttons| reading.hold(&list, *buttons)).collect();
        for (index, buttons) in held.iter().enumerate() {
            state.update(&list, *buttons, index as u32 + 1, Some(0), &mut active);
            assert!(read[index] || active[0] == 0, "tick {index}");
        }
        assert!(read[motion.len()], "y ends the motion");
        assert!(!read[..motion.len()].contains(&true), "nothing ends it before y");
        assert_eq!(read[motion.len() + 1..], [false; 3], "nor after");
    }

    #[test]
    fn what_is_true_long_enough_or_ends_in_what_is_held_may_come_true() {
        let list = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
        let number = |name: &str| list.names().iter().position(|known| known == name).unwrap() as u16;
        let x = set(&[PlayerButton::X]);
        let reading = NamesReading::new(&list, &[number("three")]).unwrap();
        assert!(reading.may_come_true_holding(&list, [x]), "its last step is x");
        assert!(!reading.may_come_true_holding(&list, [ButtonSet::EMPTY, set(&[PlayerButton::Down])]));
        let mut lasting = NamesReading::new(&list, &[number("lasting")]).unwrap();
        lasting.hold(&list, set(&[PlayerButton::A]));
        assert!(
            lasting.may_come_true_holding(&list, [ButtonSet::EMPTY]),
            "true for three more ticks"
        );
        let forward = NamesReading::new(&list, &[number("forward")]).unwrap();
        assert!(forward.may_come_true_holding(&list, [set(&[PlayerButton::Down, PlayerButton::Right])]));
        assert!(!forward.may_come_true_holding(&list, [set(&[PlayerButton::Down])]));
    }
}
