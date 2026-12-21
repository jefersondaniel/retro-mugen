//! What the host draws: a screen's state with the data it is drawn from.

use mugen_config::GameSettings;
use mugen_elements::ElementState;
use mugen_screens::{
    OptionsScreenState, SelectScreenState, StoryboardState, TitleScreenState, VersusScreenState, VictoryScreenState,
};

use crate::loading::{FightResources, VersusSession};
use crate::online::OnlineView;
use crate::{CombatScreenState, MotifResources, Storyboard, StoryboardKind};

/// What the host draws this frame.
pub enum ShownScreen<'a> {
    Loading,
    Logo {
        resources: &'a MotifResources,
        storyboard: &'a Storyboard,
        state: &'a StoryboardState,
    },
    Title {
        resources: &'a MotifResources,
        state: &'a TitleScreenState,
    },
    Options {
        resources: &'a MotifResources,
        state: &'a OptionsScreenState,
        /// The settings its rows show.
        settings: &'a GameSettings,
    },
    WaitingForSelect {
        resources: &'a MotifResources,
        animation: &'a ElementState,
    },
    Select {
        resources: &'a MotifResources,
        session: &'a VersusSession,
        state: &'a SelectScreenState,
    },
    Versus {
        resources: &'a MotifResources,
        session: &'a VersusSession,
        state: &'a VersusScreenState,
    },
    Fight {
        resources: &'a MotifResources,
        fight: &'a FightResources,
        state: &'a CombatScreenState,
    },
    Victory {
        resources: &'a MotifResources,
        session: &'a VersusSession,
        state: &'a VictoryScreenState,
    },
    /// A storyboard between screens. Nothing shows until it has loaded.
    Storyboard {
        resources: &'a MotifResources,
        /// Which storyboard it is, which says what comes after it.
        kind: &'a StoryboardKind,
        storyboard: Option<&'a Storyboard>,
        state: Option<&'a StoryboardState>,
    },
    /// One of online play's own screens, drawn from its plain description over the title's
    /// background.
    Online {
        resources: &'a MotifResources,
        view: &'a OnlineView,
    },
    /// Nothing shows: the screen is black.
    Blank,
    Quit,
}

impl ShownScreen<'_> {
    /// Whether the device should stay awake on this screen, because the player is
    /// watching it or may be playing on a controller, which many systems don't count
    /// as activity. Menus let it sleep, so an idle game saves the battery, and so do the demos
    /// an idle title plays.
    pub fn keeps_screen_on(&self) -> bool {
        match self {
            Self::Fight { state, .. } => state.demo.is_none(),
            Self::Logo { .. } | Self::Storyboard { .. } | Self::Versus { .. } | Self::Victory { .. } => true,
            Self::Loading
            | Self::Blank
            | Self::Title { .. }
            | Self::Options { .. }
            | Self::WaitingForSelect { .. }
            | Self::Select { .. }
            | Self::Online { .. }
            | Self::Quit => false,
        }
    }

    /// Whether the music is paused: a fight pauses it while state code asserts `NoMusic`.
    pub fn pauses_music(&self) -> bool {
        match self {
            Self::Fight { state, .. } => !state.fight.plays_music(),
            _ => false,
        }
    }
}
