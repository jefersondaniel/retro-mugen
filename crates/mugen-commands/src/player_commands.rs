//! [`PlayerCommands`]: what a player's commands remember of every command list of a fight.

use mugen_input::ButtonSet;

use crate::input_buffer::InputBuffer;
use crate::list_progress::{buffers_held, ListProgress};
use crate::{CommandList, CommandRoom};

/// The name of the command `recovery` asks for: what state code reads of it comes from the
/// player's own list, whoever's states it runs (see [`PlayerCommands::show`]).
const RECOVERY: &str = "recovery";

/// What a fight's player has gone through of the commands of each command list it may read, all
/// read from one buffer of how long each key has been held. A rollback saves it with the rest of
/// the player.
///
/// Follows Ikemen-GO, where each player keeps its own progress through the command list of every
/// player of the fight, and steps all of them with its buttons on every tick. A player that
/// starts running another character's states, as a throw's custom states, reads that
/// character's list from then on, and finds there everything pressed before: a motion begun
/// before the switch is finished after it, and a command done just before it is still true. A
/// name true in a list stays true while another list is read.
///
/// It holds room for its lists, sized when a fight is loaded and when a character comes in that
/// wasn't loaded with it ([`make_room`](Self::make_room)), so that no tick allocates.
#[derive(PartialEq, Eq, Debug, Default)]
pub struct PlayerCommands {
    /// How long each key has been held or let go, which every list reads.
    buffer: InputBuffer,
    /// One for each list it steps, in the order [`update`](Self::update) is given them.
    lists: Vec<ListCommands>,
    /// What it last [`show`](Self::show)ed, if anything since it started again.
    shown: Shown,
}

/// The list whose names the cells it is given show, and what a list shown over another covered.
#[derive(PartialEq, Eq, Debug, Default)]
struct Shown {
    /// The list's number.
    list: Option<usize>,
    /// How many of the cells, from the first, hold its names.
    names: usize,
    /// What the cells past the names of the list shown before held, which a longer list shown
    /// over it ([`PlayerCommands::show_over`]) wrote its names in: given back to them, from the
    /// first past those names, by the next show.
    covered: Vec<i32>,
}

impl Shown {
    fn with_room(room: CommandRoom) -> Self {
        Self {
            list: None,
            names: 0,
            covered: Vec::with_capacity(room.names),
        }
    }

    /// Gives back to `cells` what the last show covered.
    fn give_back(&mut self, cells: &mut [i32]) {
        if self.covered.is_empty() {
            return;
        }
        let first = self.names - self.covered.len();
        cells[first..self.names].copy_from_slice(&self.covered);
        self.names = first;
        self.covered.clear();
    }

    /// With the room it has, so that a save over the copy allocates nothing.
    fn clone_with_room(&self) -> Self {
        let mut covered = Vec::with_capacity(self.covered.capacity());
        covered.extend_from_slice(&self.covered);
        Self {
            list: self.list,
            names: self.names,
            covered,
        }
    }
}

/// What a player has gone through of one list.
#[derive(PartialEq, Eq, Debug)]
struct ListCommands {
    /// Which list it follows, by the number its caller gives it, as a fight numbers its
    /// characters; `None` while it follows none.
    owner: Option<usize>,
    progress: ListProgress,
    /// How much longer each of the list's names is true, one int to a name.
    active: Vec<i32>,
    /// The number of the list's name [`RECOVERY`], when it has one. Found once, as the list is
    /// followed.
    recovery: Option<u16>,
}

impl ListCommands {
    fn with_room(room: CommandRoom) -> Self {
        Self {
            owner: None,
            progress: ListProgress::with_room(room),
            active: Vec::with_capacity(room.names),
            recovery: None,
        }
    }

    /// Follows `list`, the one numbered `owner`, with nothing of it entered and no name true.
    fn follow(&mut self, owner: usize, list: &CommandList) {
        self.owner = Some(owner);
        self.progress.start_again(list);
        self.active.clear();
        self.active.resize(list.names().len(), 0);
        self.recovery = list
            .names()
            .iter()
            .position(|name| name == RECOVERY)
            .map(|number| number as u16);
    }

