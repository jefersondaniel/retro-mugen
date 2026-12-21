//! [`MenuSound`]: which of `[Option Info]`'s sounds an action of the options screen plays.

use mugen_sounds::SoundId;

use crate::OptionScreenDefinition;

/// Which of the motif's options sounds plays. Follows Ikemen-GO: a move or a changed value plays
/// `cursor.move.snd`, a choice `cursor.done.snd`, and going back `cancel.snd`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuSound {
    /// `cursor.move.snd`.
    Move,
    /// `cursor.done.snd`.
    Done,
    /// `cancel.snd`.
    Cancel,
}

impl MenuSound {
    /// The sound `definition` gives it, when it gives one.
    pub(crate) fn id(self, definition: &OptionScreenDefinition) -> Option<SoundId> {
        match self {
            MenuSound::Move => definition.cursor_move_sound,
            MenuSound::Done => definition.cursor_done_sound,
            MenuSound::Cancel => definition.cancel_sound,
        }
    }
}
