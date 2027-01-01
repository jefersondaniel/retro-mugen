//! [`Presentation`]: what the program shows, following the game's view.

use engine::prelude::*;
use engine::Renderer;
use mugen_screens::{CharacterReference, LargePortraitPlaces, OfferedRows};
use retro_mugen_game::online::{OnlineStatisticsReading, OnlineView};
use retro_mugen_game::{
    FightResources, FightSprites, MemoryBudget, MotifResources, PortraitChange, PortraitKind, ShownScreen, Storyboard,
    VersusSession,
};

use crate::images::PortraitImages;
use crate::images::{ScreenImages, SharedFonts};

use crate::views::fight_making::FightMaking;
use crate::views::fight_view::FightView;
use crate::views::frame_rate_view::FrameRateView;
use crate::views::host_prompt_view::{HostPrompt, HostPromptView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::menu_screen::{MenuScreen, ScreenUses, MENU_SCREEN_COUNT};
use crate::views::online_overlay_view::OnlineOverlayView;
use crate::views::online_screen_view::OnlineScreenView;
use crate::views::online_statistics_view::OnlineStatisticsView;
use crate::views::options_view::OptionsView;
use crate::views::picture_plan::{PicturePlan, PlanProgress, PreparationBudget};
use crate::views::portrait_part::{large_portrait_parts, victory_portrait_part};
use crate::views::screen_clear::clear_to_black;
use crate::views::screen_pause_view::ScreenPauseView;
use crate::views::select_view::SelectView;
use crate::views::storyboard_view::StoryboardView;
use crate::views::title_view::TitleView;
use crate::views::versus_view::VersusView;
use crate::views::victory_view::VictoryView;
use crate::views::waiting_view::WaitingView;

/// What making a screen's views came to.
#[derive(Debug)]
pub enum Prepared {
    Done,
    /// A text or font of the screens waits for a face being fetched: they were let go, and are
    /// to be made again once [`Presentation::fonts_waiting`] says no more, so that
    /// their texts are laid out once, with the fonts they keep.
    WaitsForFonts,
}

/// What the program does with the game this frame, as [`Presentation::before_game`] says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BeforeGame {
    /// The game runs, and the screen it shows is drawn after.
    Run,
    /// The menu screen the game shows is being made: the game doesn't run, takes no input and
    /// starts no music, and the frame before stays on screen, or black when nothing of it is left.
    Wait,
    /// The menu screen the game shows is ready and has not been drawn yet: it is drawn without the
    /// game running, so it shows before anything reaches it. Its music may start.
    ShowFirst,
}

/// A menu screen made, and what making it took, for the program to tell.
#[derive(Clone, Copy, Debug)]
pub struct MadeScreen {
    /// The screen's name, as the log says it.
    pub screen: &'static str,
    /// The frames from its first image made to its last uploaded.
    pub frames: u32,
    /// How many of them the game waited for it.
    pub waited_frames: u32,
}

/// A menu screen's images being made, a share a frame, before its view is.
struct MenuMaking {
    menu: MenuScreen,
    images: ScreenImages,
    plan: PicturePlan,
    progress: PlanProgress,
}

/// What the last frame drawn showed, to keep on screen while the game waits for a menu screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drawn {
    Menu(MenuScreen),
    Logo,
    Storyboard,
    Fight,
    Online,
}

impl Drawn {
    /// What `screen` shows, if it shows a view: not loading, a blank screen or quitting.
    fn of(screen: &ShownScreen) -> Option<Self> {
        if let Some(menu) = MenuScreen::of(screen) {
            return Some(Self::Menu(menu));
        }
        match screen {
            ShownScreen::Logo { .. } => Some(Self::Logo),
            ShownScreen::Storyboard { .. } => Some(Self::Storyboard),
            ShownScreen::Fight { .. } => Some(Self::Fight),
            ShownScreen::Online { .. } => Some(Self::Online),
            _ => None,
        }
    }
}

/// The views of the screens the motif can show. A menu screen's view is made a share a frame
/// before it shows: ahead, while a screen it can follow shows, or while the game waits for it.
/// Those that don't show are kept as long as they fit in their share of the [`MemoryBudget`];
/// only the current screen's show.
#[derive(Default)]
pub struct Presentation {
    priorities: LayerPriorities,
    /// What the game's memory is planned from.
    budget: MemoryBudget,
    /// When each menu screen last showed, so the least lately shown is let go of first.
    screen_uses: ScreenUses,
    /// The menu screen whose images are being made, before its view is.
    making: Option<MenuMaking>,
    /// What making the menu screen being made or uploaded has taken so far.
    making_report: Option<MadeScreen>,
    /// A menu screen made and uploaded, for the program to tell.
    made: Option<MadeScreen>,
    /// Which menu screens' views are made and uploaded, ready to show without waiting.
    uploaded: [bool; MENU_SCREEN_COUNT],
    /// The menu screens let go of since the screen last changed: not made ahead again before it
    /// changes, which could only let go of them again.
    let_go: [bool; MENU_SCREEN_COUNT],
    /// Whether the screens not showing had no room for one more since the screen last changed.
    no_room_ahead: bool,
    /// The menu screens whose texts, made ahead, wanted the Japanese face before it was here:
    /// not made ahead again until it is.
    wants_face: [bool; MENU_SCREEN_COUNT],
    /// What the last frame drawn showed. `None` for black.
    drawn: Option<Drawn>,
    /// Whether the game waits for a menu screen, what stays on screen set.
    holding: bool,
    logo: Option<StoryboardView>,
    /// The storyboard playing between screens: made when it has loaded, and gone with it.
    storyboard: Option<StoryboardView>,
    title: Option<TitleView>,
    options: Option<OptionsView>,
    waiting: Option<WaitingView>,
    select: Option<SelectView>,
    versus: Option<VersusView>,
    victory: Option<VictoryView>,
    /// The fight that has loaded, while its images are being made, before its view is.
    fight_making: Option<FightMaking>,
    /// Made once a loaded fight's images are, and gone with the fight.
    fight: Option<FightView>,
    /// A session's portraits. Their images don't wait for a warm-up: they show as
    /// they arrive.
    portraits: PortraitImages,
    /// What has been told of fonts in this run, for every screen made in it.
    shared_fonts: SharedFonts,
    /// The word PAUSE over a screen that isn't a fight: made the first time one pauses.
    screen_pause: Option<ScreenPauseView>,
    /// The online screens: made the first time one shows.
    online: Option<OnlineScreenView>,
    /// What online play shows over its fight: made the first time it shows.
    online_overlay: Option<OnlineOverlayView>,
    /// The statistics line along the bottom of an online fight: makes nothing until it shows.
    online_statistics: OnlineStatisticsView,
    /// The frames drawn a second, in a corner of every screen: makes nothing until it shows.
    frame_rate: FrameRateView,
    /// The prompt that tells what the device needs, how the browser starts the sound or that a
    /// controller is wanted: made the first time one shows, and again when another takes its
    /// place.
    host_prompt: Option<HostPromptView>,
    /// Which of the rows only some games have the options screen is made with, as the program last
    /// said.
    offered_option_rows: OfferedRows,
}

