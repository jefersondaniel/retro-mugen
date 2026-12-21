//! [`HostPromptView`]: a prompt that tells the player what the device the game runs on needs: how
//! a browser lets the game start its sound (and, on a touchscreen, fullscreen), or that the game
//! is played with a controller. It is shown in a box of the title's information box's look, with a
//! big icon beside its words (`prompt_box_view.rs`).
//!
//! A browser starts the sound only at the player's click, tap or key press, and a pad's buttons
//! don't count (the engine's `Audio::is_unlocked`). The program says which prompt shows,
//! if any ([`HostPrompt`]); this makes it the first time it shows, over every screen.

use engine::Renderer;
use mugen_geometry::Size;
use retro_mugen_game::MotifResources;

use crate::images::{Illustration, ScreenImages, SharedFonts};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::prompt_box_layout::PromptWords;
use crate::views::prompt_box_view::{PromptBoxView, PromptCard};
use crate::views::view_layers::ViewLayers;

/// Over every layer the screens' views make, which they number from 0 up, and under what is
/// made at the very top (the word PAUSE, online play's band and statistics line): those never
/// show before the sound has started, and the controller prompt leaves as soon as the player has
/// a controller or a keyboard, the only ways to bring them up.
const OVER_THE_SCREENS: i32 = i32::MAX - 8;

/// What starts the sound on the touchscreen the game runs on, which the prompt tells the player. A
/// desktop's or a TV's browser starts it at a click or a key press too, which its player gives
/// anyway, so the prompt is only for touchscreens, where a game played with a pad may never be
/// touched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoundGesture {
    /// A tap, which also enters fullscreen.
    TapForFullscreen,
    /// A tap where the browser has no fullscreen for a page, as on an iPhone.
    Tap,
}

impl SoundGesture {
    /// What the prompt is about, over its text.
    pub(crate) fn title(self) -> &'static str {
        "Tap to start"
    }

    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::TapForFullscreen => {
                "Sound and fullscreen start with your first tap on the screen. A controller's \
                 buttons don't count."
            }
            Self::Tap => "Sound starts with your first tap on the screen. A controller's buttons don't count.",
        }
    }

    /// What the player does, below the text, as the information box's closing line says.
    pub(crate) fn closing(self) -> &'static str {
        "Tap the screen to play."
    }

    /// The prompt: a finger tapping a phone beside its words.
    fn card(self) -> PromptCard<'static> {
        PromptCard {
            words: PromptWords {
                title: self.title(),
                text: self.text(),
                closing: self.closing(),
            },
            illustration: Illustration::Tap,
        }
    }
}

/// What a prompt tells the player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostPrompt {
    /// How the browser starts the sound, which it holds.
    Sound(SoundGesture),
    /// That the game is played with a controller, which the device has none of: on a phone or a
    /// tablet.
    ControllerRequired,
}

/// What the controller prompt says. A browser shows the page a pad only once one of its buttons
/// has been pressed, so a pad already connected is revealed by pressing one.
const CONTROLLER_TITLE: &str = "Controller required";
const CONTROLLER_TEXT: &str =
    "This game is played with a controller. Connect one by USB or Bluetooth, then press any of its buttons.";
const CONTROLLER_CLOSING: &str = "Press a button on your controller.";

impl HostPrompt {
    /// The prompt: its words, and its icon.
    pub(crate) fn card(self) -> PromptCard<'static> {
        match self {
            Self::Sound(gesture) => gesture.card(),
            Self::ControllerRequired => PromptCard {
                words: PromptWords {
                    title: CONTROLLER_TITLE,
                    text: CONTROLLER_TEXT,
                    closing: CONTROLLER_CLOSING,
                },
                illustration: Illustration::Controller,
            },
        }
    }
}

pub(crate) struct HostPromptView {
    images: ScreenImages,
    view_layers: ViewLayers,
    view: PromptBoxView,
    prompt: HostPrompt,
    shown: bool,
}

impl HostPromptView {
    pub(crate) fn create(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        resources: &MotifResources,
        prompt: HostPrompt,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?;
        let mut view_layers = ViewLayers::new();
        let mut priorities = LayerPriorities::starting_at(OVER_THE_SCREENS);
        let screen: Size = retro_mugen_game::output_size(&resources.space);
        let view = PromptBoxView::create(
            renderer,
            &mut images,
            &mut view_layers,
            &mut priorities,
            prompt.card(),
            screen,
        )?;
        view_layers.set_visible(renderer, true)?;
        Ok(Self {
            images,
            view_layers,
            view,
            prompt,
            shown: false,
        })
    }

    /// What the prompt tells.
    pub(crate) fn prompt(&self) -> HostPrompt {
        self.prompt
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Shows the prompt, or hides it.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, shown: bool) -> anyhow::Result<()> {
        if shown && !self.shown {
            // Made now, its texts' pictures are uploaded with this frame.
            let _ = self.images.warm_up(renderer);
        }
        self.shown = shown;
        self.view.update(renderer, shown)
    }
}
