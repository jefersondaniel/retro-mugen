//! [`MenuScreen`]: the motif's menu screens, whose views are made a share a frame before they
//! show and may be let go of while they don't, and [`ScreenUses`], which says which went longest
//! unseen.

use mugen_elements::ElementType;
use retro_mugen_game::{MotifResources, ShownScreen, StoryboardKind};

use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::picture_plan::PicturePlan;
use crate::views::{options_view, select_view, title_view, versus_view, victory_view};

/// A screen of the motif's menus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuScreen {
    Title,
    Options,
    Waiting,
    Select,
    Versus,
    Victory,
}

impl MenuScreen {
    pub(crate) const ALL: [Self; MENU_SCREEN_COUNT] = [
        Self::Title,
        Self::Options,
        Self::Waiting,
        Self::Select,
        Self::Versus,
        Self::Victory,
    ];

    /// The menu screen `screen` shows, if it is one.
    pub(crate) fn of(screen: &ShownScreen) -> Option<Self> {
        match screen {
            ShownScreen::Title { .. } => Some(Self::Title),
            ShownScreen::Options { .. } => Some(Self::Options),
            ShownScreen::WaitingForSelect { .. } => Some(Self::Waiting),
            ShownScreen::Select { .. } => Some(Self::Select),
            ShownScreen::Versus { .. } => Some(Self::Versus),
            ShownScreen::Victory { .. } => Some(Self::Victory),
            ShownScreen::Loading
            | ShownScreen::Logo { .. }
            | ShownScreen::Fight { .. }
            | ShownScreen::Storyboard { .. }
            | ShownScreen::Online { .. }
            | ShownScreen::Blank
            | ShownScreen::Quit => None,
        }
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// The screen's name, as the log says it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Options => "options",
            Self::Waiting => "waiting",
            Self::Select => "select",
            Self::Versus => "versus",
            Self::Victory => "victory",
        }
    }

    /// The menu screens that can come after a fight: who won, the next choice, the next arcade
    /// match, or the title after a demo.
    pub(crate) const AFTER_FIGHT: &'static [Self] = &[Self::Victory, Self::Select, Self::Versus, Self::Title];

    /// The images of the screen made before its view is: its background's, which are nearly all
    /// of what making a screen costs (31 of 31 ms for a community motif's title on desktop), and
    /// the select screen's grid elements. The rest is made with the view.
    pub(crate) fn plan(self, resources: &MotifResources) -> anyhow::Result<PicturePlan> {
        let mut plan = PicturePlan::default();
        let background = match self {
            Self::Title => Some(title_view::background_source(resources)),
            Self::Options => Some(options_view::background_source(resources)),
            Self::Select => Some(select_view::background_source(resources)),
            Self::Versus => Some(versus_view::background_source(resources)),
            Self::Victory => Some(victory_view::background_source(resources)),
            // An element, made with the view.
            Self::Waiting => None,
        };
        if let Some(background) = background {
            plan.list_background(background.definition, background.sprites, background.animations)?;
        }
        if self == Self::Select {
            let select = &resources.motif.select;
            let sprites = select_view::element_source(resources).sprites;
            for element in [&select.cell_background, &select.cell_random, &select.portrait_loading] {
                if let ElementType::Static(sprite) = element.element_type {
                    plan.list(sprites, sprite, ANIMATION_MASK);
                }
            }
        }
        Ok(plan)
    }

    /// The menu screens that can come after `screen`, the likeliest first, as the game's flow
    /// goes (`retro_mugen_game`'s `GameState`): they are made ahead while it shows, so that changing
    /// screen seldom waits.
    pub(crate) fn can_follow(screen: &ShownScreen) -> &'static [Self] {
        match screen {
            // The intro, or the title.
            ShownScreen::Logo { .. } => &[Self::Title],
            // The versus screen after a character's arcade intro; the title, or the storyboard
            // before it, after any other.
            ShownScreen::Storyboard {
                kind: StoryboardKind::CharacterIntro { .. },
                ..
            } => &[Self::Versus],
            ShownScreen::Storyboard { .. } => &[Self::Title],
            // A mode is chosen while the select screen loads.
            ShownScreen::Title { .. } => &[Self::Waiting, Self::Select, Self::Options],
            ShownScreen::Options { .. } => &[Self::Title],
            ShownScreen::WaitingForSelect { .. } => &[Self::Select, Self::Versus],
            ShownScreen::Select { .. } => &[Self::Versus, Self::Title],
            // What comes after the fight it leads to.
            ShownScreen::Versus { .. } => &[Self::Victory, Self::Select],
            ShownScreen::Fight { .. } => Self::AFTER_FIGHT,
            ShownScreen::Victory { .. } => &[Self::Versus, Self::Select, Self::Title],
            ShownScreen::Online { .. } => &[Self::Select, Self::Versus, Self::Victory],
            ShownScreen::Loading | ShownScreen::Blank | ShownScreen::Quit => &[],
        }
    }

    /// Whether screens are made ahead while `screen` shows: not while a fight loads behind the
    /// versus screen or plays, when the game holds the most. Made ahead then, the victory screen
    /// held through a community game's fights cut how long it ran under a 256 MB cap from 77 to
    /// 28 seconds on a desktop. What follows a fight and isn't made is made after it, while the
    /// game waits on the fight's last frame, black.
    pub(crate) fn makes_ahead_during(screen: &ShownScreen) -> bool {
        !matches!(screen, ShownScreen::Versus { .. } | ShownScreen::Fight { .. })
    }
}

/// How many menu screens a motif has.
pub(crate) const MENU_SCREEN_COUNT: usize = 6;

/// When each menu screen last showed, counted in changes of screen.
#[derive(Default)]
pub(crate) struct ScreenUses {
    last_shown: [u64; MENU_SCREEN_COUNT],
    changes: u64,
    /// What showed last frame: a menu screen, or `None` for any other.
    showing: Option<MenuScreen>,
    /// Whether a frame has been shown yet.
    started: bool,
}

impl ScreenUses {
    /// Notes the screen shown this frame. True when it isn't the one shown the frame before.
    pub(crate) fn show(&mut self, screen: Option<MenuScreen>) -> bool {
        let changed = !self.started || screen != self.showing;
        self.started = true;
        if changed {
            self.changes += 1;
            self.showing = screen;
        }
        if let Some(screen) = screen {
            self.last_shown[screen.index()] = self.changes;
        }
        changed
    }

    /// The menu screen showing now, if one is.
    pub(crate) fn showing(&self) -> Option<MenuScreen> {
        self.showing
    }

    /// Of `screens`, the one that went longest without showing.
    pub(crate) fn least_lately_shown(&self, screens: impl Iterator<Item = MenuScreen>) -> Option<MenuScreen> {
        screens.min_by_key(|screen| self.last_shown[screen.index()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_least_lately_shown_is_the_one_that_showed_before_the_others() {
        let mut uses = ScreenUses::default();
        for screen in [MenuScreen::Title, MenuScreen::Select, MenuScreen::Versus] {
            assert!(uses.show(Some(screen)));
            assert!(!uses.show(Some(screen)), "the same screen again is no change");
        }
        assert!(uses.show(None), "a fight");
        uses.show(Some(MenuScreen::Title));
        let made = [MenuScreen::Title, MenuScreen::Select, MenuScreen::Versus];
        assert_eq!(uses.least_lately_shown(made.into_iter()), Some(MenuScreen::Select));
        assert_eq!(uses.showing(), Some(MenuScreen::Title));
    }
}
