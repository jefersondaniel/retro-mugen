//! [`StoryboardScreen`]: a storyboard played between screens, loaded when it is needed.

use mugen_screens::{GameParameters, MainMenuOption, MotifFile, SelectData, StoryboardState};

use crate::Storyboard;

/// Which storyboard plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StoryboardKind {
    /// The motif's `intro.storyboard`: after the logo, and before the title once a run has
    /// ended. The title that follows starts on `selected`.
    Intro { selected: MainMenuOption },
    /// The character's `intro.storyboard`, before arcade mode's first match, whose parameters
    /// it holds for the versus screen that follows.
    CharacterIntro { parameters: GameParameters, side: usize },
    /// The character's `ending.storyboard`, once arcade mode is won with it.
    CharacterEnding { parameters: GameParameters, side: usize },
    /// `[Default Ending]`, for a character without an ending.
    DefaultEnding,
    /// `[End Credits]`, after an ending.
    Credits,
    /// `[Game Over Screen]`, once arcade mode is lost.
    GameOver,
}

impl StoryboardKind {
    /// Where its `.def` may be, in the order to try. `None` when nothing names one.
    pub fn candidates(self, motif: &MotifFile, select: Option<&SelectData>) -> Option<Vec<String>> {
        let from_motif = |written: &Option<String>| written.as_ref().map(|written| motif.file_candidates(written));
        let storyboards = &motif.arcade_storyboards;
        match self {
            StoryboardKind::Intro { .. } => from_motif(&motif.files.intro_storyboard),
            StoryboardKind::DefaultEnding => from_motif(&storyboards.default_ending),
            StoryboardKind::Credits => from_motif(&storyboards.credits),
            StoryboardKind::GameOver => from_motif(&storyboards.game_over),
            StoryboardKind::CharacterIntro { parameters, side }
            | StoryboardKind::CharacterEnding { parameters, side } => {
                let character = &select?.characters[parameters.leader(side).character.reference.0];
                let written = match self {
                    StoryboardKind::CharacterIntro { .. } => character.intro_storyboard.as_ref(),
                    _ => character.ending_storyboard.as_ref(),
                }?;
                Some(character.storyboard_candidates(written, motif.file_candidates(written)))
            }
        }
    }
}

/// A storyboard playing, or waiting for its files.
#[derive(Clone, PartialEq, Debug)]
pub struct StoryboardScreen {
    pub kind: StoryboardKind,
    /// `None` until its files have arrived.
    pub state: Option<StoryboardState>,
}

/// Where the storyboard a screen wants has got to.
#[derive(Clone, Copy, Debug)]
pub enum StoryboardArrival<'a> {
    /// Its files are on their way, or no storyboard is wanted.
    Waiting,
    Loaded(&'a Storyboard),
    /// It can't be played: it is skipped.
    Missing,
}
