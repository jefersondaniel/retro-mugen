//! [`ScreenClear`]: what each frame of a motif screen or storyboard starts from, and
//! [`clear_to_black`] for the screens that have no clear colour of their own.
//!
//! Every frame is cleared before it is drawn, whatever `[Video] RenderMode` asks for: to a
//! background's `bgclearcolor` or a storyboard scene's `clearcolor`, or to black where the frame
//! has none, so where a frame draws nothing the frame before never shows through. Follows
//! Ikemen-GO, which clears every frame in every mode. A clear colour is part of the picture a fade
//! changes, as [`FadeColors`] says.
//!
//! Views call [`ScreenClear::show`] every frame they show: it compares what the frame wants with
//! what it last set, and calls the renderer's setters only on the screen's first frame and when
//! the clear colour or the fade changes. It allocates nothing and scans nothing.

use engine::{ClearMode, Color, FrameImage, Renderer};
use mugen_screens::ScreenFade;
use mugen_sprites::Color as SpriteColor;

use crate::views::fade_colors::FadeColors;

/// What a screen last asked of the renderer.
#[derive(Clone, Copy, PartialEq)]
struct AppliedClear {
    clear: Option<SpriteColor>,
    fade: ScreenFade,
}

/// What each frame of one screen starts from. One per view: a view that hides calls
/// [`ScreenClear::leave`], so showing it again sets everything again, whatever the screens shown
/// meanwhile set.
#[derive(Default)]
pub(crate) struct ScreenClear {
    /// `None` until the screen's first frame, and again once it is left.
    applied: Option<AppliedClear>,
}

impl ScreenClear {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The screen is hidden: its next frame sets everything again.
    pub(crate) fn leave(&mut self) {
        self.applied = None;
    }

    /// Sets what this frame of the screen starts from: `clear` as `fade` changes it, or black for
    /// `None`.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, clear: Option<SpriteColor>, fade: ScreenFade) {
        let wanted = AppliedClear { clear, fade };
        if self.applied == Some(wanted) {
            return;
        }
        if self.applied.is_none() {
            renderer.set_frame_image(FrameImage::WhenNeeded);
            renderer.set_clear_mode(ClearMode::Always);
        }
        self.applied = Some(wanted);
        renderer.set_clear_color(FadeColors::new(fade).clear_color(clear.unwrap_or(SpriteColor::BLACK)));
    }
}