impl Presentation {
    pub fn new() -> Self {
        Self::default()
    }

    /// A presentation that plans its memory from `budget`.
    pub fn with_budget(budget: MemoryBudget) -> Self {
        Self {
            budget,
            ..Self::default()
        }
    }

    /// Makes the logo's view, images included. Decoding now, while nothing animates, keeps that
    /// work out of its first frames. The title is made ahead while the logo plays, and each menu
    /// screen while one it can follow shows.
    pub fn prepare(&mut self, renderer: &mut Renderer, resources: &MotifResources) -> anyhow::Result<Prepared> {
        let waits = self.shared_fonts.japanese_face.waits();
        self.make_logo(renderer, resources)?;
        if self.shared_fonts.japanese_face.waits() == waits {
            return Ok(Prepared::Done);
        }
        self.release_motif_screens(renderer)?;
        Ok(Prepared::WaitsForFonts)
    }

    fn make_logo(&mut self, renderer: &mut Renderer, resources: &MotifResources) -> anyhow::Result<()> {
        if let Some(storyboard) = &resources.logo {
            self.logo = Some(StoryboardView::create(
                renderer,
                &self.shared_fonts,
                resources,
                storyboard,
                self.budget,
            )?);
        }
        Ok(())
    }

    /// Whether `menu` can show without waiting: its view is made and its images uploaded, or there
    /// is none to make, for a motif without a victory screen.
    fn menu_shows_now(&self, menu: MenuScreen, resources: &MotifResources) -> bool {
        (self.menu_made(menu) && self.uploaded[menu.index()])
            || (menu == MenuScreen::Victory && !resources.motif.victory.enabled)
    }

    fn menu_made(&self, menu: MenuScreen) -> bool {
        match menu {
            MenuScreen::Title => self.title.is_some(),
            MenuScreen::Options => self.options.is_some(),
            MenuScreen::Waiting => self.waiting.is_some(),
            MenuScreen::Select => self.select.is_some(),
            MenuScreen::Versus => self.versus.is_some(),
            MenuScreen::Victory => self.victory.is_some(),
        }
    }

    /// What `menu`'s view holds of the engine's memory: nothing when it isn't made.
    fn menu_bytes(&self, renderer: &Renderer, menu: MenuScreen) -> u64 {
        match menu {
            MenuScreen::Title => self.title.as_ref().map_or(0, |view| view.held_bytes(renderer)),
            MenuScreen::Options => self.options.as_ref().map_or(0, |view| view.held_bytes(renderer)),
            MenuScreen::Waiting => self.waiting.as_ref().map_or(0, |view| view.held_bytes(renderer)),
            MenuScreen::Select => self.select.as_ref().map_or(0, |view| view.held_bytes(renderer)),
            MenuScreen::Versus => self.versus.as_ref().map_or(0, |view| view.held_bytes(renderer)),
            MenuScreen::Victory => self.victory.as_ref().map_or(0, |view| view.held_bytes(renderer)),
        }
    }

    /// Asks this frame's render to upload what `menu`'s view has made. True while the renderer
    /// has not caught up.
    fn menu_warm_up(&mut self, renderer: &mut Renderer, menu: MenuScreen) -> bool {
        match menu {
            MenuScreen::Title => self.title.as_mut().is_some_and(|view| view.warm_up(renderer)),
            MenuScreen::Options => self.options.as_mut().is_some_and(|view| view.warm_up(renderer)),
            MenuScreen::Waiting => self.waiting.as_mut().is_some_and(|view| view.warm_up(renderer)),
            MenuScreen::Select => self.select.as_mut().is_some_and(|view| view.warm_up(renderer)),
            MenuScreen::Versus => self.versus.as_mut().is_some_and(|view| view.warm_up(renderer)),
            MenuScreen::Victory => self.victory.as_mut().is_some_and(|view| view.warm_up(renderer)),
        }
    }

    /// Moves the making of `menu` on by a frame: its images, `budget` at a time; then its view,
    /// with them; then the upload of what the view made. True once it can show; `waiting` when
    /// the game waits for it. Making another screen meanwhile is given up.
    fn advance_menu(
        &mut self,
        renderer: &mut Renderer,
        menu: MenuScreen,
        resources: &MotifResources,
        budget: PreparationBudget,
        waiting: bool,
    ) -> anyhow::Result<bool> {
        if self.menu_shows_now(menu, resources) {
            return Ok(true);
        }
        let report = match &mut self.making_report {
            Some(report) if report.screen == menu.name() => report,
            other => other.insert(MadeScreen {
                screen: menu.name(),
                frames: 0,
                waited_frames: 0,
            }),
        };
        report.frames += 1;
        report.waited_frames += u32::from(waiting);
        if self.menu_made(menu) {
            if self.menu_warm_up(renderer, menu) {
                return Ok(false);
            }
            self.uploaded[menu.index()] = true;
            self.made = self.making_report.take();
            return Ok(true);
        }
        if self.making.as_ref().is_some_and(|making| making.menu != menu) {
            self.drop_making(renderer)?;
        }
        let making = match &mut self.making {
            Some(making) => making,
            None => {
                let allowance = self.budget.showing_screen();
                let mut images = ScreenImages::new(renderer, &self.shared_fonts)?.with_allowance(allowance);
                let plan = menu.plan(resources)?;
                let progress = PlanProgress::new(&mut images, &plan);
                self.making.insert(MenuMaking {
                    menu,
                    images,
                    plan,
                    progress,
                })
            }
        };
        if !making
            .progress
            .make(renderer, &mut making.images, &making.plan, budget)?
        {
            return Ok(false);
        }
        let Some(MenuMaking { images, .. }) = self.making.take() else {
            return Ok(false);
        };
        self.make_menu_view(renderer, menu, images, resources, !waiting)?;
        Ok(false)
    }

