//! Fading a screen to and from a colour.

use mugen_input::TickInput;
use mugen_sprites::Color;

use crate::PadsGoingBack;

/// The fade level of a frame that is not faded. Levels multiply colours in
/// 8.8 fixed point, so 256 is ×1 and 0 is fully the fade colour.
pub const UNFADED_LEVEL: u16 = 256;

/// How faded one frame is: `level` from 0 (fully the fade colour) to 256
/// (not faded).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScreenFade {
    pub level: u16,
    /// What the screen fades to or comes from.
    pub color: Color,
}

/// A fade of the whole screen: a level from 0 (fully faded) to 256 (not
/// faded) applied to every colour drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fade {
    /// No fade.
    None,
    /// From the fade colour to the screen over `duration` ticks.
    In { duration: u32, elapsed: u32 },
    /// From the screen to the fade colour over `duration` ticks.
    Out { duration: u32, elapsed: u32 },
}

impl Fade {
    /// A fade-in. One of 0 ticks is no fade: the screen's first frame is unfaded.
    pub fn fade_in(duration: u32) -> Self {
        if duration == 0 {
            return Fade::None;
        }
        Fade::In { duration, elapsed: 0 }
    }

    /// A fade-out. One of 0 ticks is over at once and darkens nothing: the screen's
    /// frame on that tick is its last, unfaded, as in Ikemen-GO too.
    pub fn fade_out(duration: u32) -> Self {
        Fade::Out { duration, elapsed: 0 }
    }

    /// The level for the current tick: 0 is fully faded, 256 not faded.
    pub fn level(&self) -> u16 {
        match *self {
            Fade::None => UNFADED_LEVEL,
            Fade::Out { duration: 0, .. } => UNFADED_LEVEL,
            Fade::In { duration, elapsed } => {
                UNFADED_LEVEL - Self::cover_at(duration.saturating_sub(elapsed), duration)
            }
            Fade::Out { duration, elapsed } => UNFADED_LEVEL - Self::cover_at(elapsed, duration),
        }
    }

    /// A fade-out of `duration` ticks that starts as dark as this fade's current frame, when this
    /// is a fade-in under way, and from the unfaded screen otherwise. Follows Ikemen-GO, whose
    /// screens start a fade-out over a fade-in from the darkness it has reached, so the screen
    /// never brightens at once.
    pub fn fade_out_continuing(&self, duration: u32) -> Fade {
        match *self {
            Fade::In {
                duration: fade_in_duration,
                elapsed,
            } if fade_in_duration > 0 && duration > 0 => {
                let fade_in_left = u64::from(fade_in_duration.saturating_sub(elapsed));
                let covered = u64::from(duration) * fade_in_left / u64::from(fade_in_duration);
                Fade::Out {
                    duration,
                    elapsed: covered.min(u64::from(duration)) as u32,
                }
            }
            _ => Fade::fade_out(duration),
        }
    }

    /// How much of the fade colour covers a frame `ticks` of `duration` into covering it, in
    /// levels: its share of the full level, cut to a whole level, never past it. Follows Ikemen-GO,
    /// which draws the fade colour over the frame by the share of the fade gone, cut to a whole
    /// step, counted here in the 256 steps of a level. A fade-in brightens from its second frame,
    /// as Ikemen-GO's do in a match. Its menus' brighten a tick later and last a tick more. Our own
    /// rule: every fade counts alike, so one written `T` ticks long shows `T` frames on any screen.
    fn cover_at(ticks: u32, duration: u32) -> u16 {
        let cover = (f64::from(UNFADED_LEVEL) * f64::from(ticks) / f64::from(duration)).floor();
        cover.clamp(0.0, f64::from(UNFADED_LEVEL)) as u16
    }

    /// Ends a menu's fade at once when `input` goes back: Esc, the host's back button or any pad's
    /// East. A fade-in gives way to the unfaded screen. A fade-out is finished, so the frame already
    /// shown is its last and what it leads to comes now. Follows Ikemen-GO, whose menus take no
    /// other input during a fade, in or out.
    pub(crate) fn end_on_back(&mut self, input: &TickInput) {
        if !PadsGoingBack::Any.goes_back(input) {
            return;
        }
        match self {
            Fade::None => {}
            Fade::In { .. } => *self = Fade::None,
            Fade::Out { duration, elapsed } => *elapsed = (*elapsed).max(*duration),
        }
    }

    /// Moves to the next tick. A finished fade-in becomes [`Fade::None`].
    ///
    /// Follows Ikemen-GO, whose fades count their ticks down from the first frame, which shows the
    /// fade as it starts: a fade-in of `T` ticks shows `T` frames, the first fully faded, and is
    /// over after them; a fade-out of `T` ticks shows `T` frames, from the unfaded one, and the
    /// screen ends before its fully faded frame would show.
    pub fn step(&mut self) {
        match self {
            Fade::None => {}
            Fade::In { duration, elapsed } => {
                *elapsed = elapsed.saturating_add(1);
                if *elapsed >= *duration {
                    *self = Fade::None;
                }
            }
            Fade::Out { elapsed, .. } => *elapsed = elapsed.saturating_add(1),
        }
    }

    pub fn is_fading(&self) -> bool {
        !matches!(self, Fade::None)
    }