/// Clears every frame to black, with the engine's defaults otherwise: for the screens that have
/// no clear colour of their own to follow (a fight, whose stage colour is a fill of its own, the
/// loading wait, a blank screen). Their fades go through black, which leaves it as it is.
pub(crate) fn clear_to_black(renderer: &mut Renderer) {
    renderer.set_frame_image(FrameImage::WhenNeeded);
    renderer.set_clear_mode(ClearMode::Always);
    renderer.set_clear_color(Color::BLACK);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::MAXIMUM_CHANNEL_VALUE;
    use mugen_screens::UNFADED_LEVEL;

    const UNFADED: ScreenFade = ScreenFade {
        level: UNFADED_LEVEL,
        color: SpriteColor::BLACK,
    };
    const RED: SpriteColor = SpriteColor::new(255, 0, 0);

    fn renderer() -> Renderer {
        engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap()
    }

    fn state(renderer: &Renderer) -> (ClearMode, Color, FrameImage) {
        (renderer.clear_mode(), renderer.clear_color(), renderer.frame_image())
    }

    #[test]
    fn a_screen_without_a_colour_clears_to_black_every_frame() {
        let mut renderer = renderer();
        let mut screen = ScreenClear::new();
        for _ in 0..3 {
            screen.show(&mut renderer, None, UNFADED);
            assert_eq!(
                state(&renderer),
                (ClearMode::Always, Color::BLACK, FrameImage::WhenNeeded)
            );
            assert!(renderer.present_color().is_identity(), "faded once, as drawn");
        }
    }

    #[test]
    fn a_screen_with_a_colour_clears_to_it_from_its_first_frame() {
        let mut renderer = renderer();
        let mut screen = ScreenClear::new();
        for _ in 0..2 {
            screen.show(&mut renderer, Some(RED), UNFADED);
            assert_eq!(
                state(&renderer),
                (ClearMode::Always, Color::rgb(1.0, 0.0, 0.0), FrameImage::WhenNeeded)
            );
        }
    }

    #[test]
    fn a_scene_without_a_colour_after_a_coloured_one_clears_to_black() {
        let mut renderer = renderer();
        let mut storyboard = ScreenClear::new();
        storyboard.show(&mut renderer, Some(RED), UNFADED);
        storyboard.show(&mut renderer, None, UNFADED);
        assert_eq!(
            state(&renderer),
            (ClearMode::Always, Color::BLACK, FrameImage::WhenNeeded),
            "nothing of the coloured scene stays"
        );
    }

    #[test]
    fn a_screen_shown_again_sets_everything_again() {
        let mut renderer = renderer();
        let mut screen = ScreenClear::new();
        screen.show(&mut renderer, Some(RED), UNFADED);
        screen.leave();
        // What another screen left set.
        renderer.set_frame_image(FrameImage::Kept);
        renderer.set_clear_mode(ClearMode::Never);
        renderer.set_clear_color(Color::BLACK);
        screen.show(&mut renderer, Some(RED), UNFADED);
        assert_eq!(
            state(&renderer),
            (ClearMode::Always, Color::rgb(1.0, 0.0, 0.0), FrameImage::WhenNeeded)
        );
    }

    /// The 8-bit levels a cleared colour is stored at: each channel rounded to the nearest level,
    /// exact halves up.
    fn stored(color: Color) -> [u8; 3] {
        [color.r, color.g, color.b].map(|channel| (channel * MAXIMUM_CHANNEL_VALUE).round() as u8)
    }

    fn fade(level: u16, color: SpriteColor) -> ScreenFade {
        ScreenFade { level, color }
    }

    #[test]
    fn a_fade_through_black_darkens_the_clear_colour() {
        let mut renderer = renderer();
        let mut screen = ScreenClear::new();
        for (level, shown) in [
            (UNFADED_LEVEL, [255, 0, 0]),
            (UNFADED_LEVEL / 2, [128, 0, 0]),
            (0, [0; 3]),
        ] {
            screen.show(&mut renderer, Some(RED), fade(level, SpriteColor::BLACK));
            assert_eq!(stored(renderer.clear_color()), shown, "{level}");
            ScreenClear::new().show(&mut renderer, None, fade(level, SpriteColor::BLACK));
            assert_eq!(stored(renderer.clear_color()), [0; 3], "{level}: no colour");
            assert!(renderer.present_color().is_identity(), "faded once, as drawn");
        }
    }

    #[test]
    fn a_fade_through_another_colour_leaves_the_clear_colour_to_what_lies_over_it() {
        let mut renderer = renderer();
        for color in [SpriteColor::WHITE, SpriteColor::new(128, 0, 0)] {
            for level in [UNFADED_LEVEL, UNFADED_LEVEL / 2, 0] {
                ScreenClear::new().show(&mut renderer, Some(RED), fade(level, color));
                assert_eq!(stored(renderer.clear_color()), [255, 0, 0], "{color:?} at {level}");
                ScreenClear::new().show(&mut renderer, None, fade(level, color));
                assert_eq!(stored(renderer.clear_color()), [0; 3], "{color:?} at {level}");
                assert!(renderer.present_color().is_identity());
            }
        }
    }

    #[test]
    fn the_screens_that_always_clear_go_back_to_the_engines_defaults() {
        let mut renderer = renderer();
        renderer.set_frame_image(FrameImage::Kept);
        renderer.set_clear_mode(ClearMode::Never);
        clear_to_black(&mut renderer);
        assert_eq!(
            state(&renderer),
            (ClearMode::Always, Color::BLACK, FrameImage::WhenNeeded)
        );
    }
}
