//! [`CommandState`]: what the commands of one list remember of a player from tick to tick.

use mugen_input::ButtonSet;

use crate::input_buffer::InputBuffer;
use crate::list_progress::{buffers_held, ListProgress};
use crate::CommandList;

/// What the commands of one list remember of a player, for whatever reads a single list on its
/// own: what a list asks for, and how it is entered, is worked out with one. A fight's player
/// reads every list of the fight at once, with [`PlayerCommands`](crate::PlayerCommands).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CommandState {
    /// How long each key has been held or let go.
    buffer: InputBuffer,
    progress: ListProgress,
}

impl CommandState {
    pub fn new(list: &CommandList) -> Self {
        let mut state = Self::default();
        state.start_again(list);
        state
    }

    /// Hands `fold` everything it remembers, each as a 64-bit word in a fixed order, for a hash
    /// of the state it is part of: how long each key has been held, how far each command has
    /// gone, and which names are counting down.
    pub fn fold(&self, mut fold: impl FnMut(u64)) {
        let Self { buffer, progress } = self;
        buffer.fold(&mut fold);
        progress.fold(&mut fold);
    }

    /// Forgets everything, as [`new`](Self::new) starts, keeping its room.
    pub fn start_again(&mut self, list: &CommandList) {
        self.buffer = InputBuffer::NOTHING_HELD;
        self.progress.start_again(list);
    }

    /// The player faces left, or right, from this tick on, as the tick's buttons are about to be
    /// read. Nothing to do: forward and back are read anew from what [`update`](Self::update) is
    /// given each tick, relative to facing, so a turn with forward held reads as forward let go
    /// and back pressed on the tick of the turn, as Ikemen-GO reads it, and steps entered before
    /// stay as they were entered.
    #[inline]
    pub fn turn_to(&mut self, _facing_left: bool) {}

    /// One tick of commands. `relative` is what is held, relative to the way the player faces
    /// on it. Writes how much longer each name is true into `active`, one int to a name, in
    /// place, which is what state code reads.
    ///
    /// `least_time` says whether the buffers are held, as Ikemen-GO holds them: `Some(0)` lets
    /// what is true count down; `None`, as a hit pause does, and a time above zero, as the end
    /// of a `Pause` or `SuperPause` does for a player that can't move, keep it where it is.
    /// What is pressed still counts either way, and a command done while they are held stays
    /// true one tick longer than its `buffer.time`, so that it is still true on the first tick
    /// after.
    #[inline]
    pub fn update(
        &mut self,
        list: &CommandList,
        relative: ButtonSet,
        tick: u32,
        least_time: Option<i32>,
        active: &mut [i32],
    ) {
        let changed = self.buffer.update(relative, tick);
        self.progress
            .step(list, &self.buffer, tick, changed, buffers_held(least_time), active);
    }
}