    /// How much longer its name [`RECOVERY`] is true: 0 for a list without it.
    fn recovery_time(&self) -> i32 {
        self.recovery.map_or(0, |number| self.active[usize::from(number)])
    }
}

/// Hands `fold` whether there is a `number`, then the number, as 64-bit words that are the same
/// whatever the width of `usize`.
fn fold_number(number: Option<usize>, fold: &mut impl FnMut(u64)) {
    fold(u64::from(number.is_some()));
    if let Some(number) = number {
        fold(number as u64);
    }
}

impl Clone for ListCommands {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        let mut clone = Self {
            owner: None,
            progress: self.progress.clone(),
            active: Vec::with_capacity(self.active.capacity()),
            recovery: None,
        };
        clone.clone_from(self);
        clone
    }

    /// Naming every field means a new one can't be left out of a save, and saving allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        let Self {
            owner,
            progress,
            active,
            recovery,
        } = source;
        self.owner = *owner;
        self.progress.clone_from(progress);
        self.active.clone_from(active);
        self.recovery = *recovery;
    }
}

impl Clone for PlayerCommands {
    /// With the room it has, so that saving over the copy allocates nothing.
    fn clone(&self) -> Self {
        Self {
            buffer: self.buffer,
            lists: self.lists.clone(),
            shown: self.shown.clone_with_room(),
        }
    }

    /// Naming every field means a new one can't be left out of a save. A copy that holds as many
    /// lists allocates nothing.
    fn clone_from(&mut self, source: &Self) {
        let Self { buffer, lists, shown } = source;
        self.buffer = *buffer;
        self.lists.clone_from(lists);
        let Shown { list, names, covered } = shown;
        self.shown.list = *list;
        self.shown.names = *names;
        self.shown.covered.clone_from(covered);
    }
}

impl PlayerCommands {
    /// Nothing pressed yet, with room for `list_count` lists, each as `room` says.
    pub fn with_room(list_count: usize, room: CommandRoom) -> Self {
        Self {
            buffer: InputBuffer::NOTHING_HELD,
            lists: (0..list_count).map(|_| ListCommands::with_room(room)).collect(),
            shown: Shown::with_room(room),
        }
    }

    /// Room for `list_count` lists, each as `room` says, keeping what it holds. Allocates only
    /// for more than it had room for: it is for loading, never for a fight's tick.
    pub fn make_room(&mut self, list_count: usize, room: CommandRoom) {
        if self.lists.len() < list_count {
            self.lists.resize_with(list_count, || ListCommands::with_room(room));
        }
        for list in &mut self.lists {
            list.progress.make_room(room);
            list.active.reserve(room.names.saturating_sub(list.active.len()));
        }
        let covered = &mut self.shown.covered;
        covered.reserve(room.names.saturating_sub(covered.len()));
    }

    /// Forgets everything, keeping its room: nothing pressed, nothing shown, and no list
    /// followed until the next [`update`](Self::update) gives each its list.
    pub fn start_again(&mut self) {
        self.buffer = InputBuffer::NOTHING_HELD;
        self.shown.list = None;
        self.shown.names = 0;
        self.shown.covered.clear();
        for list in &mut self.lists {
            list.owner = None;
            list.progress.clear();
            list.active.clear();
            list.recovery = None;
        }
    }

    /// One tick of commands, for each of `lists`: the number of each and the list. `relative` is
    /// what is held, relative to the way the player faces on it, and `least_time` says whether
    /// the buffers are held, as [`CommandState::update`](crate::CommandState::update) says.
    ///
    /// A list given in the place of one numbered otherwise on the tick before is followed from
    /// now on with nothing of it entered: it allocates nothing as long as the room covers it.
    /// Past as many lists as it has room for, nothing is stepped.
    #[inline]
    pub fn update<'a>(
        &mut self,
        lists: impl IntoIterator<Item = (usize, &'a CommandList)>,
        relative: ButtonSet,
        tick: u32,
        least_time: Option<i32>,
    ) {
        let changed = self.buffer.update(relative, tick);
        let buffers_held = buffers_held(least_time);
        for (kept, (owner, list)) in self.lists.iter_mut().zip(lists) {
            if kept.owner != Some(owner) {
                kept.follow(owner, list);
            }
            kept.progress
                .step(list, &self.buffer, tick, changed, buffers_held, &mut kept.active);
        }
    }

