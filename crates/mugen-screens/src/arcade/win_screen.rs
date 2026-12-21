//! The win screen, after arcade mode's last match for a character without an ending: the
//! winner poses on the stage under the motif's text.
//!
//! - [`WinScreenDefinition`]: the motif's `[Win Screen]`.
//! - [`WinScreenState`]: its time and fades.

use mugen_elements::ElementDefinition;
use mugen_input::TickInput;
use mugen_text::{TextFile, ValueSource};

use crate::pose_screen::{read_pose_deadline, PoseScreenState};
use crate::ScreenFade;

/// `enabled` when `[Win Screen]` doesn't write it: the screen shows. Follows Ikemen-GO's default,
/// the stock motif's value.
const DEFAULT_ENABLED: i32 = 1;
/// `fadein.time` and `fadeout.time` when `[Win Screen]` doesn't write them. Follows Ikemen-GO's
/// defaults, the stock motif's values.
const DEFAULT_FADE_IN_TIME: u32 = 32;
const DEFAULT_FADE_OUT_TIME: u32 = 64;

/// `[Win Screen]`.
#[derive(Clone, PartialEq, Debug)]
pub struct WinScreenDefinition {
    pub enabled: bool,
    /// `wintext`, placed in the motif's coordinates, on its own `layerno`.
    pub text: ElementDefinition,
    pub fade_in_time: u32,
    /// How many ticks the pose lasts before the fade-out. `None`, for a negative one, waits for
    /// a button.
    pub pose_time: Option<u32>,
    pub fade_out_time: u32,
}

impl WinScreenDefinition {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let section = text.localized_section_or_empty("Win Screen", language);
        Self {
            enabled: section.get_or("enabled", DEFAULT_ENABLED) != 0,
            text: ElementDefinition::from_section(section, "wintext"),
            fade_in_time: section.get_or("fadein.time", DEFAULT_FADE_IN_TIME),
            pose_time: read_pose_deadline(section, "pose.time"),
            fade_out_time: section.get_or("fadeout.time", DEFAULT_FADE_OUT_TIME),
        }
    }
}

/// How far the win screen has come.
#[derive(Clone, PartialEq, Debug)]
pub struct WinScreenState(PoseScreenState);

impl WinScreenState {
    pub fn new(definition: &WinScreenDefinition) -> Self {
        Self(PoseScreenState::new(definition.fade_in_time))
    }

    /// Runs one tick through [`PoseScreenState::tick`], which the survival results screen shares.
    /// True once it has faded out. Follows Ikemen-GO for who ends the pose early: Esc, or a
    /// choosing button (A, B, C, X, Y, Z or Start) of either player.
    pub fn tick(&mut self, definition: &WinScreenDefinition, input: &TickInput) -> bool {
        self.0.tick(definition.pose_time, definition.fade_out_time, input)
    }

    pub fn fade(&self) -> ScreenFade {
        self.0.fade()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_win_screens_keys() {
        let source = "\
[Win Screen]
enabled = 1
wintext.text = \"Congratulations!\"
wintext.font = 1,0,0
fadein.time = 32
pose.time = 300
fadeout.time = 64
";
        let definition = WinScreenDefinition::from_text(&TextFile::parse(source), "en");
        assert!(definition.enabled);
        assert!(definition.text.draws_something());
        assert_eq!(
            (definition.fade_in_time, definition.pose_time, definition.fade_out_time),
            (32, Some(300), 64)
        );
    }

    #[test]
    fn a_bare_section_shows_with_the_default_fades_and_written_values_win() {
        let bare = WinScreenDefinition::from_text(&TextFile::parse("[Win Screen]\n"), "en");
        assert!(bare.enabled);
        assert_eq!(
            (bare.fade_in_time, bare.fade_out_time),
            (DEFAULT_FADE_IN_TIME, DEFAULT_FADE_OUT_TIME)
        );
        assert_eq!((DEFAULT_FADE_IN_TIME, DEFAULT_FADE_OUT_TIME), (32, 64));
        let written = WinScreenDefinition::from_text(
            &TextFile::parse("[Win Screen]\nenabled = 0\nfadein.time = 5\nfadeout.time = 0\n"),
            "en",
        );
        assert!(!written.enabled);
        assert_eq!((written.fade_in_time, written.fade_out_time), (5, 0));
    }

    #[test]
    fn poses_then_fades_out() {
        let definition = WinScreenDefinition {
            enabled: true,
            text: ElementDefinition::default(),
            fade_in_time: 2,
            pose_time: Some(5),
            fade_out_time: 3,
        };
        let mut state = WinScreenState::new(&definition);
        let input = TickInput::default();
        let end = (0..100).find(|_| state.tick(&definition, &input));
        // Follows Ikemen-GO: the fade-out starts on the tick the pose time is reached, and the
        // screen ends once it has run its length. This rests on how the shared
        // `PoseScreenState::tick` counts its ticks.
        assert_eq!(end, Some(5 + 3));
    }
}