    /// Whether `menu`, made ahead, wanted the Japanese face, which hasn't come yet.
    fn waits_for_face(&self, menu: MenuScreen) -> bool {
        self.wants_face[menu.index()] && self.shared_fonts.japanese_face.may_wait()
    }

    /// Lets go of the menu screen half made, and of what it took so far.
    fn drop_making(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let Some(making) = self.making.take() else {
            return Ok(());
        };
        self.forget_making_report(making.menu);
        making.images.destroy(renderer)
    }

    /// Stops telling of `menu`'s making, which won't finish now.
    fn forget_making_report(&mut self, menu: MenuScreen) {
        self.making_report.take_if(|report| report.screen == menu.name());
    }

    /// Lets go of the menu screen half made unless it is the one `screen` shows or one made
    /// ahead while `screen` shows: nothing half made outlives the screen it was made for.
    fn settle_making(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<()> {
        let Some(making) = &self.making else {
            return Ok(());
        };
        let kept = MenuScreen::of(screen) == Some(making.menu)
            || (MenuScreen::makes_ahead_during(screen) && MenuScreen::can_follow(screen).contains(&making.menu));
        match kept {
            true => Ok(()),
            false => self.drop_making(renderer),
        }
    }

    /// Makes `menu`'s view, hidden, with `images`, where its plan's pictures are made: the rest
    /// of its images with it. When one of its texts has just started waiting for a face being
    /// fetched, it is let go again, to be made from the start once the face is here. Made
    /// `ahead`, it doesn't ask for the face: only the screen showing holds the game for it, and
    /// one made ahead that needs it waits until it is here.
    fn make_menu_view(
        &mut self,
        renderer: &mut Renderer,
        menu: MenuScreen,
        images: ScreenImages,
        resources: &MotifResources,
        ahead: bool,
    ) -> anyhow::Result<()> {
        let face = self.shared_fonts.japanese_face.clone();
        let waits = face.waits();
        let _not_asking = ahead.then(|| face.not_asking());
        let priorities = &mut self.priorities;
        match menu {
            MenuScreen::Title => {
                self.title = Some(TitleView::create(renderer, images, priorities, resources)?);
            }
            MenuScreen::Options => {
                let offered = self.offered_option_rows;
                self.options = Some(OptionsView::create(renderer, images, priorities, resources, offered)?);
            }
            MenuScreen::Waiting => {
                self.waiting = Some(WaitingView::create(renderer, images, priorities, resources)?);
            }
            MenuScreen::Select => {
                self.select = Some(SelectView::create(renderer, images, priorities, resources)?);
            }
            MenuScreen::Versus => {
                self.versus = Some(VersusView::create(renderer, images, priorities, resources)?);
            }
            MenuScreen::Victory => {
                self.victory = Some(VictoryView::create(renderer, images, priorities, resources)?);
            }
        }
        if face.waits() != waits {
            self.release_menu(renderer, menu)?;
            if ahead {
                self.wants_face[menu.index()] = true;
                self.forget_making_report(menu);
            }
        }
        Ok(())
    }

    /// Lets go of `menu`'s view, with its images and the items of its session.
    fn release_menu(&mut self, renderer: &mut Renderer, menu: MenuScreen) -> anyhow::Result<()> {
        self.uploaded[menu.index()] = false;
        if !self.menu_made(menu) {
            return Ok(());
        }
        // A screen made but not yet uploaded is no longer being made.
        self.forget_making_report(menu);
        match menu {
            MenuScreen::Title => self.title.take().map_or(Ok(()), |view| view.destroy(renderer)),
            MenuScreen::Options => self.options.take().map_or(Ok(()), |view| view.destroy(renderer)),
            MenuScreen::Waiting => self.waiting.take().map_or(Ok(()), |view| view.destroy(renderer)),
            MenuScreen::Select => self.select.take().map_or(Ok(()), |view| view.destroy(renderer)),
            MenuScreen::Versus => self.versus.take().map_or(Ok(()), |view| view.destroy(renderer)),
            MenuScreen::Victory => self.victory.take().map_or(Ok(()), |view| view.destroy(renderer)),
        }
    }

    /// What the menu screens that don't show hold, the one half made included.
    fn resting_bytes(&self, renderer: &Renderer) -> u64 {
        let showing = self.screen_uses.showing();
        let made: u64 = MenuScreen::ALL
            .into_iter()
            .filter(|&menu| Some(menu) != showing)
            .map(|menu| self.menu_bytes(renderer, menu))
            .sum();
        made + self.making_bytes(renderer)
    }

    /// What the menu screen half made holds so far.
    fn making_bytes(&self, renderer: &Renderer) -> u64 {
        self.making
            .as_ref()
            .map_or(0, |making| making.images.atlas_bytes(renderer))
    }

    /// Lets go of the menu screens that don't show until what they hold fits in their share of
    /// the budget: first one half made that isn't likely to show next, then those that can't
    /// follow the screen showing, the least lately shown first, then those of `following`, the
    /// least likely first. The likeliest, half made, stays: the game goes on from there when it
    /// changes to it. The screen showing stays, and so does the one on the last frame drawn, which
    /// stays on screen while the game waits for the next.
    fn fit_resting_screens(&mut self, renderer: &mut Renderer, following: &[MenuScreen]) -> anyhow::Result<()> {
        let showing = self.screen_uses.showing();
        while self.resting_bytes(renderer) > self.budget.resting_screens() {
            let half_made = self.making.as_ref().map(|making| making.menu);
            if half_made.is_some_and(|menu| Some(menu) != showing && following.first() != Some(&menu)) {
                self.drop_making(renderer)?;
                continue;
            }
            if self.let_go_of_an_unlikely_screen(renderer, following)? {
                continue;
            }
            if !self.let_go_of_the_least_likely(renderer, following)? {
                break;
            }
        }
        Ok(())
    }

    /// Lets go of the least likely menu screen of `following`, the likeliest first, that is made
    /// and doesn't show. False when there is none.
    fn let_go_of_the_least_likely(
        &mut self,
        renderer: &mut Renderer,
        following: &[MenuScreen],
    ) -> anyhow::Result<bool> {
        let showing = self.screen_uses.showing();
        let made = |menu: &MenuScreen| Some(*menu) != showing && self.menu_made(*menu);
        match following.iter().copied().rfind(made) {
            Some(going) => self.let_go_of_resting(renderer, going).map(|()| true),
            None => Ok(false),
        }
    }

    /// Lets go of the menu screen shown least lately of those that don't show and aren't of
    /// `following`, which can follow the one showing. False when there is none.
    fn let_go_of_an_unlikely_screen(
        &mut self,
        renderer: &mut Renderer,
        following: &[MenuScreen],
    ) -> anyhow::Result<bool> {
        let showing = self.screen_uses.showing();
        let unlikely = MenuScreen::ALL
            .into_iter()
            .filter(|&menu| Some(menu) != showing && self.menu_made(menu) && !following.contains(&menu));
        match self.screen_uses.least_lately_shown(unlikely) {
            Some(going) => self.let_go_of_resting(renderer, going).map(|()| true),
            None => Ok(false),
        }
    }

    /// Lets go of `going`, a menu screen that doesn't show, as those that don't have no room for it.
    fn let_go_of_resting(&mut self, renderer: &mut Renderer, going: MenuScreen) -> anyhow::Result<()> {
        engine::log::info!(
            "the {} screen's images go: the screens not showing held {} KiB, more than their {} KiB",
            going.name(),
            self.resting_bytes(renderer) / BYTES_PER_KIBIBYTE,
            self.budget.resting_screens() / BYTES_PER_KIBIBYTE
        );
        self.let_go[going.index()] = true;
        self.release_menu(renderer, going)
    }

    /// Makes a frame's share of the first screen that can follow `screen` and can't show yet,
    /// while the screens not showing have room for it. Nothing waits for it.
    fn make_ahead(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<()> {
        let Some(resources) = motif_resources(screen) else {
            return Ok(());
        };
        if !MenuScreen::makes_ahead_during(screen) || self.fight_making.is_some() {
            return Ok(());
        }
        let following = MenuScreen::can_follow(screen);
        let next = following.iter().copied().find(|&menu| {
            !self.let_go[menu.index()] && !self.menu_shows_now(menu, resources) && !self.waits_for_face(menu)
        });
        let Some(next) = next else {
            return Ok(());
        };
        // One half made stops where the room ends too, and goes on from there if the game waits
        // for it: a large one made whole first would take memory a small device doesn't have.
        if !self.menu_made(next) {
            if self.no_room_ahead {
                return Ok(());
            }
            // What is less likely to show gives its room up first: the screens that can't come
            // next, then the following ones less likely than this. The least likely of several
            // takes no other's: on the select screen, the victory screen would go after every
            // match for a title few go back to.
            let less_likely = following
                .iter()
                .position(|&menu| menu == next)
                .map_or(&[][..], |at| &following[at + 1..]);
            let takes_room = following.len() == 1 || !less_likely.is_empty();
            while self.resting_bytes(renderer) >= self.budget.resting_screens() {
                let made_room = takes_room
                    && (self.let_go_of_an_unlikely_screen(renderer, following)?
                        || self.let_go_of_the_least_likely(renderer, less_likely)?);
                if !made_room {
                    self.no_room_ahead = true;
                    return Ok(());
                }
            }
        }
        let budget = PreparationBudget::WHILE_PLAYING;
        let was_made = self.menu_made(next);
        self.advance_menu(renderer, next, resources, budget, false)?;
        if !was_made && self.menu_made(next) {
            self.fit_resting_screens(renderer, following)?;
        }
        Ok(())
    }

    /// Before the game runs: whether it may, as the screen it shows says. A menu screen the game
    /// has just changed to is made, a share a frame, while it waits; then drawn once before the
    /// game runs on it. What is left to make of a fight is made at once.
    pub fn before_game(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<BeforeGame> {
        if self.finish_shown_fight(renderer, screen)? || self.make_stage_scene(renderer, screen)? {
            return Ok(BeforeGame::Wait);
        }
        if matches!(screen, ShownScreen::Fight { .. }) {
            return Ok(if self.holding {
                BeforeGame::ShowFirst
            } else {
                BeforeGame::Run
            });
        }
        let (Some(menu), Some(resources)) = (MenuScreen::of(screen), motif_resources(screen)) else {
            return Ok(BeforeGame::Run);
        };
        let budget = PreparationBudget::WHILE_WAITING;
        if !self.advance_menu(renderer, menu, resources, budget, true)? {
            self.hold_for_screen(renderer);
            return Ok(BeforeGame::Wait);
        }
        if self.drawn != Some(Drawn::Menu(menu)) || self.holding {
            return Ok(BeforeGame::ShowFirst);
        }
        Ok(BeforeGame::Run)
    }

    /// Whether the menu screen or the fight `screen` shows isn't ready to show: the game then
    /// waits for it, and its music doesn't start before it shows.
    pub fn screen_waits(&self, screen: &ShownScreen) -> bool {
        if let ShownScreen::Fight { state, .. } = screen {
            let scene_waits = self.fight.as_ref().is_some_and(|view| view.scene_waits(state));
            return self.fight_making.is_some() || scene_waits || self.holding;
        }
        match (MenuScreen::of(screen), motif_resources(screen)) {
            (Some(menu), Some(resources)) => !self.menu_shows_now(menu, resources),
            _ => false,
        }
    }

    /// Keeps what is on screen while the game waits for a menu screen or a fight, as [`hold`](Self::hold)
    /// does, and notes that the screen, once made, is drawn before the game runs.
    fn hold_for_screen(&mut self, renderer: &mut Renderer) {
        self.holding = true;
        self.hold(renderer);
    }

    /// What a frame in which the game holds shows: the one place that says it. The last frame
    /// drawn, as long as what it showed is still made: shown again, or drawn again unchanged on
    /// a host that can't repeat a frame. Black, as a fade leaves the screen, once it is gone:
    /// drawn, not repeated, as a host that keeps its last frame would show that frame again
    /// without the fade it was shown with.
    pub fn hold(&self, renderer: &mut Renderer) {
        let kept = match self.drawn {
            Some(Drawn::Menu(menu)) => self.menu_made(menu),
            Some(Drawn::Logo) => self.logo.is_some(),
            Some(Drawn::Storyboard) => self.storyboard.is_some(),
            Some(Drawn::Fight) => self.fight.is_some(),
            Some(Drawn::Online) => self.online.is_some(),
            None => false,
        };
        match kept {
            true => renderer.repeat_frame(),
            false => clear_to_black(renderer),
        }
    }

    /// The menu screen being made, ahead or while the game waits, if one is: its images, its view
    /// or their upload.
    pub fn screen_being_made(&self) -> Option<&'static str> {
        self.making_report.map(|report| report.screen)
    }

    /// A menu screen made and uploaded since the last call, and what it took.
    pub fn take_made_screen(&mut self) -> Option<MadeScreen> {
        self.made.take()
    }

    /// What the views hold of the engine's memory, by the share of the budget it counts against.
    pub fn held_memory(&self, renderer: &Renderer) -> HeldImages {
        let showing = self.screen_uses.showing();
        let mut held = HeldImages::default();
        for menu in MenuScreen::ALL {
            let bytes = self.menu_bytes(renderer, menu);
            match Some(menu) == showing {
                true => held.shown_screen += bytes,
                false => held.resting_screens += bytes,
            }
        }
        // A screen whose images are being made doesn't show yet.
        held.resting_screens += self.making_bytes(renderer);
        for storyboard in [&self.logo, &self.storyboard].into_iter().flatten() {
            let storyboard = storyboard.held_bytes(renderer);
            held.shown_screen += storyboard.shown;
            held.storyboards += storyboard.ahead;
        }
        if let Some(making) = &self.fight_making {
            held.shown_screen += making.held_bytes(renderer);
        }
        if let Some(fight) = &self.fight {
            let fight = fight.held_bytes(renderer);
            held.shown_screen += fight.shown;
            held.fight_sprites = fight.sprites;
            held.fight_files = fight.files;
            held.fight_mapped_files = fight.mapped_files;
        }
        held.large_portraits = self.portraits.large_bytes();
        held.other_screens = [
            self.online.as_ref().map(|view| view.held_bytes(renderer)),
            self.screen_pause.as_ref().map(|view| view.held_bytes(renderer)),
        ]
        .into_iter()
        .flatten()
        .sum();
        held
    }

    /// The budget the presentation plans its memory from.
    pub fn budget(&self) -> MemoryBudget {
        self.budget
    }

    /// Lets go of the motif's screens, made by [`prepare`](Self::prepare).
    fn release_motif_screens(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.release_logo(renderer)?;
        for menu in MenuScreen::ALL {
            self.release_menu(renderer, menu)?;
        }
        self.drop_making(renderer)?;
        self.making_report = None;
        if let Some(online) = self.online.take() {
            online.destroy(renderer)?;
        }
        if let Some(overlay) = self.online_overlay.take() {
            overlay.destroy(renderer)?;
        }
        if let Some(prompt) = self.host_prompt.take() {
            prompt.destroy(renderer)?;
        }
        std::mem::take(&mut self.online_statistics).destroy(renderer)?;
        self.frame_rate.release(renderer)?;
        Ok(())
    }

    /// Gets what a screen asked for, once a frame. Gives what to report as an error when a
    /// fetch has just failed.
    pub fn update_fonts(&mut self, assets: &mut Assets) -> anyhow::Result<Option<String>> {
        self.shared_fonts.update(assets)
    }

    /// Whether a screen waits for a face being fetched: the program holds the game until it
    /// doesn't.
    pub fn fonts_waiting(&self) -> bool {
        self.shared_fonts.waiting()
    }

    /// Asks this frame's render to upload the images made so far. True while
    /// the renderer has not caught up: the program then keeps showing what
    /// it shows and holds the game.
    pub fn warm_up(&mut self, renderer: &mut Renderer) -> anyhow::Result<bool> {
        let logo = match &mut self.logo {
            Some(logo) => logo.warm_up(renderer)?,
            None => false,
        };
        // Only the menu screen showing: one made ahead uploads as it is made, with nothing
        // waiting for it, and one the game waits for is uploaded by `before_game`. What the one
        // showing makes later, such as a session's grid, is waited for as it always was.
        let menu = match self.drawn {
            Some(Drawn::Menu(menu)) if self.uploaded[menu.index()] => self.menu_warm_up(renderer, menu),
            _ => false,
        };
        let fight = match &mut self.fight {
            Some(fight) => fight.warm_up(renderer)?,
            None => false,
        };
        let storyboard = match &mut self.storyboard {
            Some(storyboard) => storyboard.warm_up(renderer)?,
            None => false,
        };
        let online = self.online.as_mut().is_some_and(|online| online.warm_up(renderer));
        let overlay = self
            .online_overlay
            .as_mut()
            .is_some_and(|overlay| overlay.warm_up(renderer));
        let host_prompt = self.host_prompt.as_mut().is_some_and(|prompt| prompt.warm_up(renderer));
        Ok(logo || menu || fight || storyboard || online || overlay || host_prompt)
    }

    /// Shows the game's current screen and hides the others, then makes a share of a screen that
    /// can follow it. A menu screen the game has just changed to that can't show yet starts to be
    /// made instead: what was on screen stays, or black once it is gone, and the game waits for
    /// it ([`before_game`](Self::before_game)).
    pub fn show(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<()> {
        self.settle_making(renderer, screen)?;
        let menu = MenuScreen::of(screen);
        if let (Some(menu), Some(resources)) = (menu, motif_resources(screen)) {
            let budget = PreparationBudget::WHILE_WAITING;
            if !self.advance_menu(renderer, menu, resources, budget, true)? {
                self.hold_for_screen(renderer);
                return Ok(());
            }
        }
        if self.finish_shown_fight(renderer, screen)? || self.make_stage_scene(renderer, screen)? {
            return Ok(());
        }
        self.show_views(renderer, screen)?;
        self.fit_showing_screen(renderer, screen)?;
        self.holding = false;
        self.drawn = Drawn::of(screen);
        // Once the screen has changed and the new one is drawn, the one before may go.
        if self.screen_uses.show(menu) {
            self.let_go = [false; MENU_SCREEN_COUNT];
            self.no_room_ahead = false;
            self.fit_resting_screens(renderer, MenuScreen::can_follow(screen))?;
        }
        self.make_ahead(renderer, screen)
    }

    /// Lets go of the images `screen`'s view, just shown, doesn't draw, while they take more than
    /// their share of the budget. A storyboard's view does it itself, a scene at a time.
    fn fit_showing_screen(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<()> {
        match Drawn::of(screen) {
            Some(Drawn::Menu(menu)) => match menu {
                MenuScreen::Title => self.title.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
                MenuScreen::Options => self.options.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
                MenuScreen::Waiting => self.waiting.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
                MenuScreen::Select => self.select.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
                MenuScreen::Versus => self.versus.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
                MenuScreen::Victory => self.victory.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
            },
            Some(Drawn::Fight) => self.fight.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
            Some(Drawn::Online) => self.online.as_mut().map_or(Ok(()), |view| view.fit_images(renderer)),
            Some(Drawn::Logo | Drawn::Storyboard) | None => Ok(()),
        }
    }

    /// Shows `screen`'s view and hides the others.
    fn show_views(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<()> {
        if !matches!(screen, ShownScreen::Logo { .. }) {
            if let Some(logo) = &mut self.logo {
                logo.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Title { .. }) {
            if let Some(title) = &mut self.title {
                title.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Options { .. }) {
            if let Some(options) = &mut self.options {
                options.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::WaitingForSelect { .. }) {
            if let Some(waiting) = &mut self.waiting {
                waiting.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Select { .. }) {
            if let Some(select) = &mut self.select {
                select.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Versus { .. }) {
            if let Some(versus) = &mut self.versus {
                versus.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Victory { .. }) {
            if let Some(victory) = &mut self.victory {
                victory.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Fight { .. }) {
            if let Some(fight) = &mut self.fight {
                fight.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Storyboard { .. }) {
            if let Some(storyboard) = &mut self.storyboard {
                storyboard.hide(renderer)?;
            }
        }
        if !matches!(screen, ShownScreen::Online { .. }) {
            if let Some(online) = &mut self.online {
                online.hide(renderer)?;
            }
        }
        match screen {
            ShownScreen::Logo { storyboard, state, .. } => {
                if let Some(logo) = &mut self.logo {
                    logo.show(renderer, &mut self.priorities, storyboard, state)?;
                }
            }
            ShownScreen::Title { resources, state } => {
                if let Some(title) = &mut self.title {
                    title.show(renderer, resources, state)?;
                }
            }
            ShownScreen::Options {
                resources,
                state,
                settings,
            } => {
                if let Some(options) = &mut self.options {
                    options.show(renderer, resources, state, settings)?;
                }
            }
            ShownScreen::WaitingForSelect { resources, animation } => {
                if let Some(waiting) = &mut self.waiting {
                    waiting.show(renderer, resources, animation)?;
                }
            }
            ShownScreen::Select {
                resources,
                session,
                state,
            } => {
                if let Some(select) = &mut self.select {
                    select.show(renderer, resources, session, state, &self.portraits)?;
                }
            }
            ShownScreen::Versus {
                resources,
                session,
                state,
            } => {
                if let Some(versus) = &mut self.versus {
                    versus.show(renderer, resources, session, state, &self.portraits)?;
                }
            }
            ShownScreen::Victory {
                resources,
                session,
                state,
            } => {
                if let Some(victory) = &mut self.victory {
                    victory.show(renderer, resources, session, state, &self.portraits)?;
                }
            }
            ShownScreen::Fight {
                resources,
                fight,
                state,
            } => {
                if let Some(view) = &mut self.fight {
                    view.show(renderer, resources, fight, state)?;
                }
            }
            ShownScreen::Storyboard {
                storyboard: Some(storyboard),
                state: Some(state),
                ..
            } => {
                if let Some(view) = &mut self.storyboard {
                    view.show(renderer, &mut self.priorities, storyboard, state)?;
                }
            }
            ShownScreen::Online { resources, view } => match &mut self.online {
                Some(online) => online.show(renderer, resources, view)?,
                // Made now, its pictures are uploaded before it first shows: the frame before
                // stays one frame more.
                None => {
                    self.online = Some(OnlineScreenView::create(
                        renderer,
                        &self.shared_fonts,
                        &mut self.priorities,
                        resources,
                        self.budget.showing_screen(),
                    )?);
                    renderer.repeat_frame();
                }
            },
            // Black while its files arrive.
            ShownScreen::Storyboard { .. } | ShownScreen::Blank => clear_to_black(renderer),
            // Nothing is drawn: the last frame stays as it was, and isn't drawn over again.
            ShownScreen::Loading | ShownScreen::Quit => renderer.repeat_frame(),
        }
        Ok(())
    }

    /// Shows the word PAUSE over the screen shown while `paused` says it is, as
    /// [`RetroMugenGame::screen_paused`](retro_mugen_game::RetroMugenGame::screen_paused) does for a screen that isn't
    /// a fight. Nothing is made for it until a screen first pauses.
    pub fn show_screen_pause(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        paused: bool,
    ) -> anyhow::Result<()> {
        if self.screen_pause.is_none() {
            let (true, Some(resources)) = (paused, resources) else {
                return Ok(());
            };
            self.screen_pause = Some(ScreenPauseView::create(renderer, &self.shared_fonts, resources)?);
        }
        match &mut self.screen_pause {
            Some(view) => view.show(renderer, paused),
            None => Ok(()),
        }
    }

    /// Shows what online play shows over its fight while `overlay` says there is something, as
    /// [`RetroMugenGame::online_overlay`](retro_mugen_game::RetroMugenGame::online_overlay) does. Nothing is made for it
    /// until it first shows.
    pub fn show_online_overlay(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        overlay: Option<&OnlineView>,
    ) -> anyhow::Result<()> {
        if self.online_overlay.is_none() {
            let (Some(_), Some(resources)) = (overlay, resources) else {
                return Ok(());
            };
            self.online_overlay = Some(OnlineOverlayView::create(renderer, &self.shared_fonts, resources)?);
        }
        match &mut self.online_overlay {
            Some(view) => view.show(renderer, overlay),
            None => Ok(()),
        }
    }

    /// Which of the options' rows that only some games have this one has
    /// ([`RetroMugenGame::offered_option_rows`](retro_mugen_game::RetroMugenGame::offered_option_rows)): the options
    /// screen is made with them. Told before the screens are prepared, and whenever it may change.
    pub fn set_offered_option_rows(&mut self, offered: OfferedRows) {
        self.offered_option_rows = offered;
    }

    /// Shows `prompt`, as the program follows what the device needs: the engine's
    /// `Audio::is_unlocked` and its controllers; hides the last one without one. Nothing is made
    /// for a prompt until it first shows, so a host that never needs one makes nothing, and
    /// nothing shows before the motif has loaded, which says how big the screen is.
    pub fn show_host_prompt(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        prompt: Option<HostPrompt>,
    ) -> anyhow::Result<()> {
        if let (Some(prompt), Some(resources)) = (prompt, resources) {
            if self.host_prompt.as_ref().map(HostPromptView::prompt) != Some(prompt) {
                if let Some(last) = self.host_prompt.take() {
                    last.destroy(renderer)?;
                }
                self.host_prompt = Some(HostPromptView::create(renderer, &self.shared_fonts, resources, prompt)?);
            }
        }
        if let Some(view) = &mut self.host_prompt {
            let shown = prompt == Some(view.prompt());
            view.show(renderer, shown)?;
        }
        Ok(())
    }

    /// Shows the statistics line along the bottom of an online fight while there is a `reading`,
    /// as the program makes one from
    /// [`RetroMugenGame::shown_online_statistics`](retro_mugen_game::RetroMugenGame::shown_online_statistics). Nothing
    /// is made for it until it first shows.
    pub fn show_online_statistics(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        reading: Option<&OnlineStatisticsReading>,
    ) -> anyhow::Result<()> {
        let Some(resources) = resources else {
            return Ok(());
        };
        self.online_statistics
            .show(renderer, &self.shared_fonts, resources.space, reading)
    }

    /// Shows how many frames were drawn in the last second in a corner of any screen, while there
    /// is a number to show. Nothing is held for it otherwise.
    pub fn show_frame_rate(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        frames_per_second: Option<u32>,
    ) -> anyhow::Result<()> {
        let Some(resources) = resources else {
            return Ok(());
        };
        self.frame_rate
            .show(renderer, &self.shared_fonts, resources.space, frames_per_second)
    }

    /// Keeps the portraits' images in step with the game. `resources` and `session` are the ones
    /// the portraits are of: an image holds only what the motif shows of a character's sprite.
    pub fn portrait_change(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
        change: PortraitChange,
    ) -> anyhow::Result<()> {
        let portraits = &mut self.portraits;
        match change {
            PortraitChange::Loaded {
                character,
                kind,
                sprite,
            } => match kind {
                PortraitKind::Small(shown) => portraits.add_small(renderer, character, shown, sprite),
                PortraitKind::Large(places) => {
                    let parts = large_portrait_parts(resources, &session.data, character, places, &sprite);
                    portraits.add_large(renderer, character, places, &parts, sprite)
                }
                PortraitKind::Victory => {
                    let part = victory_portrait_part(resources, &session.data, character, &sprite);
                    portraits.add_victory(renderer, character, part, sprite)
                }
            },
            PortraitChange::Unavailable { character, kind, .. } => {
                match kind {
                    PortraitKind::Small(shown) => portraits.mark_small_unavailable(character, shown),
                    PortraitKind::Large(places) => portraits.mark_large_unavailable(character, places),
                    // Nothing shows in its place.
                    PortraitKind::Victory => {}
                }
                Ok(())
            }
            PortraitChange::VictoryDropped { .. } => {
                if let Some(victory) = &mut self.victory {
                    victory.forget_portrait(renderer)?;
                }
                self.portraits.drop_victory(renderer)
            }
            PortraitChange::Dropped { character, kept } => {
                if let Some(select) = &mut self.select {
                    select.forget_faces(renderer, character, kept)?;
                }
                if let Some(versus) = &mut self.versus {
                    versus.forget_faces(renderer, character, kept)?;
                }
                self.portraits.drop_large(renderer, character, kept)
            }
        }
    }

    /// The places `character`'s large portrait needn't be read for. The game is told them after each
    /// [`PortraitChange`] ([`RetroMugenGame::large_portraits_held`]).
    ///
    /// [`RetroMugenGame::large_portraits_held`]: retro_mugen_game::RetroMugenGame::large_portraits_held
    pub fn large_portrait_places(&self, character: CharacterReference) -> LargePortraitPlaces {
        self.portraits.large_places(character)
    }

    /// Starts making what a fight that has loaded shows. [`make_fight_ahead`] goes on a share a
    /// frame, while the screen before the fight shows; what is left when the fight starts is made
    /// then, while the game waits. [`finish_fight`] makes it all at once.
    ///
    /// [`make_fight_ahead`]: Self::make_fight_ahead
    /// [`finish_fight`]: Self::finish_fight
    pub fn prepare_fight(
        &mut self,
        renderer: &mut Renderer,
        fight: &FightResources,
        sprites: FightSprites,
    ) -> anyhow::Result<()> {
        // The fight's images may need the room of the menu screens not showing; nothing half made
        // is held through it.
        self.drop_making(renderer)?;
        self.fit_resting_screens(renderer, MenuScreen::AFTER_FIGHT)?;
        let making = FightMaking::new(renderer, &self.shared_fonts, fight, sprites, self.budget)?;
        self.fight_making = Some(making);
        Ok(())
    }

    /// Makes a frame's share of the fight that has loaded, if it is still being made, once the
    /// screen before it has been shown.
    pub fn make_fight_ahead(
        &mut self,
        renderer: &mut Renderer,
        resources: Option<&MotifResources>,
        fight: Option<&FightResources>,
    ) -> anyhow::Result<()> {
        if let (Some(resources), Some(fight)) = (resources, fight) {
            self.advance_fight(renderer, resources, fight, PreparationBudget::WHILE_PLAYING)?;
        }
        Ok(())
    }

    /// Moves the making of the fight on: its images, `budget` at a time, then its view with them.
    fn advance_fight(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        fight: &FightResources,
        budget: PreparationBudget,
    ) -> anyhow::Result<()> {
        if let Some(mut making) = self.fight_making.take() {
            match making.advance(renderer, budget)? {
                true => self.make_fight_view(renderer, resources, fight, making)?,
                false => self.fight_making = Some(making),
            }
        }
        Ok(())
    }

    /// Makes all that is left of the fight, or as much as can be until a face being fetched is
    /// here: once the game has changed to it, or before an online match says it has loaded.
    pub fn finish_fight(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        fight: &FightResources,
    ) -> anyhow::Result<()> {
        while self.fight_making.is_some() && !self.fonts_waiting() {
            self.advance_fight(renderer, resources, fight, PreparationBudget::WHOLE)?;
        }
        Ok(())
    }

    /// Makes all that is left of the fight `screen` shows. True when there was some: what was on
    /// screen then stays, and the fight is drawn before the game runs on it.
    pub fn finish_shown_fight(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<bool> {
        match screen {
            ShownScreen::Fight { resources, fight, .. } if self.fight_making.is_some() => {
                self.finish_fight(renderer, resources, fight)?;
                self.hold_for_screen(renderer);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Makes a frame's share of the screen `screen` plays on the stage after a match. True while some
    /// was left to make: the game waits for it on black, which the match has just faded to and the
    /// screen fades in from, and it is drawn before the game runs on it.
    fn make_stage_scene(&mut self, renderer: &mut Renderer, screen: &ShownScreen) -> anyhow::Result<bool> {
        let (
            ShownScreen::Fight {
                resources,
                fight,
                state,
            },
            Some(view),
        ) = (screen, &mut self.fight)
        else {
            return Ok(false);
        };
        let waits = view.make_scene(renderer, resources, fight, state, PreparationBudget::WHILE_WAITING)?;
        if waits {
            view.hide(renderer)?;
            // Nothing drawn before it stays: not the fight's last frame, which may not be all black.
            self.drawn = None;
            self.hold_for_screen(renderer);
        }
        Ok(waits)
    }

    /// Makes the fight's view, hidden, with what `making` has made. When one of its texts has
    /// just started waiting for a face being fetched, it is let go again and made from the start:
    /// the game holds until the face is here.
    fn make_fight_view(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        fight: &FightResources,
        making: FightMaking,
    ) -> anyhow::Result<()> {
        let (images, sprites) = making.into_parts();
        // Kept to make it again only where a face may still be fetched: the web, before it has
        // one.
        let retry = self.shared_fonts.japanese_face.may_wait().then(|| sprites.clone());
        let waits = self.shared_fonts.japanese_face.waits();
        self.fight = Some(FightView::create(
            renderer,
            images,
            &mut self.priorities,
            resources,
            fight,
            sprites,
            self.budget,
        )?);
        if let Some(sprites) = retry.filter(|_| self.shared_fonts.japanese_face.waits() != waits) {
            self.release_fight(renderer)?;
            self.prepare_fight(renderer, fight, sprites)?;
        }
        Ok(())
    }

    /// Survival's next member of the computer's team has arrived in the fight.
    pub fn fight_characters_arrived(
        &mut self,
        renderer: &mut Renderer,
        fight: Option<&retro_mugen_game::FightResources>,
        sprites: Vec<retro_mugen_game::CharacterSprites>,
    ) -> anyhow::Result<()> {
        match (&mut self.fight, fight) {
            (Some(view), Some(fight)) => view.characters_arrived(renderer, fight, sprites),
            _ => Ok(()),
        }
    }

    /// Lets go of what a fight shows, with its images.
    pub fn release_fight(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if let Some(making) = self.fight_making.take() {
            making.destroy(renderer)?;
        }
        match self.fight.take() {
            Some(fight) => fight.destroy(renderer),
            None => Ok(()),
        }
    }

    /// Lets go of everything made for a versus session.
    pub fn session_ended(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.release_portraits(renderer)
    }

    /// Lets go of what shows a session's portraits, and of their images.
    pub fn release_portraits(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if let Some(select) = &mut self.select {
            select.session_ended(renderer)?;
        }
        if let Some(versus) = &mut self.versus {
            versus.session_ended(renderer)?;
        }
        if let Some(victory) = &mut self.victory {
            victory.forget_portrait(renderer)?;
        }
        self.portraits.clear(renderer)
    }

    /// Makes what the storyboard between screens shows, once it has loaded.
    pub fn prepare_storyboard(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        storyboard: &Storyboard,
    ) -> anyhow::Result<Prepared> {
        self.release_storyboard(renderer)?;
        let waits = self.shared_fonts.japanese_face.waits();
        self.storyboard = Some(StoryboardView::create(
            renderer,
            &self.shared_fonts,
            resources,
            storyboard,
            self.budget,
        )?);
        if self.shared_fonts.japanese_face.waits() == waits {
            return Ok(Prepared::Done);
        }
        self.release_storyboard(renderer)?;
        Ok(Prepared::WaitsForFonts)
    }

    /// Lets go of what the storyboard between screens shows, with its images.
    pub fn release_storyboard(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        match self.storyboard.take() {
            Some(storyboard) => storyboard.destroy(renderer),
            None => Ok(()),
        }
    }

    /// Lets the logo's view go, with its images, once it has finished for
    /// good.
    pub fn release_logo(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        match self.logo.take() {
            Some(logo) => logo.destroy(renderer),
            None => Ok(()),
        }
    }
}

const BYTES_PER_KIBIBYTE: u64 = 1024;

/// What the views hold of the engine's memory, in bytes: their atlases, font pages and faces.
#[derive(Clone, Copy, Default, Debug)]
pub struct HeldImages {
    /// What the screen showing holds whole while it shows: a menu screen's images, a storyboard's
    /// scene showing and its texts, a fight's stage, fight screen and portraits.
    pub shown_screen: u64,
    /// The menu screens not showing, which [`MemoryBudget::resting_screens`] bounds.
    pub resting_screens: u64,
    /// The next scene of the logo or the storyboard playing, made ahead within
    /// [`MemoryBudget::storyboard_scenes`] with the scene showing.
    pub storyboards: u64,
    /// A fight's sprites, within [`MemoryBudget::fight_sprites`] but while a frame draws more.
    pub fight_sprites: u64,
    /// The characters' sprite files a fight reads its sprites from, read into memory.
    pub fight_files: u64,
    /// Those of them that are mapped, which the system reads in as they are touched and can
    /// drop again: outside what the game holds.
    pub fight_mapped_files: u64,
    /// The large portraits of the select and versus screens and the victory screen's: outside the
    /// budget, which bounds what is held through a fight, as they go when it starts.
    pub large_portraits: u64,
    /// The online screens and the word PAUSE.
    pub other_screens: u64,
}

/// The motif's resources a screen shows from, on any screen the motif has loaded for.
fn motif_resources<'a>(screen: &ShownScreen<'a>) -> Option<&'a MotifResources> {
    match screen {
        ShownScreen::Logo { resources, .. }
        | ShownScreen::Title { resources, .. }
        | ShownScreen::Options { resources, .. }
        | ShownScreen::WaitingForSelect { resources, .. }
        | ShownScreen::Select { resources, .. }
        | ShownScreen::Versus { resources, .. }
        | ShownScreen::Fight { resources, .. }
        | ShownScreen::Victory { resources, .. }
        | ShownScreen::Storyboard { resources, .. }
        | ShownScreen::Online { resources, .. } => Some(resources),
        ShownScreen::Loading | ShownScreen::Blank | ShownScreen::Quit => None,
    }
}

#[cfg(test)]
mod tests;
