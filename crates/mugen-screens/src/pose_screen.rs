//! The time and fades of a screen where the winners pose on the stage: the win screen and the
//! survival results screen. Both run the same way.

use mugen_input::TickInput;
use mugen_sprites::Color;
use mugen_text::{TextSection, ValueSource};

use crate::choose_buttons::choosing_player;
use crate::{Fade, ScreenFade};

/// `pose.time` and `show.time` when missing. Follows Ikemen-GO's default, the stock motif's value.
const DEFAULT_DEADLINE: u32 = 300;

/// Reads a posing screen's deadline, `pose.time` or `show.time`. A negative one, such as `-1`,
/// never comes, and the screen waits for a button. A missing or unreadable one is
/// [`DEFAULT_DEADLINE`].
pub fn read_pose_deadline(section: &TextSection, key: &str) -> Option<u32> {
    match section.integer(key) {
        None => Some(DEFAULT_DEADLINE),
        Some(deadline) => u32::try_from(deadline).ok(),
    }
}

/// How far a posing screen has come.
#[derive(Clone, PartialEq, Debug)]
pub struct PoseScreenState {
    pub tick: u32,
    pub fade: Fade,
    shown_fade: Fade,
}

impl PoseScreenState {
    pub fn new(fade_in_time: u32) -> Self {
        Self {
            tick: 0,
            fade: Fade::fade_in(fade_in_time),
            shown_fade: Fade::fade_in(fade_in_time),
        }
    }

    /// Runs one tick. True once it has faded out.
    ///
    /// Follows Ikemen-GO: a choose button or Start of either player, Esc, or the deadline coming
    /// starts the fade-out, from this tick's frame, and the screen ends once it has shown; nothing
    /// cuts it short. Either player's buttons skip it, whichever side won.
    pub fn tick(&mut self, deadline: Option<u32>, fade_out_time: u32, input: &TickInput) -> bool {
        if self.fade.is_finished() {
            return true;
        }
        if !self.fade.is_fading_out() {
            let skipped = input.exit.pressed || choosing_player(input).is_some();
            if skipped || deadline.is_some_and(|deadline| self.tick >= deadline) {
                self.fade = self.fade.fade_out_continuing(fade_out_time);
            }
        }
        self.shown_fade = self.fade;
        self.fade.step();
        self.tick = self.tick.saturating_add(1);
        false
    }

    pub fn fade(&self) -> ScreenFade {
        ScreenFade {
            level: self.shown_fade.level(),
            color: Color::BLACK,
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::{ButtonSet, PlayerButton};
    use mugen_text::TextFile;

    use super::*;
    use crate::UNFADED_LEVEL;

    /// The fade level of each frame until the screen ends, and the tick it ends on.
    fn trace(
        deadline: Option<u32>,
        fade_in_time: u32,
        fade_out_time: u32,
        input: impl Fn(u32) -> TickInput,
    ) -> (Vec<u16>, u32) {
        let mut state = PoseScreenState::new(fade_in_time);
        let mut levels = Vec::new();
        for tick in 0..1000 {
            if state.tick(deadline, fade_out_time, &input(tick)) {
                return (levels, tick);
            }
            levels.push(state.fade().level);
        }
        (levels, u32::MAX)
    }

    fn nothing(_: u32) -> TickInput {
        TickInput::default()
    }

    fn button() -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY], false)
    }

    fn exit() -> TickInput {
        TickInput::default().next([ButtonSet::EMPTY; 2], true)
    }

    #[test]
    fn a_negative_deadline_waits_for_a_button() {
        let section = |text: &str| TextFile::parse(&format!("[Win Screen]\n{text}\n"));
        let read = |text: &str| read_pose_deadline(section(text).section("Win Screen").unwrap(), "pose.time");
        assert_eq!(read("pose.time = -1"), None);
        assert_eq!(read("pose.time = 0"), Some(0));
        assert_eq!(read("pose.time = 300"), Some(300));
        assert_eq!(read(""), Some(DEFAULT_DEADLINE), "a missing key");
        assert_eq!(read("pose.time ="), Some(DEFAULT_DEADLINE), "a blank one");
        let (levels, end) = trace(None, 0, 2, nothing);
        assert_eq!((levels.len(), end), (1000, u32::MAX), "still posing after 1000 ticks");
        let (_, end) = trace(None, 0, 2, |tick| if tick == 500 { button() } else { nothing(tick) });
        assert_eq!(end, 502, "a button at 500, then the two frames of the fade-out");
    }

    #[test]
    fn the_deadline_starts_the_fade_out_from_its_frame() {
        let (levels, end) = trace(Some(5), 2, 4, nothing);
        assert_eq!(
            levels,
            [
                0,
                128,
                UNFADED_LEVEL,
                UNFADED_LEVEL,
                UNFADED_LEVEL,
                UNFADED_LEVEL,
                192,
                128,
                64
            ]
        );
        assert_eq!(end, 9);
        let (levels, end) = trace(Some(0), 0, 2, nothing);
        assert_eq!((levels, end), (vec![UNFADED_LEVEL, 128], 2), "a deadline of 0");
    }

    #[test]
    fn a_button_fades_out_from_its_own_frame() {
        let (levels, end) = trace(Some(100), 0, 4, |tick| if tick == 3 { button() } else { nothing(tick) });
        assert_eq!(
            levels,
            [UNFADED_LEVEL, UNFADED_LEVEL, UNFADED_LEVEL, UNFADED_LEVEL, 192, 128, 64]
        );
        assert_eq!(end, 7);
    }

    #[test]
    fn esc_starts_the_fade_out_and_doesnt_cut_one_under_way() {
        let (levels, end) = trace(Some(100), 0, 4, |tick| if tick == 3 { exit() } else { nothing(tick) });
        assert_eq!((levels.len(), end), (7, 7));
        assert_eq!(levels[3..], [UNFADED_LEVEL, 192, 128, 64]);
        let again = |tick: u32| if tick == 3 || tick == 5 { exit() } else { nothing(tick) };
        assert_eq!(trace(Some(100), 0, 4, again).1, 7, "Esc during the fade-out");
    }

    #[test]
    fn either_players_buttons_skip_but_not_a_direction() {
        let second = TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Y)], false);
        let (_, end) = trace(None, 0, 2, |tick| if tick == 3 { second } else { nothing(tick) });
        assert_eq!(end, 5, "the other player's button");
        let direction = TickInput::default().next([ButtonSet::EMPTY.with(PlayerButton::Left), ButtonSet::EMPTY], false);
        let (_, end) = trace(None, 0, 2, |tick| if tick == 3 { direction } else { nothing(tick) });
        assert_eq!(end, u32::MAX);
    }
}
