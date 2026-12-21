//! The screen the game is on.

use mugen_elements::ElementState;
use mugen_screens::{
    GameParameters, OptionsScreenState, SelectScreenState, StoryboardState, TitleScreenState, VersusScreenState,
};

use crate::online::OnlineScreen;
use crate::{CombatScreenState, StoryboardScreen, VictoryScreen};

/// The screen being shown, with its state.
// One value lives at a time and is rarely moved, so no variant needs a box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Debug)]
pub enum Screen {
    Loading,
    Logo(StoryboardState),
    Title(TitleScreenState),
    /// The options screen, which changes the settings and goes back to the title.
    Options(OptionsScreenState),
    /// Versus mode was chosen, and what the select screen needs is still loading.
    /// The state is the motif's waiting animation, when it has one.
    WaitingForSelect(ElementState),
    Select(SelectScreenState),
    Versus(VersusScreenState),
    /// A demo's fight is loading, with no versus screen in front of it.
    WaitingForFight(GameParameters),
    Fight(CombatScreenState),
    /// Who won a match, and what they say.
    Victory(VictoryScreen),
    /// A storyboard between screens: an intro, an ending, the credits or game over.
    Storyboard(StoryboardScreen),
    /// One of online play's own screens: its menu, a room, the queue, a message…
    Online(OnlineScreen),
    Quit,
}

impl Screen {
    /// Whether it is one of the motif's menu screens, which the host draws from a view made for
    /// it: the title, options, the waiting animation, select, versus and victory.
    pub(crate) fn shows_a_menu(&self) -> bool {
        matches!(
            self,
            Self::Title(_)
                | Self::Options(_)
                | Self::WaitingForSelect(_)
                | Self::Select(_)
                | Self::Versus(_)
                | Self::Victory(_)
        )
    }
}