    /// How much longer each name of the list numbered `owner` is true, one int to a name;
    /// `None` while it follows no such list.
    #[inline]
    pub fn active(&self, owner: usize) -> Option<&[i32]> {
        self.list(owner).map(|list| list.active.as_slice())
    }

    #[inline]
    fn list(&self, owner: usize) -> Option<&ListCommands> {
        self.lists.iter().find(|list| list.owner == Some(owner))
    }

    /// Writes into the first `names` of `cells`, one int to a name, how much longer each name of
    /// the list numbered `read`, which has that many, is true, as state code reads them, for a
    /// player whose own list is numbered `own`: none is true when it follows no such list.
    /// Remembers that `read` is shown. `cells` past the names are the caller's: what a
    /// [`show_over`](Self::show_over) covered of them is given back first.
    ///
    /// Follows Ikemen-GO, which reads a command by the list of the character whose state code
    /// runs, except [`RECOVERY`]: that one is always read by the player's own list, so a thrown
    /// player recovers with its own buttons in its thrower's states, and the thrower's don't
    /// count.
    #[inline]
    pub fn show(&mut self, read: usize, own: usize, names: usize, cells: &mut [i32]) {
        self.shown.give_back(cells);
        self.write(read, own, &mut cells[..names]);
        self.shown.list = Some(read);
        self.shown.names = names;
    }

    /// [`show`](Self::show), for state code that runs a while by another list than the one
    /// shown, while the cells past that one's names keep values of the caller's that it doesn't
    /// read: what the names of `read` cover of those is kept, and given back by the next show,
    /// so that the list shown before can be shown again with them as they were. It allocates
    /// nothing within the room it was given.
    #[inline]
    pub fn show_over(&mut self, read: usize, own: usize, names: usize, cells: &mut [i32]) {
        self.shown.give_back(cells);
        if names > self.shown.names {
            self.shown.covered.extend_from_slice(&cells[self.shown.names..names]);
        }
        self.write(read, own, &mut cells[..names]);
        self.shown.list = Some(read);
        self.shown.names = self.shown.names.max(names);
    }

    /// Writes the names of the list numbered `read` into `names`, `recovery` from the list
    /// numbered `own`.
    #[inline]
    fn write(&self, read: usize, own: usize, names: &mut [i32]) {
        let Some(list) = self.list(read) else {
            names.fill(0);
            return;
        };
        let (written, rest) = names.split_at_mut(names.len().min(list.active.len()));
        written.copy_from_slice(&list.active[..written.len()]);
        rest.fill(0);
        if read == own {
            return;
        }
        if let Some(recovery) = list.recovery.map(usize::from).filter(|number| *number < names.len()) {
            names[recovery] = self.list(own).map_or(0, ListCommands::recovery_time);
        }
    }

    /// How much longer the name numbered `name` of the list numbered `read` is true, for a
    /// player whose own list is numbered `own`: 0 when it follows no such list or the list has
    /// no such name. As in [`show`](Self::show), `recovery` comes from its own list. For a
    /// player another reads by the list of the state code that other runs, as `Target, Command`.
    #[inline]
    pub fn time_of(&self, read: usize, own: usize, name: usize) -> i32 {
        let Some(list) = self.list(read) else {
            return 0;
        };
        if read != own && list.recovery.map(usize::from) == Some(name) {
            return self.list(own).map_or(0, ListCommands::recovery_time);
        }
        list.active.get(name).copied().unwrap_or(0)
    }

    /// Whether what it last [`show`](Self::show)ed is the list numbered `read`.
    #[inline]
    pub fn shows(&self, read: usize) -> bool {
        self.shown.list == Some(read)
    }

    /// No name of any list is true any more, as for a player whose input the round's end has
    /// stopped. What was entered of each command stays.
    pub fn forget_what_is_true(&mut self) {
        for list in &mut self.lists {
            list.active.fill(0);
            list.progress.forget_what_is_true();
        }
    }

