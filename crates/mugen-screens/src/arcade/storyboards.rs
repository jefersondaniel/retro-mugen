//! [`ArcadeStoryboards`]: the storyboards a motif plays as arcade mode ends.

use mugen_text::{TextFile, ValueSource};

/// `[Game Over Screen]`, `[Default Ending]` and `[End Credits]`: each a storyboard, as written,
/// when it is `enabled` and names one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ArcadeStoryboards {
    /// After a lost run.
    pub game_over: Option<String>,
    /// After a won run, for a character without an ending of its own.
    pub default_ending: Option<String>,
    /// After a won run's ending.
    pub credits: Option<String>,
}

impl ArcadeStoryboards {
    pub fn from_text(text: &TextFile, language: &str) -> Self {
        let storyboard = |name: &str| {
            let section = text.localized_section_or_empty(name, language);
            let enabled = section.get_or("enabled", default_enabled(name)) != 0;
            section.text("storyboard").filter(|_| enabled).map(str::to_string)
        };
        Self {
            game_over: storyboard(GAME_OVER_SECTION),
            default_ending: storyboard("Default Ending"),
            credits: storyboard("End Credits"),
        }
    }
}

/// `enabled` when the section named `name` doesn't write it: on for `[Game Over Screen]`, off for
/// `[Default Ending]` and `[End Credits]`. Follows Ikemen-GO's defaults. A section that is on
/// still plays nothing without a `storyboard`.
fn default_enabled(name: &str) -> i32 {
    match name {
        GAME_OVER_SECTION => ENABLED,
        _ => DISABLED,
    }
}

/// The section of the storyboard played after a lost run.
const GAME_OVER_SECTION: &str = "Game Over Screen";
/// `enabled` written as on, and as off.
const ENABLED: i32 = 1;
const DISABLED: i32 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_storyboards_play() {
        let text = TextFile::parse(
            "[Game Over Screen]\nenabled = 1\nstoryboard = gameover.def\n\
             [Default Ending]\nenabled = 0\nstoryboard = ending.def\n\
             [End Credits]\nenabled = 1\nstoryboard =\n",
        );
        let storyboards = ArcadeStoryboards::from_text(&text, "en");
        assert_eq!(storyboards.game_over.as_deref(), Some("gameover.def"));
        assert_eq!(storyboards.default_ending, None, "not enabled");
        assert_eq!(storyboards.credits, None, "names none");
    }

    #[test]
    fn without_enabled_only_the_game_over_storyboard_plays() {
        let text = TextFile::parse(
            "[Game Over Screen]\nstoryboard = gameover.def\n\
             [Default Ending]\nstoryboard = ending.def\n\
             [End Credits]\nstoryboard = credits.def\n",
        );
        let storyboards = ArcadeStoryboards::from_text(&text, "en");
        assert_eq!(storyboards.game_over.as_deref(), Some("gameover.def"));
        assert_eq!(storyboards.default_ending, None);
        assert_eq!(storyboards.credits, None);
        let enabled = TextFile::parse(
            "[Game Over Screen]\nenabled = 0\nstoryboard = gameover.def\n\
             [Default Ending]\nenabled = 1\nstoryboard = ending.def\n\
             [End Credits]\nenabled = 1\nstoryboard = credits.def\n",
        );
        let storyboards = ArcadeStoryboards::from_text(&enabled, "en");
        assert_eq!(storyboards.game_over, None, "off as written");
        assert_eq!(storyboards.default_ending.as_deref(), Some("ending.def"));
        assert_eq!(storyboards.credits.as_deref(), Some("credits.def"));
    }
}