    pub fn is_fading_out(&self) -> bool {
        matches!(self, Fade::Out { .. })
    }

    /// Whether every frame of a fade-out has been shown.
    pub fn is_finished(&self) -> bool {
        matches!(*self, Fade::Out { duration, elapsed } if elapsed >= duration)
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, FrameInput, PlayerButton};

    use super::*;

    fn levels(mut fade: Fade, ticks: usize) -> Vec<u16> {
        (0..ticks)
            .map(|_| {
                let level = fade.level();
                fade.step();
                level
            })
            .collect()
    }

    #[test]
    fn a_fade_in_starts_fully_faded_and_brightens() {
        assert_eq!(
            levels(Fade::fade_in(4), 6),
            [0, 64, 128, 192, UNFADED_LEVEL, UNFADED_LEVEL]
        );
    }

    #[test]
    fn the_levels_of_a_fade_out() {
        let fade = Fade::fade_out(4);
        assert_eq!(levels(fade, 4), [UNFADED_LEVEL, 192, 128, 64]);
        let mut fade = fade;
        for _ in 0..3 {
            fade.step();
            assert!(!fade.is_finished());
        }
        fade.step();
        assert!(fade.is_finished(), "over once its four frames have shown");
        assert_eq!(fade.level(), 0, "the fully faded frame, which no screen shows");
    }

    #[test]
    fn a_fade_in_of_no_ticks_starts_unfaded() {
        assert_eq!(levels(Fade::fade_in(0), 2), [UNFADED_LEVEL; 2]);
        assert_eq!(levels(Fade::fade_in(1), 3), [0, UNFADED_LEVEL, UNFADED_LEVEL]);
        let mut fade = Fade::fade_in(1);
        fade.step();
        assert_eq!(fade, Fade::None, "over after its one frame");
    }

    #[test]
    fn levels_of_uneven_steps_are_cut_then_rounded() {
        // 256 / 7 is 36.57 a tick: covers of 36, 73 and 109.
        assert_eq!(levels(Fade::fade_out(7), 4), [UNFADED_LEVEL, 220, 183, 147]);
        // A fade-in's cover is cut the same way, so it shows the level a step above.
        assert_eq!(levels(Fade::fade_in(3), 3), [0, 86, 171]);
    }

    #[test]
    fn a_very_long_fade_keeps_its_levels_in_proportion() {
        let half = Fade::Out {
            duration: u32::MAX,
            elapsed: u32::MAX / 2,
        };
        assert_eq!(half.level(), 129);
        let over = Fade::Out {
            duration: u32::MAX,
            elapsed: u32::MAX,
        };
        assert_eq!(over.level(), 0, "never past fully faded");
    }

    #[test]
    fn the_second_frame_of_a_fade_out() {
        let mut fade = Fade::fade_out(10);
        fade.step();
        assert_eq!(fade.level(), 231, "a tenth of the way, a cover of 25");
        assert!(!fade.is_finished());
    }

    #[test]
    fn going_back_ends_a_fade_either_way_and_nothing_else_does() {
        let esc = FrameInput {
            exit_held: true,
            ..FrameInput::NONE
        };
        let east = FrameInput {
            menu_back_held: true,
            ..FrameInput::NONE
        };
        let chooses = FrameInput {
            held: [ButtonSet::EMPTY.with(PlayerButton::A); 2],
            ..FrameInput::NONE
        };
        let under_way = |mut fade: Fade| {
            fade.step();
            fade
        };
        let after = |mut fade: Fade, frame: FrameInput| {
            fade.end_on_back(&TickInput::default().next_frame(frame));
            fade
        };
        let (fade_in, fade_out) = (under_way(Fade::fade_in(10)), under_way(Fade::fade_out(10)));
        for back in [esc, east] {
            assert_eq!(after(fade_in, back), Fade::None);
            assert!(after(fade_out, back).is_finished());
            assert_eq!(after(Fade::None, back), Fade::None);
        }
        assert_eq!(after(fade_in, chooses), fade_in);
        assert_eq!(after(fade_out, chooses), fade_out);
    }

    #[test]
    fn a_fade_out_over_a_fade_in_starts_from_its_darkness() {
        let fade_in = Fade::In {
            duration: 10,
            elapsed: 3,
        };
        let fade_out = fade_in.fade_out_continuing(20);
        assert_eq!(
            fade_out,
            Fade::Out {
                duration: 20,
                elapsed: 14
            }
        );
        assert_eq!(fade_in.level(), 77);
        assert_eq!(fade_out.level(), fade_in.level(), "as dark");
        assert_eq!(
            Fade::fade_in(10).fade_out_continuing(20),
            Fade::Out {
                duration: 20,
                elapsed: 20
            },
            "from black, nothing is left to fade"
        );
        assert_eq!(Fade::None.fade_out_continuing(5), Fade::fade_out(5));
        assert_eq!(Fade::fade_out(8).fade_out_continuing(5), Fade::fade_out(5));
        assert_eq!(fade_in.fade_out_continuing(0), Fade::fade_out(0));
    }

    #[test]
    fn a_fade_out_of_no_ticks_is_over_at_once_and_darkens_nothing() {
        let fade = Fade::fade_out(0);
        assert!(fade.is_finished());
        assert_eq!(fade.level(), UNFADED_LEVEL);
    }
}