    /// Hands `fold` everything it remembers, each as a 64-bit word in a fixed order, for a hash
    /// of the state it is part of: how long each key has been held, which list it shows, and for
    /// each list, which it follows, where its `recovery` is, how far each command has gone, which
    /// names are counting down and how much longer each is true. Every word is the same whatever
    /// the width of `usize`, so that peers of either width fold the same state alike.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self { buffer, lists, shown } = self;
        buffer.fold(&mut fold);
        let Shown { list, names, covered } = shown;
        fold_number(*list, &mut fold);
        fold(*names as u64);
        fold(covered.len() as u64);
        for value in covered {
            fold(u64::from(*value as u32));
        }
        fold(lists.len() as u64);
        for list in lists {
            let ListCommands {
                owner,
                progress,
                active,
                recovery,
            } = list;
            fold_number(*owner, &mut fold);
            fold_number(recovery.map(usize::from), &mut fold);
            progress.fold(&mut fold);
            fold(active.len() as u64);
            for time in active {
                fold(u64::from(*time as u32));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folded(commands: &PlayerCommands) -> Vec<u64> {
        let mut words = Vec::new();
        commands.fold(|word| words.push(word));
        words
    }

    /// What a fresh player's commands fold to, written out word by word in fixed widths: a
    /// 32-bit peer and a 64-bit one start a match with the same digest.
    #[test]
    fn a_fresh_players_commands_fold_alike_whatever_the_width_of_usize() {
        const LISTS: u64 = 2;
        const ABSENT: u64 = 0;
        // A list that follows none has empty progress: its three lengths, then its names'.
        const EMPTY_LIST: [u64; 6] = [ABSENT, ABSENT, 0, 0, 0, 0];
        let commands = PlayerCommands::with_room(LISTS as usize, CommandRoom::default());
        let mut expected = Vec::new();
        InputBuffer::NOTHING_HELD.fold(&mut |word| expected.push(word));
        // Nothing shown: no list, no names, nothing covered.
        expected.extend([ABSENT, 0, 0]);
        expected.push(LISTS);
        for _ in 0..LISTS {
            expected.extend(EMPTY_LIST);
        }
        assert_eq!(folded(&commands), expected);
        assert!(
            folded(&commands).iter().all(|word| *word <= u64::from(u32::MAX)),
            "no word that a usize sentinel could make differ"
        );
    }

    /// A longer list shown over a shorter one, then the shorter again: the cells past the
    /// shorter one's names come back as they were, and the longer one's names show meanwhile.
    #[test]
    fn a_list_shown_over_another_gives_back_what_it_covered() {
        use mugen_text::TextFile;
        const SHORT: usize = 0;
        const LONG: usize = 1;
        const CALLERS: i32 = -7;
        let list = |file: &str| CommandList::from_text(&TextFile::parse(file), mugen_text::NO_LANGUAGE);
        let short = list("[Command]\nname = \"x\"\ncommand = x\n");
        let long = list("[Command]\nname = \"a\"\ncommand = a\n[Command]\nname = \"b\"\ncommand = b\n[Command]\nname = \"y\"\ncommand = y\n");
        let room = CommandRoom::for_lists([&short, &long]);
        let mut commands = PlayerCommands::with_room(2, room);
        let held = ButtonSet::EMPTY.with(mugen_input::PlayerButton::Y);
        commands.update([(SHORT, &short), (LONG, &long)], held, 0, Some(0));
        let mut cells = [CALLERS; 4];
        commands.show(SHORT, SHORT, short.names().len(), &mut cells);
        assert_eq!(cells, [0, CALLERS, CALLERS, CALLERS]);
        commands.show_over(LONG, SHORT, long.names().len(), &mut cells);
        assert_eq!(cells, [0, 0, 1, CALLERS], "y, the long list's third");
        assert!(commands.shows(LONG));
        commands.show(SHORT, SHORT, short.names().len(), &mut cells);
        assert_eq!(cells, [0, CALLERS, CALLERS, CALLERS], "given back");
    }
}
