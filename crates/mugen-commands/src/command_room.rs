//! [`CommandRoom`]: how much a player's commands keep for a list, so that reading it allocates
//! nothing.

use crate::CommandList;

/// The room a player's commands need for any of the command lists a fight may give them: the
/// most names, commands with steps and steps any of them has. Worked out when a fight is loaded,
/// and again when a character comes in that wasn't loaded with it, never on a fight's tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CommandRoom {
    pub(crate) names: usize,
    pub(crate) sequences: usize,
    pub(crate) steps: usize,
}

impl CommandRoom {
    /// Room for any of `lists`.
    pub fn for_lists<'a>(lists: impl IntoIterator<Item = &'a CommandList>) -> Self {
        lists.into_iter().fold(Self::default(), |room, list| Self {
            names: room.names.max(list.names().len()),
            sequences: room.sequences.max(list.sequences.len()),
            steps: room.steps.max(list.steps.len()),
        })
    }

    /// How many words of one bit per name it takes.
    pub(crate) fn name_words(&self) -> usize {
        self.names.div_ceil(crate::list_progress::BITS_PER_WORD)
    }
}
